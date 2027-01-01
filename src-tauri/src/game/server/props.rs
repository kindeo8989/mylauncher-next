// server.properties 읽고 고치기. 주석과 줄 순서는 그대로 두고, 바꾼 줄만 고친다 (Java Properties 규칙).
// 포트 맞추기와 서버의 "설정" 칸이 같이 쓴다.
// 서버(자바 Properties.load)와 같은 눈으로 읽는다: 줄 끝 \n·\r\n·\r, 끝의 백슬래시로 이어붙이기, \uXXXX 같은 백슬래시 표현, 키 끝 = : 공백.
// 모드팩이 이런 모양으로 위험한 설정을 숨겨도 런처가 같은 키·값을 보게 하려는 것이다.

// 한 논리 줄(이어붙이기가 끝난 줄)이 "키=값" 줄이면 (키, 값)을 돌려준다. 주석·빈 줄은 None.
fn split_line(line: &str) -> Option<(String, String)> {
    let ws = [' ', '\t', '\u{c}'];
    let t = line.trim_start_matches(ws);
    if t.is_empty() || t.starts_with('#') || t.starts_with('!') {
        return None;
    }
    // 키 끝 찾기: 백슬래시 뒤 한 글자는 건너뛴다
    let mut sep: Option<(usize, char)> = None;
    let mut it = t.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            '\\' => {
                it.next();
            }
            '=' | ':' | ' ' | '\t' | '\u{c}' => {
                sep = Some((i, c));
                break;
            }
            _ => {}
        }
    }
    let Some((at, c)) = sep else { return Some((unescape(t), String::new())) };
    let key = unescape(&t[..at]);
    // 키와 값 사이: 공백 몇 개, = 또는 : 하나, 또 공백
    let r = t[at + c.len_utf8()..].trim_start_matches(ws);
    let rest = if ws.contains(&c) { r.strip_prefix(['=', ':']).map(|x| x.trim_start_matches(ws)).unwrap_or(r) } else { r };
    Some((key, unescape(rest)))
}

// 백슬래시 표현 풀기: \t \n \r \f, \uXXXX(짝 글자 포함), 그 밖의 \x는 x
fn unescape(v: &str) -> String {
    let mut out: Vec<u16> = vec![];
    let mut it = v.chars();
    while let Some(c) = it.next() {
        let ch = if c != '\\' {
            c
        } else {
            match it.next() {
                Some('t') => '\t',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('f') => '\u{c}',
                Some('u') => {
                    let hex: String = it.by_ref().take(4).collect();
                    if let Ok(u) = u16::from_str_radix(&hex, 16) {
                        out.push(u);
                    }
                    continue;
                }
                Some(o) => o,
                None => continue,
            }
        };
        let mut b = [0u16; 2];
        out.extend_from_slice(ch.encode_utf16(&mut b));
    }
    String::from_utf16_lossy(&out)
}

// 한 논리 줄: 물리 줄들(이어붙은 줄 포함, 줄바꿈 뺀 바이트)과 푼 (키, 값)
struct Logical<'a> {
    phys: Vec<&'a [u8]>,
    kv: Option<(String, String)>,
}

