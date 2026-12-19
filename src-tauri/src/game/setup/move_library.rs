// 게임 폴더(game·runtime)를 다른 위치로 옮기기 (기존 game/move-library.js + ipc/library.js).
// 원칙: 새 위치에서 확인이 끝나기 전에는 원본을 건드리지 않는다. 실패하거나 취소하면 원본은 그대로다.
use crate::game::library;
use crate::core::{crash_log, paths, system};
use crate::Flags;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

const FOLDERS: [&str; 6] = ["runtime", "meta", "instances", crate::game::server::model::FOLDER, crate::home::background::FOLDER, crate::game::dedup::STORE_PARENT];
const SPACE_MARGIN: u64 = system::GB / 2;

fn drive_of(p: &Path) -> String {
    p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).unwrap_or_default()
}
fn same_drive(a: &Path, b: &Path) -> bool {
    drive_of(a) == drive_of(b)
}
fn norm(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase().replace('/', "\\")
}
fn is_inside(child: &Path, parent: &Path) -> bool {
    let (c, p) = (norm(child), norm(parent));
    c == p || c.starts_with(&format!("{p}\\"))
}

// 폴더 안의 모든 파일을 (상대 경로, 크기)로 센다. 파일·폴더가 아닌 것(바로가기 등)이 있으면 멈춘다.
pub fn scan_tree(dir: &Path) -> Result<(Vec<(PathBuf, u64)>, u64), String> {
    let mut out = vec![];
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let ft = e.file_type().map_err(|e| e.to_string())?;
            if ft.is_symlink() {
                return Err(format!("옮길 수 없는 파일이 있어요 (바로가기 등): {}", e.path().display()));
            } else if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                let s = e.metadata().map_err(|e| e.to_string())?.len();
                out.push((e.path().strip_prefix(dir).unwrap().to_path_buf(), s));
                total += s;
            } else {
                return Err(format!("옮길 수 없는 파일이 있어요 (바로가기 등): {}", e.path().display()));
            }
        }
    }
    Ok((out, total))
}

pub fn library_bytes(root: &Path) -> Result<u64, String> {
    let mut t = 0;
    for n in FOLDERS {
        let d = root.join(n);
        if d.exists() {
            t += scan_tree(&d)?.1;
        }
    }
    Ok(t)
}

// 고른 폴더를 쓸 수 있는지 검사한다. 쓸 수 있으면 실제로 쓸 폴더(드라이브 맨 위면 그 안의 MyLauncher-Web).
pub fn validate_target(target: &str, current: &Path, blocked: &[PathBuf], bytes_needed: u64) -> Result<PathBuf, String> {
    if target.trim().is_empty() {
        return Err("폴더를 고르지 않았어요.".into());
    }
    if target.starts_with("\\\\") {
        return Err("네트워크 폴더는 쓸 수 없어요. 이 PC의 폴더를 골라 주세요.".into());
    }
    let b = target.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !(b[2] == b'\\' || b[2] == b'/') {
        return Err("드라이브 글자로 시작하는 전체 경로만 쓸 수 있어요.".into());
    }
    let mut root = PathBuf::from(target.trim_end_matches(['\\', '/']));
    if root.as_os_str().len() <= 2 {
        root = PathBuf::from(format!("{}\\", &target[..2])).join(paths::APP_NAME);
    }
    for d in blocked {
        if is_inside(&root, d) {
            return Err(format!("이 폴더는 쓸 수 없어요 ({} 안). 다른 폴더를 골라 주세요.", d.display()));
        }
    }
    if norm(current) == norm(&root) {
        return Err("지금 쓰는 폴더와 같아요.".into());
    }
    for n in FOLDERS {
        if is_inside(&root, &current.join(n)) {
            return Err("지금 게임 폴더 안으로는 옮길 수 없어요.".into());
        }
    }
    if root.exists() {
        if !root.is_dir() {
            return Err("폴더가 아닌 파일이에요.".into());
        }
        if std::fs::read_dir(&root).map(|mut d| d.next().is_some()).unwrap_or(false) {
            return Err("비어 있는 폴더만 쓸 수 있어요. 새 폴더를 만들어서 골라 주세요.".into());
        }
    }
    if !same_drive(current, &root) {
        if let Some(free) = system::free_bytes(&root) {
            if free < bytes_needed + SPACE_MARGIN {
                return Err(format!(
                    "디스크 공간이 부족해요: {}\\ 남은 공간 {:.1}GB, 필요 약 {:.1}GB.",
                    drive_of(&root).to_uppercase(),
                    free as f64 / system::GB as f64,
                    (bytes_needed + SPACE_MARGIN) as f64 / system::GB as f64
                ));
            }
        }
    }
    Ok(root)
}

