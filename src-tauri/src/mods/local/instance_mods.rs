// 인스턴스 관리 화면의 "모드" 탭: 고른 인스턴스와 상관없이 id로 지정한 인스턴스의 mods 폴더를 다룬다.
// 서버 모드로 관리하는 인스턴스(기본 인스턴스)는 서버 목록이 정하므로 여기서 바꾸지 않는다 (모드 화면에서 본다).
// 켜기·끄기는 파일 이름 끝의 .disabled, 지우기는 휴지통, 추가는 jar 복사. 게임이 켜져 있는 동안에는 바꾸지 않는다.
use crate::core::{paths, system};
use crate::mods::conflicts::JarInfo;
use crate::mods::list::{list_local_mods, local_mod_name, rename_local_mod};
use crate::mods::meta::{cached_mod_meta, load_mod_meta};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const MAX_MOD_BYTES: u64 = 512 * 1024 * 1024; // 모드 jar 하나의 상한 (이보다 크면 모드가 아닌 파일일 가능성이 크다)
const MAX_MANY: usize = 2000; // 한 번에 켜고 끄거나 지울 수 있는 모드 수
const MAX_ADD: usize = 200; // 한 번에 추가할 수 있는 파일 수

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 인스턴스의 mods 폴더. 서버 모드로 관리하는 인스턴스는 (None)으로 알린다.
fn mods_dir_of(id: &str) -> Result<Option<PathBuf>, String> {
    let inst = crate::game::server::content::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    Ok(inst.managed.is_none().then(|| crate::game::server::content::mods_dir(&inst.id)))
}

// 바꾸는 명령용: 서버 인스턴스·게임 실행 중이면 막는다.
fn editable_dir(id: &str) -> Result<PathBuf, String> {
    let dir = mods_dir_of(id)?.ok_or("서버 모드는 여기서 바꿀 수 없어요. 서버 목록이 정해요.")?;
    if let Some(why) = crate::game::server::content::blocked(id) {
        return Err(why);
    }
    Ok(dir)
}

// 바꾸는 명령용: editable_dir + 그 인스턴스 잡기. 돌려받은 표시를 명령이 끝날 때까지 들고 있는다 (타임머신 기록·복사 동안 [플레이]가 눌리지 않게).
fn editable_lock(id: &str) -> Result<(PathBuf, Option<crate::game::InstanceLock>), String> {
    let dir = editable_dir(id)?;
    let lock = crate::game::server::content::lock_for_edit(id)?;
    Ok((dir, lock))
}

// 지울 파일(dir = 인스턴스의 folder 바로 안)을 담아 두고 [되돌리기] 번호를 돌려준다. 설정에서 타임머신을 껐거나 담지 못하면 None
pub(in crate::mods) fn keep_for_undo(id: &str, dir: &Path, folder: &str, files: &[String]) -> Option<i64> {
    let inst = crate::game::instance::dir_of(&crate::game::instance::read(id)?.id);
    if inst.join(folder) != dir || !crate::game::timemachine::enabled() {
        return None;
    }
    crate::game::timemachine::keep_deleted(&crate::game::library::root(), id, &inst, folder, files).ok()
}

// 지우기 직전: [되돌리기]에 쓸 기록(설정에서 타임머신을 껐거나 저장하지 못하면 None)과, 지울 모드를 필요로 하는 남는 모드 이름
async fn before_delete(id: &str, dir: &Path, files: &[String]) -> (Option<i64>, Vec<String>) {
    let (id, dir, files) = (id.to_string(), dir.to_path_buf(), files.to_vec());
    tauri::async_runtime::spawn_blocking(move || {
        let mut needed = crate::mods::conflicts::jar_infos(&id).map(|jars| needed_by(&jars, &files)).unwrap_or_default();
        if !needed.is_empty() {
            // 파일 이름 대신 목록에 보이는 이름으로
            let (meta, _) = cached_mod_meta(&dir, &paths::user_data().join("mod-meta").join(format!("{id}.json")));
            for f in &mut needed {
                if let Some(name) = meta[f.as_str()]["name"].as_str().filter(|n| !n.is_empty()) {
                    *f = name.to_string();
                }
            }
        }
        (keep_for_undo(&id, &dir, "mods", &files), needed)
    })
    .await
    .unwrap_or_default()
}

