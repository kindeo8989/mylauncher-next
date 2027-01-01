use super::*;

pub const STAGE: &str = "모드팩 받는 중";
pub const TRACK_FILE: &str = ".mylauncher-pack.json";
pub const MAX_API_BYTES: usize = 32 * 1024 * 1024;
pub(super) const MAX_FILES: usize = 5000;
pub(super) const EXTRA_PARALLEL: usize = 8; // 막힌 파일을 동시에 받아 보는 수
pub(super) const GAME_WEIGHT: u64 = 600 * 1024 * 1024; // 합친 진행률에서 게임·모드 로더 받기가 차지하는 무게(어림)
pub(super) const MAX_OVERRIDE_BYTES: u64 = 8 * system::GB;
pub(super) const MAX_OVERRIDE_ENTRIES: usize = 100_000;
pub(super) const SPACE_MARGIN: u64 = system::GB / 2;
pub const UNPACK_MARGIN: u64 = 64 * 1024 * 1024; // 압축을 풀 때 남겨 둘 자리

#[derive(Clone, Debug, PartialEq)]
pub struct PackFile {
    pub rel: String, // 인스턴스 폴더 기준 경로 ('/' 구분)
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub name: String,
    pub mc: String,
    pub loader: String,
    pub loader_version: String,
    pub files: Vec<PackFile>,
    pub overrides: Vec<String>,       // 압축 파일 안에서 인스턴스 폴더로 풀 폴더들 (끝에 '/')
    pub manual: Vec<Value>,           // 직접 받아야 하는 파일 { name, url, folder }
    pub extra: Vec<blocked::Extra>,   // 막힌 파일: 내 PC·CDN에서 받아 보고, 안 되면 manual로 옮긴다
    pub curseforge: bool,             // files의 주소를 CurseForge API가 알려 준 것 (받을 때 열쇠를 같이 보낸다)
    pub recommended_ram: Option<i64>, // 모드팩이 알려 준 권장 메모리(MB)
}

// 불러온 zip에서 읽은 것: (modrinth.index.json, manifest.json, 프리즘·MultiMC 계획)
pub(super) type ZipPlan = (Option<Value>, Option<Value>, Option<Plan>);

pub fn is_sha1(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

// 윈도우의 옛 짧은 이름(8.3, 예: INSTAN~1.JSO) 모양인가.
// 이런 이름은 실제로는 다른 파일(instance.json)을 가리킬 수 있어서, 위의 "런처 파일 보호"를 우회할 수 있다.
pub(super) fn looks_short_name(part: &str) -> bool {
    let (stem, ext) = part.split_once('.').unwrap_or((part, ""));
    let Some((head, num)) = stem.rsplit_once('~') else { return false };
    !head.is_empty() && stem.len() <= 8 && !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) && ext.len() <= 3 && !ext.contains('.')
}

// 인스턴스 폴더 안의 안전한 상대 경로인지 검사해서 경로로 바꾼다.
pub fn safe_rel(p: &str) -> Option<PathBuf> {
    if p.is_empty() || p.len() > 300 || p.contains(':') || p.starts_with('/') || p.starts_with('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in p.split(['/', '\\']) {
        let bad_char = part.chars().any(|c| c.is_control() || "<>\"|?*".contains(c));
        let stem = part.split('.').next().unwrap_or("").to_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
        // 런처가 파일을 바꾸는 동안만 쓰는 끝 이름: 런처를 켤 때 "x.jar.mlswap"을 x.jar로 되돌리므로 밖에서 온 이름으로는 받지 않는다
        let low = part.to_lowercase();
        let launcher_temp = [".mlswap", ".mllink", ".mlbreak", ".mlrestore"].iter().any(|s| low.ends_with(s));
        if launcher_temp || part.is_empty() || part == "." || part == ".." || bad_char || reserved || part.ends_with('.') || part.ends_with(' ') || looks_short_name(part) {
            return None;
        }
        out.push(part);
    }
    // 런처가 쓰는 파일(instance.json·server.json과 그 .bak 등)과 런처 전용 이름(mylauncher-backups·mylauncher-staging…, 대소문자 무시)은 모드팩이 덮어쓰지 못한다
    let first = p.split(['/', '\\']).next()?.to_lowercase();
    if first.starts_with("instance.json") || first.starts_with("server.json") || first.starts_with(".mylauncher") || first.starts_with("mylauncher-") {
        return None;
    }
    Some(out)
}

