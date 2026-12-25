// 같은 파일 한 번만 저장 (R): 여러 인스턴스에 똑같은 모드·팩 파일이 있으면 디스크에 한 벌만 두고 나머지는 하드 링크로 잇는다.
// 한 벌은 <게임 폴더>/snapshots/store/<sha1 앞 2자>/<sha1>에 둔다 (나중에 타임머신(L)도 같은 곳을 쓴다).
// 대상은 인스턴스의 mods·resourcepacks·shaderpacks 바로 안의 .jar·.zip·.disabled 파일뿐이다.
// config·saves·options.txt처럼 게임이 고쳐 쓰는 파일은 하지 않는다 (하드 링크면 다른 인스턴스 것까지 같이 바뀐다).
// 런처가 이 폴더의 파일 내용을 덮어쓸 때는 먼저 break_link로 링크를 끊는다 (이름 바꾸기·휴지통은 그 자리만 바뀌어 괜찮다).
use crate::game::download::{sha1_file, sha1_file_until};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};
use tauri::AppHandle;

pub const SUBDIRS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
pub const STORE_PARENT: &str = "snapshots"; // 게임 폴더 옮기기도 이 폴더를 같이 옮긴다
const SWAP: &str = ".mlswap"; // 바꾸는 동안 원래 파일을 잠깐 두는 이름
const STORE_TEMP: &str = ".mltmp"; // store에 넣는 동안의 임시 이름
const LINK_TEMP: &str = ".mllink"; // store에서 꺼내 잇는 동안의 임시 이름
const MIN_BYTES: u64 = 4096; // 이보다 작은 파일은 합쳐도 아끼는 게 거의 없다
const CACHE_FILE: &str = "dedup-cache.json";
const CACHE_V: u32 = 1;

pub fn store_dir(root: &Path) -> PathBuf {
    root.join(STORE_PARENT).join("store")
}

fn store_path(store: &Path, sha1: &str) -> PathBuf {
    store.join(&sha1[..2]).join(sha1)
}

fn is_sha1(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_target(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".jar") || n.ends_with(".zip") || n.ends_with(".disabled")
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

// 임시 이름은 쓸 때마다 다르다: 같은 파일을 동시에 다루는 두 일이 서로의 임시 파일을 지우지 않게
fn unique_temp(p: &Path, suffix: &str) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    with_suffix(p, &format!(".{}-{}{suffix}", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

// 파일의 실제 몸(볼륨 번호 + 파일 번호). 하드 링크끼리는 같다.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FileId {
    vol: u32,
    index: u64,
}

// (몸, 링크 수). 열 수 없으면 None.
pub fn file_info(path: &Path) -> Option<(FileId, u32)> {
    handle_info(&std::fs::File::open(path).ok()?)
}

// 이미 연 파일의 (몸, 링크 수).
pub fn handle_info(f: &std::fs::File) -> Option<(FileId, u32)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut info) } == 0 {
        return None;
    }
    Some((FileId { vol: info.dwVolumeSerialNumber, index: ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64 }, info.nNumberOfLinks))
}

fn link_error(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(17) => "다른 드라이브에 있어서 합칠 수 없어요".into(),                  // ERROR_NOT_SAME_DEVICE
        Some(1) | Some(50) => "이 드라이브(FAT32·exFAT 등)는 합칠 수 없어요".into(), // 하드 링크를 지원하지 않는 파일 시스템
        Some(1142) => "같은 파일이 너무 많이 이어져 있어요".into(),                  // ERROR_TOO_MANY_LINKS (NTFS는 1023개까지)
        Some(32) | Some(5) => "게임이나 다른 프로그램이 쓰고 있어요".into(),
        _ => e.to_string(),
    }
}

// ---- 훑기 ----

#[derive(Clone, Debug)]
struct Item {
    path: PathBuf,
    size: u64,
    mtime: u64,
}

