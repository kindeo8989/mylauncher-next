// 설정 창구 (기존 ipc/settings.js): 설정 읽기·저장, Java 고르기·확인, 메모리 안내, 데이터 폴더 열기.
use super::{java, settings};
use crate::core::{paths, system};
use crate::Flags;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};

// 설정이 바뀌었을 때 바로 반영해야 하는 것(트레이)
pub fn apply_live(app: &AppHandle, s: &Value) {
    let on = s["closeToTray"] == true;
    app.state::<Flags>().close_to_tray.store(on, Ordering::SeqCst);
    app.state::<crate::core::tray::TrayHider>().set_persistent(app, on);
}

// 화면에 보일 모드 로더 글자: "Forge 47.4.26", "Fabric 0.16.14", "바닐라"
pub fn loader_text(inst: &super::instance::Instance) -> String {
    let label = match inst.loader.as_str() {
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        _ => return "바닐라".into(),
    };
    format!("{label} {}", inst.loader_version)
}

#[tauri::command]
pub fn settings_get() -> Value {
    let total = settings::total_ram();
    let inst = super::instance::active();
    json!({
        "settings": settings::load(),
        "totalRam": total,
        "ramStep": settings::RAM_STEP,
        "ramFloor": settings::RAM_FLOOR,
        "maxRamFloor": settings::MAX_RAM_FLOOR,
        "ramCeiling": settings::ram_ceiling(total),
        "recommendedRam": settings::RECOMMENDED_RAM,
        "defaultJvmArgs": settings::DEFAULT_JVM_ARGS,
        "defaults": settings::defaults(),
        "info": {
            "launcherVersion": paths::app_version(),
            "minecraft": inst.mc_version,
            "forge": loader_text(&inst),
            "instance": inst.name,
            "instanceId": inst.id,
            // 서버 모드 목록으로 관리되는 기본 인스턴스인지 (서버 상태·모드팩 새 버전 안내는 이때만 보여 준다)
            "managed": inst.managed.is_some(),
            // 모드팩에서 만든 인스턴스면 어디서 받았는지와 지금 버전
            "pack": inst.source.as_ref().filter(|s| s.provider != "file").map(|s| json!({ "provider": s.provider, "title": s.title, "version": s.version_name })),
            // 이 인스턴스에 실제로 쓰일 최대 메모리 (인스턴스 설정이 있으면 그 값)
            "maxRam": super::instance::effective_settings(&settings::load(), &inst.settings)["maxRam"],
            "server": crate::update::config::server_address().0,
            "dataFolder": paths::user_data().to_string_lossy(),
        }
    })
}

// 게임 시작 전 메모리 안내. 모드 목록을 못 받으면 안내하지 않는다 (게임 시작을 막지 않게).
#[tauri::command]
pub async fn settings_memory_advice() -> Value {
    let inst = super::instance::active();
    let managed = inst.managed.is_some();
    let eff = super::instance::effective_settings(&settings::load(), &inst.settings); // 이 인스턴스에 실제로 쓰일 값
    let max = eff["maxRam"].as_i64().unwrap_or(4096);
    // 서버 인스턴스는 서버 모드 목록의 권장값, 모드팩 인스턴스는 모드팩이 알려 준 값(FTB)을 쓴다
    let mut advice = if managed {
        match crate::mods::list::get_manifest(false).await {
            Ok(m) => settings::memory_advice(settings::recommended_memory_of(&m), max, settings::total_ram()),
            Err(_) => Value::Null,
        }
    } else {
        settings::memory_advice(inst.recommended_ram, max, settings::total_ram())
    };
    // 인스턴스가 메모리를 따로 정했거나 모드팩 인스턴스이면, "바꾸고 시작"은 이 인스턴스의 설정만 바꾼다
    if advice.is_object() && (!managed || inst.settings.max_ram.is_some()) {
        advice["instanceId"] = inst.id.clone().into();
    }
    advice
}

// 설정을 저장한다. 저장하지 못하면 (디스크 가득 참·권한 등) 오류 기록과 게임 로그에 남겨서 된 것처럼 보이지 않게 한다.
fn save_or_report(app: &AppHandle, s: &Value) {
    if let Err(e) = settings::save(s) {
        crate::core::crash_log::write(app, "settings-save", &e);
        crate::core::logbus::log(app, format!("경고: 설정을 저장하지 못했어요. ({e}) 다음에 켜면 이전 설정으로 돌아갈 수 있어요."));
    }
}

