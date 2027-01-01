// 모드팩 섞기 (V): 두 인스턴스(A 기준, B 더하기)의 모드를 합친 새 인스턴스를 만든다. 원본 두 개는 읽기만 한다.
//  - 같은 마인크래프트 버전·모드 로더끼리만 (로더 버전은 A를 따른다).
//  - 모드는 modId(없으면 파일 이름)로 짝짓는다: 같음 → 하나, 버전 다름 → 새 버전이 기본(사람이 바꿀 수 있음), 한쪽에만 → 넣음(뺄 수 있음).
//  - 고른 결과로 빠진 필수 모드·같은 모드 두 개를 미리 찾는다 (conflicts::find_problems).
//  - 설정 파일 등은 A 것을 먼저, B에만 있는 파일을 더한다. 월드·스크린샷·로그·백업·런처 기록 파일(.mylauncher-*)은 가져오지 않는다.
//  - 새 인스턴스에는 모드팩 정보를 넣지 않는다 (모드팩 업데이트가 섞은 결과를 덮어쓰지 않게). 만든 뒤 악성코드 흔적 검사.
use crate::core::version::compare_versions;
use crate::game::instance::{self, Instance};
use crate::mods::conflicts::{find_problems, JarInfo};
use crate::mods::diff::{key_of, ModEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const COPY_BUDGET: u64 = 16 * 1024 * 1024 * 1024; // 설정·팩 등 복사 상한
                                                  // 가져오지 않는 맨 위 이름 (소문자)
const SKIP_TOP: [&str; 10] = ["instance.json", "mods", "logs", "crash-reports", "saves", "screenshots", "mylauncher-backups", "backups", "snapshots", ".fabric"];

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub key: String,
    pub name: String,
    pub a: Option<ModEntry>,
    pub b: Option<ModEntry>,
    pub kind: &'static str, // same | differ | onlyA | onlyB
    pub pick: &'static str, // 기본 고르기: a | b
}

// 한쪽 목록에서 같은 열쇠는 첫 것만 (같은 모드 두 개는 실행 전 경고가 따로 알린다)
fn by_key(list: &[ModEntry]) -> BTreeMap<String, &ModEntry> {
    let mut m = BTreeMap::new();
    for e in list {
        m.entry(key_of(e)).or_insert(e);
    }
    m
}

fn base(file: &str) -> &str {
    file.strip_suffix(".disabled").unwrap_or(file)
}

// 버전이 다르면 새 쪽 (모르면 A)
fn newer(a: &ModEntry, b: &ModEntry) -> &'static str {
    match (&a.version, &b.version) {
        (Some(x), Some(y)) if compare_versions(y, x) == Ordering::Greater => "b",
        _ => "a",
    }
}

pub fn rows(a: &[ModEntry], b: &[ModEntry]) -> Vec<Row> {
    let (ma, mb) = (by_key(a), by_key(b));
    let keys: BTreeSet<&String> = ma.keys().chain(mb.keys()).collect();
    let mut out: Vec<Row> = keys
        .into_iter()
        .map(|k| {
            let (x, y) = (ma.get(k).copied(), mb.get(k).copied());
            let (kind, pick) = match (x, y) {
                (Some(x), Some(y)) => {
                    let same = match (&x.version, &y.version) {
                        (Some(v1), Some(v2)) => v1 == v2,
                        _ => base(&x.file).eq_ignore_ascii_case(base(&y.file)),
                    };
                    if same {
                        ("same", "a")
                    } else {
                        ("differ", newer(x, y))
                    }
                }
                (Some(_), None) => ("onlyA", "a"),
                _ => ("onlyB", "b"),
            };
            Row { key: k.clone(), name: x.or(y).map(|e| e.name.clone()).unwrap_or_default(), a: x.cloned(), b: y.cloned(), kind, pick }
        })
        .collect();
    out.sort_by(|p, q| p.name.to_lowercase().cmp(&q.name.to_lowercase()));
    out
}

// 화면이 바꾼 고르기: key → a | b | none. 없으면 기본.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Pick {
    pub key: String,
    pub pick: String,
}

