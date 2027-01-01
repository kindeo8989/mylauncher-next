// 직접 받아야 하는 파일: CurseForge에서 만든 사람이 런처 받기를 막아 둔 모드.
// 런처가 대신 받지 않는다. 사용자가 브라우저로 받으면, 다운로드 폴더에서 찾아 인스턴스에 넣어 준다 (프리즘 런처와 같은 방식).
//  - 목록은 인스턴스의 .mylauncher-manual.json에 적어 둔다 (모드팩이 덮어쓸 수 없는 이름).
//  - 다운로드 폴더의 맨 위 파일만 본다. 이름이 같거나(브라우저가 "(1)"을 붙여도 되게) 크기가 같은 파일을 후보로 삼고,
//    지문(sha1)이 맞을 때만 저절로 가져온다.
//  - 지문을 모르는 파일은 저절로 가져오지 않는다 (이름만 같은 아무 파일이나 넣을 수 있어서, L-14). 이름이 정확히 같은 파일을 "후보"로 화면에 보이고,
//    사용자가 [넣기]를 누르면 (packs_manual_accept) 그때 후보의 지문이 그대로인지 다시 확인하고 가져온다.
//  - 가져올 때는 .part로 복사한 뒤 그 .part의 지문을 확인하고, .jar는 악성코드 검사(mods/check/malware.rs)를 한 다음에 이름을 바꾼다.
//    흔적이 있으면 넣지 않고 .part를 지우고 알린다. 같은 파일을 3초마다 다시 시도하지 않게 이번 실행 동안 기억한다.
//  - 한 번 넣은 것은 기억한다(done). 그 뒤에 사용자가 그 모드를 끄거나 지우거나 새 버전으로 바꾸면 이름이 없어지지만, 다시 받을 파일로 보지 않는다.
//  - 넣은 모드와 같은 모드가 이미 있으면(꺼 둔 것, 사용자가 올려 둔 것) 둘이 되지 않게 정리한다 (same.rs).
//  - 다운로드 폴더의 원본은 지우지 않고 복사한다. 게임이 켜져 있거나 받는 중이면 아무것도 넣지 않는다 (목록만 보인다).
use super::same::Settle;
use super::{is_sha1, safe_rel, Trash};
use crate::core::{jsonfile, system};
use crate::game::download::{sha1_file, sha1_file_cached};
use crate::game::instance;
use crate::mods::malware::{check_jar, Verdict};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

const FILE: &str = ".mylauncher-manual.json";
const MAX_SCAN: usize = 5000;
const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024; // 모드·팩 파일이 이보다 클 일은 없다 (다운로드 폴더의 엉뚱한 큰 파일을 복사하지 않게)

// 악성코드 흔적이 있어 넣지 않은 파일: 지문 → (이름, 이유). 같은 파일을 3초마다 다시 복사·검사·알리지 않게 이번 실행 동안만 기억한다.
static REJECTED: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);

fn rejected_reason(sha1: &str) -> Option<String> {
    REJECTED.lock().unwrap().as_ref().and_then(|m| m.get(&sha1.to_lowercase()).map(|r| r.1.clone()))
}

fn reject(sha1: &str, name: &str, why: &str) {
    REJECTED.lock().unwrap().get_or_insert_with(HashMap::new).insert(sha1.to_lowercase(), (name.to_string(), why.to_string()));
}

