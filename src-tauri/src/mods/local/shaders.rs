// 셰이더팩(게임 폴더의 shaderpacks)을 목록으로 만들고, 추가·휴지통 보내기·고르기를 한다 (기존 game/shaders.js + ipc/mods.js 셰이더 부분).
// 고른 팩은 셰이더 모드 Oculus의 설정 파일(config/oculus.properties)에 적어서, 게임을 켜면 바로 적용되게 한다.
use crate::core::{jsonfile, system};
use crate::game::library;
use crate::mods::manifest::Kind;
use crate::mods::state;
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

pub const SHADER_DIR: &str = "shaderpacks";
const MAX_SHADER_BYTES: u64 = 50 * 1024 * 1024;
const MAX_SHADERS: usize = 200;

fn zip_re() -> &'static Regex {
    crate::re!(r"^[A-Za-z0-9._+()\-\[\] ]{1,150}\.zip$")
}
fn folder_re() -> &'static Regex {
    crate::re!(r"^[A-Za-z0-9._+()\-\[\] ]{1,150}$")
}

fn is_safe_name(n: &str) -> bool {
    n == n.trim() && !n.contains("..") && (zip_re().is_match(n) || folder_re().is_match(n))
}

fn dir(game: &Path) -> PathBuf {
    game.join(SHADER_DIR)
}

// 셰이더를 그려 주는 모드. 설정 파일 위치가 모드마다 다르다.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Iris,
    Oculus,
    OptiFine,
}

impl Engine {
    pub fn label(self) -> &'static str {
        match self {
            Engine::Iris => "Iris",
            Engine::Oculus => "Oculus",
            Engine::OptiFine => "OptiFine",
        }
    }
    fn config(self, game: &Path) -> PathBuf {
        match self {
            Engine::Iris => game.join("config").join("iris.properties"),
            Engine::Oculus => game.join("config").join("oculus.properties"),
            Engine::OptiFine => game.join("optionsshaders.txt"),
        }
    }
}

// 모드 파일 이름이 셰이더 모드인지 (iris-…, oculus-…, OptiFine_…). 호환용 보조 모드(…-compat, flywheel)는 뺀다.
pub fn engine_of(file: &str) -> Option<Engine> {
    let (base, _) = crate::mods::list::local_mod_name(file)?;
    let lower = base.to_lowercase();
    if lower.contains("compat") || lower.contains("flywheel") {
        return None;
    }
    let r = crate::re!(r"^(iris|oculus|optifine)[-_+ ]");
    match r.captures(&lower)?.get(1)?.as_str() {
        "iris" => Some(Engine::Iris),
        "oculus" => Some(Engine::Oculus),
        _ => Some(Engine::OptiFine),
    }
}

// 이 인스턴스의 셰이더 모드: (종류, 모드 파일들, 하나라도 켜져 있는지). 없으면 None. 여럿이면 Iris → Oculus → OptiFine 순.
pub fn detect(game: &Path) -> Option<(Engine, Vec<String>, bool)> {
    let mods = crate::mods::list::list_local_mods(&game.join("mods"));
    [Engine::Iris, Engine::Oculus, Engine::OptiFine].into_iter().find_map(|e| {
        let mine: Vec<&Value> = mods.iter().filter(|m| m["file"].as_str().and_then(engine_of) == Some(e)).collect();
        (!mine.is_empty()).then(|| (e, mine.iter().filter_map(|m| m["file"].as_str().map(String::from)).collect(), mine.iter().any(|m| m["enabled"] == true)))
    })
}

// 셰이더팩 선택을 적을 설정 파일의 주인: 서버 인스턴스는 Oculus, 그 밖에는 설치된 셰이더 모드(없으면 Oculus).
fn engine_for(game: &Path) -> Engine {
    if crate::game::instance::is_managed_active() {
        return Engine::Oculus;
    }
    detect(game).map(|d| d.0).unwrap_or(Engine::Oculus)
}
#[cfg(test)]
fn config_file(game: &Path) -> PathBuf {
    engine_for(game).config(game)
}

