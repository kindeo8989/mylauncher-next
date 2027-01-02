// 모드팩이 "CurseForge에서 따로 받으세요"라고 적어 둔 파일: config/missing_mods_checker.json
// (Missing Mods Checker 모드용 목록. Modrinth에 올릴 수 없는 파일을 가진 모드팩(Better MC 등)이 쓴다)
// 모드팩이 적은 것이라 그대로 믿지 않는다:
//  - CurseForge 파일 주소에서 파일 번호만 꺼내고, 받는 주소·지문은 CurseForge API에 묻는다
//  - 넣는 곳은 mods(.jar)·resourcepacks(.zip)·shaderpacks(.zip)의 맨 위만
// 받지 못한 파일은 "직접 받을 파일"(manual.rs)에 넣는다.
use super::{curseforge, https_host_in, manual, safe_rel, PackFile, Plan};
use crate::core::{jsonfile, logbus, system};
use crate::game::control::RunControl;
use crate::game::download::{self, DlFile};
use crate::game::instance;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tauri::AppHandle;

pub const FILE: &str = "config/missing_mods_checker.json";
const MAX_BYTES: u64 = 256 * 1024;
const MAX_ENTRIES: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub file_id: u64,
    pub folder: &'static str,
    pub name: String,
    pub url: String, // 직접 받을 때 열 CurseForge 페이지
}

impl Want {
    pub fn rel(&self) -> String {
        format!("{}/{}", self.folder, self.name)
    }

    // 이미 있거나 사용자가 꺼 둔 파일
    fn present(&self, dir: &Path) -> bool {
        dir.join(self.folder).join(&self.name).exists() || self.off_file(dir).exists()
    }

    fn off_file(&self, dir: &Path) -> std::path::PathBuf {
        dir.join(self.folder).join(format!("{}.disabled", self.name))
    }

    // 사용자가 꺼 두었다 (켜진 것은 없고 꺼진 것만 있다)
    pub fn switched_off(&self, dir: &Path) -> bool {
        !dir.join(self.folder).join(&self.name).exists() && self.off_file(dir).exists()
    }
}

// https://www.curseforge.com/minecraft/<종류>/<이름>/download/<파일 번호> 모양만
fn file_id(url: &str) -> Option<u64> {
    if !https_host_in(url, &["www.curseforge.com"]) {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    let parts: Vec<&str> = u.path_segments()?.collect();
    match parts[..] {
        ["minecraft", _, _, "download" | "files", id] => id.parse().ok(),
        _ => None,
    }
}

fn want(v: &Value) -> Option<Want> {
    let (folder, ext) = match v["destination"].as_str()? {
        "mods" => ("mods", ".jar"),
        "resourcepacks" => ("resourcepacks", ".zip"),
        "shaderpacks" => ("shaderpacks", ".zip"),
        _ => return None,
    };
    let name = v["pattern"].as_str()?;
    if name.contains(['/', '\\']) || !name.to_lowercase().ends_with(ext) {
        return None;
    }
    safe_rel(&format!("{folder}/{name}"))?;
    let url = v["url"].as_str()?;
    Some(Want { file_id: file_id(url)?, folder, name: name.to_string(), url: url.to_string() })
}

pub fn parse(v: &Value) -> Vec<Want> {
    let mut out: Vec<Want> = vec![];
    for w in v.as_array().into_iter().flatten().take(MAX_ENTRIES).filter_map(want) {
        if !out.iter().any(|o| o.rel().eq_ignore_ascii_case(&w.rel())) {
            out.push(w);
        }
    }
    out
}

fn parse_bytes(r: impl std::io::Read) -> Vec<Want> {
    serde_json::from_reader(std::io::Read::take(r, MAX_BYTES)).map(|v| parse(&v)).unwrap_or_default()
}

// 모드팩 압축 파일 안의 목록 (prefixes: 인스턴스 폴더로 푸는 폴더들)
pub fn from_zip(zip_path: &Path, prefixes: &[String]) -> Vec<Want> {
    let Some(mut zip) = std::fs::File::open(zip_path).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return vec![] };
    for prefix in prefixes.iter().rev() {
        if let Ok(e) = zip.by_name(&format!("{prefix}{FILE}")) {
            return parse_bytes(e);
        }
    }
    vec![]
}

