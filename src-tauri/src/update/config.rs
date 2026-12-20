// 서명된 원격 설정(config.json): 서버 주소와 모드 설명을 런처 업데이트 없이 바꿀 수 있게 한다.
// 업데이트 목록(latest.json)과 같은 방식이다: 설정 파일과 서명(config.json.sig)을 GitHub 고정 릴리스(update-manifest)와
// Supabase 버킷(releases)에 올리고, 런처는 앱 안의 공개키로 서명을 확인한 뒤에만 쓴다.
// 서명할 글: "MyLauncher-Web config\n<config.json의 SHA-512>" (다른 서명과 머리말이 다르다). 번호(seq)가 작아지는 설정은 받지 않는다.
// 받은 설정은 디스크에 저장해 두고(서명 포함), 켤 때 다시 확인해서 쓴다. 인터넷이 없어도 마지막 설정으로 동작한다.
use super::manifest::{get_bytes, verify_prefixed};
use super::{RELEASES_REPO, SUPABASE_HOST, SUPABASE_RELEASES_PATH, UPDATE_PUBLIC_KEYS};
use crate::core::{jsonfile, paths};
use serde_json::{json, Value};
use std::sync::{Mutex, Once};
use std::time::Duration;

const CONFIG_NAME: &str = "config.json";
const CONFIG_SIG_NAME: &str = "config.json.sig";
const SIGN_PREFIX: &str = "MyLauncher-Web config";
const MAX_CONFIG_BYTES: usize = 64 * 1024;
const MAX_MODS: usize = 100;
const REFRESH_EVERY: Duration = Duration::from_secs(3 * 60 * 60);

// 설정을 못 받았을 때 쓰는 기본 서버
pub const DEFAULT_SERVER: (&str, u16) = ("kindeo.kro.kr", 25565);

#[derive(Clone, Debug, PartialEq)]
pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub own: bool,
    pub author: String,
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub seq: u64,
    pub server: Option<(String, u16)>,
    pub mods: Vec<ModInfo>,
    pub curseforge_cdn_off: bool,        // CurseForge에서 막힌 파일을 CDN에서 받는 것을 끈다
    pub home_server: Option<HomeServer>, // 집 서버(홈 서버 컨트롤의 런처 배포)에서 모드 목록을 받는다
}

// 집 서버: 목록 주소(https, /manifest.json), 목록 서명 공개키, 그 서버 인증서의 SHA-256 지문.
// 집 서버 인증서는 스스로 만든 것이라 인증 기관 대신 이 지문만 믿는다. 셋 다 서명된 설정 안에 있어서 바꿔치기할 수 없다.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeServer {
    pub url: url::Url,
    pub public_key: String,
    pub cert_sha256: String,
}

static CURRENT: Mutex<Option<Config>> = Mutex::new(None);

// 지금 쓸 서버 주소 (원격 설정이 있으면 그것, 없으면 기본값)
pub fn server_address() -> (String, u16) {
    CURRENT.lock().unwrap().as_ref().and_then(|c| c.server.clone()).unwrap_or((DEFAULT_SERVER.0.to_string(), DEFAULT_SERVER.1))
}

// 집 서버 설정 (원격 설정에 없으면 None → GitHub 목록만 쓴다)
pub fn home_server() -> Option<HomeServer> {
    CURRENT.lock().unwrap().as_ref().and_then(|c| c.home_server.clone())
}

// 집 서버 항목 읽기. 하나라도 이상하면 통째로 무시한다.
pub fn parse_home_server(v: &Value) -> Option<HomeServer> {
    let url = url::Url::parse(v["url"].as_str()?).ok()?;
    let host_ok = url.host_str().is_some_and(valid_host);
    let shape_ok = url.scheme() == "https" && url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none();
    if !(host_ok && shape_ok && url.path() == "/manifest.json") {
        return None;
    }
    let public_key = v["publicKey"].as_str().filter(|k| crate::re!(r"^MCowBQYDK2VwAyEA[A-Za-z0-9+/]{43}=$").is_match(k))?.to_string();
    let cert_sha256 = v["certSha256"].as_str().filter(|c| crate::re!(r"^[0-9a-f]{64}$").is_match(c))?.to_string();
    Some(HomeServer { url, public_key, cert_sha256 })
}

