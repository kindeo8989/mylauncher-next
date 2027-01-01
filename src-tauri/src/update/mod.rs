// 런처 자동 업데이트와 "버전 골라 설치" (기존 update/updater.js + update-signature.js + version-install.js + startup-update.js).
// 기존 런처와 같은 서명 방식을 쓴다: 설치 파일의 SHA-512와 버전을 Ed25519로 서명한 .sig 파일을 같은 릴리스에 올리고,
// 런처는 앱 안의 공개키로 확인한 뒤에만 설치한다. 비밀키는 저장소 주인의 PC에만 있다 (이 코드는 비밀키를 다루지 않는다).
//
// Tauri판 설치 파일은 MyLauncher-Web-Tauri-Setup.exe라는 이름으로 올린다. Tauri판은 이 이름과 서명이 있는 릴리스만 설치한다.
// Electron판 사용자를 옮기려고 같은 파일을 옛 이름(MyLauncher-Web-Setup.exe)으로도 올리지만, 그건 Electron판 런처가 받는 용도다.
//
// 확인 방식: 먼저 서명된 업데이트 목록(latest.json, manifest.rs)을 받아 쓰고, 못 받으면 GitHub 릴리스 목록으로 확인한다.
pub mod config;
pub(crate) mod lock;
mod manifest;
pub mod pending;

use crate::core::{http, paths};
use crate::Flags;
use base64::Engine;
use futures_util::StreamExt;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Digest;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

pub const RELEASES_REPO: &str = "kindeo8989/mylauncher-releases";
pub const INSTALLER_NAME: &str = "MyLauncher-Web-Tauri-Setup.exe";
pub const SIGNATURE_NAME: &str = "MyLauncher-Web-Tauri-Setup.exe.sig";
const MAX_SIGNATURE_BYTES: usize = 1024;
const MAX_INSTALLER_BYTES: u64 = 600 * 1024 * 1024;

// 업데이트 서명을 확인하는 공개키 (기존 런처 update-keys.js와 같은 열쇠). 공개키는 비밀이 아니다.
const UPDATE_PUBLIC_KEYS: [&str; 2] = [
    // 2026-10-28 만든 열쇠
    "MCowBQYDK2VwAyEAGiJ7GAJ7MeilIcFckK+kBMUaq3QPmbvewWyQ3d4ncHk=",
    // 2026-10-31 만든 예비 열쇠 (평소에는 쓰지 않음)
    "MCowBQYDK2VwAyEAilNpPShbqF7WhrSN3ewWAcyi9M/8TRUkuePmOpkI7cY=",
];

fn version_re() -> &'static Regex {
    crate::re!(r"^\d{1,6}\.\d{1,6}\.\d{1,6}(-[0-9A-Za-z.]{1,30})?$")
}

// 받은 설치 파일을 두는 폴더 (임시 폴더 안). 파일 경로는 항상 "이 폴더 + 확인한 버전"으로 직접 만든다.
// 기록 파일(update-ready.json 등)에 적힌 경로는 믿지 않는다 (L-9).
const INSTALLER_DIR_NAME: &str = "mylauncher-web-installer";

pub fn installer_dir() -> PathBuf {
    std::env::temp_dir().join(INSTALLER_DIR_NAME)
}

// 버전 모양이 맞을 때만 경로를 만든다 (모양이 맞으면 글자·숫자·점·줄표뿐이라 폴더 밖으로 나갈 수 없다)
pub fn installer_path_in(dir: &Path, version: &str) -> Option<PathBuf> {
    version_re().is_match(version).then(|| dir.join(format!("MyLauncher-Web-Tauri-Setup-{version}.exe")))
}

pub fn installer_path(version: &str) -> Option<PathBuf> {
    installer_path_in(&installer_dir(), version)
}

// 이 버전의 설치 프로그램이 지금 돌고 있는가 (설치하는 도중에 런처를 다시 켰을 때 알아본다)
pub fn installer_running(version: &str) -> bool {
    installer_path(version).and_then(|p| std::fs::canonicalize(p).ok()).is_some_and(|p| lock::image_running(&p))
}

// 서명할(확인할) 글: "MyLauncher-Web update\n<버전>\n<설치 파일의 SHA-512(16진수)>"
pub fn signed_message(version: &str, sha512_hex: &str) -> Option<Vec<u8>> {
    let hex_ok = sha512_hex.len() == 128 && sha512_hex.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    (version_re().is_match(version) && hex_ok).then(|| format!("MyLauncher-Web update\n{version}\n{sha512_hex}").into_bytes())
}