// 켜 둔 채 남는 모드 중, 지우는 모드만 주던 modId가 꼭 필요한 것들 (파일 이름)
fn needed_by(jars: &BTreeMap<String, JarInfo>, gone: &[String]) -> Vec<String> {
    let on = |f: &str| !f.ends_with(".disabled");
    let (removed, left): (Vec<_>, Vec<_>) = jars.iter().filter(|(f, _)| on(f)).partition(|(f, _)| gone.contains(f));
    let kept: HashSet<&String> = left.iter().flat_map(|(_, j)| &j.provides).collect();
    let lost: HashSet<&String> = removed.iter().flat_map(|(_, j)| &j.provides).filter(|p| !kept.contains(p)).collect();
    left.iter().filter(|(_, j)| j.requires.iter().any(|r| lost.contains(r))).map(|(f, _)| (*f).clone()).collect()
}

fn with_undo(mut v: Value, undo: Option<i64>, needed: Vec<String>) -> Value {
    v["undo"] = json!(undo);
    v["neededBy"] = json!(needed);
    v
}

// 목록 한 줄: 파일 정보 + jar 안에서 읽은 이름·버전·설명·제작자·아이콘
// quick: 기억해 둔 정보만 붙여 바로 돌려준다. 아직 안 읽은 파일이 있으면 pending이 true (화면이 이어서 다시 부른다).
fn view(id: &str, mods: &Path, quick: bool) -> Value {
    let cache = paths::user_data().join("mod-meta").join(format!("{id}.json"));
    let (meta, pending) = if quick { cached_mod_meta(mods, &cache) } else { (load_mod_meta(mods, &cache), false) };
    let mut mods_list: Vec<Value> = list_local_mods(mods)
        .into_iter()
        .map(|mut item| {
            if let Some(m) = item["file"].as_str().and_then(|f| meta.get(f)) {
                for k in ["name", "version", "description", "authors", "icon", "modId"] {
                    item[k] = m[k].clone();
                }
            }
            item
        })
        .collect();
    // 버전 고정 표시 (U)
    if let Some(inst_dir) = mods.parent() {
        crate::mods::pins::mark_list(inst_dir, &mut mods_list, |f| meta[f]["modId"].as_str().map(String::from), !quick && !pending);
    }
    json!({ "ok": true, "managed": false, "pending": pending, "mods": mods_list })
}

pub(in crate::mods) async fn view_async(id: String, mods: PathBuf) -> Value {
    tauri::async_runtime::spawn_blocking(move || view(&id, &mods, false)).await.unwrap_or_else(|_| fail("모드 목록을 읽지 못했어요."))
}

#[tauri::command]
pub async fn inst_mods_list(id: String, quick: Option<bool>) -> Value {
    match mods_dir_of(&id) {
        Err(e) => fail(e),
        Ok(None) => json!({ "ok": true, "managed": true, "mods": [] }),
        Ok(Some(dir)) if quick == Some(true) => tauri::async_runtime::spawn_blocking(move || view(&id, &dir, true)).await.unwrap_or_else(|_| fail("모드 목록을 읽지 못했어요.")),
        Ok(Some(dir)) => view_async(id, dir).await,
    }
}

#[tauri::command]
pub async fn inst_mod_set_enabled(id: String, file_name: String, enabled: bool) -> Value {
    let (dir, _lock) = match editable_lock(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "모드 켜고 끄기 전").await;
    // rename_local_mod는 게임 폴더(= mods의 부모)를 받는다
    if let Err(msg) = rename_local_mod(dir.parent().unwrap_or(&dir), &file_name, enabled) {
        return fail(msg);
    }
    view_async(id, dir).await
}

#[tauri::command]
pub async fn inst_mod_delete(id: String, file_name: String) -> Value {
    let (dir, _lock) = match editable_lock(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "모드 지우기 전").await;
    if local_mod_name(&file_name).is_none() {
        return fail("지울 수 없는 파일 이름이에요.");
    }
    let path = dir.join(&file_name);
    if !path.is_file() {
        return fail("모드 파일을 찾지 못했어요.");
    }
    let (undo, needed) = before_delete(&id, &dir, std::slice::from_ref(&file_name)).await;
    if system::move_to_trash(&path).is_err() {
        return fail("휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.");
    }
    with_undo(view_async(id, dir).await, undo, needed)
}

// 여러 개를 한꺼번에 켜거나 끈다. 하나라도 실패하면 어디서 멈췄는지 알리고, 이미 바꾼 것은 그대로 둔다.
#[tauri::command]
pub async fn inst_mods_set_enabled_many(id: String, files: Vec<String>, enabled: bool) -> Value {
    let (dir, _lock) = match editable_lock(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "모드 켜고 끄기 전").await;
    for f in files.iter().take(MAX_MANY) {
        if let Err(msg) = rename_local_mod(dir.parent().unwrap_or(&dir), f, enabled) {
            return fail(format!("{f}: {msg}"));
        }
    }
    view_async(id, dir).await
}

