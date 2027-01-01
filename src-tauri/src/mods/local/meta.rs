// 모드 jar 안의 이름·설명·제작자·라이선스·링크·로고를 읽어 모드 화면에 보여 준다 (기존 game/mod-meta.js).
// jar는 남이 만든 파일이라 조심해서 읽는다: 풀 크기에 상한을 두고, 깨진 jar는 그 모드만 건너뛴다.
// 로고는 작은(최대 64px) PNG로 다시 만들어서 보낸다 (원본을 화면에 보내지 않는다).
use crate::core::{jsonfile, paths};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;

const MODS_TOML: &str = "META-INF/mods.toml";
const MAX_TOML_BYTES: u64 = 256 * 1024;
pub(in crate::mods) const MAX_LOGO_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LOGO_PIXELS: u32 = 4096;
const MAX_ICON_DATA_URL: usize = 60_000;
const MAX_JARS: usize = 1000;
const MAX_URL: usize = 300;
const CACHE_VERSION: i64 = 8; // 6: modId를 더함 (두 인스턴스 비교·바뀐 점 정리), 7: 줄바꿈이 든 모드 정보도 읽음, 8: 한 줄 표로 적은 mods 칸도 읽음
const NEOFORGE_TOML: &str = "META-INF/neoforge.mods.toml";
const MAX_JSON_BYTES: u64 = 256 * 1024;
const ICON_SIZE: u32 = 64;

static LAST_URLS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn last_url(file: &str) -> Option<String> {
    LAST_URLS.lock().unwrap().as_ref()?.get(file).cloned()
}