// 설치된 인스턴스에서 아직 없는 파일 (직접 받을 파일에 이미 적힌 것과, 직접 받아 넣은 뒤 사용자가 지우거나 바꾼 것은 빼고)
pub fn missing(dir: &Path) -> Vec<Want> {
    let Ok(f) = std::fs::File::open(dir.join(FILE)) else { return vec![] };
    let listed: Vec<manual::Item> = manual::listed(dir).into_iter().filter(|i| i.done || i.waiting(dir)).collect();
    parse_bytes(f).into_iter().filter(|w| !w.present(dir) && !listed.iter().any(|m| m.name == w.name && m.folder == w.folder)).collect()
}

fn by_hand(w: &Want) -> Value {
    json!({ "name": w.name, "folder": w.folder, "url": w.url })
}

// 파일 번호 → 받을 것 목록
async fn plan(wants: &[Want], log: &(dyn Fn(&str) + Sync)) -> Result<Plan, String> {
    let mut plan = Plan { curseforge: true, ..Default::default() };
    if wants.is_empty() {
        return Ok(plan);
    }
    log(&format!("모드팩이 따로 받으라고 적은 파일 {}개의 정보를 받는 중...", wants.len()));
    let ids: Vec<u64> = wants.iter().map(|w| w.file_id).collect();
    let files = curseforge::request(&format!("{}/mods/files", curseforge::API), Some(&json!({ "fileIds": ids }))).await?;
    let by_id: HashMap<u64, &Value> = files["data"].as_array().into_iter().flatten().filter(|f| f["gameId"] == 432).filter_map(|f| Some((f["id"].as_u64()?, f))).collect();
    let mod_ids: Vec<u64> = by_id.values().filter_map(|f| f["modId"].as_u64()).collect();
    let mods = curseforge::request(&format!("{}/mods", curseforge::API), Some(&json!({ "modIds": mod_ids, "filterPcOnly": true }))).await?;
    let info: HashMap<u64, &Value> = mods["data"].as_array().into_iter().flatten().filter_map(|x| Some((x["id"].as_u64()?, x))).collect();
    let mut cdn = HashMap::new();
    for w in wants {
        match by_id.get(&w.file_id) {
            Some(f) => curseforge::push_file(&mut plan, &mut cdn, f, f["modId"].as_u64().and_then(|m| info.get(&m).copied()), w.folder, &w.name),
            None => plan.manual.push(by_hand(w)),
        }
    }
    curseforge::resolve_blocked(&mut plan, &cdn, log).await;
    Ok(plan)
}

// 새로 받을 양: 이미 맞게 있는 것을 뺀 나머지 (막힌 파일도)
fn new_bytes(plan: &Plan, dir: &Path) -> u64 {
    let all: Vec<&PackFile> = plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).collect();
    let new = system::par_map(&all, |f| {
        let have = safe_rel(&f.rel).is_some_and(|r| download::is_valid(&DlFile { url: String::new(), path: dir.join(r), sha1: f.sha1.clone(), size: f.size }, true));
        f.size.filter(|_| !have)
    });
    download::total_size(new.into_iter())
}

// 받는다. (받은 파일, 직접 받아야 하는 파일). CurseForge에 묻지 못하거나 받다가 실패하면 오류.
pub async fn fetch(wants: &[Want], dir: &Path, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync)) -> Result<(Vec<PackFile>, Vec<Value>), String> {
    let mut plan = plan(wants, log).await?;
    control.check()?;
    let files: Vec<DlFile> = plan.files.iter().filter_map(|f| Some(DlFile { url: f.url.clone(), path: dir.join(safe_rel(&f.rel)?), sha1: f.sha1.clone(), size: f.size })).collect();
    system::blocking(|| match new_bytes(&plan, dir) {
        0 => Ok(()), // 모두 있으면 디스크가 꽉 차 있어도 된다
        new => system::ensure_free_space(dir, new.saturating_add(super::UNPACK_MARGIN)),
    })?;
    let (d, token) = (dir.to_path_buf(), control.token());
    let (files, _) = tauri::async_runtime::spawn_blocking(move || super::blocked::reuse_local(files, &d, &token)).await.map_err(|e| e.to_string())?;
    control.check()?;
    download::download_pack(files, super::STAGE, true, dir, control.token(), log).await?;
    super::get_extra(&mut plan, dir, control, log).await?;
    Ok((plan.files, plan.manual))
}

