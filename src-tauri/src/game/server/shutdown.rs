// 런처가 끝날 때 열어 둔 포트를 닫는다. 끝나는 길이 여럿이라(트레이 종료·창 닫기·게임만 켜고 런처 닫기·업데이트 설치 …)
// 각 길에 넣지 않고, 앱이 끝나기 직전의 한 곳(main.rs의 RunEvent::ExitRequested)에서 한 번만 한다.
// - 정리할 것(잠자는 서버가 지키는 포트·공유기 포트·playit)이 없으면 그대로 끝난다.
// - 있으면 끝내기를 잠깐 막고, 친구가 켤 수 없게 지키던 포트부터 놓은 뒤 공유기·playit을 함께 닫고(최대 5초) 끝낸다.
// - 켜진 서버가 있을 때는 예전처럼 run::ask_close → stop_all이 먼저 서버를 끈다. 그 뒤 끝내기 요청이 다시 여기로 온다.
// Tauri는 app.restart()에서 온 요청(RESTART_EXIT_CODE)은 prevent_exit을 무시하고 그대로 다시 켠다. 이 앱은 쓰지 않아서 막지 않고 보낸다.
use super::{playit, sleep, upnp};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};

const IDLE: u8 = 0; // 아직 정리하지 않았다
const RUNNING: u8 = 1; // 정리하는 중
const DONE: u8 = 2; // 정리했다
static CLEANUP: AtomicU8 = AtomicU8::new(IDLE);
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub enum ExitStep {
    Pass,    // 그대로 끝낸다
    Cleanup, // 끝내기를 막고 정리를 시작한다
    Wait,    // 정리하는 중이다: 끝내기만 막고 아무것도 하지 않는다 (끝나면 스스로 끝낸다)
}

// 끝내기 요청에 어떻게 할지. restart는 app.restart()로 온 요청(막을 수 없다).
pub fn decide(restart: bool, anything_open: bool, state: u8) -> ExitStep {
    if restart {
        return ExitStep::Pass;
    }
    match state {
        DONE => ExitStep::Pass,
        RUNNING => ExitStep::Wait,
        _ if anything_open => ExitStep::Cleanup,
        _ => ExitStep::Pass,
    }
}

pub fn anything_open() -> bool {
    sleep::any_sleeping() || upnp::any_open() || playit::any_open()
}

// 세 가지를 한꺼번에 한다. 차례로 하면 포트 놓기(최대 3초) 뒤에 공유기 닫기(최대 4초)가 시작해서 5초 안에 못 끝난다.
// 겹쳐도 괜찮은 까닭: 호출하기 전에 sleep::begin_closing()으로 새로 지키기·친구가 켜기가 막혀 있다.
// 그리고 셋은 서로 다른 목록(SLEEPING·MAPS·OPEN)만 만진다. 잠자는 서버의 공유기·playit 열기는 arm에서만 하고, arm은 끄는 중에는 안 한다.
async fn run_together<A, B, C>(a: A, b: B, c: C)
where
    A: std::future::Future<Output = ()>,
    B: std::future::Future<Output = ()>,
    C: std::future::Future<Output = ()>,
{
    tokio::join!(a, b, c);
}

async fn cleanup(app: &AppHandle) {
    run_together(sleep::disarm_all(), upnp::close_all(app), playit::close_all(app)).await;
}

// 업데이트 설치 프로그램을 켜기 전에 부른다. 설치 프로그램은 켜져 있는 런처를 바로 끝내 버려서, 끝날 때 닫으면 늦을 수 있다.
pub async fn before_installer(app: &AppHandle) {
    if anything_open() {
        sleep::begin_closing();
        let _ = tokio::time::timeout(TIMEOUT, cleanup(app)).await;
    }
}

// main.rs의 RunEvent::ExitRequested에서 부른다.
pub fn on_exit_requested(app: &AppHandle, code: Option<i32>, api: &tauri::ExitRequestApi) {
    let restart = code == Some(tauri::RESTART_EXIT_CODE);
    match decide(restart, anything_open(), CLEANUP.load(Ordering::SeqCst)) {
        ExitStep::Pass => {}
        ExitStep::Wait => api.prevent_exit(),
        ExitStep::Cleanup => {
            api.prevent_exit();
            // 동시에 두 번 시작하지 않게: 먼저 바꾼 쪽만 정리한다
            if CLEANUP.compare_exchange(IDLE, RUNNING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
                return;
            }
            sleep::begin_closing();
            // 닫는 동안 창이 남아 있으면 안 닫히는 것처럼 보여서 숨긴다
            for (_, w) in app.webview_windows() {
                let _ = w.hide();
            }
            let app = app.clone();
            let code = code.unwrap_or(0);
            tauri::async_runtime::spawn(async move {
                let _ = tokio::time::timeout(TIMEOUT, cleanup(&app)).await;
                CLEANUP.store(DONE, Ordering::SeqCst);
                app.exit(code);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 셋이 겹쳐서 도는지: 각각 300ms 걸리는 일 셋이 차례로면 900ms, 겹치면 300ms 남짓
    #[tokio::test]
    async fn cleanup_steps_run_together() {
        let nap = || tokio::time::sleep(Duration::from_millis(300));
        let t = std::time::Instant::now();
        run_together(nap(), nap(), nap()).await;
        let took = t.elapsed();
        assert!(took >= Duration::from_millis(290), "{took:?}");
        assert!(took < Duration::from_millis(600), "{took:?}");
    }

    #[test]
    fn exit_decision() {
        // 정리할 것이 없으면 그대로 끝
        assert_eq!(decide(false, false, IDLE), ExitStep::Pass);
        // 있으면 정리 시작, 정리하는 중에 또 요청이 오면 기다리기만(두 번 시작하지도, 먼저 끝내지도 않는다)
        assert_eq!(decide(false, true, IDLE), ExitStep::Cleanup);
        assert_eq!(decide(false, true, RUNNING), ExitStep::Wait);
        assert_eq!(decide(false, false, RUNNING), ExitStep::Wait);
        // 정리가 끝난 뒤의 요청(app.exit)은 남은 것이 있어도 통과
        assert_eq!(decide(false, true, DONE), ExitStep::Pass);
        assert_eq!(decide(false, false, DONE), ExitStep::Pass);
        // 다시 시작 요청은 막을 수 없으니 언제나 통과
        for open in [false, true] {
            for state in [IDLE, RUNNING, DONE] {
                assert_eq!(decide(true, open, state), ExitStep::Pass);
            }
        }
    }
}