pub fn list_packs(game: &Path) -> Vec<Value> {
    let Ok(rd) = std::fs::read_dir(dir(game)) else { return vec![] };
    let mut packs: Vec<(String, Value)> = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !is_safe_name(&name) {
            continue;
        }
        let Ok(m) = std::fs::metadata(e.path()) else { continue };
        if m.is_file() && zip_re().is_match(&name) {
            packs.push((name.clone(), json!({ "name": name, "size": m.len(), "folder": false })));
        } else if m.is_dir() && !name.to_lowercase().ends_with(".zip") {
            packs.push((name.clone(), json!({ "name": name, "size": 0, "folder": true })));
        }
    }
    packs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.0.cmp(&b.0)));
    packs.into_iter().take(MAX_SHADERS).map(|p| p.1).collect()
}

pub fn resolve_pack(game: &Path, name: &str) -> Option<PathBuf> {
    if !is_safe_name(name) || !list_packs(game).iter().any(|p| p["name"] == name) {
        return None;
    }
    let file = dir(game).join(name);
    (file.parent() == Some(dir(game).as_path())).then_some(file)
}

fn read_lines(game: &Path, e: Engine) -> Vec<String> {
    // UTF-8이 아닌 설정 파일(OptiFine 등)도 읽을 수 있게 깨진 글자는 대체 글자로 읽는다 (읽기 전용: 쓸 때는 원래 바이트를 그대로 둔다)
    std::fs::read(e.config(game)).map(|b| jsonfile::strip_bom(&String::from_utf8_lossy(&b)).replace("\r\n", "\n").split('\n').map(String::from).collect()).unwrap_or_default()
}

fn key_of(line: &str) -> Option<String> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') || t.starts_with('!') {
        return None;
    }
    crate::re!(r"^([^=:\s]+)\s*[=:]").captures(t).map(|c| c[1].to_string())
}

// 지금 고른 셰이더팩 (셰이더가 꺼져 있거나 이름이 이상하면 None)
pub fn read_selected(game: &Path) -> Option<String> {
    read_selected_with(game, engine_for(game))
}

fn read_selected_with(game: &Path, engine: Engine) -> Option<String> {
    let mut pack = None;
    let mut enabled = true;
    for line in read_lines(game, engine) {
        let Some(key) = key_of(&line) else { continue };
        let value = line.find(['=', ':']).map(|i| line[i + 1..].trim().to_string()).unwrap_or_default();
        if key == "shaderPack" {
            pack = Some(value.clone());
        }
        if key == "enableShaders" {
            enabled = value.eq_ignore_ascii_case("true");
        }
    }
    // OptiFine은 꺼짐을 "OFF"(또는 "(internal)")라는 팩 이름으로 적는다
    pack.filter(|p| enabled && is_safe_name(p) && !(engine == Engine::OptiFine && (p == "OFF" || p == "(internal)")))
}

// 셰이더팩을 고른다 (None이면 셰이더 끄기). 다른 줄은 그대로 두고 shaderPack·enableShaders 두 줄만 바꾼다.
pub fn write_selected(game: &Path, pack: Option<&str>) -> Result<(), String> {
    write_selected_with(game, engine_for(game), pack)
}

