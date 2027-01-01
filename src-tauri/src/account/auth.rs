// 마이크로소프트(정품) 로그인 (기존 account/auth.js를 옮김).
// 흐름: 공식 로그인 창 → 임시 코드 → 마이크로소프트 토큰 → Xbox 토큰 → 마인크래프트 토큰 → 이름·UUID.
// 비밀번호는 공식 로그인 창에만 입력되고 이 코드는 보지 못한다. 토큰은 로그에 절대 찍지 않는다.
//
// 로그인 방식(provider):
//  - official: 공식 마인크래프트 런처의 앱 ID를 빌려 쓴다 (기존 런처와 같은 방식).
//  - own: 내가 Azure에 등록한 앱 ID. 개발 중에 src-tauri/auth-config.json에 clientId를 넣으면 쓰인다 (기존 런처도 배포판에는 넣지 않았다).
use crate::core::{dpapi, jsonfile, paths};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest;
use std::time::Duration;

pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(20);
pub const APP_BLOCKED_MESSAGE: &str = "로그인 방식이 막혔어요. 런처 업데이트를 기다려 주세요.";

#[derive(Clone, Debug)]
pub struct Provider {
    pub id: &'static str,
    pub client_id: String,
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    pub redirect_uri: &'static str,
    pub scope: &'static str,
    pub pkce: bool,
    pub rps_prefix: &'static str,
}

pub fn official() -> Provider {
    Provider {
        id: "official",
        client_id: "00000000402b5328".into(),
        authorize_url: "https://login.live.com/oauth20_authorize.srf",
        token_url: "https://login.live.com/oauth20_token.srf",
        redirect_uri: "https://login.live.com/oauth20_desktop.srf", // 로그인 창이 가로채는 주소
        scope: "service::user.auth.xboxlive.com::MBI_SSL",
        pkce: false,
        rps_prefix: "t=", // 옛 방식 토큰은 Xbox에 낼 때 앞에 t=를 붙인다
    }
}

pub fn own_provider(client_id: String) -> Provider {
    Provider {
        id: "own",
        client_id,
        authorize_url: "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize",
        token_url: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
        redirect_uri: "https://login.microsoftonline.com/common/oauth2/nativeclient",
        scope: "XboxLive.signin offline_access",
        pkce: true,
        rps_prefix: "d=",
    }
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    let lens = [8, 4, 4, 4, 12];
    parts.len() == 5 && parts.iter().zip(lens).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

// auth-config.json의 clientId(UUID 모양만 인정). 파일이 없으면 None, 모양이 틀리면 오류.
pub fn read_client_id(path: &std::path::Path) -> Result<Option<String>, String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(None) };
    let v: Value = serde_json::from_str(jsonfile::strip_bom(&text)).map_err(|e| e.to_string())?;
    let id = v["clientId"].as_str().unwrap_or("").trim().to_string();
    if !is_uuid(&id) {
        return Err("auth-config.json의 clientId가 올바른 앱 ID(UUID) 모양이 아니에요.".into());
    }
    Ok(Some(id))
}

pub fn get_provider() -> Provider {
    if cfg!(debug_assertions) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("auth-config.json");
        if let Ok(Some(id)) = read_client_id(&path) {
            return own_provider(id);
        }
    }
    official()
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

// PKCE: 로그인 코드를 중간에 가로채도 쓸 수 없게 하는 일회용 짝과 state.
pub fn create_pkce() -> Pkce {
    use rand::RngCore;
    let mut v = [0u8; 32];
    let mut s = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut v);
    rand::thread_rng().fill_bytes(&mut s);
    let verifier = b64url(&v);
    let challenge = b64url(&sha2::Sha256::digest(verifier.as_bytes()));
    Pkce { verifier, challenge, state: b64url(&s) }
}

pub fn build_auth_url(p: &Provider, pkce: &Pkce) -> String {
    let mut url = url::Url::parse(p.authorize_url).unwrap();
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("client_id", &p.client_id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", p.redirect_uri)
            .append_pair("scope", p.scope)
            .append_pair("state", &pkce.state)
            .append_pair("prompt", "select_account");
        if p.pkce {
            q.append_pair("code_challenge", &pkce.challenge).append_pair("code_challenge_method", "S256");
        }
    }
    url.to_string()
}

// 로그인 창이 이동하려는 주소가 우리 redirect 주소인지 보고, 맞으면 코드(또는 오류)를 꺼낸다. 다른 주소면 Ok(None).
pub fn parse_redirect(url_text: &str, expected_state: &str, redirect_uri: &str) -> Result<Option<String>, String> {
    let Ok(url) = url::Url::parse(url_text) else { return Ok(None) };
    let base = format!("{}{}", url.origin().ascii_serialization(), url.path());
    if base != redirect_uri {
        return Ok(None);
    }
    let get = |k: &str| url.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string());
    if get("state").as_deref() != Some(expected_state) {
        return Err("로그인 응답이 올바르지 않아요. (state 불일치)".into());
    }
    if let Some(err) = get("error") {
        return Err(format!("로그인이 취소됐거나 거부됐어요. ({err})"));
    }
    match get("code") {
        Some(c) if !c.is_empty() => Ok(Some(c)),
        _ => Err("로그인 응답에 코드가 없어요.".into()),
    }
}

// 로그인 창이 갈 수 있는 곳: 마이크로소프트 로그인·계정 사이트만 (https).
const LOGIN_DOMAINS: [&str; 7] = ["live.com", "microsoft.com", "microsoftonline.com", "msauth.net", "msftauth.net", "xbox.com", "xboxlive.com"];

pub fn is_allowed_login_url(url_text: &str) -> bool {
    let Ok(url) = url::Url::parse(url_text) else { return false };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return false;
    }
    let host = url.host_str().unwrap_or("");
    LOGIN_DOMAINS.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

// 토큰처럼 긴 글자(40자 이상의 영문·숫자 덩어리)를 *** 로 가린다. (구현은 crash_log와 같이 쓴다)
pub fn mask_secrets(text: &str) -> String {
    crate::core::crash_log::mask_with(text, "***")
}

#[derive(Debug, Clone)]
pub struct AuthError {
    pub message: String,
    pub status: Option<u16>,
    pub code: Option<String>, // 마이크로소프트 오류 이름 (invalid_client 등) 또는 XErr
}

