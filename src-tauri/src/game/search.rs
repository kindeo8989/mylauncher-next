// 전체 검색 (AG): 빠른 찾기(Ctrl+K)가 쓰는 목록. 모든 인스턴스의 모드·월드·리소스 팩·셰이더 팩 이름을 모은다.
// 디스크를 새로 훑지 않는다: 모드는 모드 칸이 기억해 둔 정보(mod-meta)만 쓰고, 없으면 파일 이름으로. 팩은 폴더의 이름만 본다.
// 월드는 게임 속 이름(level.dat, 크기·시각이 그대로면 기억해 둔 것)으로 보이고 폴더 이름은 옆에 적는다.
// 아무것도 바꾸지 않는다.
use crate::core::paths;
use crate::game::instance;
use crate::mods::list::local_mod_name;
use serde_json::{json, Value};
use std::path::Path;

const MAX_ROWS: usize = 20_000; // 너무 많으면 자른다 (화면은 찾은 것 중 일부만 보인다)

// 폴더 바로 안의 이름 (파일·폴더). 숨김 이름(.)과 런처 임시 이름은 뺀다.
fn names_in(dir: &Path, want: impl Fn(&str, bool) -> bool) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let is_dir = e.file_type().ok()?.is_dir();
            (!name.starts_with('.') && want(&name, is_dir)).then_some(name)
        })
        .collect();
    out.sort_by_key(|n| n.to_lowercase());
    out
}

fn is_pack(name: &str, is_dir: bool) -> bool {
    is_dir || name.to_lowercase().ends_with(".zip") || name.to_lowercase().ends_with(".zip.disabled")
}

// 월드 줄의 (이름, 옆에 적을 글자): 게임 속 이름과, 그것이 폴더 이름과 다를 때만 폴더 이름. 둘 다 찾기에 걸린다
fn world_words(saves: &Path, folder: &str) -> (String, String) {
    match crate::game::world_check::level_name(&saves.join(folder)) {
        Some(title) if title != folder => (title, format!("폴더 {folder}")),
        _ => (folder.to_string(), String::new()),
    }
}

// 인스턴스 하나의 줄들: { kind, id, inst, title, sub, key }. key는 그 칸에서 거를 글자(파일·폴더 이름).
fn rows_of(inst: &instance::Instance, meta: &Value, out: &mut Vec<Value>) {
    let dir = instance::dir_of(&inst.id);
    let mut push = |kind: &str, title: &str, sub: String, key: &str| out.push(json!({ "kind": kind, "id": inst.id, "inst": inst.name, "title": title, "sub": sub, "key": key }));
    let mods = crate::game::server::content::mods_dir(&inst.id);
    for file in names_in(&mods, |n, d| !d && local_mod_name(n).is_some()) {
        let m = &meta[&file];
        let name = m["name"].as_str().filter(|s| !s.trim().is_empty());
        let off = if file.ends_with(".disabled") { " · 꺼 둠" } else { "" };
        let sub = match (name, m["modId"].as_str()) {
            (Some(_), Some(id)) => format!("{file} · {id}{off}"),
            _ => format!("{file}{off}"),
        };
        push("mods", name.unwrap_or(&file), sub, &file);
    }
    for w in names_in(&dir.join("saves"), |_, d| d) {
        let (title, sub) = world_words(&dir.join("saves"), &w);
        push("worlds", &title, sub, &w);
    }
    for p in names_in(&dir.join("resourcepacks"), is_pack) {
        push("resourcepacks", &p, String::new(), &p);
    }
    for p in names_in(&dir.join("shaderpacks"), is_pack) {
        push("shaderpacks", &p, String::new(), &p);
    }
}

// 돌려주는 값: { ok, rows: [{ kind: mods|worlds|resourcepacks|shaderpacks, id, inst, title, sub, key }], more }
#[tauri::command]
pub async fn search_index() -> Value {
    tauri::async_runtime::spawn_blocking(|| {
        let mut rows = vec![];
        for inst in instance::list() {
            let mods = crate::game::server::content::mods_dir(&inst.id);
            let cache = paths::user_data().join("mod-meta").join(format!("{}.json", inst.id));
            let (meta, _) = crate::mods::meta::cached_mod_meta(&mods, &cache);
            rows_of(&inst, &meta, &mut rows);
            if rows.len() >= MAX_ROWS {
                break;
            }
        }
        let more = rows.len() >= MAX_ROWS;
        rows.truncate(MAX_ROWS);
        json!({ "ok": true, "rows": rows, "more": more })
    })
    .await
    .unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 이 PC의 실제 인스턴스로 읽기만 한다 (아무것도 바꾸지 않음): cargo test live_search -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_search_index() {
        // 게임 폴더: %LOCALAPPDATA%\MyLauncher-Web (설정에서 옮겼으면 MLW_GAME_ROOT로 알려 준다)
        let root = std::env::var("MLW_GAME_ROOT").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        let t = std::time::Instant::now();
        let v = search_index().await;
        println!("first: {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let _ = search_index().await;
        println!("second: {:?}", t.elapsed());
        let rows = v["rows"].as_array().unwrap();
        for kind in ["mods", "worlds", "resourcepacks", "shaderpacks"] {
            println!("{kind}: {}", rows.iter().filter(|r| r["kind"] == kind).count());
        }
        let named = rows.iter().filter(|r| r["kind"] == "mods" && r["sub"].as_str().unwrap_or("").contains(" · ")).count();
        println!("mods with name+modId: {named}, more: {}", v["more"]);
        println!("example: {}", rows.iter().find(|r| r["kind"] == "mods").map(|r| r.to_string()).unwrap_or_default());
    }

    // 월드는 게임 속 이름으로, 이름을 못 읽으면 폴더 이름으로
    #[test]
    fn worlds_by_game_name() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("mlw-search-world-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |folder: &str, name: &str| {
            std::fs::create_dir_all(d.join(folder)).unwrap();
            let mut b = vec![10, 0, 0, 10, 0, 4]; // 이름 없는 묶음 > "Data" 묶음
            b.extend(b"Data\x08\x00\x09LevelName");
            b.extend((name.len() as u16).to_be_bytes());
            b.extend(name.as_bytes());
            b.extend([0, 0]);
            let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
            z.write_all(&b).unwrap();
            std::fs::write(d.join(folder).join("level.dat"), z.finish().unwrap()).unwrap();
        };
        put("New World", "우리 마을");
        put("같은 이름", "같은 이름");
        std::fs::create_dir_all(d.join("깨진 월드")).unwrap();
        assert_eq!(world_words(&d, "New World"), ("우리 마을".into(), "폴더 New World".into()));
        assert_eq!(world_words(&d, "같은 이름"), ("같은 이름".into(), String::new()));
        assert_eq!(world_words(&d, "깨진 월드"), ("깨진 월드".into(), String::new()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_and_packs() {
        let d = std::env::temp_dir().join(format!("mlw-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Folder Pack")).unwrap();
        std::fs::create_dir_all(d.join(".hidden")).unwrap();
        for f in ["b.zip", "A.zip.disabled", "notes.txt"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        assert_eq!(names_in(&d, is_pack), ["A.zip.disabled", "b.zip", "Folder Pack"]);
        assert_eq!(names_in(&d, |_, dir| dir), ["Folder Pack"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
