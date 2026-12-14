// 런처 게임 설정 (I): 키 배치·마우스·화면(FOV·GUI 크기)·언어·소리를 한 번 정해 두면, 인스턴스를 켤 때마다 그 인스턴스의 options.txt에 맞춰 넣는다.
//  - 저장: <데이터 폴더>\game-options.json { groups: {keys,mouse,view,lang,sound}, values: {키: 값}, style: modern|legacy, from, updated }
//  - 만들기: [인스턴스에서 가져오기] → 그 인스턴스의 options.txt에서 다섯 묶음의 줄을 읽는다. 화면에서 감도·FOV·언어는 바로 고칠 수 있다.
//  - 맞추기: 게임 시작 직전. 켜 둔 묶음의 저장된 키만 덮어쓰고 나머지 줄·순서는 그대로 (BOM·CRLF도 그대로). 없는 키는 끝에 더한다.
//  - 1.13부터 키 값 모양이 다르다(key.keyboard.space ↔ 옛 숫자 57): 모양이 다른 인스턴스에는 키 묶음을 맞추지 않는다.
//  - 그래픽 품질·시야 거리·전체 화면은 맞추지 않는다 (모드팩·PC마다 다르게 둬야 한다).
//  - 게임이 끝나면 그 인스턴스 값이 저장된 값과 다른지 보고, 다르면 화면이 [저장]을 묻는다 (자동으로 덮어쓰지 않는다).
use crate::core::{jsonfile, paths, version::compare_versions};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const GROUPS: [&str; 5] = ["keys", "mouse", "view", "lang", "sound"];
const MOUSE_KEYS: [&str; 3] = ["mouseSensitivity", "invertYMouse", "rawMouseInput"];
const VIEW_KEYS: [&str; 2] = ["fov", "guiScale"];
const MAX_VALUES: usize = 600;
const MAX_FILE: u64 = 512 * 1024;

fn file() -> PathBuf {
    paths::user_data().join("game-options.json")
}

// options.txt 키 → 묶음 (맞추지 않는 키는 None)
pub fn group_of(key: &str) -> Option<&'static str> {
    if key.starts_with("key_") {
        Some("keys")
    } else if MOUSE_KEYS.contains(&key) {
        Some("mouse")
    } else if VIEW_KEYS.contains(&key) {
        Some("view")
    } else if key == "lang" {
        Some("lang")
    } else if key.starts_with("soundCategory_") {
        Some("sound")
    } else {
        None
    }
}

// 키 이름·값으로 쓸 수 있는 글자인지 (줄바꿈·이상한 글자가 든 값은 넣지 않는다)
fn safe_key(k: &str) -> bool {
    k.len() <= 200 && !k.is_empty() && k.chars().all(|c| c.is_ascii_graphic() && c != ':')
}
fn safe_value(v: &str) -> bool {
    v.len() <= 200 && v.chars().all(|c| !c.is_control())
}

// 1.13부터 키 값이 "key.keyboard.space" 모양
pub fn style_for(mc: &str) -> &'static str {
    let plain = crate::re!(r"^\d+(\.\d+){1,3}$").is_match(mc);
    if plain && compare_versions(mc, "1.13") == std::cmp::Ordering::Less {
        "legacy"
    } else {
        "modern"
    }
}

fn style_of_values(values: &Map<String, Value>) -> Option<&'static str> {
    let keys: Vec<&str> = values.iter().filter(|(k, _)| k.starts_with("key_")).filter_map(|(_, v)| v.as_str()).collect();
    if keys.is_empty() {
        None
    } else if keys.iter().any(|v| v.starts_with("key.")) {
        Some("modern")
    } else {
        Some("legacy")
    }
}

// options.txt 글에서 다섯 묶음의 값만 꺼낸다
pub fn pick_values(text: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        if group_of(k).is_some() && safe_key(k) && safe_value(v) && out.len() < MAX_VALUES {
            out.insert(k.to_string(), Value::String(v.to_string()));
        }
    }
    out
}