// 확인 없이 브라우저로 열어도 되는 곳 (링크 허용 목록은 여기 한 곳뿐이다. 화면에는 없다)
pub const LINK_HOSTS: &[&str] = &["www.curseforge.com", "legacy.curseforge.com", "modrinth.com", "github.com", "www.youtube.com"];

pub fn https_host_in(url: &str, hosts: &[&str]) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.port().is_none() && u.host_str().is_some_and(|h| hosts.contains(&h)))
}

pub(crate) fn read_zip_json(zip_path: &Path, name: &str) -> Result<Option<Value>, String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("모드팩 파일을 열지 못했어요. ({e})"))?;
    let Ok(entry) = zip.by_name(name) else { return Ok(None) };
    serde_json::from_reader(std::io::Read::take(entry, MAX_API_BYTES as u64)).map(Some).map_err(|e| format!("모드팩 정보({name})를 읽지 못했어요. ({e})"))
}

// 합계에 크기를 더한다. 넘치거나(zip64는 u64::MAX를 적어 둘 수 있다) 한도를 넘으면 None
pub(super) fn add_size(total: u64, size: u64) -> Option<u64> {
    total.checked_add(size).filter(|t| *t <= MAX_OVERRIDE_BYTES)
}

// 모드팩 파일 경로끼리 비교할 때 쓰는 이름: 윈도우는 대소문자와 구분자('/'·'\')를 가리지 않는다
pub(super) fn rel_key(rel: &str) -> String {
    rel.replace('\\', "/").to_lowercase()
}

// extract_overrides가 풀 파일들 (인스턴스 폴더 기준 경로, 이름순). 푸는 것과 같은 검사를 한다.
pub(super) fn override_rels(zip_path: &Path, prefixes: &[String]) -> Result<Vec<String>, String> {
    let zip = open_zip(zip_path)?;
    let mut out: std::collections::BTreeMap<String, String> = Default::default();
    for prefix in prefixes {
        for name in zip.file_names() {
            let name = name.replace('\\', "/");
            if let Some(rel) = name.strip_prefix(prefix.as_str()).filter(|r| safe_rel(r).is_some()) {
                out.insert(rel.to_lowercase(), rel.to_string());
            }
        }
    }
    Ok(out.into_values().collect())
}

// 그중 mods 폴더의 모드 파일들 ("mods/…")
pub(super) fn override_mods(rels: &[String]) -> Vec<String> {
    rels.iter()
        .filter_map(|r| r.split_once('/'))
        .filter(|(folder, file)| {
            let low = file.to_lowercase();
            folder.eq_ignore_ascii_case("mods") && (low.ends_with(".jar") || low.ends_with(".jar.disabled"))
        })
        .map(|(_, file)| format!("mods/{file}"))
        .collect()
}

// 업데이트가 쓰거나 지울 수 있는 파일 중 타임머신이 언제나 담는 곳(DIRS·FILES)의 밖 (take_before에 넘긴다). 월드·서버 목록은 넣지 않는다.
pub(super) fn outside_record<'a>(rels: impl Iterator<Item = &'a String>) -> Vec<String> {
    use crate::game::timemachine::{DIRS, FILES};
    let mut out: std::collections::BTreeMap<String, String> = Default::default();
    for rel in rels.filter(|r| safe_rel(r).is_some() && !owned::is_user_area(r)) {
        let key = rel_key(rel);
        let recorded = match key.split_once('/') {
            Some((first, _)) => DIRS.contains(&first),
            None => FILES.contains(&key.as_str()),
        };
        if !recorded {
            out.insert(key, rel.replace('\\', "/"));
        }
    }
    out.into_values().collect()
}

// 타임머신이 늘 담는 곳의 밖이면서 다른 곳으로 이어진 링크를 지나는가 (기록할 수 없고, 지우면 인스턴스 밖의 파일이 지워진다)
pub(super) fn beyond_link(dir: &Path, rel: &str) -> bool {
    outside_record(std::iter::once(&rel.to_string())).iter().any(|r| refuse_links(dir, &dir.join(r), &mut HashSet::new()).is_err())
}

// root 아래 target까지 이미 있는 것 중에 링크(정션·심볼릭)가 있으면 거절한다 (따라가면 바깥에 쓰게 된다).
// root 자체와 그 위는 보지 않는다 (게임 폴더를 링크로 옮겨 쓰는 사람이 있다). OneDrive의 자리표시 폴더는 링크가 아니라서 지나간다.
fn refuse_links(root: &Path, target: &Path, checked: &mut HashSet<PathBuf>) -> Result<(), String> {
    let rel = target.strip_prefix(root).map_err(|e| e.to_string())?;
    let mut cur = root.to_path_buf();
    for part in rel.components() {
        cur.push(part);
        if checked.contains(&cur) {
            continue;
        }
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => {
                let name = cur.strip_prefix(root).unwrap_or(&cur).display();
                return Err(format!("모드팩을 풀 곳에 다른 곳으로 이어진 링크(바로 가기 폴더)가 있어서 멈췄어요: {name}. 그 링크를 치우고 다시 해 주세요."));
            }
            Ok(_) => {
                checked.insert(cur.clone());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break, // 아직 없으면 그 아래도 없다
            Err(e) => return Err(format!("{}: {e}", cur.display())),
        }
    }
    Ok(())
}

