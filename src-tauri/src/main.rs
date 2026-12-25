// 런처의 Rust 쪽 시작점 (기존 Electron 런처 main.js의 역할): 창을 만들고, 트레이·런처 하나만 켜기·오류 기록·
// 켤 때 업데이트를 준비하고, 화면이 쓰는 창구(명령)를 모두 등록한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod core;
mod game;
mod home;
mod mods;
mod packs;
mod update;

use crate::core::second_start::{self, SecondStart};
use crate::core::{crash_log, logbus, tray};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Listener, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tray::TrayHider;

// 창 맨 위 제목 줄의 높이(px). 화면 쪽 theme.css의 --titlebar-height와 같아야 한다.
pub const TITLEBAR_HEIGHT: f64 = 44.0;

// 앱 전체 상태 표시.
#[derive(Default)]
pub struct Flags {
    pub quitting: AtomicBool,         // 앱이 정말 끝나는 중 (트레이 종료·업데이트 설치)
    pub close_to_tray: AtomicBool,    // 설정 "창을 닫아도 트레이에서 계속 실행"
    pub busy: AtomicBool,             // 게임을 받거나 하는 중
    pub restoring: AtomicBool,        // 월드 복원 중
    pub library_moving: AtomicBool,   // 게임 폴더를 옮기는 중
    pub close_after_move: AtomicBool, // 옮기는 중에 "취소하고 닫기"를 골랐다
    pub asking_close: AtomicBool,     // 그 물음 창이 떠 있다
    pub main_opened: AtomicBool,      // 이번에 켠 뒤 메인 창을 만든 적이 있다 (아니면 아직 켜는 중)
    pub main_opening: AtomicBool,     // 닫힌 메인 창을 다시 만드는 중 (reopen_main_window)
}

// 런처를 끄면 안 되는 때: 게임을 받거나 하는 중, 또는 모드·팩을 받는 중(인스턴스 잡기 locks는 Flags.busy에 안 들어간다), 서버 파일을 받는 중
fn app_busy(flags: &Flags) -> bool {
    // 런처가 꺼졌다 켜진 뒤 다시 찾은 게임은 세지 않는다 (런처와 떨어져 도는 게임이라 런처를 닫아도 된다). 준비·잠금 중에는 계속 막는다.
    flags.busy.load(Ordering::SeqCst) || game::blocks_quit() || game::server::run::installing_any()
}

// 받기·모드팩 설치 같은 작업 중이라 런처를 끌 수 없다는 안내 (트레이 종료·창 X 버튼이 같이 쓴다)
fn show_busy_notice(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    let text = if game::game_watched() {
        "게임이 켜져 있어서 런처를 끌 수 없어요.\n\n게임을 끈 뒤 다시 닫아 주세요."
    } else {
        "받거나 설치하는 중이라 런처를 끌 수 없어요.\n\n끝날 때까지 기다리거나, 위쪽 ↓ 버튼(서버 파일은 서버 화면의 [취소])에서 취소한 뒤 다시 닫아 주세요."
    };
    app.dialog().message(text).title("MyLauncher").kind(MessageDialogKind::Info).show(|_| {});
}

// 트레이 메뉴의 "런처 종료": 게임을 받거나 하는 중에는 런처만 끄면 곤란해서 막는다.
pub fn request_quit(app: &AppHandle) {
    let flags = app.state::<Flags>();
    if app_busy(&flags) {
        show_busy_notice(app);
        return;
    }
    if game::server::run::ask_close(app) {
        return; // 켜진 서버를 끄고 닫을지 묻는 중
    }
    flags.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
}

// 런처 창이 다른 주소로 넘어가지 못하게 한다. 런처 화면(개발 중에는 Vite 서버)만 허용한다.
fn is_app_url(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "http" | "https" => matches!(url.host_str(), Some("tauri.localhost")) || (cfg!(debug_assertions) && url.host_str() == Some("localhost") && url.port() == Some(1420)),
        _ => false,
    }
}

