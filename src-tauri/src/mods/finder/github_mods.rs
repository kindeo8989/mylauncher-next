// GitHub 모드 시험 (N, 1차): 저장소 주소 → 릴리스 목록(jar 첨부 파일) → 고른 jar를 이 인스턴스나 새 시험 인스턴스(복제)에 넣는다.
// 안전:
//  - 주소는 https://github.com/<주인>/<저장소>만. 목록은 api.github.com(인증 없음, 시간당 60번) → 10분 기억.
//  - 받는 주소는 그 저장소의 /releases/download/ 아래만, 넘어가는(리다이렉트) 곳은 github.com·*.githubusercontent.com만 (한 번씩 직접 확인).
//  - GitHub는 지문을 주지 않는다 → 받은 jar의 sha1을 <인스턴스>/.mylauncher-github.json에 적고, 같은 릴리스·파일인데 지문이 바뀌면 알린다.
//  - jar 안에 mods.toml·fabric.mod.json 등이 없으면(모드가 아니면) 넣지 않는다.
//  - 처음 받는 저장소인지 묻는 것은 화면이 한다 (주인 이름을 크게 보인다).
use crate::core::{http, jsonfile};
use crate::game::instance;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::Digest;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RECORD: &str = ".mylauncher-github.json";
const CACHE_SECS: u64 = 600;
const MAX_JAR: u64 = 256 * 1024 * 1024;
const MAX_API_BYTES: usize = 4 * 1024 * 1024;
pub const TEST_MARK: &str = "[시험] ";

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn ok_part(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

// "github.com/a/b", "https://github.com/a/b/releases", "a/b" → (a, b). 다른 사이트·이상한 글자는 거부.
pub fn parse_repo(input: &str) -> Option<(String, String)> {
    let t = input.trim().trim_end_matches('/');
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(t);
    let t = t.strip_prefix("www.").unwrap_or(t);
    let rest = match t.strip_prefix("github.com/") {
        Some(r) => r,
        None if !t.contains('.') || t.split('/').count() == 2 && !t.contains(':') => t,
        None => return None,
    };
    let mut seg = rest.split(['/', '?', '#']);
    let (owner, repo) = (seg.next()?, seg.next()?.trim_end_matches(".git"));
    (ok_part(owner) && ok_part(repo) && !owner.contains("..") && !repo.contains("..")).then(|| (owner.to_string(), repo.to_string()))
}

// 그 저장소의 릴리스 첨부 파일 주소인지
pub fn asset_url_ok(url: &str, owner: &str, repo: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let prefix = format!("/{owner}/{repo}/releases/download/").to_lowercase();
    u.scheme() == "https" && u.host_str() == Some("github.com") && u.username().is_empty() && u.password().is_none() && u.path().to_lowercase().starts_with(&prefix) && !u.path().contains("..")
}

// 받는 도중 넘어가도 되는 곳
pub fn redirect_ok(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let h = u.host_str().unwrap_or("");
    u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && (h == "github.com" || h.ends_with(".githubusercontent.com"))
}

// 릴리스 JSON → 화면용 (초안 빼고, jar 첨부 파일만, 주소 검사)
pub fn read_releases(v: &Value, owner: &str, repo: &str) -> Vec<Value> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true)
        .map(|r| {
            let assets: Vec<Value> = r["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".jar") && safe_file(n)))
                .filter(|a| a["browser_download_url"].as_str().is_some_and(|u| asset_url_ok(u, owner, repo)))
                .filter(|a| a["size"].as_u64().is_some_and(|s| s > 0 && s <= MAX_JAR))
                .map(|a| json!({ "name": a["name"], "size": a["size"], "url": a["browser_download_url"] }))
                .collect();
            json!({ "id": r["id"], "tag": r["tag_name"], "name": r["name"].as_str().filter(|n| !n.trim().is_empty()).or(r["tag_name"].as_str()), "date": r["published_at"], "prerelease": r["prerelease"] == true, "assets": assets })
        })
        .filter(|r| r["assets"].as_array().is_some_and(|a| !a.is_empty()))
        .take(20)
        .collect()
}

fn safe_file(n: &str) -> bool {
    !n.is_empty() && n.len() <= 200 && !n.starts_with('.') && !n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) && !n.contains("..")
}

type Cache = HashMap<String, (Instant, Vec<Value>)>;
static CACHE: std::sync::LazyLock<std::sync::Mutex<Cache>> = std::sync::LazyLock::new(Default::default);

async fn releases(owner: &str, repo: &str) -> Result<Vec<Value>, String> {
    let key = format!("{owner}/{repo}").to_lowercase();
    if let Some((t, v)) = CACHE.lock().unwrap().get(&key) {
        if t.elapsed() < Duration::from_secs(CACHE_SECS) {
            return Ok(v.clone());
        }
    }
    let api = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=30");
    let v = http::get_json_limited(&http::client(), &api, MAX_API_BYTES, Duration::from_secs(20)).await.map_err(|e| match e {
        http::FetchError::Status(404) => "저장소를 찾지 못했어요. 주소를 확인해 주세요 (비공개 저장소는 안 돼요).".to_string(),
        http::FetchError::Status(403 | 429) => "GitHub에 너무 자주 물어봤어요. 조금 뒤에 다시 해 주세요 (시간당 60번).".to_string(),
        e => format!("릴리스 목록을 받지 못했어요. ({e})"),
    })?;
    let list = read_releases(&v, owner, repo);
    CACHE.lock().unwrap().insert(key, (Instant::now(), list.clone()));
    Ok(list)
}

// ---- 받기 ----