// from의 game·runtime을 to로 옮긴다. commit은 새 위치에서 확인이 끝난 뒤, 원본을 지우기 전에 부른다.
// 결과: 지우지 못한 옛 폴더들
pub fn move_library(from: &Path, to: &Path, commit: &dyn Fn(&Path) -> Result<(), String>, on_progress: &dyn Fn(u64, u64), cancel: &CancellationToken, copy_only: bool) -> Result<Vec<String>, String> {
    let present: Vec<&str> = FOLDERS.iter().copied().filter(|n| from.join(n).exists()).collect();
    let top_existed = to.exists();
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    if present.is_empty() {
        commit(to)?;
        return Ok(vec![]);
    }
    if !copy_only && same_drive(from, to) {
        let mut done = vec![];
        let r = (|| -> Result<(), String> {
            for n in &present {
                std::fs::rename(from.join(n), to.join(n)).map_err(|e| e.to_string())?;
                done.push(*n);
            }
            commit(to)
        })();
        if let Err(e) = r {
            for n in done.iter().rev() {
                let _ = std::fs::rename(to.join(n), from.join(n));
            }
            if !top_existed {
                let _ = std::fs::remove_dir(to);
            }
            return Err(e);
        }
        return Ok(vec![]);
    }
    // 다른 드라이브: 복사 → 확인 → 위치 기록 → 원본 삭제
    let cleanup = || {
        for n in &present {
            let _ = std::fs::remove_dir_all(to.join(n));
        }
        if !top_existed {
            let _ = std::fs::remove_dir_all(to);
        }
    };
    let r = (|| -> Result<(), String> {
        let mut plans = vec![];
        let mut total = 0;
        for n in &present {
            let s = scan_tree(&from.join(n))?;
            total += s.1;
            plans.push((*n, s));
        }
        let mut copied = 0;
        for (n, (files, _)) in &plans {
            for (rel, size) in files {
                if cancel.is_cancelled() {
                    return Err("옮기기를 취소했어요.".into());
                }
                let dest = to.join(n).join(rel);
                std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::copy(from.join(n).join(rel), &dest).map_err(|e| e.to_string())?;
                copied += size;
                on_progress(copied, total);
            }
        }
        for (n, (files, _)) in &plans {
            let (copy, _) = scan_tree(&to.join(n))?;
            let want: std::collections::HashMap<&PathBuf, &u64> = files.iter().map(|(r, s)| (r, s)).collect();
            if copy.len() != want.len() || copy.iter().any(|(r, s)| want.get(r) != Some(&s)) {
                return Err("복사한 파일이 원본과 달라서 옮기지 않았어요. 원본은 그대로예요.".into());
            }
        }
        commit(to)
    })();
    if let Err(e) = r {
        cleanup();
        return Err(e);
    }
    let mut leftover = vec![];
    for n in &present {
        if std::fs::remove_dir_all(from.join(n)).is_err() {
            leftover.push(from.join(n).to_string_lossy().to_string());
        }
    }
    Ok(leftover)
}

// ---- 창구 ----
static PENDING: Mutex<Option<(PathBuf, u64)>> = Mutex::new(None);
static CANCEL: Mutex<Option<CancellationToken>> = Mutex::new(None);

