// 인스턴스 모드 칸의 그림·이름·페이지를 인터넷에서 찾는다 (모드 파일 안에 그림이 없거나 이름이 없는 모드가 많다).
// 파일 지문으로 Modrinth(sha1)와 CurseForge(murmur2, 열쇠가 있을 때)에 물어보고, 결과는 인스턴스마다 기억한다 (mod-online/<id>.json).
// 파일이 바뀌지 않았으면 다시 묻지 않는다. 못 찾은 것은 일주일 뒤에 다시 물어본다. 파일 내용은 보내지 않는다.
use crate::core::{http, jsonfile, paths};
use crate::game::download;
use crate::mods::list::local_mod_name;
use crate::packs::{curseforge, https_host_in, modrinth, MAX_API_BYTES};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_JARS: usize = 1000;
const MAX_HASH_BYTES: u64 = 128 * 1024 * 1024;
const RETRY_MS: u64 = 7 * 24 * 3600 * 1000;
const CACHE_VERSION: u64 = 2; // 2: 위키·이슈·소스 주소(links)를 더함
const CHUNK: usize = 100;

static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// CurseForge가 쓰는 지문: 공백 문자(탭·줄바꿈·빈칸)를 뺀 바이트의 MurmurHash2 (32비트, seed 1)
pub fn curse_fingerprint(data: &[u8]) -> u32 {
    const M: u32 = 0x5bd1_e995;
    let bytes: Vec<u8> = data.iter().copied().filter(|b| !matches!(b, 9 | 10 | 13 | 32)).collect();
    let mut h = 1u32 ^ bytes.len() as u32;
    let (chunks, rest) = bytes.as_chunks::<4>();
    for c in chunks {
        let mut k = u32::from_le_bytes(*c).wrapping_mul(M);
        k = (k ^ (k >> 24)).wrapping_mul(M);
        h = h.wrapping_mul(M) ^ k;
    }
    if !rest.is_empty() {
        for (i, b) in rest.iter().enumerate() {
            h ^= (*b as u32) << (8 * i);
        }
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^ (h >> 15)
}

struct Jar {
    file: String,
    size: u64,
    mtime: u64,
    sha1: String,
    print: u32,
}

// 폴더의 모드 파일: (이름, 크기, 수정 시각)
fn scan(dir: &Path, accept: fn(&str) -> bool) -> Vec<(String, u64, u64)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !accept(&name) {
                return None;
            }
            let m = e.metadata().ok()?;
            let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
            Some((name, m.len(), mtime))
        })
        .take(MAX_JARS)
        .collect()
}

fn hash(dir: &Path, wanted: Vec<(String, u64, u64)>) -> Vec<Jar> {
    let wanted: Vec<_> = wanted.into_iter().filter(|w| w.1 <= MAX_HASH_BYTES).collect();
    crate::core::system::par_map(&wanted, |(file, size, mtime)| {
        let sha1 = download::sha1_file_cached(&dir.join(file))?;
        Some(Jar { file: file.clone(), size: *size, mtime: *mtime, sha1, print: 0 })
    })
    .into_iter()
    .flatten()
    .collect()
}

// CurseForge 지문을 여러 개 같이 낸다 (파일을 통째로 읽어야 해서 모드가 많으면 오래 걸린다)
pub(in crate::mods) fn prints(dir: &Path, files: &[String]) -> HashMap<String, u32> {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
    std::thread::scope(|s| {
        let jobs: Vec<_> = files
            .chunks(files.len().div_ceil(n).max(1))
            .map(|part| s.spawn(move || part.iter().filter_map(|f| Some((f.clone(), curse_fingerprint(&std::fs::read(dir.join(f)).ok()?)))).collect::<Vec<_>>()))
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    })
}

pub const LINK_KINDS: [&str; 3] = ["wiki", "issues", "source"];

// 모드의 위키·이슈·소스 주소 (AC). https 주소만, 없는 것은 칸을 뺀다.
fn links_of(wiki: &Value, issues: &Value, source: &Value) -> Value {
    let pick = |v: &Value| v.as_str().and_then(crate::mods::meta::safe_https_url);
    let mut m = Map::new();
    for (k, v) in LINK_KINDS.iter().zip([wiki, issues, source]) {
        if let Some(u) = pick(v) {
            m.insert((*k).into(), u.into());
        }
    }
    Value::Object(m)
}