fn collect(instances: &[PathBuf]) -> Vec<Item> {
    let mut out = vec![];
    for inst in instances {
        for sub in SUBDIRS {
            let Ok(rd) = std::fs::read_dir(inst.join(sub)) else { continue };
            for e in rd.flatten() {
                // 링크(심볼릭)·폴더는 건너뛴다. 하드 링크는 보통 파일이다.
                if !e.file_type().is_ok_and(|t| t.is_file()) || !is_target(&e.file_name().to_string_lossy()) {
                    continue;
                }
                let Ok(m) = e.metadata() else { continue };
                if m.len() < MIN_BYTES {
                    continue;
                }
                let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
                out.push(Item { path: e.path(), size: m.len(), mtime });
            }
        }
    }
    out
}

// 경로 → (크기, 고친 시각, sha1). 크기·시각이 그대로면 다시 계산하지 않는다.
#[derive(Serialize, Deserialize, Default)]
struct Cache {
    v: u32,
    files: HashMap<String, (u64, u64, String)>,
}

fn load_cache(file: &Path) -> Cache {
    crate::core::jsonfile::read_json::<Cache>(file).ok().filter(|c| c.v == CACHE_V).unwrap_or_default()
}

// 크기가 같은 파일이 둘 이상인 것만 지문을 계산한다. 결과는 items와 같은 순서.
fn hashes(items: &[Item], cache: &mut Cache) -> Vec<Option<String>> {
    let mut by_size: HashMap<u64, usize> = HashMap::new();
    for it in items {
        *by_size.entry(it.size).or_default() += 1;
    }
    let old = std::mem::take(&mut cache.files);
    let got = crate::core::system::par_map(items, |it| {
        if by_size[&it.size] < 2 {
            return None;
        }
        let key = it.path.to_string_lossy().to_string();
        match old.get(&key) {
            Some((s, t, h)) if *s == it.size && *t == it.mtime => Some(h.clone()),
            _ => sha1_file(&it.path),
        }
    });
    cache.v = CACHE_V;
    for (it, h) in items.iter().zip(&got) {
        if let Some(h) = h {
            cache.files.insert(it.path.to_string_lossy().to_string(), (it.size, it.mtime, h.clone()));
        }
    }
    got
}

struct Group {
    sha1: String,
    size: u64,
    items: Vec<Item>,
}

// 같은 지문 묶음 (파일 둘 이상). 큰 것부터.
fn groups(items: Vec<Item>, hashes: Vec<Option<String>>) -> Vec<Group> {
    let mut map: HashMap<String, Group> = HashMap::new();
    for (it, h) in items.into_iter().zip(hashes) {
        let Some(h) = h.map(|h| h.to_lowercase()).filter(|h| is_sha1(h)) else { continue };
        map.entry(h.clone()).or_insert_with(|| Group { sha1: h, size: it.size, items: vec![] }).items.push(it);
    }
    let mut out: Vec<Group> = map.into_values().filter(|g| g.items.len() >= 2).collect();
    out.sort_by(|a, b| b.size.cmp(&a.size).then(a.sha1.cmp(&b.sha1)));
    out
}

// 묶음에서 실제로 아낄 수 있는 바이트: 서로 다른 몸이 d개면 (d-1)벌. 몸을 모르는 파일은 따로 센다.
fn group_saving(g: &Group) -> (u64, usize) {
    let mut ids = std::collections::HashSet::new();
    let mut unknown = 0usize;
    for it in &g.items {
        match file_info(&it.path) {
            Some((id, _)) => {
                ids.insert(id);
            }
            None => unknown += 1,
        }
    }
    let bodies = ids.len() + unknown;
    (g.size * bodies.saturating_sub(1) as u64, bodies.saturating_sub(1))
}

