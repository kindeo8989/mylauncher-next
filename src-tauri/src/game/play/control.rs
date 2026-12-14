// "게임 시작"을 도중에 취소할 수 있게 해 주는 작은 도구 (기존 game/run-control.js).
// 받기·설치 단계에서만 취소할 수 있다. 게임 프로세스를 시작한 뒤에는 취소하지 않는다.
use std::sync::atomic::{AtomicBool, Ordering};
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

#[cfg(test)]
mod tests {
    use super::*;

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