// 바뀐 항목만 받아서 합친 뒤 검사하고 저장한다. 모르는 항목은 버려진다.
#[tauri::command]
pub fn settings_set(app: AppHandle, changes: Value) -> Value {
    let merged = settings::apply_changes(&settings::load(), &changes, settings::total_ram());
    save_or_report(&app, &merged);
    apply_live(&app, &merged);
    merged
}

// Java 되돌리기: slot(8·17·21·25)을 주면 그 칸만 비우고(런처 기본으로), 안 주면 예전에 고른 Java(모든 버전용)를 지운다.
#[tauri::command]
pub fn settings_reset_java(app: AppHandle, slot: Option<u32>) -> Value {
    let mut cur = settings::load();
    match slot {
        Some(s) if settings::JAVA_SLOTS.contains(&s) => {
            if let Some(o) = cur["javaPaths"].as_object_mut() {
                o.remove(&s.to_string());
            }
        }
        Some(_) => return cur,
        None => cur["javaPath"] = Value::Null,
    }
    let merged = settings::normalize(&cur, settings::total_ram());
    save_or_report(&app, &merged);
    merged
}

// Java 실행 파일 고르기(칸 하나): 고른 파일을 실제로 실행해 그 칸의 Java 버전과 같은지 확인한 뒤에만 저장한다.
#[tauri::command]
pub async fn settings_pick_java(app: AppHandle, slot: u32) -> Value {
    use tauri_plugin_dialog::DialogExt;
    if !settings::JAVA_SLOTS.contains(&slot) {
        return json!({ "ok": false, "error": "Java 칸이 올바르지 않아요.", "settings": settings::load() });
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title(format!("Java {slot} 실행 파일 선택 (javaw.exe)")).add_filter("Java", &["exe"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let picked = rx.await.ok().flatten().and_then(|f| f.into_path().ok());
    let Some(path) = picked else { return json!({ "ok": false, "canceled": true, "settings": settings::load() }) };
    let Some(norm) = settings::normalize_java_path(&Value::String(path.to_string_lossy().into())) else {
        return json!({ "ok": false, "error": "java.exe 또는 javaw.exe 파일을 골라 주세요.", "settings": settings::load() });
    };
    match java::detect_java(&java::resolve_java(&norm)).await {
        Err(_) => json!({ "ok": false, "error": "이 파일은 Java로 실행되지 않아요.", "settings": settings::load() }),
        Ok((major, _)) if major != slot => json!({ "ok": false, "error": format!("Java {slot} 칸에는 Java {slot}을(를) 골라 주세요. (고른 파일은 Java {major})"), "settings": settings::load() }),
        Ok(_) => {
            let mut cur = settings::load();
            cur["javaPaths"][slot.to_string()] = Value::String(norm);
            let merged = settings::normalize(&cur, settings::total_ram());
            save_or_report(&app, &merged);
            json!({ "ok": true, "settings": merged })
        }
    }
}

// 지금 게임에 쓰일 Java 확인 (고른 인스턴스 기준: 인스턴스에서 고른 Java → 필요한 버전의 칸 → 예전에 고른 Java → 런처 전용 Java).
#[tauri::command]
pub async fn settings_java_info() -> Value {
    let (component, need) = java::active_requirement();
    let jp = settings::JavaPrefs::new(&settings::load(), super::instance::active().settings.java_path).for_need(need);
    if jp.is_none() && !java::bundled_exe(&component).exists() {
        return json!({ "ok": true, "pending": true, "custom": false });
    }
    let exe = jp.as_deref().map(java::resolve_java).unwrap_or_else(|| java::bundled_exe(&component));
    match java::detect_java(&exe).await {
        Ok((major, is64)) => json!({ "ok": true, "major": major, "is64": is64, "custom": jp.is_some(), "bundled": jp.is_none(), "need": need, "slot": settings::java_slot(need) }),
        Err(e) => json!({ "ok": false, "error": e, "custom": jp.is_some() }),
    }
}

#[tauri::command]
pub fn settings_open_data_folder(app: AppHandle) -> String {
    system::open_path(&app, &paths::user_data())
}

// 화면 테마('light', 'dark', 'system')를 창(파일 고르기 등 윈도우 대화 상자)에도 맞춘다.
#[tauri::command]
pub fn theme_set(app: AppHandle, choice: String) {
    let theme = match choice.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        "system" => None,
        _ => return,
    };
    for w in app.webview_windows().values() {
        let _ = w.set_theme(theme);
    }
}
