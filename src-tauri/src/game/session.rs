use super::*;

pub(super) const GAME_INSTALL_BYTES: u64 = 2 * system::GB; // 처음 설치 전에 남아 있어야 하는 공간

#[tauri::command]
pub fn game_installed() -> bool {
    let inst = instance::active();
    !inst.id.is_empty() && install::is_installed(&library::meta_dir(), &inst)
}

#[tauri::command]
pub fn game_cancel() -> bool {
    with_state(|s| s.control.as_ref().map(|c| c.cancel()).unwrap_or(false))
}

#[tauri::command]
pub fn game_open_folder(app: AppHandle) -> String {
    let dir = library::game_dir();
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

// 화면에서 "게임 시작"을 요청하면 바로 돌려주고(진행 상황은 로그로), 뒤에서 시작 과정을 돌린다.
// world: 켜자마자 들어갈 월드 폴더 이름 (지금 고른 인스턴스의 saves에 실제로 있을 때만 쓴다)
// mode는 정해진 셋('play' 게임 실행, 'update' 업데이트만, 'verify' 무결성 검사) 중 하나로만 받는다.
// instance_id: 화면에서 플레이를 누른 순간의 인스턴스. 지금 고른 것과 다르면(누른 뒤 바꿨다) 다른 게임을 켜지 않고 알린다. 없으면(None) 지금 고른 것을 쓴다.
#[tauri::command]
pub fn game_start(app: AppHandle, mode: String, world: Option<String>, instance_id: Option<String>) {
    let log = {
        let app = app.clone();
        move |t: &str| logbus::log(&app, t)
    };
    let flags = app.state::<Flags>();
    if flags.restoring.load(Ordering::SeqCst) {
        log("알림: 월드를 복원하는 중이라 지금은 시작할 수 없어요. 끝난 뒤 다시 눌러 주세요.");
        let _ = app.emit("game:state", "idle");
        return;
    }
    if flags.library_moving.load(Ordering::SeqCst) {
        log("알림: 게임 폴더를 옮기는 중이라 지금은 시작할 수 없어요. 끝난 뒤 다시 눌러 주세요.");
        let _ = app.emit("game:state", "idle");
        return;
    }
    let mode = match mode.as_str() {
        "update" | "verify" => mode,
        _ => "play".to_string(),
    };
    let active = instance::active();
    if active.id.is_empty() {
        log("알림: 켤 인스턴스가 없어요. 먼저 인스턴스를 만들어 주세요.");
        publish(&app);
        return;
    }
    if let Some(pressed) = instance_id.as_deref().filter(|id| !id.is_empty()) {
        if pressed != active.id {
            log("알림: 플레이를 누른 뒤 다른 인스턴스를 골랐어요. 켤 인스턴스를 확인하고 다시 눌러 주세요.");
            publish(&app);
            return;
        }
    }
    let multi = settings::load()["multiGame"] != false;
    // 받기·준비는 한 번에 하나. 같은 인스턴스는 두 번 켜지 않는다 (같은 폴더를 두 게임이 쓰면 월드·설정이 깨진다).
    let refused = with_state(|s| {
        if s.prep {
            Some("다른 것을 받거나 준비하는 중이에요. 끝난 뒤 다시 눌러 주세요.")
        } else if s.locks.contains_key(&active.id) {
            Some("이 인스턴스의 모드·팩을 받거나 바꾸는 중이에요. 끝난 뒤 다시 눌러 주세요.")
        } else if s.games.contains_key(&active.id) {
            Some("이 인스턴스는 이미 켜져 있어요.")
        } else if !s.games.is_empty() && (!multi || mode != "play") {
            Some(if multi {
                "다른 게임이 켜져 있어서 받기·검사는 끝난 뒤에 할 수 있어요."
            } else {
                "다른 게임이 켜져 있어요. 설정 › 게임에서 '게임 여러 개 같이 켜기'를 켜면 같이 켤 수 있어요."
            })
        } else {
            None
        }
    });
    if let Some(why) = refused {
        log(&format!("알림: {why}")); // "알림: "으로 시작하면 화면이 토스트로도 보인다
        publish(&app);
        return;
    }
    // 모드팩 설치·업데이트가 도중에 멈춘 인스턴스는 켜지 않는다 (모드가 섞였거나 반만 있다)
    if let Some(why) = (mode == "play").then(|| crate::packs::unfinished::play_gate(&active.id)).flatten() {
        log(&format!("알림! {why}")); // "알림! ": 토스트가 오래 떠 있다
        publish(&app);
        return;
    }
    let control = Arc::new(RunControl::default());
    with_state(|s| {
        s.prep = true;
        s.prep_id = Some(active.id.clone());
        s.control = Some(control.clone());
    });
    publish(&app);
    let guard_app = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let log = {
            let app = app.clone();
            move |t: &str| logbus::log(&app, t)
        };
        match start(&app, &mode, world, &control, &log).await {
            Ok(Some(l)) => {
                // 준비가 끝나고 게임 프로세스가 떴다: 준비 칸을 비우고 켜진 게임 목록에 넣는다
                with_state(|s| {
                    s.prep = false;
                    s.prep_id = None;
                    s.control = None;
                    s.games.insert(l.id.clone(), GameRun { name: l.name.clone(), started: l.started, max_mb: l.max_mb, server: l.server.clone(), found: false });
                });
                publish(&app);
                watch_game(app.clone(), l);
            }
            Ok(None) => end_prep(&app),
            Err(e) => {
                if control.cancelled() {
                    log("받기를 취소했어요.");
                } else {
                    log(&format!("오류: {e}"));
                    crash_log::write(&app, "game-start", &e);
                }
                end_prep(&app);
            }
        }
    });
    // 시작 작업이 도중에 비정상 종료(panic)하면 '게임 중' 상태가 영원히 남아 런처를 못 끄므로, 여기서 상태를 풀어 준다.
    tauri::async_runtime::spawn(async move {
        if task.await.is_err() {
            crash_log::write(&guard_app, "game-start-panic", "게임 시작 작업이 비정상 종료했어요.");
            logbus::log(&guard_app, "오류: 시작 작업이 예상치 못하게 멈췄어요. 문제 보고를 보내 주세요.");
            end_prep(&guard_app);
        }
    });
}

