// 홈 배경: 사용자의 사진·동영상을 <게임 폴더>/backgrounds 에 복사해 두고, 화면에는 mlbg 프로토콜로만 보여 준다.
// (동영상은 수백 MB라 data: 주소로 보낼 수 없고, Roaming 데이터 폴더에도 두지 않는다)
// 목록은 backgrounds/backgrounds.json. 파일 이름은 런처가 만든 id + 확장자뿐이다. 내보내기·공유 코드·문제 보고에는 넣지 않는다.
use crate::core::{jsonfile, system};
use crate::game::{instance, library, settings};
use crate::Flags;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager};

pub const FOLDER: &str = "backgrounds";
const LIST_FILE: &str = "backgrounds.json";
const SCHEME_URL: &str = "http://mlbg.localhost"; // 윈도우의 사용자 정의 프로토콜 주소. tauri.conf.json의 CSP와 같다
pub const MAX_IMAGE: u64 = 30 * 1024 * 1024;
pub const MAX_VIDEO: u64 = 2 * system::GB;
const MAX_POSTER: usize = 1024 * 1024;
const MAX_ITEMS: usize = 200;
const CHUNK: u64 = 4 * 1024 * 1024; // 한 번에 보내는 가장 큰 조각 (동영상 전체를 메모리에 올리지 않는다)
const PICK_EXT: [&str; 7] = ["jpg", "jpeg", "png", "webp", "gif", "mp4", "webm"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: String, // "image" | "video"
    pub ext: String,  // jpg·png·webp·gif·mp4·webm
    pub size: u64,
    pub source: String, // "file" | "wallpaper-engine"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub we_id: Option<String>,
    pub added: String,
    // 동영상의 가로·세로 (화면이 첫 장면을 뜰 때 알려 준다. 큰 영상 표시에 쓴다)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

static LOCK: Mutex<()> = Mutex::new(()); // 목록 파일을 읽고 고쳐 쓰는 동안
static COPYING: AtomicUsize = AtomicUsize::new(0);

// 복사하는 중에는 게임 폴더를 옮기지 않는다 (move_library.rs)
pub fn copying() -> bool {
    COPYING.load(Ordering::SeqCst) > 0
}

pub struct CopyGuard;
impl CopyGuard {
    pub fn new() -> CopyGuard {
        COPYING.fetch_add(1, Ordering::SeqCst);
        CopyGuard
    }
}
impl Drop for CopyGuard {
    fn drop(&mut self) {
        COPYING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn dir() -> PathBuf {
    library::root().join(FOLDER)
}

pub fn safe_id(id: &str) -> bool {
    crate::re!(r"^[a-z0-9-]{1,40}$").is_match(id)
}

// 프로토콜이 내보내는 파일 이름. 이 모양이 아니면 404.
pub fn safe_file_name(name: &str) -> bool {
    crate::re!(r"^[a-z0-9-]{1,40}(\.poster)?\.(jpg|png|webp|gif|mp4|webm)$").is_match(name)
}

fn kind_of(ext: &str) -> Option<&'static str> {
    match ext {
        "jpg" | "png" | "webp" | "gif" => Some("image"),
        "mp4" | "webm" => Some("video"),
        _ => None,
    }
}

// 확장자를 저장 모양으로 (jpeg → jpg). 받지 않는 것이면 None.
pub fn clean_ext(path: &Path) -> Option<&'static str> {
    let e = path.extension()?.to_str()?.to_ascii_lowercase();
    let e = if e == "jpeg" { "jpg".to_string() } else { e };
    ["jpg", "png", "webp", "gif", "mp4", "webm"].into_iter().find(|x| *x == e)
}

// 파일 첫 바이트가 확장자와 맞는지
pub fn magic_ok(ext: &str, head: &[u8]) -> bool {
    match ext {
        "jpg" => head.starts_with(&[0xFF, 0xD8, 0xFF]),
        "png" => head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "webp" => head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP",
        "mp4" => head.len() >= 8 && &head[4..8] == b"ftyp",
        "webm" => head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        _ => false,
    }
}

// 가져올 파일을 검사한다. (확장자, 크기)
pub fn check_source(path: &Path) -> Result<(&'static str, u64), String> {
    let ext = clean_ext(path).ok_or("jpg·png·webp·gif 사진과 mp4·webm 동영상만 돼요.")?;
    let meta = std::fs::metadata(path).map_err(|_| "파일을 읽지 못했어요.")?;
    if !meta.is_file() {
        return Err("파일이 아니에요.".into());
    }
    let (max, what) = if kind_of(ext) == Some("video") { (MAX_VIDEO, "동영상은 2GB") } else { (MAX_IMAGE, "사진은 30MB") };
    if meta.len() > max {
        return Err(format!("파일이 너무 커요. {what}까지 돼요."));
    }
    let mut head = [0u8; 16];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).map_err(|_| "파일을 읽지 못했어요.")?;
    if !magic_ok(ext, &head[..n]) {
        return Err(format!("확장자는 {ext}인데 내용이 달라요. 파일이 깨졌거나 이름만 바꾼 파일이에요."));
    }
    Ok((ext, meta.len()))
}

