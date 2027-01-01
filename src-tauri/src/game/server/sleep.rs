// 친구가 켤 수 있는 서버 (Q): "친구가 켤 수 있게"를 켠 서버는 꺼져 있는 동안 런처가 그 포트를 대신 지킨다 (잠자는 중).
// - 마인크래프트가 상태를 물으면 "잠자는 중" + 한 번만 쓰는 값(nonce)을 담아 답한다. 그냥 접속하면 안내 글을 보이고 끊는다.
// - 우리 런처(game/perf/wake.rs)가 같은 연결에서 HMAC-SHA256(열쇠, nonce)을 보내면 맞을 때만 포트를 놓고 서버를 켠다.
//   열쇠는 서버 설정의 "친구에게 줄 링크"에만 담기고, 연결로는 열쇠 자체가 오가지 않는다 (nonce가 매번 달라 엿들어 다시 보내도 안 된다).
// - 플레이어가 없는 채로 10분이 지나면 서버를 끄고 다시 잠자는 중으로 돌아간다.
// - 이 PC와 런처(트레이 포함)가 켜져 있을 때만 된다. 잠자는 동안 공유기 포트(UPnP)·playit도 열어 둔다 (그 서버에서 켠 것만).
// 막기: 한 패킷 1KB, 연결 하나 5초, 동시에 32개(넘으면 가장 오래된 연결을 끊는다), 같은 IP가 10분에 5번 틀리면 10분 동안 무시.
use super::model::{self, ServerInfo};
use super::run;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

pub const WAKE_PACKET: u32 = 0x7A;
const MAX_PACKET: usize = 1024;
const CONN_LIMIT: Duration = Duration::from_secs(5);
const MAX_CONNS: usize = 32;
const FAIL_WINDOW: Duration = Duration::from_secs(600);
const MAX_FAILS: usize = 5;
pub const IDLE_STOP: Duration = Duration::from_secs(600);
pub const KEY_RE: &str = r"^[A-Za-z0-9_-]{43}$";

struct Sleeper {
    port: u16,
    stop: CancellationToken,
    done: Option<tokio::sync::oneshot::Receiver<()>>,
    error: Option<String>,
}

static SLEEPING: LazyLock<Mutex<HashMap<String, Sleeper>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static FAILS: LazyLock<Mutex<HashMap<IpAddr, Vec<Instant>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
// 런처를 끄는 중이면 true: 이때부터는 새로 지키지도(arm), 친구 요청으로 켜지도(do_wake) 않는다 (shutdown.rs)
static CLOSING: AtomicBool = AtomicBool::new(false);
static EMPTY_SINCE: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// ---- 같이 쓰는 부품 (친구 쪽 wake.rs도 쓴다) ----
pub fn new_key() -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

pub fn key_ok(k: &str) -> bool {
    crate::re!(KEY_RE).is_match(k)
}

pub fn hmac(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let pad = |b: u8| k.iter().map(|x| x ^ b).collect::<Vec<u8>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(msg).finalize();
    Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize().to_vec()
}

// 친구가 보낼 답: hex(HMAC(열쇠, "mylauncher-wake|" + nonce))
pub fn proof(key: &str, nonce: &str) -> String {
    hex::encode(hmac(key.as_bytes(), format!("mylauncher-wake|{nonce}").as_bytes()))
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn packet(id: u32, body: &[u8]) -> Vec<u8> {
    let mut p = crate::home::server::encode_varint(id);
    p.extend(body);
    let mut out = crate::home::server::encode_varint(p.len() as u32);
    out.extend(p);
    out
}

pub fn string(s: &str) -> Vec<u8> {
    let mut v = crate::home::server::encode_varint(s.len() as u32);
    v.extend(s.as_bytes());
    v
}

// 패킷 하나 읽기 → (id, 몸통)
pub async fn read_packet(s: &mut TcpStream, max: usize) -> Option<(u32, Vec<u8>)> {
    let mut len_buf = vec![];
    let len = loop {
        let b = s.read_u8().await.ok()?;
        len_buf.push(b);
        if let Ok(Some((n, _))) = crate::home::server::read_varint(&len_buf, 0) {
            break n;
        }
        if len_buf.len() >= 3 {
            return None;
        }
    };
    if len == 0 || len > max {
        return None;
    }
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).await.ok()?;
    let (id, n) = crate::home::server::read_varint(&body, 0).ok()??;
    Some((id as u32, body[n..].to_vec()))
}