async fn download(url: &str, owner: &str, repo: &str, to: &Path) -> Result<String, String> {
    if !asset_url_ok(url, owner, repo) {
        return Err("받는 주소가 올바르지 않아요.".into());
    }
    let client = http::client_no_redirect();
    let mut next = url::Url::parse(url).map_err(|e| e.to_string())?;
    let mut res = None;
    for _ in 0..5 {
        let r = client.get(next.clone()).send().await.map_err(|e| http::short_error(&e))?;
        if r.status().is_redirection() {
            let loc = r.headers().get("location").and_then(|l| l.to_str().ok()).and_then(|l| r.url().join(l).ok()).ok_or("받는 주소가 올바르지 않아요.")?;
            if !redirect_ok(loc.as_str()) {
                return Err("GitHub가 아닌 곳으로 넘어가서 받지 않았어요.".into());
            }
            next = loc;
            continue;
        }
        res = Some(r);
        break;
    }
    let res = res.ok_or("넘어가는 주소가 너무 많아요.")?;
    if !res.status().is_success() {
        return Err(format!("받지 못했어요 ({}).", res.status().as_u16()));
    }
    if res.content_length().is_some_and(|n| n > MAX_JAR) {
        return Err("파일이 너무 커요.".into());
    }
    use futures_util::StreamExt;
    use std::io::Write;
    let mut f = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let (mut h, mut total, mut stream) = (sha1::Sha1::new(), 0u64, res.bytes_stream());
    let fut = async {
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| http::short_error(&e))?;
            total += chunk.len() as u64;
            if total > MAX_JAR {
                return Err("파일이 너무 커요.".to_string());
            }
            h.update(&chunk);
            f.write_all(&chunk).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    tokio::time::timeout(Duration::from_secs(300), fut).await.map_err(|_| "너무 오래 걸려서 멈췄어요.".to_string())??;
    Ok(hex::encode(h.finalize()))
}

// jar 안에 모드 정보 파일이 있는지 (Forge·NeoForge·Fabric·Quilt·옛 Forge)
pub fn is_mod_jar(path: &Path) -> bool {
    let Ok(f) = std::fs::File::open(path) else { return false };
    let Ok(z) = zip::ZipArchive::new(f) else { return false };
    let names: Vec<&str> = z.file_names().collect();
    ["META-INF/mods.toml", "META-INF/neoforge.mods.toml", "fabric.mod.json", "quilt.mod.json", "mcmod.info"].iter().any(|n| names.contains(n))
}

// ---- 기록 ----

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Got {
    pub owner: String,
    pub repo: String,
    pub release: u64,
    pub tag: String,
    pub asset: String,
    pub file: String,
    pub sha1: String,
}

pub fn read_record(dir: &Path) -> Vec<Got> {
    read_record_checked(dir).unwrap_or_default()
}

// 고쳐서 다시 쓸 곳용: 없으면 빈 목록, 못 읽으면 Err (그때는 저장하지 않는다: 빈 목록으로 덮어 기록을 잃지 않게)
fn read_record_checked(dir: &Path) -> Result<Vec<Got>, String> {
    let v = jsonfile::read_protected_as::<Value>(&dir.join(RECORD)).map_err(|_| "GitHub 모드 기록을 읽지 못해서 넣지 않았어요. 잠시 뒤에 다시 해 주세요.".to_string())?;
    let Some(v) = v else { return Ok(vec![]) };
    if v["mods"].is_null() {
        return Ok(vec![]);
    }
    serde_json::from_value(v["mods"].clone()).map_err(|_| "GitHub 모드 기록의 모양이 이상해서 넣지 않았어요.".to_string())
}

fn write_record(dir: &Path, list: &[Got]) -> Result<(), String> {
    jsonfile::write_json_protected(&dir.join(RECORD), &json!({ "mods": list }), true)
}

// 같은 릴리스·같은 파일인데 지문이 다르면 true (올린 사람이 파일을 바꿔치기)
pub fn changed_since(list: &[Got], g: &Got) -> bool {
    list.iter().any(|o| same_repo(o, g) && o.release == g.release && o.asset == g.asset && o.sha1 != g.sha1)
}

// ---- 같은 저장소의 다른 모드 구별 ----

// 파일 이름에서 버전 부분을 뺀 낱말들: "mymod-api-1.20.1-2.0-beta.3.jar" → [mymod, api]. 로더 이름과 버전 뒤의 낱말(api·addon)은 남긴다.
// (patchnotes::stem은 첫 버전에서 끊어 "mod-1.0-api"와 "mod-1.0"을 같다고 봐서 여기에는 못 쓴다)
fn name_words(file: &str) -> Vec<String> {
    let version = crate::re!(r"^(?:(?:v|mc|r|b|build|pre|rc|alpha|beta|snapshot|release)\.?)?\d+(?:\.\w+)*$|^(?:mc|pre|rc|alpha|beta|snapshot|release|build)$");
    let base = file.to_lowercase();
    let base = base.strip_suffix(".disabled").unwrap_or(&base);
    let base = base.strip_suffix(".jar").unwrap_or(base);
    base.split(['-', '_', ' ', '+', '(', ')', '[', ']']).filter(|t| !t.is_empty() && !version.is_match(t)).map(String::from).collect()
}

fn same_name(a: &str, b: &str) -> bool {
    let words = name_words(a);
    !words.is_empty() && words == name_words(b)
}

type Ids = Option<(String, Vec<String>)>; // conflicts::own_ids: (첫 modId, modId 전부)

// 같은 모드인지: 둘 다 modId를 읽었으면 modId로만, 못 읽었으면 버전을 뺀 파일 이름으로. 애매하면 다른 모드로 본다 (지우는 것보다 두는 쪽이 안전하다).
fn same_mod(old: &Ids, new: &Ids, old_asset: &str, new_asset: &str) -> bool {
    match (old, new) {
        (Some((a, old_all)), Some((b, new_all))) => a == b || (new_all.contains(a) && old_all.contains(b)),
        _ => same_name(old_asset, new_asset),
    }
}

