// 서버 켜기·멈추기·콘솔. 게임 상태(game/state.rs의 GameState)와 따로 둔다: 서버를 켠 채로 게임을 켜서 내 서버에 들어갈 수 있다.
// 서버 여러 개를 동시에 켤 수 있다 (같은 포트는 거부). 켜진 서버 목록은 RUNNING에 있다.
use super::model::{self, Launch, ServerInfo};
use crate::core::system::HiddenWindow;
use crate::game::alive::{self, Kind, ProcHandle};
use crate::game::{control, install as client_install, java, settings};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const MAX_LOG_LINES: usize = 5000;
const MAX_COMMAND_LEN: usize = 256;
const STOP_WAIT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Starting, // 준비 중(받기·Java 확인)이거나 켜지는 중
    Running,  // "Done" 줄이 나왔다
    Stopping,
}

pub struct RunningServer {
    name: String,
    port: u16,
    max_ram: i64,
    state: State,
    players: Vec<String>,
    started: Instant,
    has_child: bool,
    pid: u32,
    cmd_tx: mpsc::UnboundedSender<String>,
    kill: CancellationToken,
    found: Option<Arc<ProcHandle>>, // 런처가 꺼졌다 켜진 뒤 다시 찾은 서버: 콘솔 입력·지난 로그를 잃었고, 프로세스 열쇠로만 기다리고 끈다
}

static RUNNING: LazyLock<Mutex<HashMap<String, RunningServer>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
// 서버마다 마지막 로그(꺼진 뒤에도 화면을 다시 열면 보이게). 다음에 켤 때 비운다.
static LOGS: LazyLock<Mutex<HashMap<String, VecDeque<String>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
// 받는 중인 서버 (id → 취소 열쇠). 서버 받기는 한 번에 하나씩 줄 세운다.
static INSTALLS: LazyLock<Mutex<HashMap<String, CancellationToken>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static INSTALL_QUEUE: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));
static ASKING_CLOSE: AtomicBool = AtomicBool::new(false);
// 다시 켜기를 기다리는 서버 (id → (번호, 취소 열쇠)). 튕긴 뒤 5초·모드를 끈 뒤 2초 동안 여기 있다.
// 화면에는 "starting"으로 보이고([멈추기]가 보인다) state_of도 켜져 있는 것으로 센다. 번호는 "내가 올린 기다림표인지" 가리는 데 쓴다.
static PENDING: LazyLock<Mutex<HashMap<String, (u64, CancellationToken)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static PENDING_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
// 월드 작업(백업·지우기·바꾸기 …) 중인 서버. 이동 중에는 켜지지 않는다. 잠그는 차례: RUNNING → INSTALLS → WORLD_OPS → game의 STATE (PENDING은 RUNNING 다음)
static WORLD_OPS: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(|| Mutex::new(Default::default()));
pub const WORLD_BUSY: &str = "이 서버의 월드를 다루는 중이에요. 끝난 뒤에 켤 수 있어요.";
pub const EDIT_BUSY: &str = "이 서버의 모드나 파일을 받거나 바꾸는 중이에요. 끝난 뒤에 다시 해 주세요.";

// 서버의 월드·폴더를 바꾸는 동안 들고 있는 열쇠. 놓으면(오류로 끝나도) 자동으로 풀린다.
#[derive(Debug)]
pub struct WorldOp(String);

impl Drop for WorldOp {
    fn drop(&mut self) {
        WORLD_OPS.lock().unwrap_or_else(|p| p.into_inner()).remove(&self.0);
    }
}

// 서버가 꺼져 있고 받는 중도 아닐 때만 잡는다. 켜기(start)가 RUNNING 잠금 안에서 같은 목록을 보므로 사이에 끼어들 틈이 없다.
pub fn begin_world_op(id: &str) -> Result<WorldOp, String> {
    let map = RUNNING.lock().unwrap();
    if map.contains_key(id) || PENDING.lock().unwrap().contains_key(id) {
        return Err("서버가 켜져 있어요. 서버를 끈 뒤에 할 수 있어요.".into());
    }
    let installs = INSTALLS.lock().unwrap();
    if installs.contains_key(id) {
        return Err("서버 파일을 받는 중이에요.".into());
    }
    if editing(id) {
        return Err(EDIT_BUSY.into());
    }
    if !WORLD_OPS.lock().unwrap().insert(id.to_string()) {
        return Err("이 서버의 월드 작업이 이미 진행 중이에요. 끝난 뒤에 다시 해 주세요.".into());
    }
    Ok(WorldOp(id.to_string()))
}

pub fn world_op_active(id: &str) -> bool {
    WORLD_OPS.lock().unwrap().contains(id)
}

// 서버의 모드·팩을 받거나 바꾸는 동안 잡는다 (여러 명령이 같이 잡아도 된다). 그동안 켜기·친구가 켜기·서버 파일 받기·월드 작업을 막는다.
// 검사와 잡기를 모두 잠근 채로 해서, 같은 잠금 안에서 editing()을 보는 쪽(reserve·install_now_pre·begin_world_op)과 사이에 틈이 없다.
pub fn begin_edit(id: &str) -> Result<crate::game::InstanceLock, String> {
    let map = RUNNING.lock().unwrap();
    if map.contains_key(id) || PENDING.lock().unwrap().contains_key(id) {
        return Err("서버가 켜져 있어요. 서버를 끈 뒤에 바꿀 수 있어요.".into());
    }
    let installs = INSTALLS.lock().unwrap();
    if installs.contains_key(id) {
        return Err("서버 파일을 받는 중이에요.".into());
    }
    let ops = WORLD_OPS.lock().unwrap();
    if ops.contains(id) {
        return Err("서버의 월드를 다루는 중이에요. 끝난 뒤에 바꿀 수 있어요.".into());
    }
    crate::game::lock_server(edit_key(id)).ok_or_else(|| model::MOVING.into())
}

fn edit_key(id: &str) -> String {
    format!("{}{id}", super::content::PREFIX)
}

pub fn editing(id: &str) -> bool {
    crate::game::edit_locked(&edit_key(id))
}

// ---- 로그 줄 읽기: 상태를 알아낸다 ----

#[derive(Debug, PartialEq)]
pub enum LogEvent {
    Done,
    Joined(String),
    Left(String),
    Stopping,
}

pub fn parse_log(line: &str) -> Option<LogEvent> {
    // 서버 로그는 "[12:00:00] [Server thread/INFO]: 내용" 모양이다 (앞에 "> "가 붙기도 한다). 앞 머리표 뒤의 내용만 본다.
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || c == '>');
    let header = line.split_once("]: ");
    let body = header.map(|(_, b)| b).unwrap_or(line);
    if body.starts_with("Done (") && body.contains("For help, type") {
        return Some(LogEvent::Done);
    }
    // 나머지는 진짜 머리표가 있는 줄만 믿는다: 옛 서버는 로그인 이름에 든 줄바꿈을 그대로 적어서("\nStopping server") 손님이 가짜 줄을 만들 수 있고,
    // 1.6.4 이하는 "2013-12-01 12:00:00 [INFO] <이름> 채팅" 모양이라 채팅에 적은 "]: "가 머리표 끝처럼 보인다
    if header.is_none() || !line.starts_with('[') {
        return None;
    }
    if body.starts_with("Stopping the server") || body.starts_with("Stopping server") {
        return Some(LogEvent::Stopping);
    }
    let name = crate::re!(r"^([A-Za-z0-9_]{3,16}) (joined|left) the game$").captures(body)?;
    Some(if &name[2] == "joined" { LogEvent::Joined(name[1].to_string()) } else { LogEvent::Left(name[1].to_string()) })
}

// 콘솔에 보낼 한 줄 다듬기: 줄바꿈·제어 글자를 없애고 길이를 줄인다. 비면 None.
pub fn clean_command(text: &str) -> Option<String> {
    let c: String = text.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(MAX_COMMAND_LEN).collect();
    (!c.is_empty()).then_some(c)
}

// ---- 이벤트·로그 ----

fn emit_state(app: &AppHandle, id: &str) {
    let payload = match state_of(id) {
        Some((state, players)) => json!({ "id": id, "state": state, "players": players }),
        None => json!({ "id": id, "state": "stopped", "players": [] }),
    };
    let _ = app.emit("server:state", payload);
}

fn push_log(app: &AppHandle, id: &str, line: &str) {
    {
        let mut logs = LOGS.lock().unwrap();
        let buf = logs.entry(id.to_string()).or_default();
        buf.push_back(line.to_string());
        while buf.len() > MAX_LOG_LINES {
            buf.pop_front();
        }
    }
    let _ = app.emit("server:log", json!({ "id": id, "line": line }));
}

pub(super) fn launcher_line(app: &AppHandle, id: &str, text: &str) {
    push_log(app, id, &format!("[런처] {text}"));
}

// Paper 계열은 콘솔 줄에 색깔 제어 글자(ESC[…m)를 넣는다. 화면에 깨져 보이지 않게, 줄을 읽기 전에 뺀다.
pub fn strip_ansi(line: &str) -> std::borrow::Cow<'_, str> {
    if !line.contains('') {
        return line.into();
    }
    crate::re!(r"\x1b\[[0-9;?]*[ -/]*[@-~]").replace_all(line, "")
}