// 고른 결과: (어느 쪽, 파일 이름) 목록. 같은 파일 이름이 두 번이면 A 것을 남기고 건너뛴 이름을 돌려준다.
pub fn chosen(rows: &[Row], picks: &[Pick]) -> (Vec<(char, String)>, Vec<String>) {
    let mut out: Vec<(char, String)> = vec![];
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut clash = vec![];
    // A 쪽을 먼저 넣어 이름이 겹치면 A가 남는다
    let mut picked: Vec<(char, &ModEntry)> = rows
        .iter()
        .filter_map(|r| {
            let p = picks.iter().find(|p| p.key == r.key).map(|p| p.pick.as_str()).unwrap_or(r.pick);
            match p {
                "a" => r.a.as_ref().map(|e| ('a', e)),
                "b" => r.b.as_ref().map(|e| ('b', e)),
                _ => None,
            }
        })
        .collect();
    picked.sort_by_key(|(s, _)| *s);
    for (side, e) in picked {
        if names.insert(base(&e.file).to_lowercase()) {
            out.push((side, e.file.clone()));
        } else {
            clash.push(e.file.clone());
        }
    }
    (out, clash)
}

fn read_pair(a: &str, b: &str) -> Result<(Instance, Instance), String> {
    if a == b {
        return Err("서로 다른 인스턴스를 골라 주세요.".into());
    }
    let (Some(ia), Some(ib)) = (instance::read(a), instance::read(b)) else { return Err("인스턴스를 찾지 못했어요.".into()) };
    if ia.managed.is_some() || ib.managed.is_some() {
        return Err("RPG 서버 인스턴스는 섞을 수 없어요.".into());
    }
    if ia.loader == "vanilla" || crate::game::server::paper::is_plugin_loader(&ia.loader) {
        return Err("모드 로더가 있는 인스턴스끼리 섞을 수 있어요.".into());
    }
    if ia.mc_version != ib.mc_version || ia.loader != ib.loader {
        return Err(format!("마인크래프트 버전이나 모드 로더가 달라서 섞을 수 없어요. ({} {} ↔ {} {})", ia.mc_version, ia.loader, ib.mc_version, ib.loader));
    }
    Ok((ia, ib))
}

fn entries(id: &str) -> Vec<ModEntry> {
    crate::mods::compare::mod_entries(id, &instance::dir_of(id).join("mods"))
}