// 받지 못했을 때: 전부 직접 받을 파일로
pub fn all_by_hand(wants: &[Want]) -> Vec<Value> {
    wants.iter().map(by_hand).collect()
}

async fn run(id: &str, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync)) -> Result<Value, String> {
    let dir = instance::dir_of(id);
    let wants = missing(&dir);
    let (mc, loader) = instance::read(id).map(|i| (i.mc_version, i.loader)).unwrap_or_default();
    let before = system::blocking(|| super::before_mods(&dir, &mc, &loader));
    let fetched = fetch(&wants, &dir, control, log).await;
    // 사용자가 새 버전으로 바꿨거나 꺼 둔 같은 모드가 있으면 둘이 되지 않게 (도중에 실패해도 받은 것은 정리한다)
    let new: Vec<String> = wants.iter().map(Want::rel).collect();
    system::blocking(|| {
        let pins = crate::mods::pins::pack_guard(id);
        let settle = super::same::Settle { dir: &dir, mc: &mc, loader: &loader, before: &before, pinned: &|r| pins.covers(r), known: &|_| true, new_mc: false, trash: system::move_to_trash };
        settle.run(&new).map(|s| super::settled_notes(s, log))
    })?;
    let (got, new_manual) = fetched?;
    // 모드팩이 넣은 파일로 적어 둔다 (다음 모드팩 업데이트가 옛 파일을 지울 수 있게)
    let track = dir.join(super::TRACK_FILE);
    if let Some(mut v) = jsonfile::read_json_value(&track) {
        let mut list = super::read_tracked_checker(&dir);
        list.extend(wants.iter().map(Want::rel).filter(|r| !list.contains(r)).collect::<Vec<_>>());
        v["checker"] = json!(list);
        jsonfile::write_json(&track, &v, false)?;
    }
    // 이미 넣은 것도 남긴다 (다음 모드팩 업데이트가 옛 파일을 알아보게)
    let mut all: Vec<Value> = manual::listed(&dir).into_iter().filter_map(|i| serde_json::to_value(i).ok()).collect();
    all.extend(new_manual);
    manual::save(&dir, &all);
    log(&format!("따로 받는 파일 {}개를 받았어요.", got.len()));
    Ok(json!({ "ok": true, "got": got.len(), "manual": manual::pending(&dir) }))
}

// 이미 설치한 인스턴스에서 빠진 파일 받기
#[tauri::command]
pub async fn packs_checker_fetch(app: AppHandle, id: String) -> Value {
    let fail = |e: &str| json!({ "ok": false, "error": e });
    if instance::read(&id).filter(|i| i.managed.is_none()).is_none() {
        return fail("인스턴스를 찾지 못했어요.");
    }
    if crate::game::is_busy(&id) {
        return fail("이 인스턴스의 게임이 켜져 있어요. 게임을 끈 뒤 다시 해 주세요.");
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return fail("게임이 켜져 있거나, 다른 것을 받는 중이거나, 게임 폴더를 옮기는 중이에요. 끝난 뒤 다시 해 주세요.");
    };
    let (app2, id2, control2) = (app.clone(), id.clone(), control.clone());
    // 따로 돌려서, 비정상 종료해도 '받는 중' 상태가 남지 않게 한다
    let r = tauri::async_runtime::spawn(async move {
        let log = move |t: &str| logbus::log(&app2, t);
        run(&id2, &control2, &log).await
    })
    .await;
    // 아래에서 검사를 기다리는 중에 누른 취소는 오류 글을 바꾸지 않는다
    let cancelled = control.cancelled();
    // 실패·취소해도 그때까지 받은 파일이 있을 수 있어 검사한다. 끝나기 전에 게임을 켤 수 없게 end_task 전에 기다린다
    let app3 = app.clone();
    crate::mods::malware::check_before_done(id, matches!(r, Ok(Ok(_))), &control, &move |t: &str| logbus::log(&app3, t)).await;
    crate::game::end_task(&app);
    match r {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => fail(if cancelled { "받기를 취소했어요." } else { &e }),
        Err(_) => fail("받기가 예상치 못하게 멈췄어요."),
    }
}