// 집 서버 목록 서명 확인. 서명할 글: "MyLauncher-Web home-pack\n<목록의 SHA-512>" (원격 설정·업데이트 서명과 머리말이 다르다).
pub const HOME_PACK_PREFIX: &str = "MyLauncher-Web home-pack";
pub fn verify_home_pack(body: &[u8], sig: &str, public_key: &str) -> bool {
    verify_prefixed(HOME_PACK_PREFIX, body, sig, &[public_key])
}

// CurseForge에서 막힌 파일을 CDN에서 받지 않기로 했는지 (원격 설정이 없으면 받는다)
pub fn curseforge_cdn_off() -> bool {
    CURRENT.lock().unwrap().as_ref().is_some_and(|c| c.curseforge_cdn_off)
}

// 원격 설정에 있는 모드 설명 (없으면 None → 기본 설명을 쓴다)
pub fn mod_info(id: &str) -> Option<ModInfo> {
    CURRENT.lock().unwrap().as_ref().and_then(|c| c.mods.iter().find(|m| m.id == id).cloned())
}

// 서버 주소로 쓸 수 있는 이름인가: 점이 하나 이상 있는 영문·숫자·하이픈 이름 또는 IPv4 모양. 길이 253 이하.
pub fn valid_host(h: &str) -> bool {
    h.len() <= 253 && h.contains('.') && crate::re!(r"^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?)+$").is_match(h)
}

fn text(v: &Value, max: usize) -> Option<String> {
    v.as_str().and_then(|s| crate::mods::meta::clean_text(s, max, false))
}

// 설정 읽기. 모양이 어긋난 항목은 건너뛰고, 서버 주소가 이상하면 서버 항목은 무시한다.
pub fn parse_config(bytes: &[u8]) -> Result<Config, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "원격 설정을 읽지 못했어요.".to_string())?;
    if v["schema"] != 1 {
        return Err("원격 설정의 형식이 달라요.".into());
    }
    let seq = v["seq"].as_u64().ok_or("원격 설정에 번호가 없어요.")?;
    let server = match (v["server"]["host"].as_str(), v["server"]["port"].as_u64()) {
        (Some(h), Some(p)) if valid_host(h) && (1..=65535).contains(&p) => Some((h.to_string(), p as u16)),
        _ => None,
    };
    let mut mods: Vec<ModInfo> = vec![];
    for i in v["mods"].as_array().into_iter().flatten().take(MAX_MODS) {
        let Some(id) = i["id"].as_str().filter(|id| crate::re!(r"^[a-z0-9][a-z0-9_-]{0,60}$").is_match(id)) else { continue };
        let Some(name) = text(&i["name"], 60) else { continue };
        if mods.iter().any(|m| m.id == id) {
            continue;
        }
        mods.push(ModInfo { id: id.into(), name, desc: text(&i["desc"], 200).unwrap_or_default(), own: i["own"] == true, author: text(&i["author"], 40).unwrap_or_default() });
    }
    Ok(Config { seq, server, mods, curseforge_cdn_off: v["curseforgeCdn"] == false, home_server: parse_home_server(&v["homeServer"]) })
}

// 설정을 받을 곳들: GitHub 고정 릴리스, 예비로 Supabase 버킷. 서명이 맞는 것 중 번호가 가장 큰 것을 쓴다.
fn sources() -> Vec<(String, String)> {
    let github = format!("https://github.com/{RELEASES_REPO}/releases/download/update-manifest");
    let supabase = format!("https://{}{}", SUPABASE_HOST, SUPABASE_RELEASES_PATH.trim_end_matches('/'));
    [github, supabase].into_iter().map(|b| (format!("{b}/{CONFIG_NAME}"), format!("{b}/{CONFIG_SIG_NAME}"))).collect()
}

fn seq_file() -> std::path::PathBuf {
    paths::user_data().join("remote-config-seq.json")
}
fn cache_file() -> std::path::PathBuf {
    paths::user_data().join("remote-config.json")
}
fn read_seq() -> u64 {
    jsonfile::read_json_value(&seq_file()).and_then(|v| v["seq"].as_u64()).unwrap_or(0)
}

// 서명을 확인하고 읽는다. 번호가 stored보다 작으면 거부한다.
pub fn verify_and_parse(body: &[u8], sig: &str, stored_seq: u64) -> Result<Config, String> {
    if !verify_prefixed(SIGN_PREFIX, body, sig, &UPDATE_PUBLIC_KEYS) {
        return Err("원격 설정의 서명이 맞지 않아요.".into());
    }
    let c = parse_config(body)?;
    if c.seq < stored_seq {
        return Err("원격 설정이 오래된 것이라 받지 않았어요. (서명 번호)".into());
    }
    Ok(c)
}

