use super::*;

pub(super) fn game_log_of(game: &Path) -> PathBuf {
    game.join("logs").join("latest.log")
}

// 마지막 튕김이 이 인스턴스의 것일 때만 (다른 인스턴스의 보고에 섞이지 않게)
fn crash_of(last: Option<(report::CrashFiles, PathBuf)>, game_log: &Path) -> Option<report::CrashFiles> {
    last.filter(|(_, log)| log == game_log).map(|(c, _)| c)
}

pub(super) fn crash_causes() -> Vec<Value> {
    let Some((crash, game_log)) = with_state(|s| s.last_crash.clone()) else { return vec![] };
    let s = instance::effective_settings(&settings::load(), &last_instance().settings); // 튕긴 인스턴스에 실제로 쓰인 메모리
    let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
    let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
    let gl = crash.read_log(&game_log);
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
    let game_log = game_log_of(&game);
    let crash = crash_of(crash, &game_log);
    let crash_files = crash.clone().unwrap_or_default();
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
        game_log: crash_files.read_log(&game_log),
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
    let (crash, log) = with_state(|s| s.last_crash.clone())?;
    crash.crash_report.clone().or_else(|| crash.owns_log(&log).then_some(log))
}

#[tauri::command]
pub fn problem_open_crash(app: AppHandle) -> String {
    match crash_file_to_show() {
        Some(f) if f.exists() => system::open_path(&app, &f),
        _ => "열 수 있는 기록이 없어요. 런처의 로그 화면을 봐 주세요.".into(),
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

// 복사할 글을 고른다 (순수 함수, 시험이 본다). 너무 길지 않을 때만(약 2MB). log가 true면 보고서와 같은 가리기를 거친다.
// 로그가 아닌 복사(공유 코드·서버 주소·초대 링크 등)는 한 글자도 바꾸지 않는다: 가리기 규칙이 긴 글자 덩어리(40자 이상)를 가려서 코드를 망가뜨린다.
fn text_to_copy(text: &str, log: bool, home: Option<&str>) -> Option<String> {
    if text.is_empty() || text.chars().count() > 2_000_000 {
        return None;
    }
    Some(if log { report::clean_report_text(text, home) } else { text.to_string() })
}

// 글 복사 (로그가 아닌 것: 주소·코드·링크). 그대로 복사한다.
#[tauri::command]
pub fn clipboard_copy(app: AppHandle, text: String) -> bool {
    text_to_copy(&text, false, None).is_some_and(|t| system::copy_text(&app, &t))
}

// 로그 복사: 로그인 토큰 같은 비밀과 사용자 이름이 든 폴더 경로를 가리고 복사한다 (L-23). 문제 보고서와 같은 규칙.
#[tauri::command]
pub fn clipboard_copy_log(app: AppHandle, text: String) -> bool {
    text_to_copy(&text, true, home_dir().as_deref()).is_some_and(|t| system::copy_text(&app, &t))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 로그를 쓰기 전에 꺼진 게임: 지난번 게임의 latest.log를 원인으로 보지 않는다
    #[test]
    fn log_from_before_this_start_is_ignored() {
        let game = std::env::temp_dir().join(format!("mlw-stale-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("logs")).unwrap();
        let log = game_log_of(&game);
        std::fs::write(&log, "java.lang.OutOfMemoryError: Java heap space\n").unwrap();
        let started = std::fs::metadata(&log).unwrap().modified().unwrap() + Duration::from_secs(60); // 지난번 로그는 1분 전 것
        let crash = report::find_crash_files(&game, started);
        assert_eq!(crash.read_log(&log), None);
        // 이번에 쓴 로그는 본다 (파일 시각이 2초까지 이르게 적혀도)
        for early in [0, 2] {
            std::fs::File::options().write(true).open(&log).unwrap().set_modified(started - Duration::from_secs(early)).unwrap();
            assert!(crash.read_log(&log).unwrap().contains("OutOfMemoryError"), "{early}");
        }
        // 튕긴 적이 없으면(직접 만드는 보고) 있는 로그를 그대로 넣는다
        assert!(report::CrashFiles::default().read_log(&log).is_some());
        let _ = std::fs::remove_dir_all(&game);
    }

    #[test]
    fn crash_goes_only_into_its_own_instance_report() {
        let (a, b) = (game_log_of(Path::new("C:/g/instances/a")), game_log_of(Path::new("C:/g/instances/b")));
        let crash = report::CrashFiles { crash_report: Some("crash-1.txt".into()), ..Default::default() };
        assert!(crash_of(Some((crash.clone(), a.clone())), &a).is_some_and(|c| c.crash_report.is_some()));
        assert!(crash_of(Some((crash, a)), &b).is_none());
        assert!(crash_of(None, &b).is_none());
    }

    // 가짜 토큰·가짜 사용자 폴더만 쓴다
    const FAKE_JWT: &str = "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ0ZXN0In0.c2lnbmF0dXJl";
    const LOG: &str = "[12:00] --accessToken eyJhbGciOiJub25lIn0.eyJzdWIiOiJ0ZXN0In0.c2lnbmF0dXJl --gameDir C:\\Users\\Kim\\AppData\\x";

    #[test]
    fn log_copy_masks_tokens_and_home() {
        let t = text_to_copy(LOG, true, Some("C:\\Users\\Kim")).unwrap();
        assert!(!t.contains(FAKE_JWT) && !t.contains("eyJ"));
        assert!(t.contains("--accessToken ***") && t.contains("%USERPROFILE%\\AppData\\x") && !t.contains("Kim"));
        // 긴 비밀 글자(40자 이상)도 가린다
        let long = "A1b2".repeat(15);
        assert_eq!(text_to_copy(&format!("key {long} ok"), true, None).unwrap(), "key *** ok");
    }

    // 로그가 아닌 복사는 한 글자도 바뀌지 않는다 (공유 코드·초대 링크·주소)
    #[test]
    fn other_copies_are_byte_identical() {
        let share = format!("mlshare:{}", "AbCd0123_-+/=".repeat(8)); // 40자가 넘는 코드
        for s in
            [LOG, share.as_str(), "mylauncher://wake?server=play.example.com:25565&key=0123456789abcdef0123456789abcdef0123456789abcdef", "play.example.com:25565", "C:\\Users\\Kim\\x", "  끝 공백\n"]
        {
            assert_eq!(text_to_copy(s, false, Some("C:\\Users\\Kim")).as_deref(), Some(s), "{s}");
        }
        // 같은 글을 로그로 복사하면 코드가 가려진다는 것도 확인 (그래서 둘을 나눠 놓았다)
        assert_ne!(text_to_copy(&share, true, None).as_deref(), Some(share.as_str()));
    }

    #[test]
    fn empty_and_huge_texts_are_refused() {
        assert!(text_to_copy("", true, None).is_none() && text_to_copy("", false, None).is_none());
        assert!(text_to_copy(&"a ".repeat(1_000_001), false, None).is_none());
        assert!(text_to_copy(&"a ".repeat(1_000_001), true, None).is_none());
    }
}
