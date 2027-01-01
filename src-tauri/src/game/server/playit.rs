// 어디서나 접속(playit.gg 터널): 공유기 설정 없이 밖의 친구가 "xxx.tun.ply.gg" 주소로 내 서버에 들어온다.
// playit 공식 프로그램(v2.1.0, BSD-2)을 GitHub 릴리스에서 받아(sha256·크기 확인) 런처 전용으로 따로 켠다 (설치·서비스 등록 안 함).
//   연결: playit CLI `claim generate` → 브라우저에서 https://playit.gg/claim/<코드> 승인 → `claim exchange`가 비밀 열쇠를 준다.
//         열쇠는 윈도우 암호화(DPAPI)로 잠가 <데이터 폴더>/playit/secret.bin 에만 둔다. 로그·화면·이벤트에 넣지 않는다.
//   켜기: 서버를 켤 때(서버 설정 playit이 켜진 것만) playitd를 하나 켜고(--secret, 런처 전용 통신 이름),
//         api.playit.gg에 이 서버 포트용 마인크래프트 터널이 없으면 만든다(127.0.0.1:포트). 터널의 display_address가 친구 주소.
//   끄기: playit을 쓰는 서버가 모두 꺼지면 playitd도 끈다. 터널은 지우지 않고 남겨 두어 다음에도 같은 주소를 쓴다.
//         다른 서버가 아직 playit을 쓰면 playitd가 계속 도므로, 안 쓰는 포트의 터널은 사이트에서 "꺼짐"으로 바꾼다(열 때 다시 켠다).
// 이벤트: server:playit {id, status} (서버마다) · server:playit-link {linked, linking, error?}
use super::upnp::Status;
use crate::core::system::HiddenWindow;
use crate::core::{dpapi, http, paths};
use crate::game::control;
use crate::game::download::{self, DlFile};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

pub const VERSION: &str = "2.1.0";
const RELEASE: &str = "https://github.com/playit-cloud/playit-agent/releases/download/v2.1.0/";
const API: &str = "https://api.playit.gg";
const PIPE: &str = r"\\.\pipe\mylauncher-playit";
const CLAIM_WAIT_SECS: u64 = 600;
const ADDRESS_WAIT: Duration = Duration::from_secs(90);
const STAGE: &str = "playit 받는 중";

struct Tool {
    file: &'static str,
    sha256: &'static str,
    size: u64,
}
// GitHub 릴리스가 알려 준 지문(sha256)과 크기. 버전을 올리면 둘 다 바꾼다.
const DAEMON: Tool = Tool { file: "playitd-windows-x86_64-signed.exe", sha256: "0d41b44091894fa9f4648264bf6a5dd3e11d17ba2ebcb9ebf7f5f5e0d7613fd6", size: 7_868_512 };
const CLI: Tool = Tool { file: "playit-windows-x86_64-signed.exe", sha256: "a39ce69272301b6a5b69b5e0d1bab0cf9348918864e8bd28f87352103908b47b", size: 7_902_304 };

// ---- 파일·열쇠 ----

// 프로그램은 옮길 수 있는 게임 폴더가 아니라 내 계정만 쓰는 데이터 폴더에 둔다 (다른 계정이 프로그램을 바꾸거나 옆에 dll을 놓지 못하게)
fn tools_dir() -> PathBuf {
    data_dir().join("bin").join(VERSION)
}

fn data_dir() -> PathBuf {
    paths::user_data().join("playit")
}

fn secret_file() -> PathBuf {
    data_dir().join("secret.bin")
}

