// 설정 창구 (기존 ipc/settings.js): 설정 읽기·저장, Java 고르기·확인, 메모리 안내, 데이터 폴더 열기.
use crate::core::{paths, system};
use crate::game::{java, settings};
use crate::Flags;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};

// 설정이 바뀌었을 때 바로 반영해야 하는 것(트레이)
pub fn apply_live(app: &AppHandle, s: &Value) {
    let on = s["closeToTray"] == true;
    app.state::<Flags>().close_to_tray.store(on, Ordering::SeqCst);
    app.state::<crate::core::tray::TrayHider>().set_persistent(app, on);
    crate::core::http::reload(s); // 프록시·제한 시간이 바뀌었으면 새 연결 도구로 바꾼다
}

// 화면에 보일 모드 로더 글자: "Forge 47.4.26", "Fabric 0.16.14", "바닐라"
pub fn loader_text(inst: &crate::game::instance::Instance) -> String {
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
    let inst = crate::game::instance::active();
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
            "maxRam": crate::game::instance::effective_settings(&settings::load(), &inst.settings)["maxRam"],
            "server": crate::update::config::server_address().0,
            "dataFolder": paths::user_data().to_string_lossy(),
        }
    })
}

// 게임 시작 전 메모리 안내. 모드 목록을 못 받으면 안내하지 않는다 (게임 시작을 막지 않게).
#[tauri::command]
pub async fn settings_memory_advice() -> Value {
    let inst = crate::game::instance::active();
    let managed = inst.managed.is_some();
    let eff = crate::game::instance::effective_settings(&settings::load(), &inst.settings); // 이 인스턴스에 실제로 쓰일 값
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

// 모드 파일 수 (켜진 것과 꺼 둔 것 모두). 메모리를 어림잡는 데 쓴다.
pub fn count_mod_files(game: &std::path::Path) -> usize {
    std::fs::read_dir(game.join("mods"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_file())
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    n.ends_with(".jar") || n.ends_with(".jar.disabled")
                })
                .count()
        })
        .unwrap_or(0)
}

// 모드팩 인스턴스를 처음 시작할 때(게임을 켜기 전에) 메모리를 정하는 창에 보일 값. 물을 필요가 없으면 null.
//  - 모드팩에서 만든 인스턴스(source가 있는 것, 다른 런처에서 가져온 것 포함)만. RPG 서버·직접 만든 인스턴스는 지금처럼 부족할 때만 안내한다.
//  - 이미 인스턴스 설정에서 메모리를 정한 인스턴스는 묻지 않고 물은 것으로 적어 둔다.
#[derive(Debug, PartialEq)]
pub enum FirstRam {
    Skip,     // 묻지 않는다 (서버·직접 만든 인스턴스, 이미 물었다)
    MarkOnly, // 이미 메모리를 정했으니 묻지 않고 물은 것으로만 적는다
    Ask,
}

pub fn first_ram_decision(inst: &crate::game::instance::Instance) -> FirstRam {
    if inst.id.is_empty() || inst.managed.is_some() || inst.source.is_none() || inst.ram_asked {
        FirstRam::Skip
    } else if inst.settings.max_ram.is_some() {
        FirstRam::MarkOnly
    } else {
        FirstRam::Ask
    }
}

#[tauri::command]
pub fn settings_first_ram() -> Value {
    let inst = crate::game::instance::active();
    match first_ram_decision(&inst) {
        FirstRam::Skip => return Value::Null,
        FirstRam::MarkOnly => {
            let _ = crate::game::instance::modify(&inst.id, |i| i.ram_asked = true);
            return Value::Null;
        }
        FirstRam::Ask => {}
    }
    let eff = crate::game::instance::effective_settings(&settings::load(), &inst.settings);
    let mods = count_mod_files(&crate::game::instance::dir_of(&inst.id));
    let mut plan = settings::first_ram_plan(inst.recommended_ram, mods, eff["maxRam"].as_i64().unwrap_or(4096), settings::total_ram());
    plan["instanceId"] = inst.id.clone().into();
    plan["name"] = inst.name.clone().into();
    plan
}

