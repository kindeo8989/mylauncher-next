// 인스턴스 관리 화면의 "찾아서 받기" (CurseForge): 이 인스턴스에 맞는 모드·리소스 팩·셰이더 팩을 CurseForge에서 찾아 받는다.
// API 열쇠가 필요하다 (packs/curseforge.rs의 열쇠를 같이 쓴다. 열쇠가 없으면 안내만 한다). 받는 주소는 forgecdn(https)만, 지문(sha1)을 확인한다.
// 만든 사람이 외부 받기를 막은 파일은 Modrinth → 내 PC → CDN(packs/blocked.rs) 순서로 받아 보고, 안 되면 사이트 페이지를 열어 직접 받도록 안내한다. 모드는 꼭 필요한 의존 모드도 같이 받는다.
// 이미 들어 있는지는 파일 이름으로만 본다 (CurseForge에는 Modrinth 같은 지문 조회를 쓰지 않는다).
use super::instance_mods::view_async;
use super::modrinth_find::{editable, fail, file_name_ok, safe_category, target, Kind};
use crate::game::download::{self, DlFile};
use crate::game::instance::Instance;
use crate::packs::curseforge::{hash_of, request, API, DOWNLOAD_HOSTS};
use crate::packs::https_host_in;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use tokio_util::sync::CancellationToken;

const GAME_MINECRAFT: &str = "432";
const MAX_MODS_PER_INSTALL: usize = 25;

fn class_id(kind: Kind) -> &'static str {
    match kind {
        Kind::Mod => "6",
        Kind::Resource => "12",
        Kind::Shader => "6552",
    }
}

// CurseForge의 modLoaderType (Quilt는 Fabric 모드도 쓰므로 Fabric으로 찾는다). 로더가 없으면 None.
fn loader_type(loader: &str) -> Option<&'static str> {
    match loader {
        "forge" => Some("1"),
        "fabric" | "quilt" => Some("4"),
        "neoforge" => Some("6"),
        _ => None,
    }
}

// 화면의 정렬 이름 → CurseForge sortField (1 추천, 2 인기, 3 업데이트, 6 받은 수, 11 출시일)
fn sort_field(sort: &str, has_query: bool) -> &'static str {
    match sort {
        "downloads" => "6",
        "follows" => "2",
        "newest" => "11",
        "updated" => "3",
        "name" => "4",
        "author" => "5",
        "category" => "7",
        "gameversion" => "8",
        "popularity" => "2",
        "relevance" => "1",
        _ if has_query => "1",
        _ => "6",
    }
}

// CurseForge의 id는 숫자뿐이다. 주소에 넣기 전에 검사한다.
fn safe_num(s: &str) -> bool {
    !s.is_empty() && s.len() <= 10 && s.chars().all(|c| c.is_ascii_digit())
}

fn need_key() -> Option<Value> {
    crate::packs::curseforge::key().is_none().then(|| fail("지금은 CurseForge를 쓸 수 없어요. 새 런처를 받거나 런처를 준 사람에게 알려 주세요."))
}

pub(super) async fn categories(kind: Kind) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let url = format!("{API}/categories?gameId={GAME_MINECRAFT}&classId={}", class_id(kind));
    match request(&url, None).await {
        Err(e) => fail(e),
        Ok(v) => {
            // 최상위 분류(바로 아래 분류)만 보여 준다. 분류 자체(class)는 뺀다.
            let list: Vec<Value> =
                v["data"].as_array().into_iter().flatten().filter(|c| c["isClass"] != true).filter_map(|c| Some(json!({ "id": c["id"].as_u64()?.to_string(), "name": c["name"].as_str()? }))).collect();
            json!({ "ok": true, "categories": list })
        }
    }
}

