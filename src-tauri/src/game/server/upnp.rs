// 공유기 포트 자동 열기(UPnP): 서버를 켜면 공유기에 "이 포트를 이 PC로 보내 줘"라고 요청하고, 끄면 닫는다.
// 서버 설정의 upnp가 켜진 서버만. 밖의 서비스에는 묻지 않는다 (외부 주소도 공유기에게 묻는다).
// 열어 둔 기간(lease)은 1시간이고 켜 있는 동안 20분마다 다시 연다 → 런처가 갑자기 꺼져도 1시간 뒤 공유기가 스스로 닫는다.
// (1시간을 받지 않는 공유기는 기간 없이 열고, 끌 때 닫는다.)
// 이벤트: server:upnp {id, status}
use igd_next::aio::tokio::{search_gateway, Tokio};
use igd_next::aio::Gateway;
use igd_next::{AddPortError, PortMappingProtocol, SearchOptions};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const LEASE_SECS: u32 = 3600;
const RENEW_EVERY: Duration = Duration::from_secs(20 * 60);
const SEARCH_TIMEOUT: Duration = Duration::from_secs(6);
const REMOVE_TIMEOUT: Duration = Duration::from_secs(4);
const DESCRIPTION: &str = "MyLauncher server";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: &'static str,     // "opening" | "open" | "failed"
    pub address: Option<String>, // 밖의 친구가 들어올 주소 (열렸을 때만)
    pub message: String,
}

struct Mapping {
    port: u16,
    stop: CancellationToken,
    done: Option<tokio::sync::oneshot::Receiver<()>>,
}

static MAPS: LazyLock<Mutex<HashMap<String, Mapping>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static STATUS: LazyLock<Mutex<HashMap<String, Status>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn status_of(id: &str) -> Option<Status> {
    STATUS.lock().unwrap().get(id).cloned()
}

fn set_status(app: &AppHandle, id: &str, s: Option<Status>) {
    {
        let mut map = STATUS.lock().unwrap();
        match &s {
            Some(v) => map.insert(id.to_string(), v.clone()),
            None => map.remove(id),
        };
    }
    let _ = app.emit("server:upnp", json!({ "id": id, "status": s }));
}

// 공유기가 알려 준 외부 주소가 인터넷에서 바로 닿는 주소인지. 아니면 공유기가 두 겹이거나 통신사가 주소를 나눠 쓰는 것(CGNAT).
pub fn reachable_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        IpAddr::V6(_) => false, // 마인크래프트 친구 주소로는 IPv4만 쓴다
    }
}

// 실패 이유를 쉬운 말로
pub fn add_error_text(e: &AddPortError, port: u16) -> String {
    match e {
        AddPortError::PortInUse => format!("공유기에서 포트 {port}을(를) 다른 기기가 이미 쓰고 있어요. 서버 설정에서 포트를 바꿔 보세요."),
        AddPortError::ActionNotAuthorized => "공유기가 포트 열기를 허락하지 않았어요. 공유기 설정에서 UPnP를 켜 주세요.".into(),
        _ => format!("공유기가 포트를 열어 주지 않았어요. ({e})"),
    }
}

// 이 PC에서 공유기로 가는 쪽의 내부 주소 (데이터를 보내지 않는 UDP 연결로 알아낸다)
fn local_ip_toward(gw: SocketAddr) -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect(gw).ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(v) if !v.is_unspecified() => Some(v),
        _ => None,
    }
}

async fn add(gw: &Gateway<Tokio>, port: u16, local: SocketAddr) -> Result<(), AddPortError> {
    match gw.add_port(PortMappingProtocol::TCP, port, local, LEASE_SECS, DESCRIPTION).await {
        Err(AddPortError::OnlyPermanentLeasesSupported) => gw.add_port(PortMappingProtocol::TCP, port, local, 0, DESCRIPTION).await,
        r => r,
    }
}

// 서버가 켜질 때 부른다 (이미 열려 있으면 그대로). 뒤에서 열고 결과는 이벤트·콘솔 줄로 알린다.
pub fn open(app: &AppHandle, id: &str, port: u16) {
    let stop = CancellationToken::new();
    let (tx, rx) = tokio::sync::oneshot::channel();
    {
        let mut maps = MAPS.lock().unwrap();
        if maps.get(id).is_some_and(|m| m.port == port && !m.stop.is_cancelled()) {
            return;
        }
        maps.insert(id.to_string(), Mapping { port, stop: stop.clone(), done: Some(rx) });
    }
    set_status(app, id, Some(Status { state: "opening", address: None, message: "공유기에 포트를 여는 중…".into() }));
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        keep_open(&app, &id, port, &stop).await;
        let _ = tx.send(());
    });
}