fn write_selected_with(game: &Path, engine: Engine, pack: Option<&str>) -> Result<(), String> {
    let values: Vec<(&str, String)> = if engine == Engine::OptiFine {
        vec![("shaderPack", pack.unwrap_or("OFF").to_string())]
    } else {
        vec![("shaderPack", pack.unwrap_or("").to_string()), ("enableShaders", if pack.is_some() { "true" } else { "false" }.to_string())]
    };
    // 파일을 바이트 그대로 읽는다: 없으면 새로 만들지만, 있는데 못 읽으면 쓰지 않는다 (한 줄만 남겨 설정을 날리지 않게)
    let file = engine.config(game);
    let raw = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(format!("셰이더 설정 파일을 읽지 못했어요. ({e})")),
    };
    let mut done = vec![];
    // 바꿀 줄 말고 다른 줄은 UTF-8이 아니어도 바이트를 그대로 둔다 (맨 앞 BOM·줄 끝 \r 포함)
    let mut lines: Vec<Vec<u8>> = raw
        .split(|b| *b == b'\n')
        .enumerate()
        .map(|(n, line)| {
            let bom: &[u8] = if n == 0 && line.starts_with(&[0xEF, 0xBB, 0xBF]) { &line[..3] } else { &[] };
            let body = &line[bom.len()..];
            let (body, cr): (&[u8], &[u8]) = if body.ends_with(b"\r") { (&body[..body.len() - 1], b"\r") } else { (body, b"") };
            match key_of(&String::from_utf8_lossy(body)) {
                Some(k) if !done.contains(&k) => match values.iter().find(|(vk, _)| *vk == k) {
                    Some((vk, v)) => {
                        done.push(k.clone());
                        [bom, format!("{vk}={v}").as_bytes(), cr].concat()
                    }
                    None => line.to_vec(),
                },
                _ => line.to_vec(),
            }
        })
        .collect();
    while lines.last().is_some_and(|l| l.is_empty() || l == b"\r") {
        lines.pop();
    }
    for (k, v) in &values {
        if !done.iter().any(|d| d == k) {
            lines.push(format!("{k}={v}").into_bytes());
        }
    }
    let mut out = lines.join(&b'\n');
    out.push(b'\n');
    jsonfile::write_atomic(&file, &out)
}

pub fn add_pack(game: &Path, source: &Path) -> Result<String, String> {
    let name = source.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if !zip_re().is_match(&name) || name.contains("..") || name != name.trim() {
        return Err("이름이 영문·숫자로 된 .zip 파일만 넣을 수 있어요. 파일 이름을 바꾼 뒤 다시 해 주세요.".into());
    }
    let m = std::fs::metadata(source).map_err(|_| "파일을 찾을 수 없어요.".to_string())?;
    if !m.is_file() {
        return Err("파일을 골라 주세요.".into());
    }
    if m.len() > MAX_SHADER_BYTES {
        return Err("50MB보다 큰 셰이더팩은 넣을 수 없어요.".into());
    }
    let mut head = [0u8; 2];
    use std::io::Read;
    std::fs::File::open(source).and_then(|mut f| f.read_exact(&mut head)).map_err(|_| "파일을 읽지 못했어요.".to_string())?;
    if &head != b"PK" {
        return Err("올바른 zip 파일이 아니에요.".into());
    }
    let target = dir(game).join(&name);
    if target.exists() {
        return Err("같은 이름의 셰이더팩이 이미 있어요.".into());
    }
    std::fs::create_dir_all(dir(game)).map_err(|_| "셰이더팩을 복사하지 못했어요.".to_string())?;
    std::fs::copy(source, &target).map_err(|_| "셰이더팩을 복사하지 못했어요.".to_string())?;
    Ok(name)
}

// 화면에 보낼 목록: { packs: [{ name, size, folder, server }], selected, running, error? }
fn list_result(error: Option<&str>) -> Value {
    let game = library::game_dir();
    let server: Vec<String> = state::read_pack_state(&game, Kind::ShaderPack);
    let packs: Vec<Value> = list_packs(&game)
        .into_iter()
        .map(|mut p| {
            p["server"] = server.iter().any(|s| p["name"] == s.as_str()).into();
            p
        })
        .collect();
    let sel = read_selected(&game).filter(|s| packs.iter().any(|p| p["name"] == s.as_str()));
    let managed = crate::game::instance::is_managed_active();
    let mut v = json!({ "packs": packs, "selected": sel, "running": crate::game::is_busy(&crate::game::instance::active_id()), "managed": managed });
    // 서버 모드로 관리하지 않는 인스턴스는 설치된 셰이더 모드를 보여 준다 (없으면 null)
    v["engine"] = if managed { Value::Null } else { detect(&game).map(|(e, files, on)| json!({ "kind": e.label(), "enabled": on, "files": files })).unwrap_or(Value::Null) };
    if let Some(e) = error {
        v["error"] = e.into();
    }
    v
}

#[tauri::command]
pub fn shaders_list() -> Value {
    list_result(None)
}

