// "게임 시작"을 도중에 취소할 수 있게 해 주는 작은 도구 (기존 game/run-control.js).
// 받기·설치 단계에서만 취소할 수 있다. 게임 프로세스를 시작한 뒤에는 취소하지 않는다.
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tokio_util::sync::CancellationToken;

pub const CANCELLED: &str = "취소했어요.";

#[derive(Default)]
pub struct RunControl {
    token: CancellationToken,
    launched: AtomicBool,
}

impl RunControl {
    pub fn token(&self) -> CancellationToken {
        self.token.clone()
    }
    pub fn cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
    // 단계 사이사이에 부른다. 취소됐으면 오류로 끝낸다.
    pub fn check(&self) -> Result<(), String> {
        if self.cancelled() {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }
    // 이 일의 한 부분만 따로 멈출 수 있는 취소 표시. 원래 것을 취소하면 같이 취소되고, 이것만 취소하면 원래 것은 그대로다.
    pub fn child(&self) -> RunControl {
        RunControl { token: self.token.child_token(), launched: AtomicBool::new(false) }
    }
    pub fn mark_launched(&self) {
        self.launched.store(true, Ordering::SeqCst);
    }
    // 취소를 요청한다. 받아들여졌으면 true, 이미 취소했거나 게임이 시작된 뒤면 false.
    pub fn cancel(&self) -> bool {
        if self.cancelled() || self.launched.load(Ordering::SeqCst) {
            return false;
        }
        self.token.cancel();
        true
    }
}

// 두 일을 같이 한다. first가 실패하면 stop으로 second를 멈추고, second가 뒷정리(설치 프로그램 끄기, 임시 폴더 지우기)까지 마친 뒤에 first의 오류를 돌려준다.
// second가 실패하면 바로 그 오류를 돌려준다 (first는 버려진다).
pub async fn join_settled<A, B>(first: impl Future<Output = Result<A, String>>, second: impl Future<Output = Result<B, String>>, stop: &CancellationToken) -> Result<(A, B), String> {
    let failed = OnceLock::new();
    let first = async {
        match first.await {
            Ok(a) => Ok(Some(a)),
            Err(e) => {
                let _ = failed.set(e);
                stop.cancel();
                Ok(None)
            }
        }
    };
    let joined = tokio::try_join!(first, second);
    if let Some(e) = failed.into_inner() {
        return Err(e);
    }
    let (a, b) = joined?;
    a.map(|a| (a, b)).ok_or_else(|| CANCELLED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    // first가 실패하면 second를 멈추고, 뒷정리가 끝난 다음에 first의 오류가 나온다
    #[tokio::test]
    async fn join_waits_for_cleanup() {
        for already_done in [false, true] {
            let (stop, cleaned) = (CancellationToken::new(), AtomicBool::new(false));
            let first = async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                Err::<(), _>("첫째 실패".to_string())
            };
            let second = async {
                if !already_done {
                    stop.cancelled().await;
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                cleaned.store(true, Ordering::SeqCst);
                if already_done {
                    Ok(1)
                } else {
                    Err(CANCELLED.to_string())
                }
            };
            assert_eq!(join_settled(first, second, &stop).await.unwrap_err(), "첫째 실패");
            assert!(cleaned.load(Ordering::SeqCst));
        }
    }

    #[tokio::test]
    async fn join_results() {
        let stop = CancellationToken::new();
        assert_eq!(join_settled(async { Ok(1) }, async { Ok("a") }, &stop).await.unwrap(), (1, "a"));
        // second가 실패하면 first를 기다리지 않는다
        let r = join_settled(std::future::pending::<Result<(), String>>(), async { Err::<(), _>("둘째 실패".to_string()) }, &stop).await;
        assert_eq!(r.unwrap_err(), "둘째 실패");
        assert!(!stop.is_cancelled());
    }

    #[test]
    fn child_cancel_does_not_reach_the_parent() {
        let c = RunControl::default();
        c.child().cancel();
        assert!(!c.cancelled());
        let child = c.child();
        c.cancel();
        assert!(child.cancelled());
    }

    #[test]
    fn cancel_rules() {
        let c = RunControl::default();
        assert!(c.check().is_ok());
        assert!(c.cancel());
        assert!(!c.cancel());
        assert_eq!(c.check().unwrap_err(), CANCELLED);
        let c2 = RunControl::default();
        c2.mark_launched();
        assert!(!c2.cancel());
    }
}
