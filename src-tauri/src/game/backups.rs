use super::*;

// ---- 월드 백업 창구 (설정 > 저장 위치의 월드 백업) ----
#[tauri::command]
pub fn backups_open_folder(app: AppHandle) -> String {
    let dir = library::game_dir().join(backup::BACKUP_DIR);
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

// id를 주면 그 인스턴스(월드 칸), 안 주면 고른 인스턴스(설정 화면)
#[tauri::command]
pub async fn backups_list(id: Option<String>) -> Vec<Value> {
    // 월드마다 level.dat에서 이름을 읽으므로 화면이 멈추지 않게 뒤에서 한다
    tauri::async_runtime::spawn_blocking(move || match id {
        Some(id) => instance::read(&id).map(|i| backup::list_backups(&instance::dir_of(&i.id))).unwrap_or_default(),
        None => backup::list_backups(&library::game_dir()),
    })
    .await
    .unwrap_or_default()
}

// 월드 하나를 백업에서 복원한다. 게임 중·폴더 옮기는 중·이미 복원 중이면 하지 않는다.
#[tauri::command]
pub async fn backups_restore(app: AppHandle, backup: Value, world: Value, id: Option<String>) -> Value {
    let (Some(b), Some(w)) = (backup.as_str().map(String::from), world.as_str().map(String::from)) else {
        return json!({ "ok": false, "error": "요청이 올바르지 않아요." });
    };
    // 복원은 월드는 그대로 두고 끝나는 모든 실패에 "그대로예요"를 붙여 보낸다 (안 건드린 것이 확실한 실패들)
    let intact = |e: &str| json!({ "ok": false, "error": format!("{e} (지금 월드는 그대로예요.)") });
    if is_running() {
        return intact("게임이 켜져 있거나 받는 중이라 복원할 수 없어요. 끝난 뒤 다시 해 주세요.");
    }
    let flags = app.state::<Flags>();
    if flags.library_moving.load(Ordering::SeqCst) {
        return intact("게임 폴더를 옮기는 중이라 복원할 수 없어요.");
    }
    // 복원이 끝날 때까지 이 인스턴스를 잡아 둔다: 그 사이 게임 시작·월드 지우기·모드 받기·런처 끄기가 끼어들지 않게 (app_busy가 잠금을 센다)
    let id = match id {
        Some(id) => match instance::read(&id) {
            Some(i) => i.id,
            None => return intact("인스턴스를 찾지 못했어요."),
        },
        None => instance::active_id(),
    };
    if id.is_empty() {
        return intact("인스턴스를 고른 뒤에 복원할 수 있어요.");
    }
    let _lock = match lock_instance(&id) {
        Ok(l) => l,
        Err(e) => return intact(&e),
    };
    if flags.restoring.swap(true, Ordering::SeqCst) {
        return intact("이미 복원하는 중이에요.");
    }
    let a = app.clone();
    let game = instance::dir_of(&id);
    let r = tauri::async_runtime::spawn_blocking(move || backup::restore_world(&game, &b, &w, &|t| a.state::<logbus::LogMemory>().add(t))).await.unwrap_or_else(|e| Err(e.to_string()));
    flags.restoring.store(false, Ordering::SeqCst);
    match r {
        Ok(safety) => json!({ "ok": true, "safety": safety }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}
