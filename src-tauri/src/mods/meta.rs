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
const MAX_LOGO_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LOGO_PIXELS: u32 = 4096;
const MAX_ICON_DATA_URL: usize = 60_000;
const MAX_JARS: usize = 1000;
const MAX_URL: usize = 300;
const CACHE_VERSION: i64 = 4;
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
    let text = jsonfile::strip_bom(text).replace("\r\n", "\n");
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
                body.push_str(lines[i]);
                i += 1;
                closed = body.find(delim);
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
    (s.len() <= MAX_URL).then_some(s)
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

fn read_entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str, max: u64) -> Option<Vec<u8>> {
    let entry = zip.by_name(name).ok()?;
    if entry.size() > max || entry.compressed_size() > max {
        return None;
    }
    let mut out = vec![];
    entry.take(max + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= max).then_some(out)
}

// 로고 PNG를 최대 64px의 작은 PNG data URL로 만든다.
fn to_icon(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 24 || &bytes[..4] != b"\x89PNG" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let (w, h) = (u32::from_be_bytes(bytes[16..20].try_into().ok()?), u32::from_be_bytes(bytes[20..24].try_into().ok()?));
    if w == 0 || h == 0 || w > MAX_LOGO_PIXELS || h > MAX_LOGO_PIXELS {
        return None;
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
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

pub fn read_jar_meta(jar: &Path) -> Option<Value> {
    let f = std::fs::File::open(jar).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;
    // Forge → NeoForge → Fabric → Quilt 순서로 정보 파일을 찾는다
    let t = if let Some(b) = read_entry(&mut zip, MODS_TOML, MAX_TOML_BYTES).or_else(|| read_entry(&mut zip, NEOFORGE_TOML, MAX_TOML_BYTES)) {
        parse_mods_toml(&String::from_utf8_lossy(&b))
    } else {
        let b = read_entry(&mut zip, "fabric.mod.json", MAX_JSON_BYTES).or_else(|| read_entry(&mut zip, "quilt.mod.json", MAX_JSON_BYTES))?;
        parse_mod_json(&serde_json::from_slice(&b).ok()?)
    };
    let get = |k: &str, max: usize, lines: bool| t.get(k).and_then(|v| clean_text(v, max, lines)).map(Value::from).unwrap_or(Value::Null);
    let icon = t.get("logoFile").and_then(|p| safe_logo_path(p)).and_then(|p| read_entry(&mut zip, &p, MAX_LOGO_BYTES)).and_then(|b| to_icon(&b));
    Some(json!({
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
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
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
    for name in &names {
        let Ok(m) = std::fs::metadata(mods_dir.join(name)) else { continue };
        let (size, mt) = (m.len(), mtime_ms(&m));
        let old = cached.get(name).filter(|o| o["size"].as_u64() == Some(size) && o["mtimeMs"].as_f64() == Some(mt));
        let meta = match old {
            Some(o) => o["meta"].clone(),
            None => {
                changed = true;
                read_jar_meta(&mods_dir.join(name)).unwrap_or(Value::Null)
            }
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

    #[test]
    fn toml_header_with_comment() {
        let t = parse_mods_toml("license=\"MIT\" #mandatory\n[[mods]] #mandatory\nmodId=\"ae2things\" #mandatory\nversion=\"1.2.1\" #mandatory\ndisplayName=\"AE2 Things\" #mandatory\nlogoFile=\"icon.png\"\n[[dependencies.ae2things]] #optional\ndisplayName=\"no\"");
        assert_eq!((t["name"].as_str(), t["version"].as_str(), t["logoFile"].as_str(), t["license"].as_str()), ("AE2 Things", "1.2.1", "icon.png", "MIT"));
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
        assert_eq!(safe_logo_path("/assets/logo.png").unwrap(), "assets/logo.png");
        assert!(safe_logo_path("../logo.png").is_none());
    }
}