fn temp_dirs() -> Vec<PathBuf> {
    let mut v = vec![std::env::temp_dir()];
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Temp"));
    }
    if let Some(w) = std::env::var_os("SystemRoot") {
        v.push(PathBuf::from(w).join("Temp"));
    }
    v
}

// 게임 폴더가 임시 폴더 안에 있는지 (있으면 켤 때 옮길지 묻는다). 시험: 개발용 빌드에서 MYLAUNCHER_TEST_TEMP=1
fn in_temp(root: &Path) -> bool {
    if paths::is_custom_user_data() {
        return cfg!(debug_assertions) && std::env::var_os("MYLAUNCHER_TEST_TEMP").is_some();
    }
    temp_dirs().iter().any(|t| is_inside(root, t))
}

fn blocked_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            v.push(p.to_path_buf());
        }
    }
    for k in ["ProgramFiles", "ProgramFiles(x86)", "SystemRoot"] {
        if let Some(p) = std::env::var_os(k) {
            v.push(PathBuf::from(p));
        }
    }
    v.push(paths::user_data());
    // 임시 폴더: 윈도우가 정리하면서 월드까지 지울 수 있다 (시험용 데이터 폴더를 쓰는 동안은 시험 폴더가 그 안이라 막지 않는다)
    if !paths::is_custom_user_data() {
        v.extend(temp_dirs());
    }
    v
}

fn busy_error(app: &AppHandle) -> Option<&'static str> {
    if crate::game::is_running() {
        Some("게임이 켜져 있거나 받는 중이라 옮길 수 없어요. 끝난 뒤 다시 해 주세요.")
    } else if app.state::<Flags>().restoring.load(Ordering::SeqCst) {
        Some("월드를 복원하는 중이라 옮길 수 없어요. 끝난 뒤 다시 해 주세요.")
    } else if app.state::<Flags>().library_moving.load(Ordering::SeqCst) {
        Some("이미 옮기는 중이에요.")
    } else if crate::game::server::run::any_active() {
        Some("내 서버가 켜져 있거나 서버 파일을 받는 중이라 옮길 수 없어요. 서버를 끈 뒤 다시 해 주세요.")
    } else if crate::home::background::copying() {
        Some("홈 배경을 가져오는 중이라 옮길 수 없어요. 끝난 뒤 다시 해 주세요.")
    } else {
        None
    }
}

#[tauri::command]
pub fn library_info(app: AppHandle) -> Value {
    let root = library::root();
    let default = library::default_new_root();
    // 처음 켤 때 설정 화면의 용량 막대·"기본 위치로" 버튼에 쓴다
    let (free, total) = system::disk_space(&root).unwrap_or((0, 0));
    json!({
        "root": root.to_string_lossy(),
        "missing": !root.exists(),
        "moving": app.state::<Flags>().library_moving.load(Ordering::SeqCst),
        "defaultRoot": default.to_string_lossy(),
        "isDefault": norm(&root) == norm(&default),
        "inTemp": in_temp(&root),
        "freeBytes": free,
        "totalBytes": total,
    })
}

#[tauri::command]
pub async fn library_pick(app: AppHandle) -> Value {
    if let Some(e) = busy_error(&app) {
        return json!({ "ok": false, "error": e });
    }
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("게임 파일을 둘 빈 폴더 선택");
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_folder(move |f| {
        let _ = tx.send(f);
    });
    let Some(picked) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
    prepare(picked).await
}

// 처음 켤 때 설정 화면의 "기본 위치로": 기본 게임 폴더를 고른 것처럼 검사하고 기억한다 (옮기기는 library_move).
#[tauri::command]
pub async fn library_pick_default(app: AppHandle) -> Value {
    if let Some(e) = busy_error(&app) {
        return json!({ "ok": false, "error": e });
    }
    prepare(library::default_new_root()).await
}