pub(super) async fn search(id: &str, kind: Kind, query: &str, offset: u32, sort: &str, categories: &[String]) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let (inst, _, _) = match target(id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    // CurseForge는 분류를 하나만 고른다 (둘 이상 보내도 첫 번째만 쓴다)
    if categories.len() > 8 || !categories.iter().all(|c| safe_num(c) || safe_category(c)) {
        return fail("분류 이름이 올바르지 않아요.");
    }
    let q: String = query.chars().filter(|c| !c.is_control()).take(100).collect();
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", GAME_MINECRAFT.into()),
        ("classId", class_id(kind).into()),
        ("searchFilter", q.clone()),
        ("sortField", sort_field(sort, !q.trim().is_empty()).into()),
        ("sortOrder", if matches!(sort, "name" | "author") { "asc" } else { "desc" }.into()),
        ("pageSize", "20".into()),
        ("index", offset.min(9_980).to_string()),
        ("gameVersion", inst.mc_version.clone()),
    ];
    if kind == Kind::Mod {
        if let Some(t) = loader_type(&inst.loader) {
            params.push(("modLoaderType", t.into()));
        }
    }
    if let Some(c) = categories.iter().find(|c| safe_num(c)) {
        params.push(("categoryId", c.clone()));
    }
    let url = match url::Url::parse_with_params(&format!("{API}/mods/search"), &params) {
        Ok(u) => u,
        Err(e) => return fail(e.to_string()),
    };
    match request(url.as_str(), None).await {
        Err(e) => fail(e),
        Ok(v) => {
            let hits: Vec<Value> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|h| {
                    let tags: Vec<&str> = h["categories"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect();
                    Some(json!({ "id": h["id"].as_u64()?.to_string(), "title": h["name"], "description": h["summary"], "icon": h["logo"]["thumbnailUrl"], "downloads": h["downloadCount"], "author": h["authors"][0]["name"], "tags": tags, "updated": h["dateModified"] }))
                })
                .collect();
            json!({ "ok": true, "hits": hits, "total": v["pagination"]["totalCount"] })
        }
    }
}

// 파일의 로더 이름들 (gameVersions에는 마인크래프트 버전과 로더 이름이 섞여 있다)
fn file_loaders(f: &Value) -> Vec<String> {
    f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|v| !v.chars().next().is_some_and(|c| c.is_ascii_digit())).map(|v| v.to_lowercase()).collect()
}

// 이 인스턴스에 맞는 파일인지: 마인크래프트 버전이 맞고, 모드는 로더도 맞아야 한다
fn file_compatible(f: &Value, inst: &Instance, kind: Kind) -> bool {
    let mc = f["gameVersions"].as_array().is_some_and(|g| g.iter().any(|v| v == inst.mc_version.as_str()));
    if kind != Kind::Mod {
        return mc;
    }
    let loaders = file_loaders(f);
    let want: &[&str] = match inst.loader.as_str() {
        "forge" => &["forge"],
        "neoforge" => &["neoforge"],
        "fabric" => &["fabric"],
        "quilt" => &["quilt", "fabric"],
        _ => &[],
    };
    mc && loaders.iter().any(|l| want.contains(&l.as_str()))
}

fn release_type(f: &Value) -> &'static str {
    match f["releaseType"].as_u64() {
        Some(2) => "beta",
        Some(3) => "alpha",
        _ => "release",
    }
}

// 이 인스턴스에 맞는 파일 목록 (최신 순)
async fn compatible_files(project_id: &str, inst: &Instance, kind: Kind) -> Result<Vec<Value>, String> {
    let mut url = format!("{API}/mods/{project_id}/files?pageSize=50&gameVersion={}", inst.mc_version);
    if kind == Kind::Mod {
        if let Some(t) = loader_type(&inst.loader) {
            url.push_str(&format!("&modLoaderType={t}"));
        }
    }
    let v = request(&url, None).await?;
    let mut list: Vec<Value> = v["data"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| file_compatible(f, inst, kind)).collect();
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    Ok(list)
}

pub(super) async fn versions(id: &str, kind: Kind, project_id: &str) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let (inst, _, _) = match target(id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_num(project_id) {
        return fail("정보가 올바르지 않아요.");
    }
    match compatible_files(project_id, &inst, kind).await {
        Err(e) => fail(e),
        Ok(list) => {
            let rows: Vec<Value> = list
                .iter()
                .take(50)
                .filter_map(|f| {
                    let mc: Vec<&str> = f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).collect();
                    Some(json!({ "id": f["id"].as_u64()?.to_string(), "name": f["displayName"], "number": f["displayName"], "type": release_type(f), "date": f["fileDate"], "mc": mc, "loaders": file_loaders(f).into_iter().filter(|l| ["forge", "neoforge", "fabric", "quilt"].contains(&l.as_str())).collect::<Vec<_>>(), "downloads": f["downloadCount"] }))
                })
                .collect();
            json!({ "ok": true, "versions": rows })
        }
    }
}