// 여러 개를 한꺼번에 휴지통으로 보낸다. 이름이 이상한 것·목록에 없는 것이 하나라도 있으면 아무것도 지우지 않는다.
#[tauri::command]
pub async fn inst_mods_delete_many(id: String, files: Vec<String>) -> Value {
    let (dir, _lock) = match editable_lock(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "모드 지우기 전").await;
    if files.len() > MAX_MANY || files.iter().any(|f| local_mod_name(f).is_none() || !dir.join(f).is_file()) {
        return fail("지울 수 없는 파일이 섞여 있어요. 목록을 새로고침한 뒤 다시 해 주세요.");
    }
    let (undo, needed) = before_delete(&id, &dir, &files).await;
    let total = files.len();
    let all: Vec<PathBuf> = files.iter().map(|f| dir.join(f)).collect();
    let failed = {
        let dir = dir.clone();
        tauri::async_runtime::spawn_blocking(move || files.into_iter().find(|f| system::move_to_trash(&dir.join(f)).is_err())).await.unwrap_or(None)
    };
    if let Some(f) = failed {
        let v = fail(format!("{f}: 휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요."));
        // 앞의 것들은 이미 휴지통에 갔다: 그것들도 되돌릴 수 있게
        let gone = all.iter().filter(|p| !p.exists()).count();
        return if gone > 0 && gone < total { with_undo(v, undo, needed) } else { v };
    }
    with_undo(view_async(id, dir).await, undo, needed)
}

// 고른 jar 파일들을 mods 폴더로 복사한다. 이미 같은 이름(꺼 둔 것 포함)이 있으면 덮어쓰지 않고 건너뛴다.
// 돌려주는 값: (넣은 파일 이름들, 건너뛴 파일 "이름: 이유"들)
pub fn add_files(mods: &Path, sources: &[PathBuf]) -> (Vec<String>, Vec<String>) {
    let (mut added, mut skipped) = (vec![], vec![]);
    for src in sources.iter().take(MAX_ADD) {
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match local_mod_name(&name) {
            Some((base, false)) if base == name => {}
            _ => {
                skipped.push(format!("{name}: 모드(.jar) 파일이 아니에요."));
                continue;
            }
        }
        let size = match std::fs::metadata(src) {
            Ok(m) if m.is_file() => m.len(),
            _ => {
                skipped.push(format!("{name}: 파일을 읽지 못했어요."));
                continue;
            }
        };
        if size > MAX_MOD_BYTES {
            skipped.push(format!("{name}: 파일이 너무 커요."));
            continue;
        }
        let (dest, off) = (mods.join(&name), mods.join(format!("{name}.disabled")));
        if dest.exists() || off.exists() {
            skipped.push(format!("{name}: 같은 이름의 모드가 이미 있어요."));
            continue;
        }
        let tmp = mods.join(format!("{name}.part"));
        let copied = std::fs::create_dir_all(mods).and_then(|_| std::fs::copy(src, &tmp)).and_then(|_| std::fs::rename(&tmp, &dest));
        match copied {
            Ok(()) => added.push(name),
            Err(_) => {
                let _ = std::fs::remove_file(&tmp);
                skipped.push(format!("{name}: 복사하지 못했어요."));
            }
        }
    }
    if sources.len() > MAX_ADD {
        skipped.push(too_many());
    }
    (added, skipped)
}

fn too_many() -> String {
    format!("한 번에 {MAX_ADD}개까지만 넣을 수 있어요.")
}

type Added = (Vec<String>, Vec<String>, Vec<crate::mods::malware::Hit>); // (넣은 것, 건너뛴 까닭, 악성코드 흔적이 있는 것)

