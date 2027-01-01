// 내 서버 열기: 내 PC에 마인크래프트 서버를 만들고 켜고 끄고 콘솔로 다룬다. (계획: docs/server-host-plan.md)
// 화면이 쓰는 명령(server_*)은 모두 서버 id를 받는다. 게임(인스턴스) 쪽 상태와는 따로 움직인다.
//   model.rs    server.json·폴더·검사      install.rs  서버 파일 받기(바닐라·Fabric)
//   run.rs      켜기·멈추기·콘솔·상태      props.rs    server.properties 읽고 쓰기
// 이벤트: server:log {id,line} · server:state {id,state,players} · server:install {id,line} · server:installed {id,ok,error?}
pub mod buildtools;
pub mod content;
pub mod ctrlc;
pub mod from_instance;
pub mod from_pack;
pub mod install;
pub mod loader;
pub mod log4shell;
pub mod metrics;
pub mod model;
pub mod paper;
pub mod players;
pub mod playit;
pub mod props;
pub mod recover;
pub mod run;
pub mod shutdown;
pub mod sleep;
pub mod upnp;
pub mod worlds;

use crate::core::system;
use model::ServerInfo;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 화면에 보낼 모양: server.json + 지금 상태
fn view(s: &ServerInfo) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        o.remove("packPending"); // 모드팩 주소 정보는 화면에 보내지 않고, 끝나지 않았다는 사실만 보낸다
    }
    v["packPending"] = s.pack_pending.is_some().into();
    let (state, players) = run::state_of(&s.id).map(|(st, p)| (json!(st), p)).unwrap_or((json!("stopped"), vec![]));
    v["state"] = state;
    v["players"] = json!(players);
    v["installing"] = run::is_installing(&s.id).into();
    v["upnpStatus"] = json!(upnp::status_of(&s.id));
    v["playitStatus"] = json!(playit::status_of(&s.id));
    v["sleeping"] = sleep::is_sleeping(&s.id).into(); // 친구가 켤 수 있게 포트를 지키는 중
    v["sleepError"] = json!(sleep::error_of(&s.id));
    v
}

fn view_all() -> Value {
    json!({ "ok": true, "servers": model::list().iter().map(view).collect::<Vec<_>>() })
}

#[tauri::command]
pub fn server_list() -> Value {
    view_all()
}

#[tauri::command]
pub fn server_get(id: String) -> Value {
    match model::read(&id) {
        Some(s) => json!({ "ok": true, "server": view(&s) }),
        None => fail("서버를 찾지 못했어요."),
    }
}

// 폴더·server.json만 만든다. 파일 받기는 server_install(또는 처음 켤 때).
#[tauri::command]
pub fn server_create(name: String, mc_version: String, loader: String, loader_version: String, port: Option<u16>) -> Value {
    let taken: Vec<u16> = model::list().iter().map(|s| s.port).collect();
    let port = port.unwrap_or_else(|| model::next_free_port(&taken));
    if taken.contains(&port) {
        return fail(format!("포트 {port}은(는) 다른 서버가 쓰고 있어요."));
    }
    match model::create(&name, &mc_version, &loader, &loader_version, port) {
        Ok(s) => {
            let mut v = view_all();
            v["created"] = s.id.into();
            v
        }
        Err(e) => fail(e),
    }
}

// 새 서버를 만들 때 쓸 포트 제안 (다른 서버가 안 쓰는 가장 작은 번호)
#[tauri::command]
pub fn server_suggest_port() -> Value {
    let taken: Vec<u16> = model::list().iter().map(|s| s.port).collect();
    json!({ "ok": true, "port": model::next_free_port(&taken), "taken": taken })
}

// 서버 파일 받기: 바로 돌려주고 뒤에서 받는다 (진행은 server:install, 끝은 server:installed).
#[tauri::command]
pub fn server_install(app: AppHandle, id: String) -> Value {
    let Some(info) = model::read(&id) else { return fail("서버를 찾지 못했어요.") };
    if run::state_of(&id).is_some() {
        return fail("서버가 켜져 있어요. 끈 뒤에 받을 수 있어요.");
    }
    if run::is_installing(&id) {
        return fail("이미 받는 중이에요.");
    }
    if !install::SUPPORTED.contains(&info.loader.as_str()) {
        return fail("이 모드 로더의 서버는 아직 받을 수 없어요.");
    }
    tauri::async_runtime::spawn(async move {
        let r = run::install_now(&app, &id, CancellationToken::new()).await;
        let payload = match r {
            Ok(_) => json!({ "id": id, "ok": true }),
            Err(e) => json!({ "id": id, "ok": false, "error": e }),
        };
        let _ = app.emit("server:installed", payload);
    });
    json!({ "ok": true })
}

#[tauri::command]
pub fn server_install_cancel(id: String) -> Value {
    json!({ "ok": run::cancel_install(&id) })
}

