// 타임머신 (L): 인스턴스의 모드·설정이 바뀌기 직전 상태를 기록해 두고, 고른 때로 되돌린다.
// 파일 내용은 <게임 폴더>/snapshots/store/<sha1 앞 2자>/<sha1>에 한 벌만 둔다 (같은 파일 한 번만 저장(R)과 같은 곳).
//  - mods·resourcepacks·shaderpacks 바로 안의 jar·zip·disabled는 하드 링크 (안 되면 복사). 런처는 덮어쓰기 전에 dedup::break_link로 링크를 끊는다.
//  - config처럼 게임이 그 자리에서 고쳐 쓰는 파일은 언제나 복사한다 (링크면 기록까지 같이 바뀐다).
// 기록 하나 = snapshots/records/<인스턴스 id>/<밀리초>.json. 담는 것: DIRS·FILES. 월드(saves)·로그·캐시는 안 담는다.
// 링크(심볼릭·정션)는 따라가지 않는다. 되돌리기는 게임이 켜져 있거나 받는 중이면 거부하고, 직전 상태를 먼저 기록한다.
use crate::core::system::move_to_trash;
use crate::game::{dedup, download::sha1_file_cached, instance, library};
use crate::mods::diff::{self, ModEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

pub const DIRS: [&str; 6] = ["mods", "config", "defaultconfigs", "kubejs", "resourcepacks", "shaderpacks"];
pub const FILES: [&str; 2] = ["options.txt", "instance.json"];
const KEEP_RECENT: usize = 20; // 최근 기록 수
const KEEP_DAYS: i64 = 14; // 그보다 오래된 것은 하루 하나씩 이 날 수만큼
const MERGE_MS: i64 = 60_000; // 1분 안에 이어진 자동 기록은 하나로
const MAX_FILE: u64 = 1 << 30; // 이보다 큰 파일은 담지 않는다
const MAX_FILES: usize = 30_000;
const LINK_DIRS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
const RECORD_V: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileRec {
    pub path: String, // 인스턴스 폴더 기준, '/'로 나눔
    pub sha1: String,
    pub size: u64,
    #[serde(default)]
    pub mtime: u64, // 고친 시각(밀리초). 크기와 같이 그대로면 다음 기록 때 지문을 다시 계산하지 않는다
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    #[serde(default)]
    pub v: u32,
    pub time: i64, // 밀리초 (파일 이름과 같다)
    pub reason: String,
    #[serde(default)]
    pub auto: bool,
    pub files: Vec<FileRec>,
    #[serde(default)]
    pub mods: Vec<ModEntry>,
    // 기록하려 했지만 담지 못한 파일 (잠겨 있거나 담는 사이 바뀜). 되돌릴 때 이 파일은 건드리지 않는다. 옛 기록에는 없다(빈 목록).
    #[serde(default)]
    pub skipped: Vec<String>,
}

fn snapshots(root: &Path) -> PathBuf {
    root.join(dedup::STORE_PARENT)
}
fn records_dir(root: &Path, id: &str) -> PathBuf {
    snapshots(root).join("records").join(id)
}
fn store_path(store: &Path, sha1: &str) -> PathBuf {
    store.join(&sha1[..2]).join(sha1)
}
fn is_sha1(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// 기록에 적힌 경로가 담는 범위 안의 평범한 경로인지 (.. · 절대 경로 · 드라이브 글자 거부)
pub fn safe_rel(p: &str) -> bool {
    if p.len() > 400 || p.contains('\\') || p.contains(':') || p.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
        return false;
    }
    let path = Path::new(p);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return false;
    }
    let first = p.split('/').next().unwrap_or("");
    let parts = p.split('/').count();
    (parts == 1 && FILES.iter().any(|f| f.eq_ignore_ascii_case(first))) || (parts > 1 && DIRS.iter().any(|d| d.eq_ignore_ascii_case(first)))
}

// 하드 링크로 담아도 되는 파일 (게임이 그 자리에서 고쳐 쓰지 않는 것)
fn linkable(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    let n = rel.to_lowercase();
    parts.len() == 2 && LINK_DIRS.iter().any(|d| d.eq_ignore_ascii_case(parts[0])) && (n.ends_with(".jar") || n.ends_with(".zip") || n.ends_with(".disabled"))
}

fn is_link(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT (정션 포함)
}

fn is_temp(name: &str) -> bool {
    [".mlswap", ".mllink", ".mlbreak", ".mlrestore", ".part", ".tmp"].iter().any(|s| name.ends_with(s))
}

// 지금 인스턴스 폴더에서 담을 파일들 (rel, 실제 경로, 크기). 링크는 건너뛴다.
pub fn scan_files(dir: &Path) -> Vec<(String, PathBuf, u64, u64)> {
    let mut out = Vec::new();
    for f in FILES {
        let p = dir.join(f);
        if let Ok(m) = std::fs::symlink_metadata(&p) {
            if m.is_file() && !is_link(&m) && m.len() <= MAX_FILE {
                out.push((f.to_string(), p, m.len(), mtime_of(&m)));
            }
        }
    }
    for d in DIRS {
        walk(&dir.join(d), d, &mut out);
    }
    out.truncate(MAX_FILES);
    out
}

fn mtime_of(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf, u64, u64)>) {
    let Ok(m) = std::fs::symlink_metadata(dir) else { return };
    if !m.is_dir() || is_link(&m) || out.len() >= MAX_FILES {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<_> = rd.flatten().collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        if is_link(&m) || is_temp(&name) {
            continue;
        }
        let r = format!("{rel}/{name}");
        if m.is_dir() {
            walk(&e.path(), &r, out);
        } else if m.is_file() && m.len() <= MAX_FILE {
            out.push((r, e.path(), m.len(), mtime_of(&m)));
        }
    }
}

