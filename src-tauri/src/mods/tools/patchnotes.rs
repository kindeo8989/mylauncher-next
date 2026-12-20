// 바뀐 점 자동 정리 (M): 모드 목록 비교(diff.rs)를 쉬운 말·마크다운 초안으로 만든다. 쓰는 곳:
//  1. 모드팩 업데이트 전: 받을 파일 목록과 지금 모드팩 파일 목록(.mylauncher-pack.json) 비교 → packs_update_preview
//     (새 버전의 jar 안은 받기 전이라 못 읽는다 → 파일 이름의 앞부분(stem)으로 같은 모드를 짝짓는다)
//  2. 타임머신(L): 기록과 바로 앞 기록 비교 → tm_notes
//  3. 내 모드팩 내보내기: 지난번 내보낸 때와 비교 → inst_export_notes, 내보내면 CHANGELOG.md로 같이 담는다
use crate::core::{jsonfile, paths};
use crate::mods::diff::{diff, Changes, ModEntry};
use serde_json::{json, Value};
use std::path::PathBuf;

const SEPS: [char; 4] = ['-', '_', ' ', '+'];
const LOADER_WORDS: [&str; 10] = ["forge", "neoforge", "fabric", "quilt", "mc", "universal", "all", "release", "beta", "alpha"];

fn versionish(t: &str) -> bool {
    let t = t.to_lowercase();
    t.starts_with(|c: char| c.is_ascii_digit())
        || (t.starts_with('v') && t[1..].starts_with(|c: char| c.is_ascii_digit()))
        || (t.starts_with("mc") && t[2..].starts_with(|c: char| c.is_ascii_digit()))
        || LOADER_WORDS.contains(&t.as_str())
}

fn base_name(file: &str) -> &str {
    let base = file.strip_suffix(".disabled").unwrap_or(file);
    let base = base.rsplit('/').next().unwrap_or(base);
    base.strip_suffix(".jar").or_else(|| base.strip_suffix(".zip")).unwrap_or(base)
}

// 화면에 보일 (이름, 버전): "Iceberg-1.20.1-forge-1.1.25.jar" → ("Iceberg", "1.20.1-forge-1.1.25")
pub fn split_name(file: &str) -> (String, Option<String>) {
    let base = base_name(file);
    let (mut off, mut cut) = (0usize, None);
    for t in base.split(SEPS) {
        if off > 0 && !t.is_empty() && versionish(t) {
            cut = Some(off);
            break;
        }
        off += t.len() + 1;
    }
    match cut {
        Some(c) => {
            let rest = &base[c..];
            // 버전은 숫자로 시작하는 조각부터 (로더 이름은 빼고)
            let v = rest.char_indices().find(|(i, ch)| ch.is_ascii_digit() && (*i == 0 || rest[..*i].ends_with(SEPS))).map(|(i, _)| &rest[i..]).unwrap_or(rest);
            (base[..c].trim_end_matches(SEPS).to_string(), Some(v.to_string()))
        }
        None => (base.to_string(), None),
    }
}

// 파일 이름에서 모드 이름 부분: "jei-1.20.1-forge-15.2.0.27.jar" → "jei", "Iceberg-1.20.1-forge-1.1.25.jar" → "iceberg"
// 숫자로 시작하는 조각·로더 이름·mc 표시가 나오면 거기서 끊는다.
pub fn stem(file: &str) -> String {
    let base = file.strip_suffix(".disabled").unwrap_or(file);
    let base = base.rsplit('/').next().unwrap_or(base);
    let base = base.strip_suffix(".jar").or_else(|| base.strip_suffix(".zip")).unwrap_or(base).to_lowercase();
    let mut out: Vec<&str> = vec![];
    for t in base.split(['-', '_', ' ', '+']) {
        let versionish = t.starts_with(|c: char| c.is_ascii_digit())
            || (t.starts_with('v') && t[1..].starts_with(|c: char| c.is_ascii_digit()))
            || (t.starts_with("mc") && t[2..].starts_with(|c: char| c.is_ascii_digit()))
            || ["forge", "neoforge", "fabric", "quilt", "mc", "universal", "all", "release", "beta", "alpha"].contains(&t);
        if versionish && !out.is_empty() {
            break;
        }
        if !t.is_empty() && !versionish {
            out.push(t);
        }
    }
    if out.is_empty() {
        base
    } else {
        out.join("-")
    }
}

// 파일 이름만 아는 목록 → ModEntry (짝짓기는 stem, 버전은 모름 → 파일 이름이 다르면 업데이트)
pub fn by_file(files: &[String]) -> Vec<ModEntry> {
    files
        .iter()
        .map(|f| {
            let file = f.rsplit('/').next().unwrap_or(f).to_string();
            let (name, version) = split_name(&file);
            ModEntry { mod_id: Some(stem(&file)), name, version, enabled: !file.ends_with(".disabled"), file }
        })
        .collect()
}

fn line(e: &ModEntry) -> String {
    match &e.version {
        Some(v) => format!("- {} · {v}", e.name),
        None => format!("- {}", e.name),
    }
}

