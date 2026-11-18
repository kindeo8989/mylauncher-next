// 인스턴스 관리 화면의 "모드 찾기": Modrinth에서 이 인스턴스(마인크래프트 버전 + 모드 로더)에 맞는 모드를 찾아 받는다. API 열쇠가 필요 없다.
// 받는 주소는 cdn.modrinth.com(https)만, 파일은 지문(sha1)을 확인하고, 파일 이름은 .jar만 받는다. 꼭 필요한 다른 모드(의존 모드)도 같이 받는다.
// 이미 들어 있는 모드는 파일 지문으로 Modrinth에 물어서 알아내 중복해서 받지 않는다. 서버 인스턴스·바닐라 인스턴스·게임 실행 중에는 쓰지 않는다.
use super::instance_mods::view_async;
use super::list::local_mod_name;
use crate::core::http;
use crate::game::download::{self, DlFile};
use crate::game::instance::{self, Instance};
use crate::packs::{https_host_in, is_sha1, MAX_API_BYTES};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const API: &str = "https://api.modrinth.com/v2";
const MAX_MOD_BYTES: u64 = 512 * 1024 * 1024;
const MAX_MODS_PER_INSTALL: usize = 25; // 의존 모드를 따라가다 한없이 늘어나지 않게
const MAX_HASHED_JARS: usize = 1000;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

async fn get(url: &str) -> Result<Value, String> {
    http::get_json_limited(&http::client(), url, MAX_API_BYTES, Duration::from_secs(20)).await.map_err(|e| format!("Modrinth에서 받지 못했어요. ({e})"))
}

// Modrinth의 모드 로더 이름들 (Quilt는 Fabric 모드도 쓴다). 로더가 없는 바닐라는 None.
pub fn loaders_of(loader: &str) -> Option<Vec<&'static str>> {
    match loader {
        "forge" => Some(vec!["forge"]),
        "neoforge" => Some(vec!["neoforge"]),
        "fabric" => Some(vec!["fabric"]),
        "quilt" => Some(vec!["quilt", "fabric"]),
        _ => None,
    }
}

// Modrinth의 프로젝트·버전 id는 영문·숫자뿐이다. 주소에 넣기 전에 검사한다.
fn safe_mid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

// 인스턴스와 로더 이름들, mods 폴더. 안 되는 인스턴스는 이유를 오류로.
fn target(id: &str) -> Result<(Instance, Vec<&'static str>, PathBuf), String> {
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if inst.managed.is_some() {
        return Err("서버 인스턴스의 모드는 서버 목록이 정해요. 여기서 받을 수 없어요.".into());
    }
    let loaders = loaders_of(&inst.loader).ok_or("바닐라 인스턴스에는 모드를 넣을 수 없어요. 버전 탭에서 모드 로더를 먼저 고르세요.")?;
    let dir = instance::dir_of(&inst.id).join("mods");
    Ok((inst, loaders, dir))
}

fn editable(id: &str) -> Result<(Instance, Vec<&'static str>, PathBuf), String> {
    let t = target(id)?;
    if crate::game::is_running() {
        return Err("게임이 켜져 있거나 받는 중에는 받을 수 없어요.".into());
    }
    Ok(t)
}

fn version_row(x: &Value) -> Value {
    json!({ "id": x["id"], "name": x["name"], "number": x["version_number"], "type": x["version_type"], "date": x["date_published"], "mc": x["game_versions"] })
}

