// 다시 찾은 서버를 저장하고 끄는 길. 런처가 꺼졌다 켜져서 서버의 stdin(콘솔 입력)을 잃었으므로 "stop" 명령을 보낼 수 없다.
// 대신 서버가 가진 창 없는 콘솔에 Ctrl+C를 보낸다. Java는 이것을 받으면 종료 훅을 돌리고, 마인크래프트 서버는 거기서 월드를 저장하고 끈다.
// 콘솔은 프로세스 하나에 한 개만 붙일 수 있고 Ctrl+C는 그 콘솔에 붙은 모든 프로세스에 가므로, 런처 안에서 하지 않고
// 같은 exe를 숨은 도우미로 띄워서 한다 (main.rs가 맨 처음에 `--ctrl-c-helper <pid> <만든 시각>`을 알아본다):
//  - 런처가 개발 중에 터미널(콘솔)에 붙어 있어도 그 콘솔을 떼지 않는다.
//  - 서버를 동시에 여러 개 멈춰도 도우미마다 따로 붙으니 서로 끼어들지 않는다. 런처나 같은 콘솔의 다른 프로그램이 죽을 일이 없다.
//  - 도우미는 Ctrl+C를 스스로 무시한다.
// 도우미도 pid 열쇠를 연 채로 만든 시각을 다시 확인한 뒤에만 신호를 보낸다 (그 사이 pid가 다른 프로그램에 쓰이지 않게).
use crate::core::system::HiddenWindow;
use crate::game::alive::{Open, ProcHandle};
use std::path::Path;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler, CTRL_C_EVENT};

pub const HELPER_FLAG: &str = "--ctrl-c-helper";
const HELPER_TIMEOUT: Duration = Duration::from_secs(10);

// main()의 맨 처음에서 부른다. 도우미로 켜진 것이면 일을 하고 종료 코드를 돌려준다. 아니면 None (평소처럼 런처를 켠다).
pub fn helper_main(args: impl IntoIterator<Item = String>) -> Option<i32> {
    let a: Vec<String> = args.into_iter().collect();
    if a.get(1).map(|s| s.as_str()) != Some(HELPER_FLAG) {
        return None;
    }
    let pid: u32 = a.get(2)?.parse().ok()?;
    let created: u64 = a.get(3)?.parse().ok()?;
    Some(send_here(pid, created))
}

// 런처를 켤 때 한 번: "Ctrl+C 무시"를 풀어 둔다. 이 설정은 자식 프로세스가 물려받는다. 런처를 켠 쪽(옛 설치 프로그램·다른 프로그램)이
// 꺼 둔 채로 켰다면 서버 Java도 Ctrl+C를 무시해서 정상 종료 신호가 먹히지 않는다 (실제로 시험에서 겪었다). 창 없는 런처에는 다른 영향이 없다.
pub fn enable_ctrl_c() {
    unsafe { SetConsoleCtrlHandler(None, 0) };
}

// 도우미 안에서: pid의 콘솔에 붙어 Ctrl+C를 보낸다. 종료 코드 0이 성공.
fn send_here(pid: u32, created: u64) -> i32 {
    let proc = match ProcHandle::open(pid, Some(created)) {
        Open::Alive(p) => p,
        Open::Gone => return 3,
        Open::Unverified(_) => return 2,
    };
    unsafe {
        FreeConsole(); // 도우미가 처음부터 가진 콘솔을 놓는다
        if AttachConsole(proc.pid()) == 0 {
            return 4;
        }
        SetConsoleCtrlHandler(None, 1); // 이 도우미는 Ctrl+C를 받아도 죽지 않는다
        let ok = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
        std::thread::sleep(Duration::from_millis(300)); // 신호가 다 돌 때까지
        FreeConsole();
        if ok == 0 {
            5
        } else {
            0
        }
    }
}

fn reason(code: Option<i32>) -> String {
    match code {
        Some(2) => "서버 프로세스에 접근할 권한이 없어요.".into(),
        Some(3) => "서버 프로세스를 찾지 못했어요. 이미 꺼졌을 수 있어요.".into(),
        Some(4) => "서버 콘솔에 붙지 못했어요.".into(),
        Some(5) => "서버에 종료 신호를 보내지 못했어요.".into(),
        Some(c) => format!("도우미가 오류로 끝났어요. (코드 {c})"),
        None => "도우미가 끝나지 않아서 멈췄어요.".into(),
    }
}

