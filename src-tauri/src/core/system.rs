// 윈도우에 묻는 것들: 전체 메모리, 디스크 남은 공간, 탐색기로 열기, 클립보드, 시각.
use std::path::{Path, PathBuf};
use tauri::AppHandle;

pub const GB: u64 = 1024 * 1024 * 1024;

// 오래 걸리는 동기 작업(파일 지문 계산, 폴더 복사 등)을 비동기 작업 안에서 돌릴 때 쓴다.
// 여러 일꾼이 도는 실행기에서는 다른 일이 멈추지 않게 이 일꾼을 비워 주고, 아니면(시험 등) 그냥 실행한다.
pub fn blocking<T>(f: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(tokio::runtime::RuntimeFlavor::MultiThread) => tokio::task::block_in_place(f),
        _ => f(),
    }
}

// 목록의 항목을 여러 일꾼이 나눠서 처리한다 (파일 지문·크기 재기처럼 파일이 많은 일). 결과 순서는 목록 순서 그대로.
pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8).min(items.len());
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut out = vec![];
                    loop {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(item) = items.get(i) else { return out };
                        out.push((i, f(item)));
                    }
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().expect("일꾼이 멈췄어요")).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

pub fn total_ram_mb() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut s) } == 0 {
        return 16384;
    }
    s.ullTotalPhys / 1024 / 1024
}

fn wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

// 폴더가 있는 드라이브의 남은 공간(바이트). 알 수 없으면 None (그때는 막지 않는다).
pub fn free_bytes(dir: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut probe = dir.to_path_buf();
    while !probe.exists() {
        probe = probe.parent()?.to_path_buf();
    }
    let mut avail: u64 = 0;
    let ok = unsafe { GetDiskFreeSpaceExW(wide(&probe).as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(avail)
}

// 폴더가 있는 드라이브의 (남은 공간, 전체 크기) 바이트. 처음 켤 때 설정 화면의 용량 막대에 쓴다.
pub fn disk_space(dir: &Path) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut probe = dir.to_path_buf();
    while !probe.exists() {
        probe = probe.parent()?.to_path_buf();
    }
    let (mut avail, mut total): (u64, u64) = (0, 0);
    let ok = unsafe { GetDiskFreeSpaceExW(wide(&probe).as_ptr(), &mut avail, &mut total, std::ptr::null_mut()) };
    (ok != 0).then_some((avail, total))
}

// 남은 공간이 need보다 적으면 쉬운 안내 오류.
pub fn ensure_free_space(dir: &Path, need: u64) -> Result<(), String> {
    let Some(free) = free_bytes(dir) else { return Ok(()) };
    if free >= need {
        return Ok(());
    }
    let drive = dir.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
    Err(format!("디스크 공간이 부족해요: {drive}\\ 남은 공간 {:.1}GB, 필요 약 {:.1}GB. 공간을 비운 뒤 다시 시도해 주세요.", free as f64 / GB as f64, need as f64 / GB as f64))
}

// Windows 시스템 폴더의 프로그램 전체 경로. 이름만 쓰면 런처 실행 파일 폴더(사용자가 쓸 수 있는 곳)의
// 같은 이름 파일이 먼저 실행될 수 있어서, cmd·reg·taskkill 등은 항상 이걸로 부른다.
// 폴더는 OS에 묻고, 안 되면 SystemRoot 환경 변수, 그것도 없으면 C:\Windows.
fn os_dir(f: unsafe extern "system" fn(*mut u16, u32) -> u32) -> Option<PathBuf> {
    let mut buf = [0u16; 260];
    let n = unsafe { f(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

fn windows_dir() -> PathBuf {
    use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
    os_dir(GetWindowsDirectoryW).unwrap_or_else(|| PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())))
}

// System32 폴더의 프로그램 (cmd.exe, reg.exe, taskkill.exe …)
pub fn system32_exe(name: &str) -> PathBuf {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    os_dir(GetSystemDirectoryW).unwrap_or_else(|| windows_dir().join("System32")).join(name)
}

// Windows 폴더의 프로그램 (explorer.exe는 System32가 아니라 여기에 있다)
pub fn windows_exe(name: &str) -> PathBuf {
    windows_dir().join(name)
}

// 파일·폴더를 기본 프로그램(탐색기·메모장)으로 연다. 성공하면 빈 글자, 못 열면 이유 (기존 shell.openPath와 같은 약속).
pub fn open_path(app: &AppHandle, path: &Path) -> String {
    use tauri_plugin_opener::OpenerExt;
    // 폴더는 explorer.exe를 직접 켠다 (ShellExecute로 열면 탐색기 제목 줄이 검게 그려지는 일이 있었음)
    #[cfg(windows)]
    if path.is_dir() {
        let p = path.to_string_lossy().replace('/', "\\");
        if std::process::Command::new(windows_exe("explorer.exe")).arg(p).spawn().is_ok() {
            return String::new();
        }
    }
    match app.opener().open_path(path.to_string_lossy(), None::<&str>) {
        Ok(()) => String::new(),
        Err(e) => format!("열지 못했어요. ({e})"),
    }
}

// 탐색기에서 파일을 골라 둔 채로 연다.
pub fn reveal(app: &AppHandle, path: &Path) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().reveal_item_in_dir(path).map_err(|e| e.to_string())
}

pub fn copy_text(app: &AppHandle, text: &str) -> bool {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app.clipboard().write_text(text.to_string()).is_ok()
}

// 기존 런처의 new Date().toLocaleString('ko-KR')과 비슷한 모양: "2026. 11. 5. 오후 3:04:05"
pub fn now_ko() -> String {
    use chrono::{Datelike, Timelike};
    let n = chrono::Local::now();
    let (pm, h) = n.hour12();
    format!("{}. {}. {}. {} {}:{:02}:{:02}", n.year(), n.month(), n.day(), if pm { "오후" } else { "오전" }, h, n.minute(), n.second())
}

pub fn os_text() -> String {
    format!("Windows_NT {} {}", windows_version(), std::env::consts::ARCH.replace("x86_64", "x64"))
}

fn windows_version() -> String {
    // cmd의 `ver` 출력(예: "Microsoft Windows [Version 10.0.26300.1]")에서 버전 번호만 꺼낸다. 실패하면 "10.0".
    // 문제 보고서용이라 정확한 제품 이름(Windows 11 등)까지는 필요 없다.
    std::process::Command::new(system32_exe("cmd.exe"))
        .args(["/C", "ver"])
        .creation_flags_hidden()
        .output()
        .ok()
        .and_then(|o| {
            let t = String::from_utf8_lossy(&o.stdout).to_string();
            t.split("Version ").nth(1).map(|v| v.trim().trim_end_matches(']').to_string())
        })
        .unwrap_or_else(|| "10.0".into())
}

// 콘솔 창이 번쩍 뜨지 않게 하는 도우미
pub trait HiddenWindow {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
impl HiddenWindow for std::process::Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
    }
}
impl HiddenWindow for tokio::process::Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        self.creation_flags(0x0800_0000)
    }
}

