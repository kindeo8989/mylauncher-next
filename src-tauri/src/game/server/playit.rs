// 어디서나 접속(playit.gg 터널): 공유기 설정 없이 밖의 친구가 "xxx.tun.ply.gg" 주소로 내 서버에 들어온다.
// playit 공식 프로그램(v2.1.0, BSD-2)을 GitHub 릴리스에서 받아(sha256·크기 확인) 런처 전용으로 따로 켠다 (설치·서비스 등록 안 함).
//   연결: playit CLI `claim generate` → 브라우저에서 https://playit.gg/claim/<코드> 승인 → `claim exchange`가 비밀 열쇠를 준다.
//         열쇠는 윈도우 암호화(DPAPI)로 잠가 <데이터 폴더>/playit/secret.bin 에만 둔다. 로그·화면·이벤트에 넣지 않는다.
//   켜기: 서버를 켤 때(서버 설정 playit이 켜진 것만) playitd를 하나 켜고(--secret, 런처 전용 통신 이름),
//         api.playit.gg에 이 서버 포트용 마인크래프트 터널이 없으면 만든다(127.0.0.1:포트). 터널의 display_address가 친구 주소.
//   끄기: playit을 쓰는 서버가 모두 꺼지면 playitd도 끈다. 터널은 지우지 않고 남겨 두어 다음에도 같은 주소를 쓴다.
//         다른 서버가 아직 playit을 쓰면 playitd가 계속 도므로, 안 쓰는 포트의 터널은 사이트에서 "꺼짐"으로 바꾼다(열 때 다시 켠다).
//         런처가 강제로 꺼져도 playitd가 남지 않게 윈도우 작업 개체(Job)에 넣어 둔다 (런처가 끝나면 윈도우가 함께 끝낸다).
// 잠금 차례: DAEMON_LOCK(playitd 켜고 끄기)과 TUNNEL_LOCK(사이트의 터널 켜고 끄기)은 함께 잡지 않는다.
//   둘 중 하나를 잡은 채로 OPEN·DAEMON_STOP을 잠깐 잡는 것은 된다(거꾸로는 안 됨). OPEN·DAEMON_STOP은 서로 겹쳐 잡지 않고, 잡은 채로 기다리지(await) 않는다.
// 이벤트: server:playit {id, status} (서버마다) · server:playit-link {linked, linking, error?}
use super::upnp::Status;
use crate::core::system::HiddenWindow;
use crate::core::{dpapi, http, paths};
use crate::game::control;
use crate::game::download::{self, DlFile};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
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
const NOT_LINKED: &str = "playit이 연결되어 있지 않아요. 서버 설정에서 [playit 연결하기]를 눌러 주세요.";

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
    let ports = || OPEN.lock().unwrap().values().map(|e| e.port).collect::<Vec<_>>();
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
// 사이트에 묻는 사이에 playit을 껐을 수 있어서, 켜거나 만들기 바로 전에 아직 쓰는지(wanted) 본다.
// 본 뒤에 끄면: 닫는 쪽이 TUNNEL_LOCK을 기다렸다가 다시 끄거나(disable_unused) playitd를 끈다.
async fn ensure_tunnel(secret: &str, port: u16, wanted: &(dyn Fn() -> bool + Sync)) -> Result<bool, String> {
    let check = || wanted().then_some(()).ok_or_else(|| control::CANCELLED.to_string());
    let _g = TUNNEL_LOCK.lock().await;
    let rd = api(secret, "/v1/agents/rundata", json!({})).await?;
    if rd["permissions"]["account_status"] == "email-not-verified" {
        return Err(fail_text(&json!("RequiresVerifiedAccount")));
    }
    if let Some((_, disabled)) = find_tunnel(&rd, port) {
        let id = tunnel_id(&rd, port);
        return Ok(match id {
            Some(id) if disabled.is_some() => {
                check()?;
                enable_tunnel(secret, &id, true).await.is_ok() // 켜지 못하면 부른 쪽이 막힌 이유를 알린다
            }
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
            check()?;
            return enable_tunnel(secret, id, true).await.map(|_| true);
        }
    }
    let body = json!({
        "name": name, "tunnel_type": "minecraft-java", "port_type": "tcp", "port_count": 1,
        "origin": { "type": "agent", "data": { "agent_id": agent_id, "local_ip": "127.0.0.1", "local_port": port } },
        "enabled": true, "alloc": null, "firewall_id": null, "proxy_protocol": null
    });
    check()?;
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
    let in_use = || json!({ "ok": false, "error": "playit을 쓰는 서버가 켜져 있어요. 먼저 꺼 주세요." });
    if !OPEN.lock().unwrap().is_empty() {
        return in_use(); // 여는 중이면 DAEMON_LOCK을 오래 기다릴 수 있어서 먼저 본다
    }
    let r = {
        // 열쇠를 지울 때까지 잡는다: 그 사이 여는 서버는 기다렸다가 열쇠가 없는 것을 본다
        let _g = DAEMON_LOCK.lock().await;
        if !OPEN.lock().unwrap().is_empty() {
            return in_use();
        }
        stop_locked().await;
        std::fs::remove_file(secret_file())
    };
    emit_link(app, None);
    match r {
        Ok(()) => json!({ "ok": true }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": format!("지우지 못했어요. ({e})") }),
    }
}

// ---- playitd 켜기·끄기, 서버마다 상태 ----

// playit을 쓰려고 켜진 서버 하나
struct Entry {
    port: u16,
    status: Status,
    // 이 열기의 표. 닫거나 다시 열 때 OPEN을 잡은 채로 취소한다 → 취소되지 않은 표를 가진 일만 지금 것이다 (같은 서버·같은 포트로 다시 열어도 구분된다)
    task: CancellationToken,
}
type Opens = HashMap<String, Entry>;

static OPEN: LazyLock<Mutex<Opens>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DAEMON_STOP: Mutex<Option<CancellationToken>> = Mutex::new(None);
static DAEMON_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

// 열기 시작. 이미 같은 포트로 여는 중이거나 열려 있으면 None.
fn begin(open: &mut Opens, id: &str, port: u16) -> Option<CancellationToken> {
    if open.get(id).is_some_and(|e| e.port == port && e.status.state != "failed") {
        return None;
    }
    end(open, id);
    let task = CancellationToken::new();
    let status = Status { state: "opening", address: None, message: "playit 터널을 준비하는 중…".into() };
    open.insert(id.to_string(), Entry { port, status, task: task.clone() });
    Some(task)
}

// 목록에서 빼고 하던 일을 취소한다. 상태도 함께 없어진다. 열려 있었으면 그 포트.
fn end(open: &mut Opens, id: &str) -> Option<u16> {
    let e = open.remove(id)?;
    e.task.cancel();
    Some(e.port)
}

// 결과를 적는다. 그 사이 닫았거나 다시 열었으면 적지 않고 거짓.
fn finish(open: &mut Opens, id: &str, task: &CancellationToken, status: Status) -> bool {
    match open.get_mut(id) {
        Some(e) if !task.is_cancelled() => e.status = status,
        _ => return false,
    }
    true
}

// 저장된 설정에서 꺼졌는데 목록에 남아 있으면 뺀다 (지금 것만). 잡은 채로 설정을 다시 봐서, 막 다시 켠 것을 빼지 않는다.
fn end_if_off(open: &mut Opens, id: &str, task: &CancellationToken, setting_on: impl FnOnce() -> bool) -> Option<u16> {
    if task.is_cancelled() || setting_on() {
        return None;
    }
    end(open, id)
}

fn setting_on(id: &str) -> bool {
    super::model::read(id).is_none_or(|s| s.playit) // 잠깐 못 읽은 것은 끈 것으로 보지 않는다 (지울 때는 server_delete가 닫는다)
}

pub fn status_of(id: &str) -> Option<Status> {
    OPEN.lock().unwrap().get(id).map(|e| e.status.clone())
}

// 지금 상태를 화면에 알린다. 한 번에 하나씩 읽고 보내서, 마지막에 간 것이 늘 지금 상태다.
fn emit_status(app: &AppHandle, id: &str) {
    static EMIT: Mutex<()> = Mutex::new(());
    let _g = EMIT.lock().unwrap();
    let _ = app.emit("server:playit", json!({ "id": id, "status": status_of(id) }));
}

// 닫히면(런처가 강제로 꺼져도 윈도우가 닫는다) 안의 프로그램을 모두 끝내는 작업 개체. 이름·보안 속성이 없어서 다른 프로그램이 물려받지 못한다.
fn new_job() -> std::io::Result<OwnedHandle> {
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(h); // 아래에서 실패하면 저절로 닫힌다
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(h, JobObjectExtendedLimitInformation, (&raw const info).cast(), std::mem::size_of_val(&info) as u32) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(job)
    }
}

fn put_in_job(job: &OwnedHandle, process: RawHandle) -> std::io::Result<()> {
    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

// playitd만 넣는다. static이라 런처가 끝날 때까지 닫히지 않는다.
static JOB: LazyLock<Result<OwnedHandle, String>> = LazyLock::new(|| new_job().map_err(|e| e.to_string()));

fn daemon_running() -> bool {
    DAEMON_STOP.lock().unwrap().as_ref().is_some_and(|t| !t.is_cancelled())
}

// playitd가 꺼져 있으면 켠다. task: 닫으면 받기를 멈춘다. wanted: 켜기 바로 전에 아직 쓰는지 본다.
async fn ensure_daemon(app: &AppHandle, id: &str, task: &CancellationToken, wanted: &(dyn Fn() -> bool + Sync)) -> Result<(), String> {
    let _g = DAEMON_LOCK.lock().await;
    if daemon_running() {
        return Ok(()); // OPEN에 있는 동안은 닫는 쪽이 끄지 않는다 (stop_if_unused)
    }
    ensure_tools(task, &|_| {}).await?;
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    let _held = hold_tool(&DAEMON)?; // 뜬 뒤에는 윈도우가 실행 중인 파일을 잠근다
    let secret = load_secret().ok_or(NOT_LINKED)?; // 기다리는 사이 연결을 끊었을 수 있어서 여기서 읽는다
    if !wanted() {
        return Err(control::CANCELLED.into());
    }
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
    let in_job = match (&*JOB, child.raw_handle()) {
        (Ok(job), Some(p)) => put_in_job(job, p).map_err(|e| e.to_string()),
        (Err(e), _) => Err(e.clone()),
        (_, None) => Ok(()), // 벌써 끝났다
    };
    if let Err(e) = in_job {
        super::run::launcher_line(app, id, &format!("알림: 런처가 강제로 꺼지면 playit이 켜진 채로 남을 수 있어요. ({e})"));
    }
    let stop = CancellationToken::new();
    *DAEMON_STOP.lock().unwrap() = Some(stop.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::select! {
            biased; // 일부러 끈 것을 스스로 꺼진 것으로 보지 않게
            _ = stop.cancelled() => { let _ = child.kill().await; }
            _ = child.wait() => {
                // 스스로 꺼졌다: 쓰던 서버들에 알린다
                stop.cancel();
                let ids: Vec<String> = OPEN.lock().unwrap().iter_mut().map(|(id, e)| {
                    e.status = Status { state: "failed", address: None, message: DAEMON_DIED.into() };
                    id.clone()
                }).collect();
                for id in ids {
                    super::run::launcher_line(&app, &id, "playit이 꺼졌어요. 서버를 다시 켜면 다시 연결해요.");
                    emit_status(&app, &id);
                }
            }
        }
    });
    Ok(())
}

const DAEMON_DIED: &str = "playit이 꺼졌어요. 서버를 다시 켜 주세요.";

// DAEMON_LOCK을 잡고 부른다
async fn stop_locked() {
    if let Some(t) = DAEMON_STOP.lock().unwrap().take() {
        t.cancel();
    }
    tokio::time::sleep(Duration::from_millis(300)).await; // 프로세스가 끝날 틈
}

async fn stop_daemon() {
    let _g = DAEMON_LOCK.lock().await;
    stop_locked().await;
}

// 쓰는 서버가 없을 때만 끄고 참. 잠금을 기다리는 사이 다른 서버가 열었으면 그대로 두고 거짓.
// 여는 쪽은 OPEN에 먼저 넣고 DAEMON_LOCK을 잡으므로, 여기서 비어 있으면 아직 아무도 이 playitd를 쓰기로 하지 않았다 (뒤에 오면 새로 켠다).
async fn stop_if_unused() -> bool {
    let _g = DAEMON_LOCK.lock().await;
    if !OPEN.lock().unwrap().is_empty() {
        return false;
    }
    stop_locked().await;
    true
}

// 서버가 켜질 때 부른다. 뒤에서 playitd·터널을 준비하고 결과는 이벤트·콘솔 줄로 알린다.
pub fn open(app: &AppHandle, id: &str, port: u16) {
    let started = begin(&mut OPEN.lock().unwrap(), id, port);
    let Some(task) = started else { return };
    emit_status(app, id);
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        while !gave_up(&app, &id, &task).await {
            let (line, status) = match connect(&app, &id, port, &task).await {
                Err(e) if e == control::CANCELLED => continue, // 위에서 정리하고 끝낸다 (그 사이 설정을 다시 켰으면 다시 연다)
                Ok(addr) => (format!("playit으로 열었어요. 밖의 친구 주소: {addr}"), Status { state: "open", address: Some(addr), message: "playit으로 열었어요.".into() }),
                Err(e) => (format!("playit 연결 실패: {e}"), Status { state: "failed", address: None, message: e }),
            };
            if gave_up(&app, &id, &task).await {
                return;
            }
            let saved = finish(&mut OPEN.lock().unwrap(), &id, &task, status);
            if saved {
                super::run::launcher_line(&app, &id, &line);
                emit_status(&app, &id);
            }
            return;
        }
    });
}