pub fn sha512_file(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = sha2::Sha512::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

fn public_key(spki_b64: &str) -> Option<ed25519_dalek::VerifyingKey> {
    let der = base64::engine::general_purpose::STANDARD.decode(spki_b64).ok()?;
    // Ed25519 공개키(SPKI)는 12바이트 머리 + 32바이트 열쇠다.
    let raw: [u8; 32] = der.get(der.len().checked_sub(32)?..)?.try_into().ok()?;
    ed25519_dalek::VerifyingKey::from_bytes(&raw).ok()
}

// 서명(base64)이 공개키 중 하나와 맞으면 true.
pub fn verify_signature(version: &str, sha512_hex: &str, signature_b64: &str, keys: &[&str]) -> bool {
    let text = signature_b64.trim();
    if !crate::re!(r"^[A-Za-z0-9+/]{86}==$").is_match(text) {
        return false;
    }
    let Ok(sig) = base64::engine::general_purpose::STANDARD.decode(text) else { return false };
    let Ok(sig) = ed25519_dalek::Signature::from_slice(&sig) else { return false };
    let Some(msg) = signed_message(version, sha512_hex) else { return false };
    keys.iter().filter_map(|k| public_key(k)).any(|k| k.verify_strict(&msg, &sig).is_ok())
}

fn is_allowed_host(u: &url::Url) -> bool {
    let h = u.host_str().unwrap_or("");
    u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && (h == "github.com" || h.ends_with(".githubusercontent.com"))
}

// 예비 받을 곳: 공지에 쓰는 Supabase 프로젝트의 공개 읽기 전용 버킷 releases. 이 버킷의 파일 경로 하나만 허용한다.
// 올린 파일이 가짜여도 설치 파일은 서명(목록의 지문+서명)으로 확인하므로, 이곳을 믿을 필요는 없다.
pub(crate) const SUPABASE_HOST: &str = "pudbxkjkmltlldaiswzd.supabase.co";
pub(crate) const SUPABASE_RELEASES_PATH: &str = "/storage/v1/object/public/releases/";

fn is_supabase_release_url(u: &url::Url) -> bool {
    u.scheme() == "https"
        && u.host_str() == Some(SUPABASE_HOST)
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.path()
            .strip_prefix(SUPABASE_RELEASES_PATH)
            .is_some_and(|name| !name.is_empty() && name.len() <= 100 && !name.contains("..") && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
}

// 받아도 되는 주소: GitHub 파일 서버 또는 위 Supabase 버킷의 파일
pub(crate) fn is_allowed_url(u: &url::Url) -> bool {
    is_allowed_host(u) || is_supabase_release_url(u)
}

// 우회 경로에서만 쓰는 주소: api.github.com의 이 릴리스 저장소 파일 받기 주소 (/repos/<저장소>/releases/assets/<숫자>) 하나뿐이다.
fn is_api_asset_url(u: &url::Url) -> bool {
    let prefix = format!("/repos/{RELEASES_REPO}/releases/assets/");
    u.scheme() == "https"
        && u.host_str() == Some("api.github.com")
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.path().strip_prefix(&prefix).is_some_and(|id| !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()))
}

// 주소를 받되, 처음 주소는 GitHub 파일 주소나 위 우회 주소여야 하고, 넘어가는 주소는 한 번씩 GitHub 파일 서버인지 검사한다.
// accept는 첫 요청에만 붙인다 (우회 경로는 application/octet-stream이 있어야 파일이 온다).
async fn get_checked_with(url: &str, timeout: Duration, accept: Option<&str>) -> Result<reqwest::Response, String> {
    let client = http::client_no_redirect();
    let mut cur = url::Url::parse(url).map_err(|e| e.to_string())?;
    if !(is_allowed_url(&cur) || is_api_asset_url(&cur)) {
        return Err("허용되지 않은 주소라서 받지 않았어요.".into());
    }
    for hop in 0..=5 {
        let mut req = client.get(cur.clone());
        if let (0, Some(a)) = (hop, accept) {
            req = req.header("Accept", a);
        }
        let res = tokio::time::timeout(timeout, req.send()).await.map_err(|_| "시간 초과".to_string())?.map_err(|e| http::short_error(&e))?;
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
        return Ok(res);
    }
    Err("주소가 너무 많이 넘어가요.".into())
}

fn asset_url(version: &str, name: &str) -> Result<String, String> {
    if !version_re().is_match(version) {
        return Err("버전 모양이 올바르지 않아요.".into());
    }
    Ok(format!("https://github.com/{RELEASES_REPO}/releases/download/v{version}/{name}"))
}

fn is_transient_result(r: &Result<reqwest::Response, String>) -> bool {
    match r {
        Ok(res) => http::is_transient_status(res.status().as_u16()),
        Err(e) => http::is_transient_error_text(e),
    }
}

// GitHub 릴리스 응답 중 우리가 쓰는 항목만 (모르는 항목은 무시한다). 빠진 값은 기본값, 타입이 어긋난 릴리스는 건너뛴다.
#[derive(Deserialize, Default)]
struct GhAsset {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    id: Option<u64>,
}

#[derive(Deserialize, Default)]
struct GhRelease {
    #[serde(default)]
    tag_name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

impl GhRelease {
    fn has_asset(&self, name: &str) -> bool {
        self.assets.iter().any(|a| a.name.as_deref() == Some(name))
    }
}

// 릴리스 응답에서 파일 이름에 맞는 id를 찾는다.
fn find_asset_id(release: &GhRelease, name: &str) -> Option<u64> {
    release.assets.iter().find(|a| a.name.as_deref() == Some(name))?.id
}

// 우회 주소: 이 버전 릴리스의 파일 id를 api.github.com에서 알아내 받기 주소를 만든다.
async fn api_asset_url(version: &str, name: &str) -> Result<String, String> {
    if !version_re().is_match(version) {
        return Err("버전 모양이 올바르지 않아요.".into());
    }
    let tag_url = format!("https://api.github.com/repos/{RELEASES_REPO}/releases/tags/v{version}");
    let release = http::get_json_limited(&http::client(), &tag_url, 2 * 1024 * 1024, Duration::from_secs(15)).await.map_err(|e| e.to_string())?;
    let release = GhRelease::deserialize(&release).map_err(|_| "릴리스 정보의 모양이 올바르지 않아요.".to_string())?;
    let id = find_asset_id(&release, name).ok_or("릴리스에서 파일을 찾지 못했어요.")?;
    Ok(format!("https://api.github.com/repos/{RELEASES_REPO}/releases/assets/{id}"))
}

// 릴리스 파일을 받는다. 연결 문제나 서버의 일시 오류(5xx)면 몇 초 쉬고 다시 해 보고,
// 그래도 안 되면 api.github.com을 거쳐 한 번 더 받아 본다 (github.com 파일 주소만 고장 나는 일이 있다). 둘 다 안 되면 처음 결과를 돌려준다.
async fn get_asset(version: &str, name: &str, timeout: Duration) -> Result<reqwest::Response, String> {
    let url = asset_url(version, name)?;
    let first = http::with_retry(&[Duration::from_secs(2), Duration::from_secs(5)], || get_checked_with(&url, timeout, None), is_transient_result).await;
    if !is_transient_result(&first) {
        return first;
    }
    let fallback = async {
        let api = api_asset_url(version, name).await?;
        get_checked_with(&api, timeout, Some("application/octet-stream")).await
    }
    .await;
    match fallback {
        Ok(res) if res.status().is_success() => Ok(res),
        _ => first,
    }
}

async fn fetch_signature(version: &str) -> Result<Option<String>, String> {
    let res = get_asset(version, SIGNATURE_NAME, Duration::from_secs(15)).await?;
    if res.status().as_u16() == 404 {
        return Ok(None);
    }
    if !res.status().is_success() {
        return Err(http::status_message("서명 파일", res.status().as_u16()));
    }
    // 받으면서 크기를 센다 (다 받은 뒤에 재지 않는다)
    let text = http::read_text_limited(res, MAX_SIGNATURE_BYTES).await.map_err(|e| match e {
        http::FetchError::TooLarge => "서명 파일이 너무 커요.".to_string(),
        e => e.to_string(),
    })?;
    Ok(Some(text))
}

// 확인을 마친 설치 파일의 지문(SHA-512)과 서명. 실행 직전에 파일을 잡고 이 지문과 다시 맞춰 본다 (L-7).
#[derive(Clone, Debug)]
pub struct Proof {
    pub sha512: String,
    pub sig: String,
}

// 받은 설치 파일 검사. 문제가 없으면 그 증거(지문·서명), 있으면 이유. 공개키가 없으면 업데이트를 거부한다.
// entry가 있으면(서명된 목록으로 받은 경우) 목록의 지문과 서명으로 확인하고, 없으면 릴리스의 .sig 파일로 확인한다.
pub async fn verify_installer_proof(file: &Path, version: &str, entry: Option<&manifest::Entry>) -> Result<Proof, String> {
    let r: Result<Result<Proof, String>, String> = async {
        let sig = match entry {
            Some(e) => e.sig.clone(),
            None => {
                let Some(sig) = fetch_signature(version).await? else { return Ok(Err("업데이트 서명 파일(.sig)이 릴리스에 없어요.".into())) };
                sig
            }
        };
        let f = file.to_path_buf();
        let sha = tauri::async_runtime::spawn_blocking(move || sha512_file(&f)).await.map_err(|e| e.to_string())??;
        if entry.is_some_and(|e| e.sha512 != sha) {
            return Ok(Err("받은 설치 파일이 서명된 업데이트 목록과 달라요.".to_string()));
        }
        if !verify_signature(version, &sha, &sig, &UPDATE_PUBLIC_KEYS) {
            return Ok(Err("업데이트 파일의 서명이 맞지 않아요.".to_string()));
        }
        Ok(Ok(Proof { sha512: sha, sig }))
    }
    .await;
    r.unwrap_or_else(|e| Err(format!("업데이트 서명을 확인하지 못했어요. ({e})")))
}

// 문제가 없으면 None, 있으면 이유.
pub async fn verify_installer(file: &Path, version: &str, entry: Option<&manifest::Entry>) -> Option<String> {
    verify_installer_proof(file, version, entry).await.err()
}

// 설치 파일 응답을 연다. 목록(entry)이 있으면 목록의 받을 주소들을 차례로 시도하고, 모두 안 되면 릴리스 파일 주소(우회 포함)로 받는다.
async fn open_installer(version: &str, entry: Option<&manifest::Entry>) -> Result<reqwest::Response, String> {
    if let Some(e) = entry {
        // 1바퀴: 받을 주소마다 한 번씩만 빠르게. 2바퀴: 모두 안 되면 주소마다 쉬었다가 다시 시도.
        for retries in [&[][..], &[Duration::from_secs(2), Duration::from_secs(5)][..]] {
            for m in &e.mirrors {
                let r = http::with_retry(retries, || get_checked_with(m, Duration::from_secs(30), None), is_transient_result).await;
                if let Ok(res) = r {
                    // 크기가 목록과 다르면(예비 서버에 옛 파일이 남은 경우 등) 이 주소는 건너뛴다
                    if res.status().is_success() && res.content_length().is_none_or(|l| l == e.size) {
                        return Ok(res);
                    }
                }
            }
        }
    }
    get_asset(version, INSTALLER_NAME, Duration::from_secs(30)).await
}

// 설치 파일을 받는다. on_progress(0~100). 목록(entry)이 있으면 받은 크기가 목록과 같은지도 본다.
async fn download_installer(version: &str, file: &Path, entry: Option<&manifest::Entry>, on_progress: &(dyn Fn(u8) + Sync)) -> Result<(), String> {
    let res = open_installer(version, entry).await?;
    if res.status().as_u16() == 404 {
        return Err("이 버전의 설치 파일을 찾지 못했어요.".into());
    }
    if !res.status().is_success() {
        return Err(http::status_message("설치 파일", res.status().as_u16()));
    }
    let total = res.content_length().unwrap_or(0);
    if total > MAX_INSTALLER_BYTES {
        return Err("설치 파일이 너무 커서 받지 않았어요.".into());
    }
    if let Some(d) = file.parent() {
        tokio::fs::create_dir_all(d).await.map_err(|e| e.to_string())?;
    }
    let mut out = tokio::fs::File::create(file).await.map_err(|e| e.to_string())?;
    let mut got = 0u64;
    let mut s = res.bytes_stream();
    let fut = async {
        while let Some(chunk) = s.next().await {
            let chunk = chunk.map_err(|e| http::short_error(&e))?;
            got += chunk.len() as u64;
            if got > MAX_INSTALLER_BYTES {
                return Err("설치 파일이 너무 커서 멈췄어요.".to_string());
            }
            out.write_all(&chunk).await.map_err(|e| e.to_string())?;
            if let Some(percent) = (got * 100).checked_div(total) {
                on_progress(percent.min(100) as u8);
            }
        }
        if entry.is_some_and(|e| e.size != got) {
            return Err("받은 설치 파일의 크기가 업데이트 목록과 달라요.".to_string());
        }
        out.flush().await.map_err(|e| e.to_string())
    };
    tokio::time::timeout(Duration::from_secs(600), fut).await.map_err(|_| "시간이 너무 오래 걸려서 멈췄어요.".to_string())?
}

// 실행 직전의 마지막 확인 (L-7): 파일을 읽기 전용으로 잡고(다른 프로그램은 바꿀 수 없다), 정해 둔 폴더의 파일인지, 크기·지문이
// 확인했을 때와 같은지 손잡이로 다시 본다. 서명도 한 번 더 맞춰 본다. 맞으면 손잡이를 돌려준다 (실행하는 동안 쥐고 있을 것).
// 손잡이와 함께 "긴 이름 경로"(실행 중인 프로그램을 알아볼 때 쓴다)를 돌려준다.
fn lock_for_launch(file: &Path, version: &str, proof: &Proof) -> Result<(std::fs::File, PathBuf), String> {
    if !verify_signature(version, &proof.sha512, &proof.sig, &UPDATE_PUBLIC_KEYS) {
        return Err("업데이트 파일의 서명이 맞지 않아요.".into());
    }
    // 정해 둔 폴더·이름이어야 한다 (경로는 버전에서 다시 만든 것과 같아야 하고, 폴더가 다른 곳으로 이어진 연결이면 거절한다)
    let expected = installer_path(version).ok_or("업데이트 버전 모양이 올바르지 않아요.")?;
    if file != expected {
        return Err("받은 설치 파일의 위치가 올바르지 않아요.".into());
    }
    let long = std::fs::canonicalize(std::env::temp_dir()).map_err(|e| format!("임시 폴더를 찾지 못했어요. ({e})"))?;
    let name = expected.file_name().ok_or("설치 파일 이름이 올바르지 않아요.")?;
    let exact = long.join(INSTALLER_DIR_NAME).join(name);
    let held = lock::open_and_check(&exact, &proof.sha512, MAX_INSTALLER_BYTES)?;
    Ok((held, exact))
}

// 설치 프로그램을 띄우고 런처를 끈다. 설치가 끝나면 런처를 다시 켠다 (cmd가 설치를 기다렸다가 켠다).
// proof: 방금 확인한 파일의 지문·서명. 실행 직전에 파일을 잡고 다시 맞춰 본다.
async fn run_installer_and_quit(app: &AppHandle, file: &Path, to_version: &str, proof: &Proof) -> Result<(), String> {
    if let Some(why) = servers_block_install() {
        return Err(why.to_string()); // 받은 파일을 확인하는 사이에 서버가 켜졌을 수 있어 여기서 다시 본다
    }
    crate::game::server::shutdown::before_installer(app).await; // 열어 둔 포트·playit부터 닫는다
    let r = launch_locked(app, file, to_version, proof).await;
    if r.is_err() {
        crate::game::server::sleep::resume(app).await; // 런처가 계속 켜져 있으니 잠자는 서버를 다시 지킨다
    }
    r
}

// 설치 프로그램을 띄워 끝날 때까지 기다린 뒤 런처를 다시 켜는 cmd. 맨 바깥 따옴표는 cmd /C가 벗겨 내는 용도다.
// 경로는 줄에 직접 넣지 않고 환경 변수로 넘긴다 (직접 넣으면 따옴표 안이라도 cmd가 경로 속 %이름%을 바꿔 버린다. 변수 값 속 %는 그대로다).
// (시험이 같은 함수로 실제 흐름을 확인한다)
fn installer_command(file: &Path, args: &str, relaunch: &Path) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    // 따옴표는 Rust가 \" 로 바꾸지 못하게 raw_arg로 그대로 넘긴다 (바꾸면 start "" 의 빈 제목이 깨져 '\\'을 찾을 수 없다는 오류가 난다).
    let script = format!("/C \"start \"\" /wait \"%MLW_SETUP%\" {args} & start \"\" \"%MLW_RELAUNCH%\"\"");
    let mut cmd = std::process::Command::new(crate::core::system::system32_exe("cmd.exe"));
    cmd.raw_arg(script).env("MLW_SETUP", file).env("MLW_RELAUNCH", relaunch).creation_flags(0x0800_0000 | 0x0000_0008); // 창 없이, 런처와 떨어진 프로세스로
    cmd
}

async fn launch_locked(app: &AppHandle, file: &Path, to_version: &str, proof: &Proof) -> Result<(), String> {
    let (f, v, p) = (file.to_path_buf(), to_version.to_string(), proof.clone());
    let (held, exact) = tauri::async_runtime::spawn_blocking(move || lock_for_launch(&f, &v, &p)).await.map_err(|e| e.to_string())??;
    if let Some(why) = servers_block_install() {
        return Err(why.to_string()); // 설치 프로그램을 띄우기 직전에 한 번 더 (포트를 닫는 사이 서버가 켜졌을 수 있다)
    }
    spawn_installer_and_quit(app, file, to_version, held, exact)
}

fn spawn_installer_and_quit(app: &AppHandle, file: &Path, to_version: &str, held: std::fs::File, exact: PathBuf) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    pending::mark_installing(paths::app_version(), to_version);
    installer_command(file, "/P", &exe).spawn().map_err(|e| {
        pending::mark_healthy(); // 설치를 시작하지 못했다: 지켜볼 것이 없다
        format!("설치 프로그램을 실행하지 못했어요. ({e})")
    })?;
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        // 잡은 파일은 설치 프로그램이 뜬 것을 본 뒤에야 놓는다 (설치 프로그램은 뜨자마자 자기 파일을 스스로 쥔다). 런처가 끝나면 저절로 놓인다.
        // 못 알아봐도 5초면 예전처럼 그냥 끈다.
        let seen = tauri::async_runtime::spawn_blocking(move || lock::wait_running(&exact, Duration::from_secs(5))).await.unwrap_or(false);
        tokio::time::sleep(Duration::from_millis(if seen { 500 } else { 300 })).await;
        a.state::<Flags>().quitting.store(true, Ordering::SeqCst);
        drop(held);
        a.exit(0);
    });
    Ok(())
}

