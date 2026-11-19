// 최신 설치 파일 찾기·받기·서명 확인.
// 런처 업데이트(src-tauri/src/update)와 같은 목록(latest.json)·서명 방식·공개키·허용 주소를 쓴다.
// 공개키·머리말·주소를 바꿀 때는 런처 쪽(update/mod.rs, update/manifest.rs)과 같이 바꾼다.
use base64::Engine;
use futures_util::StreamExt;
use serde_json::Value;
use sha2::Digest;
use std::cmp::Ordering;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const RELEASES_REPO: &str = "kindeo8989/mylauncher-releases";
const SUPABASE_HOST: &str = "pudbxkjkmltlldaiswzd.supabase.co";
const SUPABASE_RELEASES_PATH: &str = "/storage/v1/object/public/releases/";
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_INSTALLER_BYTES: u64 = 600 * 1024 * 1024;

// 업데이트 서명 공개키 (런처 update/mod.rs의 UPDATE_PUBLIC_KEYS와 같다). 공개키는 비밀이 아니다.
const PUBLIC_KEYS: [&str; 2] = [
    "MCowBQYDK2VwAyEAGiJ7GAJ7MeilIcFckK+kBMUaq3QPmbvewWyQ3d4ncHk=",
    "MCowBQYDK2VwAyEAilNpPShbqF7WhrSN3ewWAcyi9M/8TRUkuePmOpkI7cY=",
];

/// 목록에서 고른 설치 파일 하나
#[derive(Debug, Clone)]
pub struct Entry {
    pub version: String,
    pub size: u64,
    pub sha512: String,
    pub sig: String,
    pub mirrors: Vec<String>,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("MyLauncher-Setup")
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("http client")
}

fn is_github(u: &url::Url) -> bool {
    let h = u.host_str().unwrap_or("");
    h == "github.com" || h.ends_with(".githubusercontent.com")
}