impl AuthError {
    fn new(message: impl Into<String>) -> Self {
        AuthError { message: message.into(), status: None, code: None }
    }
    pub fn describe(&self) -> String {
        let mut parts = vec![];
        if let Some(s) = self.status {
            parts.push(format!("status={s}"));
        }
        if let Some(c) = &self.code {
            parts.push(format!("error={c}"));
        }
        let m: String = mask_secrets(&self.message).chars().take(120).collect();
        if !m.is_empty() {
            parts.push(format!("message={m}"));
        }
        if parts.is_empty() {
            "알 수 없는 오류".into()
        } else {
            parts.join(", ")
        }
    }
    // 공식 런처 앱 ID를 Microsoft나 Mojang이 막았을 때 나오는 오류인지 (상태 번호만으로는 판단하지 않는다)
    pub fn is_app_blocked(&self) -> bool {
        let code = self.code.as_deref().unwrap_or("").to_lowercase();
        code == "invalid_client" || code == "unauthorized_client" || self.message.to_lowercase().contains("invalid app registration")
    }
    // 로그인이 만료된 게 아니라 서버 고장·연결 문제일 때의 안내 (다시 로그인해도 소용없으니 기다리라고 알린다). 아니면 None
    fn outage_text(&self) -> Option<String> {
        if self.code.as_deref() == Some(CODE_NETWORK) {
            return Some("로그인 서버에 연결하지 못했어요. 인터넷을 확인하고 잠시 뒤에 다시 시도해 주세요.".into());
        }
        let server = if self.message.starts_with("Xbox") { "Xbox" } else { "로그인" };
        match self.status {
            Some(s) if s >= 500 || s == 429 => Some(format!("{server} 서버가 불안정해요. 잠시 뒤에 다시 시도해 주세요.")),
            _ => None,
        }
    }
}

// 서버의 답을 받지 못한 오류에 붙이는 이름 (AuthError.code)
const CODE_NETWORK: &str = "network";

fn network_error(message: impl Into<String>) -> AuthError {
    AuthError { message: message.into(), status: None, code: Some(CODE_NETWORK.into()) }
}

