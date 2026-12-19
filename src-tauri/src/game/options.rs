use super::*;

// 설정 키(새 인스턴스 기본 옵션) → options.txt 줄. 화면 설정 `WindowPanel`의 목록과 같이 고친다.
pub(super) const DEFAULT_OPTION_LINES: [(&str, &str); 4] = [
    ("optTutorialOff", "tutorialStep:none"),
    ("optAutoJumpOff", "autoJump:false"),
    ("optSkipMpWarning", "skipMultiplayerWarning:true"),
    ("optNarratorOff", "narrator:0"),
];

// 처음 켜는 게임이면 한국어·접근성 안내 끔으로 시작하고, 설정에서 켜 둔 기본 옵션을 더한다 (options.txt가 이미 있으면 그대로 둔다).
pub fn ensure_default_options(game: &Path, s: &serde_json::Value, log: &dyn Fn(&str)) -> bool {
    use std::io::Write;
    let file = game.join("options.txt");
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(mut f) => {
            let mut text = String::from("version:3465\nlang:ko_kr\nonboardAccessibility:false\n");
            for (key, name, fallback) in [("optVolume", "master", 100), ("optMusic", "music", 0)] {
                let v = s[key].as_i64().unwrap_or(fallback).clamp(0, 100);
                text.push_str(&format!("soundCategory_{name}:{}\n", v as f64 / 100.0));
            }
            for (key, line) in DEFAULT_OPTION_LINES {
                if s[key] != false {
                    text.push_str(line);
                    text.push('\n');
                }
            }
            let _ = f.write_all(text.as_bytes());
            log("게임 기본 설정을 만들었어요.");
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(e) => {
            log(&format!("게임 기본 설정을 만들지 못했어요. ({e})"));
            false
        }
    }
}

// 새 인스턴스를 처음 켤 때 한 번 넣는 마우스·화면 값 (설정 "새 인스턴스 기본 옵션", 화면 GameSection과 같이 고친다).
// options.txt 줄 값으로 바꾼다. 게임 기본값과 같은 것은 넣지 않는다 (모드팩이 정해 둔 값을 괜히 덮지 않게).
pub fn first_option_lines(s: &serde_json::Value) -> Vec<(String, String)> {
    let int = |k: &str, min: i64, max: i64, def: i64| s[k].as_i64().unwrap_or(def).clamp(min, max);
    let mut out = Vec::new();
    let sens = int("optMouseSens", 0, 200, 100); // 게임 화면의 %: options.txt에는 0~1 (0.5 = 100%)
    if sens != 100 {
        out.push(("mouseSensitivity".to_string(), format!("{}", sens as f64 / 200.0)));
    }
    if s["optInvertMouse"] == true {
        out.push(("invertYMouse".to_string(), "true".to_string()));
    }
    let fov = int("optFov", 30, 110, 70); // options.txt에는 (fov - 70) / 40
    if fov != 70 {
        out.push(("fov".to_string(), format!("{}", (fov - 70) as f64 / 40.0)));
    }
    let gui = int("optGuiScale", 0, 4, 0); // 0 = 자동
    if gui != 0 {
        out.push(("guiScale".to_string(), gui.to_string()));
    }
    out
}

