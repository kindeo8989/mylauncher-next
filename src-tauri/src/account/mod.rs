// 로그인·스킨 창구 (기존 ipc/account.js). 화면에는 이름과 UUID만 돌려주고 토큰은 보내지 않는다.
pub mod auth;
pub mod skin;
pub mod skin_change;

use crate::core::{logbus, paths};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
#[cfg(windows)]
use webview2_com::{
    ClearBrowsingDataCompletedHandler,
    Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile2, ICoreWebView2_13},
};
#[cfg(windows)]
use windows_core::Interface;

// 로그인 창 전용 저장소 폴더 (꺼도 남음). 한 번 로그인한 계정이 다음부터 "계정 선택" 목록에 뜬다. 런처 화면과는 섞이지 않는다.
fn login_browser_dir() -> std::path::PathBuf {
    paths::user_data().join("ms-login-webview")
}

fn skin_cache() -> std::path::PathBuf {
    paths::user_data().join("skin-cache")
}

#[tauri::command]
pub async fn auth_status() -> Value {
    // 개발용 빌드에서만: 로그인한 화면을 볼 수 있게 시험용 이름으로 로그인한 것처럼 답한다 (배포판에는 이 코드가 없다)
    #[cfg(debug_assertions)]
    if let Ok(name) = std::env::var("MYLAUNCHER_TEST_OFFLINE") {
        return json!({ "name": name, "id": "00000000000040008000000000000001" });
    }
    let saved = auth::load_for(&auth::get_provider());
    json!({ "name": saved.as_ref().and_then(|s| s.name.clone()), "id": saved.and_then(|s| s.id) })
}

#[tauri::command]
pub async fn auth_skin() -> Value {
    let id = auth::load_for(&auth::get_provider()).and_then(|s| s.id).unwrap_or_default();
    skin::load_skin(&id, skin_cache()).await
}

#[tauri::command]
pub async fn players_skin(uuid: String) -> Value {
    skin::load_skin(&uuid, skin_cache()).await
}

// 스킨 바꾸기 (K, skin_change.rs). 돌려주는 값은 그 파일의 설명대로
#[tauri::command]
pub async fn skin_pick(app: AppHandle) -> Value {
    skin_change::pick(&app).await
}

#[tauri::command]
pub async fn skin_apply(source: Value, variant: String) -> Value {
    skin_change::apply(&source, &variant, &skin_cache()).await
}

#[tauri::command]
pub async fn skin_reset(force: bool) -> Value {
    skin_change::reset(&skin_cache(), force).await
}

#[tauri::command]
pub async fn skin_recent() -> Value {
    skin_change::recent()
}

// 기본 스킨 9개 (마인크래프트 jar 안의 그림)
#[tauri::command]
pub async fn skin_defaults() -> Value {
    tauri::async_runtime::spawn_blocking(skin_change::defaults).await.unwrap_or_else(|_| serde_json::json!({ "ok": true, "list": [] }))
}

static LOGIN_RUNNING: Mutex<bool> = Mutex::new(false);

// 로그인 창을 띄워 코드를 받는다. 창이 마이크로소프트가 아닌 사이트로 가려 하면 막는다.
async fn ask_login_window(app: &AppHandle, auth_url: &str, state: String, redirect_uri: &'static str) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let send = {
        let tx = tx.clone();
        move |r: Result<String, String>| {
            if let Some(s) = tx.lock().unwrap().take() {
                let _ = s.send(r);
            }
        }
    };
    let send_nav = send.clone();
    let mut builder = WebviewWindowBuilder::new(app, "ms-login", WebviewUrl::External(auth_url.parse().map_err(|e| format!("{e}"))?))
        .title("마이크로소프트 로그인")
        .inner_size(520.0, 700.0)
        .center()
        .data_directory(login_browser_dir())
        .on_navigation(move |url| match auth::parse_redirect(url.as_str(), &state, redirect_uri) {
            Ok(Some(code)) => {
                send_nav(Ok(code));
                false // 의미 없는 마무리 페이지를 실제로 열지 않는다
            }
            Ok(None) => auth::is_allowed_login_url(url.as_str()), // 마이크로소프트가 아닌 사이트로는 이동하지 않는다
            Err(e) => {
                send_nav(Err(e));
                false
            }
        });
    if let Some(main) = app.get_webview_window("main") {
        builder = builder.parent(&main).map_err(|e| e.to_string())?;
    }
    let win = builder.build().map_err(|e| e.to_string())?;
    let send_close = send.clone();
    win.on_window_event(move |ev| {
        if let WindowEvent::Destroyed = ev {
            send_close(Err("로그인 창이 닫혔어요.".into()));
        }
    });
    let result = rx.await.unwrap_or_else(|_| Err("로그인 창이 닫혔어요.".into()));
    let _ = win.close();
    result
}