async fn keep_open(app: &AppHandle, id: &str, port: u16, stop: &CancellationToken) {
    let line = |t: &str| super::run::launcher_line(app, id, t);
    let fail = |msg: String| {
        line(&format!("포트 자동 열기 실패: {msg}"));
        set_status(app, id, Some(Status { state: "failed", address: None, message: msg }));
    };
    let mut opts = SearchOptions::default();
    opts.timeout = Some(SEARCH_TIMEOUT);
    let gw = tokio::select! {
        _ = stop.cancelled() => return,
        g = search_gateway(opts) => match g {
            Ok(g) => g,
            Err(_) => return fail("UPnP를 쓰는 공유기를 찾지 못했어요. 공유기 설정에서 UPnP를 켜거나, 아래 '어디서나 접속(playit)'을 써 보세요.".into()),
        },
    };
    let Some(local) = local_ip_toward(gw.addr) else { return fail("이 PC의 내부 주소를 알 수 없어요.".into()) };
    let local = SocketAddr::new(IpAddr::V4(local), port);
    if let Err(e) = add(&gw, port, local).await {
        return fail(add_error_text(&e, port));
    }
    let ext = gw.get_external_ip().await.ok();
    let status = match ext {
        Some(ip) if reachable_ip(ip) => {
            let address = format!("{ip}:{port}");
            line(&format!("공유기 포트 {port}을(를) 열었어요. 밖의 친구 주소: {address}"));
            Status { state: "open", address: Some(address), message: "공유기 포트를 열었어요.".into() }
        }
        _ => {
            line("공유기 포트는 열었지만, 공유기가 두 겹이거나 통신사가 주소를 나눠 써서 밖에서는 들어오지 못할 수 있어요.");
            Status {
                state: "failed", address: None, message: "포트는 열었지만 밖에서 닿지 않는 주소예요(공유기가 두 겹이거나 통신사 공유 주소). '어디서나 접속(playit)'을 써 보세요.".into()
            }
        }
    };
    set_status(app, id, Some(status));
    // 켜 있는 동안 다시 열어 기간을 늘린다
    loop {
        tokio::select! {
            _ = stop.cancelled() => break,
            _ = tokio::time::sleep(RENEW_EVERY) => {
                let _ = add(&gw, port, local).await;
            }
        }
    }
    let _ = tokio::time::timeout(REMOVE_TIMEOUT, gw.remove_port(PortMappingProtocol::TCP, port)).await;
}

// 서버가 꺼질 때·설정에서 끌 때. 닫기가 끝날 때까지(최대 몇 초) 기다린다.
pub async fn close(app: &AppHandle, id: &str) {
    let m = MAPS.lock().unwrap().remove(id);
    set_status(app, id, None);
    if let Some(mut m) = m {
        m.stop.cancel();
        if let Some(rx) = m.done.take() {
            let _ = tokio::time::timeout(REMOVE_TIMEOUT + Duration::from_secs(1), rx).await;
        }
    }
}

// 열어 둔 포트가 있나 (런처를 끌 때 정리할 것이 있는지 보려고)
pub fn any_open() -> bool {
    !MAPS.lock().unwrap().is_empty()
}

// 런처를 닫을 때 남은 것을 모두 닫는다 (공유기마다 몇 초씩 걸릴 수 있어서 함께 닫는다)
pub async fn close_all(app: &AppHandle) {
    let ids: Vec<String> = MAPS.lock().unwrap().keys().cloned().collect();
    futures_util::future::join_all(ids.iter().map(|id| close(app, id))).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reachable_addresses() {
        for ok in ["1.2.3.4", "211.36.0.1", "100.128.0.1", "100.63.255.255"] {
            assert!(reachable_ip(ok.parse().unwrap()), "{ok}");
        }
        for bad in ["192.168.0.1", "10.1.2.3", "172.16.0.1", "172.31.255.1", "100.64.0.1", "100.127.1.1", "127.0.0.1", "169.254.1.1", "0.0.0.0", "::1", "2001:db8::1"] {
            assert!(!reachable_ip(bad.parse().unwrap()), "{bad}");
        }
    }

    // 실제 공유기 찾기만 (포트는 열지 않는다): cargo test live_upnp -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_upnp_search() {
        let mut opts = SearchOptions::default();
        opts.timeout = Some(SEARCH_TIMEOUT);
        match search_gateway(opts).await {
            Ok(gw) => {
                let ext = gw.get_external_ip().await.ok();
                println!("공유기 찾음. 내부 주소 있음: {}, 밖에서 닿는 주소: {:?}", local_ip_toward(gw.addr).is_some(), ext.map(reachable_ip));
            }
            Err(e) => println!("UPnP 공유기를 찾지 못함: {e}"),
        }
    }

    #[test]
    fn error_texts() {
        assert!(add_error_text(&AddPortError::PortInUse, 25565).contains("25565"));
        assert!(add_error_text(&AddPortError::ActionNotAuthorized, 25565).contains("UPnP"));
    }
}
