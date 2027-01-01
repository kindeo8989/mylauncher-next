// 인스턴스 내보내기. 형식 세 가지:
//   zip        프리즘 런처·MultiMC가 읽는 zip (mmc-pack.json + instance.cfg + minecraft 폴더). 고른 파일을 모두 담는다.
//   curseforge CurseForge 모드팩 zip (manifest.json + overrides). 모드는 CurseForge 파일 번호로 적고, 없는 것은 overrides에 담는다.
//   modrinth   Modrinth 모드팩 .mrpack (modrinth.index.json + overrides). 모드는 받는 주소로 적고, 없는 것은 overrides에 담는다.
// 화면(ExportDialog)이 파일 트리에서 담을 것을 고르고, 저장 위치를 고른 뒤 내보낸다. 모드 파일 안의 내용은 서버로 보내지 않고 지문(해시)만 물어본다.
use crate::core::{http, system};
use crate::game::{download, instance};
use crate::mods::online::curse_fingerprint;
use crate::packs::{curseforge, modrinth, MAX_API_BYTES};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

// 처음 목록에서 체크해 두는 맨 위 폴더 (모드팩을 다시 만드는 데 필요한 것만. CurseForge 앱의 기본과 비슷하다).
// 월드·로그·스크린샷·캐시·개인 설정(options.txt 등)은 처음에 빠져 있고, 고르면 담을 수 있다.
const DEFAULT_ON: [&str; 13] =
    ["mods", "config", "defaultconfigs", "kubejs", "scripts", "datapacks", "resourcepacks", "shaderpacks", "resources", "fancymenu_data", "openloader", "global_packs", "packmenu"];
const MAX_FILES: usize = 300_000;
const CHUNK: usize = 100;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    format: String,     // zip · curseforge · modrinth
    name: String,       // 모드팩 이름
    version: String,    // 모드팩 버전
    paths: Vec<String>, // 담을 파일·폴더 (인스턴스 폴더 기준)
    bundle: bool,       // true면 모드도 파일째 담는다 (아니면 Modrinth·CurseForge에 있는 모드는 주소만 적는다)
    dest: String,       // 저장할 파일
    #[serde(default)]
    notes: String, // 바뀐 점(패치노트, M). 비어 있지 않으면 CHANGELOG.md로 같이 담는다
}

fn ext_of(format: &str) -> &'static str {
    if format == "modrinth" {
        "mrpack"
    } else {
        "zip"
    }
}

// 인스턴스 폴더 안의 안전한 상대 경로인가 ("a/b" 모양, 빈 글자는 맨 위)
fn safe_rel(rel: &str) -> bool {
    rel.is_empty() || (!rel.starts_with('/') && !rel.contains(['\\', ':']) && rel.split('/').all(|p| !p.is_empty() && p != "." && p != ".."))
}

// 런처가 만든 정보 파일과 월드의 session.lock은 담지 않는다 (게임이 월드를 열어 두면 잠겨 있어 읽지 못하고, 게임이 켤 때 새로 만든다)
fn hidden(rel: &str, name: &str) -> bool {
    name.starts_with(".mylauncher") || name.starts_with("hs_err_pid") || name == "session.lock" || (rel.is_empty() && name.starts_with("instance.json"))
    // .bak·.broken 포함
}

fn inst_dir(id: &str) -> Result<PathBuf, String> {
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    Ok(instance::dir_of(&inst.id))
}

// 화면의 파일 트리: 폴더 하나의 안쪽 (폴더가 먼저). def는 처음에 체크해 둘지.
#[tauri::command]
pub fn inst_export_tree(id: String, rel: String) -> Value {
    let rel = rel.trim_matches('/').to_string();
    if !safe_rel(&rel) {
        return fail("폴더 이름이 올바르지 않아요.");
    }
    let dir = match inst_dir(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let mut items: Vec<(String, bool)> = std::fs::read_dir(dir.join(&rel))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let t = e.file_type().ok()?; // 바로가기(심볼릭 링크)는 따라가지 않는다
            (!hidden(&rel, &name) && (t.is_dir() || t.is_file())).then_some((name, t.is_dir()))
        })
        .collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    let list: Vec<Value> = items.iter().map(|(n, d)| json!({ "name": n, "dir": d, "def": rel.is_empty() && *d && DEFAULT_ON.contains(&n.as_str()) })).collect();
    json!({ "ok": true, "items": list })
}

// ---- 모드가 클라이언트 전용인지 서버 전용인지 (모드 파일 안의 정보를 읽는다) ----
#[derive(PartialEq, Debug)]
enum Side {
    Client,
    Server,
    Both,
}

