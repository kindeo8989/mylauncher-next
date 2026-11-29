// 모드 목록 화면 (기존 game/mod-list.js + ipc/mods.js): 서버 목록과 내 폴더를 비교한 상태, 선택 모드·팩 스위치, 내 설정 유지,
// 중복 모드 옮기기, 모드 폴더·원본 링크 열기. 여기서는 읽기·설정만 하고, 실제 받기·삭제는 게임 시작 때 sync가 한다.
use super::manifest::{self, entry_kind, mod_id_from_file_name, safe_mod_file_name, safe_pack_file_name, Kind};
use super::state::{self, HashCache};
use crate::core::system;
use crate::game::library;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

const DISABLED_DIR: &str = "mods-disabled";
const MANIFEST_CACHE: Duration = Duration::from_secs(60);

// 서버 목록에는 이름·설명이 없어서, 아는 모드는 쉬운 이름과 설명을 적어 둔다. (id, 이름, 설명, 자작, 제작자)
const MOD_INFO: [(&str, &str, &str, bool, &str); 6] = [
    ("rpgcore", "RPG Core", "서버의 RPG 핵심 모드예요.", true, "kindeo"),
    ("geckolib", "GeckoLib", "다른 모드의 애니메이션을 돕는 라이브러리예요.", false, ""),
    ("epic-fight", "Epic Fight", "전투 동작을 바꾸는 모드예요.", false, ""),
    ("shouldersurfing", "Shoulder Surfing", "어깨 너머 시점의 3인칭 카메라 모드예요.", false, ""),
    ("embeddium", "Embeddium", "화면 그리는 속도를 높여 주는 성능 모드예요.", false, ""),
    ("oculus", "Oculus", "셰이더(화려한 빛 효과)를 쓰게 해 주는 모드예요. 보통 Embeddium과 함께 켜야 해요.", false, ""),
];

static CACHE: Mutex<Option<(Instant, Value, bool)>> = Mutex::new(None);

fn preview_on() -> bool {
    crate::game::settings::load()["previewChannel"] == true
}

// 서버의 모드 목록은 60초 기억해 둔다 (스위치를 누를 때마다 다시 받지 않게). 먼저 받아 보기를 켜고 끄면 다른 목록이라 새로 받는다.
pub async fn get_manifest(force: bool) -> Result<Value, String> {
    let preview = preview_on();
    if !force {
        if let Some((at, m, p)) = CACHE.lock().unwrap().as_ref() {
            if *p == preview && at.elapsed() < MANIFEST_CACHE {
                return Ok(m.clone());
            }
        }
    }
    let m = manifest::fetch_manifest(preview, &CancellationToken::new()).await?;
    *CACHE.lock().unwrap() = Some((Instant::now(), m.clone(), preview));
    Ok(m)
}

fn list_jars(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar")).collect()).unwrap_or_default()
}

// 직접 관리하는 모드: 파일 이름 `x.jar`는 켜진 모드, `x.jar.disabled`는 꺼진 모드 (프리즘 런처와 같은 방식이라 게임이 꺼진 모드는 읽지 않는다).
// 파일 이름 검사: 폴더·위쪽 폴더·윈도우가 못 쓰는 글자는 거부한다. 돌려주는 값: (켜진 모드 이름 .jar, 지금 꺼져 있는지)
pub fn local_mod_name(file: &str) -> Option<(String, bool)> {
    let (base, disabled) = match file.strip_suffix(".disabled") {
        Some(b) => (b, true),
        None => (file, false),
    };
    let ok = base.to_lowercase().ends_with(".jar")
        && base.len() > 4
        && base.len() <= 200
        && base == base.trim()
        && !base.contains("..")
        && !base.chars().any(|c| c.is_control() || "<>:\"|?*/\\".contains(c));
    ok.then(|| (base.to_string(), disabled))
}