fn create_main_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    // 기본 창은 16:9(1280x720) 화면 영역 + 제목 줄. 최소 크기도 16:9. 시험용: --size=960x540
    let (w, h) =
        std::env::args().find_map(|a| a.strip_prefix("--size=").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))).unwrap_or((1280.0, 720.0));
    let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("MyLauncher")
        .inner_size(w.max(960.0), h.max(540.0) + TITLEBAR_HEIGHT)
        .min_inner_size(960.0, 540.0 + TITLEBAR_HEIGHT)
        .decorations(false) // 제목 줄은 화면(React)이 직접 그린다
        .center()
        .on_navigation(is_app_url)
        .build()?;
    app.state::<Flags>().main_opened.store(true, Ordering::SeqCst);

    let handle = app.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            let flags = handle.state::<Flags>();
            // 게임 폴더를 옮기는 중에 닫으려 하면 바로 닫지 않고 묻는다 (반쯤 복사된 파일이 남지 않게).
            if flags.library_moving.load(Ordering::SeqCst) {
                api.prevent_close();
                game::move_library::ask_close_while_moving(&handle);
                return;
            }
            // 받는 중·모드팩 설치 중에는 창을 닫아 런처가 꺼지게 두지 않는다 (트레이로 숨기는 설정이면 숨기기만 한다).
            if !flags.quitting.load(Ordering::SeqCst) && !flags.close_to_tray.load(Ordering::SeqCst) && app_busy(&flags) {
                api.prevent_close();
                show_busy_notice(&handle);
                return;
            }
            // 켜진 서버가 있으면 끄고 닫을지 묻는다 (트레이로 숨기는 설정이면 서버는 그대로 두고 숨기기만 한다).
            if !flags.quitting.load(Ordering::SeqCst) && !flags.close_to_tray.load(Ordering::SeqCst) && game::server::run::ask_close(&handle) {
                api.prevent_close();
                return;
            }
            // 창의 X 버튼: "창을 닫아도 트레이에서 계속 실행"이 켜져 있으면 끄지 않고 숨긴다.
            if flags.quitting.load(Ordering::SeqCst) || !flags.close_to_tray.load(Ordering::SeqCst) {
                return;
            }
            api.prevent_close();
            handle.state::<TrayHider>().hide_from_close(&handle);
        }
    });
    Ok(win)
}

// 켤 때 업데이트를 확인하는 동안 보이는 작은 시작 창 (스팀처럼). 메인 창이 뜨면 닫는다.
// 업데이트 설치 뒤 숨은 프로세스가 켠 런처는 윈도우가 앞으로 못 나오게 막는다.
// 잠깐 "항상 위"로 올렸다가 풀면 막힘 없이 맨 앞으로 온다.
fn bring_to_front(w: &tauri::WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.set_always_on_top(true);
    let _ = w.set_focus();
    let _ = w.set_always_on_top(false);
}

// 메인 창을 못 만들었을 때: 기록하고 이유를 알린 뒤 끈다 (창이 하나도 없으면 사용자가 할 수 있는 게 없다).
// 끄는 길은 평소와 같은 app.exit라 on_exit_requested(포트 닫기)도 그대로 지난다.
// 시작 창은 알림을 닫은 뒤에 닫는다 (창이 하나도 없어지면 알림이 보이기 전에 앱이 먼저 끝난다).
fn fail_startup(app: &AppHandle, splash: Option<tauri::WebviewWindow>, detail: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    crash_log::write(app, "main-window", detail);
    let h = app.clone();
    app.dialog().message("런처 창을 열지 못했어요.\n\n런처를 다시 켜 보고, 계속 안 되면 기록(로그)을 확인해 주세요.").title("MyLauncher").kind(MessageDialogKind::Error).show(move |_| {
        if let Some(s) = splash {
            let _ = s.close();
        }
        h.exit(1);
    });
}

// 런처가 켜져 있는데 또 켰을 때 (초대 링크를 누른 것 포함). 보통은 있는 창을 앞으로, 메인 창이 닫혀 없으면(card-duel 창만 남음) 새로 만든다.
fn on_second_start(app: &AppHandle) {
    let flags = app.state::<Flags>();
    let closing = flags.quitting.load(Ordering::SeqCst) || game::server::sleep::is_closing();
    match second_start::decide(app.get_webview_window("main").is_some(), flags.main_opened.load(Ordering::SeqCst), flags.main_opening.load(Ordering::SeqCst), closing) {
        SecondStart::ShowWindows => {
            let hider = app.state::<TrayHider>();
            if !hider.show(app) {
                hider.reveal(app);
            }
        }
        SecondStart::OpenMain => reopen_main_window(app),
        SecondStart::Wait => {}
    }
}

