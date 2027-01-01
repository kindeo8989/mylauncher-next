// Wallpaper Engine에 받아 둔 배경 중 "동영상형"만 런처 배경 폴더로 복사해 온다.
// 장면형(scene.pkg)은 전용 그림 엔진이 있어야 하고, 웹형·프로그램형은 남이 만든 코드를 돌려야 해서 가져오지 않는다.
// 원본은 읽기만 하고 링크(심볼릭 링크·정션)는 따라가지 않는다. project.json의 파일 이름은 믿지 않는다(그 폴더 안인지 확인).
// 화면은 경로를 모르고 마지막으로 찾은 목록의 번호만 보낸다.
// 창작마당 배경은 만든 사람의 것이라 이 PC에서만 쓴다: 내보내기·공유 코드·문제 보고에 넣지 않는다.
use super::background;
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

const APP_ID: &str = "431960";
const MAX_PROJECT_JSON: u64 = 1024 * 1024;
const MAX_ITEMS: usize = 2000;
const MAX_PREVIEW_FILE: u64 = 8 * 1024 * 1024;
const MAX_PREVIEW_URL: usize = 300 * 1024;
const PREVIEW_WIDTH: u32 = 320;

#[derive(Clone, Debug)]
pub struct Found {
    pub dir: PathBuf,
    pub we_id: String, // 배경 폴더 이름 (창작마당 번호)
    pub title: String,
    pub kind: String, // video | scene | web | application | other
    pub file: String, // project.json의 file (동영상형만)
    pub preview: String,
    pub size: u64,
    pub reason: Option<&'static str>, // 가져올 수 없는 이유
}

static SCAN: Mutex<Vec<Found>> = Mutex::new(Vec::new());

fn is_reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0 // 심볼릭 링크·폴더 연결(정션)
}

fn plain_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.is_dir() && !is_reparse(&m)).unwrap_or(false)
}

// 레지스트리의 Steam 설치 위치
fn steam_path() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(r"Software\Valve\Steam"), wide("SteamPath"));
    let mut buf = [0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes) };
    if r != 0 {
        return None;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
    let p = PathBuf::from(String::from_utf16_lossy(&buf[..end]).replace('/', "\\"));
    p.is_absolute().then_some(p)
}

// libraryfolders.vdf에서 "path" "D:\\SteamLibrary" 줄만 읽는다. 드라이브 글자로 시작하는 곳만:
// 남이 준 폴더를 골랐을 때 그 안에 적힌 네트워크 주소(\\서버\…)를 열면 윈도우가 그 서버에 로그인하려 한다
pub fn parse_library_folders(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("\"path\""))
        .filter_map(|rest| rest.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(|v| PathBuf::from(v.replace("\\\\", "\\")))
        .filter(|p| p.is_absolute() && matches!(p.components().next(), Some(Component::Prefix(x)) if matches!(x.kind(), Prefix::Disk(_))))
        .collect()
}

// 배경 폴더들이 모여 있는 곳 (창작마당 구독 + 직접 만든 것)
fn roots_of_steamapps(steamapps: &Path) -> Vec<PathBuf> {
    vec![steamapps.join("workshop").join("content").join(APP_ID), steamapps.join("common").join("wallpaper_engine").join("projects").join("myprojects")]
}

fn steam_roots(steam: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam.to_path_buf()];
    let vdf = steam.join("steamapps").join("libraryfolders.vdf");
    if std::fs::metadata(&vdf).map(|m| m.len() <= MAX_PROJECT_JSON).unwrap_or(false) {
        libs.extend(parse_library_folders(&std::fs::read_to_string(&vdf).unwrap_or_default()));
    }
    let mut seen = std::collections::HashSet::new();
    libs.into_iter().filter(|l| seen.insert(l.to_string_lossy().to_lowercase())).flat_map(|l| roots_of_steamapps(&l.join("steamapps"))).collect()
}

// 사용자가 고른 폴더: Steam 폴더·steamapps·wallpaper_engine·배경 모음 폴더·배경 하나 중 무엇이든
fn picked_projects(dir: &Path) -> Vec<PathBuf> {
    if dir.join("project.json").is_file() {
        return vec![dir.to_path_buf()];
    }
    let mut roots = if dir.join("steamapps").is_dir() { steam_roots(dir) } else { vec![] };
    roots.extend(roots_of_steamapps(dir));
    roots.push(dir.join("projects").join("myprojects"));
    roots.push(dir.to_path_buf());
    projects_in(&roots)
}