fn open_zip(zip_path: &Path) -> Result<zip::ZipArchive<std::fs::File>, String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(f).map_err(|e| format!("모드팩 파일을 열지 못했어요. ({e})"))
}

// 풀 파일 하나: (압축 안 번호, 압축 안 이름, 놓을 곳, 적힌 크기)
type Job = (usize, String, PathBuf, u64);

// 풀 목록을 만들고 검사한다. 디스크에는 아무것도 쓰지 않는다. (목록, 푼 파일 수)
fn override_jobs(zip_path: &Path, prefixes: &[String], dest: &Path, skip: &HashSet<String>) -> Result<(Vec<Job>, usize), String> {
    let mut zip = open_zip(zip_path)?;
    if zip.len() > MAX_OVERRIDE_ENTRIES {
        return Err("모드팩 파일 안에 파일이 너무 많아요.".into());
    }
    // 풀 목록: 같은 곳에 놓이는 파일은 뒤의 것만 남긴다 (윈도우는 대소문자를 가리지 않는다)
    let mut jobs: std::collections::HashMap<String, Job> = Default::default();
    let mut count = 0usize; // 푼 파일 수 (덮어쓴 것도 센다)
    let mut total = 0u64;
    for prefix in prefixes {
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = entry.name().replace('\\', "/");
            let Some(rest) = name.strip_prefix(prefix.as_str()) else { continue };
            if entry.is_dir() || rest.is_empty() || skip.contains(&rel_key(rest)) {
                continue;
            }
            let Some(rel) = safe_rel(rest) else { continue }; // 이상한 경로는 풀지 않는다
            match add_size(total, entry.size()) {
                Some(t) => total = t,
                None => return Err("모드팩에 든 파일이 너무 커요.".into()),
            }
            let target = dest.join(rel);
            count += 1;
            jobs.insert(target.to_string_lossy().to_lowercase(), (i, rest.to_string(), target, entry.size()));
        }
    }
    let mut jobs: Vec<_> = jobs.into_values().collect();
    jobs.sort_by_key(|j| j.0);
    // 아무것도 쓰기 전에 링크를 먼저 모두 살핀다
    let mut checked = HashSet::new();
    for job in &jobs {
        refuse_links(dest, &job.2, &mut checked)?;
    }
    Ok((jobs, count))
}

// 풀 수 있는지만 미리 본다. 업데이트가 파일을 받고 지운 뒤에야 링크를 발견해 중간에 멈추지 않게, 시작하기 전에 부른다.
pub(super) fn check_overrides(zip_path: &Path, prefixes: &[String], dest: &Path, skip: &HashSet<String>) -> Result<(), String> {
    override_jobs(zip_path, prefixes, dest, skip).map(|_| ())
}

// 압축 파일의 plan.overrides를 풀면 늘어날 바이트: 풀 파일 크기의 합에서, 덮어써서 없어질 파일의 크기를 뺀다 (풀 수 없는 압축 파일이면 오류).
// 덮을 파일이 다른 곳(다른 인스턴스·타임머신)과 이어진 링크면 덮어써도 자리가 비지 않으니 빼지 않는다.
// 이번에 받을 파일(plan) 자리에 푸는 것은 받은 것을 덮는다: 받을 크기는 check_space가 따로 세니 여기서 뺀다.
pub fn override_growth(zip_path: &Path, plan: &Plan, dest: &Path, skip: &HashSet<String>) -> Result<u64, String> {
    let (jobs, _) = override_jobs(zip_path, &plan.overrides, dest, skip)?;
    let coming: HashMap<String, u64> = plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).map(|f| (rel_key(&f.rel), f.size.unwrap_or(0))).collect();
    let freed = system::par_map(&jobs, |(_, rest, target, _)| match coming.get(&rel_key(rest)) {
        Some(size) => *size,
        None => std::fs::metadata(target).ok().filter(|m| m.is_file() && crate::game::dedup::file_info(target).is_none_or(|i| i.1 == 1)).map_or(0, |m| m.len()),
    });
    let sum = |sizes: &mut dyn Iterator<Item = u64>| download::total_size(sizes.map(Some));
    Ok(sum(&mut jobs.iter().map(|j| j.3)).saturating_sub(sum(&mut freed.into_iter())))
}

