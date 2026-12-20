// 서버의 플레이어 목록: 화이트리스트(whitelist.json) · 관리자(ops.json) · 차단(banned-players.json) · 차단 IP(banned-ips.json).
// 켜져 있을 때는 서버 명령으로 바꾸고(서버가 파일을 덮어쓰므로), 꺼져 있을 때는 파일을 직접 고친다.
// 꺼져 있을 때 이름 → UUID: 정품 확인(online-mode)이 켜져 있으면 Mojang 서버에 묻고, 꺼져 있으면 오프라인 UUID(OfflinePlayer:이름의 MD5 v3)를 쓴다.
use super::{model, props, run};
use crate::core::{http, jsonfile};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use tauri::AppHandle;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

const WHITELIST: &str = "whitelist.json";
const OPS: &str = "ops.json";
const BANNED: &str = "banned-players.json";
const BANNED_IPS: &str = "banned-ips.json";

// 플레이어 이름: 3~16자 영문·숫자·밑줄
pub fn valid_name(n: &str) -> bool {
    (3..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn valid_ip(s: &str) -> bool {
    s.len() <= 45 && s.parse::<std::net::IpAddr>().is_ok()
}

// ---- MD5 (오프라인 UUID용. 보안 용도가 아니라 마인크래프트가 정한 계산법) ----

pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f2 = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f2.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, v) in [a0, b0, c0, d0].iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

fn dashed(hex32: &str) -> String {
    format!("{}-{}-{}-{}-{}", &hex32[0..8], &hex32[8..12], &hex32[12..16], &hex32[16..20], &hex32[20..32])
}

pub fn offline_uuid(name: &str) -> String {
    let mut h = md5(format!("OfflinePlayer:{name}").as_bytes());
    h[6] = (h[6] & 0x0f) | 0x30; // 버전 3
    h[8] = (h[8] & 0x3f) | 0x80;
    dashed(&hex::encode(h))
}

async fn lookup_uuid(name: &str) -> Result<(String, String), String> {
    let url = format!("https://api.mojang.com/users/profiles/minecraft/{name}");
    let client = http::client();
    match http::get_limited(&client, &url, 4096, Duration::from_secs(10), &[]).await {
        Ok(b) => {
            let v: Value = serde_json::from_slice(&b).map_err(|_| "Mojang 서버 응답을 읽지 못했어요.".to_string())?;
            let (id, real) = (v["id"].as_str().unwrap_or(""), v["name"].as_str().unwrap_or(name));
            if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) || !valid_name(real) {
                return Err("Mojang 서버 응답이 올바르지 않아요.".into());
            }
            Ok((dashed(&id.to_lowercase()), real.to_string()))
        }
        Err(e) => {
            let s = e.to_string();
            if s.contains("204") || s.contains("404") {
                Err(format!("{name} 계정을 찾지 못했어요. 이름을 확인해 주세요."))
            } else {
                Err(format!("계정을 확인하지 못했어요. 인터넷 연결을 확인해 주세요. ({s})"))
            }
        }
    }
}

// ---- 파일 ----

fn path(id: &str, name: &str) -> PathBuf {
    model::dir_of(id).join(name)
}