// 이미 하드 링크로 아끼고 있는 바이트 (용량 보기에서 뺀다). 인스턴스 안끼리만 센다.
pub fn shared_bytes(instances: &[PathBuf]) -> u64 {
    let items: Vec<Item> = collect(instances);
    let infos = crate::core::system::par_map(&items, |it| file_info(&it.path).filter(|i| i.1 > 1).map(|i| (i.0, it.size)));
    let mut seen: HashMap<FileId, (u64, u64)> = HashMap::new();
    for (id, size) in infos.into_iter().flatten() {
        let e = seen.entry(id).or_insert((size, 0));
        e.1 += 1;
    }
    seen.values().map(|(size, n)| size * n.saturating_sub(1)).sum()
}

#[derive(Debug, Default, PartialEq)]
pub struct Scan {
    pub groups: usize,
    pub files: usize,
    pub bytes: u64,
}

pub fn scan(instances: &[PathBuf], cache_file: &Path) -> Scan {
    let items = collect(instances);
    let mut cache = load_cache(cache_file);
    let hs = hashes(&items, &mut cache);
    let _ = crate::core::jsonfile::write_json(cache_file, &cache, false);
    let mut s = Scan::default();
    for g in groups(items, hs) {
        let (bytes, files) = group_saving(&g);
        if bytes > 0 {
            s.groups += 1;
            s.files += files;
            s.bytes += bytes;
        }
    }
    s
}

// ---- 합치기 ----

// 지난번에 하다 만 바꾸기를 되돌린다: 원래 자리가 비었으면 .mlswap을 되돌려 놓고,
// 링크가 이미 만들어졌으면(내용이 같으면) .mlswap만 지운다. 꺼져서 남은 .mllink(store의 링크일 뿐이다)도 지운다.
// 받는 중이 아닐 때만 부른다 (런처를 켤 때, 다른 일을 막은 정리).
fn recover(instances: &[PathBuf]) {
    for inst in instances {
        for sub in SUBDIRS {
            let Ok(rd) = std::fs::read_dir(inst.join(sub)) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.ends_with(LINK_TEMP) {
                    let _ = std::fs::remove_file(e.path());
                    continue;
                }
                let Some(orig) = name.strip_suffix(SWAP) else { continue };
                let (swap, orig) = (e.path(), inst.join(sub).join(orig));
                if !orig.exists() {
                    let _ = std::fs::rename(&swap, &orig);
                } else if sha1_file(&orig).is_some_and(|a| sha1_file(&swap).is_some_and(|b| a == b)) {
                    let _ = std::fs::remove_file(&swap);
                }
            }
        }
    }
}

// 런처를 켤 때: 합치다가 꺼져서 .mlswap 이름으로 남은 파일을 되돌린다 (안 그러면 그 모드 없이 게임이 켜진다)
pub fn recover_all() {
    recover(&instance_dirs());
}

fn is_good(sp: &Path, sha1: &str, size: u64) -> bool {
    std::fs::metadata(sp).is_ok_and(|m| m.is_file() && m.len() == size) && sha1_file(sp).as_deref() == Some(sha1)
}

