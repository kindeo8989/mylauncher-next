// 버전 올리기 도우미 (T): 인스턴스를 다른 마인크래프트 버전·모드 로더로 "복제해서" 옮긴다. 원본은 건드리지 않는다.
// 모드마다 새 버전에 맞는 파일을 Modrinth에서 먼저 찾고, 없으면 CurseForge(열쇠가 있을 때만)에서 찾는다.
// 찾은 모드는 새로 받고(sha1 확인), 못 찾은 모드는 지우지 않고 꺼 둔 채(.disabled)로 복사한다. 월드·설정도 복사한다.
// 새 버전이 따로 필요로 하는 의존 모드는 아직 더하지 않는다 (첫 버전).
use crate::game::download::{self, DlFile};
use crate::game::instance::{self, Instance};
use crate::mods::curseforge_find as cf;
use crate::mods::list::local_mod_name;
use crate::mods::malware::Fate;
use crate::mods::modrinth_find::{self as mr, fail, Kind};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const CHUNK: usize = 100;
const COPY_BUDGET: u64 = 64 * 1024 * 1024 * 1024;
// 복제할 때 가져오지 않는 것: 인스턴스 정보(새로 만든다)·모드(따로 처리)·옛 로그
const SKIP_TOP: [&str; 6] = ["instance.json", "mods", "logs", "crash-reports", crate::packs::unfinished::FILE, crate::mods::malware::QUARANTINE_DIR]; // 끝의 둘: 원본의 "설치 중" 표시, 격리한 악성 모드
const STAGE: &str = "모드 받는 중";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Status {
    Ok,      // 새 버전에 맞는 파일을 찾았다
    Missing, // 모드는 알지만 새 버전에 맞는 파일이 없다
    Unknown, // 어느 사이트에서도 이 파일을 모른다 (직접 넣은 모드 등)
    Blocked, // CurseForge에 있지만 만든 사람이 런처 받기를 막았다
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Missing => "missing",
            Status::Unknown => "unknown",
            Status::Blocked => "blocked",
        }
    }
}

struct Row {
    file: String,
    disabled: bool,
    status: Status,
    source: &'static str, // "modrinth" | "curseforge" | ""
    new_file: Option<(String, DlFile)>,
    note: String,
}

impl Row {
    fn json(&self) -> Value {
        json!({ "file": self.file, "disabled": self.disabled, "status": self.status.as_str(), "source": self.source, "newFile": self.new_file.as_ref().map(|n| &n.0), "note": self.note })
    }
}

// 옮길 수 있는 인스턴스와 목표 버전인지 본다
fn validate(id: &str, mc: &str, loader: &str, loader_version: &str) -> Result<(Instance, Vec<&'static str>), String> {
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if inst.id == instance::SERVER_ID || inst.managed.is_some() {
        return Err("RPG 서버 인스턴스는 옮길 수 없어요.".into());
    }
    if inst.source.as_ref().is_some_and(|s| s.provider != "file") {
        return Err("모드팩 인스턴스는 옮길 수 없어요. 모드팩의 새 버전을 받아 주세요.".into());
    }
    not_bisecting(&inst.id)?;
    instance::check_version(mc, loader, loader_version)?;
    let loaders = mr::loaders_of(loader).ok_or("모드 로더가 있는 버전으로만 옮길 수 있어요.")?;
    if inst.mc_version == mc && inst.loader == loader {
        return Err("지금과 같은 버전이에요.".into());
    }
    Ok((inst, loaders))
}

// 튕기는 모드를 찾는 중에는 멀쩡한 모드도 꺼져 있고 진행 기록이 있어서, 복제하면 모드가 꺼진 채 "찾는 중"인 인스턴스가 생긴다
pub(crate) fn not_bisecting(id: &str) -> Result<(), String> {
    if crate::mods::bisect::active(id) {
        return Err("튕기는 모드를 찾는 중이라 꺼 둔 모드가 섞여 있어요. 찾기를 끝내거나 그만둔 뒤에 다시 해 주세요.".into());
    }
    Ok(())
}