pub fn read_string(b: &[u8], at: usize, max: usize) -> Option<(String, usize)> {
    let (len, n) = crate::home::server::read_varint(b, at).ok()??;
    let start = at + n;
    if len > max || start + len > b.len() {
        return None;
    }
    Some((String::from_utf8(b[start..start + len].to_vec()).ok()?, start + len))
}

// ---- 잠자는 동안의 상태 응답 ----
pub fn sleep_status(protocol: i64, nonce: &str) -> Value {
    json!({
        "version": { "name": "잠자는 중", "protocol": protocol },
        "players": { "max": 0, "online": 0 },
        "description": { "text": "잠자는 중이에요 · MyLauncher에서 [서버 켜기]로 켤 수 있어요" },
        "mylauncherSleep": { "v": 1, "nonce": nonce }
    })
}

// 이 PC 안(127.0.0.1·::1, IPv4로 감싼 ::ffff:127.0.0.1 포함)에서 온 연결은 틀린 횟수를 세지도 막지도 않는다.
// playit은 밖의 손님을 이 PC의 127.0.0.1로 이어 주어서, 한 명이 5번 틀리면 모든 손님이 같이 막히기 때문이다.
// (열쇠가 256비트라 알아맞힐 수 없고, 동시 연결 수·시간 제한은 그대로 걸려 있다)
fn counts_fails(ip: IpAddr) -> bool {
    !ip.to_canonical().is_loopback()
}

fn too_many_fails(ip: IpAddr, now: Instant) -> bool {
    if !counts_fails(ip) {
        return false;
    }
    let mut m = FAILS.lock().unwrap();
    let list = m.entry(ip).or_default();
    list.retain(|t| now.duration_since(*t) < FAIL_WINDOW);
    list.len() >= MAX_FAILS
}

fn add_fail(ip: IpAddr) {
    if !counts_fails(ip) {
        return;
    }
    FAILS.lock().unwrap().entry(ip).or_default().push(Instant::now());
}

// ---- 켜기·끄기 ----
pub fn eligible(i: &ServerInfo) -> bool {
    i.remote_start && key_ok(&i.remote_key) && i.installed && i.pack_pending.is_none() && i.eula_accepted
}

// 화면에 알림 (lib/play/serverStore.ts가 sleeping·sleepError를 맞춘다)
pub fn emit(app: &AppHandle, id: &str) {
    let _ = app.emit("server:sleep", json!({ "id": id, "sleeping": is_sleeping(id), "error": error_of(id) }));
}

pub fn is_sleeping(id: &str) -> bool {
    SLEEPING.lock().unwrap().get(id).is_some_and(|s| !s.stop.is_cancelled() && s.error.is_none())
}

pub fn error_of(id: &str) -> Option<String> {
    SLEEPING.lock().unwrap().get(id).and_then(|s| s.error.clone())
}