fn handle_line(app: &AppHandle, id: &str, line: &str) {
    let line = &*strip_ansi(line);
    push_log(app, id, line);
    let Some(ev) = parse_log(line) else { return };
    let changed = {
        let mut map = RUNNING.lock().unwrap();
        let Some(s) = map.get_mut(id) else { return };
        match ev {
            LogEvent::Done => {
                if s.state == State::Starting {
                    s.state = State::Running;
                    true
                } else {
                    false
                }
            }
            LogEvent::Stopping => {
                s.state = State::Stopping;
                true
            }
            LogEvent::Joined(n) => {
                if !s.players.contains(&n) {
                    s.players.push(n);
                }
                true
            }
            LogEvent::Left(n) => {
                s.players.retain(|p| *p != n);
                true
            }
        }
    };
    if changed {
        emit_state(app, id);
    }
}

// ---- 받기 ----

fn install_event(app: &AppHandle, id: &str, line: &str) {
    let _ = app.emit("server:install", json!({ "id": id, "line": line }));
}

pub fn is_installing(id: &str) -> bool {
    INSTALLS.lock().unwrap().contains_key(id)
}

// 서버 파일 받기 (한 번에 하나씩 줄 선다). 끝나면 최신 정보를 돌려준다.
pub async fn install_now(app: &AppHandle, id: &str, cancel: CancellationToken) -> Result<ServerInfo, String> {
    install_now_pre(app, id, cancel, None).await
}

// 서버 파일을 받기 전에 할 일(모드팩의 모드·설정 받기)이 있으면 pre로 준다. 같은 줄·같은 취소를 쓴다.
pub type PreStep = Box<dyn for<'a> FnOnce(CancellationToken, &'a (dyn Fn(&str) + Sync)) -> futures_util::future::BoxFuture<'a, Result<(), String>> + Send>;

// 서버 파일을 받기 전의 모드팩 단계. 설치·켜기·다시 받기·친구가 켜기가 모두 install_now_pre를 지나므로 여기서 지킨다.
// - 처음 만들 때는 given(방금 받은 모드팩으로 하는 단계)을 쓴다.
// - server.json에 "모드팩 단계 안 끝남"(packPending)이 있고 given이 없으면(다시 받기·켜기·런처를 껐다 켠 뒤) redo로 같은 단계를 다시 한다. 단계 안에서 설정 정리도 늘 다시 한다.
// - 단계가 끝까지 성공한 뒤에만 표시를 지워 저장한다. 실패·취소면 표시가 남고, 모드팩 단계를 만들 수 없으면(옛 정보가 이상함) 일반 설치로 넘어가지 않고 오류를 낸다.
pub async fn pack_gate(
    info: &mut ServerInfo,
    cancel: CancellationToken,
    given: Option<PreStep>,
    redo: &(dyn Fn(&str, &model::PackPending) -> Result<PreStep, String> + Sync),
    log: &(dyn Fn(&str) + Sync),
) -> Result<(), String> {
    let pre = match (given, info.pack_pending.as_ref()) {
        (Some(pre), _) => pre,
        (None, Some(p)) => {
            log("모드팩 단계가 아직 끝나지 않아서 먼저 이어서 해요.");
            redo(&info.id, p)?
        }
        (None, None) => return Ok(()),
    };
    pre(cancel, log).await?;
    // 받는 동안 설정에서 바꾼 것(이름·포트·메모리)을 옛 값으로 덮어쓰지 않게 다시 읽는다
    if let Some(now) = model::read(&info.id) {
        *info = now;
    }
    if info.pack_pending.is_some() {
        let done = model::update(&info.id, |s| {
            s.pack_pending = None;
            Ok(())
        });
        *info = done.map_err(|e| format!("모드팩 단계를 마쳤지만 기록하지 못했어요. 다시 받기를 눌러 주세요. ({e})"))?;
    }
    Ok(())
}

pub async fn install_now_pre(app: &AppHandle, id: &str, cancel: CancellationToken, pre: Option<PreStep>) -> Result<ServerInfo, String> {
    {
        let mut m = INSTALLS.lock().unwrap();
        if crate::game::library_moving() {
            return Err(model::MOVING.into());
        }
        if m.contains_key(id) {
            return Err("이미 받는 중이에요.".into());
        }
        if world_op_active(id) {
            return Err("이 서버의 월드를 다루는 중이에요. 끝난 뒤에 받을 수 있어요.".into());
        }
        if editing(id) {
            return Err(EDIT_BUSY.into()); // begin_edit도 이 INSTALLS 잠금 안에서 잡는다
        }
        m.insert(id.to_string(), cancel.clone());
    }
    let result = async {
        let _turn = tokio::select! { _ = cancel.cancelled() => return Err(control::CANCELLED.to_string()), t = INSTALL_QUEUE.lock() => t };
        let mut info = model::read(id).ok_or("서버를 찾지 못했어요.")?;
        let (a, i) = (app.clone(), id.to_string());
        let (a2, i2) = (app.clone(), id.to_string());
        pack_gate(&mut info, cancel.clone(), pre, &super::from_pack::redo_pre, &move |l| install_event(&a2, &i2, l)).await?;
        install_event(app, id, "단계: 서버 파일 받는 중");
        super::install::install(&mut info, cancel.clone(), &move |l| install_event(&a, &i, l)).await?;
        Ok(info)
    }
    .await;
    INSTALLS.lock().unwrap().remove(id);
    result
}

pub fn cancel_install(id: &str) -> bool {
    match INSTALLS.lock().unwrap().get(id) {
        Some(t) => {
            t.cancel();
            true
        }
        None => false,
    }
}

// ---- 켜기 ----

pub fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

