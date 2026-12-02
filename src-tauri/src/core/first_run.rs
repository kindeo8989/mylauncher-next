// 처음 켤 때 설정 화면(외관 → 게임 폴더 → 계정)을 보여 줄지 정한다.
//  - 처음 쓰는 사람: 세 단계 모두 ("full")
//  - 1.x나 2.0에서 업데이트한 사람: 외관만 ("look"). 게임 폴더·계정은 이미 있다.
//  - 한 번 끝냈으면: 보여 주지 않는다 ("none")
// 판단은 켤 때 다른 파일이 생기기 전에 한 번 하고 first-run.json에 적어 둔다.
// 그래서 설정 도중에 런처를 꺼도 다음에 켤 때 같은 단계가 다시 나온다.
use super::{jsonfile, paths};
use serde_json::json;
use std::path::Path;
use std::sync::Mutex;

const FILE: &str = "first-run.json";
// 이 중 하나라도 있으면 예전부터 쓰던 사람이다 (1.x와 같은 파일 이름).
const EXISTING_MARKERS: [&str; 6] = ["launcher-settings.json", "account-tauri.bin", "account.bin", "library-location.json", "instances.json", "game"];

// 설정 화면 판. 끝낸 사람의 기록(rev)이 이보다 낮으면 한 번 더 보여 준다 ("look"). 2 = 2.2.1: 가져오기 단계를 모두에게 한 번 보이려고.
// 다시 보이고 싶은 일이 생기면 이 숫자를 올린다.
const WIZARD_REV: u64 = 2;

static MODE: Mutex<&'static str> = Mutex::new("none");

fn rev_in(user_data: &Path) -> u64 {
    jsonfile::read_json_value(&user_data.join(FILE)).and_then(|v| v["rev"].as_u64()).unwrap_or(0)
}

fn parse(v: Option<&str>) -> Option<&'static str> {
    match v {
        Some("full") => Some("full"),
        Some("look") => Some("look"),
        Some("none") => Some("none"),
        _ => None,
    }
}

// 기록이 있으면 그것을, 없으면 데이터 폴더를 보고 정한다.
pub fn decide(user_data: &Path) -> &'static str {
    if let Some(mode) = jsonfile::read_json_value(&user_data.join(FILE)).and_then(|v| parse(v["pending"].as_str())) {
        // 예전 판에서 끝낸 사람: 외관(+로그인 안 했으면 계정, 가져오기)을 한 번 더
        if mode == "none" && rev_in(user_data) < WIZARD_REV {
            return "look";
        }
        return mode;
    }
    if EXISTING_MARKERS.iter().any(|n| user_data.join(n).exists()) {
        "look"
    } else {
        "full"
    }
}

// main.rs가 켤 때 맨 먼저(게임 폴더·설정 파일을 만들기 전에) 부른다.
pub fn init() -> Option<String> {
    let user_data = paths::user_data();
    let mode = decide(&user_data);
    *MODE.lock().unwrap() = mode;
    write_state(&user_data, mode).err()
}

pub fn mode() -> &'static str {
    *MODE.lock().unwrap()
}

// 설정 화면을 끝냈다 (건너뛰기 포함). 다음부터는 보여 주지 않는다.
pub fn finish() -> Result<(), String> {
    *MODE.lock().unwrap() = "none";
    write_state(&paths::user_data(), "none")
}

// pending을 적는다. 이미 적힌 importAsked(다른 런처에서 가져오기를 물어봤는지)는 그대로 둔다.
fn write_state(user_data: &Path, pending: &str) -> Result<(), String> {
    let asked = import_asked_in(user_data);
    // 끝냈을 때만 이 판을 봤다고 적는다 (도중에 껐으면 다음에 다시)
    let rev = if pending == "none" { WIZARD_REV } else { rev_in(user_data) };
    jsonfile::write_json(&user_data.join(FILE), &json!({ "pending": pending, "importAsked": asked, "rev": rev }), true)
}

fn import_asked_in(user_data: &Path) -> bool {
    jsonfile::read_json_value(&user_data.join(FILE)).is_some_and(|v| v["importAsked"] == true)
}