// ---- 자동 업데이트 상태 ----
// status: dev(개발 실행) / idle / checking / none(최신) / downloading / ready(받기 끝, 재시작하면 설치) / error
pub struct Updater {
    state: Mutex<Value>,
    file: Mutex<Option<PathBuf>>,
}

impl Default for Updater {
    fn default() -> Self {
        let status = if cfg!(debug_assertions) { "dev" } else { "idle" };
        Updater { state: Mutex::new(json!({ "status": status, "version": null, "percent": 0, "error": "" })), file: Mutex::new(None) }
    }
}

fn set(app: &AppHandle, changes: Value) -> Value {
    let u = app.state::<Updater>();
    let mut s = u.state.lock().unwrap();
    for (k, v) in changes.as_object().unwrap() {
        s[k] = v.clone();
    }
    let out = s.clone();
    drop(s);
    let _ = app.emit("updater:state", &out);
    out
}

fn state(app: &AppHandle) -> Value {
    app.state::<Updater>().state.lock().unwrap().clone()
}

// 켤 때 자동 설치를 멈춘 버전이면 준비됨(ready) 상태의 error 칸에 싣는 안내. 상태에 남아 있어서 화면이 늦게 떠도 보인다.
fn held_note(version: &str) -> &'static str {
    if pending::is_held(version) {
        "새 버전이 설치되지 않아서 자동 설치를 멈췄어요. [다시 시작]으로 직접 설치해 보고, 또 안 되면 백신이 막는지 확인해 주세요."
    } else {
        ""
    }
}

