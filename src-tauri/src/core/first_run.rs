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

static MODE: Mutex<&'static str> = Mutex::new("none");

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
    jsonfile::write_json(&user_data.join(FILE), &json!({ "pending": mode }), true).err()
}

pub fn mode() -> &'static str {
    *MODE.lock().unwrap()
}

// 설정 화면을 끝냈다 (건너뛰기 포함). 다음부터는 보여 주지 않는다.
pub fn finish() -> Result<(), String> {
    *MODE.lock().unwrap() = "none";
    jsonfile::write_json(&paths::user_data().join(FILE), &json!({ "pending": "none" }), true)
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
    fn record_wins_over_files() {
        // 처음 켠 사람이 설정 도중 껐다: 설정 파일이 생겼어도 다시 세 단계를 본다
        let d = temp("record");
        std::fs::write(d.join("launcher-settings.json"), "{}").unwrap();
        std::fs::write(d.join(FILE), r#"{"pending":"full"}"#).unwrap();
        assert_eq!(decide(&d), "full");
        std::fs::write(d.join(FILE), r#"{"pending":"none"}"#).unwrap();
        assert_eq!(decide(&d), "none");
        // 이상한 기록은 무시하고 파일을 본다
        std::fs::write(d.join(FILE), r#"{"pending":"???"}"#).unwrap();
        assert_eq!(decide(&d), "look");
        let _ = std::fs::remove_dir_all(&d);
    }
}
