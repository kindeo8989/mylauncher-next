// 마인크래프트 서버가 켜져 있는지, 몇 명이 접속 중인지 확인한다 (기존 game/server-status.js).
// 게임의 "서버 목록"이 쓰는 방식(Server List Ping)과 같다. 로그인이나 입장은 하지 않는 읽기 전용 확인이다.
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// 확인할 서버 주소는 화면에서 바꿀 수 없다. 기본 주소와 서명된 원격 설정은 update/config.rs에 있다.
const PROTOCOL_VERSION: i32 = 763; // 마인크래프트 1.20.1
const MAX_RESPONSE_BYTES: usize = 256 * 1024;
const MAX_SAMPLE: usize = 12;

pub fn encode_varint(mut n: u32) -> Vec<u8> {
    let mut out = vec![];
    while n >= 0x80 {
        out.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

// 아직 다 안 왔으면 Ok(None), 형식이 이상하면 Err.
pub fn read_varint(buf: &[u8], offset: usize) -> Result<Option<(usize, usize)>, ()> {
    let mut value: usize = 0;
    for i in 0..5 {
        let Some(b) = buf.get(offset + i) else { return Ok(None) };
        value += ((b & 0x7f) as usize) << (7 * i);
        if b & 0x80 == 0 {
            return Ok(Some((value, i + 1)));
        }
    }
    Err(())
}

pub fn build_request(host: &str, port: u16) -> Vec<u8> {
    let mut payload = encode_varint(0);
    payload.extend(encode_varint(PROTOCOL_VERSION as u32));
    payload.extend(encode_varint(host.len() as u32));
    payload.extend(host.as_bytes());
    payload.extend(port.to_be_bytes());
    payload.extend(encode_varint(1));
    let mut out = encode_varint(payload.len() as u32);
    out.extend(payload);
    out.extend([0x01, 0x00]);
    out
}

fn to_count(v: &Value) -> Value {
    match v.as_u64() {
        Some(n) if n <= 1_000_000 && v.is_u64() => json!(n),
        _ => Value::Null,
    }
}

// 접속자 목록: 마인크래프트 이름 모양과 UUID 모양인 것만, 최대 12명.
fn to_sample(v: &Value) -> Value {
    let name_re = crate::re!(r"^[A-Za-z0-9_]{1,16}$");
    let id_re = crate::re!(r"(?i)^[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}$");
    let list: Vec<Value> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let (n, i) = (e["name"].as_str()?, e["id"].as_str()?);
            (name_re.is_match(n) && id_re.is_match(i)).then(|| json!({ "name": n, "id": i.to_lowercase().replace('-', "") }))
        })
        .take(MAX_SAMPLE)
        .collect();
    json!(list)
}

// 서버가 보낸 응답을 해석한다. 아직 다 안 왔으면 Ok(None).
pub fn parse_status(buf: &[u8]) -> Result<Option<Value>, ()> {
    let Some((len, ls)) = read_varint(buf, 0)? else { return Ok(None) };
    if !(2..=MAX_RESPONSE_BYTES).contains(&len) {
        return Err(());
    }
    if buf.len() < ls + len {
        return Ok(None);
    }
    let packet = &buf[ls..ls + len];
    let (id, is) = read_varint(packet, 0)?.ok_or(())?;
    if id != 0 {
        return Err(());
    }
    let (tl, ts) = read_varint(packet, is)?.ok_or(())?;
    let start = is + ts;
    if start + tl > packet.len() {
        return Err(());
    }
    let v: Value = serde_json::from_slice(&packet[start..start + tl]).map_err(|_| ())?;
    if !v.is_object() {
        return Err(());
    }
    // 우리 런처가 대신 지키는 "잠자는" 서버 (game/server/sleep.rs)는 꺼져 있는 것으로 본다 (자동 접속하지 않게)
    if v["mylauncherSleep"].is_object() {
        return Ok(Some(offline("sleeping")));
    }
    let version = v["version"]["name"].as_str().map(|s| s.chars().take(64).collect::<String>());
    Ok(Some(json!({
        "online": true,
        "players": to_count(&v["players"]["online"]),
        "maxPlayers": to_count(&v["players"]["max"]),
        "version": version,
        "sample": to_sample(&v["players"]["sample"]),
    })))
}

// 실제로 연결할 곳. sure가 false면 SRV를 확인하지 못해 적힌 주소를 그대로 쓴 것이다 (연결이 안 돼도 꺼졌다고 말할 수 없다)
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub sure: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Srv {
    Found(String, u16),
    Missing, // SRV를 쓰지 않는 주소
    Unknown, // 확인하지 못함 (DNS가 답하지 않음 등)
}