fn is_supabase_release(u: &url::Url) -> bool {
    u.host_str() == Some(SUPABASE_HOST)
        && u.query().is_none()
        && u.path()
            .strip_prefix(SUPABASE_RELEASES_PATH)
            .is_some_and(|n| !n.is_empty() && n.len() <= 100 && !n.contains("..") && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
}

/// 받아도 되는 주소: https의 GitHub 파일 서버 또는 Supabase releases 버킷
pub fn is_allowed_url(u: &url::Url) -> bool {
    u.scheme() == "https" && u.port().is_none() && u.username().is_empty() && u.password().is_none() && (is_github(u) || is_supabase_release(u))
}

/// 넘어가는 주소(redirect)도 한 번씩 검사하며 받는다
async fn get(url: &str, timeout: Duration) -> Result<reqwest::Response, String> {
    let client = client();
    let mut cur = url::Url::parse(url).map_err(|e| e.to_string())?;
    if !is_allowed_url(&cur) {
        return Err("허용되지 않은 주소라서 받지 않았어요.".into());
    }
    for _ in 0..=5 {
        let res = tokio::time::timeout(timeout, client.get(cur.clone()).send())
            .await
            .map_err(|_| "서버가 응답하지 않아요.".to_string())?
            .map_err(|_| "인터넷에 연결하지 못했어요. 연결을 확인해 주세요.".to_string())?;
        let s = res.status().as_u16();
        if (300..400).contains(&s) {
            let loc = res.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("서버가 이동할 주소를 알려 주지 않았어요.")?;
            let next = cur.join(loc).map_err(|e| e.to_string())?;
            if !is_allowed_url(&next) {
                return Err("허용되지 않은 곳으로 넘어가서 받지 않았어요.".into());
            }
            cur = next;
            continue;
        }
        if !res.status().is_success() {
            return Err(format!("서버에서 파일을 받지 못했어요. ({s})"));
        }
        return Ok(res);
    }
    Err("주소가 너무 많이 넘어가요.".into())
}

async fn get_small(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let res = get(url, Duration::from_secs(15)).await?;
    if res.content_length().is_some_and(|l| l as usize > max) {
        return Err("목록 파일이 너무 커요.".into());
    }
    let bytes = res.bytes().await.map_err(|_| "목록 파일을 받다가 끊겼어요.".to_string())?;
    if bytes.len() > max {
        return Err("목록 파일이 너무 커요.".into());
    }
    Ok(bytes.to_vec())
}

fn public_key(spki_b64: &str) -> Option<ed25519_dalek::VerifyingKey> {
    let der = base64::engine::general_purpose::STANDARD.decode(spki_b64).ok()?;
    let raw: [u8; 32] = der.get(der.len().checked_sub(32)?..)?.try_into().ok()?;
    ed25519_dalek::VerifyingKey::from_bytes(&raw).ok()
}

fn is_sig_text(t: &str) -> bool {
    t.len() == 88 && t.ends_with("==") && t[..86].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

fn verify(msg: &[u8], signature_b64: &str, keys: &[&str]) -> bool {
    let text = signature_b64.trim();
    if !is_sig_text(text) {
        return false;
    }
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(text) else { return false };
    let Ok(sig) = ed25519_dalek::Signature::from_slice(&sig) else { return false };
    keys.iter().filter_map(|k| public_key(k)).any(|k| k.verify_strict(msg, &sig).is_ok())
}

/// 목록 서명: "MyLauncher-Web manifest\n<목록의 SHA-512>"
pub fn verify_manifest(bytes: &[u8], sig: &str, keys: &[&str]) -> bool {
    verify(format!("MyLauncher-Web manifest\n{}", hex::encode(sha2::Sha512::digest(bytes))).as_bytes(), sig, keys)
}

fn is_version(v: &str) -> bool {
    let (core, pre) = v.split_once('-').map_or((v, None), |(c, p)| (c, Some(p)));
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
        && pre.is_none_or(|p| (1..=30).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))
}

/// 설치 파일 서명: "MyLauncher-Web update\n<버전>\n<설치 파일의 SHA-512>"
pub fn verify_installer(version: &str, sha512_hex: &str, sig: &str, keys: &[&str]) -> bool {
    let hex_ok = sha512_hex.len() == 128 && sha512_hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    is_version(version) && hex_ok && verify(format!("MyLauncher-Web update\n{version}\n{sha512_hex}").as_bytes(), sig, keys)
}

/// 버전 비교 (런처 core/version.rs와 같은 규칙: 같은 숫자면 정식이 시험판보다 새 버전)
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let split = |v: &str| -> (Vec<u64>, Option<Vec<String>>) {
        let t = v.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = t.split_once('-').map_or((t, None), |(c, p)| (c, Some(p)));
        (core.split('.').map(|n| n.parse().unwrap_or(0)).collect(), pre.map(|p| p.to_lowercase().split('.').map(String::from).collect()))
    };
    let (x, y) = (split(a), split(b));
    for i in 0..x.0.len().max(y.0.len()) {
        let o = x.0.get(i).unwrap_or(&0).cmp(y.0.get(i).unwrap_or(&0));
        if o != Ordering::Equal {
            return o;
        }
    }
    let (xp, yp) = match (x.1, y.1) {
        (None, None) => return Ordering::Equal,
        (None, _) => return Ordering::Greater,
        (_, None) => return Ordering::Less,
        (Some(p), Some(q)) => (p, q),
    };
    for i in 0..xp.len().max(yp.len()) {
        let (Some(p), Some(q)) = (xp.get(i), yp.get(i)) else { return if xp.get(i).is_none() { Ordering::Less } else { Ordering::Greater } };
        let o = match (p.parse::<u64>(), q.parse::<u64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => p.cmp(q),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    Ordering::Equal
}

/// 목록에서 가장 높은 정식(stable) 버전을 고른다. 모양이 어긋난 항목은 건너뛴다.
pub fn newest_stable(bytes: &[u8]) -> Result<(u64, Entry), String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "버전 목록을 읽지 못했어요.".to_string())?;
    if v["schema"] != 1 {
        return Err("버전 목록의 형식이 달라요. 새 설치 프로그램을 받아 주세요.".into());
    }
    let seq = v["seq"].as_u64().ok_or("버전 목록에 번호가 없어요.")?;
    let mut best: Option<Entry> = None;
    for i in v["versions"].as_array().into_iter().flatten().take(300) {
        let (Some(version), Some("stable"), Some(sha512), Some(sig), Some(size)) = (i["version"].as_str(), i["channel"].as_str(), i["sha512"].as_str(), i["sig"].as_str(), i["size"].as_u64()) else {
            continue;
        };
        let hex_ok = sha512.len() == 128 && sha512.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !is_version(version) || !hex_ok || !is_sig_text(sig) || size == 0 || size > MAX_INSTALLER_BYTES {
            continue;
        }
        let mirrors: Vec<String> =
            i["mirrors"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).filter(|m| url::Url::parse(m).is_ok_and(|u| is_allowed_url(&u))).take(4).map(String::from).collect();
        if mirrors.is_empty() {
            continue;
        }
        if best.as_ref().is_none_or(|b| compare_versions(version, &b.version) == Ordering::Greater) {
            best = Some(Entry { version: version.into(), size, sha512: sha512.into(), sig: sig.into(), mirrors });
        }
    }
    best.map(|e| (seq, e)).ok_or_else(|| "설치할 수 있는 버전을 찾지 못했어요.".into())
}