// 서버(pid·만든 시각)에 Ctrl+C를 보낸다. helper_exe는 런처 자신(std::env::current_exe). 시간이 걸리니 블로킹 스레드에서 부른다.
pub fn send(helper_exe: &Path, pid: u32, created: u64) -> Result<(), String> {
    let mut child = std::process::Command::new(helper_exe)
        .args([HELPER_FLAG, &pid.to_string(), &created.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags_hidden()
        .spawn()
        .map_err(|e| format!("도우미를 켜지 못했어요. ({e})"))?;
    let until = Instant::now() + HELPER_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return if s.success() { Ok(()) } else { Err(reason(s.code())) },
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(reason(None));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_flag_is_recognized_only_when_complete() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(helper_main(v(&["x.exe"])).is_none());
        assert!(helper_main(v(&["x.exe", "--other", "1", "2"])).is_none());
        assert!(helper_main(v(&["x.exe", HELPER_FLAG, "abc", "2"])).is_none()); // 모자라거나 이상하면 도우미로 보지 않는다
        assert!(helper_main(v(&["x.exe", HELPER_FLAG, "1"])).is_none());
    }

    // 이 PC의 Java로 진짜 서버처럼 켠 프로세스를 정상 종료한다. 먼저 `cargo build`로 런처를 만들어 둬야 한다 (도우미가 그 exe).
    //   MYLAUNCHER_TEST_JAVA=java 경로  MYLAUNCHER_TEST_HELPER=target/debug/mylauncher-tauri.exe  MYLAUNCHER_TEST_DIR=Hook.class가 있는 폴더
    // 실행: cargo test live_graceful -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_graceful_stop_runs_shutdown_hook() {
        let (Some(java), Some(helper), Some(dir)) = (std::env::var_os("MYLAUNCHER_TEST_JAVA"), std::env::var_os("MYLAUNCHER_TEST_HELPER"), std::env::var_os("MYLAUNCHER_TEST_DIR")) else {
            eprintln!("시험 환경 변수가 없어 건너뜀");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        enable_ctrl_c(); // main()이 런처를 켤 때 하는 것과 같다 (시험을 켠 쪽이 Ctrl+C를 꺼 두었으면 자식이 물려받는다)
        let marker = dir.join("hook-ran.txt");
        let _ = std::fs::remove_file(&marker);
        // 서버를 켤 때와 같은 방식: 창 없는 콘솔, 입력·출력은 파이프 (입력은 열어 둔다)
        let mut child = std::process::Command::new(&java)
            .args(["-cp", &dir.to_string_lossy(), "Hook", &marker.to_string_lossy()])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .creation_flags_hidden()
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        let created = crate::game::alive::process_created(child.id()).expect("만든 시각");
        // 다른 두 프로그램이 같은 시각에 멈춰도 서로 끼어들지 않는지: 두 번째 서버
        let mut other = std::process::Command::new(&java)
            .args(["-cp", &dir.to_string_lossy(), "Hook", &dir.join("hook-ran-2.txt").to_string_lossy()])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .creation_flags_hidden()
            .spawn()
            .unwrap();
        let _ = std::fs::remove_file(dir.join("hook-ran-2.txt"));
        std::thread::sleep(Duration::from_millis(1000));
        let created2 = crate::game::alive::process_created(other.id()).expect("만든 시각");
        let (p1, p2, h1, h2) = (child.id(), other.id(), helper.clone(), helper.clone());
        let t1 = std::thread::spawn(move || send(Path::new(&h1), p1, created));
        let t2 = std::thread::spawn(move || send(Path::new(&h2), p2, created2));
        let (r1, r2) = (t1.join().unwrap(), t2.join().unwrap());
        eprintln!("신호: {r1:?} {r2:?}");
        // 최대 15초 기다린다
        let until = Instant::now() + Duration::from_secs(15);
        let (mut e1, mut e2) = (None, None);
        while Instant::now() < until && (e1.is_none() || e2.is_none()) {
            e1 = e1.or(child.try_wait().unwrap());
            e2 = e2.or(other.try_wait().unwrap());
            std::thread::sleep(Duration::from_millis(100));
        }
        if e1.is_none() {
            let _ = child.kill();
        }
        if e2.is_none() {
            let _ = other.kill();
        }
        eprintln!("종료: {e1:?} {e2:?} 훅 파일: {} {}", marker.exists(), dir.join("hook-ran-2.txt").exists());
        assert!(r1.is_ok() && r2.is_ok());
        assert!(e1.is_some() && e2.is_some(), "서버가 꺼지지 않았어요");
        assert!(marker.exists() && dir.join("hook-ran-2.txt").exists(), "종료 훅이 돌지 않았어요");
        // 이 시험 프로세스(런처 대신)는 죽지 않고 여기까지 왔다
    }
}