// 게임을 켤 때 조용한 재로그인이 실패하면 보여 줄 글자
fn session_error_text(e: &AuthError) -> String {
    if e.is_app_blocked() {
        return APP_BLOCKED_MESSAGE.into();
    }
    let detail: String = mask_secrets(&e.message).chars().take(200).collect();
    let notice = e.outage_text().unwrap_or_else(|| "로그인이 만료됐거나 확인하지 못했어요. 다시 로그인해 주세요.".into());
    format!("{notice} ({detail})")
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

// 화면 로그에 보여 줄 로그인 오류 글자.
pub fn login_error_text(e: &AuthError) -> String {
    if e.is_app_blocked() {
        return APP_BLOCKED_MESSAGE.into();
    }
    let m: String = mask_secrets(&e.message).chars().take(200).collect();
    if let Some(notice) = e.outage_text() {
        return format!("로그인 오류: {notice} ({m})");
    }
    format!("로그인 오류: {}", if m.is_empty() { "알 수 없는 오류".into() } else { m })
}

async fn send_json(req: reqwest::RequestBuilder) -> Result<(u16, Value, String), AuthError> {
    let res = tokio::time::timeout(LOGIN_TIMEOUT, req.send()).await.map_err(|_| network_error("시간 초과"))?.map_err(|e| network_error(crate::core::http::short_error(&e)))?;
    let status = res.status().as_u16();
    let text = match tokio::time::timeout(LOGIN_TIMEOUT, res.text()).await.map_err(|_| network_error("시간 초과"))? {
        Ok(t) => t,
        // 성공 답이 도중에 끊기면 빈 토큰으로 이어 가지 않고 연결 문제로 알린다
        Err(e) if (200..300).contains(&status) => return Err(network_error(crate::core::http::short_error(&e))),
        Err(_) => String::new(),
    };
    let body = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok((status, body, text))
}

// 마이크로소프트 토큰 서버에 요청한다. 오류 때는 토큰이 섞일 수 있는 본문 대신 오류 이름만 알린다.
pub async fn token_request(client: &reqwest::Client, p: &Provider, params: &[(&str, &str)]) -> Result<Value, AuthError> {
    let mut form: Vec<(&str, &str)> = vec![("client_id", &p.client_id), ("scope", p.scope)];
    form.extend_from_slice(params);
    let (status, body, _) = send_json(client.post(p.token_url).form(&form)).await?;
    if !(200..300).contains(&status) || body["access_token"].as_str().is_none() {
        let code = body["error"].as_str().unwrap_or("").to_string();
        return Err(AuthError {
            message: format!("마이크로소프트 토큰 요청 실패 ({status} {code})").trim().replace(" )", ")"),
            status: Some(status),
            code: if code.is_empty() { None } else { Some(code) },
        });
    }
    Ok(body)
}

#[derive(Clone)]
pub struct McSession {
    pub name: String,
    pub id: String,
    pub access_token: String,
    pub xuid: String,
}

fn xerr(body: &Value) -> Option<String> {
    body["XErr"].as_u64().map(|n| n.to_string())
}

// 마이크로소프트 토큰 → Xbox → 마인크래프트 토큰 → 프로필(이름, UUID). 정품이 없으면 오류.
// 단계마다 결과를 log로 남긴다. 토큰과 계정 이메일은 남기지 않는다.
// diagnose가 true일 때만 진단용 요청(게임 구매 목록 확인)을 보낸다. 게임 시작 때의 조용한 재로그인(refresh_session)은 결과를 버리므로 false로 보내 요청 하나를 줄인다.
pub async fn login_minecraft(client: &reqwest::Client, p: &Provider, ms_access: &str, log: &(dyn Fn(&str) + Sync), diagnose: bool) -> Result<McSession, AuthError> {
    // 1. Xbox Live
    let (status, xbl, _) = send_json(client.post("https://user.auth.xboxlive.com/user/authenticate").header("Accept", "application/json").json(&json!({
        "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("{}{}", p.rps_prefix, ms_access) },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    })))
    .await
    .inspect_err(|e| log(&format!("  [진단] 1~2/4 Xbox 단계 실패: {}", e.describe())))?;
    if !(200..300).contains(&status) {
        let e = AuthError { message: format!("Xbox 로그인 실패 ({status})"), status: Some(status), code: xerr(&xbl) };
        log(&format!("  [진단] 1~2/4 Xbox 단계 실패: {}", e.describe()));
        return Err(e);
    }
    log("  [진단] 1/4 Xbox 로그인: 성공");
    let xbl_token = xbl["Token"].as_str().unwrap_or("").to_string();

    // 2. XSTS (마인크래프트용 보안 토큰)
    let (status, xsts, _) = send_json(client.post("https://xsts.auth.xboxlive.com/xsts/authorize").header("Accept", "application/json").json(&json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    })))
    .await?;
    if !(200..300).contains(&status) {
        let code = xerr(&xsts);
        let msg = match code.as_deref() {
            Some("2148916233") => "이 마이크로소프트 계정에는 Xbox 프로필이 없어요. minecraft.net에서 한 번 로그인해 프로필을 만들어 주세요.".to_string(),
            Some("2148916238") => "미성년자 계정은 가족 그룹에 추가되어 있어야 해요.".to_string(),
            _ => format!("Xbox 보안 토큰 실패 ({status})"),
        };
        let e = AuthError { message: msg, status: Some(status), code };
        log(&format!("  [진단] 1~2/4 Xbox 단계 실패: {}", e.describe()));
        return Err(e);
    }
    log("  [진단] 2/4 Xbox 보안 토큰(XSTS): 성공");
    let uhs = xsts["DisplayClaims"]["xui"][0]["uhs"].as_str().unwrap_or("").to_string();
    let xsts_token = xsts["Token"].as_str().unwrap_or("").to_string();

    // 3. 마인크래프트 토큰
    let (status, mc, text) = send_json(client.post("https://api.minecraftservices.com/authentication/login_with_xbox").json(&json!({
        "identityToken": format!("XBL3.0 x={uhs};{xsts_token}")
    })))
    .await?;
    let mc_token = mc["access_token"].as_str().unwrap_or("").to_string();
    if !(200..300).contains(&status) || mc_token.is_empty() {
        let mut e = AuthError { message: format!("마인크래프트 로그인 실패 ({status})"), status: Some(status), code: None };
        if text.to_lowercase().contains("invalid app registration") {
            e.message.push_str(" Invalid app registration");
        }
        log(&format!("  [진단] 3/4 마인크래프트 토큰 실패: {}", e.describe()));
        return Err(e);
    }
    log("  [진단] 3/4 마인크래프트 토큰: 성공");

    // 진단: 이 계정이 마인크래프트를 샀는지. 실패해도 흐름에는 영향이 없다. (직접 로그인할 때만 확인한다)
    if diagnose {
        match send_json(client.get("https://api.minecraftservices.com/entitlements/mcstore").bearer_auth(&mc_token)).await {
            Ok((s, body, _)) => {
                let names: Vec<String> = body["items"].as_array().map(|a| a.iter().filter_map(|i| i["name"].as_str().map(String::from)).collect()).unwrap_or_default();
                let tail = if names.is_empty() { String::new() } else { format!(" ({})", names.join(", ")) };
                log(&format!("  [진단] 게임 구매 목록 확인: HTTP {s}, 항목 {}개{tail}", names.len()));
            }
            Err(e) => log(&format!("  [진단] 게임 구매 목록 확인 실패: {}", e.describe())),
        }
    }

    // 4. 프로필
    let (status, profile, _) = send_json(client.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(&mc_token)).await?;
    if status == 404 {
        log("  [진단] 4/4 프로필 조회 실패: status=404, error=ProfileNotFound");
        return Err(AuthError::new("이 계정에는 마인크래프트 자바 에디션이 없어요."));
    }
    let (Some(name), Some(id)) = (profile["name"].as_str(), profile["id"].as_str()) else {
        let e = AuthError { message: format!("프로필 조회 실패 ({status})"), status: Some(status), code: None };
        log(&format!("  [진단] 4/4 프로필 조회 실패: {}", e.describe()));
        return Err(e);
    };
    log("  [진단] 4/4 프로필 조회: 성공");
    Ok(McSession { name: name.into(), id: id.into(), access_token: mc_token, xuid: uhs })
}

// ---- 저장 (재로그인용 열쇠를 윈도우 암호화로 잠가 파일 하나에) ----
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub provider: String,
    pub refresh_token: String,
    pub name: Option<String>,
    pub id: Option<String>,
}

// 예전 저장 파일: account-tauri.bin(이 런처 2.3 이하, 한 계정), account.bin(옛 Electron 런처 전용 형식, 처음 한 번 읽어 옮기고 로그아웃할 때만 지운다).
// account-import-off: 로그아웃한 뒤에는 옛 런처의 로그인을 다시 가져오지 않게 하는 표시 파일
// (이 표시가 없으면, 저장 파일을 지우자마자 옛 로그인을 또 가져와서 로그아웃이 안 먹는 것처럼 보인다).

// 계정 여러 개 (J): accounts-tauri.bin (DPAPI 암호화) { active: 고른 계정 UUID, list: [Saved] }, 최대 5개.
// 처음 켤 때 예전 파일(account-tauri.bin, 없으면 옛 Electron 런처의 것)이 있으면 그 하나를 목록에 넣는다.
// 예전 파일은 다음 버전까지 지우지 않는다 (되돌리기 대비). 그 계정을 로그아웃하면 그때 지운다.
pub const MAX_ACCOUNTS: usize = 5;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Store {
    pub active: Option<String>,
    pub list: Vec<Saved>,
}

fn accounts_path() -> std::path::PathBuf {
    paths::user_data().join("accounts-tauri.bin")
}
const LEGACY_FILE: &str = "account-tauri.bin";

fn write_encrypted(path: &std::path::Path, value: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let enc = dpapi::protect(&text).map_err(|_| "이 PC에서는 암호화 저장을 쓸 수 없어 로그인 정보를 저장하지 않아요.".to_string())?;
    jsonfile::write_atomic(path, &enc)
}

// 예전 한 계정 파일 (옮기기 전)
fn load_legacy(dir: &std::path::Path) -> Option<Saved> {
    if let Ok(bytes) = std::fs::read(dir.join(LEGACY_FILE)) {
        // 깨졌거나 다른 PC의 파일이면 없는 것으로 보고 다시 로그인하게 한다.
        return dpapi::unprotect(&bytes).ok().and_then(|b| serde_json::from_slice(&b).ok());
    }
    // 기존 Electron 런처에서 로그인해 둔 것이 있으면 한 번 옮겨 온다 (원본은 그대로 둔다). 로그아웃한 적이 있으면 옮겨 오지 않는다.
    if dir.join("account-import-off").exists() {
        return None;
    }
    let bytes = std::fs::read(dir.join("account.bin")).ok()?;
    let text = dpapi::decrypt_electron_safe_storage(dir, &bytes)?;
    serde_json::from_str(&text).ok()
}

static STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn load_store() -> Store {
    load_store_in(&paths::user_data())
}

// 읽기만 하는 곳용: 못 읽으면 비어 있는 것으로 본다 (저장하지 않으니 파일은 그대로)
fn load_store_in(dir: &std::path::Path) -> Store {
    load_store_with(dir, false).unwrap_or_default()
}

fn try_load_store_in(dir: &std::path::Path) -> Result<Store, String> {
    load_store_with(dir, true)
}

const READ_TRIES: u32 = 4;
const READ_WAIT_MS: u64 = 80;
const UNREADABLE: &str = "로그인 정보 파일을 읽지 못해서 저장하지 않았어요. 다른 프로그램이 쓰고 있는지 보고 잠시 뒤에 다시 해 주세요. (저장된 계정은 그대로예요)";

// 고쳐서 다시 쓸 곳용: "없음"과 "못 읽음"을 나눈다.
//  - 파일이 없으면 Ok(비어 있는 목록) (옛 파일이 있으면 거기서 옮겨 온다).
//  - 잠깐 잠긴 것(백신·OneDrive 등)은 몇 번 다시 읽어 보고, 그래도 못 읽으면 Err: 부르는 쪽은 저장하지 않는다 (빈 목록으로 덮어 계정을 잃지 않게).
//  - 읽었는데 풀 수 없거나 깨졌으면 "accounts-tauri.bin.broken"으로 옮겨 보관하고 Ok(비어 있는 목록): 다시 로그인하면 새로 만든다.
//    set_aside가 false면(읽기만 하는 곳) 옮기지 않는다: 잠깐 못 푼 것이거나 그 사이 새로 쓴 멀쩡한 파일을 치울 수 있다 (옮기기는 STORE_LOCK을 쥔 곳만).
//  사본(.bak)은 만들지 않는다: 로그아웃한 계정의 열쇠가 남지 않게.
fn load_store_with(dir: &std::path::Path, set_aside: bool) -> Result<Store, String> {
    let path = dir.join("accounts-tauri.bin");
    let mut read = None;
    for attempt in 0..READ_TRIES {
        match std::fs::read(&path) {
            Ok(b) => {
                read = Some(Some(b));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                read = Some(None);
                break;
            }
            Err(e) => {
                if attempt + 1 == READ_TRIES {
                    crate::core::crash_log::write_plain("account-read", &format!("accounts-tauri.bin을 읽지 못했어요({e}). 파일은 그대로 뒀어요."));
                } else {
                    std::thread::sleep(Duration::from_millis(READ_WAIT_MS));
                }
            }
        }
    }
    match read {
        None => Err(UNREADABLE.into()),
        Some(Some(bytes)) => match dpapi::unprotect(&bytes).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            Some(store) => Ok(store),
            None if !set_aside => Err(UNREADABLE.into()),
            None => {
                let broken = dir.join("accounts-tauri.bin.broken");
                let _ = std::fs::remove_file(&broken);
                match std::fs::rename(&path, &broken) {
                    Ok(()) => {
                        crate::core::crash_log::write_plain("account-broken", "accounts-tauri.bin이 깨졌거나 이 PC에서 풀 수 없어서 .broken으로 옮겨 뒀어요. 다시 로그인해 주세요.");
                        Ok(Store::default())
                    }
                    Err(_) => Err(UNREADABLE.into()),
                }
            }
        },
        Some(None) => {
            let Some(old) = load_legacy(dir) else { return Ok(Store::default()) };
            let store = Store { active: old.id.clone(), list: vec![old] };
            let _ = write_encrypted(&path, &store);
            Ok(store)
        }
    }
}

fn same(a: &Saved, b: &Saved) -> bool {
    a.provider == b.provider && a.id.is_some() && a.id == b.id
}

// 목록에 넣거나 같은 계정을 덮어쓴다. 새 계정인데 이미 5개면 오류. make_active면 고른 계정으로.
pub fn upsert(store: &mut Store, data: &Saved, make_active: bool) -> Result<(), String> {
    match store.list.iter().position(|s| same(s, data)) {
        Some(i) => store.list[i] = data.clone(),
        None if store.list.len() >= MAX_ACCOUNTS => return Err(format!("계정은 {MAX_ACCOUNTS}개까지 저장할 수 있어요. 하나를 로그아웃한 뒤 다시 해 주세요.")),
        None => store.list.push(data.clone()),
    }
    if make_active || store.active.is_none() {
        store.active = data.id.clone();
    }
    Ok(())
}

// 고른 계정(없으면 첫 계정)의 자리
fn active_index(store: &Store) -> Option<usize> {
    store.list.iter().position(|s| s.id.is_some() && s.id == store.active).or((!store.list.is_empty()).then_some(0))
}

pub fn active_of(store: &Store) -> Option<&Saved> {
    active_index(store).map(|i| &store.list[i])
}

#[derive(Debug, PartialEq)]
enum Refreshed {
    Current,  // 고른 계정의 새 열쇠: 로그인 결과를 기억해도 된다
    Uncached, // 로그인 결과는 쓰되 기억하지 않는다
    Changed,  // 그 사이 로그아웃했거나 다른 계정으로 바꿨다
}

// 갱신으로 받은 새 열쇠를 넣는다. 부르는 쪽이 STORE_LOCK을 쥔다.
// 옛 열쇠로 찾는다(옮겨 온 계정은 id가 없을 수 있다). 목록에 없으면 넣지 않는다 (지운 로그인이 되살아나지 않게).
fn save_refreshed_in(dir: &std::path::Path, old: &Saved, new: &Saved) -> Refreshed {
    // 지금 못 읽으면 저장만 건너뛴다 (게임은 켤 수 있게)
    let Ok(mut s) = load_store_with(dir, false) else { return Refreshed::Uncached };
    let Some(i) = s.list.iter().position(|x| x.provider == old.provider && x.refresh_token == old.refresh_token) else {
        // 그 사이 같은 계정으로 다시 로그인했으면 그대로 쓴다
        return if active_of(&s).is_some_and(|a| same(a, new)) { Refreshed::Uncached } else { Refreshed::Changed };
    };
    if active_index(&s) == Some(i) && (s.active.is_none() || s.active == s.list[i].id) {
        s.active = new.id.clone();
    }
    s.list[i] = new.clone();
    // 같은 계정이 또 있으면 뺀다
    let mut n = 0;
    s.list.retain(|x| {
        let keep = n == i || !same(x, new);
        n += 1;
        keep
    });
    // 다른 계정을 고른 중이어도 바뀐 열쇠는 잃지 않게 저장한다. 저장 실패는 넘어간다.
    let current = active_of(&s).is_some_and(|a| a.refresh_token == new.refresh_token);
    if let Err(e) = write_encrypted(&dir.join("accounts-tauri.bin"), &s) {
        eprintln!("로그인 갱신: 저장 실패 ({e})");
    }
    if current {
        Refreshed::Current
    } else {
        Refreshed::Changed
    }
}

// 로그인했을 때: 목록에 넣고 그 계정을 고른다
pub fn save_login(data: &Saved) -> Result<(), String> {
    let _g = STORE_LOCK.lock().unwrap();
    let mut s = try_load_store_in(&paths::user_data())?;
    upsert(&mut s, data, true)?;
    write_encrypted(&accounts_path(), &s)?;
    forget_session();
    Ok(())
}

pub fn load() -> Option<Saved> {
    active_of(&load_store()).cloned()
}

// 계정 바꾸기: 목록에 있는 UUID만
pub fn switch(id: &str) -> Result<(), String> {
    let _g = STORE_LOCK.lock().unwrap();
    let mut s = try_load_store_in(&paths::user_data())?;
    if !s.list.iter().any(|x| x.id.as_deref() == Some(id)) {
        return Err("목록에 없는 계정이에요.".into());
    }
    s.active = Some(id.to_string());
    write_encrypted(&accounts_path(), &s)?;
    forget_session();
    Ok(())
}

// 계정 하나를 뺀다 (id가 없으면 고른 계정). 마지막 하나를 빼면 예전 로그아웃과 같다.
// Err: 로그아웃하지 못했고 아무것도 지우지 않았다. Ok(Some(글)): 로그아웃했지만 파일 정리를 다 못 했다.
pub fn remove(id: Option<&str>) -> Result<Option<String>, String> {
    let _g = STORE_LOCK.lock().unwrap();
    forget_session();
    remove_in(&paths::user_data(), id)
}

// 지우기는 이미 없는 파일이면 성공으로 본다
fn remove_file_ok(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// 예전 한 계정 파일: 남은 계정의 것으로 확인될 때만 두고, 아니면 지운다. 못 읽으면 지우지 않고 Err.
fn remove_old_login(path: &std::path::Path, left: &[Saved], decode: impl Fn(&[u8]) -> Option<String>) -> std::io::Result<()> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let old: Option<Saved> = decode(&bytes).and_then(|t| serde_json::from_str(&t).ok());
    let keep = old.is_some_and(|o| left.iter().any(|x| if o.id.is_some() { x.id == o.id } else { x.refresh_token == o.refresh_token }));
    if keep {
        Ok(())
    } else {
        remove_file_ok(path)
    }
}

// 깨져서 보관한 파일과 쓰다 남은 임시 파일(core/jsonfile.rs의 이름)에도 열쇠가 있다. STORE_LOCK을 쥐고 있어 쓰는 중인 것은 없다.
fn remove_leftovers(dir: &std::path::Path) -> std::io::Result<()> {
    let mut result = remove_file_ok(&dir.join("accounts-tauri.bin.broken"));
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("accounts-tauri.bin.") && name.ends_with(".tmp") {
            result = result.and(remove_file_ok(&entry.path()));
        }
    }
    result
}