// 마크다운 초안. 바뀐 것이 없으면 빈 글자.
pub fn markdown(c: &Changes) -> String {
    let mut s = String::new();
    if !c.added.is_empty() {
        s.push_str("## 추가\n");
        c.added.iter().for_each(|e| s.push_str(&format!("{}\n", line(e))));
    }
    if !c.updated.is_empty() {
        s.push_str(if s.is_empty() { "## 업데이트\n" } else { "\n## 업데이트\n" });
        for u in &c.updated {
            let from = u.before.version.clone().unwrap_or_else(|| u.before.file.clone());
            let to = u.after.version.clone().unwrap_or_else(|| u.after.file.clone());
            s.push_str(&format!("- {} · {from} → {to}\n", u.name));
        }
    }
    if !c.removed.is_empty() {
        s.push_str(if s.is_empty() { "## 삭제\n" } else { "\n## 삭제\n" });
        c.removed.iter().for_each(|e| s.push_str(&format!("{}\n", line(e))));
    }
    s
}

pub fn summary(c: &Changes) -> Value {
    json!({ "added": c.added.len(), "updated": c.updated.len(), "removed": c.removed.len(), "same": c.same, "markdown": markdown(c), "changes": c })
}

// 모드팩 파일 목록 비교 (rel 경로 중 mods/ 밑만)
pub fn pack_changes(old: &[String], new: &[String]) -> Changes {
    let mods = |v: &[String]| v.iter().filter(|r| r.starts_with("mods/")).cloned().collect::<Vec<_>>();
    diff(&by_file(&mods(old)), &by_file(&mods(new)))
}

// ---- 내보내기: 지난번 내보낸 모드 목록 ----

fn export_file(id: &str) -> PathBuf {
    paths::user_data().join("export-mods").join(format!("{id}.json"))
}

pub fn last_export(id: &str) -> Option<(String, Vec<ModEntry>)> {
    let v = jsonfile::read_json_value(&export_file(id))?;
    Some((v["version"].as_str().unwrap_or("").to_string(), serde_json::from_value(v["mods"].clone()).ok()?))
}

pub fn remember_export(id: &str, version: &str, mods: &[ModEntry]) {
    let f = export_file(id);
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = jsonfile::write_json(&f, &json!({ "version": version, "mods": mods, "time": chrono::Utc::now().to_rfc3339() }), false);
}

