// 스킨 바꾸기 (K): 지금 계정의 스킨을 PNG로 바꾸거나 기본 스킨으로 되돌린다.
//  - 파일 검사: PNG 서명, 64×64 또는 64×32, 24KB 이하. 팔 모양은 classic(보통)·slim(얇은 팔)만.
//  - 보내는 곳: api.minecraftservices.com (로그인에 이미 쓰는 곳)만. 토큰은 로그·화면에 남기지 않는다.
//  - multipart 본문은 직접 만든다 (reqwest의 multipart 기능을 새로 켜지 않으려고).
//  - 최근 적용한 스킨 12개를 <데이터 폴더>\skins\에 <sha1>.png + recent.json(이름 포함)으로 남겨 창에서 다시 고를 수 있다.
//  - 기본 스킨 9개(Steve·Alex…)는 이미 받아 둔 마인크래프트 jar 안의 그림을 읽는다 (인터넷에서 받지 않음).
use super::skin::{forget, is_valid_skin_png};
use crate::core::{jsonfile, paths};
use base64::Engine;
use serde_json::{json, Value};
use sha1::Digest;
use std::path::{Path, PathBuf};

pub const MAX_UPLOAD: usize = 24 * 1024;
const RECENT_KEEP: usize = 12;
// 1.19.3부터 jar 안에 있는 기본 스킨 (wide/·slim/ 두 벌)
pub const DEFAULT_SKINS: [&str; 9] = ["steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri"];
const SKINS_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const ACTIVE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins/active";

fn skins_dir() -> PathBuf {
    paths::user_data().join("skins")
}

// 스킨으로 쓸 수 있는 PNG인지. 아니면 쉬운 말로 이유
pub fn check_png(b: &[u8]) -> Result<(), String> {
    if b.len() > MAX_UPLOAD {
        return Err(format!("파일이 너무 커요. 스킨은 {}KB까지예요.", MAX_UPLOAD / 1024));
    }
    if !is_valid_skin_png(b) {
        return Err("스킨 그림이 아니에요. 64×64 또는 64×32 크기의 PNG만 쓸 수 있어요.".into());
    }
    Ok(())
}

pub fn clean_variant(v: &str) -> Option<&'static str> {
    match v {
        "classic" => Some("classic"),
        "slim" => Some("slim"),
        _ => None,
    }
}

// 얇은 팔 스킨은 오른팔 바깥 두 줄(x 54~55, y 20~31)이 비어 있다. 64×64일 때만 추측한다.
pub fn guess_slim(b: &[u8]) -> bool {
    let Some(img) = crate::core::img::open_bytes(b, Some(image::ImageFormat::Png), crate::core::img::SKIN) else { return false };
    let img = img.to_rgba8();
    if img.height() != 64 {
        return false;
    }
    (54..56).all(|x| (20..32).all(|y| img.get_pixel(x, y)[3] == 0))
}

fn read_limited(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let f = std::fs::File::open(path).map_err(|_| "파일을 열지 못했어요.".to_string())?;
    let mut out = vec![];
    f.take(MAX_UPLOAD as u64 + 1).read_to_end(&mut out).map_err(|_| "파일을 읽지 못했어요.".to_string())?;
    Ok(out)
}

fn data_url(b: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
}

fn sha1_hex(b: &[u8]) -> String {
    hex::encode(sha1::Sha1::digest(b))
}

// multipart/form-data 본문 (variant, file)
pub fn multipart_body(boundary: &str, variant: &str, png: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(png.len() + 400);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n").as_bytes());
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").as_bytes());
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

fn status_text(status: u16) -> String {
    match status {
        401 | 403 => "로그인이 만료됐어요. 다시 로그인한 뒤 해 주세요.".into(),
        429 => "너무 자주 바꿨어요. 잠시 뒤에 다시 해 주세요.".into(),
        400 => "이 그림은 스킨으로 쓸 수 없어요.".into(),
        s => format!("스킨을 바꾸지 못했어요. (서버 응답 {s})"),
    }
}

// 최근 스킨 목록: [{ id: sha1, variant, at }]
fn recent_list() -> Vec<Value> {
    jsonfile::read_json_value(&skins_dir().join("recent.json"))
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r["id"].as_str().is_some_and(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())) && r["variant"].as_str().and_then(clean_variant).is_some())
        .take(RECENT_KEEP)
        .collect()
}

