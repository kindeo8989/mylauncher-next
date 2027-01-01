// 실행 전 모드 충돌 미리 경고 (H): 게임을 켜기 직전에 mods 폴더를 살펴 문제를 쉬운 말로 알려 준다. 막지는 않는다.
//  - 같은 모드 두 개 (modId가 같은 jar 2개 이상)
//  - 빠진 필수 모드 (Forge·NeoForge mods.toml의 필수 의존, Fabric depends, Quilt depends)
//  - 로더가 다른 jar · 마인크래프트 버전이 안 맞는 jar (E의 mods/check/compat.rs를 그대로 쓴다)
// jar 안 jar(META-INF/jarjar, META-INF/jars)에 든 모드도 "있는 것"으로 센다 (아니면 거짓 경고가 많이 난다).
// 한 번 읽은 jar는 크기·수정 시각과 함께 기억해 두고(mod-deps/<id>.json) 같으면 다시 열지 않는다.
use crate::core::{jsonfile, paths, version::compare_versions};
use crate::game::server::content;
use crate::mods::compat::{self, Budget};
use crate::mods::list::local_mod_name;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use std::path::Path;

const CACHE_VERSION: i64 = 8; // 7·8: standalone 포장 jar(jarjar 안쪽 모드)·mcmod.info만 있는 jar의 로더 판정이 바뀜
const MAX_INFO: u64 = 256 * 1024;
const MAX_NESTED: u64 = 16 * 1024 * 1024; // jar 안 jar 하나를 메모리로 읽는 상한
const MAX_NESTED_COUNT: usize = 200;
const MAX_IDS: usize = 2000; // 한 jar가 주는 modId·필수 의존 수 상한 (파일이 커도 같은 값을 계속 찾느라 느려지지 않게)
const MAX_JARS: usize = 1500;
// 모드가 아니라 게임·로더 자신이라 "없다"고 하지 않을 이름
const BUILTIN: [&str; 12] = ["minecraft", "forge", "neoforge", "fml", "javafml", "lowcodefml", "fabricloader", "fabric-loader", "quilt_loader", "quilt_base", "java", "mcp"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct JarInfo {
    pub main: Option<String>,    // 이 jar의 (첫) modId
    pub name: Option<String>,    // 보여 줄 이름
    pub version: Option<String>, // 버전 (모르면 없음)
    pub provides: Vec<String>,   // 이 jar가 주는 modId 전부 (jar 안 jar 포함)
    pub requires: Vec<String>,   // 꼭 있어야 하는 modId (게임·로더 자신은 뺀다)
    pub compat: Option<String>,  // 이 인스턴스와 맞지 않는 이유 (compat::check_jar)
    pub loader_issue: bool,      // compat이 로더 문제면 참, 버전 문제면 거짓
    pub fabric: bool,            // Fabric·Quilt 정보만 있는 jar (Forge에서 Connector로 켜는 경우를 알아보려고)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub kind: &'static str,        // duplicate | missing | loader | version
    pub key: String,               // 같은 문제를 알아보는 이름 (화면이 "다시 보지 않기"에 쓴다)
    pub title: String,             // 쉬운 말
    pub files: Vec<String>,        // 관련 파일 이름 (목록에 있는 것만)
    pub fix: Option<&'static str>, // trashOlder | trashUnfit | disable | enable | findMissing
    pub mod_id: Option<String>,
}

fn entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, max: u64) -> Option<Vec<u8>> {
    let e = zip.by_name(name).ok()?;
    if e.size() > max || e.compressed_size() > max {
        return None;
    }
    let mut out = vec![];
    e.take(max + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= max).then_some(out)
}

fn clean_id(id: &str) -> Option<String> {
    let id = id.trim().to_lowercase();
    crate::mods::meta::safe_mod_id(&id).then_some(id)
}

