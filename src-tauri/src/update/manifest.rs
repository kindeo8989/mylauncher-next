// 서명된 업데이트 목록(latest.json).
// 릴리스마다 목록 파일(latest.json)과 그 서명(latest.json.sig)을 고정 릴리스(update-manifest)에 올린다.
// 목록에는 버전별로 설치 파일의 크기·SHA-512·서명·받을 주소들이 들어 있다.
// 런처는 목록의 서명을 앱 안의 공개키로 확인한 뒤에만 믿는다. 설치 파일도 목록의 지문과 서명으로 한 번 더 확인한다.
// 번호(seq)는 릴리스마다 커진다. 지금까지 본 가장 큰 번호보다 작은 목록은 오래된 것이라 받지 않는다 (되돌리기 공격 방지).
use super::{get_checked_with, is_allowed_url, is_transient_result, public_key, version_re, MAX_INSTALLER_BYTES, RELEASES_REPO, UPDATE_PUBLIC_KEYS};
use crate::core::{http, jsonfile, paths};
use base64::Engine;
use serde_json::{json, Value};
use sha2::Digest;
use std::time::Duration;

pub const MANIFEST_NAME: &str = "latest.json";
pub const MANIFEST_SIG_NAME: &str = "latest.json.sig";
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_ENTRIES: usize = 300;
const MAX_MIRRORS: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub version: String,
    pub channel: String, // "stable" | "test"
    pub date: String,
    pub size: u64,
    pub sha512: String,
    pub sig: String,
    pub mirrors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Manifest {
    pub seq: u64,
    pub versions: Vec<Entry>, // 새 버전이 앞
}

// 목록을 받을 곳들 (앞에서부터): GitHub의 고정 릴리스, 예비로 Supabase 버킷. 서명이 맞는 것 중 번호가 가장 큰 목록을 쓴다.
fn sources() -> Vec<(String, String)> {
    let github = format!("https://github.com/{RELEASES_REPO}/releases/download/update-manifest");
    let supabase = format!("https://{}{}", super::SUPABASE_HOST, super::SUPABASE_RELEASES_PATH.trim_end_matches('/'));
    [github, supabase].into_iter().map(|b| (format!("{b}/{MANIFEST_NAME}"), format!("{b}/{MANIFEST_SIG_NAME}"))).collect()
}

// 목록 서명을 확인할 글: "MyLauncher-Web manifest\n<목록 파일의 SHA-512(16진수)>"
// 설치 파일 서명("MyLauncher-Web update\n…")과 머리말이 달라서, 설치 파일 서명을 목록 서명으로 쓸 수 없다.
#[cfg(test)]
pub fn signed_manifest_message(bytes: &[u8]) -> Vec<u8> {
    format!("MyLauncher-Web manifest\n{}", hex::encode(sha2::Sha512::digest(bytes))).into_bytes()
}

pub fn verify_manifest_signature(bytes: &[u8], signature_b64: &str, keys: &[&str]) -> bool {
    verify_prefixed("MyLauncher-Web manifest", bytes, signature_b64, keys)
}

// 머리말(prefix)과 파일의 SHA-512를 묶은 글에 대한 Ed25519 서명을 확인한다. 머리말이 다르면 다른 종류 파일의 서명으로 둔갑시킬 수 없다.
pub(super) fn verify_prefixed(prefix: &str, bytes: &[u8], signature_b64: &str, keys: &[&str]) -> bool {
    let text = signature_b64.trim();
    if !crate::re!(r"^[A-Za-z0-9+/]{86}==$").is_match(text) {
        return false;
    }
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(text) else { return false };
    let Ok(sig) = ed25519_dalek::Signature::from_slice(&sig) else { return false };
    let msg = format!("{prefix}\n{}", hex::encode(sha2::Sha512::digest(bytes))).into_bytes();
    keys.iter().filter_map(|k| public_key(k)).any(|k| k.verify_strict(&msg, &sig).is_ok())
}