fn check_then_add(d: &Path, sources: &[PathBuf]) -> Added {
    // 넣기 전에 악성코드 흔적 검사 (T): 흔적이 있는 jar는 넣지 않는다 (고른 원본 파일은 건드리지 않는다)
    // 먼저 자른다: 검사한 목록과 넣는 목록이 같아야 한다 (흔적이 있는 것을 뺀 자리에 검사 안 한 뒤쪽 파일이 들어오지 않게)
    let over = sources.len() > MAX_ADD;
    let sources = &sources[..sources.len().min(MAX_ADD)];
    let jars: Vec<PathBuf> = sources.iter().filter(|p| p.is_file()).cloned().collect();
    let (found, _) = crate::mods::malware::check_many(&jars);
    let bad: Vec<&PathBuf> = found.iter().map(|f| &f.0).collect();
    let ok: Vec<PathBuf> = sources.iter().filter(|p| !bad.contains(p)).cloned().collect();
    let (added, mut skipped) = add_files(d, &ok);
    if over {
        skipped.push(too_many());
    }
    let found: Vec<crate::mods::malware::Hit> =
        found.into_iter().map(|(p, why)| (p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), why, crate::mods::malware::Fate::NotAdded)).collect();
    skipped.extend(found.iter().map(|f| format!("{}: 악성코드 흔적이 있어서 넣지 않았어요.", f.0)));
    (added, skipped, found)
}

async fn add_and_view(id: String, dir: PathBuf, sources: Vec<PathBuf>) -> Value {
    crate::game::timemachine::auto(&id, "모드 넣기 전").await;
    let d = dir.clone();
    let (added, skipped, found) = tauri::async_runtime::spawn_blocking(move || check_then_add(&d, &sources)).await.unwrap_or_default();
    crate::mods::malware::notify(&id, &found);
    let mut v = view_async(id, dir).await;
    v["added"] = json!(added);
    v["skipped"] = json!(skipped);
    v
}