// 파일 하나에서 받을 것: (파일 이름, 받기 정보). 만든 사람이 외부 받기를 막은 파일(downloadUrl 없음)은 Blocked.
enum Pick {
    Blocked,
    Bad(String),
}

fn pick_file(f: &Value, dir: &Path, kind: Kind) -> Result<(String, DlFile), Pick> {
    let name = f["fileName"].as_str().unwrap_or("");
    if !file_name_ok(kind, name) {
        return Err(Pick::Bad(format!("{} 파일이 아니에요: {name}", kind.label())));
    }
    let Some(url) = f["downloadUrl"].as_str() else { return Err(Pick::Blocked) };
    if !https_host_in(url, &DOWNLOAD_HOSTS) {
        return Err(Pick::Bad("받는 주소가 올바르지 않아요.".into()));
    }
    let sha1 = hash_of(f).ok_or_else(|| Pick::Bad("파일 지문(sha1)이 없어요.".into()))?;
    let size = f["fileLength"].as_u64();
    if size.is_some_and(|s| s > kind.max_bytes()) {
        return Err(Pick::Bad("파일이 너무 커요.".into()));
    }
    Ok((name.to_string(), DlFile { url: url.into(), path: dir.join(name), sha1: Some(sha1), size }))
}

// 받기가 막힌 CurseForge 파일과 지문(sha1)이 똑같은 파일을 Modrinth(cdn.modrinth.com)에서 찾는다. 없으면 None.
async fn modrinth_copy(f: &Value, dir: &Path, kind: Kind) -> Option<(String, DlFile)> {
    let name = f["fileName"].as_str()?;
    let sha1 = hash_of(f)?;
    let size = f["fileLength"].as_u64();
    if size.is_some_and(|s| s > kind.max_bytes()) {
        return None;
    }
    let url = crate::packs::modrinth::urls_by_sha1(std::slice::from_ref(&sha1)).await.remove(&sha1)?;
    Some((name.to_string(), DlFile { url, path: dir.join(name), sha1: Some(sha1), size }))
}

// Modrinth에도 없는 막힌 파일: 내 PC의 똑같은 파일이나 CDN에서 받을 정보 (지문을 모르거나 너무 크면 None)
fn blocked_file(f: &Value, dir: &Path, kind: Kind) -> Option<(String, DlFile)> {
    let name = f["fileName"].as_str().filter(|n| file_name_ok(kind, n))?;
    let sha1 = hash_of(f)?;
    let size = f["fileLength"].as_u64().filter(|s| *s <= kind.max_bytes())?;
    Some((name.to_string(), DlFile { url: crate::packs::blocked::cdn_url(f).unwrap_or_default(), path: dir.join(name), sha1: Some(sha1), size: Some(size) }))
}

const BLOCKED_MSG: &str = "만든 사람이 런처에서 받는 것을 막아 두었어요. CurseForge 페이지에서 직접 받은 뒤 '파일 추가'로 넣어 주세요.";

// 막힌 파일의 사이트 페이지 주소 (열 수 있는 주소는 www.curseforge.com만)
async fn page_url(project_id: &str) -> Option<String> {
    let v = request(&format!("{API}/mods/{project_id}"), None).await.ok()?;
    v["data"]["links"]["websiteUrl"].as_str().filter(|u| https_host_in(u, &["www.curseforge.com"])).map(String::from)
}

async fn blocked_fail(project_id: &str) -> Value {
    let mut r = fail(BLOCKED_MSG);
    if let Some(u) = page_url(project_id).await {
        r["openUrl"] = u.into();
    }
    r
}