// store에 한 벌을 둔다. link면 먼저 하드 링크를 해 보고(linker), 안 되면 복사한다. 지문이 다르면 실패.
fn put_with(store: &Path, sha1: &str, size: u64, src: &Path, link: bool, linker: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), String> {
    let sp = store_path(store, sha1);
    let have = || std::fs::metadata(&sp).is_ok_and(|m| m.is_file() && m.len() == size);
    if have() {
        return Ok(());
    }
    // 같은 내용의 파일은 임시 파일 자리도 같다. 두 작업이 동시에 담으면 서로 지워 "못 담음"이 되므로 한 번에 하나씩 넣는다
    static PUTTING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = PUTTING.lock().unwrap_or_else(|e| e.into_inner());
    if have() {
        return Ok(()); // 기다리는 사이에 다른 작업이 담았다
    }
    std::fs::create_dir_all(sp.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = sp.with_extension("mltmp");
    let _ = std::fs::remove_file(&tmp);
    if !(link && linker(src, &tmp).is_ok()) {
        std::fs::copy(src, &tmp).map_err(|e| e.to_string())?;
    }
    if crate::game::download::sha1_file(&tmp).as_deref() != Some(sha1) {
        let _ = std::fs::remove_file(&tmp);
        return Err("파일이 바뀌는 중이에요".into());
    }
    std::fs::rename(&tmp, &sp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn put(store: &Path, f: &FileRec, src: &Path) -> Result<(), String> {
    put_with(store, &f.sha1, f.size, src, linkable(&f.path), |a, b| std::fs::hard_link(a, b))
}

// ---- 기록 읽고 쓰기 ----

pub fn list_records(root: &Path, id: &str) -> Vec<Record> {
    let Ok(rd) = std::fs::read_dir(records_dir(root, id)) else { return vec![] };
    let mut v: Vec<Record> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|e| crate::core::jsonfile::read_json::<Record>(&e.path()).ok())
        .filter(|r| r.files.iter().all(|f| safe_rel(&f.path) && is_sha1(&f.sha1)))
        .collect();
    v.sort_by(|a, b| b.time.cmp(&a.time));
    v
}

fn read_record(root: &Path, id: &str, time: i64) -> Option<Record> {
    list_records(root, id).into_iter().find(|r| r.time == time)
}

fn same_files(a: &[FileRec], b: &[FileRec]) -> bool {
    let key = |v: &[FileRec]| v.iter().map(|f| (f.path.to_lowercase(), f.sha1.clone())).collect::<HashSet<_>>();
    key(a) == key(b)
}

// 지금 상태를 파일 목록으로. 지난 기록(prev)과 크기·고친 시각이 같은 파일은 그 지문을 그대로 쓴다 (큰 모드팩은 처음 한 번만 오래 걸린다).
fn current_files(dir: &Path, prev: Option<&Record>) -> Vec<(FileRec, PathBuf)> {
    current_files_ex(dir, prev).0
}

// current_files에 더해, 지문을 읽지 못해(잠김 등) 빠진 파일의 경로도 돌려준다.
fn current_files_ex(dir: &Path, prev: Option<&Record>) -> (Vec<(FileRec, PathBuf)>, Vec<String>) {
    let known: HashMap<String, &FileRec> = prev.map(|r| r.files.iter().filter(|f| f.mtime > 0).map(|f| (f.path.to_lowercase(), f)).collect()).unwrap_or_default();
    let (mut out, mut skipped) = (vec![], vec![]);
    for (path, p, size, mtime) in scan_files(dir) {
        let sha1 = match known.get(&path.to_lowercase()) {
            Some(k) if k.size == size && k.mtime == mtime => Some(k.sha1.clone()),
            _ => sha1_file_cached(&p),
        };
        match sha1 {
            Some(sha1) => out.push((FileRec { path, sha1, size, mtime }, p)),
            None => skipped.push(path),
        }
    }
    (out, skipped)
}

pub enum Taken {
    Made(Record),
    Skipped(&'static str),
}

// 기록 하나 남기기. auto면 1분 안의 자동 기록이 있거나 마지막 기록과 같을 때 건너뛴다.
pub fn take(root: &Path, id: &str, dir: &Path, reason: &str, auto: bool, mods: Vec<ModEntry>) -> Result<Taken, String> {
    let last = list_records(root, id).into_iter().next();
    if auto && last.as_ref().is_some_and(|l| l.auto && now_ms() - l.time < MERGE_MS) {
        return Ok(Taken::Skipped("1분 안에 기록했어요"));
    }
    let (cur, mut skipped) = current_files_ex(dir, last.as_ref());
    let files: Vec<FileRec> = cur.iter().map(|c| c.0.clone()).collect();
    if last.as_ref().is_some_and(|l| same_files(&l.files, &files)) && auto {
        return Ok(Taken::Skipped("바뀐 것이 없어요"));
    }
    let store = dedup::store_dir(root);
    let storing = dedup::store_in_use(); // 기록을 다 쓸 때까지 정리가 이 파일들을 치우지 않게
    let mut kept = Vec::with_capacity(files.len());
    for (f, p) in &cur {
        // 담는 사이에 바뀐 파일은 빼 둔다 (다음 기록에 들어간다)
        if put(&store, f, p).is_ok() {
            kept.push(f.clone());
        } else {
            skipped.push(f.path.clone()); // 되돌릴 때 이 파일은 건드리지 않는다고 기록에 적어 둔다
        }
    }
    let mut time = now_ms();
    if last.as_ref().is_some_and(|l| l.time >= time) {
        time = last.as_ref().unwrap().time + 1;
    }
    let rec = Record { v: RECORD_V, time, reason: reason.chars().take(80).collect(), auto, files: kept, mods, skipped };
    let rd = records_dir(root, id);
    std::fs::create_dir_all(&rd).map_err(|e| e.to_string())?;
    crate::core::jsonfile::write_json(&rd.join(format!("{time}.json")), &rec, false)?;
    drop(storing); // prune의 정리가 기다리지 않게 먼저 놓는다
    prune(root, id, now_ms());
    Ok(Taken::Made(rec))
}

// 남길 기록 고르기: 최근 KEEP_RECENT개 + 그보다 오래된 것 중 KEEP_DAYS일 안에서 하루(현지 날짜) 하나(그날 마지막 것)
pub fn to_keep(times: &[i64], now: i64) -> HashSet<i64> {
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let mut keep: HashSet<i64> = sorted.iter().take(KEEP_RECENT).copied().collect();
    let mut days = HashSet::new();
    for &t in sorted.iter().skip(KEEP_RECENT) {
        if now - t > KEEP_DAYS * 86_400_000 {
            continue;
        }
        let day = chrono::DateTime::from_timestamp_millis(t).map(|d| d.with_timezone(&chrono::Local).date_naive());
        if days.insert(day) && !sorted.iter().take(KEEP_RECENT).any(|&k| same_day(k, t)) {
            keep.insert(t);
        }
    }
    keep
}

fn same_day(a: i64, b: i64) -> bool {
    let d = |t| chrono::DateTime::from_timestamp_millis(t).map(|d| d.with_timezone(&chrono::Local).date_naive());
    d(a) == d(b)
}

fn prune(root: &Path, id: &str, now: i64) {
    let recs = list_records(root, id);
    let keep = to_keep(&recs.iter().map(|r| r.time).collect::<Vec<_>>(), now);
    let mut removed = false;
    for r in recs.iter().filter(|r| !keep.contains(&r.time)) {
        removed |= std::fs::remove_file(records_dir(root, id).join(format!("{}.json", r.time))).is_ok();
    }
    if removed {
        dedup::clean_store(&dedup::store_dir(root), || referenced(root));
    }
}

// ---- 지운 모드 되살리기 ----
// 지우기 직전에 그 파일만 store에 넣고 snapshots/deleted/<id>/<밀리초>.json에 적어 둔다 (1분 합치기와 상관없고, 되돌리기 목록에는 안 나온다).
const KEEP_DELETED: usize = 20;

#[derive(Debug, Serialize, Deserialize)]
struct Deleted {
    files: Vec<FileRec>,
}

#[derive(Debug, Default, Serialize)]
pub struct Undone {
    pub restored: usize,
    pub conflicts: Vec<String>, // 같은 이름(켜진 것·꺼진 것)이 이미 있어 그대로 둔 파일 이름
}

fn deleted_dir(root: &Path, id: &str) -> PathBuf {
    snapshots(root).join("deleted").join(id)
}

fn read_deleted(path: &Path) -> Option<Deleted> {
    crate::core::jsonfile::read_json::<Deleted>(path).ok().filter(|d| d.files.iter().all(|f| safe_rel(&f.path) && is_sha1(&f.sha1)))
}

fn deleted_times(root: &Path, id: &str) -> Vec<i64> {
    let Ok(rd) = std::fs::read_dir(deleted_dir(root, id)) else { return vec![] };
    let mut v: Vec<i64> = rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".json")?.parse().ok()).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

fn real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

// 지울 모드 파일 이름들(mods 폴더 바로 안)을 저장해 둔다. 하나라도 못 담으면 Err (되돌리기를 약속하지 않는다).
pub fn keep_deleted(root: &Path, id: &str, dir: &Path, names: &[String]) -> Result<i64, String> {
    if !real_dir(&dir.join("mods")) {
        return Err("mods 폴더가 올바르지 않아요.".into());
    }
    let store = dedup::store_dir(root);
    let _storing = dedup::store_in_use(); // 기록을 다 쓸 때까지 정리가 이 파일들을 치우지 않게
    let mut files = vec![];
    for name in names {
        let path = format!("mods/{name}");
        let src = dir.join("mods").join(name);
        let m = std::fs::symlink_metadata(&src).map_err(|e| e.to_string())?;
        if !safe_rel(&path) || name.contains('/') || !m.is_file() || is_link(&m) || m.len() > MAX_FILE {
            return Err(format!("{name}: 저장해 둘 수 없는 파일이에요."));
        }
        let f = FileRec { sha1: crate::game::download::sha1_file(&src).ok_or(format!("{name}: 읽지 못했어요."))?, path, size: m.len(), mtime: 0 };
        put(&store, &f, &src)?;
        files.push(f);
    }
    let rd = deleted_dir(root, id);
    std::fs::create_dir_all(&rd).map_err(|e| e.to_string())?;
    let time = deleted_times(root, id).first().map_or(now_ms(), |last| now_ms().max(last + 1));
    crate::core::jsonfile::write_json(&rd.join(format!("{time}.json")), &Deleted { files }, false)?;
    for old in deleted_times(root, id).into_iter().skip(KEEP_DELETED) {
        let _ = std::fs::remove_file(rd.join(format!("{old}.json")));
    }
    Ok(time)
}

// keep_deleted로 남긴 파일만 되살린다. 다른 것은 건드리지 않고, 있는 파일은 덮어쓰지 않는다.
pub fn restore_deleted(root: &Path, id: &str, dir: &Path, time: i64) -> Result<Undone, String> {
    let rec = read_deleted(&deleted_dir(root, id).join(format!("{time}.json"))).ok_or("되돌릴 기록을 찾지 못했어요. 휴지통을 확인해 주세요.")?;
    let store = dedup::store_dir(root);
    let _storing = dedup::store_in_use();
    let mods = dir.join("mods");
    let mut list = vec![];
    for f in &rec.files {
        let name = f.path.strip_prefix("mods/").filter(|n| !n.contains('/')).ok_or("기록이 올바르지 않아요.")?;
        let sp = store_path(&store, &f.sha1);
        if crate::game::download::sha1_file(&sp).as_deref() != Some(f.sha1.as_str()) {
            return Err("저장해 둔 파일이 없어져서 되돌릴 수 없어요. 휴지통을 확인해 주세요.".into());
        }
        list.push((name, sp, f));
    }
    std::fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
    if !real_dir(&mods) {
        return Err("mods 폴더가 올바르지 않아요.".into());
    }
    let mut out = Undone::default();
    for (name, sp, f) in list {
        let target = mods.join(name);
        let other = mods.join(name.strip_suffix(".disabled").map_or_else(|| format!("{name}.disabled"), String::from));
        if let Ok(m) = std::fs::symlink_metadata(&target) {
            // 지우지 못하고 남은 것(내용이 같음)은 알릴 것이 없다
            if !(m.is_file() && crate::game::download::sha1_file(&target).as_deref() == Some(f.sha1.as_str())) {
                out.conflicts.push(name.to_string());
            }
        } else if std::fs::symlink_metadata(&other).is_ok() {
            out.conflicts.push(name.to_string());
        } else {
            place_new(&sp, &target).map_err(|e| format!("{name}: {e}"))?;
            out.restored += 1;
        }
    }
    Ok(out)
}

// 있는 파일을 절대 덮어쓰지 않고 놓는다 (하드 링크, 안 되면 새 파일로 복사)
fn place_new(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::File::options().write(true).create_new(true).open(to)?;
    std::io::copy(&mut src, &mut dst).map(|_| ()).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

// 어느 기록이든 쓰고 있는 지문 (store 정리 때 지우지 않는다)
pub fn referenced(root: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    for d in std::fs::read_dir(snapshots(root).join("records")).into_iter().flatten().flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir())) {
        for r in list_records(root, &d.file_name().to_string_lossy()) {
            out.extend(r.files.into_iter().map(|f| f.sha1));
        }
    }
    for d in std::fs::read_dir(snapshots(root).join("deleted")).into_iter().flatten().flatten() {
        let id = d.file_name().to_string_lossy().to_string();
        for time in deleted_times(root, &id) {
            out.extend(read_deleted(&deleted_dir(root, &id).join(format!("{time}.json"))).into_iter().flat_map(|d| d.files).map(|f| f.sha1));
        }
    }
    out
}

// ---- 되돌리기 ----

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub restored: usize,
    pub removed: usize,
    pub missing: Vec<String>,
    pub kept: Vec<String>, // 기록할 때 담지 못해서(잠김 등) 되돌리지 않고 지금 그대로 둔 파일
}