// 휴지통으로 보낸다 (영구 삭제가 아니라 휴지통에서 되살릴 수 있다).
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    trash_with(path, 0)
}

// 큰 폴더(인스턴스 통째)를 휴지통으로 보낸다. 휴지통보다 커서 영구 삭제될 상황이면 윈도우가 먼저 물어본다 (FOF_WANTNUKEWARNING).
pub fn move_dir_to_trash_warn(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::FOF_WANTNUKEWARNING;
    trash_with(path, FOF_WANTNUKEWARNING)
}

// 여러 파일을 한 번에 휴지통으로 보낸다 (한 번의 작업이라 휴지통 소리·기록이 한 번이고 빠르다). 200개씩 나눠서 보낸다.
// 하나라도 실패하면 Err. 이미 없는 파일은 윈도우가 알아서 건너뛴다.
pub fn move_many_to_trash(paths: &[PathBuf]) -> Result<(), String> {
    for part in paths.chunks(200) {
        trash_list(part, 0)?;
    }
    Ok(())
}

fn trash_with(path: &Path, extra: u32) -> Result<(), String> {
    trash_list(&[path.to_path_buf()], extra)
}

fn trash_list(paths: &[PathBuf], extra: u32) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    if paths.is_empty() {
        return Ok(());
    }
    let mut from: Vec<u16> = vec![];
    for p in paths {
        from.extend(wide(p)); // wide는 이름 끝에 0을 붙여 준다
    }
    from.push(0); // 목록 끝 표시 (0이 두 번)
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | extra) as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0 && op.fAnyOperationsAborted == 0 {
        Ok(())
    } else {
        Err(format!("휴지통으로 보내지 못했어요. ({r})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_exe_paths_are_absolute_and_exist() {
        let cmd = system32_exe("cmd.exe");
        assert!(cmd.is_absolute() && cmd.ends_with("cmd.exe") && cmd.exists(), "{cmd:?}");
        let ex = windows_exe("explorer.exe");
        assert!(ex.is_absolute() && ex.ends_with("explorer.exe") && ex.exists(), "{ex:?}");
    }

    #[test]
    fn par_map_keeps_order() {
        let items: Vec<u32> = (0..500).collect();
        assert_eq!(par_map(&items, |n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(par_map(&Vec::<u32>::new(), |n| *n).is_empty());
    }

    // 진짜 휴지통으로 여러 파일을 한 번에 보낸다 (작은 시험 파일 3개가 휴지통에 남는다). 이름을 하나만 정해서 실행: cargo test live_trash_many -- --ignored
    #[test]
    #[ignore]
    fn live_trash_many() {
        let d = std::env::temp_dir().join(format!("mylauncher-trash-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("0")).unwrap();
        std::fs::create_dir_all(d.join("1")).unwrap();
        let gone = [d.join("0").join("trash test a.jar"), d.join("1").join("trash-test-한글.jar"), d.join("1").join("trash-test-c.jar")];
        let keep = d.join("1").join("keep.jar");
        for p in gone.iter().chain([&keep]) {
            std::fs::write(p, b"test").unwrap();
        }
        move_many_to_trash(&gone).unwrap();
        assert!(gone.iter().all(|p| !p.exists()), "보낸 파일이 남아 있어요");
        assert!(keep.exists(), "보내지 않은 파일이 없어졌어요");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[tokio::test]
    async fn blocking_runs_on_single_thread_runtime() {
        assert_eq!(blocking(|| 1 + 1), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn blocking_runs_on_multi_thread_runtime() {
        assert_eq!(blocking(|| 3 + 4), 7);
    }

    #[test]
    fn blocking_runs_without_runtime() {
        assert_eq!(blocking(|| 5), 5);
    }
}
