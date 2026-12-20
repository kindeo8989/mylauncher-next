// 서버의 월드: 서버 폴더 바로 아래에서 level.dat가 있는 폴더가 월드다. server.properties의 level-name이 지금 쓰는 월드.
// 백업·지우기·"이 월드로 쓰기"는 서버가 꺼져 있을 때만 한다 (켜져 있으면 파일을 쓰는 중이다).
// 하는 동안에는 그 서버를 잡아 둬서(run::WorldOp) 자동 다시 켜기·친구가 켜기·직접 켜기가 끼어들지 못한다. 잡은 열쇠는 끝나거나 오류가 나면 저절로 풀린다.
use super::{model, props, run};
use crate::core::system;
use crate::game::backup;
use crate::game::instance_files::{copy_dir, dir_size, is_real_dir, mtime_ms, world_icon, BACKUP_PREFIX, MAX_BACKUP_BYTES};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX_WORLDS: usize = 100;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

pub fn level_name(dir: &Path) -> String {
    std::fs::read(dir.join("server.properties")).ok().and_then(|b| props::get(&String::from_utf8_lossy(&b), "level-name")).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "world".into())
}

// Paper·Purpur·Folia는 지옥·디 엔드를 <월드>_nether·<월드>_the_end 폴더에 따로 둔다. 월드를 지우고 백업할 때 같이 다룬다.
const DIM_SUFFIXES: [&str; 2] = ["_nether", "_the_end"];

fn dimension_folders(dir: &Path, name: &str) -> Vec<PathBuf> {
    DIM_SUFFIXES.iter().map(|s| dir.join(format!("{name}{s}"))).filter(|p| is_real_dir(p)).collect()
}

// 다른 월드의 지옥·디 엔드 폴더인지 (그러면 월드 목록에 따로 보이지 않는다)
fn is_dimension_of_other(dir: &Path, name: &str) -> bool {
    DIM_SUFFIXES.iter().filter_map(|s| name.strip_suffix(s)).any(|base| !base.is_empty() && dir.join(base).join("level.dat").is_file())
}

// 서버 폴더 바로 아래의 월드 폴더들 (지금 쓰는 것이 위, 나머지는 최근에 한 순서)
pub fn list_worlds(dir: &Path) -> Vec<Value> {
    let active = level_name(dir);
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(bool, i64, Value)> = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        if !backup::is_safe_world_name(&name) || !is_real_dir(&p) || !p.join("level.dat").is_file() || is_dimension_of_other(dir, &name) {
            continue;
        }
        let played = mtime_ms(&p.join("level.dat")).max(0);
        let is_active = name == active;
        out.push((is_active, played, json!({ "name": name, "size": dir_size(&p), "playedMs": played, "icon": world_icon(&p), "active": is_active })));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    out.into_iter().take(MAX_WORLDS).map(|x| x.2).collect()
}

// 화면에서 온 월드 이름은 믿지 않는다: 안전한 이름이고, 서버 폴더 바로 아래에 있고, level.dat가 있는 폴더만
pub fn world_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let p = dir.join(name);
    if !backup::is_safe_world_name(name) || !is_real_dir(&p) || !p.join("level.dat").is_file() {
        return Err("월드를 찾지 못했어요.".into());
    }
    Ok(p)
}

fn guard(id: &str) -> Result<(PathBuf, run::WorldOp), String> {
    model::read(id).ok_or("서버를 찾지 못했어요.")?;
    let op = run::begin_world_op(id)?; // 켜져 있거나 받는 중이면 여기서 거절한다
    Ok((model::dir_of(id), op))
}

async fn view(dir: PathBuf) -> Value {
    let active = level_name(&dir);
    let list = tauri::async_runtime::spawn_blocking(move || list_worlds(&dir)).await.unwrap_or_default();
    json!({ "ok": true, "worlds": list, "levelName": active })
}

#[tauri::command]
pub async fn server_worlds_list(id: String) -> Value {
    if model::read(&id).is_none() {
        return fail("서버를 찾지 못했어요.");
    }
    view(model::dir_of(&id)).await
}