pub fn read_list(dir: &Path) -> Vec<Item> {
    let items: Vec<Item> = jsonfile::read_json_protected(&dir.join(LIST_FILE)).and_then(|v| serde_json::from_value(v["items"].clone()).ok()).unwrap_or_default();
    // 파일에 직접 적힌 이상한 값은 버린다
    items.into_iter().filter(|i| safe_id(&i.id) && kind_of(&i.ext) == Some(i.kind.as_str())).collect()
}

fn write_list(dir: &Path, items: &[Item]) -> Result<(), String> {
    jsonfile::write_json_protected(&dir.join(LIST_FILE), &json!({ "items": items }), true)
}

fn new_id() -> String {
    format!("bg-{:012x}", rand::random::<u64>() & 0xFFFF_FFFF_FFFF)
}

pub fn clean_title(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(60).collect();
    if n.is_empty() {
        "배경".into()
    } else {
        n
    }
}

// .part로 복사하다가 끝나면 이름을 바꾼다. on_progress(지금까지, 전체)
fn copy_part(from: &Path, to: &Path, total: u64, on_progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    let part = to.with_extension(format!("{}.part", to.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let r = (|| -> std::io::Result<()> {
        let mut src = std::fs::File::open(from)?;
        let mut dst = std::fs::File::create(&part)?;
        let mut buf = vec![0u8; 1024 * 1024];
        let mut done = 0u64;
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > total {
                return Err(std::io::Error::other("복사하는 동안 원본이 바뀌었어요"));
            }
            dst.write_all(&buf[..n])?;
            on_progress(done, total);
        }
        dst.flush()?;
        drop(dst);
        std::fs::rename(&part, to)
    })();
    r.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("복사하지 못했어요. ({e})")
    })
}