fn friendly(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("불안정") {
        "GitHub 서버가 일시적으로 불안정해요. 잠시 뒤에 다시 시도해 주세요.".into()
    } else if l.contains("연결") || l.contains("시간 초과") || l.contains("dns") {
        "인터넷에 연결할 수 없어요. 나중에 다시 시도해 주세요.".into()
    } else if l.contains("404") || l.contains("찾지 못") {
        "업데이트 정보를 찾지 못했어요. 아직 올라온 새 버전이 없을 수 있어요.".into()
    } else if l.contains("403") || l.contains("429") || l.contains("너무 많") {
        "요청이 너무 많아요. 잠시 뒤에 다시 시도해 주세요.".into()
    } else if l.contains("서명") {
        "업데이트 파일을 확인하지 못해서 설치하지 않았어요. 지금 버전을 그대로 써요.".into()
    } else {
        "업데이트를 확인하지 못했어요.".into()
    }
}

// 최신 정식 릴리스(Tauri판 설치 파일과 서명이 있는 것)의 버전. 없으면 None.
async fn latest_version() -> Result<Option<String>, String> {
    Ok(newest_release(&list_releases().await?))
}

// 릴리스 목록은 서명이 없어서 "시험판" 표시만 믿지 않는다: 버전 이름에 -beta가 붙은 것도 뺀다 (정식은 숫자만, scripts/release.mjs)
fn newest_release(list: &[Value]) -> Option<String> {
    list.iter().filter(|r| r["prerelease"] != true).filter_map(|r| r["version"].as_str()).find(|v| !v.contains('-')).map(String::from)
}

// 서명된 업데이트 목록에서 최신 정식 버전을 찾는다. 목록을 못 받으면 옛 방식(릴리스 목록)으로 확인한다.
// 돌려주는 값: (버전, 목록의 항목). 항목이 있으면 목록의 주소·지문·서명으로 받는다.
async fn latest_offer(app: &AppHandle) -> Result<Option<(String, Option<manifest::Entry>)>, String> {
    match manifest::load().await {
        Ok(m) => {
            if let Some(e) = manifest::newest_stable(&m) {
                return Ok(Some((e.version.clone(), Some(e.clone()))));
            }
        }
        // 목록이 아직 없거나(404) 일시 오류면 조용히 옛 방식으로 넘어간다. 서명·번호 문제는 기록에 남긴다.
        Err(e) if e.contains("서명") => crate::core::crash_log::write(app, "update-manifest", &e),
        Err(_) => {}
    }
    Ok(latest_version().await?.map(|v| (v, None)))
}

// 확인 → 새 버전이 있으면 받고 서명 확인 → ready. 이미 확인·받는 중이거나 개발 실행이면 아무것도 하지 않는다.
pub async fn check(app: &AppHandle) -> Value {
    let cur = state(app);
    if matches!(cur["status"].as_str(), Some("dev" | "checking" | "downloading" | "ready")) {
        return cur;
    }
    set(app, json!({ "status": "checking", "error": "" }));
    let latest = match latest_offer(app).await {
        Ok(v) => v,
        Err(e) => return set(app, json!({ "status": "error", "error": friendly(&e) })),
    };
    // 자동 업데이트는 정식 릴리스만 받고 낮은 버전으로 되돌리지 않는다.
    let Some((v, entry)) = latest.filter(|(v, _)| crate::core::version::compare_versions(v, paths::app_version()).is_gt() && !pending::is_blocked(v)) else {
        return set(app, json!({ "status": "none", "version": null }));
    };
    // 자동 설치를 멈춘 버전: 지난번에 받아 둔 파일이 온전하면 켤 때마다 다시 받지 않는다
    if let Some(r) = pending::peek_ready().filter(|r| r.version == v && pending::is_held(&v)) {
        let file = PathBuf::from(&r.file);
        if recheck_before_install(&file, &v).await.is_ok() {
            *app.state::<Updater>().file.lock().unwrap() = Some(file);
            return set(app, json!({ "status": "ready", "version": v, "percent": 100, "error": held_note(&v) }));
        }
    }
    set(app, json!({ "status": "downloading", "version": v, "percent": 0 }));
    let Some(file) = installer_path(&v) else { return set(app, json!({ "status": "error", "error": friendly("업데이트 버전 모양이 올바르지 않아요.") })) };
    let a = app.clone();
    let last = Mutex::new(255u8);
    let r = download_installer(&v, &file, entry.as_ref(), &|p| {
        let mut l = last.lock().unwrap();
        if *l != p {
            *l = p;
            set(&a, json!({ "status": "downloading", "percent": p }));
        }
    })
    .await;
    if let Err(e) = r {
        let _ = std::fs::remove_file(&file);
        return set(app, json!({ "status": "error", "error": friendly(&e) }));
    }
    if let Some(problem) = verify_installer(&file, &v, entry.as_ref()).await {
        crate::core::crash_log::write(app, "update-signature", &problem);
        let _ = std::fs::remove_file(&file);
        return set(app, json!({ "status": "error", "error": friendly(&problem) }));
    }
    remember_ready(&file, &v, entry.as_ref()).await;
    *app.state::<Updater>().file.lock().unwrap() = Some(file);
    set(app, json!({ "status": "ready", "version": v, "percent": 100, "error": held_note(&v) }))
}

// 받아 둔 업데이트를 기록한다 (다음에 켤 때 바로 설치). 서명을 못 구하면 기록하지 않는다 (그때는 다음에 다시 받는다).
async fn remember_ready(file: &Path, version: &str, entry: Option<&manifest::Entry>) {
    let sig = match entry {
        Some(e) => Some(e.sig.clone()),
        None => fetch_signature(version).await.ok().flatten(),
    };
    let f = file.to_path_buf();
    let sha = tauri::async_runtime::spawn_blocking(move || sha512_file(&f)).await.ok().and_then(|r| r.ok());
    if let (Some(sig), Some(sha512)) = (sig, sha) {
        pending::save_ready(&pending::Ready { version: version.into(), file: file.to_string_lossy().into(), sha512, sig: sig.trim().into() });
    }
}

// 켤 때: 지난번에 뒤에서 받아 둔 업데이트가 있으면 파일 지문과 서명을 다시 확인하고 바로 설치한다. 설치를 시작했으면 true.
pub async fn install_ready_at_startup(app: &AppHandle) -> bool {
    let Some(r) = pending::take_ready(paths::app_version()).filter(|r| !installer_running(&r.version)) else { return false };
    let f = PathBuf::from(&r.file);
    let f2 = f.clone();
    let sha = tauri::async_runtime::spawn_blocking(move || sha512_file(&f2)).await.ok().and_then(|x| x.ok());
    let ok = version_re().is_match(&r.version) && sha.as_deref() == Some(r.sha512.as_str()) && verify_signature(&r.version, &r.sha512, &r.sig, &UPDATE_PUBLIC_KEYS);
    if !ok {
        crate::core::crash_log::write(app, "update-ready", "받아 둔 업데이트 파일의 서명이 맞지 않아 지웠어요.");
        pending::clear_ready();
        return false;
    }
    let started = run_installer_and_quit(app, &f, &r.version, &Proof { sha512: r.sha512.clone(), sig: r.sig.clone() }).await.is_ok();
    if started {
        let _ = std::fs::remove_file(paths::user_data().join("update-ready.json"));
        // 설치 파일은 설치 프로그램이 쓰는 중이라 기록만 지운다
    }
    started
}