// 켤 때 만드는 명령줄 (java 뒤 인자들). 모두 우리가 만든다: 설치 프로그램이 만든 run.bat 등은 쓰지 않는다.
// log4shell: log4j 버전에 맞는 Log4Shell 막기 인자 (사용자 JVM 인자 뒤, -jar 앞)
pub fn command_args(info: &ServerInfo, global_jvm: &str, log4shell: super::log4shell::Defence) -> Result<Vec<String>, String> {
    let mut a = vec![format!("-Xms{}M", info.min_ram), format!("-Xmx{}M", info.max_ram)];
    let jvm = if info.jvm_args.trim().is_empty() { global_jvm } else { &info.jvm_args };
    a.extend(settings::parse_jvm_args(jvm));
    a.extend(log4shell.args());
    match info.launch.as_ref().ok_or("서버 실행 방법을 알 수 없어요. 서버 파일을 다시 받아 주세요.")? {
        Launch::Jar { jar } => {
            a.push("-jar".into());
            a.push(jar.clone());
        }
        Launch::Args { args_file } => a.push(format!("@{args_file}")),
    }
    a.push("nogui".into());
    Ok(a)
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn refuse(reason: &str, message: String) -> Value {
    json!({ "ok": false, "reason": reason, "error": message })
}

// EULA 동의 기록: 사용자가 EULA 창에서 동의했을 때만 부른다.
pub fn accept_eula(id: &str) -> Result<(), String> {
    let info = model::update(id, |s| {
        s.eula_accepted = true;
        Ok(())
    })?;
    write_eula(&info)
}

fn write_eula(info: &ServerInfo) -> Result<(), String> {
    if !info.eula_accepted {
        return Ok(()); // 동의하지 않았으면 eula.txt를 만들지 않는다
    }
    let dir = model::dir_of(&info.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::core::jsonfile::write_atomic(&dir.join("eula.txt"), b"# https://aka.ms/MinecraftEULA (accepted in MyLauncher)\neula=true\n")
}

// server.properties의 포트를 server.json과 맞춘다 (파일이 없을 때만 포트만 적어 둔다. 나머지는 서버가 채운다).
// 파일이 있는데 못 읽으면 켜기를 멈춘다 (빈 글로 보고 쓰면 다른 설정이 모두 사라진다). UTF-8이 아니어도 다른 줄의 바이트는 그대로 둔다.
fn sync_port(info: &ServerInfo) -> Result<(), String> {
    let port = info.port.to_string();
    super::props::edit_file(&model::dir_of(&info.id).join("server.properties"), |bytes| {
        if super::props::get(&String::from_utf8_lossy(bytes), "server-port").as_deref() == Some(&port) {
            return Ok(bytes.to_vec());
        }
        Ok(super::props::set_bytes(bytes, "server-port", &port))
    })
}

// 켜진 서버 목록(RUNNING)에 자리를 잡는다. 안 되면 화면에 보낼 거절. 검사와 넣기가 한 잠금 안이라 월드 작업·모드 바꾸기가 끼어들 수 없다.
fn reserve(id: &str, info: &ServerInfo) -> Result<(CancellationToken, mpsc::UnboundedReceiver<String>), Value> {
    let mut map = RUNNING.lock().unwrap();
    if crate::game::library_moving() {
        return Err(fail(model::MOVING));
    }
    if map.contains_key(id) {
        return Err(fail("이미 켜져 있어요."));
    }
    if world_op_active(id) {
        return Err(fail(WORLD_BUSY));
    }
    if editing(id) {
        return Err(fail(EDIT_BUSY));
    }
    if let Some(other) = map.values().find(|s| s.port == info.port) {
        return Err(refuse("port", format!("포트 {}을(를) '{}'이(가) 쓰고 있어요.", info.port, other.name)));
    }
    let (tx, rx) = mpsc::unbounded_channel();
    let token = CancellationToken::new();
    map.insert(
        id.to_string(),
        RunningServer {
            name: info.name.clone(),
            port: info.port,
            max_ram: info.max_ram,
            state: State::Starting,
            players: vec![],
            started: Instant::now(),
            has_child: false,
            pid: 0,
            cmd_tx: tx,
            kill: token.clone(),
            found: None,
        },
    );
    // 다시 켜기를 기다리던 중이면 그 기다림표를 이어받는다 (같은 잠금 안이라 "꺼짐"으로 보이는 틈이 없다)
    if let Some((_, t)) = PENDING.lock().unwrap().remove(id) {
        t.cancel();
    }
    Ok((token, rx))
}

pub async fn start(app: &AppHandle, id: &str) -> Value {
    let Some(info) = model::read(id) else { return fail("서버를 찾지 못했어요.") };
    if !info.eula_accepted {
        return refuse("eula", "Minecraft EULA에 동의해야 서버를 켤 수 있어요.".into());
    }
    if is_installing(id) {
        return fail("서버 파일을 받는 중이에요. 끝난 뒤 켤 수 있어요.");
    }
    if world_op_active(id) {
        return fail(WORLD_BUSY); // 자리를 잡기 전에 먼저 거절한다 (자동 다시 켜기·친구가 켜기도 여기서 막힌다)
    }
    if editing(id) {
        return fail(EDIT_BUSY);
    }
    // 자리를 잡은 뒤에 잠자는 포트를 놓는다: 여기서 거절되면 친구가 켤 수 있게 지키던 것이 그대로 남는다
    let (token, cmd_rx) = match reserve(id, &info) {
        Ok(r) => r,
        Err(e) => return e,
    };
    super::sleep::disarm(id).await;
    super::sleep::emit(app, id);
    // 사용자가 직접 켠 것이면 모드 자동 끄기 횟수를 처음부터 센다 (자동으로 다시 켠 것은 이어서 센다)
    if !AUTO_START.lock().unwrap().remove(id) {
        RECOVERS.lock().unwrap().remove(id);
    }
    LOGS.lock().unwrap().remove(id);
    emit_state(app, id);
    match launch(app, id, info, token, cmd_rx).await {
        Ok(()) => json!({ "ok": true }),
        Err(e) => {
            RUNNING.lock().unwrap().remove(id);
            launcher_line(app, id, &format!("서버를 켜지 못했어요: {e}"));
            emit_state(app, id);
            // 켜기 전에 잠자는 중이었으면 돌아간다 (런처를 끄는 중이거나 그 사이 다시 켰으면 arm이 그냥 돌아온다).
            // 이제 못 지키거나 준비하는 사이 설정에서 끈 공유기·playit은 닫는다.
            let sleeps = super::sleep::keeps_open(id);
            if sleeps {
                super::sleep::arm(app, id).await;
            }
            let now = model::read(id).filter(|_| sleeps);
            if !now.as_ref().is_some_and(|i| i.upnp) {
                super::upnp::close(app, id).await;
            }
            if !now.as_ref().is_some_and(|i| i.playit) {
                super::playit::close(app, id).await;
            }
            if e == control::CANCELLED {
                json!({ "ok": false, "canceled": true })
            } else {
                fail(e)
            }
        }
    }
}

async fn launch(app: &AppHandle, id: &str, mut info: ServerInfo, token: CancellationToken, cmd_rx: mpsc::UnboundedReceiver<String>) -> Result<(), String> {
    // 서버 파일: 아직이면 받는다
    if !info.installed || info.launch.is_none() || info.pack_pending.is_some() {
        launcher_line(app, id, "서버 파일을 받는 중...");
        info = install_now(app, id, token.clone()).await?;
    }
    let dir = model::dir_of(id);
    if let Some(l) = &info.launch {
        let rel = match l {
            Launch::Jar { jar } => jar,
            Launch::Args { args_file } => args_file,
        };
        if !dir.join(rel).is_file() {
            return Err("서버 파일이 없어요. 설정에서 서버 파일을 다시 받아 주세요.".into());
        }
    }
    // Java: 이 마인크래프트 버전에 맞는 것 (서버 설정 → 전체 설정의 버전별 칸 → 런처 전용 Java)
    let meta = crate::game::library::meta_dir();
    let log = |l: &str| {
        if !l.contains("...") || !l.contains('%') {
            launcher_line(app, id, l)
        }
    };
    let version = client_install::ensure_version_json(&meta, &info.mc_version, false, &token, &log).await?;
    let (component, need) = client_install::java_requirement(&version);
    let global = settings::load();
    let prefs = settings::JavaPrefs::new(&global, Some(info.java_path.clone()).filter(|p| !p.is_empty()));
    let choice = java::ensure_java(prefs.for_need(need).as_deref(), &component, need, false, token.clone(), &log).await?;
    if !java::java_ok(need, choice.major) {
        return Err(format!("이 서버에는 Java {need}이(가) 필요해요. (찾은 Java: {})", choice.major));
    }
    launcher_line(app, id, &format!("Java {} 확인", choice.major));
    if token.is_cancelled() {
        return Err(control::CANCELLED.into());
    }
    write_eula(&info)?;
    sync_port(&info)?;
    // 받는 동안 설정에서 포트·메모리를 바꿨을 수 있다: 목록(RUNNING)이 실제로 켜는 값을 알게 맞춘다 (접속하기가 이 값을 쓴다)
    {
        let mut map = RUNNING.lock().unwrap();
        if let Some(other) = map.iter().find(|(k, s)| k.as_str() != id && s.port == info.port) {
            return Err(format!("포트 {}을(를) '{}'이(가) 쓰고 있어요.", info.port, other.1.name));
        }
        if let Some(s) = map.get_mut(id) {
            (s.name, s.port, s.max_ram) = (info.name.clone(), info.port, info.max_ram);
        }
    }
    if !port_free(info.port) {
        return Err(format!("포트 {}을(를) 다른 프로그램이 쓰고 있어요. 서버 설정에서 포트를 바꿔 주세요.", info.port));
    }
    // Log4Shell 막기: 켤 때마다 설정 파일을 다시 쓴다. 쓰지 못하면 막지 못한 채 켜지 않는다.
    let defence = super::log4shell::defence_for_server(&version);
    super::log4shell::prepare(&dir, defence)?;
    if let Some(note) = defence.note() {
        launcher_line(app, id, note);
    }
    let args = command_args(&info, global["jvmArgs"].as_str().unwrap_or(""), defence)?;
    let mut child = tokio::process::Command::new(&choice.java)
        .args(&args)
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .creation_flags_hidden()
        .spawn()
        .map_err(|e| format!("서버를 실행하지 못했어요. ({e})"))?;
    let (stdin, stdout, stderr) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
    if let Some(s) = RUNNING.lock().unwrap().get_mut(id) {
        s.has_child = true;
        s.pid = child.id().unwrap_or(0);
    }
    // 런처가 꺼졌다 켜져도 이 서버를 알아보게 적어 둔다. 못 적어도 서버는 그대로 켠다.
    match child.id() {
        Some(pid) => {
            if let Err(e) = alive::record(Kind::Server, id, &info.name, pid, info.max_ram, None, info.port) {
                launcher_line(app, id, &format!("알림: 켜진 서버를 기록하지 못했어요 ({e}). 런처를 껐다 켜면 이 서버를 알아보지 못해요."));
            }
        }
        None => launcher_line(app, id, "알림: 서버 프로세스 번호를 알 수 없어서 런처를 껐다 켜면 이 서버를 알아보지 못해요."),
    }
    // 켠 시각만 저장한다. 준비하는 동안 설정에서 바꾼 것(이름·메모리·자동 켜기·포트·포트 자동 열기)을 덮어쓰지 않게 디스크에서 다시 읽어 그 칸만 바꾼다.
    // 실제로 켠 서버의 포트·메모리는 지금 켠 값(info)이다 (RUNNING에도 그 값이 있다). 저장된 포트는 다음에 켤 때 적용된다.
    let port = info.port;
    let saved = model::update(id, |s| {
        s.last_started = Some(chrono::Utc::now().to_rfc3339());
        Ok(())
    })
    .unwrap_or_else(|_| model::read(id).unwrap_or_else(|| info.clone()));
    let (use_upnp, use_playit) = (saved.upnp, saved.playit);
    launcher_line(app, id, &format!("서버를 켜는 중... (포트 {port})"));
    if let Some(why) = offline_warning(super::players::online_mode(id), use_upnp || use_playit) {
        launcher_line(app, id, why);
    }
    if use_upnp {
        super::upnp::open(app, id, port);
    }
    if use_playit {
        super::playit::open(app, id, port);
    }
    let (app2, id2) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(supervise(app2, id2, child, stdin, stdout, stderr, cmd_rx, token));
    Ok(())
}

// 정품 계정 확인을 꺼 둔 서버를 켤 때마다 보일 경고. opened: 런처가 공유기·playit으로 밖에 열었다
fn offline_warning(online_mode: bool, opened: bool) -> Option<&'static str> {
    match (online_mode, opened) {
        (true, _) => None,
        (false, true) => Some("경고: 정품 계정 확인(online-mode)이 꺼져 있는데 밖에서 들어올 수 있게 열었어요. 누구나 다른 사람의 이름으로 들어올 수 있어요."),
        (false, false) => Some(
            "경고: 정품 계정 확인(online-mode)이 꺼져 있어요. 같은 와이파이(공유기)에 있거나 직접 열어 둔 포트로 들어오는 사람은 누구나 다른 사람의 이름으로 들어올 수 있어요. 게임 규칙 칸의 '정품 계정만 허용'에서 켤 수 있어요.",
        ),
    }
}

// 모아 둔 바이트를 한 줄 글자로 바꾸고 비운다 (끝의 줄바꿈 제거, 깨진 글자는 대체 글자)
pub fn take_line(buf: &mut Vec<u8>) -> String {
    let s = String::from_utf8_lossy(buf).trim_end_matches(['\r', '\n']).to_string();
    buf.clear();
    s
}

// 서버 프로세스를 지켜본다: 콘솔 줄 읽기, 명령 보내기, 강제 종료, 끝났을 때 정리.
#[allow(clippy::too_many_arguments)]
async fn supervise(
    app: AppHandle,
    id: String,
    mut child: tokio::process::Child,
    mut stdin: tokio::process::ChildStdin,
    stdout: tokio::process::ChildStdout,
    stderr: tokio::process::ChildStderr,
    mut cmd_rx: mpsc::UnboundedReceiver<String>,
    kill: CancellationToken,
) {
    // 줄은 바이트로 읽고 UTF-8이 아닌 글자는 대체 글자로 바꾼다 (Fabric 서버 도구가 처음에 윈도우 기본 인코딩으로 내보낸다). 읽다가 멈추지 않게.
    let mut out = tokio::io::BufReader::new(stdout);
    let mut err = tokio::io::BufReader::new(stderr);
    let (mut out_buf, mut err_buf) = (Vec::new(), Vec::new());
    let (mut out_open, mut err_open) = (true, true);
    let started = Instant::now();
    let pid = child.id().unwrap_or(0);
    let code = loop {
        tokio::select! {
            _ = kill.cancelled() => {
                let _ = child.kill().await;
                break child.wait().await.ok().and_then(|s| s.code());
            }
            Some(cmd) = cmd_rx.recv() => {
                let _ = stdin.write_all(format!("{cmd}\n").as_bytes()).await;
                let _ = stdin.flush().await;
            }
            n = out.read_until(b'\n', &mut out_buf), if out_open => match n {
                Ok(0) | Err(_) => out_open = false,
                Ok(_) => if out_buf.ends_with(b"\n") { handle_line(&app, &id, &take_line(&mut out_buf)) },
            },
            n = err.read_until(b'\n', &mut err_buf), if err_open => match n {
                Ok(0) | Err(_) => err_open = false,
                Ok(_) => if err_buf.ends_with(b"\n") { handle_line(&app, &id, &take_line(&mut err_buf)) },
            },
            s = child.wait() => break s.ok().and_then(|s| s.code()),
        }
    };
    // 끝나기 직전에 남은 줄 (월드 저장 로그 등)
    for _ in 0..200 {
        match tokio::time::timeout(Duration::from_millis(300), out.read_until(b'\n', &mut out_buf)).await {
            Ok(Ok(n)) if n > 0 => handle_line(&app, &id, &take_line(&mut out_buf)),
            _ => break,
        }
    }
    if !out_buf.is_empty() {
        handle_line(&app, &id, &take_line(&mut out_buf));
    }
    let (was_starting, was_stopping) = {
        let m = RUNNING.lock().unwrap();
        (m.get(&id).map(|s| s.state == State::Starting), m.get(&id).is_some_and(|s| s.state == State::Stopping))
    };
    // 다시 켤 수 있는 꺼짐이면, 목록에서 빼기 전에 기다림표부터 올린다 (그 사이 "꺼짐"으로 보이지 않고 [멈추기]로 취소할 수 있다)
    let retry_possible =
        !was_stopping && !kill.is_cancelled() && !super::sleep::is_closing() && (was_starting == Some(true) || (was_starting == Some(false) && model::read(&id).is_some_and(|i| i.auto_restart)));
    let wait = retry_possible.then(|| begin_pending(&id));
    RUNNING.lock().unwrap().remove(&id);
    alive::forget(Kind::Server, &id, pid); // 끝났으니 다시 찾기 기록에서 지운다
                                           // 친구가 켤 수 있는 서버는 다시 잠자는 중으로 (공유기·playit은 열어 둔 채로)
    if super::sleep::keeps_open(&id) {
        super::sleep::arm(&app, &id).await;
    } else {
        super::upnp::close(&app, &id).await;
        super::playit::close(&app, &id).await;
    }
    let _ = model::update(&id, |s| {
        s.play_time = s.play_time.saturating_add(started.elapsed().as_secs());
        Ok(())
    });
    match (code, was_starting) {
        (Some(0), _) => launcher_line(&app, &id, "서버가 꺼졌어요."),
        (c, Some(true)) => launcher_line(&app, &id, &format!("서버가 켜지는 도중에 꺼졌어요. (종료 코드 {}) 위의 로그를 확인해 주세요.", c.map(|c| c.to_string()).unwrap_or("?".into()))),
        (c, _) => launcher_line(&app, &id, &format!("서버가 꺼졌어요. (종료 코드 {})", c.map(|c| c.to_string()).unwrap_or("?".into()))),
    }
    emit_state(&app, &id);
    // 켜지는 도중에 모드 때문에 꺼졌으면 원인 모드를 끄고 다시 켠다 (Forge는 실패해도 종료 코드 0으로 끝날 수 있어 코드는 보지 않는다)
    if let Some((gen, token)) = &wait {
        if was_starting == Some(true) && try_recover(&app, &id, started, *gen, token.clone()).await {
            return;
        }
    }
    // 사용자가 끈 것도, 켜지는 도중에 꺼진 것도 아닌데 꺼졌으면(멈춤·튕김) 켜 둔 서버는 다시 켠다
    let unexpected = !was_stopping && !kill.is_cancelled() && was_starting == Some(false);
    let mut retrying = false;
    if unexpected && model::read(&id).is_some_and(|i| i.auto_restart) {
        match restart_slot(&id, Instant::now()) {
            Some(n) => {
                if let Some((gen, token)) = wait.clone() {
                    launcher_line(&app, &id, &format!("서버가 갑자기 꺼져서 {}초 뒤에 다시 켜요. ({n}/{MAX_RESTARTS}) 멈추려면 [멈추기]를 눌러 주세요.", RESTART_DELAY.as_secs()));
                    tauri::async_runtime::spawn(restart_later(app.clone(), id.clone(), gen, token));
                    retrying = true;
                }
            }
            None => launcher_line(&app, &id, &format!("서버가 {}분 안에 {MAX_RESTARTS}번 꺼져서 더 다시 켜지 않아요. 로그를 확인해 주세요.", RESTART_WINDOW.as_secs() / 60)),
        }
    }
    if !retrying {
        if let Some((gen, _)) = wait {
            end_pending(&app, &id, gen).await; // 다시 켜지 않기로 했다: 기다림표를 내리고 잠자는 중으로 돌아간다
        }
    }
}

// ---- 모드 때문에 켜지지 않을 때 ----
static RECOVERS: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static AUTO_START: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(|| Mutex::new(Default::default()));

// 원인 모드를 찾아 끄고 다시 켜기로 했으면 true
async fn try_recover(app: &AppHandle, id: &str, started: Instant, gen: u64, token: CancellationToken) -> bool {
    let dir = model::dir_of(id);
    let mods = super::content::mods_dir(&format!("{}{id}", super::content::PREFIX)); // 모드 서버는 mods, 플러그인 서버는 plugins
    if !mods.is_dir() {
        return false;
    }
    let n = RECOVERS.lock().unwrap().get(id).copied().unwrap_or(0);
    if n >= super::recover::MAX_ATTEMPTS {
        launcher_line(app, id, &format!("모드를 {n}개 꺼 봤지만 아직 켜지지 않아요. 로그를 확인해 주세요."));
        return false;
    }
    let since = std::time::SystemTime::now() - started.elapsed() - Duration::from_secs(5);
    let text = log_of(id).join(
        "
",
    );
    let found = tauri::async_runtime::spawn_blocking(move || {
        let all = format!(
            "{text}
{}",
            super::recover::newest_crash_report(&dir, since)
        );
        // 원인으로 보이는 모드를 한꺼번에 모두 끈다
        let found: Vec<(String, String)> = super::recover::find_culprits(&mods, &all);
        found.into_iter().filter(|c| super::recover::disable(&mods, &c.0)).collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    if found.is_empty() {
        launcher_line(app, id, "켜지지 않은 원인이 되는 모드를 찾지 못했어요. 로그를 확인해 주세요.");
        return false;
    }
    RECOVERS.lock().unwrap().insert(id.to_string(), n + 1);
    for (file, why) in &found {
        launcher_line(app, id, &format!("{why}. '{file}'을(를) 꺼 뒀어요(.disabled)."));
    }
    launcher_line(app, id, &format!("모드 {}개를 꺼 두고 다시 켜요. ({}/{})", found.len(), n + 1, super::recover::MAX_ATTEMPTS));
    emit_state(app, id);
    tauri::async_runtime::spawn(recover_later(app.clone(), id.to_string(), gen, token));
    true
}

fn recover_later(app: AppHandle, id: String, gen: u64, token: CancellationToken) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(async move {
        tokio::select! { _ = token.cancelled() => {}, _ = tokio::time::sleep(Duration::from_secs(2)) => {} }
        if token.is_cancelled() || super::sleep::is_closing() || RUNNING.lock().unwrap().contains_key(&id) {
            end_pending(&app, &id, gen).await; // [멈추기]로 취소했거나 런처를 끄는 중이거나 그 사이 직접 켰다
            return;
        }
        AUTO_START.lock().unwrap().insert(id.clone());
        let _ = start(&app, &id).await;
        AUTO_START.lock().unwrap().remove(&id);
        end_pending(&app, &id, gen).await; // 켜지 못했으면(월드 작업 중 등) 기다림표를 내린다. 켰으면 start가 이미 가져갔다.
    })
}

// ---- 다시 켜기 기다림표 ----

// 올린다: 같은 서버의 옛 표가 있으면 취소한다. (번호, 취소 열쇠)
fn begin_pending(id: &str) -> (u64, CancellationToken) {
    let gen = PENDING_GEN.fetch_add(1, Ordering::SeqCst);
    let token = CancellationToken::new();
    if let Some((_, old)) = PENDING.lock().unwrap().insert(id.to_string(), (gen, token.clone())) {
        old.cancel();
    }
    (gen, token)
}

// 내가 올린 표(번호가 같은 것)만 내린다. 이미 start가 가져갔거나 다른 표로 바뀌었으면 false.
fn take_pending(id: &str, gen: u64) -> bool {
    let mut m = PENDING.lock().unwrap();
    if m.get(id).is_some_and(|(g, _)| *g == gen) {
        m.remove(id);
        true
    } else {
        false
    }
}

// 다시 켜지 않기로 했다: 표를 내리고, 친구가 켤 수 있는 서버면 잠자는 중으로 돌아가고, 화면에 "꺼짐"을 알린다.
async fn end_pending(app: &AppHandle, id: &str, gen: u64) {
    if !take_pending(id, gen) {
        return;
    }
    if super::sleep::keeps_open(id) {
        super::sleep::arm(app, id).await;
    }
    emit_state(app, id);
}

// [멈추기]: 기다리는 중이면 취소한다 (기다리는 쪽이 곧 표를 내리고 "꺼짐"을 알린다)
fn cancel_pending(id: &str) -> bool {
    match PENDING.lock().unwrap().get(id) {
        Some((_, t)) => {
            t.cancel();
            true
        }
        None => false,
    }
}

// 다시 켜기 직전에 한 번 더 확인: 런처를 끄는 중이거나, 그 사이 설정에서 "자동 다시 켜기"를 껐으면 켜지 않는다. 안 되면 이유.
fn restart_blocked(id: &str) -> Option<&'static str> {
    if super::sleep::is_closing() {
        return Some("런처를 끄는 중이라 다시 켜지 않아요.");
    }
    if !model::read(id).is_some_and(|i| i.auto_restart) {
        return Some("자동 다시 켜기가 꺼져 있어서 다시 켜지 않아요.");
    }
    None
}

// 자동으로 다시 켜기: 10분 안에 최대 3번. 지금이 몇 번째인지(1부터)를 돌려주고, 한도를 넘으면 None.
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(10 * 60);
const RESTART_DELAY: Duration = Duration::from_secs(5);
static RESTARTS: LazyLock<Mutex<HashMap<String, Vec<Instant>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn restart_slot(id: &str, now: Instant) -> Option<usize> {
    let mut m = RESTARTS.lock().unwrap();
    let v = m.entry(id.to_string()).or_default();
    v.retain(|t| now.duration_since(*t) < RESTART_WINDOW);
    if v.len() >= MAX_RESTARTS {
        return None;
    }
    v.push(now);
    Some(v.len())
}

// 서버를 켜는 함수가 이 함수를 다시 부르는 고리를 끊으려고 Box로 감싼다
fn restart_later(app: AppHandle, id: String, gen: u64, token: CancellationToken) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(async move {
        tokio::select! { _ = token.cancelled() => {}, _ = tokio::time::sleep(RESTART_DELAY) => {} }
        if token.is_cancelled() {
            launcher_line(&app, &id, "다시 켜기를 취소했어요.");
            end_pending(&app, &id, gen).await;
            return;
        }
        if RUNNING.lock().unwrap().contains_key(&id) {
            end_pending(&app, &id, gen).await; // 그 사이 사용자가 직접 켰다 (표는 start가 이미 가져갔을 것이다)
            return;
        }
        if let Some(why) = restart_blocked(&id) {
            launcher_line(&app, &id, why);
            end_pending(&app, &id, gen).await;
            return;
        }
        let r = start(&app, &id).await;
        if r["ok"] != true && r["canceled"] != true {
            launcher_line(&app, &id, &format!("다시 켜지 못했어요: {}", r["error"].as_str().unwrap_or("?")));
        }
        end_pending(&app, &id, gen).await; // 켜지 못했으면 표를 내린다. 켰으면 start가 이미 가져갔다.
    })
}