// 카드에 보일 이름: 글자·숫자·공백·-_.만, 40자까지 (화면에서 온 값은 믿지 않는다)
pub fn clean_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).take(40).collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        "스킨".into()
    } else {
        t
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

// 기본 스킨이 든 jar: meta/versions 안에서 wide/steve.png가 있는 첫 jar (새 버전 이름부터)
fn default_jar() -> Option<PathBuf> {
    let dir = crate::game::library::meta_dir().join("versions");
    let mut names: Vec<String> = std::fs::read_dir(&dir).ok()?.flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    names.sort_by(|a, b| b.cmp(a));
    names.into_iter().map(|n| dir.join(&n).join(format!("{n}.jar"))).find(|j| read_default(j, "steve", false).is_some())
}

pub fn read_default(jar: &Path, name: &str, slim: bool) -> Option<Vec<u8>> {
    if !DEFAULT_SKINS.contains(&name) {
        return None;
    }
    read_entry(&mut zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?, name, slim)
}

fn read_entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str, slim: bool) -> Option<Vec<u8>> {
    use std::io::Read;
    let entry = zip.by_name(&format!("assets/minecraft/textures/entity/player/{}/{name}.png", if slim { "slim" } else { "wide" })).ok()?;
    let mut out = vec![];
    entry.take(MAX_UPLOAD as u64 + 1).read_to_end(&mut out).ok()?;
    check_png(&out).ok().map(|_| out)
}

// 기본 스킨: [{ id, name, variant(보통 쓰는 팔), wide, slim (dataUrl) }]. jar가 없으면 빈 목록
pub fn defaults() -> Value {
    // jar 목차는 한 번만 연다 (18장을 읽을 때마다 열면 느리다)
    let Some(mut zip) = default_jar().and_then(|j| zip::ZipArchive::new(std::fs::File::open(j).ok()?).ok()) else { return json!({ "ok": true, "list": [] }) };
    let list: Vec<Value> = DEFAULT_SKINS
        .iter()
        .filter_map(|n| {
            let (w, s) = (read_entry(&mut zip, n, false)?, read_entry(&mut zip, n, true)?);
            Some(json!({ "id": n, "name": title_case(n), "variant": if *n == "alex" { "slim" } else { "classic" }, "wide": data_url(&w), "slim": data_url(&s) }))
        })
        .collect();
    json!({ "ok": true, "list": list })
}

pub fn remember(dir: &Path, list: Vec<Value>, png: &[u8], variant: &str, name: &str, now: &str) -> Vec<Value> {
    let id = sha1_hex(png);
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(format!("{id}.png")), png);
    let mut next = vec![json!({ "id": id, "variant": variant, "name": clean_name(name), "at": now })];
    next.extend(list.into_iter().filter(|r| r["id"] != id.as_str()));
    for old in next.iter().skip(RECENT_KEEP) {
        if let Some(i) = old["id"].as_str() {
            let _ = std::fs::remove_file(dir.join(format!("{i}.png")));
        }
    }
    next.truncate(RECENT_KEEP);
    let _ = jsonfile::write_json(&dir.join("recent.json"), &Value::Array(next.clone()), false);
    next
}

async fn token() -> Result<(String, String), String> {
    let s = super::auth::get_session().await?.ok_or("먼저 로그인해 주세요.")?;
    Ok((s.access_token, s.id))
}

fn after_change(uuid: &str, skin_cache: &Path) {
    forget(uuid);
    if let Some(id) = super::skin::clean_uuid(uuid) {
        let _ = std::fs::remove_file(skin_cache.join(format!("{id}.json")));
    }
}

