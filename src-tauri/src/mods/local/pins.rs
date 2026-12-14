// 모드 버전 고정 (U): "이 모드는 업데이트하지 마". 기록 <인스턴스>/.mylauncher-pins.json {pins:[{key, name}]}.
//  - 열쇠는 modId("id:…"), 못 읽으면 파일 이름 앞부분("stem:…", patchnotes::stem). 그래서 껐다 켜거나 파일 이름이 바뀌어도 풀리지 않는다.
//  - 막는 것: 모드 업데이트 확인·업데이트(modrinth_find), 모드팩 업데이트(packs/run.rs run: 고정한 모드 파일은 지우지도 받지도 않음).
//  - 막지 않는 것: 끄기·지우기·되돌리기 (사람이 직접 하는 일). 들어 있지 않은 모드의 고정은 목록을 읽을 때 지운다.
use crate::mods::diff::ModEntry;
use crate::mods::patchnotes::stem;
use crate::core::jsonfile;
use crate::game::instance;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const FILE: &str = ".mylauncher-pins.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Pin {
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Store {
    pins: Vec<Pin>,
}

fn file_of(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

fn load(dir: &Path) -> Vec<Pin> {
    jsonfile::read_json::<Store>(&file_of(dir)).map(|s| s.pins).unwrap_or_default()
}

fn save(dir: &Path, pins: &[Pin]) -> Result<(), String> {
    if pins.is_empty() {
        let f = file_of(dir);
        return if f.exists() { std::fs::remove_file(f).map_err(|_| "고정 기록을 지우지 못했어요.".to_string()) } else { Ok(()) };
    }
    jsonfile::write_json(&file_of(dir), &Store { pins: pins.to_vec() }, false).map_err(|_| "고정 기록을 저장하지 못했어요.".to_string())
}

pub fn key_of(e: &ModEntry) -> String {
    match &e.mod_id {
        Some(id) => format!("id:{id}"),
        None => format!("stem:{}", stem(&e.file)),
    }
}

// 지금 들어 있는 모드 중 고정한 것
pub fn pinned_entries<'a>(pins: &[Pin], mods: &'a [ModEntry]) -> Vec<&'a ModEntry> {
    let keys: HashSet<&str> = pins.iter().map(|p| p.key.as_str()).collect();
    mods.iter().filter(|m| keys.contains(key_of(m).as_str())).collect()
}

fn entries(id: &str) -> Vec<ModEntry> {
    crate::mods::compare::mod_entries(id, &instance::dir_of(id).join("mods"))
}

// 고정한 모드의 지금 파일 이름들 (모드 업데이트에서 건너뛸 것)
pub fn pinned_files(id: &str) -> HashSet<String> {
    let pins = load(&instance::dir_of(id));
    if pins.is_empty() {
        return HashSet::new();
    }
    pinned_entries(&pins, &entries(id)).into_iter().map(|e| e.file.clone()).collect()
}

// 모드 목록(instance_mods::view)이 부른다: 파일 이름·modId로 고정 여부. 없어진 모드의 고정은 여기서 지운다.
pub fn mark_list(dir: &Path, list: &mut [Value], mod_id_of: impl Fn(&str) -> Option<String>, complete: bool) {
    let pins = load(dir);
    if pins.is_empty() {
        return;
    }
    let mut seen: HashSet<String> = HashSet::new();
    for item in list.iter_mut() {
        let Some(file) = item["file"].as_str() else { continue };
        let e = ModEntry { file: file.to_string(), mod_id: mod_id_of(file).filter(|s| crate::mods::meta::safe_mod_id(s)).map(|s| s.to_lowercase()), name: String::new(), version: None, enabled: true };
        let k = key_of(&e);
        let on = pins.iter().any(|p| p.key == k);
        if on {
            seen.insert(k);
        }
        item["pinned"] = json!(on);
    }
    // jar 정보를 다 읽은 목록일 때만 정리한다 (빠른 목록은 modId를 아직 못 읽은 줄이 있어 잘못 지울 수 있다)
    if complete {
        let kept: Vec<Pin> = pins.iter().filter(|p| seen.contains(&p.key)).cloned().collect();
        if kept.len() != pins.len() {
            let _ = save(dir, &kept);
        }
    }
}