// 새 릴리스의 파일 중 전에 받은 것과 같은 모드로 보이는 것. 여럿이면(마인크래프트 버전마다 따로 등) 이름이 가장 비슷한 것.
fn like_asset<'a>(release: &'a Value, old: &str) -> Option<&'a str> {
    let names: Vec<&str> = release["assets"].as_array()?.iter().filter_map(|a| a["name"].as_str()).collect();
    let parts = |n: &str| n.to_lowercase().split(['-', '_', ' ', '+']).map(String::from).collect::<Vec<_>>();
    let before = parts(old);
    let shared = |n: &str| parts(n).iter().filter(|p| before.contains(p)).count();
    names.iter().find(|n| **n == old).or_else(|| names.iter().rev().filter(|n| same_name(n, old)).max_by_key(|n| shared(n))).copied()
}

// 이 모드의 새 릴리스 (없으면 None). 한 저장소에서 여러 모드를 넣었으면(alone=false) 이 모드의 파일이 있는 릴리스만 본다.
fn newer_for(g: &Got, alone: bool, releases: &[Value]) -> Option<Value> {
    let mut stable = releases.iter().filter(|r| r["prerelease"] != true);
    let newest = if alone { stable.next() } else { stable.find(|r| like_asset(r, &g.asset).is_some()) }?;
    // 넣은 것이 더 나중에 나온 시험판이면 옛 정식 릴리스를 "새 릴리스"라고 하지 않는다 (날짜는 "2026-12-01T…Z" 모양이라 글자로 견준다)
    let date = |r: &Value| r["date"].as_str().unwrap_or("").to_string();
    let mine = releases.iter().find(|r| r["id"].as_u64() == Some(g.release));
    let older = mine.is_some_and(|m| m["prerelease"] == true && date(newest) < date(m));
    (newest["id"].as_u64() != Some(g.release) && !older).then(|| json!({ "id": newest["id"], "tag": newest["tag"], "name": newest["name"], "asset": like_asset(newest, &g.asset) }))
}

fn same_repo(a: &Got, b: &Got) -> bool {
    a.owner.eq_ignore_ascii_case(&b.owner) && a.repo.eq_ignore_ascii_case(&b.repo)
}

// 기록한 모드의 파일 (켜 둔 것·꺼 둔 것 중 지금 있는 것)
fn files_of(mods: &Path, g: &Got) -> Vec<PathBuf> {
    [mods.join(&g.file), mods.join(format!("{}.disabled", g.file))].into_iter().filter(|f| f.is_file()).collect()
}

fn shown_name(f: &Path) -> String {
    f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// ---- 넣기 ----

type Trash = dyn Fn(&Path) -> Result<(), String>;

// 새 파일을 제자리에 둔다. 같은 이름의 파일이 있으면 휴지통으로 보내고, 새 파일을 못 옮기면 사본으로 되돌린다.
fn place(part: &Path, target: &Path, trash: &Trash) -> Result<(), String> {
    if !target.is_file() {
        return jsonfile::rename_retry(part, target).map_err(|e| format!("새 파일을 넣지 못했어요. ({e})"));
    }
    let backup = part.with_extension("old");
    let r = (|| {
        std::fs::copy(target, &backup).map_err(|_| "옛 파일을 따로 복사하지 못해 바꾸지 않았어요.".to_string())?;
        trash(target).map_err(|_| "옛 파일을 휴지통으로 보내지 못해 바꾸지 않았어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.".to_string())?;
        jsonfile::rename_retry(part, target).map_err(|_| match std::fs::rename(&backup, target) {
            Ok(()) => "새 파일을 옮기지 못했어요. 옛 파일은 그대로예요.".to_string(),
            Err(_) => "새 파일을 옮기지 못했어요. 옛 파일은 휴지통에서 되돌릴 수 있어요.".to_string(),
        })
    })();
    let _ = std::fs::remove_file(&backup);
    r
}

#[derive(Debug, PartialEq)]
struct Placed {
    changed: bool,           // 같은 릴리스·파일인데 지문이 바뀌었다
    warning: Option<String>, // 넣었지만 알릴 말 (옛 파일을 못 치움·같은 모드가 두 개)
}

// 받아서 검사까지 마친 part를 mods에 넣고 기록한다. 같은 저장소에서 받은 것 중 같은 모드의 옛 파일만 (새 파일을 넣은 뒤) 휴지통으로 보낸다.
// 휴지통으로 못 보낸 옛 파일은 기록에 남기고(다음에 다시 치운다) 알린다.
fn put_jar(dir: &Path, mc: &str, loader: &str, part: &Path, got: &Got, trash: &Trash) -> Result<Placed, String> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); // 기록을 읽고-고쳐-쓰는 동안 한 번에 하나
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let list = read_record_checked(dir)?;
    let changed = changed_since(&list, got);
    let mods = dir.join("mods");
    let target = mods.join(&got.file);
    let ids = |f: &Path| crate::mods::conflicts::own_ids(f, mc, loader);
    let new_ids = ids(part);
    let (mut keep, mut old_files): (Vec<Got>, Vec<(Got, Vec<PathBuf>)>) = (vec![], vec![]);
    for o in list {
        let same_file = o.file.eq_ignore_ascii_case(&got.file);
        if !same_repo(&o, got) {
            if !same_file {
                keep.push(o); // 같은 이름이면 그 파일은 이제 새 파일이다
            }
            continue;
        }
        let files = files_of(&mods, &o);
        if same_file || files.iter().any(|f| same_mod(&ids(f), &new_ids, &o.asset, &got.asset)) {
            let files = files.into_iter().filter(|f| !(same_file && shown_name(f).eq_ignore_ascii_case(&got.file))).collect();
            old_files.push((o, files));
        } else if !files.is_empty() {
            keep.push(o); // 같은 저장소의 다른 모드 (파일이 이미 없는 기록은 버린다)
        }
    }
    place(part, &target, trash)?;
    let mut left: Vec<String> = vec![];
    for (o, files) in old_files {
        let failed: Vec<String> = files.iter().filter(|f| trash(f).is_err() || f.is_file()).map(|f| shown_name(f)).collect();
        if !failed.is_empty() && !o.file.eq_ignore_ascii_case(&got.file) {
            keep.push(o);
        }
        left.extend(failed);
    }
    keep.push(got.clone());
    write_record(dir, &keep)?;
    // 같은 모드가 켜진 채로 또 있는지 (휴지통으로 못 보낸 옛 파일, 다른 곳에서 받아 둔 같은 모드)
    let others: Vec<PathBuf> = std::fs::read_dir(&mods)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && shown_name(p).to_lowercase().ends_with(".jar") && !shown_name(p).eq_ignore_ascii_case(&got.file))
        .collect();
    let main = new_ids.map(|i| i.0);
    let twice = crate::core::system::par_map(&others, |p| left.contains(&shown_name(p)) || main.is_some() && ids(p).map(|i| i.0) == main);
    let twice: Vec<String> = others.iter().zip(twice).filter(|(_, t)| *t).map(|(p, _)| shown_name(p)).collect();
    let warning = if !twice.is_empty() {
        Some(format!("{} 파일을 넣었지만 같은 모드가 또 켜져 있어요: {}. 그대로 켜면 튕길 수 있으니 모드 목록에서 하나를 빼 주세요.", got.file, twice.join(", ")))
    } else if !left.is_empty() {
        Some(format!("{} 파일을 넣었지만 옛 파일을 휴지통으로 보내지 못했어요: {}. 직접 지워 주세요.", got.file, left.join(", ")))
    } else {
        None
    };
    Ok(Placed { changed, warning })
}