fn read_text(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    use std::io::Read;
    let f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.take(2_000_000).read_to_string(&mut s).ok()?;
    Some(s)
}

// Forge·NeoForge의 mods.toml: [[dependencies.○○]] 안에서 modId="minecraft" 인 칸의 side
fn toml_side(text: &str) -> Side {
    let (mut client, mut other) = (0, 0);
    let (mut in_dep, mut id, mut side): (bool, String, String) = (false, String::new(), String::new());
    let mut flush = |in_dep: bool, id: &str, side: &str| {
        if in_dep && id == "minecraft" {
            if side == "CLIENT" {
                client += 1;
            } else {
                other += 1;
            }
        }
    };
    for line in text.lines() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.starts_with('[') {
            flush(in_dep, &id, &side);
            in_dep = l.starts_with("[[dependencies.");
            id.clear();
            side.clear();
        } else if let Some((k, v)) = l.split_once('=') {
            let v = v.trim().trim_matches(|c| c == '"' || c == '\'').to_uppercase();
            match k.trim() {
                "modId" => id = v.to_lowercase(),
                "side" => side = v,
                _ => {}
            }
        }
    }
    flush(in_dep, &id, &side);
    if client > 0 && other == 0 {
        Side::Client
    } else {
        Side::Both
    }
}

fn jar_side(path: &Path) -> Side {
    let Ok(f) = std::fs::File::open(path) else { return Side::Both };
    let Ok(mut zip) = zip::ZipArchive::new(f) else { return Side::Both };
    if let Some(v) = read_text(&mut zip, "fabric.mod.json").and_then(|t| crate::mods::compat::loose_json(t.as_bytes())) {
        return match v["environment"].as_str() {
            Some("client") => Side::Client,
            Some("server") => Side::Server,
            _ => Side::Both,
        };
    }
    if let Some(v) = read_text(&mut zip, "quilt.mod.json").and_then(|t| crate::mods::compat::loose_json(t.as_bytes())) {
        return match v["minecraft"]["environment"].as_str() {
            Some("client") => Side::Client,
            Some("dedicated_server") => Side::Server,
            _ => Side::Both,
        };
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(t) = read_text(&mut zip, name) {
            return toml_side(&t);
        }
    }
    Side::Both
}

// 화면의 "서버용 / 클라이언트용" 고르기: mods 폴더에서 클라이언트 전용·서버 전용으로 적힌 모드 파일 이름
#[tauri::command]
pub async fn inst_export_sides(id: String) -> Value {
    let dir = match inst_dir(&id) {
        Ok(d) => d.join("mods"),
        Err(e) => return fail(e),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let (mut client, mut server) = (vec![], vec![]);
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !e.file_type().is_ok_and(|t| t.is_file()) || !name.to_lowercase().ends_with(".jar") {
                continue;
            }
            match jar_side(&e.path()) {
                Side::Client => client.push(name),
                Side::Server => server.push(name),
                Side::Both => {}
            }
        }
        json!({ "ok": true, "client": client, "server": server })
    })
    .await
    .unwrap_or_else(|e| fail(e.to_string()))
}

// 저장할 곳을 고르게 한다 (이름과 형식으로 기본 파일 이름을 정한다)
#[tauri::command]
pub async fn inst_export_pick(app: AppHandle, name: String, version: String, format: String) -> Value {
    use tauri_plugin_dialog::DialogExt;
    let ext = ext_of(&format);
    // 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_EXPORT_DIR=폴더 이면 저장 창 없이 그 폴더에 저장한다 (자동 시험용). 배포판에는 이 코드가 없다.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("MYLAUNCHER_TEST_EXPORT_DIR").map(PathBuf::from).filter(|d| d.is_dir()) {
        return json!({ "ok": true, "path": d.join(format!("export.{ext}")).to_string_lossy() });
    }
    let raw = if format == "zip" { name } else { format!("{name}-{version}") };
    let safe: String = raw.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let safe = safe.trim().trim_end_matches('.');
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("저장할 곳").set_file_name(format!("{}.{ext}", if safe.is_empty() { "instance" } else { safe })).add_filter(format!("{ext} 파일"), &[ext]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.save_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(path) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
    let path = if path.extension().is_none() { path.with_extension(ext) } else { path };
    json!({ "ok": true, "path": path.to_string_lossy() })
}