// store의 sp 자리에 한 벌을 놓는다. make가 임시 이름으로 만들고, 지문이 맞을 때만 제 이름으로 바꾼다.
// 동시에 다른 일이 같은 파일을 먼저 놓아 이름을 못 바꿨으면, 놓인 것이 멀쩡한지 보고 성공으로 친다.
// 부르는 쪽이 store_in_use를 쥐고 있어야 한다 (정리가 임시 파일을 치우지 않게).
pub fn store_put(sp: &Path, sha1: &str, size: u64, make: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    std::fs::create_dir_all(sp.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = unique_temp(sp, STORE_TEMP);
    let r = make(&tmp).and_then(|_| {
        if sha1_file(&tmp).as_deref() != Some(sha1) {
            return Err("파일이 바뀌는 중이에요".into());
        }
        std::fs::rename(&tmp, sp).or_else(|e| if is_good(sp, sha1, size) { Ok(()) } else { Err(e.to_string()) })
    });
    let _ = std::fs::remove_file(&tmp); // 이름을 바꿨으면 이미 없다
    r
}

// store에 한 벌을 둔다 (없으면 src를 하드 링크로). 지문이 맞는지 확인한다.
fn ensure_store(store: &Path, sha1: &str, size: u64, src: &Path) -> Result<(PathBuf, FileId), String> {
    let _storing = store_in_use();
    let sp = store_path(store, sha1);
    if sp.is_file() {
        if is_good(&sp, sha1, size) {
            return file_info(&sp).map(|i| (sp, i.0)).ok_or_else(|| "저장해 둔 파일을 읽지 못했어요".to_string());
        }
        crate::core::system::move_to_trash(&sp)?; // 망가진 한 벌은 휴지통으로 보내고 새로 둔다
    }
    store_put(&sp, sha1, size, |tmp| std::fs::hard_link(src, tmp).map_err(|e| link_error(&e)))?;
    file_info(&sp).map(|i| (sp, i.0)).ok_or_else(|| "저장해 둔 파일을 읽지 못했어요".to_string())
}

// target 자리를 store 한 벌의 하드 링크로 바꾼다. 바꿨으면 true, 이미 같은 몸이면 false.
// 순서: 원래 파일을 .mlswap으로 → 링크 만들기 → 같은 몸인지 확인 → .mlswap 지우기. 중간에 실패하면 .mlswap을 되돌린다.
fn link_one(sp: &Path, sp_id: FileId, it: &Item) -> Result<bool, String> {
    let target = &it.path;
    if file_info(target).map(|i| i.0) == Some(sp_id) {
        return Ok(false);
    }
    // 훑은 뒤에 바뀐 파일은 건드리지 않는다
    let m = std::fs::metadata(target).map_err(|e| e.to_string())?;
    let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
    if m.len() != it.size || mtime != it.mtime {
        return Err("파일이 바뀌어서 건너뛰었어요".into());
    }
    let swap = with_suffix(target, SWAP);
    if swap.exists() {
        return Err("전에 하다 만 파일이 남아 있어요".into());
    }
    std::fs::rename(target, &swap).map_err(|e| link_error(&e))?;
    match std::fs::hard_link(sp, target) {
        Ok(()) if file_info(target).map(|i| i.0) == Some(sp_id) => {
            // 내용이 같은 파일(store에 한 벌이 있다)이라 영구 삭제해도 잃는 것이 없다
            let _ = std::fs::remove_file(&swap);
            Ok(true)
        }
        Ok(()) => {
            let _ = std::fs::remove_file(target);
            std::fs::rename(&swap, target).map_err(|e| format!("되돌리지 못했어요 ({e}) — {}", swap.display()))?;
            Err("링크를 확인하지 못했어요".into())
        }
        Err(e) => {
            std::fs::rename(&swap, target).map_err(|e| format!("되돌리지 못했어요 ({e}) — {}", swap.display()))?;
            Err(link_error(&e))
        }
    }
}

// 타임머신이 store에 넣은 파일은 기록을 다 쓰기 전까지 "아무도 안 쓰는" 것처럼 보인다.
// 그래서 넣는 동안(store_in_use를 쥔 동안)에는 정리(clean_store)가 기다린다.
static STORE_LOCK: RwLock<()> = RwLock::new(());

pub fn store_in_use() -> RwLockReadGuard<'static, ()> {
    STORE_LOCK.read().unwrap_or_else(PoisonError::into_inner)
}

// 어느 인스턴스도 쓰지 않는(링크 수 1) store 파일을 휴지통으로 보낸다. 보낸 수.
// keep: 타임머신(L) 기록이 쓰는 지문 — 인스턴스가 안 써도 남긴다. 넣는 중인 것이 끝난 뒤에 알아내도록 함수로 받는다.
// 넣는 일이 하나도 없는 때라서, 남아 있는 임시 파일(.mltmp)은 넣다가 꺼져서 버려진 것이다: 같이 지운다 (세지 않는다).
pub fn clean_store(store: &Path, keep: impl FnOnce() -> HashSet<String>) -> usize {
    let _only = STORE_LOCK.write().unwrap_or_else(PoisonError::into_inner);
    let keep = keep();
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(store) else { return 0 };
    for d in rd.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir())) {
        let Ok(files) = std::fs::read_dir(d.path()) else { continue };
        for f in files.flatten() {
            let p = f.path();
            let name = f.file_name().to_string_lossy().to_string();
            if name.ends_with(STORE_TEMP) {
                let _ = std::fs::remove_file(&p);
                continue;
            }
            if !is_sha1(&name) || keep.contains(&name) || !f.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            if file_info(&p).is_some_and(|i| i.1 == 1) && crate::core::system::move_to_trash(&p).is_ok() {
                n += 1;
            }
        }
        let _ = std::fs::remove_dir(d.path()); // 비었으면 폴더도 없앤다 (안 비었으면 실패하고 그대로)
    }
    n
}