// rec 상태로 dir을 맞춘다. 기록에 없는 파일은 한 폴더에 모아 휴지통으로, 다른 파일은 store에서 꺼내 놓는다.
pub fn restore_files(root: &Path, dir: &Path, rec: &Record) -> Result<Restored, String> {
    if !rec.files.iter().all(|f| safe_rel(&f.path) && is_sha1(&f.sha1)) {
        return Err("기록이 올바르지 않아요.".into());
    }
    let store = dedup::store_dir(root);
    // 먼저 모든 파일이 store에 온전히 있는지 본다 (빠진 것이 있으면 아무것도 바꾸지 않는다)
    let cur: HashMap<String, FileRec> =
        current_files(dir, list_records(root, &dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).first()).into_iter().map(|(f, _)| (f.path.to_lowercase(), f)).collect();
    let mut out = Restored { kept: rec.skipped.clone(), ..Default::default() };
    for f in &rec.files {
        let same = cur.get(&f.path.to_lowercase()).is_some_and(|c| c.sha1 == f.sha1);
        let sp = store_path(&store, &f.sha1);
        if !same && crate::game::download::sha1_file(&sp).as_deref() != Some(f.sha1.as_str()) {
            out.missing.push(f.path.clone());
        }
    }
    if !out.missing.is_empty() {
        return Err(format!("저장해 둔 파일 {}개가 없어져서 되돌릴 수 없어요.", out.missing.len()));
    }
    apply_restore(root, dir, rec, &store, &cur, out).map_err(|e| format!("{e} 일부만 바뀌었을 수 있어요. 같은 기록으로 다시 되돌려 보세요. (바꾸기 전 상태는 \"되돌리기 전\" 기록에도 있어요.)"))
}