pub(super) async fn install(id: &str, kind: Kind, project_id: &str, file_id: &str) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let (inst, _, dir) = match editable(id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_num(project_id) || !safe_num(file_id) {
        return fail("정보가 올바르지 않아요.");
    }
    let mut plan: Vec<(String, DlFile)> = vec![];
    let mut extra: Vec<(String, String, DlFile)> = vec![]; // 막힌 파일: (모드 번호, 이름, 받기 정보)
    let mut notes: Vec<String> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: Vec<(String, Option<String>)> = vec![(project_id.to_string(), Some(file_id.to_string()))];
    while let Some((pid, fid)) = queue.pop() {
        if !seen.insert(pid.clone()) {
            continue;
        }
        if plan.len() + extra.len() >= MAX_MODS_PER_INSTALL {
            notes.push("의존 모드가 너무 많아 일부는 받지 않았어요".into());
            break;
        }
        let main = pid == project_id;
        let file = match fid {
            Some(f) => request(&format!("{API}/mods/{pid}/files/{f}"), None).await.ok().map(|v| v["data"].clone()),
            None => compatible_files(&pid, &inst, kind).await.ok().and_then(|l| l.iter().find(|f| f["releaseType"] == 1).or(l.first()).cloned()),
        };
        let Some(file) = file.filter(|f| f["modId"].as_u64().map(|m| m.to_string()).as_deref() == Some(pid.as_str())) else {
            if main {
                return fail("이 파일의 정보를 받지 못했어요.");
            }
            notes.push(format!("의존 모드 {pid}: 이 인스턴스에 맞는 파일을 찾지 못했어요"));
            continue;
        };
        if !file_compatible(&file, &inst, kind) {
            if main {
                return fail("이 인스턴스의 마인크래프트 버전·모드 로더와 맞지 않는 파일이에요.");
            }
            notes.push(format!("의존 모드 {pid}: 이 인스턴스와 맞지 않아요"));
            continue;
        }
        // 받기가 막힌 파일은 Modrinth에 지문이 똑같은 파일이 있으면 그쪽에서 받는다
        let picked = match pick_file(&file, &dir, kind) {
            Err(Pick::Blocked) => match modrinth_copy(&file, &dir, kind).await {
                Some(p) => Ok(p),
                None => Err(Pick::Blocked),
            },
            r => r,
        };
        match picked {
            Ok((name, f)) => plan.push((name, f)),
            Err(Pick::Blocked) => match blocked_file(&file, &dir, kind) {
                Some((name, f)) => extra.push((pid.clone(), name, f)),
                None if main => return blocked_fail(&pid).await,
                None => notes.push(format!("의존 모드 {pid}: {BLOCKED_MSG}")),
            },
            Err(Pick::Bad(e)) if main => return fail(e),
            Err(Pick::Bad(e)) => notes.push(format!("의존 모드 {pid}: {e}")),
        }
        // 꼭 필요한 의존 모드(relationType 3)는 모드일 때만 따라간다
        if kind == Kind::Mod {
            for d in file["dependencies"].as_array().into_iter().flatten() {
                if d["relationType"] == 3 {
                    if let Some(m) = d["modId"].as_u64().map(|m| m.to_string()).filter(|m| safe_num(m)) {
                        queue.push((m, None));
                    }
                }
            }
        }
    }
    // 같은 이름의 파일이 이미 있으면 받지 않는다 (모드는 꺼 둔 파일 포함)
    let mut files = vec![];
    let mut names = vec![];
    for (name, f) in plan {
        if f.path.exists() || dir.join(format!("{name}.disabled")).exists() {
            notes.push(format!("{name}: 같은 이름의 파일이 이미 있어요"));
        } else {
            names.push(name);
            files.push(f);
        }
    }
    // 막힌 파일을 먼저 받아 본다: 고른 파일(맨 앞)을 못 받으면 의존 모드도 받지 않고 멈춘다
    let sub = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let index = if extra.is_empty() {
        Default::default()
    } else {
        let folders = vec![sub.clone()];
        tauri::async_runtime::spawn_blocking(move || crate::packs::blocked::build_index(&folders)).await.unwrap_or_default()
    };
    for (pid, name, f) in extra {
        if f.path.exists() || dir.join(format!("{name}.disabled")).exists() {
            notes.push(format!("{name}: 같은 이름의 파일이 이미 있어요"));
            continue;
        }
        match crate::packs::blocked::get(&f, &sub, &CancellationToken::new(), &index).await {
            Ok(()) => names.push(name),
            Err(_) if pid == project_id => return blocked_fail(&pid).await,
            Err(_) => notes.push(format!("의존 모드 {pid}: {BLOCKED_MSG}")),
        }
    }
    if names.is_empty() && !notes.is_empty() {
        return fail(notes.join(" / "));
    }
    if let Err(e) = download::download_curseforge(files, "받는 중", CancellationToken::new(), &|_| {}).await {
        return fail(e);
    }
    let mut r = if kind == Kind::Mod { view_async(id.to_string(), dir).await } else { super::instance_packs::view(&dir) };
    r["added"] = json!(names);
    r["skipped"] = json!(notes);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, url: Value) -> Value {
        json!({ "fileName": name, "downloadUrl": url, "hashes": [{ "algo": 1, "value": "c".repeat(40) }], "fileLength": 10, "gameVersions": ["1.20.1", "Fabric"], "modId": 5, "releaseType": 1 })
    }

    #[test]
    fn picks_files_and_reports_blocked() {
        let dir = Path::new("mods");
        let ok = file("a.jar", json!("https://edge.forgecdn.net/files/1/2/a.jar"));
        assert_eq!(pick_file(&ok, dir, Kind::Mod).ok().unwrap().0, "a.jar");
        assert!(matches!(pick_file(&file("a.jar", Value::Null), dir, Kind::Mod), Err(Pick::Blocked)));
        assert_eq!(blocked_file(&file("a.jar", Value::Null), dir, Kind::Mod).unwrap().0, "a.jar");
        assert!(blocked_file(&file("../a.jar", Value::Null), dir, Kind::Mod).is_none() && blocked_file(&json!({ "fileName": "a.jar", "fileLength": 1 }), dir, Kind::Mod).is_none());
        assert!(matches!(pick_file(&file("a.jar", json!("https://evil.example/a.jar")), dir, Kind::Mod), Err(Pick::Bad(_))));
        assert!(matches!(pick_file(&file("../a.jar", json!("https://edge.forgecdn.net/a.jar")), dir, Kind::Mod), Err(Pick::Bad(_))));
        assert!(matches!(pick_file(&file("a.zip", json!("https://edge.forgecdn.net/a.zip")), dir, Kind::Mod), Err(Pick::Bad(_))));
        assert!(pick_file(&file("Pack.zip", json!("https://mediafilez.forgecdn.net/a.zip")), dir, Kind::Resource).is_ok());
    }

    #[test]
    fn compatibility_and_sorting() {
        let inst = Instance { mc_version: "1.20.1".into(), loader: "quilt".into(), ..Default::default() };
        let f = file("a.jar", Value::Null);
        assert!(file_compatible(&f, &inst, Kind::Mod)); // Quilt는 Fabric 모드도 쓴다
        assert!(!file_compatible(&f, &Instance { mc_version: "1.19.4".into(), ..inst.clone() }, Kind::Mod));
        assert!(!file_compatible(&f, &Instance { loader: "forge".into(), ..inst.clone() }, Kind::Mod));
        assert!(file_compatible(&f, &Instance { loader: "vanilla".into(), ..inst.clone() }, Kind::Resource)); // 팩은 로더를 보지 않는다
        assert_eq!((sort_field("downloads", false), sort_field("", true), sort_field("", false), sort_field("newest", true)), ("6", "1", "6", "11"));
        assert_eq!((sort_field("name", false), sort_field("author", false), sort_field("category", false), sort_field("gameversion", false), sort_field("popularity", false)), ("4", "5", "7", "8", "2"));
        assert!(safe_num("123") && !safe_num("12a") && !safe_num(""));
        assert_eq!((loader_type("quilt"), loader_type("neoforge"), loader_type("vanilla")), (Some("4"), Some("6"), None));
    }
}