#[tauri::command]
pub async fn inst_mod_search(id: String, query: String, offset: u32) -> Value {
    let (inst, loaders, _) = match target(&id) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let cats: Vec<String> = loaders.iter().map(|l| format!("categories:{l}")).collect();
    // 마인크래프트 버전·로더가 맞고, 내 PC(클라이언트)에서 쓰는 모드만
    let facets = json!([["project_type:mod"], [format!("versions:{}", inst.mc_version)], cats, ["client_side:required", "client_side:optional"]]).to_string();
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = match url::Url::parse_with_params(&format!("{API}/search"), &[("query", query.as_str()), ("facets", &facets), ("limit", "20"), ("offset", &offset.to_string()), ("index", index)]) {
        Ok(u) => u,
        Err(e) => return fail(e.to_string()),
    };
    match get(url.as_str()).await {
        Err(e) => fail(e),
        Ok(v) => {
            let hits: Vec<Value> = v["hits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|h| json!({ "id": h["project_id"], "title": h["title"], "description": h["description"], "icon": h["icon_url"], "downloads": h["downloads"], "author": h["author"] }))
                .collect();
            json!({ "ok": true, "hits": hits, "total": v["total_hits"] })
        }
    }
}

// 이 인스턴스에 맞는 버전들 (최신 순)
async fn compatible_versions(project_id: &str, inst: &Instance, loaders: &[&str]) -> Result<Vec<Value>, String> {
    let url = url::Url::parse_with_params(
        &format!("{API}/project/{project_id}/version"),
        &[("loaders", json!(loaders).to_string()), ("game_versions", json!([inst.mc_version]).to_string())],
    )
    .map_err(|e| e.to_string())?;
    Ok(get(url.as_str()).await?.as_array().cloned().unwrap_or_default())
}

#[tauri::command]
pub async fn inst_mod_versions(id: String, project_id: String) -> Value {
    let (inst, loaders, _) = match target(&id) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_mid(&project_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    match compatible_versions(&project_id, &inst, &loaders).await {
        Err(e) => fail(e),
        Ok(list) => json!({ "ok": true, "versions": list.iter().take(50).map(version_row).collect::<Vec<_>>() }),
    }
}

// 버전 하나에서 받을 파일: (파일 이름, 받기 정보)
fn pick_file(v: &Value, dir: &std::path::Path) -> Result<(String, DlFile), String> {
    let files = v["files"].as_array().ok_or("받을 파일 정보가 없어요.")?;
    let f = files.iter().find(|f| f["primary"] == true).or(files.first()).ok_or("받을 파일 정보가 없어요.")?;
    let name = f["filename"].as_str().unwrap_or("");
    let name = match local_mod_name(name) {
        Some((base, false)) if base == name => base,
        _ => return Err(format!("모드(.jar) 파일이 아니에요: {name}")),
    };
    let url = f["url"].as_str().filter(|u| https_host_in(u, &["cdn.modrinth.com"])).ok_or("받는 주소가 올바르지 않아요.")?;
    let sha1 = f["hashes"]["sha1"].as_str().filter(|s| is_sha1(s)).ok_or("파일 지문(sha1)이 없어요.")?;
    let size = f["size"].as_u64();
    if size.is_some_and(|s| s > MAX_MOD_BYTES) {
        return Err("파일이 너무 커요.".into());
    }
    Ok((name.clone(), DlFile { url: url.into(), path: dir.join(&name), sha1: Some(sha1.to_lowercase()), size }))
}

async fn post_json(path: &str, body: &Value) -> Result<Value, String> {
    let r = http::client().post(format!("{API}/{path}")).json(body).timeout(Duration::from_secs(30)).send().await.map_err(|e| format!("Modrinth에서 받지 못했어요. ({})", http::short_error(&e)))?;
    if !r.status().is_success() {
        return Err(format!("Modrinth에서 받지 못했어요. (HTTP {})", r.status().as_u16()));
    }
    if r.content_length().is_some_and(|n| n as usize > MAX_API_BYTES) {
        return Err("Modrinth의 응답이 너무 커요.".into());
    }
    r.json::<Value>().await.map_err(|e| format!("Modrinth의 응답을 읽지 못했어요. ({e})"))
}

// 이 버전이 인스턴스의 마인크래프트 버전과 모드 로더에 맞는지
fn compatible(v: &Value, inst: &Instance, loaders: &[&str]) -> bool {
    v["game_versions"].as_array().is_some_and(|g| g.iter().any(|x| x == inst.mc_version.as_str())) && v["loaders"].as_array().is_some_and(|l| l.iter().any(|x| loaders.iter().any(|w| x == w)))
}

// mods 폴더의 모든 모드 파일(켜 둔 것·꺼 둔 것)의 (파일 이름, sha1)
async fn hash_jars(dir: PathBuf) -> Vec<(String, String)> {
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
        rd.flatten()
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .filter(|e| local_mod_name(&e.file_name().to_string_lossy()).is_some())
            .take(MAX_HASHED_JARS)
            .filter_map(|e| Some((e.file_name().to_string_lossy().to_string(), download::sha1_file(&e.path())?)))
            .collect()
    })
    .await
    .unwrap_or_default()
}