// 되돌리기의 바꾸는 부분 (중간에 실패하면 반쯤 바뀐 채 남을 수 있다: 다시 되돌리면 이어서 맞춰진다)
fn apply_restore(root: &Path, dir: &Path, rec: &Record, store: &Path, cur: &HashMap<String, FileRec>, mut out: Restored) -> Result<Restored, String> {
    // 기록에 없는 파일 → 모아서 휴지통. 단, 기록할 때 담지 못한 파일(skipped)은 "기록에 없는" 것이 아니라 "모르는" 것이니 건드리지 않는다.
    let wanted: HashSet<String> = rec.files.iter().map(|f| f.path.to_lowercase()).chain(rec.skipped.iter().map(|p| p.to_lowercase())).collect();
    let extra: Vec<&FileRec> = cur.values().filter(|c| !wanted.contains(&c.path.to_lowercase())).collect();
    if !extra.is_empty() {
        let bin = snapshots(root).join("removed").join(format!("{}", now_ms()));
        for c in &extra {
            let from = dir.join(&c.path);
            let to = bin.join(&c.path);
            let _ = std::fs::create_dir_all(to.parent().unwrap());
            if std::fs::rename(&from, &to).is_err() {
                move_to_trash(&from)?; // 다른 드라이브면 하나씩
            }
            out.removed += 1;
        }
        if bin.exists() {
            move_to_trash(&bin)?;
        }
    }
    // 기록의 파일 놓기
    for f in &rec.files {
        if cur.get(&f.path.to_lowercase()).is_some_and(|c| c.sha1 == f.sha1) {
            continue;
        }
        let target = dir.join(&f.path);
        if !target.starts_with(dir) {
            return Err("경로가 올바르지 않아요.".into());
        }
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut tmp = target.as_os_str().to_owned();
        tmp.push(".mlrestore");
        let tmp = PathBuf::from(tmp);
        let _ = std::fs::remove_file(&tmp);
        let sp = store_path(&store, &f.sha1);
        if !(linkable(&f.path) && std::fs::hard_link(&sp, &tmp).is_ok()) {
            std::fs::copy(&sp, &tmp).map_err(|e| format!("{}: {e}", f.path))?;
        }
        std::fs::rename(&tmp, &target).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", f.path)
        })?;
        out.restored += 1;
    }
    Ok(out)
}

// ---- 다른 코드가 부르는 자동 기록 ----

pub fn enabled() -> bool {
    crate::game::settings::load()["timeMachine"] != false
}

fn mods_of(id: &str, dir: &Path) -> Vec<ModEntry> {
    crate::mods::compare::mod_entries(id, &dir.join("mods"))
}

// 같은 인스턴스를 동시에 두 번 기록하지 않는다
static TAKING: std::sync::LazyLock<std::sync::Mutex<HashSet<String>>> = std::sync::LazyLock::new(Default::default);

fn take_for(id: &str, reason: &str, auto: bool) -> Result<Taken, String> {
    if !instance::safe_id(id) || instance::read(id).is_none() {
        return Err("인스턴스를 찾지 못했어요.".into());
    }
    if !TAKING.lock().unwrap().insert(id.to_string()) {
        return Err("지금 기록하는 중이에요.".into());
    }
    let dir = instance::dir_of(id);
    let r = take(&library::root(), id, &dir, reason, auto, mods_of(id, &dir));
    TAKING.lock().unwrap().remove(id);
    r
}

// 모드·팩·버전을 바꾸기 직전에 부른다. 실패해도 하던 일은 그대로 한다 (기록만 못 남긴다).
// 아직 기록이 하나도 없으면 모든 파일의 지문을 새로 계산해야 해서 큰 모드팩은 1분 넘게 걸린다 →
// 기다리지 않고 뒤에서 "처음 기록"을 만든다 (그동안 바뀐 파일이 섞일 수 있어 "바꾸기 전"이라고 적지 않는다).
pub fn auto_blocking(id: &str, reason: &str) {
    if !enabled() || !instance::safe_id(id) {
        return;
    }
    if list_records(&library::root(), id).is_empty() {
        let id = id.to_string();
        std::thread::spawn(move || {
            if let Err(e) = take_for(&id, "처음 기록", true) {
                eprintln!("타임머신 기록 실패 ({id}): {e}");
            }
        });
        return;
    }
    if let Err(e) = take_for(id, reason, true) {
        eprintln!("타임머신 기록 실패 ({id}): {e}");
    }
}