fn fits(v: &Value, mc: &str, loaders: &[&str]) -> bool {
    v["game_versions"].as_array().is_some_and(|g| g.iter().any(|x| x == mc)) && v["loaders"].as_array().is_some_and(|l| l.iter().any(|x| loaders.iter().any(|w| x == w)))
}

// 새 파일 이름: 꺼 둔 모드는 꺼 둔 채로 받는다
fn place(mut picked: (String, DlFile), disabled: bool) -> (String, DlFile) {
    if disabled {
        picked.0 = format!("{}.disabled", picked.0);
        picked.1.path = picked.1.path.with_file_name(&picked.0);
    }
    picked
}

// Modrinth 결과로 나누기 (사이트에 묻지 않는 부분이라 시험한다).
// known: version_files 응답(지문 → 지금 버전), latest: version_files/update 응답(지문 → 새 버전에 맞는 최신 버전)
fn classify_modrinth(hashed: &[(String, String)], known: &Value, latest: &Value, mc: &str, loaders: &[&str], dir: &Path) -> Vec<Row> {
    hashed
        .iter()
        .map(|(file, sha1)| {
            let disabled = local_mod_name(file).is_some_and(|(_, d)| d);
            let mut row = Row { file: file.clone(), disabled, status: Status::Unknown, source: "", new_file: None, note: String::new() };
            if known.get(sha1).is_none() {
                return row;
            }
            row.status = Status::Missing;
            row.source = "modrinth";
            if let Some(v) = latest.get(sha1).filter(|v| fits(v, mc, loaders)) {
                match mr::pick_file(v, dir, Kind::Mod) {
                    Ok(p) => {
                        row.status = Status::Ok;
                        row.note = v["version_number"].as_str().unwrap_or("").to_string();
                        row.new_file = Some(place(p, disabled));
                    }
                    Err(e) => row.note = e,
                }
            }
            row
        })
        .collect()
}

// 새로 받은 파일에서 악성코드 흔적을 찾은 모드: "옮김"이 아니라 "없음"으로 바꾸고, 옛 파일을 꺼 둔 채로 넣는다 (못 찾은 모드와 같게)
fn mark_infected(rows: &mut [Row], found: &[crate::mods::malware::Hit], from: &Path, to: &Path) {
    for r in rows.iter_mut() {
        let Some((name, _)) = &r.new_file else { continue };
        let Some(f) = found.iter().find(|f| &f.0 == name) else { continue };
        r.note = match f.2 {
            Fate::Trashed => "새 버전에 악성코드 흔적이 있어서 휴지통으로 옮겼어요".into(),
            Fate::Quarantined => "새 버전에 악성코드 흔적이 있어서 격리 폴더로 옮겼어요".into(),
            Fate::Left | Fate::NotAdded => format!("새 버전({name})에 악성코드 흔적이 있어요. 옮기지 못했으니 직접 지워 주세요"),
        };
        r.status = Status::Missing;
        r.new_file = None;
        if let Some((base, _)) = local_mod_name(&r.file) {
            let dst = to.join(format!("{base}.disabled"));
            if !dst.exists() && std::fs::copy(from.join(&r.file), &dst).is_err() {
                r.note.push_str(" · 옛 파일도 복사하지 못했어요");
            }
        }
    }
}

// 같은 새 파일 이름이 두 번 나오면 뒤의 것은 받지 않는다 (덮어쓰지 않게)
fn dedupe_names(rows: &mut [Row]) {
    let mut seen: HashSet<String> = HashSet::new();
    for r in rows.iter_mut() {
        let Some((name, _)) = &r.new_file else { continue };
        if !seen.insert(name.to_lowercase()) {
            r.new_file = None;
            r.status = Status::Missing;
            r.note = "다른 모드와 새 파일 이름이 같아 받지 않았어요".into();
        }
    }
}

