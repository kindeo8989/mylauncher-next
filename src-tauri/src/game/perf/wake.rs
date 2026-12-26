// 친구 서버 켜기 (Q, 친구 쪽): 서버 주인이 준 링크 mylauncher://wake?server=<주소>&key=<열쇠>를 저장해 두고,
// 그 서버가 잠자는 중(game/server/sleep.rs)이면 인스턴스 개요의 [서버 켜기]로 켠다.
// 켜기: 상태를 물어 받은 한 번용 값(nonce)에 HMAC(열쇠)를 같은 연결로 보낸다 → 주인 런처가 확인하고 서버를 켠다.
// 그 뒤 10초마다 상태 확인(15분까지) → 켜지면 Windows 알림 + `server:woke` (자동 접속이 켜져 있으면 화면이 게임을 켠다).
// 같은 서버로는 1분에 한 번. 열쇠는 <데이터>/server-keys.json에만 두고 로그에 남기지 않는다.
use crate::core::{dpapi, jsonfile, paths};
use crate::game::server::sleep;
use crate::game::{autoconnect, instance};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

const FILE: &str = "server-keys.json";
pub const LIMIT: Duration = Duration::from_secs(60);
const WATCH_EVERY: Duration = Duration::from_secs(10);
const WATCH_FOR: Duration = Duration::from_secs(15 * 60);
const MAX_KEYS: usize = 50;

static LAST_SENT: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
static WATCHING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

#[derive(Debug, PartialEq)]
pub enum Probe {
    Woke,           // 주인 런처가 받아서 켜는 중
    Online,         // 이미 켜져 있음
    NotSleeping,    // 답은 하는데 우리 런처가 지키는 서버가 아님
    Offline,        // 연결 안 됨 (주인 PC·런처가 꺼져 있음)
    Unsure,         // 연결 안 됨 + 도메인의 SRV를 확인하지 못해 자리가 맞는지 모름
    Denied(String), // 열쇠가 틀림 등
}

// 1분 제한: 보내도 되면 Ok, 아니면 남은 초
pub fn may_send(last: Option<Instant>, now: Instant) -> Result<(), u64> {
    match last.map(|l| now.saturating_duration_since(l)) {
        Some(d) if d < LIMIT => Err((LIMIT - d).as_secs().max(1)),
        _ => Ok(()),
    }
}

// 잠자는 서버에 켜 달라고 하기 (한 연결로 상태 → nonce → 답)
pub async fn probe_wake(host: &str, port: u16, key: &str) -> Probe {
    let t = crate::home::server::find_target(host, port).await; // 상태 확인과 같은 곳으로 간다 (도메인의 SRV)
    let run = async {
        let Ok(mut s) = tokio::net::TcpStream::connect((t.host.as_str(), t.port)).await else { return Probe::Offline };
        if s.write_all(&crate::home::server::build_request(host, port)).await.is_err() {
            return Probe::Offline;
        }
        let Some((0, body)) = sleep::read_packet(&mut s, 64 * 1024).await else { return Probe::Offline };
        let Some((text, _)) = sleep::read_string(&body, 0, 64 * 1024) else { return Probe::Offline };
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let Some(nonce) = v["mylauncherSleep"]["nonce"].as_str().filter(|n| crate::re!(r"^[0-9a-f]{32}$").is_match(n)) else {
            return if v.is_object() { Probe::Online } else { Probe::NotSleeping };
        };
        if s.write_all(&sleep::packet(sleep::WAKE_PACKET, &sleep::string(&sleep::proof(key, nonce)))).await.is_err() {
            return Probe::Offline;
        }
        let Some((id, body)) = sleep::read_packet(&mut s, 4096).await else { return Probe::Denied("답이 없어요.".into()) };
        let reply: Value = sleep::read_string(&body, 0, 4096).and_then(|(t, _)| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        if id == sleep::WAKE_PACKET && reply["ok"] == true {
            Probe::Woke
        } else {
            Probe::Denied(reply["error"].as_str().unwrap_or("서버가 받지 않았어요.").chars().take(200).collect())
        }
    };
    match tokio::time::timeout(Duration::from_secs(8), run).await.unwrap_or(Probe::Offline) {
        Probe::Offline if !t.sure => Probe::Unsure,
        p => p,
    }
}

fn file() -> std::path::PathBuf {
    paths::user_data().join(FILE)
}

// 열쇠 파일은 윈도우 암호화(DPAPI)로 잠가 저장한다. 옛 버전이 평문 JSON({...})으로 저장한 파일도 읽고, 다음 저장 때 잠근 형식으로 바꾼다.
fn load(f: &Path) -> BTreeMap<String, String> {
    let Ok(bytes) = std::fs::read(f) else { return BTreeMap::new() };
    let plain = if bytes.trim_ascii_start().starts_with(b"{") || bytes.starts_with(b"\xEF\xBB\xBF") { Some(bytes) } else { dpapi::unprotect(&bytes).ok() };
    plain.and_then(|p| serde_json::from_slice(p.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&p)).ok()).unwrap_or_default()
}