// 열 주소를 기억해 둔 정보에서 다시 찾는다 (화면이 보낸 주소는 쓰지 않는다).
// 확인 없이 열어도 되는 곳이면 (주소, true), 처음 보는 곳이면 (주소, false).
pub fn find_link(cache: &Value, file: &str, kind: &str) -> Option<(String, bool)> {
    if !LINK_KINDS.contains(&kind) || cache["version"] != CACHE_VERSION {
        return None;
    }
    let entries = &cache["entries"];
    // 켜고 끄면 파일 이름 끝에 .disabled가 붙었다 떨어진다: 화면처럼 둘 다 찾아본다
    let base = file.strip_suffix(".disabled").unwrap_or(file);
    let entry = [file.to_string(), base.to_string(), format!("{base}.disabled")].into_iter().map(|k| &entries[k.as_str()]).find(|e| !e.is_null())?;
    let url = entry["info"]["links"][kind].as_str().and_then(crate::mods::meta::safe_https_url)?;
    let trusted = https_host_in(&url, crate::packs::LINK_HOSTS);
    Some((url, trusted))
}

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default()
}

// 모드의 위키·이슈·소스 열기. 처음 보는 사이트면 confirmed=false일 때 열지 않고 사이트 이름을 돌려준다 (화면이 한 번 묻는다).
#[tauri::command]
pub fn open_mod_link(app: tauri::AppHandle, id: String, file: String, kind: String, confirmed: bool) -> Value {
    use tauri_plugin_opener::OpenerExt;
    if crate::game::server::content::read(&id).is_none() {
        return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." });
    }
    let cache = jsonfile::read_json_value(&paths::user_data().join("mod-online").join(format!("{id}.json"))).unwrap_or(Value::Null);
    let Some((url, trusted)) = find_link(&cache, &file, &kind) else { return json!({ "ok": false, "error": "이 모드는 그 주소가 없어요." }) };
    if !trusted && !confirmed {
        return json!({ "ok": false, "needConfirm": true, "host": host_of(&url) });
    }
    match app.opener().open_url(url, None::<&str>) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": format!("브라우저를 열지 못했어요. ({e})") }),
    }
}

fn image(v: &Value) -> Option<String> {
    v.as_str().filter(|u| https_host_in(u, &["cdn.modrinth.com", "media.forgecdn.net"])).map(String::from)
}

async fn modrinth_post(body: &Value) -> Option<Value> {
    let res = http::client().post(format!("{}/version_files", modrinth::API)).json(body).timeout(Duration::from_secs(30)).send().await.ok()?;
    if !res.status().is_success() || res.content_length().is_some_and(|n| n as usize > MAX_API_BYTES) {
        return None;
    }
    http::read_json_limited(res, MAX_API_BYTES).await.ok()
}

// 지문(sha1) → { name, text, icon, url }. 물어보지 못했으면 None.
async fn from_modrinth(jars: &[Jar]) -> Option<HashMap<String, Value>> {
    let mut project_of: HashMap<String, String> = HashMap::new();
    for part in jars.chunks(CHUNK) {
        let hashes: Vec<&String> = part.iter().map(|j| &j.sha1).collect();
        let v = modrinth_post(&json!({ "hashes": hashes, "algorithm": "sha1" })).await?;
        for j in part {
            if let Some(p) = v[&j.sha1]["project_id"].as_str().filter(|p| !p.is_empty() && p.len() <= 32 && p.chars().all(|c| c.is_ascii_alphanumeric())) {
                project_of.insert(j.sha1.clone(), p.to_string());
            }
        }
    }
    let mut ids: Vec<&String> = project_of.values().collect();
    ids.sort();
    ids.dedup();
    let mut info: HashMap<String, Value> = HashMap::new();
    for part in ids.chunks(CHUNK) {
        let url = url::Url::parse_with_params(&format!("{}/projects", modrinth::API), &[("ids", json!(part).to_string())]).ok()?;
        for p in modrinth::get(url.as_str()).await.ok()?.as_array().into_iter().flatten() {
            let Some(id) = p["id"].as_str() else { continue };
            let slug = p["slug"].as_str().unwrap_or(id);
            let kind = p["project_type"].as_str().filter(|t| matches!(*t, "mod" | "resourcepack" | "shader")).unwrap_or("mod");
            let links = links_of(&p["wiki_url"], &p["issues_url"], &p["source_url"]);
            info.insert(
                id.into(),
                json!({ "ids": { "modrinth": id }, "name": p["title"], "text": p["description"], "icon": image(&p["icon_url"]), "author": Value::Null, "url": format!("https://modrinth.com/{kind}/{slug}"), "links": links }),
            );
        }
    }
    Some(project_of.into_iter().filter_map(|(h, p)| Some((h, info.get(&p)?.clone()))).collect())
}

