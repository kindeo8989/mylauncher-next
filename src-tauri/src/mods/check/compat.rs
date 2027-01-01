// 직접 넣는 모드 jar가 이 인스턴스(마인크래프트 버전·모드 로더)와 맞는지 미리 살펴 본다.
// 막지는 않는다: 맞지 않을 수 있는 파일을 알려 주고, 사용자가 "그래도 넣기"를 고를 수 있다.
//  - 로더: jar 안의 정보 파일로 안다 (Forge mods.toml, NeoForge neoforge.mods.toml, Fabric fabric.mod.json, Quilt quilt.mod.json, 옛 Forge mcmod.info)
//  - 버전: Forge·NeoForge는 minecraft 의존성의 versionRange, Fabric은 depends.minecraft, Quilt는 depends의 minecraft versions
// 알 수 없으면(정보 파일이 없거나 모양이 낯설면) 경고하지 않는다.
use crate::core::version::compare_versions;
use crate::mods::meta::read_entry;
use serde_json::Value;
use std::cmp::Ordering;
use std::io::{Read, Seek};
use std::path::Path;

const MAX_INFO: u64 = 256 * 1024;

fn is_plain_version(v: &str) -> bool {
    crate::re!(r"^\d+(\.\d+){0,3}$").is_match(v)
}

fn cmp(a: &str, b: &str) -> Ordering {
    compare_versions(a, b)
}

// Forge·NeoForge의 Maven 식 범위: "[1.20,1.21)", "[1.20.1]", "(,1.21)", 여러 개는 쉼표로 이어 붙인다. 모양을 모르면 None.
pub fn forge_range_matches(range: &str, mc: &str) -> Option<bool> {
    if !is_plain_version(mc) {
        return None;
    }
    let range = range.trim();
    let interval = crate::re!(r"([\[(])\s*([^,\[\]()]*?)\s*(?:,\s*([^,\[\]()]*?)\s*)?([\])])");
    let mut any = false;
    let mut parsed = false;
    for c in interval.captures_iter(range) {
        parsed = true;
        let (open, lo, hi, close) = (&c[1], c[2].to_string(), c.get(3).map(|m| m.as_str().to_string()), &c[4]);
        let ok = match hi {
            // [1.20.1] 하나만 적으면 그 버전만
            None => !lo.is_empty() && cmp(mc, &lo) == Ordering::Equal,
            Some(hi) => {
                let lo_ok = lo.is_empty() || (if open == "[" { cmp(mc, &lo) != Ordering::Less } else { cmp(mc, &lo) == Ordering::Greater });
                let hi_ok = hi.is_empty() || (if close == "]" { cmp(mc, &hi) != Ordering::Greater } else { cmp(mc, &hi) == Ordering::Less });
                lo_ok && hi_ok
            }
        };
        any |= ok;
    }
    if parsed {
        return Some(any);
    }
    // 괄호 없이 버전만 적으면 "그 버전 이상"
    is_plain_version(range).then(|| cmp(mc, range) != Ordering::Less)
}

// Fabric의 버전 조건 하나: ">=1.20 <1.21", "~1.20.1", "^1.20", "1.20.x", "*". 여러 개를 "||"로 이을 수 있다.
pub fn fabric_predicate_matches(pred: &str, mc: &str) -> Option<bool> {
    if !is_plain_version(mc) {
        return None;
    }
    let mut any = false;
    for alt in pred.split("||") {
        let mut all = true;
        for tok in alt.split_whitespace() {
            all &= token_matches(tok, mc)?;
        }
        any |= all;
    }
    Some(any)
}