// 켤 때: 방금 설치한 새 버전이 연속으로 화면을 띄우지 못했으면 이전 버전으로 되돌릴지 묻는다. 되돌리기를 시작했으면 true.
// 실패 횟수 세기(pending::startup_check)는 main.rs가 켜자마자 먼저 한다. 그래야 그 뒤 준비 단계에서 꺼져도 실패로 센다.
pub async fn offer_rollback_at_startup(app: &AppHandle, p: pending::Pending) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(format!("새 버전({})이 정상적으로 켜지지 않았어요.\n\n이전 버전({})으로 되돌릴까요?\n'아니요'를 누르면 지금 버전으로 계속 켜요.", p.to, p.from))
        .title("MyLauncher")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::YesNo)
        .show(move |yes| {
            let _ = tx.send(yes);
        });
    if !rx.await.unwrap_or(false) {
        pending::mark_healthy(); // 다시 묻지 않는다
        return false;
    }
    if !version_re().is_match(&p.from) {
        pending::mark_healthy(); // 이상한 기록이면 묻지 않고 지운다 (파일 경로를 만들기 전에 막는다)
        crate::core::crash_log::write(app, "update-rollback", "되돌릴 버전 모양이 올바르지 않아요.");
        return false;
    }
    let Some(file) = installer_path(&p.from) else { return false }; // 위에서 모양을 확인했다
    let r: Result<(), String> = async {
        let entry = manifest::load().await.ok().and_then(|m| m.versions.into_iter().find(|e| e.version == p.from));
        download_installer(&p.from, &file, entry.as_ref(), &|_| {}).await?;
        let proof = verify_installer_proof(&file, &p.from, entry.as_ref()).await?;
        pending::block(&p.to); // 되돌린 버전은 자동 업데이트가 다시 깔지 않는다
        pending::clear_ready();
        run_installer_and_quit(app, &file, &p.from, &proof).await?;
        pending::mark_healthy(); // 되돌리기 자체는 지켜보지 않는다
        Ok(())
    }
    .await;
    match r {
        Ok(()) => true,
        Err(e) => {
            let _ = std::fs::remove_file(&file);
            pending::mark_healthy();
            crate::core::crash_log::write(app, "update-rollback", &e);
            app.dialog().message(format!("이전 버전으로 되돌리지 못했어요. 지금 버전으로 계속 켜요.\n\n({})", friendly(&e))).title("MyLauncher").kind(MessageDialogKind::Error).show(|_| {});
            false
        }
    }
}

// 서버가 켜져 있거나 켜지는 중·꺼지는 중이면 설치하지 않는다 (런처가 꺼지면 서버만 화면 없이 남는다).
// 뒤에서 하는 업데이트 확인·받기는 막지 않고, 설치 직전에만 본다.
const SERVER_RUNNING_MSG: &str = "서버가 켜져 있어요. 서버를 모두 끄면 설치할 수 있어요.";

fn servers_block_install() -> Option<&'static str> {
    (crate::game::server::run::running_count() > 0).then_some(SERVER_RUNNING_MSG)
}

const BUSY_MSG: &str = "게임이 켜져 있거나 게임 폴더를 옮기는 중, 월드를 복원하는 중에는 설치할 수 없어요.";

fn busy(app: &AppHandle) -> bool {
    let f = app.state::<Flags>();
    crate::game::is_running() || f.library_moving.load(Ordering::SeqCst) || f.restoring.load(Ordering::SeqCst)
}

// 받기가 끝난 상태에서만 설치한다. 게임 중·폴더 옮기는 중·월드 복원 중에는 받아들이지 않는다.
// 받은 뒤 파일이 바뀌었을 수 있으니, 실행하기 직전에 지문(sha512)과 서명을 다시 확인한다. 맞지 않으면 실행하지 않고 지운다.
// 설치를 시작하지 못하면 화면에 보일 이유를 돌려준다.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    if busy(app) {
        return Err(BUSY_MSG.into());
    }
    if let Some(why) = servers_block_install() {
        return Err(why.into());
    }
    let file = app.state::<Updater>().file.lock().unwrap().clone();
    let Some(file) = file.filter(|_| state(app)["status"] == "ready") else { return Err("받아 둔 새 버전이 없어요. 업데이트를 다시 확인해 주세요.".into()) };
    let version = state(app)["version"].as_str().unwrap_or("").to_string();
    let proof = match recheck_before_install(&file, &version).await {
        Ok(p) => p,
        Err(problem) => {
            crate::core::crash_log::write(app, "update-signature", &problem);
            let _ = std::fs::remove_file(&file);
            pending::clear_ready();
            *app.state::<Updater>().file.lock().unwrap() = None;
            set(app, json!({ "status": "error", "error": friendly(&problem) }));
            return Err(friendly(&problem));
        }
    };
    run_installer_and_quit(app, &file, &version, &proof).await
}

// 받아 둔 설치 파일을 다시 확인한다. 받을 때 적어 둔 지문·서명 기록이 있으면 그것으로(인터넷 없이), 없으면 서명 목록·릴리스에서 서명을 구해 확인한다.
// 맞으면 그 지문·서명, 문제가 있으면 이유.
async fn recheck_before_install(file: &Path, version: &str) -> Result<Proof, String> {
    if installer_path(version).as_deref() != Some(file) {
        return Err("업데이트 버전 모양이 올바르지 않아요.".into());
    }
    if let Some(r) = pending::peek_ready().filter(|r| r.version == version) {
        let f = file.to_path_buf();
        let sha = tauri::async_runtime::spawn_blocking(move || sha512_file(&f)).await.ok().and_then(|x| x.ok());
        let ok = sha.as_deref() == Some(r.sha512.as_str()) && verify_signature(version, &r.sha512, &r.sig, &UPDATE_PUBLIC_KEYS);
        return if ok { Ok(Proof { sha512: r.sha512, sig: r.sig }) } else { Err("받아 둔 업데이트 파일의 서명이 맞지 않아요.".to_string()) };
    }
    let entry = manifest::load().await.ok().and_then(|m| m.versions.into_iter().find(|e| e.version == version));
    verify_installer_proof(file, version, entry.as_ref()).await
}

// 런처를 켜 두는 동안 설정한 간격(기본 30분)마다 확인한다 (설정이 켜져 있고 게임 중이 아닐 때만). 켤 때 확인을 건너뛰었으면 5초 뒤에 한 번 확인한다.
pub fn start_background(app: AppHandle, checked_at_startup: bool) {
    config::start_background(); // 서명된 원격 설정(서버 주소·모드 설명)도 같이 받아 둔다
    tauri::async_runtime::spawn(async move {
        if !checked_at_startup {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if crate::game::settings::load()["autoCheckUpdate"] == true && !busy(&app) {
                check(&app).await;
            }
        }
        // 1분마다 깨어나 설정한 간격(설정 > 업데이트)이 지났는지 본다. 간격을 바꿔도 바로 따라간다.
        let mut last = std::time::Instant::now();
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let s = crate::game::settings::load();
            let minutes = s["updateCheckMinutes"].as_i64().unwrap_or(crate::game::settings::DEFAULT_UPDATE_CHECK_MINUTES).max(1) as u64;
            if last.elapsed() >= Duration::from_secs(minutes * 60) && s["autoCheckUpdate"] == true && !busy(&app) {
                last = std::time::Instant::now();
                check(&app).await;
            }
        }
    });
}