// 서버가 꺼져 있고 "친구가 켤 수 있게"면 포트를 지키기 시작한다
pub async fn arm(app: &AppHandle, id: &str) {
    if is_closing() {
        return; // 런처를 끄는 중
    }
    let Some(info) = model::read(id) else { return };
    if !eligible(&info) || run::state_of(id).is_some() || run::is_installing(id) {
        return;
    }
    if SLEEPING.lock().unwrap().get(id).is_some_and(|s| s.port == info.port && !s.stop.is_cancelled() && s.error.is_none()) {
        return;
    }
    disarm(id).await;
    let listener = match TcpListener::bind(("0.0.0.0", info.port)).await {
        Ok(l) => l,
        Err(_) => {
            let msg = format!("포트 {}을(를) 다른 프로그램이 쓰고 있어서 친구가 켤 수 없어요.", info.port);
            {
                let mut map = SLEEPING.lock().unwrap();
                if map.get(id).is_some_and(|s| s.port == info.port && s.error.is_none()) {
                    return; // 거의 같이 부른 다른 arm이 이미 지킨다: 그 지킴이를 오류로 덮으면 포트를 놓을 길이 없어진다
                }
                map.insert(id.to_string(), Sleeper { port: info.port, stop: CancellationToken::new(), done: None, error: Some(msg) });
            }
            emit(app, id);
            close_unused(app, id).await; // 열어 둔 공유기·playit이 그 프로그램으로 이어지지 않게 닫는다
            return;
        }
    };
    let stop = CancellationToken::new();
    let (tx, rx) = tokio::sync::oneshot::channel();
    SLEEPING.lock().unwrap().insert(id.to_string(), Sleeper { port: info.port, stop: stop.clone(), done: Some(rx), error: None });
    // 포트를 잡는 사이에 서버를 켜기 시작했으면 바로 놓는다 (start는 자리를 잡은 뒤 disarm을 부르므로 둘 중 하나는 꼭 서로를 본다)
    if run::state_of(id).is_some() {
        drop(listener);
        SLEEPING.lock().unwrap().remove(id);
        return;
    }
    if info.upnp {
        super::upnp::open(app, id, info.port);
    }
    if info.playit {
        super::playit::open(app, id, info.port);
    }
    let id2 = id.to_string();
    tauri::async_runtime::spawn(async move {
        serve(&id2, listener, &stop).await;
        let _ = tx.send(());
    });
    emit(app, id);
}

// 런처를 끄기 시작했다: 이제부터 새로 지키지 않고 친구가 켜 달라고 해도 켜지 않는다
pub fn begin_closing() {
    CLOSING.store(true, Ordering::SeqCst);
}

// 끄려다 만 경우(업데이트 설치 프로그램을 켜지 못함): 다시 지킨다
pub async fn resume(app: &AppHandle) {
    CLOSING.store(false, Ordering::SeqCst);
    for s in model::list() {
        arm(app, &s.id).await;
    }
}

pub fn is_closing() -> bool {
    CLOSING.load(Ordering::SeqCst)
}

// 잠자는 서버가 있나 (오류로 못 지키는 것은 포트를 잡고 있지 않으니 세지 않는다)
pub fn any_sleeping() -> bool {
    SLEEPING.lock().unwrap().values().any(|s| s.error.is_none())
}

// 지키던 포트를 모두 놓는다 (런처를 끌 때). 하나가 느려도 다른 것이 기다리지 않게 함께 놓는다.
pub async fn disarm_all() {
    let ids: Vec<String> = SLEEPING.lock().unwrap().keys().cloned().collect();
    futures_util::future::join_all(ids.iter().map(|id| disarm(id))).await;
}

// 포트를 놓는다 (서버를 켜기 직전·설정을 끌 때·지울 때)
pub async fn disarm(id: &str) {
    let s = SLEEPING.lock().unwrap().remove(id);
    if let Some(mut s) = s {
        s.stop.cancel();
        if let Some(rx) = s.done.take() {
            let _ = tokio::time::timeout(Duration::from_secs(3), rx).await;
        }
    }
}

// 설정을 바꾼 뒤: 꺼져 있는 서버면 다시 맞춘다. 꺼 두었으면 잠자는 동안 연 공유기·playit도 닫는다.
pub async fn refresh(app: &AppHandle, id: &str) {
    if run::state_of(id).is_some() {
        return;
    }
    disarm(id).await;
    arm(app, id).await; // 켜 둔 공유기·playit도 arm이 (다시) 연다
    close_unused(app, id).await;
    emit(app, id);
}

// 꺼져 있는 서버가 밖으로 열어 둔 것 중 이제 안 쓰는 것을 닫는다 (arm은 열기만 한다).
// 켜져 있거나 켜는 중이면 건드리지 않는다: 그 서버가 쓰고 있다. 하나를 닫는 사이에 켤 수도 있어 닫기 직전마다 다시 본다.
pub async fn close_unused(app: &AppHandle, id: &str) {
    let unused = || {
        let (close_upnp, close_playit) = to_close(model::read(id).as_ref(), error_of(id).is_some());
        let off = run::state_of(id).is_none();
        (off && close_upnp, off && close_playit)
    };
    if unused().0 {
        super::upnp::close(app, id).await;
    }
    if unused().1 {
        super::playit::close(app, id).await;
    }
}