// 빈 공간 확인 (받기 전에). unpack: 압축 파일을 풀면 늘어날 바이트 (override_growth).
// 모두 새로 받아도 되면 그대로 통과하고, 모자랄 때만 정말로 새로 쓸 양을 센다 (지문을 계산해야 해서 큰 모드팩은 시간이 걸린다).
// 빼는 것은 내용까지 맞게 이미 있는 파일이다: PC의 같은 파일은 받지 않아도 복사하느라 자리를 쓴다.
// SPACE_MARGIN은 받을 것에 더하는 여유다. 그만큼 있으면(roomy) 풀 것은 그 여유를 써도 되고, 다 풀고 UNPACK_MARGIN만 남으면 된다.
pub fn check_space(plan: &Plan, dir: &Path, unpack: u64, enough: &dyn Fn(u64) -> Result<(), String>) -> Result<(), String> {
    let files: Vec<&PackFile> = plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).collect();
    let need = |download: u64, rest: [u64; 2]| rest.into_iter().fold(download, u64::saturating_add);
    let total = download::total_size(files.iter().map(|f| f.size));
    let roomy = enough(need(total, [SPACE_MARGIN, 0])).is_ok();
    let after_unpack = unpack.saturating_add(UNPACK_MARGIN);
    if roomy && (after_unpack <= SPACE_MARGIN || enough(need(total, [after_unpack, 0])).is_ok()) {
        return Ok(());
    }
    let have = system::par_map(&files, |f| {
        let Some(path) = safe_rel(&f.rel).map(|r| dir.join(r)) else { return false };
        (roomy && in_store(f, &path)) || download::is_valid(&DlFile { url: String::new(), path, sha1: f.sha1.clone(), size: f.size }, true)
    });
    let new = download::total_size(files.iter().zip(have).filter(|(_, have)| !have).map(|(f, _)| f.size));
    enough(need(new, [unpack, if roomy { UNPACK_MARGIN } else { SPACE_MARGIN }]))
}

// 받지 않고 링크로 이을 파일로 보이는가 (자리를 쓰지 않는다, game/setup/dedup.rs link_from_store). 지문까지 읽지는 않는다
fn in_store(f: &PackFile, path: &Path) -> bool {
    let root = crate::game::library::root();
    let Some(sha1) = f.sha1.as_deref().filter(|s| is_sha1(s) && path.starts_with(root.join("instances"))).map(str::to_lowercase) else { return false };
    crate::game::settings::dedup_new() && std::fs::metadata(crate::game::dedup::store_dir(&root).join(&sha1[..2]).join(&sha1)).is_ok_and(|m| Some(m.len()) == f.size)
}

// 압축 파일의 prefix 폴더들을 인스턴스 폴더로 푼다 (뒤 폴더가 앞 폴더를 덮어쓴다). 푼 파일 수.
pub fn extract_overrides(zip_path: &Path, prefixes: &[String], dest: &Path) -> Result<usize, String> {
    extract_overrides_except(zip_path, prefixes, dest, &HashSet::new())
}