// 목록 읽기. 모양이 어긋난 항목은 건너뛴다 (서명이 맞아도 예상 밖의 값은 믿지 않는다).
pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "업데이트 목록을 읽지 못했어요.".to_string())?;
    if v["schema"] != 1 {
        return Err("업데이트 목록의 형식이 달라요. 런처를 새로 설치해야 할 수 있어요.".into());
    }
    let seq = v["seq"].as_u64().ok_or("업데이트 목록에 번호가 없어요.")?;
    let list = v["versions"].as_array().ok_or("업데이트 목록에 버전이 없어요.")?;
    let (date_re, hex_re, sig_re) = (crate::re!(r"^\d{4}-\d{2}-\d{2}$"), crate::re!(r"^[0-9a-f]{128}$"), crate::re!(r"^[A-Za-z0-9+/]{86}==$"));
    let mut out: Vec<Entry> = vec![];
    for i in list.iter().take(MAX_ENTRIES) {
        let (Some(version), Some(channel), Some(sha512), Some(sig), Some(size)) = (i["version"].as_str(), i["channel"].as_str(), i["sha512"].as_str(), i["sig"].as_str(), i["size"].as_u64()) else {
            continue;
        };
        if !version_re().is_match(version) || !matches!(channel, "stable" | "test") || !hex_re.is_match(sha512) || !sig_re.is_match(sig) || size == 0 || size > MAX_INSTALLER_BYTES {
            continue;
        }
        let mirrors: Vec<String> =
            i["mirrors"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).filter(|m| url::Url::parse(m).is_ok_and(|u| is_allowed_url(&u))).take(MAX_MIRRORS).map(String::from).collect();
        if mirrors.is_empty() || out.iter().any(|e| e.version == version) {
            continue;
        }
        let date = i["date"].as_str().map(str::trim).filter(|d| date_re.is_match(d)).unwrap_or("").to_string();
        out.push(Entry { version: version.into(), channel: channel.into(), date, size, sha512: sha512.into(), sig: sig.into(), mirrors });
    }
    out.sort_by(|a, b| crate::core::version::compare_versions(&b.version, &a.version));
    Ok(Manifest { seq, versions: out })
}

// 목록 번호가 지금까지 본 가장 큰 번호보다 작으면 오래된 목록이라 받지 않는다.
pub fn seq_ok(stored: u64, new: u64) -> bool {
    new >= stored
}

fn seq_file() -> std::path::PathBuf {
    paths::user_data().join("update-manifest-seq.json")
}

fn read_seq() -> u64 {
    jsonfile::read_json_value(&seq_file()).and_then(|v| v["seq"].as_u64()).unwrap_or(0)
}

fn store_seq(seq: u64) {
    let _ = jsonfile::write_json(&seq_file(), &json!({ "seq": seq }), false);
}

// 새 정식 버전 중 가장 높은 것
pub fn newest_stable(m: &Manifest) -> Option<&Entry> {
    m.versions.iter().find(|e| e.channel == "stable")
}

pub(super) async fn get_bytes(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let res = http::with_retry(&http::RETRY_SHORT, || get_checked_with(url, Duration::from_secs(15), None), is_transient_result).await?;
    let s = res.status().as_u16();
    if s == 404 {
        return Err("업데이트 목록을 찾지 못했어요. (404)".into());
    }
    if !res.status().is_success() {
        return Err(http::status_message("업데이트 목록", s));
    }
    if res.content_length().is_some_and(|l| l as usize > max) {
        return Err("업데이트 목록이 너무 커요.".into());
    }
    let bytes = res.bytes().await.map_err(|e| http::short_error(&e))?;
    if bytes.len() > max {
        return Err("업데이트 목록이 너무 커요.".into());
    }
    Ok(bytes.to_vec())
}

async fn fetch_one(manifest_url: &str, sig_url: &str) -> Result<Manifest, String> {
    // 목록과 서명은 서로 기다릴 필요가 없어서 동시에 받는다 (켤 때 업데이트 확인이 빨라진다)
    let (body, sig) = tokio::try_join!(get_bytes(manifest_url, MAX_MANIFEST_BYTES), get_bytes(sig_url, 1024))?;
    let sig = String::from_utf8(sig).map_err(|_| "업데이트 목록 서명을 읽지 못했어요.".to_string())?;
    if !verify_manifest_signature(&body, &sig, &UPDATE_PUBLIC_KEYS) {
        return Err("업데이트 목록의 서명이 맞지 않아요.".into());
    }
    parse_manifest(&body)
}

