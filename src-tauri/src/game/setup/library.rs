// 게임·Java가 놓일 폴더를 정한다 (기존 game/paths.js + library-location.js). 기존 런처와 같은 규칙·같은 기록 파일을 쓴다.
//  - 기본 위치: %LOCALAPPDATA%\MyLauncher-Web (시험용 데이터 폴더를 쓰면 그 안의 library 폴더)
//  - 데이터 폴더의 library-location.json에 위치를 기록한다. 기록이 있으면 그것을 쓴다.
//  - 기록이 없고 옛 위치(데이터 폴더)에 game·runtime이 있으면 새 위치로 한 번 옮긴다. 실패하면 되돌리고 옛 위치를 쓴다.
use crate::core::{jsonfile, paths};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const RECORD_NAME: &str = "library-location.json";
const FOLDERS: [&str; 3] = ["runtime", "meta", "instances"]; // 옮길 순서: 덜 중요한 runtime을 먼저
const REGISTRY_KEY: &str = r"HKCU\Software\MyLauncher-Web"; // 제거 프로그램이 같은 이름으로 읽는다
const REGISTRY_VALUE: &str = "LibraryRoot";

static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

pub struct Resolved {
    pub root: PathBuf,
    pub migrated: bool,
    pub note: Option<String>,
    pub missing: bool,
}

// 기록 파일을 읽은 결과: 위치를 찾음 / 기록이 처음부터 없음 / 있어야 하는데 못 읽음(깨짐·잠김·모양이 이상함)
#[derive(Debug, PartialEq)]
pub enum Recorded {
    Found(PathBuf),
    NoRecord,
    Unreadable(String),
}

pub fn read_record_status(user_data: &Path) -> Recorded {
    let file = user_data.join(RECORD_NAME);
    match jsonfile::read_json_protected_status(&file) {
        jsonfile::Protected::Ok(v) => match v["root"].as_str().map(PathBuf::from).filter(|p| p.is_absolute()) {
            Some(p) => Recorded::Found(p),
            None => Recorded::Unreadable("위치 값이 올바르지 않아요".into()),
        },
        // 깨져서 .bak도 없으면 읽기 도구가 깨진 파일을 .broken으로 옮겨 "없음"으로 돌려준다. 그것은 처음부터 없는 것과 다르다.
        jsonfile::Protected::Missing if broken_copy(&file).exists() => Recorded::Unreadable(format!("깨진 기록은 {RECORD_NAME}.broken에 보관했어요")),
        jsonfile::Protected::Missing => Recorded::NoRecord,
        jsonfile::Protected::Unreadable => Recorded::Unreadable("파일을 읽지 못했어요(다른 프로그램이 쓰는 중일 수 있어요)".into()),
    }
}

fn broken_copy(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".broken");
    PathBuf::from(s)
}

#[cfg(test)]
pub fn read_record(user_data: &Path) -> Option<PathBuf> {
    match read_record_status(user_data) {
        Recorded::Found(p) => Some(p),
        _ => None,
    }
}

// 바로 전 기록을 .bak로 남기며 쓴다
pub fn write_record(user_data: &Path, root: &Path) -> Result<(), String> {
    jsonfile::write_json_protected(&user_data.join(RECORD_NAME), &json!({ "root": root.to_string_lossy() }), true)
}