fn token_matches(tok: &str, mc: &str) -> Option<bool> {
    if tok == "*" || tok.eq_ignore_ascii_case("x") {
        return Some(true);
    }
    type Op = (&'static str, fn(Ordering) -> bool);
    let ops: [Op; 5] = [(">=", |o| o != Ordering::Less), ("<=", |o| o != Ordering::Greater), (">", |o| o == Ordering::Greater), ("<", |o| o == Ordering::Less), ("=", |o| o == Ordering::Equal)];
    for (op, f) in ops {
        if let Some(v) = tok.strip_prefix(op) {
            return is_plain_version(v).then(|| f(cmp(mc, v)));
        }
    }
    if let Some(v) = tok.strip_prefix('~').or_else(|| tok.strip_prefix('^')) {
        if !is_plain_version(v) {
            return None;
        }
        let parts: Vec<u64> = v.split('.').filter_map(|p| p.parse().ok()).collect();
        // ~는 뒤에 숫자가 더 있으면 가운데 자리를, ^는 맨 앞 자리를 올린 값 미만
        let upper = if tok.starts_with('~') && parts.len() >= 2 { format!("{}.{}", parts[0], parts[1] + 1) } else { format!("{}", parts[0] + 1) };
        return Some(cmp(mc, v) != Ordering::Less && cmp(mc, &upper) == Ordering::Less);
    }
    if tok.contains(['x', 'X', '*']) {
        let prefix: Vec<&str> = tok.split('.').take_while(|p| !matches!(*p, "x" | "X" | "*")).collect();
        if prefix.iter().any(|p| p.parse::<u64>().is_err()) {
            return None;
        }
        let mcp: Vec<&str> = mc.split('.').collect();
        return Some(prefix.len() <= mcp.len() && prefix.iter().zip(&mcp).all(|(a, b)| a.parse::<u64>().ok() == b.parse::<u64>().ok()));
    }
    is_plain_version(tok).then(|| cmp(mc, tok) == Ordering::Equal)
}

fn fabric_value_matches(v: &Value, mc: &str) -> Option<bool> {
    match v {
        Value::String(s) => fabric_predicate_matches(s, mc),
        Value::Array(a) if !a.is_empty() => {
            let mut any = false;
            for x in a {
                any |= fabric_predicate_matches(x.as_str()?, mc)?;
            }
            Some(any)
        }
        _ => None,
    }
}

// mods.toml에서 minecraft 의존성의 versionRange: [[dependencies.모드이름]] 표 안의 modId = "minecraft"
pub fn toml_minecraft_range(text: &str) -> Option<String> {
    let (mut in_dep, mut is_mc, mut range): (bool, bool, Option<String>) = (false, false, None);
    let quoted = crate::re!(r#"^([A-Za-z]+)\s*=\s*["']([^"']*)["']"#);
    for line in text.replace("\r\n", "\n").lines() {
        let l = line.trim();
        if l.starts_with('[') {
            if is_mc && range.is_some() {
                return range;
            }
            in_dep = l.starts_with("[[dependencies");
            is_mc = false;
            range = None;
            continue;
        }
        if !in_dep {
            continue;
        }
        if let Some(c) = quoted.captures(l) {
            match &c[1] {
                "modId" => is_mc = &c[2] == "minecraft",
                "versionRange" => range = Some(c[2].to_string()),
                _ => {}
            }
        }
    }
    if is_mc {
        range
    } else {
        None
    }
}

struct JarKinds {
    forge: bool,
    neoforge: bool,
    fabric: bool,
    quilt: bool,
}

fn label(l: &str) -> &'static str {
    match l {
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        _ => "바닐라",
    }
}

// 이 인스턴스의 모드 로더가 이 jar를 읽을 수 있는지
fn loader_can_read(inst_loader: &str, inst_mc: &str, k: &JarKinds) -> bool {
    match inst_loader {
        "forge" => k.forge,
        "neoforge" => k.neoforge || (k.forge && inst_mc == "1.20.1"), // 1.20.1의 NeoForge는 Forge 모드도 읽는다
        "fabric" => k.fabric,
        "quilt" => k.quilt || k.fabric, // Quilt는 Fabric 모드도 읽는다
        _ => false,
    }
}

// jar 하나를 보는 동안 jar 안 jar에 쓸 수 있는 남은 몫 (안 jar를 아주 많이·크게 넣어 둔 파일에 오래 걸리지 않게)
pub(in crate::mods) struct Budget {
    pub count: usize,
    pub bytes: u64,
}

impl Budget {
    pub fn per_jar() -> Self {
        Budget { count: 400, bytes: 256 * 1024 * 1024 }
    }
}

// zip 안 파일 하나를 읽고, 실제로 푼 만큼 몫에서 뺀다. 적힌 크기가 거짓이거나 내용이 깨져 못 읽어도(None) 푼 만큼은 뺀다
pub(in crate::mods) fn read_counted<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, max: u64, budget: &mut Budget) -> Option<Vec<u8>> {
    let e = zip.by_name(name).ok()?;
    if e.size() > max || e.compressed_size() > max {
        return None;
    }
    let mut out = vec![];
    let read = e.take(max + 1).read_to_end(&mut out);
    budget.bytes = budget.bytes.saturating_sub(out.len() as u64);
    (read.is_ok() && out.len() as u64 <= max).then_some(out)
}