// 켤 때 업데이트: 시작 창을 보여 주며
//  1) 새 버전이 연속으로 켜지지 않았으면 되돌리기를 묻고,
//  2) 지난번에 뒤에서 받아 둔 새 버전이 있으면 바로 설치하고 다시 켠다 (받는 시간을 기다리지 않는다),
//  3) 없으면 새 버전이 있는지 확인하고(최대 6초), 있으면 시작 창에서 받아(최대 2분) 바로 설치하고 다시 켠다. 오래 걸리거나 실패하면 그냥 켠다 (받기는 뒤에서 계속되고 다음에 켤 때 설치한다).
// 설치가 두 번 실패한 버전(pending::is_held)과 지금 설치 프로그램이 돌고 있는 버전은 설치하지 않고 그냥 켠다 (받기는 뒤에서 하고, 설치는 사용자가 누른다).
// 설치를 시작했으면 true.
pub async fn run_startup_update(app: &AppHandle, splash: &tauri::WebviewWindow, rollback: Option<pending::Pending>) -> bool {
    let status = |text: String, percent: Option<u8>| {
        let _ = splash.emit_to(splash.label(), "splash:status", json!({ "text": text, "percent": percent }));
    };
    status("시작하는 중...".into(), None);
    let rolled_back = match rollback {
        Some(p) => offer_rollback_at_startup(app, p).await,
        None => false,
    };
    if rolled_back {
        status("이전 버전으로 되돌리는 중... 끝나면 자동으로 다시 켜져요.".into(), None);
        return true;
    }
    if install_ready_at_startup(app).await {
        status("받아 둔 새 버전을 설치하는 중... 끝나면 자동으로 다시 켜져요.".into(), Some(100));
        return true;
    }
    status("업데이트 확인 중...".into(), None);
    // 확인 작업은 따로 돌고, 끝나면 done을 켠다. (작업이 시작되기 전의 상태를 "확인 끝"으로 오해하지 않으려고 상태 글자가 아니라 이 신호를 본다)
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (a, d) = (app.clone(), done.clone());
    let checking = tauri::async_runtime::spawn(async move {
        check(&a).await;
        d.store(true, Ordering::SeqCst);
    });
    // 1) 확인: 최대 6초. 2) 새 버전이 있으면 받는 동안 시작 창에 진행률을 보여 주고, 다 받으면 바로 설치한다 (최대 2분).
    //    확인이 안 되거나 받기가 오래 걸리거나 실패하면 기다리지 않고 켠다 (받기는 뒤에서 계속되고 다음에 켤 때 설치한다).
    let begun = tokio::time::Instant::now();
    let mut download_since: Option<tokio::time::Instant> = None;
    let can_install = |s: &Value| s["version"].as_str().is_some_and(|v| !pending::is_held(v) && !installer_running(v));
    while !done.load(Ordering::SeqCst) {
        let s = state(app);
        let now = tokio::time::Instant::now();
        if s["status"].as_str() == Some("downloading") {
            if download_since.is_none() && !can_install(&s) {
                break; // 받아도 지금 설치하지 않을 버전이라 기다리지 않는다
            }
            let since = *download_since.get_or_insert(now);
            if now.duration_since(since) > Duration::from_secs(120) {
                break;
            }
            let percent = s["percent"].as_u64().map(|p| p.min(100) as u8);
            let text = match s["version"].as_str() {
                Some(v) if !v.is_empty() => format!("새 버전 {v} 받는 중..."),
                _ => "새 버전 받는 중...".to_string(),
            };
            status(text, percent);
        } else if download_since.is_none() && now.duration_since(begun) > Duration::from_secs(6) {
            break; // 확인이 6초 안에 안 끝났다
        }
        tokio::time::sleep(Duration::from_millis(50)).await; // 확인이 끝나면 곧바로 메인 창을 띄우려고 자주 본다 (가벼운 상태 읽기)
    }
    if done.load(Ordering::SeqCst) && state(app)["status"].as_str() == Some("ready") && can_install(&state(app)) {
        status("새 버전을 설치하는 중... 끝나면 자동으로 다시 켜져요.".into(), Some(100));
        if install(app).await.is_ok() {
            return true;
        }
    }
    drop(checking); // 못 끝낸 확인·받기는 뒤에서 계속된다
    status("시작하는 중...".into(), None);
    false
}

// ---- 버전 골라 설치 ----
pub fn parse_releases(v: &Value) -> Result<Vec<Value>, String> {
    let list = v.as_array().ok_or("릴리스 목록 모양이 올바르지 않아요.")?;
    let tag = crate::re!(r"^v(\d{1,6}\.\d{1,6}\.\d{1,6}(?:-[0-9A-Za-z.]{1,30})?)$");
    let mut found: Vec<Value> = list
        .iter()
        .filter_map(|r| GhRelease::deserialize(r).ok())
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let ver = tag.captures(r.tag_name.as_deref()?)?[1].to_string();
            if !r.has_asset(INSTALLER_NAME) || !r.has_asset(SIGNATURE_NAME) {
                return None;
            }
            let date: String = r.published_at.as_deref().or(r.created_at.as_deref()).unwrap_or("").chars().take(10).collect();
            Some(json!({ "version": ver, "date": date, "prerelease": r.prerelease || ver.contains('-') }))
        })
        .collect();
    found.sort_by(|a, b| crate::core::version::compare_versions(b["version"].as_str().unwrap_or(""), a["version"].as_str().unwrap_or("")));
    Ok(found)
}

pub async fn list_releases() -> Result<Vec<Value>, String> {
    let client = http::client();
    let list_url = format!("https://api.github.com/repos/{RELEASES_REPO}/releases?per_page=100");
    let res = http::with_retry(
        &http::RETRY_SHORT,
        || async {
            tokio::time::timeout(Duration::from_secs(15), client.get(&list_url).header("Accept", "application/vnd.github+json").send())
                .await
                .map_err(|_| "인터넷이 느려서 목록을 받지 못했어요.".to_string())?
                .map_err(|e| http::short_error(&e))
        },
        |r| match r {
            Ok(res) => http::is_transient_status(res.status().as_u16()),
            Err(e) => http::is_transient_error_text(e),
        },
    )
    .await?;
    let s = res.status().as_u16();
    if s == 403 || s == 429 {
        return Err("요청이 너무 많아요. 잠시 뒤에 다시 시도해 주세요.".into());
    }
    if !res.status().is_success() {
        return Err(http::status_message("릴리스 목록", s));
    }
    // 받으면서 크기를 센다 (릴리스 100개 목록: 8MB까지)
    parse_releases(&http::read_json_limited::<Value>(res, 8 * 1024 * 1024).await.map_err(|e| e.to_string())?)
}

static VERSION_INSTALLING: Mutex<bool> = Mutex::new(false);

#[tauri::command]
pub fn updater_get(app: AppHandle) -> Value {
    state(&app)
}

#[tauri::command]
pub async fn updater_check(app: AppHandle) -> Value {
    check(&app).await
}