// 인스턴스의 게임을 받는다: 마인크래프트 본체 → 필요한 Java → 모드 로더. 이미 깔려 있으면 건너뛴다 (verify면 파일을 다시 확인한다).
// 게임을 켤 때(start)와 다른 런처에서 가져올 때 같이 쓴다. 로그인은 필요 없다. 돌려주는 값: (쓸 Java, 실행할 버전 이름)
pub async fn install_game(inst: &mut instance::Instance, verify: bool, java: &settings::JavaPrefs, control: &RunControl, log: &(dyn Fn(&str) + Sync)) -> Result<(java::JavaChoice, String), String> {
    let (choice, id) = prepare_game(inst, verify, java, control, log).await?;
    save_installed(inst, &id)?;
    Ok((choice, id))
}

// 설치 끝 표시(version_id)를 적는다. 받는 동안 사용자가 바꾼 이름·설정이 사라지지 않게, 디스크에서 다시 읽어 그 칸만 바꿔 쓴다.
pub fn save_installed(inst: &mut instance::Instance, id: &str) -> Result<(), String> {
    if inst.version_id.as_deref() == Some(id) {
        return Ok(()); // 이미 깔려 있던 것
    }
    instance::update(inst, |c| c.version_id = Some(id.to_string()))
}

// install_game에서 설치 끝 표시를 적는 것만 뺀 것: 공용 meta에 깔기만 하고 instance.json은 건드리지 않는다.
// 모드팩 업데이트는 새 로더를 적은 사본으로 이것을 부르고, 모드까지 다 바꾼 뒤에 표시를 적는다 (모드가 실패하면 옛 로더 정보에 새 표시가 섞이지 않게).
pub async fn prepare_game(inst: &instance::Instance, verify: bool, java: &settings::JavaPrefs, control: &RunControl, log: &(dyn Fn(&str) + Sync)) -> Result<(java::JavaChoice, String), String> {
    let meta = library::meta_dir();
    std::fs::create_dir_all(&meta).map_err(|e| e.to_string())?;
    let installed = !verify && install::is_installed(&meta, inst);

    // 이 버전에 필요한 Java는 버전 정보에 적혀 있다 (버전 정보가 없으면 먼저 받는다).
    let version = install::ensure_version_json(&meta, &inst.mc_version, verify, &control.token(), log).await?;
    control.check()?;
    let (component, need) = install::java_requirement(&version);
    let t = std::time::Instant::now();
    let choice = java::ensure_java(java.for_need(need).as_deref(), &component, need, verify, control.token(), log).await?;
    log(&format!("시간: Java 준비 {:.1}초", t.elapsed().as_secs_f32()));
    control.check()?;
    log(&format!("Java {} 확인{}", choice.major, if choice.bundled { " (런처 전용 Java)" } else { " (직접 고른 Java 또는 컴퓨터의 Java)" }));
    if !java::java_ok(need, choice.major) {
        return Err(format!("이 버전에는 Java {need}이(가) 필요해요. (현재 Java {})", choice.major));
    }

    let fid = if installed {
        let id = inst.version_id.clone().unwrap_or_else(|| inst.mc_version.clone());
        log(&format!("게임과 모드 로더가 이미 설치되어 있어요. 설치 확인은 건너뛰어요. ({id})"));
        id
    } else {
        log(&format!("단계: {}", install::STAGE_GAME));
        system::ensure_free_space(&meta, GAME_INSTALL_BYTES)?;
        let id = install::install_all(&meta, inst, &version, &choice.java, verify, control.token(), log).await?;
        control.check()?;
        id
    };
    Ok((choice, fid))
}

