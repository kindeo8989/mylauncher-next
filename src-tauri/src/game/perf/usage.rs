// 게임 폴더 용량 보기와 로그·충돌 보고서 정리.
// 용량은 폴더 안을 한 번 훑어서 센다 (바로가기·링크는 따라가지 않는다). 정리는 로그와 충돌 보고서 파일만 지우고, 월드·모드·백업은 건드리지 않는다.
use crate::game::library;
use serde_json::{json, Value};
use std::path::Path;
use tauri::AppHandle;

// 폴더 안 일반 파일의 크기를 모두 더한다. 심볼릭 링크·정션은 따라가지 않고 세지 않는다. 읽을 수 없는 곳은 건너뛴다.
pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    total
}

// 게임 폴더 맨 위 항목별 크기. 폴더 안은 여기서 한 번만 훑는다 (여러 폴더를 동시에).
struct Tops {
    total: u64,
    by_name: std::collections::HashMap<String, u64>, // 이름(소문자) → 바이트
}

fn measure_tops(game: &Path) -> Tops {
    let entries: Vec<_> = std::fs::read_dir(game).map(|rd| rd.flatten().collect()).unwrap_or_default();
    let sizes = crate::core::system::par_map(&entries, |e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Ok(ft) = e.file_type() else { return (name, 0, false) };
        if ft.is_symlink() {
            // 링크는 합계에 넣지 않는다. 항목 폴더(saves 등)를 연결해 둔 경우 그 항목에는 크기를 보여 준다.
            (name, dir_size(&e.path()), false)
        } else if ft.is_dir() {
            (name, dir_size(&e.path()), true)
        } else {
            (name, e.metadata().map(|m| m.len()).unwrap_or(0), true)
        }
    });
    let total = sizes.iter().filter(|s| s.2).map(|s| s.1).sum();
    Tops { total, by_name: sizes.into_iter().map(|s| (s.0, s.1)).collect() }
}

// 게임 폴더를 항목별로 센다. 항목: (키, 이름, 폴더 이름들). 어느 항목에도 안 든 것은 "게임 본체·라이브러리"로 묶는다.
fn usage_items(game: &Tops, java: u64, shared: u64) -> Vec<Value> {
    let groups: [(&str, &str, &[&str]); 5] = [
        ("saves", "월드 세이브", &["saves"]),
        ("mods", "모드·셰이더·리소스팩", &["mods", "mods-disabled", "shaderpacks", "resourcepacks"]),
        ("backups", "월드 백업", &[crate::game::backup::BACKUP_DIR]),
        ("screenshots", "스크린샷", &["screenshots"]),
        ("logs", "로그·충돌 보고서", &["logs", "crash-reports"]),
    ];
    let mut items = vec![];
    let mut in_game = 0u64;
    for (key, label, dirs) in groups {
        let bytes: u64 = dirs.iter().filter_map(|d| game.by_name.get(&d.to_lowercase())).sum();
        in_game += bytes;
        items.push(json!({ "key": key, "label": label, "bytes": bytes }));
    }
    // 런처 전용 Java(runtime)는 게임 폴더 밖(옆 폴더)에 있어서 게임 폴더 합계와 따로 센다.
    items.push(json!({ "key": "java", "label": "런처 전용 Java", "bytes": java }));
    // 게임 폴더 전체에서 위 항목을 뺀 나머지 (게임 본체, Forge, 라이브러리, 에셋 등)
    // (게임 본체·라이브러리·에셋은 모든 인스턴스가 같이 쓰는 공용 폴더 meta에 있다)
    items.push(json!({ "key": "game", "label": "게임 본체·라이브러리", "bytes": game.total.saturating_sub(in_game) + shared }));
    items
}

// items는 고른 인스턴스 것, total은 모든 인스턴스 + 공용 게임 파일 + 런처 전용 Java. 같은 폴더를 두 번 훑지 않는다.
pub fn usage_of(game: &Path, runtime: &Path, meta: &Path, all: &[(String, String, std::path::PathBuf)]) -> Value {
    let tops = measure_tops(game);
    let (java, meta_bytes) = (dir_size(runtime), dir_size(meta));
    let per = crate::core::system::par_map(all, |(id, name, dir)| {
        let bytes = if dir == game { tops.total } else { dir_size(dir) };
        json!({ "id": id, "name": name, "bytes": bytes })
    });
    let shared = meta_bytes + java;
    // 같은 파일 합치기(하드 링크)로 한 벌만 차지하는 것은 한 번만 센다
    let dirs: Vec<std::path::PathBuf> = all.iter().map(|a| a.2.clone()).collect();
    let linked = crate::game::dedup::shared_bytes(&dirs);
    let total = (per.iter().map(|p| p["bytes"].as_u64().unwrap_or(0)).sum::<u64>() + shared).saturating_sub(linked);
    json!({ "total": total, "items": usage_items(&tops, java, meta_bytes), "instances": per, "shared": shared })
}