// 모음 폴더들 바로 아래의 배경 폴더들
fn projects_in(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for r in roots {
        let Ok(rd) = std::fs::read_dir(r) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if plain_dir(&p) && p.join("project.json").is_file() && seen.insert(p.to_string_lossy().to_lowercase()) {
                out.push(p);
                if out.len() >= MAX_ITEMS {
                    return out;
                }
            }
        }
    }
    out
}

// 폴더 안의 파일만 돌려준다: "..", 절대 경로, 중간의 링크는 거절
pub fn inside_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let rel = Path::new(name);
    if name.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let mut p = dir.to_path_buf();
    for c in rel.components() {
        p.push(c);
        if is_reparse(&std::fs::symlink_metadata(&p).ok()?) {
            return None;
        }
    }
    let (real, base) = (std::fs::canonicalize(&p).ok()?, std::fs::canonicalize(dir).ok()?);
    (real.starts_with(&base) && real.is_file()).then_some(p)
}

pub fn read_project(dir: &Path) -> Option<Found> {
    let path = inside_file(dir, "project.json")?;
    if std::fs::metadata(&path).ok()?.len() > MAX_PROJECT_JSON {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let v: Value = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).ok()?;
    let we_id: String = dir.file_name()?.to_string_lossy().chars().filter(|c| !c.is_control()).take(80).collect();
    let kind = match v["type"].as_str().map(str::to_ascii_lowercase).as_deref() {
        Some("video") => "video",
        Some("scene") => "scene",
        Some("web") => "web",
        Some("application") => "application",
        _ => "other",
    };
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut f = Found {
        dir: dir.to_path_buf(),
        title: background::clean_title(v["title"].as_str().unwrap_or(&we_id)),
        we_id,
        kind: kind.into(),
        file: text("file"),
        preview: text("preview"),
        size: 0,
        reason: None,
    };
    if f.preview.is_empty() {
        f.preview = ["preview.jpg", "preview.gif", "preview.png"].into_iter().find(|n| dir.join(n).is_file()).unwrap_or("").into();
    }
    f.reason = match kind {
        "video" => match inside_file(dir, &f.file) {
            None => Some("동영상 파일을 찾지 못했어요"),
            Some(p) if !matches!(background::clean_ext(&p), Some("mp4" | "webm")) => Some("mp4·webm 동영상만 가져올 수 있어요"),
            Some(p) => {
                f.size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                (f.size > background::MAX_VIDEO).then_some("2GB가 넘어서 가져올 수 없어요")
            }
        },
        "scene" => Some("장면형은 Wallpaper Engine에서만 움직여요"),
        "web" => Some("웹형은 남이 만든 프로그램을 돌려야 해서 가져오지 않아요"),
        "application" => Some("프로그램형은 안전을 위해 가져오지 않아요"),
        _ => Some("알 수 없는 종류예요"),
    };
    Some(f)
}

pub fn scan_dirs(dirs: &[PathBuf]) -> Vec<Found> {
    let mut out: Vec<Found> = dirs.iter().filter_map(|d| read_project(d)).collect();
    out.sort_by(|a, b| a.reason.is_some().cmp(&b.reason.is_some()).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    out
}

// 찾은 목록을 기억하고 화면에 보낼 모양으로. 이미 가져온 것은 imported
fn publish(found: Vec<Found>) -> Value {
    let have: std::collections::HashSet<String> = background::read_list(&background::dir()).into_iter().filter_map(|i| i.we_id).collect();
    let items: Vec<Value> = found
        .iter()
        .enumerate()
        .map(|(n, f)| json!({ "id": n, "title": f.title, "type": f.kind, "supported": f.reason.is_none(), "reason": f.reason, "size": f.size, "imported": have.contains(&f.we_id) }))
        .collect();
    *SCAN.lock().unwrap_or_else(|e| e.into_inner()) = found;
    json!({ "ok": true, "items": items })
}

// 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_WE_DIR=폴더면 Steam 대신 그 폴더를 본다 (자동 시험용)
fn test_dir() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os("MYLAUNCHER_TEST_WE_DIR").map(PathBuf::from)
    } else {
        None
    }
}

#[tauri::command]
pub async fn bg_we_scan() -> Value {
    let r = tauri::async_runtime::spawn_blocking(|| {
        let dirs = match test_dir() {
            Some(d) => picked_projects(&d),
            None => steam_path().map(|s| projects_in(&steam_roots(&s))).unwrap_or_default(),
        };
        publish(scan_dirs(&dirs))
    })
    .await;
    r.unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }))
}