/// 목록을 받을 곳: GitHub 고정 릴리스, 예비로 Supabase. 서명이 맞는 것 중 번호(seq)가 가장 큰 목록을 쓴다.
pub async fn latest() -> Result<Entry, String> {
    let github = format!("https://github.com/{RELEASES_REPO}/releases/download/update-manifest");
    let supabase = format!("https://{SUPABASE_HOST}{}", SUPABASE_RELEASES_PATH.trim_end_matches('/'));
    let mut best: Option<(u64, Entry)> = None;
    let mut last_err = "버전 목록을 받지 못했어요.".to_string();
    for base in [github, supabase] {
        let one = async {
            let body = get_small(&format!("{base}/latest.json"), MAX_MANIFEST_BYTES).await?;
            let sig = String::from_utf8(get_small(&format!("{base}/latest.json.sig"), 1024).await?).map_err(|_| "버전 목록 서명을 읽지 못했어요.".to_string())?;
            if !verify_manifest(&body, &sig, &PUBLIC_KEYS) {
                return Err("버전 목록의 서명이 맞지 않아요.".to_string());
            }
            newest_stable(&body)
        };
        match one.await {
            Ok(found) => {
                if best.as_ref().is_none_or(|b| found.0 > b.0) {
                    best = Some(found);
                }
            }
            Err(e) => last_err = e,
        }
    }
    best.map(|b| b.1).ok_or(last_err)
}

pub enum Fetched {
    Done,
    Cancelled,
}

/// 설치 파일을 받아 dest에 쓴다. 크기·SHA-512·서명이 모두 맞아야 Done.
/// 받을 곳이 여러 개면 앞에서부터 시도한다. 취소하면 받던 파일을 지운다.
pub async fn download(entry: &Entry, dest: &Path, cancel: &AtomicBool, on_progress: impl Fn(u64, u64)) -> Result<Fetched, String> {
    let mut last_err = "설치 파일을 받지 못했어요.".to_string();
    for url in &entry.mirrors {
        match download_one(url, entry, dest, cancel, &on_progress).await {
            Ok(r) => return Ok(r),
            Err(e) => {
                let _ = tokio::fs::remove_file(dest).await;
                last_err = e;
            }
        }
        if cancel.load(AtomicOrdering::SeqCst) {
            return Ok(Fetched::Cancelled);
        }
    }
    Err(last_err)
}