// 꺼진 서버의 설정 → (공유기를 닫을까, playit을 닫을까). 잠자며 지킬 수 없으면 둘 다, 지킬 수 있으면 꺼 둔 것만 닫는다.
fn to_close(info: Option<&ServerInfo>, port_taken: bool) -> (bool, bool) {
    match info.filter(|i| eligible(i) && !port_taken) {
        Some(i) => (!i.upnp, !i.playit),
        None => (true, true),
    }
}

async fn serve(id: &str, listener: TcpListener, stop: &CancellationToken) {
    let (for_key, for_wake) = (id.to_string(), id.to_string());
    serve_with(listener, stop, move || model::read(&for_key).map(|i| i.remote_key).unwrap_or_default(), move || wake(&for_wake)).await
}

// 연결은 한 번에 MAX_CONNS개까지. 자리가 차면 새 연결을 버리지 않고 가장 오래된 연결을 끊는다:
// 아무 말 없이 자리만 차지하는 연결들 때문에 친구가 못 켜는 일이 없게. (친구의 물음은 몇 번 주고받으면 끝나서 금방 자리를 비운다)
async fn serve_with<K, W>(listener: TcpListener, stop: &CancellationToken, key_of: K, on_wake: W)
where
    K: Fn() -> String + Clone + Send + 'static,
    W: Fn() + Clone + Send + Sync + 'static,
{
    let mut conns: VecDeque<tokio::task::AbortHandle> = VecDeque::new(); // 오래된 것이 앞
    loop {
        let (sock, peer) = tokio::select! {
            biased; // 맞는 친구가 왔으면 더 받지 않는다 (그 친구의 연결도 끊기지 않게)
            _ = stop.cancelled() => return,
            r = listener.accept() => match r { Ok(v) => v, Err(_) => continue },
        };
        if too_many_fails(peer.ip(), Instant::now()) {
            continue;
        }
        conns.retain(|c| !c.is_finished());
        if conns.len() >= MAX_CONNS {
            if let Some(oldest) = conns.pop_front() {
                oldest.abort();
            }
        }
        let (key_of, on_wake, stop) = (key_of.clone(), on_wake.clone(), stop.clone());
        let task = tauri::async_runtime::spawn(async move {
            let accepted = || {
                if !stop.is_cancelled() {
                    stop.cancel(); // 다른 연결은 더 받지 않는다
                    on_wake();
                }
            };
            let _ = tokio::time::timeout(CONN_LIMIT, handle(sock, peer.ip(), key_of, accepted)).await;
        });
        conns.push_back(task.inner().abort_handle());
    }
}

// 연결 하나. Some(true)면 맞는 친구가 켜 달라고 했다.
// accepted: 열쇠가 맞으면 답하기 전에 바로 부른다 (답하는 사이 연결이 끊기거나 시간이 지나도 켜 달라는 말을 잃지 않게)
async fn handle<K: Fn() -> String>(mut s: TcpStream, ip: IpAddr, key_of: K, accepted: impl FnOnce()) -> Option<bool> {
    let (hid, hs) = read_packet(&mut s, MAX_PACKET).await?;
    if hid != 0 {
        return None;
    }
    let (protocol, n) = crate::home::server::read_varint(&hs, 0).ok()??;
    let (_host, at) = read_string(&hs, n, 255)?;
    let (next, _) = crate::home::server::read_varint(&hs, at + 2).ok()??;
    match next {
        1 => {
            let (rid, _) = read_packet(&mut s, MAX_PACKET).await?;
            if rid != 0 {
                return None;
            }
            let nonce = hex::encode(rand::random::<[u8; 16]>());
            s.write_all(&packet(0, &string(&sleep_status(protocol as i64, &nonce).to_string()))).await.ok()?;
            let (pid, body) = read_packet(&mut s, MAX_PACKET).await?;
            if pid == 1 && body.len() == 8 {
                let _ = s.write_all(&packet(1, &body)).await; // 보통 마인크래프트의 핑
                return Some(false);
            }
            if pid != WAKE_PACKET {
                return None;
            }
            let (got, _) = read_string(&body, 0, 128)?;
            let key = key_of();
            let ok = key_ok(&key) && same(&got, &proof(&key, &nonce));
            if ok {
                accepted();
            } else {
                add_fail(ip);
            }
            let reply = if ok { json!({ "ok": true }) } else { json!({ "ok": false, "error": "링크가 맞지 않아요. 서버 주인에게 새 링크를 받아 주세요." }) };
            let _ = s.write_all(&packet(WAKE_PACKET, &string(&reply.to_string()))).await;
            Some(ok)
        }
        2 => {
            let text = json!({ "text": "서버가 잠자는 중이에요. MyLauncher에서 [서버 켜기]를 누르거나 서버 주인에게 부탁해 주세요." }).to_string();
            let _ = s.write_all(&packet(0, &string(&text))).await;
            Some(false)
        }
        _ => None,
    }
}