// 자동으로 못 찾았을 때 직접 고른다
#[tauri::command]
pub async fn bg_we_pick_folder(app: AppHandle) -> Value {
    use tauri_plugin_dialog::DialogExt;
    let picked = match test_dir() {
        Some(d) => Some(d),
        None => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let mut dlg = app.dialog().file().set_title("Wallpaper Engine 배경이 있는 폴더 선택");
            if let Some(w) = app.get_webview_window("main") {
                dlg = dlg.set_parent(&w);
            }
            dlg.pick_folder(move |f| {
                let _ = tx.send(f);
            });
            rx.await.ok().flatten().and_then(|f| f.into_path().ok())
        }
    };
    let Some(dir) = picked else { return json!({ "ok": false, "canceled": true }) };
    let r = tauri::async_runtime::spawn_blocking(move || {
        let found = scan_dirs(&picked_projects(&dir));
        if found.is_empty() {
            return json!({ "ok": false, "error": "이 폴더에서 Wallpaper Engine 배경을 찾지 못했어요." });
        }
        publish(found)
    })
    .await;
    r.unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }))
}

// 미리보기 그림을 작은 jpeg data 주소로 (gif는 첫 장면). 너무 크거나 못 읽으면 없음
pub fn preview_url(path: &Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > MAX_PREVIEW_FILE {
        return None;
    }
    let img = crate::core::img::open_file(path, crate::core::img::PREVIEW)?;
    let img = if img.width() > PREVIEW_WIDTH { img.resize(PREVIEW_WIDTH, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 75).encode_image(&img.to_rgb8()).ok()?;
    let url = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner()));
    (url.len() <= MAX_PREVIEW_URL).then_some(url)
}

fn found_at(id: usize) -> Option<Found> {
    SCAN.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
}

#[tauri::command]
pub async fn bg_we_preview(id: usize) -> Option<String> {
    let f = found_at(id)?;
    tauri::async_runtime::spawn_blocking(move || preview_url(&inside_file(&f.dir, &f.preview)?)).await.ok()?
}