// 자바 Properties.load처럼 줄을 나눈다: 줄 끝은 \n·\r\n·\r 모두, 끝이 홀수 개 백슬래시면 다음 줄과 이어붙이고(다음 줄 앞 공백은 뺌), 주석(# !)과 빈 줄은 이어붙이지 않는다.
fn logical_lines(data: &[u8]) -> Vec<Logical<'_>> {
    let mut phys: Vec<&[u8]> = vec![];
    let (mut start, mut i) = (0, 0);
    while i < data.len() {
        if data[i] == b'\n' || data[i] == b'\r' {
            phys.push(&data[start..i]);
            if data[i] == b'\r' && data.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    if start < data.len() {
        phys.push(&data[start..]);
    }
    let is_ws = |b: &u8| matches!(b, b' ' | b'\t' | 0x0c);
    let mut out = vec![];
    let mut it = phys.into_iter();
    while let Some(first) = it.next() {
        let lead: &[u8] = &first[first.iter().take_while(|b| is_ws(b)).count()..];
        if lead.is_empty() || lead[0] == b'#' || lead[0] == b'!' {
            out.push(Logical { phys: vec![first], kv: None });
            continue;
        }
        let mut group = vec![first];
        let mut joined: Vec<u8> = lead.to_vec();
        loop {
            if joined.iter().rev().take_while(|b| **b == b'\\').count() % 2 == 0 {
                break;
            }
            joined.pop();
            let Some(next) = it.next() else { break };
            group.push(next);
            joined.extend_from_slice(&next[next.iter().take_while(|b| is_ws(b)).count()..]);
        }
        let kv = split_line(&String::from_utf8_lossy(&joined));
        out.push(Logical { phys: group, kv });
    }
    out
}

fn trailing_backslashes(line: &[u8]) -> usize {
    line.iter().rev().take_while(|b| **b == b'\\').count()
}

// 백슬래시 하나만 있는 줄(앞 공백은 있어도 됨)을 뺀다. 자바 8과 17 이상이 이런 줄 다음을 서로 다르게 읽어서
// (예: "\" 다음 "#x\" 다음 "enable-rcon=true"는 17 이상에서만 켜짐) 모드팩이 위험한 설정을 숨길 수 있다.
// 이런 줄은 논리 줄의 처음이나 이어진 줄일 뿐 주석이 될 수 없고, 빼도 이어붙은 값은 그대로다 (진짜 자바로 확인). 나머지 바이트와 줄 끝은 그대로 둔다.
pub fn drop_lone_backslashes(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut rest = data;
    while !rest.is_empty() {
        let len = rest.iter().position(|b| matches!(b, b'\n' | b'\r')).unwrap_or(rest.len());
        let end = if rest[len..].starts_with(b"\r\n") { len + 2 } else { rest.len().min(len + 1) };
        let lead = rest[..len].iter().take_while(|b| matches!(b, b' ' | b'\t' | 0x0c)).count();
        if &rest[lead..len] != b"\\" {
            out.extend_from_slice(&rest[..end]);
        }
        rest = &rest[end..];
    }
    out
}

// 값을 쓸 때: 줄바꿈은 없애고, 백슬래시와 앞쪽 공백만 막는다
fn escape_value(v: &str) -> String {
    let clean: String = v.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    let mut out = String::new();
    for (i, c) in clean.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' ' if i == 0 => out.push_str("\\ "),
            '\t' if i == 0 => out.push_str("\\t"),
            '\u{c}' if i == 0 => out.push_str("\\f"),
            _ => out.push(c),
        }
    }
    out
}

pub fn get(text: &str, key: &str) -> Option<String> {
    logical_lines(text.as_bytes()).into_iter().filter_map(|l| l.kv).filter(|(k, _)| k == key).map(|(_, v)| v).next_back()
}