#[tauri::command]
pub fn shaders_select(name: Option<String>) -> Value {
    let game = library::game_dir();
    if crate::game::is_busy(&crate::game::instance::active_id()) {
        return list_result(Some("게임이 켜져 있어서 바꿀 수 없어요. 게임 안의 셰이더 설정에서 바꾸거나, 게임을 끈 뒤 다시 해 주세요."));
    }
    if let Some(n) = &name {
        if resolve_pack(&game, n).is_none() {
            return list_result(Some("그 셰이더팩을 찾을 수 없어요."));
        }
    }
    if write_selected(&game, name.as_deref()).is_err() {
        return list_result(Some("셰이더 설정 파일을 저장하지 못했어요."));
    }
    list_result(None)
}

// 셰이더 모드 켜고 끄기 (서버 모드로 관리하지 않는 인스턴스만). 모드 파일 이름에 .disabled를 붙이거나 뗀다.
#[tauri::command]
pub fn shaders_set_engine(enabled: bool) -> Value {
    let game = library::game_dir();
    if crate::game::instance::is_managed_active() {
        return list_result(Some("서버 인스턴스의 셰이더 모드는 모드 목록의 선택 모드로 켜고 꺼요."));
    }
    if crate::game::is_busy(&crate::game::instance::active_id()) {
        return list_result(Some("게임이 켜져 있어서 바꿀 수 없어요. 게임을 끈 뒤 다시 해 주세요."));
    }
    let Some((_, files, _)) = detect(&game) else { return list_result(Some("이 인스턴스에 셰이더 모드가 없어요.")) };
    for f in files {
        if let Err(msg) = crate::mods::list::rename_local_mod(&game, &f, enabled) {
            return list_result(Some(msg));
        }
    }
    list_result(None)
}