// 고른 폴더를 검사하고, 통과하면 "옮기기"에서 쓰도록 기억한다.
async fn prepare(picked: PathBuf) -> Value {
    let current = library::root();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let bytes = library_bytes(&current)?;
        let root = validate_target(&picked.to_string_lossy(), &current, &blocked_dirs(), bytes)?;
        Ok::<_, String>((root, bytes))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok((root, bytes)) => {
            *PENDING.lock().unwrap() = Some((root.clone(), bytes));
            json!({ "ok": true, "root": root.to_string_lossy(), "bytes": bytes })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[tauri::command]
pub async fn library_move(app: AppHandle) -> Value {
    if let Some(e) = busy_error(&app) {
        return json!({ "ok": false, "error": e });
    }
    let Some((target, bytes)) = PENDING.lock().unwrap().take() else { return json!({ "ok": false, "error": "옮길 폴더를 먼저 골라 주세요." }) };
    let current = library::root();
    let root = match validate_target(&target.to_string_lossy(), &current, &blocked_dirs(), bytes) {
        Ok(r) => r,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let flags = app.state::<Flags>();
    flags.library_moving.store(true, Ordering::SeqCst);
    crate::game::set_library_moving(true);
    // 표시를 세우는 사이에 켜진 서버·시작한 받기가 있으면 물러난다 (표시를 세운 뒤로는 새로 시작하지 못한다)
    if crate::game::is_running() || crate::game::server::run::any_active() {
        flags.library_moving.store(false, Ordering::SeqCst);
        crate::game::set_library_moving(false);
        return json!({ "ok": false, "error": "방금 게임·서버·받기가 시작돼서 옮기지 않았어요. 끝난 뒤 다시 해 주세요." });
    }
    let token = CancellationToken::new();
    *CANCEL.lock().unwrap() = Some(token.clone());
    let a = app.clone();
    let root2 = root.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let last = Mutex::new(Instant::now());
        move_library(
            &current,
            &root2,
            &|r| library::set_root(r),
            &|done, total| {
                let mut l = last.lock().unwrap();
                if l.elapsed().as_millis() < 200 && done < total {
                    return;
                }
                *l = Instant::now();
                let _ = a.emit("library:progress", json!({ "done": done, "total": total }));
            },
            &token,
            std::env::var_os("MYLAUNCHER_TEST_COPY_MOVE").is_some(),
        )
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    flags.library_moving.store(false, Ordering::SeqCst);
    crate::game::set_library_moving(false);
    *CANCEL.lock().unwrap() = None;
    let close_after = flags.close_after_move.swap(false, Ordering::SeqCst);
    let out = match r {
        Ok(leftover) => {
            if !leftover.is_empty() {
                crash_log::write(&app, "library-move", &format!("옛 폴더를 지우지 못했어요: {}", leftover.join(", ")));
            }
            json!({ "ok": true, "root": root.to_string_lossy(), "leftover": leftover.len() })
        }
        Err(e) => {
            crash_log::write(&app, "library-move", &e);
            json!({ "ok": false, "error": e })
        }
    };
    if close_after {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.close();
        }
    }
    out
}

#[tauri::command]
pub fn library_cancel() -> bool {
    match CANCEL.lock().unwrap().as_ref() {
        Some(t) => {
            t.cancel();
            true
        }
        None => false,
    }
}

// 옮기는 중에 창을 닫으려 하면 묻는다. "취소하고 닫기"를 고르면 옮기기를 취소하고, 정리가 끝난 뒤 창을 닫는다.
pub fn ask_close_while_moving(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let flags = app.state::<Flags>();
    if flags.close_after_move.load(Ordering::SeqCst) || flags.asking_close.swap(true, Ordering::SeqCst) {
        return;
    }
    let a = app.clone();
    app.dialog()
        .message("게임 폴더를 옮기는 중이에요.\n\n지금 닫으면 옮기기를 취소하고, 복사하던 파일을 지운 뒤 닫아요. 원래 폴더는 그대로예요.")
        .title("MyLauncher")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("계속 옮기기".into(), "취소하고 닫기".into()))
        .show(move |keep| {
            let flags = a.state::<Flags>();
            flags.asking_close.store(false, Ordering::SeqCst);
            if !keep && flags.library_moving.load(Ordering::SeqCst) {
                flags.close_after_move.store(true, Ordering::SeqCst);
                library_cancel();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backgrounds_move_with_the_library() {
        let d = std::env::temp_dir().join(format!("mlw-move-bg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (from, to) = (d.join("from"), d.join("to"));
        std::fs::create_dir_all(from.join("backgrounds")).unwrap();
        std::fs::write(from.join("backgrounds").join("bg-a.mp4"), b"x").unwrap();
        assert_eq!(library_bytes(&from).unwrap(), 1);
        move_library(&from, &to, &|_| Ok(()), &|_, _| {}, &CancellationToken::new(), true).unwrap();
        assert!(to.join("backgrounds").join("bg-a.mp4").is_file() && !from.join("backgrounds").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 내 서버(servers)도 같이 옮겨야 목록에서 사라지지 않는다 (같은 드라이브·다른 드라이브 둘 다)
    #[test]
    fn servers_move_with_the_library() {
        for copy_only in [false, true] {
            let d = tmp(&format!("servers-{copy_only}"));
            let (from, to) = (d.join("from"), d.join("to"));
            let world = from.join("servers").join("my").join("world");
            std::fs::create_dir_all(&world).unwrap();
            std::fs::write(world.join("level.dat"), b"abc").unwrap();
            assert_eq!(library_bytes(&from).unwrap(), 3);
            move_library(&from, &to, &|_| Ok(()), &|_, _| {}, &CancellationToken::new(), copy_only).unwrap();
            assert!(to.join("servers").join("my").join("world").join("level.dat").is_file() && !from.join("servers").exists());
            let _ = std::fs::remove_dir_all(d);
        }
    }

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-mv-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn validates_targets() {
        let d = tmp("val");
        let cur = d.join("cur");
        assert!(validate_target("\\\\pc\\x", &cur, &[], 0).is_err());
        assert!(validate_target("relative", &cur, &[], 0).is_err());
        assert!(validate_target(&cur.to_string_lossy(), &cur, &[], 0).unwrap_err().contains("같아요"));
        assert!(validate_target(&cur.join("instances").join("x").to_string_lossy(), &cur, &[], 0).unwrap_err().contains("안으로는"));
        std::fs::create_dir_all(d.join("full")).unwrap();
        std::fs::write(d.join("full").join("a"), b"x").unwrap();
        assert!(validate_target(&d.join("full").to_string_lossy(), &cur, &[], 0).unwrap_err().contains("비어 있는"));
        assert!(validate_target(&d.join("blocked").join("x").to_string_lossy(), &cur, &[d.join("blocked")], 0).is_err());
        assert!(validate_target(&d.join("new").to_string_lossy(), &cur, &[], 0).is_ok());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn copy_move_and_cancel() {
        let d = tmp("copy");
        let (from, to) = (d.join("from"), d.join("to"));
        std::fs::create_dir_all(from.join("instances").join("mods")).unwrap();
        std::fs::write(from.join("instances").join("mods").join("a.jar"), b"abc").unwrap();
        let committed = Mutex::new(None);
        let left = move_library(
            &from,
            &to,
            &|r| {
                *committed.lock().unwrap() = Some(r.to_path_buf());
                Ok(())
            },
            &|_, _| {},
            &CancellationToken::new(),
            true,
        )
        .unwrap();
        assert!(left.is_empty());
        assert!(to.join("instances").join("mods").join("a.jar").exists());
        assert!(!from.join("instances").exists());
        assert_eq!(committed.lock().unwrap().clone().unwrap(), to);
        // 취소하면 원본은 그대로, 복사본은 지운다
        let (from2, to2) = (to.clone(), d.join("to2"));
        let t = CancellationToken::new();
        t.cancel();
        assert!(move_library(&from2, &to2, &|_| Ok(()), &|_, _| {}, &t, true).is_err());
        assert!(from2.join("instances").join("mods").join("a.jar").exists());
        assert!(!to2.exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
