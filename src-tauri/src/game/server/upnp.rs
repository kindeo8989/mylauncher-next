// 공유기 포트 자동 열기(UPnP): 서버를 켜면 공유기에 "이 포트를 이 PC로 보내 줘"라고 요청하고, 끄면 닫는다.
// 서버 설정의 upnp가 켜진 서버만. 밖의 서비스에는 묻지 않는다 (외부 주소도 공유기에게 묻는다).
// 열어 둔 기간(lease)은 1시간이고 켜 있는 동안 20분마다 다시 연다 → 런처가 갑자기 꺼져도 1시간 뒤 공유기가 스스로 닫는다.
// (1시간을 받지 않는 공유기는 기간 없이 열고, 끌 때 닫는다. 이때 런처가 갑자기 꺼지면 포트가 열린 채 남을 수 있어서 콘솔에 한 번 알린다.)
// 같은 포트는 한 번에 한 작업만 만진다(port_lock). 늦게 끝난 닫기가 새로 연 포트를 닫지 않게 한다.
// 찾기에는 집 안의 아무 기기나 답할 수 있다. 이 PC의 기본 게이트웨이가 답한 것이 아니면 그 기기가 말하는 주소를 믿지 않는다.
// 잠금 순서는 늘 MAPS → STATUS.
// 이벤트: server:upnp {id, status}
use igd_next::aio::tokio::{search_gateway, Tokio};
use igd_next::aio::Gateway;
use igd_next::{AddPortError, PortMappingProtocol, RemovePortError, RequestError, SearchOptions};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpForwardTable, MIB_IPFORWARDROW};

const LEASE_SECS: u32 = 3600;
const RENEW_EVERY: Duration = Duration::from_secs(20 * 60);
const SEARCH_TIMEOUT: Duration = Duration::from_secs(6);
const RETRY_TIMEOUT: Duration = Duration::from_secs(3); // 다른 기기가 답했을 때 진짜 공유기에게 다시 묻는 시간
const ADD_GRACE: Duration = Duration::from_secs(1); // 여는 중에 끄면 공유기의 답을 이만큼만 더 기다린다
const REMOVE_TIMEOUT: Duration = Duration::from_secs(4);
const CLOSE_WAIT: Duration = Duration::from_millis(5500); // 위의 둘을 더한 것보다 조금 길게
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
    done: oneshot::Receiver<()>, // 포트를 닫는 것까지 끝나면 온다
}

static MAPS: LazyLock<Mutex<HashMap<String, Mapping>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static STATUS: LazyLock<Mutex<HashMap<String, Status>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// 포트마다 하나인 잠금. 아무도 안 쓰는 것은 그때그때 지워서 쌓이지 않는다.
type PortLock = Arc<tokio::sync::Mutex<()>>;
static PORTS: LazyLock<Mutex<HashMap<u16, PortLock>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn port_lock(port: u16) -> PortLock {
    let mut ports = PORTS.lock().unwrap();
    ports.retain(|_, l| Arc::strong_count(l) > 1);
    ports.entry(port).or_default().clone()
}

// 런처와 닿는 부분 (시험에서는 가짜로 바꾼다)
trait Host: Send + Sync + 'static {
    fn line(&self, text: &str);
    fn emit(&self, status: Option<&Status>);
    fn wanted(&self) -> bool; // 지금도 서버 설정에서 포트 자동 열기가 켜져 있나
}

struct App {
    app: AppHandle,
    id: String,
}

impl Host for App {
    fn line(&self, text: &str) {
        super::run::launcher_line(&self.app, &self.id, text);
    }
    fn emit(&self, status: Option<&Status>) {
        let _ = self.app.emit("server:upnp", json!({ "id": self.id, "status": status }));
    }
    fn wanted(&self) -> bool {
        super::model::read(&self.id).is_none_or(|s| s.upnp) // 잠깐 못 읽은 것은 끈 것으로 보지 않는다 (지울 때는 server_delete가 닫는다)
    }
}

// 공유기를 찾는 방법 (시험에서는 이 PC 안의 가짜 공유기를 가리킨다)
struct Net {
    search_to: SocketAddr,
    search_timeout: Duration,
    gateways: Vec<Ipv4Addr>, // 이 PC의 기본 게이트웨이
    gateway_port: u16,
    allowed: Vec<IpAddr>, // 라이브러리는 이 PC 자신(127.x)의 답을 버린다. 시험에서만 채운다
    renew_every: Duration,
}