// 목록을 먼저 저장하고, 저장됐을 때만 파일을 정리한다. 정리는 하나가 실패해도 계속한다 (자세한 이유는 로그에만 남긴다).
// 로그인 열쇠라서 휴지통이 아니라 완전히 지운다.
fn remove_in(dir: &std::path::Path, id: Option<&str>) -> Result<Option<String>, String> {
    // 못 읽는 파일은 옮기지 않고 그대로 둔다
    let mut s = load_store_with(dir, false).map_err(|_| "로그아웃하지 못했어요. 로그인 정보 파일을 읽지 못했어요. 다른 프로그램이 쓰고 있는지 보고 다시 해 보세요.".to_string())?;
    let target = match id {
        Some(id) => s.list.iter().position(|x| x.id.as_deref() == Some(id)),
        None => active_index(&s),
    };
    // 목록에 없으면 아무도 빼지 않고 정리만 다시 한다
    if let Some(i) = target {
        let gone = s.list.remove(i);
        if s.active == gone.id || !s.list.iter().any(|x| x.id == s.active) {
            s.active = s.list.first().and_then(|x| x.id.clone());
        }
        write_encrypted(&dir.join("accounts-tauri.bin"), &s).map_err(|e| {
            eprintln!("로그아웃: 로그인 목록 저장 실패 ({e})");
            "로그아웃하지 못했어요. 저장 파일을 바꾸지 못했어요. 다른 프로그램이 쓰고 있는지 보고 다시 해 보세요.".to_string()
        })?;
    }
    let mut failed = false;
    let mut note = |what: &str, result: std::io::Result<()>| {
        if let Err(e) = result {
            eprintln!("로그아웃: {what} 실패 ({e})");
            failed = true;
        }
    };
    // 옛 런처의 로그인을 다시 가져오지 않게 먼저 표시해 둔다
    note("표시 파일 쓰기", std::fs::write(dir.join("account-import-off"), b"1"));
    // 옛 버전으로 되돌려도 로그아웃한 계정이 살아나지 않게 예전 파일도 지운다
    let own = |b: &[u8]| dpapi::unprotect(b).ok().and_then(|b| String::from_utf8(b).ok());
    note("예전 로그인 파일 지우기", remove_old_login(&dir.join(LEGACY_FILE), &s.list, own));
    // 푸는 열쇠(Local State)가 잠깐 잠긴 것이면 누구 것인지 모르므로 지우지 않고 알린다
    let electron = match std::fs::read(dir.join("Local State")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => remove_old_login(&dir.join("account.bin"), &s.list, |b| dpapi::decrypt_electron_safe_storage(dir, b)),
    };
    note("옛 런처 로그인 파일 지우기", electron);
    note("남은 파일 지우기", remove_leftovers(dir));
    Ok(failed.then(|| "로그아웃했지만 예전 로그인 파일을 다 정리하지 못했어요. 다른 프로그램이 그 파일을 쓰고 있을 수 있어요.".to_string()))
}