const SRV_LIMIT: Duration = Duration::from_millis(1500);
const UNSURE_LIMIT: Duration = Duration::from_millis(1200); // SRV까지 더해도 자동 접속 확인(3초) 안에 끝나게

// 마인크래프트는 포트가 25565일 때만 _minecraft._tcp SRV를 찾는다. IP와 점이 없는 이름(localhost 등)은 찾을 것이 없다.
fn may_have_srv(host: &str, port: u16) -> bool {
    port == 25565 && host.contains('.') && host.parse::<std::net::IpAddr>().is_err()
}

fn target_of(host: &str, port: u16, srv: Srv) -> Target {
    match srv {
        Srv::Found(h, p) => Target { host: h, port: p, sure: true },
        s => Target { host: host.into(), port, sure: s == Srv::Missing },
    }
}

// 적힌 주소 → 게임이 실제로 들어가는 곳 (최대 1.5초)
pub async fn find_target(host: &str, port: u16) -> Target {
    if !may_have_srv(host, port) {
        return target_of(host, port, Srv::Missing);
    }
    let name = format!("_minecraft._tcp.{host}");
    let srv = tokio::time::timeout(SRV_LIMIT, tokio::task::spawn_blocking(move || query_srv(&name))).await;
    target_of(host, port, srv.ok().and_then(|r| r.ok()).unwrap_or(Srv::Unknown))
}

// 윈도우에 SRV를 묻는다 (답이 올 때까지 멈추므로 따로 떼어 부른다)
fn query_srv(name: &str) -> Srv {
    use windows_sys::Win32::Foundation::{DNS_ERROR_RCODE_NAME_ERROR, DNS_INFO_NO_RECORDS, ERROR_INVALID_NAME};
    use windows_sys::Win32::NetworkManagement::Dns::{DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_STANDARD, DNS_RECORDA, DNS_RECORDW, DNS_TYPE_SRV};
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut list: *mut DNS_RECORDA = std::ptr::null_mut();
    let code = unsafe { DnsQuery_W(wide.as_ptr(), DNS_TYPE_SRV, DNS_QUERY_STANDARD, std::ptr::null_mut(), &mut list, std::ptr::null_mut()) };
    if code != 0 {
        let missing = code == DNS_ERROR_RCODE_NAME_ERROR || code == DNS_INFO_NO_RECORDS as u32 || code == ERROR_INVALID_NAME;
        return if missing { Srv::Missing } else { Srv::Unknown };
    }
    let mut found: Vec<(u16, String, u16)> = vec![];
    let mut at = list as *const DNS_RECORDW; // W로 물으면 글자가 UTF-16인 DNS_RECORDW로 온다
    while !at.is_null() {
        let r = unsafe { &*at };
        if r.wType == DNS_TYPE_SRV {
            let d = unsafe { r.Data.SRV };
            if !d.pNameTarget.is_null() {
                let len = (0..).take_while(|&i| unsafe { *d.pNameTarget.add(i) } != 0).count();
                let host = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(d.pNameTarget, len) });
                found.push((d.wPriority, host.trim_end_matches('.').to_string(), d.wPort));
            }
        }
        at = r.pNext;
    }
    if !list.is_null() {
        unsafe { DnsFree(list as *const _, DnsFreeRecordList) };
    }
    // 여러 개면 순서 값이 가장 낮은 것
    found.into_iter().filter(|(_, h, p)| !h.is_empty() && *p != 0).min_by_key(|(prio, _, _)| *prio).map_or(Srv::Missing, |(_, h, p)| Srv::Found(h, p))
}

fn offline(reason: &str) -> Value {
    json!({ "online": false, "reason": reason })
}

// 서버에 연결해 상태를 확인한다. 항상 결과를 돌려준다.
pub async fn check(host: &str, port: u16) -> Value {
    let fut = async {
        let t = find_target(host, port).await;
        check_at(&t, host, port).await
    };
    tokio::time::timeout(Duration::from_secs(5), fut).await.unwrap_or_else(|_| offline("timeout"))
}

// 어디로 갈지 확실하지 않은데 연결이 안 되면 꺼졌다고 하지 않고 "srv-unknown"으로 알린다.
async fn check_at(t: &Target, host: &str, port: u16) -> Value {
    if t.sure {
        return ping(t, host, port).await;
    }
    match tokio::time::timeout(UNSURE_LIMIT, ping(t, host, port)).await {
        Ok(v) if v["online"] == true || v["reason"] == "sleeping" => v,
        _ => offline(SRV_UNKNOWN),
    }
}

pub const SRV_UNKNOWN: &str = "srv-unknown";

