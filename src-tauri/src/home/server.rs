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

fn offline(reason: &str) -> Value {
    json!({ "online": false, "reason": reason })
}

// 서버에 연결해 상태를 확인한다. 항상 결과를 돌려준다.
pub async fn check(host: &str, port: u16) -> Value {
    let fut = async {
        let addr = match tokio::net::lookup_host((host, port)).await {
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
    };
    tokio::time::timeout(Duration::from_secs(5), fut).await.unwrap_or_else(|_| offline("timeout"))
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
}
