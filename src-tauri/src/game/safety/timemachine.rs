// 타임머신 (L): 인스턴스의 모드·설정이 바뀌기 직전 상태를 기록해 두고, 고른 때로 되돌린다.
// 파일 내용은 <게임 폴더>/snapshots/store/<sha1 앞 2자>/<sha1>에 한 벌만 둔다 (같은 파일 한 번만 저장(R)과 같은 곳).
//  - mods·resourcepacks·shaderpacks 바로 안의 jar·zip·disabled는 하드 링크 (안 되면 복사). 런처는 덮어쓰기 전에 dedup::break_link로 링크를 끊는다.
//  - config처럼 게임이 그 자리에서 고쳐 쓰는 파일은 언제나 복사한다 (링크면 기록까지 같이 바뀐다).
// 기록 하나 = snapshots/records/<인스턴스 id>/<밀리초>.json. 담는 것: DIRS·FILES와 모드팩 파일 목록(TRACKS). 월드(saves)·로그·캐시는 안 담는다.
// 모드팩 업데이트 전 기록(take_before)은 그 업데이트가 DIRS·FILES 밖에서 바꿀 파일도 담는다 (outside·absent).
// 링크(심볼릭·정션)는 따라가지 않는다. 되돌리기는 게임이 켜져 있거나 받는 중이면 거부하고, 직전 상태를 먼저 기록한다.
use crate::core::system::{move_to_trash, par_map};
use crate::game::{dedup, download::sha1_file_cached, instance, library};
use crate::mods::diff::{self, ModEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::PoisonError;
use std::time::Duration;

pub const DIRS: [&str; 6] = ["mods", "config", "defaultconfigs", "kubejs", "resourcepacks", "shaderpacks"];
pub const FILES: [&str; 2] = ["options.txt", "instance.json"];
const KEEP_RECENT: usize = 20; // 최근 기록 수
const KEEP_DAYS: i64 = 14; // 그보다 오래된 것은 하루 하나씩 이 날 수만큼
const MERGE_MS: i64 = 60_000; // 1분 안에 이어진 자동 기록은 하나로
const MAX_FILE: u64 = 1 << 30; // 이보다 큰 파일은 담지 않는다
const MAX_FILES: usize = 30_000; // 보통 기록에 담는 파일 수. 넘으면 앞에서부터 담고 truncated로 적는다
const MAX_FILES_FULL: usize = 200_000; // 꼭 되돌려야 하는 기록(모드팩 업데이트 전·되돌리기 전). 업데이트 전 기록은 이것도 넘으면 실패
const LINK_DIRS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
const RECORD_V: u32 = 2; // 2: outside·absent·tracks·truncated가 생김 (옛 런처는 모르는 칸을 무시하고 그대로 읽는다)

// 모드팩이 넣은 파일 목록과 직접 받을 파일 목록 (packs/manual.rs). 모드와 같이 되돌려야 다음 업데이트가 옛 모드를 알고 치운다.
const TRACKS: [&str; 2] = [crate::packs::TRACK_FILE, ".mylauncher-manual.json"];
const RETRY_MS: [u64; 4] = [200, 400, 800, 1600]; // take_before: 백신 등이 잠깐 잡은 파일을 기다리는 시간
const WAIT_OTHER: Duration = Duration::from_secs(600); // take_before: 뒤에서 만들던 "처음 기록"을 기다리는 시간 (느린 디스크의 큰 모드팩도 끝나게 넉넉히. 취소할 수 있다)

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileRec {
    pub path: String, // 인스턴스 폴더 기준, '/'로 나눔
    pub sha1: String,
    pub size: u64,
    #[serde(default)]
    pub mtime: u64, // 고친 시각(밀리초). 크기와 같이 그대로면 다음 기록 때 지문을 다시 계산하지 않는다
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
    // DIRS·FILES 밖에서 모드팩 업데이트가 바꿀 파일: 그때 있던 것(outside)과 없던 것(absent). 되돌릴 때 있던 것은 되살리고, 없던 것은 휴지통으로.
    #[serde(default)]
    pub outside: Vec<FileRec>,
    #[serde(default)]
    pub absent: Vec<String>,
    // TRACKS 파일의 글자 그대로. null = 그때 없었음, 칸이 없음 = 모름(옛 기록이거나 못 읽음)
    #[serde(default)]
    pub tracks: BTreeMap<String, Option<String>>,
    // 파일이 너무 많아 뒤쪽을 담지 못했다
    #[serde(default)]
    pub truncated: bool,
}

impl Record {
    // 이 폴더의 파일이 기록에 없으면 "그때 없던 파일"이라고 말할 수 있는지. 뒤가 잘린 기록은 DIRS 순서로 훑다가 멈춘 것이라, 마지막으로 담은 파일이 든 폴더부터는 모른다.
    fn knows_all_in(&self, dir: &str) -> bool {
        // 1판에는 잘렸다는 표시가 없다: 상한만큼 꽉 차 있으면 잘린 것으로 본다
        if !self.truncated && (self.v >= 2 || self.files.len() + self.skipped.len() < MAX_FILES) {
            return true;
        }
        let at = |p: &str| DIRS.iter().position(|d| d.eq_ignore_ascii_case(p.split('/').next().unwrap_or("")));
        let last = self.files.iter().map(|f| &f.path).chain(&self.skipped).filter_map(|p| at(p)).max();
        at(dir).is_some_and(|i| last.is_some_and(|l| i < l))
    }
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

// DIRS·FILES 밖에서 담고 되돌려도 되는 경로: 모드팩이 쓸 수 있는 평범한 경로(packs::safe_rel이 .. · 드라이브 · 예약 이름 · 짧은 이름 · 런처 파일을 거부)이고, 월드·서버 목록이 아닌 것
fn safe_outside(p: &str) -> bool {
    let first = p.split('/').next().unwrap_or("").to_lowercase();
    !p.contains('\\') && crate::packs::safe_rel(p).is_some() && first != "saves" && !first.starts_with("servers.dat") && !DIRS.contains(&first.as_str()) && !FILES.contains(&first.as_str())
}

// 기록에 적힌 경로·지문을 모두 믿을 수 있는지
fn valid(r: &Record) -> bool {
    r.files.iter().all(|f| safe_rel(&f.path) && is_sha1(&f.sha1)) && r.outside.iter().all(|f| safe_outside(&f.path) && is_sha1(&f.sha1)) && r.absent.iter().all(|p| safe_outside(p))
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

#[derive(Default)]
struct Scan {
    files: Vec<(String, PathBuf, u64, u64)>, // rel, 실제 경로, 크기, 고친 시각
    unread: Vec<String>,                     // 있는데 들여다보지 못한 폴더·파일
    cut: bool,                               // limit를 넘어 뒤를 버림
}

// 지금 인스턴스 폴더에서 담을 파일들. 링크는 건너뛴다.
fn scan_files(dir: &Path, limit: usize) -> Scan {
    let mut out = Scan::default();
    for f in FILES {
        let p = dir.join(f);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_file() && !is_link(&m) && m.len() <= MAX_FILE => out.files.push((f.to_string(), p, m.len(), mtime_of(&m))),
            Err(e) if !gone(&e) => out.unread.push(f.to_string()),
            _ => {}
        }
    }
    for d in DIRS {
        walk(&dir.join(d), d, limit, &mut out);
    }
    out.cut = out.files.len() > limit;
    out.files.truncate(limit);
    out
}

fn gone(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound
}

fn mtime_of(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn walk(dir: &Path, rel: &str, limit: usize, out: &mut Scan) {
    let items = std::fs::symlink_metadata(dir).and_then(|m| if m.is_dir() && !is_link(&m) { std::fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>() } else { Ok(vec![]) });
    let mut items = match items {
        Ok(v) => v,
        Err(e) => {
            if !gone(&e) {
                out.unread.push(rel.to_string());
            }
            return;
        }
    };
    items.sort_by_key(|e| e.file_name());
    for e in items {
        if out.files.len() > limit {
            return;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let r = format!("{rel}/{name}");
        let m = match std::fs::symlink_metadata(e.path()) {
            Ok(m) => m,
            Err(e) => {
                if !gone(&e) && !is_temp(&name) {
                    out.unread.push(r);
                }
                continue;
            }
        };
        if is_link(&m) || is_temp(&name) {
            continue;
        }
        if m.is_dir() {
            walk(&e.path(), &r, limit, out);
        } else if m.is_file() && m.len() <= MAX_FILE {
            out.files.push((r, e.path(), m.len(), mtime_of(&m)));
        }
    }
}

// dir 아래 rel 자리에 지금 무엇이 있는지. 가는 길에 링크(정션 포함)가 있으면 따라가지 않는다.
#[derive(Debug, PartialEq)]
enum Spot {
    Empty,
    File { size: u64, mtime: u64 },
    Folder,
    Link,
    Unread(String),
}

fn look(dir: &Path, rel: &str) -> Spot {
    let (mut p, mut last) = (dir.to_path_buf(), None);
    for part in rel.split('/') {
        p.push(part);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if is_link(&m) => return Spot::Link,
            Ok(m) => last = Some(m),
            Err(e) if gone(&e) => return Spot::Empty,
            Err(e) => return Spot::Unread(e.to_string()),
        }
    }
    match last {
        Some(m) if m.is_file() => Spot::File { size: m.len(), mtime: mtime_of(&m) },
        _ => Spot::Folder,
    }
}

// store에 한 벌을 둔다. link면 먼저 하드 링크를 해 보고(linker), 안 되면 복사한다. 지문이 다르면 실패.
fn put_with(store: &Path, sha1: &str, size: u64, src: &Path, link: bool, linker: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), String> {
    let sp = store_path(store, sha1);
    if std::fs::metadata(&sp).is_ok_and(|m| m.is_file() && m.len() == size) {
        return Ok(());
    }
    dedup::store_put(&sp, sha1, size, |tmp| {
        if !(link && linker(src, tmp).is_ok()) {
            std::fs::copy(src, tmp).map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

fn put(store: &Path, f: &FileRec, src: &Path) -> Result<(), String> {
    put_with(store, &f.sha1, f.size, src, linkable(&f.path), |a, b| std::fs::hard_link(a, b))
}

// ---- 기록 읽고 쓰기 ----

pub fn list_records(root: &Path, id: &str) -> Vec<Record> {
    let Ok(rd) = std::fs::read_dir(records_dir(root, id)) else { return vec![] };
    let mut v: Vec<Record> =
        rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".json")).filter_map(|e| crate::core::jsonfile::read_json::<Record>(&e.path()).ok()).filter(valid).collect();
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

// 지난 기록(prev)과 크기·고친 시각이 같은 파일은 그 지문을 그대로 쓴다 (큰 모드팩은 처음 한 번만 오래 걸린다).
struct Known<'a>(HashMap<String, &'a FileRec>);

impl<'a> Known<'a> {
    fn new(prev: Option<&'a Record>) -> Self {
        Known(prev.into_iter().flat_map(|r| r.files.iter().chain(&r.outside)).filter(|f| f.mtime > 0).map(|f| (f.path.to_lowercase(), f)).collect())
    }
    fn sha1(&self, path: &str, p: &Path, size: u64, mtime: u64) -> Option<String> {
        match self.0.get(&path.to_lowercase()) {
            Some(k) if k.size == size && k.mtime == mtime => Some(k.sha1.clone()),
            _ => sha1_file_cached(p),
        }
    }
}

// 되돌리기 전에 보는 지금 상태 (소문자 경로 → 파일). 파일 수를 자르지 않고, 잠겨서 못 읽은 파일도 지문을 비워 넣는다 (없는 것으로 보면 못 치우고도 성공했다고 하게 된다).
fn current_map(dir: &Path, prev: Option<&Record>) -> HashMap<String, FileRec> {
    let known = Known::new(prev);
    scan_files(dir, usize::MAX)
        .files
        .into_iter()
        .map(|(path, p, size, mtime)| {
            let sha1 = known.sha1(&path, &p, size, mtime).unwrap_or_default();
            (path.to_lowercase(), FileRec { path, sha1, size, mtime })
        })
        .collect()
}

// 기록에 담을 것을 모은 결과
#[derive(Default)]
struct Got {
    files: Vec<(FileRec, PathBuf)>,
    outside: Vec<(FileRec, PathBuf)>,
    absent: Vec<String>,
    tracks: BTreeMap<String, Option<String>>,
    skipped: Vec<(String, String)>, // 담지 못한 파일과 이유
    cut: bool,
}

fn gather(dir: &Path, prev: Option<&Record>, touch: &[String], limit: usize) -> Got {
    const BUSY: &str = "다른 프로그램이 쓰고 있어요";
    let known = Known::new(prev);
    let mut out = Got::default();
    for name in TRACKS {
        match std::fs::read(dir.join(name)) {
            Ok(b) => drop(out.tracks.insert(name.into(), Some(String::from_utf8_lossy(&b).into_owned()))),
            Err(e) if gone(&e) => drop(out.tracks.insert(name.into(), None)),
            Err(e) => out.skipped.push((name.into(), e.to_string())),
        }
    }
    let scan = scan_files(dir, limit);
    out.cut = scan.cut;
    out.skipped.extend(scan.unread.into_iter().map(|p| (p, "열지 못했어요".into())));
    // 지문 계산은 여러 줄로 나눈다. 담는 순서는 훑은 순서 그대로
    let hashes = par_map(&scan.files, |(path, p, size, mtime)| known.sha1(path, p, *size, *mtime));
    for ((path, p, size, mtime), sha1) in scan.files.into_iter().zip(hashes) {
        match sha1 {
            Some(sha1) => out.files.push((FileRec { path, sha1, size, mtime }, p)),
            None => out.skipped.push((path, BUSY.into())),
        }
    }
    let mut seen = HashSet::new();
    let spots: Vec<(String, PathBuf, Spot)> = touch
        .iter()
        .map(|p| p.replace('\\', "/"))
        .filter(|p| safe_outside(p) && seen.insert(p.to_lowercase()))
        .map(|path| {
            let (p, spot) = (dir.join(&path), look(dir, &path));
            (path, p, spot)
        })
        .collect();
    let hashes = par_map(&spots, |(path, p, spot)| match spot {
        Spot::File { size, mtime } if *size <= MAX_FILE => known.sha1(path, p, *size, *mtime),
        _ => None,
    });
    for ((path, p, spot), sha1) in spots.into_iter().zip(hashes) {
        match spot {
            Spot::Empty => out.absent.push(path),
            Spot::Folder => {} // 폴더 자리에는 파일을 놓지 못하니 바뀔 것이 없다
            Spot::Link => out.skipped.push((path, "다른 곳으로 이어진 링크예요".into())),
            Spot::Unread(e) => out.skipped.push((path, e)),
            Spot::File { size, .. } if size > MAX_FILE => out.skipped.push((path, "너무 큰 파일이에요".into())),
            Spot::File { size, mtime } => match sha1 {
                Some(sha1) => out.outside.push((FileRec { path, sha1, size, mtime }, p)),
                None => out.skipped.push((path, BUSY.into())),
            },
        }
    }
    out
}

// store에 넣는다. 크기·시각만 보고 쓴 지난 지문이 실제와 다르면 새로 계산해서 한 번 더 해 본다.
fn put_fresh(store: &Path, mut f: FileRec, src: &Path) -> Result<FileRec, (String, String)> {
    if let Err(e) = put(store, &f, src) {
        let fresh = crate::game::download::sha1_file(src).filter(|s| *s != f.sha1);
        let (Some(sha1), Ok(m)) = (fresh, std::fs::metadata(src)) else { return Err((f.path, e)) };
        (f.sha1, f.size, f.mtime) = (sha1, m.len(), mtime_of(&m));
        put(store, &f, src).map_err(|e| (f.path.clone(), e))?;
    }
    Ok(f)
}

// 여러 파일을 여러 줄로 나눠 store에 넣는다. 결과는 목록 순서 그대로.
// 지문이 같은 파일은 맨 앞 것만 함께 넣고 나머지는 그 뒤에 하나씩 (한 줄로 돌 때처럼 맨 앞 파일이 store와 이어진다)
fn put_all(store: &Path, list: &[(FileRec, PathBuf)]) -> Vec<Result<FileRec, (String, String)>> {
    let mut seen = HashSet::new();
    let (first, again): (Vec<usize>, Vec<usize>) = (0..list.len()).partition(|&i| seen.insert(list[i].0.sha1.as_str()));
    let one = |&i: &usize| (i, put_fresh(store, list[i].0.clone(), &list[i].1));
    let mut done = par_map(&first, one);
    done.extend(again.iter().map(one));
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

pub enum Taken {
    Made(Record),
    Skipped(&'static str),
}

// 기록을 어떻게 남길지
struct How<'a> {
    auto: bool,
    strict: bool, // 하나라도 못 담으면 잠깐 기다렸다 다시 해 보고, 그래도 안 되면 기록을 남기지 않고 Err
    touch: &'a [String],
    limit: usize,
    keep: Option<i64>, // 오래된 기록을 치울 때 남길 기록 (지금 되돌리려는 것)
}

impl How<'_> {
    // 보통 기록: 못 담은 파일은 기록에 적어만 둔다
    fn plain(auto: bool) -> Self {
        How { auto, strict: false, touch: &[], limit: MAX_FILES, keep: None }
    }
}

#[cfg(test)]
pub fn take(root: &Path, id: &str, dir: &Path, reason: &str, auto: bool, mods: Vec<ModEntry>) -> Result<Taken, String> {
    take_how(root, id, dir, reason, mods, &How::plain(auto))
}

// 기록 하나 남기기. auto면 1분 안의 자동 기록이 있거나 마지막 기록과 같을 때 건너뛴다.
fn take_how(root: &Path, id: &str, dir: &Path, reason: &str, mods: Vec<ModEntry>, how: &How) -> Result<Taken, String> {
    let auto = how.auto;
    let last = list_records(root, id).into_iter().next();
    if auto && last.as_ref().is_some_and(|l| l.auto && now_ms() - l.time < MERGE_MS) {
        return Ok(Taken::Skipped("1분 안에 기록했어요"));
    }
    let store = dedup::store_dir(root);
    let mut waits = RETRY_MS.iter().take(if how.strict { RETRY_MS.len() } else { 0 });
    let (got, kept, outside, storing) = loop {
        let mut got = gather(dir, last.as_ref(), how.touch, how.limit);
        if how.strict && got.cut {
            return Err(format!("파일이 너무 많아서({}개 넘음) 모두 기록할 수 없어요.", how.limit));
        }
        if auto {
            // 파일이 같아도 모드팩 파일 목록이 다르면 새로 남긴다: 되돌릴 때 그 목록도 같이 돌아가야 한다 (목록을 모르는 옛 기록 다음에도 한 번 남는다)
            let files: Vec<FileRec> = got.files.iter().map(|c| c.0.clone()).collect();
            if last.as_ref().is_some_and(|l| same_files(&l.files, &files) && l.tracks == got.tracks) {
                return Ok(Taken::Skipped("바뀐 것이 없어요"));
            }
        }
        let storing = dedup::store_in_use(); // 기록을 다 쓸 때까지 정리가 이 파일들을 치우지 않게
        let mut list = std::mem::take(&mut got.files);
        let inside = list.len();
        list.append(&mut got.outside);
        let mut done = put_all(&store, &list).into_iter();
        // 담는 사이에 바뀐 파일은 빼 둔다 (다음 기록에 들어간다). 되돌릴 때 건드리지 않는다고 기록에 적어 둔다
        let mut keep = |n: usize| -> Vec<FileRec> { done.by_ref().take(n).filter_map(|r| r.map_err(|e| got.skipped.push(e)).ok()).collect() };
        let (kept, outside) = (keep(inside), keep(usize::MAX));
        if !how.strict || got.skipped.is_empty() {
            break (got, kept, outside, storing);
        }
        drop(storing);
        match waits.next() {
            Some(ms) => std::thread::sleep(Duration::from_millis(*ms)),
            None => return Err(not_kept(&got.skipped)),
        }
    };
    let mut time = now_ms();
    if last.as_ref().is_some_and(|l| l.time >= time) {
        time = last.as_ref().unwrap().time + 1;
    }
    let rec = Record {
        v: RECORD_V,
        time,
        reason: reason.chars().take(80).collect(),
        auto,
        files: kept,
        mods,
        skipped: got.skipped.into_iter().map(|s| s.0).collect(),
        outside,
        absent: got.absent,
        tracks: got.tracks,
        truncated: got.cut,
    };
    let rd = records_dir(root, id);
    std::fs::create_dir_all(&rd).map_err(|e| e.to_string())?;
    crate::core::jsonfile::write_json(&rd.join(format!("{time}.json")), &rec, false)?;
    drop(storing); // prune의 정리가 기다리지 않게 먼저 놓는다
    prune(root, id, now_ms(), how.keep);
    Ok(Taken::Made(rec))
}

// 꼭 담아야 하는 기록에 담지 못한 파일이 있을 때의 오류 글
fn not_kept(skipped: &[(String, String)]) -> String {
    let names: Vec<&str> = skipped.iter().take(3).map(|s| s.0.as_str()).collect();
    let more = if skipped.len() > names.len() { format!(" 외 {}개", skipped.len() - names.len()) } else { String::new() };
    format!("기록하지 못한 파일이 있어요: {}{more} — {}. 이 파일을 쓰는 프로그램을 닫고 다시 해 주세요.", names.join(", "), skipped[0].1)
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

fn prune(root: &Path, id: &str, now: i64, also: Option<i64>) {
    let recs = list_records(root, id);
    let mut keep = to_keep(&recs.iter().map(|r| r.time).collect::<Vec<_>>(), now);
    keep.extend(also);
    let mut removed = false;
    for r in recs.iter().filter(|r| !keep.contains(&r.time)) {
        removed |= std::fs::remove_file(records_dir(root, id).join(format!("{}.json", r.time))).is_ok();
    }
    if removed {
        dedup::clean_store(&dedup::store_dir(root), || referenced(root));
    }
}

// ---- 지운 모드·팩 되살리기 ----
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

// 지울 파일 이름들(folder = LINK_DIRS 중 하나, 그 폴더 바로 안)을 저장해 둔다. 하나라도 못 담으면(폴더로 된 팩 등) Err (되돌리기를 약속하지 않는다).
pub fn keep_deleted(root: &Path, id: &str, dir: &Path, folder: &str, names: &[String]) -> Result<i64, String> {
    if !LINK_DIRS.contains(&folder) || !real_dir(&dir.join(folder)) {
        return Err(format!("{folder} 폴더가 올바르지 않아요."));
    }
    let store = dedup::store_dir(root);
    let _storing = dedup::store_in_use(); // 기록을 다 쓸 때까지 정리가 이 파일들을 치우지 않게
    let mut files = vec![];
    for name in names {
        let path = format!("{folder}/{name}");
        let src = dir.join(folder).join(name);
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
    let mut list = vec![];
    for f in &rec.files {
        let (folder, name) = f.path.split_once('/').filter(|(d, n)| LINK_DIRS.contains(d) && !n.contains('/')).ok_or("기록이 올바르지 않아요.")?;
        let sp = store_path(&store, &f.sha1);
        if crate::game::download::sha1_file(&sp).as_deref() != Some(f.sha1.as_str()) {
            return Err("저장해 둔 파일이 없어져서 되돌릴 수 없어요. 휴지통을 확인해 주세요.".into());
        }
        list.push((folder, name, sp, f));
    }
    for (folder, ..) in &list {
        std::fs::create_dir_all(dir.join(folder)).map_err(|e| e.to_string())?;
        if !real_dir(&dir.join(folder)) {
            return Err(format!("{folder} 폴더가 올바르지 않아요."));
        }
    }
    let mut out = Undone::default();
    for (folder, name, sp, f) in list {
        let at = dir.join(folder);
        let target = at.join(name);
        let other = at.join(name.strip_suffix(".disabled").map_or_else(|| format!("{name}.disabled"), String::from));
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
            out.extend(r.files.into_iter().chain(r.outside).map(|f| f.sha1));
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

// 지금 상태를 rec으로 되돌리려면 할 일
#[derive(Debug, Default)]
struct Plan<'a> {
    remove: Vec<String>,   // 휴지통으로 보낼 파일
    put: Vec<&'a FileRec>, // store에서 꺼내 놓을 파일
    changed: usize,        // put 중 지금 다른 내용으로 있는 것
}

fn plan_restore<'a>(dir: &Path, rec: &'a Record, cur: &HashMap<String, FileRec>) -> Result<Plan<'a>, String> {
    let mut out = Plan::default();
    // 기록에 없는 파일은 치운다. 단, 담지 못한 파일(skipped, 못 연 폴더면 그 안 전부)과 잘린 기록이 모르는 폴더의 것은 "기록에 없는" 것이 아니라 "모르는" 것이니 건드리지 않는다.
    let wanted: HashSet<String> = rec.files.iter().map(|f| f.path.to_lowercase()).collect();
    let skipped: HashSet<String> = rec.skipped.iter().map(|p| p.to_lowercase()).collect();
    let unknown = |p: &str| skipped.contains(p) || p.match_indices('/').any(|(i, _)| skipped.contains(&p[..i]));
    let known: HashSet<&str> = DIRS.into_iter().filter(|d| rec.knows_all_in(d)).collect();
    for (key, c) in cur {
        // FILES는 언제나 맨 먼저 담으므로 잘린 기록도 안다
        let sure = key.split_once('/').is_none_or(|(top, _)| known.contains(top));
        if !wanted.contains(key) && !unknown(key) && sure {
            out.remove.push(c.path.clone());
        }
    }
    for f in &rec.files {
        let now = cur.get(&f.path.to_lowercase());
        if now.is_none_or(|c| c.sha1 != f.sha1) {
            out.changed += now.is_some() as usize;
            out.put.push(f);
        }
    }
    for f in &rec.outside {
        match look(dir, &f.path) {
            Spot::Link => return Err(format!("되돌릴 곳에 다른 곳으로 이어진 링크(바로 가기 폴더)가 있어서 멈췄어요: {}. 그 링크를 치우고 다시 해 주세요.", f.path)),
            Spot::File { size, .. } if size == f.size && crate::game::download::sha1_file(&dir.join(&f.path)).as_deref() == Some(f.sha1.as_str()) => {}
            spot => {
                out.changed += matches!(spot, Spot::File { .. }) as usize;
                out.put.push(f);
            }
        }
    }
    let was: HashSet<String> = rec.outside.iter().map(|f| f.path.to_lowercase()).collect();
    // 그때 없던 자리의 폴더·링크는 업데이트가 만든 것이 아니니 두고, 파일만 치운다
    out.remove.extend(rec.absent.iter().filter(|p| !was.contains(&p.to_lowercase()) && matches!(look(dir, p), Spot::File { .. })).cloned());
    Ok(out)
}

// rec 상태로 dir을 맞춘다. 기록에 없는 파일은 한 폴더에 모아 휴지통으로, 다른 파일은 store에서 꺼내 놓는다. 모드팩 파일 목록(TRACKS)은 맨 마지막에 되돌린다.
pub fn restore_files(root: &Path, dir: &Path, rec: &Record) -> Result<Restored, String> {
    if !valid(rec) {
        return Err("기록이 올바르지 않아요.".into());
    }
    let store = dedup::store_dir(root);
    let cur = current_map(dir, list_records(root, &dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).first());
    let plan = plan_restore(dir, rec, &cur)?;
    // 먼저 놓을 파일이 store에 온전히 있는지 본다 (빠진 것이 있으면 아무것도 바꾸지 않는다)
    let mut out = Restored { kept: rec.skipped.clone(), ..Default::default() };
    for f in &plan.put {
        if crate::game::download::sha1_file(&store_path(&store, &f.sha1)).as_deref() != Some(f.sha1.as_str()) {
            out.missing.push(f.path.clone());
        }
    }
    if !out.missing.is_empty() {
        return Err(format!("저장해 둔 파일 {}개가 없어져서 되돌릴 수 없어요.", out.missing.len()));
    }
    mark_unsure(dir)?;
    apply_restore(root, dir, rec, &plan, &store, out).map_err(|e| format!("{e} 일부만 바뀌었을 수 있어요. 같은 기록으로 다시 되돌려 보세요. (바꾸기 전 상태는 \"되돌리기 전\" 기록에도 있어요.)"))
}

// 모드를 바꾸기 전에 지금 모드팩 파일 목록에 "믿을 수 없음"(unsure)을 적는다. 다음 모드팩 업데이트는 이 표시를 보면 옛 모드를 modId로도 찾는다.
// 되돌리기가 끝까지 되면 기록에 있던 목록으로 바뀌고, 목록을 모르는 옛 기록이거나 도중에 꺼졌으면 표시가 남는다. 목록이 없거나 깨졌으면 하지 않는다.
fn mark_unsure(dir: &Path) -> Result<(), String> {
    let file = dir.join(TRACKS[0]);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if gone(&e) || e.kind() == std::io::ErrorKind::InvalidData => return Ok(()),
        Err(e) => return Err(format!("모드팩 파일 목록을 읽지 못했어요. ({e})")),
    };
    match serde_json::from_str::<Value>(crate::core::jsonfile::strip_bom(&text)) {
        Ok(mut v) if v.is_object() && v["unsure"] != true => {
            v["unsure"] = json!(true);
            crate::core::jsonfile::write_json(&file, &v, false)
        }
        _ => Ok(()),
    }
}

// 되돌리기의 바꾸는 부분 (중간에 실패하면 반쯤 바뀐 채 남을 수 있다: 다시 되돌리면 이어서 맞춰진다)
fn apply_restore(root: &Path, dir: &Path, rec: &Record, plan: &Plan, store: &Path, mut out: Restored) -> Result<Restored, String> {
    let mut stuck = None; // 치우지 못한 파일. 나머지는 끝까지 되돌린 뒤에 알린다
    if !plan.remove.is_empty() {
        let bin = snapshots(root).join("removed").join(format!("{}", now_ms()));
        for path in &plan.remove {
            let from = dir.join(path);
            let to = bin.join(path);
            let _ = std::fs::create_dir_all(to.parent().unwrap());
            if std::fs::rename(&from, &to).is_err() {
                // 다른 드라이브면 하나씩
                if let Err(e) = move_to_trash(&from) {
                    stuck.get_or_insert(format!("{path}: {e}"));
                    continue;
                }
            }
            out.removed += 1;
        }
        if bin.exists() {
            move_to_trash(&bin)?;
        }
    }
    // 기록의 파일 놓기
    for f in &plan.put {
        let target = dir.join(&f.path);
        if !target.starts_with(dir) {
            return Err("경로가 올바르지 않아요.".into());
        }
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut tmp = target.as_os_str().to_owned();
        tmp.push(".mlrestore");
        let tmp = PathBuf::from(tmp);
        let _ = std::fs::remove_file(&tmp);
        let sp = store_path(store, &f.sha1);
        if !(linkable(&f.path) && std::fs::hard_link(&sp, &tmp).is_ok()) {
            std::fs::copy(&sp, &tmp).map_err(|e| format!("{}: {e}", f.path))?;
        }
        std::fs::rename(&tmp, &target).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", f.path)
        })?;
        out.restored += 1;
    }
    if let Some(e) = stuck {
        return Err(e);
    }
    // 모드팩 파일 목록은 모드가 다 돌아온 뒤에. unsure를 적어 둔 모드팩 목록(TRACKS의 처음)이 가장 마지막이다
    for name in TRACKS.iter().rev() {
        let file = dir.join(name);
        match rec.tracks.get(*name) {
            Some(Some(text)) => crate::core::jsonfile::write_atomic(&file, text.as_bytes()).map_err(|e| format!("{name}: {e}"))?,
            Some(None) => std::fs::remove_file(&file).or_else(|e| if gone(&e) { Ok(()) } else { Err(format!("{name}: {e}")) })?,
            None => {}
        }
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

// 기록하는 동안 쥐고 있는 표시. 기록이 비정상 종료(panic)해도 놓인다 (안 그러면 런처를 다시 켤 때까지 기록을 못 한다).
struct Turn(String);

impl Turn {
    // 이미 기록하는 중이면 기다리지 않는다
    fn get(id: &str) -> Result<Turn, String> {
        Turn::wait(id, Duration::ZERO, &|| false, &|_| {})
    }
    // 이미 기록하는 중이면 limit까지 기다린다 (stop이 참이 되면 그만둔다). 기다리게 되면 log로 알린다
    fn wait(id: &str, limit: Duration, stop: &dyn Fn() -> bool, log: &dyn Fn(&str)) -> Result<Turn, String> {
        let began = std::time::Instant::now();
        let mut told = false;
        while !TAKING.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string()) {
            if began.elapsed() >= limit {
                return Err("지금 기록하는 중이에요.".into());
            }
            if !told {
                told = true;
                log("먼저 시작한 되돌리기 기록이 끝나기를 기다리는 중..."); // "..."로 끝나는 줄은 화면의 진행 글자로도 보인다
            }
            if stop() {
                return Err(crate::game::control::CANCELLED.into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if told {
            log("업데이트 전 상태를 기록하는 중...");
        }
        Ok(Turn(id.to_string()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        TAKING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

fn take_for(id: &str, reason: &str, auto: bool) -> Result<Taken, String> {
    take_for_how(id, reason, &How::plain(auto), || Turn::get(id))
}

fn take_for_how(id: &str, reason: &str, how: &How, turn: impl FnOnce() -> Result<Turn, String>) -> Result<Taken, String> {
    if !instance::safe_id(id) || instance::read(id).is_none() {
        return Err("인스턴스를 찾지 못했어요.".into());
    }
    let _turn = turn()?;
    let dir = instance::dir_of(id);
    take_how(&library::root(), id, &dir, reason, mods_of(id, &dir), how)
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
// touch: 이 일이 DIRS·FILES 밖에서 쓰거나 지울 수 있는 파일들 (인스턴스 폴더 기준, '/'로 나눔). 담을 수 없는 경로(월드·런처 파일·이상한 경로)는 무시한다.
// 뒤에서 만들던 기록이 있으면 끝날 때까지 기다린다 (log로 알리고, cancelled가 참이 되면 그만둔다).
// Ok(Some(시각)) = 빠짐없이 기록함, Ok(None) = 설정에서 타임머신을 꺼 둠(기록 안 함), Err = 하나라도 기록하지 못함 (기록은 남기지 않는다).
pub fn take_before(id: &str, reason: &str, touch: &[String], cancelled: &dyn Fn() -> bool, log: &dyn Fn(&str)) -> Result<Option<i64>, String> {
    if !enabled() {
        return Ok(None);
    }
    let how = How { auto: false, strict: true, touch, limit: MAX_FILES_FULL, keep: None };
    match take_for_how(id, reason, &how, || Turn::wait(id, WAIT_OTHER, cancelled, log))? {
        Taken::Made(r) => Ok(Some(r.time)),
        Taken::Skipped(_) => Err("기록을 만들지 못했어요.".into()), // auto=false라 일어나지 않는다
    }
}

// 시험용: 다른 기록이 진행 중인 것처럼 잡아 둔다 (버리면 풀린다)
#[cfg(test)]
pub(crate) fn hold_for_test(id: &str) -> impl Drop + Send {
    Turn::get(id).unwrap()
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
        "time": r.time, "reason": r.reason, "auto": r.auto, "files": r.files.len() + r.outside.len(), "mods": r.mods.len(),
        "bytes": r.files.iter().chain(&r.outside).map(|f| f.size).sum::<u64>(),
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
        let cur = current_map(&dir, list_records(&root, &id).first());
        let plan = plan_restore(&dir, &rec, &cur)?;
        let (changed, added, removed) = (plan.changed, plan.put.len() - plan.changed, plan.remove.len());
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
    // deleted: 모드·팩 지우기 안내의 [되돌리기]. 그때 지운 파일만 되살린다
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
        // 되돌리기를 되돌릴 수 있게 지금 상태를 먼저 남긴다 (이번에 바뀔 DIRS·FILES 밖의 파일도)
        let touch: Vec<String> = rec.outside.iter().map(|f| &f.path).chain(&rec.absent).cloned().collect();
        take_for_how(&id2, "되돌리기 전", &How { auto: false, strict: false, touch: &touch, limit: MAX_FILES_FULL, keep: Some(time) }, || Turn::get(&id2))?;
        let dir = instance::dir_of(&id2);
        let done = restore_files(&root, &dir, &rec)?;
        crate::packs::unfinished::restored(&dir, time); // 섞이기 전 기록이면 "업데이트 중" 표시를 지운다
        Ok::<_, String>(done)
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
        let time = keep_deleted(&root, "a", &dir, "mods", &names).unwrap();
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
        assert!(keep_deleted(&root, "a", &dir, "mods", &["../options.txt".into()]).is_err());
        // 셰이더 팩도 제자리로 돌아온다. 폴더로 된 팩과 다른 폴더(월드 등)는 담지 않는다
        write(&dir.join("shaderpacks/s.zip"), "s");
        write(&dir.join("shaderpacks/폴더 팩/shaders/a.fsh"), "x");
        write(&dir.join("saves/w.zip"), "w");
        let time = keep_deleted(&root, "a", &dir, "shaderpacks", &["s.zip".into()]).unwrap();
        std::fs::remove_file(dir.join("shaderpacks/s.zip")).unwrap();
        assert_eq!(restore_deleted(&root, "a", &dir, time).unwrap().restored, 1);
        assert_eq!(read("shaderpacks/s.zip"), "s");
        assert!(keep_deleted(&root, "a", &dir, "shaderpacks", &["폴더 팩".into()]).is_err());
        assert!(keep_deleted(&root, "a", &dir, "saves", &["w.zip".into()]).is_err());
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

    fn read(dir: &Path, rel: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(rel)).ok()
    }
    fn hold(p: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap() // 다른 프로그램이 잠금
    }
    fn how(strict: bool, touch: &[String], limit: usize) -> How<'_> {
        How { auto: false, strict, touch, limit, keep: None }
    }
    fn take_with(root: &Path, dir: &Path, h: &How) -> Result<Record, String> {
        take_how(root, "a", dir, "업데이트 전", vec![], h).map(|t| match t {
            Taken::Made(r) => r,
            Taken::Skipped(w) => panic!("{w}"),
        })
    }
    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // 업데이트 전 기록: 잠깐 잠긴 파일은 기다렸다 담고, 계속 잠겨 있으면 이름을 알리며 실패하고 기록을 남기지 않는다
    #[test]
    fn take_before_needs_every_file() {
        let made = instance::create("tm-strict", "1.20.1", "forge", "47.2.0", None, None).unwrap();
        let (root, id, dir) = (library::root(), made.id.clone(), instance::dir_of(&made.id));
        for (p, s) in [("mods/a.jar", "strict-a"), ("config/b.toml", "strict-b"), ("scripts/c.zs", "strict-c")] {
            write(&dir.join(p), s);
        }
        let touch = strings(&["scripts/c.zs", "scripts/new.zs"]);
        let locked = ["mods/a.jar", "config/b.toml", "scripts/c.zs"];
        let held = locked.map(|p| hold(&dir.join(p)));
        let e = take_before(&id, "모드팩 업데이트 전", &touch, &|| false, &|_| {}).unwrap_err();
        assert!(locked.iter().all(|p| e.contains(p)) && e.contains("닫고"), "{e}");
        assert!(list_records(&root, &id).is_empty(), "실패한 기록이 남았어요");
        drop(held);
        let held = hold(&dir.join("mods/a.jar"));
        let soon = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            drop(held);
        });
        let time = take_before(&id, "모드팩 업데이트 전", &touch, &|| false, &|_| {}).unwrap().unwrap();
        soon.join().unwrap();
        let r = read_record(&root, &id, time).unwrap();
        assert!(r.skipped.is_empty() && !r.truncated && r.files.len() == 3); // instance.json도 담는다
        assert_eq!((r.outside.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), r.absent), (vec!["scripts/c.zs"], strings(&["scripts/new.zs"])));
        let _ = std::fs::remove_dir_all(records_dir(&root, &id));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 지난 기록과 크기·시각이 같은데 내용만 다른 파일도 지금 내용으로 담는다 (안 그러면 업데이트를 영영 시작하지 못한다)
    #[test]
    fn stale_hash_is_computed_again() {
        let root = tmp("stale");
        let dir = root.join("instances/a");
        let f = dir.join("config/a.toml");
        write(&f, "x=1");
        let r1 = rec(&root, &dir, "처음");
        let time = std::fs::metadata(&f).unwrap().modified().unwrap();
        write(&f, "x=2");
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(time).unwrap();
        std::fs::remove_file(store_path(&dedup::store_dir(&root), &r1.files[0].sha1)).unwrap();
        let r2 = take_with(&root, &dir, &how(true, &[], 10)).unwrap();
        assert_eq!(r2.files[0].sha1, crate::game::download::sha1_file(&f).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    // 두 인스턴스를 동시에 기록해도 같은 내용의 파일이 빠지지 않는다
    #[test]
    fn two_records_at_once_keep_every_file() {
        let root = tmp("two");
        for i in ["a", "b"] {
            for n in 0..300 {
                write(&root.join("instances").join(i).join("config").join(format!("{n}.toml")), &format!("{n}-{}", "x".repeat(20_000)));
            }
        }
        std::thread::scope(|s| {
            let jobs = ["a", "b"].map(|i| {
                let (root, dir) = (&root, root.join("instances").join(i));
                s.spawn(move || match take(root, i, &dir, "t", false, vec![]).unwrap() {
                    Taken::Made(r) => (r.files.len(), r.skipped),
                    Taken::Skipped(w) => panic!("{w}"),
                })
            });
            for j in jobs {
                assert_eq!(j.join().unwrap(), (300, vec![]));
            }
        });
        let _ = std::fs::remove_dir_all(&root);
    }

    // 담는 폴더 밖의 파일: 있던 것은 되살리고 새로 생긴 것은 치운다. 기록하지 않은 것·폴더·월드는 그대로
    #[test]
    fn files_outside_dirs_are_rolled_back() {
        let root = tmp("outside");
        let dir = root.join("instances/a");
        for (p, s) in [
            ("mods/a.jar", "a"),
            ("scripts/old.zs", "old"),
            ("scripts/gone.zs", "gone"),
            ("scripts/same.zs", "same"),
            ("scripts/mine.zs", "mine"),
            ("saves/w/level.dat", "world"),
            ("servers.dat", "list"),
        ] {
            write(&dir.join(p), s);
        }
        let touch = strings(&[
            "scripts/old.zs",
            "Scripts/OLD.zs",
            "scripts/gone.zs",
            "scripts\\same.zs",
            "scripts/new.zs",
            "datapacks/p/new.json",
            "modernfix/user",
            "saves/w/level.dat",
            "servers.dat",
            "instance.json",
            "mods/a.jar",
            "../x",
            "options.txt",
        ]);
        let r = take_with(&root, &dir, &how(true, &touch, 100)).unwrap();
        assert_eq!(r.outside.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["scripts/old.zs", "scripts/gone.zs", "scripts/same.zs"]);
        assert_eq!(r.absent, ["scripts/new.zs", "datapacks/p/new.json", "modernfix/user"]);
        // 언제나 복사다 (게임이 그 자리에서 고쳐도 기록은 그대로)
        assert!(r.outside.iter().all(|f| dedup::file_info(&store_path(&dedup::store_dir(&root), &f.sha1)).unwrap().1 == 1));
        // 정리해도 남고, 쓰는 공간에도 들어간다
        assert_eq!(dedup::clean_store(&dedup::store_dir(&root), || referenced(&root)), 0);
        assert_eq!(usage(&root).0, 11); // old + gone + same (a.jar는 인스턴스와 이어져 있다)
                                        // 옛 런처가 읽는 모양: 모르는 칸은 무시하고, files에는 옛 런처가 아는 경로만 있다
        #[derive(Deserialize)]
        struct OldRecord {
            files: Vec<FileRec>,
            skipped: Vec<String>,
        }
        let old: OldRecord = crate::core::jsonfile::read_json(&records_dir(&root, "a").join(format!("{}.json", r.time))).unwrap();
        assert!(old.files.len() == 1 && old.files.iter().all(|f| safe_rel(&f.path)) && old.skipped.is_empty());
        // 업데이트가 바꾼 모습
        for (p, s) in [
            ("scripts/old.zs", "new content"),
            ("scripts/new.zs", "new"),
            ("datapacks/p/new.json", "{}"),
            ("scripts/mine.zs", "mine2"),
            ("modernfix/user/a.txt", "mine"),
            ("saves/w/level.dat", "world2"),
        ] {
            write(&dir.join(p), s);
        }
        std::fs::remove_file(dir.join("scripts/gone.zs")).unwrap();
        let cur = current_map(&dir, None);
        let plan = plan_restore(&dir, &r, &cur).unwrap();
        assert_eq!((plan.changed, plan.put.len(), plan.remove.len()), (1, 2, 2)); // 되돌리기 창의 미리 보기 수
        let done = rollback_to(&root, &dir, r.time).unwrap();
        assert_eq!((done.restored, done.removed), (2, 2));
        assert_eq!(["scripts/old.zs", "scripts/gone.zs", "scripts/same.zs"].map(|p| read(&dir, p).unwrap()), ["old", "gone", "same"]);
        assert!(!dir.join("scripts/new.zs").exists() && !dir.join("datapacks/p/new.json").exists());
        assert_eq!(["scripts/mine.zs", "modernfix/user/a.txt", "saves/w/level.dat"].map(|p| read(&dir, p).unwrap()), ["mine2", "mine", "world2"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // 기록에 적힌 담는 폴더 밖 경로는 믿지 않고, 링크를 지나서 쓰거나 지우지 않는다
    #[test]
    fn outside_paths_are_checked() {
        assert!(safe_outside("scripts/a.zs") && safe_outside("datapacks/a.zip") && safe_outside("icon.png") && safe_outside("config2/a"));
        for bad in [
            "../x",
            "scripts/../../x",
            "C:/x",
            "/x",
            "",
            "scripts\\a",
            "scripts//a",
            "scripts/CON",
            "scripts/a.",
            "INSTAN~1.JSO",
            "instance.json",
            "Instance.json.bak",
            "server.json",
            ".mylauncher-pack.json",
            ".mylauncher-pins.json",
            "mylauncher-backups/a",
            "saves/w/level.dat",
            "Saves/w/a",
            "servers.dat",
            "SERVERS.DAT_old",
            "mods/a.jar",
            "Config/a",
            "options.txt",
            "mods",
        ] {
            assert!(!safe_outside(bad), "{bad}");
        }
        let root = tmp("outlink");
        let dir = root.join("instances/a");
        write(&dir.join("scripts/a.zs"), "a");
        let r = take_with(&root, &dir, &how(true, &strings(&["scripts/a.zs", "scripts/b.zs"]), 100)).unwrap();
        for bad in [Record { absent: strings(&["saves/w/level.dat"]), ..r.clone() }, Record { outside: vec![FileRec { path: "../a".into(), ..r.outside[0].clone() }], ..r.clone() }] {
            assert!(restore_files(&root, &dir, &bad).is_err());
            crate::core::jsonfile::write_json(&records_dir(&root, "a").join("5.json"), &bad, false).unwrap();
            assert_eq!(list_records(&root, "a").len(), 1); // 목록에도 나오지 않는다
        }
        // scripts 폴더가 다른 곳으로 이어진 정션으로 바뀌었다
        let other = root.join("other");
        write(&other.join("a.zs"), "other-a");
        write(&other.join("b.zs"), "other-b");
        std::fs::remove_dir_all(dir.join("scripts")).unwrap();
        let st = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(dir.join("scripts")).arg(&other).output();
        if st.is_ok_and(|o| o.status.success()) {
            assert!(restore_files(&root, &dir, &r).unwrap_err().contains("링크"));
            restore_files(&root, &dir, &Record { outside: vec![], ..r.clone() }).unwrap(); // 없던 파일만 있는 기록: 링크 안의 파일은 두고 성공
            assert_eq!((read(&other, "a.zs").unwrap(), read(&other, "b.zs").unwrap()), ("other-a".into(), "other-b".into()));
            assert!(take_with(&root, &dir, &how(true, &strings(&["scripts/a.zs"]), 100)).unwrap_err().contains("링크"));
            let _ = std::fs::remove_dir(dir.join("scripts")); // 정션만 없앤다
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    // 모드팩 파일 목록도 기록하고 되돌린다. 목록만 바뀌어도 자동 기록을 남긴다. 목록을 모르는 옛 기록으로 되돌리면 unsure를 적는다
    #[test]
    fn pack_file_lists_follow_the_mods() {
        let root = tmp("tracks");
        let dir = root.join("instances/a");
        let (pack, manual) = (dir.join(TRACKS[0]), dir.join(TRACKS[1]));
        write(&dir.join("mods/a-1.jar"), "a1");
        let none = rec(&root, &dir, "모드팩 아님");
        let v1 = "\u{feff}{ \"files\": [\"mods/a-1.jar\"] }"; // 글자 그대로 돌아와야 한다
        write(&pack, v1);
        assert!(matches!(take(&root, "a", &dir, "x", true, vec![]).unwrap(), Taken::Made(_)), "목록만 달라도 기록해야 해요");
        let one = rec(&root, &dir, "v1");
        let update = || {
            write(&pack, r#"{"files":["mods/a-2.jar"],"overrides":[]}"#);
            write(&manual, "[]");
            write(&dir.join("mods/a-2.jar"), "a2");
        };
        update();
        rollback_to(&root, &dir, one.time).unwrap();
        assert_eq!((read(&dir, TRACKS[0]).as_deref(), manual.exists(), dir.join("mods/a-2.jar").exists()), (Some(v1), false, false));
        update();
        rollback_to(&root, &dir, none.time).unwrap();
        assert!(!pack.exists() && !manual.exists());
        // 옛 기록: 있는 목록에 표시만 더하고, 목록이 없으면 만들지 않는다
        let old = Record { v: 1, tracks: Default::default(), ..one.clone() };
        restore_files(&root, &dir, &old).unwrap();
        assert!(!pack.exists());
        update();
        restore_files(&root, &dir, &old).unwrap();
        assert_eq!(crate::core::jsonfile::read_json_value(&pack).unwrap(), json!({ "files": ["mods/a-2.jar"], "overrides": [], "unsure": true }));
        let _ = std::fs::remove_dir_all(&root);
    }

    // 되돌리기가 중간에 멈추면 목록에 unsure가 남아 있고, 같은 기록으로 다시 되돌리면 끝까지 맞춰진다
    #[test]
    fn half_done_restore_converges() {
        let root = tmp("half");
        let dir = root.join("instances/a");
        let v1 = r#"{"files":["mods/a-1.jar"]}"#;
        write(&dir.join(TRACKS[0]), v1);
        write(&dir.join("mods/a-1.jar"), "a1");
        write(&dir.join("config/a.toml"), "1");
        let r = rec(&root, &dir, "v1");
        write(&dir.join(TRACKS[0]), r#"{"files":["mods/a-2.jar"]}"#);
        std::fs::remove_file(dir.join("mods/a-1.jar")).unwrap();
        write(&dir.join("mods/a-2.jar"), "a2");
        std::fs::create_dir_all(dir.join("mods/a-1.jar/x")).unwrap(); // 놓을 자리에 폴더
        assert!(rollback_to(&root, &dir, r.time).is_err());
        assert_eq!(crate::core::jsonfile::read_json_value(&dir.join(TRACKS[0])).unwrap(), json!({ "files": ["mods/a-2.jar"], "unsure": true }));
        std::fs::remove_dir_all(dir.join("mods/a-1.jar")).unwrap();
        // 치우지 못하는 새 모드가 있으면 나머지는 되돌리고 실패를 알린다 (성공이라고 하지 않는다)
        write(&dir.join("mods/a-3.jar"), "a3");
        write(&dir.join("config/a.toml"), "22");
        let held = hold(&dir.join("mods/a-3.jar"));
        assert!(rollback_to(&root, &dir, r.time).unwrap_err().contains("a-3.jar"));
        assert_eq!((read(&dir, "config/a.toml").as_deref(), read(&dir, "mods/a-1.jar").as_deref()), (Some("1"), Some("a1")));
        drop(held);
        rollback_to(&root, &dir, r.time).unwrap();
        assert_eq!((read(&dir, TRACKS[0]).as_deref(), dir.join("mods/a-3.jar").exists()), (Some(v1), false));
        let _ = std::fs::remove_dir_all(&root);
    }

    // 파일이 너무 많아 잘린 기록: 담지 못한 폴더의 파일은 되돌릴 때 치우지 않는다. 다 담은 폴더(mods)의 새 파일은 치운다. 업데이트 전 기록은 잘리면 실패한다.
    #[test]
    fn truncated_record_keeps_unknown_files() {
        let root = tmp("cut");
        let dir = root.join("instances/a");
        for p in ["mods/a.jar", "config/1.toml", "config/2.toml", "config/3.toml", "shaderpacks/my.zip"] {
            write(&dir.join(p), p);
        }
        assert!(take_with(&root, &dir, &how(true, &[], 3)).unwrap_err().contains("너무 많아서"));
        assert!(list_records(&root, "a").is_empty());
        let r = take_with(&root, &dir, &how(false, &[], 3)).unwrap();
        assert!(r.truncated && list_records(&root, "a")[0].truncated && r.files.len() == 3);
        write(&dir.join("mods/new.jar"), "new");
        std::fs::remove_file(dir.join("config/1.toml")).unwrap();
        rollback_to(&root, &dir, r.time).unwrap();
        assert!(["config/1.toml", "config/3.toml", "shaderpacks/my.zip"].iter().all(|p| dir.join(p).exists()));
        assert!(!dir.join("mods/new.jar").exists());
        assert!(!take_with(&root, &dir, &how(true, &[], 5)).unwrap().truncated); // 꼭 맞으면 잘린 것이 아니다
                                                                                 // 잘렸다는 표시가 없던 옛 기록은 상한만큼 꽉 찼으면 잘린 것으로 본다
        let f = |p: &str| FileRec { path: p.into(), sha1: "0".repeat(40), size: 1, mtime: 0 };
        let full = |n: usize, v: u32| Record { v, files: [vec![f("mods/a.jar")], vec![f("config/x"); n - 1]].concat(), ..Default::default() };
        let knows = |r: Record| DIRS.map(|d| r.knows_all_in(d));
        assert_eq!(knows(full(MAX_FILES, 1)), [true, false, false, false, false, false]);
        assert_eq!(knows(full(MAX_FILES - 1, 1)), [true; 6]);
        assert_eq!(knows(full(MAX_FILES, 2)), [true; 6]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // 기록하는 중이면 업데이트 전 기록은 기다린다. 기록이 비정상 종료해도 다음 기록을 막지 않는다
    #[test]
    fn turn_waits_and_is_released_on_panic() {
        let first = Turn::get("tm-turn").unwrap();
        assert!(Turn::get("tm-turn").is_err());
        assert!(Turn::get("tm-turn-other").is_ok());
        let waiting = std::thread::spawn(|| Turn::wait("tm-turn", Duration::from_secs(20), &|| false, &|_| {}).map(drop));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!waiting.is_finished());
        drop(first);
        waiting.join().unwrap().unwrap();
        let died = std::thread::spawn(|| {
            let _turn = Turn::get("tm-turn").unwrap();
            panic!("시험용");
        });
        assert!(died.join().is_err());
        assert!(Turn::get("tm-turn").is_ok());
    }

    // 가장 오래된 기록으로 되돌릴 때, 먼저 남기는 "되돌리기 전" 기록이 그것을 밀어내 지우지 않는다
    #[test]
    fn record_being_restored_is_not_pruned() {
        let root = tmp("keepone");
        let dir = root.join("instances/a");
        write(&dir.join("config/a.toml"), "first");
        let first = rec(&root, &dir, "처음");
        write(&dir.join("config/a.toml"), "later");
        for _ in 1..KEEP_RECENT {
            rec(&root, &dir, "그 뒤");
        }
        take_with(&root, &dir, &How { keep: Some(first.time), ..how(false, &[], 10) }).unwrap();
        rollback_to(&root, &dir, first.time).unwrap();
        assert_eq!(read(&dir, "config/a.toml").as_deref(), Some("first"));
        let _ = std::fs::remove_dir_all(&root);
    }

    // 여러 줄로 기록해도 파일 순서·지문·담지 못한 파일·잘림이 한 줄로 차례대로 한 것과 같다 (파일 수 제한에 걸리는 때 포함)
    #[cfg(windows)]
    #[test]
    fn parallel_record_matches_one_by_one() {
        let root = tmp("order");
        let dir = root.join("instances/a");
        for n in 0..40 {
            // 크기를 들쭉날쭉하게: 끝나는 순서가 목록 순서와 달라지게
            write(&dir.join(format!("mods/m{n:02}.jar")), &format!("jar{n}-{}", "x".repeat((n * 7 % 11) * 20_000)));
            write(&dir.join(format!("config/c{n:02}.toml")), &format!("toml{n}"));
            write(&dir.join(format!("scripts/s{n:02}.zs")), &format!("zs{n}"));
        }
        let touch: Vec<String> = (0..50).rev().map(|n| format!("scripts/s{n:02}.zs")).collect(); // 뒤의 10개는 없는 파일
        let held: Vec<_> = ["mods/m31.jar", "mods/m02.jar", "config/c05.toml", "scripts/s07.zs", "scripts/s33.zs"].map(|p| hold(&dir.join(p))).into();
        let sha = |p: &str| crate::game::download::sha1_file(&dir.join(p));
        for limit in [usize::MAX, 57, 25] {
            let scan = scan_files(&dir, limit);
            let (mut files, mut skipped) = (vec![], vec![]);
            for f in &scan.files {
                match sha(&f.0) {
                    Some(s) => files.push((f.0.clone(), s, f.2)),
                    None => skipped.push(f.0.clone()),
                }
            }
            let mut outside = vec![];
            for p in touch.iter().filter(|p| dir.join(p).exists()) {
                match sha(p) {
                    Some(s) => outside.push((p.clone(), s)),
                    None => skipped.push(p.clone()),
                }
            }
            for _ in 0..3 {
                let r = take_with(&root, &dir, &how(false, &touch, limit)).unwrap();
                assert_eq!(r.files.iter().map(|f| (f.path.clone(), f.sha1.clone(), f.size)).collect::<Vec<_>>(), files);
                assert_eq!(r.outside.iter().map(|f| (f.path.clone(), f.sha1.clone())).collect::<Vec<_>>(), outside);
                assert_eq!((&r.skipped, r.truncated), (&skipped, scan.cut));
                assert_eq!(r.absent, touch.iter().filter(|p| !dir.join(p).exists()).cloned().collect::<Vec<_>>());
            }
        }
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }

    // 같은 내용의 파일이 많아도 모두 담고, store에는 한 벌만 남으며 그 몸은 목록에서 맨 앞 파일의 것이다
    #[test]
    fn many_same_files_keep_the_first_body() {
        let root = tmp("samemany");
        let dir = root.join("instances/a");
        let text = |g: usize| format!("group{g}-{}", "y".repeat(60_000));
        for g in 0..24 {
            for n in 0..6 {
                write(&dir.join(format!("mods/g{g:02}-{n}.jar")), &text(g));
            }
            write(&dir.join(format!("config/g{g:02}.toml")), &text(g));
        }
        let r = take_with(&root, &dir, &how(true, &[], 1000)).unwrap();
        assert_eq!((r.files.len(), r.skipped.len()), (24 * 7, 0));
        let store = dedup::store_dir(&root);
        let n: usize = std::fs::read_dir(&store).unwrap().flatten().map(|d| std::fs::read_dir(d.path()).unwrap().count()).sum();
        assert_eq!(n, 24);
        for g in 0..24 {
            let sha = &r.files.iter().find(|f| f.path == format!("mods/g{g:02}-0.jar")).unwrap().sha1;
            let body = |p: &Path| dedup::file_info(p).unwrap().0;
            assert_eq!(body(&store_path(&store, sha)), body(&dir.join(format!("mods/g{g:02}-0.jar"))), "{g}번째 묶음");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    // 잠긴 파일이 많아도 업데이트 전 기록은 정해진 시간만 다시 해 보고(파일마다 기다리지 않고), 목록 순서대로 앞의 3개 이름을 알린다
    #[cfg(windows)]
    #[test]
    fn many_locked_files_share_one_wait() {
        let root = tmp("manylocked");
        let dir = root.join("instances/a");
        for n in 0..60 {
            write(&dir.join(format!("mods/m{n:02}.jar")), &format!("jar{n}"));
        }
        let held: Vec<_> = (0..60).filter(|n| n % 2 == 1).map(|n| hold(&dir.join(format!("mods/m{n:02}.jar")))).collect();
        let began = std::time::Instant::now();
        let e = take_with(&root, &dir, &how(true, &[], 100)).unwrap_err();
        let took = began.elapsed();
        assert!(e.contains(": mods/m01.jar, mods/m03.jar, mods/m05.jar 외 27개 — "), "{e}");
        // 다 합쳐 3초쯤 기다린다. 파일마다 기다리면 30개 × 3초 = 90초라 PC가 바빠도 갈린다
        assert!(took >= Duration::from_millis(RETRY_MS.iter().sum()) && took < Duration::from_secs(60), "{took:?}");
        assert!(list_records(&root, "a").is_empty());
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }

    // 저장하다 실패한 파일도 목록 순서대로 적는다 (담는 폴더 안의 것 먼저, 그다음 밖의 것)
    #[test]
    fn store_failures_keep_list_order() {
        let root = tmp("putfail");
        let dir = root.join("instances/a");
        for n in 0..30 {
            write(&dir.join(format!("config/c{n:02}.toml")), &format!("toml{n}"));
        }
        write(&dir.join("scripts/a.zs"), "zs-a");
        write(&dir.join("scripts/b.zs"), "zs-b");
        let bad = ["config/c03.toml", "config/c11.toml", "config/c27.toml", "scripts/a.zs"];
        for p in bad {
            // 저장할 자리에 폴더가 있어서 넣지 못한다
            let sha = crate::game::download::sha1_file(&dir.join(p)).unwrap();
            std::fs::create_dir_all(store_path(&dedup::store_dir(&root), &sha).join("x")).unwrap();
        }
        let touch = strings(&["scripts/b.zs", "scripts/a.zs"]);
        let r = take_with(&root, &dir, &how(false, &touch, 100)).unwrap();
        assert_eq!(r.skipped, bad);
        assert_eq!((r.files.len(), r.outside.iter().map(|f| f.path.as_str()).collect::<Vec<_>>()), (27, vec!["scripts/b.zs"]));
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
            let files = scan_files(&dir, 10).files;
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
        let bad = Record { v: 1, time: 1, files: vec![FileRec { path: "../evil.txt".into(), sha1: "0".repeat(40), size: 1, mtime: 0 }], ..Default::default() };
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
            let files = gather(&instance::dir_of(&i.id), None, &[], usize::MAX).files;
            let first = t.elapsed();
            let t = std::time::Instant::now();
            // 다음 기록: 지난 기록의 크기·시각으로 지문을 다시 쓴다 (런처를 다시 켠 뒤와 같은 조건)
            let prev = Record { files: files.iter().map(|f| f.0.clone()).collect(), ..Default::default() };
            let again = gather(&instance::dir_of(&i.id), Some(&prev), &[], usize::MAX).files;
            assert!(again.iter().zip(&files).all(|(a, b)| a.0 == b.0));
            let bytes: u64 = files.iter().map(|f| f.0.size).sum();
            let jars = files.iter().filter(|f| linkable(&f.0.path)).count();
            assert_eq!(files.len(), again.len());
            assert!(files.iter().all(|f| safe_rel(&f.0.path)));
            println!("{}: 파일 {} (링크 가능 {jars}) · {} MB · 처음 {:.1}초 · 다시 {:.2}초", i.name, files.len(), bytes / 1_048_576, first.as_secs_f32(), t.elapsed().as_secs_f32());
        }
    }
}