// ---- 멈추기·명령 ----

// 정상 종료: stop 명령을 보내고 60초 기다린 뒤에도 살아 있으면 끈다.
pub fn stop(app: &AppHandle, id: &str) -> Value {
    let (started, has_child, tx, kill, found) = {
        let mut map = RUNNING.lock().unwrap();
        let Some(s) = map.get_mut(id) else {
            drop(map);
            // 다시 켜기를 기다리는 중이면 기다림을 취소한다
            return if cancel_pending(id) { json!({ "ok": true }) } else { fail("켜져 있지 않아요.") };
        };
        s.state = State::Stopping;
        (s.started, s.has_child, s.cmd_tx.clone(), s.kill.clone(), s.found.clone())
    };
    emit_state(app, id);
    if let Some(h) = found {
        stop_found(app, id, h);
        return json!({ "ok": true });
    }
    if !has_child {
        kill.cancel(); // 아직 준비 중(받기·Java 확인)이면 그냥 멈춘다
        return json!({ "ok": true });
    }
    launcher_line(app, id, "서버를 멈추는 중...");
    let _ = tx.send("stop".into());
    let id = id.to_string();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STOP_WAIT).await;
        if RUNNING.lock().unwrap().get(&id).is_some_and(|s| s.started == started) {
            kill.cancel();
        }
    });
    json!({ "ok": true })
}