// 저장해 둔 설정을 읽는다 (켤 때 한 번). 서명을 다시 확인하므로 파일을 바꿔치기해도 쓰이지 않는다.
pub fn load_cache() {
    let Some(v) = jsonfile::read_json_value(&cache_file()) else { return };
    let (Some(body), Some(sig)) = (v["body"].as_str(), v["sig"].as_str()) else { return };
    if let Ok(c) = verify_and_parse(body.as_bytes(), sig, read_seq()) {
        *CURRENT.lock().unwrap() = Some(c);
    }
}

// 인터넷에서 새 설정을 받는다. 못 받으면 지금 설정을 그대로 둔다. 오류 문장을 돌려준다.
pub async fn refresh() -> Result<(), String> {
    let stored = read_seq();
    let mut best: Option<(Config, Vec<u8>, String)> = None;
    let mut last_err = "원격 설정을 받지 못했어요.".to_string();
    for (cfg_url, sig_url) in sources() {
        let got = async {
            let body = get_bytes(&cfg_url, MAX_CONFIG_BYTES).await?;
            let sig = String::from_utf8(get_bytes(&sig_url, 1024).await?).map_err(|_| "원격 설정 서명을 읽지 못했어요.".to_string())?;
            verify_and_parse(&body, &sig, stored).map(|c| (c, body, sig))
        }
        .await;
        match got {
            Ok((c, body, sig)) => {
                if best.as_ref().is_none_or(|b| c.seq > b.0.seq) {
                    best = Some((c, body, sig));
                }
            }
            Err(e) => last_err = e,
        }
    }
    let Some((c, body, sig)) = best else { return Err(last_err) };
    if c.seq >= stored {
        let _ = jsonfile::write_json(&seq_file(), &json!({ "seq": c.seq }), false);
        if let Ok(body_text) = String::from_utf8(body) {
            let _ = jsonfile::write_json(&cache_file(), &json!({ "body": body_text, "sig": sig }), false);
        }
    }
    *CURRENT.lock().unwrap() = Some(c);
    Ok(())
}