// 넣기: 받기 → 모드인지 확인 → 악성코드 흔적 검사 → 새 jar 놓기 → 같은 저장소에서 받았던 같은 모드의 옛 jar는 휴지통 → 기록
async fn put_into(id: &str, owner: &str, repo: &str, release: &Value, asset: &Value) -> Result<Value, String> {
    // 받기가 끝날 때까지 이 인스턴스를 잡는다 (그 사이 [플레이]가 눌리지 않게)
    let _lock = crate::game::lock_instance(id).map_err(|_| "게임이 켜져 있거나 받는 중이에요.".to_string())?;
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if inst.managed.is_some() || inst.loader == "vanilla" {
        return Err("RPG 서버·바닐라 인스턴스에는 넣을 수 없어요.".into());
    }
    let name = asset["name"].as_str().filter(|n| safe_file(n)).ok_or("파일 이름이 올바르지 않아요.")?.to_string();
    let url = asset["url"].as_str().ok_or("받는 주소가 없어요.")?;
    let dir = instance::dir_of(id);
    read_record_checked(&dir)?; // 기록을 못 읽으면 받기 전에 멈춘다 (빈 기록으로 덮어쓰지 않게)
    let mods = dir.join("mods");
    std::fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
    crate::game::timemachine::auto(id, "GitHub 모드 넣기 전").await;
    let part = mods.join(format!("{name}.part"));
    let sha1 = match download(url, owner, repo, &part).await {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    let p2 = part.clone();
    if !tauri::async_runtime::spawn_blocking(move || is_mod_jar(&p2)).await.unwrap_or(false) {
        let _ = std::fs::remove_file(&part);
        return Err("이 jar에는 모드 정보(mods.toml·fabric.mod.json 등)가 없어요. 모드가 아니라서 넣지 않았어요.".into());
    }
    // 악성코드 흔적 검사 (T): 있으면 넣지 않고 받은 파일은 휴지통으로
    let p3 = part.clone();
    if let Some(why) = tauri::async_runtime::spawn_blocking(move || crate::mods::malware::check_many(&[p3]).0.into_iter().next().map(|f| f.1)).await.unwrap_or(None) {
        use crate::mods::malware::Fate;
        let fate = if crate::core::system::move_to_trash(&part).is_ok() {
            Fate::Trashed
        } else {
            let _ = std::fs::remove_file(&part); // 받다 만 임시 파일이라 mods에는 들어가지 않았다
            Fate::NotAdded
        };
        crate::mods::malware::notify(id, &[(name.clone(), why, fate)]);
        return Err("이 파일에서 악성코드 흔적을 찾아서 넣지 않았어요.".into());
    }
    let got =
        Got { owner: owner.into(), repo: repo.into(), release: release["id"].as_u64().unwrap_or(0), tag: release["tag"].as_str().unwrap_or("").into(), asset: name.clone(), file: name.clone(), sha1 };
    let (g, p4) = (got.clone(), part.clone());
    let placed = tauri::async_runtime::spawn_blocking(move || put_jar(&dir, &inst.mc_version, &inst.loader, &p4, &g, &crate::core::system::move_to_trash)).await;
    let placed = placed.unwrap_or_else(|_| Err("모드를 넣는 중 멈췄어요.".into())).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })?;
    Ok(json!({ "ok": true, "id": id, "file": name, "sha1": got.sha1, "changed": placed.changed, "warning": placed.warning }))
}

// 방금 만든 시험 복제본을 휴지통으로 보낸다. 이름이 [시험]으로 시작하는 인스턴스만 (다른 인스턴스는 건드리지 않는다). 치웠으면 true.
fn may_discard(id: &str, name: &str) -> bool {
    instance::safe_id(id) && name.starts_with(TEST_MARK)
}

fn discard_test_copy(id: &str) -> bool {
    let Some(inst) = instance::read(id) else { return false };
    if !may_discard(id, &inst.name) {
        return false;
    }
    crate::core::system::move_dir_to_trash_warn(&instance::dir_of(id)).is_ok()
}