#[tauri::command]
pub async fn updater_install(app: AppHandle) -> Value {
    match install(&app).await {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[tauri::command]
pub async fn updater_list_versions() -> Value {
    match merged_versions().await {
        Ok(v) => json!({ "ok": true, "versions": v }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 서명된 목록의 버전과 GitHub 릴리스 목록의 버전을 합친다 (같은 버전은 목록 것을 쓴다). 둘 중 하나만 받아져도 보여 준다.
async fn merged_versions() -> Result<Vec<Value>, String> {
    let (m, api) = (manifest::load().await, list_releases().await);
    let Ok(m) = m else { return api };
    let mut out: Vec<Value> = m.versions.iter().map(|e| json!({ "version": e.version, "date": e.date, "prerelease": e.channel == "test" })).collect();
    for v in api.unwrap_or_default() {
        if !out.iter().any(|o| o["version"] == v["version"]) {
            out.push(v);
        }
    }
    out.sort_by(|a, b| crate::core::version::compare_versions(b["version"].as_str().unwrap_or(""), a["version"].as_str().unwrap_or("")));
    Ok(out)
}

// 고른 버전을 받아서 서명을 확인한 뒤 설치한다. 낮은 버전을 고를 수 있다 (화면이 자동 업데이트를 끈다).
#[tauri::command]
pub async fn updater_install_version(app: AppHandle, version: String) -> Value {
    if cfg!(debug_assertions) {
        return json!({ "ok": false, "error": "설치된 런처에서만 쓸 수 있어요." });
    }
    if busy(&app) {
        return json!({ "ok": false, "error": BUSY_MSG });
    }
    if let Some(why) = servers_block_install() {
        return json!({ "ok": false, "error": why });
    }
    {
        let mut g = VERSION_INSTALLING.lock().unwrap();
        if *g {
            return json!({ "ok": false, "error": "이미 받는 중이에요." });
        }
        *g = true;
    }
    if !version_re().is_match(&version) {
        *VERSION_INSTALLING.lock().unwrap() = false;
        return json!({ "ok": false, "error": "버전 모양이 올바르지 않아요." }); // 파일 경로를 만들기 전에 막는다
    }
    let Some(file) = installer_path(&version) else {
        *VERSION_INSTALLING.lock().unwrap() = false;
        return json!({ "ok": false, "error": "버전 모양이 올바르지 않아요." });
    };
    let a = app.clone();
    let v = version.clone();
    let r: Result<(), String> = async {
        let _ = std::fs::remove_file(&file);
        // 서명된 목록에 있는 버전이면 목록의 주소·지문·서명으로, 없으면(옛 버전 등) 릴리스 파일로 받는다.
        let entry = manifest::load().await.ok().and_then(|m| m.versions.into_iter().find(|e| e.version == version));
        let _ = a.emit("updater:version-progress", json!({ "version": v, "phase": "download", "percent": 0 }));
        download_installer(&version, &file, entry.as_ref(), &|p| {
            let _ = a.emit("updater:version-progress", json!({ "version": v, "phase": "download", "percent": p }));
        })
        .await?;
        let _ = a.emit("updater:version-progress", json!({ "version": v, "phase": "verify", "percent": 100 }));
        let proof = verify_installer_proof(&file, &version, entry.as_ref()).await?;
        run_installer_and_quit(&app, &file, &version, &proof).await
    }
    .await;
    match r {
        Ok(()) => json!({ "ok": true }),
        Err(e) => {
            let _ = std::fs::remove_file(&file);
            *VERSION_INSTALLING.lock().unwrap() = false;
            json!({ "ok": false, "error": e })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_never_picks_test_builds() {
        let r = |v: &str, pre: bool| json!({ "version": v, "prerelease": pre });
        assert_eq!(newest_release(&[r("3.0.0-beta.1", false), r("2.9.1", true), r("2.9.0", false), r("2.8.0", false)]).as_deref(), Some("2.9.0"));
        assert_eq!(newest_release(&[r("3.0.0-beta.1", false), r("3.0.0-beta.0", true)]), None);
    }

    // 실제 흐름(설치 프로그램 대신 윈도우의 작은 프로그램을 복사해서 쓴다. 아무것도 설치하지 않는다):
    // 파일을 잡은 채 cmd의 start /wait로 띄워지고, 뜬 것이 알아봐지고, 끝난 뒤 다시 켜기(&)가 이어지고, 그동안 바꿔치기는 막힌다.
    #[test]
    fn locked_file_runs_through_the_cmd_chain_and_relaunch_follows() {
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let dir = base.join(format!("mln-chain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let setup = dir.join("MyLauncher-Web-Tauri-Setup-9.9.9.exe");
        std::fs::copy(root.join("System32").join("ping.exe"), &setup).unwrap();
        let relaunch = dir.join("relaunch.cmd");
        std::fs::write(&relaunch, "@echo off\r\necho ok> \"%~dp0relaunched.txt\"\r\n").unwrap();
        let sha = sha512_file(&setup).unwrap();
        let held = lock::open_and_check(&setup, &sha, MAX_INSTALLER_BYTES).unwrap();
        let mut cmd = installer_command(&setup, "-n 4 127.0.0.1", &relaunch).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().expect("cmd");
        assert!(lock::wait_running(&setup, Duration::from_secs(5)), "설치 프로그램이 뜬 것을 알아보지 못함");
        // 떠 있는 동안 바꿔치기·지우기는 안 된다
        assert!(std::fs::write(&setup, b"evil").is_err() && std::fs::remove_file(&setup).is_err());
        assert!(!dir.join("relaunched.txt").exists(), "설치가 끝나기 전에 다시 켜짐");
        cmd.wait().unwrap(); // 설치 프로그램이 끝나고 다시 켜기까지 이어진 뒤에 끝난다
        let mut ok = false;
        for _ in 0..40 {
            ok = dir.join("relaunched.txt").exists();
            if ok {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(ok, "설치가 끝난 뒤 다시 켜지 않음");
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 폴더 이름에 %·&·빈칸이 있어도 경로가 바뀌지 않는다. 다시 켜는 파일은 진짜처럼 .exe여야 해서 작은 것을 만들어 쓴다 (.cmd는 새 cmd가 경로를 또 해석한다).
    #[test]
    fn percent_in_folder_name_survives_the_cmd_chain() {
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let top = base.join(format!("mln-percent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        std::fs::create_dir_all(&top).unwrap();
        let src = top.join("relaunch.rs");
        std::fs::write(&src, r#"fn main() { std::fs::write(std::env::current_exe().unwrap().with_file_name("relaunched.txt"), "ok").unwrap(); }"#).unwrap();
        let built = top.join("relaunch.exe");
        assert!(std::process::Command::new("rustc").arg(&src).arg("-o").arg(&built).status().expect("rustc").success());
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        // \\?\ 가 붙은 긴 모양과 평소 모양 (실제 업데이트는 평소 모양을 쓴다)
        let plain = PathBuf::from(top.to_str().unwrap().trim_start_matches(r"\\?\"));
        for (i, parent) in [plain, top.clone()].into_iter().enumerate() {
            let dir = parent.join(format!("{i} a%TEMP%b & c"));
            std::fs::create_dir_all(&dir).unwrap();
            let setup = dir.join("MyLauncher-Web-Tauri-Setup-9.9.9.exe");
            std::fs::copy(root.join("System32").join("ping.exe"), &setup).unwrap();
            let relaunch = dir.join("MyLauncher %OS%.exe");
            std::fs::copy(&built, &relaunch).unwrap();
            let mut cmd = installer_command(&setup, "-n 3 127.0.0.1", &relaunch).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().expect("cmd");
            assert!(lock::wait_running(&setup, Duration::from_secs(5)), "설치 프로그램이 뜨지 않음: {}", dir.display());
            cmd.wait().unwrap();
            let ok = (0..50).any(|_| {
                std::thread::sleep(Duration::from_millis(100));
                dir.join("relaunched.txt").exists()
            });
            assert!(ok, "다시 켜지 않음: {}", dir.display());
        }
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&top);
    }

    // 진짜 NSIS 설치 파일(아무것도 설치하지 않는 시험용)이 파일을 잡힌 채로 cmd 흐름으로 실행되는지 본다 (NSIS는 시작할 때 자기 파일을 스스로 열어 확인한다).
    // ML_NSIS_TEST_EXE에 시험용 NSIS 파일 경로를 주고 이름을 하나만 정해서 실행: cargo test live_nsis_held_through_cmd_chain -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_nsis_held_through_cmd_chain() {
        let src = std::env::var_os("ML_NSIS_TEST_EXE").expect("ML_NSIS_TEST_EXE가 필요해요");
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let dir = base.join(format!("mln-nsis-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let setup = dir.join("MyLauncher-Web-Tauri-Setup-9.9.9.exe");
        std::fs::copy(src, &setup).unwrap();
        let relaunch = dir.join("relaunch.cmd");
        std::fs::write(&relaunch, "@echo off\r\necho ok> \"%~dp0relaunched.txt\"\r\n").unwrap();
        let sha = sha512_file(&setup).unwrap();
        let held = lock::open_and_check(&setup, &sha, MAX_INSTALLER_BYTES).unwrap();
        let t = std::time::Instant::now();
        let mut cmd = installer_command(&setup, "/S", &relaunch).spawn().expect("cmd");
        let seen = lock::wait_running(&setup, Duration::from_secs(5));
        println!("NSIS가 뜬 것을 알아봄: {seen} ({:?})", t.elapsed());
        cmd.wait().unwrap();
        let relaunched = (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            dir.join("relaunched.txt").exists()
        });
        println!("NSIS가 끝난 뒤 다시 켜기: {relaunched} ({:?})", t.elapsed());
        assert!(relaunched, "잡은 채로 NSIS가 실행되지 않았거나 다시 켜기가 이어지지 않음");
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 확인한 뒤 파일이 바뀌었으면 (잡기 전에 바꿔치기) 실행하지 않는다
    #[test]
    fn swapped_file_is_refused_before_launch() {
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let dir = base.join(format!("mln-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("setup.exe");
        std::fs::write(&f, b"verified bytes").unwrap();
        let sha = sha512_file(&f).unwrap();
        assert!(lock::open_and_check(&f, &sha, MAX_INSTALLER_BYTES).is_ok());
        std::fs::write(&f, b"swapped bytes!").unwrap();
        assert!(lock::open_and_check(&f, &sha, MAX_INSTALLER_BYTES).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 실행 직전 검사는 정해 둔 위치·버전·서명이 아니면 파일을 열기도 전에 거절한다
    #[test]
    fn launch_check_rejects_wrong_place_and_signature() {
        let proof = Proof { sha512: "0".repeat(128), sig: "AAAA".into() };
        // 서명이 맞지 않음
        assert!(lock_for_launch(&installer_path("9.9.9").unwrap(), "9.9.9", &proof).is_err());
        // 버전 모양이 이상함
        assert!(lock_for_launch(Path::new("C:\\x\\a.exe"), "../x", &proof).is_err());
        // installer_path가 만드는 이름은 폴더 밖으로 못 나간다
        assert!(installer_path("1.0.0/../../x").is_none() && installer_path("..").is_none() && installer_path("").is_none());
        assert_eq!(installer_path("1.2.3-beta.4").unwrap().file_name().unwrap(), "MyLauncher-Web-Tauri-Setup-1.2.3-beta.4.exe");
    }

    #[test]
    fn api_fallback_url_rules() {
        let ok = |s: &str| is_api_asset_url(&url::Url::parse(s).unwrap());
        assert!(ok("https://api.github.com/repos/kindeo8989/mylauncher-releases/releases/assets/722885388"));
        assert!(!ok("https://api.github.com/repos/other/repo/releases/assets/1"));
        assert!(!ok("https://api.github.com/repos/kindeo8989/mylauncher-releases/releases/assets/12x"));
        assert!(!ok("https://api.github.com/repos/kindeo8989/mylauncher-releases/releases/assets/"));
        assert!(!ok("https://api.github.com/repos/kindeo8989/mylauncher-releases/releases/assets/1?x=1"));
        assert!(!ok("http://api.github.com/repos/kindeo8989/mylauncher-releases/releases/assets/1"));
        assert!(!ok("https://evil.example/repos/kindeo8989/mylauncher-releases/releases/assets/1"));
        assert!(!ok("https://api.github.com:444/repos/kindeo8989/mylauncher-releases/releases/assets/1"));
        // 우회 주소는 리디렉션으로 넘어가는 곳으로는 허용하지 않는다 (is_allowed_host는 그대로)
        assert!(!is_allowed_host(&url::Url::parse("https://api.github.com/repos/kindeo8989/mylauncher-releases/releases/assets/1").unwrap()));
    }

    // 실제 GitHub로 우회 경로를 시험한다 (인터넷이 필요해서 평소엔 건너뜀): cargo test fallback_downloads_real_signature -- --ignored
    #[tokio::test]
    #[ignore]
    async fn fallback_downloads_real_signature() {
        let api = api_asset_url("1.0.5", SIGNATURE_NAME).await.unwrap();
        let res = get_checked_with(&api, Duration::from_secs(30), Some("application/octet-stream")).await.unwrap();
        assert!(res.status().is_success());
        let text = res.text().await.unwrap();
        assert!(crate::re!(r"^[A-Za-z0-9+/]{86}==\s*$").is_match(&text), "서명 모양이 아님: {text:?}");
    }

    #[test]
    fn supabase_url_rules() {
        let ok = |s: &str| is_supabase_release_url(&url::Url::parse(s).unwrap());
        assert!(ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/latest.json"));
        assert!(ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/MyLauncher-Web-Tauri-Setup.exe"));
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/notices/a.png")); // 다른 버킷
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/a/b")); // 하위 폴더
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/")); // 파일 이름 없음
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/x?token=1"));
        assert!(!ok("https://other.supabase.co/storage/v1/object/public/releases/latest.json")); // 다른 프로젝트
        assert!(!ok("http://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/latest.json"));
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/..%2Fx"));
        assert!(!ok("https://pudbxkjkmltlldaiswzd.supabase.co/rest/v1/notices"));
        assert!(!is_allowed_host(&url::Url::parse("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/latest.json").unwrap()));
        assert!(is_allowed_url(&url::Url::parse("https://pudbxkjkmltlldaiswzd.supabase.co/storage/v1/object/public/releases/latest.json").unwrap()));
    }

    #[test]
    fn finds_asset_id_by_name() {
        let r = GhRelease::deserialize(&json!({ "assets": [{ "id": 5, "name": "a.exe" }, { "id": 7, "name": INSTALLER_NAME }, { "name": "no-id.exe" }, {}] })).unwrap();
        assert_eq!(find_asset_id(&r, INSTALLER_NAME), Some(7));
        assert_eq!(find_asset_id(&r, "none"), None);
        assert_eq!(find_asset_id(&r, "no-id.exe"), None); // id가 없는 파일은 우회 받기를 못 한다
        assert_eq!(find_asset_id(&GhRelease::deserialize(&json!({})).unwrap(), "a"), None);
    }

    #[test]
    fn server_trouble_message() {
        let e = http::status_message("설치 파일", 504);
        assert!(friendly(&e).contains("일시적으로 불안정"));
        assert!(!friendly(&http::status_message("설치 파일", 404)).contains("불안정"));
    }
    use ed25519_dalek::Signer;

    #[test]
    fn verifies_signatures_like_the_old_launcher() {
        let key = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
        let mut spki = hex::decode("302a300506032b6570032100").unwrap();
        spki.extend(key.verifying_key().as_bytes());
        let pub_b64 = base64::engine::general_purpose::STANDARD.encode(&spki);
        let sha = "a".repeat(128);
        let sig = key.sign(&signed_message("1.2.3", &sha).unwrap());
        let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());
        assert!(verify_signature("1.2.3", &sha, &sig_b64, &[&pub_b64]));
        assert!(!verify_signature("1.2.4", &sha, &sig_b64, &[&pub_b64])); // 버전이 다르면 실패
        assert!(!verify_signature("1.2.3", &"b".repeat(128), &sig_b64, &[&pub_b64])); // 파일이 다르면 실패
        assert!(!verify_signature("1.2.3", &sha, &sig_b64, &UPDATE_PUBLIC_KEYS)); // 다른 열쇠면 실패
        assert!(public_key(UPDATE_PUBLIC_KEYS[0]).is_some());
        assert!(signed_message("1.2", &sha).is_none());
    }

    #[test]
    fn release_list_skips_malformed_entries() {
        let good = json!({ "tag_name": "v1.2.3", "published_at": "2026-11-05T00:00:00Z", "assets": [{ "name": INSTALLER_NAME }, { "name": SIGNATURE_NAME }] });
        let v = json!([
            good,
            "문자열",
            null,
            42,
            { "tag_name": 7, "assets": [] },                       // 타입이 어긋난 항목은 건너뛴다
            { "tag_name": "v9.9.9", "draft": "yes", "assets": [] }, // draft 타입 어긋남
            { "tag_name": "v1.2.4", "assets": "none" },            // assets가 목록이 아님
            { "tag_name": "v1.2.5", "assets": [null, { "name": null }, { "name": INSTALLER_NAME }] }, // 서명 파일 없음
            { "assets": [{ "name": INSTALLER_NAME }, { "name": SIGNATURE_NAME }] }, // 태그 없음
            { "tag_name": "release-3", "assets": [{ "name": INSTALLER_NAME }, { "name": SIGNATURE_NAME }] } // 태그 모양이 다름
        ]);
        let r = parse_releases(&v).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["version"], "1.2.3");
        assert!(parse_releases(&json!({ "message": "rate limited" })).is_err());
    }

    #[test]
    fn release_list_needs_tauri_installer_and_signature() {
        let v = json!([
            { "tag_name": "v1.0.1", "assets": [{ "name": "MyLauncher-Web-Setup.exe" }, { "name": "MyLauncher-Web-Setup.exe.sig" }] },
            { "tag_name": "v2.0.0", "published_at": "2026-11-05T00:00:00Z", "assets": [{ "name": INSTALLER_NAME }, { "name": SIGNATURE_NAME }] },
            { "tag_name": "v2.1.0-beta.1", "prerelease": true, "assets": [{ "name": INSTALLER_NAME }, { "name": SIGNATURE_NAME }] },
            { "tag_name": "v3.0.0", "draft": true, "assets": [{ "name": INSTALLER_NAME }, { "name": SIGNATURE_NAME }] },
        ]);
        let r = parse_releases(&v).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0]["version"], "2.1.0-beta.1");
        assert_eq!(r[1]["date"], "2026-11-05");
    }
}