// 고른 것들을 하나씩 복사한다. 멈춘 그림은 화면이 동영상 첫 장면으로 만든다 (WE 미리보기는 작고 비율이 달라서)
#[tauri::command]
pub async fn bg_we_import(app: AppHandle, ids: Vec<usize>) -> Value {
    if background::moving(&app) {
        return json!({ "ok": false, "error": background::MOVING_TEXT });
    }
    let picked: Vec<Found> = ids.into_iter().take(50).filter_map(found_at).collect();
    if picked.is_empty() {
        return json!({ "ok": false, "error": "목록이 바뀌었어요. 다시 찾아 주세요." });
    }
    let guard = background::CopyGuard::new();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let dir = background::dir();
        let (mut added, mut errors) = (vec![], vec![]);
        let count = picked.len();
        for (n, f) in picked.iter().enumerate() {
            // 찾은 뒤에 바뀌었을 수 있으니 다시 읽어 검사한다
            let Some(now) = read_project(&f.dir).filter(|x| x.reason.is_none()) else {
                errors.push(format!("{}: 가져올 수 없어요.", f.title));
                continue;
            };
            if background::read_list(&dir).iter().any(|i| i.we_id.as_deref() == Some(now.we_id.as_str())) {
                continue; // 이미 가져왔다
            }
            let Some(video) = inside_file(&now.dir, &now.file) else { continue };
            let last = std::cell::Cell::new(255u8);
            let progress = |done: u64, total: u64| {
                let pct = (done * 100 / total.max(1)) as u8;
                if pct != last.get() {
                    last.set(pct);
                    background::emit_progress(&app, &now.title, n + 1, count, pct);
                }
            };
            match background::add_file(&dir, &video, Some(&now.title), "wallpaper-engine", Some(now.we_id.clone()), &progress) {
                Ok(i) => added.push(i.id),
                Err(e) => errors.push(format!("{}: {e}", now.title)),
            }
        }
        let mut v = background::view_all(&dir);
        v["added"] = added.into();
        v["errors"] = errors.into();
        v
    })
    .await;
    r.unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEBM: [u8; 8] = [0x1A, 0x45, 0xDF, 0xA3, 1, 2, 3, 4];

    fn project(root: &Path, id: &str, json: &str) -> PathBuf {
        let d = root.join(id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.json"), json).unwrap();
        d
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-we-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_steam_library_list() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\" { }\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t\t\"path\"\t\t\"relative\"\n}";
        assert_eq!(parse_library_folders(vdf), vec![PathBuf::from("C:\\Program Files (x86)\\Steam"), PathBuf::from("D:\\SteamLibrary")]);
        let path = |p: &str| parse_library_folders(&format!("\t\"path\"\t\t\"{p}\"")).len();
        assert_eq!(path("E:/Lib"), 1);
        // 네트워크·장치 경로는 읽지 않는다
        for bad in [r"\\\\host\\share", "//host/share", r"\\\\?\\C:\\x", r"\\\\.\\C:\\x", r"\\\\?\\UNC\\host\\share", "C:rel", r"\\x"] {
            assert_eq!(path(bad), 0, "{bad}");
        }
    }

    #[test]
    fn only_video_wallpapers_are_supported() {
        let root = tmp("scan");
        let ws = root.join("steamapps").join("workshop").join("content").join(APP_ID);
        let v = project(&ws, "111", "\u{feff}{\"type\":\"Video\",\"title\":\"바다\",\"file\":\"a.webm\",\"preview\":\"preview.png\"}");
        std::fs::write(v.join("a.webm"), WEBM).unwrap();
        image::RgbImage::from_pixel(640, 360, image::Rgb([10, 20, 30])).save(v.join("preview.png")).unwrap();
        project(&ws, "222", r#"{"type":"scene","title":"장면","file":"scene.json"}"#);
        project(&ws, "333", r#"{"type":"web","title":"웹","file":"index.html"}"#);
        project(&ws, "444", r#"{"type":"application","title":"프로그램","file":"a.exe"}"#);
        let exe = project(&ws, "555", r#"{"type":"video","title":"가짜","file":"a.exe"}"#);
        std::fs::write(exe.join("a.exe"), b"MZ").unwrap();
        project(&ws, "666", r#"{"type":"video","title":"탈출","file":"../111/a.webm"}"#);
        project(&ws, "777", "깨진 파일");
        let mine = project(&root.join("steamapps/common/wallpaper_engine/projects/myprojects"), "mine", r#"{"type":"video","file":"m.mp4"}"#);
        std::fs::write(mine.join("m.mp4"), b"\0\0\0\x20ftypisom").unwrap();

        let found = scan_dirs(&picked_projects(&root));
        assert_eq!(found.len(), 7); // 깨진 것은 건너뛴다
        let ok: Vec<&str> = found.iter().filter(|f| f.reason.is_none()).map(|f| f.we_id.as_str()).collect();
        assert_eq!(ok, ["mine", "111"]); // 가져올 수 있는 것이 먼저, 이름 순
        assert_eq!((found[1].title.as_str(), found[1].size), ("바다", 8));
        assert!(preview_url(&inside_file(&v, "preview.png").unwrap()).unwrap().starts_with("data:image/jpeg;base64,"));
        // 배경 폴더 하나만 골라도 된다
        assert_eq!(scan_dirs(&picked_projects(&v)).len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn file_names_cannot_leave_the_folder() {
        let root = tmp("inside");
        let d = project(&root, "a", "{}");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub").join("v.mp4"), b"x").unwrap();
        std::fs::write(root.join("out.mp4"), b"x").unwrap();
        assert!(inside_file(&d, "sub/v.mp4").is_some());
        let absolute = root.join("out.mp4").to_string_lossy().to_string();
        for bad in ["", "..", "../out.mp4", "sub/../../out.mp4", "\\out.mp4", absolute.as_str(), "sub", "none.mp4"] {
            assert!(inside_file(&d, bad).is_none(), "{bad}");
        }
        // 정션(폴더 연결)은 따라가지 않는다
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(d.join("link")).arg(&root).output().map(|o| o.status.success()).unwrap_or(false);
        if made {
            assert!(inside_file(&d, "link/out.mp4").is_none());
            assert!(!plain_dir(&d.join("link")));
            let _ = std::fs::remove_dir(d.join("link"));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    #[ignore] // 이 PC의 실제 Wallpaper Engine 목록을 읽어 본다 (읽기만)
    fn live_wallpaper_engine_scan() {
        let Some(steam) = steam_path() else { return println!("Steam 없음") };
        let found = scan_dirs(&projects_in(&steam_roots(&steam)));
        let count = |k: &str| found.iter().filter(|f| f.kind == k).count();
        let previews = found.iter().filter(|f| inside_file(&f.dir, &f.preview).and_then(|p| preview_url(&p)).is_some()).count();
        println!(
            "전체 {} · 동영상 {} · 장면 {} · 웹 {} · 가져올 수 있음 {} · 미리보기 {}",
            found.len(),
            count("video"),
            count("scene"),
            count("web"),
            found.iter().filter(|f| f.reason.is_none()).count(),
            previews
        );
    }
}