#[tauri::command]
pub async fn packs_checker_count(id: String) -> Value {
    let n = if instance::read(&id).is_some() { system::blocking(|| missing(&instance::dir_of(&id)).len()) } else { 0 };
    json!({ "ok": true, "count": n })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pattern: &str, url: &str, dest: &str) -> Value {
        json!({ "displayName": "x", "pattern": pattern, "url": url, "destination": dest })
    }

    #[test]
    fn accepts_only_safe_curseforge_entries() {
        let ok = "https://www.curseforge.com/minecraft/mc-mods/balm-fabric/download/7420614";
        let v = json!([
            entry("balm.jar", ok, "mods"),
            entry("balm.jar", ok, "mods"),
            entry("pack [1.20.1].zip", "https://www.curseforge.com/minecraft/texture-packs/x/files/5", "resourcepacks"),
            entry("../evil.jar", ok, "mods"),
            entry("a.jar", ok, "config"),
            entry("a.exe", ok, "mods"),
            entry("b.jar", "https://evil.example/minecraft/mc-mods/x/download/1", "mods"),
            entry("c.jar", "http://www.curseforge.com/minecraft/mc-mods/x/download/1", "mods"),
            entry("d.jar", "https://www.curseforge.com/minecraft/mc-mods/x", "mods"),
        ]);
        let got = parse(&v);
        assert_eq!(got.iter().map(|w| (w.rel(), w.file_id)).collect::<Vec<_>>(), vec![("mods/balm.jar".into(), 7420614), ("resourcepacks/pack [1.20.1].zip".into(), 5)]);
        assert!(parse(&json!({})).is_empty());
    }

    // 이미 맞게 있는 파일은 자리를 쓰지 않는다 (다 있으면 0: 디스크가 꽉 차 있어도 업데이트가 된다)
    #[test]
    fn space_counts_only_new_files() {
        let d = std::env::temp_dir().join(format!("mln-checker-space-{}", std::process::id()));
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::write(d.join("mods/a.jar"), b"12345").unwrap();
        let sha1 = download::sha1_file(&d.join("mods/a.jar"));
        let file = |rel: &str, size: Option<u64>| PackFile { rel: rel.into(), url: String::new(), sha1: sha1.clone(), size };
        let mut plan = Plan { files: vec![file("mods/a.jar", Some(5))], ..Default::default() };
        assert_eq!(new_bytes(&plan, &d), 0);
        plan.files.extend([file("mods/b.jar", Some(5)), file("mods/c.jar", None)]);
        plan.extra.push(crate::packs::blocked::Extra { file: file("mods/d.jar", Some(70)), manual: Value::Null });
        assert_eq!(new_bytes(&plan, &d), 75);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_skips_present_and_disabled() {
        let d = std::env::temp_dir().join(format!("mln-checker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("config")).unwrap();
        std::fs::create_dir_all(d.join("mods")).unwrap();
        let u = "https://www.curseforge.com/minecraft/mc-mods/x/download/1";
        std::fs::write(d.join(FILE), json!([entry("a.jar", u, "mods"), entry("b.jar", u, "mods"), entry("c.jar", u, "mods")]).to_string()).unwrap();
        std::fs::write(d.join("mods/a.jar"), b"x").unwrap();
        std::fs::write(d.join("mods/b.jar.disabled"), b"x").unwrap();
        assert_eq!(missing(&d).iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), vec!["c.jar"]);
        let _ = std::fs::remove_dir_all(d);
    }

    // 실제 받기 (평소엔 건너뜀, 열쇠 필요). MYLAUNCHER_CHECKER_LIST=missing_mods_checker.json 경로
    // cargo test live_checker -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_checker() {
        let (Some(list), Some(_)) = (std::env::var_os("MYLAUNCHER_CHECKER_LIST"), curseforge::key()) else {
            println!("목록이나 열쇠가 없어 건너뜀");
            return;
        };
        let wants = parse_bytes(std::fs::File::open(list).unwrap());
        let d = std::env::temp_dir().join(format!("mln-checker-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let control = Arc::new(RunControl::default());
        let log = |t: &str| println!("{t}");
        let (got, by_hand) = fetch(&wants, &d, &control, &log).await.unwrap();
        println!("목록 {}개 → 받음 {}개, 직접 {}개", wants.len(), got.len(), by_hand.len());
        for m in &by_hand {
            println!("  직접: {}", m["name"]);
        }
        assert!(got.iter().all(|f| d.join(&f.rel).is_file()));
        assert_eq!(got.len() + by_hand.len(), wants.len());
        let _ = std::fs::remove_dir_all(d);
    }
}