// 게임 시작: 로그인 확인 → 본체 받기 → Java 확인 → 모드 로더 설치 → (기본 인스턴스면) 모드 맞추기 → 실행.

pub(super) async fn start(app: &AppHandle, mode: &str, world: Option<String>, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync)) -> Result<Option<Launched>, String> {
    let mut inst = instance::active();
    let s = instance::effective_settings(&settings::load(), &inst.settings); // 인스턴스만의 설정이 있으면 그것이 먼저
    let managed = inst.managed.as_deref() == Some(instance::MANAGED_RPG);
    with_state(|s| s.last_instance = Some(inst.id.clone()));
    log(&format!("인스턴스: {} (마인크래프트 {}{})", inst.name, inst.mc_version, if inst.loader == "vanilla" { String::new() } else { format!(" · {} {}", inst.loader, inst.loader_version) }));

    let verify = mode == "verify";
    let update_only = mode == "update" || verify;
    if verify {
        log("게임 파일을 검사해요. 게임·모드 로더·모드 파일을 확인하고 깨진 파일은 다시 받아요. 게임은 켜지 않아요.");
    } else if update_only {
        log("업데이트만 해요. 다 받아도 게임은 켜지 않아요.");
    }
    // 게임을 켤 때만 로그인을 확인한다. 오프라인 실행은 하지 않는다.
    // 로그인 확인(인터넷 요청)과 게임·Java 확인은 서로 기다릴 필요가 없어서 동시에 한다.
    // 로그인이 실패하면 받던 것을 바로 멈추고 안내한다 (큰 파일을 받기 전에 알리던 것과 같다).
    // (개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_OFFLINE=이름 이면 시험용 임시 계정으로 실행 명령을 확인한다. 배포판에는 이 코드가 없다.)
    let login = async {
        if update_only {
            return Ok::<Option<crate::account::auth::McSession>, String>(None);
        }
        #[cfg(debug_assertions)]
        let session = match std::env::var("MYLAUNCHER_TEST_OFFLINE") {
            Ok(name) => Some(crate::account::auth::McSession { name, id: "00000000000040008000000000000001".into(), access_token: "0".into(), xuid: "0".into() }),
            Err(_) => crate::account::auth::get_session().await?,
        };
        #[cfg(not(debug_assertions))]
        let session = crate::account::auth::get_session().await?;
        control.check()?;
        let session = session.ok_or("로그인이 필요해요. Microsoft 계정으로 로그인한 뒤 다시 시작해 주세요.")?;
        log(&format!("정품 계정으로 실행: {}", session.name));
        Ok(Some(session))
    };

    let meta = library::meta_dir();
    let game = instance::dir_of(&inst.id);
    std::fs::create_dir_all(&game).map_err(|e| e.to_string())?;
    log(&format!("게임 폴더: {}", game.display()));
    // 마인크래프트 본체·모드 로더·Java: 이미 깔려 있으면 건너뛴다 (모드팩을 받을 때도 같은 함수로 미리 받아 둔다)
    let java_prefs = settings::JavaPrefs::new(&settings::load(), inst.settings.java_path.clone());
    let (account, (choice, fid)) = tokio::try_join!(login, install_game(&mut inst, verify, &java_prefs, control, log))?;

    if managed {
        log("단계: 모드 확인 중");
        crate::mods::sync::sync_for_start(app, &game, log, verify, s["backupWorlds"] == true, s["previewChannel"] == true, control.token()).await?;
        control.check()?;
    }

    if verify {
        launch::reset_natives(&meta, &fid); // 풀어 둔 네이티브 dll도 다음 실행 때 다시 풀게 한다
    }
    if update_only {
        log(if verify { "무결성 검사 완료. 게임은 켜지 않았어요." } else { "업데이트 완료. 게임은 켜지 않았어요." });
        with_state(|st| st.control = None);
        return Ok(None);
    }
    // 튕기는 모드를 찾는 중이면 모드 파일을 기록대로 맞춘다 (어긋난 채 켜면 엉뚱한 모드가 범인이 된다)
    system::blocking(|| crate::mods::bisect::prepare_start(&inst.id))?;
    log("다 받았어요. 게임을 켜요.");
    let lang = launcher_lang(&inst.mc_version);
    ensure_default_options(&game, &s, lang, log);
    // 새로 만든 인스턴스는 처음 한 번만 감도·FOV 등을 넣고 표시를 지운다 (그다음부터 게임 안에서 바꾼 값을 건드리지 않는다)
    if inst.first_options {
        apply_first_options(&game, &s, log);
        inst.first_options = false;
        let _ = instance::modify(&inst.id, |i| i.first_options = false);
    }
    if s["syncGameLanguage"] == true {
        sync_language(&game, lang, log);
    }
    let account = account.unwrap();
    let mut extra = settings::parse_jvm_args(s["jvmArgs"].as_str().unwrap_or(""));
    extra.retain(|a| !launch::UTF8_JVM_ARGS.contains(&a.as_str()));
    // 메모리 그래프용 GC 로그 (Java 9 이상, 사용자가 직접 정하지 않았을 때만. game/perf/metrics.rs)
    // logs 폴더가 없으면 Java가 켜지지 않으니 먼저 만들고, 못 만들면 인자를 넣지 않는다
    let gc_log = metrics::gc_log_arg(choice.major, &extra).filter(|_| metrics::prepare_gc_log_dir(&game)).map(|a| extra.push(a)).is_some();
    let (min_mem, max_mem) = (s["minRam"].as_i64().unwrap_or(1024), s["maxRam"].as_i64().unwrap_or(4096));
    let server = crate::update::config::server_address();
    instance::mark_played(&inst.id);
    // 화면에서 온 월드 이름은 믿지 않는다: 안전한 이름이고 이 인스턴스의 saves에 있을 때만
    let world = world.filter(|w| backup::is_safe_world_name(w) && game.join("saves").join(w).join("level.dat").is_file());
    // 내 서버 화면의 [접속하기]가 걸어 둔 주소가 있으면 그것이 먼저 (한 번만)
    let join = autoconnect::take_join();
    let world = if join.is_some() { None } else { world };
    let want_addr = if join.is_some() {
        join
    } else if world.is_some() {
        None
    } else if managed {
        (s["autoConnect"] == true).then(|| format!("{}:{}", server.0, server.1))
    } else {
        inst.settings.auto_connect.clone()
    };
    let auto_address: Option<String> = match want_addr {
        Some(addr) => {
            let (address, note) = autoconnect::resolve(&addr, s["autoConnectOnlyOnline"] != false, |h, p| async move { crate::home::server::check(&h, p).await }).await;
            if let Some(n) = note {
                log(&n);
            }
            address
        }
        None => None,
    };
    let input = launch::LaunchInput {
        meta: &meta,
        game: &game,
        version_id: &fid,
        name: &account.name,
        uuid: &account.id,
        access_token: &account.access_token,
        xuid: &account.xuid,
        min_mem,
        max_mem,
        extra_jvm: extra,
        width: s["width"].as_i64().unwrap_or(854),
        height: s["height"].as_i64().unwrap_or(480),
        fullscreen: s["fullScreen"] == true,
        // 서버 인스턴스는 설정의 "자동 접속"과 서버 주소, 그 밖의 인스턴스는 인스턴스 설정에 적은 서버 주소
        quick_play_multiplayer: auto_address.clone(),
        quick_play_singleplayer: world,
    };
    // log4j 안전 설정 파일: 없거나 지문이 틀리면 다시 받는다 (뚫린 log4j를 쓰는 버전은 못 받으면 켜지 않는다)
    install::ensure_log_config(&meta, &fid, &control.token(), log).await?;
    control.check()?;
    let args = launch::build_args(&input)?;
    // 시작 전 명령 (직접 적은 것만). 실패하거나 30초가 넘어도 게임은 그대로 켠다.
    let hooks = hooks::from_settings(&s);
    let mut ctx_env = hooks::context_env(&inst.name, &game, &inst.mc_version);
    if !hooks.pre.is_empty() {
        log("시작 전 명령을 실행해요.");
        match system::blocking(|| hooks::run_command(&hooks.pre, &game, &ctx_env, hooks::PRE_TIMEOUT)) {
            Ok(()) => log("시작 전 명령을 마쳤어요."),
            Err(e) => log(&format!("알림: 시작 전 명령이 잘 끝나지 않았어요 ({e}). 게임은 그대로 켜요.")),
        }
        control.check()?;
    }
    // 여기부터는 취소할 수 없다 (게임 프로세스를 만드는 중이다).
    control.mark_launched();
    with_state(|st| st.control = None);
    let started = SystemTime::now();
    // 다른 게임이 켜져 있으면 런처를 닫지 않는다 (닫으면 그 게임을 지켜볼 수 없다)
    let others = with_state(|st| st.games.len());
    // 켜진 서버가 있어도 닫지 않는다 (런처가 꺼지면 서버만 화면 없이 남아 멈출 방법이 작업 관리자뿐이다)
    let servers = super::server::run::running_count();
    let close_on_launch = s["closeOnLaunch"] == true && others == 0 && servers == 0;
    if s["closeOnLaunch"] == true && others > 0 {
        log("다른 게임이 켜져 있어서 런처를 닫지 않아요.");
    } else if s["closeOnLaunch"] == true && servers > 0 {
        log("서버가 켜져 있어서 런처를 닫지 않아요.");
    }
    if !hooks.wrapper.is_empty() {
        log(&format!("Java 앞에 붙일 명령을 써요: {}", hooks.wrapper[0]));
    }
    if !hooks.env.is_empty() {
        log(&format!("환경 변수 {}개를 게임에 줘요.", hooks.env.len()));
    }
    // 노트북 외장 그래픽 (설정이 꺼져 있으면 예전에 적은 것을 지운다)
    if let Some(m) = system::blocking(|| gpu::before_launch(&choice.java, s["gpuHighPerf"] == true)) {
        log(&m);
    }
    let child = launch::spawn(&choice.java, &game, &args, close_on_launch, &hooks.wrapper, &hooks.env).map_err(|e| {
        if hooks.wrapper.is_empty() {
            e
        } else {
            format!("{e} (Java 앞에 붙일 명령을 확인해 주세요)")
        }
    })?;
    log(&format!("게임 프로세스 시작 (PID {}) · 메모리 {min_mem}~{max_mem}MB", child.id().unwrap_or(0)));
    // 런처가 꺼졌다 켜져도 이 게임을 알아보게 적어 둔다 (런처를 닫고 켠 경우에도). 못 적어도 게임은 그대로 켠다.
    if let Some(pid) = child.id() {
        if let Err(e) = alive::record(alive::Kind::Game, &inst.id, &inst.name, pid, max_mem, auto_address.clone(), 0) {
            log(&format!("알림: 켜진 게임을 기록하지 못했어요 ({e}). 런처를 껐다 켜면 이 게임을 알아보지 못해요."));
        }
    }
    if !close_on_launch {
        // Java 앞에 다른 명령을 붙였으면 그 프로세스는 Java가 아니라 메모리를 재지 않는다 (GC 로그는 읽는다)
        metrics::start(app, child.id().filter(|_| hooks.wrapper.is_empty()), max_mem.max(0) as u64, &game, gc_log, &inst.id);
    }
    if close_on_launch {
        // 런처가 닫혀도 게임이 계속 실행되게 떨어진 프로세스로 띄웠다. 런처를 끈다.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            app.state::<Flags>().quitting.store(true, Ordering::SeqCst);
            app.exit(0);
        });
        return Ok(None);
    }
    // 게임이 켜졌다: 설정에서 켠 경우 런처를 트레이로 숨긴다 (게임이 모두 끝나면 다시 띄운다)
    if others > 0 {
        // 이미 첫 게임 때 숨기거나 내렸다
    } else if s["hideToTray"] == true {
        app.state::<crate::core::tray::TrayHider>().game_started(app);
    } else if s["minimizeOnLaunch"] == true {
        // 런처 창을 작업 표시줄로 내린다 (게임이 끝나면 on_exit가 다시 올린다)
        for w in app.webview_windows().into_values() {
            if w.minimize().is_ok() {
                MINIMIZED_BY_GAME.store(true, Ordering::SeqCst);
            }
        }
    }
    // 끝난 뒤 명령은 게임이 꺼질 때 (런처가 이미 닫혔다면 실행되지 않는다)
    ctx_env.push(("MYLAUNCHER_EXIT_CODE".into(), String::new()));
    let post = (!hooks.post.is_empty()).then(|| PostExit { cmd: hooks.post.clone(), dir: game.clone(), env: ctx_env });
    Ok(Some(Launched { child, token: account.access_token, started, post, id: inst.id.clone(), name: inst.name.clone(), max_mb: max_mem, server: auto_address, tag: others > 0 }))
}