// 모드팩 업데이트처럼 "실패하면 직전 상태로 돌려야 하는" 일 전용: 기다렸다가 지금 상태를 꼭 기록한다 (뒤에서 만들지 않고, 1분 합치기·같은 기록 건너뛰기도 없다).
// Ok(Some(시각)) = 기록함, Ok(None) = 설정에서 타임머신을 꺼 둠(기록 안 함), Err = 기록하지 못함.
pub fn take_before(id: &str, reason: &str) -> Result<Option<i64>, String> {
    if !enabled() {
        return Ok(None);
    }
    match take_for(id, reason, false)? {
        Taken::Made(r) => Ok(Some(r.time)),
        Taken::Skipped(_) => Err("기록을 만들지 못했어요.".into()), // auto=false라 일어나지 않는다
    }
}

// take_before로 남긴 기록(time)으로 dir을 되돌린다. 기록 폴더 이름은 dir의 마지막 이름(인스턴스 id)과 같아야 한다.
pub fn rollback_to(root: &Path, dir: &Path, time: i64) -> Result<Restored, String> {
    let id = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let rec = read_record(root, &id, time).ok_or("업데이트 전 기록을 찾지 못했어요.")?;
    restore_files(root, dir, &rec)
}

pub async fn auto(id: &str, reason: &str) {
    let (id, reason) = (id.to_string(), reason.to_string());
    let _ = tauri::async_runtime::spawn_blocking(move || auto_blocking(&id, &reason)).await;
}

// 인스턴스를 지울 때: 그 기록을 없애고, 아무 기록도 안 쓰는 store 파일을 치운다 (뒤에서)
pub fn forget(id: &str) {
    if !instance::safe_id(id) {
        return;
    }
    let (root, id) = (library::root(), id.to_string());
    std::thread::spawn(move || {
        let records = std::fs::remove_dir_all(records_dir(&root, &id)).is_ok();
        if std::fs::remove_dir_all(deleted_dir(&root, &id)).is_ok() || records {
            dedup::clean_store(&dedup::store_dir(&root), || referenced(&root));
        }
    });
}

// ---- 화면용 ----

fn summary(r: &Record, prev: Option<&Record>) -> Value {
    let changes = prev.map(|p| diff::diff(&p.mods, &r.mods));
    json!({
        "time": r.time, "reason": r.reason, "auto": r.auto, "files": r.files.len(), "mods": r.mods.len(),
        "bytes": r.files.iter().map(|f| f.size).sum::<u64>(),
        // 바로 앞 기록과 비교한 모드 변화 (가장 오래된 기록은 없음)
        "change": changes.map(|c| json!({ "added": c.added.len(), "removed": c.removed.len(), "updated": c.updated.len() })),
    })
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

#[tauri::command]
pub async fn tm_list(id: String) -> Value {
    if !instance::safe_id(&id) {
        return fail("인스턴스를 찾지 못했어요.");
    }
    let list = tauri::async_runtime::spawn_blocking(move || list_records(&library::root(), &id)).await.unwrap_or_default();
    let items: Vec<Value> = list.iter().enumerate().map(|(i, r)| summary(r, list.get(i + 1))).collect();
    json!({ "ok": true, "list": items, "on": enabled() })
}

// 고른 기록과 바로 앞 기록 사이에 바뀐 모드를 패치노트 초안으로 (M)
#[tauri::command]
pub async fn tm_notes(id: String, time: i64) -> Value {
    if !instance::safe_id(&id) {
        return fail("인스턴스를 찾지 못했어요.");
    }
    let list = tauri::async_runtime::spawn_blocking(move || list_records(&library::root(), &id)).await.unwrap_or_default();
    let Some(i) = list.iter().position(|r| r.time == time) else { return fail("기록을 찾지 못했어요.") };
    let Some(prev) = list.get(i + 1) else { return fail("앞 기록이 없어서 비교할 수 없어요.") };
    let mut v = crate::mods::patchnotes::summary(&diff::diff(&prev.mods, &list[i].mods));
    v["ok"] = json!(true);
    v
}

#[tauri::command]
pub async fn tm_snapshot(id: String) -> Value {
    if crate::game::is_busy(&id) {
        return fail("게임이 켜져 있거나 받는 중이에요. 끝난 뒤에 기록해 주세요.");
    }
    match tauri::async_runtime::spawn_blocking(move || take_for(&id, "직접 기록", false)).await {
        Ok(Ok(Taken::Made(r))) => json!({ "ok": true, "time": r.time }),
        Ok(Ok(Taken::Skipped(why))) => json!({ "ok": true, "skipped": why }),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("기록하지 못했어요."),
    }
}

// 고른 기록으로 되돌리면 바뀌는 것 (지금 → 기록)
#[tauri::command]
pub async fn tm_preview(id: String, time: i64) -> Value {
    if !instance::safe_id(&id) {
        return fail("인스턴스를 찾지 못했어요.");
    }
    let r = tauri::async_runtime::spawn_blocking(move || {
        let root = library::root();
        let rec = read_record(&root, &id, time).ok_or("기록을 찾지 못했어요.")?;
        let dir = instance::dir_of(&id);
        let cur: BTreeMap<String, String> = current_files(&dir, list_records(&root, &id).first()).into_iter().map(|(f, _)| (f.path.to_lowercase(), f.sha1)).collect();
        let want: BTreeMap<String, String> = rec.files.iter().map(|f| (f.path.to_lowercase(), f.sha1.clone())).collect();
        let changed = want.iter().filter(|(p, s)| cur.get(*p).is_some_and(|c| c != *s)).count();
        let added = want.keys().filter(|p| !cur.contains_key(*p)).count();
        let removed = cur.keys().filter(|p| !want.contains_key(*p)).count();
        let now = mods_of(&id, &dir);
        let mods = diff::diff(&now, &rec.mods);
        let toggled = diff::toggled(&now, &rec.mods);
        Ok::<Value, String>(json!({ "ok": true, "mods": mods, "toggled": toggled, "files": { "changed": changed, "added": added, "removed": removed } }))
    })
    .await;
    match r {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => fail(e),
        Err(_) => fail("비교하지 못했어요."),
    }
}

#[tauri::command]
pub async fn tm_restore(app: tauri::AppHandle, id: String, time: i64, deleted: Option<bool>) -> Value {
    if !instance::safe_id(&id) || instance::read(&id).is_none() {
        return fail("인스턴스를 찾지 못했어요.");
    }
    // deleted: 모드 지우기 안내의 [되돌리기]. 그때 지운 파일만 되살린다
    if deleted == Some(true) {
        return undo_delete(id, time).await;
    }
    if crate::game::is_busy(&id) || crate::game::server::content::blocked(&id).is_some() {
        return fail("게임이 켜져 있거나 받는 중이라 되돌릴 수 없어요.");
    }
    let Some(_task) = crate::game::begin_task(&app) else {
        return fail("다른 작업 중이라 되돌릴 수 없어요.");
    };
    let id2 = id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let root = library::root();
        let rec = read_record(&root, &id2, time).ok_or("기록을 찾지 못했어요.")?;
        // 되돌리기를 되돌릴 수 있게 지금 상태를 먼저 남긴다
        take_for(&id2, "되돌리기 전", false)?;
        restore_files(&root, &instance::dir_of(&id2), &rec)
    })
    .await;
    crate::game::end_task(&app);
    match r {
        Ok(Ok(r)) => json!({ "ok": true, "restored": r.restored, "removed": r.removed, "kept": r.kept }),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("되돌리지 못했어요."),
    }
}