pub fn load() -> Value {
    let v = jsonfile::read_json_value(&file()).unwrap_or(Value::Null);
    let values: Map<String, Value> = v["values"]
        .as_object()
        .map(|o| o.iter().filter(|(k, x)| group_of(k).is_some() && safe_key(k) && x.as_str().is_some_and(safe_value)).take(MAX_VALUES).map(|(k, x)| (k.clone(), x.clone())).collect())
        .unwrap_or_default();
    let groups: Map<String, Value> = GROUPS.iter().map(|g| (g.to_string(), Value::Bool(v["groups"][*g] != false))).collect();
    json!({
        "groups": groups,
        "values": values,
        "style": style_of_values(&values).unwrap_or("modern"),
        "from": v["from"].as_str().map(|s| s.chars().take(60).collect::<String>()),
        "updated": v["updated"].as_str(),
    })
}

fn save(v: &Value) -> Result<(), String> {
    jsonfile::write_json(&file(), v, false).map_err(|e| e.to_string())
}

// options.txt를 저장된 값에 맞춘다. 바꿀 것이 없으면 쓰지 않는다. 돌려주는 값: 바꾼 줄 수
pub fn merge(text: &str, want: &[(String, String)]) -> (String, usize) {
    let bom = text.starts_with('\u{feff}');
    let body = text.trim_start_matches('\u{feff}');
    let nl = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = body.lines().map(String::from).collect();
    let mut changed = 0;
    for (k, v) in want {
        let want_line = format!("{k}:{v}");
        match lines.iter().position(|l| l.split_once(':').is_some_and(|(lk, _)| lk == k)) {
            Some(i) if lines[i] == want_line => {}
            Some(i) => {
                lines[i] = want_line;
                changed += 1;
            }
            None => {
                lines.push(want_line);
                changed += 1;
            }
        }
    }
    let mut out = String::new();
    if bom {
        out.push('\u{feff}');
    }
    out.push_str(&lines.join(nl));
    out.push_str(nl);
    (out, changed)
}

// 이 인스턴스에 맞출 (키, 값). 켠 묶음만, 키 묶음은 모양이 같을 때만.
fn wanted(saved: &Value, mc: &str) -> Vec<(String, String)> {
    let same_style = saved["style"] == style_for(mc);
    saved["values"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let g = group_of(k)?;
            let on = saved["groups"][g] == true && (g != "keys" || same_style);
            if !on {
                return None;
            }
            Some((k.clone(), v.as_str()?.to_string()))
        })
        .collect()
}

// 게임 시작 직전 (game/session.rs). options.txt가 없으면 새로 만든다.
pub fn apply(game: &Path, mc: &str, log: &dyn Fn(&str)) {
    apply_with(&load(), game, mc, log)
}

fn apply_with(saved: &Value, game: &Path, mc: &str, log: &dyn Fn(&str)) {
    let want = wanted(saved, mc);
    if want.is_empty() {
        return;
    }
    let path = game.join("options.txt");
    let text = if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_FILE) { return } else { std::fs::read_to_string(&path).unwrap_or_default() };
    let (out, changed) = merge(&text, &want);
    if changed == 0 {
        return;
    }
    match std::fs::write(&path, out) {
        Ok(()) => log(&format!("런처 게임 설정(키 배치·감도 등)을 맞췄어요. ({changed}줄)")),
        Err(e) => log(&format!("런처 게임 설정을 맞추지 못했어요. ({e})")),
    }
}

// 게임이 끝난 뒤: 맞춘 값 중 게임 안에서 바뀐 것의 수 (game/watch.rs가 화면에 알린다)
pub fn changed_in_game(game: &Path, mc: &str) -> usize {
    changed_with(&load(), game, mc)
}