#[tauri::command]
pub async fn server_world_delete(id: String, name: String) -> Value {
    let (dir, _op) = match guard(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let p = match world_path(&dir, &name) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let mut all = dimension_folders(&dir, &name);
    all.insert(0, p);
    if !matches!(tauri::async_runtime::spawn_blocking(move || all.iter().try_for_each(|p| system::move_dir_to_trash_warn(p))).await, Ok(Ok(()))) {
        return fail("휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.");
    }
    view(dir).await
}

// 백업: 서버 폴더의 mylauncher-backups\world-<이름>-<날짜>\ 로 복사한다
#[tauri::command]
pub async fn server_world_backup(id: String, name: String) -> Value {
    let (dir, _op) = match guard(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let p = match world_path(&dir, &name) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let root = dir.join(backup::BACKUP_DIR);
    let extras = dimension_folders(&dir, &name); // Paper 계열의 지옥·디 엔드 폴더도 같이 담는다
    let label = format!("{BACKUP_PREFIX}{name}-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let done = label.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let (tmp, dest) = (root.join(format!(".tmp-{label}")), root.join(&label));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut budget = MAX_BACKUP_BYTES;
        let mut res = copy_dir(&p, &tmp, &mut budget);
        for extra in &extras {
            if res.is_ok() {
                res = copy_dir(extra, &tmp.join(extra.file_name().unwrap_or_default()), &mut budget);
            }
        }
        let res = res.and_then(|_| std::fs::rename(&tmp, &dest).map_err(|e| e.to_string()));
        if res.is_err() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        res
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(()) => {
            let mut v = view(dir).await;
            v["backup"] = done.into();
            v
        }
        Err(e) => fail(format!("백업하지 못했어요. ({e})")),
    }
}

// "이 월드로 쓰기": server.properties의 level-name을 바꾼다 (다음에 켤 때부터)
#[tauri::command]
pub async fn server_world_activate(id: String, name: String) -> Value {
    let (dir, _op) = match guard(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    if let Err(e) = world_path(&dir, &name) {
        return fail(e);
    }
    let file = dir.join("server.properties");
    let bytes = match props::read_file(&file) {
        Ok(b) => b.unwrap_or_default(), // 파일이 없을 때만 빈 글. 못 읽으면 멈춘다 (다른 설정이 사라지지 않게)
        Err(e) => return fail(e),
    };
    let new_bytes = match props::apply_bytes(&bytes, &[("level-name".into(), name)]) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if let Err(e) = crate::core::jsonfile::write_atomic(&file, &new_bytes) {
        return fail(e);
    }
    view(dir).await
}

// 서버 폴더의 백업 폴더 열기
#[tauri::command]
pub fn server_backups_open_folder(app: tauri::AppHandle, id: String) -> String {
    if model::read(&id).is_none() {
        return "서버를 찾지 못했어요.".into();
    }
    let root = model::dir_of(&id).join(backup::BACKUP_DIR);
    let _ = std::fs::create_dir_all(&root);
    system::open_path(&app, &root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-srv-worlds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn world(d: &Path, name: &str) {
        std::fs::create_dir_all(d.join(name)).unwrap();
        std::fs::write(d.join(name).join("level.dat"), b"x").unwrap();
    }

    #[test]
    fn nether_and_end_folders_follow_their_world() {
        let d = tmp("dims");
        world(&d, "world");
        world(&d, "world_nether"); // 옛 Paper는 level.dat가 있기도 하다
        std::fs::create_dir_all(d.join("world_the_end")).unwrap();
        world(&d, "lonely_nether"); // 짝이 되는 월드가 없으면 그냥 월드
        assert_eq!(dimension_folders(&d, "world").len(), 2);
        assert!(dimension_folders(&d, "lonely").len() == 1 && dimension_folders(&d, "none").is_empty());
        let names: Vec<String> = list_worlds(&d).iter().map(|w| w["name"].as_str().unwrap().to_string()).collect();
        assert!(names.contains(&"world".to_string()) && names.contains(&"lonely_nether".to_string()) && !names.contains(&"world_nether".to_string()));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_folders_with_level_dat_and_active_first() {
        let d = tmp("list");
        world(&d, "world");
        world(&d, "second");
        std::fs::create_dir_all(d.join("mods")).unwrap(); // level.dat 없는 폴더는 월드가 아니다
        std::fs::write(d.join("server.properties"), "level-name=second\n").unwrap();
        let l = list_worlds(&d);
        let names: Vec<_> = l.iter().map(|w| w["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, vec!["second", "world"]);
        assert_eq!(l[0]["active"], true);
        assert_eq!(l[1]["active"], false);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn world_names_are_checked() {
        let d = tmp("path");
        world(&d, "world");
        std::fs::create_dir_all(d.join("mods")).unwrap();
        assert!(world_path(&d, "world").is_ok());
        assert!(world_path(&d, "mods").is_err()); // level.dat 없음
        assert!(world_path(&d, "..").is_err());
        assert!(world_path(&d, "a/b").is_err());
        assert!(world_path(&d, "nothere").is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn default_level_name() {
        let d = tmp("level");
        assert_eq!(level_name(&d), "world");
        std::fs::write(d.join("server.properties"), "level-name=내 월드\n").unwrap();
        assert_eq!(level_name(&d), "내 월드");
        let _ = std::fs::remove_dir_all(d);
    }
}