// 모드팩 업데이트: 고정한 모드의 (파일 이름 앞부분, mods/ 안 경로, 이름). 새 모드팩 파일은 받기 전이라 jar 안을 못 읽어서 앞부분으로 짝짓는다.
pub struct PackGuard {
    pub stems: HashSet<String>,
    pub rels: HashSet<String>,
    pub names: Vec<String>,
}

pub fn pack_guard(id: &str) -> PackGuard {
    let pins = load(&instance::dir_of(id));
    let mods = entries(id);
    let hit = pinned_entries(&pins, &mods);
    PackGuard {
        stems: hit.iter().map(|e| stem(&e.file)).collect(),
        rels: hit.iter().map(|e| format!("mods/{}", e.file.strip_suffix(".disabled").unwrap_or(&e.file))).collect(),
        names: hit.iter().map(|e| e.name.clone()).collect(),
    }
}

impl PackGuard {
    // 모드팩 파일 경로(rel)가 고정한 모드인지
    pub fn covers(&self, rel: &str) -> bool {
        let r = rel.replace('\\', "/");
        r.starts_with("mods/") && (self.rels.contains(r.strip_suffix(".disabled").unwrap_or(&r)) || self.stems.contains(&stem(&r)))
    }
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 고정 걸기·풀기 (모드 파일은 바꾸지 않아서 게임 중에도 된다)
#[tauri::command]
pub async fn inst_mod_pin(id: String, file_name: String, pinned: bool) -> Value {
    let id2 = id.clone();
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    if inst.managed.is_some() {
        return fail("서버 모드는 서버 목록이 정해요.");
    }
    let r = tauri::async_runtime::spawn_blocking(move || {
        let dir = instance::dir_of(&id);
        let mods = entries(&id);
        let e = mods.iter().find(|m| m.file == file_name).ok_or("모드를 찾지 못했어요.")?;
        let key = key_of(e);
        let mut pins = load(&dir);
        pins.retain(|p| p.key != key);
        if pinned {
            pins.push(Pin { key, name: e.name.clone() });
        }
        save(&dir, &pins)?;
        Ok::<usize, String>(pins.len())
    })
    .await;
    match r {
        Ok(Ok(_)) => {
            let mods = instance::dir_of(&id2).join("mods");
            crate::mods::instance_mods::view_async(id2, mods).await
        }
        Ok(Err(e)) => fail(e),
        Err(_) => fail("저장하지 못했어요."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(file: &str, id: Option<&str>) -> ModEntry {
        ModEntry { file: file.into(), mod_id: id.map(String::from), name: file.into(), version: None, enabled: !file.ends_with(".disabled") }
    }

    #[test]
    fn keys_survive_toggle_and_rename() {
        let pins = vec![Pin { key: "id:jei".into(), name: "JEI".into() }, Pin { key: "stem:oldmod".into(), name: "x".into() }];
        let now = vec![e("jei-1.20.1-forge-15.3.jar.disabled", Some("jei")), e("oldmod-2.0.jar", None), e("create-0.5.jar", Some("create"))];
        let hit: Vec<&str> = pinned_entries(&pins, &now).iter().map(|m| m.file.as_str()).collect();
        assert_eq!(hit, vec!["jei-1.20.1-forge-15.3.jar.disabled", "oldmod-2.0.jar"]);
    }

    #[test]
    fn pack_guard_matches_by_stem_and_path() {
        let g = PackGuard { stems: HashSet::from(["jei".to_string()]), rels: HashSet::from(["mods/jei-1.20.1-forge-15.2.jar".to_string()]), names: vec![] };
        assert!(g.covers("mods/jei-1.20.1-forge-15.2.jar"));
        assert!(g.covers("mods/jei-1.20.1-forge-15.9.jar")); // 새 버전 파일도
        assert!(!g.covers("mods/create-1.20.1-0.5.jar"));
        assert!(!g.covers("config/jei-client.toml")); // mods 밖은 건드리지 않는다
    }

    #[test]
    fn stem_key_ignores_version_and_toggle() {
        // modId를 못 읽은 모드: 버전·로더·꺼짐 표시가 달라도 같은 열쇠
        assert_eq!(key_of(&e("oldmod-1.0.jar", None)), "stem:oldmod");
        assert_eq!(key_of(&e("OldMod-forge-2.3.1.jar.disabled", None)), "stem:oldmod");
        assert_eq!(key_of(&e("oldmod_mc1.20.1_v3.jar", None)), "stem:oldmod");
        // 이름이 비슷한 다른 모드와는 다르다
        assert_ne!(key_of(&e("oldmod-addon-1.0.jar", None)), key_of(&e("oldmod-1.0.jar", None)));
        assert_eq!(key_of(&e("x.jar", Some("jei"))), "id:jei");
    }

    #[test]
    fn pack_guard_edges() {
        let g = PackGuard { stems: HashSet::from(["create".to_string()]), rels: HashSet::from(["mods/create-0.5.jar".to_string()]), names: vec![] };
        assert!(g.covers("mods\\create-0.5.jar")); // 윈도우 경로
        assert!(g.covers("mods/create-0.5.jar.disabled"));
        assert!(!g.covers("mods/create-addon-1.0.jar")); // 이름 앞부분이 같은 다른 모드는 아님
        assert!(!g.covers("resourcepacks/create-0.5.zip"));
        let empty = PackGuard { stems: HashSet::new(), rels: HashSet::new(), names: vec![] };
        assert!(!empty.covers("mods/create-0.5.jar"));
    }

    #[test]
    fn quick_list_does_not_prune() {
        // modId를 아직 못 읽은 빠른 목록에서는 고정을 지우지 않는다
        let dir = std::env::temp_dir().join(format!("mlw-pins-quick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        save(&dir, &[Pin { key: "id:jei".into(), name: "JEI".into() }]).unwrap();
        let mut list = vec![json!({ "file": "jei-15.jar" })];
        mark_list(&dir, &mut list, |_| None, false);
        assert_eq!(list[0]["pinned"].as_bool(), Some(false));
        assert_eq!(load(&dir).len(), 1);
        // modId 대소문자는 무시, 이상한 modId는 쓰지 않고 파일 이름 앞부분으로
        let mut list = vec![json!({ "file": "jei-15.jar" })];
        mark_list(&dir, &mut list, |_| Some("JEI".into()), true);
        assert_eq!(list[0]["pinned"].as_bool(), Some(true));
        save(&dir, &[Pin { key: "stem:weird".into(), name: "x".into() }]).unwrap();
        let mut list = vec![json!({ "file": "weird-1.0.jar" })];
        mark_list(&dir, &mut list, |_| Some("../bad id".into()), true);
        assert_eq!(list[0]["pinned"].as_bool(), Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_or_missing_file_means_no_pins() {
        let dir = std::env::temp_dir().join(format!("mlw-pins-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load(&dir).is_empty());
        assert!(save(&dir, &[]).is_ok()); // 없는 파일을 지우려 해도 괜찮다
        std::fs::write(file_of(&dir), "{ 깨진").unwrap();
        assert!(load(&dir).is_empty());
        let mut list = vec![json!({ "file": "a.jar" })];
        mark_list(&dir, &mut list, |_| None, true);
        assert!(list[0].get("pinned").is_none()); // 고정이 없으면 표시도 하지 않는다
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn list_ids(f: &str) -> Option<String> {
        Some(if f.starts_with("jei") { "jei" } else { "create" }.to_string())
    }

    #[test]
    fn mark_list_and_prune() {
        let dir = std::env::temp_dir().join(format!("mlw-pins-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        save(&dir, &[Pin { key: "id:jei".into(), name: "JEI".into() }, Pin { key: "id:gone".into(), name: "없는 모드".into() }]).unwrap();
        let mut list = vec![json!({ "file": "jei-15.jar", "modId": "jei", "name": "JEI" }), json!({ "file": "create.jar", "modId": "create", "name": "Create" })];
        mark_list(&dir, &mut list, |f| list_ids(f), true);
        assert_eq!((list[0]["pinned"].as_bool(), list[1]["pinned"].as_bool()), (Some(true), Some(false)));
        assert_eq!(load(&dir).len(), 1); // 없는 모드의 고정은 지움
        save(&dir, &[]).unwrap();
        assert!(!file_of(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