// "..." 또는 '...' 한 줄 문자열의 값
fn parse_quoted(t: &str) -> Option<String> {
    let mut chars = t.chars();
    let q = chars.next()?;
    if q == '\'' {
        let rest = &t[1..];
        return rest.find('\'').map(|e| rest[..e].to_string());
    }
    let mut out = String::new();
    let mut it = t[1..].chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => return Some(out),
            '\\' => match it.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'u' => {
                    let h: String = (0..4).filter_map(|_| it.next()).collect();
                    out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

// TOML 전체는 읽지 않고 필요한 문자열만: 첫 [[mods]]의 displayName·description·logoFile·authors, 맨 위의 authors·license 등.
pub fn parse_mods_toml(text: &str) -> HashMap<&'static str, String> {
    let text = crate::mods::conflicts::expand_inline_mods(&jsonfile::strip_bom(text).replace("\r\n", "\n"));
    let lines: Vec<&str> = text.split('\n').collect();
    let mut root: HashMap<String, String> = HashMap::new();
    let mut mods: Option<HashMap<String, String>> = None;
    let mut table = "root";
    // 머리글 뒤에 주석이 붙은 파일도 있다: [[mods]] #mandatory
    let header = crate::re!(r"^\[\[?\s*([^\]]+?)\s*\]\]?\s*(?:#.*)?$");
    let pair = crate::re!(r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$");
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        i += 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(h) = header.captures(line) {
            table = if &h[1] == "mods" && line.starts_with("[[") && mods.is_none() { "mods" } else { "other" };
            if table == "mods" {
                mods = Some(HashMap::new());
            }
            continue;
        }
        let Some(p) = pair.captures(line) else { continue };
        let key = p[1].to_string();
        let value = p[2].trim().to_string();
        let parsed = if value.starts_with("'''") || value.starts_with("\"\"\"") {
            let delim = &value[..3];
            let mut body = value[3..].to_string();
            let mut closed = body.find(delim);
            while closed.is_none() && i < lines.len() {
                body.push('\n');
                // 새로 붙인 줄만 찾는다 (줄마다 처음부터 다시 훑으면 줄 수의 제곱만큼 걸린다)
                closed = lines[i].find(delim).map(|c| body.len() + c);
                body.push_str(lines[i]);
                i += 1;
            }
            closed.map(|c| body[..c].strip_prefix('\n').unwrap_or(&body[..c]).to_string())
        } else if value.starts_with('"') || value.starts_with('\'') {
            parse_quoted(&value)
        } else {
            None
        };
        let Some(v) = parsed else { continue };
        match table {
            "mods" => {
                mods.as_mut().unwrap().insert(key, v);
            }
            "root" => {
                root.insert(key, v);
            }
            _ => {}
        }
    }
    let m = mods.unwrap_or_default();
    let pick = |a: Option<&String>, b: Option<&String>| a.or(b).cloned();
    let mut out = HashMap::new();
    for (k, v) in [
        ("modId", m.get("modId").cloned()),
        ("name", m.get("displayName").cloned()),
        ("version", m.get("version").cloned()),
        ("description", m.get("description").cloned()),
        ("authors", pick(m.get("authors"), root.get("authors"))),
        ("logoFile", pick(m.get("logoFile"), root.get("logoFile"))),
        ("license", pick(root.get("license"), m.get("license"))),
        ("url", pick(m.get("displayURL"), root.get("displayURL"))),
    ] {
        if let Some(v) = v {
            out.insert(k, v);
        }
    }
    out
}

fn is_cjk(c: char) -> bool {
    let c = c as u32;
    (0xac00..=0xd7af).contains(&c) || (0x3040..=0x30ff).contains(&c) || (0x4e00..=0x9fff).contains(&c)
}

// 한글이 "ë©ì´í"처럼 두 번 인코딩돼 들어 있는 jar가 있어서, 되돌렸을 때 한글·한자·가나가 나오면 되돌린 글을 쓴다.
fn fix_double_encoded(t: &str) -> String {
    if t.chars().any(|c| c as u32 > 0xff) || !t.chars().any(|c| c as u32 >= 0x80) {
        return t.to_string();
    }
    let bytes: Vec<u8> = t.chars().map(|c| c as u8).collect();
    match String::from_utf8(bytes) {
        Ok(f) if f.chars().any(is_cjk) => f,
        _ => t.to_string(),
    }
}

// 화면에 보여 줄 글로 다듬는다: 제어 문자·앞뒤 공백을 없애고, 줄바꿈은 두 줄까지만, 길이를 자른다. 비면 None.
pub fn clean_text(v: &str, max: usize, keep_lines: bool) -> Option<String> {
    let t = fix_double_encoded(v).replace("\r\n", "\n").replace('\r', "\n");
    let t: String = t
        .chars()
        .filter(|c| {
            let n = *c as u32;
            !(n <= 8 || (0x0b..=0x1f).contains(&n) || n == 0x7f)
        })
        .collect();
    let t = if keep_lines {
        let joined = t.split('\n').map(|l| l.trim()).collect::<Vec<_>>().join("\n");
        crate::re!(r"\n{3,}").replace_all(&joined, "\n\n").to_string()
    } else {
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let t = t.trim();
    if t.is_empty() || t.contains("${") {
        return None;
    }
    let n = t.chars().count();
    Some(if n > max { format!("{}…", t.chars().take(max - 1).collect::<String>()) } else { t.to_string() })
}

// 눌러서 열 링크: https만, 로그인 정보가 든 주소와 너무 긴 주소는 안 된다.
pub fn safe_https_url(v: &str) -> Option<String> {
    if v.len() > MAX_URL {
        return None;
    }
    let u = url::Url::parse(v.trim()).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.host_str().unwrap_or("").is_empty() {
        return None;
    }
    let s = u.to_string();
    // 내 컴퓨터·공유기 같은 내부 주소와 이상한 포트는 소개 글 링크와 같은 검사로 버린다 (처음 보는 사이트는 열 때 한 번 묻는다)
    (s.len() <= MAX_URL && crate::packs::web_link_trust(&s).is_some()).then_some(s)
}

fn safe_logo_path(v: &str) -> Option<String> {
    if v.len() > 200 {
        return None;
    }
    let name = v.trim_start_matches('/');
    if name.is_empty() || name.contains('\\') || name.split('/').any(|p| p.is_empty() || p == ".." || p == ".") {
        return None;
    }
    name.to_lowercase().ends_with(".png").then(|| name.to_string())
}

pub(in crate::mods) fn read_entry<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str, max: u64) -> Option<Vec<u8>> {
    let entry = zip.by_name(name).ok()?;
    if entry.size() > max || entry.compressed_size() > max {
        return None;
    }
    let mut out = vec![];
    entry.take(max + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= max).then_some(out)
}

// 로고 PNG를 최대 64px의 작은 PNG data URL로 만든다.
pub(in crate::mods) fn to_icon(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 24 || &bytes[..4] != b"\x89PNG" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let (w, h) = (u32::from_be_bytes(bytes[16..20].try_into().ok()?), u32::from_be_bytes(bytes[20..24].try_into().ok()?));
    if w == 0 || h == 0 || w > MAX_LOGO_PIXELS || h > MAX_LOGO_PIXELS {
        return None;
    }
    let img = crate::core::img::open_bytes(bytes, Some(image::ImageFormat::Png), crate::core::img::ICON)?;
    let img = if w.max(h) > ICON_SIZE { img.resize(ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Lanczos3) } else { img };
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner()));
    (url.len() <= MAX_ICON_DATA_URL).then_some(url)
}