impl Net {
    fn real() -> Net {
        Net {
            search_to: SocketAddr::from(([239, 255, 255, 250], 1900)),
            search_timeout: SEARCH_TIMEOUT,
            gateways: default_gateways(),
            gateway_port: 1900,
            allowed: Vec::new(),
            renew_every: RENEW_EVERY,
        }
    }
}

pub fn status_of(id: &str) -> Option<Status> {
    STATUS.lock().unwrap().get(id).cloned()
}

// stop을 주면 그 작업이 아직 살아 있을 때만 바꾼다. 확인·저장·알림을 한 잠금 안에서 해서, 늦게 온 결과가 닫은 뒤의 상태를 덮지 못한다.
fn set_status(host: &impl Host, id: &str, stop: Option<&CancellationToken>, s: Option<Status>) {
    let mut map = STATUS.lock().unwrap();
    if stop.is_some_and(|t| t.is_cancelled()) {
        return;
    }
    match &s {
        Some(v) => map.insert(id.to_string(), v.clone()),
        None => map.remove(id),
    };
    host.emit(s.as_ref());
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

// Windows 경로 표(GetIpForwardTable)를 4바이트 칸으로 읽은 것에서 기본 게이트웨이만 고른다.
// 첫 칸은 줄 수, 그 뒤로 한 줄이 MIB_IPFORWARDROW 하나(목적지·마스크·정책·다음 주소…). 주소는 메모리에 놓인 순서 그대로가 a.b.c.d다.
fn gateways_in(table: &[u32]) -> Vec<Ipv4Addr> {
    const ROW: usize = std::mem::size_of::<MIB_IPFORWARDROW>() / 4;
    let Some((&count, rows)) = table.split_first() else { return Vec::new() };
    let mut out: Vec<Ipv4Addr> = Vec::new();
    for r in rows.as_chunks::<ROW>().0.iter().take(count as usize) {
        let next = Ipv4Addr::from(r[3].to_ne_bytes());
        if r[0] == 0 && r[1] == 0 && !next.is_unspecified() && !out.contains(&next) {
            out.push(next);
        }
    }
    out
}

fn default_gateways() -> Vec<Ipv4Addr> {
    let mut buf: Vec<u32> = vec![0; 1024];
    // 모자라면 필요한 크기를 알려 준다. 그 사이 표가 더 커질 수 있어서 몇 번만 다시 한다.
    for _ in 0..4 {
        let mut size = (buf.len() * 4) as u32;
        // SAFETY: buf는 4바이트로 맞춰져 있고 size는 그 크기(바이트)다. 함수는 그 안에만 쓴다.
        let r = unsafe { GetIpForwardTable(buf.as_mut_ptr().cast(), &mut size, 0) };
        match r {
            0 => return gateways_in(&buf),
            122 => buf = vec![0; (size as usize).div_ceil(4) + 64], // ERROR_INSUFFICIENT_BUFFER
            _ => break,
        }
    }
    Vec::new()
}

async fn search(net: &Net, to: SocketAddr, timeout: Duration) -> Option<Gateway<Tokio>> {
    let mut opts = SearchOptions::default();
    opts.broadcast_address = to;
    opts.timeout = Some(timeout);
    opts.allowed_gateway_ips = net.allowed.clone();
    search_gateway(opts).await.ok()
}

// 공유기 찾기. 두 번째 값은 이 PC의 기본 게이트웨이가 맞는지.
async fn find_gateway(net: &Net) -> Option<(Gateway<Tokio>, bool)> {
    let known = |gw: &Gateway<Tokio>| matches!(gw.addr.ip(), IpAddr::V4(v) if net.gateways.contains(&v));
    let first = search(net, net.search_to, net.search_timeout).await?;
    if known(&first) {
        return Some((first, true));
    }
    // 다른 기기가 먼저 답했다: 게이트웨이에게 직접 한 번 더 묻는다
    let retry = net.gateways.iter().map(|ip| search(net, SocketAddr::from((*ip, net.gateway_port)), net.search_timeout.min(RETRY_TIMEOUT)));
    let real = futures_util::future::join_all(retry).await.into_iter().flatten().find(known);
    Some(real.map_or((first, false), |gw| (gw, true)))
}

// 성공하면 기간 없이 열었는지를 돌려준다
async fn add(gw: &Gateway<Tokio>, port: u16, local: SocketAddr, stop: &CancellationToken) -> Result<bool, AddPortError> {
    match gw.add_port(PortMappingProtocol::TCP, port, local, LEASE_SECS, DESCRIPTION).await {
        Err(AddPortError::OnlyPermanentLeasesSupported) if !stop.is_cancelled() => gw.add_port(PortMappingProtocol::TCP, port, local, 0, DESCRIPTION).await.map(|_| true),
        r => r.map(|_| false),
    }
}

// 여는 중에 꺼도 요청을 바로 버리지 않는다. 버리면 공유기가 닫기를 먼저 처리하고 그 뒤에 열 수 있다.
// None: 꺼진 뒤 조금 기다려도 답이 없었다 (열렸는지 모른다)
async fn add_or_stop(gw: &Gateway<Tokio>, port: u16, local: SocketAddr, stop: &CancellationToken) -> Option<Result<bool, AddPortError>> {
    let mut adding = std::pin::pin!(add(gw, port, local, stop));
    tokio::select! {
        biased;
        r = &mut adding => Some(r),
        _ = stop.cancelled() => tokio::time::timeout(ADD_GRACE, adding).await.ok(),
    }
}

// 공유기가 분명히 거절했나. 답을 못 받은 것(시간 초과·끊김)은 열렸을 수도 있다.
fn refused(e: &AddPortError) -> bool {
    !matches!(e, AddPortError::RequestError(r) if !matches!(r, RequestError::ErrorCode(..) | RequestError::UnsupportedAction(_)))
}

async fn remove(host: &impl Host, gw: &Gateway<Tokio>, port: u16) {
    match tokio::time::timeout(REMOVE_TIMEOUT, gw.remove_port(PortMappingProtocol::TCP, port)).await {
        Ok(Ok(()) | Err(RemovePortError::NoSuchPortMapping)) => {}
        _ => host.line(&format!("공유기 포트 {port}을(를) 닫았는지 확인하지 못했어요. 아직 열려 있을 수 있어요.")),
    }
}

// 서버가 켜질 때 부른다 (이미 열려 있으면 그대로). 뒤에서 열고 결과는 이벤트·콘솔 줄로 알린다.
pub fn open(app: &AppHandle, id: &str, port: u16) {
    open_with(App { app: app.clone(), id: id.to_string() }, id, port, Net::real());
}

fn open_with<H: Host>(host: H, id: &str, port: u16, net: Net) {
    let stop = CancellationToken::new();
    let (tx, done) = oneshot::channel();
    let before = {
        let mut maps = MAPS.lock().unwrap();
        if maps.get(id).is_some_and(|m| m.port == port && !m.stop.is_cancelled()) {
            return;
        }
        let before = maps.insert(id.to_string(), Mapping { port, stop: stop.clone(), done });
        if let Some(m) = &before {
            m.stop.cancel();
        }
        set_status(&host, id, None, Some(Status { state: "opening", address: None, message: "공유기에 포트를 여는 중…".into() }));
        before
    };
    let id = id.to_string();
    tauri::async_runtime::spawn(async move {
        // 전에 연 포트가 닫히기를 먼저 기다린다. 이 작업이 벌써 꺼졌어도 기다려야, 이 작업을 기다리는 close가 그것까지 기다린다.
        if let Some(m) = before {
            let _ = tokio::time::timeout(CLOSE_WAIT, m.done).await;
        }
        keep_open(&host, &id, port, &stop, &net).await;
        stop.cancel(); // 열지 못하고 끝났으면 다음 open이 "이미 열려 있음"으로 보지 않고 다시 연다 (서버를 켤 때 등)
        let _ = tx.send(());
    });
}

// 열기 직전에 설정을 다시 본다. 그 사이 꺼졌으면 이 작업을 끝낸 것으로 해서 다음 열기를 막지 않는다.
// MAPS를 잡은 채로 해서, 그 사이 다시 켠 open이 "이미 열려 있음"으로 잘못 보지 않는다.
fn still_wanted(host: &impl Host, id: &str, stop: &CancellationToken) -> bool {
    let _maps = MAPS.lock().unwrap();
    if stop.is_cancelled() {
        return false;
    }
    if !host.wanted() {
        set_status(host, id, Some(stop), None);
        stop.cancel();
        return false;
    }
    true
}

async fn keep_open(host: &impl Host, id: &str, port: u16, stop: &CancellationToken, net: &Net) {
    let fail = |msg: String| {
        if !stop.is_cancelled() {
            host.line(&format!("포트 자동 열기 실패: {msg}"));
            set_status(host, id, Some(stop), Some(Status { state: "failed", address: None, message: msg }));
        }
    };
    let found = tokio::select! {
        biased;
        _ = stop.cancelled() => return,
        g = find_gateway(net) => g,
    };
    let Some((gw, verified)) = found else {
        return fail("UPnP를 쓰는 공유기를 찾지 못했어요. 공유기 설정에서 UPnP를 켜거나, 아래 '어디서나 접속(playit)'을 써 보세요.".into());
    };
    let Some(local) = local_ip_toward(gw.addr) else { return fail("이 PC의 내부 주소를 알 수 없어요.".into()) };
    let local = SocketAddr::new(IpAddr::V4(local), port);
    // 여기부터 포트를 닫을 때까지 이 포트는 이 작업만 만진다
    let _port = tokio::select! {
        biased;
        _ = stop.cancelled() => return,
        g = port_lock(port).lock_owned() => g,
    };
    if !still_wanted(host, id, stop) {
        return;
    }
    let mut told = false;
    let mut tell_permanent = |r: &Option<Result<bool, AddPortError>>| {
        if !told && matches!(r, Some(Ok(true))) {
            told = true;
            host.line("이 공유기는 포트를 시간 제한 없이 열어요. 런처가 갑자기 꺼지면, 이 서버를 다시 켰다가 정상으로 끌 때까지 포트가 열려 있을 수 있어요.");
        }
    };
    let added = add_or_stop(&gw, port, local, stop).await;
    tell_permanent(&added);
    if let Some(Err(e)) = &added {
        fail(add_error_text(e, port));
        if !refused(e) {
            remove(host, &gw, port).await;
        }
        return;
    }
    if !stop.is_cancelled() {
        announce(host, id, port, stop, &gw, verified).await;
    }
    // 켜 있는 동안 다시 열어 기간을 늘린다
    loop {
        tokio::select! {
            biased;
            _ = stop.cancelled() => break,
            _ = tokio::time::sleep(net.renew_every) => tell_permanent(&add_or_stop(&gw, port, local, stop).await),
        }
    }
    remove(host, &gw, port).await;
}

// 연 뒤에 밖의 주소를 알아내서 알린다
async fn announce(host: &impl Host, id: &str, port: u16, stop: &CancellationToken, gw: &Gateway<Tokio>, verified: bool) {
    let (line, status) = if verified {
        let ext = tokio::select! {
            biased;
            _ = stop.cancelled() => return,
            ip = gw.get_external_ip() => ip.ok(),
        };
        match ext {
            Some(ip) if reachable_ip(ip) => {
                let address = format!("{ip}:{port}");
                (format!("공유기 포트 {port}을(를) 열었어요. 밖의 친구 주소: {address}"), Status { state: "open", address: Some(address), message: "공유기 포트를 열었어요.".into() })
            }
            _ => (
                "공유기 포트는 열었지만, 공유기가 두 겹이거나 통신사가 주소를 나눠 써서 밖에서는 들어오지 못할 수 있어요.".into(),
                Status {
                    state: "failed", address: None, message: "포트는 열었지만 밖에서 닿지 않는 주소예요(공유기가 두 겹이거나 통신사 공유 주소). '어디서나 접속(playit)'을 써 보세요.".into()
                },
            ),
        }
    } else {
        let message = "포트는 열었지만, 답한 기기가 이 PC의 공유기인지 확인하지 못해서 주소를 보여 드리지 않아요. '어디서나 접속(playit)'을 써 보세요.";
        (message.into(), Status { state: "failed", address: None, message: message.into() })
    };
    host.line(&line);
    set_status(host, id, Some(stop), Some(status));
}

// 서버가 꺼질 때·설정에서 끌 때. 닫기가 끝날 때까지(최대 몇 초) 기다린다.
pub async fn close(app: &AppHandle, id: &str) {
    close_with(&App { app: app.clone(), id: id.to_string() }, id).await;
}

async fn close_with(host: &impl Host, id: &str) {
    let m = {
        let mut maps = MAPS.lock().unwrap();
        let m = maps.remove(id);
        // 먼저 멈추고 그다음 상태를 지운다 (거꾸로면 늦게 온 결과가 다시 적힐 수 있다)
        if let Some(m) = &m {
            m.stop.cancel();
        }
        set_status(host, id, None, None);
        m
    };
    if let Some(m) = m {
        let _ = tokio::time::timeout(CLOSE_WAIT, m.done).await;
    }
}

// 열어 둔 포트가 있나 (런처를 끌 때 정리할 것이 있는지 보려고)
pub fn any_open() -> bool {
    !MAPS.lock().unwrap().is_empty() || !busy_ports().is_empty()
}

// 아직 작업이 만지고 있는 포트. 닫기 시작하면 MAPS에서는 바로 빠지므로, 공유기의 답을 기다리는 닫기는 여기서만 보인다.
fn busy_ports() -> Vec<PortLock> {
    PORTS.lock().unwrap().values().filter(|l| Arc::strong_count(l) > 1).cloned().collect()
}

// 런처를 닫을 때 남은 것을 모두 닫는다 (공유기마다 몇 초씩 걸릴 수 있어서 함께 닫는다)
pub async fn close_all(app: &AppHandle) {
    let ids: Vec<String> = MAPS.lock().unwrap().keys().cloned().collect();
    futures_util::future::join_all(ids.iter().map(|id| close(app, id))).await;
    // 먼저 시작한 닫기가 남았으면 그것도 기다린다
    let busy = busy_ports();
    let _ = tokio::time::timeout(CLOSE_WAIT, futures_util::future::join_all(busy.iter().map(|l| l.lock()))).await;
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
        match find_gateway(&Net::real()).await {
            Some((gw, verified)) => {
                let ext = gw.get_external_ip().await.ok();
                println!("공유기 찾음. 이 PC의 공유기로 확인됨: {verified}, 내부 주소 있음: {}, 밖에서 닿는 주소: {:?}", local_ip_toward(gw.addr).is_some(), ext.map(reachable_ip));
            }
            None => println!("UPnP 공유기를 찾지 못함"),
        }
    }

    #[test]
    fn error_texts() {
        assert!(add_error_text(&AddPortError::PortInUse, 25565).contains("25565"));
        assert!(add_error_text(&AddPortError::ActionNotAuthorized, 25565).contains("UPnP"));
    }

    // ── 가짜 공유기 (이 PC 안 127.0.0.x에서만) ──
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};

    const REAL: [u8; 4] = [127, 0, 0, 1];
    const OTHER: [u8; 4] = [127, 0, 0, 2];

    #[derive(Default)]
    struct Router {
        add_delay: Duration,
        remove_delay: Duration,
        permanent_only: bool,
        remove_fails: bool,
        log: Mutex<Vec<String>>,                      // 받은 요청: "add 포트 기간", "remove 포트", "ip"
        ports: Mutex<std::collections::HashSet<u16>>, // 지금 열린 포트
    }

    impl Router {
        // 켜고, 찾기(SSDP)에 답하는 주소를 돌려준다
        fn start(self, ip: [u8; 4]) -> (Arc<Router>, SocketAddr) {
            let me = Arc::new(self);
            let http = std::net::TcpListener::bind(SocketAddr::from((ip, 0))).unwrap();
            let ssdp = std::net::UdpSocket::bind(SocketAddr::from((ip, 0))).unwrap();
            let (web, found) = (http.local_addr().unwrap(), ssdp.local_addr().unwrap());
            std::thread::spawn(move || loop {
                let mut buf = [0u8; 2048];
                if let Ok((_, from)) = ssdp.recv_from(&mut buf) {
                    let _ = ssdp.send_to(format!("HTTP/1.1 200 OK\r\nLOCATION: http://{web}/root.xml\r\n\r\n").as_bytes(), from);
                }
            });
            let router = me.clone();
            std::thread::spawn(move || {
                for c in http.incoming().flatten() {
                    let router = router.clone();
                    std::thread::spawn(move || router.serve(c));
                }
            });
            (me, found)
        }

        fn serve(&self, mut c: std::net::TcpStream) {
            let (mut req, mut buf) = (String::new(), [0u8; 4096]);
            loop {
                let Ok(n @ 1..) = c.read(&mut buf) else { return };
                req.push_str(&String::from_utf8_lossy(&buf[..n]));
                if req.starts_with("GET") && req.contains("\r\n\r\n") || req.contains("Envelope>") {
                    break;
                }
            }
            let body = self.answer(&req);
            let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
        }

        fn answer(&self, req: &str) -> String {
            let tag = |name: &str| req.split(&format!("<{name}>")).nth(1).and_then(|t| t.split('<').next()).unwrap_or("").to_string();
            let soap = |inner: &str| format!("<s:Envelope xmlns:s=\"s\"><s:Body>{inner}</s:Body></s:Envelope>");
            let error = |code: u16| soap(&format!("<s:Fault><detail><UPnPError><errorCode>{code}</errorCode><errorDescription>no</errorDescription></UPnPError></detail></s:Fault>"));
            let port = tag("NewExternalPort").parse::<u16>().unwrap_or(0);
            if req.starts_with("GET /root.xml") {
                let service = "<serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><SCPDURL>/scpd.xml</SCPDURL><controlURL>/ctl</controlURL>";
                format!("<root><device><serviceList><service>{service}</service></serviceList></device></root>")
            } else if req.starts_with("GET") {
                let action = |name: &str, args: &[&str]| {
                    let args: String = args.iter().map(|a| format!("<argument><name>{a}</name><direction>in</direction></argument>")).collect();
                    format!("<action><name>{name}</name><argumentList>{args}</argumentList></action>")
                };
                let add = action("AddPortMapping", &["NewExternalPort", "NewProtocol", "NewInternalPort", "NewInternalClient", "NewLeaseDuration"]);
                format!("<scpd><actionList>{add}{}</actionList></scpd>", action("DeletePortMapping", &["NewExternalPort", "NewProtocol"]))
            } else if req.contains("<m:AddPortMapping") || req.contains(":AddPortMapping ") {
                let lease = tag("NewLeaseDuration");
                self.log.lock().unwrap().push(format!("add {port} {lease}"));
                std::thread::sleep(self.add_delay);
                if self.permanent_only && lease != "0" {
                    return error(725);
                }
                self.ports.lock().unwrap().insert(port);
                soap("<u:AddPortMappingResponse xmlns:u=\"u\"/>")
            } else if req.contains(":DeletePortMapping") {
                self.log.lock().unwrap().push(format!("remove {port}"));
                std::thread::sleep(self.remove_delay);
                if self.remove_fails {
                    return error(501);
                }
                if self.ports.lock().unwrap().remove(&port) {
                    soap("<u:DeletePortMappingResponse xmlns:u=\"u\"/>")
                } else {
                    error(714)
                }
            } else {
                self.log.lock().unwrap().push("ip".into());
                soap("<u:GetExternalIPAddressResponse xmlns:u=\"u\"><NewExternalIPAddress>1.2.3.4</NewExternalIPAddress></u:GetExternalIPAddressResponse>")
            }
        }

        fn log(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }
        fn count(&self, start: &str) -> usize {
            self.log().iter().filter(|l| l.starts_with(start)).count()
        }
        fn ports(&self) -> Vec<u16> {
            self.ports.lock().unwrap().iter().copied().collect()
        }
    }

    #[derive(Clone, Default)]
    struct Fake {
        lines: Arc<Mutex<Vec<String>>>,
        off: Arc<AtomicBool>,
    }

    impl Host for Fake {
        fn line(&self, text: &str) {
            self.lines.lock().unwrap().push(text.into());
        }
        fn emit(&self, _: Option<&Status>) {}
        fn wanted(&self) -> bool {
            !self.off.load(Ordering::SeqCst)
        }
    }

    impl Fake {
        fn count(&self, part: &str) -> usize {
            self.lines.lock().unwrap().iter().filter(|l| l.contains(part)).count()
        }
    }

    fn net(search_to: SocketAddr, gateway: [u8; 4]) -> Net {
        Net { search_to, search_timeout: Duration::from_secs(3), gateways: vec![gateway.into()], gateway_port: search_to.port(), allowed: vec![REAL.into(), OTHER.into()], renew_every: RENEW_EVERY }
    }

    async fn until(what: &str, ok: impl Fn() -> bool) {
        for _ in 0..1000 {
            if ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("기다려도 안 됨: {what}");
    }

    fn state(id: &str) -> Option<&'static str> {
        status_of(id).map(|s| s.state)
    }

    #[tokio::test]
    async fn port_change_removes_old_first() {
        let (r, at) = Router { remove_delay: Duration::from_millis(100), ..Default::default() }.start(REAL);
        let (host, id) = (Fake::default(), "upnp-port-change");
        open_with(host.clone(), id, 41001, net(at, REAL));
        until("처음 열림", || state(id) == Some("open")).await;
        assert_eq!(status_of(id).unwrap().address.as_deref(), Some("1.2.3.4:41001"));
        open_with(host.clone(), id, 41002, net(at, REAL));
        assert_eq!(state(id), Some("opening"));
        until("바뀐 포트 열림", || state(id) == Some("open")).await;
        assert_eq!(r.log(), ["add 41001 3600", "ip", "remove 41001", "add 41002 3600", "ip"]);
        assert_eq!(r.ports(), [41002]);
        // 포트를 바꾸자마자 닫아도, 닫기는 전 포트가 닫힐 때까지 기다린다
        open_with(host.clone(), id, 41003, net(at, REAL));
        close_with(&host, id).await;
        assert!(r.ports().is_empty(), "{:?}", r.log());
        assert_eq!((state(id), r.count("add 41003")), (None, 0));
    }

    #[tokio::test]
    async fn reopen_right_after_close_stays_open() {
        let (r, at) = Router { remove_delay: Duration::from_millis(150), ..Default::default() }.start(REAL);
        let (host, id) = (Fake::default(), "upnp-reopen");
        open_with(host.clone(), id, 41011, net(at, REAL));
        until("처음 열림", || state(id) == Some("open")).await;
        tokio::join!(close_with(&host, id), async { open_with(host.clone(), id, 41011, net(at, REAL)) });
        until("다시 열림", || state(id) == Some("open")).await;
        assert_eq!(r.log(), ["add 41011 3600", "ip", "remove 41011", "add 41011 3600", "ip"]);
        assert_eq!(r.ports(), [41011]);
        close_with(&host, id).await;
        assert!(r.ports().is_empty());
    }

    // 공유기를 못 찾아 실패한 뒤 같은 포트로 다시 열면 새로 찾는다 (컴퓨터를 켠 직후 공유기가 늦게 잡힐 때)
    #[tokio::test]
    async fn failed_open_can_be_retried() {
        let (r, at) = Router::default().start(REAL);
        let (host, id) = (Fake::default(), "upnp-retry");
        let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        open_with(host.clone(), id, 41051, Net { search_timeout: Duration::from_millis(200), ..net(silent.local_addr().unwrap(), REAL) });
        until("실패로 끝남", || state(id) == Some("failed") && MAPS.lock().unwrap()[id].stop.is_cancelled()).await;
        open_with(host.clone(), id, 41051, net(at, REAL));
        until("다시 열림", || state(id) == Some("open")).await;
        assert_eq!(r.ports(), [41051]);
        close_with(&host, id).await;
    }

    // 닫기를 시작해 목록에서 빠졌어도 공유기가 답할 때까지는 바쁜 포트로 보인다 (런처를 바로 끄면 이것을 기다린다)
    #[tokio::test]
    async fn closing_port_counts_as_busy() {
        let (r, at) = Router { remove_delay: Duration::from_millis(300), ..Default::default() }.start(REAL);
        let (host, id) = (Fake::default(), "upnp-busy");
        open_with(host.clone(), id, 41061, net(at, REAL));
        until("열림", || state(id) == Some("open")).await;
        let busy = || PORTS.lock().unwrap().get(&41061).is_some_and(|l| Arc::strong_count(l) > 1);
        let (host2, closing) = (host.clone(), id);
        let t = tokio::spawn(async move { close_with(&host2, closing).await });
        until("닫기 시작", || !MAPS.lock().unwrap().contains_key(id)).await;
        assert!(busy() && any_open());
        t.await.unwrap();
        assert!(!busy() && r.ports().is_empty());
    }

    #[tokio::test]
    async fn cancel_during_slow_add_removes() {
        let (r, at) = Router { add_delay: Duration::from_millis(200), ..Default::default() }.start(REAL);
        let (host, id) = (Fake::default(), "upnp-slow-add");
        open_with(host.clone(), id, 41021, net(at, REAL));
        until("여는 중", || r.count("add") == 1).await;
        close_with(&host, id).await;
        assert_eq!(r.log(), ["add 41021 3600", "remove 41021"]); // 외부 주소는 묻지 않는다
        assert!(r.ports().is_empty());
        assert_eq!(state(id), None);
        assert!(host.lines.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn unverified_device_gives_no_address() {
        let (r, at) = Router::default().start(REAL);
        let (host, id) = (Fake::default(), "upnp-unverified");
        // 게이트웨이 목록이 비었을 때
        open_with(host.clone(), id, 41031, Net { gateways: Vec::new(), ..net(at, REAL) });
        until("결과", || state(id) == Some("failed")).await;
        let s = status_of(id).unwrap();
        assert!(s.address.is_none() && s.message.contains("확인하지 못해서"));
        assert_eq!((r.ports(), r.count("ip"), host.count("1.2.3.4")), (vec![41031], 0, 0));
        close_with(&host, id).await;
        assert!(r.ports().is_empty());
        // 게이트웨이는 따로 있는데 답이 없을 때
        open_with(host.clone(), id, 41032, Net { search_timeout: Duration::from_millis(500), ..net(at, OTHER) });
        until("결과", || state(id) == Some("failed")).await;
        assert_eq!((r.ports(), r.count("ip"), host.count("확인하지 못해서")), (vec![41032], 0, 2));
        close_with(&host, id).await;
    }

    #[tokio::test]
    async fn real_router_is_preferred() {
        let (fake, fake_at) = Router::default().start(OTHER);
        let (real, real_at) = Router::default().start(REAL);
        let (host, id) = (Fake::default(), "upnp-prefer");
        open_with(host.clone(), id, 41041, Net { gateway_port: real_at.port(), ..net(fake_at, REAL) });
        until("열림", || state(id) == Some("open")).await;
        assert_eq!((real.ports(), fake.log().len()), (vec![41041], 0));
        close_with(&host, id).await;
    }

    #[tokio::test]
    async fn permanent_lease_notice_once() {
        let (r, at) = Router { permanent_only: true, remove_fails: true, ..Default::default() }.start(REAL);
        let (host, id) = (Fake::default(), "upnp-permanent");
        open_with(host.clone(), id, 41051, Net { renew_every: Duration::from_millis(20), ..net(at, REAL) });
        until("여러 번 다시 열기", || r.count("add 41051 0") >= 3).await;
        close_with(&host, id).await;
        assert_eq!(host.count("시간 제한 없이"), 1);
        assert_eq!(host.count("아직 열려 있을 수 있어요"), 1); // 닫기가 실패한 것도 한 줄로 알린다
    }

    #[tokio::test]
    async fn turned_off_before_add() {
        let (r, at) = Router::default().start(REAL);
        let (host, id) = (Fake::default(), "upnp-off");
        host.off.store(true, Ordering::SeqCst);
        open_with(host.clone(), id, 41061, net(at, REAL));
        until("그만둠", || state(id).is_none()).await;
        assert_eq!(r.count("add"), 0);
        // 다시 켜면 막히지 않고 열린다
        host.off.store(false, Ordering::SeqCst);
        open_with(host.clone(), id, 41061, net(at, REAL));
        until("열림", || state(id) == Some("open")).await;
        close_with(&host, id).await;
    }

    #[test]
    fn route_table() {
        let row = |dest: [u8; 4], mask: [u8; 4], next: [u8; 4]| {
            let mut r = vec![7u32; 14];
            (r[0], r[1], r[3]) = (u32::from_ne_bytes(dest), u32::from_ne_bytes(mask), u32::from_ne_bytes(next));
            r
        };
        let home = row([0; 4], [0; 4], [192, 168, 0, 1]);
        let rows = [
            home.clone(),
            row([0; 4], [0; 4], [0; 4]),                                 // 다음 주소가 없는 VPN
            row([0; 4], [128, 0, 0, 0], [10, 8, 0, 1]),                  // 기본 경로가 아님
            row([192, 168, 0, 0], [255, 255, 255, 0], [192, 168, 0, 9]), // 집 안
            home,
            row([0; 4], [0; 4], [10, 0, 0, 1]),
            row([0; 4], [0; 4], [10, 0, 0, 2]), // 줄 수 밖
        ];
        let table: Vec<u32> = std::iter::once(6).chain(rows.concat()).collect();
        assert_eq!(gateways_in(&table), [Ipv4Addr::new(192, 168, 0, 1), Ipv4Addr::new(10, 0, 0, 1)]);
        assert!(gateways_in(&[]).is_empty() && gateways_in(&[5, 0, 0]).is_empty());
        let _ = default_gateways(); // 진짜 표를 읽어도 멈추지 않는다 (이 PC 안에서만)
    }
}