// 저장된 열쇠는 저장할 때 쓴 방식에서만 유효하다.
pub fn load_for(p: &Provider) -> Option<Saved> {
    load().filter(|s| s.provider == p.id)
}

// refresh token으로 새 마인크래프트 토큰을 받는다. 열쇠는 쓸 때마다 새것으로 바뀌므로 다시 저장한다.
pub async fn refresh_session(p: &Provider, saved: &Saved) -> Result<McSession, AuthError> {
    let client = crate::core::http::client();
    let ms = token_request(&client, p, &[("grant_type", "refresh_token"), ("refresh_token", &saved.refresh_token)]).await?;
    let session = login_minecraft(&client, p, ms["access_token"].as_str().unwrap_or(""), &|_| {}, false).await?;
    let refresh = ms["refresh_token"].as_str().map(String::from).unwrap_or_else(|| saved.refresh_token.clone());
    let new = Saved { provider: p.id.into(), refresh_token: refresh, name: Some(session.name.clone()), id: Some(session.id.clone()) };
    // 확인·저장·기억을 한 번 잠근 채로 한다 (그 사이에 로그아웃이 끼어들지 못하게)
    let _g = STORE_LOCK.lock().unwrap();
    match save_refreshed_in(&paths::user_data(), saved, &new) {
        Refreshed::Current => {
            let who = session_key(p, load().as_ref());
            *SESSION_CACHE.lock().unwrap() = Some((std::time::Instant::now(), who, session.clone()));
        }
        Refreshed::Uncached => {}
        Refreshed::Changed => return Err(AuthError::new("갱신하는 동안 로그인 정보가 바뀌었어요.")),
    }
    Ok(session)
}

// 갱신해 둔 로그인 결과를 잠깐 기억한다 (메모리에만, 마인크래프트 토큰은 하루쯤 유효하니 20분이면 넉넉하다).
// 런처를 켠 뒤 뒤에서 미리 갱신해 두면(`start_warmup`) 플레이를 눌렀을 때 인터넷 요청을 기다리지 않는다.
const SESSION_TTL: Duration = Duration::from_secs(20 * 60);
static SESSION_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static SESSION_CACHE: std::sync::Mutex<Option<(std::time::Instant, String, McSession)>> = std::sync::Mutex::new(None);

fn cached_session(who: &str) -> Option<McSession> {
    let c = SESSION_CACHE.lock().unwrap();
    c.as_ref().filter(|(t, w, _)| w == who && t.elapsed() < SESSION_TTL).map(|(_, _, s)| s.clone())
}