fn save(f: &Path, all: &BTreeMap<String, String>) -> Result<(), String> {
    let json = serde_json::to_vec(all).map_err(|e| e.to_string())?;
    let enc = dpapi::protect(&json).map_err(|_| "이 PC에서는 암호화 저장을 쓸 수 없어 열쇠를 저장하지 않아요.".to_string())?;
    jsonfile::write_atomic(f, &enc)
}

fn key_in(f: &Path, addr: &str) -> Option<String> {
    load(f).get(addr).filter(|k| sleep::key_ok(k)).cloned()
}

pub fn key_for(addr: &str) -> Option<String> {
    key_in(&file(), addr)
}

// replace가 false이고 그 서버에 다른 열쇠가 이미 있으면 덮어쓰지 않고 exists로 알린다 (화면이 "바꿀까요?"를 묻고 true로 다시 부른다).
// 같은 열쇠를 다시 저장하는 것과 열쇠 지우기(key가 빈 글자)는 묻지 않는다.
fn set_in(f: &Path, server: &str, key: &str, replace: bool) -> Value {
    let Some(addr) = instance::clean_server_address(server) else { return json!({ "ok": false, "error": "서버 주소가 올바르지 않아요." }) };
    let mut all = load(f);
    if key.is_empty() {
        all.remove(&addr);
    } else {
        if !sleep::key_ok(key) {
            return json!({ "ok": false, "error": "링크가 올바르지 않아요." });
        }
        if !all.contains_key(&addr) && all.len() >= MAX_KEYS {
            return json!({ "ok": false, "error": "저장한 서버가 너무 많아요." });
        }
        if !replace && all.get(&addr).is_some_and(|old| sleep::key_ok(old) && old != key) {
            return json!({ "ok": false, "exists": true, "server": addr });
        }
        all.insert(addr.clone(), key.to_string());
    }
    match save(f, &all) {
        Ok(()) => json!({ "ok": true, "server": addr }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 이 인스턴스가 자동 접속하는 주소 (game/session.rs와 같은 규칙)
fn address_of(id: &str) -> Option<String> {
    let inst = instance::read(id)?;
    if inst.managed.as_deref() == Some(instance::MANAGED_RPG) {
        let a = crate::update::config::server_address();
        return Some(format!("{}:{}", a.0, a.1));
    }
    inst.settings.auto_connect.clone()
}

// 링크로 받은 열쇠 저장 (화면이 [저장]을 눌렀을 때만). 다른 열쇠가 이미 있으면 exists로 답하고, 화면이 "바꿀까요?"를 물은 뒤 replace=true로 다시 부른다.
#[tauri::command]
pub fn wake_set(server: String, key: String, replace: Option<bool>) -> Value {
    set_in(&file(), &server, &key, replace == Some(true))
}

// 개요 카드: 주소, 열쇠가 있는지, 상태 (online | sleeping | offline)
#[tauri::command]
pub async fn wake_info(id: String) -> Value {
    let Some(addr) = address_of(&id) else { return json!({ "ok": true, "server": null }) };
    if key_for(&addr).is_none() {
        return json!({ "ok": true, "server": addr, "hasKey": false });
    }
    let state = match autoconnect::split_address(&addr) {
        Some((h, p)) => match tokio::time::timeout(Duration::from_secs(4), crate::home::server::check(&h, p)).await {
            Ok(v) if v["online"] == true => "online",
            Ok(v) if v["reason"] == "sleeping" => "sleeping",
            _ => "offline",
        },
        None => "offline",
    };
    let watching = WATCHING.lock().unwrap().as_ref().is_some_and(|w| w.contains(&addr));
    json!({ "ok": true, "server": addr, "hasKey": true, "state": state, "watching": watching })
}

// [서버 켜기]
#[tauri::command]
pub async fn wake_request(app: AppHandle, id: String) -> Value {
    let Some(addr) = address_of(&id) else { return json!({ "ok": false, "error": "이 인스턴스에는 자동 접속 서버가 없어요." }) };
    let Some(key) = key_for(&addr) else { return json!({ "ok": false, "error": "이 서버를 켤 링크가 없어요. 서버 주인에게 링크를 받아 주세요." }) };
    let Some((host, port)) = autoconnect::split_address(&addr) else { return json!({ "ok": false, "error": "서버 주소가 올바르지 않아요." }) };
    {
        let mut g = LAST_SENT.lock().unwrap();
        let map = g.get_or_insert_with(HashMap::new);
        if let Err(left) = may_send(map.get(&addr).copied(), Instant::now()) {
            return json!({ "ok": false, "error": format!("방금 눌렀어요. {left}초 뒤에 다시 할 수 있어요.") });
        }
        map.insert(addr.clone(), Instant::now());
    }
    match probe_wake(&host, port, &key).await {
        Probe::Woke => {
            println!("서버 켜기: {addr} 서버를 켜 달라고 했어요");
            watch(app, id, addr.clone(), host, port);
            json!({ "ok": true, "server": addr })
        }
        Probe::Online => json!({ "ok": true, "server": addr, "already": true }),
        Probe::NotSleeping => json!({ "ok": false, "error": "이 서버는 런처로 켤 수 있는 상태가 아니에요." }),
        Probe::Offline => json!({ "ok": false, "error": "서버 주인의 PC나 런처가 꺼져 있어서 켤 수 없어요." }),
        Probe::Unsure => json!({ "ok": false, "error": "서버 주소를 확인하지 못했어요. 잠시 뒤 다시 해 주세요." }),
        Probe::Denied(e) => json!({ "ok": false, "error": e }),
    }
}

// every마다 상태를 확인해서 limit 안에 켜지면 true (확인 한 번은 5초까지)
pub async fn wait_online<F, Fut>(every: Duration, limit: Duration, mut check: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Value>,
{
    let start = Instant::now();
    while start.elapsed() < limit {
        tokio::time::sleep(every).await;
        if tokio::time::timeout(Duration::from_secs(5), check()).await.ok().is_some_and(|v| v["online"] == true) {
            return true;
        }
    }
    false
}

// 켜질 때까지 지켜보기 (같은 주소는 하나만)
fn watch(app: AppHandle, id: String, addr: String, host: String, port: u16) {
    if !WATCHING.lock().unwrap().get_or_insert_with(HashSet::new).insert(addr.clone()) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let online = wait_online(WATCH_EVERY, WATCH_FOR, || crate::home::server::check(&host, port)).await;
        if let Some(w) = WATCHING.lock().unwrap().as_mut() {
            w.remove(&addr);
        }
        if !online {
            let _ = app.emit("server:wake-timeout", json!({ "id": id, "server": addr }));
            return;
        }
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title("서버가 켜졌어요").body(format!("{addr} 서버가 켜졌어요.")).show();
        let auto = instance::read(&id).is_some_and(|inst| {
            let s = instance::effective_settings(&crate::game::settings::load(), &inst.settings);
            inst.managed.as_deref() != Some(instance::MANAGED_RPG) || s["autoConnect"] == true
        });
        let _ = app.emit("server:woke", json!({ "id": id, "server": addr, "autoJoin": auto }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_a_minute() {
        let t = Instant::now();
        assert!(may_send(None, t).is_ok());
        assert_eq!(may_send(Some(t), t + Duration::from_secs(15)), Err(45));
        assert!(may_send(Some(t), t + Duration::from_secs(59)).is_err());
        assert!(may_send(Some(t), t + LIMIT).is_ok());
    }

    #[tokio::test]
    async fn off_then_on() {
        let mut n = 0;
        let on = wait_online(Duration::from_millis(5), Duration::from_secs(2), || {
            n += 1;
            let online = n >= 3;
            async move { json!({ "online": online }) }
        })
        .await;
        assert!(on && n == 3);
        assert!(!wait_online(Duration::from_millis(5), Duration::from_millis(40), || async { json!({ "online": false }) }).await);
    }

    #[tokio::test]
    async fn nobody_listening_is_offline() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        assert_eq!(probe_wake("127.0.0.1", port, &sleep::new_key()).await, Probe::Offline);
    }

    #[test]
    fn keys_saved_per_server() {
        let tmp = std::env::temp_dir().join(format!("mlw-wake-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let f = tmp.join(FILE);
        let k = sleep::new_key();
        assert_eq!(set_in(&f, " play.example.com ", &k, false)["server"], "play.example.com");
        assert_eq!(key_in(&f, "play.example.com").as_deref(), Some(k.as_str()));
        assert_eq!(set_in(&f, "x.com", "short", false)["ok"], false);
        assert_eq!(set_in(&f, "../a", &k, false)["ok"], false);
        assert_eq!(set_in(&f, "play.example.com", "", false)["ok"], true);
        assert!(key_in(&f, "play.example.com").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn link_does_not_overwrite_a_saved_key_silently() {
        let tmp = std::env::temp_dir().join(format!("mlw-wake-replace-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let f = tmp.join(FILE);
        let (k1, k2) = (sleep::new_key(), sleep::new_key());
        assert_eq!(set_in(&f, "a.example.com", &k1, false)["ok"], true);
        // 같은 열쇠를 다시 저장하는 것은 그냥 된다
        assert_eq!(set_in(&f, "a.example.com", &k1, false)["ok"], true);
        // 다른 열쇠는 묻기 전에는 덮어쓰지 않는다
        let r = set_in(&f, "a.example.com", &k2, false);
        assert_eq!((r["ok"].clone(), r["exists"].clone(), r["server"].clone()), (json!(false), json!(true), json!("a.example.com")));
        assert_eq!(key_in(&f, "a.example.com").as_deref(), Some(k1.as_str()));
        // 바꾸겠다고 답한 뒤에만 바뀐다
        assert_eq!(set_in(&f, "a.example.com", &k2, true)["ok"], true);
        assert_eq!(key_in(&f, "a.example.com").as_deref(), Some(k2.as_str()));
        // 다른 서버는 영향이 없고, 지우기는 묻지 않는다
        assert_eq!(set_in(&f, "b.example.com", &k1, false)["ok"], true);
        assert_eq!(set_in(&f, "a.example.com", "", false)["ok"], true);
        assert!(key_in(&f, "a.example.com").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn keys_file_is_locked_and_old_plain_file_is_read() {
        let tmp = std::env::temp_dir().join(format!("mlw-wake-dpapi-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let f = tmp.join(FILE);
        let (k1, k2) = (sleep::new_key(), sleep::new_key());
        // 옛 평문 파일도 읽힌다
        std::fs::write(&f, format!("{{\"old.example.com\":\"{k1}\"}}")).unwrap();
        assert_eq!(key_in(&f, "old.example.com").as_deref(), Some(k1.as_str()));
        // 다음 저장 때 잠근 형식으로 바뀌고, 파일에 열쇠 글자가 그대로 보이지 않는다
        assert_eq!(set_in(&f, "new.example.com", &k2, false)["ok"], true);
        let raw = std::fs::read(&f).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains(&k1) && !String::from_utf8_lossy(&raw).contains(&k2));
        assert_eq!(key_in(&f, "old.example.com").as_deref(), Some(k1.as_str()));
        assert_eq!(key_in(&f, "new.example.com").as_deref(), Some(k2.as_str()));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