async fn download_one(url: &str, entry: &Entry, dest: &Path, cancel: &AtomicBool, on_progress: &impl Fn(u64, u64)) -> Result<Fetched, String> {
    let res = get(url, Duration::from_secs(20)).await?;
    if res.content_length().is_some_and(|l| l != entry.size) {
        return Err("받을 파일의 크기가 목록과 달라요.".into());
    }
    let mut file = tokio::fs::File::create(dest).await.map_err(|e| format!("임시 파일을 만들지 못했어요. ({e})"))?;
    let mut hasher = sha2::Sha512::new();
    let mut received: u64 = 0;
    let mut stream = res.bytes_stream();
    on_progress(0, entry.size);
    loop {
        if cancel.load(AtomicOrdering::SeqCst) {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Ok(Fetched::Cancelled);
        }
        // 30초 동안 한 조각도 오지 않으면 끊긴 것으로 본다
        let next = tokio::time::timeout(Duration::from_secs(30), stream.next()).await.map_err(|_| "받는 중에 연결이 끊겼어요.".to_string())?;
        let Some(chunk) = next else { break };
        let chunk = chunk.map_err(|_| "받는 중에 연결이 끊겼어요.".to_string())?;
        received += chunk.len() as u64;
        if received > entry.size {
            return Err("받은 파일이 목록보다 커요.".into());
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|e| format!("파일을 쓰지 못했어요. ({e})"))?;
        on_progress(received, entry.size);
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    if received != entry.size {
        return Err("파일을 끝까지 받지 못했어요.".into());
    }
    let sha = hex::encode(hasher.finalize());
    if sha != entry.sha512 {
        return Err("받은 파일이 목록의 지문과 달라요.".into());
    }
    if !verify_installer(&entry.version, &sha, &entry.sig, &PUBLIC_KEYS) {
        return Err("설치 파일의 서명이 맞지 않아요.".into());
    }
    Ok(Fetched::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let ok = |s: &str| is_allowed_url(&url::Url::parse(s).unwrap());
        assert!(ok("https://github.com/kindeo8989/mylauncher-releases/releases/download/v2.0.0/MyLauncher-Web-Tauri-Setup.exe"));
        assert!(ok("https://release-assets.githubusercontent.com/x"));
        assert!(ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/MyLauncher-Web-Tauri-Setup.exe"));
        assert!(!ok("http://github.com/x"));
        assert!(!ok("https://evil.example/x.exe"));
        assert!(!ok("https://github.com.evil.example/x"));
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/other/x.exe"));
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/../x"));
    }

    #[test]
    fn versions() {
        assert_eq!(compare_versions("2.0.0", "2.0.0-beta.3"), Ordering::Greater);
        assert_eq!(compare_versions("2.0.0-beta.10", "2.0.0-beta.9"), Ordering::Greater);
        assert_eq!(compare_versions("2.1.0", "2.0.9"), Ordering::Greater);
        assert!(is_version("2.0.0") && is_version("2.0.0-beta.3"));
        assert!(!is_version("2.0") && !is_version("2.0.0-") && !is_version("2.0.0-a b"));
    }

    #[test]
    fn picks_newest_stable_only() {
        let sig = "A".repeat(86) + "==";
        let m = |v: &str| format!("https://github.com/{RELEASES_REPO}/releases/download/v{v}/MyLauncher-Web-Tauri-Setup.exe");
        let body = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "seq": 7,
            "versions": [
                { "version": "2.1.0-beta.1", "channel": "test", "size": 5, "sha512": "a".repeat(128), "sig": sig, "mirrors": [m("2.1.0-beta.1")] },
                { "version": "2.0.0", "channel": "stable", "size": 5, "sha512": "b".repeat(128), "sig": sig, "mirrors": [m("2.0.0")] },
                { "version": "2.0.1", "channel": "stable", "size": 5, "sha512": "c".repeat(128), "sig": sig, "mirrors": ["https://evil.example/x.exe"] },
                { "version": "1.9.0", "channel": "stable", "size": 5, "sha512": "d".repeat(128), "sig": sig, "mirrors": [m("1.9.0")] }
            ]
        }))
        .unwrap();
        let (seq, e) = newest_stable(&body).unwrap();
        assert_eq!(seq, 7);
        assert_eq!(e.version, "2.0.0"); // 시험판과 허용 안 된 주소뿐인 항목은 건너뜀
    }

    #[test]
    fn signatures_reject_junk() {
        assert!(!verify_manifest(b"x", &("A".repeat(86) + "=="), &PUBLIC_KEYS));
        assert!(!verify_installer("2.0.0", &"a".repeat(128), "짧음", &PUBLIC_KEYS));
    }

    // 실제 서버에서 목록을 받고 최신 정식 설치 파일을 받아 서명까지 확인한다 (설치는 하지 않는다).
    // cargo test live_ -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_download_latest() {
        let e = latest().await.unwrap();
        println!("최신 정식 버전 {} ({} 바이트)", e.version, e.size);
        let dir = std::env::temp_dir().join("mylauncher-setup-live-test");
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("MyLauncher-Web-Tauri-Setup.exe");
        let cancel = AtomicBool::new(false);
        let r = download(&e, &dest, &cancel, |_, _| {}).await.unwrap();
        assert!(matches!(r, Fetched::Done));
        println!("받기·지문·서명 확인 통과: {}", dest.display());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