// 파일 하나를 배경 폴더로 가져오고 목록에 더한다.
pub fn add_file(dir: &Path, path: &Path, name: Option<&str>, source: &str, we_id: Option<String>, on_progress: &dyn Fn(u64, u64)) -> Result<Item, String> {
    let (ext, size) = check_source(path)?;
    if read_list(dir).len() >= MAX_ITEMS {
        return Err("배경이 너무 많아요. 쓰지 않는 것을 지운 뒤 다시 해 주세요.".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    system::ensure_free_space(dir, size + 100 * 1024 * 1024)?;
    let id = new_id();
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let item = Item {
        id: id.clone(),
        name: clean_title(name.unwrap_or(&stem)),
        kind: kind_of(ext).unwrap_or("image").into(),
        ext: ext.into(),
        size,
        source: source.into(),
        we_id,
        added: chrono::Utc::now().to_rfc3339(),
        width: None,
        height: None,
    };
    let target = dir.join(format!("{id}.{ext}"));
    copy_part(path, &target, size, on_progress)?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = read_list(dir);
    items.push(item.clone());
    if let Err(e) = write_list(dir, &items) {
        let _ = std::fs::remove_file(&target); // 목록에 못 적으면 남기지 않는다
        return Err(e);
    }
    Ok(item)
}

pub fn poster_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.poster.jpg"))
}

fn view(dir: &Path, i: &Item) -> Value {
    let mut v = serde_json::to_value(i).unwrap_or(Value::Null);
    v["url"] = format!("{SCHEME_URL}/{}.{}", i.id, i.ext).into();
    v["poster"] = if poster_path(dir, &i.id).is_file() { format!("{SCHEME_URL}/{}.poster.jpg", i.id).into() } else { Value::Null };
    v
}

pub fn view_all(dir: &Path) -> Value {
    let items: Vec<Value> = read_list(dir).iter().filter(|i| dir.join(format!("{}.{}", i.id, i.ext)).is_file()).map(|i| view(dir, i)).collect();
    json!({ "ok": true, "items": items })
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

pub fn moving(app: &AppHandle) -> bool {
    app.state::<Flags>().library_moving.load(Ordering::SeqCst)
}
pub const MOVING_TEXT: &str = "게임 폴더를 옮기는 중이에요. 끝난 뒤 다시 해 주세요.";

pub fn emit_progress(app: &AppHandle, name: &str, index: usize, count: usize, percent: u8) {
    let _ = app.emit("bg:progress", json!({ "name": name, "index": index, "count": count, "percent": percent }));
}

// 여러 파일을 가져온다. 안 되는 것은 이유를 모아 알려 준다.
async fn add_many(app: AppHandle, paths: Vec<PathBuf>) -> Value {
    if moving(&app) {
        return fail(MOVING_TEXT);
    }
    let dir = dir();
    let guard = CopyGuard::new();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let (mut added, mut errors) = (vec![], vec![]);
        let count = paths.len().min(20);
        for (n, p) in paths.iter().take(20).enumerate() {
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let last = std::cell::Cell::new(255u8);
            let progress = |done: u64, total: u64| {
                let pct = (done * 100 / total.max(1)) as u8;
                if pct != last.get() {
                    last.set(pct);
                    emit_progress(&app, &name, n + 1, count, pct);
                }
            };
            match add_file(&dir, p, None, "file", None, &progress) {
                Ok(i) => added.push(i.id),
                Err(e) => errors.push(format!("{name}: {e}")),
            }
        }
        let mut v = view_all(&dir);
        v["added"] = added.into();
        v["errors"] = errors.into();
        v
    })
    .await;
    r.unwrap_or_else(|e| fail(e.to_string()))
}

#[tauri::command]
pub async fn bg_list() -> Value {
    view_all(&dir())
}

#[tauri::command]
pub async fn bg_add_pick(app: AppHandle) -> Value {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("홈 배경으로 쓸 사진·동영상 선택").add_filter("사진·동영상", &PICK_EXT);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    // 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_BG_FILES=경로;경로면 고르기 창 없이 그 파일을 쓴다 (자동 시험용)
    #[cfg(debug_assertions)]
    if let Ok(list) = std::env::var("MYLAUNCHER_TEST_BG_FILES") {
        return add_many(app.clone(), list.split(';').map(PathBuf::from).collect()).await;
    }
    dlg.pick_files(move |f| {
        let _ = tx.send(f);
    });
    let Some(files) = rx.await.ok().flatten() else { return json!({ "ok": false, "canceled": true }) };
    add_many(app, files.into_iter().filter_map(|f| f.into_path().ok()).collect()).await
}

// 창에 끌어다 놓은 파일 (같은 검사)
#[tauri::command]
pub async fn bg_add_paths(app: AppHandle, paths: Vec<String>) -> Value {
    add_many(app, paths.into_iter().map(PathBuf::from).collect()).await
}