// 업데이트 확인: 들어 있는 모드 파일의 지문으로 Modrinth에 물어, 이 인스턴스에 맞는 더 새 버전이 있는 모드를 돌려준다.
// Modrinth에 없는 모드(직접 넣은 것)는 목록에 나오지 않는다. 돌려주는 값: { updates: [{ file, versionId, number, type, size }] }
#[tauri::command]
pub async fn inst_mods_check_updates(id: String) -> Value {
    let (inst, loaders, dir) = match target(&id) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let hashed = hash_jars(dir).await;
    if hashed.is_empty() {
        return json!({ "ok": true, "updates": [] });
    }
    let hashes: Vec<&String> = hashed.iter().map(|h| &h.1).collect();
    let latest = match post_json("version_files/update", &json!({ "hashes": hashes, "algorithm": "sha1", "loaders": loaders, "game_versions": [inst.mc_version] })).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut updates = vec![];
    for (file, hash) in &hashed {
        let Some(v) = latest.get(hash) else { continue };
        let files = v["files"].as_array().cloned().unwrap_or_default();
        let Some(f) = files.iter().find(|f| f["primary"] == true).or(files.first()) else { continue };
        // 같은 파일이면 최신이다
        if f["hashes"]["sha1"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(hash)) || !compatible(v, &inst, &loaders) {
            continue;
        }
        let Some(vid) = v["id"].as_str().filter(|s| safe_mid(s)) else { continue };
        updates.push(json!({ "file": file, "versionId": vid, "number": v["version_number"], "type": v["version_type"], "size": f["size"] }));
    }
    json!({ "ok": true, "updates": updates })
}

