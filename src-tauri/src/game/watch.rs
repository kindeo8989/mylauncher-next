use super::*;

// 켜진 게임 프로세스와 지켜볼 때 필요한 것
pub(super) struct Launched {
    pub(super) child: tokio::process::Child,
    pub(super) token: String,
    pub(super) started: SystemTime,
    pub(super) post: Option<PostExit>,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) max_mb: i64,
    pub(super) server: Option<String>,
    pub(super) tag: bool, // 다른 게임이 같이 켜져 있어 게임 로그 줄에 인스턴스 이름을 붙인다
}

// 게임이 끝난 뒤에 실행할 명령과 그 재료
pub(super) struct PostExit {
    pub(super) cmd: String,
    pub(super) dir: PathBuf,
    pub(super) env: Vec<(String, String)>,
}

// "게임을 켠 뒤 런처 최소화"로 창을 내려 뒀다 (게임이 끝나면 다시 올린다)
pub(super) static MINIMIZED_BY_GAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// 게임이 끝난 뒤 명령을 뒤에서 실행한다 (제한 5분). 실패해도 기록만 한다.
pub(super) fn run_post_exit(app: &AppHandle, post: PostExit, code: Option<i32>) {
    let mut env = post.env;
    if let Some(e) = env.iter_mut().find(|(k, _)| k == "MYLAUNCHER_EXIT_CODE") {
        e.1 = code.map(|c| c.to_string()).unwrap_or_default();
    }
    let app = app.clone();
    std::thread::spawn(move || match hooks::run_command(&post.cmd, &post.dir, &env, hooks::POST_TIMEOUT) {
        Ok(()) => logbus::log(&app, "끝난 뒤 명령을 마쳤어요."),
        Err(e) => logbus::log(&app, format!("알림: 끝난 뒤 명령이 잘 끝나지 않았어요 ({e}).")),
    });
}

// 게임 프로세스를 지켜본다: 게임이 내보내는 글자를 로그로 보여 주고(토큰은 가림), 끝나면 비정상 종료인지 본다.
pub(super) fn watch_game(app: AppHandle, l: Launched) {
    let Launched { mut child, token, started, post, id, name, tag, .. } = l;
    let pid = child.id().unwrap_or(0);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    // 게임 두 개가 같이 켜져 있으면 줄 앞에 인스턴스 이름을 붙여 섞여도 알아볼 수 있게 한다
    let prefix = if tag { format!("[게임] [{name}] ") } else { "[게임] ".to_string() };
    // 먼저 켜진 게임도 다음 게임이 켜진 뒤에는 이름을 붙이게, 줄마다 다른 게임이 켜져 있는지 본다
    let own = id.clone();
    let pump = move |app: AppHandle, token: String, stream: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>| {
        let (prefix, own, name) = (prefix.clone(), own.clone(), name.clone());
        async move {
            let Some(s) = stream else { return };
            let mut reader = tokio::io::BufReader::new(s);
            let mut buf = vec![];
            // 게임은 켜지는 동안 로그를 1초에 수백 줄씩 낸다. 한 줄마다 화면에 보내면 런처가 CPU를 많이 써서,
            // 0.1초 동안(또는 200줄까지) 모았다가 한 번에 보낸다. 줄이 끊기면 0.1초 뒤에 남은 것을 보낸다.
            const FLUSH_AFTER: Duration = Duration::from_millis(100);
            const FLUSH_LINES: usize = 200;
            let mut batch: Vec<String> = vec![];
            let mut first_at = std::time::Instant::now();
            loop {
                let wait = if batch.is_empty() { Duration::from_secs(3600) } else { FLUSH_AFTER.saturating_sub(first_at.elapsed()) };
                // read_until은 도중에 멈춰도 읽은 바이트를 buf에 남겨 두므로, 시간이 다 되어 멈춰도 줄이 잘리지 않는다
                match tokio::time::timeout(wait, reader.read_until(b'\n', &mut buf)).await {
                    Err(_) => logbus::log_many(&app, std::mem::take(&mut batch)),
                    Ok(Ok(0)) | Ok(Err(_)) => break,
                    Ok(Ok(_)) => {
                        let line = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                        buf.clear();
                        if !line.is_empty() {
                            crate::mods::e4mc::watch_line(&app, &own, &name, &line); // 친구와 같이 하기: e4mc 주소 찾기
                            if batch.is_empty() {
                                first_at = std::time::Instant::now();
                            }
                            let multi = with_state(|s| s.games.keys().any(|k| *k != own));
                            let head = if multi { format!("[게임] [{name}] ") } else { prefix.clone() };
                            batch.push(format!("{head}{}", launch::hide_token(&line, &token)));
                        }
                        if batch.len() >= FLUSH_LINES || (!batch.is_empty() && first_at.elapsed() >= FLUSH_AFTER) {
                            logbus::log_many(&app, std::mem::take(&mut batch));
                        }
                    }
                }
            }
            logbus::log_many(&app, batch);
        }
    };
    let mask_token = token.clone();
    let t1 = tauri::async_runtime::spawn(pump(app.clone(), token.clone(), stdout.map(|s| Box::new(s) as _)));
    let t2 = tauri::async_runtime::spawn(pump(app.clone(), token, stderr.map(|s| Box::new(s) as _)));
    tauri::async_runtime::spawn(async move {
        let code = match child.wait().await {
            Ok(s) => s.code(),
            Err(e) => {
                logbus::log(&app, format!("오류: 게임을 실행하지 못했어요. ({e})"));
                None
            }
        };
        let _ = t1.await;
        let _ = t2.await;
        // Java가 튕기며 만든 hs_err 파일에 든 토큰을 가린다. 끝난 뒤 명령·튕김 안내·문제 보고가 그 파일을 읽기 전에 해야 한다.
        let dir = instance::dir_of(&id);
        let _ = tauri::async_runtime::spawn_blocking(move || jvmlog::mask_dir(&dir, started, Some(&mask_token))).await;
        alive::forget(alive::Kind::Game, &id, pid); // 끝났으니 다시 찾기 기록에서 지운다
        let others = with_state(|s| {
            s.games.remove(&id);
            s.games.len()
        });
        let who = if others > 0 || tag { format!(" ({})", instance::read(&id).map(|i| i.name).unwrap_or_default()) } else { String::new() };
        logbus::log(&app, format!("게임이 꺼졌어요{who}. (종료 코드 {})", code.map(|c| c.to_string()).unwrap_or("null".into())));
        publish(&app);
        if let Some(post) = post {
            run_post_exit(&app, post, code);
        }
        on_exit(&app, &id, code, started, others == 0);
    });
}