// 지문을 모르는 항목에 맞는 다운로드 폴더의 파일 (사용자가 눌러야 넣는다)
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Candidate {
    pub name: String,
    pub folder: String,
    pub size: u64,
    pub modified: u64, // 고친 시각 (ms)
    pub sha1: String,  // 지금 다운로드 폴더에 있는 그 파일의 지문
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Blocked {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub imported: Vec<String>,
    pub skipped: Vec<String>, // 사용자가 넣어 둔 같은 모드가 더 새 버전이라 넣지 않은 것
    pub candidates: Vec<Candidate>,
    pub blocked: Vec<Blocked>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    pub name: String,
    pub folder: String, // mods | resourcepacks | shaderpacks
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    // 만든 사람의 GitHub 저장소 주소 (모드 페이지에 적혀 있을 때만). 직접 받을 때 참고용 링크.
    #[serde(rename = "sourceUrl")]
    pub source_url: Option<String>,
    // 지난 버전의 파일인데 버전을 고정해서 남긴 것: 받을 것이 아니라 "모드팩 파일"이라는 기억이다 (고정을 풀면 다음 업데이트가 치운다)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
    // 한 번 넣은 적이 있다: 지금 없으면 사용자가 지웠거나 다른 파일로 바꾼 것이다
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
}

impl Item {
    fn target(&self, dir: &Path) -> Option<PathBuf> {
        if self.name.contains(['/', '\\']) || !["mods", "resourcepacks", "shaderpacks"].contains(&self.folder.as_str()) {
            return None;
        }
        Some(dir.join(safe_rel(&format!("{}/{}", self.folder, self.name))?))
    }

    pub(super) fn rel(&self) -> String {
        format!("{}/{}", self.folder, self.name)
    }

    // 인스턴스에 있다 (꺼 둔 것 포함)
    fn present(&self, dir: &Path) -> bool {
        self.target(dir).is_some_and(|t| t.exists() || off_name(&t).exists())
    }

    // 아직 받아야 한다
    pub(super) fn waiting(&self, dir: &Path) -> bool {
        !self.kept && !self.done && !self.present(dir)
    }

    // 목록에 적힌 것과 다른 파일인가 (사용자가 같은 이름의 다른 파일로 바꿨다). 지문도 크기도 모르면 이름을 믿는다.
    pub(super) fn differs(&self, file: &Path) -> bool {
        match known_sha1(self) {
            Some(want) => !sha1_file(file).is_some_and(|got| got.eq_ignore_ascii_case(want)),
            None => self.size.is_some_and(|s| std::fs::metadata(file).map(|m| m.len()).ok() != Some(s)),
        }
    }
}

fn off_name(target: &Path) -> PathBuf {
    let mut p = target.as_os_str().to_owned();
    p.push(".disabled");
    p.into()
}

// 목록에 적힌 것 전부 (이미 넣은 것도). 안전하지 않은 이름은 뺀다.
pub(super) fn listed(dir: &Path) -> Vec<Item> {
    let list: Vec<Item> = jsonfile::read_json(&dir.join(FILE)).unwrap_or_default();
    list.into_iter().filter(|i| i.target(dir).is_some()).collect()
}

pub fn save(dir: &Path, items: &[Value]) {
    write(dir, items.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect());
}

// 지금 인스턴스에 있는 파일을 "넣은 적 있음"으로 적는다. 사용자가 모드를 바꾸는 명령이 인스턴스를 잡을 때(content::lock_for_edit) 부른다: 바꾼 뒤에는 이름이 달라져서 알 수 없다.
pub fn note_present(dir: &Path) {
    mark_done(dir, &[]);
}

// names: 방금 넣은 (폴더, 이름). 이미 다른 것으로 정리되어 없을 수도 있다
fn mark_done(dir: &Path, names: &[(&str, &str)]) {
    static ONE: Mutex<()> = Mutex::new(()); // 모드 명령끼리는 서로 막지 않아서, 읽고 다시 쓰는 사이에 겹치지 않게
    let _g = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let mut list = listed(dir);
    let mut changed = false;
    for i in list.iter_mut().filter(|i| !i.done && !i.kept) {
        i.done = names.contains(&(i.folder.as_str(), i.name.as_str())) || i.present(dir);
        changed |= i.done;
    }
    if changed {
        write(dir, list);
    }
}

fn write(dir: &Path, list: Vec<Item>) {
    if list.is_empty() {
        let _ = std::fs::remove_file(dir.join(FILE));
    } else {
        let _ = jsonfile::write_json(&dir.join(FILE), &list, true);
    }
}

// 아직 인스턴스에 없는 파일들
pub fn pending(dir: &Path) -> Vec<Item> {
    listed(dir)
        .into_iter()
        .filter(|i| i.waiting(dir))
        .map(|mut i| {
            i.url = i.url.map(|u| download_page(&u));
            // 파일에 적힌 소스 주소는 믿지 않고, GitHub 저장소 주소만 다시 만들어 쓴다
            i.source_url = i.source_url.and_then(|s| super::github::repo_of(&s)).map(|(o, r)| format!("https://github.com/{o}/{r}"));
            i
        })
        .collect()
}

// CurseForge의 파일 설명 페이지(…/files/123) 주소를 받기 페이지(…/download/123)로 바꾼다.
// 받기 페이지는 열면 몇 초 뒤 브라우저가 알아서 받기 시작한다. (예전에 저장된 목록의 주소도 여기서 바뀐다)
pub fn download_page(url: &str) -> String {
    match url.rsplit_once("/files/") {
        Some((head, id)) if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => format!("{head}/download/{id}"),
        _ => url.to_string(),
    }
}

// 다운로드 폴더(맨 위)의 파일 목록: (경로, 이름, 크기)
fn scan(downloads: &Path) -> Vec<(PathBuf, String, u64)> {
    let Ok(rd) = std::fs::read_dir(downloads) else { return vec![] };
    rd.flatten()
        .take(MAX_SCAN)
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (e.path(), e.file_name().to_string_lossy().to_string(), m.len()))
        })
        .collect()
}

