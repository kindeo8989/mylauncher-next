// 켜다가 모드 때문에 꺼지면 원인 모드를 찾아 끄고(.disabled) 다시 켠다. (모드팩 서버에는 손님 전용 모드가 남아 있을 수 있다.)
// 로그와 crash-reports에서 원인 모드의 파일 이름·모드 id를 찾는다. 지우지 않고 .disabled로 바꾸므로 모드 칸에서 다시 켤 수 있다.
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

pub const MAX_ATTEMPTS: usize = 10;
const MAX_CRASH_BYTES: u64 = 512 * 1024;
const MAX_META_BYTES: u64 = 256 * 1024;

// 모드가 아니라 게임·로더 자체의 id는 끄지 않는다
const PROTECTED: [&str; 14] =
    ["minecraft", "java", "forge", "neoforge", "fml", "javafml", "lowcodefml", "mclanguage", "fabricloader", "fabric-loader", "quilt_loader", "mixin", "mixinextras", "fabric-api-base"];

// jar 안의 모드 id들 (Fabric·Quilt·Forge·NeoForge)
pub fn jar_ids(path: &Path) -> Vec<String> {
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    let Ok(mut zip) = zip::ZipArchive::new(f) else { return vec![] };
    let mut read = |name: &str| -> Option<String> {
        let e = zip.by_name(name).ok()?;
        let mut out = vec![];
        e.take(MAX_META_BYTES).read_to_end(&mut out).ok()?;
        Some(String::from_utf8_lossy(&out).into_owned())
    };
    let mut ids = vec![];
    for name in ["fabric.mod.json", "quilt.mod.json"] {
        if let Some(t) = read(name) {
            if let Some(v) = crate::mods::compat::loose_json(t.as_bytes()) {
                if let Some(id) = v["id"].as_str().or(v["quilt_loader"]["id"].as_str()) {
                    ids.push(id.to_lowercase());
                }
            }
        }
    }
    for name in ["META-INF/mods.toml", "META-INF/neoforge.mods.toml"] {
        if let Some(t) = read(name) {
            for c in crate::re!(r#"(?m)^\s*modId\s*=\s*["']([^"']+)["']"#).captures_iter(&t) {
                ids.push(c[1].to_lowercase());
            }
        }
    }
    ids
}

// 로그에서 원인으로 보이는 것들을 나온 순서대로: (모드 id 또는 jar 파일 이름)
pub fn candidates(text: &str) -> Vec<String> {
    // 로더 메시지의 색 코드(§e, §r …)는 글자가 깨져 �로 보이기도 한다. 모드 이름에 붙지 않게 먼저 걷어 낸다
    let text = &*crate::re!(r"[\u{A7}\u{FFFD}]+[0-9a-fk-or]").replace_all(text, "");
    let mut found: Vec<(usize, String)> = vec![];
    // 모드 id가 적힌 오류 문장들 (Fabric·Quilt·Forge·NeoForge)
    let id_patterns = [
        r"Mod '[^']*' \(([A-Za-z0-9_.\-]+)\)",
        r"provided by '([A-Za-z0-9_.\-]+)'",
        r"Mixin apply for mod ([A-Za-z0-9_.\-]+) failed",
        r"from mod ([A-Za-z0-9_.\-]+)\b",
        r"\(([A-Za-z0-9_.\-]+)\) has failed to load correctly",
        r"Requested by: '([A-Za-z0-9_.\-]+)'",
        r"Mod ID: '([A-Za-z0-9_.\-]+)', Mod Version",
        r"Mod ([A-Za-z0-9_.\-]+) \(.*\) requires",
        r"Mod ([A-Za-z0-9_.\-]+) requires",
        r"in ([A-Za-z0-9_.\-]+)\.mixins?\.json",
    ];
    let pats: Vec<regex::Regex> = id_patterns.iter().filter_map(|p| regex::Regex::new(p).ok()).collect();
    for p in &pats {
        for c in p.captures_iter(text) {
            if let Some(m) = c.get(1) {
                found.push((m.start(), m.as_str().to_lowercase()));
            }
        }
    }
    // jar 파일 이름: 오류가 적힌 줄에서만 (정상 로그에도 파일 이름은 많이 나온다)
    let mut pos = 0;
    for line in text.lines() {
        if crate::re!(r"(?i)exception|caused by|error|fatal|failed|(?-i:Mod File:)|failure|incompatible|requires|crash").is_match(line) {
            for c in crate::re!(r"([^\s/\\'\x22\[\]()<>,:]+\.jar)").captures_iter(line) {
                if let Some(m) = c.get(1) {
                    found.push((pos + m.start(), m.as_str().to_string()));
                }
            }
        }
        pos += line.len() + 1;
    }
    found.sort_by_key(|f| f.0);
    let mut seen = std::collections::HashSet::new();
    found.into_iter().map(|f| f.1).filter(|n| seen.insert(n.to_lowercase())).collect()
}