// mods.toml에서 `mods = [ { modId = "a", ... } ]` 처럼 표로 적은 모드 칸을 `[[mods]]` 칸으로 풀어 쓴다.
// (lowcodefml 모드들이 이렇게 적는다. 로더는 둘 다 읽는데 줄 단위로 읽는 우리 코드는 못 읽었다)
pub fn expand_inline_mods(text: &str) -> String {
    let start = crate::re!(r"^\s*mods\s*=\s*\[");
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let Some(m) = start.find(line) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        // 줄을 하나씩 이어 붙이며 읽던 자리에서 계속 읽는다 (줄마다 처음부터 다시 훑으면 줄 수의 제곱만큼 걸린다)
        let mut sc = InlineScan::default();
        let mut items = sc.feed(&line[m.end()..]);
        while items.is_none() && i < lines.len() {
            sc.feed("\n");
            items = sc.feed(lines[i]);
            i += 1;
        }
        match items {
            Some(items) => {
                for pairs in items {
                    out.push_str("[[mods]]\n");
                    for p in pairs {
                        out.push_str(&p);
                        out.push('\n');
                    }
                }
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

// `[` 뒤부터 짝이 맞는 `]`까지: { 키 = 값, ... } 칸마다 "키 = 값" 줄들. 글을 이어서 넣을 수 있다 (feed). 아직 안 닫혔으면 None.
#[derive(Default)]
struct InlineScan {
    items: Vec<Vec<String>>,
    pairs: Vec<String>,
    cur: String,
    quote: Option<char>,
    brace: bool,
    comment: bool,
    esc: bool, // 따옴표 안의 \ 바로 뒤 (다음 글자는 그대로 넣는다)
}

impl InlineScan {
    fn feed(&mut self, text: &str) -> Option<Vec<Vec<String>>> {
        for c in text.chars() {
            if self.comment {
                self.comment = c != '\n';
                continue;
            }
            if let Some(q) = self.quote {
                self.cur.push(c);
                if !std::mem::take(&mut self.esc) {
                    if c == '\\' && q == '"' {
                        self.esc = true;
                    } else if c == q {
                        self.quote = None;
                    }
                }
                continue;
            }
            match c {
                '"' | '\'' if self.brace => {
                    self.quote = Some(c);
                    self.cur.push(c);
                }
                '{' if !self.brace => {
                    self.brace = true;
                    self.cur.clear();
                }
                ',' | '}' if self.brace => {
                    if !self.cur.trim().is_empty() {
                        self.pairs.push(self.cur.trim().to_string());
                    }
                    self.cur.clear();
                    if c == '}' {
                        self.brace = false;
                        self.items.push(std::mem::take(&mut self.pairs));
                    }
                }
                ']' if !self.brace => return Some(std::mem::take(&mut self.items)),
                '#' if !self.brace => self.comment = true,
                _ if self.brace => self.cur.push(c),
                _ => {}
            }
        }
        None
    }
}

// mods.toml(Forge·NeoForge): [[mods]]의 modId 전부, 첫 모드의 version, 필수 의존 modId들
pub fn forge_toml(text: &str, neoforge: bool) -> (Vec<String>, Option<String>, Vec<String>) {
    let text = expand_inline_mods(&jsonfile::strip_bom(text).replace("\r\n", "\n"));
    let header = crate::re!(r"^\[\[?\s*([^\]]+?)\s*\]\]?\s*(?:#.*)?$");
    let pair = crate::re!(r#"^([A-Za-z0-9_.-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([A-Za-z0-9_.-]+))"#);
    let (mut ids, mut version, mut deps) = (vec![], None, vec![]);
    #[derive(Default)]
    struct Dep {
        id: Option<String>,
        mandatory: Option<bool>,
        kind: Option<String>,
        side: Option<String>,
    }
    let finish = |d: Option<Dep>, deps: &mut Vec<String>| {
        let Some(d) = d else { return };
        let Some(id) = d.id.as_deref().and_then(clean_id) else { return };
        let kind = d.kind.map(|k| k.to_lowercase());
        // NeoForge는 type이 없으면 필수, Forge는 mandatory=true 또는 type="required"일 때만
        let required = match (&kind, d.mandatory) {
            (Some(k), _) => k == "required",
            (None, Some(m)) => m,
            (None, None) => neoforge,
        };
        let server_only = d.side.is_some_and(|s| s.eq_ignore_ascii_case("server"));
        if required && !server_only && deps.len() < MAX_IDS && !deps.contains(&id) {
            deps.push(id);
        }
    };
    let mut table = "root";
    let mut first_mod = true;
    let mut dep: Option<Dep> = None;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(h) = header.captures(l) {
            finish(dep.take(), &mut deps);
            let name = h[1].to_string();
            table = if name == "mods" && l.starts_with("[[") {
                "mods"
            } else if name.starts_with("dependencies") && l.starts_with("[[") {
                dep = Some(Dep::default());
                "dep"
            } else {
                "other"
            };
            continue;
        }
        let Some(p) = pair.captures(l) else { continue };
        let v = p.get(2).or(p.get(3)).or(p.get(4)).map(|m| m.as_str().to_string()).unwrap_or_default();
        match (table, &p[1]) {
            ("mods", "modId") => {
                if let Some(id) = clean_id(&v) {
                    if ids.len() < MAX_IDS && !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            ("mods", "version") if first_mod => {
                version = Some(v);
                first_mod = false;
            }
            ("dep", "modId") => dep.as_mut().unwrap().id = Some(v),
            ("dep", "mandatory") => dep.as_mut().unwrap().mandatory = Some(v == "true"),
            ("dep", "type") => dep.as_mut().unwrap().kind = Some(v),
            ("dep", "side") => dep.as_mut().unwrap().side = Some(v),
            _ => {}
        }
    }
    finish(dep.take(), &mut deps);
    (ids, version, deps)
}

// fabric.mod.json: id·provides, version, depends의 키
pub fn fabric_json(v: &Value) -> (Vec<String>, Option<String>, Vec<String>) {
    let mut ids: Vec<String> = v["id"].as_str().and_then(clean_id).into_iter().collect();
    ids.extend(v["provides"].as_array().into_iter().flatten().filter_map(|p| p.as_str().and_then(clean_id)));
    let deps = v["depends"].as_object().map(|o| o.keys().filter_map(|k| clean_id(k)).collect()).unwrap_or_default();
    (ids, v["version"].as_str().map(String::from), deps)
}

// quilt.mod.json: quilt_loader.id·provides, version, depends (선택 의존은 뺀다)
pub fn quilt_json(v: &Value) -> (Vec<String>, Option<String>, Vec<String>) {
    let q = &v["quilt_loader"];
    let id_of = |x: &Value| x.as_str().or(x["id"].as_str()).and_then(clean_id);
    let mut ids: Vec<String> = q["id"].as_str().and_then(clean_id).into_iter().collect();
    ids.extend(q["provides"].as_array().into_iter().flatten().filter_map(id_of));
    let deps = q["depends"].as_array().into_iter().flatten().filter(|d| d["optional"] != true).filter_map(id_of).collect();
    (ids, q["version"].as_str().map(String::from), deps)
}

fn mcmod_ids(bytes: &[u8]) -> Vec<String> {
    let Some(v) = compat::loose_json(bytes) else {
        // JSON이 깨져 있어도(예: 따옴표 없는 값) Forge는 읽는다: modid 칸만 건져 낸다
        let text = String::from_utf8_lossy(bytes);
        return crate::re!(r#""modid"\s*:\s*"([^"]+)""#).captures_iter(&text).filter_map(|m| clean_id(&m[1])).collect();
    };
    let list = if v.is_array() { v.as_array() } else { v["modList"].as_array() };
    list.into_iter().flatten().filter_map(|m| m["modid"].as_str().and_then(clean_id)).collect()
}

fn manifest_version(zip: &mut zip::ZipArchive<impl Read + Seek>) -> Option<String> {
    let b = entry(zip, "META-INF/MANIFEST.MF", MAX_INFO)?;
    String::from_utf8_lossy(&b).lines().find_map(|l| l.strip_prefix("Implementation-Version:").map(|v| v.trim().to_string())).filter(|v| !v.is_empty())
}

// 어느 로더로 읽는지: Forge·NeoForge 정보가 둘 다 든 jar는 그 로더가 읽는 쪽을 본다
#[derive(Clone, Copy, PartialEq)]
enum Reader {
    Forge,
    NeoForge,
    LegacyForge, // 1.13 아래: mcmod.info만
    Fabric,
}

// zip 하나(jar 또는 jar 안 jar)를 읽어 info에 더한다. top이면 이름·버전·필수 의존도 적는다.
// budget: jar 안 jar를 열어 볼 수 있는 총 횟수·총 바이트 (안 jar 안에 또 안 jar를 겹쳐 두면 곱절로 늘어나는 것 방지)
fn read_zip<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, reader: Reader, depth: u8, top: bool, info: &mut JarInfo, budget: &mut Budget) {
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).to_string();
    let toml = |zip: &mut zip::ZipArchive<R>| match reader {
        Reader::LegacyForge => None,
        Reader::NeoForge => {
            entry(zip, "META-INF/neoforge.mods.toml", MAX_INFO).map(|b| forge_toml(&text(b), true)).or_else(|| entry(zip, "META-INF/mods.toml", MAX_INFO).map(|b| forge_toml(&text(b), false)))
        }
        _ => entry(zip, "META-INF/mods.toml", MAX_INFO).map(|b| forge_toml(&text(b), false)).or_else(|| entry(zip, "META-INF/neoforge.mods.toml", MAX_INFO).map(|b| forge_toml(&text(b), true))),
    };
    let has_fabric = zip.index_for_name("fabric.mod.json").is_some() || zip.index_for_name("quilt.mod.json").is_some();
    let forge_first = reader != Reader::Fabric;
    let from_toml = if forge_first { toml(zip) } else { None };
    if top {
        info.fabric = has_fabric && from_toml.is_none() && zip.index_for_name("META-INF/mods.toml").is_none() && zip.index_for_name("META-INF/neoforge.mods.toml").is_none();
    }
    // Essential: 작은 불러오기 jar가 게임 중에 진짜 Essential을 받아 켠다
    if zip.index_for_name("essential_container_marker.txt").is_some() && !info.provides.iter().any(|p| p == "essential") {
        info.provides.push("essential".into());
    }
    let parsed = if let Some(t) = from_toml {
        Some(t)
    } else if let Some(v) = entry(zip, "fabric.mod.json", MAX_INFO).and_then(|b| compat::loose_json(&b)) {
        Some(fabric_json(&v))
    } else if let Some(v) = entry(zip, "quilt.mod.json", MAX_INFO).and_then(|b| compat::loose_json(&b)) {
        Some(quilt_json(&v))
    } else {
        entry(zip, "mcmod.info", MAX_INFO).map(|b| (mcmod_ids(&b), None, vec![])).or_else(|| if forge_first { None } else { toml(zip) })
    };
    if let Some((ids, version, deps)) = parsed {
        if top {
            info.main = ids.first().cloned();
            let version = version.filter(|v| !v.contains("${") && !v.trim().is_empty()).or_else(|| manifest_version(zip));
            info.version = version.and_then(|v| crate::mods::meta::clean_text(&v, 40, false));
            info.requires = deps.into_iter().filter(|d| !BUILTIN.contains(&d.as_str())).collect();
        }
        for id in ids {
            if info.provides.len() < MAX_IDS && !info.provides.contains(&id) {
                info.provides.push(id);
            }
        }
    }
    if depth >= 2 {
        return;
    }
    let nested: Vec<String> =
        zip.file_names().filter(|n| (n.starts_with("META-INF/jarjar/") || n.starts_with("META-INF/jars/")) && n.to_lowercase().ends_with(".jar")).take(MAX_NESTED_COUNT).map(String::from).collect();
    for n in nested {
        if budget.count == 0 || budget.bytes == 0 {
            break;
        }
        budget.count -= 1;
        let Some(bytes) = compat::read_counted(zip, &n, MAX_NESTED.min(budget.bytes), budget) else { continue };
        if let Ok(mut inner) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) {
            read_zip(&mut inner, reader, depth + 1, false, info, budget);
        }
    }
}

fn reader_for(mc: &str, loader: &str) -> Reader {
    match loader {
        "neoforge" => Reader::NeoForge,
        "fabric" | "quilt" => Reader::Fabric,
        _ if compat::is_legacy_forge(loader, mc) => Reader::LegacyForge,
        _ => Reader::Forge,
    }
}

// jar 자신의 이름표. main(첫 modId)은 "같은 모드 두 개"를 찾는 것과 같고, ids에 jar 안 jar의 것은 넣지 않는다.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub main: String,
    pub ids: Vec<String>,
    pub version: Option<String>,
}

// 못 읽으면 None
pub fn own_info(jar: &Path, mc: &str, loader: &str) -> Option<Own> {
    let mut zip = std::fs::File::open(jar).ok().and_then(|f| zip::ZipArchive::new(f).ok())?;
    let mut info = JarInfo::default();
    // 깊이 2: jar 안 jar는 열지 않는다
    read_zip(&mut zip, reader_for(mc, loader), 2, true, &mut info, &mut Budget { count: 0, bytes: 0 });
    let (ids, version) = (info.provides, info.version);
    info.main.map(|main| Own { main, ids, version })
}

// (첫 modId, modId 전부)
pub fn own_ids(jar: &Path, mc: &str, loader: &str) -> Option<(String, Vec<String>)> {
    own_info(jar, mc, loader).map(|o| (o.main, o.ids))
}

pub fn read_jar(jar: &Path, mc: &str, loader: &str) -> JarInfo {
    try_read_jar(jar, mc, loader).unwrap_or_default()
}

// 다른 프로그램이 잠가서 지금 못 읽으면 None (정보가 없는 jar는 빈 JarInfo)
fn try_read_jar(jar: &Path, mc: &str, loader: &str) -> Option<JarInfo> {
    let mut info = JarInfo::default();
    let reader = reader_for(mc, loader);
    if let Some(mut zip) = crate::mods::meta::open_jar(jar).ok()? {
        read_zip(&mut zip, reader, 0, true, &mut info, &mut Budget::per_jar());
    }
    info.compat = compat::check_jar_with(jar, mc, loader, true);
    info.loader_issue = info.compat.as_deref().is_some_and(|c| c.contains("용 모드라서") || c.contains("바닐라"));
    // Forge·NeoForge가 따로 불러오는 jar (모드 정보 파일 대신 서비스로 켜진다: 여러 로더용 jar·Connector 등)
    let forge_side = matches!(reader, Reader::Forge | Reader::NeoForge);
    if forge_side && info.loader_issue && has_forge_service(jar) {
        info.compat = None;
        info.loader_issue = false;
    }
    Some(info)
}

const FORGE_SERVICES: [&str; 4] = [
    "META-INF/services/cpw.mods.modlauncher.api.ITransformationService",
    "META-INF/services/net.minecraftforge.forgespi.locating.IModLocator",
    "META-INF/services/net.neoforged.neoforgespi.locating.IModFileCandidateLocator",
    "META-INF/services/net.neoforged.neoforgespi.locating.IModLocator",
];

fn has_forge_service(jar: &Path) -> bool {
    std::fs::File::open(jar).ok().and_then(|f| zip::ZipArchive::new(f).ok()).is_some_and(|z| FORGE_SERVICES.iter().any(|s| z.index_for_name(s).is_some()))
}

fn mtime_ms(m: &std::fs::Metadata) -> f64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

// mods 폴더의 jar(켜 둔 것·꺼 둔 것) 정보. 기억해 둔 것이 같으면 다시 열지 않는다. env(버전·로더)가 바뀌면 처음부터.
pub fn scan(dir: &Path, cache: &Path, mc: &str, loader: &str) -> BTreeMap<String, JarInfo> {
    let env = format!("{mc}|{loader}");
    let old: Map<String, Value> =
        jsonfile::read_json_value(cache).filter(|v| v["version"] == CACHE_VERSION && v["env"] == env.as_str()).and_then(|v| v["entries"].as_object().cloned()).unwrap_or_default();
    let names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| local_mod_name(n).is_some())
        .take(MAX_JARS)
        .collect();
    let stats: Vec<(String, u64, f64)> = names.iter().filter_map(|n| std::fs::metadata(dir.join(n)).ok().map(|m| (n.clone(), m.len(), mtime_ms(&m)))).collect();
    let same = |n: &str, size: u64, mt: f64| -> Option<JarInfo> {
        old.get(n).filter(|o| o["size"].as_u64() == Some(size) && o["mtimeMs"].as_f64() == Some(mt)).and_then(|o| serde_json::from_value(o["info"].clone()).ok())
    };
    let todo: Vec<&(String, u64, f64)> = stats.iter().filter(|s| same(&s.0, s.1, s.2).is_none()).collect();
    let fresh = crate::core::system::par_map(&todo, |s| try_read_jar(&dir.join(&s.0), mc, loader));
    let mut fresh: BTreeMap<String, Option<JarInfo>> = todo.iter().map(|s| s.0.clone()).zip(fresh).collect();
    let changed = !fresh.is_empty() || old.keys().any(|k| !names.contains(k));
    let mut out = BTreeMap::new();
    let mut entries = Map::new();
    for (n, size, mt) in stats {
        let info = same(&n, size, mt).or_else(|| fresh.remove(&n).flatten());
        // 못 읽은 것은 기억하지 않는다 (다음에 다시 읽는다)
        if let Some(info) = &info {
            entries.insert(n.clone(), json!({ "size": size, "mtimeMs": mt, "info": info }));
        }
        out.insert(n, info.unwrap_or_default());
    }
    if changed {
        let _ = jsonfile::write_json(cache, &json!({ "version": CACHE_VERSION, "env": env, "entries": entries }), false);
    }
    out
}

fn shown(file: &str, i: &JarInfo) -> String {
    i.name.clone().or_else(|| i.main.clone()).unwrap_or_else(|| local_mod_name(file).map(|n| n.0).unwrap_or_else(|| file.to_string()))
}

// Sinytra Connector가 있으면 Forge·NeoForge에서도 Fabric 모드가 켜진다 (필요한 Fabric API는 Connector 쪽이 준다)
fn has_connector(jars: &BTreeMap<String, JarInfo>) -> bool {
    jars.iter().any(|(n, i)| !n.ends_with(".disabled") && i.provides.iter().any(|p| p == "connector" || p == "connectormod"))
}

// 켜 둔 jar 중 이 인스턴스와 맞지 않는 것 (로더·마인크래프트 버전). 맞는지 알 수 없는 것과 서버 목록 파일은 넣지 않는다.
fn unfit(jars: &BTreeMap<String, JarInfo>, server: &BTreeSet<String>) -> BTreeSet<String> {
    let connector = has_connector(jars);
    let bad = |n: &str, i: &JarInfo| i.compat.is_some() && !n.ends_with(".disabled") && !server.contains(n) && !(i.loader_issue && connector && i.fabric);
    jars.iter().filter(|(n, i)| bad(n, i)).map(|(n, _)| n.clone()).collect()
}

// 문제 찾기. server: RPG 서버 목록에 든 파일 (그 파일끼리의 문제는 서버 관리자가 맞춘 것이라 알리지 않는다)
pub fn find_problems(jars: &BTreeMap<String, JarInfo>, server: &BTreeSet<String>) -> Vec<Problem> {
    let enabled: Vec<(&String, &JarInfo)> = jars.iter().filter(|(n, _)| !n.ends_with(".disabled")).collect();
    let connector = has_connector(jars);
    let bad = unfit(jars, server);
    let fabric_ok = |f: &str| connector && jars.get(f).is_some_and(|i| i.fabric);
    let all_server = |files: &[String]| !server.is_empty() && files.iter().all(|f| server.contains(f));
    let mut out = vec![];
    // 같은 모드 두 개
    let mut by_id: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for (n, i) in &enabled {
        if let Some(m) = i.main.as_deref() {
            by_id.entry(m).or_default().push(n);
        }
    }
    for (id, files) in &by_id {
        if files.len() < 2 {
            continue;
        }
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        if all_server(&files) {
            continue;
        }
        let name = shown(&files[0], &jars[&files[0]]);
        let vers: Vec<String> = files.iter().map(|f| jars[f].version.clone().unwrap_or_else(|| f.clone())).collect();
        // 일부만 맞지 않으면 맞는 것을 남긴다 (그것이 옛 버전일 수도 있어서 "오래된 것을 빼면"이라고 하지 않는다)
        let mixed = files.iter().any(|f| bad.contains(f)) && !files.iter().all(|f| bad.contains(f));
        let (how, fix) = if mixed { ("이 인스턴스와 맞지 않는 것이 섞여 있어요. 맞는 것 하나만 남기면", "trashUnfit") } else { ("오래된 것을 빼면", "trashOlder") };
        out.push(Problem {
            kind: "duplicate",
            key: format!("duplicate:{id}"),
            title: format!("'{name}' 모드가 {}개 들어 있어요 ({}). {how} 튕기지 않아요.", files.len(), vers.join(", ")),
            files,
            fix: Some(fix),
            mod_id: Some(id.to_string()),
        });
    }
    // 빠진 필수 모드
    let have: BTreeSet<&str> = enabled.iter().flat_map(|(_, i)| i.provides.iter().map(String::as_str)).collect();
    let mut missing: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (n, i) in &enabled {
        for d in &i.requires {
            if !have.contains(d.as_str()) {
                missing.entry(d.as_str()).or_default().push(n.to_string());
            }
        }
    }
    for (dep, who) in missing {
        if all_server(&who) || who.iter().all(|f| fabric_ok(f)) {
            continue;
        }
        let names: Vec<String> = who.iter().take(3).map(|f| format!("'{}'", shown(f, &jars[f]))).collect();
        let more = if who.len() > 3 { format!(" 외 {}개", who.len() - 3) } else { String::new() };
        let off: Vec<String> = jars.iter().filter(|(n, i)| n.ends_with(".disabled") && i.provides.iter().any(|p| p == dep)).map(|(n, _)| n.clone()).collect();
        let (title, fix, files) = if off.is_empty() {
            (format!("{}{more} 모드에 필요한 '{dep}' 모드가 없어요.", names.join(", ")), "findMissing", who)
        } else {
            (format!("{}{more} 모드에 필요한 '{dep}' 모드가 꺼져 있어요.", names.join(", ")), "enable", [who, off].concat())
        };
        out.push(Problem { kind: "missing", key: format!("missing:{dep}"), title, files, fix: Some(fix), mod_id: Some(dep.to_string()) });
    }
    // 로더·버전이 안 맞는 jar
    for (n, i) in &enabled {
        let Some(why) = i.compat.as_ref().filter(|_| bad.contains(*n)) else { continue };
        let kind = if i.loader_issue { "loader" } else { "version" };
        out.push(Problem { kind, key: format!("{kind}:{n}"), title: format!("'{}': {why}", shown(n, i)), files: vec![n.to_string()], fix: Some("disable"), mod_id: i.main.clone() });
    }
    out
}

struct Target {
    dir: std::path::PathBuf,
    cache: std::path::PathBuf,
    mc: String,
    loader: String,
    server: BTreeSet<String>,
}

fn target(id: &str) -> Result<Target, String> {
    let inst = content::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if inst.loader == "vanilla" || crate::game::server::paper::is_plugin_loader(&inst.loader) {
        return Err("모드 로더가 있는 인스턴스만 살펴봐요.".into());
    }
    let managed = inst.managed.as_deref() == Some(crate::game::instance::MANAGED_RPG);
    let server = if managed { crate::mods::state::read_state(&content::dir_of(id)).into_iter().collect() } else { BTreeSet::new() };
    Ok(Target { dir: content::mods_dir(id), cache: paths::user_data().join("mod-deps").join(format!("{}.json", id.replace('.', "_"))), mc: inst.mc_version, loader: inst.loader, server })
}

// 인스턴스 mods 폴더의 jar 정보 (켜 둔 것·꺼 둔 것, 튕기는 모드 찾기가 의존을 읽는다)
pub fn jar_infos(id: &str) -> Result<BTreeMap<String, JarInfo>, String> {
    let t = target(id)?;
    Ok(scan(&t.dir, &t.cache, &t.mc, &t.loader))
}

fn check(id: &str) -> Result<(Vec<Problem>, BTreeMap<String, JarInfo>, Target), String> {
    let t = target(id)?;
    let jars = scan(&t.dir, &t.cache, &t.mc, &t.loader);
    Ok((find_problems(&jars, &t.server), jars, t))
}

// 설정 "실행 전 모드 확인"(modCheck, 인스턴스별로 바꿀 수 있음)이 켜져 있는지
fn enabled_for(id: &str) -> bool {
    let o = content::read(id).map(|i| i.settings).unwrap_or_default();
    crate::game::instance::effective_settings(&crate::game::settings::load(), &o)["modCheck"] != false
}

// 돌려주는 값: { ok, problems: [Problem], checked: jar 수, off }. 모드 로더가 없는 인스턴스·확인을 끈 인스턴스는 문제 없음으로.
#[tauri::command]
pub async fn mods_check_conflicts(id: String) -> Value {
    tauri::async_runtime::spawn_blocking(move || match enabled_for(&id).then(|| check(&id)) {
        None => json!({ "ok": true, "problems": [], "checked": 0, "off": true }),
        Some(Ok((p, jars, _))) => json!({ "ok": true, "problems": p, "checked": jars.len() }),
        Some(Err(_)) => json!({ "ok": true, "problems": [], "checked": 0 }),
    })
    .await
    .unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }))
}