#[tauri::command]
pub async fn auth_login(app: AppHandle) -> Value {
    {
        let mut running = LOGIN_RUNNING.lock().unwrap();
        if *running {
            return json!({ "ok": false, "cancelled": true, "name": auth::load_for(&auth::get_provider()).and_then(|s| s.name) });
        }
        *running = true;
    }
    let log = |t: &str| logbus::log(&app, t);
    let result = do_login(&app, &log).await;
    *LOGIN_RUNNING.lock().unwrap() = false;
    // 돌려주는 값: { ok, name, error?, cancelled? } (cancelled: 사용자가 로그인 창을 직접 닫음)
    match result {
        Ok(name) => json!({ "ok": true, "name": name }),
        Err(text) => {
            log(&text); // 앱 ID가 막혔으면 쉬운 안내, 아니면 긴 글자를 가린 오류 내용
            let cancelled = text.contains("로그인 창이 닫혔어요");
            json!({ "ok": false, "cancelled": cancelled, "error": text, "name": auth::load_for(&auth::get_provider()).and_then(|s| s.name) })
        }
    }
}

async fn do_login(app: &AppHandle, log: &(dyn Fn(&str) + Sync)) -> Result<String, String> {
    let p = auth::get_provider();
    let pkce = auth::create_pkce();
    log(&format!("Microsoft 로그인 창을 열어요... ({})", if p.id == "official" { "공식 런처 앱 ID 방식" } else { "내 앱 ID 방식" }));
    let code = ask_login_window(app, &auth::build_auth_url(&p, &pkce), pkce.state.clone(), p.redirect_uri).await.map_err(|e| format!("로그인 오류: {}", auth::mask_secrets(&e)))?;
    log("로그인 확인 중... (Xbox → 마인크래프트)");
    let client = crate::core::http::client();
    let mut params = vec![("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", p.redirect_uri)];
    if p.pkce {
        params.push(("code_verifier", &pkce.verifier));
    }
    let ms = auth::token_request(&client, &p, &params).await.map_err(|e| auth::login_error_text(&e))?;
    let session = auth::login_minecraft(&client, &p, ms["access_token"].as_str().unwrap_or(""), log, true).await.map_err(|e| auth::login_error_text(&e))?;
    auth::save_login(&auth::Saved { provider: p.id.into(), refresh_token: ms["refresh_token"].as_str().unwrap_or("").into(), name: Some(session.name.clone()), id: Some(session.id.clone()) })
        .map_err(|e| format!("로그인 오류: {e}"))?;
    log(&format!("로그인 성공: {}", session.name));
    Ok(session.name)
}

// 저장된 계정 목록 (J). 화면에는 이름과 UUID만 (refresh token은 절대 보내지 않는다)
// 돌려주는 값: { active: UUID|null, list: [{ id, name }] }
#[tauri::command]
pub async fn auth_list() -> Value {
    let p = auth::get_provider();
    let store = auth::load_store();
    let list: Vec<Value> = store.list.iter().filter(|s| s.provider == p.id && s.id.is_some()).map(|s| json!({ "id": s.id, "name": s.name })).collect();
    let active = auth::active_of(&store).filter(|s| s.provider == p.id).and_then(|s| s.id.clone());
    json!({ "active": active, "list": list })
}