// playit 열쇠 모양: 16진수 글자 32~128개
pub fn secret_ok(s: &str) -> bool {
    (32..=128).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

// 연결 코드 모양: 16진수 10글자 (playit CLI의 claim generate)
pub fn claim_code_ok(s: &str) -> bool {
    s.len() == 10 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

// `claim exchange`가 찍는 줄들(안내 글이 여러 번 나온다) 중 마지막의 열쇠 줄만
pub fn secret_from_output(out: &str) -> Option<String> {
    out.lines().map(str::trim).rev().find(|l| secret_ok(l)).map(str::to_string)
}

fn load_secret() -> Option<String> {
    let enc = std::fs::read(secret_file()).ok()?;
    let s = String::from_utf8(dpapi::unprotect(&enc).ok()?).ok()?;
    secret_ok(&s).then_some(s)
}

fn save_secret(s: &str) -> Result<(), String> {
    let enc = dpapi::protect(s.as_bytes())?;
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    crate::core::jsonfile::write_atomic(&secret_file(), &enc)
}

pub fn linked() -> bool {
    load_secret().is_some()
}

fn tool_path(t: &Tool) -> PathBuf {
    tools_dir().join(t.file)
}

// 프로그램을 바꿀 수 없게 잡고(update/lock.rs) 크기·지문을 확인한다. 돌려준 손잡이는 프로그램이 뜰 때까지 쥐고 있는다.
fn hold_tool(t: &Tool) -> Result<std::fs::File, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let bad = || "playit 프로그램 파일이 올바르지 않아요. 다시 시도해 주세요.".to_string();
    let mut f = crate::update::lock::open_locked(&tool_path(t)).map_err(|_| bad())?;
    let mut bytes = vec![];
    (&mut f).take(t.size + 1).read_to_end(&mut bytes).map_err(|_| bad())?;
    (bytes.len() as u64 == t.size && hex::encode(Sha256::digest(&bytes)) == t.sha256).then_some(f).ok_or_else(bad)
}

fn tool_ready(t: &Tool) -> bool {
    hold_tool(t).is_ok()
}

// 두 프로그램을 받는다 (이미 있고 지문이 맞으면 그대로)
async fn ensure_tools(cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    for t in [&DAEMON, &CLI] {
        if tool_ready(t) {
            continue;
        }
        let path = tool_path(t);
        let _ = std::fs::remove_file(&path);
        log(&format!("playit {} 받는 중...", t.file));
        download::download_all(vec![DlFile { url: format!("{RELEASE}{}", t.file), path: path.clone(), sha1: None, size: Some(t.size) }], STAGE, false, cancel.clone(), &|_: &str| {}).await?;
        if !tool_ready(t) {
            let _ = std::fs::remove_file(&path);
            return Err("받은 playit 파일이 올바르지 않아요. (지문이 달라요) 다시 시도해 주세요.".into());
        }
    }
    Ok(())
}

// ---- api.playit.gg ----

async fn api(secret: &str, path: &str, body: Value) -> Result<Value, String> {
    let fut = async {
        let res = http::client().post(format!("{API}{path}")).header("Authorization", format!("Agent-Key {secret}")).json(&body).send().await.map_err(|e| http::short_error(&e))?;
        let status = res.status().as_u16();
        let bytes = http::read_limited(res, 1024 * 1024).await.map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| http::status_message("playit", status))?;
        unwrap_envelope(v)
    };
    tokio::time::timeout(Duration::from_secs(20), fut).await.unwrap_or_else(|_| Err("playit 서버가 답하지 않아요.".into()))
}

// {"status":"success","data":…} → data. 실패는 쉬운 말로.
pub fn unwrap_envelope(v: Value) -> Result<Value, String> {
    match v["status"].as_str() {
        Some("success") => Ok(v["data"].clone()),
        Some("fail") => Err(fail_text(&v["data"])),
        _ => {
            let msg: String = v["data"]["message"].as_str().or(v["data"]["type"].as_str()).unwrap_or("알 수 없는 오류").chars().take(120).collect();
            Err(format!("playit 오류: {msg}"))
        }
    }
}

fn fail_text(d: &Value) -> String {
    let code = d.as_str().map(str::to_string).unwrap_or_else(|| d.to_string());
    match code.as_str() {
        "RequiresVerifiedAccount" | "EmailMustBeVerified" => "playit 계정의 이메일 인증이 필요해요. 메일함의 인증 링크를 눌러 주세요.".into(),
        "RequiresPlayitPremium" => "이 기능은 playit 유료 계정이 필요해요.".into(),
        _ => format!("playit이 거절했어요. ({})", code.chars().take(80).collect::<String>()),
    }
}