// 켜기/끄기 값 읽기. 진짜 서버(자바 Boolean.parseBoolean)처럼 읽는다:
// 키가 없으면 기본값, 있으면 "true"(대소문자 무시)만 켜짐. FALSE·no·0·빈 값·"true "(뒤 공백)은 모두 꺼짐.
// get()은 값 앞 공백만 없애고 뒤 공백은 남기므로(자바 Properties와 같다) 여기서 따로 다듬지 않는다.
// 경고 쪽 판단이 서버와 어긋나지 않게, 정품 확인·화이트리스트 같은 안전 값은 모두 이 함수로 읽는다.
pub fn flag(text: &str, key: &str, default: bool) -> bool {
    get(text, key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
}

// 키가 있으면 그 줄만 바꾸고(같은 키가 여럿이면 마지막 줄), 없으면 맨 끝에 덧붙인다.
#[cfg(test)]
pub fn set(text: &str, key: &str, value: &str) -> String {
    String::from_utf8_lossy(&set_bytes(text.as_bytes(), key, value)).into_owned()
}

// 바이트 그대로 고치기: UTF-8이 아닌 파일(메모장 ANSI=CP949 등)도 다른 줄의 바이트는 그대로 두고 바꿀 줄만 새로 쓴다.
// 줄 끝은 파일에서 \r\n이 보이면 \r\n, 아니면 \n으로 맞춘다.
// 바꿀 줄은 자바가 쓰는 줄(같은 키가 여럿이면 마지막)을 이어붙은 줄까지 통째로 평범한 "키=값" 한 줄로 바꾼다. \uXXXX로 쓴 키도 같은 키다.
pub fn set_bytes(data: &[u8], key: &str, value: &str) -> Vec<u8> {
    let nl: &[u8] = if data.windows(2).any(|w| w == b"\r\n") { b"\r\n" } else { b"\n" };
    let lines = logical_lines(data);
    let found = lines.iter().rposition(|l| l.kv.as_ref().is_some_and(|(k, _)| k == key));
    let new_line = format!("{}={}", escape_key(key), escape_value(value)).into_bytes();
    let mut out = Vec::with_capacity(data.len() + new_line.len() + 2);
    for (i, l) in lines.iter().enumerate() {
        if Some(i) == found {
            out.extend_from_slice(&new_line);
            out.extend_from_slice(nl);
        } else {
            for p in &l.phys {
                out.extend_from_slice(p);
                out.extend_from_slice(nl);
            }
        }
    }
    if found.is_none() {
        // 마지막 줄이 이어붙이기 백슬래시로 끝나면 덧붙인 줄이 그 값에 붙어 버린다(motd=hi\ → motd=hiserver-port=…): 그 백슬래시 하나만 뺀다. 주석은 이어붙지 않으니 그대로
        let comment = |p: &[u8]| matches!(p.iter().find(|b| !matches!(b, b' ' | b'\t' | 0x0c)), Some(b'#' | b'!'));
        if lines.last().is_some_and(|l| !comment(l.phys[0]) && l.phys.last().is_some_and(|p| trailing_backslashes(p) % 2 == 1)) {
            out.remove(out.len() - nl.len() - 1);
        }
        out.extend_from_slice(&new_line);
        out.extend_from_slice(nl);
    }
    out
}

// 설정 파일 읽기: 파일이 없으면 Ok(None). 있는데 못 읽으면(다른 프로그램이 잡고 있는 등) 잠깐 기다려 다시 해 보고, 그래도 안 되면 오류.
// "못 읽음"을 "빈 파일"로 보고 저장하면 다른 줄이 모두 사라지므로, 부르는 쪽은 오류일 때 쓰지 않고 멈춰야 한다.
pub fn read_file(file: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    let mut last = String::new();
    for i in 0..4 {
        match std::fs::read(file) {
            Ok(b) => return Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => last = e.to_string(),
        }
        if i < 3 {
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
    }
    Err(format!("server.properties를 읽지 못했어요. 다른 프로그램이 쓰고 있는지 확인하고 다시 해 주세요. ({last})"))
}

fn escape_key(k: &str) -> String {
    k.chars().flat_map(|c| if matches!(c, ' ' | '=' | ':' | '#' | '!' | '\\') { vec!['\\', c] } else { vec![c] }).collect()
}

// 모든 (키, 값). 같은 키가 여럿이면 마지막 값, 순서는 처음 나온 차례.
pub fn all(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for (k, v) in logical_lines(text.as_bytes()).into_iter().filter_map(|l| l.kv) {
        match out.iter_mut().find(|(ek, _)| *ek == k) {
            Some(e) => e.1 = v,
            None => out.push((k, v)),
        }
    }
    out
}

// ---- 화면이 보내는 값 검사 ----

const BOOLS: [&str; 26] = [
    "force-gamemode",
    "hardcore",
    "pvp",
    "allow-flight",
    "generate-structures",
    "online-mode",
    "white-list",
    "enforce-whitelist",
    "enable-command-block",
    "spawn-monsters",
    "spawn-animals",
    "spawn-npcs",
    "allow-nether",
    "enable-status",
    "hide-online-players",
    "broadcast-console-to-ops",
    "require-resource-pack",
    "prevent-proxy-connections",
    "enable-query",
    "enforce-secure-profile",
    "log-ips",
    "broadcast-rcon-to-ops",
    "enable-jmx-monitoring",
    "sync-chunk-writes",
    "use-native-transport",
    "accepts-transfers",
];
// (키, 가장 작은 값, 가장 큰 값)
const INTS: [(&str, i64, i64); 15] = [
    ("spawn-protection", 0, 1000),
    ("view-distance", 2, 32),
    ("simulation-distance", 2, 32),
    ("max-players", 1, 100000),
    ("max-world-size", 1, 29999984),
    ("player-idle-timeout", 0, 100000),
    ("op-permission-level", 1, 4),
    ("entity-broadcast-range-percentage", 10, 500),
    ("function-permission-level", 1, 4),
    ("network-compression-threshold", -1, 1048576),
    ("rate-limit", 0, 1000000),
    ("max-tick-time", -1, 2147483647),
    ("max-chained-neighbor-updates", -1, 2147483647),
    ("pause-when-empty-seconds", -1, 2147483647),
    ("query.port", 1024, 65535),
];
const DIFFICULTY: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
const GAMEMODE: [&str; 4] = ["survival", "creative", "adventure", "spectator"];

pub fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.' || c == '_')
}

// 바꿀 수 있는 키·값인지. server-port는 서버 설정의 포트로만 바꾼다.
pub fn check_change(key: &str, value: &str) -> Result<(), String> {
    if !valid_key(key) {
        return Err(format!("설정 이름이 올바르지 않아요: {key}"));
    }
    if key == "server-port" {
        return Err("포트는 서버 설정에서 바꿔 주세요.".into());
    }
    if value.chars().count() > 500 || value.contains(['\n', '\r']) {
        return Err(format!("{key} 값이 너무 길거나 줄바꿈이 있어요."));
    }
    if BOOLS.contains(&key) && value != "true" && value != "false" {
        return Err(format!("{key}은(는) 켜기/끄기 값이어야 해요."));
    }
    if let Some((_, lo, hi)) = INTS.iter().find(|(k, _, _)| *k == key) {
        let n: i64 = value.parse().map_err(|_| format!("{key}은(는) 숫자여야 해요."))?;
        if n < *lo || n > *hi {
            return Err(format!("{key}은(는) {lo}~{hi} 사이여야 해요."));
        }
    }
    if key == "difficulty" && !DIFFICULTY.contains(&value) {
        return Err("난이도 값이 올바르지 않아요.".into());
    }
    if key == "gamemode" && !GAMEMODE.contains(&value) {
        return Err("게임 모드 값이 올바르지 않아요.".into());
    }
    Ok(())
}

// 여러 값을 한 번에 적용한다 (하나라도 틀리면 아무것도 바꾸지 않는다). 글자 판은 시험에서 apply_bytes와 맞춰 보는 데만 쓴다.
#[cfg(test)]
pub fn apply(text: &str, changes: &[(String, String)]) -> Result<String, String> {
    for (k, v) in changes {
        check_change(k, v)?;
    }
    Ok(changes.iter().fold(text.to_string(), |t, (k, v)| set(&t, k, v)))
}

// apply의 바이트 판 (위 set_bytes 참고)
pub fn apply_bytes(data: &[u8], changes: &[(String, String)]) -> Result<Vec<u8>, String> {
    for (k, v) in changes {
        check_change(k, v)?;
    }
    Ok(changes.iter().fold(data.to_vec(), |t, (k, v)| set_bytes(&t, k, v)))
}

// ---- 화면이 부르는 명령 ----

fn fail(e: impl Into<String>) -> serde_json::Value {
    serde_json::json!({ "ok": false, "error": e.into() })
}

fn file_of(id: &str) -> Result<std::path::PathBuf, String> {
    super::model::read(id).ok_or("서버를 찾지 못했어요.")?;
    Ok(super::model::dir_of(id).join("server.properties"))
}

// 설정 파일의 모든 값. 서버를 한 번도 켜 본 적이 없으면 파일이 없어서 exists=false (화면이 기본값을 보인다).
#[tauri::command]
pub fn server_props_get(id: String) -> serde_json::Value {
    let file = match file_of(&id) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    let text = match read_file(&file) {
        Ok(b) => b.map(|b| String::from_utf8_lossy(&b).into_owned()),
        Err(e) => return fail(e),
    };
    let values: serde_json::Map<String, serde_json::Value> = text.as_deref().map(|t| all(t).into_iter().map(|(k, v)| (k, serde_json::Value::String(v))).collect()).unwrap_or_default();
    serde_json::json!({ "ok": true, "exists": text.is_some(), "values": values, "running": super::run::state_of(&id).is_some() })
}

static FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// server.properties를 읽고 고치고 쓴다. 그동안 잠가서 거의 같이 온 두 저장이 서로의 값을 지우지 않게 한다. 바뀐 것이 없으면 쓰지 않는다.
// 파일이 없을 때만 빈 글로 본다 (서버를 한 번도 안 켠 서버). 못 읽으면 멈춘다 (다른 설정이 사라지지 않게).
pub fn edit_file(file: &std::path::Path, change: impl FnOnce(&[u8]) -> Result<Vec<u8>, String>) -> Result<(), String> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let old = read_file(file)?;
    let new = change(old.as_deref().unwrap_or_default())?;
    if old.as_ref() == Some(&new) {
        return Ok(());
    }
    crate::core::jsonfile::write_atomic(file, &new)
}