// 지문이 똑같은 CurseForge 파일들: (지문, 모드 번호, 파일 번호). 물어보지 못했으면 None.
pub(in crate::mods) async fn curse_files(prints: &[u32]) -> Option<Vec<(u32, u64, u64)>> {
    let mut out = vec![];
    for part in prints.chunks(CHUNK) {
        let v = curseforge::request(&format!("{}/fingerprints/432", curseforge::API), Some(&json!({ "fingerprints": part }))).await.ok()?;
        out.extend(matches_of(&v));
    }
    Some(out)
}

fn matches_of(v: &Value) -> Vec<(u32, u64, u64)> {
    let one = |m: &Value| Some((m["file"]["fileFingerprint"].as_u64()? as u32, m["id"].as_u64()?, m["file"]["id"].as_u64().unwrap_or(0)));
    v["data"]["exactMatches"].as_array().into_iter().flatten().filter_map(one).collect()
}

// CurseForge 지문 → { name, text, icon, author, url }. 물어보지 못했으면 None.
async fn from_curseforge(jars: &[&Jar]) -> Option<HashMap<u32, Value>> {
    let prints: Vec<u32> = jars.iter().map(|j| j.print).collect();
    let mod_of: HashMap<u32, u64> = curse_files(&prints).await?.into_iter().map(|(print, id, _)| (print, id)).collect();
    let mut ids: Vec<u64> = mod_of.values().copied().collect();
    ids.sort();
    ids.dedup();
    let mut info: HashMap<u64, Value> = HashMap::new();
    for part in ids.chunks(CHUNK) {
        let v = curseforge::request(&format!("{}/mods", curseforge::API), Some(&json!({ "modIds": part, "filterPcOnly": true }))).await.ok()?;
        for p in v["data"].as_array().into_iter().flatten() {
            let Some(id) = p["id"].as_u64() else { continue };
            let url = p["links"]["websiteUrl"].as_str().filter(|u| https_host_in(u, &["www.curseforge.com"]));
            let links = links_of(&p["links"]["wikiUrl"], &p["links"]["issuesUrl"], &p["links"]["sourceUrl"]);
            info.insert(id, json!({ "ids": { "curseforge": id.to_string() }, "name": p["name"], "text": p["summary"], "icon": image(&curseforge::logo_url(&p["logo"])), "author": p["authors"][0]["name"], "url": url, "links": links }));
        }
    }
    Some(mod_of.into_iter().filter_map(|(f, m)| Some((f, info.get(&m)?.clone()))).collect())
}