// 서명이 맞는 목록 중 번호가 가장 큰 것을 돌려준다. 하나도 못 받으면 마지막 오류.
pub async fn load() -> Result<Manifest, String> {
    let stored = read_seq();
    let mut best: Option<Manifest> = None;
    let mut last_err = "업데이트 목록을 받지 못했어요.".to_string();
    // 받을 곳(GitHub·Supabase)에 동시에 묻는다. 결과는 예전처럼 앞에서부터 차례로 살핀다.
    let srcs = sources();
    let results = futures_util::future::join_all(srcs.iter().map(|(m, s)| fetch_one(m, s))).await;
    for r in results {
        match r {
            Ok(man) if !seq_ok(stored, man.seq) => last_err = "업데이트 목록이 오래된 것이라 받지 않았어요. (서명 번호)".into(),
            Ok(man) => {
                if best.as_ref().is_none_or(|b| man.seq > b.seq) {
                    best = Some(man);
                }
            }
            Err(e) => last_err = e,
        }
    }
    match best {
        Some(m) => {
            if m.seq > stored {
                store_seq(m.seq);
            }
            Ok(m)
        }
        None => Err(last_err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::Signer;

    fn test_key() -> (ed25519_dalek::SigningKey, String) {
        let key = ed25519_dalek::SigningKey::from_bytes(&[9u8; 32]);
        let mut spki = hex::decode("302a300506032b6570032100").unwrap();
        spki.extend(key.verifying_key().as_bytes());
        let b64 = base64::engine::general_purpose::STANDARD.encode(&spki);
        (key, b64)
    }

    fn sign(key: &ed25519_dalek::SigningKey, bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(key.sign(&signed_manifest_message(bytes)).to_bytes())
    }

    fn sample() -> Vec<u8> {
        let sig = "A".repeat(86) + "==";
        let url = |v: &str| format!("https://github.com/{RELEASES_REPO}/releases/download/v{v}/MyLauncher-Web-Tauri-Setup.exe");
        serde_json::to_vec(&json!({
            "schema": 1, "seq": 5, "updated": "2026-11-09T00:00:00Z",
            "versions": [
                { "version": "1.0.8", "channel": "stable", "date": "2026-11-09", "size": 5000000, "sha512": "a".repeat(128), "sig": sig, "mirrors": [url("1.0.8")] },
                { "version": "1.0.9-test.1", "channel": "test", "date": "bad", "size": 5000000, "sha512": "b".repeat(128), "sig": sig, "mirrors": [url("1.0.9-test.1")] },
                { "version": "1.0.7", "channel": "stable", "size": 5000000, "sha512": "c".repeat(128), "sig": sig, "mirrors": [url("1.0.7"), "https://evil.example/x.exe", "http://github.com/x"] },
                // 아래는 모두 건너뛰어야 한다
                { "version": "1.0.6", "channel": "stable", "size": 5000000, "sha512": "c".repeat(128), "sig": sig, "mirrors": ["https://evil.example/x.exe"] },
                { "version": "1.0.5", "channel": "weird", "size": 5000000, "sha512": "c".repeat(128), "sig": sig, "mirrors": [url("1.0.5")] },
                { "version": "1.0.4", "channel": "stable", "size": 0, "sha512": "c".repeat(128), "sig": sig, "mirrors": [url("1.0.4")] },
                { "version": "1.0.3", "channel": "stable", "size": 5000000, "sha512": "ZZ", "sig": sig, "mirrors": [url("1.0.3")] },
                { "version": "1.0", "channel": "stable", "size": 5000000, "sha512": "c".repeat(128), "sig": sig, "mirrors": [url("1.0")] },
                { "version": "1.0.8", "channel": "stable", "size": 1, "sha512": "d".repeat(128), "sig": sig, "mirrors": [url("1.0.8")] }
            ]
        }))
        .unwrap()
    }

    #[test]
    fn manifest_signature_rules() {
        let (key, pubkey) = test_key();
        let body = sample();
        let sig = sign(&key, &body);
        assert!(verify_manifest_signature(&body, &sig, &[&pubkey]));
        let mut changed = body.clone();
        changed[10] ^= 1;
        assert!(!verify_manifest_signature(&changed, &sig, &[&pubkey])); // 내용이 바뀌면 실패
        assert!(!verify_manifest_signature(&body, &sig, &UPDATE_PUBLIC_KEYS)); // 다른 열쇠면 실패
        assert!(!verify_manifest_signature(&body, "짧음", &[&pubkey]));
        // 설치 파일 서명은 목록 서명으로 쓸 수 없다 (머리말이 다르다)
        let installer_sig = base64::engine::general_purpose::STANDARD.encode(key.sign(&super::super::signed_message("1.0.8", &hex::encode(sha2::Sha512::digest(&body))).unwrap()).to_bytes());
        assert!(!verify_manifest_signature(&body, &installer_sig, &[&pubkey]));
    }

    #[test]
    fn manifest_parsing_skips_bad_entries() {
        let m = parse_manifest(&sample()).unwrap();
        assert_eq!(m.seq, 5);
        let names: Vec<&str> = m.versions.iter().map(|e| e.version.as_str()).collect();
        assert_eq!(names, ["1.0.9-test.1", "1.0.8", "1.0.7"]);
        assert_eq!(m.versions[0].date, ""); // 날짜 모양이 틀리면 비움
        assert_eq!(m.versions[2].mirrors.len(), 1); // 허용되지 않은 주소는 뺀다
        assert_eq!(m.versions[1].size, 5_000_000); // 같은 버전이 또 있으면 앞의 것만
        assert_eq!(newest_stable(&m).unwrap().version, "1.0.8");
    }

    #[test]
    fn supabase_mirror_is_accepted_and_sources_are_allowed() {
        let sig = "A".repeat(86) + "==";
        let body = serde_json::to_vec(&json!({ "schema": 1, "seq": 1, "versions": [{
            "version": "1.0.9", "channel": "stable", "size": 5000000, "sha512": "a".repeat(128), "sig": sig,
            "mirrors": [
                "https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/MyLauncher-Web-Tauri-Setup.exe",
                "https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/other/x.exe"
            ] }] }))
        .unwrap();
        let m = parse_manifest(&body).unwrap();
        assert_eq!(m.versions[0].mirrors.len(), 1); // 허용된 버킷의 주소만 남는다
                                                    // 목록 받을 곳은 모두 허용된 주소여야 한다
        let src = sources();
        assert_eq!(src.len(), 2);
        for (m, s) in src {
            assert!(is_allowed_url(&url::Url::parse(&m).unwrap()) && is_allowed_url(&url::Url::parse(&s).unwrap()));
        }
    }

    #[test]
    fn manifest_shape_errors() {
        assert!(parse_manifest(b"not json").is_err());
        assert!(parse_manifest(br#"{"schema":2,"seq":1,"versions":[]}"#).is_err());
        assert!(parse_manifest(br#"{"schema":1,"versions":[]}"#).is_err());
        assert!(parse_manifest(br#"{"schema":1,"seq":1}"#).is_err());
        assert!(parse_manifest(br#"{"schema":1,"seq":1,"versions":[]}"#).unwrap().versions.is_empty());
    }

    // scripts/make-manifest.mjs가 만든 파일을 앱의 검사로 확인한다 (임시 키로). 폴더를 MANIFEST_TEST_DIR로 준다 (latest.json, latest.json.sig, pub.b64).
    #[test]
    #[ignore]
    fn script_made_manifest_passes_app_checks() {
        let dir = std::path::PathBuf::from(std::env::var("MANIFEST_TEST_DIR").expect("MANIFEST_TEST_DIR"));
        let body = std::fs::read(dir.join("latest.json")).unwrap();
        let sig = std::fs::read_to_string(dir.join("latest.json.sig")).unwrap();
        let pubkey = std::fs::read_to_string(dir.join("pub.b64")).unwrap();
        assert!(verify_manifest_signature(&body, &sig, &[pubkey.trim()]));
        let m = parse_manifest(&body).unwrap();
        assert_eq!(m.seq, 5);
        assert_eq!(newest_stable(&m).unwrap().version, "1.0.8");
        assert!(!verify_manifest_signature(&body, &sig, &UPDATE_PUBLIC_KEYS));
    }

    // 실제 GitHub의 목록을 앱의 검사로 받아 확인한다 (인터넷 필요, 번호는 저장하지 않음): cargo test live_manifest -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_manifest_verifies_with_real_keys() {
        for (m, s) in sources() {
            let man = fetch_one(&m, &s).await.unwrap_or_else(|e| panic!("{m}: {e}"));
            assert!(man.seq >= 1);
            let first = &man.versions[0];
            assert!(!first.mirrors.is_empty() && first.size > 1_000_000);
            println!(
                "{m}
  seq={} 버전={} 채널={} 크기={}",
                man.seq, first.version, first.channel, first.size
            );
        }
    }

    #[test]
    fn old_manifest_numbers_are_rejected() {
        assert!(seq_ok(5, 5) && seq_ok(5, 6) && seq_ok(0, 1));
        assert!(!seq_ok(5, 4));
    }
}