// 같은 모드 여러 개 중 남길 것: 이 인스턴스와 맞지 않는 것(bad, unfit)은 빼고 그중 버전이 가장 높은 것 (버전을 모르면 가장 최근에 바뀐 파일). 모두 맞지 않으면 모두에서 고른다.
fn keep_newest(dir: &Path, files: &[String], jars: &BTreeMap<String, JarInfo>, bad: &BTreeSet<String>) -> Option<String> {
    let all_bad = files.iter().all(|f| bad.contains(f));
    let mt = |f: &str| std::fs::metadata(dir.join(f)).ok().map(|m| mtime_ms(&m)).unwrap_or(0.0);
    files
        .iter()
        .filter(|f| all_bad || !bad.contains(*f))
        .max_by(|a, b| {
            let by_ver = match (&jars[*a].version, &jars[*b].version) {
                (Some(x), Some(y)) => compare_versions(x, y),
                _ => std::cmp::Ordering::Equal,
            };
            by_ver.then_with(|| mt(a).partial_cmp(&mt(b)).unwrap_or(std::cmp::Ordering::Equal))
        })
        .cloned()
}

// 돌려주는 값: (알릴 말, mods에서 빠지거나 꺼진 파일)
fn fix_one(id: &str, key: &str) -> Result<(String, Vec<String>), String> {
    if let Some(why) = content::blocked(id) {
        return Err(why);
    }
    let (problems, jars, t) = check(id)?;
    // 화면에서 온 key는 지금 다시 찾은 문제 목록에 있을 때만 쓴다 (파일 이름도 그 목록의 것만)
    let p = problems.into_iter().find(|p| p.key == key).ok_or("이미 고쳐졌거나 찾지 못한 문제예요. 다시 확인해 주세요.")?;
    let dir = &t.dir;
    match p.fix {
        Some("trashOlder" | "trashUnfit") => {
            let keep = keep_newest(dir, &p.files, &jars, &unfit(&jars, &t.server)).ok_or("남길 파일을 고르지 못했어요.")?;
            let gone: Vec<String> = p.files.into_iter().filter(|f| *f != keep).collect();
            for f in &gone {
                crate::core::system::move_to_trash(&dir.join(f))?;
            }
            Ok((format!("'{keep}'만 남기고 나머지는 휴지통으로 옮겼어요."), gone))
        }
        Some("disable") => {
            let f = &p.files[0];
            let off = format!("{f}.disabled");
            if dir.join(&off).exists() {
                crate::core::system::move_to_trash(&dir.join(&off))?; // 예전에 꺼 둔 같은 파일은 휴지통으로
            }
            std::fs::rename(dir.join(f), dir.join(&off)).map_err(|e| format!("끄지 못했어요. ({e})"))?;
            Ok((format!("'{f}'을(를) 꺼 두었어요."), vec![f.clone()]))
        }
        Some("enable") => {
            let f = p.files.iter().find(|f| f.ends_with(".disabled")).ok_or("켤 파일을 찾지 못했어요.")?;
            let on = f.trim_end_matches(".disabled");
            if dir.join(on).exists() {
                return Err("같은 이름의 파일이 이미 있어요.".into());
            }
            std::fs::rename(dir.join(f), dir.join(on)).map_err(|e| format!("켜지 못했어요. ({e})"))?;
            Ok((format!("'{on}'을(를) 켰어요."), vec![]))
        }
        _ => Err("이 문제는 직접 고쳐야 해요.".into()),
    }
}

