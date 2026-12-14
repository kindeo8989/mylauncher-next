use super::*;

// ---- 월드 백업 창구 (설정 > 저장 위치의 월드 백업) ----
#[tauri::command]
pub fn backups_open_folder(app: AppHandle) -> String {
    let dir = library::game_dir().join(backup::BACKUP_DIR);
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

#[tauri::command]
pub fn backups_list() -> Vec<Value> {
    backup::list_backups(&library::game_dir())
}

// 월드 하나를 백업에서 복원한다. 게임 중·폴더 옮기는 중·이미 복원 중이면 하지 않는다.
#[tauri::command]
pub async fn backups_restore(app: AppHandle, backup: Value, world: Value) -> Value {
    let (Some(b), Some(w)) = (backup.as_str().map(String::from), world.as_str().map(String::from)) else {
        return json!({ "ok": false, "error": "요청이 올바르지 않아요." });
    };
    if is_running() {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이라 복원할 수 없어요. 끝난 뒤 다시 해 주세요." });
    }
    let flags = app.state::<Flags>();
    if flags.library_moving.load(Ordering::SeqCst) {
        return json!({ "ok": false, "error": "게임 폴더를 옮기는 중이라 복원할 수 없어요." });
    }
    if flags.restoring.swap(true, Ordering::SeqCst) {
        return json!({ "ok": false, "error": "이미 복원하는 중이에요." });
    }
    let a = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || backup::restore_world(&library::game_dir(), &b, &w, &|t| a.state::<logbus::LogMemory>().add(t))).await.unwrap_or_else(|e| Err(e.to_string()));
    flags.restoring.store(false, Ordering::SeqCst);
    match r {
        Ok(safety) => json!({ "ok": true, "safety": safety }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}