// skip(rel_key 모양)에 든 파일은 풀지 않는다 (버전을 고정한 모드, 이미 있는 월드·서버 목록).
// 작은 파일이 수천 개인 모드팩이 많아서, 먼저 풀 목록을 검사해 만들고 여러 일꾼이 나눠서 푼다.
pub(super) fn extract_overrides_except(zip_path: &Path, prefixes: &[String], dest: &Path, skip: &HashSet<String>) -> Result<usize, String> {
    let (jobs, count) = override_jobs(zip_path, prefixes, dest, skip)?;
    let dirs: HashSet<&Path> = jobs.iter().filter_map(|j| j.2.parent()).collect();
    for dir in dirs {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // 압축 파일은 일꾼마다 따로 연다
    let parts: Vec<_> = jobs.chunks(jobs.len().div_ceil(8).max(1)).collect();
    let results = crate::core::system::par_map(&parts, |part| -> Result<(), String> {
        let mut zip = open_zip(zip_path)?;
        for (i, rest, target, _) in part.iter() {
            let mut entry = zip.by_index(*i).map_err(|e| e.to_string())?;
            let declared = entry.size();
            crate::game::dedup::break_link(target).map_err(|e| format!("{rest}: {e}"))?; // 다른 인스턴스와 이어진 파일이면 이 자리만 끊고 쓴다
            let mut out = std::fs::File::create(target).map_err(|e| format!("{rest}: {e}"))?;
            // zip에 적힌 크기보다 1바이트라도 더 나오면 거짓 크기(압축 폭탄)로 보고 멈춘다
            let written = std::io::copy(&mut std::io::Read::take(&mut entry, declared.saturating_add(1)), &mut out).map_err(|e| format!("{rest}: {e}"))?;
            if written > declared {
                drop(out);
                let _ = std::fs::remove_file(target);
                return Err(format!("모드팩 파일이 이상해요. ({rest}: 적힌 크기보다 커요)"));
            }
        }
        Ok(())
    });
    results.into_iter().collect::<Result<(), String>>()?;
    Ok(count)
}

// 목록에서 글자인 것만 (일부가 이상해도 읽을 수 있는 것은 쓴다)
fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

fn read_list(dir: &Path, key: &str) -> Vec<String> {
    jsonfile::read_json_value(&dir.join(TRACK_FILE)).map(|v| strings(&v[key])).unwrap_or_default()
}

pub(super) fn read_tracked(dir: &Path) -> Vec<String> {
    read_list(dir, "files")
}

// 모드팩 파일 목록을 믿을 수 없는가: 파일이 있는데 읽지 못하거나, 모양이 이상하거나, 되돌리기가 "unsure"라고 적어 두었다. (파일이 없는 것은 아니다)
pub(super) fn track_unsure(dir: &Path) -> bool {
    let track = dir.join(TRACK_FILE);
    if track.symlink_metadata().is_err() {
        return false;
    }
    let Some(v) = jsonfile::read_json_value(&track) else { return true };
    let good = |key: &str| v[key].as_array().is_some_and(|a| a.iter().all(Value::is_string));
    v["unsure"] == true || !good("files") || ["checker", "overrides", "pending"].iter().any(|k| !v[*k].is_null() && !good(k))
}

// 업데이트를 시작하며 "이번에 새로 받을 파일"을 미리 적어 둔 것 (A8). 받다가 실패·취소돼도 다음 업데이트가 그 파일을 모드팩 파일로 알고 치운다.
// 받기 전에 이미 있던 파일(사용자가 직접 넣은 같은 이름)은 적지 않는다: 우리가 만든 파일만 적는다. 업데이트가 끝까지 되면 지워진다(끝에서 파일을 새로 쓴다).
pub(super) fn read_tracked_pending(dir: &Path) -> Vec<String> {
    read_list(dir, "pending")
}

// 기록 파일이 있을 때만 적는다 (없으면 옛 목록을 모르는 설치라서 새로 만들지 않는다: 화면의 "목록 없음" 표시가 달라지지 않게). 반환: 지금 적어 둔 목록.
pub(super) fn mark_pending(dir: &Path, new_rels: &[String]) -> Result<Vec<String>, String> {
    let track = dir.join(TRACK_FILE);
    let Some(mut v) = jsonfile::read_json_value(&track) else { return Ok(vec![]) };
    let mut pending = read_tracked_pending(dir);
    for rel in new_rels {
        let Some(path) = safe_rel(rel) else { continue };
        if !pending.contains(rel) && !dir.join(path).exists() {
            pending.push(rel.clone());
        }
    }
    v["pending"] = json!(pending);
    jsonfile::write_json(&track, &v, false)?;
    Ok(pending)
}

// 업데이트가 실패·취소됐을 때 오류 글에 들어가는 말 (취소 글로 바꿔 치기 전에 화면에 남기려고 start가 찾는다)
pub const ROLLBACK_FAILED: &str = "업데이트 전 상태로 되돌리지 못했어요";
pub const KEPT_NOTE: &str = "미리 기록하지 못해서 되돌리지 못한 파일이 있어요";

// 실패한 업데이트를 업데이트 직전(타임머신 기록 time) 상태로 되돌린다: 모드·설정은 기록으로, 모드팩 파일 목록은 미리 읽어 둔 것(track)으로.
// 되돌리기에 실패하면 아무것도 더 건드리지 않는다(`pending` 기록이 남아 다음 업데이트가 받다 만 파일을 치운다). 오류 글은 되돌리기 화면을 안내한다.
// 돌려주는 것: 기록할 때 담지 못해서 되돌리지 않고 그대로 둔 파일
pub(super) fn rollback_update(root: &Path, dir: &Path, time: i64, track: Option<&[u8]>) -> Result<Vec<String>, String> {
    let done =
        crate::game::timemachine::rollback_to(root, dir, time).map_err(|e| format!("{ROLLBACK_FAILED}. ({e}) 인스턴스의 '예전 상태로'에서 \"모드팩 업데이트 전\" 기록을 골라 되돌려 주세요."))?;
    let file = dir.join(TRACK_FILE);
    match track {
        Some(b) => std::fs::write(&file, b).map_err(|e| format!("{ROLLBACK_FAILED}. ({e}) 인스턴스의 '예전 상태로'에서 \"모드팩 업데이트 전\" 기록을 골라 되돌려 주세요."))?,
        None => {
            let _ = std::fs::remove_file(&file); // 원래 목록이 없던 인스턴스
        }
    }
    Ok(done.kept)
}

// 되돌렸지만 그대로 둔 파일이 있을 때 덧붙이는 글 (없으면 빈 글자). 이름은 3개까지만 적는다
pub(super) fn kept_note(kept: &[String]) -> String {
    if kept.is_empty() {
        return String::new();
    }
    let more = if kept.len() > 3 { format!(" 외 {}개", kept.len() - 3) } else { String::new() };
    format!("{KEPT_NOTE}: {}{more}. 이 파일은 바뀌었을 수 있으니 확인해 주세요.", kept[..kept.len().min(3)].join(", "))
}

// 모드팩이 따로 받으라고 적어 둔 파일(checker.rs)로 넣은 것
pub(super) fn read_tracked_checker(dir: &Path) -> Vec<String> {
    read_list(dir, "checker")
}

// 압축 파일의 overrides/mods에서 푼 모드. None: 이 칸이 생기기 전의 기록이거나 기록이 없음 (옛 모드팩이 무엇을 풀었는지 모른다)
pub(super) fn read_tracked_overrides(dir: &Path) -> Option<Vec<String>> {
    jsonfile::read_json_value(&dir.join(TRACK_FILE))?.get("overrides").map(strings)
}

// overrides 칸이 없던 기록과 믿을 수 없는 기록(track_unsure)에서만: 새로 넣은 모드(new_mods)와 같은 모드의 옛 파일을 mods 폴더에서 찾는다 (파일 이름, 이름순).
// 켜 둔 jar만 보고, jar 자신의 첫 modId가 같을 때만 고른다. modId를 못 읽거나, 새 파일에는 없는 모드가 더 들어 있으면 고르지 않는다.
// keep(경로): 이번 모드팩의 파일이거나 버전을 고정한 모드
pub(super) fn old_same_mods(dir: &Path, new_mods: &[String], keep: &dyn Fn(&str) -> bool, mc: &str, loader: &str) -> Vec<String> {
    let on = |f: &str| f.to_lowercase().ends_with(".jar");
    let ids = |rels: &[String]| system::par_map(rels, |r| crate::mods::conflicts::own_ids(&dir.join(r), mc, loader));
    let new: Vec<String> = new_mods.iter().filter(|r| on(r)).cloned().collect();
    let new: Vec<(String, Vec<String>)> = ids(&new).into_iter().flatten().collect();
    let mut have: Vec<String> = std::fs::read_dir(dir.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| format!("mods/{}", e.file_name().to_string_lossy()))
        .filter(|r| on(r) && !keep(r))
        .collect();
    have.sort();
    let same = |(main, all): (String, Vec<String>)| new.iter().any(|(m, n)| *m == main && all.iter().all(|i| n.contains(i)));
    let found = ids(&have);
    have.into_iter().zip(found).filter(|(_, i)| i.clone().is_some_and(same)).map(|(r, _)| r["mods/".len()..].to_string()).collect()
}

// 모드팩 변경 내역 한 줄: 버전 이름, 날짜(YYYY-MM-DD, 모르면 빈 글자), 적힌 글(마크다운·HTML일 수 있다)
pub struct RawLog {
    pub version: String,
    pub date: String,
    pub text: String,
    pub mc: Vec<String>, // 이 버전의 마인크래프트 버전 (모르면 비어 있다)
}

// 변경 내역을 받을 버전 고르기 (list는 최신 순): 가장 최근 keep개 + 내 게임 버전(mc)용 최근 keep개. 새 게임 버전용만 잔뜩 올라와도 내 것이 빠지지 않게.
pub fn pick_logs<T>(list: Vec<T>, keep: usize, mc: &str, mc_of: impl Fn(&T) -> Vec<String>) -> Vec<T> {
    let mut mine = 0;
    list.into_iter()
        .enumerate()
        .filter(|(n, v)| {
            let is_mine = !mc.is_empty() && {
                let l = mc_of(v);
                l.is_empty() || l.iter().any(|x| x == mc)
            };
            mine += usize::from(is_mine);
            *n < keep || (is_mine && mine <= keep)
        })
        .map(|(_, v)| v)
        .collect()
}

// 모드팩 출처별 최신 변경 내역 (최신 순). mc: 이 인스턴스의 마인크래프트 버전. 인스턴스의 모드팩 패치노트 탭이 쓴다.
pub async fn changelog_entries(provider: &str, project_id: &str, mc: &str) -> Result<Vec<RawLog>, String> {
    if !safe_api_id(project_id) {
        return Err("모드팩 정보가 올바르지 않아요.".into());
    }
    match provider {
        "modrinth" => modrinth::changelogs(project_id, mc).await,
        "curseforge" => curseforge::changelogs(project_id, mc).await,
        "ftb" => ftb::changelogs(project_id, mc).await,
        _ => Err("변경 내역을 가져올 수 없는 곳이에요.".into()),
    }
}

// 어떤 요청으로 설치하는지
#[derive(Clone)]
pub enum Source {
    Modrinth { version_id: String },
    CurseForge { project_id: String, file_id: String },
    Ftb { pack_id: String, version_id: String },
    File(PathBuf),
}

#[derive(Clone)]
pub struct Request {
    pub source: Source,
    pub title: Option<String>,
    pub icon: Option<String>,
    pub target: Option<String>, // 이미 있는 인스턴스를 이 모드팩 버전으로 맞출 때 (모드팩 업데이트)
}

// 받을 압축 파일 정보
pub struct Archive {
    pub file: DlFile,
    pub source: PackSource,
    pub keep: bool,    // 사용자가 고른 파일이면 끝난 뒤 지우지 않는다
    pub blocked: bool, // 만든 사람이 받기를 막아 둔 파일이라 CDN 주소로 받는다
}

// 프리즘 런처·MultiMC가 내보낸 인스턴스 zip: mmc-pack.json(버전·로더)과 .minecraft 폴더가 들어 있다.
// root는 zip 안에서 그 파일들이 놓인 폴더("" 또는 "이름/").
pub fn parse_mmc(pack: &Value, root: &str, cfg: Option<&str>) -> Result<Plan, String> {
    let find = |uid: &str| pack["components"].as_array().into_iter().flatten().find(|c| c["uid"] == uid).and_then(|c| c["version"].as_str()).filter(|v| instance::safe_version(v)).map(String::from);
    let mc = find("net.minecraft").ok_or("이 파일에서 마인크래프트 버전을 찾지 못했어요.")?;
    let (loader, lv) = [("net.minecraftforge", "forge"), ("net.neoforged", "neoforge"), ("net.fabricmc.fabric-loader", "fabric"), ("org.quiltmc.quilt-loader", "quilt")]
        .iter()
        .find_map(|(uid, name)| find(uid).map(|v| (name.to_string(), v)))
        .unwrap_or(("vanilla".into(), String::new()));
    let name = cfg.and_then(|t| t.lines().find_map(|l| l.strip_prefix("name="))).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "불러온 인스턴스".into());
    Ok(Plan { name: name.chars().take(60).collect(), mc, loader, loader_version: lv, overrides: vec![format!("{root}.minecraft/"), format!("{root}minecraft/")], ..Default::default() })
}

