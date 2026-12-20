// MyLauncher 설치 프로그램 (MyLauncher-Setup.exe).
// 처음 설치하는 사람이 받는 작은 프로그램이다. 런처를 안에 넣지 않고, 설치할 때 최신 정식 설치 파일
// (MyLauncher-Web-Tauri-Setup.exe, 업데이트에도 쓰는 그 파일)을 받아 지문·서명을 확인한 뒤 조용히(/S) 실행한다.
// 업데이트용 설치 파일·이름·서명·제거 프로그램은 그대로라서, 이 프로그램이 없어도 런처 업데이트는 똑같이 동작한다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod lock;
mod net;
mod win;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

/// 설치 파일 실행을 기다리는 최대 시간
const INSTALL_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct Busy {
    cancel: AtomicBool,
    running: AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Detected {
    installed_version: Option<String>,
    install_dir: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallOptions {
    install_dir: String,
    desktop_shortcut: bool,
}

/// 화면에 보내는 진행 상황. 모양은 installer/src/api.ts의 Progress와 같다.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    phase: &'static str, // "download" | "verify" | "install"
    #[serde(skip_serializing_if = "Option::is_none")]
    received: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u64>,
}

impl Progress {
    fn phase(phase: &'static str) -> Self {
        Self { phase, received: None, total: None }
    }
}

#[tauri::command]
fn detect() -> Detected {
    match win::installed() {
        Some(i) => Detected { installed_version: Some(i.version), install_dir: i.dir.to_string_lossy().into() },
        None => Detected { installed_version: None, install_dir: win::default_dir().to_string_lossy().into() },
    }
}

/// 폴더 고르기 창. 고른 폴더 안에 MyLauncher-Web 폴더를 붙여 돌려준다.
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle, current: String) -> Option<String> {
    let start = PathBuf::from(&current);
    let start = start.parent().filter(|p| p.is_dir()).map(PathBuf::from);
    let mut dialog = app.dialog().file().set_title("설치할 폴더 고르기");
    if let Some(s) = start {
        dialog = dialog.set_directory(s);
    }
    let picked = dialog.blocking_pick_folder()?.into_path().ok()?;
    Some(win::with_app_folder(picked).to_string_lossy().into())
}

#[tauri::command]
fn cancel(busy: State<'_, Busy>) {
    busy.cancel.store(true, Ordering::SeqCst);
}