#[tauri::command]
pub async fn shaders_add(app: AppHandle) -> Value {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("셰이더팩 선택 (.zip)").add_filter("셰이더팩", &["zip"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(path) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return list_result(None) };
    match add_pack(&library::game_dir(), &path) {
        Ok(name) => {
            let mut v = list_result(None);
            v["added"] = name.into();
            v
        }
        Err(e) => list_result(Some(&e)),
    }
}

// 휴지통으로 보낸다 (영구 삭제가 아니라 되살릴 수 있다). 서버가 나눠 준 팩은 다음 시작 때 다시 받으므로 지우지 않는다.
#[tauri::command]
pub fn shaders_trash(name: String) -> Value {
    if crate::game::is_busy(&crate::game::instance::active_id()) {
        return list_result(Some("게임이 켜져 있어서 지울 수 없어요. 게임을 끈 뒤 다시 해 주세요."));
    }
    let game = library::game_dir();
    let list = list_result(None);
    let pack = list["packs"].as_array().into_iter().flatten().find(|p| p["name"] == name.as_str()).cloned();
    let Some(file) = pack.as_ref().and_then(|_| resolve_pack(&game, &name)) else { return list_result(Some("그 셰이더팩을 찾을 수 없어요.")) };
    if pack.unwrap()["server"] == true {
        return list_result(Some("서버가 나눠 준 셰이더팩은 지울 수 없어요."));
    }
    if list["selected"] == name.as_str() {
        let _ = write_selected(&game, None);
    }
    if system::move_to_trash(&file).is_err() {
        return list_result(Some("휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요."));
    }
    list_result(None)
}

#[tauri::command]
pub fn shaders_open_folder(app: AppHandle) -> String {
    let d = dir(&library::game_dir());
    let _ = std::fs::create_dir_all(&d);
    system::open_path(&app, &d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_and_configs() {
        assert_eq!(engine_of("iris-1.7.3+mc1.20.1.jar"), Some(Engine::Iris));
        assert_eq!(engine_of("oculus-mc1.20.1-1.7.0.jar.disabled"), Some(Engine::Oculus));
        assert_eq!(engine_of("OptiFine_1.20.1_HD_U_I6.jar"), Some(Engine::OptiFine));
        for no in ["iris-flywheel-compat-1.0.jar", "oculus-flywheel-compat-1.20.1-0.2.0.jar", "irish-mod.jar", "optifabric-1.jar", "embeddium-0.3.jar", "sodium-fabric.jar", "iris.txt"] {
            assert_eq!(engine_of(no), None, "{no}");
        }
        let g = std::env::temp_dir().join(format!("mln-shengine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        std::fs::create_dir_all(g.join("mods")).unwrap();
        assert!(detect(&g).is_none());
        std::fs::write(g.join("mods").join("oculus-mc1.20.1-1.7.0.jar.disabled"), b"x").unwrap();
        std::fs::write(g.join("mods").join("sodium-1.jar"), b"x").unwrap();
        let (e, files, on) = detect(&g).unwrap();
        assert_eq!((e, files.len(), on), (Engine::Oculus, 1, false));
        std::fs::write(g.join("mods").join("iris-1.7.3.jar"), b"x").unwrap();
        assert_eq!(detect(&g).unwrap().0, Engine::Iris); // Iris가 우선
                                                         // 설정 파일은 셰이더 모드마다 따로
        write_selected_with(&g, Engine::Iris, Some("BSL.zip")).unwrap();
        assert_eq!(read_selected_with(&g, Engine::Iris).as_deref(), Some("BSL.zip"));
        assert!(g.join("config").join("iris.properties").exists() && !g.join("config").join("oculus.properties").exists());
        // OptiFine은 shaderPack 한 줄만 쓰고 끄기는 OFF
        std::fs::write(g.join("optionsshaders.txt"), "antialiasingLevel=0\nshaderPack=OFF\n").unwrap();
        write_selected_with(&g, Engine::OptiFine, Some("BSL.zip")).unwrap();
        assert_eq!(std::fs::read_to_string(g.join("optionsshaders.txt")).unwrap(), "antialiasingLevel=0\nshaderPack=BSL.zip\n");
        assert_eq!(read_selected_with(&g, Engine::OptiFine).as_deref(), Some("BSL.zip"));
        write_selected_with(&g, Engine::OptiFine, None).unwrap();
        assert_eq!(read_selected_with(&g, Engine::OptiFine), None);
        let _ = std::fs::remove_dir_all(g);
    }

    // N2: UTF-8이 아닌 줄이 있어도 다른 줄은 바이트 그대로 두고, 못 읽으면 쓰지 않는다
    #[test]
    fn select_keeps_non_utf8_lines() {
        let g = std::env::temp_dir().join(format!("mlw-sh-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        std::fs::create_dir_all(&g).unwrap();
        let f = g.join("optionsshaders.txt");
        std::fs::write(&f, b"# caf\xe9\r\nantialiasingLevel=0\r\nshaderPack=OFF\r\nname=\xff\xfe\r\n").unwrap();
        write_selected_with(&g, Engine::OptiFine, Some("BSL.zip")).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"# caf\xe9\r\nantialiasingLevel=0\r\nshaderPack=BSL.zip\r\nname=\xff\xfe\r\n".to_vec());
        assert_eq!(read_selected_with(&g, Engine::OptiFine).as_deref(), Some("BSL.zip"));
        // 있는데 못 읽으면(파일 자리에 폴더) 쓰지 않고 오류
        std::fs::remove_file(&f).unwrap();
        std::fs::create_dir_all(&f).unwrap();
        assert!(write_selected_with(&g, Engine::OptiFine, Some("X.zip")).is_err());
        assert!(f.is_dir());
        let _ = std::fs::remove_dir_all(g);
    }

    #[test]
    fn select_writes_only_two_lines() {
        let g = std::env::temp_dir().join(format!("mlw-sh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        std::fs::create_dir_all(g.join("config")).unwrap();
        std::fs::create_dir_all(g.join(SHADER_DIR).join("BSL")).unwrap();
        std::fs::write(config_file(&g), "#comment\nmaxShadowRenderDistance=32\nshaderPack=old.zip\n").unwrap();
        write_selected(&g, Some("BSL")).unwrap();
        let t = std::fs::read_to_string(config_file(&g)).unwrap();
        assert!(t.contains("#comment\nmaxShadowRenderDistance=32\nshaderPack=BSL\nenableShaders=true"));
        assert_eq!(read_selected(&g).as_deref(), Some("BSL"));
        write_selected(&g, None).unwrap();
        assert_eq!(read_selected(&g), None);
        assert!(resolve_pack(&g, "../x").is_none());
        let _ = std::fs::remove_dir_all(g);
    }
}