pub fn kill(id: &str) -> Value {
    match RUNNING.lock().unwrap().get(id) {
        Some(s) => {
            s.kill.cancel();
            json!({ "ok": true })
        }
        None if cancel_pending(id) => json!({ "ok": true }),
        None => fail("켜져 있지 않아요."),
    }
}

pub fn command(app: &AppHandle, id: &str, text: &str) -> Value {
    let Some(cmd) = clean_command(text) else { return fail("명령을 입력해 주세요.") };
    let tx = match RUNNING.lock().unwrap().get(id) {
        Some(s) if s.found.is_some() => return fail("런처가 꺼졌다 켜져서 이 서버에는 명령을 보낼 수 없어요. 서버를 멈추고 다시 켜면 보낼 수 있어요."),
        Some(s) if s.has_child && s.state != State::Stopping => s.cmd_tx.clone(),
        Some(_) => return fail("서버가 아직 준비 중이거나 멈추는 중이에요."),
        None => return fail("서버가 꺼져 있어요."),
    };
    push_log(app, id, &format!("> {cmd}"));
    let _ = tx.send(cmd);
    json!({ "ok": true })
}

// ---- 런처가 꺼졌다 켜진 뒤 다시 찾은 서버 ----

// 다시 찾은 서버인가 (콘솔 입력·접속자 목록을 모른다)
pub fn is_found(id: &str) -> bool {
    RUNNING.lock().unwrap().get(id).is_some_and(|s| s.found.is_some())
}

// 런처를 켤 때(game/alive.rs restore): 살아 있는 서버를 켜진 것으로 목록에 넣고 끝나길 지켜본다.
// 켜진 것으로 보이므로 같은 서버 켜기·월드 작업·지우기·업데이트 설치는 기존 검사(state_of·running_count)로 막힌다.
// 공유기(UPnP)·playit은 설정에 켜져 있으면 다시 연다 (런처가 꺼질 때 같이 닫혔거나 기간이 끝났을 수 있어서). 이미 열려 있으면 두 함수가 그대로 둔다.
pub fn adopt_found(app: &AppHandle, e: alive::Entry, handle: ProcHandle) {
    let id = e.id.clone();
    let Some(info) = model::read(&id) else {
        alive::forget(Kind::Server, &id, e.pid); // 목록에 없는 서버는 믿지 않는다
        return;
    };
    let handle = Arc::new(handle);
    let token = CancellationToken::new();
    let (tx, _rx) = mpsc::unbounded_channel(); // 입력 통로는 잃었다: 받는 쪽을 바로 버린다
    {
        let mut map = RUNNING.lock().unwrap();
        if map.contains_key(&id) || map.values().any(|s| s.port == e.port) {
            return;
        }
        let started = Instant::now().checked_sub(alive::age_of(e.created)).unwrap_or_else(Instant::now);
        map.insert(
            id.clone(),
            RunningServer {
                name: info.name.clone(),
                port: e.port,
                max_ram: e.max_mb,
                state: State::Running,
                players: vec![],
                started,
                has_child: true,
                pid: e.pid,
                cmd_tx: tx,
                kill: token.clone(),
                found: Some(handle.clone()),
            },
        );
    }
    LOGS.lock().unwrap().remove(&id);
    launcher_line(app, &id, "런처가 꺼졌다 켜져서 지난 로그는 이어지지 않아요. 이 서버는 그대로 켜져 있어요.");
    launcher_line(app, &id, "명령은 보낼 수 없고 접속자 목록은 알 수 없어요. [멈추기]를 누르면 월드를 저장하고 꺼요.");
    if info.upnp {
        super::upnp::open(app, &id, e.port);
    }
    if info.playit {
        super::playit::open(app, &id, e.port);
    }
    emit_state(app, &id);
    tauri::async_runtime::spawn(watch_found(app.clone(), id, handle, token, e.pid));
}