// 맞는 친구가 켜 달라고 했다 → 켜기 줄에 넣는다. run::start를 여기서 바로 부르지 않는 까닭:
// start → (서버가 꺼지면) arm → serve → wake → start 고리가 되어 비동기 타입을 정할 수 없다. 그래서 start()의 줄이 켠다.
static WAKE_TX: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<String>> = std::sync::OnceLock::new();

fn wake(id: &str) {
    if is_closing() {
        return;
    }
    if let Some(tx) = WAKE_TX.get() {
        let _ = tx.send(id.to_string());
    }
}

async fn do_wake(app: &AppHandle, id: &str) {
    if is_closing() {
        return; // 줄에 이미 들어 있던 요청도 끄는 중에는 켜지 않는다
    }
    let busy = if run::world_op_active(id) {
        Some("월드를 다루는 중")
    } else if run::editing(id) {
        Some("모드나 파일을 바꾸는 중")
    } else {
        None
    };
    if let Some(why) = busy {
        run::launcher_line(app, id, &format!("친구가 서버를 켜려 했지만 {why}이라 켜지 않았어요."));
        arm(app, id).await; // 친구의 연결을 받고 멈춘 지킴이를 다시 세운다
        return;
    }
    disarm(id).await;
    emit(app, id);
    run::launcher_line(app, id, "친구가 서버를 켰어요.");
    {
        use tauri_plugin_notification::NotificationExt;
        let name = model::read(id).map(|i| i.name).unwrap_or_default();
        let _ = app.notification().builder().title("친구가 서버를 켰어요").body(format!("'{name}' 서버를 켜는 중이에요. 아무도 없으면 10분 뒤 꺼져요.")).show();
    }
    let r = run::start(app, id).await;
    if r["ok"] != true {
        run::launcher_line(app, id, &format!("친구가 켜려 했지만 켜지 못했어요: {}", r["error"].as_str().unwrap_or("?")));
        arm(app, id).await;
    }
}

// 서버가 꺼진 뒤 (run.rs supervise). 잠자는 중으로 돌아가면 공유기·playit은 닫지 않는다.
pub fn keeps_open(id: &str) -> bool {
    model::read(id).is_some_and(|i| eligible(&i))
}

// 아무도 없이 10분이면 끌지: (지금 사람 수, 처음 비게 된 때) → 끌 때가 되었나
pub fn idle_due(players: usize, empty_since: Option<Instant>, now: Instant) -> bool {
    players == 0 && empty_since.is_some_and(|t| now.duration_since(t) >= IDLE_STOP)
}