async fn undo_delete(id: String, time: i64) -> Value {
    // 지우기와 같은 검사·같은 잠금 (게임이 켜져 있거나 받는 중이면 거부)
    let _lock = match crate::game::server::content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    let r = tauri::async_runtime::spawn_blocking(move || restore_deleted(&library::root(), &id, &instance::dir_of(&id), time)).await;
    match r {
        Ok(Ok(u)) => json!({ "ok": true, "restored": u.restored, "conflicts": u.conflicts }),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("되돌리지 못했어요."),
    }
}

// 설정 › 저장 공간: 타임머신 기록이 쓰는 공간 (store 중 기록만 쓰는 파일. 인스턴스와 링크된 것은 빼고 센다)
pub fn usage(root: &Path) -> (u64, usize) {
    let refs = referenced(root);
    let store = dedup::store_dir(root);
    let bytes = refs
        .iter()
        .filter_map(|s| {
            let p = store_path(&store, s);
            let m = std::fs::metadata(&p).ok()?;
            (dedup::file_info(&p).is_some_and(|i| i.1 == 1)).then_some(m.len())
        })
        .sum();
    let count = std::fs::read_dir(snapshots(root).join("records")).map(|rd| rd.flatten().map(|d| std::fs::read_dir(d.path()).map(|f| f.count()).unwrap_or(0)).sum()).unwrap_or(0);
    (bytes, count)
}

#[tauri::command]
pub async fn tm_usage() -> Value {
    let (bytes, records) = tauri::async_runtime::spawn_blocking(|| usage(&library::root())).await.unwrap_or((0, 0));
    json!({ "ok": true, "bytes": bytes, "records": records })
}