// 이 폴더의 모드들: { 파일 이름: { name, text, icon, author, url } } (찾은 것만)
async fn lookup(dir: PathBuf, cache_file: PathBuf, accept: fn(&str) -> bool) -> Map<String, Value> {
    let cached: Map<String, Value> = jsonfile::read_json_value(&cache_file).filter(|v| v["version"] == CACHE_VERSION).and_then(|v| v["entries"].as_object().cloned()).unwrap_or_default();
    let d = dir.clone();
    let Ok(files) = tauri::async_runtime::spawn_blocking(move || scan(&d, accept)).await else { return Map::new() };
    let now = now_ms();
    // 사이트 프로젝트 번호(ids)를 적기 전에 기억한 것은 한 번 다시 묻는다. 대답을 못 받으면 옛것을 그대로 쓴다
    let mut entries = Map::new();
    let mut keep = Map::new();
    let mut missing = vec![];
    for (name, size, mtime) in files {
        let old = cached.get(&name).filter(|o| o["size"] == size && o["mtimeMs"] == mtime);
        match old {
            Some(o) if o["info"]["ids"].is_object() || o["info"].is_null() && now.saturating_sub(o["at"].as_u64().unwrap_or(0)) < RETRY_MS => {
                entries.insert(name, o.clone());
            }
            _ => {
                if let Some(o) = old.filter(|o| !o["info"].is_null()) {
                    keep.insert(name.clone(), o.clone());
                }
                missing.push((name, size, mtime));
            }
        }
    }
    if !missing.is_empty() {
        let d = dir.clone();
        if let Ok(mut jars) = tauri::async_runtime::spawn_blocking(move || hash(&d, missing)).await {
            let modrinth = from_modrinth(&jars).await;
            let found = modrinth.clone().unwrap_or_default();
            // Modrinth에 없거나 그림이 없는 것만 CurseForge에 묻는다
            let lacking: Vec<String> = jars.iter().filter(|j| found.get(&j.sha1).is_none_or(|v| v["icon"].is_null())).map(|j| j.file.clone()).collect();
            if !lacking.is_empty() && curseforge::key().is_some() {
                let map = tauri::async_runtime::spawn_blocking(move || prints(&dir, &lacking)).await.unwrap_or_default();
                for j in &mut jars {
                    j.print = map.get(&j.file).copied().unwrap_or(0);
                }
            }
            let rest: Vec<&Jar> = jars.iter().filter(|j| j.print != 0).collect();
            let curse = if rest.is_empty() { Some(HashMap::new()) } else { from_curseforge(&rest).await };
            let answered = modrinth.is_some() && curse.is_some();
            let curse = curse.unwrap_or_default();
            for j in &jars {
                let info = match (found.get(&j.sha1), curse.get(&j.print)) {
                    (Some(m), Some(c)) if m["icon"].is_null() => c.clone(),
                    (Some(m), _) => m.clone(),
                    (None, Some(c)) => c.clone(),
                    (None, None) => Value::Null,
                };
                let info = with_both_ids(info, found.get(&j.sha1), curse.get(&j.print));
                // 둘 다 대답했을 때만 "없음"을 기억한다 (인터넷이 끊겼던 것을 없음으로 적지 않게)
                if !info.is_null() || answered {
                    entries.insert(j.file.clone(), json!({ "size": j.size, "mtimeMs": j.mtime, "at": now, "info": info }));
                }
            }
        }
    }
    for (name, o) in keep {
        entries.entry(name).or_insert(o);
    }
    if entries != cached {
        let _ = jsonfile::write_json(&cache_file, &json!({ "version": CACHE_VERSION, "entries": entries }), false);
    }
    entries.into_iter().filter(|(_, e)| !e["info"].is_null()).map(|(k, e)| (k, e["info"].clone())).collect()
}

// 두 사이트가 모두 대답했으면 번호도 둘 다 적는다 (그림은 한쪽 것만 골라 쓴다)
fn with_both_ids(mut info: Value, modrinth: Option<&Value>, curse: Option<&Value>) -> Value {
    if info.is_object() {
        for (site, from) in [("modrinth", modrinth), ("curseforge", curse)] {
            if let Some(id) = from.map(|v| &v["ids"][site]).filter(|v| v.is_string()) {
                info["ids"][site] = id.clone();
            }
        }
    }
    info
}

// ---- 받기 기록: 이 런처가 어느 사이트의 무엇을 받아 넣었는지 (mod-online/<id>-<폴더>-got.json) ----
// 지문으로는 Modrinth만 알아낸 파일도 CurseForge에서 받았으면 그 번호를 안다. 찾기 화면의 "이미 있어요"가 쓴다.

static GOT: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn got_file(id: &str, kind: &str) -> PathBuf {
    paths::user_data().join("mod-online").join(format!("{id}-{kind}-got.json"))
}

// 폴더에 있는 파일의 크기 (꺼 둔 모드 포함)
fn size_of(dir: &Path, base: &str) -> Option<u64> {
    [dir.join(base), dir.join(format!("{base}.disabled"))].iter().find_map(|p| std::fs::metadata(p).ok()).map(|m| m.len())
}

fn remember_at(file: &Path, dir: &Path, site: &str, got: &[(String, String)]) {
    let _g = GOT.lock().unwrap_or_else(|p| p.into_inner());
    let mut all = jsonfile::read_json_value(file).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    all.retain(|name, v| size_of(dir, name).is_some_and(|s| v["size"] == s)); // 지웠거나 바뀐 파일은 잊는다
    for (name, project) in got {
        if let Some(size) = size_of(dir, name) {
            all.insert(name.clone(), json!({ "size": size, "site": site, "id": project }));
        }
    }
    let _ = jsonfile::write_json(file, &Value::Object(all), false);
}