// /v1/agents/rundata의 터널 목록에서 이 포트의 마인크래프트 터널: (주소, 막힌 이유)
pub fn find_tunnel(rundata: &Value, port: u16) -> Option<(Option<String>, Option<String>)> {
    let port = port.to_string();
    rundata["tunnels"]
        .as_array()?
        .iter()
        .find(|t| t["tunnel_type"] == "minecraft-java" && t["agent_config"]["fields"].as_array().is_some_and(|f| f.iter().any(|x| x["name"] == "local_port" && x["value"] == port.as_str())))
        .map(|t| {
            let addr = t["display_address"].as_str().filter(|a| address_ok(a)).map(str::to_string);
            let disabled = t["disabled_reason"].as_str().map(|s| s.chars().take(80).collect());
            (addr, disabled)
        })
}

// 화면에 보일 주소 모양만 (글자·숫자·점·하이픈·콜론)
pub fn address_ok(a: &str) -> bool {
    !a.is_empty() && a.len() <= 200 && a.contains('.') && a.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

fn tunnel_id(rundata: &Value, port: u16) -> Option<String> {
    let t = rundata["tunnels"].as_array()?.iter().find(|t| t["tunnel_type"] == "minecraft-java" && tunnel_port(t) == Some(port))?;
    t["id"].as_str().filter(|s| uuid_ok(s)).map(str::to_string)
}

fn tunnel_name(port: u16) -> String {
    format!("MyLauncher {port}")
}

// 사이트가 준 번호(uuid) 모양만
fn uuid_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn tunnel_port(t: &Value) -> Option<u16> {
    t["agent_config"]["fields"].as_array()?.iter().find(|x| x["name"] == "local_port")?["value"].as_str()?.parse().ok()
}

// 켜져 있지만 지금 쓰지 않는 터널: (번호, 포트). 런처가 만든 이름만 본다. 방금 닫은 포트(closed)는 이름이 달라도 본다.
fn unused_tunnels(rundata: &Value, open: &[u16], closed: Option<u16>) -> Vec<(String, u16)> {
    rundata["tunnels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["tunnel_type"] == "minecraft-java" && t["disabled_reason"].is_null())
        .filter_map(|t| Some((t["id"].as_str().filter(|s| uuid_ok(s))?.to_string(), tunnel_port(t)?, t["name"].as_str().unwrap_or(""))))
        .filter(|(_, port, name)| !open.contains(port) && (*name == tunnel_name(*port) || closed == Some(*port)))
        .map(|(id, port, _)| (id, port))
        .collect()
}

async fn enable_tunnel(secret: &str, tunnel_id: &str, enabled: bool) -> Result<(), String> {
    api(secret, "/tunnels/enable", json!({ "tunnel_id": tunnel_id, "enabled": enabled })).await.map(|_| ())
}

// 터널을 켜고 끄는 일은 한 번에 하나씩 (끄는 중에 같은 포트를 다시 열면, 다 끈 뒤에 켠다)
static TUNNEL_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

// 안 쓰는 터널을 끈다: playitd는 모든 터널을 이어 주므로, 한 서버만 playit을 꺼도 그 서버의 옛 주소가 살아 있다
async fn disable_unused(secret: &str, closed: Option<u16>) -> Result<(), String> {
    let _g = TUNNEL_LOCK.lock().await;
    let ports = || OPEN.lock().unwrap().values().copied().collect::<Vec<_>>();
    if ports().is_empty() {
        return Ok(()); // 쓰는 서버가 없으면 playitd도 꺼진다
    }
    let rd = api(secret, "/v1/agents/rundata", json!({})).await?;
    for (id, port) in unused_tunnels(&rd, &ports(), closed) {
        // 그사이 다시 열었으면 그대로 둔다
        if !ports().contains(&port) {
            enable_tunnel(secret, &id, false).await?;
        }
    }
    Ok(())
}

// 이 포트의 터널이 없으면 만들고, 꺼 두었으면 켠다 (이미 만드는 중인 것도 다시 만들지 않는다). 꺼 둔 것을 켰으면 참.
async fn ensure_tunnel(secret: &str, port: u16) -> Result<bool, String> {
    let _g = TUNNEL_LOCK.lock().await;
    let rd = api(secret, "/v1/agents/rundata", json!({})).await?;
    if rd["permissions"]["account_status"] == "email-not-verified" {
        return Err(fail_text(&json!("RequiresVerifiedAccount")));
    }
    if let Some((_, disabled)) = find_tunnel(&rd, port) {
        let id = tunnel_id(&rd, port);
        return Ok(match id {
            Some(id) if disabled.is_some() => enable_tunnel(secret, &id, true).await.is_ok(), // 켜지 못하면 부른 쪽이 막힌 이유를 알린다
            _ => false,
        });
    }
    let old = api(secret, "/agents/rundata", json!({})).await?;
    let name = tunnel_name(port);
    if old["pending"].as_array().is_some_and(|p| p.iter().any(|t| t["name"] == name.as_str())) {
        return Ok(false);
    }
    let agent_id = rd["agent_id"].as_str().filter(|s| uuid_ok(s)).ok_or("playit 정보가 올바르지 않아요.")?;
    // 꺼 둔 터널이 위 목록에 안 나올 수도 있다: 이 PC의 터널 목록에서 한 번 더 찾아 켠다 (같은 터널을 또 만들지 않게). 못 물어보면 새로 만든다.
    if let Ok(all) = api(secret, "/tunnels/list", json!({ "tunnel_id": null, "agent_id": agent_id })).await {
        let old = all["tunnels"].as_array().into_iter().flatten().find(|t| t["name"] == name.as_str()).and_then(|t| t["id"].as_str()).filter(|s| uuid_ok(s));
        if let Some(id) = old {
            return enable_tunnel(secret, id, true).await.map(|_| true);
        }
    }
    let body = json!({
        "name": name, "tunnel_type": "minecraft-java", "port_type": "tcp", "port_count": 1,
        "origin": { "type": "agent", "data": { "agent_id": agent_id, "local_ip": "127.0.0.1", "local_port": port } },
        "enabled": true, "alloc": null, "firewall_id": null, "proxy_protocol": null
    });
    api(secret, "/tunnels/create", body).await.map(|_| false)
}

// ---- 연결(claim) ----

static LINKING: Mutex<Option<CancellationToken>> = Mutex::new(None);

fn emit_link(app: &AppHandle, error: Option<String>) {
    let linking = LINKING.lock().unwrap().is_some();
    let _ = app.emit("server:playit-link", json!({ "linked": linked(), "linking": linking, "error": error }));
}

pub fn info() -> Value {
    json!({ "ok": true, "linked": linked(), "linking": LINKING.lock().unwrap().is_some(), "version": VERSION })
}

fn cli_command() -> tokio::process::Command {
    let mut c = tokio::process::Command::new(tool_path(&CLI));
    c.current_dir(tools_dir()).stdin(std::process::Stdio::null()).kill_on_drop(true).creation_flags_hidden();
    c
}

// [playit 연결하기]: 프로그램을 받고, 승인 링크를 브라우저로 열고, 뒤에서 승인을 기다린다. 바로 돌려준다.
pub async fn link(app: &AppHandle) -> Value {
    let cancel = {
        let mut l = LINKING.lock().unwrap();
        if l.is_some() {
            return json!({ "ok": false, "error": "이미 연결하는 중이에요. 브라우저에서 승인해 주세요." });
        }
        let t = CancellationToken::new();
        *l = Some(t.clone());
        t
    };
    emit_link(app, None);
    match start_claim(app, &cancel).await {
        Ok(()) => json!({ "ok": true }),
        Err(e) => {
            *LINKING.lock().unwrap() = None;
            emit_link(app, None);
            if e == control::CANCELLED {
                json!({ "ok": false, "canceled": true })
            } else {
                json!({ "ok": false, "error": e })
            }
        }
    }
}

async fn start_claim(app: &AppHandle, cancel: &CancellationToken) -> Result<(), String> {
    ensure_tools(cancel, &|_| {}).await?;
    let held = hold_tool(&CLI)?;
    let out = cli_command().args(["claim", "generate"]).output().await.map_err(|e| format!("playit을 실행하지 못했어요. ({e})"))?;
    let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !claim_code_ok(&code) {
        return Err("playit 연결 코드를 만들지 못했어요.".into());
    }
    {
        use tauri_plugin_opener::OpenerExt;
        // 주소는 런처가 만든다 (프로그램 출력의 주소를 그대로 열지 않는다)
        app.opener().open_url(format!("https://playit.gg/claim/{code}"), None::<&str>).map_err(|e| format!("브라우저를 열지 못했어요. ({e})"))?;
    }
    let (app, cancel) = (app.clone(), cancel.clone());
    tauri::async_runtime::spawn(async move {
        let _held = held; // 승인을 기다리는 프로그램이 끝날 때까지 쥔다
        let r = tokio::select! {
            _ = cancel.cancelled() => Err(control::CANCELLED.to_string()),
            o = cli_command().args(["claim", "exchange", &code, "--wait", &CLAIM_WAIT_SECS.to_string()]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).output() => match o {
                Ok(o) => secret_from_output(&String::from_utf8_lossy(&o.stdout)).ok_or_else(|| "승인을 기다리다 시간이 지났거나 거절됐어요. 다시 해 주세요.".to_string()),
                Err(e) => Err(format!("playit을 실행하지 못했어요. ({e})")),
            },
        };
        let error = match r.and_then(|s| save_secret(&s)) {
            Ok(()) => None,
            Err(e) if e == control::CANCELLED => None,
            Err(e) => Some(e),
        };
        *LINKING.lock().unwrap() = None;
        emit_link(&app, error);
    });
    Ok(())
}

pub fn cancel_link(app: &AppHandle) {
    if let Some(t) = LINKING.lock().unwrap().take() {
        t.cancel();
    }
    emit_link(app, None);
}

// 연결 끊기: 열쇠를 지우고 playitd를 끈다 (playit 사이트의 에이전트·터널은 사용자가 사이트에서 지운다).
// 열쇠는 비밀이라 휴지통이 아니라 바로 지운다.
pub async fn unlink(app: &AppHandle) -> Value {
    if !OPEN.lock().unwrap().is_empty() {
        return json!({ "ok": false, "error": "playit을 쓰는 서버가 켜져 있어요. 먼저 꺼 주세요." });
    }
    stop_daemon().await;
    let r = std::fs::remove_file(secret_file());
    emit_link(app, None);
    match r {
        Ok(()) => json!({ "ok": true }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": format!("지우지 못했어요. ({e})") }),
    }
}

// ---- playitd 켜기·끄기, 서버마다 상태 ----

// playit을 쓰려고 켜진 서버 (id → 포트)
static OPEN: LazyLock<Mutex<HashMap<String, u16>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static STATUS: LazyLock<Mutex<HashMap<String, Status>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DAEMON_STOP: Mutex<Option<CancellationToken>> = Mutex::new(None);
static DAEMON_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

pub fn status_of(id: &str) -> Option<Status> {
    STATUS.lock().unwrap().get(id).cloned()
}

fn set_status(app: &AppHandle, id: &str, s: Option<Status>) {
    {
        let mut map = STATUS.lock().unwrap();
        match &s {
            Some(v) => map.insert(id.to_string(), v.clone()),
            None => map.remove(id),
        };
    }
    let _ = app.emit("server:playit", json!({ "id": id, "status": s }));
}

fn daemon_running() -> bool {
    DAEMON_STOP.lock().unwrap().as_ref().is_some_and(|t| !t.is_cancelled())
}

async fn ensure_daemon(app: &AppHandle, secret: &str) -> Result<(), String> {
    let _g = DAEMON_LOCK.lock().await;
    if daemon_running() {
        return Ok(());
    }
    ensure_tools(&CancellationToken::new(), &|_| {}).await?;
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    let _held = hold_tool(&DAEMON)?; // 뜬 뒤에는 윈도우가 실행 중인 파일을 잠근다
    let mut child = tokio::process::Command::new(tool_path(&DAEMON))
        .arg("--secret")
        .arg(secret)
        .arg("--socket-path")
        .arg(PIPE)
        .arg("--log-path")
        .arg(data_dir().join("playitd.log"))
        .current_dir(data_dir())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .creation_flags_hidden()
        .spawn()
        .map_err(|e| format!("playit을 켜지 못했어요. ({e})"))?;
    let stop = CancellationToken::new();
    *DAEMON_STOP.lock().unwrap() = Some(stop.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::select! {
            _ = stop.cancelled() => { let _ = child.kill().await; }
            _ = child.wait() => {
                // 스스로 꺼졌다: 쓰던 서버들에 알린다
                stop.cancel();
                let ids: Vec<String> = OPEN.lock().unwrap().keys().cloned().collect();
                for id in ids {
                    super::run::launcher_line(&app, &id, "playit이 꺼졌어요. 서버를 다시 켜면 다시 연결해요.");
                    set_status(&app, &id, Some(Status { state: "failed", address: None, message: "playit이 꺼졌어요. 서버를 다시 켜 주세요.".into() }));
                }
            }
        }
    });
    Ok(())
}

async fn stop_daemon() {
    let _g = DAEMON_LOCK.lock().await;
    if let Some(t) = DAEMON_STOP.lock().unwrap().take() {
        t.cancel();
    }
    tokio::time::sleep(Duration::from_millis(300)).await; // 프로세스가 끝날 틈
}

// 서버가 켜질 때 부른다. 뒤에서 playitd·터널을 준비하고 결과는 이벤트·콘솔 줄로 알린다.
pub fn open(app: &AppHandle, id: &str, port: u16) {
    if OPEN.lock().unwrap().insert(id.to_string(), port) == Some(port) && status_of(id).is_some_and(|s| s.state != "failed") {
        return;
    }
    set_status(app, id, Some(Status { state: "opening", address: None, message: "playit 터널을 준비하는 중…".into() }));
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let line = |t: &str| super::run::launcher_line(&app, &id, t);
        let still = || OPEN.lock().unwrap().get(&id) == Some(&port);
        let r: Result<String, String> = async {
            let secret = load_secret().ok_or("playit이 연결되어 있지 않아요. 서버 설정에서 [playit 연결하기]를 눌러 주세요.")?;
            // playitd를 켜기 전에: 꺼 둔 서버의 옛 터널이 같이 열리지 않게 한다. 안 되어도 이 서버는 연다.
            if let Err(e) = disable_unused(&secret, None).await {
                line(&format!("알림: 안 쓰는 playit 터널이 있는지 확인하지 못했어요. playit을 끈 다른 서버도 예전 주소로 들어올 수 있어요. ({e})"));
            }
            ensure_daemon(&app, &secret).await?;
            let turned_on = ensure_tunnel(&secret, port).await?;
            let until = tokio::time::Instant::now() + ADDRESS_WAIT;
            loop {
                if !still() {
                    return Err(control::CANCELLED.into());
                }
                let rd = api(&secret, "/v1/agents/rundata", json!({})).await?;
                match find_tunnel(&rd, port) {
                    // 방금 켠 터널은 "꺼짐"이 풀릴 때까지 조금 기다린다
                    Some((_, Some(why))) if !turned_on || tokio::time::Instant::now() > until => return Err(format!("playit 터널이 막혀 있어요. ({why})")),
                    Some((Some(addr), None)) => return Ok(addr),
                    _ => {}
                }
                if tokio::time::Instant::now() > until {
                    return Err("playit 주소를 받지 못했어요. 잠시 뒤 서버를 다시 켜 주세요.".into());
                }
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
        .await;
        if !still() {
            return;
        }
        match r {
            Ok(addr) => {
                line(&format!("playit으로 열었어요. 밖의 친구 주소: {addr}"));
                set_status(&app, &id, Some(Status { state: "open", address: Some(addr), message: "playit으로 열었어요.".into() }));
            }
            Err(e) if e == control::CANCELLED => {}
            Err(e) => {
                line(&format!("playit 연결 실패: {e}"));
                set_status(&app, &id, Some(Status { state: "failed", address: None, message: e }));
            }
        }
    });
}

// 서버가 꺼질 때·설정에서 끌 때. playit을 쓰는 서버가 더 없으면 playitd도 끄고, 있으면 이 서버의 터널만 뒤에서 끈다.
pub async fn close(app: &AppHandle, id: &str) {
    let removed = OPEN.lock().unwrap().remove(id);
    if status_of(id).is_some() {
        set_status(app, id, None);
    }
    let Some(port) = removed else { return };
    if OPEN.lock().unwrap().is_empty() {
        stop_daemon().await;
        return;
    }
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let r = match load_secret() {
            Some(secret) => disable_unused(&secret, Some(port)).await,
            None => Err("playit 열쇠를 읽지 못했어요.".into()),
        };
        if let Err(e) = r {
            super::run::launcher_line(&app, &id, &format!("알림: 이 서버의 playit 터널을 끄지 못했어요. playit을 쓰는 다른 서버가 켜져 있는 동안은 예전 주소로 들어올 수 있어요. ({e})"));
        }
    });
}

