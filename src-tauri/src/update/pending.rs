// 업데이트 뒷일 세 가지를 파일로 기억해 둔다 (런처를 껐다 켜도 남아야 해서).
//
// 1) 받아 둔 업데이트 (update-ready.json): 런처를 쓰는 동안 뒤에서 새 버전을 받아 두고, 다음에 켤 때 바로 설치한다.
//    켤 때는 인터넷 없이도 확인할 수 있게 서명을 같이 적어 두고, 설치 직전에 파일 지문과 서명을 다시 확인한다.
//
// 2) 되돌리기 (update-pending.json): 설치를 시작할 때 "어느 버전에서 어느 버전으로"를 적어 둔다.
//    새 버전이 화면까지 정상으로 뜨면(main-ready) 지운다. 새 버전이 두 번 연속 화면을 띄우지 못했으면
//    다음에 켤 때 "이전 버전으로 되돌릴까요?"를 묻고, 되돌리면 그 버전은 자동 업데이트에서 건너뛴다 (update-blocked.json).
//
// 3) 설치 실패 횟수 (update-failed.json): 설치를 시작했는데 옛 버전이 다시 켜졌으면 그 버전의 실패로 센다.
//    같은 버전이 두 번 실패하면 켤 때 자동으로 설치하지 않는다 (켤 때마다 되풀이되지 않게). 사용자가 직접 설치할 수는 있다.
use crate::core::{jsonfile, paths, version::compare_versions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const READY_FILE: &str = "update-ready.json";
const PENDING_FILE: &str = "update-pending.json";
const BLOCKED_FILE: &str = "update-blocked.json";
const FAILED_FILE: &str = "update-failed.json";
pub const FAILED_STARTS_BEFORE_ROLLBACK: u32 = 2;
const FAILED_INSTALLS_BEFORE_HOLD: u32 = 2;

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
    ok.filter(|r| !is_held_in(&ready_file.with_file_name(FAILED_FILE), &r.version))
}

// 받아 둔 업데이트가 지금 버전보다 새롭고 파일이 남아 있으면 돌려준다. 아니면 기록을 지운다.
// 설치가 거듭 실패한 버전이면 돌려주지 않되 기록은 남긴다 (사용자가 직접 설치할 때 다시 받지 않게).
pub fn take_ready(current: &str) -> Option<Ready> {
    take_ready_in(&file(READY_FILE), &super::installer_dir(), current)
}

fn mark_installing_in(dir: &Path, from: &str, to: &str) {
    let _ = jsonfile::write_json(&dir.join(PENDING_FILE), &Pending { from: from.into(), to: to.into(), failed_starts: 0 }, true);
}

pub fn mark_installing(from: &str, to: &str) {
    mark_installing_in(&paths::user_data(), from, to);
}

// 설치 기록을 지운다 (더 지켜볼 것이 없을 때).
pub fn mark_healthy() {
    let _ = std::fs::remove_file(file(PENDING_FILE));
}

// 화면이 정상으로 떴다: 방금 업데이트는 성공한 것으로 본다.
// 설치하는 도중에 옛 버전을 다시 켠 것이면 기록을 남긴다 (설치가 끝난 뒤 다음에 켤 때 판단한다).
fn mark_screen_ready_in(dir: &Path, current: &str) {
    let pending = dir.join(PENDING_FILE);
    if jsonfile::read_json::<Pending>(&pending).is_ok_and(|p| p.to != current) {
        return;
    }
    let _ = std::fs::remove_file(pending);
}

pub fn mark_screen_ready() {
    mark_screen_ready_in(&paths::user_data(), paths::app_version());
}

// 켤 때 판단한다. 무엇을 할지만 정하고(순수 함수), 파일 쓰기는 startup_check가 한다.
#[derive(Debug, PartialEq)]
pub enum Startup {
    Nothing,                // 기록이 없거나 볼 것이 없다 (기록을 지운다)
    InstallFailed(Pending), // 새 버전을 설치했는데 옛 버전이 다시 켜졌다: 그 버전의 실패로 세고 기록을 지운다
    StillInstalling,        // 설치 프로그램이 아직 돌고 있는데 옛 버전을 켰다: 아직 모르니 기록을 그대로 둔다
    Watching(Pending),      // 새 버전 첫 실행들: 실패 횟수를 올려 적어 둔다
    OfferRollback(Pending), // 새 버전이 연속으로 화면을 띄우지 못했다
}