// "다른 런처에서 가져오기"를 한 번 물어봤다고 적는다
pub fn mark_import_asked() -> Result<(), String> {
    let user_data = paths::user_data();
    let pending = jsonfile::read_json_value(&user_data.join(FILE)).and_then(|v| v["pending"].as_str().and_then(|p| parse(Some(p)))).unwrap_or("none");
    jsonfile::write_json(&user_data.join(FILE), &json!({ "pending": pending, "importAsked": true, "rev": rev_in(&user_data) }), true)
}

// 이미 2.x를 쓰던 사람에게 홈에서 한 번만 물을지: 설정 화면이 없고, 물은 적이 없을 때
#[tauri::command]
pub fn import_ask_status() -> serde_json::Value {
    json!({ "ask": mode() == "none" && !import_asked_in(&paths::user_data()) })
}

#[tauri::command]
pub fn import_mark_asked() -> serde_json::Value {
    match mark_import_asked() {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 화면이 켤 때 묻는다: 설정 화면을 어떻게 보일지
#[tauri::command]
pub fn setup_status() -> serde_json::Value {
    json!({ "mode": mode() })
}

#[tauri::command]
pub fn setup_finish() -> serde_json::Value {
    match finish() {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mylauncher-first-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn new_user_sees_all_steps() {
        let d = temp("new");
        assert_eq!(decide(&d), "full");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn upgraded_user_sees_look_only() {
        for marker in ["launcher-settings.json", "account-tauri.bin", "library-location.json"] {
            let d = temp("old");
            std::fs::write(d.join(marker), "{}").unwrap();
            assert_eq!(decide(&d), "look", "{marker}");
            let _ = std::fs::remove_dir_all(&d);
        }
        let d = temp("old-game");
        std::fs::create_dir_all(d.join("game")).unwrap();
        assert_eq!(decide(&d), "look");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn import_asked_survives_state_writes() {
        let d = temp("asked");
        assert!(!import_asked_in(&d));
        std::fs::write(d.join(FILE), r#"{"pending":"none","importAsked":true}"#).unwrap();
        write_state(&d, "none").unwrap();
        assert!(import_asked_in(&d));
        assert_eq!(decide(&d), "none");
        // 안 물었으면 안 물은 채로
        std::fs::write(d.join(FILE), r#"{"pending":"full"}"#).unwrap();
        write_state(&d, "none").unwrap();
        assert!(!import_asked_in(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn finished_on_old_rev_sees_it_once_more() {
        let d = temp("rev");
        // 2.2.0까지: rev 없이 끝냈다 → 한 번 더
        std::fs::write(d.join(FILE), r#"{"pending":"none","importAsked":true}"#).unwrap();
        assert_eq!(decide(&d), "look");
        // 보여 주는 중(look)에는 rev를 올리지 않는다: 도중에 꺼도 다시 나온다
        write_state(&d, "look").unwrap();
        assert_eq!(decide(&d), "look");
        assert_eq!(rev_in(&d), 0);
        // 가져오기를 물었다고 적어도 rev는 그대로
        std::fs::write(d.join(FILE), r#"{"pending":"look","importAsked":false}"#).unwrap();
        // 끝내면 이 판을 본 것으로 적고, 다음부터는 안 보인다
        write_state(&d, "none").unwrap();
        assert_eq!(rev_in(&d), WIZARD_REV);
        assert_eq!(decide(&d), "none");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn record_wins_over_files() {
        // 처음 켠 사람이 설정 도중 껐다: 설정 파일이 생겼어도 다시 세 단계를 본다
        let d = temp("record");
        std::fs::write(d.join("launcher-settings.json"), "{}").unwrap();
        std::fs::write(d.join(FILE), r#"{"pending":"full"}"#).unwrap();
        assert_eq!(decide(&d), "full");
        std::fs::write(d.join(FILE), format!(r#"{{"pending":"none","rev":{WIZARD_REV}}}"#)).unwrap();
        assert_eq!(decide(&d), "none");
        // 이상한 기록은 무시하고 파일을 본다
        std::fs::write(d.join(FILE), r#"{"pending":"???"}"#).unwrap();
        assert_eq!(decide(&d), "look");
        let _ = std::fs::remove_dir_all(&d);
    }
}