fn known_sha1(item: &Item) -> Option<&str> {
    item.sha1.as_deref().filter(|s| is_sha1(s))
}

// 지문을 아는 항목에 맞는 파일을 찾는다 (지문이 맞는 것만). 이미 넣지 않기로 한 파일은 건너뛴다.
fn find(item: &Item, want: &str, files: &[(PathBuf, String, u64)]) -> Option<PathBuf> {
    let ext = Path::new(&item.name).extension().map(|e| e.to_string_lossy().to_lowercase());
    files
        .iter()
        .filter(|(p, name, size)| {
            let same_ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()) == ext;
            *size <= MAX_FILE_BYTES && same_ext && (name == &item.name || item.size == Some(*size))
        })
        .find(|(p, _, _)| sha1_file_cached(p).is_some_and(|got| got.eq_ignore_ascii_case(want)))
        .map(|(p, _, _)| p.clone())
}

// 지문을 모르는 항목의 후보: 이름이 정확히 같은 파일 (크기를 알면 크기도 같아야 한다)
fn find_candidate(item: &Item, files: &[(PathBuf, String, u64)]) -> Option<(PathBuf, u64)> {
    files.iter().find(|(_, name, size)| name == &item.name && *size <= MAX_FILE_BYTES && item.size.is_none_or(|s| s == *size)).map(|(p, _, size)| (p.clone(), *size))
}