// 담을 파일: 고른 경로들을 풀어서 (실제 경로, 상대 경로). 겹치는 선택은 한 번만, 바로가기는 따라가지 않는다.
fn expand(dir: &Path, paths: &[String]) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut out = BTreeMap::new();
    for p in paths {
        let p = p.trim_end_matches('/'); // 앞의 /는 절대 경로라 safe_rel이 막는다
        if p.is_empty() || !safe_rel(p) {
            return Err(format!("담을 수 없는 경로예요: {p}"));
        }
        let top = p.rsplit('/').next().unwrap_or(p);
        let parent = p.rsplit_once('/').map(|x| x.0).unwrap_or("");
        if hidden(parent, top) {
            continue;
        }
        let full = dir.join(p);
        let Ok(m) = std::fs::symlink_metadata(&full) else { continue };
        if m.is_file() {
            out.insert(p.to_string(), full);
        } else if m.is_dir() {
            let mut stack = vec![(full, format!("{p}/"))];
            while let Some((d, rel)) = stack.pop() {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let Ok(t) = e.file_type() else { continue };
                    if hidden(&rel, &name) {
                        continue;
                    }
                    if t.is_dir() {
                        stack.push((e.path(), format!("{rel}{name}/")));
                    } else if t.is_file() && out.len() < MAX_FILES {
                        out.insert(format!("{rel}{name}"), e.path());
                    }
                }
            }
        }
    }
    Ok(out)
}

// 이미 압축된 파일은 다시 압축하지 않는다 (시간만 걸린다)
fn packed(rel: &str) -> bool {
    let l = rel.to_lowercase();
    ["jar", "zip", "png", "jpg", "jpeg", "ogg", "mrpack", "gz", "7z"].iter().any(|e| l.ends_with(&format!(".{e}")))
}

// zip 하나를 만든다. extras는 정보 파일(이름, 내용), files는 (zip 안 이름, 실제 경로).
// 돌려주는 값: (담은 파일 수, 못 읽어서 건너뛴 파일 수). progress(담은 수)는 파일마다 부른다.
fn write_archive(dest: &Path, extras: &[(&str, Vec<u8>)], files: &[(String, PathBuf)], progress: &dyn Fn(usize)) -> Result<(usize, usize), String> {
    let tmp = PathBuf::from(format!("{}.part", dest.display()));
    let res = (|| -> Result<(usize, usize), String> {
        let f = std::fs::File::create(&tmp).map_err(|e| format!("파일을 만들지 못했어요. ({e})"))?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let base = zip::write::SimpleFileOptions::default().large_file(true);
        let (deflate, store) = (base.compression_method(zip::CompressionMethod::Deflated), base.compression_method(zip::CompressionMethod::Stored));
        let err = |e: zip::result::ZipError| format!("zip을 쓰지 못했어요. ({e})");
        for (name, body) in extras {
            zip.start_file(*name, deflate).map_err(err)?;
            zip.write_all(body).map_err(|e| e.to_string())?;
        }
        let (mut done, mut skipped) = (0, 0);
        for (i, (name, path)) in files.iter().enumerate() {
            progress(i);
            let Ok(mut f) = std::fs::File::open(path) else {
                skipped += 1;
                continue;
            };
            zip.start_file(name, if packed(name) { store } else { deflate }).map_err(err)?;
            std::io::copy(&mut f, &mut zip).map_err(|e| format!("{name}을(를) 담지 못했어요. ({e})"))?;
            done += 1;
        }
        let mut inner = zip.finish().map_err(err)?;
        inner.flush().map_err(|e| e.to_string())?;
        Ok((done, skipped))
    })();
    match res {
        Ok(r) => {
            // 옛 파일을 먼저 지우지 않고 한 번에 바꿔치운다 (윈도우 rename은 있는 파일을 덮어쓴다). 못 바꾸면 옛 파일은 그대로이고 .part만 치운다.
            std::fs::rename(&tmp, dest).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("파일을 저장하지 못했어요. 같은 이름의 파일을 다른 프로그램이 쓰고 있을 수 있어요. ({e})")
            })?;
            Ok(r)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

// ---- 형식별 정보 파일 ----
fn prism_files(name: &str, mc: &str, loader: &str, lv: &str) -> Vec<(&'static str, Vec<u8>)> {
    let uid = match loader {
        "forge" => Some("net.minecraftforge"),
        "neoforge" => Some("net.neoforged"),
        "fabric" => Some("net.fabricmc.fabric-loader"),
        "quilt" => Some("org.quiltmc.quilt-loader"),
        _ => None,
    };
    let mut components = vec![json!({ "uid": "net.minecraft", "version": mc, "important": true })];
    if let Some(uid) = uid {
        components.push(json!({ "uid": uid, "version": lv }));
    }
    vec![
        ("mmc-pack.json", serde_json::to_vec_pretty(&json!({ "components": components, "formatVersion": 1 })).unwrap_or_default()),
        ("instance.cfg", format!("InstanceType=OneSix\nname={}\n", name.replace(['\r', '\n'], " ")).into_bytes()),
    ]
}

// Modrinth: files는 받는 주소로 적을 파일 [{path, hashes, downloads, fileSize}]
pub fn modrinth_index(name: &str, version: &str, mc: &str, loader: &str, lv: &str, files: &[Value]) -> Value {
    let mut deps = serde_json::Map::new();
    deps.insert("minecraft".into(), mc.into());
    let key = match loader {
        "forge" => Some("forge"),
        "neoforge" => Some("neoforge"),
        "fabric" => Some("fabric-loader"),
        "quilt" => Some("quilt-loader"),
        _ => None,
    };
    if let Some(k) = key {
        deps.insert(k.into(), lv.into());
    }
    json!({ "formatVersion": 1, "game": "minecraft", "versionId": version, "name": name, "files": files, "dependencies": deps })
}

// CurseForge: files는 (모드 번호, 파일 번호)
pub fn curse_manifest(name: &str, version: &str, mc: &str, loader: &str, lv: &str, files: &[(u64, u64)]) -> Value {
    let loaders: Vec<Value> = if loader == "vanilla" { vec![] } else { vec![json!({ "id": format!("{loader}-{lv}"), "primary": true })] };
    json!({
        "minecraft": { "version": mc, "modLoaders": loaders },
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": name,
        "version": version,
        "author": "",
        "files": files.iter().map(|(p, f)| json!({ "projectID": p, "fileID": f, "required": true })).collect::<Vec<_>>(),
        "overrides": "overrides",
    })
}

// CurseForge의 modlist.html: 사람이 읽는 모드 목록 (파일 이름 + CurseForge 모드 주소)
fn curse_modlist(items: &[(String, u64)]) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = String::from("<ul>\r\n");
    for (rel, project) in items {
        let name = rel.trim_start_matches("mods/");
        out.push_str(&format!("<li><a href=\"https://www.curseforge.com/projects/{project}\">{}</a></li>\r\n", esc(name)));
    }
    out.push_str("</ul>");
    out
}