// 내보내기 창이 열릴 때: 지난번 내보낸 때와 지금 모드 비교 초안
#[tauri::command]
pub async fn inst_export_notes(id: String) -> Value {
    if !crate::game::instance::safe_id(&id) || crate::game::instance::read(&id).is_none() {
        return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." });
    }
    tauri::async_runtime::spawn_blocking(move || {
        let now = crate::mods::compare::mod_entries(&id, &crate::game::instance::dir_of(&id).join("mods"));
        match last_export(&id) {
            Some((version, before)) => {
                let mut v = summary(&diff(&before, &now));
                v["ok"] = json!(true);
                v["since"] = json!(version);
                v
            }
            None => json!({ "ok": true, "first": true, "markdown": "" }),
        }
    })
    .await
    .unwrap_or_else(|_| json!({ "ok": false, "error": "비교하지 못했어요." }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(file: &str, id: Option<&str>, version: Option<&str>) -> ModEntry {
        ModEntry { file: file.into(), mod_id: id.map(String::from), name: id.unwrap_or(file).to_string(), version: version.map(String::from), enabled: true }
    }

    #[test]
    fn stems() {
        assert_eq!(stem("jei-1.20.1-forge-15.2.0.27.jar"), "jei");
        assert_eq!(stem("Iceberg-1.20.1-forge-1.1.25.jar"), "iceberg");
        assert_eq!(stem("create-1.20.1-0.5.1.f.jar"), "create");
        assert_eq!(stem("sodium-fabric-0.5.8+mc1.20.1.jar"), "sodium");
        assert_eq!(stem("mods/journeymap-1.20.1-5.9.18-neoforge.jar"), "journeymap");
        assert_eq!(stem("ferritecore-6.0.1-forge.jar.disabled"), "ferritecore");
        assert_eq!(stem("create_jetpack-forge-4.2.0.jar"), "create-jetpack");
        assert_eq!(stem("1234.jar"), "1234");
    }

    #[test]
    fn modid_diff_and_markdown() {
        let before = vec![e("jei-15.jar", Some("jei"), Some("15.2")), e("old.jar", Some("old"), Some("1")), e("same.jar", Some("same"), Some("1"))];
        // 이름만 바뀐 jar(같은 modId·같은 버전)는 같은 것, modId를 못 읽는 jar는 파일 이름으로
        let after = vec![e("jei-16.jar", Some("jei"), Some("16.0")), e("same-renamed.jar", Some("same"), Some("1")), e("noid.jar", None, None)];
        let c = diff(&before, &after);
        assert_eq!((c.added.len(), c.updated.len(), c.removed.len(), c.same), (1, 1, 1, 1));
        let md = markdown(&c);
        assert!(md.starts_with("## 추가\n- noid.jar\n"));
        assert!(md.contains("## 업데이트\n- jei · 15.2 → 16.0\n"));
        assert!(md.contains("## 삭제\n- old · 1\n"));
        assert_eq!(markdown(&diff(&before, &before)), "");
    }

    #[test]
    fn pack_files_pair_by_stem() {
        let old = vec!["mods/jei-1.20.1-forge-15.2.0.27.jar".to_string(), "mods/gone-1.0.jar".into(), "config/x.toml".into(), "mods/keep-1.0.jar".into()];
        let new = vec!["mods/jei-1.20.1-forge-15.3.0.4.jar".to_string(), "mods/fresh-2.0.jar".into(), "mods/keep-1.0.jar".into()];
        let c = pack_changes(&old, &new);
        assert_eq!((c.added.len(), c.updated.len(), c.removed.len(), c.same), (1, 1, 1, 1));
        assert_eq!(c.updated[0].after.file, "jei-1.20.1-forge-15.3.0.4.jar");
        assert!(markdown(&c).contains("- jei · 1.20.1-forge-15.2.0.27 → 1.20.1-forge-15.3.0.4"));
    }

    #[test]
    fn names_for_people() {
        assert_eq!(split_name("Iceberg-1.20.1-forge-1.1.25.jar"), ("Iceberg".into(), Some("1.20.1-forge-1.1.25".into())));
        assert_eq!(split_name("sodium-fabric-0.9.2+mc26.3.jar"), ("sodium".into(), Some("0.9.2+mc26.3".into())));
        assert_eq!(split_name("cloth-config-fabric-26.3.161.jar"), ("cloth-config".into(), Some("26.3.161".into())));
        assert_eq!(split_name("create_jetpack-forge-4.2.0.jar"), ("create_jetpack".into(), Some("4.2.0".into())));
        assert_eq!(split_name("Mod.jar"), ("Mod".into(), None));
    }
}

// 실제 서버: Modrinth 모드팩(Fabulously Optimized)의 옛 버전으로 임시 인스턴스를 만들고
// 같은 버전과 비교하면 바뀐 것이 없어야 하고, 최신 버전과 비교한 초안을 본다. 게임 폴더·데이터 폴더 모두 임시.
#[cfg(test)]
mod live {
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn live_pack_update_preview() {
        use crate::packs::modrinth;
        let tmp = std::env::temp_dir().join(format!("mlw-pn-{}", std::process::id()));
        std::env::set_var("MYLAUNCHER_USER_DATA", tmp.join("data"));
        crate::game::library::set_root_for_test(&tmp.join("game"));
        let project = "1KVo5zza";
        let list = modrinth::versions(project).await.unwrap();
        let newest = &list[0];
        let mc = newest["mc"][0].as_str().unwrap();
        let old = list.iter().skip(3).find(|v| v["mc"][0].as_str() == Some(mc)).expect("같은 마인크래프트 버전의 옛 버전");
        let old_id = old["id"].as_str().unwrap();
        // 옛 버전의 파일 목록 = 그 버전을 설치했을 때의 .mylauncher-pack.json
        let cache = crate::core::paths::user_data().join("pack-cache");
        let a = modrinth::archive(old_id, &cache).await.unwrap();
        crate::game::download::download_all(vec![a.file.clone()], "t", true, tokio_util::sync::CancellationToken::new(), &|_| {}).await.unwrap();
        let index = crate::packs::read_zip_json(&a.file.path, "modrinth.index.json").unwrap().unwrap();
        let plan = modrinth::parse_index(&index).unwrap();
        let src = crate::game::instance::PackSource {
            provider: "modrinth".into(),
            project_id: project.into(),
            version_id: old_id.into(),
            version_name: old["name"].as_str().unwrap().into(),
            title: "FO".into(),
        };
        let inst = crate::game::instance::create("FO 시험", mc, "fabric", &plan.loader_version, Some(src), None).unwrap();
        let rels: Vec<&String> = plan.files.iter().map(|f| &f.rel).collect();
        crate::core::jsonfile::write_json(&crate::game::instance::dir_of(&inst.id).join(crate::packs::TRACK_FILE), &serde_json::json!({ "files": rels }), false).unwrap();

        let same = crate::packs::packs_update_preview(inst.id.clone(), old_id.into()).await;
        println!("{} 과 같은 버전: {same:.200}", old["name"]);
        assert_eq!((same["ok"].as_bool(), same["added"].as_u64(), same["updated"].as_u64(), same["removed"].as_u64()), (Some(true), Some(0), Some(0), Some(0)));
        assert!(same["same"].as_u64().unwrap() > 10);
        let v = crate::packs::packs_update_preview(inst.id.clone(), newest["id"].as_str().unwrap().into()).await;
        assert_eq!(v["ok"], true, "{v}");
        println!("→ {}: 추가 {} 업데이트 {} 삭제 {} 같음 {}\n{}", newest["name"], v["added"], v["updated"], v["removed"], v["same"], v["markdown"].as_str().unwrap());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