pub fn decode_poster(data_url: &str) -> Option<Vec<u8>> {
    let b64 = data_url.strip_prefix("data:image/jpeg;base64,")?;
    if b64.len() > MAX_POSTER * 4 / 3 + 4 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    (bytes.len() <= MAX_POSTER && magic_ok("jpg", &bytes)).then_some(bytes)
}

// 화면이 동영상·gif의 첫 장면을 떠서 보내 준다 (멈춘 그림)
#[tauri::command]
pub async fn bg_set_poster(app: AppHandle, id: String, data_url: String, width: Option<u32>, height: Option<u32>) -> Value {
    if moving(&app) {
        return fail(MOVING_TEXT);
    }
    let dir = dir();
    if !read_list(&dir).iter().any(|i| i.id == id && (i.kind == "video" || i.ext == "gif")) {
        return fail("배경을 찾지 못했어요.");
    }
    let Some(bytes) = decode_poster(&data_url) else { return fail("멈춘 그림을 저장하지 못했어요.") };
    if let Err(e) = std::fs::write(poster_path(&dir, &id), bytes) {
        return fail(e.to_string());
    }
    if let (Some(w @ 1..=16384), Some(h @ 1..=16384)) = (width, height) {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut items = read_list(&dir);
        if let Some(i) = items.iter_mut().find(|i| i.id == id) {
            (i.width, i.height) = (Some(w), Some(h));
            if let Err(e) = write_list(&dir, &items) {
                return fail(e);
            }
        }
    }
    view_all(&dir)
}

#[tauri::command]
pub async fn bg_rename(app: AppHandle, id: String, name: String) -> Value {
    if moving(&app) {
        return fail(MOVING_TEXT);
    }
    let dir = dir();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = read_list(&dir);
    let Some(i) = items.iter_mut().find(|i| i.id == id) else { return fail("배경을 찾지 못했어요.") };
    i.name = clean_title(&name);
    match write_list(&dir, &items) {
        Ok(()) => view_all(&dir),
        Err(e) => fail(e),
    }
}