// 끌어다 놓기: 화면이 알려 준 경로 중 파일만, 같은 규칙으로 복사한다.
#[tauri::command]
pub async fn inst_mods_add_paths(id: String, files: Vec<String>) -> Value {
    let (dir, _lock) = match editable_lock(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    add_and_view(id, dir, files.into_iter().map(PathBuf::from).collect()).await
}

// 넣기 전에 살펴 본다: 고른 jar가 이 인스턴스(마인크래프트 버전·모드 로더)와 맞지 않을 수 있으면 파일마다 이유를 돌려준다.
// 막지 않는다 — 화면이 "그래도 넣기"를 물어본다. (두 단계: 이 명령으로 check → inst_mods_add_paths로 add)
#[tauri::command]
pub async fn inst_mods_check(id: String, files: Vec<String>) -> Value {
    if let Err(e) = editable_dir(&id) {
        return fail(e);
    }
    let Some(inst) = crate::game::server::content::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let warnings = tauri::async_runtime::spawn_blocking(move || {
        files
            .into_iter()
            .take(MAX_ADD)
            .filter_map(|f| {
                let p = PathBuf::from(&f);
                let name = p.file_name()?.to_string_lossy().to_string();
                let reason = crate::mods::compat::check_jar(&p, &inst.mc_version, &inst.loader)?;
                Some(json!({ "name": name, "reason": reason }))
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    json!({ "ok": true, "warnings": warnings })
}

// 다른 인스턴스의 모드를 이 인스턴스로 복사 (AF 두 인스턴스 비교의 [이쪽으로 복사]).
// 파일 이름은 보내는 쪽 mods 목록에 있는 것만 쓴다. force=false면 먼저 버전·로더가 맞는지 보고, 안 맞는 것이 있으면 복사하지 않고 warnings만 돌려준다.
#[tauri::command]
pub async fn inst_mods_copy_from(id: String, from: String, files: Vec<String>, force: bool) -> Value {
    if id == from {
        return fail("같은 인스턴스예요.");
    }
    let (dir, _lock) = match editable_lock(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "모드 복사 전").await;
    let (Some(inst), Some(_)) = (crate::game::server::content::read(&id), crate::game::server::content::read(&from)) else { return fail("인스턴스를 찾지 못했어요.") };
    let src_dir = crate::game::server::content::mods_dir(&from);
    let listed: Vec<String> = list_local_mods(&src_dir).iter().filter_map(|m| m["file"].as_str().map(String::from)).collect();
    let mut skipped = vec![];
    let mut sources = vec![];
    for f in files.into_iter().take(MAX_ADD) {
        if !listed.contains(&f) {
            skipped.push(format!("{f}: 목록에 없는 파일이에요."));
        } else if f.ends_with(".disabled") {
            skipped.push(format!("{f}: 꺼 둔 모드는 복사하지 않아요. 저쪽에서 켠 뒤 복사해 주세요."));
        } else {
            sources.push(src_dir.join(&f));
        }
    }
    if !force {
        let (mc, loader) = (inst.mc_version.clone(), inst.loader.clone());
        let check = sources.clone();
        let warnings: Vec<Value> = tauri::async_runtime::spawn_blocking(move || {
            check.iter().filter_map(|p| Some(json!({ "name": p.file_name()?.to_string_lossy(), "reason": crate::mods::compat::check_jar(p, &mc, &loader)? }))).collect()
        })
        .await
        .unwrap_or_default();
        if !warnings.is_empty() {
            return json!({ "ok": true, "needConfirm": true, "warnings": warnings });
        }
    }
    let mut v = add_and_view(id, dir, sources).await;
    if let Some(arr) = v["skipped"].as_array_mut() {
        arr.extend(skipped.into_iter().map(Value::from));
    }
    v
}

// "파일 추가" 버튼용: 파일 고르기 창만 띄워서 고른 경로를 돌려준다 (넣기 전에 inst_mods_check로 살펴 보려고)
#[tauri::command]
pub async fn inst_mods_pick(app: AppHandle, id: String) -> Value {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    if let Err(e) = editable_dir(&id) {
        return fail(e);
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("추가할 모드 선택 (.jar)").add_filter("모드", &["jar"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_files(move |f| {
        let _ = tx.send(f);
    });
    let picked: Vec<String> = rx.await.ok().flatten().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).map(|p| p.to_string_lossy().to_string()).collect();
    if picked.is_empty() {
        return json!({ "ok": false, "canceled": true });
    }
    json!({ "ok": true, "files": picked })
}

#[tauri::command]
pub fn inst_mods_open_folder(app: AppHandle, id: String) -> String {
    let dir = match mods_dir_of(&id) {
        Ok(Some(d)) => d,
        Ok(None) => crate::game::server::content::mods_dir(&id),
        Err(e) => return e,
    };
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 201번째부터는 검사하지 않으므로, 앞에서 흔적이 있는 것을 빼도 그 자리에 들어오면 안 된다
    #[test]
    fn files_past_the_limit_never_slip_in_unchecked() {
        let tmp = std::env::temp_dir().join(format!("mlw-add-limit-{}", std::process::id()));
        let (src, mods) = (tmp.join("src"), tmp.join("mods"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        let evil = crate::mods::malware::tests::infected_jar();
        let files: Vec<PathBuf> = (0..=MAX_ADD).map(|i| src.join(format!("m{i:03}.jar"))).collect();
        for (i, f) in files.iter().enumerate() {
            std::fs::write(f, if i == 0 || i == MAX_ADD { evil.clone() } else { format!("mod {i}").into_bytes() }).unwrap();
        }
        let (added, skipped, found) = check_then_add(&mods, &files);
        assert_eq!((added.len(), found.len()), (MAX_ADD - 1, 1));
        assert!(!mods.join("m000.jar").exists() && !mods.join(format!("m{MAX_ADD}.jar")).exists());
        assert!(skipped.contains(&too_many()));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn warns_only_about_mods_left_without_their_library() {
        let jar = |provides: &[&str], requires: &[&str]| JarInfo {
            provides: provides.iter().map(|s| s.to_string()).collect(),
            requires: requires.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let jars = BTreeMap::from([
            ("lib.jar".to_string(), jar(&["lib"], &[])),
            ("lib2.jar".to_string(), jar(&["other"], &[])),
            ("addon.jar".to_string(), jar(&["addon"], &["lib"])),
            ("off.jar.disabled".to_string(), jar(&["off"], &["lib"])),
        ]);
        assert_eq!(needed_by(&jars, &["lib.jar".into()]), vec!["addon.jar"]);
        assert!(needed_by(&jars, &["lib2.jar".into()]).is_empty());
        assert!(needed_by(&jars, &["lib.jar".into(), "addon.jar".into()]).is_empty());
    }

    #[test]
    fn adds_only_new_jars() {
        let root = std::env::temp_dir().join(format!("mln-addmods-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (src, mods) = (root.join("src"), root.join("mods"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        for n in ["a.jar", "b.jar", "c.txt", "d.jar.disabled"] {
            std::fs::write(src.join(n), b"x").unwrap();
        }
        std::fs::write(mods.join("b.jar.disabled"), b"old").unwrap(); // 꺼 둔 같은 모드
        let files: Vec<PathBuf> = ["a.jar", "b.jar", "c.txt", "d.jar.disabled", "missing.jar"].iter().map(|n| src.join(n)).collect();
        let (added, skipped) = add_files(&mods, &files);
        assert_eq!(added, vec!["a.jar"]);
        assert_eq!(skipped.len(), 4);
        assert_eq!(std::fs::read(mods.join("b.jar.disabled")).unwrap(), b"old"); // 덮어쓰지 않는다
        assert!(!mods.join("a.jar.part").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