// 바꾼 값만 받는다: { "difficulty": "hard", "pvp": "false" }. 켜져 있으면 저장은 하되 다시 켜야 적용된다.
#[tauri::command]
pub fn server_props_set(id: String, changes: serde_json::Map<String, serde_json::Value>) -> serde_json::Value {
    let file = match file_of(&id) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    if changes.is_empty() || changes.len() > 100 {
        return fail("바꿀 설정이 없거나 너무 많아요.");
    }
    let mut list = vec![];
    for (k, v) in &changes {
        let Some(s) = v.as_str() else { return fail(format!("{k} 값은 글자여야 해요.")) };
        list.push((k.clone(), s.to_string()));
    }
    if let Err(e) = edit_file(&file, |b| apply_bytes(b, &list)) {
        return fail(e);
    }
    serde_json::json!({ "ok": true, "needsRestart": super::run::state_of(&id).is_some() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values() {
        let t = "#Minecraft server properties\n#Sat Dec 05\nserver-port=25565\nmotd=A Minecraft Server\nlevel-name = my world\nspaced   value\ncolon:yes\n! note\n";
        assert_eq!(get(t, "server-port").as_deref(), Some("25565"));
        assert_eq!(get(t, "motd").as_deref(), Some("A Minecraft Server"));
        assert_eq!(get(t, "level-name").as_deref(), Some("my world"));
        assert_eq!(get(t, "spaced").as_deref(), Some("value"));
        assert_eq!(get(t, "colon").as_deref(), Some("yes"));
        assert_eq!(get(t, "note"), None);
        assert_eq!(get(t, "#Minecraft"), None);
        assert_eq!(get(r"a=x\:y\\zA", "a").as_deref(), Some("x:y\\zA"));
    }

    #[test]
    fn flag_reads_like_java_boolean() {
        // 없으면 기본값
        assert!(flag("motd=hi\n", "online-mode", true));
        assert!(!flag("", "white-list", false));
        // 켜짐은 true(대소문자 무시)뿐
        for on in ["true", "TRUE", "True", "tRuE", "  true"] {
            assert!(flag(&format!("online-mode={on}\n"), "online-mode", false), "{on}");
        }
        // 나머지는 모두 꺼짐 (진짜 1.16.5 서버에서 확인한 값들 포함)
        for off in ["false", "FALSE", "no", "0", "", "yes", "1", "on", "true ", "truee", "t"] {
            assert!(!flag(&format!("online-mode={off}\n"), "online-mode", true), "{off:?}");
        }
        // 값 없이 키만 있어도 "있는" 것이라 꺼짐
        assert!(!flag("online-mode\n", "online-mode", true));
        // 같은 키가 여럿이면 마지막 줄
        assert!(!flag("online-mode=true\nonline-mode=FALSE\n", "online-mode", true));
        // 윈도우 줄바꿈
        assert!(flag("online-mode=TRUE\r\n", "online-mode", false));
    }

    #[test]
    fn set_keeps_comments_and_order() {
        let t = "#header\nserver-port=25565\nmotd=hi\n";
        let out = set(t, "server-port", "25570");
        assert_eq!(out, "#header\nserver-port=25570\nmotd=hi\n");
        // 없는 키는 끝에 덧붙인다
        assert_eq!(set(t, "pvp", "false"), "#header\nserver-port=25565\nmotd=hi\npvp=false\n");
        // 줄바꿈 모양(윈도우)을 지킨다
        assert_eq!(set("a=1\r\nb=2\r\n", "b", "3"), "a=1\r\nb=3\r\n");
        // 빈 파일에도 쓸 수 있다
        assert_eq!(set("", "server-port", "25565"), "server-port=25565\n");
    }

    #[test]
    fn set_bytes_keeps_non_utf8_lines() {
        // 메모장 ANSI(CP949)로 저장한 한글 인사말: 포트 줄만 바꾸고 나머지 바이트는 그대로여야 한다
        let mut t = b"#h\r\nmotd=".to_vec();
        t.extend_from_slice(&[0xBE, 0xC8, 0xB3, 0xE7]); // "안녕"
        t.extend_from_slice(b"\r\ndifficulty=hard\r\nserver-port=25565\r\nwhite-list=true\r\n");
        let out = set_bytes(&t, "server-port", "25570");
        let mut want = t.clone();
        let at = want.windows(5).position(|w| w == b"25565").unwrap();
        want.splice(at..at + 5, b"25570".iter().copied());
        assert_eq!(out, want);
        // 없는 키는 끝에 덧붙이고 앞의 바이트는 그대로
        let out = set_bytes(&t, "pvp", "false");
        assert!(out.starts_with(&t) && out.ends_with(b"pvp=false\r\n"));
        // 같은 키가 여럿이면 마지막 줄만, 맨 끝에 줄바꿈이 없어도 된다
        assert_eq!(set_bytes(b"a=1\nb=2\na=3", "a", "9"), b"a=1\nb=2\na=9\n");
        assert_eq!(set_bytes(b"", "server-port", "1"), b"server-port=1\n");
        // 문자열 판과 같은 결과 (UTF-8 파일)
        assert_eq!(set_bytes("#h\nmotd=한글\nserver-port=1\n".as_bytes(), "server-port", "2"), set("#h\nmotd=한글\nserver-port=1\n", "server-port", "2").into_bytes());
        // 여러 값
        let out = apply_bytes(&t, &[("difficulty".into(), "easy".into()), ("pvp".into(), "false".into())]).unwrap();
        assert!(out.windows(4).any(|w| w == [0xBE, 0xC8, 0xB3, 0xE7]) && String::from_utf8_lossy(&out).contains("difficulty=easy"));
        assert!(apply_bytes(&t, &[("difficulty".into(), "x".into())]).is_err());
    }

    #[test]
    fn read_file_tells_missing_from_unreadable() {
        let d = std::env::temp_dir().join(format!("mlw-props-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // 없음 → Ok(None)
        assert_eq!(read_file(&d.join("none.properties")), Ok(None));
        // 있음 → 내용
        std::fs::write(d.join("a.properties"), b"x=1\n").unwrap();
        assert_eq!(read_file(&d.join("a.properties")), Ok(Some(b"x=1\n".to_vec())));
        // 못 읽음(파일 자리에 폴더) → 빈 글이 아니라 오류
        std::fs::create_dir_all(d.join("server.properties")).unwrap();
        let e = read_file(&d.join("server.properties")).unwrap_err();
        assert!(e.contains("읽지 못했어요"), "{e}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn set_escapes_values() {
        assert_eq!(set("", "motd", "a\\b\nc"), "motd=a\\\\bc\n");
        assert_eq!(get(&set("", "motd", " lead\\x"), "motd").as_deref(), Some(" lead\\x"));
    }

    #[test]
    fn all_values_and_checks() {
        let t = "#c\na=1\nb=2\na=3\n";
        assert_eq!(all(t), vec![("a".to_string(), "3".to_string()), ("b".to_string(), "2".to_string())]);
        assert!(check_change("difficulty", "hard").is_ok());
        assert!(check_change("difficulty", "extreme").is_err());
        assert!(check_change("pvp", "yes").is_err());
        assert!(check_change("max-players", "0").is_err());
        assert!(check_change("max-players", "20").is_ok());
        assert!(check_change("view-distance", "abc").is_err());
        assert!(check_change("server-port", "25566").is_err()); // 포트는 서버 설정에서만
        assert!(check_change("Bad Key", "x").is_err());
        assert!(check_change("motd", "a\nb").is_err());
        assert!(check_change("motd", "내 서버").is_ok());
        // 하나라도 틀리면 아무것도 바꾸지 않는다
        assert!(apply("pvp=true\n", &[("pvp".into(), "false".into()), ("difficulty".into(), "x".into())]).is_err());
        assert_eq!(apply("pvp=true\n", &[("pvp".into(), "false".into())]).unwrap(), "pvp=false\n");
    }

    #[test]
    fn reads_like_java_properties() {
        // \uXXXX 키, 이어붙이기, 홀로 쓴 \r 줄 끝, : 와 공백 구분자, 앞 공백
        assert_eq!(get("\\u0065nable-rcon=true\n", "enable-rcon").as_deref(), Some("true"));
        assert_eq!(get("enable-\\\n   rcon=true\n", "enable-rcon").as_deref(), Some("true"));
        assert_eq!(get("enable-rcon=\\\n  true\n", "enable-rcon").as_deref(), Some("true"));
        assert_eq!(get("motd=x\renable-rcon=true\r", "enable-rcon").as_deref(), Some("true"));
        assert_eq!(get("enable-rcon:true\n", "enable-rcon").as_deref(), Some("true"));
        assert_eq!(get("enable-rcon   true\n", "enable-rcon").as_deref(), Some("true"));
        assert_eq!(get("  \t enable-rcon = true\n", "enable-rcon").as_deref(), Some("true"));
        // 값의 \u 표현: tru\u0065
        assert!(flag("online-mode=tru\\u0065\n", "online-mode", false));
        // 끝이 짝수 개 백슬래시면 이어붙이지 않는다 / 주석 줄은 이어붙이지 않는다
        assert_eq!(get("a=b\\\\\nc=d\n", "c").as_deref(), Some("d"));
        assert_eq!(get("#x\\\nenable-rcon=true\n", "enable-rcon").as_deref(), Some("true"));
        // 같은 키가 여럿이면 마지막 (표현이 달라도)
        assert!(!flag("online-mode=true\n\\u006fnline-mode=false\n", "online-mode", true));
        assert!(flag("online-mode=false\nonline-mode\\\n=true\n", "online-mode", false));
        // set은 이어붙은 줄 전체를 평범한 한 줄로 바꾼다
        assert_eq!(set("a=1\nenable-\\\n  rcon=true\nb=2\n", "enable-rcon", "false"), "a=1\nenable-rcon=false\nb=2\n");
        assert_eq!(set("a=1\r\\u0065nable-rcon=true\rb=2\r", "enable-rcon", "false"), "a=1\nenable-rcon=false\nb=2\n");
    }

    #[test]
    fn lone_backslash_lines_are_dropped() {
        let t = |a: &str, b: &str| assert_eq!(String::from_utf8(drop_lone_backslashes(a.as_bytes())).unwrap(), b, "{a:?}");
        // 줄 끝 \n·\r\n·\r, 앞 공백·탭·폼피드, 여러 줄, 파일 끝
        t("\\\n#x\\\nenable-rcon=true\n", "#x\\\nenable-rcon=true\n");
        t("a=1\r\n \t\x0c\\\r\n#x\\\r\nb=2\r\n", "a=1\r\n#x\\\r\nb=2\r\n");
        t("a=1\r\\\r\\\r#x\\\rb=2\r", "a=1\r#x\\\rb=2\r");
        t("a=1\n\\", "a=1\n");
        // 값 가운데: 이어붙은 값은 그대로
        t("k=a\\\n  \\\n#x\\\nb=c\n", "k=a\\\n#x\\\nb=c\n");
        assert_eq!(get("k=a\\\n#x\\\nb=c\n", "k").as_deref(), Some("a#xb=c"));
        // 다른 모양은 그대로: 짝수 백슬래시, 뒤 공백, 주석, 빈 줄, 줄 끝이 섞인 파일
        for same in ["\\\\\n", "\\ \n", "#\\\n", "a\\\n\nb=1\r\nc=2\rd=3", "", "\n\r\n\r"] {
            t(same, same);
        }
        // UTF-8이 아닌 바이트(CP949)도 그대로
        assert_eq!(drop_lone_backslashes(b"motd=\xBE\xC8\r\n\\\r\na=1"), b"motd=\xBE\xC8\r\na=1");
    }

    #[test]
    fn appended_line_is_not_glued_to_a_dangling_backslash() {
        assert_eq!(set("motd=hi\\\n", "server-port", "1"), "motd=hi\nserver-port=1\n");
        assert_eq!(set("motd=hi\\", "server-port", "1"), "motd=hi\nserver-port=1\n");
        assert_eq!(set("motd=hi\\\r\n", "server-port", "1"), "motd=hi\r\nserver-port=1\r\n");
        // 하나만 뺀다 / 이어진 줄이 #으로 시작해도 주석이 아니다
        assert_eq!(set("motd=hi\\\\\\\n", "server-port", "1"), "motd=hi\\\\\nserver-port=1\n");
        assert_eq!(set("motd=hi\\\n #x\\\n", "server-port", "1"), "motd=hi\\\n #x\nserver-port=1\n");
        // 그대로 두는 것: 짝수 개, 주석, 빈 줄로 이미 끝난 줄, 키를 찾은 때
        assert_eq!(set("motd=hi\\\\\n", "server-port", "1"), "motd=hi\\\\\nserver-port=1\n");
        assert_eq!(set("#hi\\\n", "server-port", "1"), "#hi\\\nserver-port=1\n");
        assert_eq!(set("motd=hi\\\n\n", "server-port", "1"), "motd=hi\\\n\nserver-port=1\n");
        assert_eq!(set("server-port=2\nmotd=hi\\\n", "server-port", "1"), "server-port=1\nmotd=hi\\\n");
    }

    // 거의 같이 온 두 저장이 서로의 값을 지우지 않는다
    #[test]
    fn edits_at_the_same_time_keep_each_other() {
        let d = std::env::temp_dir().join(format!("mlw-props-lock-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("server.properties");
        for n in 0..10 {
            let v = if n % 2 == 0 { "true" } else { "false" };
            std::thread::scope(|t| {
                for k in ["pvp", "hardcore"] {
                    let f = &f;
                    t.spawn(move || edit_file(f, |b| apply_bytes(b, &[(k.into(), v.into())])).unwrap());
                }
            });
            let text = std::fs::read_to_string(&f).unwrap();
            assert_eq!((get(&text, "pvp").as_deref(), get(&text, "hardcore").as_deref()), (Some(v), Some(v)));
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