// 고치기: key는 mods_check_conflicts가 돌려준 문제의 key. 돌려주는 값: { ok, message, gone: [빠지거나 꺼진 파일] } 또는 { ok: false, error }
#[tauri::command]
pub async fn mods_fix_conflict(id: String, key: String) -> Value {
    let _lock = match content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    crate::game::timemachine::auto(&id, "모드 문제 고치기 전").await;
    tauri::async_runtime::spawn_blocking(move || match fix_one(&id, &key) {
        Ok((m, gone)) => json!({ "ok": true, "message": m, "gone": gone }),
        Err(e) => json!({ "ok": false, "error": e }),
    })
    .await
    .unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn forge_mod(id: &str, ver: &str, deps: &str) -> String {
        format!("modLoader=\"javafml\"\nloaderVersion=\"[47,)\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"{id}\"\nversion=\"{ver}\"\ndisplayName=\"{id} mod\"\n[[dependencies.{id}]]\nmodId=\"minecraft\"\nmandatory=true\nversionRange=\"[1.20.1,1.21)\"\nside=\"BOTH\"\n{deps}")
    }

    fn temp(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-conflicts-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // 이 PC의 실제 인스턴스로 읽기만 한다 (기억 파일은 임시 폴더에): cargo test live_conflicts -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_conflicts() {
        let root = std::env::var("MLW_GAME_ROOT").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        let tmp = temp("live");
        for inst in crate::game::instance::list() {
            let Ok(mut t) = target(&inst.id) else { continue };
            t.cache = tmp.join(format!("{}.json", inst.id));
            let start = std::time::Instant::now();
            let jars = scan(&t.dir, &t.cache, &t.mc, &t.loader);
            let first = start.elapsed();
            let start = std::time::Instant::now();
            let _ = scan(&t.dir, &t.cache, &t.mc, &t.loader);
            let p = find_problems(&jars, &t.server);
            println!("== {} ({} {} · jar {}) 처음 {:?} · 두 번째 {:?} · 문제 {}", inst.name, t.loader, t.mc, jars.len(), first, start.elapsed(), p.len());
            for x in p.iter().take(12) {
                println!("   [{}] {}", x.kind, x.title);
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_inline_mods_table() {
        let t = "modLoader = 'lowcodefml'\nmods = [\n\t{ modId = 'mr_a', version = '1.2', displayName = 'A, with comma ] and brace }', description = \"x\\\"y\" },\n\t{ modId = 'mr_b' }\n]\nissueTrackerURL = 'u'\n";
        let (ids, version, _) = forge_toml(t, false);
        assert_eq!(ids, vec!["mr_a", "mr_b"]);
        assert_eq!(version.as_deref(), Some("1.2"));
        let one = forge_toml("mods = [ { modId = 'solo', version = '3' } ]\n[[dependencies.solo]]\nmodId='dep1'\nmandatory=true\n", false);
        assert_eq!((one.0, one.2), (vec!["solo".to_string()], vec!["dep1".to_string()]));
        // 닫히지 않은 표는 건드리지 않고 넘어간다
        assert!(forge_toml("mods = [\n { modId = 'x'", false).0.is_empty());
        let meta = crate::mods::meta::parse_mods_toml("mods = [\n { modId = 'm', displayName = 'Nice Name', version = '1' }\n]\n");
        assert_eq!(meta.get("name").map(String::as_str), Some("Nice Name"));
    }

    // 깨진 안쪽 jar도 푼 만큼 몫에서 빠져서, 뒤의 것을 끝없이 풀지 않는다
    #[test]
    fn broken_nested_jars_use_up_the_budget() {
        let inner = zip_bytes(&[("fabric.mod.json", br#"{"id":"last"}"#)]);
        let body = vec![7u8; 100_000];
        let mut b = zip_bytes(&[("META-INF/jars/a.jar", &body), ("META-INF/jars/b.jar", &body), ("META-INF/jars/c.jar", &inner)]);
        let heads: Vec<usize> = b.windows(4).enumerate().filter(|(_, w)| *w == b"PK\x01\x02").map(|(i, _)| i).take(2).collect();
        for at in heads {
            b[at + 16] ^= 0xff; // CRC를 틀리게
        }
        let run = |bytes: u64| {
            let (mut info, mut budget) = (JarInfo::default(), Budget { count: 400, bytes });
            read_zip(&mut zip::ZipArchive::new(std::io::Cursor::new(b.clone())).unwrap(), Reader::Fabric, 0, true, &mut info, &mut budget);
            (info.provides, budget.bytes)
        };
        assert_eq!(run(200_000), (vec![], 0));
        assert_eq!(run(1_000_000), (vec!["last".to_string()], 800_000 - inner.len() as u64));
    }

    #[test]
    fn long_inline_table_is_linear() {
        // 줄이 아주 많은 표 (줄마다 처음부터 다시 훑으면 몇 분 걸린다)
        let mut t = String::from("mods = [\n");
        for i in 0..60_000 {
            t.push_str(&format!("{{ modId = 'm{i}' }},\n"));
        }
        t.push_str("]\n");
        let start = std::time::Instant::now();
        let out = expand_inline_mods(&t);
        assert!(start.elapsed().as_secs() < 5);
        assert_eq!(out.matches("[[mods]]").count(), 60_000);
        // 닫히지 않은 채 끝나도 오래 걸리지 않고, 앞 줄만 남는다 (예전과 같은 동작)
        let open = t.replace("]\n", "");
        assert_eq!(expand_inline_mods(&open).trim(), "mods = [");
    }

    #[test]
    fn broken_mcmod_info_still_gives_modid() {
        let b = b"[\n{\n \"modid\": \"switchbow\",\n \"name\": \"S\",\n \"dependencies\": [mod_minecraftForge]\n}\n]";
        assert_eq!(mcmod_ids(b), vec!["switchbow"]);
    }

    #[test]
    fn reads_json_with_raw_newlines() {
        let v = compat::loose_json(b"\xef\xbb\xbf{\"id\":\"betterend\",\"description\":\"a\nb\tc\"}").unwrap();
        assert_eq!(fabric_json(&v).0, vec!["betterend".to_string()]);
    }

    #[test]
    fn toml_required_deps() {
        let t = forge_mod("addon", "1.0", "[[dependencies.addon]]\nmodId=\"create\"\nmandatory=true\nside=\"BOTH\"\n[[dependencies.addon]]\nmodId=\"jei\"\nmandatory=false\n[[dependencies.addon]]\nmodId=\"serveronly\"\nmandatory=true\nside=\"SERVER\"\n[[dependencies.addon]]\nmodId=\"newstyle\"\ntype=\"required\"\n[[dependencies.addon]]\nmodId=\"opt\"\ntype=\"optional\"\n");
        let (ids, ver, deps) = forge_toml(&t, false);
        assert_eq!(ids, ["addon"]);
        assert_eq!(ver.as_deref(), Some("1.0"));
        assert_eq!(deps, ["minecraft", "create", "newstyle"]);
        // NeoForge는 type이 없으면 필수
        let (_, _, deps) = forge_toml("[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\nmodId=\"b\"\n", true);
        assert_eq!(deps, ["b"]);
        let (_, _, deps) = forge_toml("[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\nmodId=\"b\"\n", false);
        assert!(deps.is_empty());
    }

    #[test]
    fn fabric_and_quilt() {
        let (ids, _, deps) = fabric_json(&json!({ "id": "fabric-api", "provides": ["fabric"], "depends": { "fabricloader": ">=0.14", "minecraft": "1.20.1", "cloth-config": "*" } }));
        assert_eq!(ids, ["fabric-api", "fabric"]);
        assert_eq!(deps.len(), 3);
        let (ids, _, deps) = quilt_json(&json!({ "quilt_loader": { "id": "q", "provides": [{ "id": "qq" }], "depends": ["quilt_loader", { "id": "need" }, { "id": "maybe", "optional": true }] } }));
        assert_eq!(ids, ["q", "qq"]);
        assert_eq!(deps, ["quilt_loader", "need"]);
    }

    #[test]
    fn finds_problems_in_folder() {
        let d = temp("scan");
        let w = |n: &str, b: Vec<u8>| std::fs::write(d.join(n), b).unwrap();
        // 같은 모드 두 개
        w("jei-15.2.0.jar", zip_bytes(&[("META-INF/mods.toml", forge_mod("jei", "15.2.0", "").as_bytes())]));
        w("jei-15.3.0.jar", zip_bytes(&[("META-INF/mods.toml", forge_mod("jei", "15.3.0", "").as_bytes())]));
        // 필수 의존 없음 (create), 선택 의존만 없음 (경고 안 남)
        let addon = forge_mod("addon", "1.0", "[[dependencies.addon]]\nmodId=\"create\"\nmandatory=true\n[[dependencies.addon]]\nmodId=\"optional_one\"\nmandatory=false\n");
        w("addon.jar", zip_bytes(&[("META-INF/mods.toml", addon.as_bytes())]));
        // jar 안 jar로 들어 있는 의존 (경고 안 남)
        let inner = zip_bytes(&[("META-INF/mods.toml", forge_mod("bundled", "1.0", "").as_bytes())]);
        let needs_bundled = forge_mod("host", "1.0", "[[dependencies.host]]\nmodId=\"bundled\"\nmandatory=true\n");
        w("host.jar", zip_bytes(&[("META-INF/mods.toml", needs_bundled.as_bytes()), ("META-INF/jarjar/bundled-1.0.jar", &inner)]));
        // Fabric jar in Forge 인스턴스
        w("sodium-fabric.jar", zip_bytes(&[("fabric.mod.json", br#"{"id":"sodium","version":"0.5","depends":{"minecraft":"1.20.1"}}"#)]));
        // 꺼 둔 jar에 든 의존
        let needs_off = forge_mod("user", "1.0", "[[dependencies.user]]\nmodId=\"offlib\"\nmandatory=true\n");
        w("user.jar", zip_bytes(&[("META-INF/mods.toml", needs_off.as_bytes())]));
        w("offlib.jar.disabled", zip_bytes(&[("META-INF/mods.toml", forge_mod("offlib", "1.0", "").as_bytes())]));

        let cache = d.join("cache.json");
        let jars = scan(&d, &cache, "1.20.1", "forge");
        assert!(cache.is_file());
        let p = find_problems(&jars, &BTreeSet::new());
        let keys: Vec<&str> = p.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["duplicate:jei", "missing:create", "missing:offlib", "loader:sodium-fabric.jar"], "{p:#?}");
        assert_eq!(p[2].fix, Some("enable"));
        assert!(p[0].title.contains("15.2.0, 15.3.0"));
        // 두 번째는 기억해 둔 것으로 같은 결과
        assert_eq!(scan(&d, &cache, "1.20.1", "forge"), jars);
        // 남길 것은 버전이 높은 쪽
        assert_eq!(keep_newest(&d, &p[0].files, &jars, &BTreeSet::new()).as_deref(), Some("jei-15.3.0.jar"));
        // "+마인크래프트 버전"이 붙어도 높은 쪽 (옛 파일을 나중에 넣었어도). "+" 뒤만 다르면 나중에 바뀐 파일
        let pick = |files: [(&str, &str); 2]| {
            let mut jars = BTreeMap::new();
            for (i, (f, v)) in files.iter().enumerate() {
                std::fs::write(d.join(f), b"x").unwrap();
                let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + i as u64 * 60);
                std::fs::File::options().write(true).open(d.join(f)).unwrap().set_modified(t).unwrap();
                jars.insert(f.to_string(), JarInfo { version: Some(v.to_string()), ..Default::default() });
            }
            keep_newest(&d, &files.map(|(f, _)| f.to_string()), &jars, &BTreeSet::new()).unwrap()
        };
        assert_eq!(pick([("m-new.jar", "0.5.10+1.20.1"), ("m-old.jar", "0.5.3+1.20.1")]), "m-new.jar");
        assert_eq!(pick([("m-b.jar", "0.5.3+1.20.4"), ("m-a.jar", "0.5.3+1.20.1")]), "m-a.jar");
        // 서버 목록 파일끼리의 중복은 알리지 않는다
        let server: BTreeSet<String> = ["jei-15.2.0.jar".to_string(), "jei-15.3.0.jar".to_string()].into();
        assert!(!find_problems(&jars, &server).iter().any(|p| p.kind == "duplicate"));
        let _ = std::fs::remove_dir_all(&d);
    }

    // 필요한 모드의 jar가 잠겨 있던 때의 "없어요" 경고가 잠금이 풀린 뒤에도 남지 않는다
    #[test]
    fn locked_jar_is_not_remembered_as_empty() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = temp("locked");
        let addon = forge_mod("addon", "1.0", "[[dependencies.addon]]\nmodId=\"create\"\nmandatory=true\n");
        std::fs::write(d.join("addon.jar"), zip_bytes(&[("META-INF/mods.toml", addon.as_bytes())])).unwrap();
        std::fs::write(d.join("create.jar"), zip_bytes(&[("META-INF/mods.toml", forge_mod("create", "1.0", "").as_bytes())])).unwrap();
        let problems = || find_problems(&scan(&d, &d.join("cache.json"), "1.20.1", "forge"), &BTreeSet::new()).len();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(d.join("create.jar")).unwrap();
        assert_eq!(problems(), 1);
        drop(held);
        assert_eq!(problems(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    // 같은 모드 두 개 중 버전 번호가 높은 쪽이 이 인스턴스와 맞지 않으면 맞는 쪽을 남긴다
    #[test]
    fn duplicates_keep_the_one_that_fits() {
        let d = temp("fits");
        let forge = |ver: &str, range: &str| ("META-INF/mods.toml", forge_mod("jei", ver, "").replace("[1.20.1,1.21)", range));
        let fabric = |ver: &str| ("fabric.mod.json", format!(r#"{{"id":"jei","version":"{ver}","depends":{{"minecraft":"1.20.1"}}}}"#));
        let no_range = ("META-INF/mods.toml", "[[mods]]\nmodId=\"jei\"\nversion=\"19.0\"\n".to_string());
        // 폴더에 이 파일들만 두고, 마인크래프트 1.20.1 Forge에서 남길 파일과 알림 글·고치기 이름
        let pick = |files: &[(&str, &(&str, String))]| {
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            for (n, (info, text)) in files {
                std::fs::write(d.join(n), zip_bytes(&[(info, text.as_bytes())])).unwrap();
            }
            let jars = scan(&d, &d.join("cache.json"), "1.20.1", "forge");
            let p = find_problems(&jars, &BTreeSet::new()).into_iter().find(|p| p.key == "duplicate:jei").unwrap();
            (keep_newest(&d, &p.files, &jars, &unfit(&jars, &BTreeSet::new())).unwrap(), p.title, p.fix.unwrap())
        };
        let ok = forge("15.3.0", "[1.20.1,1.21)");
        let old = forge("15.2.0", "[1.20.1,1.21)");
        let other_mc = forge("19.0", "[1.21.1,1.22)");
        let fabric = fabric("16.0");
        // 다른 마인크래프트 버전용·다른 로더용이 번호는 더 높다
        let (keep, title, fix) = pick(&[("a.jar", &ok), ("b.jar", &other_mc)]);
        assert_eq!((keep.as_str(), fix), ("a.jar", "trashUnfit"));
        assert!(title.contains("맞지 않는") && !title.contains("오래된"), "{title}");
        assert_eq!(pick(&[("a.jar", &ok), ("b.jar", &fabric)]).0, "a.jar");
        // 맞는 것이 여러 개면 그중 새것
        assert_eq!(pick(&[("a.jar", &old), ("b.jar", &ok), ("c.jar", &other_mc)]).0, "b.jar");
        // 맞는지 알 수 없는 것(마인크래프트 버전을 적지 않음)은 탓하지 않는다, 모두 맞거나 모두 안 맞으면 예전처럼 새것
        for (files, keep) in [([("a.jar", &ok), ("b.jar", &no_range)], "b.jar"), ([("a.jar", &old), ("b.jar", &ok)], "b.jar"), ([("a.jar", &fabric), ("b.jar", &other_mc)], "b.jar")] {
            let got = pick(&files);
            assert_eq!((got.0.as_str(), got.2), (keep, "trashOlder"));
            assert!(got.1.contains("오래된 것을 빼면"));
        }
        // Connector가 있으면 Fabric용도 켜지므로 새것을 남긴다
        let connector = ("META-INF/mods.toml", forge_mod("connectormod", "1.0", ""));
        assert_eq!(pick(&[("a.jar", &ok), ("b.jar", &fabric), ("connector.jar", &connector)]).0, "b.jar");
        let _ = std::fs::remove_dir_all(&d);
    }
}