// CurseForge 지문(32비트)은 일부러 같게 만들 수 있어서 SHA-1도 본다. files: (파일 이름, 지문, SHA-1), hits: (지문, 모드 번호, 사이트가 알려 준 SHA-1)
// SHA-1이 같은 것 → SHA-1을 안 알려 준 것 차례로 고르고, 모두 다르면 그 파일은 못 찾은 것으로 둔다. 돌려주는 값: 파일 이름 → 모드 번호
fn curse_mods(files: &[(&str, u32, &str)], hits: &[(u32, u64, Option<String>)]) -> HashMap<String, u64> {
    let pick = |print: u32, sha1: &str| {
        let same = hits.iter().filter(|h| h.0 == print);
        same.clone().find(|h| h.2.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(sha1))).or_else(|| same.clone().find(|h| h.2.is_none())).map(|h| h.1)
    };
    files.iter().filter_map(|(file, print, sha1)| Some((file.to_string(), pick(*print, sha1)?))).collect()
}

// Modrinth에서 못 찾은 모드를 CurseForge에서 찾는다 (열쇠가 없으면 하지 않는다). hashed: (파일 이름, SHA-1)
async fn curseforge_pass(rows: &mut [Row], hashed: &[(String, String)], src: &Path, mc: &str, loader: &str, dir: &Path) {
    let todo: Vec<String> = rows.iter().filter(|r| r.status != Status::Ok).map(|r| r.file.clone()).collect();
    if todo.is_empty() {
        return;
    }
    let src2 = src.to_path_buf();
    let prints = tauri::async_runtime::spawn_blocking(move || crate::mods::online::prints(&src2, &todo)).await.unwrap_or_default();
    let mut hits: Vec<(u32, u64, Option<String>)> = vec![];
    let list: Vec<u32> = prints.values().copied().collect();
    for part in list.chunks(CHUNK) {
        let Ok(v) = crate::packs::curseforge::request(&format!("{}/fingerprints/432", crate::packs::curseforge::API), Some(&json!({ "fingerprints": part }))).await else { return };
        for m in v["data"]["exactMatches"].as_array().into_iter().flatten() {
            if let (Some(p), Some(id)) = (m["file"]["fileFingerprint"].as_u64(), m["id"].as_u64()) {
                hits.push((p as u32, id, crate::packs::curseforge::hash_of(&m["file"])));
            }
        }
    }
    let files: Vec<(&str, u32, &str)> = hashed.iter().filter_map(|(f, sha1)| Some((f.as_str(), *prints.get(f)?, sha1.as_str()))).collect();
    let mod_of = curse_mods(&files, &hits);
    // 모드마다 새 버전에 맞는 파일 목록을 묻는다 (4개씩 동시에)
    let mut ids: Vec<u64> = mod_of.values().copied().collect();
    ids.sort();
    ids.dedup();
    let found: HashMap<u64, Option<Value>> = futures_util::stream::iter(ids)
        .map(|mid| async move {
            let files = cf::files_for(&mid.to_string(), mc, loader, Kind::Mod, 0, |f| cf::file_matches(f, mc, loader, Kind::Mod)).await.ok().map(|(l, _)| l);
            (mid, files.and_then(|l| l.iter().find(|f| f["releaseType"] == 1).or(l.first()).cloned()))
        })
        .buffer_unordered(4)
        .collect()
        .await;
    for r in rows.iter_mut().filter(|r| r.status != Status::Ok) {
        let Some(mid) = mod_of.get(&r.file) else { continue };
        r.source = "curseforge";
        r.status = Status::Missing;
        r.note.clear();
        let Some(Some(f)) = found.get(mid) else { continue };
        match cf::pick_file(f, dir, Kind::Mod) {
            Ok(p) => {
                r.status = Status::Ok;
                r.note = f["displayName"].as_str().unwrap_or("").to_string();
                r.new_file = Some(place(p, r.disabled));
            }
            Err(cf::Pick::Blocked) => r.status = Status::Blocked,
            Err(cf::Pick::Bad(e)) => r.note = e,
        }
    }
}