// 켤 때 저장된 설정을 읽고, 바로 새 설정을 받아 보고, 이후 3시간마다 다시 받는다. 여러 번 불러도 한 번만 시작한다.
pub fn start_background() {
    static START: Once = Once::new();
    START.call_once(|| {
        load_cache();
        tauri::async_runtime::spawn(async move {
            loop {
                // 설정이 아직 올라와 있지 않거나(404) 인터넷이 없는 것은 정상이라 조용히 넘어간다.
                let _ = refresh().await;
                tokio::time::sleep(REFRESH_EVERY).await;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use ed25519_dalek::Signer;
    use sha2::Digest;

    fn body() -> Vec<u8> {
        serde_json::to_vec(&json!({
            "schema": 1, "seq": 3,
            "server": { "host": "play.example.com", "port": 25570 },
            "mods": [
                { "id": "rpgcore", "name": "RPG Core", "desc": "핵심 모드", "own": true, "author": "kindeo" },
                { "id": "Bad Id", "name": "x" },
                { "id": "rpgcore", "name": "중복" },
                { "id": "nogood", "name": "" }
            ]
        }))
        .unwrap()
    }

    #[test]
    fn host_rules() {
        assert!(valid_host("kindeo.kro.kr") && valid_host("play.example.com") && valid_host("1.2.3.4") && valid_host("a-b.c"));
        for bad in ["localhost", "a b.com", "evil.com/x", "evil.com:1", "-a.com", "a..com", "", "a.com\n", "한글.kr", &"a".repeat(64), &format!("{}.com", "a".repeat(64))] {
            assert!(!valid_host(bad), "{bad}");
        }
    }

    #[test]
    fn parsing_keeps_good_entries_only() {
        let c = parse_config(&body()).unwrap();
        assert_eq!(c.seq, 3);
        assert_eq!(c.server, Some(("play.example.com".into(), 25570)));
        assert_eq!(c.mods.len(), 1);
        assert!(c.mods[0].own && c.mods[0].name == "RPG Core");
        // 서버 주소가 이상하면 서버 항목만 무시한다
        let c = parse_config(br#"{"schema":1,"seq":1,"server":{"host":"bad host","port":25565}}"#).unwrap();
        assert!(c.server.is_none());
        let c = parse_config(br#"{"schema":1,"seq":1,"server":{"host":"a.example.com","port":0}}"#).unwrap();
        assert!(c.server.is_none());
        // CDN 받기는 false라고 적었을 때만 꺼진다
        assert!(!c.curseforge_cdn_off);
        assert!(parse_config(br#"{"schema":1,"seq":1,"curseforgeCdn":false}"#).unwrap().curseforge_cdn_off);
        assert!(!parse_config(br#"{"schema":1,"seq":1,"curseforgeCdn":true}"#).unwrap().curseforge_cdn_off);
        assert!(parse_config(br#"{"schema":2,"seq":1}"#).is_err());
        assert!(parse_config(br#"{"schema":1}"#).is_err());
        assert!(parse_config(b"x").is_err());
    }

    #[test]
    fn signature_prefix_and_seq() {
        let key = ed25519_dalek::SigningKey::from_bytes(&[11u8; 32]);
        let mut spki = hex::decode("302a300506032b6570032100").unwrap();
        spki.extend(key.verifying_key().as_bytes());
        let pubkey = base64::engine::general_purpose::STANDARD.encode(&spki);
        let b = body();
        let sign = |prefix: &str| {
            let msg = format!("{prefix}\n{}", hex::encode(sha2::Sha512::digest(&b)));
            base64::engine::general_purpose::STANDARD.encode(key.sign(msg.as_bytes()).to_bytes())
        };
        assert!(verify_prefixed(SIGN_PREFIX, &b, &sign(SIGN_PREFIX), &[&pubkey]));
        // 업데이트 목록 서명으로는 설정을 인정하지 않는다 (머리말이 다르다)
        assert!(!verify_prefixed(SIGN_PREFIX, &b, &sign("MyLauncher-Web manifest"), &[&pubkey]));
        assert!(!verify_prefixed(SIGN_PREFIX, &b, &sign("MyLauncher-Web update"), &[&pubkey]));
        // 진짜 열쇠가 아니면 verify_and_parse가 거부한다
        assert!(verify_and_parse(&b, &sign(SIGN_PREFIX), 0).is_err());
    }

    // scripts/make-remote-config.mjs가 만든 파일을 앱의 검사로 확인한다 (임시 키로). 폴더를 CONFIG_TEST_DIR로 준다 (config.json, config.json.sig, pub.b64).
    #[test]
    #[ignore]
    fn script_made_config_passes_app_checks() {
        let dir = std::path::PathBuf::from(std::env::var("CONFIG_TEST_DIR").expect("CONFIG_TEST_DIR"));
        let body = std::fs::read(dir.join("config.json")).unwrap();
        let sig = std::fs::read_to_string(dir.join("config.json.sig")).unwrap();
        let pubkey = std::fs::read_to_string(dir.join("pub.b64")).unwrap();
        assert!(verify_prefixed(SIGN_PREFIX, &body, &sig, &[pubkey.trim()]));
        assert!(!verify_prefixed(SIGN_PREFIX, &body, &sig, &UPDATE_PUBLIC_KEYS));
        let c = parse_config(&body).unwrap();
        assert_eq!(c.seq, 8);
        assert_eq!(c.server, Some(("kindeo.kro.kr".into(), 25565)));
        assert_eq!(c.mods.len(), 6);
    }

    // 실제 GitHub의 원격 설정을 앱의 검사로 받아 확인한다 (인터넷 필요, 저장하지 않음): cargo test live_config -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_config_verifies_with_real_keys() {
        let (cfg_url, sig_url) = sources().remove(0);
        let body = get_bytes(&cfg_url, MAX_CONFIG_BYTES).await.unwrap();
        let sig = String::from_utf8(get_bytes(&sig_url, 1024).await.unwrap()).unwrap();
        let c = verify_and_parse(&body, &sig, 0).unwrap();
        println!("config seq={} 서버={:?} 모드 설명={}개", c.seq, c.server, c.mods.len());
        assert!(c.seq >= 1 && c.server.is_some() && !c.mods.is_empty());
    }

    #[test]
    fn defaults_without_config() {
        // 설정이 없을 때(이 시험 프로세스에서는 아직 아무것도 읽지 않음) 기본 서버와 기본 모드 정보를 쓴다.
        assert_eq!(DEFAULT_SERVER, ("kindeo.kro.kr", 25565));
        assert!(mod_info("zzz-none").is_none());
    }

    #[test]
    fn sources_are_allowed_addresses() {
        for (c, s) in sources() {
            assert!(super::super::is_allowed_url(&url::Url::parse(&c).unwrap()) && super::super::is_allowed_url(&url::Url::parse(&s).unwrap()));
        }
    }
}