// 켜진 모드 파일(.jar) 중 원인을 모두 찾아 (파일 이름, 이유)들을 낸다 (같은 파일은 한 번만)
pub fn find_culprits(mods: &Path, text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let Ok(rd) = std::fs::read_dir(mods) else { return out };
    let files: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar")).collect();
    if files.is_empty() {
        return out;
    }
    let mut ids: Option<HashMap<String, Vec<String>>> = None; // 모드 id → 파일 (필요할 때만 읽는다)
    for c in candidates(text) {
        let lower = c.to_lowercase();
        let hit: Option<(String, String)> = if lower.ends_with(".jar") {
            files.iter().find(|f| f.to_lowercase() == lower).map(|f| (f.clone(), "오류에 이 파일이 나와요".to_string()))
        } else if PROTECTED.contains(&lower.as_str()) {
            None
        } else {
            let map = ids.get_or_insert_with(|| {
                let mut m: HashMap<String, Vec<String>> = HashMap::new();
                for f in &files {
                    for id in jar_ids(&mods.join(f)) {
                        m.entry(id).or_default().push(f.clone());
                    }
                }
                m
            });
            map.get(&lower).and_then(|v| v.first()).map(|f| (f.clone(), format!("오류에 모드 '{c}'이(가) 나와요")))
        };
        if let Some(h) = hit {
            if !out.iter().any(|(o, _)| *o == h.0) {
                out.push(h);
            }
        }
    }
    out
}

// 첫 번째 원인만 (시험용)
#[cfg(test)]
pub fn find_culprit(mods: &Path, text: &str) -> Option<(String, String)> {
    find_culprits(mods, text).into_iter().next()
}

// 모드 파일을 끈다 (이름 끝에 .disabled)
pub fn disable(mods: &Path, file: &str) -> bool {
    if file.contains(['/', '\\']) {
        return false;
    }
    std::fs::rename(mods.join(file), mods.join(format!("{file}.disabled"))).is_ok()
}

// 이번에 켠 뒤 새로 생긴 가장 최근 crash-report 글 (없으면 빈 글)
pub fn newest_crash_report(dir: &Path, since: std::time::SystemTime) -> String {
    let Ok(rd) = std::fs::read_dir(dir.join("crash-reports")) else { return String::new() };
    let newest = rd.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).filter(|(t, _)| *t >= since).max_by_key(|(t, _)| *t);
    let Some((_, p)) = newest else { return String::new() };
    let Ok(f) = std::fs::File::open(p) else { return String::new() };
    let mut out = vec![];
    let _ = f.take(MAX_CRASH_BYTES).read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ids_in_loader_messages() {
        let fabric = "[main/ERROR]: Could not execute entrypoint stage 'main' due to errors, provided by 'sodium-extra'!\njava.lang.ClassNotFoundException: net.minecraft.client.Foo";
        assert_eq!(candidates(fabric), vec!["sodium-extra"]);
        let forge = "Failure message: Missing or unsupported mandatory dependencies:\n\tMod ID: 'sodium', Requested by: 'rubidium_extra', Expected range: '[0.5,)'";
        assert!(candidates(forge).contains(&"rubidium_extra".to_string()));
        let mixin = "Mixin apply for mod iris failed iris.mixins.json:Foo from mod iris -> net.minecraft.X";
        assert_eq!(candidates(mixin)[0], "iris");
    }

    #[test]
    fn color_codes_and_plain_requires() {
        let log = "Mod \u{FFFD}\u{FFFD}ecuriouslanterns\u{FFFD}\u{FFFD}r requires \u{FFFD}\u{FFFD}6radiantgear\u{FFFD}\u{FFFD}r \u{FFFD}\u{FFFD}o2.1.4 or above";
        assert_eq!(candidates(log)[0], "curiouslanterns");
        assert_eq!(candidates("Mod \u{A7}esimplybows\u{A7}r requires x")[0], "simplybows");
    }

    #[test]
    fn jar_names_only_from_error_lines() {
        let log = "[INFO]: Loading mod file sodium-1.jar\n[ERROR]: Exception in mods/bad-mod-2.jar while loading";
        assert_eq!(candidates(log), vec!["bad-mod-2.jar"]);
    }

    #[test]
    fn culprit_is_matched_to_files_and_loader_ids_are_skipped() {
        let d = std::env::temp_dir().join(format!("mlw-recover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("good.jar"), b"x").unwrap();
        std::fs::write(d.join("bad-mod-2.jar"), b"x").unwrap();
        assert_eq!(find_culprit(&d, "ERROR crash in mods/bad-mod-2.jar").unwrap().0, "bad-mod-2.jar");
        assert!(find_culprit(&d, "Mod 'Fabric Loader' (fabricloader) 0.14 requires x").is_none());
        assert!(disable(&d, "bad-mod-2.jar"));
        assert!(d.join("bad-mod-2.jar.disabled").exists());
        assert!(!disable(&d, "../x.jar"));
        let _ = std::fs::remove_dir_all(d);
    }
}