fn changed_with(saved: &Value, game: &Path, mc: &str) -> usize {
    let want = wanted(saved, mc);
    if want.is_empty() {
        return 0;
    }
    let now = pick_values(&std::fs::read_to_string(game.join("options.txt")).unwrap_or_default());
    want.iter().filter(|(k, v)| now.get(k).and_then(|x| x.as_str()).is_some_and(|x| x != v)).count()
}

fn now_iso() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn summary(v: &Value) -> Value {
    let values = v["values"].as_object().cloned().unwrap_or_default();
    let counts: Map<String, Value> = GROUPS.iter().map(|g| (g.to_string(), json!(values.keys().filter(|k| group_of(k) == Some(*g)).count()))).collect();
    let get = |k: &str| values.get(k).and_then(|x| x.as_str()).map(String::from);
    json!({
        "ok": true,
        "groups": v["groups"],
        "counts": counts,
        "style": v["style"],
        "from": v["from"],
        "updated": v["updated"],
        "sensitivity": get("mouseSensitivity").and_then(|s| s.parse::<f64>().ok()),
        "fov": get("fov").and_then(|s| s.parse::<f64>().ok()),
        "lang": get("lang"),
    })
}

// 돌려주는 값: { ok, groups:{묶음:켜짐}, counts:{묶음:값 수}, style, from, updated, sensitivity(0~1), fov(-1~1), lang }
#[tauri::command]
pub fn game_options_get() -> Value {
    summary(&load())
}

