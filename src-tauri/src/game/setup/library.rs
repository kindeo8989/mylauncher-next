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

pub fn read_record(user_data: &Path) -> Option<PathBuf> {
    let v = jsonfile::read_json_value(&user_data.join(RECORD_NAME))?;
    let p = PathBuf::from(v["root"].as_str()?);
    p.is_absolute().then_some(p)
}

pub fn write_record(user_data: &Path, root: &Path) -> Result<(), String> {
    jsonfile::write_json(&user_data.join(RECORD_NAME), &json!({ "root": root.to_string_lossy() }), true)
}

pub fn resolve(user_data: &Path, new_root: &Path) -> Resolved {
    if let Some(recorded) = read_record(user_data) {
        let missing = !recorded.exists();
        return Resolved { root: recorded, migrated: false, note: None, missing };
    }
    let olds: Vec<(PathBuf, PathBuf)> = FOLDERS.iter().map(|n| (user_data.join(n), new_root.join(n))).filter(|(f, _)| f.exists()).collect();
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