// 모드 하나를 새 버전으로 바꾼다: 새 파일을 받아 지문을 확인한 뒤 옛 파일을 휴지통으로 보낸다. 꺼 둔 모드면 새 파일도 꺼 둔 채로 둔다.
// 같은 프로젝트의 버전만 받는다 (지금 파일의 지문으로 프로젝트를 확인). 새 버전이 따로 필요로 하는 의존 모드는 받지 않는다.
#[tauri::command]
pub async fn inst_mod_update(id: String, file_name: String, version_id: String) -> Value {
    let (inst, loaders, dir) = match editable(&id) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let Some((old_base, was_disabled)) = local_mod_name(&file_name) else { return fail("바꿀 수 없는 파일 이름이에요.") };
    if !safe_mid(&version_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    let old_path = dir.join(&file_name);
    if !old_path.is_file() {
        return fail("모드 파일을 찾지 못했어요.");
    }
    let p = old_path.clone();
    let Some(old_hash) = tauri::async_runtime::spawn_blocking(move || download::sha1_file(&p)).await.ok().flatten() else { return fail("모드 파일을 읽지 못했어요.") };
    let cur = match post_json("version_files", &json!({ "hashes": [old_hash], "algorithm": "sha1" })).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let Some(project) = cur[&old_hash]["project_id"].as_str().map(String::from) else { return fail("Modrinth에 없는 모드라서 업데이트할 수 없어요.") };
    let v = match get(&format!("{API}/version/{version_id}")).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    if v["project_id"] != project.as_str() || !compatible(&v, &inst, &loaders) {
        return fail("이 모드의 새 버전이 아니거나, 이 인스턴스와 맞지 않는 버전이에요.");
    }
    let (new_name, file) = match pick_file(&v, &dir) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let renamed = new_name != old_base;
    if renamed && (dir.join(&new_name).exists() || dir.join(format!("{new_name}.disabled")).exists()) {
        return fail(format!("{new_name} 파일이 이미 있어서 바꿀 수 없어요."));
    }
    if let Err(e) = download::download_all(vec![file], "모드 받는 중", true, CancellationToken::new(), &|_| {}).await {
        return fail(e);
    }
    let mut note = String::new();
    if renamed && crate::core::system::move_to_trash(&old_path).is_err() {
        note = format!("새 버전은 받았지만 옛 파일({file_name})을 휴지통으로 보내지 못했어요. 직접 지워 주세요.");
    }
    if was_disabled {
        if let Err(e) = super::list::rename_local_mod(dir.parent().unwrap_or(&dir), &new_name, false) {
            note = format!("{note} 꺼 둔 상태로 두지 못했어요: {e}");
        }
    }
    let mut r = view_async(id, dir).await;
    r["updated"] = json!(new_name);
    if !note.is_empty() {
        r["skipped"] = json!([note.trim()]);
    }
    r
}

// 이미 들어 있는 모드(켜 둔 것·꺼 둔 것)의 Modrinth 프로젝트 id들. 파일 지문으로 묻고, 못 알아내면 빈 목록 (그러면 같은 파일 이름만 건너뛴다).
async fn installed_projects(dir: PathBuf) -> HashSet<String> {
    let hashes: Vec<String> = hash_jars(dir).await.into_iter().map(|h| h.1).collect();
    if hashes.is_empty() {
        return HashSet::new();
    }
    let res = post_json("version_files", &json!({ "hashes": hashes, "algorithm": "sha1" })).await;
    res.ok().and_then(|v| v.as_object().map(|o| o.values().filter_map(|x| x["project_id"].as_str().map(String::from)).collect())).unwrap_or_default()
}

#[tauri::command]
pub async fn inst_mod_install(id: String, project_id: String, version_id: String) -> Value {
    let (inst, loaders, dir) = match editable(&id) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_mid(&project_id) || !safe_mid(&version_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    let installed = installed_projects(dir.clone()).await;
    if installed.contains(&project_id) {
        return fail("이 모드는 이미 들어 있어요. (다른 버전일 수 있어요) 바꾸려면 먼저 모드 목록에서 지워 주세요.");
    }
    // 받을 목록 만들기: 고른 버전 + 꼭 필요한 의존 모드 (이 인스턴스에 맞는 최신 버전)
    let mut plan: Vec<(String, String, DlFile)> = vec![]; // (프로젝트 id, 파일 이름, 받기 정보)
    let mut seen: HashSet<String> = HashSet::new();
    let mut missing: Vec<String> = vec![];
    let mut queue: Vec<(String, Option<String>)> = vec![(project_id.clone(), Some(version_id))];
    while let Some((pid, vid)) = queue.pop() {
        if !seen.insert(pid.clone()) || installed.contains(&pid) {
            continue;
        }
        if plan.len() >= MAX_MODS_PER_INSTALL {
            missing.push("의존 모드가 너무 많아 일부는 받지 않았어요".into());
            break;
        }
        let version = match vid {
            Some(v) => get(&format!("{API}/version/{v}")).await.ok(),
            None => compatible_versions(&pid, &inst, &loaders).await.ok().and_then(|l| l.iter().find(|x| x["version_type"] == "release").or(l.first()).cloned()),
        };
        let Some(v) = version.filter(|v| v["project_id"] == pid.as_str()) else {
            if pid == project_id {
                return fail("이 모드의 버전 정보를 받지 못했어요.");
            }
            missing.push(format!("의존 모드 {pid}: 이 인스턴스에 맞는 버전을 찾지 못했어요"));
            continue;
        };
        let compatible = compatible(&v, &inst, &loaders);
        if !compatible {
            if pid == project_id {
                return fail("이 인스턴스의 마인크래프트 버전·모드 로더와 맞지 않는 버전이에요.");
            }
            missing.push(format!("의존 모드 {pid}: 이 인스턴스와 맞지 않아요"));
            continue;
        }
        match pick_file(&v, &dir) {
            Ok((name, file)) => plan.push((pid.clone(), name, file)),
            Err(e) => {
                if pid == project_id {
                    return fail(e);
                }
                missing.push(format!("의존 모드 {pid}: {e}"));
                continue;
            }
        }
        for d in v["dependencies"].as_array().into_iter().flatten() {
            if d["dependency_type"] != "required" {
                continue;
            }
            if let Some(dp) = d["project_id"].as_str().filter(|p| safe_mid(p)) {
                queue.push((dp.to_string(), d["version_id"].as_str().filter(|x| safe_mid(x)).map(String::from)));
            }
        }
    }
    // 같은 이름의 파일이 이미 있으면 받지 않는다 (꺼 둔 파일 포함)
    let mut files = vec![];
    let mut names = vec![];
    let mut skipped = vec![];
    for (_, name, f) in plan {
        if f.path.exists() || dir.join(format!("{name}.disabled")).exists() {
            skipped.push(format!("{name}: 같은 이름의 파일이 이미 있어요"));
        } else {
            names.push(name);
            files.push(f);
        }
    }
    if !files.is_empty() {
        if let Err(e) = download::download_all(files, "모드 받는 중", true, CancellationToken::new(), &|_| {}).await {
            return fail(e);
        }
    }
    let mut r = view_async(id, dir).await;
    r["added"] = json!(names);
    missing.extend(skipped);
    r["skipped"] = json!(missing);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_names_and_ids() {
        assert_eq!(loaders_of("quilt"), Some(vec!["quilt", "fabric"]));
        assert_eq!(loaders_of("forge"), Some(vec!["forge"]));
        assert!(loaders_of("vanilla").is_none());
        assert!(safe_mid("AANobbMI") && !safe_mid("../x") && !safe_mid("") && !safe_mid("a/b"));
    }

    #[test]
    fn picks_only_safe_files() {
        let sha = "b".repeat(40);
        let dir = std::path::Path::new("mods");
        let ok = json!({ "files": [{ "primary": true, "filename": "a-1.0.jar", "url": "https://cdn.modrinth.com/data/x/a.jar", "hashes": { "sha1": sha }, "size": 10 }] });
        assert_eq!(pick_file(&ok, dir).unwrap().0, "a-1.0.jar");
        for bad in [
            json!({ "files": [{ "filename": "a.jar", "url": "https://evil.example/a.jar", "hashes": { "sha1": sha } }] }),
            json!({ "files": [{ "filename": "../a.jar", "url": "https://cdn.modrinth.com/a.jar", "hashes": { "sha1": sha } }] }),
            json!({ "files": [{ "filename": "a.zip", "url": "https://cdn.modrinth.com/a.zip", "hashes": { "sha1": sha } }] }),
            json!({ "files": [{ "filename": "a.jar", "url": "https://cdn.modrinth.com/a.jar", "hashes": {} }] }),
            json!({ "files": [{ "filename": "a.jar", "url": "https://cdn.modrinth.com/a.jar", "hashes": { "sha1": sha }, "size": 99999999999u64 }] }),
        ] {
            assert!(pick_file(&bad, dir).is_err());
        }
    }

    // 실제 서버 확인 (평소엔 건너뜀): cargo test live_find_mods -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_find_mods() {
        let inst = Instance { mc_version: "1.20.1".into(), loader: "fabric".into(), ..Default::default() };
        let loaders = loaders_of("fabric").unwrap();
        let vs = compatible_versions("AANobbMI", &inst, &loaders).await.unwrap(); // Sodium
        println!("sodium versions {}, newest {}", vs.len(), vs[0]["version_number"]);
        let (name, f) = pick_file(&vs[0], std::path::Path::new("mods")).unwrap();
        println!("{name} {} {:?}", f.url, f.size);
    }
}