// META-INF/jarjar 안쪽 jar들의 정보 파일로 로더를 안다. 안쪽 jar가 없거나 읽지 못하거나 몫을 넘으면 None (알 수 없음)
fn nested_kinds(zip: &mut zip::ZipArchive<std::fs::File>, mut budget: Budget) -> Option<JarKinds> {
    const MAX_INNER: u64 = 64 * 1024 * 1024;
    let names: Vec<String> = zip.file_names().filter(|n| n.starts_with("META-INF/jarjar/") && n.ends_with(".jar")).map(String::from).collect();
    let mut k = JarKinds { forge: false, neoforge: false, fabric: false, quilt: false };
    let mut found = false;
    if names.len() > budget.count {
        return None;
    }
    for n in names {
        let Ok(size) = zip.by_name(&n).map(|f| f.size()) else { continue };
        if size > MAX_INNER {
            continue;
        }
        if size > budget.bytes {
            return None;
        }
        let buf = read_counted(zip, &n, MAX_INNER.min(budget.bytes), &mut budget);
        if budget.bytes == 0 {
            return None;
        }
        let Some(mut inner) = buf.and_then(|b| zip::ZipArchive::new(std::io::Cursor::new(b)).ok()) else { continue };
        let mut has = |name: &str| read_counted(&mut inner, name, MAX_INFO, &mut budget).is_some();
        k.forge |= has("META-INF/mods.toml");
        k.neoforge |= has("META-INF/neoforge.mods.toml");
        k.fabric |= has("fabric.mod.json");
        k.quilt |= has("quilt.mod.json");
        found = true;
    }
    (found && (k.forge || k.neoforge || k.fabric || k.quilt)).then_some(k)
}

// 맞지 않을 수 있으면 이유(쉬운 말), 맞거나 알 수 없으면 None
pub fn check_jar(jar: &Path, inst_mc: &str, inst_loader: &str) -> Option<String> {
    check_jar_with(jar, inst_mc, inst_loader, false)
}

// 1.13 아래의 옛 Forge는 mcmod.info만 읽는다 (여러 버전용 jar에 mods.toml이 같이 들어 있어도 쓰지 않는다)
pub fn is_legacy_forge(loader: &str, mc: &str) -> bool {
    loader == "forge" && is_plain_version(mc) && cmp(mc, "1.13") == Ordering::Less
}

// "1.21.1"의 앞 두 자리 "1.21"이 범위 글에 있는지 (가까운 버전용이라 대개 그대로 켜진다)
fn mentions_family(range: &str, mc: &str) -> bool {
    let base: Vec<&str> = mc.split('.').take(2).collect();
    let base = base.join(".");
    range.match_indices(&base).any(|(i, _)| !range[i + base.len()..].starts_with(|c: char| c.is_ascii_digit()) && !range[..i].ends_with(|c: char| c.is_ascii_digit() || c == '.'))
}

// 모드 정보 JSON은 글 안에 줄바꿈이 그대로 든 것이 있다 (BetterEnd·Euphoria Patcher 등, 게임은 읽는다): 제어 문자를 빈칸으로 바꿔 읽는다
pub fn loose_json(bytes: &[u8]) -> Option<Value> {
    let text: String = String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    serde_json::from_str(&text).ok()
}