// ---- 인터넷에서 찾기 ----
struct Hashed {
    rel: String,
    sha1: String,
    print: u32,
}

// 모드·리소스 팩·셰이더 팩 파일 (폴더 바로 아래의 jar·zip)
fn linkable(rel: &str) -> bool {
    let l = rel.to_lowercase();
    rel.matches('/').count() == 1 && ((l.starts_with("mods/") && l.ends_with(".jar")) || ((l.starts_with("resourcepacks/") || l.starts_with("shaderpacks/")) && l.ends_with(".zip")))
}

async fn modrinth_lookup(items: &[Hashed]) -> Result<HashMap<String, Value>, String> {
    let mut out = HashMap::new();
    for part in items.chunks(CHUNK) {
        let hashes: Vec<&String> = part.iter().map(|h| &h.sha1).collect();
        let res = http::client()
            .post(format!("{}/version_files", modrinth::API))
            .json(&json!({ "hashes": hashes, "algorithm": "sha1" }))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("Modrinth에 물어보지 못했어요. ({})", http::short_error(&e)))?;
        if !res.status().is_success() || res.content_length().is_some_and(|n| n as usize > MAX_API_BYTES) {
            return Err(format!("Modrinth에 물어보지 못했어요. (HTTP {})", res.status().as_u16()));
        }
        let v: Value = http::read_json_limited(res, MAX_API_BYTES).await.map_err(|e| format!("Modrinth의 응답을 읽지 못했어요. ({e})"))?;
        for h in part {
            // 지문이 같은 파일의 받는 주소·해시·크기 (cdn.modrinth.com만)
            let found = v[&h.sha1]["files"].as_array().into_iter().flatten().find(|f| f["hashes"]["sha1"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(&h.sha1)));
            if let Some(f) = found.filter(|f| f["url"].as_str().is_some_and(|u| crate::packs::https_host_in(u, &["cdn.modrinth.com"])) && f["hashes"]["sha512"].is_string()) {
                out.insert(h.sha1.clone(), json!({ "path": h.rel, "hashes": { "sha1": f["hashes"]["sha1"], "sha512": f["hashes"]["sha512"] }, "downloads": [f["url"]], "fileSize": f["size"] }));
            }
        }
    }
    Ok(out)
}