// Fabric(fabric.mod.json)·Quilt(quilt.mod.json)의 정보에서 필요한 글만 꺼낸다: (이름, 버전, 설명, 제작자, 라이선스, 링크, 아이콘 경로)
pub fn parse_mod_json(v: &Value) -> HashMap<&'static str, String> {
    // Quilt는 quilt_loader 안에 들어 있다
    let q = &v["quilt_loader"];
    let meta = if q.is_object() { &q["metadata"] } else { v };
    let mut out = HashMap::new();
    let mut put = |k: &'static str, val: Option<String>| {
        if let Some(x) = val.filter(|x| !x.is_empty()) {
            out.insert(k, x);
        }
    };
    let text = |x: &Value| x.as_str().map(String::from);
    put("modId", text(&v["id"]).or(text(&q["id"])));
    put("name", text(&meta["name"]));
    put("version", text(&v["version"]).or(text(&q["version"])));
    put("description", text(&meta["description"]));
    // 제작자: ["이름", {"name": "이름"}] 또는 Quilt의 { "이름": "역할" }
    let authors: Vec<String> = match &meta["authors"] {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().or(x["name"].as_str()).map(String::from)).collect(),
        _ => meta["contributors"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default(),
    };
    put("authors", (!authors.is_empty()).then(|| authors.join(", ")));
    put("license", text(&meta["license"]).or(meta["license"][0].as_str().map(String::from)));
    put("url", text(&meta["contact"]["homepage"]));
    // 아이콘: "경로" 또는 { "크기": "경로" } (가장 큰 것)
    let icon = match &meta["icon"] {
        Value::String(p) => Some(p.clone()),
        Value::Object(o) => o.iter().max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0)).and_then(|(_, p)| p.as_str().map(String::from)),
        _ => None,
    };
    put("logoFile", icon);
    out
}

// 옛 Forge(1.12.2 이하)의 mcmod.info: [{…}] 또는 { "modList": [{…}] }. 글 안에 줄바꿈이 그대로 든 파일이 많아 빈칸으로 바꿔 읽는다.
pub fn parse_mcmod_info(bytes: &[u8]) -> HashMap<&'static str, String> {
    let text: String = String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let m = if v.is_array() { &v[0] } else { &v["modList"][0] };
    let mut out = HashMap::new();
    let mut put = |k: &'static str, val: Option<String>| {
        // ${version}처럼 채워지지 않은 자리는 버린다
        if let Some(x) = val.filter(|x| !x.trim().is_empty() && !x.contains("${") && !x.starts_with('@')) {
            out.insert(k, x);
        }
    };
    let t = |k: &str| m[k].as_str().map(String::from);
    put("modId", t("modid"));
    put("name", t("name"));
    put("version", t("version"));
    put("description", t("description"));
    let authors: Vec<&str> = ["authorList", "authors"].iter().find_map(|k| m[*k].as_array()).into_iter().flatten().filter_map(|a| a.as_str()).collect();
    put("authors", (!authors.is_empty()).then(|| authors.join(", ")));
    put("logoFile", t("logoFile"));
    put("url", t("url"));
    out
}