fn session_key(p: &Provider, saved: Option<&Saved>) -> String {
    format!("{}:{}", p.id, saved.and_then(|s| s.id.as_deref()).unwrap_or_default())
}

pub fn forget_session() {
    *SESSION_CACHE.lock().unwrap() = None;
}

// 로그인한 상태면 뒤에서 15분마다 미리 갱신한다. 실패는 조용히 넘어간다 (게임을 켤 때 다시 시도하고 그때 안내한다).
pub fn start_warmup() {
    tauri::async_runtime::spawn(async move {
        loop {
            let _ = get_session().await;
            tokio::time::sleep(Duration::from_secs(15 * 60)).await;
        }
    });
}

// 게임 시작 직전에 부른다. 로그인 안 했으면 Ok(None)(오프라인), 열쇠가 무효면 오류.
pub async fn get_session() -> Result<Option<McSession>, String> {
    let p = get_provider();
    let Some(saved) = load_for(&p) else { return Ok(None) };
    if saved.refresh_token.is_empty() {
        return Ok(None);
    }
    // 한 번에 하나만 갱신한다 (미리 갱신과 게임 시작이 겹치면 같은 열쇠를 두 번 쓰지 않게, 뒤에 온 쪽은 앞의 결과를 쓴다)
    let _turn = SESSION_TURN.lock().await;
    // 기다리는 동안 열쇠가 바뀌었을 수 있어 다시 읽는다. 지금 잠깐 못 읽으면 아까 읽은 것을 쓴다.
    let saved = match load_store_with(&paths::user_data(), false) {
        Ok(s) => match active_of(&s).filter(|a| a.provider == p.id && !a.refresh_token.is_empty()) {
            Some(a) => a.clone(),
            None => return Ok(None),
        },
        Err(_) => saved,
    };
    if let Some(s) = cached_session(&session_key(&p, Some(&saved))) {
        return Ok(Some(s));
    }
    match refresh_session(&p, &saved).await {
        Ok(s) => Ok(Some(s)),
        Err(e) => Err(session_error_text(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acct(id: &str) -> Saved {
        Saved { provider: "official".into(), refresh_token: format!("r-{id}"), name: Some(format!("n-{id}")), id: Some(id.into()) }
    }

    #[test]
    fn accounts_list_rules() {
        let mut s = Store::default();
        upsert(&mut s, &acct("a"), false).unwrap();
        assert_eq!(s.active.as_deref(), Some("a")); // 첫 계정은 고른 계정
        upsert(&mut s, &acct("b"), true).unwrap();
        assert_eq!(active_of(&s).unwrap().id.as_deref(), Some("b"));
        // 같은 계정 다시 로그인 → 덮어쓰기
        let mut b2 = acct("b");
        b2.refresh_token = "new".into();
        upsert(&mut s, &b2, false).unwrap();
        assert_eq!(s.list.len(), 2);
        assert_eq!(s.list[1].refresh_token, "new");
        // 5개 넘기기 거부
        for x in ["c", "d", "e"] {
            upsert(&mut s, &acct(x), false).unwrap();
        }
        assert!(upsert(&mut s, &acct("f"), true).is_err());
        assert_eq!(s.active.as_deref(), Some("b"));
        // 고른 계정이 목록에 없으면 첫 계정
        s.active = Some("zzz".into());
        assert_eq!(active_of(&s).unwrap().id.as_deref(), Some("a"));
    }

    #[test]
    fn moves_old_file_and_logs_out() {
        let d = std::env::temp_dir().join(format!("mlw-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // 옛 한 계정 파일 → 새 목록
        write_encrypted(&d.join(LEGACY_FILE), &acct("a")).unwrap();
        let s = load_store_in(&d);
        assert_eq!((s.active.as_deref(), s.list.len()), (Some("a"), 1));
        assert!(d.join("accounts-tauri.bin").is_file() && d.join(LEGACY_FILE).is_file()); // 예전 파일은 남긴다
        let mut s = load_store_in(&d);
        upsert(&mut s, &acct("b"), true).unwrap();
        write_encrypted(&d.join("accounts-tauri.bin"), &s).unwrap();
        // 다른 계정(b)을 빼면 a가 고른 계정, 예전 파일은 그대로
        assert_eq!(remove_in(&d, Some("b")).unwrap(), None);
        let s = load_store_in(&d);
        assert_eq!((s.active.as_deref(), s.list.len()), (Some("a"), 1));
        assert!(d.join(LEGACY_FILE).is_file());
        // 마지막 계정을 빼면 비고, 예전 파일도 지워 다시 옮겨 오지 않는다
        remove_in(&d, None).unwrap();
        let s = load_store_in(&d);
        assert!(s.list.is_empty() && s.active.is_none());
        assert!(!d.join(LEGACY_FILE).exists() && d.join("account-import-off").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    // L-21: 저장이 안 되면 "로그아웃했다"고 하지 않고 오류를 돌려준다 (만들어 낸 계정 자료만 쓴다)
    #[test]
    fn logout_reports_write_errors() {
        let d = std::env::temp_dir().join(format!("mlw-accounts-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut s = Store::default();
        upsert(&mut s, &acct("a"), true).unwrap();
        write_encrypted(&d.join("accounts-tauri.bin"), &s).unwrap();
        // 1) 저장 파일이 다른 프로그램에 잠겨 있으면(쓰기 거부) 오류
        use std::os::windows::fs::OpenOptionsExt;
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(d.join("accounts-tauri.bin")).unwrap();
        let err = remove_in(&d, None).unwrap_err();
        assert!(err.starts_with("로그아웃하지 못했어요"), "{err}");
        drop(lock);
        // 잠금이 풀리면 되고, 저장된 계정은 이제 없다
        remove_in(&d, None).unwrap();
        assert!(load_store_in(&d).list.is_empty());
        // 2) 저장 파일 자리에 폴더가 있어서 쓸 수 없으면 오류
        let blocked = d.join("blocked");
        std::fs::create_dir_all(blocked.join("accounts-tauri.bin")).unwrap();
        assert!(remove_in(&blocked, None).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    // A3: 못 읽은 파일은 "계정 없음"으로 보고 덮어쓰지 않는다. 깨진 파일은 .broken으로 남기고 다시 로그인할 수 있다 (만들어 낸 계정 자료만 쓴다)
    #[test]
    fn unreadable_or_broken_store_is_not_wiped() {
        let d = std::env::temp_dir().join(format!("mlw-accounts-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("accounts-tauri.bin");
        let mut s = Store::default();
        upsert(&mut s, &acct("a"), true).unwrap();
        upsert(&mut s, &acct("b"), false).unwrap();
        write_encrypted(&file, &s).unwrap();
        // 1) 잠깐 잠긴 것: 쓰기까지 막는 잠금이 100ms 뒤 풀리면 다시 읽어서 두 계정이 그대로 읽힌다
        use std::os::windows::fs::OpenOptionsExt;
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            drop(lock);
        });
        assert_eq!(try_load_store_in(&d).unwrap().list.len(), 2);
        t.join().unwrap();
        // 2) 계속 잠겨 있으면 오류 (없음으로 보지 않는다)
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        assert!(try_load_store_in(&d).is_err());
        drop(lock);
        assert_eq!(try_load_store_in(&d).unwrap().list.len(), 2);
        // 3) 파일 자리에 폴더가 있어 못 읽으면 오류, 폴더는 그대로
        let blocked = d.join("blocked");
        std::fs::create_dir_all(blocked.join("accounts-tauri.bin")).unwrap();
        assert!(try_load_store_in(&blocked).is_err());
        assert!(blocked.join("accounts-tauri.bin").is_dir());
        // 4) 깨졌으면 .broken으로 보관하고 비어 있는 목록, 그 위에 다시 로그인하면 새로 만든다. .bak는 만들지 않는다
        std::fs::write(&file, b"not a real file").unwrap();
        assert!(load_store_in(&d).list.is_empty() && file.exists(), "읽기만 할 때는 옮기지 않아요");
        let s = try_load_store_in(&d).unwrap();
        assert!(s.list.is_empty());
        assert_eq!(std::fs::read(d.join("accounts-tauri.bin.broken")).unwrap(), b"not a real file");
        assert!(!file.exists() && !d.join("accounts-tauri.bin.bak").exists());
        let mut s = s;
        upsert(&mut s, &acct("c"), true).unwrap();
        write_encrypted(&file, &s).unwrap();
        assert_eq!(try_load_store_in(&d).unwrap().list.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-accounts-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(dir: &std::path::Path, active: Option<&str>, list: &[Saved]) {
        write_encrypted(&dir.join("accounts-tauri.bin"), &Store { active: active.map(String::from), list: list.to_vec() }).unwrap();
    }

    fn lock_file(path: &std::path::Path, share: u32) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
    }

    // 옛 Electron 런처 모양의 account.bin을 만들어 낸 열쇠로 만든다
    fn put_electron(dir: &std::path::Path, value: &Saved) {
        use aes_gcm::aead::{Aead, KeyInit};
        use base64::engine::general_purpose::STANDARD;
        use rand::RngCore;
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let mut locked = b"DPAPI".to_vec();
        locked.extend(dpapi::protect(&key).unwrap());
        std::fs::write(dir.join("Local State"), json!({ "os_crypt": { "encrypted_key": STANDARD.encode(locked) } }).to_string()).unwrap();
        let nonce = [7u8; 12];
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).unwrap();
        let mut data = b"v10".to_vec();
        data.extend(nonce);
        data.extend(cipher.encrypt(&aes_gcm::Nonce::try_from(&nonce[..]).unwrap(), serde_json::to_vec(value).unwrap().as_slice()).unwrap());
        std::fs::write(dir.join("account.bin"), data).unwrap();
    }

    fn no_id(token: &str) -> Saved {
        Saved { provider: "official".into(), refresh_token: token.into(), name: None, id: None }
    }

    fn rotated(id: &str) -> Saved {
        Saved { refresh_token: format!("new-{id}"), ..acct(id) }
    }

    fn tokens(dir: &std::path::Path) -> (Option<String>, Vec<String>) {
        let s = load_store_in(dir);
        (s.active, s.list.into_iter().map(|x| x.refresh_token).collect())
    }

    #[test]
    fn refreshed_key_is_saved_only_for_listed_accounts() {
        let d = temp("refresh");
        let a = Some("a".to_string());
        // 고른 계정: 자리에서 바꾼다
        put(&d, Some("a"), &[acct("a"), acct("b")]);
        assert_eq!(save_refreshed_in(&d, &acct("a"), &rotated("a")), Refreshed::Current);
        assert_eq!(tokens(&d), (a.clone(), vec!["new-a".into(), "r-b".into()]));
        // 다른 계정을 고른 중: 열쇠는 저장하고 고른 계정은 그대로
        assert_eq!(save_refreshed_in(&d, &acct("b"), &rotated("b")), Refreshed::Changed);
        assert_eq!(tokens(&d), (a.clone(), vec!["new-a".into(), "new-b".into()]));
        // 옛 열쇠가 없지만 같은 계정을 고른 중(다시 로그인함): 쓰기만 하고 저장하지 않는다
        assert_eq!(save_refreshed_in(&d, &acct("a"), &acct("a")), Refreshed::Uncached);
        assert_eq!(tokens(&d).1, vec!["new-a".to_string(), "new-b".into()]);
        // 로그아웃했으면 되살리지 않는다
        put(&d, Some("b"), &[acct("b")]);
        assert_eq!(save_refreshed_in(&d, &acct("a"), &rotated("a")), Refreshed::Changed);
        assert_eq!(tokens(&d), (Some("b".into()), vec!["r-b".into()]));
        // id 없는 계정은 id를 얻고 고른 계정이 된다
        put(&d, None, &[no_id("old"), acct("b")]);
        assert_eq!(save_refreshed_in(&d, &no_id("old"), &rotated("a")), Refreshed::Current);
        assert_eq!(tokens(&d), (a.clone(), vec!["new-a".into(), "r-b".into()]));
        // 같은 id가 또 있으면 하나만 남긴다 (고른 쪽이 어느 것이든)
        put(&d, Some("a"), &[acct("b"), no_id("old"), acct("a")]);
        assert_eq!(save_refreshed_in(&d, &no_id("old"), &rotated("a")), Refreshed::Current);
        assert_eq!(tokens(&d), (a.clone(), vec!["r-b".into(), "new-a".into()]));
        put(&d, None, &[no_id("old"), acct("a")]);
        assert_eq!(save_refreshed_in(&d, &no_id("old"), &rotated("a")), Refreshed::Current);
        assert_eq!(tokens(&d), (a, vec!["new-a".into()]));
        // 못 읽으면 저장하지 않고, 깨진 파일도 옮기지 않는다
        std::fs::write(d.join("accounts-tauri.bin"), b"broken").unwrap();
        assert_eq!(save_refreshed_in(&d, &acct("a"), &rotated("a")), Refreshed::Uncached);
        assert_eq!(std::fs::read(d.join("accounts-tauri.bin")).unwrap(), b"broken");
        assert!(!d.join("accounts-tauri.bin.broken").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn logout_deletes_nothing_when_list_cannot_be_saved() {
        let d = temp("keep");
        put(&d, Some("a"), &[acct("a")]);
        write_encrypted(&d.join(LEGACY_FILE), &acct("a")).unwrap();
        put_electron(&d, &acct("a"));
        let files = [LEGACY_FILE, "account.bin", "accounts-tauri.bin.broken", "accounts-tauri.bin.1-0.tmp"];
        for f in &files[2..] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let lock = lock_file(&d.join("accounts-tauri.bin"), 1);
        assert!(remove_in(&d, None).is_err());
        drop(lock);
        assert!(files.iter().all(|f| d.join(f).is_file()) && !d.join("account-import-off").exists());
        // 저장할 수 있으면 남은 파일까지 모두 지운다
        assert_eq!(remove_in(&d, None).unwrap(), None);
        assert!(files.iter().all(|f| !d.join(f).exists()) && d.join("account-import-off").exists());
        // 못 푸는 목록 파일은 옮기지 않고 아무것도 하지 않는다
        std::fs::write(d.join("accounts-tauri.bin"), b"broken").unwrap();
        std::fs::write(d.join("account.bin"), b"x").unwrap();
        assert!(remove_in(&d, None).is_err());
        assert_eq!(std::fs::read(d.join("accounts-tauri.bin")).unwrap(), b"broken");
        assert!(d.join("account.bin").is_file() && !d.join("accounts-tauri.bin.broken").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn logout_keeps_old_files_of_other_accounts() {
        let d = temp("other");
        put(&d, Some("b"), &[acct("a"), acct("b")]);
        write_encrypted(&d.join(LEGACY_FILE), &acct("a")).unwrap();
        put_electron(&d, &acct("a"));
        assert_eq!(remove_in(&d, Some("b")).unwrap(), None);
        assert!(d.join(LEGACY_FILE).is_file() && d.join("account.bin").is_file());
        // 푸는 열쇠가 잠겨 누구 것인지 모르면 지우지 않고 알린다
        let lock = lock_file(&d.join("Local State"), 0);
        assert!(remove_in(&d, Some("zzz")).unwrap().is_some() && d.join("account.bin").is_file());
        drop(lock);
        // 목록에 없는 id는 아무도 빼지 않고 목록 파일도 다시 쓰지 않는다
        let before = std::fs::read(d.join("accounts-tauri.bin")).unwrap();
        assert_eq!(remove_in(&d, Some("zzz")).unwrap(), None);
        assert_eq!(std::fs::read(d.join("accounts-tauri.bin")).unwrap(), before);
        // 옛 파일이 잠겨 있어도 로그아웃은 되고 알려 준다
        let lock = lock_file(&d.join("account.bin"), 0);
        let note = remove_in(&d, Some("a")).unwrap().unwrap();
        assert!(note.starts_with("로그아웃했지만"), "{note}");
        drop(lock);
        assert!(load_store_in(&d).list.is_empty());
        assert!(!d.join(LEGACY_FILE).exists() && d.join("account.bin").is_file());
        // 다시 하면 정리된다
        assert_eq!(remove_in(&d, Some("a")).unwrap(), None);
        assert!(!d.join("account.bin").exists());
        // id 없는 계정: 남아 있으면 같은 열쇠의 옛 파일을 두고, 빼면 지운다
        put(&d, Some("a"), &[no_id("t"), acct("a")]);
        write_encrypted(&d.join(LEGACY_FILE), &no_id("t")).unwrap();
        assert_eq!(remove_in(&d, None).unwrap(), None);
        assert!(d.join(LEGACY_FILE).is_file());
        assert_eq!(remove_in(&d, None).unwrap(), None);
        assert!(load_store_in(&d).list.is_empty() && !d.join(LEGACY_FILE).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn redirect_parsing() {
        let r = "https://login.live.com/oauth20_desktop.srf";
        assert_eq!(parse_redirect(&format!("{r}?code=abc&state=s1"), "s1", r).unwrap(), Some("abc".into()));
        assert!(parse_redirect(&format!("{r}?code=abc&state=bad"), "s1", r).is_err());
        assert!(parse_redirect(&format!("{r}?error=access_denied&state=s1"), "s1", r).is_err());
        assert_eq!(parse_redirect("https://login.live.com/other", "s1", r).unwrap(), None);
    }

    #[test]
    fn login_url_allowlist() {
        assert!(is_allowed_login_url("https://login.live.com/x"));
        assert!(is_allowed_login_url("https://account.microsoft.com/"));
        assert!(!is_allowed_login_url("http://login.live.com/"));
        assert!(!is_allowed_login_url("https://evil.com/login.live.com"));
        assert!(!is_allowed_login_url("https://live.com.evil.com/"));
        assert!(!is_allowed_login_url("https://login.live.com:8443/"));
    }

    #[test]
    fn auth_url_has_pkce_only_for_own() {
        let pk = create_pkce();
        assert!(!build_auth_url(&official(), &pk).contains("code_challenge"));
        assert!(build_auth_url(&own_provider("11111111-2222-3333-4444-555555555555".into()), &pk).contains("code_challenge_method=S256"));
    }

    #[test]
    fn blocked_and_masking() {
        let e = AuthError { message: "x".into(), status: Some(400), code: Some("invalid_client".into()) };
        assert!(e.is_app_blocked());
        assert_eq!(login_error_text(&e), APP_BLOCKED_MESSAGE);
        let e2 = AuthError { message: "expired".into(), status: Some(400), code: Some("invalid_grant".into()) };
        assert!(!e2.is_app_blocked());
        assert_eq!(mask_secrets(&format!("t={}", "a".repeat(50))), "***");
    }

    #[test]
    fn outage_is_not_expired_login() {
        let err = |m: &str, status, code: Option<&str>| AuthError { message: m.into(), status, code: code.map(String::from) };
        // 서버 고장: 다시 로그인하라고 하지 않는다
        for s in [429, 500, 503] {
            let t = session_error_text(&err("Xbox 로그인 실패", Some(s), None));
            assert!(t.starts_with("Xbox 서버가 불안정해요.") && !t.contains("다시 로그인"), "{t}");
        }
        assert!(session_error_text(&err("마인크래프트 로그인 실패 (503)", Some(503), None)).starts_with("로그인 서버가 불안정해요."));
        assert!(login_error_text(&err("Xbox 로그인 실패 (503)", Some(503), None)).contains("Xbox 서버가 불안정해요."));
        // 답을 못 받음
        let t = session_error_text(&network_error("연결 실패"));
        assert!(t.starts_with("로그인 서버에 연결하지 못했어요.") && t.ends_with("(연결 실패)"), "{t}");
        // 진짜 만료·계정 문제는 그대로
        for e in [err("expired", Some(400), Some("invalid_grant")), err("Xbox 로그인 실패 (401)", Some(401), None), AuthError::new("x")] {
            assert!(session_error_text(&e).contains("다시 로그인해 주세요."));
        }
        assert_eq!(session_error_text(&err("x", Some(400), Some("invalid_client"))), APP_BLOCKED_MESSAGE);
    }

    #[test]
    fn client_id_must_be_uuid() {
        let dir = std::env::temp_dir().join(format!("mlw-auth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("auth-config.json");
        assert_eq!(read_client_id(&f).unwrap(), None);
        std::fs::write(&f, r#"{"clientId":"nope"}"#).unwrap();
        assert!(read_client_id(&f).is_err());
        std::fs::write(&f, "\u{feff}{\"clientId\":\"11111111-2222-3333-4444-555555555555\"}").unwrap();
        assert!(read_client_id(&f).unwrap().is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