// CurseForge 지문(32비트)은 일부러 같게 만들 수 있다: 사이트가 알려 준 SHA-1이 내 파일과 다르면 같은 파일로 보지 않는다(그러면 내 파일을 그대로 담는다).
// SHA-1을 알려 주지 않은 파일은 지문만으로 본다. 돌려주는 값: 내 파일의 SHA-1 → (모드 번호, 파일 번호)
fn curse_matches(items: &[Hashed], v: &Value, out: &mut HashMap<String, (u64, u64)>) {
    for m in v["data"]["exactMatches"].as_array().into_iter().flatten() {
        let (Some(p), Some(project), Some(file)) = (m["file"]["fileFingerprint"].as_u64(), m["id"].as_u64(), m["file"]["id"].as_u64()) else { continue };
        let theirs = curseforge::hash_of(&m["file"]);
        for h in items.iter().filter(|h| u64::from(h.print) == p) {
            match &theirs {
                Some(s) if s.eq_ignore_ascii_case(&h.sha1) => {
                    out.insert(h.sha1.clone(), (project, file));
                }
                Some(_) => {}
                None => {
                    out.entry(h.sha1.clone()).or_insert((project, file));
                }
            }
        }
    }
}

async fn curse_lookup(items: &[Hashed]) -> Result<HashMap<String, (u64, u64)>, String> {
    let mut out = HashMap::new();
    for part in items.chunks(CHUNK) {
        let prints: Vec<u32> = part.iter().map(|h| h.print).collect();
        let v = curseforge::request(&format!("{}/fingerprints/432", curseforge::API), Some(&json!({ "fingerprints": prints }))).await?;
        curse_matches(part, &v, &mut out);
    }
    Ok(out)
}

// ---- 내보내기 ----
#[tauri::command]
pub async fn inst_export(app: AppHandle, id: String, opts: Options) -> Value {
    match run(&app, &id, opts).await {
        Ok(v) => v,
        Err(e) => fail(e),
    }
}