// installing: 기록에 적힌 버전의 설치 프로그램이 지금 돌고 있는가
pub fn decide(p: Option<Pending>, current: &str, installing: bool) -> Startup {
    let Some(p) = p else { return Startup::Nothing };
    if p.to != current && installing {
        return Startup::StillInstalling;
    }
    // 낮은 버전으로 내리기(되돌리기·버전 골라 설치)는 자동으로 하지 않으니 실패를 세지 않는다
    if p.from == current && compare_versions(&p.to, current).is_gt() {
        return Startup::InstallFailed(p);
    }
    if p.to != current || p.from == p.to || p.from.is_empty() {
        return Startup::Nothing;
    }
    if p.failed_starts >= FAILED_STARTS_BEFORE_ROLLBACK {
        return Startup::OfferRollback(p);
    }
    Startup::Watching(Pending { failed_starts: p.failed_starts + 1, ..p })
}

fn startup_check_in(dir: &Path, current: &str, installer_running: impl Fn(&str) -> bool) -> Startup {
    let pending = dir.join(PENDING_FILE);
    let p: Option<Pending> = jsonfile::read_json(&pending).ok();
    let installing = p.as_ref().is_some_and(|p| p.to != current && installer_running(&p.to));
    let d = decide(p, current, installing);
    let failed_now = if let Startup::InstallFailed(p) = &d { Some(p.to.as_str()) } else { None };
    update_failures(&dir.join(FAILED_FILE), current, failed_now);
    match &d {
        // 실패를 센 뒤 바로 지운다 (한 번 실패한 것을 다음에 켤 때 또 세지 않게)
        Startup::Nothing | Startup::InstallFailed(_) => {
            let _ = std::fs::remove_file(&pending);
        }
        Startup::Watching(p) => {
            let _ = jsonfile::write_json(&pending, p, true);
        }
        Startup::OfferRollback(_) | Startup::StillInstalling => {}
    }
    d
}

pub fn startup_check(current: &str) -> Startup {
    startup_check_in(&paths::user_data(), current, super::installer_running)
}

// 버전마다 설치에 실패한 횟수. 파일이 없거나 깨졌으면 빈 것으로 본다 (켜는 것을 막지 않는다).
type Failures = BTreeMap<String, u32>;

fn read_failures(failed_file: &Path) -> Failures {
    jsonfile::read_json(failed_file).unwrap_or_default()
}

// 방금 실패한 버전이 있으면 하나 올리고, 지금 버전까지는(설치에 성공했거나 지난 버전) 지운다.
fn next_failures(mut all: Failures, current: &str, failed_now: Option<&str>) -> Failures {
    if let Some(v) = failed_now {
        let n = all.entry(v.to_string()).or_default();
        *n = n.saturating_add(1);
    }
    all.retain(|v, _| compare_versions(v, current).is_gt());
    all
}

fn update_failures(failed_file: &Path, current: &str, failed_now: Option<&str>) {
    let old = read_failures(failed_file);
    let new = next_failures(old.clone(), current, failed_now);
    if new != old {
        let _ = jsonfile::write_json(failed_file, &new, true);
    }
}

fn is_held_in(failed_file: &Path, version: &str) -> bool {
    read_failures(failed_file).get(version).is_some_and(|n| *n >= FAILED_INSTALLS_BEFORE_HOLD)
}