// 닫힌 메인 창을 다시 만든다. 이 콜백은 창을 다루는 스레드에서 불려서, 여기서 바로 만들면 윈도우에서 멈출 수 있다 → async에서 만든다.
// 켤 때 한 번 하는 일(설정 적용·업데이트 확인·계정 준비)은 런처가 계속 켜져 있었으니 다시 하지 않는다.
fn reopen_main_window(app: &AppHandle) {
    app.state::<Flags>().main_opening.store(true, Ordering::SeqCst);
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        match create_main_window(&h) {
            Ok(w) => bring_to_front(&w),
            Err(e) => {
                // card-duel 창은 그대로 둔다 (켤 때와 달리 런처를 끄지 않는다). 다시 켜면 또 해 본다
                use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                crash_log::write(&h, "main-window", &e.to_string());
                h.dialog().message("런처 창을 열지 못했어요.\n\n잠시 뒤 런처를 다시 켜 주세요.").title("MyLauncher").kind(MessageDialogKind::Error).show(|_| {});
            }
        }
        h.state::<Flags>().main_opening.store(false, Ordering::SeqCst); // 창 목록에 들어간 뒤에 푼다 (그 사이 또 켜도 하나만)
    });
}

fn open_splash(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    WebviewWindowBuilder::new(app, "splash", WebviewUrl::App("splash.html".into()))
        .title("MyLauncher")
        .inner_size(420.0, 240.0)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .center()
        .on_navigation(is_app_url)
        .build()
}

