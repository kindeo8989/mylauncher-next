use super::*;

// 설정 키(새 인스턴스 기본 옵션) → options.txt 줄. 화면 설정 `WindowPanel`의 목록과 같이 고친다.
pub(super) const DEFAULT_OPTION_LINES: [(&str, &str); 4] =
    [("optTutorialOff", "tutorialStep:none"), ("optAutoJumpOff", "autoJump:false"), ("optSkipMpWarning", "skipMultiplayerWarning:true"), ("optNarratorOff", "narrator:0")];

// YOSBR 모드가 options.txt가 없을 때만 복사하는 모드팩 기본 옵션. 런처가 먼저 만들면 YOSBR이 그냥 지나가서, 만들 때 이것을 바탕으로 쓴다.
const PACK_OPTIONS: &str = "config/yosbr/options.txt";

fn option_key(line: &str) -> &str {
    line.split_once(':').map_or(line, |(k, _)| k)
}

// 처음 만들 options.txt 글. pack(모드팩 기본 옵션)이 있으면 그 글에 없는 칸만 더한다.
// 모드팩이 정한 칸을 바꾸는 것은 언어와, 사용자가 처음 값에서 바꿔 둔 소리뿐이다 (감도·시야각 등은 뒤에 apply_first_options가 넣는다).
fn first_options_text(pack: Option<&str>, s: &serde_json::Value, lang: &str) -> String {
    let pack_has = |key: &str| pack.is_some_and(|t| t.trim_start_matches('\u{feff}').lines().any(|l| option_key(l) == key));
    let mut want = vec![("lang".to_string(), lang.to_string())];
    let mut add = |key: &str, value: String, chosen: bool| {
        if chosen || !pack_has(key) {
            want.push((key.to_string(), value));
        }
    };
    add("onboardAccessibility", "false".into(), false);
    for (key, name, fallback) in [("optVolume", "master", 100), ("optMusic", "music", 0)] {
        let v = s[key].as_i64().unwrap_or(fallback).clamp(0, 100);
        add(&format!("soundCategory_{name}"), format!("{}", v as f64 / 100.0), v != fallback);
    }
    for (key, line) in DEFAULT_OPTION_LINES {
        if s[key] != false {
            add(option_key(line), line[option_key(line).len() + 1..].to_string(), false);
        }
    }
    // version은 모드팩 글에 없어도 더하지 않는다: 게임이 그 글을 어느 버전 모양으로 읽을지 정하는 칸이다
    merge(pack.unwrap_or("version:3465\n"), &want).0
}

// 처음 켜는 게임이면 한국어·접근성 안내 끔으로 시작하고, 설정에서 켜 둔 기본 옵션을 더한다 (options.txt가 이미 있으면 그대로 둔다).
pub fn ensure_default_options(game: &Path, s: &serde_json::Value, lang: &str, log: &dyn Fn(&str)) -> bool {
    use std::io::Write;
    let file = game.join("options.txt");
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(mut f) => {
            let pack = std::fs::read_to_string(game.join(PACK_OPTIONS)).ok();
            let _ = f.write_all(first_options_text(pack.as_deref(), s, lang).as_bytes());
            log(if pack.is_some() { "모드팩의 기본 옵션으로 게임 기본 설정을 만들었어요." } else { "게임 기본 설정을 만들었어요." });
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

// 런처 화면 언어(지금은 한국어 하나뿐)를 그 마인크래프트 버전이 쓰는 글자로.
// 1.10.2까지(스냅샷은 16w32a까지)는 언어 파일이 ko_KR이고 대소문자를 가려서, ko_kr로 적으면 영어로 켜진다.
pub fn launcher_lang(mc: &str) -> &'static str {
    let old = if let Some(c) = crate::re!(r"^1\.(\d{1,3})(?:[. -].*)?$").captures(mc) {
        c[1].parse::<u32>().is_ok_and(|minor| minor <= 10)
    } else if let Some(c) = crate::re!(r"^(\d{2}w\d{2})[a-z~]").captures(mc) {
        &c[1] < "16w32" || mc == "16w32a"
    } else {
        false // 모르는 모양은 요즘 버전으로 본다
    };
    if old {
        "ko_KR"
    } else {
        "ko_kr"
    }
}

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
mod default_options_tests {
    use super::*;

    fn made(name: &str, pack: Option<&str>, s: serde_json::Value) -> String {
        let d = std::env::temp_dir().join(format!("mlw-defopt-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("config/yosbr")).unwrap();
        if let Some(t) = pack {
            std::fs::write(d.join(PACK_OPTIONS), t).unwrap();
        }
        assert!(ensure_default_options(&d, &s, "ko_kr", &|_| {}));
        let text = std::fs::read_to_string(d.join("options.txt")).unwrap();
        assert!(!ensure_default_options(&d, &s, "ko_kr", &|_| {})); // 이미 있으면 그대로
        let _ = std::fs::remove_dir_all(&d);
        text
    }

    #[test]
    fn without_pack_options_nothing_changed() {
        let all = "version:3465\nlang:ko_kr\nonboardAccessibility:false\nsoundCategory_master:1\nsoundCategory_music:0\ntutorialStep:none\nautoJump:false\nskipMultiplayerWarning:true\nnarrator:0\n";
        assert_eq!(made("plain", None, json!({})), all);
        assert_eq!(made("off", None, json!({ "optNarratorOff": false, "optMusic": 30 })), all.replace("narrator:0\n", "").replace("music:0", "music:0.3"));
    }

    // 모드팩(config/yosbr)이 정한 키·화면 값이 이긴다. 런처는 없는 칸만 더하고, 언어와 사용자가 바꿔 둔 소리만 덮는다
    #[test]
    fn pack_options_win_over_launcher_defaults() {
        let pack = "version:3337\nlang:en_us\nautoJump:true\nguiScale:3\nkey_key.jump:key.keyboard.j\nsoundCategory_master:0.5\nsoundCategory_music:0.4\n";
        assert_eq!(
            made("pack", Some(pack), json!({ "optVolume": 80, "optMusic": 0 })),
            "version:3337\nlang:ko_kr\nautoJump:true\nguiScale:3\nkey_key.jump:key.keyboard.j\nsoundCategory_master:0.8\nsoundCategory_music:0.4\nonboardAccessibility:false\ntutorialStep:none\nskipMultiplayerWarning:true\nnarrator:0\n"
        );
    }
}

#[cfg(test)]
mod sync_language_tests {
    use super::*;

    #[test]
    fn language_code_follows_game_version() {
        for v in ["1.7.10", "1.8.9", "1.10", "1.10.2", "1.10-pre1", "1.7.2 Pre-Release 1", "13w41a", "16w20a", "16w32a"] {
            assert_eq!(launcher_lang(v), "ko_KR", "{v}");
        }
        for v in ["1.11", "1.11-pre1", "1.12.2", "1.20.1", "1.21.11", "16w32b", "16w44a", "24w14a", "26.1", "26.1-snapshot-1", "1.RV-Pre1", "3D Shareware v1.34", "", "10"] {
            assert_eq!(launcher_lang(v), "ko_kr", "{v}");
        }
    }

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