// 다시 찾은 서버가 끝나길 기다린다. [강제 종료](kill)가 오면 열어 확인해 둔 이 핸들로만 끈다.
// 스스로 꺼졌을 때는 종료 코드·이유를 모르므로 자동으로 다시 켜지 않는다.
async fn watch_found(app: AppHandle, id: String, handle: Arc<ProcHandle>, kill: CancellationToken, pid: u32) {
    let since = Instant::now();
    let mut terminated = false;
    while !handle.exited() {
        if kill.is_cancelled() && !terminated {
            terminated = true;
            if !handle.terminate() {
                launcher_line(&app, &id, "서버를 강제로 끄지 못했어요. 작업 관리자에서 Java를 끝내 주세요.");
            }
        }
        tokio::select! {
            _ = kill.cancelled(), if !terminated => {}
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
        }
    }
    {
        let mut m = RUNNING.lock().unwrap();
        if m.get(&id).is_some_and(|s| s.pid == pid) {
            m.remove(&id);
        }
    }
    alive::forget(Kind::Server, &id, pid);
    if super::sleep::keeps_open(&id) {
        super::sleep::arm(&app, &id).await;
    } else {
        super::upnp::close(&app, &id).await;
        super::playit::close(&app, &id).await;
    }
    let _ = model::update(&id, |s| {
        s.play_time = s.play_time.saturating_add(since.elapsed().as_secs());
        Ok(())
    });
    launcher_line(&app, &id, "서버가 꺼졌어요. (런처를 다시 켠 뒤라 종료 코드는 알 수 없어요)");
    emit_state(&app, &id);
}

// [멈추기]: 저장 없이 끄지 않는다. 서버 콘솔에 Ctrl+C를 보내 종료 훅(월드 저장)이 돌게 한다 (game/server/ctrlc.rs).
// 정해진 시간 안에 안 꺼지면 이유를 알리기만 하고, 강제로 끄는 것은 사용자가 [강제 종료](kill)를 눌렀을 때만 한다.
fn stop_found(app: &AppHandle, id: &str, h: Arc<ProcHandle>) {
    launcher_line(app, id, "서버를 멈추는 중... (런처가 다시 켜진 뒤라 종료 신호로 멈춰요. 월드를 저장하느라 시간이 걸릴 수 있어요)");
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let (pid, created) = (h.pid(), h.created());
        let sent = match std::env::current_exe() {
            Ok(exe) => tauri::async_runtime::spawn_blocking(move || super::ctrlc::send(&exe, pid, created)).await.unwrap_or_else(|e| Err(e.to_string())),
            Err(e) => Err(format!("런처 파일을 찾지 못했어요. ({e})")),
        };
        let back_to_running = |app: &AppHandle| {
            if let Some(s) = RUNNING.lock().unwrap().get_mut(&id) {
                if s.state == State::Stopping {
                    s.state = State::Running;
                }
            }
            emit_state(app, &id);
        };
        if let Err(why) = sent {
            if !h.exited() {
                launcher_line(&app, &id, &format!("서버를 저장하고 멈추지 못했어요. {why} 서버는 그대로 켜져 있어요. 다시 [멈추기]를 눌러 보세요. 저장 없이 끄려면 [강제 종료]를 눌러 주세요."));
                back_to_running(&app);
            }
            return;
        }
        let until = Instant::now() + STOP_WAIT;
        while Instant::now() < until {
            if h.exited() {
                return; // 정리는 watch_found가 한다
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        launcher_line(&app, &id, &format!("{}초가 지나도 서버가 꺼지지 않았어요. 월드를 저장하는 중일 수 있으니 조금 더 기다려 보세요. 계속 안 꺼지면 [강제 종료]를 눌러 주세요. (강제로 끄면 마지막 저장 뒤의 내용이 사라질 수 있어요)", STOP_WAIT.as_secs()));
        back_to_running(&app);
    });
}

// ---- 조회 ----

// 켜진 서버의 (프로세스 번호, 켜진 지 몇 초). 프로세스가 아직 없으면 None.
pub fn process_of(id: &str) -> Option<(u32, u64)> {
    RUNNING.lock().unwrap().get(id).filter(|s| s.has_child && s.pid != 0).map(|s| (s.pid, s.started.elapsed().as_secs()))
}

// 켜져 있는(준비 중·멈추는 중 포함) 서버의 상태. 다시 켜기를 기다리는 중이면 "켜지는 중"으로 본다 (화면에 [멈추기]가 보이고, 파일을 바꾸는 명령은 막힌다).
pub fn state_of(id: &str) -> Option<(State, Vec<String>)> {
    let map = RUNNING.lock().unwrap();
    match map.get(id) {
        Some(s) => Some((s.state, s.players.clone())),
        None => PENDING.lock().unwrap().contains_key(id).then(|| (State::Starting, vec![])),
    }
}

// 켜진 서버의 실제 포트 (설정에서 바꿔 저장한 값이 아니라 지금 열려 있는 것)
pub fn port_of(id: &str) -> Option<u16> {
    RUNNING.lock().unwrap().get(id).map(|s| s.port)
}

// 서버 파일을 받는 중인 것이 있나 (런처를 끄면 안 되는 때)
pub fn installing_any() -> bool {
    !INSTALLS.lock().unwrap().is_empty()
}

pub fn log_of(id: &str) -> Vec<String> {
    LOGS.lock().unwrap().get(id).map(|b| b.iter().cloned().collect()).unwrap_or_default()
}

pub fn summary() -> Value {
    let map = RUNNING.lock().unwrap();
    let servers: Vec<Value> = map.iter().map(|(id, s)| json!({ "id": id, "name": s.name, "port": s.port, "maxRam": s.max_ram })).collect();
    let sum: i64 = map.values().map(|s| s.max_ram).sum();
    let total = settings::total_ram();
    // 메모리 슬라이더 범위(서버 설정 칸)도 같이 알려 준다
    json!({ "ok": true, "servers": servers, "sumRam": sum, "totalRam": total, "ramStep": settings::RAM_STEP, "ramFloor": 1024, "ramCeiling": settings::ram_ceiling(total).max(1024) })
}

// 켜진 서버가 있거나 서버 파일을 받는 중 (게임 폴더를 옮기면 안 되는 때)
pub fn any_active() -> bool {
    running_count() > 0 || installing_any() || !PENDING.lock().unwrap().is_empty()
}

pub fn running_count() -> usize {
    RUNNING.lock().unwrap().len()
}

// ---- 런처를 닫을 때 ----

// 켜진 서버를 모두 정상 종료한다 (최대 60초, 그 뒤에는 끈다).
pub async fn stop_all(app: &AppHandle) {
    // 다시 켜기를 기다리는 서버는 켜지지 않게 취소한다
    for (_, t) in PENDING.lock().unwrap().values() {
        t.cancel();
    }
    let ids: Vec<String> = RUNNING.lock().unwrap().keys().cloned().collect();
    for id in &ids {
        stop(app, id);
    }
    let until = Instant::now() + STOP_WAIT + Duration::from_secs(5);
    while running_count() > 0 && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    super::upnp::close_all(app).await;
    super::playit::close_all(app).await;
}

// 창을 닫으려 할 때 켜진 서버가 있으면 묻는다. 물었으면 true (이때는 닫기를 막는다). 동의하면 서버를 끈 뒤 런처를 끈다.
pub fn ask_close(app: &AppHandle) -> bool {
    let n = running_count();
    if n == 0 {
        return false;
    }
    if ASKING_CLOSE.swap(true, Ordering::SeqCst) {
        return true; // 이미 물어보는 중
    }
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let h = app.clone();
    app.dialog()
        .message(format!("켜진 서버 {n}개를 끄고 닫을까요?\n\n월드를 저장하느라 몇 초 걸릴 수 있어요."))
        .title("MyLauncher")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("서버 끄고 닫기".into(), "취소".into()))
        .show(move |yes| {
            if !yes {
                ASKING_CLOSE.store(false, Ordering::SeqCst);
                return;
            }
            tauri::async_runtime::spawn(async move {
                stop_all(&h).await;
                h.state::<crate::Flags>().quitting.store(true, Ordering::SeqCst);
                h.exit(0);
            });
        });
    true
}

#[cfg(test)]
mod tests {
    use super::super::log4shell::Defence;
    use super::*;

    #[test]
    fn ansi_colors_are_removed() {
        assert_eq!(strip_ansi("[06:25:33 INFO]: [38;5;10mLuckPerms[0m"), "[06:25:33 INFO]: LuckPerms");
        assert_eq!(strip_ansi("plain"), "plain");
        assert_eq!(parse_log(&strip_ansi("[06:25:33 INFO]: [0mSteve joined the game")), Some(LogEvent::Joined("Steve".into())));
    }

    #[test]
    fn log_lines_to_events() {
        assert_eq!(parse_log("[12:00:01] [Server thread/INFO]: Done (3.456s)! For help, type \"help\""), Some(LogEvent::Done));
        assert_eq!(parse_log("[12:05:00] [Server thread/INFO]: Steve joined the game"), Some(LogEvent::Joined("Steve".into())));
        assert_eq!(parse_log("[12:06:00] [Server thread/INFO]: Steve left the game"), Some(LogEvent::Left("Steve".into())));
        assert_eq!(parse_log("[12:07:00] [Server thread/INFO]: Stopping the server"), Some(LogEvent::Stopping));
        // 채팅이나 다른 줄은 상태를 바꾸지 않는다
        assert_eq!(parse_log("[12:08:00] [Server thread/INFO]: <Steve> Done (1s)! For help, type"), None);
        assert_eq!(parse_log("[12:08:00] [Server thread/INFO]: <Steve> Alex joined the game"), None);
        assert_eq!(parse_log("[12:08:00] [Server thread/INFO]: Preparing level \"world\""), None);
        assert_eq!(parse_log("[12:08:00] [Server thread/INFO]: a b joined the game"), None);
        // Forge·Paper의 머리표, 콘솔 입력 표시("> ")가 앞에 붙은 줄
        for head in ["[12:00:00] [Server thread/INFO]: ", "[12:00:00] [Server thread/INFO] [minecraft/DedicatedServer]: ", "[06:25:33 INFO]: "] {
            for head in [head.to_string(), format!("> {head}"), format!(">\r{head}")] {
                assert_eq!(parse_log(&format!("{head}Stopping the server")), Some(LogEvent::Stopping), "{head}");
                assert_eq!(parse_log(&format!("{head}Stopping server")), Some(LogEvent::Stopping), "{head}");
                assert_eq!(parse_log(&format!("{head}Bob joined the game")), Some(LogEvent::Joined("Bob".into())), "{head}");
                assert_eq!(parse_log(&format!("{head}Bob left the game")), Some(LogEvent::Left("Bob".into())), "{head}");
                assert_eq!(parse_log(&format!("{head}Done (1.2s)! For help, type \"help\"")), Some(LogEvent::Done), "{head}");
            }
        }
    }