// t에 연결해 상태를 묻는다. 인사말에는 게임처럼 사용자가 적은 주소(host, port)를 적는다.
async fn ping(t: &Target, host: &str, port: u16) -> Value {
    let addr = match tokio::net::lookup_host((t.host.as_str(), t.port)).await {
        Ok(mut a) => match a.next() {
            Some(a) => a,
            None => return offline("dns"),
        },
        Err(_) => return offline("dns"),
    };
    let mut s = match tokio::net::TcpStream::connect(addr).await {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => return offline("refused"),
        Err(_) => return offline("error"),
    };
    let t0 = std::time::Instant::now(); // 요청을 보낸 뒤 응답이 올 때까지의 시간(ms)을 화면에 보여 준다
    if s.write_all(&build_request(host, port)).await.is_err() {
        return offline("error");
    }
    let mut buf = vec![];
    let mut chunk = [0u8; 8192];
    loop {
        match s.read(&mut chunk).await {
            Ok(0) => return offline("closed"),
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                match parse_status(&buf) {
                    Ok(Some(mut v)) => {
                        v["latencyMs"] = json!(t0.elapsed().as_millis().min(60_000) as u64);
                        return v;
                    }
                    Ok(None) => {}
                    Err(()) => return offline("invalid-response"),
                }
            }
            Err(_) => return offline("error"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip_and_parse() {
        for n in [0u32, 1, 127, 128, 300, 25565, 2_097_151] {
            let b = encode_varint(n);
            assert_eq!(read_varint(&b, 0).unwrap().unwrap().0 as u32, n);
        }
        let text = br#"{"version":{"name":"1.20.1"},"players":{"online":2,"max":20,"sample":[{"name":"Steve","id":"069a79f4-44e9-4726-a5be-fca90e38aaf5"},{"name":"bad name","id":"x"}]}}"#;
        let mut packet = encode_varint(0);
        packet.extend(encode_varint(text.len() as u32));
        packet.extend_from_slice(text);
        let mut full = encode_varint(packet.len() as u32);
        full.extend(&packet);
        assert!(parse_status(&full[..full.len() - 3]).unwrap().is_none()); // 덜 옴
        let v = parse_status(&full).unwrap().unwrap();
        assert_eq!(v["players"], 2);
        assert_eq!(v["sample"].as_array().unwrap().len(), 1);
        assert!(parse_status(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff]).is_err());
    }

    #[test]
    fn srv_is_looked_up_only_like_the_game() {
        assert!(may_have_srv("play.example.com", 25565));
        for (h, p) in [("play.example.com", 25570), ("127.0.0.1", 25565), ("localhost", 25565)] {
            assert!(!may_have_srv(h, p), "{h}:{p}");
        }
    }

    // 답을 한 번 주는 가짜 서버
    async fn fake_server() -> u16 {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf).await;
            let text = br#"{"players":{"online":1,"max":5}}"#;
            let mut packet = encode_varint(0);
            packet.extend(encode_varint(text.len() as u32));
            packet.extend_from_slice(text);
            let mut full = encode_varint(packet.len() as u32);
            full.extend(&packet);
            let _ = s.write_all(&full).await;
            let _ = s.read(&mut buf).await;
        });
        port
    }

    fn closed_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    #[tokio::test]
    async fn srv_target_is_used_and_unsure_is_not_called_off() {
        let closed = closed_port();
        // 적힌 주소에는 아무도 없어도 SRV가 가리키는 곳이 켜져 있으면 켜진 것이다
        let t = target_of("127.0.0.1", closed, Srv::Found("127.0.0.1".into(), fake_server().await));
        assert_eq!(check_at(&t, "127.0.0.1", closed).await["online"], true);
        // SRV를 안 쓰는 주소는 예전과 같다
        let t = target_of("127.0.0.1", closed, Srv::Missing);
        let v = check_at(&t, "127.0.0.1", closed).await;
        assert!(v["online"] == false && v["reason"] != SRV_UNKNOWN, "{v}");
        // SRV를 확인하지 못했으면 꺼졌다고 하지 않는다. 적힌 주소가 답하면 켜진 것이다
        let t = target_of("127.0.0.1", closed, Srv::Unknown);
        assert_eq!(check_at(&t, "127.0.0.1", closed).await["reason"], SRV_UNKNOWN);
        let open = fake_server().await;
        let t = target_of("127.0.0.1", open, Srv::Unknown);
        assert_eq!(check_at(&t, "127.0.0.1", open).await["online"], true);
    }

    // 실제 DNS: SRV가 있는 주소와 없는 주소 (cargo test live_ -- --ignored)
    #[tokio::test]
    #[ignore]
    async fn live_srv_lookup() {
        // 오래된 공개 SRV 하나로 읽는 법을 확인한다
        assert_eq!(query_srv("_imaps._tcp.gmail.com"), Srv::Found("imap.gmail.com".into(), 993));
        assert_eq!(query_srv("_minecraft._tcp.example.com"), Srv::Missing);
    }
}