// 고른 결과로 생길 문제 (빠진 필수 모드·같은 모드 두 개·맞지 않는 jar)
fn problems(a: &str, b: &str, files: &[(char, String)]) -> Vec<Value> {
    let (ja, jb) = (crate::mods::conflicts::jar_infos(a).unwrap_or_default(), crate::mods::conflicts::jar_infos(b).unwrap_or_default());
    let jars: BTreeMap<String, JarInfo> = files.iter().filter_map(|(s, f)| (if *s == 'a' { &ja } else { &jb }).get(f).map(|i| (f.clone(), i.clone()))).collect();
    find_problems(&jars, &BTreeSet::new()).into_iter().map(|p| json!({ "kind": p.kind, "title": p.title, "files": p.files })).collect()
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 미리 보기: 줄 목록 + 지금 고르기로 생길 문제. 화면은 고르기를 바꿀 때마다 다시 부른다.
#[tauri::command]
pub async fn inst_merge_preview(a: String, b: String, picks: Option<Vec<Pick>>) -> Value {
    let r = tauri::async_runtime::spawn_blocking(move || {
        let (ia, ib) = read_pair(&a, &b)?;
        let rows = rows(&entries(&a), &entries(&b));
        let (files, clash) = chosen(&rows, &picks.unwrap_or_default());
        let problems = problems(&a, &b, &files);
        Ok::<Value, String>(json!({
            "ok": true,
            "a": { "id": ia.id, "name": ia.name, "loaderVersion": ia.loader_version },
            "b": { "id": ib.id, "name": ib.name, "loaderVersion": ib.loader_version },
            "rows": rows,
            "count": files.len(),
            "clash": clash,
            "problems": problems,
        }))
    })
    .await;
    match r {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => fail(e),
        Err(_) => fail("살펴보지 못했어요."),
    }
}

// from 폴더의 것을 to에 복사한다. 이미 있는 파일은 두고(A 먼저), 링크는 건너뛴다.
pub fn copy_missing(from: &Path, to: &Path, budget: &mut u64, top: bool) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if top && (SKIP_TOP.contains(&name.to_lowercase().as_str()) || name.starts_with(".mylauncher")) {
            continue;
        }
        let (src, dst) = (e.path(), to.join(&name));
        let m = src.symlink_metadata().map_err(|e| e.to_string())?;
        if m.file_type().is_dir() {
            copy_missing(&src, &dst, budget, false)?;
        } else if m.is_file() && !dst.exists() {
            *budget = budget.checked_sub(m.len()).ok_or("설정 파일이 너무 커서 복사하지 못했어요.")?;
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn make(a: &str, b: &str, picks: &[Pick], name: &str) -> Result<(Instance, usize, Vec<String>), String> {
    let (ia, ib) = read_pair(a, b)?;
    let rows = rows(&entries(a), &entries(b));
    let (files, clash) = chosen(&rows, picks);
    if files.is_empty() {
        return Err("고른 모드가 없어요.".into());
    }
    let name = instance::clean_name(name).unwrap_or_else(|| format!("{} + {}", ia.name, ib.name));
    let mut made = instance::create(&name, &ia.mc_version, &ia.loader, &ia.loader_version, None, ia.icon.clone())?;
    made.settings = ia.settings.clone();
    made.recommended_ram = ia.recommended_ram.max(ib.recommended_ram);
    instance::write(&made)?;
    let (da, db, to) = (instance::dir_of(a), instance::dir_of(b), instance::dir_of(&made.id));
    let r = (|| {
        let mut budget = COPY_BUDGET;
        copy_missing(&da, &to, &mut budget, true)?;
        copy_missing(&db, &to, &mut budget, true)?;
        let mods = to.join("mods");
        std::fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
        for (side, f) in &files {
            // 목록에 있던 이름만 (local_mod_name 검사를 거친 이름)
            if crate::mods::list::local_mod_name(f).is_none() {
                continue;
            }
            let src = (if *side == 'a' { &da } else { &db }).join("mods").join(f);
            std::fs::copy(&src, mods.join(f)).map_err(|_| format!("{f}를 복사하지 못했어요."))?;
        }
        Ok::<(), String>(())
    })();
    if let Err(e) = r {
        let _ = crate::core::system::move_dir_to_trash_warn(&to);
        return Err(e);
    }
    Ok((made, files.len(), clash))
}

#[tauri::command]
pub async fn inst_merge_create(a: String, b: String, picks: Vec<Pick>, name: String) -> Value {
    let r = tauri::async_runtime::spawn_blocking(move || make(&a, &b, &picks, &name)).await;
    match r {
        Ok(Ok((made, n, clash))) => {
            let id = made.id.clone();
            let (found, _, _) = tauri::async_runtime::spawn_blocking(move || crate::mods::malware::check_instance(&id)).await.unwrap_or_default();
            crate::mods::malware::notify(&made.id, &found);
            json!({ "ok": true, "id": made.id, "name": made.name, "mods": n - found.iter().filter(|f| f.2 != crate::mods::malware::Fate::Left).count(), "clash": clash })
        }
        Ok(Err(e)) => fail(e),
        Err(_) => fail("만들지 못했어요."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(file: &str, id: Option<&str>, v: Option<&str>) -> ModEntry {
        ModEntry { file: file.into(), mod_id: id.map(String::from), name: id.unwrap_or(file).into(), version: v.map(String::from), enabled: !file.ends_with(".disabled") }
    }

    #[test]
    fn sorts_mods_into_rows() {
        let a = vec![
            e("jei-15.2.jar", Some("jei"), Some("15.2")),
            e("create-0.5.jar", Some("create"), Some("0.5")),
            e("onlya.jar", None, None),
            e("sodium-0.6.jar", Some("sodium"), Some("0.6")),
            e("iris-1.7.2.jar", Some("iris"), Some("1.7.2+1.20.1")),
        ];
        let b = vec![
            e("jei-15.10.jar", Some("jei"), Some("15.10")),
            e("create-0.5.jar", Some("create"), Some("0.5")),
            e("waystones.jar.disabled", Some("waystones"), Some("1")),
            e("sodium-0.5.jar", Some("sodium"), Some("0.5")),
            e("iris-1.7.10.jar", Some("iris"), Some("1.7.10+1.20.1")),
        ];
        let r = rows(&a, &b);
        let get = |k: &str| r.iter().find(|x| x.key == k).unwrap();
        assert_eq!((get("id:create").kind, get("id:create").pick), ("same", "a"));
        assert_eq!((get("id:jei").kind, get("id:jei").pick), ("differ", "b")); // 15.10 > 15.2
        assert_eq!((get("id:iris").kind, get("id:iris").pick), ("differ", "b"));
        assert_eq!((get("id:sodium").kind, get("id:sodium").pick), ("differ", "a"));
        assert_eq!(get("file:onlya.jar").kind, "onlyA");
        assert_eq!((get("id:waystones").kind, get("id:waystones").pick), ("onlyB", "b"));
        // 기본 고르기: 꺼 둔 모드는 꺼진 채로
        let (files, clash) = chosen(&r, &[]);
        assert!(files.contains(&('b', "jei-15.10.jar".to_string())) && files.contains(&('b', "waystones.jar.disabled".to_string())));
        assert_eq!(files.len(), 6);
        assert!(clash.is_empty());
        // 사람이 바꾼 고르기
        let (files, _) = chosen(&r, &[Pick { key: "id:jei".into(), pick: "a".into() }, Pick { key: "file:onlya.jar".into(), pick: "none".into() }]);
        assert!(files.contains(&('a', "jei-15.2.jar".to_string())) && !files.iter().any(|f| f.1 == "onlya.jar"));
    }

    #[test]
    fn same_file_name_keeps_a() {
        // 다른 모드인데 파일 이름이 같으면 (꺼짐 포함) A 것만
        let a = vec![e("lib.jar", Some("liba"), Some("1"))];
        let b = vec![e("lib.jar.disabled", Some("libb"), Some("1"))];
        let (files, clash) = chosen(&rows(&a, &b), &[]);
        assert_eq!((files, clash), (vec![('a', "lib.jar".to_string())], vec!["lib.jar.disabled".to_string()]));
    }

    #[test]
    fn rows_without_versions_compare_file_names() {
        // 버전을 모르면 파일 이름(꺼짐 표시 빼고, 대소문자 무시)으로 같음을 본다
        let a = vec![e("Foo.jar", Some("foo"), None), e("bar-1.jar", Some("bar"), None), e("baz.jar", Some("baz"), Some("2.0"))];
        let b = vec![e("foo.jar.disabled", Some("foo"), None), e("bar-2.jar", Some("bar"), None), e("baz-x.jar", Some("baz"), None)];
        let r = rows(&a, &b);
        let get = |k: &str| r.iter().find(|x| x.key == k).unwrap();
        assert_eq!(get("id:foo").kind, "same");
        assert_eq!((get("id:bar").kind, get("id:bar").pick), ("differ", "a")); // 어느 쪽이 새것인지 모르면 A
        assert_eq!((get("id:baz").kind, get("id:baz").pick), ("differ", "a"));
        // 한쪽에 같은 modId가 둘이면 첫 것만 줄로
        let a2 = vec![e("jei-1.jar", Some("jei"), Some("1")), e("jei-2.jar", Some("jei"), Some("2"))];
        let r2 = rows(&a2, &[]);
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].a.as_ref().unwrap().file, "jei-1.jar");
    }

    #[test]
    fn rows_sorted_by_name() {
        let mk = |f: &str, id: &str, name: &str| ModEntry { name: name.into(), ..e(f, Some(id), Some("1")) };
        let r = rows(&[mk("z.jar", "z", "zeta"), mk("a.jar", "a", "Alpha")], &[mk("m.jar", "m", "mid")]);
        assert_eq!(r.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["Alpha", "mid", "zeta"]);
    }

    #[test]
    fn picks_that_do_not_fit_are_ignored() {
        let a = vec![e("onlya.jar", Some("onlya"), Some("1"))];
        let b = vec![e("onlyb.jar", Some("onlyb"), Some("1"))];
        let r = rows(&a, &b);
        // A에만 있는 줄에서 B를 고르면 넣을 것이 없다, 모르는 열쇠는 무시
        let (files, _) = chosen(&r, &[Pick { key: "id:onlya".into(), pick: "b".into() }, Pick { key: "id:nothing".into(), pick: "a".into() }]);
        assert_eq!(files, vec![('b', "onlyb.jar".to_string())]);
        // 모두 빼면 빈 목록
        let (files, clash) = chosen(&r, &[Pick { key: "id:onlya".into(), pick: "none".into() }, Pick { key: "id:onlyb".into(), pick: "none".into() }]);
        assert!(files.is_empty() && clash.is_empty());
    }

    #[test]
    fn copy_budget_and_case_insensitive_skip() {
        let tmp = std::env::temp_dir().join(format!("mlw-merge-budget-{}", std::process::id()));
        let (a, to) = (tmp.join("a"), tmp.join("to"));
        std::fs::create_dir_all(a.join("Saves/w")).unwrap();
        std::fs::create_dir_all(a.join("Logs")).unwrap();
        std::fs::create_dir_all(a.join("config/saves")).unwrap();
        std::fs::write(a.join("Saves/w/level.dat"), "w").unwrap();
        std::fs::write(a.join("Logs/latest.log"), "l").unwrap();
        std::fs::write(a.join("INSTANCE.JSON"), "{}").unwrap();
        std::fs::write(a.join("config/saves/x.toml"), "12345").unwrap(); // 맨 위가 아니면 같은 이름도 가져온다
        let mut budget = COPY_BUDGET;
        copy_missing(&a, &to, &mut budget, true).unwrap();
        assert!(!to.join("Saves").exists() && !to.join("Logs").exists() && !to.join("INSTANCE.JSON").exists());
        assert!(to.join("config/saves/x.toml").is_file());
        assert_eq!(budget, COPY_BUDGET - 5);
        // 상한을 넘으면 멈추고 알린다
        let mut small = 3;
        assert!(copy_missing(&a, &tmp.join("to2"), &mut small, true).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)]
    #[test]
    fn copy_skips_links() {
        // 링크는 따라가지 않는다 (인스턴스 밖 파일을 가져오지 않게)
        let tmp = std::env::temp_dir().join(format!("mlw-merge-link-{}", std::process::id()));
        let (a, outside, to) = (tmp.join("a"), tmp.join("outside"), tmp.join("to"));
        std::fs::create_dir_all(a.join("config")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "s").unwrap();
        std::os::unix::fs::symlink(&outside, a.join("config/linked")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), a.join("config/file-link.txt")).unwrap();
        let mut budget = COPY_BUDGET;
        copy_missing(&a, &to, &mut budget, true).unwrap();
        assert!(to.join("config").is_dir());
        assert!(!to.join("config/linked").exists() && !to.join("config/file-link.txt").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn row_matches_ui_shape() {
        // 화면 pages/instances/types.ts MergeRow·CompareMod와 칸 이름이 같아야 한다
        let r = rows(&[e("a.jar", Some("a"), Some("1"))], &[]);
        let v = serde_json::to_value(&r[0]).unwrap();
        let ts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/pages/instances/types.ts")).unwrap();
        let block = |name: &str| {
            let s = &ts[ts.find(&format!("interface {name} ")).unwrap()..];
            s[..s.find("\n}").unwrap()].to_string()
        };
        let (row, cm) = (block("MergeRow"), block("CompareMod"));
        for k in v.as_object().unwrap().keys() {
            assert!(row.contains(&format!("  {k}:")), "MergeRow에 {k} 칸이 없어요");
        }
        for k in v["a"].as_object().unwrap().keys() {
            assert!(cm.contains(&format!("  {k}:")), "CompareMod에 {k} 칸이 없어요");
        }
        assert_eq!(v["b"], Value::Null);
    }

    #[test]
    fn copies_settings_a_first_and_skips_worlds() {
        let tmp = std::env::temp_dir().join(format!("mlw-merge-{}", std::process::id()));
        let (a, b, to) = (tmp.join("a"), tmp.join("b"), tmp.join("to"));
        for (d, who) in [(&a, "a"), (&b, "b")] {
            std::fs::create_dir_all(d.join("config")).unwrap();
            std::fs::create_dir_all(d.join("saves/w")).unwrap();
            std::fs::create_dir_all(d.join("mods")).unwrap();
            std::fs::write(d.join("config/shared.toml"), who).unwrap();
            std::fs::write(d.join(format!("config/{who}.toml")), who).unwrap();
            std::fs::write(d.join("saves/w/level.dat"), who).unwrap();
            std::fs::write(d.join("mods/x.jar"), who).unwrap();
            std::fs::write(d.join(".mylauncher-pins.json"), who).unwrap();
            std::fs::write(d.join("options.txt"), who).unwrap();
        }
        let mut budget = COPY_BUDGET;
        copy_missing(&a, &to, &mut budget, true).unwrap();
        copy_missing(&b, &to, &mut budget, true).unwrap();
        let read = |p: &str| std::fs::read_to_string(to.join(p)).ok();
        assert_eq!(read("config/shared.toml").as_deref(), Some("a"));
        assert_eq!((read("config/a.toml").as_deref(), read("config/b.toml").as_deref()), (Some("a"), Some("b")));
        assert_eq!(read("options.txt").as_deref(), Some("a"));
        assert!(!to.join("saves").exists() && !to.join("mods").exists() && !to.join(".mylauncher-pins.json").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

// 이 PC에서 섞을 수 있는 인스턴스 짝 하나를 골라 미리 보기만 해 본다 (아무것도 만들지 않는다)
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_merge_preview() {
        let root = std::env::var("MLW_GAME_ROOT").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        let list: Vec<Instance> = instance::list().into_iter().filter(|i| i.managed.is_none() && i.loader != "vanilla").collect();
        let pair = list.iter().enumerate().find_map(|(n, a)| list[n + 1..].iter().find(|b| b.mc_version == a.mc_version && b.loader == a.loader).map(|b| (a, b)));
        let Some((a, b)) = pair else { return println!("섞을 수 있는 짝이 없어요") };
        let t = std::time::Instant::now();
        let rows = rows(&entries(&a.id), &entries(&b.id));
        let (files, clash) = chosen(&rows, &[]);
        let problems = problems(&a.id, &b.id, &files);
        let count = |k: &str| rows.iter().filter(|r| r.kind == k).count();
        println!(
            "{} + {} ({:.1}초): 같음 {} · 다름 {} · A에만 {} · B에만 {} → {}개, 이름 겹침 {}",
            a.name,
            b.name,
            t.elapsed().as_secs_f32(),
            count("same"),
            count("differ"),
            count("onlyA"),
            count("onlyB"),
            files.len(),
            clash.len()
        );
        for p in problems.iter().take(10) {
            println!("  문제: {}", p["title"]);
        }
    }

    // 임시 게임 폴더(MLW_GAME_ROOT)의 첫 두 인스턴스로 실제로 섞어 본다. 실제 데이터 폴더에는 쓰지 않는다.
    #[test]
    #[ignore]
    fn live_merge_create() {
        let root = std::path::PathBuf::from(std::env::var("MLW_GAME_ROOT").expect("MLW_GAME_ROOT를 임시 폴더로 정해 주세요"));
        assert!(root.starts_with(std::env::temp_dir()), "임시 폴더만");
        crate::game::library::set_root_for_test(&root);
        let list = instance::list();
        let (a, b) = (&list[0], &list[1]);
        let r = rows(&entries(&a.id), &entries(&b.id));
        for x in &r {
            println!("  {:<10} {:<6} 기본 {}", x.name, x.kind, x.pick);
        }
        println!("문제: {:?}", problems(&a.id, &b.id, &chosen(&r, &[]).0).iter().map(|p| p["title"].to_string()).collect::<Vec<_>>());
        let picks = [Pick { key: "id:needcurios".into(), pick: "none".into() }];
        let (made, n, clash) = make(&a.id, &b.id, &picks, "").unwrap();
        let dir = instance::dir_of(&made.id);
        let mut files: Vec<String> = std::fs::read_dir(dir.join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        files.sort();
        println!("만듦: {} ({}) 모드 {}개 {:?} 겹침 {:?}", made.name, made.id, n, files, clash);
        let mut cfg: Vec<String> = std::fs::read_dir(dir.join("config")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        cfg.sort();
        println!("config: {:?}, source: {:?}", cfg, instance::read(&made.id).unwrap().source.is_some());
    }
}