// 계정 바꾸기: 목록에 있는 UUID만. 게임이 켜져 있거나 받는 중이면 거부한다.
#[tauri::command]
pub async fn auth_switch(id: String) -> Value {
    if crate::game::is_running() {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중에는 계정을 바꿀 수 없어요." });
    }
    match auth::switch(&id) {
        Ok(()) => {
            let mut v = auth_list().await;
            v["ok"] = json!(true);
            v
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 로그아웃: 저장한 열쇠를 지운다 (id가 있으면 그 계정만, 없으면 지금 계정). clear_browser가 true일 때만(사용자가 "계정 기록도 지우기"를 체크했을 때만) 로그인 창 기록도 지운다.
// 돌려주는 값: { name: null, error?, warning? } (error: 로그아웃 안 됨, warning: 로그아웃은 됐지만 뒷정리를 다 못 함)
#[tauri::command]
pub async fn auth_logout(app: AppHandle, clear_browser: bool, id: Option<String>) -> Value {
    // id는 받은 그대로 넘긴다. 목록에 없다고 None으로 바꾸면 지금 계정(다른 계정)이 로그아웃된다.
    // 저장 파일에 쓰지 못하면 오류를 화면에 알린다 (그때는 로그인 창 기록도 지우지 않는다: 아직 로그인 상태라서)
    let mut warnings: Vec<String> = match auth::remove(id.as_deref()) {
        Ok(w) => w.into_iter().collect(),
        Err(e) => return json!({ "name": null, "error": e }),
    };
    if clear_browser {
        if let Err(e) = clear_login_browser(&app).await {
            eprintln!("로그아웃 중 오류: {e}");
            warnings.push("로그아웃했지만 마이크로소프트 계정 기록은 지우지 못했을 수 있어요. 잠시 뒤 다시 로그인했다가 로그아웃하면서 지워 주세요.".into());
        }
    }
    if warnings.is_empty() {
        json!({ "name": null })
    } else {
        json!({ "name": null, "warning": warnings.join(" ") })
    }
}

static CLEAR_RUNNING: AtomicBool = AtomicBool::new(false);

// 어느 길로 끝나도 "지우는 중" 표시를 푼다
struct ClearGuard;
impl Drop for ClearGuard {
    fn drop(&mut self) {
        CLEAR_RUNNING.store(false, Ordering::SeqCst);
    }
}

// 로그인 창 저장소의 쿠키·저장 데이터를 모두 지운다. 그 저장소를 쓰는 보이지 않는 창을 잠깐 만들어 지우게 하고, 끝났다는 답을 받은 뒤에 닫는다.
async fn clear_login_browser(app: &AppHandle) -> Result<(), String> {
    if CLEAR_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("계정 기록을 이미 지우는 중이에요.".into());
    }
    let _guard = ClearGuard;
    if let Some(w) = app.get_webview_window("ms-login") {
        let _ = w.close();
    }
    let win =
        WebviewWindowBuilder::new(app, "ms-login-clear", WebviewUrl::External("about:blank".parse().unwrap())).visible(false).data_directory(login_browser_dir()).build().map_err(|e| e.to_string())?;
    let r = clear_browsing_data(&win).await;
    let _ = win.close();
    r
}

// Tauri의 clear_all_browsing_data는 끝나기를 기다리지 않아서 WebView2를 직접 부른다. 10초까지만 기다린다.
#[cfg(windows)]
async fn clear_browsing_data(win: &WebviewWindow) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let send = move |r: windows_core::Result<()>| {
        if let Some(s) = tx.lock().unwrap().take() {
            let _ = s.send(r.map_err(|e| e.to_string()));
        }
    };
    win.with_webview(move |webview| {
        let done = send.clone();
        let started = (|| unsafe {
            let profile = webview.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile2>()?;
            profile.ClearBrowsingDataAll(&ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                done(result);
                Ok(())
            })))
        })();
        if let Err(e) = started {
            send(Err(e));
        }
    })
    .map_err(|e| e.to_string())?;
    match tokio::time::timeout(Duration::from_secs(10), rx).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err("지우기 결과를 받지 못했어요.".into()),
        Err(_) => Err("지우기가 10초 안에 끝나지 않았어요.".into()),
    }
}

#[cfg(not(windows))]
async fn clear_browsing_data(win: &WebviewWindow) -> Result<(), String> {
    win.clear_all_browsing_data().map_err(|e| e.to_string())
}