// 런처를 켤 때 한 번: 잠재울 서버를 잠재우고, 1분마다 빈 서버를 끈다
pub fn start(app: AppHandle) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    if WAKE_TX.set(tx).is_err() {
        return;
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(id) = rx.recv().await {
            do_wake(&app2, &id).await;
        }
    });
    tauri::async_runtime::spawn(async move {
        for s in model::list() {
            arm(&app, &s.id).await;
        }
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let now = Instant::now();
            for s in model::list().into_iter().filter(|s| s.remote_start) {
                let Some((state, players)) = run::state_of(&s.id) else {
                    EMPTY_SINCE.lock().unwrap().remove(&s.id);
                    continue;
                };
                // 다시 찾은 서버는 접속자를 알 수 없으니 "비었다"고 보고 끄지 않는다
                if state != run::State::Running || !players.is_empty() || run::is_found(&s.id) {
                    EMPTY_SINCE.lock().unwrap().remove(&s.id);
                    continue;
                }
                let since = *EMPTY_SINCE.lock().unwrap().entry(s.id.clone()).or_insert(now);
                if idle_due(players.len(), Some(since), now) {
                    EMPTY_SINCE.lock().unwrap().remove(&s.id);
                    run::launcher_line(&app, &s.id, "10분 동안 아무도 없어서 서버를 껐어요. 친구가 다시 켤 수 있어요.");
                    run::stop(&app, &s.id);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeping_closes_only_what_is_unused() {
        let info = |upnp, playit| ServerInfo { remote_start: true, remote_key: new_key(), installed: true, eula_accepted: true, upnp, playit, ..Default::default() };
        assert_eq!(to_close(Some(&info(true, true)), false), (false, false));
        assert_eq!(to_close(Some(&info(false, true)), false), (true, false));
        assert_eq!(to_close(Some(&info(true, false)), false), (false, true));
        assert_eq!(to_close(Some(&info(false, false)), false), (true, true));
        // 잠자며 지킬 수 없으면(친구가 켜기를 끔·지워짐·다른 프로그램이 포트를 씀) 모두 닫는다
        assert_eq!(to_close(Some(&ServerInfo { remote_start: false, ..info(true, true) }), false), (true, true));
        assert_eq!(to_close(None, false), (true, true));
        assert_eq!(to_close(Some(&info(true, true)), true), (true, true));
    }

    #[test]
    fn unfinished_pack_server_is_not_woken() {
        let mut i = ServerInfo { remote_start: true, remote_key: new_key(), installed: true, eula_accepted: true, ..Default::default() };
        assert!(eligible(&i));
        i.pack_pending = Some(Default::default());
        assert!(!eligible(&i));
    }

    #[test]
    fn hmac_matches_rfc4231() {
        // RFC 4231 시험 2
        let h = hmac(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(hex::encode(h), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        let k = new_key();
        assert!(key_ok(&k) && k != new_key());
        assert!(!key_ok("short") && !key_ok(&format!("{k}=")));
        assert_ne!(proof(&k, "a"), proof(&k, "b"));
        assert!(same(&proof(&k, "a"), &proof(&k, "a")) && !same("ab", "abc"));
    }

    // 런처의 상태 확인(홈·자동 접속)은 잠자는 서버를 꺼진 것으로 본다
    #[test]
    fn sleeping_is_offline_for_status() {
        let p = packet(0, &string(&sleep_status(763, "00112233445566778899aabbccddeeff").to_string()));
        let v = crate::home::server::parse_status(&p).unwrap().unwrap();
        assert_eq!((v["online"].as_bool(), v["reason"].as_str()), (Some(false), Some("sleeping")));
    }

    #[test]
    fn idle_rule() {
        let t = Instant::now();
        assert!(!idle_due(0, None, t));
        assert!(!idle_due(0, Some(t), t + Duration::from_secs(599)));
        assert!(idle_due(0, Some(t), t + IDLE_STOP));
        assert!(!idle_due(1, Some(t), t + IDLE_STOP * 2));
    }

    // playit 손님은 모두 127.0.0.1로 들어온다: 이 PC 안 주소는 세지도 막지도 않는다
    #[test]
    fn loopback_failures_are_not_counted() {
        for s in ["127.0.0.1", "::1", "::ffff:127.0.0.1"] {
            let ip: IpAddr = s.parse().unwrap();
            for _ in 0..MAX_FAILS * 2 {
                add_fail(ip);
            }
            assert!(!too_many_fails(ip, Instant::now()), "{s}");
            assert!(FAILS.lock().unwrap().get(&ip).is_none(), "{s}");
        }
        // 바깥 주소(IPv4로 감싼 것 포함)는 그대로 센다
        let ip: IpAddr = "::ffff:203.0.113.77".parse().unwrap();
        assert!(counts_fails(ip) && counts_fails("198.51.100.1".parse().unwrap()));
    }

    #[test]
    fn failures_block_an_ip() {
        let ip: IpAddr = "203.0.113.9".parse().unwrap();
        for _ in 0..MAX_FAILS {
            assert!(!too_many_fails(ip, Instant::now()));
            add_fail(ip);
        }
        assert!(too_many_fails(ip, Instant::now()));
        assert!(!too_many_fails(ip, Instant::now() + FAIL_WINDOW));
    }

    // 진짜 연결로: 상태 → 틀린 답은 거부, 맞는 답은 켜기. 그냥 접속은 안내 글.
    // 조용한 연결(아무 말 없음·첫인사만 하고 멈춤)이 자리를 다 차지해도 친구는 바로 켤 수 있다
    #[tokio::test]
    async fn silent_connections_do_not_block_friends() {
        use std::sync::{atomic::AtomicUsize, Arc};
        let key = new_key();
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let (k, woke, stop) = (key.clone(), Arc::new(AtomicUsize::new(0)), CancellationToken::new());
        let (w, st) = (woke.clone(), stop.clone());
        let server = tokio::spawn(async move { serve_with(l, &st, move || k.clone(), move || _ = w.fetch_add(1, Ordering::SeqCst)).await });
        let mut hello = crate::home::server::encode_varint(763);
        hello.extend(string("127.0.0.1"));
        hello.extend(port.to_be_bytes());
        hello.extend(crate::home::server::encode_varint(1));
        let mut silent = vec![];
        for i in 0..MAX_CONNS + 8 {
            let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            if i % 2 == 0 {
                let _ = s.write_all(&packet(0, &hello)).await;
                let _ = s.write_all(&packet(0, &[])).await;
            }
            silent.push(s);
        }
        let began = Instant::now();
        assert!(matches!(crate::game::wake::probe_wake("127.0.0.1", port, &new_key()).await, crate::game::wake::Probe::Denied(_)));
        assert_eq!(crate::game::wake::probe_wake("127.0.0.1", port, &key).await, crate::game::wake::Probe::Woke);
        assert!(began.elapsed() < CONN_LIMIT, "조용한 연결이 끝나기를 기다렸다");
        server.await.unwrap(); // 맞는 친구가 오면 지키기를 끝낸다
        assert_eq!(woke.load(Ordering::SeqCst), 1);
        // 가장 오래된 연결은 끊겼다
        let mut buf = [0u8; 1];
        assert!(!matches!(tokio::time::timeout(Duration::from_secs(1), silent[1].read(&mut buf)).await, Ok(Ok(1)) | Err(_)));
    }

    #[tokio::test]
    async fn sleeping_port_answers() {
        let key = new_key();
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let k2 = key.clone();
        let server = tokio::spawn(async move {
            let mut out = vec![];
            for _ in 0..3 {
                let (s, p) = l.accept().await.unwrap();
                let k = k2.clone();
                out.push(handle(s, p.ip(), move || k.clone(), || {}).await);
            }
            out
        });
        let wrong = crate::game::wake::probe_wake("127.0.0.1", port, &new_key()).await;
        let right = crate::game::wake::probe_wake("127.0.0.1", port, &key).await;
        // 그냥 마인크래프트 접속(로그인)
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut hs = crate::home::server::encode_varint(763);
        hs.extend(string("127.0.0.1"));
        hs.extend(port.to_be_bytes());
        hs.extend(crate::home::server::encode_varint(2));
        s.write_all(&packet(0, &hs)).await.unwrap();
        let (id, body) = read_packet(&mut s, 4096).await.unwrap();
        let (text, _) = read_string(&body, 0, 4096).unwrap();
        assert_eq!(id, 0);
        assert!(text.contains("잠자는 중"));
        assert_eq!(server.await.unwrap(), vec![Some(false), Some(true), Some(false)]);
        assert!(matches!(wrong, crate::game::wake::Probe::Denied(_)), "{wrong:?}");
        assert_eq!(right, crate::game::wake::Probe::Woke);
    }
}