pub(super) fn read_mmc(zip_path: &Path) -> Result<Option<Plan>, String> {
    use std::io::Read;
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("모드팩 파일을 열지 못했어요. ({e})"))?;
    // 맨 위나 폴더 한 단계 안에 있는 mmc-pack.json
    let Some(entry_name) = zip.file_names().map(|n| n.replace('\\', "/")).find(|n| n == "mmc-pack.json" || (n.ends_with("/mmc-pack.json") && n.matches('/').count() == 1)) else { return Ok(None) };
    let root = entry_name.trim_end_matches("mmc-pack.json").to_string();
    if !root.is_empty() && safe_rel(root.trim_end_matches('/')).is_none() {
        return Ok(None);
    }
    let pack: Value = serde_json::from_reader(zip.by_name(&entry_name).map_err(|e| e.to_string())?.take(MAX_API_BYTES as u64)).map_err(|e| format!("인스턴스 정보를 읽지 못했어요. ({e})"))?;
    let mut cfg = String::new();
    if let Ok(e) = zip.by_name(&format!("{root}instance.cfg")) {
        let _ = e.take(256 * 1024).read_to_string(&mut cfg);
    }
    parse_mmc(&pack, &root, Some(&cfg)).map(Some)
}

pub(super) fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

pub(super) fn safe_api_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    // C5: 런처 전용 이름(mylauncher-*)은 대소문자와 구분자에 상관없이 막고, 평소 폴더는 그대로 푼다
    #[test]
    fn safe_rel_blocks_launcher_owned_names() {
        for bad in [
            "mylauncher-backups/saves-a-to-b-20990101-000000/W/level.dat",
            "MyLauncher-Backups/saves-a-to-b-20990101-000000/x",
            "MYLAUNCHER-BACKUPS\\x",
            "mylauncher-staging/a.jar",
            "mylauncher-replaced/a",
            "mylauncher-mods.json",
            "mylauncher-last-manifest.json",
            "mylauncher-hashes.json",
            "mylauncher-log4j2-17.xml",
            ".mylauncher-pins.json",
            ".MyLauncher-bisect.json",
            "mods/x.jar.mlswap",
            "mods\\x.jar.MLSWAP",
            "resourcepacks/a.zip.mllink",
        ] {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        for ok in ["config/a.toml", "mods/a.jar", "saves/World/level.dat", "resourcepacks/mylauncher-pack.zip", "mylauncher.txt"] {
            assert!(safe_rel(ok).is_some(), "{ok}");
        }
    }

    fn make_zip(path: &Path, names: &[&str]) {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for n in names {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"new").unwrap();
        }
        z.finish().unwrap();
    }

    fn junction(link: &Path, to: &Path) {
        let out = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(to).output().unwrap();
        assert!(out.status.success(), "정션을 만들지 못함");
    }

    // D-6: 인스턴스 안의 정션은 따라가지 않고(아무것도 쓰지 않음), 인스턴스 폴더에 이르는 정션은 괜찮다
    #[test]
    fn overrides_refuse_junction_inside_root_only() {
        let base = std::env::temp_dir().join(format!("mln-ovj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (dest, outside) = (base.join("inst"), base.join("outside"));
        std::fs::create_dir_all(dest.join("config")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let zip = base.join("p.zip");
        // 링크 밖의 파일이 앞에 있어도 그것조차 쓰지 않는다. 링크 아래의 새 폴더(sub)도 만들지 않는다.
        make_zip(&zip, &["overrides/a.txt", "overrides/fresh/b.txt", "overrides/config/linked/sub/c.txt"]);
        junction(&dest.join("config").join("linked"), &outside);
        let run = |d: &Path| extract_overrides(&zip, &["overrides/".into()], d);
        let e = run(&dest).unwrap_err();
        assert_eq!(check_overrides(&zip, &["overrides/".into()], &dest, &HashSet::new()), Err(e.clone())); // 업데이트 전 검사도 같은 이유로 멈춘다
        assert!(e.contains("linked"), "{e}");
        assert!(std::fs::read_dir(&outside).unwrap().next().is_none(), "바깥에 씀");
        assert!(!dest.join("a.txt").exists() && !dest.join("fresh").exists(), "멈추기 전에 씀");
        // 정션을 거쳐 인스턴스 폴더에 이르는 것은 된다
        std::fs::remove_dir(dest.join("config").join("linked")).unwrap();
        let via = base.join("via");
        junction(&via, &dest);
        assert_eq!(run(&via), Ok(3));
        assert_eq!(std::fs::read(dest.join("config/linked/sub/c.txt")).unwrap(), b"new");
        std::fs::remove_dir(&via).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    // 타임머신에 따로 넘길 파일: 늘 담는 폴더·파일과 월드·서버 목록, 이상한 경로는 뺀다
    #[test]
    fn outside_record_lists_only_uncovered_files() {
        let rels: Vec<String> =
            ["mods/a.jar", "Config/a.toml", "options.txt", "saves/W/level.dat", "servers.dat", "../x", "instance.json", "scripts\\a.zs", "Scripts/a.zs", "icon.png", "mods"].map(String::from).to_vec();
        assert_eq!(outside_record(rels.iter()), ["icon.png", "mods", "Scripts/a.zs"]);
    }

    // C6: 크기 합이 넘치거나 한도를 넘으면 거부한다
    #[test]
    fn add_size_rejects_overflow_and_limit() {
        assert_eq!(add_size(1, 2), Some(3));
        assert_eq!(add_size(0, MAX_OVERRIDE_BYTES), Some(MAX_OVERRIDE_BYTES));
        assert_eq!(add_size(0, MAX_OVERRIDE_BYTES + 1), None);
        assert_eq!(add_size(1, u64::MAX), None);
        assert_eq!(add_size(u64::MAX, u64::MAX), None);
    }
}