pub fn resolve(user_data: &Path, new_root: &Path) -> Resolved {
    let olds: Vec<(PathBuf, PathBuf)> = FOLDERS.iter().map(|n| (user_data.join(n), new_root.join(n))).filter(|(f, _)| f.exists()).collect();
    match read_record_status(user_data) {
        Recorded::Found(recorded) => {
            let missing = !recorded.exists();
            return Resolved { root: recorded, migrated: false, note: None, missing };
        }
        // 기록이 있어야 하는데 못 읽었다: 기본 위치로 새로 적거나 옛 폴더를 옮기면 원래 위치를 잊어버린다. 아무것도 쓰지 않고 이번에만 임시로 쓴다.
        Recorded::Unreadable(why) => {
            let root = if olds.is_empty() { new_root } else { user_data };
            let note = format!("게임 폴더 위치 기록({RECORD_NAME})을 읽지 못해서 이번에만 {}을(를) 임시로 써요. 기록은 건드리지 않았어요. 인스턴스가 안 보이면 이 기록을 고치거나 설정에서 위치를 다시 골라 주세요. ({why})", root.display());
            return Resolved { root: root.into(), migrated: false, note: Some(note), missing: false };
        }
        Recorded::NoRecord => {}
    }
    if olds.is_empty() {
        return match std::fs::create_dir_all(new_root).map_err(|e| e.to_string()).and_then(|_| write_record(user_data, new_root)) {
            Ok(()) => Resolved { root: new_root.into(), migrated: false, note: None, missing: false },
            Err(e) => Resolved { root: user_data.into(), migrated: false, note: Some(format!("새 폴더를 만들지 못해 옛 위치를 써요: {e}")), missing: false },
        };
    }
    if let Some((_, to)) = olds.iter().find(|(_, to)| to.exists()) {
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        return Resolved { root: user_data.into(), migrated: false, note: Some(format!("새 위치에 이미 {name} 폴더가 있어 옮기지 않았어요.")), missing: false };
    }
    let mut done: Vec<&(PathBuf, PathBuf)> = vec![];
    let result = (|| -> Result<(), String> {
        std::fs::create_dir_all(new_root).map_err(|e| e.to_string())?;
        for f in &olds {
            std::fs::rename(&f.0, &f.1).map_err(|e| e.to_string())?;
            done.push(f);
        }
        write_record(user_data, new_root)
    })();
    match result {
        Ok(()) => Resolved { root: new_root.into(), migrated: true, note: None, missing: false },
        Err(e) => {
            let mut stuck = vec![];
            for f in done.iter().rev() {
                if std::fs::rename(&f.1, &f.0).is_err() {
                    stuck.push(f.1.to_string_lossy().to_string());
                }
            }
            let tail = if stuck.is_empty() { String::new() } else { format!(" (되돌리지 못한 폴더: {})", stuck.join(", ")) };
            Resolved { root: user_data.into(), migrated: false, note: Some(format!("파일을 옮기지 못해 옛 위치를 써요: {e}{tail}")), missing: false }
        }
    }
}

pub fn default_new_root() -> PathBuf {
    if paths::is_custom_user_data() {
        return paths::user_data().join("library"); // 시험 중에는 실제 게임 폴더를 건드리지 않는다
    }
    match std::env::var_os("LOCALAPPDATA") {
        Some(l) => PathBuf::from(l).join(paths::APP_NAME),
        None => paths::user_data(),
    }
}

// 켤 때 한 번 정한다. 안내할 내용이 있으면 돌려준다 (오류 기록에 남긴다).
pub fn init() -> Vec<String> {
    let user_data = paths::user_data();
    let r = resolve(&user_data, &default_new_root());
    let mut notes = vec![];
    if let Some(n) = r.note {
        notes.push(n);
    }
    if r.missing {
        notes.push(format!("기록된 게임 폴더가 없어요: {}", r.root.display()));
    }
    let _ = r.migrated;
    record_for_uninstaller(&r.root);
    *ROOT.lock().unwrap() = Some(r.root);
    notes
}

// 제거 프로그램(NSIS)이 위치를 알 수 있게 레지스트리에도 적는다. 배포판이고 시험용 데이터 폴더가 아닐 때만.
fn record_for_uninstaller(root: &Path) {
    if cfg!(debug_assertions) || paths::is_custom_user_data() {
        return;
    }
    use crate::core::system::HiddenWindow;
    let reg = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("reg.exe");
    let _ = std::process::Command::new(reg).args(["add", REGISTRY_KEY, "/v", REGISTRY_VALUE, "/t", "REG_SZ", "/d"]).arg(root).arg("/f").creation_flags_hidden().spawn();
}

pub fn root() -> PathBuf {
    ROOT.lock().unwrap().clone().unwrap_or_else(paths::user_data)
}

// 사용자가 고른 새 위치로 바꾼다 (파일을 다 옮긴 뒤에 부른다).
pub fn set_root(new_root: &Path) -> Result<(), String> {
    write_record(&paths::user_data(), new_root)?;
    *ROOT.lock().unwrap() = Some(new_root.to_path_buf());
    record_for_uninstaller(new_root);
    Ok(())
}

// 폴더 모양:
//   <root>/meta       게임 본체(versions)·라이브러리(libraries)·에셋(assets). 모든 인스턴스가 같이 쓴다.
//   <root>/instances  인스턴스마다 폴더 하나 (mods, config, saves, screenshots ...). 마인크래프트의 "게임 폴더"가 된다.
//   <root>/runtime    런처 전용 Java (필요한 종류마다 폴더 하나)
pub fn meta_dir() -> PathBuf {
    root().join("meta")
}
// 시험 전용: 게임 폴더를 정한다 (기록 파일은 쓰지 않는다)
#[cfg(test)]
pub fn set_root_for_test(root: &Path) {
    *ROOT.lock().unwrap() = Some(root.to_path_buf());
}