#[tauri::command]
pub async fn library_usage() -> Value {
    let root = library::root();
    let (game, runtime, meta) = (library::game_dir(), root.join("runtime"), library::meta_dir());
    let all: Vec<(String, String, std::path::PathBuf)> = crate::game::instance::list().into_iter().map(|i| (i.id.clone(), i.name.clone(), crate::game::instance::dir_of(&i.id))).collect();
    let active = crate::game::instance::active().name;
    match tauri::async_runtime::spawn_blocking(move || {
        let mut v = usage_of(&game, &runtime, &meta, &all);
        v["activeName"] = active.into();
        v
    })
    .await
    {
        Ok(v) => json!({ "ok": true, "usage": v }),
        Err(_) => json!({ "ok": false, "error": "용량을 계산하지 못했어요." }),
    }
}

// 로그(logs)와 충돌 보고서(crash-reports), JVM 오류 파일(hs_err_pid*.log)만 지운다. 게임이 켜져 있으면 하지 않는다.
// 지운 바이트 수를 센다. 링크는 따라가지 않고, 폴더는 비우되 폴더 자체는 남긴다.
pub fn clean_logs(game: &Path) -> (u64, usize) {
    let (mut freed, mut count) = (0u64, 0usize);
    let mut remove_files = |dir: &Path, only: &dyn Fn(&str) -> bool| {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_file() || !only(&e.file_name().to_string_lossy()) {
                continue;
            }
            let len = e.metadata().map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(e.path()).is_ok() {
                freed += len;
                count += 1;
            }
        }
    };
    remove_files(&game.join("logs"), &|_| true);
    remove_files(&game.join("crash-reports"), &|_| true);
    remove_files(game, &|n| crate::re!(r"(?i)^hs_err_pid\d+\.log$").is_match(n));
    (freed, count)
}

#[tauri::command]
pub async fn library_clean_logs(_app: AppHandle) -> Value {
    if crate::game::is_busy(&crate::game::instance::active_id()) {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이라 정리할 수 없어요." });
    }
    let game = library::game_dir();
    match tauri::async_runtime::spawn_blocking(move || clean_logs(&game)).await {
        Ok((freed, count)) => json!({ "ok": true, "freed": freed, "count": count }),
        Err(_) => json!({ "ok": false, "error": "정리하지 못했어요." }),
    }
}

// ---- 캐시·임시 파일 ----
// 지워도 다시 만들어지는 것만 센다: 모드 정보 기억(mod-meta·mod-online)과 받다 만 파일(*.part).
// 게임 본체·월드·모드 파일은 건드리지 않는다.
const CACHE_FOLDERS: [&str; 2] = ["mod-meta", "mod-online"];

fn is_part_file(name: &str) -> bool {
    name.to_lowercase().ends_with(".part")
}