fn modified_ms(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

enum Put {
    Done,
    Blocked(String), // 악성코드 흔적 (이유)
}

// 원본을 .part로 복사하고, 그 .part의 지문이 expect와 같은지 확인하고, .jar면 악성코드 검사를 한 뒤 이름을 바꾼다.
// 확인한 뒤에는 .part를 그대로 바꾸므로(다시 읽지 않음) 확인과 넣기 사이에 원본이 바뀌어도 상관없다.
fn put(item: &Item, target: &Path, src: &Path, expect: &str) -> Result<Put, String> {
    let parent = target.parent().ok_or("넣을 폴더를 찾지 못했어요.")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    // 복사 도중에 꺼져도 반쪽 파일이 모드 폴더에 남지 않게 임시 이름으로 복사한 뒤 바꾼다
    let tmp = parent.join(format!("{}.part", item.name));
    let cleanup = |e: String| {
        let _ = std::fs::remove_file(&tmp);
        Err(e)
    };
    if std::fs::copy(src, &tmp).is_err() {
        return cleanup("파일을 복사하지 못했어요.".into());
    }
    if !sha1_file(&tmp).is_some_and(|got| got.eq_ignore_ascii_case(expect)) {
        return cleanup("다운로드 폴더의 파일이 바뀌었어요. 다시 확인해 주세요.".into());
    }
    if item.name.to_lowercase().ends_with(".jar") {
        // 악성코드 흔적 검사 (T): 다 확인하지 못한 것(Incomplete)은 막지 않는다
        if let Verdict::Found(why) = check_jar(&tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Ok(Put::Blocked(why));
        }
    }
    if std::fs::rename(&tmp, target).is_err() {
        return cleanup("파일을 넣지 못했어요.".into());
    }
    Ok(Put::Done)
}

// 넣고, 같은 모드가 이미 있으면 정리하고(same.rs), 넣은 적 있다고 적는다. 거짓이면 사용자가 넣어 둔 더 새 버전을 남기고 이 파일은 넣지 않았다.
fn put_settled(dir: &Path, item: &Item, target: &Path, src: &Path, expect: &str, id: Option<&str>, trash: Trash) -> Result<(Put, bool), String> {
    let inst = id.and_then(instance::read).unwrap_or_default();
    let is_mod = item.folder == "mods";
    let before = if is_mod { super::before_mods(dir, &inst.mc_version, &inst.loader) } else { vec![] };
    let done = put(item, target, src, expect)?;
    if matches!(done, Put::Blocked(_)) {
        return Ok((done, false));
    }
    let mut used = true;
    if is_mod {
        let pins = id.map(crate::mods::pins::pack_guard);
        let pinned = |r: &str| pins.as_ref().is_some_and(|p| p.covers(r));
        let settle = Settle { dir, mc: &inst.mc_version, loader: &inst.loader, before: &before, pinned: &pinned, known: &|_| true, new_mc: false, trash };
        match settle.run(&[item.rel()]) {
            Ok(s) => used = s.unused.is_empty(),
            Err(e) => {
                let _ = std::fs::remove_file(target); // 켜진 채로 둘이 남지 않게. 다음에 다시 해 본다
                return Err(e);
            }
        }
    }
    mark_done(dir, &[(&item.folder, &item.name)]);
    Ok((done, used))
}

fn on_blocked(item: &Item, sha1: &str, why: &str, id: Option<&str>) {
    reject(sha1, &item.name, why);
    if let Some(id) = id {
        crate::mods::malware::notify(id, &[(item.name.clone(), why.to_string(), crate::mods::malware::Fate::NotAdded)]);
    }
}

// 다운로드 폴더에서 찾아 인스턴스로 복사한다. write가 거짓이면(게임이 켜져 있는 등) 아무것도 넣지 않고 후보만 알린다.
// id는 악성코드를 찾았을 때 알릴 인스턴스 (시험에서는 없음).
pub fn import_from(dir: &Path, downloads: &Path, write: bool, id: Option<&str>) -> Outcome {
    import_with(dir, downloads, write, id, system::move_to_trash)
}

pub(super) fn import_with(dir: &Path, downloads: &Path, write: bool, id: Option<&str>, trash: Trash) -> Outcome {
    let files = scan(downloads);
    let mut out = Outcome::default();
    let list = pending(dir);
    for item in &list {
        let Some(target) = item.target(dir) else { continue };
        if let Some(want) = known_sha1(item) {
            if !write || rejected_reason(want).is_some() {
                continue;
            }
            let Some(src) = find(item, want, &files) else { continue };
            match put_settled(dir, item, &target, &src, want, id, trash) {
                Ok((Put::Done, true)) => out.imported.push(item.name.clone()),
                Ok((Put::Done, false)) => out.skipped.push(item.name.clone()),
                Ok((Put::Blocked(why), _)) => on_blocked(item, want, &why, id),
                Err(_) => {}
            }
        } else if let Some((src, size)) = find_candidate(item, &files) {
            // 지문을 모르는 파일은 넣지 않고 후보로만 알린다
            let Some(sha1) = sha1_file_cached(&src) else { continue };
            if rejected_reason(&sha1).is_none() {
                out.candidates.push(Candidate { name: item.name.clone(), folder: item.folder.clone(), size, modified: modified_ms(&src), sha1 });
            }
        }
    }
    let names: Vec<&str> = list.iter().map(|i| i.name.as_str()).collect();
    out.blocked =
        REJECTED.lock().unwrap().as_ref().map(|m| m.values().filter(|(n, _)| names.contains(&n.as_str())).map(|(n, r)| Blocked { name: n.clone(), reason: r.clone() }).collect()).unwrap_or_default();
    out.blocked.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

// 사용자가 후보의 [넣기]를 눌렀을 때: 목록에서 그 항목을 다시 찾고, 다운로드 폴더의 파일 지문이 후보와 그대로일 때만 넣는다.
// 화면에서 온 이름은 믿지 않고 목록에 있는 항목만 쓴다.
pub fn accept(dir: &Path, downloads: &Path, name: &str, folder: &str, sha1: &str, id: Option<&str>) -> Result<Option<String>, String> {
    if !is_sha1(sha1) {
        return Err("지문이 올바르지 않아요.".into());
    }
    let item = pending(dir).into_iter().find(|i| i.name == name && i.folder == folder && known_sha1(i).is_none()).ok_or("이 파일은 목록에 없거나 이미 넣었어요.")?;
    let target = item.target(dir).ok_or("넣을 위치가 올바르지 않아요.")?;
    let files = scan(downloads);
    let (src, _) = find_candidate(&item, &files).ok_or("다운로드 폴더에서 이 파일을 찾지 못했어요.")?;
    if !sha1_file(&src).is_some_and(|got| got.eq_ignore_ascii_case(sha1)) {
        return Err("다운로드 폴더의 파일이 바뀌었어요. 다시 확인해 주세요.".into());
    }
    match put_settled(dir, &item, &target, &src, sha1, id, system::move_to_trash)? {
        (Put::Done, true) => Ok(None),
        (Put::Done, false) => Err("이미 더 새 버전이 들어 있어서 넣지 않았어요.".into()),
        (Put::Blocked(why), _) => {
            on_blocked(&item, sha1, &why, id);
            Ok(Some(why))
        }
    }
}

fn view(dir: &Path, o: Outcome) -> Value {
    json!({ "ok": true, "imported": o.imported, "skipped": o.skipped, "remaining": pending(dir), "candidates": o.candidates, "blocked": o.blocked })
}

fn dir_for(id: &str) -> Option<PathBuf> {
    instance::read(id).map(|_| instance::dir_of(id))
}

#[tauri::command]
pub async fn packs_manual_list(id: String) -> Value {
    match dir_for(&id) {
        Some(d) => view(&d, Outcome::default()),
        None => json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }),
    }
}