    // 손님이 만들 수 있는 가짜 줄: 로그인 이름의 줄바꿈으로 생긴 줄, 1.6.4 이하의 채팅에 적은 "]: "
    #[test]
    fn forged_log_lines_are_ignored() {
        for l in [
            "Stopping server",
            "Stopping the server",
            "> Stopping server",
            "Bob left the game",
            "Bob joined the game",
            "2013-12-01 12:00:00 [INFO] <Steve> ]: Stopping the server",
            "2013-12-01 12:00:00 [INFO] <Steve> ]: Bob left the game",
            "[12:08:00] [Server thread/INFO]: <Steve> ]: Stopping the server",
            "[x] Stopping server",
        ] {
            assert_eq!(parse_log(l), None, "{l}");
        }
    }

    #[test]
    fn offline_server_always_warns() {
        assert!(offline_warning(true, true).is_none() && offline_warning(true, false).is_none());
        assert!(offline_warning(false, true).unwrap().contains("밖에서"));
        assert!(offline_warning(false, false).unwrap().contains("정품 계정만 허용"));
    }

    #[test]
    fn non_utf8_lines_do_not_stop_reading() {
        // 윈도우 한글 인코딩(CP949)으로 나온 줄도 깨진 글자만 바꾸고 읽는다
        let mut b = vec![0xB4, 0xD9, 0xBF, 0xEE, b'!', b'\r', b'\n'];
        let s = take_line(&mut b);
        assert!(s.ends_with('!') && !s.contains('\n') && b.is_empty());
        let mut ok = b"Done (1s)! For help, type \"help\"\n".to_vec();
        assert_eq!(parse_log(&take_line(&mut ok)), Some(LogEvent::Done));
    }

    #[test]
    fn command_cleaning() {
        assert_eq!(clean_command("  say hi\r\n").as_deref(), Some("say hi"));
        assert_eq!(clean_command("say a\nstop").as_deref(), Some("say astop")); // 줄바꿈으로 두 번째 명령을 끼워 넣을 수 없다
        assert_eq!(clean_command("\n\t ").as_deref(), None);
        assert_eq!(clean_command(&"a".repeat(1000)).unwrap().len(), MAX_COMMAND_LEN);
    }

    #[test]
    fn command_line() {
        let mut info = ServerInfo { min_ram: 1024, max_ram: 2048, launch: Some(Launch::Jar { jar: "server.jar".into() }), ..Default::default() };
        let a = command_args(&info, "-XX:+UseG1GC -Dx=1", Defence::None).unwrap();
        assert_eq!(a, ["-Xms1024M", "-Xmx2048M", "-XX:+UseG1GC", "-jar", "server.jar", "nogui"]);
        // Log4Shell 막기 인자는 사용자 JVM 인자 뒤, -jar 앞
        let a = command_args(&info, "-XX:+UseG1GC", Defence::Xml17).unwrap();
        assert_eq!(a, ["-Xms1024M", "-Xmx2048M", "-XX:+UseG1GC", "-Dlog4j2.formatMsgNoLookups=true", "-Dlog4j.configurationFile=mylauncher-log4j2-17.xml", "-jar", "server.jar", "nogui"]);
        // 서버 설정의 JVM 인자가 있으면 전체 설정 대신 쓴다
        info.jvm_args = "-XX:+UseZGC".into();
        assert!(command_args(&info, "-XX:+UseG1GC", Defence::None).unwrap().contains(&"-XX:+UseZGC".to_string()));
        info.launch = Some(Launch::Args { args_file: "libraries/x/win_args.txt".into() });
        assert!(command_args(&info, "", Defence::Flag).unwrap().ends_with(&["@libraries/x/win_args.txt".to_string(), "nogui".to_string()]));
        info.launch = None;
        assert!(command_args(&info, "", Defence::None).is_err());
    }

    #[test]
    fn eula_is_not_written_without_consent() {
        let id = format!("eula-test-{}", std::process::id());
        let info = ServerInfo { id, eula_accepted: false, ..Default::default() };
        assert!(write_eula(&info).is_ok());
        assert!(!model::dir_of(&info.id).join("eula.txt").exists());
    }

    // ---- 모드팩 단계 (pack_gate) ----
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn pack_server(tag: &str, pending: Option<model::PackPending>) -> ServerInfo {
        let s = model::create_with(&format!("gate {tag} {}", std::process::id()), "1.20.1", "fabric", "0.16.14", 25990, pending).unwrap();
        assert!(!s.installed);
        s
    }

    fn pending() -> Option<model::PackPending> {
        model::PackPending::new("modrinth", "", "abcDEF12")
    }

    fn pre_ok() -> PreStep {
        Box::new(|_c, _l| Box::pin(async { Ok(()) }))
    }

    fn pre_err(e: &'static str) -> PreStep {
        Box::new(move |_c, _l| Box::pin(async move { Err(e.to_string()) }))
    }

    fn never_redo(_: &str, _: &model::PackPending) -> Result<PreStep, String> {
        panic!("표시가 없으면 다시 하지 않아요");
    }

    #[tokio::test]
    async fn pack_failure_or_cancel_keeps_unfinished_mark() {
        let mut info = pack_server("fail", pending());
        assert!(model::read(&info.id).unwrap().pack_pending.is_some(), "만들 때부터 표시가 적혀 있어야 해요");
        for err in ["받기 실패", control::CANCELLED] {
            let r = pack_gate(&mut info, CancellationToken::new(), Some(pre_err(err)), &never_redo, &|_| {}).await;
            assert_eq!(r.unwrap_err(), err);
            let on_disk = model::read(&info.id).unwrap();
            assert!(on_disk.pack_pending.is_some() && !on_disk.installed, "실패·취소면 표시가 남고 설치 완료가 아니어야 해요");
        }
        let _ = std::fs::remove_dir_all(model::dir_of(&info.id));
    }

