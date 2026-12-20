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
use std::path::{Path, PathBuf};

const READY_FILE: &str = "update-ready.json";
const PENDING_FILE: &str = "update-pending.json";
const BLOCKED_FILE: &str = "update-blocked.json";
pub const FAILED_STARTS_BEFORE_ROLLBACK: u32 = 2;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ready {
    pub version: String,
    // 기록 파일에 적힌 경로는 믿지 않는다 (L-9): 읽을 때마다 버전과 정해 둔 설치 폴더로 다시 만든 경로로 바꿔 돌려준다.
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

// 기록을 읽고 파일 경로를 버전에서 다시 만든다. 버전 모양이 틀리면 None (이때 기록의 경로는 아무 데도 쓰지 않는다).
fn read_ready_in(ready_file: &Path, installer_dir: &Path) -> Option<Ready> {
    let mut r: Ready = jsonfile::read_json(ready_file).ok()?;
    r.file = super::installer_path_in(installer_dir, &r.version)?.to_string_lossy().into_owned();
    Some(r)
}

// 기록과, 받아 둔 설치 파일(정해 둔 폴더 안에서 버전으로 다시 만든 경로만)을 지운다.
fn clear_ready_in(ready_file: &Path, installer_dir: &Path) {
    if let Some(r) = read_ready_in(ready_file, installer_dir) {
        let _ = std::fs::remove_file(&r.file);
    }
    let _ = std::fs::remove_file(ready_file);
}

pub fn clear_ready() {
    clear_ready_in(&file(READY_FILE), &super::installer_dir());
}

// 기록만 읽는다 (지우거나 확인하지 않는다).
pub fn peek_ready() -> Option<Ready> {
    read_ready_in(&file(READY_FILE), &super::installer_dir())
}

fn take_ready_in(ready_file: &Path, installer_dir: &Path, current: &str) -> Option<Ready> {
    let ok = read_ready_in(ready_file, installer_dir).filter(|r| compare_versions(&r.version, current).is_gt() && Path::new(&r.file).is_file() && !is_blocked(&r.version));
    if ok.is_none() {
        clear_ready_in(ready_file, installer_dir);
    }
    ok
}

// 받아 둔 업데이트가 지금 버전보다 새롭고 파일이 남아 있으면 돌려준다. 아니면 기록을 지운다.
pub fn take_ready(current: &str) -> Option<Ready> {
    take_ready_in(&file(READY_FILE), &super::installer_dir(), current)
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

    // 시험용 폴더 두 개 (기록 파일 쪽, 설치 폴더 쪽). 실제 임시 설치 폴더·데이터 폴더는 건드리지 않는다.
    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("mln-pending-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (data, inst) = (base.join("data"), base.join("installer"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&inst).unwrap();
        (data, inst)
    }

    fn write_ready(data: &Path, version: &str, file: &Path) -> PathBuf {
        let f = data.join(READY_FILE);
        let j = serde_json::json!({ "version": version, "file": file.to_string_lossy(), "sha512": "ab", "sig": "cd" });
        std::fs::write(&f, serde_json::to_vec(&j).unwrap()).unwrap();
        f
    }

    // 기록에 적힌 경로가 설치 폴더 밖(또는 아무 데나)을 가리켜도 지우지 않는다
    #[test]
    fn ready_file_path_is_never_trusted() {
        let (data, inst) = dirs("clear");
        let canary = data.join("canary.txt");
        std::fs::write(&canary, b"x").unwrap();
        let outside_dir = canary.parent().unwrap().to_path_buf();
        // 1) 버전은 정상, 파일 칸만 남의 파일: 남의 파일은 그대로, 정해 둔 자리의 설치 파일만 지워진다
        let real = inst.join("MyLauncher-Web-Tauri-Setup-9.9.9.exe");
        std::fs::write(&real, b"setup").unwrap();
        let rf = write_ready(&data, "9.9.9", &canary);
        assert_eq!(read_ready_in(&rf, &inst).unwrap().file, real.to_string_lossy());
        clear_ready_in(&rf, &inst);
        assert!(canary.exists(), "기록의 경로가 지워짐");
        assert!(!real.exists() && !rf.exists());
        // 2) 버전 칸에 경로 조각: 아무것도 지우지 않고 기록만 지운다
        for bad in ["..\\..\\canary", "../canary.txt", "9.9.9\\..\\x", "", "C:\\Windows", "1.2.3-../x"] {
            let rf = write_ready(&data, bad, &canary);
            assert!(read_ready_in(&rf, &inst).is_none(), "{bad}");
            clear_ready_in(&rf, &inst);
            assert!(canary.exists() && outside_dir.is_dir(), "{bad}");
            assert!(!rf.exists(), "{bad}");
        }
        // 3) 설치 폴더 안의 다른 파일도 이름이 맞지 않으면 건드리지 않는다
        let other = inst.join("keep.txt");
        std::fs::write(&other, b"x").unwrap();
        let rf = write_ready(&data, "9.9.9", &other);
        clear_ready_in(&rf, &inst);
        assert!(other.exists());
        let _ = std::fs::remove_dir_all(data.parent().unwrap());
    }

    #[test]
    fn take_ready_uses_the_rebuilt_path() {
        let (data, inst) = dirs("take");
        let real = inst.join("MyLauncher-Web-Tauri-Setup-9.9.9.exe");
        std::fs::write(&real, b"setup").unwrap();
        let other = data.join("elsewhere.exe");
        std::fs::write(&other, b"x").unwrap();
        // 기록은 다른 곳을 가리키지만, 돌려주는 경로는 정해 둔 자리다
        let rf = write_ready(&data, "9.9.9", &other);
        let r = take_ready_in(&rf, &inst, "1.0.0").expect("받아 둔 업데이트");
        assert_eq!(r.file, real.to_string_lossy());
        assert!(rf.exists() && real.exists());
        // 지금 버전과 같거나 낮으면 버리고 정해 둔 자리의 파일도 지운다 (남의 파일은 그대로)
        assert!(take_ready_in(&rf, &inst, "9.9.9").is_none());
        assert!(!rf.exists() && !real.exists() && other.exists());
        // 설치 파일이 없으면 버린다
        let rf = write_ready(&data, "9.9.9", &other);
        assert!(take_ready_in(&rf, &inst, "1.0.0").is_none());
        assert!(!rf.exists());
        let _ = std::fs::remove_dir_all(data.parent().unwrap());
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