pub fn instances_dir() -> PathBuf {
    root().join("instances")
}
// 지금 고른 인스턴스의 게임 폴더. 모드·스크린샷·백업 같은 기존 기능은 모두 이 폴더를 본다.
pub fn game_dir() -> PathBuf {
    crate::game::instance::active_dir()
}
pub fn runtime_dir(target: &str) -> PathBuf {
    root().join("runtime").join(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-lib-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn fresh_install_records_new_root() {
        let d = tmp("fresh");
        let (ud, nr) = (d.join("ud"), d.join("new"));
        std::fs::create_dir_all(&ud).unwrap();
        let r = resolve(&ud, &nr);
        assert_eq!(r.root, nr);
        assert_eq!(read_record(&ud).unwrap(), nr);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn migrates_old_folders() {
        let d = tmp("mig");
        let (ud, nr) = (d.join("ud"), d.join("new"));
        std::fs::create_dir_all(ud.join("instances").join("mods")).unwrap();
        let r = resolve(&ud, &nr);
        assert!(r.migrated);
        assert!(nr.join("instances").join("mods").exists());
        assert!(!ud.join("instances").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // A4: 기록이 깨져 못 읽으면 기본 위치로 새로 적지도, 옛 폴더를 옮기지도 않는다. 깨진 기록은 .broken으로 남는다.
    #[test]
    fn broken_record_is_not_overwritten_or_migrated() {
        let d = tmp("brk");
        let (ud, nr) = (d.join("ud"), d.join("new"));
        std::fs::create_dir_all(ud.join("instances").join("mods")).unwrap();
        std::fs::write(ud.join(RECORD_NAME), "{\"root\": ").unwrap();
        let r = resolve(&ud, &nr);
        assert!(!r.migrated && r.note.is_some());
        assert_eq!(r.root, ud); // 옛 폴더가 있으니 그 자리를 그대로 쓴다
        assert!(ud.join("instances").join("mods").exists() && !nr.exists());
        assert!(!ud.join(RECORD_NAME).exists() && ud.join(format!("{RECORD_NAME}.broken")).exists());
        // 다음에 켜도 새 기록을 적지 않는다
        let r = resolve(&ud, &nr);
        assert!(r.note.is_some() && !ud.join(RECORD_NAME).exists() && !nr.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 바로 전 저장본(.bak)이 있으면 깨진 기록은 거기서 되살아난다
    #[test]
    fn broken_record_comes_back_from_bak() {
        let d = tmp("bak");
        let (ud, nr, moved) = (d.join("ud"), d.join("new"), d.join("moved"));
        std::fs::create_dir_all(&ud).unwrap();
        write_record(&ud, &moved).unwrap();
        write_record(&ud, &moved).unwrap(); // 두 번째 저장에서 .bak가 생긴다
        std::fs::write(ud.join(RECORD_NAME), "garbage").unwrap();
        let r = resolve(&ud, &nr);
        assert_eq!(r.root, moved);
        assert!(r.note.is_none() && !nr.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 못 읽을 뿐(입출력 오류)이어도 마찬가지: 기본 위치로 덮어쓰지 않는다
    #[test]
    fn unreadable_record_is_left_alone() {
        let d = tmp("unr");
        let (ud, nr) = (d.join("ud"), d.join("new"));
        std::fs::create_dir_all(ud.join(RECORD_NAME)).unwrap(); // 파일 자리에 폴더: 읽기 오류
        let r = resolve(&ud, &nr);
        assert!(r.note.is_some() && !r.migrated && !nr.exists());
        assert!(ud.join(RECORD_NAME).is_dir());
        // 위치 값이 올바르지 않은 기록도 새로 쓰지 않는다
        std::fs::remove_dir_all(ud.join(RECORD_NAME)).unwrap();
        std::fs::write(ud.join(RECORD_NAME), "{\"root\":\"relative\"}").unwrap();
        let r = resolve(&ud, &nr);
        assert!(r.note.is_some() && std::fs::read_to_string(ud.join(RECORD_NAME)).unwrap().contains("relative"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn clash_keeps_old_root() {
        let d = tmp("clash");
        let (ud, nr) = (d.join("ud"), d.join("new"));
        std::fs::create_dir_all(ud.join("instances")).unwrap();
        std::fs::create_dir_all(nr.join("instances")).unwrap();
        let r = resolve(&ud, &nr);
        assert_eq!(r.root, ud);
        assert!(r.note.is_some());
        let _ = std::fs::remove_dir_all(d);
    }
}
