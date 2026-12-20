// "이 인스턴스로 서버 만들기": 인스턴스와 같은 마인크래프트 버전·모드 로더로 서버를 만들고 모드를 복사한다.
// 손님(클라이언트) 전용 모드(Modrinth의 server_side=unsupported)는 서버에서 문제를 일으키므로 기본으로 뺀다. 고르는 것은 화면.
use super::{install, model};
use crate::core::http;
use crate::game::{download, instance};
use crate::mods::list::local_mod_name;
use crate::packs::{modrinth, MAX_API_BYTES};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

const MAX_MODS: usize = 1000;
const CHUNK: usize = 100;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 인스턴스의 켜진 모드 파일 이름들
fn mod_files(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir.join("mods")) else { return vec![] };
    let mut v: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| matches!(local_mod_name(n), Some((_, false))))
        .take(MAX_MODS)
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

// 파일 지문(sha1)으로 Modrinth에 물어 모드마다 (이름, server_side)를 낸다. 못 찾은 모드는 맵에 없다.
pub async fn server_sides(hashes: &[(String, String)]) -> Option<HashMap<String, (String, String)>> {
    let mut project_of: HashMap<String, String> = HashMap::new(); // 파일 → 프로젝트
    for part in hashes.chunks(CHUNK) {
        let list: Vec<&String> = part.iter().map(|h| &h.1).collect();
        let res = http::client().post(format!("{}/version_files", modrinth::API)).json(&json!({ "hashes": list, "algorithm": "sha1" })).timeout(Duration::from_secs(30)).send().await.ok()?;
        if !res.status().is_success() || res.content_length().is_some_and(|n| n as usize > MAX_API_BYTES) {
            return None;
        }
        let v: Value = http::read_json_limited(res, MAX_API_BYTES).await.ok()?;
        for (file, sha) in part {
            if let Some(p) = v[sha]["project_id"].as_str().filter(|p| !p.is_empty() && p.len() <= 32 && p.chars().all(|c| c.is_ascii_alphanumeric())) {
                project_of.insert(file.clone(), p.to_string());
            }
        }
    }
    let mut ids: Vec<&String> = project_of.values().collect();
    ids.sort();
    ids.dedup();
    let mut info: HashMap<String, (String, String)> = HashMap::new(); // 프로젝트 → (이름, server_side)
    for part in ids.chunks(CHUNK) {
        let url = url::Url::parse_with_params(&format!("{}/projects", modrinth::API), &[("ids", json!(part).to_string())]).ok()?;
        for p in modrinth::get(url.as_str()).await.ok()?.as_array().into_iter().flatten() {
            if let Some(id) = p["id"].as_str() {
                info.insert(id.into(), (p["title"].as_str().unwrap_or("").to_string(), p["server_side"].as_str().unwrap_or("").to_string()));
            }
        }
    }
    Some(project_of.into_iter().filter_map(|(f, p)| Some((f, info.get(&p)?.clone()))).collect())
}

// 만들기 전에 보여 줄 목록: { file, name?, clientOnly, known }
#[tauri::command]
pub async fn server_from_instance_plan(id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    if !install::SUPPORTED.contains(&inst.loader.as_str()) {
        return fail("이 모드 로더는 서버를 만들 수 없어요.");
    }
    let dir = instance::dir_of(&id);
    let files = mod_files(&dir);
    let d = dir.clone();
    let list = files.clone();
    let hashes: Vec<(String, String)> =
        tauri::async_runtime::spawn_blocking(move || list.into_iter().filter_map(|f| Some((f.clone(), download::sha1_file(&d.join("mods").join(&f))?))).collect()).await.unwrap_or_default();
    let found = if hashes.is_empty() { Some(HashMap::new()) } else { server_sides(&hashes).await };
    let looked = found.is_some();
    let found = found.unwrap_or_default();
    let mods: Vec<Value> = files
        .iter()
        .map(|f| match found.get(f) {
            Some((name, side)) => json!({ "file": f, "name": name, "clientOnly": side == "unsupported", "known": true }),
            None => json!({ "file": f, "clientOnly": false, "known": false }),
        })
        .collect();
    json!({ "ok": true, "name": inst.name, "mcVersion": inst.mc_version, "loader": inst.loader, "loaderVersion": inst.loader_version, "mods": mods, "looked": looked })
}

// 서버를 만들고 고른 모드를 복사한 뒤 서버 파일을 받기 시작한다.
// 모드가 크면 복사가 몇 초 걸린다. 창을 맡은 일꾼(메인 스레드)에서 하면 그동안 창이 멈추므로 따로 돌린다.
#[tauri::command]
pub async fn server_from_instance(app: tauri::AppHandle, id: String, name: String, skip: Vec<String>) -> Value {
    tauri::async_runtime::spawn_blocking(move || create_from(app, id, name, skip)).await.unwrap_or_else(|e| fail(e.to_string()))
}

fn create_from(app: tauri::AppHandle, id: String, name: String, skip: Vec<String>) -> Value {
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let taken: Vec<u16> = model::list().iter().map(|s| s.port).collect();
    let s = match model::create(&name, &inst.mc_version, &inst.loader, &inst.loader_version, model::next_free_port(&taken)) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let from = instance::dir_of(&id).join("mods");
    let to = model::dir_of(&s.id).join("mods");
    let (mut copied, mut failed) = (0usize, vec![]);
    if inst.loader != "vanilla" {
        if let Err(e) = std::fs::create_dir_all(&to) {
            return fail(e.to_string());
        }
        (copied, failed) = copy_mods(&from, &to, &mod_files(&instance::dir_of(&id)), &skip);
    }
    let mut r = super::server_install(app, s.id.clone());
    if r["ok"] == true {
        r["created"] = s.id.into();
        r["copied"] = copied.into();
        r["failed"] = json!(failed); // 넣지 못한 모드 이름 (화면이 알려 준다)
    }
    r
}

// 고른 모드를 서버 폴더로 복사한다. (복사한 개수, 복사하지 못한 모드 이름들). 목록에서 온 이름만 쓰므로 경로가 섞일 수 없다.
fn copy_mods(from: &Path, to: &Path, files: &[String], skip: &[String]) -> (usize, Vec<String>) {
    let (mut copied, mut failed) = (0usize, vec![]);
    for f in files {
        if skip.contains(f) {
            continue;
        }
        if std::fs::copy(from.join(f), to.join(f)).is_ok() {
            copied += 1;
        } else {
            failed.push(f.clone());
        }
    }
    (copied, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_reports_mods_it_could_not_copy() {
        let d = std::env::temp_dir().join(format!("mlw-from-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (from, to) = (d.join("from"), d.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("a.jar"), b"a").unwrap();
        std::fs::write(from.join("skipme.jar"), b"s").unwrap();
        // b.jar는 목록에는 있지만 파일이 없다(복사 못 함의 흉내: 읽을 수 없는 파일)
        let files: Vec<String> = ["a.jar", "b.jar", "skipme.jar"].iter().map(|s| s.to_string()).collect();
        let (copied, failed) = copy_mods(&from, &to, &files, &["skipme.jar".to_string()]);
        assert_eq!((copied, failed.as_slice()), (1, &["b.jar".to_string()][..]));
        assert!(to.join("a.jar").is_file() && !to.join("skipme.jar").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