// 모드마다 새 버전에서 쓸 수 있는지 알아본다. dir은 새 파일을 받을 폴더 (확인만 할 때는 쓰지 않는다).
async fn check(src: PathBuf, mc: &str, loader: &str, loaders: &[&str], dir: &Path) -> Result<(Vec<Row>, bool), String> {
    let hashed = mr::hash_jars(src.clone()).await;
    if hashed.is_empty() {
        return Ok((vec![], false));
    }
    let hashes: Vec<&String> = hashed.iter().map(|h| &h.1).collect();
    let known = mr::post_json("version_files", &json!({ "hashes": hashes, "algorithm": "sha1" })).await?;
    let latest = mr::post_json("version_files/update", &json!({ "hashes": hashes, "algorithm": "sha1", "loaders": loaders, "game_versions": [mc] })).await?;
    let mut rows = classify_modrinth(&hashed, &known, &latest, mc, loaders, dir);
    let cf_checked = crate::packs::curseforge::key().is_some();
    if cf_checked {
        curseforge_pass(&mut rows, &hashed, &src, mc, loader, dir).await;
    }
    dedupe_names(&mut rows);
    rows.sort_by(|a, b| a.file.to_lowercase().cmp(&b.file.to_lowercase()));
    Ok((rows, cf_checked))
}

fn summary(rows: &[Row]) -> Value {
    let n = |s: Status| rows.iter().filter(|r| r.status == s).count();
    json!({ "ok": n(Status::Ok), "missing": n(Status::Missing), "unknown": n(Status::Unknown), "blocked": n(Status::Blocked) })
}

// 확인만: 모드마다 있음/없음/모름. 아무것도 바꾸지 않는다.
// 돌려주는 값: { ok, rows: [{ file, disabled, status, source, newFile, note }], summary, curseforgeChecked }
#[tauri::command]
pub async fn inst_upgrade_check(id: String, mc: String, loader: String, loader_version: String) -> Value {
    let (inst, loaders) = match validate(&id, &mc, &loader, &loader_version) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    match check(instance::dir_of(&inst.id).join("mods"), &mc, &loader, &loaders, &std::env::temp_dir()).await {
        Ok((rows, cf_checked)) => json!({ "ok": true, "rows": rows.iter().map(Row::json).collect::<Vec<_>>(), "summary": summary(&rows), "curseforgeChecked": cf_checked }),
        Err(e) => fail(e),
    }
}

// 복사하지 못한 이유: 정말 너무 큰 것과 파일을 못 읽거나 못 쓴 것을 나눠 알린다. what: "인스턴스"·"모드 폴더"
pub(crate) fn copy_error(what: &str, e: String) -> String {
    if e == crate::game::instance_files::TOO_BIG {
        format!("{what}가 너무 커서 복사하지 못했어요.")
    } else {
        format!("{what}의 파일을 복사하지 못했어요. 디스크 공간이 남아 있는지, 다른 프로그램이 쓰고 있지 않은지 확인해 주세요. ({e})")
    }
}

// 원본 폴더를 새 폴더로 복사한다 (instance.json·mods·로그 빼고)
pub(crate) fn copy_rest(from: &Path, to: &Path) -> Result<(), String> {
    let mut budget = COPY_BUDGET;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if SKIP_TOP.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let (src, dst) = (e.path(), to.join(&name));
        let m = src.symlink_metadata().map_err(|e| e.to_string())?;
        if m.file_type().is_dir() {
            crate::game::instance_files::copy_dir(&src, &dst, &mut budget).map_err(|e| copy_error("인스턴스", e))?;
        } else if m.is_file() {
            std::fs::copy(&src, &dst).map_err(|e| copy_error("인스턴스", format!("{name}: {e}")))?;
        }
    }
    Ok(())
}