#[tauri::command]
pub async fn packs_manual_import(app: AppHandle, id: String) -> Value {
    let Some(dir) = dir_for(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let Ok(downloads) = app.path().download_dir() else { return json!({ "ok": false, "error": "다운로드 폴더를 찾지 못했어요." }) };
    // 게임이 켜져 있거나 받는 중, 파일을 바꾸는 중이면 넣지 않는다 (후보 목록만 보인다). 이 칸이 열려 있는 동안 3초마다 불리므로 오류로 알리지 않는다.
    let lock = crate::game::lock_instance(&id).ok();
    let busy = lock.is_none();
    let d = dir.clone();
    let iid = id.clone();
    let out = tauri::async_runtime::spawn_blocking(move || import_from(&d, &downloads, !busy, Some(&iid))).await.unwrap_or_default();
    drop(lock);
    let mut v = view(&dir, out);
    v["busy"] = json!(busy);
    v
}

// 후보의 [넣기]: 이름·폴더·지문을 받아 목록에서 항목을 다시 찾고 넣는다. 악성코드 흔적이 있으면 넣지 않고 blocked에 이유를 적는다.
#[tauri::command]
pub async fn packs_manual_accept(app: AppHandle, id: String, name: String, folder: String, sha1: String) -> Value {
    let Some(dir) = dir_for(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let Ok(downloads) = app.path().download_dir() else { return json!({ "ok": false, "error": "다운로드 폴더를 찾지 못했어요." }) };
    let Ok(lock) = crate::game::lock_instance(&id) else { return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이라 지금은 넣을 수 없어요." }) };
    let d = dir.clone();
    let iid = id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || accept(&d, &downloads, &name, &folder, &sha1, Some(&iid))).await;
    drop(lock);
    match r {
        // 화면은 이어서 목록(packs_manual_import)을 다시 불러 후보·남은 것을 고친다
        Ok(Ok(None)) => json!({ "ok": true, "accepted": true }),
        Ok(Ok(Some(why))) => json!({ "ok": true, "accepted": false, "reason": why }),
        Ok(Err(e)) => json!({ "ok": false, "error": e }),
        Err(_) => json!({ "ok": false, "error": "넣지 못했어요." }),
    }
}

// 아직 못 받은 파일의 페이지를 브라우저로 모두 연다 (CurseForge 주소만).
#[tauri::command]
pub async fn packs_manual_open_all(app: AppHandle, id: String) -> Value {
    use tauri_plugin_opener::OpenerExt;
    let Some(dir) = dir_for(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let mut opened = 0;
    for item in pending(&dir) {
        let Some(url) = item.url.filter(|u| super::https_host_in(u, &["www.curseforge.com"])) else { continue };
        if app.opener().open_url(url, None::<&str>).is_ok() {
            opened += 1;
            tokio::time::sleep(std::time::Duration::from_millis(400)).await; // 브라우저가 탭을 순서대로 열게 조금씩 쉰다
        }
    }
    json!({ "ok": true, "opened": opened })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha1::Digest;

    fn sha(b: &[u8]) -> String {
        hex::encode(sha1::Sha1::digest(b))
    }

    fn tempfile_dir(base: &Path, name: &str) -> PathBuf {
        let p = base.join(name);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, b) in entries {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn unknown_sha1_files_are_candidates_until_accepted() {
        let d = std::env::temp_dir().join(format!("mln-manual-cand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (inst, dl) = (d.join("inst"), d.join("dl"));
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        save(&inst, &[json!({ "name": "c.zip", "folder": "shaderpacks" }), json!({ "name": "m.jar", "folder": "mods" })]);
        let good = zip_of(&[("a/Main.class", b"hello")]);
        std::fs::write(dl.join("c.zip"), b"ccc").unwrap();
        std::fs::write(dl.join("m.jar"), &good).unwrap();
        // 지문을 모르면 저절로 넣지 않는다: 후보로만
        let o = import_from(&inst, &dl, true, None);
        assert!(o.imported.is_empty());
        assert_eq!(o.candidates.len(), 2);
        assert!(!inst.join("shaderpacks").join("c.zip").exists());
        let c = o.candidates.iter().find(|c| c.name == "c.zip").unwrap();
        assert_eq!((c.size, c.sha1.clone()), (3, sha(b"ccc")));
        // 후보를 보인 뒤 다운로드 폴더의 파일이 바뀌면 넣지 않는다
        std::fs::write(dl.join("c.zip"), b"zzz").unwrap();
        assert!(accept(&inst, &dl, "c.zip", "shaderpacks", &c.sha1, None).unwrap_err().contains("바뀌었어요"));
        assert!(!inst.join("shaderpacks").join("c.zip").exists() && !inst.join("shaderpacks").join("c.zip.part").exists());
        // 목록에 없는 이름·폴더, 이상한 지문은 거부
        assert!(accept(&inst, &dl, "x.zip", "shaderpacks", &c.sha1, None).is_err());
        assert!(accept(&inst, &dl, "c.zip", "mods", &c.sha1, None).is_err());
        assert!(accept(&inst, &dl, "c.zip", "shaderpacks", "abc", None).is_err());
        // 그대로면 넣는다 (원본은 남는다)
        std::fs::write(dl.join("c.zip"), b"ccc").unwrap();
        assert_eq!(accept(&inst, &dl, "c.zip", "shaderpacks", &c.sha1, None).unwrap(), None);
        assert_eq!(std::fs::read(inst.join("shaderpacks").join("c.zip")).unwrap(), b"ccc");
        assert!(dl.join("c.zip").exists());
        // 게임이 켜져 있어 write=false면 가져오지 않는다
        let o = import_from(&inst, &dl, false, None);
        assert!(o.imported.is_empty() && o.candidates.len() == 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn malware_in_manual_jar_is_not_imported_and_not_retried() {
        let d = std::env::temp_dir().join(format!("mln-manual-mal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (inst, dl) = (d.join("inst"), d.join("dl"));
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        // 알려진 서버 주소가 든 class가 있는 jar (지문을 아는 항목 / 모르는 항목 둘 다)
        let evil = zip_of(&[("a/Evil.class", b"...85.217.144.130...")]);
        std::fs::write(dl.join("known.jar"), &evil).unwrap();
        std::fs::write(dl.join("unknown.jar"), zip_of(&[("a/Evil.class", b"x 85.217.144.130 y")])).unwrap();
        save(&inst, &[json!({ "name": "known.jar", "folder": "mods", "sha1": sha(&evil), "size": evil.len() }), json!({ "name": "unknown.jar", "folder": "mods" })]);
        let o = import_from(&inst, &dl, true, None);
        assert!(o.imported.is_empty());
        assert!(!inst.join("mods").join("known.jar").exists() && !inst.join("mods").join("known.jar.part").exists());
        assert_eq!(o.blocked.len(), 1);
        assert_eq!(o.candidates.len(), 1); // 후보까지는 보이고, 눌러 보면 거부된다
        let c = &o.candidates[0];
        let r = accept(&inst, &dl, "unknown.jar", "mods", &c.sha1, None).unwrap();
        assert!(r.is_some_and(|w| w.contains("서버 주소")));
        assert!(!inst.join("mods").join("unknown.jar").exists() && !inst.join("mods").join("unknown.jar.part").exists());
        assert!(dl.join("known.jar").exists() && dl.join("unknown.jar").exists()); // 원본은 그대로
                                                                                   // 다시 불러도 같은 파일을 또 복사·검사하지 않고, 후보에서도 빠지고, 알림에 이름이 남는다
        let o = import_from(&inst, &dl, true, None);
        assert!(o.imported.is_empty() && o.candidates.is_empty());
        assert_eq!(o.blocked.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), vec!["known.jar", "unknown.jar"]);
        // 깨끗한 jar는 지문이 맞으면 저절로 들어간다
        let ok = zip_of(&[("a/Main.class", b"hello")]);
        std::fs::write(dl.join("good.jar"), &ok).unwrap();
        save(&inst, &[json!({ "name": "good.jar", "folder": "mods", "sha1": sha(&ok) })]);
        assert_eq!(import_from(&inst, &dl, true, None).imported, vec!["good.jar"]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn imports_only_verified_files() {
        let d = std::env::temp_dir().join(format!("mln-manual-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (inst, dl) = (d.join("inst"), d.join("dl"));
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        save(
            &inst,
            &[
                json!({ "name": "a.jar", "folder": "mods", "url": "https://www.curseforge.com/x", "sha1": sha(b"aaa"), "size": 3 }),
                json!({ "name": "b.jar", "folder": "mods", "sha1": sha(b"bbb"), "size": 3 }),
                json!({ "name": "c.zip", "folder": "shaderpacks" }),
                json!({ "name": "../evil.jar", "folder": "mods" }),
                json!({ "name": "d.jar", "folder": "config" }),
            ],
        );
        assert_eq!(pending(&inst).len(), 3); // 이상한 이름·폴더는 목록에서 빠진다
                                             // 소스 주소는 GitHub 저장소일 때만 남는다
        let s = tempfile_dir(&d, "src");
        save(
            &s,
            &[json!({ "name": "g.jar", "folder": "mods", "sourceUrl": "https://github.com/o/r/tree/main" }), json!({ "name": "h.jar", "folder": "mods", "sourceUrl": "https://evil.example/o/r" })],
        );
        let p = pending(&s);
        assert_eq!(p[0].source_url.as_deref(), Some("https://github.com/o/r"));
        assert_eq!(p[1].source_url, None);
        assert_eq!(download_page("https://www.curseforge.com/minecraft/mc-mods/entityculling/files/4763646"), "https://www.curseforge.com/minecraft/mc-mods/entityculling/download/4763646");
        assert_eq!(download_page("https://www.curseforge.com/minecraft/mc-mods/x/download/1"), "https://www.curseforge.com/minecraft/mc-mods/x/download/1");
        assert_eq!(download_page("https://www.curseforge.com/minecraft/mc-mods/x/files/all"), "https://www.curseforge.com/minecraft/mc-mods/x/files/all");
        std::fs::write(dl.join("a (1).jar"), b"aaa").unwrap(); // 브라우저가 이름을 바꿔도 크기·지문으로 찾는다
        std::fs::write(dl.join("b.jar"), b"xxx").unwrap(); // 이름은 같지만 지문이 다르다 → 가져오지 않는다
        std::fs::write(dl.join("c.zip"), b"ccc").unwrap(); // 지문을 모르면 저절로 넣지 않는다 (후보로만)
        let o = import_from(&inst, &dl, true, None);
        assert_eq!(o.imported, vec!["a.jar"]);
        assert_eq!(o.candidates.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["c.zip"]);
        assert_eq!(std::fs::read(inst.join("mods").join("a.jar")).unwrap(), b"aaa");
        assert!(!inst.join("shaderpacks").join("c.zip").exists() && !inst.join("mods").join("b.jar").exists());
        assert!(dl.join("a (1).jar").exists()); // 원본은 그대로
        assert_eq!(pending(&inst).iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["b.jar", "c.zip"]);
        save(&inst, &[]);
        assert!(!inst.join(FILE).exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