// 시험 인스턴스: 원본을 복제(모드·설정·월드 그대로, 로그 빼고)해 이름 앞에 [시험]
fn make_test_copy(src: &instance::Instance, label: &str) -> Result<instance::Instance, String> {
    let name = instance::clean_name(&format!("{TEST_MARK}{} + {label}", src.name)).unwrap_or_else(|| format!("{TEST_MARK}{}", src.name));
    let mut made = instance::create(&name, &src.mc_version, &src.loader, &src.loader_version, None, src.icon.clone())?;
    let to = instance::dir_of(&made.id);
    made.settings = src.settings.clone();
    made.recommended_ram = src.recommended_ram;
    instance::write(&made)?;
    let from = instance::dir_of(&src.id);
    let r = (|| {
        crate::mods::upgrade::copy_rest(&from, &to)?;
        if from.join("mods").is_dir() {
            let mut budget = 8 * 1024 * 1024 * 1024u64;
            crate::game::instance_files::copy_dir(&from.join("mods"), &to.join("mods"), &mut budget).map_err(|e| crate::mods::upgrade::copy_error("모드 폴더", e))?;
        }
        Ok::<(), String>(())
    })();
    if let Err(e) = r {
        let _ = crate::core::system::move_dir_to_trash_warn(&to);
        return Err(e);
    }
    let _ = std::fs::remove_file(to.join(RECORD)); // 원본 기록은 가져오지 않고 새로 적는다
    let _ = write_record(&to, &read_record(&from));
    Ok(made)
}

// 복제해도 되는 원본인지 보고, 복사하는 동안 게임이 켜지지 않게 잡아 둔다 (켜진 게임의 월드는 반쯤 저장된 상태일 수 있다)
fn test_copy_source(id: &str) -> Result<(instance::Instance, crate::game::InstanceLock), String> {
    let src = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if src.managed.is_some() {
        return Err("RPG 서버 인스턴스는 복제할 수 없어요.".into());
    }
    let lock = crate::game::lock_instance(id).map_err(|_| "이 인스턴스의 게임이 켜져 있거나 받는 중이라 시험 인스턴스를 만들 수 없어요.".to_string())?;
    crate::mods::upgrade::not_bisecting(id)?;
    Ok((src, lock))
}

fn find_pick<'a>(list: &'a [Value], release: u64, asset: &str) -> Option<(&'a Value, &'a Value)> {
    let r = list.iter().find(|r| r["id"].as_u64() == Some(release))?;
    let a = r["assets"].as_array()?.iter().find(|a| a["name"].as_str() == Some(asset))?;
    Some((r, a))
}

// ---- 명령 ----

#[tauri::command]
pub async fn gh_releases(repo: String) -> Value {
    let Some((owner, name)) = parse_repo(&repo) else { return fail("github.com/<주인>/<저장소> 모양의 주소를 넣어 주세요.") };
    match releases(&owner, &name).await {
        Ok(list) => json!({ "ok": true, "owner": owner, "repo": name, "releases": list }),
        Err(e) => fail(e),
    }
}