// last: 켜진 게임이 더 없다 (숨긴 창은 마지막 게임이 꺼질 때 다시 띄운다)
pub(super) fn on_exit(app: &AppHandle, id: &str, code: Option<i32>, started: SystemTime, last: bool) {
    if last {
        app.state::<crate::core::tray::TrayHider>().game_ended(app); // 숨겨 둔 창을 다시 띄운다 (튕김 안내 창도 보이게)
        if MINIMIZED_BY_GAME.swap(false, Ordering::SeqCst) {
            for w in app.webview_windows().into_values() {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }
    }
    // 튕김 안내·문제 보고는 방금 꺼진 게임 기준
    with_state(|s| s.last_instance = Some(id.to_string()));
    let id = id.to_string();
    instance::add_play_time(&id, started.elapsed().map(|d| d.as_secs()).unwrap_or(0));
    // 튕기는 모드 찾기(S) 중이면 모드 절반이 꺼진 판이라 로딩 시간·튕김 묶음·고친 방법에 넣지 않는다
    let bisecting = crate::mods::bisect::active(&id);
    if !bisecting {
        let id = id.clone();
        std::thread::spawn(move || startup_time::record(&id)); // 로딩 시간 기록 (P)
    }
    let game = instance::dir_of(&id);
    let crash = report::find_crash_files(&game, started);
    with_state(|s| s.last_exit = Some((code, system::now_ko())));
    if bisecting {
        let crashed = report::is_abnormal_exit(code, &crash);
        let cause = if crashed {
            let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
            let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
            let gl = report::read_tail(&game.join("logs").join("latest.log"), report::GAME_LOG_BYTES);
            crash_groups::cause_of(cr.as_deref(), jv.as_deref(), gl.as_deref(), code)
        } else {
            Default::default()
        };
        if crashed {
            with_state(|s| s.last_crash = Some((crash.clone(), game.join("logs").join("latest.log"))));
        }
        if crate::mods::bisect::on_exit(app, &id, crashed, &cause.fp, &cause.title) {
            if !last {
                for w in app.webview_windows().into_values() {
                    let _ = w.show();
                    let _ = w.unminimize();
                }
            }
            return;
        }
    }
    if !report::is_abnormal_exit(code, &crash) {
        // 전에 튕긴 인스턴스가 1분 넘게 잘 돌았으면 그 사이 바꾼 것을 "고친 방법"으로 (O)
        if started.elapsed().is_ok_and(|d| d.as_secs() >= 60) {
            let id = id.clone();
            std::thread::spawn(move || crash_groups::on_good_exit(&id));
        }
        return;
    }
    with_state(|s| s.last_crash = Some((crash.clone(), game.join("logs").join("latest.log"))));
    if !last {
        // 다른 게임이 아직 켜져 있어 창이 숨어 있을 수 있다: 튕김 안내가 보이게 창을 띄운다
        for w in app.webview_windows().into_values() {
            let _ = w.show();
            let _ = w.unminimize();
        }
    }
    // 친구가 버튼을 누르지 않고 창을 닫아도 남도록 문제 보고 파일을 바로 저장해 둔다.
    let file = write_problem_report(app);
    with_state(|s| s.last_report = file.clone());
    // 같은 원인으로 튕긴 적이 있는지 (O)
    let group = {
        let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
        let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
        let gl = report::read_tail(&game.join("logs").join("latest.log"), report::GAME_LOG_BYTES);
        let name = instance::read(&id).map(|i| i.name).unwrap_or_default();
        crash_groups::on_crash(&id, &name, cr.as_deref(), jv.as_deref(), gl.as_deref(), code)
    };
    let _ = app.emit(
        "game:crashed",
        json!({
            "code": code,
            "crashReport": crash.crash_report.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()),
            "reportSaved": file.is_some(),
            "causes": crash_causes(),
            "server": last_instance().managed.is_some(),
            "id": id,
            "group": group,
        }),
    );
}