// 첫 메모리 창의 대답: 메모리를 정했으면 이 인스턴스만의 메모리로 저장하고, 어느 쪽이든 다시 묻지 않는다. 닫기(×)는 이 명령을 부르지 않는다.
#[tauri::command]
pub fn instance_ram_answer(id: String, max_ram: Option<i64>) -> Value {
    let r = crate::game::instance::modify(&id, |i| {
        if let Some(ram) = max_ram {
            let mut cur = serde_json::to_value(&i.settings).unwrap_or(Value::Null);
            cur["maxRam"] = ram.into();
            i.settings = crate::game::instance::clean_overrides(&cur);
        }
        i.ram_asked = true;
    });
    match r {
        Ok(i) => json!({ "ok": true, "overrides": i.settings }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 모드 수로 어림한 권장 메모리 (설정 화면이 Rust와 같은 값을 쓰게)
#[tauri::command]
pub fn settings_ram_for_mods(count: usize) -> i64 {
    settings::ram_for_mods(count)
}

const SAVE_FAILED: &str = "설정을 저장하지 못했어요. 잠시 뒤 다시 해 주세요.";

// 설정을 저장한다. 저장하지 못하면 (디스크 가득 참·권한 등) 오류 기록과 게임 로그에 남기고 Err: 화면이 된 것처럼 말하지 않게 한다.
fn save_or_report(app: &AppHandle, s: &Value) -> Result<(), String> {
    settings::save(s).map_err(|e| {
        crate::core::crash_log::write(app, "settings-save", &e);
        crate::core::logbus::log(app, format!("경고: 설정을 저장하지 못했어요. ({e}) 바꾸기 전 설정을 그대로 써요."));
        SAVE_FAILED.to_string()
    })
}

// 바꿔서 저장할 설정을 읽는다. 파일이 있는데 못 읽었으면 저장을 거부한다(기본값에 합쳐 저장하면 설정이 다 날아간다): 기록·로그를 남기고 None.
fn load_for_change(app: &AppHandle) -> Option<Value> {
    match settings::load_for_save() {
        Ok(v) => Some(v),
        Err(e) => {
            crate::core::crash_log::write(app, "settings-save", &e);
            crate::core::logbus::log(app, "경고: 설정 파일을 읽지 못해서 저장하지 않았어요. 원래 파일은 그대로 뒀어요. 잠시 뒤 다시 해 주세요.");
            None
        }
    }
}

// 바뀐 항목만 받아서 합친 뒤 검사하고 저장한다. 모르는 항목은 버려진다.
// 저장하지 못했으면 Err: 화면(settingsStore.ts saveSettings)이 저장된 값을 다시 읽어 보이고 알린다. 트레이 등에도 반영하지 않는다.
#[tauri::command]
pub fn settings_set(app: AppHandle, changes: Value) -> Result<Value, String> {
    let cur = load_for_change(&app).ok_or(SAVE_FAILED)?;
    let merged = settings::apply_changes(&cur, &changes, settings::total_ram());
    save_or_report(&app, &merged)?;
    apply_live(&app, &merged);
    Ok(merged)
}

// Java 되돌리기: slot(8·17·21·25)을 주면 그 칸만 비우고(런처 기본으로), 안 주면 예전에 고른 Java(모든 버전용)를 지운다.
#[tauri::command]
pub fn settings_reset_java(app: AppHandle, slot: Option<u32>) -> Result<Value, String> {
    // 이 버튼은 실패하면 화면이 원래 값만 다시 보이고 말이 없어서, 알림은 여기서 띄운다
    let fail = |e: String| {
        crate::core::logbus::log(&app, format!("알림! {e}"));
        e
    };
    let mut cur = load_for_change(&app).ok_or_else(|| fail(SAVE_FAILED.into()))?;
    match slot {
        Some(s) if settings::JAVA_SLOTS.contains(&s) => {
            if let Some(o) = cur["javaPaths"].as_object_mut() {
                o.remove(&s.to_string());
            }
        }
        Some(_) => return Ok(cur),
        None => cur["javaPath"] = Value::Null,
    }
    let merged = settings::normalize(&cur, settings::total_ram());
    save_or_report(&app, &merged).map_err(fail)?;
    Ok(merged)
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
            let Some(mut cur) = load_for_change(&app) else {
                return json!({ "ok": false, "error": "설정 파일을 읽지 못해서 저장하지 않았어요. 잠시 뒤 다시 해 주세요.", "settings": settings::load() });
            };
            cur["javaPaths"][slot.to_string()] = Value::String(norm);
            let merged = settings::normalize(&cur, settings::total_ram());
            if let Err(e) = save_or_report(&app, &merged) {
                return json!({ "ok": false, "error": e, "settings": settings::load() });
            }
            json!({ "ok": true, "settings": merged })
        }
    }
}

// 지금 게임에 쓰일 Java 확인 (고른 인스턴스 기준: 인스턴스에서 고른 Java → 필요한 버전의 칸 → 예전에 고른 Java → 런처 전용 Java).
#[tauri::command]
pub async fn settings_java_info() -> Value {
    let (component, need) = java::active_requirement();
    let jp = settings::JavaPrefs::new(&settings::load(), crate::game::instance::active().settings.java_path).for_need(need);
    if jp.is_none() && !java::bundled_complete(&component) {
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

// 화면 확대(%)로 쓸 수 있는 값. public/theme.js의 ZOOMS와 같아야 한다.
pub const ZOOM_PERCENTS: [u32; 4] = [90, 100, 110, 125];

// 확대 % → 배율. 정해진 값이 아니면 None (화면에서 온 값은 믿지 않는다)
pub fn zoom_factor(percent: u32) -> Option<f64> {
    ZOOM_PERCENTS.contains(&percent).then(|| f64::from(percent) / 100.0)
}

// 확대했을 때 창의 최소 크기(논리 px). 100%일 때의 화면 영역(960x540 + 제목 줄)을 배율만큼 키워서,
// 화면에 보이는 칸 수(CSS px)는 어느 확대에서도 같게 한다. 모니터보다 크게는 키우지 않는다(max가 있으면).
pub fn zoom_min_size(factor: f64, max: Option<(f64, f64)>) -> (f64, f64) {
    let (mut w, mut h) = (960.0 * factor, (540.0 + crate::TITLEBAR_HEIGHT) * factor);
    if let Some((mw, mh)) = max {
        w = w.min(mw);
        h = h.min(mh);
    }
    (w.round(), h.round())
}

// 화면 확대: 메인 창 화면(WebView)을 키우거나 줄이고, 그 배율에 맞게 창 최소 크기도 바꾼다.
// 제목 줄도 화면이 그려서 같이 커지므로 윈도우 버튼 자리가 어긋나지 않는다.
#[tauri::command]
pub fn zoom_set(app: AppHandle, percent: u32) {
    use tauri::LogicalSize;
    let Some(factor) = zoom_factor(percent) else { return };
    let Some(win) = app.get_webview_window("main") else { return };
    let _ = win.set_zoom(factor);
    let scale = win.scale_factor().unwrap_or(1.0);
    let monitor = win.current_monitor().ok().flatten().map(|m| (f64::from(m.size().width) / scale, f64::from(m.size().height) / scale));
    let (mw, mh) = zoom_min_size(factor, monitor);
    let _ = win.set_min_size(Some(LogicalSize::new(mw, mh)));
    // 지금 창이 새 최소보다 작으면 키운다 (최대화·전체 화면일 때는 그대로)
    if win.is_maximized().unwrap_or(false) || win.is_fullscreen().unwrap_or(false) {
        return;
    }
    if let Ok(size) = win.inner_size() {
        let (cw, ch) = (f64::from(size.width) / scale, f64::from(size.height) / scale);
        if cw < mw || ch < mh {
            let _ = win.set_size(LogicalSize::new(cw.max(mw), ch.max(mh)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::instance::{Instance, Overrides, PackSource};

    #[test]
    fn zoom_accepts_only_known_percents() {
        for p in ZOOM_PERCENTS {
            assert!(zoom_factor(p).is_some());
        }
        assert_eq!(zoom_factor(125), Some(1.25));
        assert_eq!(zoom_factor(100), Some(1.0));
        for p in [0, 89, 99, 101, 150, 200, 1000, u32::MAX] {
            assert_eq!(zoom_factor(p), None, "{p}");
        }
    }

    #[test]
    fn zoom_min_size_scales_and_is_capped_by_monitor() {
        assert_eq!(zoom_min_size(1.0, None), (960.0, 584.0));
        assert_eq!(zoom_min_size(1.25, None), (1200.0, 730.0));
        assert_eq!(zoom_min_size(0.9, None), (864.0, 526.0));
        // 모니터가 작으면 거기까지만
        assert_eq!(zoom_min_size(1.25, Some((1100.0, 700.0))), (1100.0, 700.0));
        assert_eq!(zoom_min_size(1.0, Some((1920.0, 1080.0))), (960.0, 584.0));
    }

    fn pack() -> Instance {
        Instance { id: "p".into(), loader: "forge".into(), source: Some(PackSource::default()), ..Default::default() }
    }

    #[test]
    fn first_ram_is_asked_once_for_modpacks_only() {
        assert_eq!(first_ram_decision(&pack()), FirstRam::Ask);
        // 이미 물었다
        assert_eq!(first_ram_decision(&Instance { ram_asked: true, ..pack() }), FirstRam::Skip);
        // 직접 만든 인스턴스·RPG 서버·인스턴스가 없을 때는 지금처럼
        assert_eq!(first_ram_decision(&Instance { source: None, ..pack() }), FirstRam::Skip);
        assert_eq!(first_ram_decision(&Instance { managed: Some("rpg-mod-core".into()), ..pack() }), FirstRam::Skip);
        assert_eq!(first_ram_decision(&Instance { id: String::new(), ..pack() }), FirstRam::Skip);
        // 메모리를 직접 정했으면 묻지 않고 물은 것으로 적는다
        assert_eq!(first_ram_decision(&Instance { settings: Overrides { max_ram: Some(6144), ..Default::default() }, ..pack() }), FirstRam::MarkOnly);
    }

    #[test]
    fn counts_enabled_and_disabled_mod_jars() {
        let d = std::env::temp_dir().join(format!("mylauncher-modcount-{}", std::process::id()));
        std::fs::create_dir_all(d.join("mods")).unwrap();
        for n in ["a.jar", "b.jar.disabled", "c.txt"] {
            std::fs::write(d.join("mods").join(n), "x").unwrap();
        }
        assert_eq!(count_mod_files(&d), 2);
        let _ = std::fs::remove_dir_all(d);
    }
}