// 인스턴스의 options.txt에서 가져오기 (이미 저장된 다른 키는 지우고 새로)
#[tauri::command]
pub fn game_options_import(id: String) -> Value {
    let Some(inst) = crate::game::instance::read(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let path = crate::game::instance::dir_of(&inst.id).join("options.txt");
    if std::fs::metadata(&path).map(|m| m.len() > MAX_FILE).unwrap_or(true) {
        return json!({ "ok": false, "error": "이 인스턴스에는 아직 게임 설정이 없어요. 한 번 켠 뒤 가져와 주세요." });
    }
    let values = pick_values(&std::fs::read_to_string(&path).unwrap_or_default());
    if values.is_empty() {
        return json!({ "ok": false, "error": "가져올 설정을 찾지 못했어요." });
    }
    let mut v = load();
    v["values"] = Value::Object(values);
    v["style"] = json!(style_of_values(v["values"].as_object().unwrap()).unwrap_or(style_for(&inst.mc_version)));
    v["from"] = json!(inst.name);
    v["updated"] = json!(now_iso());
    match save(&v) {
        Ok(()) => summary(&load()),
        Err(e) => json!({ "ok": false, "error": format!("저장하지 못했어요. ({e})") }),
    }
}

// 화면에서 바꾸기: { groups?: {묶음: bool}, sensitivity?: 0~1, fov?: 30~110(도), lang?: "ko_kr" }
#[tauri::command]
pub fn game_options_set(changes: Value) -> Value {
    let mut v = load();
    if let Some(g) = changes["groups"].as_object() {
        for name in GROUPS {
            if let Some(b) = g.get(name).and_then(|x| x.as_bool()) {
                v["groups"][name] = json!(b);
            }
        }
    }
    let values = v["values"].as_object_mut().unwrap();
    if let Some(s) = changes["sensitivity"].as_f64() {
        values.insert("mouseSensitivity".into(), json!(format!("{}", (s.clamp(0.0, 1.0) * 1000.0).round() / 1000.0)));
    }
    if let Some(deg) = changes["fov"].as_f64() {
        // options.txt의 fov는 (도 - 70) / 40
        values.insert("fov".into(), json!(format!("{}", ((deg.clamp(30.0, 110.0) - 70.0) / 40.0 * 1000.0).round() / 1000.0)));
    }
    if let Some(l) = changes["lang"].as_str() {
        if !crate::re!(r"^[a-z]{2,3}_[a-z]{2,4}$").is_match(l) {
            return json!({ "ok": false, "error": "언어 이름이 맞지 않아요." });
        }
        values.insert("lang".into(), json!(l));
    }
    v["updated"] = json!(now_iso());
    match save(&v) {
        Ok(()) => summary(&load()),
        Err(e) => json!({ "ok": false, "error": format!("저장하지 못했어요. ({e})") }),
    }
}

// 저장한 값을 모두 지운다 (인스턴스의 options.txt는 그대로)
#[tauri::command]
pub fn game_options_clear() -> Value {
    let _ = std::fs::remove_file(file());
    summary(&load())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_other_lines() {
        let text = "\u{feff}version:3465\r\nkey_key.jump:key.keyboard.space\r\nrenderDistance:12\r\nkey_key.modx:key.keyboard.g\r\n";
        let (out, n) = merge(text, &[("key_key.jump".into(), "key.keyboard.j".into()), ("mouseSensitivity".into(), "0.7".into())]);
        assert_eq!(n, 2);
        assert_eq!(out, "\u{feff}version:3465\r\nkey_key.jump:key.keyboard.j\r\nrenderDistance:12\r\nkey_key.modx:key.keyboard.g\r\nmouseSensitivity:0.7\r\n");
        // 이미 같으면 바꾸지 않는다
        assert_eq!(merge(&out, &[("key_key.jump".into(), "key.keyboard.j".into())]).1, 0);
        // 빈 파일
        assert_eq!(merge("", &[("lang".into(), "ko_kr".into())]).0, "lang:ko_kr\n");
    }

    #[test]
    fn picks_groups_and_styles() {
        let v = pick_values("version:1\nkey_key.jump:key.keyboard.space\nfov:0.25\nrenderDistance:8\nlang:en_us\nsoundCategory_music:0.0\nmouseSensitivity:0.5\nfullscreen:true\n");
        assert_eq!(v.len(), 5);
        assert!(v.get("renderDistance").is_none() && v.get("fullscreen").is_none());
        assert_eq!(style_of_values(&v), Some("modern"));
        assert_eq!(style_of_values(&pick_values("key_key.jump:57\n")), Some("legacy"));
        assert_eq!(style_for("1.12.2"), "legacy");
        assert_eq!(style_for("1.20.1"), "modern");
        assert_eq!(style_for("26.3"), "modern");
    }

    #[test]
    fn wanted_skips_other_style_keys_and_off_groups() {
        let saved = json!({ "groups": { "keys": true, "mouse": true, "view": false, "lang": true, "sound": true }, "style": "modern",
            "values": { "key_key.jump": "key.keyboard.j", "fov": "0.5", "lang": "ko_kr" } });
        let mut w = wanted(&saved, "1.20.1");
        w.sort();
        assert_eq!(w, [("key_key.jump".to_string(), "key.keyboard.j".to_string()), ("lang".into(), "ko_kr".into())]);
        assert_eq!(wanted(&saved, "1.12.2"), [("lang".to_string(), "ko_kr".to_string())]); // 옛 버전에는 키를 맞추지 않는다
    }

    #[test]
    fn apply_creates_and_detects_changes() {
        let d = std::env::temp_dir().join(format!("mlw-gopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let saved = json!({ "groups": { "keys": true, "mouse": true, "view": true, "lang": true, "sound": true }, "style": "modern",
            "values": { "key_key.jump": "key.keyboard.j", "mouseSensitivity": "0.7" } });
        // 파일이 없으면 새로 만든다 (첫 실행도 내 키로)
        apply_with(&saved, &d, "1.20.1", &|_| {});
        assert_eq!(std::fs::read_to_string(d.join("options.txt")).unwrap(), "key_key.jump:key.keyboard.j
mouseSensitivity:0.7
");
        assert_eq!(changed_with(&saved, &d, "1.20.1"), 0);
        // 게임 안에서 점프 키를 바꿨다
        std::fs::write(d.join("options.txt"), "key_key.jump:key.keyboard.k
mouseSensitivity:0.7
renderDistance:9
").unwrap();
        assert_eq!(changed_with(&saved, &d, "1.20.1"), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
