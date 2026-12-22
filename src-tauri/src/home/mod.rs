// 홈 화면 창구 (기존 ipc/home.js): 서버 상태, 연결 진단, 공지(소식), 패치노트.
pub mod background;
pub mod card_duel;
pub mod minecraft;
pub mod net;
pub mod notices;
pub mod patchnotes;
pub mod server;
pub mod wallpaper_engine;

use crate::core::paths;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

static LAST_SERVER_REASON: Mutex<Option<String>> = Mutex::new(None);
static LAST_NOTICES: Mutex<Option<Value>> = Mutex::new(None);
static IMAGES_RUNNING: AtomicBool = AtomicBool::new(false);

// 서버 상태 확인. 주소는 화면에서 받지 않고 항상 고정된 서버만 확인한다.
#[tauri::command]
pub async fn server_status() -> Value {
    let (host, port) = crate::update::config::server_address();
    let mut status = server::check(&host, port).await;
    // 상태가 바뀔 때만 한 줄 남긴다 (30초마다 같은 줄이 쌓이지 않게).
    let key = if status["online"] == true { "online".to_string() } else { status["reason"].as_str().unwrap_or("").to_string() };
    let mut last = LAST_SERVER_REASON.lock().unwrap();
    if last.as_deref() != Some(key.as_str()) {
        println!("서버 상태: {}", if key == "online" { "온라인".into() } else { format!("오프라인({key})") });
        *last = Some(key);
    }
    status["address"] = host.clone().into();
    status
}

#[tauri::command]
pub async fn net_check() -> Value {
    let mut r = net::run_checks().await;
    r["lines"] = json!(net::format_report(&r));
    r
}

fn notice_image_dir() -> std::path::PathBuf {
    paths::user_data().join("notice-images")
}

// GitHub·Supabase 공지에 모드팩·런처의 가장 최신 업데이트를 "업데이트" 소식으로 더하고 순서를 정리한다.
async fn load_news_feed() -> Value {
    let pdir = paths::user_data().join("patchnotes");
    let cache = paths::user_data().join("notices-cache.json");
    let (mut result, mods, launcher) = tokio::join!(notices::load_notices(&cache), patchnotes::load("mods", None, &pdir, false), patchnotes::load("launcher", None, &pdir, false));
    let mut list: Vec<Value> = result["notices"].as_array().cloned().unwrap_or_default();
    list.extend(notices::update_notice("mods", mods["entries"].get(0), mods["publishedAt"].as_i64()));
    list.extend(notices::update_notice("launcher", launcher["entries"].get(0), launcher["publishedAt"].as_i64()));
    result["notices"] = json!(notices::order_notices(list));
    // 코드가 있는 공지 중 가장 최근 것의 모드팩 (홈 맨 앞 카드). 공지를 못 받았으면 저장해 둔 공지에서 찾는다.
    result["featuredPack"] = notices::featured_pack(result["notices"].as_array().map(|a| a.as_slice()).unwrap_or(&[]));
    result
}

fn with_images(r: &Value) -> Value {
    let mut out = r.clone();
    out["notices"] = json!(notices::attach_cached_images(r["notices"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), &notice_image_dir()));
    out
}

// 공지 가져오기. 사진은 글보다 늦게 도착해도 되게, 글을 먼저 보내고 사진은 뒤에서 받는다. 사진이 저장되면 화면에 알린다.
#[tauri::command]
pub async fn notices_list(app: AppHandle, cached_only: bool) -> Value {
    if cached_only {
        if let Some(r) = LAST_NOTICES.lock().unwrap().as_ref() {
            return with_images(r);
        }
    }
    let result = load_news_feed().await;
    *LAST_NOTICES.lock().unwrap() = Some(result.clone());
    let list = result["notices"].as_array().cloned().unwrap_or_default();
    if result["ok"] == true || result["fromCache"] == true {
        let keep: Vec<String> = list.iter().filter_map(|n| n["image"].as_str().map(String::from)).collect();
        notices::prune_images(&notice_image_dir(), &keep);
    }
    let missing = notices::missing_image_ids(&list, &notice_image_dir());
    if !missing.is_empty() && !IMAGES_RUNNING.swap(true, Ordering::SeqCst) {
        tauri::async_runtime::spawn(async move {
            let a = app.clone();
            notices::download_missing_images(missing, notice_image_dir(), move || {
                let _ = a.emit("notices:updated", ());
            })
            .await;
            IMAGES_RUNNING.store(false, Ordering::SeqCst);
        });
    }
    with_images(&result)
}

// "자세히 보기": 화면은 공지 번호만 보내고, 주소는 지금 받아 둔 공지에서 직접 찾는다. https만 기본 브라우저로 연다.
// 목록에 없는 사이트는 confirmed=false일 때 열지 않고 사이트 이름을 돌려준다 (화면이 한 번 묻는다).
#[tauri::command]
pub fn notices_open_link(app: AppHandle, id: Value, confirmed: Option<bool>) -> Value {
    let link = (id.is_i64() || id.is_u64())
        .then(|| LAST_NOTICES.lock().unwrap().as_ref().and_then(|r| r["notices"].as_array().and_then(|a| a.iter().find(|n| n["id"] == id)).and_then(|n| notices::clean_link(&n["link"]))))
        .flatten();
    let Some(link) = link else { return json!({ "ok": false, "error": "열 수 있는 링크가 없어요." }) };
    crate::packs::open_checked(&app, link, confirmed == Some(true))
}

#[tauri::command]
pub async fn patchnotes_get(kind: String, fresh: bool, id: Option<String>) -> Value {
    patchnotes::load(&kind, id.as_deref(), &paths::user_data().join("patchnotes"), fresh).await
}
