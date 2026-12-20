// 스크린샷 (기존 game/instances/screenshots.js + ipc/screenshots.js): 목록, 작은 미리보기, 사진 앱으로 열기, 폴더 열기.
// 화면에서 온 파일 이름은 믿지 않는다: 안전한 이름 모양이고 이 폴더 안에 실제로 있는 파일일 때만 쓴다.
use crate::game::library;
use crate::core::system;
use base64::Engine;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::AppHandle;

const MAX_SHOTS: usize = 500;
const THUMB_WIDTH: u32 = 320;
const PHOTO_WIDTH: u32 = 1600; // 홈 배경
const THUMB_CACHE_MAX: usize = 300;

fn safe_re() -> &'static Regex {
    crate::re!(r"(?i)^[A-Za-z0-9._()\- ]{1,120}\.png$")
}

fn dir() -> PathBuf {
    library::game_dir().join("screenshots")
}

pub fn list(dir: &Path) -> Vec<Value> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let re = safe_re();
    let mut shots: Vec<(String, u64, i64)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !re.is_match(&name) || name.contains("..") {
                return None;
            }
            let m = e.metadata().ok()?;
            let mt = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
            m.is_file().then_some((name, m.len(), mt))
        })
        .collect();
    shots.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    shots.into_iter().take(MAX_SHOTS).map(|(n, s, m)| json!({ "name": n, "size": s, "mtimeMs": m })).collect()
}

pub fn resolve(dir: &Path, name: &str) -> Option<PathBuf> {
    if !safe_re().is_match(name) || name.contains("..") {
        return None;
    }
    let file = dir.join(name);
    (file.parent() == Some(dir) && file.is_file()).then_some(file)
}

static THUMBS: Mutex<VecDeque<(String, String)>> = Mutex::new(VecDeque::new());

pub(super) fn make_thumb(file: &Path) -> Option<String> {
    make_jpeg(file, THUMB_WIDTH)
}

// 가로 width 이하의 JPEG(data URL)
fn make_jpeg(file: &Path, width: u32) -> Option<String> {
    let img = crate::core::img::open_file(file, crate::core::img::PHOTO)?; // 8K까지는 열고, 거대한 거짓 그림은 거른다
    let small = if img.width() > width { img.resize(width, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(vec![]);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&small.to_rgb8()).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner())))
}

#[tauri::command]
pub fn screenshots_list() -> Vec<Value> {
    list(&dir())
}

// 미리보기: 가로 320px 작은 JPEG(data URL). 같은 파일은 다시 만들지 않으려고 최근 300장을 기억한다.
#[tauri::command]
pub async fn screenshots_thumb(name: String) -> Option<String> {
    thumb_in(dir(), name).await
}

// 폴더를 지정해서 미리보기를 만든다 (인스턴스 관리 화면의 스크린샷 탭도 쓴다)
pub(super) async fn thumb_in(dir: PathBuf, name: String) -> Option<String> {
    let file = resolve(&dir, &name)?;
    let m = std::fs::metadata(&file).ok()?;
    let mt = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    let key = format!("{}:{name}:{}:{mt}", dir.display(), m.len());
    if let Some((_, url)) = THUMBS.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return Some(url.clone());
    }
    let url = tauri::async_runtime::spawn_blocking(move || make_thumb(&file)).await.ok()??;
    let mut c = THUMBS.lock().unwrap();
    c.push_back((key, url.clone()));
    while c.len() > THUMB_CACHE_MAX {
        c.pop_front();
    }
    Some(url)
}

// 가장 최근 스크린샷 한 장 (홈 배경: wide면 가로 1600, 아니면 미리보기 크기). 없으면 None
pub(super) async fn latest_photo(dir: PathBuf, wide: bool) -> Option<String> {
    let name = list(&dir).first()?["name"].as_str()?.to_string();
    if !wide {
        return thumb_in(dir, name).await;
    }
    let file = resolve(&dir, &name)?;
    tauri::async_runtime::spawn_blocking(move || make_jpeg(&file, PHOTO_WIDTH)).await.ok()?
}

#[tauri::command]
pub fn screenshots_open(app: AppHandle, name: String) -> String {
    match resolve(&dir(), &name) {
        Some(f) => system::open_path(&app, &f),
        None => "파일을 찾지 못했어요.".into(),
    }
}

#[tauri::command]
pub fn screenshots_open_folder(app: AppHandle) -> String {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    system::open_path(&app, &d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_and_resolve() {
        let d = std::env::temp_dir().join(format!("mlw-shot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("2026-10-22_01.23.45.png"), b"x").unwrap();
        std::fs::write(d.join("evil.exe"), b"x").unwrap();
        assert_eq!(list(&d).len(), 1);
        assert!(resolve(&d, "2026-10-22_01.23.45.png").is_some());
        assert!(resolve(&d, "../2026.png").is_none());
        assert!(resolve(&d, "evil.exe").is_none());
        let _ = std::fs::remove_dir_all(d);
    }
}
