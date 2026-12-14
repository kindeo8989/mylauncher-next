// 집 서버(홈 서버 컨트롤의 "런처 배포")에서 서버 모드 목록을 받는다.
// - 주소·공개키·인증서 지문은 서명된 원격 설정(update/config.rs의 homeServer)에서만 온다.
// - 연결: https. 집 서버 인증서는 스스로 만든 것이라 인증 기관 대신 SHA-256 지문이 같은지만 본다. 넘어가기(리다이렉트)는 따르지 않는다.
// - 목록: 서명("MyLauncher-Web home-pack\n<SHA-512>")이 맞아야 하고, 번호(seq)가 지난번보다 작으면 거부한다(옛 목록 되돌리기 막기).
// - 파일 주소는 목록 주소 기준 "files/<sha256>". 받은 뒤 크기·지문 확인은 다른 파일과 같다(sync.rs).
// - 집 서버에 닿지 못하면 manifest.rs가 GitHub 목록으로 돌아간다.
// 형식: 홈 서버 컨트롤 저장소의 docs/launcher-distribution.md
use crate::core::{http, jsonfile, paths};
use crate::update::config::{self, HomeServer};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_SIG_BYTES: usize = 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

// ───────── 인증서 지문 확인 ─────────

#[derive(Debug)]
struct PinnedCert {
    sha256: String,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for PinnedCert {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        use sha2::Digest;
        if hex::encode(sha2::Sha256::digest(end_entity.as_ref())) == self.sha256 {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("집 서버 인증서 지문이 원격 설정과 달라요.".into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

fn build_client(cert_sha256: &str) -> Result<reqwest::Client, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(PinnedCert { sha256: cert_sha256.to_string(), provider: provider.clone() });
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    reqwest::Client::builder()
        .user_agent(paths::user_agent())
        .use_preconfigured_tls(tls)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .no_proxy() // 집 서버는 프록시를 거치지 않는다 (지문 확인은 끝에서 끝까지 해야 한다)
        .build()
        .map_err(|e| http::short_error(&e))
}

// 지문마다 연결 묶음 하나를 만들어 두고 같이 쓴다.
fn client(home: &HomeServer) -> Result<reqwest::Client, String> {
    static CACHE: Mutex<Option<(String, reqwest::Client)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((pin, c)) = cache.as_ref() {
        if *pin == home.cert_sha256 {
            return Ok(c.clone());
        }
    }
    let c = build_client(&home.cert_sha256)?;
    *cache = Some((home.cert_sha256.clone(), c.clone()));
    Ok(c)
}

// ───────── 주소 규칙 ─────────

// 집 서버 파일 주소인가: 같은 https 호스트·포트의 /files/<sha256> 하나뿐.
pub fn is_home_file_url(home: &HomeServer, v: &str) -> bool {
    let Ok(u) = url::Url::parse(v) else { return false };
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.fragment().is_none()
        && u.host_str() == home.url.host_str()
        && u.port_or_known_default() == home.url.port_or_known_default()
        && u.path().strip_prefix("/files/").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub fn is_home_url(v: &str) -> bool {
    config::home_server().is_some_and(|h| is_home_file_url(&h, v))
}

// 이 주소를 받을 때 쓸 연결 (집 서버 주소면 지문 확인 연결, 아니면 None)
pub fn client_for(v: &str) -> Option<Result<reqwest::Client, String>> {
    let home = config::home_server()?;
    is_home_file_url(&home, v).then(|| client(&home))
}

// 목록의 "files/<sha256>" 를 목록 주소 기준 전체 주소로 바꾼다. 다른 모양의 주소는 거부한다.
pub fn resolve_urls(home: &HomeServer, m: &mut Value) -> Result<(), String> {
    for f in m["files"].as_array_mut().into_iter().flatten() {
        let rel = f["url"].as_str().unwrap_or("");
        let abs = home.url.join(rel).map_err(|_| "집 서버 목록의 파일 주소가 올바르지 않아요.".to_string())?;
        if !is_home_file_url(home, abs.as_str()) || f["sha256"].as_str() != abs.path().strip_prefix("/files/") {
            return Err("집 서버 목록의 파일 주소가 올바르지 않아요.".into());
        }
        f["url"] = abs.to_string().into();
    }
    Ok(())
}

// ───────── 번호(seq) ─────────

fn seq_file() -> std::path::PathBuf {
    paths::user_data().join("home-pack-seq.json")
}

// 지난번 번호보다 작으면 거부. 공개키가 바뀌었으면(새 집 서버) 처음부터 센다.
pub fn check_seq(stored: &Value, public_key: &str, seq: u64) -> Result<(), String> {
    let last = if stored["publicKey"] == public_key { stored["seq"].as_u64().unwrap_or(0) } else { 0 };
    if seq < last {
        return Err(format!("집 서버 목록이 지난번보다 오래된 것이라 받지 않았어요. (번호 {seq} < {last})"));
    }
    Ok(())
}

// ───────── 받기 ─────────

async fn get_limited(c: &reqwest::Client, url: &str, max: usize, cancel: &CancellationToken) -> Result<Vec<u8>, String> {
    let res = tokio::select! {
        _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()),
        r = tokio::time::timeout(TIMEOUT, c.get(url).send()) => r.map_err(|_| "시간 초과".to_string())?.map_err(|e| http::short_error(&e))?,
    };
    let status = res.status().as_u16();
    if !res.status().is_success() {
        return Err(format!("서버 응답 오류 ({status})"));
    }
    if res.content_length().is_some_and(|l| l as usize > max) {
        return Err("응답이 너무 커요.".into());
    }
    let bytes = tokio::time::timeout(TIMEOUT, res.bytes()).await.map_err(|_| "시간 초과".to_string())?.map_err(|e| http::short_error(&e))?;
    if bytes.len() > max {
        return Err("응답이 너무 커요.".into());
    }
    Ok(bytes.to_vec())
}

// 서명·번호를 확인한 목록 (파일 주소는 전체 주소로 바꿔서). 원격 설정에 집 서버가 없으면 None.
pub async fn fetch(cancel: &CancellationToken) -> Option<Result<Value, String>> {
    let home = config::home_server()?;
    Some(fetch_from(&home, cancel).await)
}

async fn fetch_from(home: &HomeServer, cancel: &CancellationToken) -> Result<Value, String> {
    let c = client(home)?;
    let body = get_limited(&c, home.url.as_str(), MAX_MANIFEST_BYTES, cancel).await?;
    let sig_url = home.url.join("manifest.json.sig").map_err(|e| e.to_string())?;
    let sig = String::from_utf8(get_limited(&c, sig_url.as_str(), MAX_SIG_BYTES, cancel).await?).map_err(|_| "목록 서명을 읽지 못했어요.".to_string())?;
    if !config::verify_home_pack(&body, &sig, &home.public_key) {
        return Err("집 서버 목록의 서명이 맞지 않아요.".into());
    }
    let mut m: Value = serde_json::from_slice(&body).map_err(|e| format!("JSON 오류: {e}"))?;
    let seq = m["seq"].as_u64().ok_or("집 서버 목록에 번호가 없어요.")?;
    let file = seq_file();
    check_seq(&jsonfile::read_json_value(&file).unwrap_or(Value::Null), &home.public_key, seq)?;
    resolve_urls(home, &mut m)?;
    crate::mods::manifest::validate(&m)?;
    let _ = jsonfile::write_json(&file, &json!({ "publicKey": home.public_key, "seq": seq }), false);
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> HomeServer {
        HomeServer { url: url::Url::parse("https://myhome.kro.kr:7481/manifest.json").unwrap(), public_key: "k".into(), cert_sha256: "a".repeat(64) }
    }

    #[test]
    fn home_file_urls() {
        let h = home();
        let sha = "0123456789abcdef".repeat(4);
        assert!(is_home_file_url(&h, &format!("https://myhome.kro.kr:7481/files/{sha}")));
        assert!(!is_home_file_url(&h, &format!("http://myhome.kro.kr:7481/files/{sha}")), "http 안 됨");
        assert!(!is_home_file_url(&h, &format!("https://myhome.kro.kr/files/{sha}")), "포트가 달라도 안 됨");
        assert!(!is_home_file_url(&h, &format!("https://evil.kro.kr:7481/files/{sha}")));
        assert!(!is_home_file_url(&h, "https://myhome.kro.kr:7481/files/../secret"));
        assert!(!is_home_file_url(&h, &format!("https://myhome.kro.kr:7481/files/{}", sha.to_uppercase())));
        assert!(!is_home_file_url(&h, &format!("https://myhome.kro.kr:7481/files/{sha}?x=1")));
        assert!(!is_home_file_url(&h, &format!("https://u@myhome.kro.kr:7481/files/{sha}")));
    }

    #[test]
    fn resolves_relative_file_urls() {
        let h = home();
        let sha = "b".repeat(64);
        let mut m = json!({ "files": [{ "path": "mods/a.jar", "url": format!("files/{sha}"), "sha256": sha }] });
        resolve_urls(&h, &mut m).unwrap();
        assert_eq!(m["files"][0]["url"], format!("https://myhome.kro.kr:7481/files/{sha}"));

        // 다른 곳을 가리키거나 지문과 주소가 다르면 거부
        for bad in ["https://evil.com/files/x", "../files/x", &format!("files/{}", "c".repeat(64))] {
            let mut m = json!({ "files": [{ "path": "mods/a.jar", "url": bad, "sha256": sha }] });
            assert!(resolve_urls(&h, &mut m).is_err(), "{bad}");
        }
    }

    #[test]
    fn seq_rollback_is_refused() {
        let stored = json!({ "publicKey": "k1", "seq": 5 });
        assert!(check_seq(&stored, "k1", 5).is_ok());
        assert!(check_seq(&stored, "k1", 6).is_ok());
        assert!(check_seq(&stored, "k1", 4).unwrap_err().contains("오래된"));
        assert!(check_seq(&stored, "k2", 1).is_ok(), "새 집 서버면 처음부터");
        assert!(check_seq(&Value::Null, "k1", 1).is_ok());
    }

    #[test]
    fn parses_home_server_from_config() {
        let key = "MCowBQYDK2VwAyEAGiJ7GAJ7MeilIcFckK+kBMUaq3QPmbvewWyQ3d4ncHk=";
        let good = json!({ "url": "https://myhome.kro.kr:7481/manifest.json", "publicKey": key, "certSha256": "a".repeat(64) });
        let h = config::parse_home_server(&good).unwrap();
        assert_eq!(h.url.port(), Some(7481));
        for (field, bad) in [
            ("url", json!("http://myhome.kro.kr:7481/manifest.json")),
            ("url", json!("https://myhome.kro.kr:7481/other.json")),
            ("url", json!("https://localhost:7481/manifest.json")),
            ("publicKey", json!("MCow")),
            ("certSha256", json!("A".repeat(64))),
        ] {
            let mut v = good.clone();
            v[field] = bad;
            assert!(config::parse_home_server(&v).is_none(), "{field}");
        }
    }

    // 실제 집 서버에서 받아 보기 (MYLAUNCHER_HOME_TEST 에 원격 설정의 homeServer JSON 을 넣고):
    // cargo test live_home -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_home_manifest() {
        let v: Value = serde_json::from_str(&std::env::var("MYLAUNCHER_HOME_TEST").expect("MYLAUNCHER_HOME_TEST")).unwrap();
        let h = config::parse_home_server(&v).expect("homeServer 모양");
        let c = client(&h).unwrap();
        let body = get_limited(&c, h.url.as_str(), MAX_MANIFEST_BYTES, &CancellationToken::new()).await.unwrap();
        let sig = String::from_utf8(get_limited(&c, h.url.join("manifest.json.sig").unwrap().as_str(), MAX_SIG_BYTES, &CancellationToken::new()).await.unwrap()).unwrap();
        assert!(config::verify_home_pack(&body, &sig, &h.public_key), "서명");
        let mut m: Value = serde_json::from_slice(&body).unwrap();
        resolve_urls(&h, &mut m).unwrap();
        // validate 는 원격 설정이 집 서버를 가리킬 때만 파일 주소를 허용하므로 여기서는 모양만 본다
        println!("번호 {} · 파일 {}개", m["seq"], m["files"].as_array().unwrap().len());
        let first = m["files"][0]["url"].as_str().unwrap().to_string();
        let res = c.get(&first).send().await.unwrap();
        assert!(res.status().is_success());
        println!("첫 파일 받기 OK: {first}");

        // 지문이 다르면 연결이 안 된다
        let wrong = build_client(&"0".repeat(64)).unwrap();
        assert!(wrong.get(h.url.as_str()).send().await.is_err(), "다른 지문은 거부");
    }
}