fn read_list(id: &str, name: &str) -> Vec<Value> {
    jsonfile::read_json_value(&path(id, name)).and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

// 고치려고 읽을 때: 없으면 빈 목록(처음), 못 읽거나 깨졌으면 오류. 오류일 때 새로 쓰면 앞의 사람들이 모두 사라지므로 부르는 쪽은 저장하지 않고 멈춘다.
fn read_list_checked(file: &std::path::Path) -> Result<Vec<Value>, String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut bytes = None;
    let mut last = String::new();
    for i in 0..4 {
        match std::fs::read(file) {
            Ok(b) => {
                bytes = Some(b);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => last = e.to_string(),
        }
        if i < 3 {
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    let Some(bytes) = bytes else {
        return Err(format!("{name} 파일을 읽지 못했어요. 다른 프로그램이 쓰고 있는지 확인하고 다시 해 주세요. 목록은 건드리지 않았어요. ({last})"));
    };
    let broken = || format!("{name} 파일이 깨져 있어서 목록을 바꾸지 않았어요. 서버 폴더에서 파일을 직접 고치거나 지운 뒤에 다시 해 주세요.");
    let text = std::str::from_utf8(&bytes).map_err(|_| broken())?;
    let text = jsonfile::strip_bom(text);
    if text.trim().is_empty() {
        return Ok(vec![]); // 비어 있으면 잃을 것이 없다
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(a)) => Ok(a),
        _ => Err(broken()),
    }
}

fn write_list(id: &str, name: &str, list: &[Value]) -> Result<(), String> {
    jsonfile::write_json(&path(id, name), &Value::Array(list.to_vec()), true)
}

fn now_text() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S +0000").to_string()
}

fn same_name(v: &Value, name: &str) -> bool {
    v["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

pub fn online_mode(id: &str) -> bool {
    // 키가 없으면 켜짐, 있으면 "true"(대소문자 무시)일 때만 켜짐 (진짜 서버와 같다). 파일을 못 읽으면 켜짐으로 본다.
    std::fs::read(path(id, "server.properties")).ok().map_or(true, |b| props::flag(&String::from_utf8_lossy(&b), "online-mode", true))
}

// 화면에 보일 모양으로 줄인다
fn names(list: &[Value]) -> Vec<Value> {
    list.iter().filter_map(|v| Some(json!({ "name": v["name"].as_str()?, "uuid": v["uuid"].as_str().unwrap_or("") }))).collect()
}

#[tauri::command]
pub fn server_players_get(id: String) -> Value {
    if model::read(&id).is_none() {
        return fail("서버를 찾지 못했어요.");
    }
    let ops: Vec<Value> =
        read_list(&id, OPS).iter().filter_map(|v| Some(json!({ "name": v["name"].as_str()?, "uuid": v["uuid"].as_str().unwrap_or(""), "level": v["level"].as_i64().unwrap_or(4) }))).collect();
    let banned: Vec<Value> =
        read_list(&id, BANNED).iter().filter_map(|v| Some(json!({ "name": v["name"].as_str()?, "uuid": v["uuid"].as_str().unwrap_or(""), "reason": v["reason"].as_str().unwrap_or("") }))).collect();
    let ips: Vec<Value> = read_list(&id, BANNED_IPS).iter().filter_map(|v| Some(json!({ "ip": v["ip"].as_str()?, "reason": v["reason"].as_str().unwrap_or("") }))).collect();
    let text = std::fs::read(path(&id, "server.properties")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let (running, online) = match run::state_of(&id) {
        Some((_, p)) => (true, p),
        None => (false, vec![]),
    };
    json!({
        "ok": true,
        "running": running,
        "online": online,
        "whitelistOn": props::flag(&text, "white-list", false),
        "onlineMode": online_mode(&id),
        "whitelist": names(&read_list(&id, WHITELIST)),
        "ops": ops,
        "banned": banned,
        "bannedIps": ips,
    })
}

// 서버 명령 한 줄로 바꾼다 (켜져 있을 때). 모르는 동작이면 None.
pub fn command_for(action: &str, value: &str, reason: &str) -> Option<String> {
    let reason: String = reason.chars().filter(|c| !c.is_control()).take(100).collect();
    Some(match action {
        "whitelist_add" => format!("whitelist add {value}"),
        "whitelist_remove" => format!("whitelist remove {value}"),
        "op_add" => format!("op {value}"),
        "op_remove" => format!("deop {value}"),
        "ban_add" => format!("ban {value} {reason}").trim_end().to_string(),
        "ban_remove" => format!("pardon {value}"),
        "ip_ban_add" => format!("ban-ip {value} {reason}").trim_end().to_string(),
        "ip_ban_remove" => format!("pardon-ip {value}"),
        "kick" => format!("kick {value}"),
        _ => return None,
    })
}

const ACTIONS: [&str; 9] = ["whitelist_add", "whitelist_remove", "op_add", "op_remove", "ban_add", "ban_remove", "ip_ban_add", "ip_ban_remove", "kick"];

// action: whitelist_add/remove · op_add/remove · ban_add/remove · ip_ban_add/remove · kick(켜져 있을 때만)
// value: 이름 또는 IP. reason: 차단 이유(선택).
#[tauri::command]
pub async fn server_player_action(app: AppHandle, id: String, action: String, value: String, reason: Option<String>) -> Value {
    if model::read(&id).is_none() {
        return fail("서버를 찾지 못했어요.");
    }
    if !ACTIONS.contains(&action.as_str()) {
        return fail("모르는 동작이에요.");
    }
    let value = value.trim().to_string();
    let is_ip = action.starts_with("ip_ban");
    if is_ip && !valid_ip(&value) {
        return fail("IP 주소 모양이 올바르지 않아요.");
    }
    if !is_ip && !valid_name(&value) {
        return fail("플레이어 이름은 영문·숫자·밑줄 3~16자예요.");
    }
    let reason = reason.unwrap_or_default();
    // 켜져 있으면 서버 명령으로
    if run::state_of(&id).is_some() {
        let Some(cmd) = command_for(&action, &value, &reason) else { return fail("모르는 동작이에요.") };
        return run::command(&app, &id, &cmd);
    }
    if action == "kick" {
        return fail("서버가 꺼져 있어서 내보낼 수 없어요.");
    }
    match edit_files(&id, &action, &value, &reason).await {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(e),
    }
}

async fn edit_files(id: &str, action: &str, value: &str, reason: &str) -> Result<(), String> {
    let adding = action.ends_with("_add");
    let (file, is_ip) = match action {
        "whitelist_add" | "whitelist_remove" => (WHITELIST, false),
        "op_add" | "op_remove" => (OPS, false),
        "ban_add" | "ban_remove" => (BANNED, false),
        _ => (BANNED_IPS, true),
    };
    let mut list = read_list_checked(&path(id, file))?;
    let exists = |l: &[Value]| l.iter().any(|v| if is_ip { v["ip"].as_str() == Some(value) } else { same_name(v, value) });
    if adding {
        if exists(&list) {
            return Err("이미 목록에 있어요.".into());
        }
        let reason: String = reason.chars().filter(|c| !c.is_control()).take(100).collect();
        let entry = if is_ip {
            json!({ "ip": value, "created": now_text(), "source": "MyLauncher", "expires": "forever", "reason": if reason.is_empty() { "Banned by an operator." } else { &reason } })
        } else {
            let (uuid, name) = if online_mode(id) { lookup_uuid(value).await? } else { (offline_uuid(value), value.to_string()) };
            match file {
                WHITELIST => json!({ "uuid": uuid, "name": name }),
                OPS => json!({ "uuid": uuid, "name": name, "level": 4, "bypassesPlayerLimit": false }),
                _ => {
                    json!({ "uuid": uuid, "name": name, "created": now_text(), "source": "MyLauncher", "expires": "forever", "reason": if reason.is_empty() { "Banned by an operator." } else { &reason } })
                }
            }
        };
        list.push(entry);
    } else {
        if !exists(&list) {
            return Err("목록에 없어요.".into());
        }
        list.retain(|v| !(if is_ip { v["ip"].as_str() == Some(value) } else { same_name(v, value) }));
    }
    write_list(id, file, &list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hexs(b: [u8; 16]) -> String {
        hex::encode(b)
    }

    #[test]
    fn md5_known_values() {
        assert_eq!(hexs(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hexs(md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hexs(md5(b"The quick brown fox jumps over the lazy dog")), "9e107d9d372bb6826bd81d3542a419d6");
        // 64바이트를 넘는 입력
        assert_eq!(hexs(md5(&[b'a'; 100])), "36a92cc94a9e0fa21f625f8bfb007adf");
    }

    #[test]
    fn offline_uuid_shape() {
        let u = offline_uuid("Notch");
        assert_eq!(u, "b50ad385-829d-3141-a216-7e7d7539ba7f"); // 알려진 값
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "3");
    }

    #[test]
    fn names_and_ips() {
        assert!(valid_name("Steve_1"));
        assert!(!valid_name("ab"));
        assert!(!valid_name("a b c"));
        assert!(!valid_name("name;stop"));
        assert!(!valid_name("12345678901234567"));
        assert!(valid_ip("192.168.0.1"));
        assert!(valid_ip("::1"));
        assert!(!valid_ip("192.168.0.1; stop"));
        assert!(!valid_ip("abc"));
    }

    #[test]
    fn list_read_tells_missing_empty_broken() {
        let d = std::env::temp_dir().join(format!("mlw-players-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // 없음 → 빈 목록 (처음 쓰는 것이니 새로 만들어도 된다)
        assert_eq!(read_list_checked(&d.join("none.json")).unwrap().len(), 0);
        // 정상·BOM·빈 파일
        std::fs::write(d.join("ok.json"), br#"[{"name":"A"},{"name":"B"}]"#).unwrap();
        assert_eq!(read_list_checked(&d.join("ok.json")).unwrap().len(), 2);
        std::fs::write(d.join("bom.json"), b"\xEF\xBB\xBF[{\"name\":\"A\"}]").unwrap();
        assert_eq!(read_list_checked(&d.join("bom.json")).unwrap().len(), 1);
        std::fs::write(d.join("empty.json"), b"  \n").unwrap();
        assert_eq!(read_list_checked(&d.join("empty.json")).unwrap().len(), 0);
        // 손으로 고치다 깨짐·배열이 아님·UTF-8이 아님 → 오류 (저장하면 앞의 사람이 사라진다)
        for (n, body) in [("cut.json", &b"[{\"name\":\"A\"},{\"name\":"[..]), ("obj.json", &b"{\"name\":\"A\"}"[..]), ("ansi.json", &[b'[', 0xB0, 0xA1, b']'][..])] {
            std::fs::write(d.join(n), body).unwrap();
            let e = read_list_checked(&d.join(n)).unwrap_err();
            assert!(e.contains("깨져") && e.contains(n), "{e}");
        }
        // 못 읽음(파일 자리에 폴더) → 오류
        std::fs::create_dir_all(d.join("dir.json")).unwrap();
        assert!(read_list_checked(&d.join("dir.json")).unwrap_err().contains("읽지 못했어요"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn commands() {
        assert_eq!(command_for("op_add", "Steve", "").unwrap(), "op Steve");
        assert_eq!(command_for("op_remove", "Steve", "").unwrap(), "deop Steve");
        assert_eq!(command_for("ban_add", "Steve", "").unwrap(), "ban Steve");
        assert_eq!(command_for("ban_add", "Steve", "griefing").unwrap(), "ban Steve griefing");
        assert_eq!(command_for("ip_ban_remove", "1.2.3.4", "").unwrap(), "pardon-ip 1.2.3.4");
        assert!(command_for("op_add;stop", "x", "").is_none());
        // 이유의 줄바꿈 같은 제어 문자는 빠진다 (명령이 두 줄로 나뉘지 않게)
        assert_eq!(command_for("ban_add", "Steve", "a\nstop").unwrap(), "ban Steve astop");
    }
}