// 받아 넣은 파일들의 (파일 이름, 프로젝트 번호)를 적는다. 못 적어도 받기는 그대로 성공이다.
pub(in crate::mods) fn remember(id: &str, kind: &str, dir: &Path, site: &str, got: &[(String, String)]) {
    if !got.is_empty() {
        remember_at(&got_file(id, kind), dir, site, got);
    }
}

// 이 런처가 그 사이트에서 받아 넣었고 지금도 그대로 있는(꺼 둔 것 포함) 것의 프로젝트 번호들
pub(in crate::mods) fn got_ids(id: &str, kind: &str, dir: &Path, site: &str) -> Vec<String> {
    let got = jsonfile::read_json_value(&got_file(id, kind)).unwrap_or_default();
    let same = |(name, g): (&String, &Value)| (g["site"] == site && size_of(dir, name).is_some_and(|s| g["size"] == s)).then(|| g["id"].as_str().map(String::from)).flatten();
    got.as_object().into_iter().flatten().filter_map(same).collect()
}

// 인터넷에서 찾은 정보에 받기 기록의 번호를 더한다. 지문으로 못 찾은 파일도 번호만 담아 넣는다.
fn add_got(mut found: Map<String, Value>, got: &Value, dir: &Path) -> Map<String, Value> {
    for (base, g) in got.as_object().into_iter().flatten() {
        let (Some(site), Some(project)) = (g["site"].as_str(), g["id"].as_str()) else { continue };
        if size_of(dir, base).is_none_or(|s| g["size"] != s) {
            continue; // 이름만 같은 다른 파일
        }
        let off = format!("{base}.disabled");
        let key = if found.contains_key(&off) || !dir.join(base).exists() { off } else { base.clone() };
        let info = found.entry(key).or_insert_with(|| json!({ "name": null, "text": null, "icon": null, "author": null, "url": null, "ids": {} }));
        info["ids"][site] = project.into();
    }
    found
}