// 설치가 거듭 실패해서 켤 때 자동으로 설치하지 않는 버전인가. 더 새로운 버전은 따로 센다.
pub fn is_held(version: &str) -> bool {
    is_held_in(&file(FAILED_FILE), version)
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

    // 설치 프로그램이 새 버전을 깔지 못하고 옛 버전이 다시 켜지는 일이 되풀이돼도, 켤 때 자동 설치는 두 번까지만 한다
    #[test]
    fn failed_install_is_not_retried_forever() {
        let (data, inst) = dirs("loop");
        let setup = inst.join("MyLauncher-Web-Tauri-Setup-1.1.0.exe");
        std::fs::write(&setup, b"setup").unwrap();
        let mut installs = 0;
        for _ in 0..6 {
            startup_check_in(&data, "1.0.0", |_| false);
            let rf = write_ready(&data, "1.1.0", &setup); // 지난번에 받아 둔 새 버전이 있다
            if take_ready_in(&rf, &inst, "1.0.0").is_some() {
                installs += 1;
                mark_installing_in(&data, "1.0.0", "1.1.0"); // 설치를 시작했지만 적용되지 않는다
            }
        }
        assert_eq!(installs, 2, "켤 때마다 같은 버전을 다시 설치함");
        assert!(is_held_in(&data.join(FAILED_FILE), "1.1.0"));
        // 받아 둔 파일과 기록은 남는다 (직접 설치할 때 쓴다)
        assert!(setup.exists() && data.join(READY_FILE).exists());
        // 더 새로운 버전은 막지 않는다
        let newer = inst.join("MyLauncher-Web-Tauri-Setup-1.2.0.exe");
        std::fs::write(&newer, b"setup").unwrap();
        let rf = write_ready(&data, "1.2.0", &newer);
        assert_eq!(take_ready_in(&rf, &inst, "1.0.0").unwrap().version, "1.2.0");
        // 직접 설치해서 성공하면(새 버전이 켜지면) 횟수를 지우고, 되돌리기 지켜보기는 그대로 한다
        mark_installing_in(&data, "1.0.0", "1.1.0");
        assert!(matches!(startup_check_in(&data, "1.1.0", |_| false), Startup::Watching(_)));
        assert!(read_failures(&data.join(FAILED_FILE)).is_empty());
        let _ = std::fs::remove_dir_all(data.parent().unwrap());
    }

    // 한 번 실패한 것은 한 번만 센다. 설치 프로그램이 아직 돌고 있으면 세지 않고 기다렸다가 다음에 켤 때 센다.
    #[test]
    fn one_failed_install_is_counted_once() {
        let (data, _) = dirs("once");
        let failed = data.join(FAILED_FILE);
        let count = || read_failures(&failed).get("1.1.0").copied().unwrap_or(0);
        mark_installing_in(&data, "1.0.0", "1.1.0");
        for _ in 0..2 {
            // 설치하는 도중에 옛 버전을 다시 켜서 화면까지 떴다
            assert_eq!(startup_check_in(&data, "1.0.0", |v| v == "1.1.0"), Startup::StillInstalling);
            mark_screen_ready_in(&data, "1.0.0");
            assert_eq!(count(), 0);
            assert!(data.join(PENDING_FILE).exists());
        }
        assert!(matches!(startup_check_in(&data, "1.0.0", |_| false), Startup::InstallFailed(_)));
        assert_eq!(count(), 1);
        // 설치 없이 몇 번 더 켜도 늘지 않는다
        for _ in 0..3 {
            assert_eq!(startup_check_in(&data, "1.0.0", |_| false), Startup::Nothing);
            assert_eq!(count(), 1);
        }
        assert!(!is_held_in(&failed, "1.1.0"));
        // 새 버전이 화면까지 뜨면 설치 기록을 지운다
        mark_installing_in(&data, "1.0.0", "1.1.0");
        startup_check_in(&data, "1.1.0", |_| false);
        mark_screen_ready_in(&data, "1.1.0");
        assert!(!data.join(PENDING_FILE).exists());
        let _ = std::fs::remove_dir_all(data.parent().unwrap());
    }

    // 예전 기록·깨진 파일·없는 파일이 있어도 켜는 것을 막지 않는다
    #[test]
    fn old_or_broken_records_are_harmless() {
        let (data, _) = dirs("broken");
        let failed = data.join(FAILED_FILE);
        assert_eq!(startup_check_in(&data, "1.0.0", |_| false), Startup::Nothing);
        assert!(!failed.exists() && !is_held_in(&failed, "1.1.0"));
        for bad in ["", "{", "[1]", r#"{"1.1.0":"둘"}"#, r#"{"1.1.0":-1}"#] {
            std::fs::write(&failed, bad).unwrap();
            assert!(!is_held_in(&failed, "1.1.0"), "{bad}");
            // failed_starts가 없는 기록도 읽는다. 깨진 횟수 파일은 새로 센다
            std::fs::write(data.join(PENDING_FILE), r#"{"from":"1.0.0","to":"1.1.0"}"#).unwrap();
            assert!(matches!(startup_check_in(&data, "1.0.0", |_| false), Startup::InstallFailed(_)), "{bad}");
            assert_eq!(read_failures(&failed).get("1.1.0"), Some(&1), "{bad}");
        }
        std::fs::write(data.join(PENDING_FILE), "{").unwrap();
        assert_eq!(startup_check_in(&data, "1.0.0", |_| false), Startup::Nothing);
        assert!(!data.join(PENDING_FILE).exists());
        let _ = std::fs::remove_dir_all(data.parent().unwrap());
    }

    #[test]
    fn failure_counts_are_per_version() {
        let all = |v: &[(&str, u32)]| v.iter().map(|(k, n)| (k.to_string(), *n)).collect::<Failures>();
        assert_eq!(next_failures(all(&[]), "1.0.0", Some("1.1.0")), all(&[("1.1.0", 1)]));
        assert_eq!(next_failures(all(&[("1.1.0", 2)]), "1.0.0", Some("1.2.0")), all(&[("1.1.0", 2), ("1.2.0", 1)]));
        // 지금 버전까지는 지운다 (설치에 성공했거나 지난 버전)
        assert_eq!(next_failures(all(&[("1.1.0", 2), ("1.2.0", 1)]), "1.1.0", None), all(&[("1.2.0", 1)]));
        assert_eq!(next_failures(all(&[("1.1.0", u32::MAX)]), "1.0.0", Some("1.1.0")), all(&[("1.1.0", u32::MAX)]));
    }

    #[test]
    fn install_failure_decision() {
        // 새 버전을 설치했는데 옛 버전이 다시 켜졌다
        assert!(matches!(decide(p("1.0.0", "1.1.0", 0), "1.0.0", false), Startup::InstallFailed(_)));
        // 설치 프로그램이 아직 돌고 있으면 기다린다. 새 버전이 이미 켜졌으면 평소처럼 지켜본다
        assert_eq!(decide(p("1.0.0", "1.1.0", 0), "1.0.0", true), Startup::StillInstalling);
        assert!(matches!(decide(p("1.0.0", "1.1.0", 0), "1.1.0", true), Startup::Watching(_)));
        // 낮은 버전으로 내리기(되돌리기·버전 골라 설치)가 안 된 것, 그사이 다른 버전을 깐 것은 세지 않는다
        assert_eq!(decide(p("1.1.0", "1.0.0", 0), "1.1.0", false), Startup::Nothing);
        assert_eq!(decide(p("1.0.0", "1.1.0", 0), "1.2.0", false), Startup::Nothing);
        assert_eq!(decide(p("", "1.1.0", 0), "1.0.0", false), Startup::Nothing);
    }

    #[test]
    fn rollback_decision() {
        assert_eq!(decide(None, "1.1.0", false), Startup::Nothing);
        // 새 버전 첫 실행: 지켜보기 시작
        assert_eq!(decide(p("1.0.0", "1.1.0", 0), "1.1.0", false), Startup::Watching(Pending { from: "1.0.0".into(), to: "1.1.0".into(), failed_starts: 1 }));
        assert_eq!(decide(p("1.0.0", "1.1.0", 1), "1.1.0", false), Startup::Watching(Pending { from: "1.0.0".into(), to: "1.1.0".into(), failed_starts: 2 }));
        // 두 번 연속 화면을 못 띄웠으면 되돌리기를 묻는다
        assert!(matches!(decide(p("1.0.0", "1.1.0", 2), "1.1.0", false), Startup::OfferRollback(_)));
        assert_eq!(decide(p("", "1.1.0", 5), "1.1.0", false), Startup::Nothing);
        assert_eq!(decide(p("1.1.0", "1.1.0", 5), "1.1.0", false), Startup::Nothing);
    }
}
