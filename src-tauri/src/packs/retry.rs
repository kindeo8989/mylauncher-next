// 실패한 모드팩 설치·업데이트를 같은 것으로 다시 하기 (설치 화면의 [다시 시도]). 마지막으로 실패한 것 하나만 기억하고, 런처를 끄면 잊는다.
use super::{instance, Request, ROLLBACK_FAILED};
use std::sync::Mutex;

struct Last {
    req: Request,
    made: Option<String>, // 새로 설치하다가 만든 인스턴스 (실패하면 지운다)
}
static LAST: Mutex<Option<Last>> = Mutex::new(None);

fn last() -> std::sync::MutexGuard<'static, Option<Last>> {
    LAST.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn forget() {
    *last() = None;
}

// 실패한 뒤 파일이 어떻게 됐는지 (화면 lib/instances/installTrack.ts의 After). None이면 다시 시도하지 않는다:
// 되돌리지 못한 업데이트는 '되돌리기'로 먼저 고쳐야 하고, 지우지 못한 새 인스턴스가 남아 있으면 두 개가 된다.
//  - none: 만들거나 바꾸기 전에 멈춤, removed: 새로 만든 폴더를 지움, restored: 업데이트 전으로 되돌림, partial: 되돌릴 기록이 없음(타임머신 꺼짐)
fn after(update: bool, started: bool, left: bool, error: &str) -> Option<&'static str> {
    match (update, started) {
        _ if error.contains(ROLLBACK_FAILED) => None,
        (true, true) if error.contains("업데이트 전 상태로 되돌려 놓았어요") => Some("restored"),
        (true, true) => Some("partial"),
        (false, true) if left => None,
        (false, true) => Some("removed"),
        (_, false) => Some("none"),
    }
}

// 실패한 요청을 기억하고 after를 돌려준다. started: 인스턴스를 만들었거나 업데이트를 시작한 인스턴스 id
pub(super) fn remember(req: Request, started: Option<String>, error: &str) -> Option<&'static str> {
    let update = req.target.is_some();
    let left = !update && started.as_deref().is_some_and(|id| instance::read(id).is_some());
    let a = after(update, started.is_some(), left, error)?;
    *last() = Some(Last { made: started.filter(|_| !update), req });
    Some(a)
}

// 다시 할 요청. 지난번에 만들던 인스턴스가 남아 있으면 하나 더 만들지 않는다.
pub(super) fn take_request() -> Result<Request, String> {
    let l = last();
    let l = l.as_ref().ok_or("다시 시도할 설치가 없어요. 찾기에서 다시 골라 주세요.")?;
    if l.made.as_deref().is_some_and(|id| instance::read(id).is_some()) {
        return Err("지난번에 만들던 인스턴스가 남아 있어요. 목록에서 지운 뒤 다시 설치해 주세요.".into());
    }
    Ok(l.req.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_tells_what_happened_to_files() {
        assert_eq!(after(false, false, false, "연결이 끊겼어요"), Some("none"));
        assert_eq!(after(false, true, false, "연결이 끊겼어요"), Some("removed"));
        assert_eq!(after(true, false, false, "연결이 끊겼어요"), Some("none"));
        assert_eq!(after(true, true, false, "연결이 끊겼어요 (업데이트 전 상태로 되돌려 놓았어요.)"), Some("restored"));
        assert_eq!(after(true, true, false, "연결이 끊겼어요"), Some("partial"));
        // 다시 하면 안 되는 두 경우
        assert_eq!(after(false, true, true, "연결이 끊겼어요"), None);
        assert_eq!(after(true, true, false, &format!("연결이 끊겼어요 {ROLLBACK_FAILED}. (x)")), None);
    }

    // 기억한 요청은 그대로 다시 나오고, 새 일을 시작하면 잊는다
    #[test]
    fn remembers_the_same_request() {
        let req = Request { source: super::super::Source::Modrinth { version_id: "v1".into() }, title: Some("팩".into()), icon: Some("i".into()), target: None };
        assert_eq!(remember(req, None, "연결이 끊겼어요"), Some("none"));
        let r = take_request().unwrap();
        assert!(matches!(&r.source, super::super::Source::Modrinth { version_id } if version_id == "v1"));
        assert_eq!((r.title.as_deref(), r.icon.as_deref(), r.target), (Some("팩"), Some("i"), None));
        forget();
        assert!(take_request().is_err());
    }
}