// 이 열기를 그만둬야 하면 참: 닫았거나, 다시 열었거나, 저장된 설정에서 껐다. 설정만 꺼져 있으면 close처럼 정리한다.
async fn gave_up(app: &AppHandle, id: &str, task: &CancellationToken) -> bool {
    if !task.is_cancelled() && !setting_on(id) {
        let removed = end_if_off(&mut OPEN.lock().unwrap(), id, task, || setting_on(id));
        if let Some(port) = removed {
            emit_status(app, id);
            after_end(app, id, port).await;
        }
    }
    task.is_cancelled()
}

// playitd와 터널을 준비하고 친구 주소를 받는다. 그 사이 쓰지 않게 되면 CANCELLED.
async fn connect(app: &AppHandle, id: &str, port: u16, task: &CancellationToken) -> Result<String, String> {
    let wanted = || !task.is_cancelled() && setting_on(id);
    let secret = load_secret().ok_or(NOT_LINKED)?;
    // playitd를 켜기 전에: 꺼 둔 서버의 옛 터널이 같이 열리지 않게 한다. 안 되어도 이 서버는 연다.
    if let Err(e) = disable_unused(&secret, None).await {
        if !wanted() {
            return Err(control::CANCELLED.into());
        }
        super::run::launcher_line(app, id, &format!("알림: 안 쓰는 playit 터널이 있는지 확인하지 못했어요. playit을 끈 다른 서버도 예전 주소로 들어올 수 있어요. ({e})"));
    }
    ensure_daemon(app, id, task, &wanted).await?;
    let turned_on = ensure_tunnel(&secret, port, &wanted).await?;
    let until = tokio::time::Instant::now() + ADDRESS_WAIT;
    loop {
        if !wanted() {
            return Err(control::CANCELLED.into());
        }
        let rd = api(&secret, "/v1/agents/rundata", json!({})).await?;
        if !daemon_running() {
            return Err(DAEMON_DIED.into()); // 사이트에는 터널이 있어도 이어 줄 프로그램이 없다
        }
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

// 서버가 꺼질 때·설정에서 끌 때. playit을 쓰는 서버가 더 없으면 playitd도 끄고, 있으면 이 서버의 터널만 뒤에서 끈다.
pub async fn close(app: &AppHandle, id: &str) {
    let removed = end(&mut OPEN.lock().unwrap(), id);
    if let Some(port) = removed {
        emit_status(app, id);
        after_end(app, id, port).await;
    }
}

// OPEN에서 뺀 뒤의 정리
async fn after_end(app: &AppHandle, id: &str, port: u16) {
    let last = OPEN.lock().unwrap().is_empty();
    if last && stop_if_unused().await {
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

    fn done(state: &'static str) -> Status {
        Status { state, address: None, message: String::new() }
    }

    #[test]
    fn closed_or_reopened_task_changes_nothing() {
        let mut o = Opens::new();
        let t1 = begin(&mut o, "a", 1).unwrap();
        assert!(begin(&mut o, "a", 1).is_none() && !t1.is_cancelled());
        // 닫은 뒤에는 결과를 적지 않는다
        assert_eq!(end(&mut o, "a"), Some(1));
        assert!(!finish(&mut o, "a", &t1, done("open")) && o.is_empty());
        // 같은 포트로 다시 열면 옛 일은 새 것을 건드리지 못한다
        let t2 = begin(&mut o, "a", 1).unwrap();
        assert!(!finish(&mut o, "a", &t1, done("failed")));
        assert_eq!(end_if_off(&mut o, "a", &t1, || false), None);
        assert_eq!(o["a"].status.state, "opening");
        assert!(finish(&mut o, "a", &t2, done("open")));
        assert_eq!(o["a"].status.state, "open");
        // 포트가 바뀌었거나 실패했으면 새로 연다
        let t3 = begin(&mut o, "a", 2).unwrap();
        assert!(t2.is_cancelled() && finish(&mut o, "a", &t3, done("failed")));
        assert!(begin(&mut o, "a", 2).is_some() && t3.is_cancelled());
    }

    #[test]
    fn setting_off_removes_entry() {
        let mut o = Opens::new();
        let t = begin(&mut o, "a", 1).unwrap();
        assert_eq!(end_if_off(&mut o, "a", &t, || true), None); // 그 사이 다시 켰다
        assert!(!t.is_cancelled());
        assert_eq!(end_if_off(&mut o, "a", &t, || false), Some(1));
        assert!(t.is_cancelled() && begin(&mut o, "a", 1).is_some()); // 다음에 열 수 있다
    }

    // 전역 OPEN·DAEMON_STOP을 쓰는 시험은 이것 하나뿐이다 (진짜 playitd 대신 표만 넣는다)
    #[tokio::test]
    async fn daemon_stops_only_when_unused() {
        let daemon = CancellationToken::new();
        *DAEMON_STOP.lock().unwrap() = Some(daemon.clone());
        // 마지막 서버를 닫고 잠금을 기다리는 사이 다른 서버가 열었다
        let g = DAEMON_LOCK.lock().await;
        let waiting = tokio::spawn(stop_if_unused());
        tokio::time::sleep(Duration::from_millis(50)).await;
        begin(&mut OPEN.lock().unwrap(), "b", 1).unwrap();
        drop(g);
        assert!(!waiting.await.unwrap() && !daemon.is_cancelled() && daemon_running());
        // 정말 아무도 안 쓰면 끈다
        end(&mut OPEN.lock().unwrap(), "b");
        assert!(stop_if_unused().await && daemon.is_cancelled() && !daemon_running());
        // 연결 끊기·모두 닫기는 쓰는 서버가 있어도 끈다
        let daemon = CancellationToken::new();
        *DAEMON_STOP.lock().unwrap() = Some(daemon.clone());
        begin(&mut OPEN.lock().unwrap(), "b", 1).unwrap();
        stop_daemon().await;
        assert!(daemon.is_cancelled());
        end(&mut OPEN.lock().unwrap(), "b");
    }

    #[test]
    fn closing_job_kills_child() {
        use windows_sys::Win32::Foundation::{GetHandleInformation, HANDLE_FLAG_INHERIT};
        let job = new_job().unwrap();
        let mut flags = 0;
        assert!(unsafe { GetHandleInformation(job.as_raw_handle(), &mut flags) } != 0 && flags & HANDLE_FLAG_INHERIT == 0);
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags_hidden().spawn().unwrap();
        put_in_job(&job, child.as_raw_handle()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none());
        drop(job);
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() > until {
                let _ = child.kill();
                panic!("작업 개체를 닫아도 안 꺼졌다");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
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
        ensure_tunnel(&key, 25565, &|| true).await.unwrap();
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