// 플러그인(Paper·Spigot·Bukkit)의 plugin.yml·paper-plugin.yml: 맨 앞 칸의 `키: 값` 줄만 읽는다 (YAML 전체를 읽지 않는다).
// 이름(name)·버전(version)·설명(description)·제작자(author 또는 authors: [a, b])·누리집(website)
pub fn parse_plugin_yml(text: &str) -> HashMap<&'static str, String> {
    let mut out = HashMap::new();
    let unquote = |v: &str| v.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string();
    for line in text.lines().take(400) {
        if line.starts_with([' ', '\t', '#', '-']) {
            continue; // 들여쓴 줄(안쪽 항목)·주석·목록 항목은 건너뛴다
        }
        let Some((k, v)) = line.split_once(':') else { continue };
        let v = unquote(v);
        let key = match k.trim() {
            "name" => "name",
            "version" => "version",
            "description" => "description",
            "author" => "authors",
            "authors" => "authors",
            "website" => "url",
            _ => continue,
        };
        let v = if key == "authors" { v.trim_matches(|c| c == '[' || c == ']').split(',').map(unquote).filter(|a| !a.is_empty()).collect::<Vec<_>>().join(", ") } else { v };
        if !v.is_empty() && !v.starts_with(['|', '>']) {
            out.entry(key).or_insert(v);
        }
    }
    out
}

// modId 모양: 영문·숫자·_·-·. (Forge는 소문자 [a-z][a-z0-9_]{1,63}, Fabric은 [a-z][a-z0-9-_]{1,63}). 비교에만 쓰므로 조금 넉넉하게.
pub fn safe_mod_id(id: &str) -> bool {
    crate::re!(r"^[A-Za-z][A-Za-z0-9_.-]{0,63}$").is_match(id)
}

pub struct Unread; // 지금은 읽지 못했다 (다른 프로그램이 잠갔을 때 등). "정보가 없는 jar"와 달리 기억해 두지 않는다

// jar를 연다. zip이 아니거나 파일이 없으면 Ok(None)
pub fn open_jar(jar: &Path) -> Result<Option<zip::ZipArchive<std::fs::File>>, Unread> {
    use std::io::ErrorKind::{NotFound, UnexpectedEof};
    let f = match std::fs::File::open(jar) {
        Err(e) if e.kind() == NotFound => return Ok(None),
        f => f.map_err(|_| Unread)?,
    };
    match zip::ZipArchive::new(f) {
        Err(zip::result::ZipError::Io(e)) if e.kind() != UnexpectedEof => Err(Unread),
        zip => Ok(zip.ok()),
    }
}

pub fn read_jar_meta(jar: &Path) -> Option<Value> {
    open_jar(jar).ok().flatten().and_then(jar_meta)
}

fn jar_meta(mut zip: zip::ZipArchive<std::fs::File>) -> Option<Value> {
    // Forge → NeoForge → Fabric → Quilt → 옛 Forge 순서로 정보 파일을 찾는다
    let t = if let Some(b) = read_entry(&mut zip, MODS_TOML, MAX_TOML_BYTES).or_else(|| read_entry(&mut zip, NEOFORGE_TOML, MAX_TOML_BYTES)) {
        parse_mods_toml(&String::from_utf8_lossy(&b))
    } else if let Some(b) = read_entry(&mut zip, "fabric.mod.json", MAX_JSON_BYTES).or_else(|| read_entry(&mut zip, "quilt.mod.json", MAX_JSON_BYTES)) {
        parse_mod_json(&crate::mods::compat::loose_json(&b)?)
    } else if let Some(b) = read_entry(&mut zip, "paper-plugin.yml", MAX_TOML_BYTES).or_else(|| read_entry(&mut zip, "plugin.yml", MAX_TOML_BYTES)) {
        parse_plugin_yml(&String::from_utf8_lossy(&b))
    } else {
        parse_mcmod_info(&read_entry(&mut zip, "mcmod.info", MAX_JSON_BYTES)?)
    };
    let get = |k: &str, max: usize, lines: bool| t.get(k).and_then(|v| clean_text(v, max, lines)).map(Value::from).unwrap_or(Value::Null);
    let icon = t.get("logoFile").and_then(|p| safe_logo_path(p)).and_then(|p| read_entry(&mut zip, &p, MAX_LOGO_BYTES)).and_then(|b| to_icon(&b));
    Some(json!({
        "modId": t.get("modId").filter(|id| safe_mod_id(id)).map(|id| id.to_lowercase()),
        "name": get("name", 80, false),
        "version": get("version", 40, false),
        "description": get("description", 600, true),
        "authors": get("authors", 120, false),
        "license": get("license", 80, false),
        "url": t.get("url").and_then(|u| safe_https_url(u)),
        "icon": icon,
    }))
}

fn mtime_ms(m: &std::fs::Metadata) -> f64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as f64).unwrap_or(0.0)
    // 정수로: 소수는 JSON에 적었다 읽으면 끝자리가 달라져서 기억해 둔 것을 못 찾는다
}