// 지우기: 파일은 휴지통으로 보내고, 이 배경을 쓰던 전체 설정·인스턴스는 기본으로 돌린다.
#[tauri::command]
pub async fn bg_remove(app: AppHandle, id: String) -> Value {
    if moving(&app) {
        return fail(MOVING_TEXT);
    }
    let dir = dir();
    let Some(item) = read_list(&dir).into_iter().find(|i| i.id == id) else { return fail("배경을 찾지 못했어요.") };
    let file = dir.join(format!("{}.{}", item.id, item.ext));
    let poster = poster_path(&dir, &item.id);
    let removed = tauri::async_runtime::spawn_blocking(move || {
        if file.exists() {
            system::move_dir_to_trash_warn(&file)?;
        }
        if poster.exists() {
            let _ = system::move_to_trash(&poster);
        }
        Ok::<_, String>(())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    if let Err(e) = removed {
        return fail(format!("지우지 못했어요. 다른 화면에서 재생 중이면 잠시 뒤 다시 해 주세요. ({e})"));
    }
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let items: Vec<Item> = read_list(&dir).into_iter().filter(|i| i.id != id).collect();
        if let Err(e) = write_list(&dir, &items) {
            return fail(e);
        }
    }
    // 설정 파일을 못 읽었으면 기본값에 합쳐 저장하지 않는다 (원래 설정을 지키고, 쓰던 배경 표시는 다음에 정리된다)
    let loaded = settings::load_for_save();
    if let Err(e) = &loaded {
        crate::core::crash_log::write(&app, "settings-save", e);
        crate::core::logbus::log(&app, "경고: 설정 파일을 읽지 못해서 지운 배경 표시를 설정에 반영하지 않았어요.");
    }
    let mut s = loaded.clone().unwrap_or(Value::Null);
    let mut changed = false;
    if s["homeBg"] == id.as_str() {
        s["homeBg"] = "".into();
        changed = true;
    }
    // 시간대별 분위기에서 고른 배경도 비운다 (전체 설정을 따르게 된다)
    if let Some(times) = s["lookTimes"].as_object_mut() {
        for one in times.values_mut().filter_map(|t| t.as_object_mut()) {
            if one.get("bg").and_then(|b| b.as_str()) == Some(id.as_str()) {
                one.remove("bg");
                changed = true;
            }
        }
    }
    if changed && loaded.is_ok() {
        if let Err(e) = settings::save(&s) {
            crate::core::crash_log::write(&app, "settings-save", &e);
        }
    }
    for i in instance::list() {
        if i.background.as_deref() == Some(id.as_str()) {
            // 다시 읽어서 확인하고 고친다 (그 사이 다른 배경으로 바꿨으면 건드리지 않는다)
            let _ = instance::modify(&i.id, |c| {
                if c.background.as_deref() == Some(id.as_str()) {
                    c.background = None;
                }
            });
        }
    }
    view_all(&dir)
}

// 인스턴스만의 홈 배경 (없으면 전체 설정을 따른다)
#[tauri::command]
pub fn instance_set_background(id: String, background: Option<String>) -> Value {
    if instance::read(&id).is_none() {
        return fail("인스턴스를 찾지 못했어요.");
    }
    if let Some(bg) = &background {
        if !read_list(&dir()).iter().any(|x| &x.id == bg) {
            return fail("배경을 찾지 못했어요.");
        }
    }
    match instance::modify(&id, |i| i.background = background) {
        Ok(_) => json!({ "ok": true }),
        Err(e) => fail(e),
    }
}

// ---- 화면에 보여 주는 통로 (mlbg) ----

// "bytes=시작-끝" → (시작, 끝). 만족할 수 없으면 Err, 알아볼 수 없으면 Ok(None).
pub fn parse_range(header: &str, len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = header.trim().strip_prefix("bytes=") else { return Ok(None) };
    if spec.contains(',') {
        return Ok(None); // 여러 조각 요청은 받지 않는다
    }
    let Some((a, b)) = spec.split_once('-') else { return Ok(None) };
    let (start, end) = match (a.trim(), b.trim()) {
        ("", n) => {
            let Ok(n) = n.parse::<u64>() else { return Ok(None) };
            if n == 0 {
                return Err(());
            }
            (len.saturating_sub(n), len.saturating_sub(1))
        }
        (a, b) => {
            let Ok(a) = a.parse::<u64>() else { return Ok(None) };
            let b = if b.is_empty() {
                len.saturating_sub(1)
            } else {
                let Ok(b) = b.parse::<u64>() else { return Ok(None) };
                b.min(len.saturating_sub(1))
            };
            (a, b)
        }
    };
    if start >= len || start > end {
        return Err(());
    }
    Ok(Some((start, end)))
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

fn plain(status: StatusCode) -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = status;
    r
}

// 요청 경로(/이름)와 Range 머리글로 응답을 만든다. backgrounds 폴더의 정해진 모양 파일만 내보낸다.
pub fn serve(dir: &Path, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let name = path.strip_prefix('/').unwrap_or(path);
    if !safe_file_name(name) {
        return plain(StatusCode::NOT_FOUND);
    }
    let file = dir.join(name);
    // 링크는 따라가지 않는다
    let Ok(meta) = std::fs::symlink_metadata(&file) else { return plain(StatusCode::NOT_FOUND) };
    if !meta.is_file() {
        return plain(StatusCode::NOT_FOUND);
    }
    let len = meta.len();
    let range = match range.map(|r| parse_range(r, len)) {
        Some(Err(())) => {
            let mut r = plain(StatusCode::RANGE_NOT_SATISFIABLE);
            if let Ok(v) = format!("bytes */{len}").parse() {
                r.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            return r;
        }
        Some(Ok(r)) => r,
        None => None,
    };
    let (start, end) = match range {
        Some((a, b)) => (a, b.min(a + CHUNK - 1)),
        None if len > MAX_IMAGE => return plain(StatusCode::PAYLOAD_TOO_LARGE), // 큰 동영상은 조각(Range)으로만
        None => (0, len.saturating_sub(1)),
    };
    let want = if len == 0 { 0 } else { end - start + 1 };
    let mut body = Vec::with_capacity(want as usize);
    let read = std::fs::File::open(&file).and_then(|mut f| {
        f.seek(SeekFrom::Start(start))?;
        f.take(want).read_to_end(&mut body)
    });
    if read.is_err() || body.len() as u64 != want {
        return plain(StatusCode::NOT_FOUND);
    }
    let mut b = Response::builder()
        .status(if range.is_some() { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
        .header(header::CONTENT_TYPE, content_type(name))
        .header(header::CONTENT_LENGTH, want)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*") // 화면이 첫 장면을 캔버스로 뜰 수 있게
        .header("X-Content-Type-Options", "nosniff");
    if range.is_some() {
        b = b.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    b.body(body).unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR))
}

pub fn handle_request(request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
    serve(&dir(), request.uri().path(), range)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-bg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn file_name_rules() {
        for ok in ["bg-0a1b.jpg", "bg-0a1b.poster.jpg", "a.mp4", "a.webm", "a.gif", "a.webp", "a.png"] {
            assert!(safe_file_name(ok), "{ok}");
        }
        for bad in ["", "backgrounds.json", "../a.jpg", "a/b.jpg", "a\\b.jpg", "C:\\a.jpg", "A.jpg", "a.exe", "a.jpg.part", "a..jpg", "%2e%2e.jpg", "a.poster.poster.jpg"] {
            assert!(!safe_file_name(bad), "{bad}");
        }
        assert!(safe_id("bg-1") && !safe_id("") && !safe_id("a/b") && !safe_id(&"a".repeat(41)));
    }

    #[test]
    fn magic_numbers() {
        assert!(magic_ok("jpg", &[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(magic_ok("png", b"\x89PNG\r\n\x1a\n...."));
        assert!(magic_ok("gif", b"GIF89a....") && magic_ok("webp", b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(magic_ok("mp4", b"\0\0\0\x20ftypisom") && magic_ok("webm", &[0x1A, 0x45, 0xDF, 0xA3, 0]));
        assert!(!magic_ok("jpg", b"MZ\x90\0") && !magic_ok("mp4", b"MZ\x90\0\0\0\0\0") && !magic_ok("webp", b"RIFF") && !magic_ok("exe", b"MZ"));
    }

    #[test]
    fn adds_only_real_media() {
        let d = tmp("add");
        let store = d.join("backgrounds");
        let good = d.join("내 사진.JPEG");
        std::fs::write(&good, [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]).unwrap();
        let fake = d.join("virus.mp4");
        std::fs::write(&fake, b"MZ not a video").unwrap();
        let other = d.join("a.txt");
        std::fs::write(&other, b"hi").unwrap();
        let big = d.join("big.png");
        std::fs::File::create(&big).unwrap().set_len(MAX_IMAGE + 1).unwrap();
        let item = add_file(&store, &good, None, "file", None, &|_, _| {}).unwrap();
        assert_eq!((item.name.as_str(), item.ext.as_str(), item.kind.as_str(), item.size), ("내 사진", "jpg", "image", 7));
        assert!(store.join(format!("{}.jpg", item.id)).is_file());
        for p in [&fake, &other, &big, &d.join("none.jpg")] {
            assert!(add_file(&store, p, None, "file", None, &|_, _| {}).is_err(), "{p:?}");
        }
        assert_eq!(read_list(&store), vec![item]);
        assert!(std::fs::read_dir(&store).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".part")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn list_drops_hand_edited_entries() {
        let d = tmp("list");
        let bad = Item { id: "../x".into(), kind: "image".into(), ext: "jpg".into(), ..Default::default() };
        let wrong = Item { id: "a".into(), kind: "image".into(), ext: "exe".into(), ..Default::default() };
        let ok = Item { id: "b".into(), kind: "video".into(), ext: "mp4".into(), ..Default::default() };
        write_list(&d, &[bad, wrong, ok.clone()]).unwrap();
        assert_eq!(read_list(&d), vec![ok]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Ok(Some((0, 99))));
        assert_eq!(parse_range("bytes=10-19", 100), Ok(Some((10, 19))));
        assert_eq!(parse_range("bytes=90-500", 100), Ok(Some((90, 99))));
        assert_eq!(parse_range("bytes=-10", 100), Ok(Some((90, 99))));
        assert_eq!(parse_range("bytes=100-", 100), Err(()));
        assert_eq!(parse_range("bytes=20-10", 100), Err(()));
        assert_eq!(parse_range("bytes=0-", 0), Err(()));
        assert_eq!(parse_range("bytes=0-1,5-6", 100), Ok(None));
        assert_eq!(parse_range("items=0-1", 100), Ok(None));
    }

    #[test]
    fn serves_only_inside_with_ranges() {
        let d = tmp("serve");
        let store = d.join("backgrounds");
        std::fs::create_dir_all(&store).unwrap();
        let data: Vec<u8> = (0..=255).collect();
        std::fs::write(store.join("a.mp4"), &data).unwrap();
        std::fs::write(d.join("secret.jpg"), b"secret").unwrap();

        let all = serve(&store, "/a.mp4", None);
        assert_eq!((all.status(), all.body().len(), all.headers()["content-type"].to_str().unwrap()), (StatusCode::OK, 256, "video/mp4"));
        for (range, first, len, text) in [("bytes=0-9", 0u8, 10usize, "bytes 0-9/256"), ("bytes=100-109", 100, 10, "bytes 100-109/256"), ("bytes=250-", 250, 6, "bytes 250-255/256")] {
            let r = serve(&store, "/a.mp4", Some(range));
            assert_eq!((r.status(), r.body()[0], r.body().len(), r.headers()["content-range"].to_str().unwrap()), (StatusCode::PARTIAL_CONTENT, first, len, text));
        }
        assert_eq!(serve(&store, "/a.mp4", Some("bytes=999-")).status(), StatusCode::RANGE_NOT_SATISFIABLE);
        for bad in ["/../secret.jpg", "/..%2Fsecret.jpg", "/secret.jpg", "/backgrounds.json", "/C:/Windows/win.ini", "//a.mp4", "/"] {
            assert_eq!(serve(&store, bad, None).status(), StatusCode::NOT_FOUND, "{bad}");
        }
        // 링크는 내보내지 않는다 (권한이 없어 링크를 못 만드는 PC에서는 건너뛴다)
        if std::os::windows::fs::symlink_file(d.join("secret.jpg"), store.join("link.jpg")).is_ok() {
            assert_eq!(serve(&store, "/link.jpg", None).status(), StatusCode::NOT_FOUND);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn big_file_is_sent_in_chunks() {
        let d = tmp("chunk");
        std::fs::File::create(d.join("a.webm")).unwrap().set_len(MAX_IMAGE + 10).unwrap();
        assert_eq!(serve(&d, "/a.webm", None).status(), StatusCode::PAYLOAD_TOO_LARGE);
        let r = serve(&d, "/a.webm", Some("bytes=0-"));
        assert_eq!((r.status(), r.body().len() as u64), (StatusCode::PARTIAL_CONTENT, CHUNK));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn poster_must_be_small_jpeg() {
        let enc = |b: &[u8]| format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b));
        assert!(decode_poster(&enc(&[0xFF, 0xD8, 0xFF, 0])).is_some());
        assert!(decode_poster(&enc(b"MZ")).is_none());
        assert!(decode_poster(&enc(&vec![0xFF; MAX_POSTER + 10])).is_none());
        assert!(decode_poster("data:image/png;base64,AAAA").is_none());
    }
}