// 서버 파일만 다시 받기 (월드·모드는 그대로)
#[tauri::command]
pub fn server_reinstall(app: AppHandle, id: String) -> Value {
    if run::state_of(&id).is_some() {
        return fail("서버가 켜져 있어요. 끈 뒤에 다시 받을 수 있어요.");
    }
    // 받기가 거절될 때면 "설치 안 됨"으로 바꾸기 전에 멈춘다
    if run::is_installing(&id) {
        return fail("이미 받는 중이에요.");
    }
    if run::world_op_active(&id) || run::editing(&id) {
        return fail("이 서버의 월드나 모드를 바꾸는 중이에요. 끝난 뒤에 다시 받을 수 있어요.");
    }
    let reset = model::update(&id, |s| {
        s.installed = false;
        s.launch = None;
        Ok(())
    });
    if let Err(e) = reset {
        return fail(e);
    }
    server_install(app, id)
}

// EULA 창에서 [동의하고 시작]을 눌렀을 때만 부른다.
#[tauri::command]
pub fn server_accept_eula(id: String) -> Value {
    match run::accept_eula(&id) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub fn server_running_summary() -> Value {
    run::summary()
}

#[tauri::command]
pub async fn server_start(app: AppHandle, id: String) -> Value {
    run::start(&app, &id).await
}

#[tauri::command]
pub fn server_stop(app: AppHandle, id: String) -> Value {
    run::stop(&app, &id)
}

#[tauri::command]
pub fn server_kill(id: String) -> Value {
    run::kill(&id)
}

#[tauri::command]
pub fn server_command(app: AppHandle, id: String, text: String) -> Value {
    run::command(&app, &id, &text)
}

// 화면을 다시 열었을 때 보일 콘솔 줄 (꺼진 뒤에도 마지막 로그가 남아 있다)
#[tauri::command]
pub fn server_log(id: String) -> Value {
    json!({ "ok": true, "lines": run::log_of(&id) })
}

// 서버 설정 칸: 이름·포트·메모리·Java·JVM 인자·자동 다시 켜기. 켜져 있을 때 바꾼 값은 다시 켜야 적용된다.
#[tauri::command]
pub async fn server_update(app: AppHandle, id: String, changes: Value) -> Value {
    let mut before = None;
    // 다른 서버와 같은 포트로는 못 바꾼다 (others가 막는다. 잠근 채로 봐서 두 서버가 같은 포트를 같이 잡지 못한다). 켜진 채 포트를 바꾸면 다음에 켤 때 적용된다.
    let saved = model::update(&id, |s| {
        let others: Vec<u16> = model::list().iter().filter(|o| o.id != id).map(|o| o.port).collect();
        let next = model::apply_changes(s, &changes, &others, crate::game::settings::total_ram())?;
        before = Some(std::mem::replace(s, next));
        Ok(())
    });
    let (cur, next) = match (before, saved) {
        (Some(cur), Ok(next)) => (cur, next),
        (_, Err(e)) => return fail(e),
        _ => return fail("저장하지 못했어요."),
    };
    // 켠 것은 켜져 있는 서버에 바로 적용한다 (아직 준비 중이면 실행할 때 launch가 연다). 저장된 포트가 아니라 지금 쓰는 포트를 연다.
    // 끈 것은 언제나 바로 닫는다: 켜는 중·다시 켜기를 기다리는 중에도 잠자는 동안 연 것이 남아 있을 수 있다 (연 것이 없으면 아무 일도 없다)
    let live_port = run::process_of(&id).and_then(|_| run::port_of(&id));
    match (cur.upnp, next.upnp, live_port) {
        (false, true, Some(port)) => upnp::open(&app, &id, port),
        (true, false, _) => upnp::close(&app, &id).await,
        _ => {}
    }
    match (cur.playit, next.playit, live_port) {
        (false, true, Some(port)) => playit::open(&app, &id, port),
        (true, false, _) => playit::close(&app, &id).await,
        _ => {}
    }
    sleep::refresh(&app, &id).await; // 친구가 켤 수 있게·포트를 바꿨으면 꺼져 있는 동안 지키는 포트를 다시 맞춘다
    let next = model::read(&id).unwrap_or(next);
    let only_live = changes.as_object().is_some_and(|o| o.keys().all(|k| k == "upnp" || k == "playit"));
    json!({ "ok": true, "server": view(&next), "needsRestart": run::state_of(&id).is_some() && !only_live })
}

// 친구에게 줄 "서버 켜기" 링크 (Q). 주소는 화면이 지금 보이는 것(playit > 공유기 > 내 IP)을 준다.
#[tauri::command]
pub fn server_wake_link(id: String, address: String) -> Value {
    let Some(s) = model::read(&id) else { return fail("서버를 찾지 못했어요.") };
    if !s.remote_start || !sleep::key_ok(&s.remote_key) {
        return fail("'친구가 켤 수 있게'를 먼저 켜 주세요.");
    }
    match crate::packs::invite::wake_link(&address, &s.remote_key) {
        Some(link) => json!({ "ok": true, "link": link }),
        None => fail("서버 주소가 올바르지 않아요."),
    }
}

// 링크 바꾸기: 새 열쇠를 만들어 예전 링크로는 켤 수 없게 한다
#[tauri::command]
pub fn server_remote_new_key(id: String) -> Value {
    let changed = model::update(&id, |s| {
        s.remote_key = sleep::new_key();
        Ok(())
    });
    match changed {
        Ok(s) => json!({ "ok": true, "server": view(&s) }),
        Err(e) => fail(e),
    }
}

// 어디서나 접속(playit): 연결 상태 · 연결하기(브라우저 승인) · 취소 · 끊기
#[tauri::command]
pub fn server_playit_info() -> Value {
    playit::info()
}

#[tauri::command]
pub async fn server_playit_link(app: AppHandle) -> Value {
    playit::link(&app).await
}

#[tauri::command]
pub fn server_playit_link_cancel(app: AppHandle) {
    playit::cancel_link(&app)
}

#[tauri::command]
pub async fn server_playit_unlink(app: AppHandle) -> Value {
    playit::unlink(&app).await
}

#[tauri::command]
pub async fn server_rename(app: AppHandle, id: String, name: String) -> Value {
    server_update(app, id, json!({ "name": name })).await
}

// 서버 지우기: 꺼져 있을 때만, 폴더째 휴지통으로 (월드는 되살릴 수 없으니 영구 삭제하지 않는다).
#[tauri::command]
pub async fn server_delete(app: AppHandle, id: String) -> Value {
    if model::read(&id).is_none() {
        return fail("서버를 찾지 못했어요.");
    }
    if run::state_of(&id).is_some() {
        return fail("켜진 서버는 지울 수 없어요. 먼저 꺼 주세요.");
    }
    if run::is_installing(&id) {
        return fail("받는 중인 서버는 지울 수 없어요. 먼저 받기를 취소해 주세요.");
    }
    // 지우는 동안 켜지지 않게 잡아 둔다 (월드 작업 중이면 거절)
    let _op = match run::begin_world_op(&id) {
        Ok(g) => g,
        Err(e) => return fail(e),
    };
    // 지키던 포트와 밖으로 연 것은 늘 닫는다 (연 것이 없으면 아무 일도 없다)
    sleep::disarm(&id).await;
    upnp::close(&app, &id).await;
    playit::close(&app, &id).await;
    let dir = model::dir_of(&id); // id는 read()가 검사해서 서버 폴더 밖의 경로는 올 수 없다
    let removed = tauri::async_runtime::spawn_blocking(move || system::move_dir_to_trash_warn(&dir).map_err(|e| format!("지우지 못했어요. 다른 프로그램이 폴더를 쓰고 있을 수 있어요. ({e})")))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    match removed {
        Ok(()) => view_all(),
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub fn server_open_folder(app: AppHandle, id: String) -> String {
    if model::read(&id).is_none() {
        return "서버를 찾지 못했어요.".into();
    }
    system::open_path(&app, &model::dir_of(&id))
}

// EULA 전체 읽기: 정해진 주소 하나만 런처 밖 브라우저로 연다 (화면이 주소를 정하지 않는다).
#[tauri::command]
pub fn server_open_eula(app: AppHandle) -> Value {
    use tauri_plugin_opener::OpenerExt;
    match app.opener().open_url("https://aka.ms/MinecraftEULA", None::<&str>) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(format!("열지 못했어요. ({e})")),
    }
}

// 같은 와이파이(같은 공유기)의 친구가 들어올 때 쓸 내 PC 주소. 데이터를 보내지 않는 UDP 연결로 알아낸다 (밖으로 묻지 않는다).
#[tauri::command]
pub fn server_local_ip() -> Value {
    let ip = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("192.0.2.1:9").map(|_| s)).and_then(|s| s.local_addr()).map(|a| a.ip().to_string()).ok();
    match ip {
        Some(ip) if !ip.starts_with("0.") => json!({ "ok": true, "ip": ip }),
        _ => fail("내부 주소를 알 수 없어요."),
    }
}

// [접속하기]: 켜진 서버로 다음 게임 시작에 한 번만 바로 들어가게 걸어 둔다 (게임을 켜는 것은 화면이 한다).
// 켜져 있는(Done이 나온) 서버만 허용한다. 걸어 둔 주소는 90초 안에 게임이 켜지지 않으면 버려진다.
#[tauri::command]
pub fn server_join_arm(id: String) -> Value {
    let Some(info) = model::read(&id) else { return fail("서버를 찾지 못했어요.") };
    match run::state_of(&id) {
        Some((run::State::Running, _)) => {
            // 저장된 포트가 아니라 지금 켜져 있는 서버의 포트로 (켠 뒤 설정에서 포트를 바꿨을 수 있다)
            let address = format!("localhost:{}", run::port_of(&id).unwrap_or(info.port));
            crate::game::autoconnect::arm_join(&address);
            json!({ "ok": true, "address": address })
        }
        Some(_) => fail("서버가 아직 켜지는 중이에요. 켜진 뒤에 눌러 주세요."),
        None => fail("서버가 꺼져 있어요."),
    }
}

#[tauri::command]
pub fn server_join_disarm() {
    crate::game::autoconnect::disarm_join();
}
