// 두 인스턴스 비교 (AF): 버전·모드 로더·메모리·Java, 모드(modId 기준), 리소스 팩·셰이더 팩(이름 기준).
// 읽기만 한다. 모드를 저쪽에 복사하는 것은 instance_mods.rs의 inst_mods_copy_from.
use crate::mods::diff::{diff, entry, ModEntry};
use crate::mods::list::list_local_mods;
use crate::mods::meta::load_mod_meta;
use crate::core::paths;
use crate::game::{instance, server::content};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 인스턴스의 모드 목록 (jar 정보는 모드 칸과 같은 기억 파일을 쓴다)
pub fn mod_entries(id: &str, mods: &Path) -> Vec<ModEntry> {
    let cache = paths::user_data().join("mod-meta").join(format!("{id}.json"));
    let meta = load_mod_meta(mods, &cache);
    list_local_mods(mods).iter().filter_map(|m| m["file"].as_str()).map(|f| entry(f, &meta[f])).collect()
}

fn pack_names(game: &Path, kind: &str) -> BTreeSet<String> {
    crate::mods::instance_packs::list_packs(&game.join(kind)).iter().filter_map(|p| p["name"].as_str().map(String::from)).collect()
}

// 이름 목록 둘 → 한쪽에만 있는 것, 같은 수
pub fn name_diff(a: &BTreeSet<String>, b: &BTreeSet<String>) -> Value {
    json!({ "onlyA": a.difference(b).collect::<Vec<_>>(), "onlyB": b.difference(a).collect::<Vec<_>>(), "same": a.intersection(b).count() })
}

fn summary(i: &instance::Instance) -> Value {
    let s = instance::effective_settings(&crate::game::settings::load(), &i.settings);
    json!({
        "id": i.id, "name": i.name, "mcVersion": i.mc_version, "loader": i.loader, "loaderVersion": i.loader_version,
        "maxRam": s["maxRam"], "javaPath": i.settings.java_path, "pack": i.source.as_ref().map(|p| format!("{} {}", p.title, p.version_name).trim().to_string()),
        "server": i.managed.is_some(),
    })
}

fn compare(a: &instance::Instance, b: &instance::Instance) -> Value {
    let (ga, gb) = (instance::dir_of(&a.id), instance::dir_of(&b.id));
    let mods = diff(&mod_entries(&a.id, &content::mods_dir(&a.id)), &mod_entries(&b.id, &content::mods_dir(&b.id)));
    json!({
        "ok": true,
        "a": summary(a),
        "b": summary(b),
        // diff(앞=A, 뒤=B): removed = A에만, added = B에만
        "mods": { "onlyA": mods.removed, "onlyB": mods.added, "different": mods.updated, "same": mods.same },
        "resourcepacks": name_diff(&pack_names(&ga, "resourcepacks"), &pack_names(&gb, "resourcepacks")),
        "shaderpacks": name_diff(&pack_names(&ga, "shaderpacks"), &pack_names(&gb, "shaderpacks")),
    })
}

#[tauri::command]
pub async fn inst_compare(a: String, b: String) -> Value {
    if a == b {
        return fail("서로 다른 인스턴스를 골라 주세요.");
    }
    let (Some(ia), Some(ib)) = (instance::read(&a), instance::read(&b)) else { return fail("인스턴스를 찾지 못했어요.") };
    tauri::async_runtime::spawn_blocking(move || compare(&ia, &ib)).await.unwrap_or_else(|_| fail("비교하지 못했어요."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let a: BTreeSet<String> = ["x.zip", "y.zip"].map(String::from).into();
        let b: BTreeSet<String> = ["y.zip", "z.zip"].map(String::from).into();
        assert_eq!(name_diff(&a, &b), json!({ "onlyA": ["x.zip"], "onlyB": ["z.zip"], "same": 1 }));
    }
}