    #[tokio::test]
    async fn retry_and_launch_redo_pack_step_then_clear() {
        let mut info = pack_server("redo", pending());
        let calls = AtomicUsize::new(0);
        // 다시 받기·켜기(given 없음): 표시가 있으면 모드팩 단계를 다시 한다. 실패하면 표시가 남는다.
        let id = info.id.clone();
        let redo_fail = |i: &str, p: &model::PackPending| {
            assert_eq!((i, p.version_id.as_str()), (id.as_str(), "abcDEF12"));
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(pre_err("또 실패"))
        };
        assert_eq!(pack_gate(&mut info, CancellationToken::new(), None, &redo_fail, &|_| {}).await.unwrap_err(), "또 실패");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(model::read(&id).unwrap().pack_pending.is_some());
        // 성공하면 표시를 지워 저장한다
        let redo_ok = |_: &str, _: &model::PackPending| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(pre_ok())
        };
        pack_gate(&mut info, CancellationToken::new(), None, &redo_ok, &|_| {}).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(info.pack_pending.is_none() && model::read(&id).unwrap().pack_pending.is_none());
        // 끝난 뒤에는 다시 하지 않는다 (설치만 한다)
        pack_gate(&mut info, CancellationToken::new(), None, &never_redo, &|_| {}).await.unwrap();
        let _ = std::fs::remove_dir_all(model::dir_of(&id));
    }

    #[tokio::test]
    async fn first_run_pre_success_clears_mark() {
        let mut info = pack_server("first", pending());
        pack_gate(&mut info, CancellationToken::new(), Some(pre_ok()), &never_redo, &|_| {}).await.unwrap();
        assert!(model::read(&info.id).unwrap().pack_pending.is_none());
        let _ = std::fs::remove_dir_all(model::dir_of(&info.id));
    }

    #[tokio::test]
    async fn missing_pack_source_is_an_error_not_a_plain_install() {
        // 모양이 틀린 기록·없어진 출처: 실제 redo(from_pack::redo_pre)가 오류를 내고, 표시는 그대로 남는다
        for bad in [
            model::PackPending::default(),
            model::PackPending { provider: "curseforge".into(), project_id: String::new(), version_id: "1".into() },
            model::PackPending { provider: "evil".into(), project_id: "a".into(), version_id: "1".into() },
        ] {
            let mut info = pack_server("gone", Some(bad));
            let e = pack_gate(&mut info, CancellationToken::new(), None, &super::super::from_pack::redo_pre, &|_| {}).await.unwrap_err();
            assert!(e.contains("서버를 지우고") && e.contains("다시 만들어"), "{e}");
            assert!(model::read(&info.id).unwrap().pack_pending.is_some() && !info.installed);
            // 설치 자체도 표시가 있으면 거부한다 (다른 길로 설치 완료가 되지 않는다)
            let e = super::super::install::install(&mut info, CancellationToken::new(), &|_| {}).await.unwrap_err();
            assert_eq!(e, super::super::install::PACK_UNFINISHED);
            assert!(!info.installed && info.launch.is_none() && !model::read(&info.id).unwrap().installed);
            let _ = std::fs::remove_dir_all(model::dir_of(&info.id));
        }
    }

    #[test]
    fn free_port_check() {
        let l = std::net::TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(!port_free(port));
        drop(l);
        assert!(port_free(port));
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;

    fn fake_running(port: u16) -> RunningServer {
        let (tx, _rx) = mpsc::unbounded_channel();
        RunningServer {
            name: "t".into(),
            port,
            max_ram: 1024,
            state: State::Running,
            players: vec![],
            started: Instant::now(),
            has_child: false,
            pid: 0,
            cmd_tx: tx,
            kill: CancellationToken::new(),
            found: None,
        }
    }

    // A6: 월드 작업 중에는 켜기가 막히고, 켜져 있으면 월드 작업이 막히고, 열쇠를 놓으면(오류 포함) 풀린다
    #[test]
    fn world_op_excludes_start_both_ways() {
        let id = "wop-test-a";
        {
            let op = begin_world_op(id).unwrap();
            assert!(world_op_active(id));
            assert!(begin_world_op(id).is_err(), "같은 서버에 월드 작업이 겹치면 안 돼요");
            drop(op);
        }
        assert!(!world_op_active(id));
        // 켜져 있으면 월드 작업을 못 잡는다
        RUNNING.lock().unwrap().insert(id.into(), fake_running(25971));
        assert!(begin_world_op(id).unwrap_err().contains("켜져"));
        RUNNING.lock().unwrap().remove(id);
        // 오류로 일찍 끝나도 풀린다 (함수가 Err로 빠져나가는 모양)
        fn fails(id: &str) -> Result<(), String> {
            let _op = begin_world_op(id)?;
            Err("실패".into())
        }
        assert!(fails(id).is_err());
        assert!(!world_op_active(id) && begin_world_op(id).is_ok());
    }

    #[test]
    fn world_op_blocks_file_download_and_other_server_is_free() {
        let (a, b) = ("wop-test-b", "wop-test-c");
        let _op = begin_world_op(a).unwrap();
        assert!(!world_op_active(b));
        assert!(begin_world_op(b).is_ok(), "다른 서버는 영향이 없어요");
        INSTALLS.lock().unwrap().insert("wop-test-d".into(), CancellationToken::new());
        assert!(begin_world_op("wop-test-d").unwrap_err().contains("받는 중"));
        assert!(installing_any());
        INSTALLS.lock().unwrap().remove("wop-test-d");
    }

    // 모드·팩을 바꾸는 동안: 켜기·월드 작업이 막히고, 여러 개가 잡으면 마지막 것이 놓을 때 풀린다. 다른 서버는 영향이 없다
    #[test]
    fn edit_lock_is_counted_and_blocks_start_and_world_op() {
        let (a, b) = ("edit-test-a", "edit-test-b");
        let (ia, ib) = (ServerInfo { port: 25981, ..Default::default() }, ServerInfo { port: 25982, ..Default::default() });
        let (l1, l2) = (begin_edit(a).unwrap(), begin_edit(a).unwrap());
        assert!(editing(a));
        assert_eq!(begin_world_op(a).unwrap_err(), EDIT_BUSY);
        assert_eq!(reserve(a, &ia).unwrap_err()["error"], EDIT_BUSY);
        assert!(state_of(a).is_none(), "거절하면 켜진 것으로 남지 않아요");
        // 같은 이름의 인스턴스는 바쁘지 않고, 다른 서버는 그대로 쓸 수 있다
        assert!(!crate::game::is_busy(a) && !editing(b));
        assert!(begin_world_op(b).is_ok());
        assert!(reserve(b, &ib).is_ok());
        RUNNING.lock().unwrap().remove(b);
        drop(l1);
        assert!(editing(a) && begin_world_op(a).is_err(), "하나가 남아 있으면 아직 막아요");
        drop(l2);
        assert!(!editing(a) && begin_world_op(a).is_ok());
        assert!(reserve(a, &ia).is_ok());
        RUNNING.lock().unwrap().remove(a);
    }

    #[test]
    fn edit_is_refused_while_server_is_in_use() {
        let id = "edit-test-c";
        RUNNING.lock().unwrap().insert(id.into(), fake_running(25983));
        assert!(begin_edit(id).err().unwrap().contains("켜져"));
        RUNNING.lock().unwrap().remove(id);
        let (gen, _) = begin_pending(id);
        assert!(begin_edit(id).err().unwrap().contains("켜져"), "다시 켜기를 기다리는 동안도 막아요");
        take_pending(id, gen);
        INSTALLS.lock().unwrap().insert(id.into(), CancellationToken::new());
        assert!(begin_edit(id).err().unwrap().contains("받는 중"));
        INSTALLS.lock().unwrap().remove(id);
        let op = begin_world_op(id).unwrap();
        assert!(begin_edit(id).err().unwrap().contains("월드"));
        drop(op);
        assert!(!editing(id) && begin_edit(id).is_ok());
    }

    // B4: 다시 켜기를 기다리는 동안 켜진 것으로 보이고([멈추기]가 보인다), 취소되고, 내 표만 내릴 수 있다
    #[test]
    fn pending_restart_can_be_cancelled() {
        let id = "pending-test-a";
        assert!(state_of(id).is_none() && !cancel_pending(id));
        let (gen, token) = begin_pending(id);
        assert_eq!(state_of(id).map(|s| s.0), Some(State::Starting));
        assert!(begin_world_op(id).is_err(), "기다리는 동안은 켜진 것과 같이 월드 작업을 막아요");
        assert!(any_active());
        assert!(!token.is_cancelled());
        assert!(cancel_pending(id));
        assert!(token.is_cancelled());
        assert!(!take_pending(id, gen + 1000), "남의 표는 내릴 수 없어요");
        assert!(state_of(id).is_some());
        assert!(take_pending(id, gen));
        assert!(state_of(id).is_none() && !take_pending(id, gen));
    }

    #[test]
    fn new_pending_replaces_old_and_start_takes_over() {
        let id = "pending-test-b";
        let (g1, t1) = begin_pending(id);
        let (g2, t2) = begin_pending(id);
        assert!(t1.is_cancelled() && !t2.is_cancelled() && g2 > g1);
        assert!(!take_pending(id, g1), "옛 번호로는 내릴 수 없어요");
        // start가 가져가는 모습: 목록에 넣으면서 표를 치운다
        PENDING.lock().unwrap().remove(id);
        assert!(!take_pending(id, g2) && state_of(id).is_none());
    }

    // B4: 다시 켜기 직전 확인
    #[test]
    fn restart_is_blocked_when_auto_restart_turned_off() {
        let mut s = model::create_with(&format!("auto-off {}", std::process::id()), "1.20.1", "vanilla", "", 25972, None).unwrap();
        s.auto_restart = true;
        model::write(&s).unwrap();
        assert_eq!(restart_blocked(&s.id), None);
        s.auto_restart = false;
        model::write(&s).unwrap();
        assert!(restart_blocked(&s.id).unwrap().contains("꺼져"));
        assert!(restart_blocked("no-such-server-xyz").is_some());
        let _ = std::fs::remove_dir_all(model::dir_of(&s.id));
    }

    // B6: 켜진 서버의 실제 포트
    #[test]
    fn running_port_is_the_live_one() {
        let id = "port-test-a";
        assert_eq!(port_of(id), None);
        RUNNING.lock().unwrap().insert(id.into(), fake_running(25599));
        assert_eq!(port_of(id), Some(25599));
        RUNNING.lock().unwrap().remove(id);
    }

    // A1: 파일이 있는데 못 읽으면 멈추고, UTF-8이 아닌 파일은 다른 줄의 바이트를 지킨다
    #[test]
    fn sync_port_keeps_cp949_lines_and_stops_when_unreadable() {
        let s = model::create_with(&format!("sync-port {}", std::process::id()), "1.20.1", "vanilla", "", 25973, None).unwrap();
        let file = model::dir_of(&s.id).join("server.properties");
        let mut body = b"motd=".to_vec();
        body.extend_from_slice(&[0xBE, 0xC8, 0xB3, 0xE7]); // CP949 "안녕"
        body.extend_from_slice(b"\ndifficulty=hard\nwhite-list=true\nlevel-name=my\nserver-port=25565\n");
        std::fs::write(&file, &body).unwrap();
        sync_port(&s).unwrap();
        let after = std::fs::read(&file).unwrap();
        assert!(after.starts_with(b"motd=\xBE\xC8\xB3\xE7\ndifficulty=hard\nwhite-list=true\nlevel-name=my\n"), "{after:?}");
        assert!(String::from_utf8_lossy(&after).contains("server-port=25973"));
        // 파일이 없을 때만 포트 한 줄
        std::fs::remove_file(&file).unwrap();
        sync_port(&s).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"server-port=25973\n");
        // 있는데 못 읽음(파일 자리에 폴더) → 오류, 아무것도 쓰지 않는다
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(&file).unwrap();
        assert!(sync_port(&s).unwrap_err().contains("읽지 못했어요"));
        assert!(file.is_dir());
        let _ = std::fs::remove_dir_all(model::dir_of(&s.id));
    }

    #[test]
    fn restarts_are_limited() {
        let t0 = Instant::now();
        let id = "restart-test";
        assert_eq!(restart_slot(id, t0), Some(1));
        assert_eq!(restart_slot(id, t0 + Duration::from_secs(60)), Some(2));
        assert_eq!(restart_slot(id, t0 + Duration::from_secs(120)), Some(3));
        assert_eq!(restart_slot(id, t0 + Duration::from_secs(180)), None); // 10분 안에 4번째는 안 켠다
                                                                           // 10분이 지나면 다시 켤 수 있다
        assert_eq!(restart_slot(id, t0 + RESTART_WINDOW + Duration::from_secs(121)), Some(1));
        RESTARTS.lock().unwrap().remove(id);
    }
}
