// 업데이트 뒷일 두 가지를 파일로 기억해 둔다 (런처를 껐다 켜도 남아야 해서).
//
// 1) 받아 둔 업데이트 (update-ready.json): 런처를 쓰는 동안 뒤에서 새 버전을 받아 두고, 다음에 켤 때 바로 설치한다.
//    켤 때는 인터넷 없이도 확인할 수 있게 서명을 같이 적어 두고, 설치 직전에 파일 지문과 서명을 다시 확인한다.
//
// 2) 되돌리기 (update-pending.json): 설치를 시작할 때 "어느 버전에서 어느 버전으로"를 적어 둔다.
//    새 버전이 화면까지 정상으로 뜨면(main-ready) 지운다. 새 버전이 두 번 연속 화면을 띄우지 못했으면
//    다음에 켤 때 "이전 버전으로 되돌릴까요?"를 묻고, 되돌리면 그 버전은 자동 업데이트에서 건너뛴다 (update-blocked.json).
use crate::core::{jsonfile, paths, version::compare_versions};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const READY_FILE: &str = "update-ready.json";
const PENDING_FILE: &str = "update-pending.json";
const BLOCKED_FILE: &str = "update-blocked.json";
pub const FAILED_STARTS_BEFORE_ROLLBACK: u32 = 2;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ready {
    pub version: String,
    pub file: String,
    pub sha512: String,
    pub sig: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pending {
    pub from: String,
    pub to: String,
    pub failed_starts: u32,
}

fn file(name: &str) -> PathBuf {
    paths::user_data().join(name)
}

pub fn save_ready(r: &Ready) {
    let _ = jsonfile::write_json(&file(READY_FILE), r, true);
}

pub fn clear_ready() {
    if let Ok(r) = jsonfile::read_json::<Ready>(&file(READY_FILE)) {
        let _ = std::fs::remove_file(&r.file);
    }
    let _ = std::fs::remove_file(file(READY_FILE));
}

// 기록만 읽는다 (지우거나 확인하지 않는다).
pub fn peek_ready() -> Option<Ready> {
    jsonfile::read_json(&file(READY_FILE)).ok()
}

// 받아 둔 업데이트가 지금 버전보다 새롭고 파일이 남아 있으면 돌려준다. 아니면 기록을 지운다.
pub fn take_ready(current: &str) -> Option<Ready> {
    let r: Ready = jsonfile::read_json(&file(READY_FILE)).ok()?;
    let installer_dir = std::env::temp_dir().join("mylauncher-web-installer");
    let ok = compare_versions(&r.version, current).is_gt() && PathBuf::from(&r.file).starts_with(&installer_dir) && PathBuf::from(&r.file).is_file() && !is_blocked(&r.version);
    if !ok {
        clear_ready();
        return None;
    }
    Some(r)
}

pub fn mark_installing(from: &str, to: &str) {
    let _ = jsonfile::write_json(&file(PENDING_FILE), &Pending { from: from.into(), to: to.into(), failed_starts: 0 }, true);
}

// 화면이 정상으로 떴다: 방금 업데이트는 성공한 것으로 본다.
pub fn mark_healthy() {
    let _ = std::fs::remove_file(file(PENDING_FILE));
}

// 켤 때 판단한다. 무엇을 할지만 정하고(순수 함수), 파일 쓰기는 startup_check가 한다.
#[derive(Debug, PartialEq)]
pub enum Startup {
    Nothing,                // 기록이 없거나, 설치가 적용되지 않았다 (기록을 지운다)
    Watching(Pending),      // 새 버전 첫 실행들: 실패 횟수를 올려 적어 둔다
    OfferRollback(Pending), // 새 버전이 연속으로 화면을 띄우지 못했다
}

pub fn decide(p: Option<Pending>, current: &str) -> Startup {
    let Some(p) = p else { return Startup::Nothing };
    if p.to != current || p.from == p.to || p.from.is_empty() {
        return Startup::Nothing;
    }
    if p.failed_starts >= FAILED_STARTS_BEFORE_ROLLBACK {
        return Startup::OfferRollback(p);
    }
    Startup::Watching(Pending { failed_starts: p.failed_starts + 1, ..p })
}

pub fn startup_check(current: &str) -> Startup {
    let d = decide(jsonfile::read_json(&file(PENDING_FILE)).ok(), current);
    match &d {
        Startup::Nothing => mark_healthy(),
        Startup::Watching(p) => {
            let _ = jsonfile::write_json(&file(PENDING_FILE), p, true);
        }
        Startup::OfferRollback(_) => {}
    }
    d
}

// 되돌린 버전은 자동 업데이트가 다시 깔지 않게 막아 둔다. 더 새로운 버전이 나오면 그건 받는다.
pub fn block(version: &str) {
    let _ = jsonfile::write_json(&file(BLOCKED_FILE), &serde_json::json!({ "version": version }), true);
}

pub fn is_blocked(version: &str) -> bool {
    jsonfile::read_json_value(&file(BLOCKED_FILE)).is_some_and(|v| v["version"].as_str() == Some(version))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(from: &str, to: &str, n: u32) -> Option<Pending> {
        Some(Pending { from: from.into(), to: to.into(), failed_starts: n })
    }

    #[test]
    fn rollback_decision() {
        assert_eq!(decide(None, "1.1.0"), Startup::Nothing);
        // 설치가 적용되지 않았으면(아직 옛 버전) 기록을 버린다
        assert_eq!(decide(p("1.0.0", "1.1.0", 0), "1.0.0"), Startup::Nothing);
        // 새 버전 첫 실행: 지켜보기 시작
        assert_eq!(decide(p("1.0.0", "1.1.0", 0), "1.1.0"), Startup::Watching(Pending { from: "1.0.0".into(), to: "1.1.0".into(), failed_starts: 1 }));
        assert_eq!(decide(p("1.0.0", "1.1.0", 1), "1.1.0"), Startup::Watching(Pending { from: "1.0.0".into(), to: "1.1.0".into(), failed_starts: 2 }));
        // 두 번 연속 화면을 못 띄웠으면 되돌리기를 묻는다
        assert!(matches!(decide(p("1.0.0", "1.1.0", 2), "1.1.0"), Startup::OfferRollback(_)));
        assert_eq!(decide(p("", "1.1.0", 5), "1.1.0"), Startup::Nothing);
        assert_eq!(decide(p("1.1.0", "1.1.0", 5), "1.1.0"), Startup::Nothing);
    }
}