async fn run(app: &AppHandle, id: &str, o: Options) -> Result<Value, String> {
    if !["zip", "curseforge", "modrinth"].contains(&o.format.as_str()) {
        return Err("알 수 없는 형식이에요.".into());
    }
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    let dir = instance::dir_of(&inst.id);
    let dest = PathBuf::from(&o.dest);
    if !dest.is_absolute() || dest.file_name().is_none() || !dest.parent().is_some_and(|p| p.is_dir()) {
        return Err("저장할 곳이 올바르지 않아요.".into());
    }
    let dest = if dest.extension().is_none() { dest.with_extension(ext_of(&o.format)) } else { dest };
    let name = o.name.trim().chars().take(60).collect::<String>();
    let name = if name.is_empty() { inst.name.clone() } else { name };
    let version = if o.version.trim().is_empty() { "1.0.0".to_string() } else { o.version.trim().chars().take(40).collect() };
    if o.format == "curseforge" && curseforge::key().is_none() {
        return Err("지금은 CurseForge를 쓸 수 없어서 이 형식은 만들 수 없어요.".into());
    }
    let progress = |text: &str, percent: u8| {
        let _ = app.emit("inst-export:progress", json!({ "text": text, "percent": percent }));
    };
    progress("담을 파일을 모으는 중", 0);
    let (d, paths) = (dir.clone(), o.paths.clone());
    let files = tauri::async_runtime::spawn_blocking(move || expand(&d, &paths)).await.map_err(|e| e.to_string())??;
    if files.is_empty() {
        return Err("담을 파일이 없어요. 파일을 하나 이상 골라 주세요.".into());
    }
    let (mc, loader, lv) = (inst.mc_version.clone(), inst.loader.clone(), inst.loader_version.clone());
    let link = o.format != "zip" && !o.bundle;
    // 주소·번호로 적을 수 있는 파일 찾기
    let mut found_modrinth: HashMap<String, Value> = HashMap::new();
    let mut found_curse: HashMap<String, (u64, u64)> = HashMap::new();
    let mut hashed: Vec<Hashed> = vec![];
    if link {
        let cands: Vec<(String, PathBuf)> = files.iter().filter(|f| linkable(f.0)).map(|f| (f.0.clone(), f.1.clone())).collect();
        let want_print = o.format == "curseforge";
        // 해시는 여러 개를 같이 낸다
        hashed = tauri::async_runtime::spawn_blocking(move || {
            let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
            std::thread::scope(|s| {
                let jobs: Vec<_> = cands
                    .chunks(cands.len().div_ceil(n).max(1))
                    .map(|part| {
                        s.spawn(|| {
                            part.iter()
                                .filter_map(|(rel, path)| {
                                    let r = Hashed { rel: rel.clone(), sha1: download::sha1_file(path)?, print: if want_print { curse_fingerprint(&std::fs::read(path).ok()?) } else { 0 } };
                                    Some(r)
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect::<Vec<_>>()
            })
        })
        .await
        .map_err(|e| e.to_string())?;
        progress(if o.format == "curseforge" { "CurseForge에서 모드 찾는 중" } else { "Modrinth에서 모드 찾는 중" }, 30);
        if o.format == "curseforge" {
            found_curse = curse_lookup(&hashed).await?;
        } else {
            found_modrinth = modrinth_lookup(&hashed).await?;
        }
    }
    // 정보 파일과 담을 파일 정하기
    let mut linked: Vec<Value> = vec![]; // Modrinth 목록
    let mut linked_curse: Vec<(u64, u64)> = vec![]; // CurseForge 목록
    let mut listed_curse: Vec<(String, u64)> = vec![]; // modlist.html용 (파일 이름, 모드 번호)
    let mut skip_rel: std::collections::HashSet<String> = Default::default();
    for h in &hashed {
        if o.format == "modrinth" {
            if let Some(v) = found_modrinth.get(&h.sha1) {
                linked.push(v.clone());
                skip_rel.insert(h.rel.clone());
            }
        } else if let Some(p) = found_curse.get(&h.sha1) {
            linked_curse.push(*p);
            listed_curse.push((h.rel.clone(), p.0));
            skip_rel.insert(h.rel.clone());
        }
    }
    // 못 찾아서 jar째 담길 모드 (이름만, 너무 많으면 앞쪽만)
    let unlinked_all: Vec<String> = hashed.iter().filter(|h| h.rel.starts_with("mods/") && !skip_rel.contains(&h.rel)).map(|h| h.rel.trim_start_matches("mods/").to_string()).collect();
    let unlinked_count = unlinked_all.len();
    let unlinked: Vec<String> = unlinked_all.into_iter().take(30).collect();
    let (prefix, extras): (&str, Vec<(&str, Vec<u8>)>) = match o.format.as_str() {
        "modrinth" => ("overrides/", vec![("modrinth.index.json", serde_json::to_vec_pretty(&modrinth_index(&name, &version, &mc, &loader, &lv, &linked)).unwrap_or_default())]),
        "curseforge" => (
            "overrides/",
            vec![
                ("manifest.json", serde_json::to_vec_pretty(&curse_manifest(&name, &version, &mc, &loader, &lv, &linked_curse)).unwrap_or_default()),
                ("modlist.html", curse_modlist(&listed_curse).into_bytes()),
            ],
        ),
        _ => ("minecraft/", prism_files(&name, &mc, &loader, &lv)),
    };
    let mut extras = extras;
    let notes = o.notes.trim().chars().take(20_000).collect::<String>();
    if !notes.is_empty() {
        extras.push((
            "CHANGELOG.md",
            format!(
                "# {name} {version}

{notes}
"
            )
            .into_bytes(),
        ));
    }
    let entries: Vec<(String, PathBuf)> = files.into_iter().filter(|f| !skip_rel.contains(&f.0)).map(|(rel, path)| (format!("{prefix}{rel}"), path)).collect();
    let total = entries.len().max(1);
    let base: u8 = if link { 45 } else { 0 };
    progress("파일을 담는 중", base);
    let (app2, d2) = (app.clone(), dest.clone());
    let last = std::sync::atomic::AtomicU8::new(255);
    let (done, skipped) = tauri::async_runtime::spawn_blocking(move || {
        write_archive(&d2, &extras, &entries, &|i| {
            let p = base + ((100 - base as usize) * i / total) as u8;
            if last.swap(p, std::sync::atomic::Ordering::Relaxed) != p {
                let _ = app2.emit("inst-export:progress", json!({ "text": "파일을 담는 중", "percent": p }));
            }
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    // 다음 내보내기의 패치노트 초안을 위해 이번 모드 목록을 기억한다
    let (iid, ver) = (inst.id.clone(), version.clone());
    let _ = tauri::async_runtime::spawn_blocking(move || crate::mods::patchnotes::remember_export(&iid, &ver, &crate::mods::compare::mod_entries(&iid, &instance::dir_of(&iid).join("mods")))).await;
    Ok(json!({ "ok": true, "path": dest.to_string_lossy(), "files": done, "linked": linked.len() + linked_curse.len(), "skipped": skipped, "unlinked": unlinked, "unlinkedCount": unlinked_count }))
}

// 만든 파일을 탐색기에서 보여 준다
#[tauri::command]
pub fn inst_export_show(app: AppHandle, path: String) -> String {
    let p = PathBuf::from(path);
    if !p.is_file() {
        return "파일을 찾지 못했어요.".into();
    }
    system::reveal(&app, &p).err().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn tree(d: &Path) {
        for (p, body) in [
            ("mods/a.jar", "jar"),
            ("config/a.toml", "x = 1"),
            ("options.txt", "fov:70"),
            ("saves/World/level.dat", "w"),
            ("saves/World/session.lock", "s"),
            ("logs/latest.log", "l"),
            ("instance.json", "{}"),
            (".mylauncher-pack.json", "{}"),
            ("hs_err_pid1.log", "e"),
        ] {
            let f = d.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
    }

    #[test]
    fn expands_only_chosen_files() {
        let d = std::env::temp_dir().join(format!("mylauncher-export-a-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        tree(&d);
        let all = expand(&d, &["mods".into(), "config".into(), "options.txt".into(), "instance.json".into(), "config/a.toml".into(), ".mylauncher-pack.json".into()]).unwrap();
        assert_eq!(all.keys().map(String::as_str).collect::<Vec<_>>(), ["config/a.toml", "mods/a.jar", "options.txt"]); // 겹친 선택은 한 번, 정보 파일은 뺀다
        let worlds = expand(&d, &["saves".into()]).unwrap();
        assert_eq!(worlds.keys().map(String::as_str).collect::<Vec<_>>(), ["saves/World/level.dat"]); // 고르면 월드도 담는다 (게임이 잠그는 session.lock은 뺀다)
        assert!(expand(&d, &["saves/World/session.lock".into()]).unwrap().is_empty());
        assert!(expand(&d, &["../x".into()]).is_err() && expand(&d, &["/etc".into()]).is_err() && expand(&d, &["a\\b".into()]).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    // C5: 옛 파일을 다른 프로그램이 열고 있어 못 바꾸면 .part는 지우고 옛 파일은 그대로 둔다. 열고 있지 않으면 한 번에 덮어쓴다.
    #[cfg(windows)]
    #[test]
    fn write_archive_cleans_part_and_keeps_old_when_replace_fails() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("mylauncher-export-c5-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        tree(&d);
        let entries: Vec<(String, PathBuf)> = vec![("mods/a.jar".into(), d.join("mods/a.jar"))];
        let dest = d.join("out.zip");
        std::fs::write(&dest, "old").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&dest).unwrap();
        assert!(write_archive(&dest, &[], &entries, &|_| {}).is_err());
        drop(held);
        assert!(!d.join("out.zip.part").exists());
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old");
        assert!(write_archive(&dest, &[], &entries, &|_| {}).is_ok());
        assert!(zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).is_ok());
        assert!(!d.join("out.zip.part").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn writes_prism_zip_that_import_reads() {
        let d = std::env::temp_dir().join(format!("mylauncher-export-b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        tree(&d);
        let files = expand(&d, &["mods".into(), "config".into(), "options.txt".into()]).unwrap();
        let entries: Vec<(String, PathBuf)> = files.into_iter().map(|(r, p)| (format!("minecraft/{r}"), p)).collect();
        let dest = d.join("out.zip");
        let (done, skipped) = write_archive(&dest, &prism_files("내 인스턴스\n이름", "1.20.1", "forge", "47.4.10"), &entries, &|_| {}).unwrap();
        assert_eq!((done, skipped), (3, 0));
        assert!(!d.join("out.zip.part").exists());
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(String::from).collect();
        names.sort();
        assert_eq!(names, ["instance.cfg", "minecraft/config/a.toml", "minecraft/mods/a.jar", "minecraft/options.txt", "mmc-pack.json"]);
        let (mut pack, mut cfg) = (String::new(), String::new());
        zip.by_name("mmc-pack.json").unwrap().read_to_string(&mut pack).unwrap();
        zip.by_name("instance.cfg").unwrap().read_to_string(&mut cfg).unwrap();
        let plan = crate::packs::parse_mmc(&serde_json::from_str(&pack).unwrap(), "", Some(&cfg)).unwrap();
        assert_eq!((plan.mc.as_str(), plan.loader.as_str(), plan.loader_version.as_str(), plan.name.as_str()), ("1.20.1", "forge", "47.4.10", "내 인스턴스 이름"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reads_client_only_side_from_mod_files() {
        let client = "[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\n modId=\"forge\"\n mandatory=true\n side=\"BOTH\" # x\n[[dependencies.a]]\n modId=\"minecraft\"\n side=\"CLIENT\"\n";
        assert_eq!(toml_side(client), Side::Client);
        let both = "[[dependencies.a]]\nmodId=\"minecraft\"\nside=\"BOTH\"\n";
        assert_eq!(toml_side(both), Side::Both);
        assert_eq!(toml_side("[[mods]]\nmodId=\"a\"\n"), Side::Both); // 적혀 있지 않으면 양쪽
                                                                      // 실제 jar: fabric.mod.json의 environment
        let d = std::env::temp_dir().join(format!("mylauncher-export-side-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (name, env, want) in [("c.jar", "client", Side::Client), ("s.jar", "server", Side::Server), ("b.jar", "*", Side::Both)] {
            let mut z = zip::ZipWriter::new(std::fs::File::create(d.join(name)).unwrap());
            z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(format!("{{\"id\":\"x\",\"environment\":\"{env}\"}}").as_bytes()).unwrap();
            z.finish().unwrap();
            assert_eq!(jar_side(&d.join(name)), want);
        }
        assert_eq!(jar_side(&d.join("missing.jar")), Side::Both);
        let _ = std::fs::remove_dir_all(&d);
    }

    // 내 PC의 모드 폴더로 분류가 되는지 본다: MODS_DIR=폴더 cargo test live_sides -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_sides() {
        let dir = PathBuf::from(std::env::var("MODS_DIR").expect("MODS_DIR"));
        let (mut c, mut s, mut b) = (vec![], 0, 0);
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            match jar_side(&e.path()) {
                Side::Client => c.push(e.file_name().to_string_lossy().to_string()),
                Side::Server => s += 1,
                Side::Both => b += 1,
            }
        }
        println!("client {} server {} both {}\n{}", c.len(), s, b, c.join("\n"));
    }

    #[test]
    fn curse_match_needs_the_same_sha1_when_known() {
        let item = |sha: &str, print| Hashed { rel: format!("mods/{sha}.jar"), sha1: sha.repeat(40), print };
        let hit = |print: u32, id: u64, sha: Option<&str>| json!({ "id": id, "file": { "id": id * 10, "fileFingerprint": print, "hashes": sha.map(|s| vec![json!({ "algo": 1, "value": s.repeat(40) })]).unwrap_or_default() } });
        let items = [item("a", 1), item("b", 1), item("c", 2), item("d", 3)];
        let v = json!({ "data": { "exactMatches": [hit(1, 5, Some("A")), hit(2, 6, None), hit(3, 7, Some("e"))] } });
        let mut out = HashMap::new();
        curse_matches(&items, &v, &mut out);
        assert_eq!(out.get(&"a".repeat(40)), Some(&(5, 50))); // 진짜 그 파일
        assert!(!out.contains_key(&"b".repeat(40)) && !out.contains_key(&"d".repeat(40))); // 지문만 같은 다른 파일
        assert_eq!(out.get(&"c".repeat(40)), Some(&(6, 60))); // 사이트가 SHA-1을 안 알려 줌: 전처럼
    }

    #[test]
    fn modlist_html_lists_linked_mods_and_escapes_names() {
        let html = curse_modlist(&[("mods/jei-1.20.1.jar".into(), 238222), ("mods/a<b>&\"c.jar".into(), 5)]);
        assert!(html.starts_with("<ul>") && html.ends_with("</ul>"));
        assert!(html.contains("<li><a href=\"https://www.curseforge.com/projects/238222\">jei-1.20.1.jar</a></li>"));
        assert!(html.contains("a&lt;b&gt;&amp;&quot;c.jar") && !html.contains("<b>"));
        assert_eq!(curse_modlist(&[]), "<ul>\r\n</ul>");
    }

    #[test]
    fn modpack_files_are_read_back_by_import() {
        let file = json!({ "path": "mods/a.jar", "hashes": { "sha1": "a".repeat(40), "sha512": "b".repeat(128) }, "downloads": ["https://cdn.modrinth.com/data/x/versions/y/a.jar"], "fileSize": 3 });
        let plan = modrinth::parse_index(&modrinth_index("내 팩", "1.2.0", "1.20.1", "neoforge", "21.1.200", &[file])).unwrap();
        assert_eq!((plan.mc.as_str(), plan.loader.as_str(), plan.loader_version.as_str(), plan.files.len()), ("1.20.1", "neoforge", "21.1.200", 1));
        let m = curse_manifest("내 팩", "1.2.0", "1.20.1", "forge", "47.4.10", &[(5, 6), (7, 8)]);
        let (name, mc, loader, lv, overrides) = curseforge::parse_manifest(&m).unwrap();
        assert_eq!((name.as_str(), mc.as_str(), loader.as_str(), lv.as_str(), overrides.as_str()), ("내 팩", "1.20.1", "forge", "47.4.10", "overrides"));
        assert_eq!(m["files"][1], json!({ "projectID": 7, "fileID": 8, "required": true }));
        let v = curse_manifest("x", "1", "1.21.1", "vanilla", "", &[]);
        assert_eq!(curseforge::parse_manifest(&v).unwrap().2, "vanilla");
        assert!(linkable("mods/a.jar") && !linkable("mods/sub/a.jar") && !linkable("config/a.jar") && linkable("resourcepacks/p.zip") && !linkable("mods/a.jar.disabled"));
    }
}