// 받다 만 파일을 찾는다: 공용 폴더(meta)는 안쪽까지, 인스턴스는 받은 파일이 놓이는 폴더 몇 곳만. 링크는 따라가지 않는다.
fn find_parts(meta: &Path, instances: &[std::path::PathBuf]) -> Vec<(std::path::PathBuf, u64)> {
    let mut out = vec![];
    let mut stack: Vec<std::path::PathBuf> = vec![meta.to_path_buf()];
    for i in instances {
        for sub in ["mods", "mods-disabled", "resourcepacks", "shaderpacks"] {
            stack.push(i.join(sub));
        }
    }
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if d.starts_with(meta) {
                    stack.push(e.path()); // 인스턴스 쪽은 안쪽 폴더로 더 내려가지 않는다
                }
            } else if ft.is_file() && is_part_file(&e.file_name().to_string_lossy()) {
                out.push((e.path(), e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    out
}

// (모드 정보 기억 바이트, 받다 만 파일 바이트, 받다 만 파일 수)
pub fn cache_usage(user_data: &Path, meta: &Path, instances: &[std::path::PathBuf]) -> (u64, u64, usize) {
    let cache = CACHE_FOLDERS.iter().map(|n| dir_size(&user_data.join(n))).sum();
    let parts = find_parts(meta, instances);
    (cache, parts.iter().map(|p| p.1).sum(), parts.len())
}

// 모두 휴지통으로 보낸다. (지운 바이트, 지운 개수)
pub fn cache_clear(user_data: &Path, meta: &Path, instances: &[std::path::PathBuf]) -> (u64, usize) {
    let (mut freed, mut count) = (0u64, 0usize);
    for n in CACHE_FOLDERS {
        let dir = user_data.join(n);
        let bytes = dir_size(&dir);
        if dir.is_dir() && crate::core::system::move_to_trash(&dir).is_ok() {
            freed += bytes;
            count += 1;
        }
    }
    for (p, len) in find_parts(meta, instances) {
        if crate::core::system::move_to_trash(&p).is_ok() {
            freed += len;
            count += 1;
        }
    }
    (freed, count)
}

fn instance_dirs() -> Vec<std::path::PathBuf> {
    crate::game::instance::list().into_iter().map(|i| crate::game::instance::dir_of(&i.id)).collect()
}

#[tauri::command]
pub async fn cache_info() -> Value {
    let (ud, meta, inst) = (crate::core::paths::user_data(), library::meta_dir(), instance_dirs());
    match tauri::async_runtime::spawn_blocking(move || cache_usage(&ud, &meta, &inst)).await {
        Ok((cache, parts, part_count)) => json!({ "ok": true, "cacheBytes": cache, "partBytes": parts, "partCount": part_count }),
        Err(_) => json!({ "ok": false, "error": "크기를 계산하지 못했어요." }),
    }
}

#[tauri::command]
pub async fn cache_clear_all() -> Value {
    if crate::game::is_running() {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이라 지울 수 없어요." });
    }
    let (ud, meta, inst) = (crate::core::paths::user_data(), library::meta_dir(), instance_dirs());
    match tauri::async_runtime::spawn_blocking(move || cache_clear(&ud, &meta, &inst)).await {
        Ok((freed, count)) => json!({ "ok": true, "freed": freed, "count": count }),
        Err(_) => json!({ "ok": false, "error": "지우지 못했어요." }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, n: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![b'x'; n]).unwrap();
    }

    #[test]
    fn cache_usage_counts_only_cache_and_part_files() {
        let root = std::env::temp_dir().join(format!("ml-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (ud, meta, inst) = (root.join("ud"), root.join("lib/meta"), root.join("lib/instances/a"));
        write(&ud.join("mod-meta/a.json"), 10);
        write(&ud.join("mod-online/a.json"), 5);
        write(&ud.join("launcher-settings.json"), 99); // 설정은 세지 않는다
        write(&meta.join("libraries/x/y.jar.part"), 100);
        write(&meta.join("libraries/x/y.jar"), 1000);
        write(&inst.join("mods/m.jar.PART"), 7);
        write(&inst.join("mods/m.jar"), 500);
        write(&inst.join("saves/W/deep.part"), 3); // 월드 안은 보지 않는다
        let (cache, parts, n) = cache_usage(&ud, &meta, std::slice::from_ref(&inst));
        assert_eq!((cache, parts, n), (15, 107, 2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn counts_by_group_and_cleans_only_logs() {
        let root = std::env::temp_dir().join(format!("ml-usage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (game, runtime) = (root.join("game"), root.join("runtime"));
        write(&game.join("saves/W1/level.dat"), 100);
        write(&game.join("mods/a.jar"), 200);
        write(&game.join("mylauncher-backups/b/x"), 50);
        write(&game.join("logs/latest.log"), 10);
        write(&game.join("crash-reports/c.txt"), 20);
        write(&game.join("hs_err_pid12.log"), 5);
        write(&game.join("libraries/l.jar"), 400);
        write(&runtime.join("jre/bin/java.exe"), 1000);
        let one = [("a".to_string(), "a".to_string(), game.clone())];
        let u = usage_of(&game, &runtime, &root.join("meta"), &one);
        let get = |k: &str| u["items"].as_array().unwrap().iter().find(|i| i["key"] == k).unwrap()["bytes"].as_u64().unwrap();
        assert_eq!((get("saves"), get("mods"), get("backups"), get("logs"), get("java"), get("game")), (100, 200, 50, 30, 1000, 400 + 5));
        assert_eq!(u["total"].as_u64().unwrap(), 100 + 200 + 50 + 30 + 5 + 400 + 1000);

        let (freed, count) = clean_logs(&game);
        assert_eq!((freed, count), (35, 3));
        assert!(!game.join("logs/latest.log").exists() && !game.join("hs_err_pid12.log").exists());
        assert!(game.join("saves/W1/level.dat").exists() && game.join("mods/a.jar").exists() && game.join("mylauncher-backups/b/x").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