// 새로 읽을 jar들을 여러 개 같이 읽는다 (모드팩은 수백 개라 하나씩 읽으면 오래 걸린다). 지금 못 읽은 파일은 결과에 없다
fn read_many(mods_dir: &Path, names: &[String]) -> HashMap<String, Value> {
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        let jobs: Vec<_> = (0..workers.min(names.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut out = vec![];
                    // 큰 jar와 작은 jar가 섞여 있어, 먼저 끝난 쪽이 다음 것을 가져간다
                    while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        if let Ok(zip) = open_jar(&mods_dir.join(name)) {
                            out.push((name.clone(), zip.and_then(jar_meta).unwrap_or(Value::Null)));
                        }
                    }
                    out
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    })
}

// 기억해 둔 정보만 (새로 읽지 않는다). 아직 안 읽은 파일이 있으면 두 번째 값이 true. 목록을 바로 보여 줄 때 쓴다.
pub fn cached_mod_meta(mods_dir: &Path, cache_file: &Path) -> (Value, bool) {
    let cached: Map<String, Value> = jsonfile::read_json_value(cache_file).filter(|v| v["version"] == CACHE_VERSION).and_then(|v| v["entries"].as_object().cloned()).unwrap_or_default();
    let mut result = Map::new();
    let mut pending = false;
    for e in std::fs::read_dir(mods_dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !(name.to_lowercase().ends_with(".jar") || name.to_lowercase().ends_with(".jar.disabled")) {
            continue;
        }
        let Ok(m) = std::fs::metadata(mods_dir.join(&name)) else { continue };
        match cached.get(&name).filter(|o| o["size"].as_u64() == Some(m.len()) && o["mtimeMs"].as_f64() == Some(mtime_ms(&m))) {
            Some(o) => {
                result.insert(name, o["meta"].clone());
            }
            None => pending = true,
        }
    }
    (Value::Object(result), pending)
}

// mods 폴더의 jar 정보를 { 파일이름: {...} }로. 한 번 읽은 결과는 크기·수정 시각과 함께 기억해 두고 같으면 다시 열지 않는다.
pub fn load_mod_meta(mods_dir: &Path, cache_file: &Path) -> Value {
    let Ok(rd) = std::fs::read_dir(mods_dir) else { return json!({}) };
    let names: Vec<String> =
        rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar") || n.to_lowercase().ends_with(".jar.disabled")).take(MAX_JARS).collect();
    let cached: Map<String, Value> = jsonfile::read_json_value(cache_file).filter(|v| v["version"] == CACHE_VERSION).and_then(|v| v["entries"].as_object().cloned()).unwrap_or_default();
    let mut changed = cached.keys().any(|k| !names.contains(k));
    let mut next = Map::new();
    let mut result = Map::new();
    let stats: Vec<(&String, u64, f64)> = names.iter().filter_map(|n| std::fs::metadata(mods_dir.join(n)).ok().map(|m| (n, m.len(), mtime_ms(&m)))).collect();
    let same = |name: &str, size: u64, mt: f64| cached.get(name).filter(|o| o["size"].as_u64() == Some(size) && o["mtimeMs"].as_f64() == Some(mt));
    let todo: Vec<String> = stats.iter().filter(|s| same(s.0, s.1, s.2).is_none()).map(|s| s.0.clone()).collect();
    changed |= !todo.is_empty();
    let mut fresh = read_many(mods_dir, &todo);
    for (name, size, mt) in stats {
        let meta = match same(name, size, mt) {
            Some(o) => o["meta"].clone(),
            None => match fresh.remove(name) {
                Some(m) => m,
                None => continue, // 지금 못 읽었다: 적어 두지 않고 다음에 다시 읽는다
            },
        };
        next.insert(name.clone(), json!({ "size": size, "mtimeMs": mt, "meta": meta }));
        if meta.as_object().is_some_and(|o| o.values().any(|v| !v.is_null())) {
            result.insert(name.clone(), meta);
        }
    }
    if changed {
        let _ = jsonfile::write_json(cache_file, &json!({ "version": CACHE_VERSION, "entries": next }), false);
    }
    let urls: HashMap<String, String> = result.iter().filter_map(|(k, v)| v["url"].as_str().map(|u| (k.clone(), u.to_string()))).collect();
    *LAST_URLS.lock().unwrap() = Some(urls);
    Value::Object(result)
}