// target: "this"(이 인스턴스) · "test"(복제한 시험 인스턴스)
#[tauri::command]
pub async fn gh_install(id: String, repo: String, release: u64, asset: String, target: String) -> Value {
    let Some((owner, name)) = parse_repo(&repo) else { return fail("저장소 주소가 올바르지 않아요.") };
    let list = match releases(&owner, &name).await {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    let Some((rel, a)) = find_pick(&list, release, &asset) else { return fail("고른 파일을 목록에서 찾지 못했어요. 다시 불러와 주세요.") };
    let src_id = id.clone();
    let into = if target == "test" {
        let (src, lock) = match test_copy_source(&id) {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        let label = rel["tag"].as_str().unwrap_or("").to_string();
        let label = format!("{name} {label}");
        let copied = tauri::async_runtime::spawn_blocking(move || {
            let _lock = lock; // 복사가 끝날 때까지
            make_test_copy(&src, &label)
        });
        match copied.await {
            Ok(Ok(made)) => made.id,
            Ok(Err(e)) => return fail(e),
            Err(_) => return fail("복제하지 못했어요."),
        }
    } else {
        id
    };
    match put_into(&into, &owner, &name, rel, a).await {
        Ok(mut v) => {
            v["created"] = json!(target == "test");
            v
        }
        Err(e) => {
            // 시험 인스턴스를 방금 만들었는데 넣기가 실패했으면 그 복제본만 치운다 (실패할 때마다 쌓이지 않게)
            let cleaned = target == "test" && into != src_id && {
                let made = into.clone();
                tauri::async_runtime::spawn_blocking(move || discard_test_copy(&made)).await.unwrap_or(false)
            };
            fail(if cleaned { format!("{e} (방금 만든 시험 인스턴스는 휴지통으로 보냈어요)") } else { e })
        }
    }
}

// 이 인스턴스에 GitHub에서 넣은 모드마다 새 릴리스가 있는지 (한 저장소에서 여러 모드를 넣었으면 모드마다 한 줄)
#[tauri::command]
pub async fn gh_check(id: String) -> Value {
    if !instance::safe_id(&id) {
        return fail("인스턴스를 찾지 못했어요.");
    }
    let dir = instance::dir_of(&id);
    let mut got = read_record(&dir);
    got.retain(|g| !files_of(&dir.join("mods"), g).is_empty()); // 모드 목록에서 지운 것은 보이지 않는다
    let mut out = vec![];
    for g in &got {
        let alone = got.iter().filter(|o| same_repo(o, g)).count() == 1;
        let newer = releases(&g.owner, &g.repo).await.ok().and_then(|l| newer_for(g, alone, &l));
        out.push(json!({ "repo": format!("{}/{}", g.owner, g.repo), "tag": g.tag, "file": g.file, "newer": newer }));
    }
    json!({ "ok": true, "mods": out })
}

#[cfg(test)]
mod tests {
    use super::*;

    // N5: 실패 뒤 치우는 것은 [시험] 이름의 인스턴스뿐 (원본·다른 인스턴스·이상한 id는 안 지움)
    #[test]
    fn only_test_copies_are_discarded() {
        assert!(may_discard("abc-1", "[시험] 내 서버 + repo v1"));
        assert!(!may_discard("abc-1", "내 서버"));
        assert!(!may_discard("abc-1", " [시험] 앞에 공백"));
        assert!(!may_discard("../x", "[시험] x"));
        assert!(!may_discard("", "[시험] x"));
    }

    #[test]
    fn repo_addresses() {
        for ok in ["github.com/a-b/c.d", "https://github.com/a/b", "https://github.com/a/b/", "https://github.com/a/b/releases/tag/v1", "a/b", "https://www.github.com/a/b.git"] {
            assert!(parse_repo(ok).is_some(), "{ok}");
        }
        for bad in [
            "https://gitlab.com/a/b",
            "https://github.com.evil.com/a/b",
            "github.com/a",
            "https://github.com/../b",
            "https://github.com/a/..",
            "evil.com/a/b",
            "https://github.com/a b/c",
            "C:/a/b",
            "",
        ] {
            assert!(parse_repo(bad).is_none(), "{bad}");
        }
        assert_eq!(parse_repo("https://github.com/Owner/Repo.git"), Some(("Owner".into(), "Repo".into())));
    }

    #[test]
    fn download_addresses() {
        assert!(asset_url_ok("https://github.com/o/r/releases/download/v1/m.jar", "o", "r"));
        assert!(asset_url_ok("https://github.com/O/R/releases/download/v1/m.jar", "o", "r"));
        assert!(!asset_url_ok("https://github.com/x/r/releases/download/v1/m.jar", "o", "r"));
        assert!(!asset_url_ok("http://github.com/o/r/releases/download/v1/m.jar", "o", "r"));
        assert!(!asset_url_ok("https://github.com/o/r/raw/main/m.jar", "o", "r"));
        assert!(!asset_url_ok("https://evil.com/o/r/releases/download/v1/m.jar", "o", "r"));
        assert!(!asset_url_ok("https://user@github.com/o/r/releases/download/v1/m.jar", "o", "r"));
        assert!(redirect_ok("https://objects.githubusercontent.com/x") && redirect_ok("https://release-assets.githubusercontent.com/x"));
        assert!(!redirect_ok("https://githubusercontent.com.evil.com/x") && !redirect_ok("http://objects.githubusercontent.com/x") && !redirect_ok("https://example.com/x"));
    }

    #[test]
    fn reads_release_json() {
        let v = json!([
            { "id": 1, "tag_name": "v2", "name": "", "draft": false, "prerelease": true, "published_at": "2026-12-01", "assets": [
                { "name": "mod-2.jar", "size": 10, "browser_download_url": "https://github.com/o/r/releases/download/v2/mod-2.jar" },
                { "name": "mod-2-sources.zip", "size": 10, "browser_download_url": "https://github.com/o/r/releases/download/v2/mod-2-sources.zip" },
                { "name": "evil.jar", "size": 10, "browser_download_url": "https://evil.com/evil.jar" },
                { "name": "../x.jar", "size": 10, "browser_download_url": "https://github.com/o/r/releases/download/v2/x.jar" }
            ]},
            { "id": 2, "tag_name": "draft", "draft": true, "assets": [{ "name": "d.jar", "size": 1, "browser_download_url": "https://github.com/o/r/releases/download/d/d.jar" }] },
            { "id": 3, "tag_name": "v1", "name": "첫 버전", "assets": [] }
        ]);
        let r = read_releases(&v, "o", "r");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["name"], "v2");
        assert_eq!(r[0]["prerelease"], true);
        assert_eq!(r[0]["assets"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn mod_jar_check_and_swap_warning() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("mlw-gh-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let make = |name: &str, entry: &str| {
            let p = d.join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            z.start_file(entry, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
            p
        };
        assert!(is_mod_jar(&make("a.jar", "fabric.mod.json")));
        assert!(is_mod_jar(&make("b.jar", "META-INF/mods.toml")));
        assert!(!is_mod_jar(&make("c.jar", "com/example/Main.class")));
        std::fs::write(d.join("d.jar"), "not zip").unwrap();
        assert!(!is_mod_jar(&d.join("d.jar")));
        let g = Got { owner: "o".into(), repo: "r".into(), release: 1, asset: "m.jar".into(), file: "m.jar".into(), sha1: "a".into(), ..Default::default() };
        assert!(changed_since(&[g.clone()], &Got { sha1: "b".into(), ..g.clone() }));
        assert!(!changed_since(&[g.clone()], &Got { release: 2, sha1: "b".into(), ..g.clone() }));
        assert!(!changed_since(&[g.clone()], &g));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn mod_jar(path: &Path, id: &str) {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(format!("{{\"id\":\"{id}\",\"version\":\"1\"}}").as_bytes()).unwrap();
        z.finish().unwrap();
    }

    fn got(release: u64, file: &str) -> Got {
        Got { owner: "o".into(), repo: "r".into(), release, tag: format!("v{release}"), asset: file.into(), file: file.into(), sha1: format!("{release}{file}") }
    }

    fn fake_trash(p: &Path) -> Result<(), String> {
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }

    // 시험용 인스턴스 폴더 (끝나면 지운다)
    struct Inst(PathBuf);
    impl Drop for Inst {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    impl Inst {
        fn new(tag: &str) -> Inst {
            let d = std::env::temp_dir().join(format!("mlw-ghput-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("mods")).unwrap();
            Inst(d)
        }
        // 받은 것처럼 .part를 만들고 넣는다. id가 없으면 읽을 수 없는 jar
        fn put(&self, g: &Got, id: Option<&str>, trash: &Trash) -> Result<Placed, String> {
            let part = self.0.join("mods").join(format!("{}.part", g.file));
            match id {
                Some(id) => mod_jar(&part, id),
                None => std::fs::write(&part, "not a zip").unwrap(),
            }
            put_jar(&self.0, "1.20.1", "fabric", &part, g, trash)
        }
        fn files(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(self.0.join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            v.sort();
            v
        }
        fn record(&self) -> Vec<String> {
            let mut v: Vec<String> = read_record(&self.0).into_iter().map(|g| format!("{}@{}", g.file, g.tag)).collect();
            v.sort();
            v
        }
    }
    const FINE: Result<Placed, String> = Ok(Placed { changed: false, warning: None });

    // 한 저장소에서 본체와 API를 차례로 넣으면 둘 다 남고, 하나를 업데이트해도 다른 것은 그대로다
    #[test]
    fn two_mods_of_one_repo_live_together() {
        let t = Inst::new("two");
        assert_eq!(t.put(&got(1, "cool-1.0.jar"), Some("cool"), &fake_trash), FINE);
        assert_eq!(t.put(&got(1, "cool-api-1.0.jar"), Some("cool_api"), &fake_trash), FINE);
        assert_eq!(t.files(), ["cool-1.0.jar", "cool-api-1.0.jar"]);
        assert_eq!(t.record(), ["cool-1.0.jar@v1", "cool-api-1.0.jar@v1"]);
        assert_eq!(t.put(&got(2, "cool-2.0.jar"), Some("cool"), &fake_trash), FINE);
        assert_eq!(t.files(), ["cool-2.0.jar", "cool-api-1.0.jar"]);
        assert_eq!(t.record(), ["cool-2.0.jar@v2", "cool-api-1.0.jar@v1"]);
        // 같은 이름으로 다시 넣어도 하나, 바뀐 지문은 알린다
        let swapped = Got { sha1: "x".into(), ..got(2, "cool-2.0.jar") };
        assert_eq!(t.put(&swapped, Some("cool"), &fake_trash), Ok(Placed { changed: true, warning: None }));
        assert_eq!(t.files(), ["cool-2.0.jar", "cool-api-1.0.jar"]);
        // 파일 이름이 완전히 바뀌어도 modId가 같으면 같은 모드
        assert_eq!(t.put(&got(3, "renamed.jar"), Some("cool"), &fake_trash), FINE);
        assert_eq!(t.files(), ["cool-api-1.0.jar", "renamed.jar"]);
    }

    // 꺼 둔 옛 파일도 바꾸고, 파일이 없어진 기록은 버린다 (저장소마다 하나만 적던 옛 기록 파일에서 시작)
    #[test]
    fn disabled_old_file_and_gone_entries() {
        let t = Inst::new("off");
        mod_jar(&t.0.join("mods").join("cool-1.0.jar.disabled"), "cool");
        mod_jar(&t.0.join("mods").join("other.jar"), "other");
        let old = r#"{"mods":[{"owner":"O","repo":"R","release":1,"tag":"v1","asset":"cool-1.0.jar","file":"cool-1.0.jar","sha1":"a"},
            {"owner":"o","repo":"r","release":1,"tag":"v1","asset":"gone-1.0.jar","file":"gone-1.0.jar","sha1":"b"},
            {"owner":"x","repo":"other","release":1,"tag":"v1","asset":"other.jar","file":"other.jar","sha1":"c"}]}"#;
        std::fs::write(t.0.join(RECORD), old).unwrap();
        assert_eq!(t.put(&got(2, "cool-2.0.jar"), Some("cool"), &fake_trash), FINE);
        assert_eq!(t.files(), ["cool-2.0.jar", "other.jar"]);
        assert_eq!(t.record(), ["cool-2.0.jar@v2", "other.jar@v1"]);
    }

    // modId를 못 읽으면 버전을 뺀 파일 이름으로, 애매하면 둔다
    #[test]
    fn unreadable_old_jar_falls_back_to_names() {
        let t = Inst::new("names");
        std::fs::write(t.0.join("mods").join("cool-1.20.1-1.0.jar"), "broken").unwrap();
        std::fs::write(t.0.join("mods").join("cool-1.20.1-1.0-api.jar"), "broken").unwrap();
        write_record(&t.0, &[got(1, "cool-1.20.1-1.0.jar"), got(1, "cool-1.20.1-1.0-api.jar")]).unwrap();
        assert_eq!(t.put(&got(2, "cool-1.20.1-2.0-beta.3.jar"), Some("cool"), &fake_trash), FINE);
        assert_eq!(t.files(), ["cool-1.20.1-1.0-api.jar", "cool-1.20.1-2.0-beta.3.jar"]);
        assert!(same_name("Mod_Forge-1.20.1-v2.jar", "mod-forge-mc1.21-3.0.1.jar.disabled"));
        assert!(!same_name("mod-forge-1.0.jar", "mod-fabric-1.0.jar") && !same_name("3d-skins-1.0.jar", "skins-1.0.jar"));
        assert!(!same_name("1.0.jar", "2.0.jar"), "이름이 버전뿐이면 알 수 없다");
    }

    // 옛 파일을 휴지통으로 못 보내면: 새 파일은 들어가고, 옛것은 기록에 남고, 그냥 성공으로 말하지 않는다. 다음에 다시 치운다
    #[test]
    fn failed_trash_is_told_and_remembered() {
        let t = Inst::new("trash");
        t.put(&got(1, "cool-1.0.jar"), Some("cool"), &fake_trash).unwrap();
        let r = t.put(&got(2, "cool-2.0.jar"), Some("cool"), &|_| Err("잠김".into())).unwrap();
        assert!(r.warning.is_some_and(|w| w.contains("또 켜져") && w.contains("cool-1.0.jar")));
        assert_eq!(t.record(), ["cool-1.0.jar@v1", "cool-2.0.jar@v2"]);
        assert_eq!(t.put(&got(3, "cool-3.0.jar"), Some("cool"), &fake_trash), FINE);
        assert_eq!((t.files(), t.record()), (vec!["cool-3.0.jar".to_string()], vec!["cool-3.0.jar@v3".to_string()]));
        // 이름이 같은 파일을 못 비키면 넣지 않고 옛 파일·기록은 그대로
        assert!(t.put(&Got { sha1: "y".into(), ..got(3, "cool-3.0.jar") }, Some("cool"), &|_| Err("잠김".into())).is_err());
        assert_eq!(read_record(&t.0)[0].sha1, got(3, "cool-3.0.jar").sha1);
        assert!(t.files().contains(&"cool-3.0.jar".to_string()) && !t.files().iter().any(|f| f.ends_with(".old")));
        // 다른 곳에서 받아 둔 같은 모드가 켜져 있어도 알린다 (그 파일은 건드리지 않는다)
        mod_jar(&t.0.join("mods").join("from-modrinth.jar"), "cool");
        let r = t.put(&got(4, "cool-4.0.jar"), Some("cool"), &fake_trash).unwrap();
        assert!(r.warning.is_some_and(|w| w.contains("from-modrinth.jar")) && t.files().contains(&"from-modrinth.jar".to_string()));
    }

    // 새 릴리스 확인: 한 저장소에 모드가 여럿이면 자기 파일이 있는 릴리스만 보고, 받을 파일도 자기 것을 고른다
    #[test]
    fn newer_release_per_mod() {
        let rel = |id: u64, names: &[&str]| json!({ "id": id, "tag": format!("v{id}"), "name": "", "prerelease": id == 9, "assets": names.iter().map(|n| json!({ "name": n })).collect::<Vec<_>>() });
        let list = [rel(9, &["cool-9.jar"]), rel(3, &["cool-3.0.jar"]), rel(2, &["cool-1.20.1-2.0.jar", "cool-api-1.21-2.0.jar", "cool-api-1.20.1-2.0.jar"])];
        let main = newer_for(&got(1, "cool-1.0.jar"), false, &list).unwrap();
        assert_eq!((main["id"].as_u64(), main["asset"].as_str()), (Some(3), Some("cool-3.0.jar")));
        let api = newer_for(&got(1, "cool-api-1.20.1-1.0.jar"), false, &list).unwrap();
        assert_eq!((api["id"].as_u64(), api["asset"].as_str()), (Some(2), Some("cool-api-1.20.1-2.0.jar")));
        assert_eq!(newer_for(&got(2, "cool-api-1.20.1-2.0.jar"), false, &list), None);
        // 하나만 넣었으면 예전처럼 가장 새 릴리스 (이름이 달라졌어도 알린다)
        let one = newer_for(&got(1, "old-name.jar"), true, &list).unwrap();
        assert_eq!((one["id"].as_u64(), one["asset"].is_null()), (Some(3), true));
    }

    // 시험판을 넣은 사람에게 그보다 먼저 나온 정식판을 새 릴리스라고 하지 않는다. 나중에 나온 정식판은 알린다
    #[test]
    fn older_stable_is_not_newer_than_a_prerelease() {
        let rel = |id: u64, pre: bool, date: &str| json!({ "id": id, "tag": format!("v{id}"), "name": "", "prerelease": pre, "date": date, "assets": [{ "name": format!("cool-{id}.0.jar") }] });
        let (stable, beta) = (rel(1, false, "2026-10-01T00:00:00Z"), rel(2, true, "2026-11-01T00:00:00Z"));
        let list = [beta.clone(), stable.clone()];
        for alone in [true, false] {
            assert_eq!(newer_for(&got(2, "cool-2.0.jar"), alone, &list), None);
            let next = newer_for(&got(2, "cool-2.0.jar"), alone, &[rel(3, false, "2026-12-01T00:00:00Z"), beta.clone(), stable.clone()]);
            assert_eq!(next.unwrap()["id"], 3);
            // 목록에 없는 옛 릴리스를 넣었으면 전처럼 알린다
            assert_eq!(newer_for(&got(9, "cool-0.9.jar"), alone, &list).unwrap()["id"], 1);
        }
    }

    // 시험 인스턴스: 튕기는 모드를 찾는 중이면 복제하지 않고, 복제하는 동안에는 원본을 잡아 둔다
    #[test]
    fn test_copy_needs_a_quiet_source() {
        let made = instance::create("gh-source", "1.20.1", "fabric", "0.16.0", None, None).unwrap();
        let ready = test_copy_source(&made.id).unwrap();
        assert!(crate::game::is_busy(&made.id), "복사하는 동안 켤 수 없어야 한다");
        drop(ready);
        assert!(!crate::game::is_busy(&made.id));
        std::fs::write(instance::dir_of(&made.id).join(".mylauncher-bisect.json"), "{}").unwrap();
        assert!(test_copy_source(&made.id).err().unwrap().contains("찾는 중"));
        let _ = std::fs::remove_dir_all(instance::dir_of(&made.id));
    }
}

// 실제 서버: 공개 저장소의 릴리스 목록을 읽고 jar 하나를 임시 폴더에 받아 모드인지 본다 (게임 폴더는 안 씀)
#[cfg(test)]
mod live {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn live_github_releases() {
        let (o, r) = parse_repo("https://github.com/TerraformersMC/ModMenu").unwrap();
        let list = releases(&o, &r).await.unwrap();
        println!("릴리스 {}개 (jar 있는 것), 첫 번째: {} · {:?}", list.len(), list[0]["name"], list[0]["assets"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect::<Vec<_>>());
        let a = &list[0]["assets"][0];
        let tmp = std::env::temp_dir().join(format!("mlw-gh-live-{}.jar", std::process::id()));
        let sha = download(a["url"].as_str().unwrap(), &o, &r, &tmp).await.unwrap();
        println!("받음: {} · {} 바이트 · sha1 {sha}", a["name"], std::fs::metadata(&tmp).unwrap().len());
        assert_eq!(crate::game::download::sha1_file(&tmp).unwrap(), sha);
        assert!(is_mod_jar(&tmp));
        let _ = std::fs::remove_file(&tmp);
        // 다른 저장소의 주소는 받지 않는다
        assert!(download(a["url"].as_str().unwrap(), "someone", "else", &tmp).await.is_err());
    }
}