/// 받기 → 지문·서명 확인 → 설치. 돌려주는 값: "done" | "cancelled"
#[tauri::command]
async fn install(busy: State<'_, Busy>, opts: InstallOptions, on_progress: Channel<Progress>) -> Result<&'static str, String> {
    if busy.running.swap(true, Ordering::SeqCst) {
        return Err("이미 설치하고 있어요.".into());
    }
    busy.cancel.store(false, Ordering::SeqCst);
    // 처음 보는 새 폴더(이름에 난수, 이미 있으면 실패)에만 받는다: 미리 만들어 둔 폴더를 쓰지 않는다
    let result = match lock::fresh_dir(&std::env::temp_dir(), "MyLauncher-Setup") {
        Ok(temp) => {
            let r = run_install(&busy.cancel, &opts, &on_progress, &temp).await;
            // run_install이 끝나면 잡아 둔 파일 손잡이도 이미 놓였다
            let _ = tokio::fs::remove_dir_all(&temp).await;
            r
        }
        Err(e) => Err(e),
    };
    busy.running.store(false, Ordering::SeqCst);
    result
}

async fn run_install(cancel: &AtomicBool, opts: &InstallOptions, progress: &Channel<Progress>, temp: &std::path::Path) -> Result<&'static str, String> {
    // 이미 설치돼 있으면 그 폴더에 다시 설치한다 (화면에서도 바꿀 수 없게 막지만 한 번 더)
    let dir = match win::installed() {
        Some(i) => i.dir,
        None => PathBuf::from(opts.install_dir.trim()),
    };
    win::check_install_dir(&dir)?;

    let _ = progress.send(Progress::phase("download"));
    let entry = net::latest().await?;
    if cancel.load(Ordering::SeqCst) {
        return Ok("cancelled");
    }
    let setup = temp.join("MyLauncher-Web-Tauri-Setup.exe");
    let last_sent = std::sync::atomic::AtomicU64::new(0);
    let fetched = net::download(&entry, &setup, cancel, |received, total| {
        // 너무 자주 보내지 않게 256KB마다 (처음·마지막은 항상)
        if received == 0 || received == total || received.saturating_sub(last_sent.load(Ordering::Relaxed)) >= 256 * 1024 {
            last_sent.store(received, Ordering::Relaxed);
            let _ = progress.send(Progress { phase: "download", received: Some(received), total: Some(total) });
        }
    })
    .await?;
    if matches!(fetched, net::Fetched::Cancelled) {
        return Ok("cancelled");
    }

    // 받기 안에서도 확인했지만, 실행하기 전에 한 번 더 한다. 먼저 파일을 "읽기만 허용"으로 잡아 다른 프로그램이
    // 바꾸지 못하게 한 다음, 그 손잡이로 크기·지문·서명을 다시 확인한다 (이름으로 다시 열지 않음).
    // 이 손잡이는 설치 프로그램이 끝날 때까지 쥐고 있는다(`held`). 여기부터는 취소할 수 없다.
    let _ = progress.send(Progress::phase("verify"));
    let held = {
        let (setup, entry) = (setup.clone(), entry.clone());
        tokio::task::spawn_blocking(move || -> Result<std::fs::File, String> {
            let mut f = lock::open_locked(&setup)?;
            net::verify_file(&mut f, &entry)?;
            Ok(f)
        })
        .await
        .map_err(|_| "설치 파일을 확인하지 못했어요.".to_string())??
    };
    tokio::time::sleep(Duration::from_millis(400)).await; // 확인 단계가 화면에 보이도록

    let _ = progress.send(Progress::phase("install"));
    let shortcut = win::desktop_dir().map(|d| d.join(win::SHORTCUT_NAME));
    let shortcut_existed = shortcut.as_ref().is_some_and(|s| s.exists());

    // NSIS의 /D= 는 맨 끝에, 따옴표 없이 써야 한다 (빈칸이 있어도). 그래서 raw_arg로 넘긴다.
    let mut cmd = tokio::process::Command::new(&setup);
    cmd.raw_arg("/S").raw_arg(format!("/D={}", dir.display()));
    let mut child = cmd.spawn().map_err(|e| format!("설치 파일을 실행하지 못했어요. ({e})"))?;
    let status = match tokio::time::timeout(INSTALL_TIMEOUT, child.wait()).await {
        Ok(s) => s.map_err(|e| e.to_string())?,
        Err(_) => {
            let _ = child.kill().await;
            return Err("설치가 너무 오래 걸려서 멈췄어요. 다시 시도해 주세요.".into());
        }
    };
    drop(held); // 설치 프로그램이 끝난 뒤에야 놓는다
    if !status.success() {
        return Err(match status.code() {
            Some(2) => "설치를 마치지 못했어요. 런처가 켜져 있으면 닫고 다시 시도해 주세요.".into(),
            c => format!("설치를 마치지 못했어요. (코드 {})", c.unwrap_or(-1)),
        });
    }
    if !dir.join(win::MAIN_BINARY).is_file() {
        return Err("설치는 끝났는데 런처 파일이 보이지 않아요. 다시 시도해 주세요.".into());
    }

    // 바탕화면 바로가기를 원하지 않았으면, 이번 설치가 새로 만든 바로가기만 지운다 (원래 있던 것은 그대로)
    if !opts.desktop_shortcut && !shortcut_existed {
        if let Some(s) = shortcut {
            let _ = std::fs::remove_file(s);
        }
    }
    Ok("done")
}

/// 설치된 런처를 켠다
#[tauri::command]
fn launch() -> Result<(), String> {
    let i = win::installed().ok_or("설치된 런처를 찾지 못했어요.")?;
    std::process::Command::new(&i.exe).current_dir(&i.dir).spawn().map(|_| ()).map_err(|e| format!("런처를 켜지 못했어요. ({e})"))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Busy::default())
        .invoke_handler(tauri::generate_handler![detect, pick_folder, cancel, install, launch])
        .run(tauri::generate_context!())
        .expect("설치 프로그램을 시작하지 못했어요");
}
