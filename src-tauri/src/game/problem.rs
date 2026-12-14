use super::*;

pub(super) fn crash_causes() -> Vec<Value> {
    let Some((crash, game_log)) = with_state(|s| s.last_crash.clone()) else { return vec![] };
    let s = instance::effective_settings(&settings::load(), &last_instance().settings); // 튕긴 인스턴스에 실제로 쓰인 메모리
    let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
    let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
    let gl = report::read_tail(&game_log, report::GAME_LOG_BYTES);
    report::diagnose(&report::CrashInfo {
        crash_report: cr.as_deref(),
        jvm_crash: jv.as_deref(),
        game_log: gl.as_deref(),
        max_ram: s["maxRam"].as_i64().unwrap_or(0),
        total_ram: settings::total_ram(),
    })
}

pub(super) fn home_dir() -> Option<String> {
    std::env::var("USERPROFILE").ok()
}

// 문제 보고 파일을 만들어 데이터 폴더\reports에 저장한다. 실패하면 기록만 하고 None.
pub fn write_problem_report(app: &AppHandle) -> Option<PathBuf> {
    let inst = last_instance(); // 마지막으로 게임을 시작한 인스턴스
    let game = instance::dir_of(&inst.id);
    let s = instance::effective_settings(&settings::load(), &inst.settings);
    let mut mods: Vec<String> =
        std::fs::read_dir(game.join("mods")).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar")).collect()).unwrap_or_default();
    mods.sort();
    let (crash, last_exit) = with_state(|st| (st.last_crash.clone(), st.last_exit.clone()));
    let crash_files = crash.as_ref().map(|c| c.0.clone()).unwrap_or_default();
    let info = report::ReportInfo {
        created_at: system::now_ko(),
        launcher_version: paths::app_version().into(),
        minecraft: inst.mc_version.clone(),
        forge: settings_cmd::loader_text(&inst),
        os: system::os_text(),
        total_ram: settings::total_ram(),
        max_ram: s["maxRam"].as_i64().unwrap_or(0),
        instance: inst.name.clone(),
        modpack_version: if inst.managed.is_some() {
            crate::mods::state::read_state_version(&game)
        } else {
            inst.source.as_ref().filter(|s| s.provider != "file").map(|s| format!("{} {} ({})", s.title, s.version_name, s.provider))
        },
        last_exit,
        causes: if crash.is_some() { crash_causes() } else { vec![] },
        net_check: crate::home::net::last_report_lines(),
        mod_files: mods,
        launcher_lines: app.state::<logbus::LogMemory>().lines(),
        crash_report: crash_files.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES)),
        crash_report_name: crash_files.crash_report.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()),
        jvm_crash: crash_files.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES)),
        game_log: report::read_tail(&game.join("logs").join("latest.log"), report::GAME_LOG_BYTES),
        launcher_errors: report::read_tail(&paths::user_data().join("logs").join("launcher.log"), report::LAUNCHER_ERROR_BYTES),
    };
    let text = report::build_report(&info, home_dir().as_deref());
    match report::save_report(&paths::user_data().join("reports"), &text) {
        Ok(f) => Some(f),
        Err(e) => {
            crash_log::write(app, "problem-report", &e);
            None
        }
    }
}

pub(super) fn crash_file_to_show() -> Option<PathBuf> {
    with_state(|s| s.last_crash.as_ref().map(|(c, log)| c.crash_report.clone().unwrap_or_else(|| log.clone())))
}

#[tauri::command]
pub fn problem_open_crash(app: AppHandle) -> String {
    match crash_file_to_show() {
        Some(f) if f.exists() => system::open_path(&app, &f),
        _ => "열 수 있는 오류 보고서가 없어요.".into(),
    }
}

#[tauri::command]
pub fn problem_copy_crash(app: AppHandle) -> bool {
    let Some(text) = crash_file_to_show().and_then(|f| report::read_tail(&f, report::CRASH_REPORT_BYTES)) else { return false };
    system::copy_text(&app, &report::clean_report_text(&text, home_dir().as_deref()))
}

#[tauri::command]
pub async fn problem_report(app: AppHandle) -> Value {
    let Some(file) = write_problem_report(&app) else { return json!({ "ok": false, "error": "문제 보고 파일을 만들지 못했어요." }) };
    with_state(|s| s.last_report = Some(file.clone()));
    let _ = system::reveal(&app, &file);
    json!({ "ok": true, "fileName": file.file_name().map(|n| n.to_string_lossy().to_string()) })
}

#[tauri::command]
pub fn problem_show_report(app: AppHandle) -> String {
    match with_state(|s| s.last_report.clone()) {
        Some(f) if f.exists() => system::reveal(&app, &f).err().unwrap_or_default(),
        _ => "저장된 보고 파일이 없어요.".into(),
    }
}

// 로그 복사. 너무 길지 않을 때만(약 2MB) 클립보드에 넣는다.
#[tauri::command]
pub fn clipboard_copy(app: AppHandle, text: String) -> bool {
    if text.is_empty() || text.chars().count() > 2_000_000 {
        return false;
    }
    system::copy_text(&app, &text)
}