// 새 mods 폴더: 못 찾은 모드는 꺼 둔 채로 복사, 모드 파일이 아닌 것(설정 폴더 등)은 그대로 복사. 찾은 모드는 따로 받는다.
fn copy_mods(from: &Path, to: &Path, rows: &[Row]) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let Ok(rd) = std::fs::read_dir(from) else { return Ok(()) };
    let by_file: HashMap<&str, &Row> = rows.iter().map(|r| (r.file.as_str(), r)).collect();
    let mut budget = COPY_BUDGET;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let src = e.path();
        let m = src.symlink_metadata().map_err(|e| e.to_string())?;
        if m.file_type().is_dir() {
            crate::game::instance_files::copy_dir(&src, &to.join(&name), &mut budget).map_err(|e| copy_error("모드 폴더", e))?;
            continue;
        }
        if !m.is_file() {
            continue;
        }
        match (local_mod_name(&name), by_file.get(name.as_str())) {
            // 새로 받는 모드: 옛 파일은 가져오지 않는다
            (Some(_), Some(r)) if r.new_file.is_some() => {}
            (Some((base, _)), _) => {
                let dst = to.join(format!("{base}.disabled"));
                if !dst.exists() {
                    std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
                }
            }
            (None, _) => {
                std::fs::copy(&src, to.join(&name)).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

// 직접 받을 파일 목록은 옛 마인크래프트 버전의 것이라 가져오지 않는다 (가져오면 다운로드 폴더의 옛 파일이 새 인스턴스에 들어간다)
fn copy_all(from: &Path, to: &Path, rows: &[Row]) -> Result<(), String> {
    copy_rest(from, to)?;
    crate::packs::manual::save(to, &[]);
    copy_mods(&from.join("mods"), &to.join("mods"), rows)
}

fn new_name(inst: &Instance, wanted: &str, mc: &str) -> String {
    instance::clean_name(wanted).unwrap_or_else(|| format!("{} ({mc})", inst.name))
}

async fn run(
    app: &AppHandle,
    inst: &Instance,
    mc: &str,
    loader: &str,
    loader_version: &str,
    loaders: &[&str],
    name: &str,
    token: tokio_util::sync::CancellationToken,
) -> Result<(Instance, Vec<Row>), String> {
    let progress = |t: &str| {
        let _ = app.emit("inst:upgrade-progress", t);
    };
    progress("모드를 확인하는 중");
    let mut made = instance::create(&new_name(inst, name, mc), mc, loader, loader_version, None, inst.icon.clone())?;
    let new_dir = instance::dir_of(&made.id);
    let result = async {
        made.settings = inst.settings.clone();
        made.recommended_ram = inst.recommended_ram;
        made.background = inst.background.clone();
        instance::write(&made)?;
        let mods_to = new_dir.join("mods");
        let (rows, _) = check(instance::dir_of(&inst.id).join("mods"), mc, loader, loaders, &mods_to).await?;
        if token.is_cancelled() {
            return Err(crate::game::control::CANCELLED.to_string());
        }
        progress("파일을 복사하는 중");
        let (from, to) = (instance::dir_of(&inst.id), new_dir.clone());
        let rows = tauri::async_runtime::spawn_blocking(move || {
            copy_all(&from, &to, &rows)?;
            Ok::<_, String>(rows)
        })
        .await
        .map_err(|e| e.to_string())??;
        progress(STAGE);
        let (mut from_mr, mut from_cf) = (vec![], vec![]);
        for r in &rows {
            if let Some((_, f)) = &r.new_file {
                if r.source == "curseforge" {
                    from_cf.push(f.clone())
                } else {
                    from_mr.push(f.clone())
                }
            }
        }
        // 빈칸으로 시작하는 줄은 기록용이라 창에 보이지 않는다
        let log = |t: &str| {
            if !t.starts_with(' ') {
                progress(t)
            }
        };
        if !from_mr.is_empty() {
            download::download_all(from_mr, STAGE, true, token.clone(), &log).await?;
        }
        if !from_cf.is_empty() {
            download::download_curseforge(from_cf, STAGE, token.clone(), &log).await?;
        }
        // 새로 받은 모드 악성코드 흔적 검사 (T)
        let paths: Vec<PathBuf> = rows.iter().filter_map(|r| r.new_file.as_ref().map(|n| n.1.path.clone())).collect();
        let found = crate::mods::malware::check_downloaded(&made.id, paths).await;
        let mut rows = rows;
        mark_infected(&mut rows, &found, &instance::dir_of(&inst.id).join("mods"), &new_dir.join("mods"));
        Ok(rows)
    }
    .await;
    match result {
        Ok(rows) => Ok((made, rows)),
        Err(e) => {
            // 반쯤 만든 복제본은 휴지통으로 (원본은 처음부터 건드리지 않았다)
            let dir = new_dir.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || crate::core::system::move_to_trash(&dir)).await;
            Err(e)
        }
    }
}

// 복제해서 옮기기: 새 인스턴스를 만들고 월드·설정을 복사, 찾은 모드는 새 버전으로 받고 못 찾은 모드는 꺼 둔 채로 넣는다.
// 돌려주는 값: { ok, id, name, rows, summary }
#[tauri::command]
pub async fn inst_upgrade_run(app: AppHandle, id: String, mc: String, loader: String, loader_version: String, name: String) -> Value {
    let (inst, loaders) = match validate(&id, &mc, &loader, &loader_version) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    // 켜진 게임의 월드는 반쯤 저장된 상태일 수 있어 복사하지 않는다
    if crate::game::is_busy(&inst.id) {
        return fail("이 인스턴스의 게임이 켜져 있거나 받는 중이라 옮길 수 없어요.");
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return fail("다른 받기나 작업이 끝난 뒤에 해 주세요.");
    };
    let r = run(&app, &inst, &mc, &loader, &loader_version, &loaders, &name, control.token()).await;
    crate::game::end_task(&app);
    match r {
        Ok((made, rows)) => json!({ "ok": true, "id": made.id, "name": made.name, "rows": rows.iter().map(Row::json).collect::<Vec<_>>(), "summary": summary(&rows) }),
        Err(e) => fail(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-upg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn version(mc: &str, loader: &str, file: &str, sha1: &str) -> Value {
        json!({ "version_number": "2.0", "game_versions": [mc], "loaders": [loader], "files": [{ "primary": true, "filename": file, "url": format!("https://cdn.modrinth.com/data/x/{file}"), "hashes": { "sha1": sha1 }, "size": 10 }] })
    }

    #[test]
    fn curse_match_prefers_the_same_sha1() {
        let hit = |print: u32, id: u64, sha: Option<&str>| (print, id, sha.map(String::from));
        let (real, forged) = (hit(1, 10, Some("AA")), hit(1, 99, Some("ff")));
        // 가짜가 앞에 오든 뒤에 오든 진짜를 고른다
        for hits in [[real.clone(), forged.clone()], [forged.clone(), real.clone()]] {
            assert_eq!(curse_mods(&[("a.jar", 1, "aa")], &hits).get("a.jar"), Some(&10));
        }
        // 지문이 같은 내 파일이 둘이어도 파일마다 따로 본다. 모두 다르면 못 찾은 것
        let m = curse_mods(&[("a.jar", 1, "aa"), ("b.jar", 1, "bb")], &[real, forged.clone()]);
        assert_eq!((m.get("a.jar"), m.get("b.jar")), (Some(&10), None));
        // 사이트가 SHA-1을 안 알려 주면 전처럼 지문으로
        assert_eq!(curse_mods(&[("c.jar", 1, "cc")], &[forged, hit(1, 30, None)]).get("c.jar"), Some(&30));
        assert!(curse_mods(&[("d.jar", 2, "dd")], &[hit(1, 30, None)]).is_empty());
    }

    #[test]
    fn modrinth_rows() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        let d = "d".repeat(40);
        let hashed = vec![("jei-1.jar".to_string(), a.clone()), ("old.jar.disabled".to_string(), b.clone()), ("mine.jar".to_string(), c.clone()), ("gone.jar".to_string(), d.clone())];
        let known = json!({ a.clone(): {}, b.clone(): {}, d.clone(): {} });
        // gone은 새 버전에 맞는 것이 없어 옛 버전(다른 mc)이 돌아온 경우
        let latest = json!({ a.clone(): version("1.21.1", "fabric", "jei-2.jar", &"e".repeat(40)), b.clone(): version("1.21.1", "fabric", "old-2.jar", &"f".repeat(40)), d.clone(): version("1.20.1", "fabric", "gone.jar", &d) });
        let dir = Path::new("C:/x/mods");
        let rows = classify_modrinth(&hashed, &known, &latest, "1.21.1", &["fabric"], dir);
        assert_eq!(rows[0].status, Status::Ok);
        assert_eq!(rows[0].new_file.as_ref().unwrap().0, "jei-2.jar");
        // 꺼 둔 모드는 새 파일도 꺼 둔 채로
        assert_eq!(rows[1].status, Status::Ok);
        assert_eq!(rows[1].new_file.as_ref().unwrap().0, "old-2.jar.disabled");
        assert_eq!(rows[1].new_file.as_ref().unwrap().1.path, dir.join("old-2.jar.disabled"));
        assert_eq!(rows[2].status, Status::Unknown);
        assert_eq!(rows[3].status, Status::Missing);
        // 같은 새 이름은 하나만 받는다
        let mut two = classify_modrinth(&hashed[..1], &known, &latest, "1.21.1", &["fabric"], dir);
        two.extend(classify_modrinth(&hashed[..1], &known, &latest, "1.21.1", &["fabric"], dir));
        dedupe_names(&mut two);
        assert_eq!((two[0].status, two[1].status), (Status::Ok, Status::Missing));
        assert_eq!(summary(&rows)["missing"], 1);
    }

    #[test]
    fn copies_without_touching_original() {
        let root = temp("copy");
        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(from.join("mods/config-sub")).unwrap();
        std::fs::create_dir_all(from.join("saves/w1")).unwrap();
        std::fs::create_dir_all(from.join("logs")).unwrap();
        std::fs::write(from.join("instance.json"), "{}").unwrap();
        std::fs::write(from.join("saves/w1/level.dat"), "w").unwrap();
        std::fs::write(from.join("options.txt"), "o").unwrap();
        std::fs::write(from.join("logs/latest.log"), "l").unwrap();
        let blocked = Path::new(crate::mods::malware::QUARANTINE_DIR).join("evil.jar.blocked");
        std::fs::create_dir_all(from.join(&blocked).parent().unwrap()).unwrap();
        std::fs::write(from.join(&blocked), "x").unwrap();
        std::fs::write(from.join("mods/new.jar"), "n").unwrap();
        std::fs::write(from.join("mods/gone.jar"), "g").unwrap();
        std::fs::write(from.join("mods/off.jar.disabled"), "f").unwrap();
        std::fs::write(from.join("mods/config-sub/x.txt"), "x").unwrap();
        std::fs::write(from.join("mods/readme.txt"), "r").unwrap();
        let row = |file: &str, ok: bool| Row {
            file: file.into(),
            disabled: false,
            status: if ok { Status::Ok } else { Status::Missing },
            source: "",
            new_file: ok.then(|| ("new-2.jar".to_string(), DlFile { url: String::new(), path: PathBuf::new(), sha1: None, size: None })),
            note: String::new(),
        };
        let rows = vec![row("new.jar", true), row("gone.jar", false), row("off.jar.disabled", false)];
        std::fs::create_dir_all(&to).unwrap();
        let mark = crate::packs::unfinished::FILE;
        std::fs::write(from.join(mark), "{}").unwrap();
        std::fs::write(from.join(".mylauncher-manual.json"), r#"[{"name":"new.jar","folder":"mods"}]"#).unwrap();
        copy_all(&from, &to, &rows).unwrap();
        assert!(!to.join(".mylauncher-manual.json").exists() && from.join(".mylauncher-manual.json").exists(), "옛 버전의 직접 받을 파일이 따라가면 안 돼요");
        assert!(!to.join(mark).exists(), "원본의 설치 중 표시가 따라가면 안 돼요");
        assert!(to.join("saves/w1/level.dat").exists() && to.join("options.txt").exists());
        assert!(!to.join("instance.json").exists() && !to.join("logs").exists());
        assert!(!to.join(&blocked).exists() && from.join(&blocked).exists()); // 격리한 악성 모드는 복제본에 따라가지 않는다
        assert!(!to.join("mods/new.jar").exists());
        assert!(to.join("mods/gone.jar.disabled").exists() && !to.join("mods/gone.jar").exists());
        assert!(to.join("mods/off.jar.disabled").exists());
        assert!(to.join("mods/config-sub/x.txt").exists() && to.join("mods/readme.txt").exists());
        // 원본은 그대로
        for f in ["instance.json", "mods/new.jar", "mods/gone.jar", "mods/off.jar.disabled", "logs/latest.log"] {
            assert!(from.join(f).exists(), "{f}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    // 잠긴 파일 때문에 복사하지 못한 것을 "너무 커서"라고 하지 않고, 어느 파일인지 알린다
    #[test]
    fn copy_failure_tells_the_real_reason() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = temp("why");
        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(from.join("saves/w1")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        let file = from.join("saves/w1/level.dat");
        std::fs::write(&file, "w").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        let e = copy_rest(&from, &to).unwrap_err();
        assert!(e.contains("level.dat") && !e.contains("너무 커서"), "{e}");
        drop(held);
        copy_rest(&from, &to).unwrap();
        let e = crate::game::instance_files::copy_dir(&from, &root.join("small"), &mut 0).unwrap_err();
        assert_eq!(copy_error("인스턴스", e), "인스턴스가 너무 커서 복사하지 못했어요.");
        let _ = std::fs::remove_dir_all(&root);
    }

    // 튕기는 모드를 찾는 중인 인스턴스는 옮기지 않는다 (확인부터 거절한다)
    #[test]
    fn bisecting_instance_is_refused() {
        let made = instance::create("upg-bisect", "1.20.1", "forge", "47.2.0", None, None).unwrap();
        let go = || validate(&made.id, "1.21.1", "fabric", "0.16.0").map(|_| ());
        assert_eq!(go(), Ok(()));
        std::fs::write(instance::dir_of(&made.id).join(".mylauncher-bisect.json"), "{}").unwrap();
        assert!(go().unwrap_err().contains("찾는 중"));
        let _ = std::fs::remove_dir_all(instance::dir_of(&made.id));
    }

    #[test]
    fn infected_new_file_is_not_reported_as_moved() {
        let root = temp("infected");
        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("a-1.jar"), "old").unwrap();
        let file = DlFile { url: String::new(), path: to.join("a-2.jar"), sha1: None, size: None };
        let mut rows = vec![Row { file: "a-1.jar".into(), disabled: false, status: Status::Ok, source: "modrinth", new_file: Some(("a-2.jar".into(), file)), note: "2.0".into() }];
        mark_infected(&mut rows, &[("a-2.jar".into(), "x".into(), Fate::Quarantined)], &from, &to);
        assert_eq!((rows[0].status, rows[0].new_file.is_some(), summary(&rows)["ok"].as_u64()), (Status::Missing, false, Some(0)));
        assert!(rows[0].note.contains("격리 폴더") && to.join("a-1.jar.disabled").exists() && from.join("a-1.jar").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    // 실제 Modrinth: Fabric API 1.20.1 파일을 받아 1.21.1로 옮길 수 있는지 본다
    // cargo test live_upgrade -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_upgrade_check() {
        let dir = temp("live");
        let url = "https://api.modrinth.com/v2/project/fabric-api/version?loaders=%5B%22fabric%22%5D&game_versions=%5B%221.20.1%22%5D";
        let v = crate::core::http::get_json_limited(&crate::core::http::client(), url, 8 << 20, std::time::Duration::from_secs(20)).await.unwrap();
        let (name, f) = mr::pick_file(&v[0], &dir, Kind::Mod).unwrap();
        download::download_all(vec![f], STAGE, true, tokio_util::sync::CancellationToken::new(), &|_| {}).await.unwrap();
        std::fs::write(dir.join("my-own.jar"), b"not a real mod").unwrap();
        let out = temp("live-out");
        let (rows, cf) = check(dir.clone(), "1.21.1", "fabric", &["fabric"], &out).await.unwrap();
        for r in &rows {
            println!("{} -> {:?} {} {:?} {}", r.file, r.status, r.source, r.new_file.as_ref().map(|n| &n.0), r.note);
        }
        println!("curseforge checked: {cf}");
        let api = rows.iter().find(|r| r.file == name).unwrap();
        assert_eq!(api.status, Status::Ok);
        assert!(api.new_file.as_ref().unwrap().0.contains("1.21.1"));
        assert_eq!(rows.iter().find(|r| r.file == "my-own.jar").unwrap().status, Status::Unknown);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names() {
        let i = Instance { name: "내 팩".into(), ..Default::default() };
        assert_eq!(new_name(&i, "  ", "1.21.1"), "내 팩 (1.21.1)");
        assert_eq!(new_name(&i, "새것", "1.21.1"), "새것");
    }
}