#[derive(Debug, Default)]
pub struct Report {
    pub linked: usize,
    pub saved: u64,
    pub skipped: Vec<String>,
    pub cleaned: usize,
}

pub fn run(store: &Path, instances: &[PathBuf], cache_file: &Path) -> Report {
    recover(instances);
    let items = collect(instances);
    let mut cache = load_cache(cache_file);
    let hs = hashes(&items, &mut cache);
    let _ = crate::core::jsonfile::write_json(cache_file, &cache, false);
    let mut r = Report::default();
    for g in groups(items, hs) {
        let name = |it: &Item| it.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (sp, id) = match ensure_store(store, &g.sha1, g.size, &g.items[0].path) {
            Ok(x) => x,
            Err(e) => {
                r.skipped.push(format!("{}: {e}", name(&g.items[0])));
                continue;
            }
        };
        for it in &g.items {
            match link_one(&sp, id, it) {
                Ok(true) => {
                    r.linked += 1;
                    r.saved += g.size;
                }
                Ok(false) => {}
                Err(e) => r.skipped.push(format!("{}: {e}", name(it))),
            }
        }
    }
    r.cleaned = clean_store(store, || crate::game::timemachine::referenced(store.parent().and_then(Path::parent).unwrap_or(store)));
    r
}

// ---- 다른 코드가 쓰는 것 ----