fn main() {
    // 다시 찾은 서버를 저장하고 끄는 숨은 도우미로 켜진 것이면, 런처를 켜지 않고 신호만 보내고 끝낸다 (런처 하나만 켜기 검사보다 먼저)
    if let Some(code) = game::server::ctrlc::helper_main(std::env::args()) {
        std::process::exit(code);
    }
    game::server::ctrlc::enable_ctrl_c();
    let app = tauri::Builder::default()
        // 런처는 하나만 켠다. 이미 켜져 있으면 새로 켠 쪽은 바로 끝나고, 먼저 켜진 런처의 창(숨겨 둔 창 포함)이 앞으로 나온다.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // 이미 켜져 있을 때 초대 링크(mylauncher://…)를 누르면 그 링크가 이쪽으로 넘어온다
            packs::invite::receive(Some(app), args);
            on_second_start(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(Flags::default())
        .manage(TrayHider::default())
        .manage(logbus::LogMemory::default())
        .manage(update::Updater::default())
        // 홈 배경 파일을 화면에 보여 주는 통로 (http://mlbg.localhost/…). backgrounds 폴더의 정해진 이름만 내보낸다
        .register_asynchronous_uri_scheme_protocol("mlbg", |_ctx, request, responder| {
            tauri::async_runtime::spawn_blocking(move || responder.respond(home::background::handle_request(request)));
        })
        .setup(|app| {
            let handle = app.handle().clone();
            mods::malware::set_app(handle.clone());
            // 초대 링크로 켜졌으면 기억해 둔다 (화면이 준비되면 invite_take로 가져간다)
            packs::invite::receive(None, std::env::args().skip(1));
            // 예상 못 한 오류(panic)는 기록만 하고 런처는 끄지 않는다: 모드나 게임 파일을 받는 도중에 꺼지면 더 곤란해서다.
            let h2 = handle.clone();
            let default_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                crash_log::write(&h2, "panic", &info.to_string());
                default_hook(info);
            }));
            // 업데이트 직후라면 "새 버전이 켜지다 실패한 횟수"를 가장 먼저 올려 둔다. 아래 준비 단계에서 꺼져도 실패로 세려고.
            // (화면이 뜨면 main-ready에서 지운다. 자동 업데이트 확인을 꺼 둔 사람도 되돌리기를 물을 수 있게 설정과 상관없이 한다)
            let mut just_updated = false; // 업데이트 설치 직후 다시 켜진 것이면 창을 맨 앞으로 가져온다
            let rollback = if cfg!(debug_assertions) {
                None
            } else {
                match update::pending::startup_check(core::paths::app_version()) {
                    update::pending::Startup::OfferRollback(p) => {
                        just_updated = true;
                        Some(p)
                    }
                    update::pending::Startup::Watching(_) => {
                        just_updated = true;
                        None
                    }
                    update::pending::Startup::InstallFailed(p) => {
                        crash_log::write(&handle, "update-install", &format!("{} 설치를 시작했지만 {}이 다시 켜졌어요.", p.to, p.from));
                        None
                    }
                    _ => None,
                }
            };
            // 처음 켤 때 설정 화면을 보일지 정한다. 게임 폴더·설정 파일이 생기기 전에 해야 처음 쓰는 사람을 알아본다.
            if let Some(e) = core::first_run::init() {
                crash_log::write(&handle, "first-run", &e);
            }
            // 게임 폴더 위치를 정한다. 옛 위치에 파일이 있으면 새 위치로 한 번 옮긴다.
            for note in game::library::init() {
                crash_log::write(&handle, "library-location", &note);
            }
            // 2.0 이전 런처(MyLauncher-Web 1.x)에서 업데이트했으면 옛 game 폴더를 새 모양(meta + 서버 인스턴스)으로 한 번 옮긴다.
            // 인스턴스를 준비하기 전에 해야 서버 인스턴스 폴더에 옛 월드·모드가 그대로 들어간다.
            for note in game::layout_upgrade::migrate(&game::library::root()) {
                crash_log::write(&handle, "layout-upgrade", &note);
            }
            // 인스턴스: 기본(서버) 인스턴스를 준비하고, 지난번에 고른 인스턴스를 읽는다.
            if let Err(e) = game::instance::init() {
                crash_log::write(&handle, "instance-init", &e);
            }
            // 런처가 꺼졌다 켜졌을 때 아직 켜져 있는 게임·서버를 다시 찾는다. 파일을 바꾸거나 런처를 끌 수 있는 일
            // (같은 파일 합치기 되돌리기·켤 때 업데이트·서버 켜기)보다 먼저 해서, 그 검사들이 이 게임·서버를 알게 한다.
            game::alive::restore(&handle);
            // 같은 파일 합치기를 하다 꺼졌으면 남은 파일을 되돌린다 (게임을 켜기 전에)
            game::dedup::recover_all();
            // 모드팩 설치·업데이트를 하다 꺼졌으면 뒤에서 되돌린다 (켤 때 업데이트가 런처를 다시 켜지 않게 그보다 먼저 시작한다)
            packs::unfinished::recover_at_startup(&handle);
            // 런처를 닫고 켠 게임이 튕겼을 수 있다: 최근 hs_err 파일 속 토큰을 뒤에서 가린다
            std::thread::spawn(game::jvmlog::sweep_recent);
            let settings = game::settings::load();
            game::server::sleep::start(handle.clone()); // 친구가 켤 수 있는 서버: 꺼져 있으면 포트를 지키고, 비면 10분 뒤 끈다 (Q)
                                                        // 켤 때 업데이트(스팀식): 설치된 앱이고 "런처를 켤 때 자동으로 확인"이 켜져 있을 때만. 시험용: --no-startup-update
            let startup_update = !cfg!(debug_assertions) && settings["autoCheckUpdate"] == true && !std::env::args().any(|a| a == "--no-startup-update");
            if startup_update {
                let splash = open_splash(&handle)?;
                if just_updated {
                    bring_to_front(&splash);
                }
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    // (예전에는 시작 창이 그려지길 0.4초 기다렸다. 확인은 인터넷을 기다리는 일이라 바로 시작해도 시작 창은 그대로 뜬다)
                    if update::run_startup_update(&h, &splash, rollback).await {
                        return; // 설치 프로그램이 런처를 끄고 설치한 뒤 다시 켠다
                    }
                    match create_main_window(&h) {
                        Ok(w) => {
                            if just_updated {
                                bring_to_front(&w);
                            }
                            // 메인 화면이 그려지면 시작 창을 닫는다 (늦어도 3초 뒤에는 닫는다)
                            let s = splash.clone();
                            h.once("main-ready", move |_| {
                                let _ = s.close();
                                update::pending::mark_screen_ready(); // 화면이 정상으로 떴다: 방금 업데이트는 성공
                            });
                            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                            let _ = splash.close();
                        }
                        Err(e) => {
                            // 시작 창만 남아 멈춘 듯 보이지 않게: 기록하고, 알리고, 시작 창을 닫고 끈다
                            fail_startup(&h, Some(splash), &e.to_string());
                            return;
                        }
                    }
                    game::settings_cmd::apply_live(&h, &game::settings::load());
                    update::start_background(h, true);
                    account::auth::start_warmup();
                });
            } else if let Some(p) = rollback {
                // 자동 업데이트 확인은 꺼져 있지만 새 버전이 연속으로 켜지지 않았다: 먼저 되돌릴지 묻고, 아니면 평소처럼 켠다.
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    if update::offer_rollback_at_startup(&h, p).await {
                        return; // 설치 프로그램이 런처를 끄고 이전 버전을 설치한 뒤 다시 켠다
                    }
                    match create_main_window(&h) {
                        Ok(w) => bring_to_front(&w),
                        Err(e) => {
                            fail_startup(&h, None, &e.to_string());
                            return;
                        }
                    }
                    h.once("main-ready", |_| update::pending::mark_screen_ready());
                    game::settings_cmd::apply_live(&h, &game::settings::load());
                    update::start_background(h, false);
                    account::auth::start_warmup();
                });
            } else {
                let w = create_main_window(&handle)?;
                if just_updated {
                    bring_to_front(&w);
                }
                handle.once("main-ready", |_| update::pending::mark_screen_ready());
                game::settings_cmd::apply_live(&handle, &settings); // 창닫기→트레이가 켜져 있으면 처음부터 트레이 아이콘을 둔다
                update::start_background(handle, false);
                account::auth::start_warmup();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // 1단계: 계정
            account::auth_status,
            account::auth_login,
            account::auth_skin,
            account::players_skin,
            account::auth_logout,
            // 2단계: 게임
            game::game_start,
            game::game_cancel,
            game::game_installed,
            game::game_open_folder,
            game::problem_open_crash,
            game::problem_copy_crash,
            game::problem_report,
            game::problem_show_report,
            game::clipboard_copy,
            game::clipboard_copy_log,
            game::game_runs,
            game::game_check_second,
            game::settings_cmd::settings_get,
            game::settings_cmd::settings_set,
            game::settings_cmd::settings_memory_advice,
            game::settings_cmd::settings_first_ram,
            game::settings_cmd::instance_ram_answer,
            game::settings_cmd::settings_ram_for_mods,
            game::settings_cmd::settings_pick_java,
            game::settings_cmd::settings_reset_java,
            game::settings_cmd::settings_java_info,
            game::settings_cmd::settings_open_data_folder,
            game::settings_cmd::theme_set,
            game::settings_cmd::zoom_set,
            // 인스턴스·버전 목록
            game::instance::instances_list,
            game::instance::instance_set_look,
            game::instance::instance_set_icon,
            game::instance::instance_create,
            game::instance::instance_add_server,
            game::instance::instance_select,
            game::instance::instance_rename,
            game::instance::instance_delete,
            game::instance::instance_open_folder,
            game::gpu::gpu_info,
            game::dedup::dedup_scan,
            game::dedup::dedup_run,
            game::timemachine::tm_list,
            game::timemachine::tm_snapshot,
            game::timemachine::tm_preview,
            game::timemachine::tm_restore,
            game::timemachine::tm_usage,
            game::timemachine::tm_clear_all,
            game::timemachine::tm_notes,
            game::crash_groups::crash_groups_list,
            game::startup_time::inst_startup_time,
            game::wake::wake_set,
            game::wake::wake_info,
            game::wake::wake_request,
            game::server::server_wake_link,
            game::server::server_remote_new_key,
            game::crash_groups::crash_groups_clear,
            game::crash_groups::crash_disable_mod,
            mods::bisect::bisect_start,
            mods::bisect::bisect_list,
            mods::bisect::bisect_answer,
            mods::bisect::bisect_retry,
            mods::bisect::bisect_stop,
            mods::malware::malware_scan,
            mods::pins::inst_mod_pin,
            mods::merge::inst_merge_preview,
            mods::merge::inst_merge_create,
            mods::github_mods::gh_releases,
            mods::github_mods::gh_install,
            mods::github_mods::gh_check,
            mods::patchnotes::inst_export_notes,
            packs::packs_update_preview,
            game::metrics::game_memory,
            game::loadtime::inst_load_times,
            mods::spark::inst_spark_summary,
            mods::upgrade::inst_upgrade_check,
            mods::upgrade::inst_upgrade_run,
            game::search::search_index,
            mods::e4mc::inst_e4mc_status,
            mods::e4mc::inst_e4mc_enable,
            mods::e4mc::inst_e4mc_disable,
            mods::conflicts::mods_check_conflicts,
            mods::conflicts::mods_fix_conflict,
            account::auth_list,
            account::auth_switch,
            account::skin_pick,
            account::skin_apply,
            account::skin_reset,
            account::skin_recent,
            account::skin_defaults,
            game::world_check::world_check,
            game::world_check::inst_world_copy,
            game::instance::instance_settings_get,
            game::instance::instance_settings_set,
            game::instance::instance_change_version,
            game::instance_files::inst_shots_list,
            game::instance_files::inst_photo,
            game::instance_files::inst_shots_thumb,
            game::instance_files::inst_shots_open,
            game::instance_files::inst_shots_delete,
            game::instance_files::inst_shots_open_folder,
            game::instance_export::inst_export,
            game::instance_export::inst_export_tree,
            game::instance_export::inst_export_sides,
            game::instance_export::inst_export_pick,
            game::instance_export::inst_export_show,
            game::instance_logs::inst_logs_list,
            game::instance_logs::inst_logs_read,
            game::instance_logs::inst_logs_open_folder,
            game::instance_files::inst_worlds_list,
            game::instance_files::inst_world_delete,
            game::instance_files::inst_world_backup,
            game::instance_files::inst_worlds_open_folder,
            game::instance_files::inst_backups_open_folder,
            game::instance::instance_pick_java,
            game::instance::instance_set_max_ram,
            game::versions::versions_minecraft,
            game::versions::versions_loader,
            // 내 서버 열기 (game/server)
            game::server::server_list,
            game::server::server_get,
            game::server::server_create,
            game::server::server_suggest_port,
            game::server::server_install,
            game::server::server_install_cancel,
            game::server::server_reinstall,
            game::server::server_accept_eula,
            game::server::server_running_summary,
            game::server::server_start,
            game::server::server_stop,
            game::server::server_kill,
            game::server::server_command,
            game::server::server_log,
            game::server::server_update,
            game::server::server_rename,
            game::server::server_delete,
            game::server::server_open_folder,
            game::server::server_local_ip,
            game::server::server_playit_info,
            game::server::server_playit_link,
            game::server::server_playit_link_cancel,
            game::server::server_playit_unlink,
            game::server::props::server_props_get,
            game::server::props::server_props_set,
            game::server::players::server_players_get,
            game::server::players::server_player_action,
            game::server::metrics::server_metrics,
            game::server::server_join_arm,
            game::server::server_join_disarm,
            game::server::worlds::server_worlds_list,
            game::server::worlds::server_world_delete,
            game::server::worlds::server_world_backup,
            game::server::worlds::server_world_activate,
            game::server::worlds::server_backups_open_folder,
            game::server::from_instance::server_from_instance_plan,
            game::server::from_instance::server_from_instance,
            game::server::from_pack::server_from_pack,
            game::server::server_open_eula,
            // 모드팩
            packs::packs_providers,
            packs::packs_search,
            packs::packs_categories,
            packs::packs_by_author,
            packs::detail::packs_detail,
            packs::detail::packs_changelog,
            core::translate::translate_texts,
            core::translate::translate_key_status,
            core::translate::translate_key_set,
            packs::detail::packs_contents,
            packs::packs_versions,
            packs::packs_install,
            packs::packs_import_file,
            packs::packs_import_path,
            packs::packs_check_update,
            packs::packs_update,
            packs::packs_retry,
            packs::packs_open_link,
            packs::packs_open_web_link,
            packs::share::packs_share_code,
            packs::invite::invite_take,
            packs::invite::packs_invite_link,
            packs::share::packs_decode_share,
            packs::import_local::import_scan,
            packs::import_local::import_pick_folder,
            packs::import_local::import_run,
            packs::import_local::import_fix_icons,
            packs::manual::packs_manual_list,
            packs::manual::packs_manual_import,
            packs::manual::packs_manual_accept,
            packs::checker::packs_checker_fetch,
            packs::checker::packs_checker_count,
            packs::manual::packs_manual_open_all,
            // 3단계: 모드
            mods::list::mods_list,
            mods::instance_mods::inst_mods_list,
            mods::online::inst_mods_online,
            mods::online::open_mod_link,
            mods::online::inst_packs_online,
            mods::modrinth_find::inst_find_categories,
            mods::modrinth_find::inst_find_search,
            mods::modrinth_find::inst_find_versions,
            mods::modrinth_find::find_search,
            mods::modrinth_find::find_versions,
            mods::modrinth_find::inst_find_install,
            mods::modrinth_find::inst_mods_check_updates,
            mods::modrinth_find::inst_mod_update,
            mods::instance_mods::inst_mod_set_enabled,
            mods::instance_mods::inst_mod_delete,
            mods::instance_mods::inst_mods_set_enabled_many,
            mods::instance_mods::inst_mods_delete_many,
            mods::instance_mods::inst_mods_add_paths,
            mods::instance_mods::inst_mods_open_folder,
            mods::restore::mods_restore_server,
            mods::instance_mods::inst_mods_check,
            mods::instance_mods::inst_mods_copy_from,
            mods::compare::inst_compare,
            mods::instance_mods::inst_mods_pick,
            mods::instance_packs::inst_packs_list,
            mods::instance_packs::inst_pack_delete,
            mods::instance_packs::inst_packs_add,
            mods::instance_packs::inst_packs_add_paths,
            mods::instance_packs::inst_packs_open_folder,
            mods::list::server_update_check,
            mods::list::mods_open_folder,
            mods::list::mods_set_optional,
            mods::list::mods_set_optional_pack,
            mods::list::mods_set_protected_config,
            mods::list::mods_move_duplicate,
            mods::list::mods_set_enabled,
            mods::list::mods_delete,
            mods::list::mods_open_link,
            mods::meta::mods_meta,
            mods::shaders::shaders_list,
            mods::shaders::shaders_select,
            mods::shaders::shaders_add,
            mods::shaders::shaders_set_engine,
            mods::shaders::shaders_trash,
            mods::shaders::shaders_open_folder,
            // 4단계: 홈
            home::server_status,
            home::net_check,
            home::notices_list,
            home::notices_open_link,
            home::patchnotes_get,
            home::minecraft::mc_news,
            home::minecraft::mc_patch_body,
            home::minecraft::mc_open_link,
            // 홈 배경
            home::card_duel::card_duel_open,
            home::background::bg_list,
            home::background::bg_add_pick,
            home::background::bg_add_paths,
            home::background::bg_set_poster,
            home::background::bg_rename,
            home::background::bg_remove,
            home::background::instance_set_background,
            home::wallpaper_engine::bg_we_scan,
            home::wallpaper_engine::bg_we_pick_folder,
            home::wallpaper_engine::bg_we_preview,
            home::wallpaper_engine::bg_we_import,
            // 5단계: 관리
            game::screenshots::screenshots_list,
            game::screenshots::screenshots_thumb,
            game::screenshots::screenshots_open,
            game::screenshots::screenshots_open_folder,
            game::backups_open_folder,
            game::backups_list,
            game::backups_restore,
            game::move_library::library_info,
            game::move_library::library_pick,
            game::move_library::library_pick_default,
            core::first_run::setup_status,
            core::first_run::setup_finish,
            core::first_run::import_ask_status,
            core::first_run::import_mark_asked,
            game::move_library::library_move,
            game::move_library::library_cancel,
            game::usage::library_usage,
            game::usage::library_clean_logs,
            game::usage::cache_info,
            game::usage::cache_clear_all,
            // 6단계: 업데이트
            update::updater_get,
            update::updater_check,
            update::updater_install,
            update::updater_list_versions,
            update::updater_install_version,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri app");
    // 어떤 길로 끝나든(트레이 종료·창 닫기·업데이트 설치 …) 열어 둔 포트를 닫고 끝낸다
    app.run(|app, event| {
        if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
            game::server::shutdown::on_exit_requested(app, code, &api);
        }
    });
}