#[tauri::command]
pub async fn tm_clear_all(app: tauri::AppHandle) -> Value {
    let Some(_task) = crate::game::begin_exclusive_task(&app) else {
        return fail("게임이 켜져 있거나 받는 중이라 지울 수 없어요.");
    };
    let r = tauri::async_runtime::spawn_blocking(|| {
        let root = library::root();
        let rd = snapshots(&root).join("records");
        if rd.exists() {
            move_to_trash(&rd)?;
        }
        let deleted = snapshots(&root).join("deleted");
        if deleted.exists() {
            move_to_trash(&deleted)?;
        }
        Ok::<usize, String>(dedup::clean_store(&dedup::store_dir(&root), || referenced(&root)))
    })
    .await;
    crate::game::end_task(&app);
    match r {
        Ok(Ok(n)) => json!({ "ok": true, "cleaned": n }),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("지우지 못했어요."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-tm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }
    fn rec(root: &Path, dir: &Path, reason: &str) -> Record {
        match take(root, "a", dir, reason, false, vec![]).unwrap() {
            Taken::Made(r) => r,
            Taken::Skipped(w) => panic!("skipped: {w}"),
        }
    }

    #[test]
    fn paths_stay_inside() {
        assert!(safe_rel("mods/jei.jar") && safe_rel("config/a/b.toml") && safe_rel("options.txt"));
        for bad in ["../x", "mods/../../x", "C:/x", "/mods/x", "saves/w/level.dat", "mods\\x.jar", "logs/latest.log", "mods", "", "config/./a"] {
            assert!(!safe_rel(bad), "{bad}");
        }
        assert!(linkable("mods/a.jar") && linkable("resourcepacks/p.zip") && !linkable("config/a.jar") && !linkable("mods/sub/a.jar") && !linkable("options.txt"));
    }

    #[test]
    fn store_keeps_one_copy_and_restore_matches() {
        let root = tmp("store");
        let dir = root.join("instances/a");
        write(&dir.join("mods/jei.jar"), &"j".repeat(5000));
        write(&dir.join("mods/old.jar"), "old");
        write(&dir.join("config/jei.toml"), "a=1");
        write(&dir.join("options.txt"), "fov:0");
        write(&dir.join("saves/w/level.dat"), "world");
        write(&dir.join("logs/latest.log"), "log");
        let r1 = rec(&root, &dir, "처음");
        assert_eq!(r1.files.len(), 4); // saves·logs는 안 담는다
                                       // 같은 내용을 가진 파일은 store에 하나
        write(&dir.join("mods/copy.jar"), &"j".repeat(5000));
        let r2 = rec(&root, &dir, "둘째");
        let store = dedup::store_dir(&root);
        let n: usize = std::fs::read_dir(&store).unwrap().flatten().map(|d| std::fs::read_dir(d.path()).unwrap().count()).sum();
        assert_eq!(n, 4); // jei=copy, old, jei.toml, options
        assert_eq!(r2.files.len(), 5);
        // jar는 하드 링크, config는 복사
        let jei_sha = r1.files.iter().find(|f| f.path == "mods/jei.jar").unwrap().sha1.clone();
        assert!(dedup::file_info(&store_path(&store, &jei_sha)).unwrap().1 >= 2);
        let cfg_sha = r1.files.iter().find(|f| f.path == "config/jei.toml").unwrap().sha1.clone();
        assert_eq!(dedup::file_info(&store_path(&store, &cfg_sha)).unwrap().1, 1);
        // 바꾸고 지우고 더한 뒤 처음으로 되돌리기
        write(&dir.join("config/jei.toml"), "a=2"); // 새 파일로 덮어씀 (std::fs::write는 같은 몸이지만 config는 복사라 기록은 안전)
        std::fs::remove_file(dir.join("mods/old.jar")).unwrap();
        write(&dir.join("mods/new.jar"), "new");
        let r = restore_files(&root, &dir, &r1).unwrap();
        assert_eq!(r.removed, 2); // copy.jar, new.jar
        for f in &r1.files {
            assert_eq!(crate::game::download::sha1_file(&dir.join(&f.path)).unwrap(), f.sha1, "{}", f.path);
        }
        assert!(!dir.join("mods/new.jar").exists() && dir.join("saves/w/level.dat").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    // A7: 잠겨서 담지 못한 모드는 기록에 "못 담음"으로 적고, 되돌릴 때 휴지통으로 보내지 않는다. 옛 기록(skipped 칸 없음)도 읽힌다.
    #[cfg(windows)]
    #[test]
    fn locked_file_is_noted_and_left_alone_on_restore() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = tmp("locked");
        let dir = root.join("instances/a");
        write(&dir.join("mods/a.jar"), "a");
        write(&dir.join("mods/b.jar"), "b");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("mods/b.jar")).unwrap(); // 다른 프로그램이 잠금
        let r1 = rec(&root, &dir, "잠긴 채");
        drop(held);
        assert_eq!(r1.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["mods/a.jar"]);
        assert_eq!(r1.skipped, vec!["mods/b.jar".to_string()]);
        // 디스크에서 다시 읽어도 skipped가 남아 있다
        assert_eq!(list_records(&root, "a")[0].skipped, vec!["mods/b.jar".to_string()]);
        // 아무것도 안 바꾸고 되돌린다: 풀린 b.jar는 기록에 없다고 지우면 안 된다
        let r = restore_files(&root, &dir, &r1).unwrap();
        assert_eq!(r.removed, 0);
        assert_eq!(r.kept, vec!["mods/b.jar".to_string()]); // 되돌리지 못했다고 알릴 파일
        assert!(dir.join("mods/b.jar").exists());
        // skipped 칸이 없는 옛 기록 모양도 읽힌다
        let old: Record = serde_json::from_str(r#"{"v":1,"time":5,"reason":"x","auto":false,"files":[]}"#).unwrap();
        assert!(old.skipped.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    // A7: 되돌리기가 중간에 실패하면 오류 글에 "다시 되돌려 보세요"가 들어간다 (아무것도 안 바꾼 실패에는 넣지 않는다)
    #[test]
    fn restore_failure_message_suggests_retry() {
        let root = tmp("retry");
        let dir = root.join("instances/a");
        write(&dir.join("mods/a.jar"), "a");
        let r1 = rec(&root, &dir, "처음");
        // 놓을 자리(mods/a.jar)가 폴더라서 이름 바꾸기가 실패한다
        std::fs::remove_file(dir.join("mods/a.jar")).unwrap();
        std::fs::create_dir_all(dir.join("mods/a.jar/x")).unwrap();
        let e = restore_files(&root, &dir, &r1).unwrap_err();
        assert!(e.contains("다시 되돌려 보세요"), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    // 업데이트 되돌리기: 기록한 뒤 바뀐 모드·설정이 그 기록 상태로 돌아가고, 새로 생긴 파일은 없어지며, 월드는 그대로다
    #[test]
    fn rollback_to_restores_snapshot() {
        let root = tmp("rollback");
        let dir = root.join("instances/a");
        write(&dir.join("mods/a-1.jar"), "old-a");
        write(&dir.join("mods/keep.jar"), "keep");
        write(&dir.join("config/a.toml"), "x=1");
        write(&dir.join("saves/w/level.dat"), "world");
        let snap = rec(&root, &dir, "모드팩 업데이트 전");
        // 업데이트가 중간에 멈춘 모습: 옛 모드는 지워지고, 새 모드는 일부만 놓이고, 설정은 덮어써짐
        std::fs::remove_file(dir.join("mods/a-1.jar")).unwrap();
        write(&dir.join("mods/a-2.jar"), "new-a");
        write(&dir.join("mods/b-2.jar"), "partial");
        write(&dir.join("config/a.toml"), "x=22"); // 크기가 달라야 지난 기록의 지문 재사용에 속지 않는다
        write(&dir.join("saves/w/level.dat"), "world2");
        rollback_to(&root, &dir, snap.time).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("mods/a-1.jar")).unwrap(), "old-a");
        assert_eq!(std::fs::read_to_string(dir.join("config/a.toml")).unwrap(), "x=1");
        assert!(!dir.join("mods/a-2.jar").exists() && !dir.join("mods/b-2.jar").exists());
        assert_eq!(std::fs::read_to_string(dir.join("saves/w/level.dat")).unwrap(), "world2");
        assert!(rollback_to(&root, &dir, 1).is_err()); // 없는 기록
        let _ = std::fs::remove_dir_all(&root);
    }

    // 지운 파일만 되살린다: 그 사이 바꾼 것은 그대로, 같은 이름(켜진 것·꺼진 것)이 있으면 덮어쓰지 않는다
    #[test]
    fn restore_deleted_brings_back_only_those_files() {
        let root = tmp("deleted");
        let dir = root.join("instances/a");
        for (p, s) in [("mods/a.jar", "a"), ("mods/b.jar.disabled", "b"), ("mods/c.jar", "c"), ("mods/d.jar", "d"), ("mods/keep.jar", "k")] {
            write(&dir.join(p), s);
        }
        let names: Vec<String> = ["a.jar", "b.jar.disabled", "c.jar", "d.jar"].map(String::from).to_vec();
        let time = keep_deleted(&root, "a", &dir, &names).unwrap();
        assert!(list_records(&root, "a").is_empty()); // 되돌리기 목록에는 안 나온다
        for n in &names[..3] {
            std::fs::remove_file(dir.join("mods").join(n)).unwrap(); // d.jar는 지우지 못하고 남은 것
        }
        // 그 사이: 다른 모드를 바꾸고 더함, c는 같은 이름이 꺼진 채 새로 들어옴
        write(&dir.join("mods/keep.jar"), "k2");
        write(&dir.join("mods/new.jar"), "new");
        write(&dir.join("mods/c.jar.disabled"), "other");
        // 정리가 곧바로 치우지 않는다
        assert_eq!(dedup::clean_store(&dedup::store_dir(&root), || referenced(&root)), 0);
        let u = restore_deleted(&root, "a", &dir, time).unwrap();
        assert_eq!((u.restored, u.conflicts), (2, vec!["c.jar".to_string()]));
        let read = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        assert_eq!((read("mods/a.jar"), read("mods/b.jar.disabled"), read("mods/keep.jar"), read("mods/new.jar")), ("a".into(), "b".into(), "k2".into(), "new".into()));
        assert!(!dir.join("mods/c.jar").exists() && !dir.join("mods/b.jar").exists());
        // 같은 이름에 다른 내용이 있으면 덮어쓰지 않고 알린다
        std::fs::remove_file(dir.join("mods/a.jar")).unwrap();
        write(&dir.join("mods/a.jar"), "mine");
        let u = restore_deleted(&root, "a", &dir, time).unwrap();
        assert_eq!((u.restored, u.conflicts), (0, vec!["a.jar".to_string(), "c.jar".to_string()]));
        assert_eq!(read("mods/a.jar"), "mine");
        assert!(restore_deleted(&root, "a", &dir, 1).is_err());
        assert!(keep_deleted(&root, "a", &dir, &["../options.txt".into()]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    // 같은 내용의 파일을 여러 작업이 동시에 담아도 모두 담긴다 (임시 파일이 같은 자리라 서로 지우고 "못 담음"이 되던 것)
    #[test]
    fn same_content_can_be_stored_at_the_same_time() {
        let root = tmp("together");
        let store = root.join("store");
        for round in 0..40 {
            let text = format!("x={round}");
            let files: Vec<PathBuf> = (0..8).map(|n| root.join(format!("{n}/a.toml"))).collect();
            files.iter().for_each(|f| write(f, &text));
            let sha = crate::game::download::sha1_file(&files[0]).unwrap();
            let gate = std::sync::Barrier::new(files.len());
            let results: Vec<_> = std::thread::scope(|s| {
                let all: Vec<_> = files
                    .iter()
                    .map(|f| {
                        s.spawn(|| {
                            gate.wait();
                            put_with(&store, &sha, text.len() as u64, f, false, |_, _| unreachable!())
                        })
                    })
                    .collect();
                all.into_iter().map(|t| t.join().unwrap()).collect()
            });
            assert!(results.iter().all(Result::is_ok), "{round}번째: {results:?}");
            assert_eq!(std::fs::read_to_string(store_path(&store, &sha)).unwrap(), text);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copy_when_link_fails() {
        let root = tmp("copy");
        let src = root.join("a.jar");
        write(&src, "data");
        let sha = crate::game::download::sha1_file(&src).unwrap();
        let store = root.join("store");
        put_with(&store, &sha, 4, &src, true, |_, _| Err(std::io::Error::other("다른 드라이브"))).unwrap();
        let sp = store_path(&store, &sha);
        assert_eq!(std::fs::read_to_string(&sp).unwrap(), "data");
        assert_eq!(dedup::file_info(&src).unwrap().1, 1); // 원본은 링크되지 않았다
                                                          // 지문이 다르면 넣지 않는다
        assert!(put_with(&store, &"0".repeat(40), 4, &src, false, |a, b| std::fs::hard_link(a, b)).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skips_links() {
        let root = tmp("links");
        let dir = root.join("inst");
        let outside = root.join("outside");
        write(&outside.join("secret.txt"), "x");
        write(&dir.join("config/a.toml"), "a");
        // 정션(관리자 권한 없이 됨)
        let st = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(dir.join("config/linked")).arg(&outside).output();
        if st.is_ok_and(|o| o.status.success()) {
            let files = scan_files(&dir);
            assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), vec!["config/a.toml"]);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn auto_merges_and_skips_same() {
        let root = tmp("auto");
        let dir = root.join("instances/a");
        write(&dir.join("mods/a.jar"), "a");
        assert!(matches!(take(&root, "a", &dir, "x", true, vec![]).unwrap(), Taken::Made(_)));
        write(&dir.join("mods/b.jar"), "b");
        assert!(matches!(take(&root, "a", &dir, "x", true, vec![]).unwrap(), Taken::Skipped(_))); // 1분 안
        let _ = rec(&root, &dir, "직접");
        // 직접 기록 뒤 자동 기록: 바뀐 것이 없으면 건너뜀
        assert!(matches!(take(&root, "a", &dir, "x", true, vec![]).unwrap(), Taken::Skipped("바뀐 것이 없어요")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keep_rules() {
        let day = 86_400_000i64;
        let now = 100 * day;
        // 최근 30개(1분 간격) → 20개만
        let recent: Vec<i64> = (0..30).map(|i| now - i * 60_000).collect();
        assert_eq!(to_keep(&recent, now).len(), 20);
        // 오래된 것은 하루 하나, 2주 넘으면 버림
        let mut v: Vec<i64> = (0..20).map(|i| now - i).collect();
        for d in 1..=20 {
            v.push(now - d * day - 1000);
            v.push(now - d * day - 2000);
        }
        let k = to_keep(&v, now);
        assert_eq!(k.len(), 20 + 13); // 14일째(14일 + 1초 전)는 2주를 넘는다
        assert!(k.contains(&(now - day - 1000)) && !k.contains(&(now - day - 2000)));
        assert!(!k.contains(&(now - 15 * day - 1000)));
    }

    #[test]
    fn restore_refuses_bad_record_and_missing_store() {
        let root = tmp("bad");
        let dir = root.join("instances/a");
        write(&dir.join("mods/a.jar"), "a");
        let bad =
            Record { v: 1, time: 1, reason: String::new(), auto: false, files: vec![FileRec { path: "../evil.txt".into(), sha1: "0".repeat(40), size: 1, mtime: 0 }], mods: vec![], skipped: vec![] };
        assert!(restore_files(&root, &dir, &bad).is_err());
        let missing = Record { files: vec![FileRec { path: "mods/z.jar".into(), sha1: "1".repeat(40), size: 1, mtime: 0 }], ..bad };
        assert!(restore_files(&root, &dir, &missing).is_err());
        assert!(dir.join("mods/a.jar").exists()); // 하나라도 없으면 아무것도 바꾸지 않는다
        let _ = std::fs::remove_dir_all(&root);
    }
}

// 실제 인스턴스를 읽기만 해서 담을 파일 수·지문 계산 시간을 본다 (아무것도 쓰지 않는다)
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_timemachine_scan() {
        let root = std::env::var("MLW_GAME_ROOT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        for i in instance::list() {
            let t = std::time::Instant::now();
            let files = current_files(&instance::dir_of(&i.id), None);
            let first = t.elapsed();
            let t = std::time::Instant::now();
            // 다음 기록: 지난 기록의 크기·시각으로 지문을 다시 쓴다 (런처를 다시 켠 뒤와 같은 조건)
            let prev = Record { v: 1, time: 0, reason: String::new(), auto: true, files: files.iter().map(|f| f.0.clone()).collect(), mods: vec![], skipped: vec![] };
            let again = current_files(&instance::dir_of(&i.id), Some(&prev));
            assert!(again.iter().zip(&files).all(|(a, b)| a.0 == b.0));
            let bytes: u64 = files.iter().map(|f| f.0.size).sum();
            let jars = files.iter().filter(|f| linkable(&f.0.path)).count();
            assert_eq!(files.len(), again.len());
            assert!(files.iter().all(|f| safe_rel(&f.0.path)));
            println!("{}: 파일 {} (링크 가능 {jars}) · {} MB · 처음 {:.1}초 · 다시 {:.2}초", i.name, files.len(), bytes / 1_048_576, first.as_secs_f32(), t.elapsed().as_secs_f32());
        }
    }
}