// options.txt 글의 줄을 주어진 (키, 값)에 맞춘다. 없는 키는 끝에 더하고, 나머지 줄·순서·BOM·CRLF는 그대로. 돌려주는 값: (새 글, 바꾼 줄 수)
fn merge(text: &str, want: &[(String, String)]) -> (String, usize) {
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

// 처음 켜는 새 인스턴스(Instance.first_options)면 위 값을 options.txt에 한 번 넣는다. 줄 순서·나머지 값은 그대로.
// 돌려주는 값: 넣은 줄 수
pub fn apply_first_options(game: &Path, s: &serde_json::Value, log: &dyn Fn(&str)) -> usize {
    let want = first_option_lines(s);
    if want.is_empty() {
        return 0;
    }
    let path = game.join("options.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (out, changed) = merge(&text, &want);
    if changed == 0 {
        return 0;
    }
    match std::fs::write(&path, out) {
        Ok(()) => {
            log(&format!("새 인스턴스 기본 옵션(감도·FOV 등)을 넣었어요. ({changed}줄)"));
            changed
        }
        Err(e) => {
            log(&format!("새 인스턴스 기본 옵션을 넣지 못했어요. ({e})"));
            0
        }
    }
}

// 런처 화면 언어 (지금은 한국어 하나뿐)
pub(super) const LAUNCHER_LANG: &str = "ko_kr";

// options.txt의 `lang:` 줄을 주어진 언어로 맞춘다. 없으면 덧붙이고, 파일이 없으면 만들지 않는다 (처음 켜기는 ensure_default_options가 한다).
// 다른 줄은 그대로 둔다. 이미 같으면 파일을 쓰지 않는다.
pub fn sync_language(game: &Path, lang: &str, log: &dyn Fn(&str)) -> bool {
    let file = game.join("options.txt");
    let Ok(text) = std::fs::read_to_string(&file) else { return false };
    let want = format!("lang:{lang}");
    let mut found = false;
    let mut changed = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("lang:") {
                found = true;
                if l != want {
                    changed = true;
                    return want.clone();
                }
            }
            l.to_string()
        })
        .collect();
    if !found {
        lines.push(want);
        changed = true;
    }
    if !changed {
        return false;
    }
    match std::fs::write(&file, lines.join("\n") + "\n") {
        Ok(()) => {
            log("게임 언어를 런처 언어에 맞췄어요.");
            true
        }
        Err(e) => {
            log(&format!("게임 언어를 맞추지 못했어요. ({e})"));
            false
        }
    }
}

#[cfg(test)]
mod merge_tests {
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
}

#[cfg(test)]
mod sync_language_tests {
    use super::*;

    #[test]
    fn lang_line_is_replaced_added_or_left() {
        let d = std::env::temp_dir().join(format!("ml-lang-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("options.txt");
        assert!(!sync_language(&d, "ko_kr", &|_| {})); // 파일이 없으면 만들지 않는다
        assert!(!f.exists());
        std::fs::write(&f, "fov:70\nlang:en_us\nguiScale:2\n").unwrap();
        assert!(sync_language(&d, "ko_kr", &|_| {}));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "fov:70\nlang:ko_kr\nguiScale:2\n");
        assert!(!sync_language(&d, "ko_kr", &|_| {})); // 이미 같으면 그대로
        std::fs::write(&f, "fov:70\n").unwrap();
        assert!(sync_language(&d, "ko_kr", &|_| {}));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "fov:70\nlang:ko_kr\n");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod first_options_tests {
    use super::*;

    #[test]
    fn default_values_write_nothing() {
        // 아무것도 안 바꿨으면(게임 기본값) 모드팩 값을 덮지 않는다
        assert!(first_option_lines(&json!({})).is_empty());
        assert!(first_option_lines(&json!({ "optMouseSens": 100, "optFov": 70, "optGuiScale": 0, "optInvertMouse": false })).is_empty());
    }

    #[test]
    fn values_become_options_txt_lines() {
        let lines = first_option_lines(&json!({ "optMouseSens": 150, "optInvertMouse": true, "optFov": 90, "optGuiScale": 3 }));
        let got: Vec<(&str, &str)> = lines.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(got, vec![("mouseSensitivity", "0.75"), ("invertYMouse", "true"), ("fov", "0.5"), ("guiScale", "3")]);
        // 범위 밖은 끝값으로
        let lines = first_option_lines(&json!({ "optFov": 200, "optMouseSens": -5 }));
        assert_eq!(lines, vec![("mouseSensitivity".to_string(), "0".to_string()), ("fov".to_string(), "1".to_string())]);
    }

    #[test]
    fn apply_keeps_other_lines() {
        let d = std::env::temp_dir().join(format!("mlw-firstopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("options.txt"), "version:3465\r\nfov:0.25\r\nkey_key.jump:key.keyboard.space\r\n").unwrap();
        let n = apply_first_options(&d, &json!({ "optFov": 90, "optGuiScale": 2 }), &|_| {});
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(d.join("options.txt")).unwrap(), "version:3465\r\nfov:0.5\r\nkey_key.jump:key.keyboard.space\r\nguiScale:2\r\n");
        let _ = std::fs::remove_dir_all(&d);
    }
}