// 파일을 골라 미리 보기: { ok, path, dataUrl, slim(추측) } 또는 { ok:false, canceled | error }
pub async fn pick(app: &tauri::AppHandle) -> Value {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("스킨 그림 고르기 (.png)").add_filter("PNG 그림", &["png"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(path) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
    preview(&path)
}

pub fn preview(path: &Path) -> Value {
    let b = match read_limited(path) {
        Ok(b) => b,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    match check_png(&b) {
        Ok(()) => json!({ "ok": true, "path": path.to_string_lossy(), "dataUrl": data_url(&b), "slim": guess_slim(&b) }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 적용: source는 { path } (고른 파일), { recent: sha1 } (최근 스킨), { default: 이름 } (기본 스킨, 팔 모양에 맞는 그림)
pub async fn apply(source: &Value, variant: &str, skin_cache: &Path) -> Value {
    let Some(variant) = clean_variant(variant) else { return json!({ "ok": false, "error": "팔 모양은 보통·얇은 팔 중에서 골라 주세요." }) };
    let mut name = "스킨".to_string();
    let png = if let Some(id) = source["recent"].as_str() {
        let Some(r) = recent_list().into_iter().find(|r| r["id"] == id) else { return json!({ "ok": false, "error": "최근 스킨 목록에 없어요." }) };
        name = r["name"].as_str().unwrap_or("스킨").to_string();
        read_limited(&skins_dir().join(format!("{id}.png")))
    } else if let Some(d) = source["default"].as_str() {
        name = title_case(d);
        default_jar().and_then(|j| read_default(&j, d, variant == "slim")).ok_or_else(|| "기본 스킨 그림을 찾지 못했어요.".to_string())
    } else if let Some(p) = source["path"].as_str() {
        name = Path::new(p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        read_limited(Path::new(p))
    } else {
        Err("스킨 그림을 골라 주세요.".into())
    };
    let png = match png.and_then(|b| check_png(&b).map(|_| b)) {
        Ok(b) => b,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let (access, uuid) = match token().await {
        Ok(t) => t,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let boundary = format!("----mylauncher{}", hex::encode(rand::random::<[u8; 12]>()));
    let res = crate::core::http::client()
        .post(SKINS_URL)
        .bearer_auth(&access)
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .body(multipart_body(&boundary, variant, &png))
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await;
    match res {
        Ok(r) if r.status().is_success() => {
            after_change(&uuid, skin_cache);
            remember(&skins_dir(), recent_list(), &png, variant, &name, &chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
            json!({ "ok": true })
        }
        Ok(r) => json!({ "ok": false, "error": status_text(r.status().as_u16()) }),
        Err(e) => json!({ "ok": false, "error": format!("스킨을 보내지 못했어요. ({})", crate::core::http::short_error(&e)) }),
    }
}

// 지금 스킨을 "최근 스킨"에 남긴다 (되돌린 뒤 다시 고를 수 있게). now는 skin::load_skin의 답. 남길 것이 없으면(noSkin) 참, 남기지 못했으면 거짓
fn keep_current(dir: &Path, list: Vec<Value>, now: &Value, at: &str) -> bool {
    use base64::Engine;
    if now["noSkin"] == true {
        return true;
    }
    let png = now["dataUrl"].as_str().and_then(|u| u.strip_prefix("data:image/png;base64,")).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok());
    let Some(png) = png.filter(|b| check_png(b).is_ok()) else { return false };
    let id = sha1_hex(&png);
    let name = list.iter().find(|r| r["id"] == id.as_str()).and_then(|r| r["name"].as_str()).unwrap_or("되돌리기 전 스킨").to_string();
    remember(dir, list, &png, if now["slim"] == true { "slim" } else { "classic" }, &name, at);
    // 정말 남았는지 파일로 확인한다 (디스크가 꽉 찼을 때 등)
    read_limited(&dir.join(format!("{id}.png"))).is_ok_and(|b| b == png) && jsonfile::read_json_value(&dir.join("recent.json")).is_some_and(|v| v[0]["id"] == id.as_str())
}

// 기본 스킨으로 되돌리기. 지금 스킨을 먼저 남기고, 남기지 못했으면 되돌리지 않고 cantKeep을 돌려준다 (force면 그래도 한다)
pub async fn reset(skin_cache: &Path, force: bool) -> Value {
    let (access, uuid) = match token().await {
        Ok(t) => t,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    forget(&uuid); // 웹에서 방금 바꾼 스킨도 남게 새로 받는다
    let now = super::skin::load_skin(&uuid, skin_cache.to_path_buf()).await;
    if !keep_current(&skins_dir(), recent_list(), &now, &chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)) && !force {
        return json!({ "ok": false, "cantKeep": true, "error": "지금 스킨을 남겨 두지 못해서 되돌리지 않았어요." });
    }
    match crate::core::http::client().delete(ACTIVE_URL).bearer_auth(&access).timeout(std::time::Duration::from_secs(30)).send().await {
        Ok(r) if r.status().is_success() => {
            after_change(&uuid, skin_cache);
            json!({ "ok": true })
        }
        Ok(r) => json!({ "ok": false, "error": status_text(r.status().as_u16()) }),
        Err(e) => json!({ "ok": false, "error": format!("되돌리지 못했어요. ({})", crate::core::http::short_error(&e)) }),
    }
}

// 최근 스킨: [{ id, variant, at, dataUrl }]
pub fn recent() -> Value {
    let dir = skins_dir();
    let list: Vec<Value> = recent_list()
        .into_iter()
        .filter_map(|mut r| {
            let b = read_limited(&dir.join(format!("{}.png", r["id"].as_str()?))).ok().filter(|b| check_png(b).is_ok())?;
            r["dataUrl"] = json!(data_url(&b));
            Some(r)
        })
        .collect();
    json!({ "ok": true, "list": list })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, slim: bool) -> Vec<u8> {
        let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, 255]));
        if slim {
            for x in 54..56 {
                for y in 20..32 {
                    img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
                }
            }
        }
        let mut out = std::io::Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn png_checks_and_slim_guess() {
        assert!(check_png(&png(64, 64, false)).is_ok());
        assert!(check_png(&png(64, 32, false)).is_ok());
        assert!(check_png(&png(128, 128, false)).is_err());
        assert!(check_png(b"not a png at all, just text................").is_err());
        let mut big = png(64, 64, false);
        big.resize(MAX_UPLOAD + 10, 0);
        assert!(check_png(&big).unwrap_err().contains("너무 커요"));
        assert!(guess_slim(&png(64, 64, true)));
        assert!(!guess_slim(&png(64, 64, false)));
        assert_eq!(clean_variant("slim"), Some("slim"));
        assert_eq!(clean_variant("fat"), None);
    }

    #[test]
    fn multipart_shape() {
        let b = multipart_body("XYZ", "slim", b"PNGDATA");
        let t = String::from_utf8_lossy(&b);
        assert!(t.starts_with("--XYZ\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\nslim\r\n--XYZ\r\n"));
        assert!(t.contains("filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\nPNGDATA\r\n--XYZ--\r\n"));
    }

    // 되돌리기 전에 지금 스킨을 남긴다. 스킨이 없으면 할 일이 없고, 못 읽었으면 거짓
    #[test]
    fn reset_keeps_current_skin() {
        let d = std::env::temp_dir().join(format!("mlw-skin-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = png(64, 64, true);
        let now = json!({ "ok": true, "dataUrl": data_url(&p), "slim": true });
        assert!(keep_current(&d, vec![], &json!({ "ok": false, "noSkin": true }), "t") && !d.exists());
        assert!(!keep_current(&d, vec![], &json!({ "ok": false, "error": "인터넷" }), "t"));
        assert!(keep_current(&d, vec![], &now, "t"));
        let list = jsonfile::read_json_value(&d.join("recent.json")).unwrap();
        assert_eq!((list[0]["name"].as_str(), list[0]["variant"].as_str()), (Some("되돌리기 전 스킨"), Some("slim")));
        assert_eq!(std::fs::read(d.join(format!("{}.png", list[0]["id"].as_str().unwrap()))).unwrap(), p);
        // 이미 목록에 있던 스킨은 이름을 지킨다
        let old = vec![json!({ "id": sha1_hex(&p), "variant": "slim", "name": "내 그림", "at": "t" })];
        assert!(keep_current(&d, old, &now, "t"));
        let list = jsonfile::read_json_value(&d.join("recent.json")).unwrap();
        assert_eq!((list.as_array().unwrap().len(), list[0]["name"].as_str()), (1, Some("내 그림")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recent_keeps_twelve() {
        let d = std::env::temp_dir().join(format!("mlw-skins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut list = vec![];
        for i in 0..14u8 {
            let mut p = png(64, 64, false);
            p.push(i); // 지문이 다르게
            list = remember(&d, list, &p, "classic", "my skin/../x", "t");
        }
        assert_eq!(list.len(), 12);
        assert_eq!(list[0]["name"], "my skin..x"); // 이름은 글자만 남긴다
        let pngs = std::fs::read_dir(&d).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "png")).count();
        assert_eq!(pngs, 12); // 밀려난 파일은 지운다
                              // 같은 스킨을 다시 쓰면 맨 앞으로 (늘지 않음)
        let first = list[2]["id"].clone();
        let mut again = png(64, 64, false);
        again.push(11);
        list = remember(&d, list, &again, "slim", "", "t2");
        assert_eq!((list.len(), &list[0]["id"], &list[0]["name"]), (12, &first, &json!("스킨")));
        assert!(read_default(Path::new("nope.jar"), "../x", false).is_none()); // 목록에 없는 이름은 읽지 않는다
        let _ = std::fs::remove_dir_all(&d);
    }

    // 실제 게임 폴더의 jar에서 기본 스킨 9개 × 2벌을 읽는다 (읽기만)
    #[test]
    #[ignore]
    fn live_skin_defaults() {
        let root = std::env::var("MLW_GAME_ROOT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        let v = defaults();
        let list = v["list"].as_array().unwrap();
        println!("기본 스킨 {}개: {:?}", list.len(), list.iter().map(|s| s["name"].as_str().unwrap()).collect::<Vec<_>>());
        assert_eq!(list.len(), 9);
        assert!(list.iter().all(|s| s["wide"].as_str().unwrap().starts_with("data:image/png") && s["slim"] != s["wide"]));
    }
}