pub fn list_local_mods(dir: &Path) -> Vec<Value> {
    let mut out: Vec<(String, Value)> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .filter_map(|e| {
                    let file = e.file_name().to_string_lossy().to_string();
                    let (base, disabled) = local_mod_name(&file)?;
                    Some((base.to_lowercase(), json!({ "file": file, "size": e.metadata().map(|m| m.len()).unwrap_or(0), "enabled": !disabled })))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.into_iter().map(|x| x.1).collect()
}

pub fn clean_text(v: &Value, max: usize) -> Value {
    match v.as_str().and_then(|s| super::meta::clean_text(s, max, false)) {
        Some(s) => json!(s),
        None => Value::Null,
    }
}

fn build(m: &Value, game: &Path) -> Value {
    let mut hashes = HashCache::open(game, true);
    let mods_dir = game.join("mods");
    let jars = list_jars(&mods_dir);
    let enabled: HashSet<String> = state::read_enabled_optional().into_iter().collect();
    let ours: HashSet<String> = state::read_state(game).into_iter().map(|n| n.to_lowercase()).collect();
    let mut required = vec![];
    let mut optional = vec![];
    for f in m["files"].as_array().into_iter().flatten() {
        if f["side"] == "server" {
            continue;
        }
        let Some(name) = f["path"].as_str().and_then(safe_mod_file_name) else { continue };
        let id = mod_id_from_file_name(&name);
        // 원격 설정(서명됨)에 있으면 그 설명을, 없으면 코드에 적어 둔 기본 설명을 쓴다. (이름, 설명, 자작, 제작자)
        let info: Option<(String, String, bool, String)> = crate::update::config::mod_info(&id)
            .map(|r| (r.name, r.desc, r.own, r.author))
            .or_else(|| MOD_INFO.iter().find(|i| i.0 == id).map(|i| (i.1.to_string(), i.2.to_string(), i.3, i.4.to_string())));
        let size = f["size"].as_u64().unwrap_or(0);
        let sha = f["sha256"].as_str().unwrap_or("").to_lowercase();
        let file = mods_dir.join(&name);
        let (status, installed_file) = if file.exists() {
            let same = std::fs::metadata(&file).map(|m| m.len() == size).unwrap_or(false) && hashes.sha256(&file).as_deref() == Some(sha.as_str());
            (if same { "installed" } else { "changed" }, None)
        } else {
            match jars.iter().find(|n| n.to_lowercase() != name.to_lowercase() && mod_id_from_file_name(n) == id) {
                Some(other) => ("update", Some(other.clone())),
                None => ("missing", None),
            }
        };
        let mut row = json!({
            "id": id,
            "name": info.as_ref().map(|i| i.0.clone()).unwrap_or(id.clone()),
            "description": info.as_ref().map(|i| i.1.as_str()).unwrap_or(""),
            "fileName": name,
            "size": size,
            "status": status,
            "optional": f["optional"] == true,
            "own": info.as_ref().is_some_and(|i| i.2),
            "author": info.as_ref().map(|i| i.3.as_str()).unwrap_or(""),
            "license": clean_text(&f["license"], 80),
            "link": f["source"].as_str().and_then(super::meta::safe_https_url),
        });
        if f["optional"] != true {
            required.push(row);
            continue;
        }
        let on = enabled.contains(&id);
        row["enabled"] = on.into();
        let present = status != "missing";
        let present_name = installed_file.clone().unwrap_or(name.clone());
        row["pending"] = if on && status != "installed" {
            "download".into()
        } else if !on && present && ours.contains(&present_name.to_lowercase()) {
            "delete".into()
        } else if !on && present {
            "own-file".into()
        } else {
            Value::Null
        };
        optional.push(row);
    }
    let listed: HashSet<String> = m["files"].as_array().into_iter().flatten().filter_map(|f| safe_mod_file_name(f["path"].as_str()?)).map(|n| n.to_lowercase()).collect();
    let others: Vec<String> = jars.iter().filter(|n| !listed.contains(&n.to_lowercase()) && !ours.contains(&n.to_lowercase())).cloned().collect();
    let wanted_rows: Vec<&Value> = required.iter().chain(optional.iter().filter(|r| r["enabled"] == true)).collect();
    let duplicates: Vec<Value> = manifest::find_duplicate_mods(&others, &wanted_rows.iter().map(|r| r["fileName"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>())
        .into_iter()
        .map(|(file, server)| json!({ "file": file, "serverMod": wanted_rows.iter().find(|r| r["fileName"] == server.as_str()).map(|r| r["name"].clone()).unwrap_or(Value::Null) }))
        .collect();

    // 선택 리소스팩·셰이더팩 줄
    let enabled_packs: HashSet<String> = state::read_enabled_packs().into_iter().collect();
    let mut optional_packs = vec![];
    for f in m["files"].as_array().into_iter().flatten() {
        let Some(path) = f["path"].as_str() else { continue };
        let Some(kind @ (Kind::ResourcePack | Kind::ShaderPack)) = entry_kind(path) else { continue };
        if f["optional"] != true || f["side"] == "server" {
            continue;
        }
        let Some(name) = safe_pack_file_name(path, kind) else { continue };
        let file = game.join(kind.pack_dir().unwrap()).join(&name);
        let size = f["size"].as_u64().unwrap_or(0);
        let status = if file.exists() {
            let same = std::fs::metadata(&file).map(|m| m.len() == size).unwrap_or(false) && hashes.sha256(&file).as_deref() == Some(f["sha256"].as_str().unwrap_or("").to_lowercase().as_str());
            if same {
                "installed"
            } else {
                "changed"
            }
        } else {
            "missing"
        };
        let ours_pack = state::read_pack_state(game, kind).iter().any(|n| n.eq_ignore_ascii_case(&name));
        let on = enabled_packs.contains(path);
        let present = status != "missing";
        let pending = if on && status != "installed" {
            json!("download")
        } else if !on && present && ours_pack {
            json!("delete")
        } else if !on && present {
            json!("own-file")
        } else {
            Value::Null
        };
        optional_packs.push(json!({
            "path": path, "kind": if kind == Kind::ResourcePack { "resourcepack" } else { "shaderpack" },
            "name": &name[..name.len() - 4], "fileName": name, "size": size, "status": status, "enabled": on, "pending": pending
        }));
    }

    // 설정 파일 줄: 다음 시작 때 덮어쓸 파일과 "내 설정 유지"로 고른 파일만 보여 준다.
    let protected: HashSet<String> = state::read_protected_configs().into_iter().collect();
    let mut configs = vec![];
    for item in manifest::select_configs(m) {
        if !item.overwrite {
            continue;
        }
        let list_path = format!("config/{}", item.name);
        let file = item.name.split('/').fold(game.join("config"), |p, s| p.join(s));
        let exists = file.exists();
        let same = exists && std::fs::metadata(&file).map(|m| m.len() == item.size).unwrap_or(false) && hashes.sha256(&file).as_deref() == Some(item.sha256.as_str());
        let is_protected = protected.contains(&list_path);
        if (!exists || same) && !is_protected {
            continue;
        }
        configs.push(
            json!({ "path": list_path, "name": item.name, "size": item.size, "protected": is_protected, "differs": exists && !same, "pending": if is_protected { "keep" } else { "overwrite" } }),
        );
    }
    hashes.save();
    json!({
        "pack": m["pack"], "version": m["version"], "installedVersion": state::read_state_version(game), "minecraft": m["minecraft"],
        "required": required, "optional": optional, "optionalPacks": optional_packs, "configs": configs, "others": others, "duplicates": duplicates,
    })
}

// 화면에 보낼 결과: 성공하면 { ok: true, ...목록 }, 목록을 못 가져오면 { ok: false, error, others }.
async fn result(force: bool, change: impl FnOnce(&Value)) -> Value {
    let game = library::game_dir();
    if !crate::game::instance::is_managed_active() {
        let inst = crate::game::instance::active();
        return json!({
            "ok": true, "pack": inst.name, "version": Value::Null, "installedVersion": Value::Null, "minecraft": inst.mc_version, "unmanaged": true,
            "required": [], "optional": [], "optionalPacks": [], "configs": [], "others": list_jars(&game.join("mods")), "duplicates": [], "localMods": list_local_mods(&game.join("mods")),
        });
    }
    match get_manifest(force).await {
        Ok(m) => {
            change(&m);
            let g = game.clone();
            let m2 = m.clone();
            let mut v = tauri::async_runtime::spawn_blocking(move || build(&m2, &g)).await.unwrap_or(Value::Null);
            v["ok"] = true.into();
            v["channel"] = m["channel"].clone();
            v["previewMissing"] = (m["previewMissing"] == true).into();
            v
        }
        Err(e) => json!({ "ok": false, "error": e, "others": list_jars(&game.join("mods")) }),
    }
}

#[tauri::command]
pub async fn mods_list(force_refresh: bool) -> Value {
    result(force_refresh, |_| {}).await
}

// 서버 모드 목록과 비교해서 받을 것이 있는지 센다 (홈의 플레이 버튼·모드 화면 알약과 같은 기준).
pub fn count_pending(list: &Value) -> (usize, u64) {
    let required = list["required"].as_array().into_iter().flatten().filter(|m| m["status"] != "installed");
    let optional = list["optional"].as_array().into_iter().flatten().filter(|m| m["pending"] == "download");
    let packs = list["optionalPacks"].as_array().into_iter().flatten().filter(|p| p["pending"] == "download");
    let all: Vec<&Value> = required.chain(optional).chain(packs).collect();
    (all.len(), all.iter().map(|m| m["size"].as_u64().unwrap_or(0)).sum())
}

// 인스턴스 화면의 "업데이트 확인"(서버 인스턴스): 지금 어떤 인스턴스를 골랐는지와 상관없이 RPG 서버 인스턴스를 서버 목록과 비교한다.
#[tauri::command]
pub async fn server_update_check(force: bool) -> Value {
    let game = crate::game::instance::dir_of(crate::game::instance::SERVER_ID);
    let m = match get_manifest(force).await {
        Ok(m) => m,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let m2 = m.clone();
    let built = tauri::async_runtime::spawn_blocking(move || build(&m2, &game)).await.unwrap_or(Value::Null);
    if built.is_null() {
        return json!({ "ok": false, "error": "서버 모드를 확인하지 못했어요." });
    }
    let (count, bytes) = count_pending(&built);
    json!({ "ok": true, "tracked": true, "hasUpdate": count > 0, "serverCount": count, "serverBytes": bytes, "latest": { "number": built["version"], "name": built["version"] }, "current": built["installedVersion"] })
}

// 서버 모드 화면(읽기 전용): 다른 인스턴스를 골라 둔 동안에도 RPG 서버 인스턴스의 모드 목록을 서버 목록과 비교해 보여 준다.
// 켜기·끄기·받기는 그 인스턴스를 골라야 하므로(게임 시작 흐름이 고른 인스턴스를 쓴다) 여기서는 목록만 돌려준다.
#[tauri::command]
pub async fn server_mods_view(force: bool) -> Value {
    let game = crate::game::instance::dir_of(crate::game::instance::SERVER_ID);
    let m = match get_manifest(force).await {
        Ok(m) => m,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let m2 = m.clone();
    let mut v = tauri::async_runtime::spawn_blocking(move || build(&m2, &game)).await.unwrap_or(Value::Null);
    if v.is_null() {
        return json!({ "ok": false, "error": "서버 모드를 확인하지 못했어요." });
    }
    v["ok"] = true.into();
    v["readOnly"] = true.into();
    v["channel"] = m["channel"].clone();
    v
}

#[tauri::command]
pub fn mods_open_folder(app: AppHandle) -> String {
    let dir = library::game_dir().join("mods");
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

// 선택 모드 스위치. 서버 목록의 선택 모드에 있는 id일 때만 설정을 바꾼다. 실제 받기·삭제는 다음 게임 시작 때.
#[tauri::command]
pub async fn mods_set_optional(id: Value, enabled: Value) -> Value {
    result(false, |m| {
        let (Some(id), Some(on)) = (id.as_str(), enabled.as_bool()) else { return };
        let ids: HashSet<String> = m["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["optional"] == true && f["side"] != "server")
            .filter_map(|f| safe_mod_file_name(f["path"].as_str()?))
            .map(|n| mod_id_from_file_name(&n))
            .collect();
        if !ids.contains(id) {
            return;
        }
        let mut cur = state::read_enabled_optional();
        cur.retain(|x| x != id);
        if on {
            cur.push(id.into());
        }
        let _ = state::write_enabled_optional(cur);
    })
    .await
}

#[tauri::command]
pub async fn mods_set_optional_pack(pack_path: Value, enabled: Value) -> Value {
    result(false, |m| {
        let (Some(p), Some(on)) = (pack_path.as_str(), enabled.as_bool()) else { return };
        let known = m["files"].as_array().into_iter().flatten().any(|f| f["path"] == p && f["optional"] == true && f["side"] != "server" && entry_kind(p).and_then(|k| k.pack_dir()).is_some());
        if !known {
            return;
        }
        let mut cur = state::read_enabled_packs();
        cur.retain(|x| x != p);
        if on {
            cur.push(p.into());
        }
        let _ = state::write_enabled_packs(cur);
    })
    .await
}

#[tauri::command]
pub async fn mods_set_protected_config(config_path: Value, protect: Value) -> Value {
    result(false, |m| {
        let (Some(p), Some(on)) = (config_path.as_str(), protect.as_bool()) else { return };
        if !manifest::select_configs(m).iter().any(|c| c.overwrite && format!("config/{}", c.name) == p) {
            return;
        }
        let mut cur = state::read_protected_configs();
        cur.retain(|x| x != p);
        if on {
            cur.push(p.into());
        }
        let _ = state::write_protected_configs(cur);
    })
    .await
}

// 직접 넣은 jar를 mods-disabled로 옮긴다 (지우지 않아서 되돌릴 수 있다). 같은 이름이 있으면 "이름 (2).jar".
fn move_to_disabled(game: &Path, file_name: &str) -> Result<String, String> {
    if safe_mod_file_name(&format!("mods/{file_name}")).as_deref() != Some(file_name) {
        return Err("옮길 수 없는 파일 이름이에요.".into());
    }
    let to_dir = game.join(DISABLED_DIR);
    std::fs::create_dir_all(&to_dir).map_err(|e| e.to_string())?;
    let base = &file_name[..file_name.len() - 4];
    let mut name = file_name.to_string();
    let mut n = 2;
    while to_dir.join(&name).exists() {
        name = format!("{base} ({n}).jar");
        n += 1;
    }
    std::fs::rename(game.join("mods").join(file_name), to_dir.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

#[tauri::command]
pub async fn mods_move_duplicate(file_name: String) -> Value {
    let mut r = result(false, |_| {}).await;
    if r["ok"] != true {
        r["moveError"] = "모드 목록을 불러오지 못해서 옮길 수 없어요.".into();
        return r;
    }
    if crate::game::is_running() {
        r["moveError"] = "게임이 켜져 있어서 옮길 수 없어요. 게임을 끈 뒤 다시 해 주세요.".into();
        return r;
    }
    if !r["duplicates"].as_array().into_iter().flatten().any(|d| d["file"] == file_name.as_str()) {
        r["moveError"] = "옮길 수 있는 파일이 아니에요.".into();
        return r;
    }
    match move_to_disabled(&library::game_dir(), &file_name) {
        Ok(moved) => {
            let mut next = result(false, |_| {}).await;
            next["moved"] = moved.into();
            next
        }
        Err(_) => {
            r["moveError"] = "파일을 옮기지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.".into();
            r
        }
    }
}

// 모드 하나를 켜거나 끈다 (파일 이름 끝의 .disabled를 붙이거나 뗀다). 바뀐 파일 이름을 돌려준다.
pub fn rename_local_mod(game: &Path, file_name: &str, enabled: bool) -> Result<String, &'static str> {
    let Some((base, _)) = local_mod_name(file_name) else { return Err("바꿀 수 없는 파일 이름이에요.") };
    let target = if enabled { base } else { format!("{base}.disabled") };
    let (from, to) = (game.join("mods").join(file_name), game.join("mods").join(&target));
    if !from.is_file() {
        return Err("모드 파일을 찾지 못했어요.");
    }
    if from != to {
        if to.exists() {
            return Err("같은 이름의 모드가 이미 있어서 바꿀 수 없어요.");
        }
        if std::fs::rename(&from, &to).is_err() {
            return Err("파일 이름을 바꾸지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.");
        }
    }
    Ok(target)
}

fn local_fail(game: &Path, msg: &str) -> Value {
    json!({ "ok": true, "unmanaged": true, "localError": msg, "localMods": list_local_mods(&game.join("mods")), "others": list_jars(&game.join("mods")) })
}

// 모드 켜고 끄기 (서버 모드로 관리하지 않는 인스턴스만). 끄면 파일 이름 끝에 .disabled를 붙인다. 지우지 않는다.
#[tauri::command]
pub async fn mods_set_enabled(file_name: String, enabled: bool) -> Value {
    let game = library::game_dir();
    if crate::game::instance::is_managed_active() {
        return json!({ "ok": false, "error": "서버 모드는 여기서 켜고 끌 수 없어요." });
    }
    if crate::game::is_running() {
        return local_fail(&game, "게임이 켜져 있거나 받는 중에는 바꿀 수 없어요.");
    }
    let target = match rename_local_mod(&game, &file_name, enabled) {
        Ok(t) => t,
        Err(msg) => return local_fail(&game, msg),
    };
    let mut r = result(false, |_| {}).await;
    r["changed"] = target.into();
    r
}

// 모드 지우기: 휴지통으로 보낸다 (영구 삭제하지 않는다). 서버 모드로 관리하지 않는 인스턴스만.
#[tauri::command]
pub async fn mods_delete(file_name: String) -> Value {
    let game = library::game_dir();
    if crate::game::instance::is_managed_active() {
        return json!({ "ok": false, "error": "서버 모드는 여기서 지울 수 없어요." });
    }
    if crate::game::is_running() {
        return local_fail(&game, "게임이 켜져 있거나 받는 중에는 지울 수 없어요.");
    }
    if local_mod_name(&file_name).is_none() {
        return local_fail(&game, "지울 수 없는 파일 이름이에요.");
    }
    let path = game.join("mods").join(&file_name);
    if !path.is_file() {
        return local_fail(&game, "모드 파일을 찾지 못했어요.");
    }
    if system::move_to_trash(&path).is_err() {
        return local_fail(&game, "휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.");
    }
    let mut r = result(false, |_| {}).await;
    r["deleted"] = file_name.into();
    r
}

// 모드의 "원본 링크 열기": 화면은 파일 이름만 보내고, 주소는 서버 목록(우선)이나 jar 정보에서 직접 찾는다. https만 연다.
#[tauri::command]
pub async fn mods_open_link(app: AppHandle, file_name: String) -> String {
    let mut link = None;
    if let Ok(m) = get_manifest(false).await {
        link = m["files"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|f| f["path"].as_str().and_then(safe_mod_file_name).as_deref() == Some(file_name.as_str()))
            .and_then(|f| f["source"].as_str().and_then(super::meta::safe_https_url));
    }
    if link.is_none() {
        link = super::meta::last_url(&file_name);
    }
    let Some(link) = link else { return "열 수 있는 링크가 없어요.".into() };
    use tauri_plugin_opener::OpenerExt;
    match app.opener().open_url(link, None::<&str>) {
        Ok(()) => String::new(),
        Err(_) => "링크를 열지 못했어요.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_pending_server_mods() {
        let l = json!({
            "required": [{ "status": "installed", "size": 5 }, { "status": "missing", "size": 10 }, { "status": "outdated", "size": 20 }],
            "optional": [{ "pending": "download", "size": 7 }, { "pending": null, "size": 9 }],
            "optionalPacks": [{ "pending": "download", "size": 3 }]
        });
        assert_eq!(count_pending(&l), (4, 40));
        assert_eq!(count_pending(&json!({})), (0, 0));
    }

    #[test]
    fn local_mods_on_off() {
        assert_eq!(local_mod_name("a.jar"), Some(("a.jar".into(), false)));
        assert_eq!(local_mod_name("Mod! (1) #x.jar.disabled"), Some(("Mod! (1) #x.jar".into(), true)));
        for bad in ["a.txt", ".jar", "../a.jar", "a/b.jar", r"a\b.jar", "a?.jar", "a:.jar", " a.jar", "a.jar.disabled.disabled", "a.jar.bak"] {
            assert!(local_mod_name(bad).is_none(), "{bad}");
        }
        let d = std::env::temp_dir().join(format!("mln-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("b.jar"), b"1234").unwrap();
        std::fs::write(d.join("A.jar.disabled"), b"12").unwrap();
        std::fs::write(d.join("readme.txt"), b"x").unwrap();
        let l = list_local_mods(&d);
        assert_eq!(
            l.iter().map(|m| (m["file"].as_str().unwrap(), m["enabled"].as_bool().unwrap(), m["size"].as_u64().unwrap())).collect::<Vec<_>>(),
            vec![("A.jar.disabled", false, 2), ("b.jar", true, 4)]
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn moves_duplicate_with_new_name() {
        let g = std::env::temp_dir().join(format!("mlw-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        std::fs::create_dir_all(g.join("mods")).unwrap();
        std::fs::create_dir_all(g.join(DISABLED_DIR)).unwrap();
        std::fs::write(g.join("mods").join("jei-1.jar"), b"x").unwrap();
        std::fs::write(g.join(DISABLED_DIR).join("jei-1.jar"), b"y").unwrap();
        assert_eq!(move_to_disabled(&g, "jei-1.jar").unwrap(), "jei-1 (2).jar");
        assert!(move_to_disabled(&g, "../x.jar").is_err());
        let _ = std::fs::remove_dir_all(g);
    }
}
