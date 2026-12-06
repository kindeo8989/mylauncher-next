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

// 토큰처럼 긴 글자(40자 이상의 영문·숫자 덩어리)를 *** 로 가린다.
pub fn mask_secrets(text: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.chars().count() >= 40 {
            out.push_str("***");
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || "_-.+/=".contains(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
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
    format!("로그인 오류: {}", if m.is_empty() { "알 수 없는 오류".into() } else { m })
}

async fn send_json(req: reqwest::RequestBuilder) -> Result<(u16, Value, String), AuthError> {
    let res = tokio::time::timeout(LOGIN_TIMEOUT, req.send())
        .await
        .map_err(|_| AuthError::new("로그인 서버가 응답하지 않아요. 잠시 뒤에 다시 시도해 주세요."))?
        .map_err(|e| AuthError::new(crate::core::http::short_error(&e)))?;
    let status = res.status().as_u16();
    let text = tokio::time::timeout(LOGIN_TIMEOUT, res.text()).await.map_err(|_| AuthError::new("로그인 서버가 응답하지 않아요. 잠시 뒤에 다시 시도해 주세요."))?.unwrap_or_default();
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

// 이 런처의 저장 파일. 기존 런처의 account.bin(Electron 전용 형식)은 건드리지 않고, 처음 한 번 읽어 옮겨 온다.
fn store_path() -> std::path::PathBuf {
    paths::user_data().join("account-tauri.bin")
}
fn electron_store_path() -> std::path::PathBuf {
    paths::user_data().join("account.bin")
}
// 로그아웃한 뒤에는 옛 런처(Electron)의 로그인을 다시 가져오지 않게 하는 표시 파일.
// (이 표시가 없으면, 저장 파일을 지우자마자 옛 로그인을 또 가져와서 로그아웃이 안 먹는 것처럼 보인다)
fn import_off_path() -> std::path::PathBuf {
    paths::user_data().join("account-import-off")
}

pub fn save(data: &Saved) -> Result<(), String> {
    let text = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    let enc = dpapi::protect(&text).map_err(|_| "이 PC에서는 암호화 저장을 쓸 수 없어 로그인 정보를 저장하지 않아요.".to_string())?;
    jsonfile::write_atomic(&store_path(), &enc)
}

pub fn load() -> Option<Saved> {
    if let Ok(bytes) = std::fs::read(store_path()) {
        // 깨졌거나 다른 PC의 파일이면 없는 것으로 보고 다시 로그인하게 한다.
        return dpapi::unprotect(&bytes).ok().and_then(|b| serde_json::from_slice(&b).ok());
    }
    // 기존 Electron 런처에서 로그인해 둔 것이 있으면 한 번 옮겨 온다 (원본은 그대로 둔다). 로그아웃한 적이 있으면 옮겨 오지 않는다.
    if import_off_path().exists() {
        return None;
    }
    let bytes = std::fs::read(electron_store_path()).ok()?;
    let text = dpapi::decrypt_electron_safe_storage(&paths::user_data(), &bytes)?;
    let saved: Saved = serde_json::from_str(&text).ok()?;
    let _ = save(&saved);
    Some(saved)
}

pub fn clear() {
    forget_session();
    let _ = std::fs::remove_file(store_path());
    // 옛 런처의 로그인 파일은 건드리지 않고, 다시 가져오지만 않게 표시해 둔다
    let _ = std::fs::write(import_off_path(), b"1");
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
    // 갱신하는 동안 로그아웃했거나 다른 계정으로 바꿨다면 저장하지 않는다 (지운 로그인이 되살아나지 않게)
    if !load_for(p).is_some_and(|cur| cur.refresh_token == saved.refresh_token) {
        return Err(AuthError::new("갱신하는 동안 로그인 정보가 바뀌었어요."));
    }
    let refresh = ms["refresh_token"].as_str().map(String::from).unwrap_or_else(|| saved.refresh_token.clone());
    let _ = save(&Saved { provider: p.id.into(), refresh_token: refresh, name: Some(session.name.clone()), id: Some(session.id.clone()) });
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
    let who = format!("{}:{}", p.id, saved.id.clone().unwrap_or_default());
    if let Some(s) = cached_session(&who) {
        return Ok(Some(s));
    }
    match refresh_session(&p, &saved).await {
        Ok(s) => {
            *SESSION_CACHE.lock().unwrap() = Some((std::time::Instant::now(), who, s.clone()));
            Ok(Some(s))
        }
        Err(e) if e.is_app_blocked() => Err(APP_BLOCKED_MESSAGE.into()),
        Err(e) => Err(format!("로그인이 만료됐거나 확인하지 못했어요. 다시 로그인해 주세요. ({})", mask_secrets(&e.message).chars().take(200).collect::<String>())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