#[tauri::command]
pub async fn inst_mods_online(id: String) -> Value {
    let Some(inst) = crate::game::server::content::read(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let _guard = RUNNING.lock().await; // 같은 파일을 두 번 읽지 않게 하나씩
    let dir = crate::game::server::content::mods_dir(&inst.id);
    let cache = paths::user_data().join("mod-online").join(format!("{}.json", inst.id));
    let got = jsonfile::read_json_value(&got_file(&inst.id, "mods")).unwrap_or(Value::Null);
    json!({ "ok": true, "mods": add_got(lookup(dir.clone(), cache, |n| local_mod_name(n).is_some()).await, &got, &dir) })
}

// 리소스 팩·셰이더 팩(zip)의 그림·이름·페이지. 팩 안에 pack.png가 없는 것(셰이더는 대부분)을 채운다. 폴더 팩은 지문을 낼 수 없어 건너뛴다.
#[tauri::command]
pub async fn inst_packs_online(id: String, kind: String) -> Value {
    let Some(dir) = crate::mods::instance_packs::dir_for_online(&id, &kind) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let _guard = RUNNING.lock().await;
    let cache = paths::user_data().join("mod-online").join(format!("{id}-{kind}.json"));
    let got = jsonfile::read_json_value(&got_file(&id, &kind)).unwrap_or(Value::Null);
    json!({ "ok": true, "mods": add_got(lookup(dir.clone(), cache, crate::mods::instance_packs::is_zip).await, &got, &dir) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_links() {
        let l = links_of(&json!("https://wiki.example.org/jei"), &json!("javascript:alert(1)"), &json!("http://github.com/a/b"));
        assert_eq!(l, json!({ "wiki": "https://wiki.example.org/jei" })); // https만 남는다
        assert_eq!(links_of(&Value::Null, &json!(""), &json!(5)), json!({}));
        let cache =
            json!({ "version": CACHE_VERSION, "entries": { "jei.jar": { "info": { "links": { "wiki": "https://wiki.example.org/jei", "source": "https://github.com/mezz/JustEnoughItems" } } } } });
        assert_eq!(find_link(&cache, "jei.jar", "wiki"), Some(("https://wiki.example.org/jei".into(), false))); // 처음 보는 곳은 확인 필요
        assert_eq!(find_link(&cache, "jei.jar", "source"), Some(("https://github.com/mezz/JustEnoughItems".into(), true)));
        assert!(find_link(&cache, "jei.jar", "issues").is_none() && find_link(&cache, "other.jar", "wiki").is_none() && find_link(&cache, "jei.jar", "url").is_none());
        let old = json!({ "version": 1, "entries": cache["entries"] });
        assert!(find_link(&old, "jei.jar", "wiki").is_none());
        assert_eq!(host_of("https://wiki.example.org/jei"), "wiki.example.org");
        // 끈 모드(.disabled)도 같은 정보로 찾는다
        assert!(find_link(&cache, "jei.jar.disabled", "wiki").is_some());
    }

    #[test]
    fn project_ids() {
        let m = json!({ "name": "Iris", "ids": { "modrinth": "YL57xq9U" } });
        let c = json!({ "name": "Iris Shaders", "ids": { "curseforge": "455508" } });
        assert_eq!(with_both_ids(c.clone(), Some(&m), Some(&c))["ids"], json!({ "modrinth": "YL57xq9U", "curseforge": "455508" }));
        assert_eq!(with_both_ids(m.clone(), Some(&m), None), m);
        assert!(with_both_ids(Value::Null, None, None).is_null());

        let d = std::env::temp_dir().join(format!("mlw-got-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        let (dir, file) = (d.join("mods"), d.join("got.json"));
        for (n, b) in [("iris.jar", "1"), ("off.jar.disabled", "22"), ("other.jar", "333")] {
            std::fs::write(dir.join(n), b).unwrap();
        }
        remember_at(&file, &dir, "curseforge", &[("iris.jar".into(), "455508".into()), ("off.jar".into(), "7".into()), ("gone.jar".into(), "8".into())]);
        let read = || jsonfile::read_json_value(&file).unwrap();
        assert_eq!(read().as_object().unwrap().len(), 2); // 없는 파일은 적지 않는다
        let found = add_got(Map::from_iter([("iris.jar".to_string(), m.clone())]), &read(), &dir);
        assert_eq!(found["iris.jar"]["ids"], json!({ "modrinth": "YL57xq9U", "curseforge": "455508" }));
        assert_eq!(found["iris.jar"]["name"], "Iris");
        assert_eq!(found["off.jar.disabled"]["ids"], json!({ "curseforge": "7" })); // 꺼 둔 모드도 안다
        assert!(!found.contains_key("other.jar") && !found.contains_key("gone.jar"));
        // 이름만 같은 다른 파일로 바뀌었으면 옛 번호를 쓰지 않는다
        std::fs::write(dir.join("iris.jar"), "another").unwrap();
        assert_eq!(add_got(Map::from_iter([("iris.jar".to_string(), m.clone())]), &read(), &dir)["iris.jar"], m);
        remember_at(&file, &dir, "modrinth", &[("other.jar".into(), "abc".into())]);
        assert_eq!(read().as_object().unwrap().keys().collect::<Vec<_>>(), ["off.jar", "other.jar"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fingerprints() {
        // 공백은 지문에 들어가지 않는다
        assert_eq!(curse_fingerprint(b"a b\tc\r\nd"), curse_fingerprint(b"abcd"));
        assert_ne!(curse_fingerprint(b"abcd"), curse_fingerprint(b"abce"));
        // 길이가 4의 배수가 아니어도 된다
        assert_ne!(curse_fingerprint(b"abcde"), curse_fingerprint(b"abcd"));
    }

    // 실제 서버 확인 (평소엔 건너뜀): MYLAUNCHER_LIVE_MODS=폴더 cargo test live_mods_online -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_mods_online() {
        let Some(dir) = std::env::var_os("MYLAUNCHER_LIVE_MODS").map(PathBuf::from) else { return };
        let cache = std::env::temp_dir().join(format!("mylauncher-online-{}.json", std::process::id()));
        let total = scan(&dir, |n| local_mod_name(n).is_some()).len();
        let t = std::time::Instant::now();
        let m = lookup(dir.clone(), cache.clone(), |n| local_mod_name(n).is_some()).await;
        println!("mods {total}, found {}, with icon {}, {:?}", m.len(), m.values().filter(|v| !v["icon"].is_null()).count(), t.elapsed());
        for (name, ..) in scan(&dir, |n| local_mod_name(n).is_some()).iter().filter(|f| !m.contains_key(&f.0)).take(12) {
            println!("  none: {name}");
        }
        let t = std::time::Instant::now();
        assert_eq!(lookup(dir, cache.clone(), |n| local_mod_name(n).is_some()).await.len(), m.len());
        println!("again {:?}", t.elapsed());
        let _ = std::fs::remove_file(cache);
    }
}