// 파일 내용을 덮어쓰기 전에 부른다: 다른 곳과 이어진 하드 링크면 이 자리만 따로 복사본으로 바꾼다.
pub fn break_link(path: &Path) -> Result<(), String> {
    if !file_info(path).is_some_and(|i| i.1 > 1) {
        return Ok(());
    }
    let tmp = with_suffix(path, ".mlbreak");
    std::fs::copy(path, &tmp).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

// 인스턴스의 mods·resourcepacks·shaderpacks 바로 안 파일인지
fn is_instance_content(path: &Path, instances_dir: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(instances_dir) else { return false };
    let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    parts.len() == 3 && SUBDIRS.iter().any(|s| s.eq_ignore_ascii_case(&parts[1])) && is_target(&parts[2])
}

// 받기 전에: store에 같은 지문의 파일이 있으면 받지 않고 링크한다 (설정 "새로 받는 파일도 합치기"). 링크했으면 true.
// stop이 참이 되면(받기 취소) 아무것도 놓지 않고 바로 그만둔다.
pub fn link_from_store(target: &Path, sha1: &str, stop: &dyn Fn() -> bool) -> bool {
    let sha1 = sha1.to_lowercase();
    let root = crate::game::library::root();
    if !is_sha1(&sha1) || !is_instance_content(target, &root.join("instances")) || !crate::game::settings::dedup_new() {
        return false;
    }
    link_into(&store_dir(&root), &sha1, target, stop)
}

fn link_into(store: &Path, sha1: &str, target: &Path, stop: &dyn Fn() -> bool) -> bool {
    let sp = store_path(store, sha1);
    if stop() || !sp.is_file() || sha1_file_until(&sp, stop).as_deref() != Some(sha1) || stop() {
        return false;
    }
    let tmp = unique_temp(target, LINK_TEMP);
    if std::fs::hard_link(&sp, &tmp).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

// ---- 명령 ----

fn instance_dirs() -> Vec<PathBuf> {
    crate::game::instance::list().into_iter().map(|i| crate::game::instance::dir_of(&i.id)).collect()
}

fn cache_file() -> PathBuf {
    crate::core::paths::user_data().join(CACHE_FILE)
}

#[tauri::command]
pub async fn dedup_scan() -> Value {
    let (dirs, cache) = (instance_dirs(), cache_file());
    match tauri::async_runtime::spawn_blocking(move || (scan(&dirs, &cache), shared_bytes(&dirs))).await {
        Ok((s, shared)) => json!({ "ok": true, "groups": s.groups, "files": s.files, "bytes": s.bytes, "shared": shared }),
        Err(_) => json!({ "ok": false, "error": "같은 파일을 찾지 못했어요." }),
    }
}

#[tauri::command]
pub async fn dedup_run(app: AppHandle) -> Value {
    let Some(_control) = crate::game::begin_exclusive_task(&app) else {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이라 정리할 수 없어요." });
    };
    let (store, dirs, cache) = (store_dir(&crate::game::library::root()), instance_dirs(), cache_file());
    let r = tauri::async_runtime::spawn_blocking(move || run(&store, &dirs, &cache)).await;
    crate::game::end_task(&app);
    match r {
        Ok(r) => json!({ "ok": true, "linked": r.linked, "saved": r.saved, "skipped": r.skipped.iter().take(20).collect::<Vec<_>>(), "skippedCount": r.skipped.len(), "cleaned": r.cleaned }),
        Err(_) => json!({ "ok": false, "error": "정리하지 못했어요." }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-dedup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(p: &Path, body: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    fn body(c: u8) -> Vec<u8> {
        vec![c; 10_000]
    }

    #[test]
    fn three_same_files_become_one() {
        let d = tmp("three");
        let insts: Vec<PathBuf> = ["a", "b", "c"].iter().map(|n| d.join("instances").join(n)).collect();
        for i in &insts {
            put(&i.join("mods/jei.jar"), &body(1));
        }
        put(&insts[0].join("mods/same-size-other.jar"), &body(2)); // 크기만 같고 내용이 다르다
        put(&insts[1].join("resourcepacks/pack.zip"), &body(3));
        put(&insts[2].join("resourcepacks/pack.zip"), &body(3));
        put(&insts[0].join("config/x.jar"), &body(1)); // config는 하지 않는다
        put(&insts[0].join("mods/tiny.jar"), b"x");
        put(&insts[1].join("mods/tiny.jar"), b"x"); // 너무 작은 파일은 하지 않는다
        let (store, cache) = (store_dir(&d), d.join("cache.json"));

        let s = scan(&insts, &cache);
        assert_eq!(s, Scan { groups: 2, files: 3, bytes: 30_000 });

        let r = run(&store, &insts, &cache);
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!((r.linked, r.saved), (3, 30_000)); // 첫 파일이 store의 한 벌이 되고, 나머지 jei 2 + pack 1이 그 링크로
        let jei = store_path(&store, &sha1_file(&insts[0].join("mods/jei.jar")).unwrap());
        assert_eq!(file_info(&jei).unwrap().1, 4); // store + 인스턴스 3
        for i in &insts {
            assert_eq!(std::fs::read(i.join("mods/jei.jar")).unwrap(), body(1));
            assert!(!i.join("mods/jei.jar.mlswap").exists());
        }
        assert_eq!(std::fs::read(insts[0].join("mods/same-size-other.jar")).unwrap(), body(2));
        assert_eq!(file_info(&insts[0].join("mods/same-size-other.jar")).unwrap().1, 1);
        assert_eq!(file_info(&insts[0].join("config/x.jar")).unwrap().1, 1);
        assert_eq!(shared_bytes(&insts), 30_000);
        assert_eq!(scan(&insts, &cache).bytes, 0); // 다시 훑으면 아낄 것이 없다

        // 링크 하나를 지워도 다른 인스턴스 파일은 그대로
        std::fs::remove_file(insts[0].join("mods/jei.jar")).unwrap();
        assert_eq!(std::fs::read(insts[1].join("mods/jei.jar")).unwrap(), body(1));

        // 덮어쓰기 전에 링크를 끊으면 다른 곳은 바뀌지 않는다
        let b = insts[1].join("mods/jei.jar");
        break_link(&b).unwrap();
        std::fs::write(&b, body(9)).unwrap();
        assert_eq!(std::fs::read(insts[2].join("mods/jei.jar")).unwrap(), body(1));
        assert_eq!(std::fs::read(&jei).unwrap(), body(1));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn recover_puts_back_half_done_swap() {
        let d = tmp("recover");
        let i = d.join("instances/a");
        put(&i.join("mods/a.jar.mlswap"), &body(1)); // 원래 자리가 비어 있다 → 되돌린다
        put(&i.join("mods/b.jar"), &body(2));
        put(&i.join("mods/b.jar.mlswap"), &body(2)); // 링크까지 만들어졌다 → swap만 지운다
        put(&i.join("mods/c.jar"), &body(3));
        put(&i.join("mods/c.jar.mlswap"), &body(4)); // 내용이 다르다 → 그대로 둔다
        recover(std::slice::from_ref(&i));
        assert_eq!(std::fs::read(i.join("mods/a.jar")).unwrap(), body(1));
        assert!(!i.join("mods/a.jar.mlswap").exists() && !i.join("mods/b.jar.mlswap").exists());
        assert!(i.join("mods/c.jar.mlswap").exists());
        // 잇다가 꺼져서 남은 임시 이름도 치운다
        put(&i.join("mods/d.jar.77-0.mllink"), &body(5));
        recover(std::slice::from_ref(&i));
        assert!(!i.join("mods/d.jar.77-0.mllink").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn link_one_refuses_changed_file_and_store_cleans_orphans() {
        let d = tmp("changed");
        let i = d.join("instances/a");
        put(&i.join("mods/a.jar"), &body(1));
        let store = store_dir(&d);
        let sha = sha1_file(&i.join("mods/a.jar")).unwrap();
        let src = d.join("src.jar");
        put(&src, &body(1));
        let (sp, id) = ensure_store(&store, &sha, 10_000, &src).unwrap();
        let it = Item { path: i.join("mods/a.jar"), size: 10_000, mtime: 1 }; // 훑을 때와 시각이 다르다
        assert!(link_one(&sp, id, &it).unwrap_err().contains("바뀌어서"));
        assert_eq!(file_info(&i.join("mods/a.jar")).unwrap().1, 1);
        // store 한 벌만 남으면(링크 수 1) 정리 때 치운다. src도 링크라 지금은 2다.
        assert_eq!(clean_store(&store, Default::default), 0);
        assert!(sp.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 넣다가 꺼져서 남은 임시 파일은 정리가 치운다. 넣는 중(store_in_use)이면 정리가 기다리므로 쓰는 중인 것은 안 치운다.
    #[test]
    fn clean_removes_stray_temps() {
        let d = tmp("stray");
        let store = store_dir(&d);
        let sha = "b".repeat(40);
        let (old, new) = (with_suffix(&store_path(&store, &sha), ".mltmp"), unique_temp(&store_path(&store, &sha), STORE_TEMP));
        put(&old, b"x");
        put(&new, b"x");
        put(&store_path(&store, &sha), b"kept");
        assert_eq!(clean_store(&store, || [sha.clone()].into()), 0);
        assert!(!old.exists() && !new.exists() && store_path(&store, &sha).exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 같은 파일을 여럿이 동시에 넣어도 모두 성공하고 임시 파일이 남지 않는다. 먼저 놓인 것을 못 바꿔도, 그것이 멀쩡하면 성공이다.
    #[test]
    fn many_puts_of_one_file_all_succeed() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tmp("race");
        let src = d.join("src");
        put(&src, &body(6));
        let sha = sha1_file(&src).unwrap();
        let sp = store_path(&store_dir(&d), &sha);
        let copy = |tmp: &Path| std::fs::copy(&src, tmp).map(|_| ()).map_err(|e| e.to_string());
        for _ in 0..20 {
            let _ = std::fs::remove_file(&sp);
            std::thread::scope(|s| {
                let all: Vec<_> = (0..8).map(|_| s.spawn(|| store_put(&sp, &sha, 10_000, copy))).collect();
                for t in all {
                    t.join().unwrap().unwrap();
                }
            });
            assert_eq!(std::fs::read_dir(sp.parent().unwrap()).unwrap().count(), 1);
        }
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&sp).unwrap(); // 읽기만 허락: 바꿔 끼우지 못한다
        store_put(&sp, &sha, 10_000, copy).unwrap();
        drop(held);
        // 놓여 있는 것이 다른 내용이면 성공으로 치지 않는다
        std::fs::write(&sp, body(7)).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&sp).unwrap();
        assert!(store_put(&sp, &sha, 10_000, copy).is_err());
        drop(held);
        // 원본과 이미 이어진 한 벌 위에 다시 이어도 괜찮다
        std::fs::remove_file(&sp).unwrap();
        for _ in 0..2 {
            store_put(&sp, &sha, 10_000, |tmp| std::fs::hard_link(&src, tmp).map_err(|e| e.to_string())).unwrap();
            assert_eq!(std::fs::read_dir(sp.parent().unwrap()).unwrap().count(), 1);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn clean_waits_until_stored_files_are_recorded() {
        let d = tmp("wait");
        let store = store_dir(&d);
        let sha = "a".repeat(40);
        let record = d.join("record");
        let storing = store_in_use();
        put(&store_path(&store, &sha), &body(7)); // 넣었지만 아직 기록 전 (링크 수 1)
        let (s2, r2) = (store.clone(), record.clone());
        let cleaning = std::thread::spawn(move || clean_store(&s2, || std::fs::read_to_string(&r2).into_iter().collect()));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!cleaning.is_finished() && store_path(&store, &sha).exists());
        std::fs::write(&record, &sha).unwrap();
        drop(storing);
        assert_eq!(cleaning.join().unwrap(), 0);
        assert!(store_path(&store, &sha).exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn instance_content_paths_and_link_into() {
        let d = tmp("paths");
        let inst = d.join("instances");
        assert!(is_instance_content(&inst.join("a/mods/x.jar"), &inst));
        assert!(is_instance_content(&inst.join("a/ResourcePacks/x.zip"), &inst));
        assert!(!is_instance_content(&inst.join("a/config/x.jar"), &inst));
        assert!(!is_instance_content(&inst.join("a/mods/sub/x.jar"), &inst));
        assert!(!is_instance_content(&d.join("meta/libraries/x.jar"), &inst));
        let store = store_dir(&d);
        let src = d.join("src.jar");
        put(&src, &body(5));
        let sha = sha1_file(&src).unwrap();
        let target = inst.join("a/mods/x.jar");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        assert!(!link_into(&store, &sha, &target, &|| false)); // store에 없으면 받아야 한다
        ensure_store(&store, &sha, 10_000, &src).unwrap();
        // 취소했으면 아무것도 놓지 않는다 (지문을 다 읽은 바로 뒤에 취소돼도)
        for ok_calls in 0..3 {
            let calls = std::cell::Cell::new(0);
            let stop = || calls.replace(calls.get() + 1) >= ok_calls;
            assert!(!link_into(&store, &sha, &target, &stop) && !target.exists(), "{ok_calls}");
        }
        assert!(link_into(&store, &sha, &target, &|| false));
        assert_eq!(std::fs::read(&target).unwrap(), body(5));
        assert_eq!(std::fs::read_dir(target.parent().unwrap()).unwrap().count(), 1); // 임시 이름이 남지 않는다
        let _ = std::fs::remove_dir_all(d);
    }
}