// lenient: 실행 전 확인(mods/check/conflicts.rs)용. 같은 마인크래프트 줄(1.21 ↔ 1.21.1)을 적은 범위는 문제로 보지 않는다
// (모드가 범위를 좁게 적어도 실제로는 켜지는 경우가 많아서 거짓 경고가 된다)
pub fn check_jar_with(jar: &Path, inst_mc: &str, inst_loader: &str, lenient: bool) -> Option<String> {
    let f = std::fs::File::open(jar).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;
    let legacy_forge = is_legacy_forge(inst_loader, inst_mc);
    let toml = if legacy_forge { None } else { read_entry(&mut zip, "META-INF/mods.toml", MAX_INFO).map(|b| String::from_utf8_lossy(&b).to_string()) };
    let ntoml = read_entry(&mut zip, "META-INF/neoforge.mods.toml", MAX_INFO).map(|b| String::from_utf8_lossy(&b).to_string());
    let fabric: Option<Value> = read_entry(&mut zip, "fabric.mod.json", MAX_INFO).and_then(|b| loose_json(&b));
    let quilt: Option<Value> = read_entry(&mut zip, "quilt.mod.json", MAX_INFO).and_then(|b| loose_json(&b));
    let legacy = read_entry(&mut zip, "mcmod.info", MAX_INFO).is_some();
    // mcmod.info는 1.13 아래 옛 Forge만 읽는다: 그 위 버전의 인스턴스에서는 이 파일만 보고 Forge 모드라고 짐작하지 않는다 (알 수 없음)
    let mut kinds = JarKinds { forge: toml.is_some() || (legacy && legacy_forge), neoforge: ntoml.is_some(), fabric: fabric.is_some(), quilt: quilt.is_some() };
    // "standalone" 포장 jar: 겉에는 mcmod.info 정도만 있고 진짜 모드는 META-INF/jarjar 안쪽 jar에 있다 → 안쪽을 보고 판정한다 (못 읽으면 알 수 없음)
    if toml.is_none() && ntoml.is_none() && fabric.is_none() && quilt.is_none() && !legacy_forge {
        if let Some(inner) = nested_kinds(&mut zip, Budget::per_jar()) {
            kinds = inner;
        }
    }
    if !(kinds.forge || kinds.neoforge || kinds.fabric || kinds.quilt) {
        return None; // 정보 파일이 없으면 알 수 없다
    }
    if inst_loader == "vanilla" {
        return Some("바닐라 인스턴스에서는 모드가 동작하지 않아요. 모드 로더를 먼저 정해 주세요.".into());
    }
    if !loader_can_read(inst_loader, inst_mc, &kinds) {
        let made: Vec<&str> = [("forge", kinds.forge), ("neoforge", kinds.neoforge), ("fabric", kinds.fabric), ("quilt", kinds.quilt)].iter().filter(|(_, on)| *on).map(|(n, _)| label(n)).collect();
        return Some(format!("{}용 모드라서 {} 인스턴스에서는 동작하지 않아요.", made.join("·"), label(inst_loader)));
    }
    // 마인크래프트 버전: 이 인스턴스의 로더가 읽을 파일의 조건을 본다
    let (range_text, ok) = match inst_loader {
        "forge" => {
            let r = toml.as_deref().and_then(toml_minecraft_range)?;
            let ok = forge_range_matches(&r, inst_mc)?;
            (r, ok)
        }
        "neoforge" => {
            let r = ntoml.as_deref().or(toml.as_deref()).and_then(toml_minecraft_range)?;
            let ok = forge_range_matches(&r, inst_mc)?;
            (r, ok)
        }
        _ => {
            // Fabric·Quilt 인스턴스: fabric.mod.json이나 quilt.mod.json의 minecraft 조건
            let from_fabric = fabric.as_ref().map(|v| &v["depends"]["minecraft"]).filter(|v| !v.is_null());
            let from_quilt =
                quilt.as_ref().and_then(|v| v["quilt_loader"]["depends"].as_array()).and_then(|a| a.iter().find(|d| d["id"] == "minecraft")).map(|d| &d["versions"]).filter(|v| !v.is_null());
            let want = if inst_loader == "quilt" { from_quilt.or(from_fabric) } else { from_fabric }?;
            let ok = fabric_value_matches(want, inst_mc)?;
            (want.as_str().map(String::from).unwrap_or_else(|| want.to_string()), ok)
        }
    };
    if lenient && !ok && mentions_family(&range_text, inst_mc) {
        return None;
    }
    (!ok).then(|| format!("마인크래프트 {inst_mc}용이 아닐 수 있어요. (이 모드가 원하는 버전: {range_text})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(dir: &Path, name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let p = dir.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        for (n, t) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        p
    }

    fn temp(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mylauncher-compat-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn forge_version_ranges() {
        assert_eq!(forge_range_matches("[1.20,1.21)", "1.20.1"), Some(true));
        assert_eq!(forge_range_matches("[1.20,1.21)", "1.21"), Some(false));
        assert_eq!(forge_range_matches("[1.20,1.21)", "1.19.4"), Some(false));
        assert_eq!(forge_range_matches("[1.20.1]", "1.20.1"), Some(true));
        assert_eq!(forge_range_matches("[1.20.1]", "1.20.2"), Some(false));
        assert_eq!(forge_range_matches("[1.20.1,)", "1.21.4"), Some(true));
        assert_eq!(forge_range_matches("(,1.20.1]", "1.20.1"), Some(true));
        assert_eq!(forge_range_matches("[1.19,1.19.4],[1.20,1.20.2]", "1.20.1"), Some(true)); // 여러 구간
        assert_eq!(forge_range_matches("1.20", "1.20.1"), Some(true)); // 괄호 없는 버전은 그 이상
        assert_eq!(forge_range_matches("[1.20,1.21)", "24w14a"), None);
        assert_eq!(forge_range_matches("???", "1.20.1"), None);
    }

    #[test]
    fn fabric_predicates() {
        for (p, mc, want) in [
            ("~1.20.1", "1.20.4", true),
            ("~1.20.1", "1.21", false),
            ("~1.20.1", "1.20", false),
            ("^1.20", "1.21.1", true),
            ("^1.20", "2.0", false),
            (">=1.20 <1.21", "1.20.1", true),
            (">=1.20 <1.21", "1.21", false),
            ("1.20.x", "1.20.4", true),
            ("1.20.x", "1.21.1", false),
            ("1.20.*", "1.20", true),
            ("*", "1.7.10", true),
            ("1.20.1", "1.20.1", true),
            ("1.20.1", "1.20.2", false),
            (">=1.19 <1.19.3 || >=1.20", "1.20.1", true),
        ] {
            assert_eq!(fabric_predicate_matches(p, mc), Some(want), "{p} vs {mc}");
        }
        assert_eq!(fabric_predicate_matches("~wat", "1.20.1"), None);
        assert_eq!(fabric_value_matches(&serde_json::json!(["1.19.x", "1.20.x"]), "1.20.1"), Some(true));
    }

    #[test]
    fn reads_minecraft_range_from_mods_toml() {
        let t = "modLoader=\"javafml\"\n[[mods]]\nmodId=\"x\"\n[[dependencies.x]]\n    modId=\"forge\"\n    versionRange=\"[47,)\"\n[[dependencies.x]]\n    modId=\"minecraft\"\n    mandatory=true\n    versionRange=\"[1.20,1.21)\"\n    side=\"BOTH\"\n";
        assert_eq!(toml_minecraft_range(t).as_deref(), Some("[1.20,1.21)"));
        assert_eq!(toml_minecraft_range("[[dependencies.x]]\nmodId=\"forge\"\nversionRange=\"[47,)\"\n"), None);
    }

    #[test]
    fn raw_newline_does_not_hide_fabric_info() {
        let d = temp("rawnl");
        let p = jar(&d, "e.jar", &[("fabric.mod.json", "{\"id\":\"e\",\"description\":\"a\nb\"}"), ("META-INF/neoforge.mods.toml", "")]);
        assert_eq!(check_jar_with(&p, "1.20.1", "fabric", true), None);
        let _ = std::fs::remove_dir_all(d);
    }

    // mcmod.info만 있는 jar는 1.13 이상 인스턴스에서는 로더를 알 수 없으니 경고하지 않는다
    #[test]
    fn mcmod_info_alone_is_unknown_on_modern_versions() {
        let d = temp("mcmod");
        let p = jar(&d, "old.jar", &[("mcmod.info", "[]")]);
        assert_eq!(check_jar(&p, "1.21.1", "neoforge"), None);
        assert_eq!(check_jar(&p, "1.20.1", "fabric"), None);
        assert_eq!(check_jar(&p, "1.12.2", "forge"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    // mezz_config 같은 standalone 포장 jar: 겉은 mcmod.info뿐, 진짜 NeoForge 모드는 jarjar 안쪽
    #[test]
    fn standalone_wrapper_uses_inner_jar() {
        let d = temp("wrap");
        let inner_bytes = {
            let ip = jar(&d, "inner.jar", &[("META-INF/neoforge.mods.toml", "")]);
            std::fs::read(ip).unwrap()
        };
        let p = d.join("wrap.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        z.start_file("mcmod.info", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"[]").unwrap();
        z.start_file("META-INF/jarjar/inner.jar", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&inner_bytes).unwrap();
        z.finish().unwrap();
        assert_eq!(check_jar(&p, "1.21.1", "neoforge"), None);
        assert_eq!(check_jar_with(&p, "1.21.1", "neoforge", true), None);
        assert!(check_jar(&p, "1.21.1", "fabric").unwrap().contains("NeoForge용 모드라서 Fabric"));
        let _ = std::fs::remove_dir_all(d);
    }

    // 안쪽 jar가 너무 많거나 풀었을 때 너무 크면 판정하지 않는다 (경고 없음)
    #[test]
    fn nested_budget_gives_unknown() {
        let d = temp("budget");
        let inner = std::fs::read(jar(&d, "inner.jar", &[("fabric.mod.json", "{}")])).unwrap();
        let zeros = vec![0u8; 100_000];
        let wrap = |count: usize, body: &[u8]| {
            let p = d.join(format!("w{count}-{}.jar", body.len()));
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            for i in 0..count {
                z.start_file(format!("META-INF/jarjar/{i}.jar"), zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(if i == 0 { &inner } else { body }).unwrap();
            }
            z.finish().unwrap();
            p
        };
        assert!(check_jar(&wrap(400, b""), "1.20.1", "forge").unwrap().contains("Fabric용"));
        assert_eq!(check_jar(&wrap(401, b""), "1.20.1", "forge"), None);
        let big = wrap(11, &zeros); // 압축하면 작지만 풀면 1MB
        let kinds = |bytes: u64| nested_kinds(&mut zip::ZipArchive::new(std::fs::File::open(&big).unwrap()).unwrap(), Budget { count: 400, bytes });
        assert!(kinds(2_000_000).is_some_and(|k| k.fabric && !k.forge));
        assert!(kinds(500_000).is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    // 끝까지 풀고 나서야 깨진 것(CRC)이나 적힌 크기가 거짓인 것을 알아도 푼 만큼 뺀다
    #[test]
    fn failed_entry_is_charged() {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        z.start_file("a.jar", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&vec![7u8; 100_000]).unwrap();
        let good = z.finish().unwrap().into_inner();
        let at = good.windows(4).position(|w| w == b"PK\x01\x02").unwrap(); // 가운데 목록: +16 CRC, +24 풀린 크기
        let left = |bytes: Vec<u8>, max: u64| {
            let mut b = Budget { count: 1, bytes: 1_000_000 };
            let got = read_counted(&mut zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap(), "a.jar", max, &mut b);
            (got.is_some(), b.bytes)
        };
        assert_eq!(left(good.clone(), 200_000), (true, 900_000));
        let mut bad_crc = good.clone();
        bad_crc[at + 16] ^= 0xff;
        assert_eq!(left(bad_crc, 200_000), (false, 900_000));
        let mut small = good.clone();
        small[at + 24..at + 28].copy_from_slice(&10u32.to_le_bytes());
        let (ok, rest) = left(small, 50_000);
        assert!(!ok && rest < 1_000_000, "{rest}");
    }

    #[test]
    fn warns_for_wrong_loader_and_version() {
        let d = temp("jar");
        let forge = jar(&d, "forge.jar", &[("META-INF/mods.toml", "[[dependencies.x]]\nmodId=\"minecraft\"\nversionRange=\"[1.20,1.21)\"\n")]);
        let fabric = jar(&d, "fabric.jar", &[("fabric.mod.json", r#"{"depends":{"minecraft":"~1.20.1"}}"#)]);
        let both = jar(&d, "both.jar", &[("fabric.mod.json", "{}"), ("quilt.mod.json", "{}")]);
        let plain = jar(&d, "lib.jar", &[("a.txt", "x")]);
        // 맞는 경우
        assert_eq!(check_jar(&forge, "1.20.1", "forge"), None);
        assert_eq!(check_jar(&fabric, "1.20.4", "fabric"), None);
        assert_eq!(check_jar(&fabric, "1.20.4", "quilt"), None); // Quilt는 Fabric 모드도 읽는다
        assert_eq!(check_jar(&both, "1.20.1", "quilt"), None);
        assert_eq!(check_jar(&forge, "1.20.1", "neoforge"), None); // 1.20.1의 NeoForge는 Forge 모드도 읽는다
        assert_eq!(check_jar(&plain, "1.20.1", "forge"), None); // 알 수 없으면 경고하지 않는다
                                                                // 로더가 다르다
        assert!(check_jar(&fabric, "1.20.1", "forge").unwrap().contains("Fabric용 모드라서 Forge"));
        assert!(check_jar(&forge, "1.21.1", "neoforge").unwrap().contains("Forge용 모드라서 NeoForge"));
        assert!(check_jar(&forge, "1.20.1", "fabric").is_some());
        assert!(check_jar(&forge, "1.20.1", "vanilla").unwrap().contains("바닐라"));
        // 마인크래프트 버전이 다르다
        assert!(check_jar(&forge, "1.21.1", "forge").unwrap().contains("1.21.1용이 아닐 수 있어요"));
        assert!(check_jar(&fabric, "1.21", "fabric").unwrap().contains("~1.20.1"));
        let _ = std::fs::remove_dir_all(d);
    }
}