// playit 연결이 남아 있나: 켜 둔 서버가 있거나 playitd가 돌고 있다 (런처를 끌 때 정리할 것이 있는지 보려고)
pub fn any_open() -> bool {
    !OPEN.lock().unwrap().is_empty() || daemon_running()
}

pub async fn close_all(app: &AppHandle) {
    let ids: Vec<String> = OPEN.lock().unwrap().keys().cloned().collect();
    futures_util::future::join_all(ids.iter().map(|id| close(app, id))).await;
    stop_daemon().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        assert!(claim_code_ok("5530a2789c") && !claim_code_ok("5530A2789C") && !claim_code_ok("5530a2789") && !claim_code_ok("../a2789cz"));
        assert!(secret_ok(&"a".repeat(64)) && !secret_ok("abc") && !secret_ok(&"g".repeat(64)));
        assert!(address_ok("mcgraw-slick.tun.ply.gg") && address_ok("a.joinmc.link:12345") && !address_ok("evil.com/x") && !address_ok("noperiod"));
        assert_eq!(tunnel_name(25565), "MyLauncher 25565");
    }

    #[test]
    fn secret_is_last_key_line() {
        let k = "0123456789abcdef".repeat(4);
        let out = format!("Open this link to finish setting up playit:\nhttps://playit.gg/claim/5530a2789c\nApprove this program in your browser:\nProgram approved. Finishing setup...\n{k}\n");
        assert_eq!(secret_from_output(&out), Some(k));
        assert_eq!(secret_from_output("Open this link\nhttps://playit.gg/claim/5530a2789c\n"), None);
    }

    #[test]
    fn envelope() {
        assert_eq!(unwrap_envelope(json!({"status":"success","data":{"id":"x"}})).unwrap()["id"], "x");
        assert!(unwrap_envelope(json!({"status":"fail","data":"RequiresVerifiedAccount"})).unwrap_err().contains("이메일"));
        assert!(unwrap_envelope(json!({"status":"error","data":{"type":"Auth","message":"bad"}})).unwrap_err().contains("bad"));
    }

    // 실제 playit 시험 (열쇠가 필요하다, 화면에 열쇠는 찍지 않는다):
    //   MYLAUNCHER_USER_DATA=임시폴더 PLAYIT_TEST_KEY=열쇠파일 cargo test live_playit -- --ignored --nocapture
    // 받기·지문, 열쇠 DPAPI 저장·읽기, playitd를 --secret으로 켜기, 터널 만들기(없으면)·주소 받기를 확인한다.
    #[tokio::test]
    #[ignore]
    async fn live_playit_tunnel() {
        assert!(std::env::var_os("MYLAUNCHER_USER_DATA").is_some(), "MYLAUNCHER_USER_DATA를 임시 폴더로 정해 주세요");
        let key = std::fs::read_to_string(std::env::var("PLAYIT_TEST_KEY").expect("PLAYIT_TEST_KEY")).unwrap().trim().to_string();
        assert!(secret_ok(&key));
        ensure_tools(&CancellationToken::new(), &|l| println!("{l}")).await.unwrap();
        println!("받기·지문 확인 끝");
        save_secret(&key).unwrap();
        assert_eq!(load_secret().as_deref(), Some(key.as_str()));
        println!("열쇠 저장·읽기(DPAPI) 확인 끝");
        let pipe = r"\\.\pipe\mylauncher-playit-test";
        let mut child = tokio::process::Command::new(tool_path(&DAEMON))
            .arg("--secret")
            .arg(&key)
            .arg("--socket-path")
            .arg(pipe)
            .arg("--log-path")
            .arg(data_dir().join("test.log"))
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_secs(8)).await;
        let st = std::process::Command::new(tool_path(&CLI)).args(["--socket-path", pipe, "status"]).output().unwrap();
        let st = String::from_utf8_lossy(&st.stdout);
        assert!(st.contains("Secret configured: true") && st.contains("Phase: running"), "{st}");
        println!("playitd --secret 켜기 확인 끝");
        ensure_tunnel(&key, 25565).await.unwrap();
        let mut addr = None;
        for _ in 0..30 {
            let rd = api(&key, "/v1/agents/rundata", json!({})).await.unwrap();
            if let Some((Some(a), None)) = find_tunnel(&rd, 25565) {
                addr = Some(a);
                break;
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        println!("터널 주소: {addr:?}");
        let _ = child.kill().await;
        assert!(addr.is_some());
    }

    #[test]
    fn unused_tunnels_are_only_ours_and_not_in_use() {
        let t = |id: &str, name: &str, port: u16, off: Value| json!({ "id": id, "name": name, "tunnel_type": "minecraft-java", "agent_config": { "fields": [{ "name": "local_port", "value": port.to_string() }] }, "disabled_reason": off });
        let rd = json!({ "tunnels": [
            t("a1", "MyLauncher 25565", 25565, Value::Null), // 쓰는 중
            t("a2", "MyLauncher 25566", 25566, Value::Null), // 안 씀
            t("a3", "MyLauncher 25567", 25567, json!("x")),  // 이미 꺼짐
            t("a4", "내가 만든 것", 25568, Value::Null),      // 사용자가 만든 것
            t("../x", "MyLauncher 25569", 25569, Value::Null), // 이상한 번호
        ] });
        assert_eq!(unused_tunnels(&rd, &[25565], None), vec![("a2".to_string(), 25566)]);
        assert_eq!(unused_tunnels(&rd, &[25565, 25566], Some(25568)), vec![("a4".to_string(), 25568)]); // 방금 닫은 포트
        assert!(unused_tunnels(&rd, &[25565, 25566], Some(25566)).is_empty()); // 닫았다가 바로 다시 연 포트
        assert!(unused_tunnels(&json!({}), &[], None).is_empty());
        assert_eq!(tunnel_id(&rd, 25567).as_deref(), Some("a3"));
    }

    #[test]
    fn tunnel_lookup() {
        // 실제 /v1/agents/rundata 응답 모양 (2026-12 확인)
        let rd = json!({"agent_id":"ef18153d-e706-44b8-b47c-75c91792b3b6","tunnels":[{"id":"2598dbaa-3583-430c-a11c-b98097d1e675","name":"MyLauncher test","display_address":"mcgraw-slick.tun.ply.gg","port_type":"tcp","port_count":1,"tunnel_type":"minecraft-java","agent_config":{"fields":[{"name":"local_ip","value":"127.0.0.1"},{"name":"local_port","value":"25565"}]},"disabled_reason":null}],"pending":[]});
        assert_eq!(find_tunnel(&rd, 25565), Some((Some("mcgraw-slick.tun.ply.gg".into()), None)));
        assert_eq!(find_tunnel(&rd, 25566), None);
        let mut off = rd.clone();
        off["tunnels"][0]["disabled_reason"] = json!("Banned");
        assert_eq!(find_tunnel(&off, 25565), Some((Some("mcgraw-slick.tun.ply.gg".into()), Some("Banned".into()))));
    }
}