// 읽는 중에 또 요청이 오면 앞의 것이 끝난 뒤 (기억해 둔 결과로) 빠르게 돌려준다.
#[tauri::command]
pub async fn mods_meta() -> Value {
    let _guard = RUNNING.lock().await;
    let mods = crate::game::library::game_dir().join("mods");
    let cache = paths::user_data().join("mod-meta").join(format!("{}.json", crate::game::instance::active_id()));
    tauri::async_runtime::spawn_blocking(move || load_mod_meta(&mods, &cache)).await.unwrap_or(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 다른 프로그램이 잠근 jar를 "정보 없음"으로 기억하지 않는다. zip이 아닌 파일은 기억한다
    #[test]
    fn locked_jar_is_read_again_later() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("mlw-meta-locked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        let (mods, cache, jar) = (d.join("mods"), d.join("cache.json"), d.join("mods/a.jar"));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(br#"{"id":"cool","version":"1"}"#).unwrap();
        z.finish().unwrap();
        std::fs::write(mods.join("broken.jar"), "not a zip").unwrap();
        std::fs::write(mods.join("empty.jar"), "").unwrap();
        let no_share = std::fs::OpenOptions::new().read(true).share_mode(0).open(&jar).unwrap(); // 열리지도 않음
        assert!(load_mod_meta(&mods, &cache)["a.jar"].is_null());
        drop(no_share);
        let range = std::fs::OpenOptions::new().read(true).write(true).open(&jar).unwrap(); // 열리지만 읽지 못함
        range.lock().unwrap();
        assert!(load_mod_meta(&mods, &cache)["a.jar"].is_null());
        assert!(cached_mod_meta(&mods, &cache).1, "아직 안 읽은 파일이 있어야 한다");
        drop(range);
        assert_eq!(load_mod_meta(&mods, &cache)["a.jar"]["modId"], "cool");
        assert!(!cached_mod_meta(&mods, &cache).1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn toml_header_with_comment() {
        let t = parse_mods_toml("license=\"MIT\" #mandatory\n[[mods]] #mandatory\nmodId=\"ae2things\" #mandatory\nversion=\"1.2.1\" #mandatory\ndisplayName=\"AE2 Things\" #mandatory\nlogoFile=\"icon.png\"\n[[dependencies.ae2things]] #optional\ndisplayName=\"no\"");
        assert_eq!((t["name"].as_str(), t["version"].as_str(), t["logoFile"].as_str(), t["license"].as_str()), ("AE2 Things", "1.2.1", "icon.png", "MIT"));
        assert_eq!(t["modId"].as_str(), "ae2things");
        assert_eq!(parse_mod_json(&json!({ "id": "sodium" }))["modId"].as_str(), "sodium");
        assert!(safe_mod_id("jei") && safe_mod_id("fabric-api") && !safe_mod_id("../x") && !safe_mod_id(""));
    }

    #[test]
    fn fabric_and_quilt_json() {
        let f = parse_mod_json(
            &json!({ "name": "Sodium", "version": "0.5.3", "description": "Fast", "authors": ["jelly", { "name": "bob" }], "license": "LGPL", "icon": "assets/sodium/icon.png", "contact": { "homepage": "https://x.example" } }),
        );
        assert_eq!((f["name"].as_str(), f["version"].as_str(), f["authors"].as_str(), f["logoFile"].as_str()), ("Sodium", "0.5.3", "jelly, bob", "assets/sodium/icon.png"));
        let q = parse_mod_json(&json!({ "quilt_loader": { "version": "1.2", "metadata": { "name": "Q", "contributors": { "amy": "Owner" }, "icon": { "32": "a.png", "128": "b.png" } } } }));
        assert_eq!((q["name"].as_str(), q["version"].as_str(), q["authors"].as_str(), q["logoFile"].as_str()), ("Q", "1.2", "amy", "b.png"));
        assert!(parse_mod_json(&json!({})).is_empty());
    }

    #[test]
    fn plugin_yml() {
        let a = parse_plugin_yml(
            "name: EssentialsX
version: '2.20.1'
main: com.x.Main
authors: [md_5, \"Zenexer\"]
website: https://essentialsx.net
commands:
  name:
    description: no
# c
description: |
  multi
",
        );
        assert_eq!((a["name"].as_str(), a["version"].as_str(), a["authors"].as_str(), a["url"].as_str()), ("EssentialsX", "2.20.1", "md_5, Zenexer", "https://essentialsx.net"));
        assert!(!a.contains_key("description")); // 여러 줄 글은 건너뛴다
        assert!(parse_plugin_yml("").is_empty());
    }

    #[test]
    fn old_forge_info() {
        let a = parse_mcmod_info("[{\"modid\":\"x\",\"name\":\"Old Mod\",\"description\":\"두\n줄\",\"version\":\"${version}\",\"authorList\":[\"A\",\"B\"],\"logoFile\":\"logo.png\"}]".as_bytes());
        assert_eq!((a["name"].as_str(), a["description"].as_str(), a["authors"].as_str(), a["logoFile"].as_str(), a.get("version")), ("Old Mod", "두 줄", "A, B", "logo.png", None));
        let b = parse_mcmod_info(b"{\"modListVersion\":2,\"modList\":[{\"name\":\"N\",\"authors\":[\"C\"]}]}");
        assert_eq!((b["name"].as_str(), b["authors"].as_str()), ("N", "C"));
        assert!(parse_mcmod_info(b"not json").is_empty());
    }

    #[test]
    fn multi_line_strings() {
        let d = |v: &str| parse_mods_toml(&format!("[[mods]]\ndescription={v}\nversion=\"2\"\n"));
        for (v, want) in [
            ("'''한 줄'''", "한 줄"),
            ("'''\n첫 줄\n둘째 줄 '따옴표' ''\n'''", "첫 줄\n둘째 줄 '따옴표' ''\n"),
            ("\"\"\"가나다\n라마바\"\"\" # 주석", "가나다\n라마바"),
            ("'''\n'''", ""),
            ("'''a\n\n  나 '''", "a\n\n  나 "),
        ] {
            let t = d(v);
            assert_eq!((t["description"].as_str(), t["version"].as_str()), (want, "2"), "{v}");
        }
        // 닫히지 않은 채 줄만 아주 많은 글: 값은 버리고 금방 끝난다
        let start = std::time::Instant::now();
        let t = d(&format!("'''{}", "\n".repeat(256 * 1024)));
        assert!(start.elapsed().as_secs() < 5);
        assert!(!t.contains_key("description") && !t.contains_key("version"));
    }

    #[test]
    fn toml_and_text() {
        let t = parse_mods_toml(
            "license=\"MIT\"\nauthors='Root'\n[[mods]]\nmodId=\"x\"\ndisplayName=\"Cool \\\"Mod\\\"\"\ndescription='''\nLine1\nLine2'''\nlogoFile=\"logo.png\"\n[[dependencies.x]]\ndisplayName=\"no\"",
        );
        assert_eq!(t["name"], "Cool \"Mod\"");
        assert_eq!(t["description"], "Line1\nLine2");
        assert_eq!(t["authors"], "Root");
        assert_eq!(t["license"], "MIT");
        assert_eq!(clean_text("  a \n b ", 10, false).unwrap(), "a b");
        assert_eq!(clean_text("${file.jarVersion}", 10, false), None);
        assert_eq!(clean_text("abcdefghijk", 5, false).unwrap(), "abcd…");
        let broken: String = "한글 모드".as_bytes().iter().map(|b| *b as char).collect();
        assert_eq!(fix_double_encoded(&broken), "한글 모드");
        assert_eq!(fix_double_encoded("Café"), "Café"); // 되돌려도 한글이 아니면 그대로
        assert!(safe_https_url("http://x.com").is_none());
        assert!(safe_https_url("https://user:pw@x.com").is_none());
        for bad in ["https://192.168.0.1/admin", "https://localhost/a", "https://x.com:8443/", "https://router.lan/", "https://[::1]/"] {
            assert!(safe_https_url(bad).is_none(), "{bad}");
        }
        assert_eq!(safe_https_url("https://www.curseforge.com/minecraft/mc-mods/x").unwrap(), "https://www.curseforge.com/minecraft/mc-mods/x");
        assert!(safe_https_url("https://wiki.example.org/home").is_some());
        assert_eq!(safe_logo_path("/assets/logo.png").unwrap(), "assets/logo.png");
        assert!(safe_logo_path("../logo.png").is_none());
    }
}
