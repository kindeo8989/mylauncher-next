// 다른 런처(CurseForge 앱·Modrinth 앱·프리즘 런처)에 이미 설치된 인스턴스를 찾아서, 복사해 MyLauncher 인스턴스로 만든다.
// 원본은 읽기만 한다 (쓰기·옮기기·지우기 없음). 복사본은 새 인스턴스 폴더에 만들고, 실패·취소하면 그 폴더를 지운다.
//  - import_scan: 기본 위치에서 찾아 목록으로 돌려준다. 화면에는 경로를 보내지 않고 key만 보낸다.
//  - import_pick_folder: 사용자가 고른 폴더(인스턴스 하나 또는 인스턴스들이 든 폴더)에서 찾는다.
//  - import_run: 고른 것을 하나씩 차례로 복사한다. 게임 본체·로더는 첫 플레이 때 기존 흐름이 받는다(version_id 비움).
use super::PackSource;
use crate::core::{jsonfile, logbus, system};
use crate::game::control::RunControl;
use crate::game::instance::{self, Overrides};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

const TOGETHER_STAGE: &str = "가져오면서 게임 받는 중";
const SPACE_MARGIN: u64 = system::GB / 2;
const MAX_JSON: u64 = 64 * 1024 * 1024;
const SCAN_ENTRY_CAP: usize = 60_000; // 크기를 어림잡을 때 세는 파일 수 (이 이상이면 멈추고 어림값)
const MAX_PICK_CHILDREN: usize = 300;

// 인스턴스 폴더 맨 위에서 가져오지 않는 것 (소문자). 런처 전용 파일·기록·캐시.
const SKIP_TOP: [&str; 9] = ["logs", "crash-reports", ".cache", "minecraftinstance.json", "profile.json", "instance.json", "instance.cfg", "mmc-pack.json", "modlist.html"];

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub key: String,
    pub source: &'static str, // curseforge | modrinth | prism
    pub name: String,
    pub mc: String,
    pub loader: String,
    pub loader_version: String,
    pub game_dir: PathBuf,
    pub origin: String, // 원본 폴더 (이미 가져왔는지 알아볼 때 쓴다)
    pub pack: Option<PackSource>,
    pub tracked: Option<Vec<String>>, // 모드팩이 넣은 파일 목록 (알 수 있을 때만)
    pub max_ram: Option<i64>,
    pub why: String, // 가져올 수 없는 이유 (비어 있으면 가능)
}

static FOUND: Mutex<Option<HashMap<String, Candidate>>> = Mutex::new(None);

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn key_of(p: &Path) -> String {
    let mut h = Sha1::new();
    h.update(norm(p).as_bytes());
    hex::encode(h.finalize())[..16].to_string()
}

fn read_json_limited(p: &Path) -> Option<Value> {
    if std::fs::metadata(p).ok()?.len() > MAX_JSON {
        return None;
    }
    jsonfile::read_json_value(p)
}

fn is_reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0 // 심볼릭 링크·폴더 연결(정션)
}

// ---- 읽기: 런처마다 정보 파일이 다르다 ----

// "forge-47.2.0", "fabric-0.15.7-1.20.1" → (로더, 로더 버전)
pub fn split_cf_loader(name: &str, mc: &str) -> (String, String) {
    let Some((l, rest)) = name.split_once('-') else { return ("vanilla".into(), String::new()) };
    let l = l.to_lowercase();
    let v = rest.strip_suffix(&format!("-{mc}")).unwrap_or(rest);
    let v = v.strip_prefix(&format!("{mc}-")).unwrap_or(v);
    if instance::LOADERS.contains(&l.as_str()) && l != "vanilla" {
        (l, v.to_string())
    } else {
        ("vanilla".into(), String::new())
    }
}

// 마인크래프트 버전·로더가 이 런처에서 쓸 수 있는 모양인지 보고, 안 되면 이유를 돌려준다.
fn check(c: &Candidate) -> String {
    if !instance::safe_version(&c.mc) {
        return "마인크래프트 버전을 알 수 없어요.".into();
    }
    if !instance::LOADERS.contains(&c.loader.as_str()) {
        return "이 모드 로더는 아직 지원하지 않아요.".into();
    }
    if c.loader != "vanilla" && !instance::safe_version(&c.loader_version) {
        return "모드 로더 버전을 알 수 없어요.".into();
    }
    if !c.game_dir.is_dir() {
        return "게임 파일이 든 폴더를 찾지 못했어요.".into();
    }
    String::new()
}

fn finish(mut c: Candidate) -> Candidate {
    c.key = key_of(Path::new(&c.origin));
    c.why = check(&c);
    c.name = instance::clean_name(&c.name).unwrap_or_else(|| "가져온 인스턴스".into());
    c
}

fn num(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

pub fn read_curseforge(dir: &Path) -> Result<Candidate, String> {
    let o = read_json_limited(&dir.join("minecraftinstance.json")).ok_or("minecraftinstance.json을 읽지 못했어요.")?;
    let mc = o["gameVersion"].as_str().unwrap_or("").to_string();
    let (loader, lv) = o["baseModLoader"]["name"].as_str().map(|n| split_cf_loader(n, &mc)).unwrap_or(("vanilla".into(), String::new()));
    let fallback = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let name = o["name"].as_str().filter(|n| !n.trim().is_empty()).map(String::from).unwrap_or(fallback);
    // 모드팩에서 만든 인스턴스: 모드팩 번호(projectID)와 설치한 파일 번호(fileID)
    let (project, file) = (num(&o["projectID"]).unwrap_or(0), num(&o["fileID"]).unwrap_or(0));
    let is_pack = project > 0 && file > 0 && o["installedModpack"].is_object();
    let pack = is_pack.then(|| PackSource {
        provider: "curseforge".into(),
        project_id: project.to_string(),
        version_id: file.to_string(),
        version_name: o["manifest"]["version"].as_str().unwrap_or("").chars().take(60).collect(),
        title: o["installedModpack"]["name"].as_str().or(o["manifest"]["name"].as_str()).unwrap_or(&name).chars().take(60).collect(),
    });
    Ok(finish(Candidate {
        source: "curseforge",
        name,
        mc,
        loader,
        loader_version: lv,
        game_dir: dir.to_path_buf(),
        origin: dir.to_string_lossy().to_string(),
        tracked: if is_pack { cf_tracked(&o) } else { None },
        pack,
        max_ram: (o["isMemoryOverride"] == true).then(|| o["allocatedMemory"].as_i64()).flatten().filter(|m| *m > 0),
        ..Default::default()
    }))
}

// 모드팩이 넣은 파일 목록: 모드팩 목록(manifest.files)에 있는 모드만 (직접 넣은 것은 뺀다)
fn cf_tracked(o: &Value) -> Option<Vec<String>> {
    let wanted: std::collections::HashSet<u64> = o["manifest"]["files"].as_array()?.iter().filter_map(|f| num(&f["projectID"])).collect();
    if wanted.is_empty() {
        return None;
    }
    let mut out = vec![];
    for a in o["installedAddons"].as_array()? {
        let (Some(id), Some(file)) = (num(&a["addonID"]), a["fileNameOnDisk"].as_str()) else { continue };
        let folder = a["modFolderPath"].as_str().and_then(|p| p.replace('\\', "/").rsplit('/').next().map(String::from)).unwrap_or_else(|| "mods".into());
        let rel = format!("{folder}/{file}");
        if wanted.contains(&id) && super::safe_rel(&rel).is_some() {
            out.push(rel);
        }
    }
    Some(out)
}

fn cfg_get<'a>(cfg: &'a str, key: &str) -> Option<&'a str> {
    cfg.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')).map(str::trim))
}

pub fn read_prism(dir: &Path) -> Result<Candidate, String> {
    let cfg = std::fs::read_to_string(dir.join("instance.cfg")).map_err(|_| "instance.cfg를 읽지 못했어요.")?;
    let pack: Value = read_json_limited(&dir.join("mmc-pack.json")).ok_or("mmc-pack.json을 읽지 못했어요.")?;
    let plan = super::parse_mmc(&pack, "", Some(&cfg))?;
    let game_dir = [".minecraft", "minecraft"].iter().map(|n| dir.join(n)).find(|p| p.is_dir()).unwrap_or_else(|| dir.join(".minecraft"));
    // 프리즘이 Modrinth·CurseForge 모드팩에서 만든 인스턴스면 어느 모드팩인지 적혀 있다
    let managed = cfg_get(&cfg, "ManagedPack") == Some("true");
    let provider = match cfg_get(&cfg, "ManagedPackType") {
        Some("modrinth") => "modrinth",
        Some("flame") => "curseforge",
        _ => "",
    };
    let (pid, vid) = (cfg_get(&cfg, "ManagedPackID").unwrap_or(""), cfg_get(&cfg, "ManagedPackVersionID").unwrap_or(""));
    let pack_src = (managed && !provider.is_empty() && super::safe_api_id(pid) && super::safe_api_id(vid)).then(|| PackSource {
        provider: provider.into(),
        project_id: pid.into(),
        version_id: vid.into(),
        version_name: cfg_get(&cfg, "ManagedPackVersionName").unwrap_or("").chars().take(60).collect(),
        title: cfg_get(&cfg, "ManagedPackName").unwrap_or(&plan.name).chars().take(60).collect(),
    });
    Ok(finish(Candidate {
        source: "prism",
        name: plan.name,
        mc: plan.mc,
        loader: plan.loader,
        loader_version: plan.loader_version,
        game_dir,
        origin: dir.to_string_lossy().to_string(),
        pack: pack_src,
        max_ram: (cfg_get(&cfg, "OverrideMemory") == Some("true")).then(|| cfg_get(&cfg, "MaxMemAlloc").and_then(|m| m.parse().ok())).flatten().filter(|m: &i64| *m > 0),
        ..Default::default()
    }))
}

// Modrinth 앱이 만드는 폴더 이름(app.db가 있는 곳). 새 이름과 옛 이름.
pub(super) fn modrinth_roots(appdata: &Path) -> Vec<PathBuf> {
    ["ModrinthApp", "com.modrinth.theseus"].iter().map(|n| appdata.join(n)).filter(|p| p.is_dir()).collect()
}

// Modrinth 앱의 로더 버전 글자는 "1.20.1-47.2.0"처럼 마인크래프트 버전이 앞에 붙기도 한다
fn modrinth_loader_version(mc: &str, lv: &str) -> String {
    lv.strip_prefix(&format!("{mc}-")).unwrap_or(lv).to_string()
}

#[allow(clippy::too_many_arguments)] // 프로필 한 개의 항목을 그대로 받는다
fn modrinth_candidate(profiles: &Path, path: &str, name: &str, mc: &str, loader: &str, lv: &str, project: Option<String>, version: Option<String>, ram: Option<i64>) -> Candidate {
    let dir = profiles.join(path);
    let pack = match (project, version) {
        (Some(p), Some(v)) if super::safe_api_id(&p) && super::safe_api_id(&v) => {
            Some(PackSource { provider: "modrinth".into(), project_id: p, version_id: v, version_name: String::new(), title: name.chars().take(60).collect() })
        }
        _ => None,
    };
    finish(Candidate {
        source: "modrinth",
        name: name.to_string(),
        mc: mc.to_string(),
        loader: loader.to_lowercase(),
        loader_version: modrinth_loader_version(mc, lv),
        game_dir: dir.clone(),
        origin: dir.to_string_lossy().to_string(),
        pack,
        max_ram: ram.filter(|m| *m > 0),
        ..Default::default()
    })
}

// app.db(SQLite)의 profiles 표를 읽는다. 앱이 켜져 있으면 잠겨 있을 수 있어서 임시 폴더로 복사한 뒤 연다 (원본은 건드리지 않는다).
fn read_modrinth_db(root: &Path) -> Result<Vec<Candidate>, String> {
    let db = root.join("app.db");
    if !db.is_file() {
        return Ok(vec![]);
    }
    let tmp = std::env::temp_dir().join(format!("mylauncher-import-db-{}-{}", std::process::id(), key_of(root)));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = (|| -> Result<Vec<Candidate>, String> {
        for ext in ["", "-wal", "-shm"] {
            let src = root.join(format!("app.db{ext}"));
            if src.is_file() {
                std::fs::copy(&src, tmp.join(format!("app.db{ext}"))).map_err(|e| format!("app.db를 복사하지 못했어요. ({e})"))?;
            }
        }
        use rusqlite::{Connection, OpenFlags};
        let copy = tmp.join("app.db");
        let conn = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY).or_else(|_| Connection::open(&copy)).map_err(|e| format!("app.db를 열지 못했어요. ({e})"))?;
        let profiles = root.join("profiles");
        let mut stmt = conn
            .prepare("SELECT path, name, game_version, mod_loader, mod_loader_version, linked_project_id, linked_version_id, override_mc_memory_max FROM profiles")
            .map_err(|e| format!("Modrinth 앱의 정보 모양이 달라요. ({e})"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = vec![];
        for row in rows.flatten() {
            let (path, name, mc, loader, lv, project, version, ram) = row;
            if super::safe_rel(&path).is_none() || path.contains(['/', '\\']) {
                continue; // 폴더 이름 하나만 받는다
            }
            out.push(modrinth_candidate(&profiles, &path, &name, &mc, &loader, lv.as_deref().unwrap_or(""), project, version, ram));
        }
        Ok(out)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

// 옛 Modrinth 앱: 폴더마다 profile.json
fn read_modrinth_legacy(dir: &Path) -> Option<Candidate> {
    let v = read_json_limited(&dir.join("profile.json"))?;
    let m = &v["metadata"];
    let (mc, loader) = (m["game_version"].as_str()?, m["loader"].as_str().unwrap_or("vanilla"));
    let lv = m["loader_version"]["id"].as_str().unwrap_or("");
    let name = m["name"].as_str().unwrap_or_else(|| dir.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let linked = &m["linked_data"];
    let (p, ver) = (linked["project_id"].as_str().map(String::from), linked["version_id"].as_str().map(String::from));
    let profiles = dir.parent()?;
    Some(modrinth_candidate(profiles, &dir.file_name()?.to_string_lossy(), name, mc, loader, lv, p, ver, v["memory"]["maximum"].as_i64()))
}

// ---- 찾기 ----

fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v.truncate(MAX_PICK_CHILDREN);
    v
}

pub struct Scan {
    pub items: Vec<Candidate>,
    pub failed: Vec<(String, String)>, // (런처, 이유)
}

fn scan_curseforge_dir(dir: &Path, out: &mut Scan) {
    for d in child_dirs(dir) {
        if !d.join("minecraftinstance.json").is_file() {
            continue;
        }
        match read_curseforge(&d) {
            Ok(c) => out.items.push(c),
            Err(e) => out.failed.push(("curseforge".into(), format!("{}: {e}", d.file_name().unwrap_or_default().to_string_lossy()))),
        }
    }
}

fn scan_prism_dir(dir: &Path, out: &mut Scan) {
    for d in child_dirs(dir) {
        if !d.join("instance.cfg").is_file() {
            continue;
        }
        match read_prism(&d) {
            Ok(c) => out.items.push(c),
            Err(e) => out.failed.push(("prism".into(), format!("{}: {e}", d.file_name().unwrap_or_default().to_string_lossy()))),
        }
    }
}

fn scan_modrinth_root(root: &Path, out: &mut Scan) {
    let mut seen = std::collections::HashSet::new();
    match read_modrinth_db(root) {
        Ok(list) => {
            for c in list {
                seen.insert(norm(Path::new(&c.origin)));
                out.items.push(c);
            }
        }
        Err(e) => out.failed.push(("modrinth".into(), e)),
    }
    for d in child_dirs(&root.join("profiles")) {
        if !seen.contains(&norm(&d)) {
            if let Some(c) = read_modrinth_legacy(&d) {
                out.items.push(c);
            }
        }
    }
}

// 프리즘이 인스턴스를 두는 폴더: 설정(prismlauncher.cfg)의 InstanceDir, 없으면 기본 위치
pub(super) fn prism_instance_dirs(appdata: &Path) -> Vec<PathBuf> {
    let root = appdata.join("PrismLauncher");
    let mut v = vec![];
    if let Ok(cfg) = std::fs::read_to_string(root.join("prismlauncher.cfg")) {
        if let Some(d) = cfg_get(&cfg, "InstanceDir").filter(|d| !d.is_empty()) {
            let p = PathBuf::from(d);
            v.push(if p.is_absolute() { p } else { root.join(p) });
        }
    }
    v.push(root.join("instances"));
    v.retain(|p| p.is_dir());
    v.dedup_by_key(|p| norm(p));
    v
}

// 기본 위치에서 찾는다. home은 사용자 폴더(%USERPROFILE%), appdata는 %APPDATA%.
pub fn scan_defaults(home: &Path, appdata: &Path) -> Scan {
    let mut out = Scan { items: vec![], failed: vec![] };
    scan_curseforge_dir(&home.join("curseforge").join("minecraft").join("Instances"), &mut out);
    for root in modrinth_roots(appdata) {
        scan_modrinth_root(&root, &mut out);
    }
    for d in prism_instance_dirs(appdata) {
        scan_prism_dir(&d, &mut out);
    }
    out
}

// 사용자가 고른 폴더: 인스턴스 하나이거나, 인스턴스들이 든 폴더이거나, Modrinth 앱 폴더
pub fn scan_picked(dir: &Path) -> Scan {
    let mut out = Scan { items: vec![], failed: vec![] };
    let one = |d: &Path, out: &mut Scan| -> bool {
        let r = if d.join("minecraftinstance.json").is_file() {
            read_curseforge(d)
        } else if d.join("instance.cfg").is_file() && d.join("mmc-pack.json").is_file() {
            read_prism(d)
        } else if let Some(c) = read_modrinth_legacy(d) {
            Ok(c)
        } else {
            return false;
        };
        match r {
            Ok(c) => out.items.push(c),
            Err(e) => out.failed.push(("".into(), e)),
        }
        true
    };
    if one(dir, &mut out) {
        return out;
    }
    // Modrinth 앱 폴더(app.db가 있는 곳), 그 안의 profiles 폴더, 또는 profiles 안의 프로필 폴더 하나
    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if dir.join("app.db").is_file() {
        scan_modrinth_root(dir, &mut out);
        return out;
    }
    if name == "profiles" && dir.parent().is_some_and(|p| p.join("app.db").is_file()) {
        scan_modrinth_root(dir.parent().unwrap(), &mut out);
        return out;
    }
    if let Some(root) = dir.parent().and_then(|p| p.parent()).filter(|r| r.join("app.db").is_file() && dir.parent().is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("profiles"))))
    {
        let mut all = Scan { items: vec![], failed: vec![] };
        scan_modrinth_root(root, &mut all);
        out.items.extend(all.items.into_iter().filter(|c| norm(Path::new(&c.origin)) == norm(dir)));
        if !out.items.is_empty() {
            return out;
        }
    }
    for d in child_dirs(dir) {
        one(&d, &mut out);
    }
    out
}

// ---- 크기·복사 ----

fn skipped_top(name: &str, with_saves: bool) -> bool {
    let n = name.to_lowercase();
    SKIP_TOP.contains(&n.as_str()) || n.starts_with("profileimage") || n.starts_with(".mylauncher") || (!with_saves && n == "saves")
}

// 가져올 파일 (경로, 크기) 목록 걷기. 링크는 따라가지 않고 건너뛴다. cap을 넘으면 멈추고 truncated.
fn walk(root: &Path, with_saves: bool, cap: usize, mut each: impl FnMut(&Path, &Path, u64) -> Result<(), String>) -> Result<bool, String> {
    let mut stack = vec![PathBuf::new()];
    let mut seen = 0usize;
    while let Some(rel) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(root.join(&rel)) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if rel.as_os_str().is_empty() && skipped_top(&name, with_saves) {
                continue;
            }
            // 윈도우는 폴더를 읽을 때 크기·속성을 같이 줘서 파일을 다시 열지 않는다 (링크는 따라가지 않는다)
            let Ok(m) = e.metadata() else { continue };
            if is_reparse(&m) {
                continue;
            }
            let child = rel.join(&name);
            if m.is_dir() {
                stack.push(child);
            } else if m.is_file() {
                if super::safe_rel(&child.to_string_lossy().replace('\\', "/")).is_none() {
                    continue;
                }
                seen += 1;
                if seen > cap {
                    return Ok(true);
                }
                each(&child, &e.path(), m.len())?;
            }
        }
    }
    Ok(false)
}

// (바이트, 세다 말았는지)
pub fn measure(root: &Path, with_saves: bool, cap: usize) -> (u64, bool) {
    let mut total = 0u64;
    let truncated = walk(root, with_saves, cap, |_, _, n| {
        total += n;
        Ok(())
    })
    .unwrap_or(false);
    (total, truncated)
}

fn count_mods(game: &Path) -> usize {
    std::fs::read_dir(game.join("mods"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().is_file())
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_lowercase();
                    n.ends_with(".jar") || n.ends_with(".jar.disabled")
                })
                .count()
        })
        .unwrap_or(0)
}

pub struct CopyStats {
    pub files: usize,
    pub bytes: u64,
}

// 가져올 파일 목록 (상대 경로, 원본 경로, 크기). 폴더를 한 번만 훑는다.
type Entry = (PathBuf, PathBuf, u64);

fn collect(src: &Path, with_saves: bool) -> Vec<Entry> {
    let mut list = vec![];
    let _ = walk(src, with_saves, usize::MAX, |rel, from, n| {
        list.push((rel.to_path_buf(), from.to_path_buf(), n));
        Ok(())
    });
    list
}

// 원본 게임 폴더의 내용을 dst로 복사한다. 원본에는 쓰지 않는다.
#[cfg(test)] // 지금은 시험에서만 쓴다 (실제 불러오기는 copy_files로 고른 파일만 복사)
pub fn copy_game(src: &Path, dst: &Path, with_saves: bool, cancelled: &(dyn Fn() -> bool + Sync), progress: &(dyn Fn(u64, u64) + Sync)) -> Result<CopyStats, String> {
    copy_files(&collect(src, with_saves), dst, cancelled, progress)
}

// 여러 파일을 동시에 복사한다 (작은 파일이 많은 모드팩에서 훨씬 빠르다).
fn copy_files(list: &[Entry], dst: &Path, cancelled: &(dyn Fn() -> bool + Sync), progress: &(dyn Fn(u64, u64) + Sync)) -> Result<CopyStats, String> {
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
    let total: u64 = list.iter().map(|e| e.2).sum();
    let (next, done, files) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicUsize::new(0));
    let failure: Mutex<Option<String>> = Mutex::new(None);
    let last = Mutex::new(std::time::Instant::now());
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                if failure.lock().unwrap().is_some() {
                    return;
                }
                let i = next.fetch_add(1, Relaxed);
                let Some((rel, from, n)) = list.get(i) else { return };
                let step = (|| -> Result<(), String> {
                    if cancelled() {
                        return Err(crate::game::control::CANCELLED.into());
                    }
                    let to = dst.join(rel);
                    if let Some(p) = to.parent() {
                        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                    }
                    std::fs::copy(from, &to).map_err(|e| format!("{}: {e}", rel.display()))?;
                    Ok(())
                })();
                if let Err(e) = step {
                    failure.lock().unwrap().get_or_insert(e);
                    return;
                }
                let d = done.fetch_add(*n, Relaxed) + *n;
                files.fetch_add(1, Relaxed);
                if let Ok(mut l) = last.try_lock() {
                    if l.elapsed().as_millis() > 250 {
                        *l = std::time::Instant::now();
                        progress(d, total);
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    let bytes = done.load(Relaxed);
    progress(bytes, total);
    Ok(CopyStats { files: files.load(Relaxed), bytes })
}

// ---- 화면에 보낼 모양 ----

fn view(c: &Candidate, already: bool) -> Value {
    // 가져올 수 없는 것(이미 가져옴·이유 있음)은 화면에 크기가 안 나오니 재지 않는다
    let ok = c.why.is_empty() && !already;
    let (saves, (bytes, truncated)) = if ok {
        std::thread::scope(|s| {
            let h = s.spawn(|| measure_saves(&c.game_dir).0);
            (h.join().unwrap_or(0), measure(&c.game_dir, false, SCAN_ENTRY_CAP))
        })
    } else {
        (0, (0, false))
    };
    json!({
        "key": c.key, "source": c.source, "name": c.name, "mc": c.mc, "loader": c.loader, "loaderVersion": c.loader_version,
        "modCount": count_mods(&c.game_dir), "bytes": bytes, "saveBytes": saves, "approx": truncated,
        "pack": c.pack.as_ref().map(|p| p.title.clone()), "already": already, "ok": ok, "why": c.why,
    })
}

fn measure_saves(game: &Path) -> (u64, bool) {
    let saves = game.join("saves");
    let mut total = 0u64;
    let mut stack = vec![saves];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if is_reparse(&m) {
                continue;
            }
            seen += 1;
            if seen > SCAN_ENTRY_CAP {
                return (total, true);
            }
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    (total, false)
}

fn imported_origins() -> std::collections::HashSet<String> {
    instance::list().iter().filter_map(|i| i.origin.as_deref().map(|o| norm(Path::new(o)))).collect()
}

fn publish(scan: Scan) -> Value {
    let already = imported_origins();
    let mut map = HashMap::new();
    let mut items = vec![];
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<Candidate> = scan.items.into_iter().filter(|c| seen.insert(c.key.clone())).collect();
    // 크기 재기가 느리니 인스턴스마다 동시에 한다 (순서는 그대로)
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Value>>> = unique.iter().map(|_| Mutex::new(None)).collect();
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(c) = unique.get(i) else { return };
                *slots[i].lock().unwrap() = Some(view(c, already.contains(&norm(Path::new(&c.origin)))));
            });
        }
    });
    for (c, slot) in unique.into_iter().zip(slots) {
        items.push(slot.into_inner().unwrap().unwrap_or(Value::Null));
        map.insert(c.key.clone(), c);
    }
    let mut found = FOUND.lock().unwrap();
    found.get_or_insert_with(HashMap::new).extend(map);
    json!({ "ok": true, "items": items, "failed": scan.failed.iter().map(|(s, r)| json!({ "source": s, "reason": r })).collect::<Vec<_>>() })
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_dir())
}

#[tauri::command]
pub async fn import_scan() -> Value {
    let (Some(home), Some(appdata)) = (env_dir("USERPROFILE"), env_dir("APPDATA")) else { return json!({ "ok": true, "items": [], "failed": [] }) };
    match tauri::async_runtime::spawn_blocking(move || publish(scan_defaults(&home, &appdata))).await {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

// 다른 곳(예: 직접 옮겨 둔 폴더)을 고른다.
#[tauri::command]
pub async fn import_pick_folder(app: AppHandle) -> Value {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    // 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_IMPORT_DIR=폴더면 고르기 창 없이 그 폴더를 쓴다 (자동 시험용)
    #[cfg(debug_assertions)]
    let test = env_dir("MYLAUNCHER_TEST_IMPORT_DIR");
    #[cfg(not(debug_assertions))]
    let test: Option<PathBuf> = None;
    let dir = match test {
        Some(d) => d,
        None => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let mut dlg = app.dialog().file().set_title("다른 런처의 인스턴스 폴더 선택");
            if let Some(w) = app.get_webview_window("main") {
                dlg = dlg.set_parent(&w);
            }
            dlg.pick_folder(move |f| {
                let _ = tx.send(f);
            });
            let Some(p) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
            p
        }
    };
    match tauri::async_runtime::spawn_blocking(move || {
        let scan = scan_picked(&dir);
        if scan.items.is_empty() && scan.failed.is_empty() {
            return json!({ "ok": false, "error": "이 폴더에서 인스턴스를 찾지 못했어요. CurseForge 앱·Modrinth 앱·프리즘 런처의 인스턴스 폴더를 골라 주세요." });
        }
        publish(scan)
    })
    .await
    {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

// ---- 가져오기 ----

fn size_text(b: u64) -> String {
    if b >= system::GB {
        format!("{:.1}GB", b as f64 / system::GB as f64)
    } else {
        format!("{:.0}MB", b as f64 / 1_048_576.0)
    }
}

fn emit_state(app: &AppHandle, id: &str, name: &str, percent: Option<u8>, detail: &str) {
    let _ = app.emit("packs:state", json!({ "state": "running", "instanceId": id, "name": name, "text": TOGETHER_STAGE, "percent": percent, "detail": detail }));
}

// 모드팩 로고 주소 (Modrinth·CurseForge). 화면이 그림을 그릴 수 있는 서버(CSP에 있는 곳)의 https 주소만. 못 찾으면 None.
pub async fn pack_icon(provider: &str, project_id: &str) -> Option<String> {
    if !super::safe_api_id(project_id) {
        return None;
    }
    let url = match provider {
        "modrinth" => super::modrinth::get(&format!("{}/project/{project_id}", super::modrinth::API)).await.ok()?["icon_url"].as_str()?.to_string(),
        "curseforge" => {
            let v = super::curseforge::request(&format!("{}/mods/{project_id}", super::curseforge::API), None).await.ok()?;
            super::curseforge::logo_url(&v["data"]["logo"]).as_str()?.to_string()
        }
        _ => return None,
    };
    (url.len() < 500 && super::https_host_in(&url, &["cdn.modrinth.com", "media.forgecdn.net"])).then_some(url)
}

// 켤 때 한 번(화면이 부른다): 출처(Modrinth·CurseForge)를 아는 모드팩 인스턴스 중 로고가 없는 것에 로고를 채운다. 채운 개수.
#[tauri::command]
pub async fn import_fix_icons() -> Value {
    let todo: Vec<instance::Instance> =
        instance::list().into_iter().filter(|i| i.icon.is_none()).filter(|i| i.source.as_ref().is_some_and(|s| s.provider != "file" && !s.project_id.is_empty())).collect();
    let mut fixed = 0;
    for i in todo {
        let src = i.source.clone().unwrap();
        if let Some(url) = pack_icon(&src.provider, &src.project_id).await {
            // 그 사이에 바뀌었을 수 있으니 다시 읽어서 로고만 바꾼다
            if let Some(mut cur) = instance::read(&i.id) {
                if cur.icon.is_none() {
                    cur.icon = Some(url);
                    if instance::write(&cur).is_ok() {
                        fixed += 1;
                    }
                }
            }
        }
    }
    json!({ "ok": true, "fixed": fixed })
}

// 한 개 가져오기: 파일을 복사하면서 게임(본체·Java·모드 로더)도 같이 받는다. 만들던 인스턴스 폴더는 복사가 실패·취소되면 지운다.
// 게임만 못 받았으면 인스턴스는 남기고 안내 글을 돌려준다 (처음 실행할 때 이어서 받는다).
async fn import_one(app: &AppHandle, c: &Candidate, with_saves: bool, control: &Arc<RunControl>) -> Result<(instance::Instance, Option<String>), String> {
    if !c.why.is_empty() {
        return Err(c.why.clone());
    }
    if !c.game_dir.is_dir() {
        return Err("원본 폴더를 찾지 못했어요. 폴더가 옮겨졌거나 지워졌을 수 있어요.".into());
    }
    let entries = system::blocking(|| collect(&c.game_dir, with_saves));
    let bytes: u64 = entries.iter().map(|e| e.2).sum();
    system::ensure_free_space(&crate::game::library::instances_dir(), bytes + SPACE_MARGIN)?;
    let mut inst = instance::create(&c.name, &c.mc, &c.loader, &c.loader_version, c.pack.clone(), None)?;
    let dir = instance::dir_of(&inst.id);
    let name = inst.name.clone();
    let id = inst.id.clone();
    logbus::log(app, format!("'{name}' 복사를 시작해요. (원본: {})", c.origin));
    logbus::log(app, format!("단계: {TOGETHER_STAGE}"));
    emit_state(app, &id, &name, Some(0), "");
    // 복사는 받기보다 훨씬 빨라서 합친 진행률에서는 가볍게 센다
    let mux = Arc::new(super::together::Mux::labeled(TOGETHER_STAGE, "복사", bytes / 8, super::GAME_WEIGHT));
    let show = {
        let (app, id, name) = (app.clone(), id.clone(), name.clone());
        move |line: &str| {
            if let Some((_, p)) = super::together::parse_percent(line) {
                emit_state(&app, &id, &name, Some(p), line.split_once(" · ").map_or("", |s| s.1));
            }
        }
    };
    let copy_fut = async {
        let (dir, control, mux, show) = (dir.clone(), control.clone(), mux.clone(), show.clone());
        tauri::async_runtime::spawn_blocking(move || {
            copy_files(&entries, &dir, &|| control.cancelled(), &|done, total| {
                show(&mux.mods((done * 100).checked_div(total).map_or(100, |v| v.min(100) as u8)));
            })
        })
        .await
        .map_err(|e| e.to_string())?
    };
    let java = crate::game::settings::JavaPrefs::new(&crate::game::settings::load(), None);
    let mut game_inst = inst.clone(); // 게임 받기는 사본으로 하고, 끝난 뒤 로더 정보만 가져온다
    let game_log = |t: &str| match super::together::parse_percent(t).and_then(|(stage, p)| mux.game(&stage, p)) {
        Some(line) => show(&line),
        None => logbus::log(app, format!(" [게임] {t}")), // 앞의 빈칸 때문에 화면의 진행 글자는 바뀌지 않는다
    };
    let game_fut = async {
        let r = crate::game::install_game(&mut game_inst, false, &java, control, &game_log).await.map(|_| ());
        if r.is_ok() {
            show(&mux.game_done());
        }
        r
    };
    let result = match super::together::run_together(copy_fut, game_fut).await {
        Ok((stats, game)) => async {
            inst.origin = Some(c.origin.clone());
            if let Some(ram) = c.max_ram {
                inst.settings = Overrides { max_ram: instance::clean_overrides(&json!({ "maxRam": ram })).max_ram, ..inst.settings.clone() };
            }
            // 모드팩 로고 (못 받아도 가져오기는 계속한다)
            if let Some(p) = &c.pack {
                inst.icon = pack_icon(&p.provider, &p.project_id).await;
            }
            if game.is_ok() {
                inst.version_id = game_inst.version_id.clone();
            }
            instance::write(&inst)?;
            if let Some(list) = &c.tracked {
                jsonfile::write_json(&dir.join(super::TRACK_FILE), &json!({ "files": list }), false)?;
            }
            logbus::log(app, format!("가져오기 완료: {name} (파일 {}개, {})", stats.files, size_text(stats.bytes)));
            let note = game.err().map(|e| {
                if control.cancelled() {
                    "게임 받기를 취소했어요. 파일은 가져왔고, 처음 실행할 때 게임을 이어서 받아요.".to_string()
                } else {
                    format!("게임은 받지 못했어요. 처음 실행할 때 이어서 받아요. ({e})")
                }
            });
            if let Some(n) = &note {
                logbus::log(app, format!("경고: {n}"));
            }
            Ok(note)
        }
        .await,
        Err(e) => Err(e),
    };
    match result {
        Ok(note) => Ok((inst, note)),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir); // 방금 만든 복사본이라 휴지통이 아니라 바로 지운다
            Err(e)
        }
    }
}

#[tauri::command]
pub fn import_run(app: AppHandle, keys: Vec<String>, with_saves: bool) -> Value {
    let picked: Vec<Candidate> = {
        let found = FOUND.lock().unwrap();
        let map = found.as_ref();
        let mut seen = std::collections::HashSet::new();
        keys.iter().filter(|k| seen.insert((*k).clone())).filter_map(|k| map.and_then(|m| m.get(k)).cloned()).collect()
    };
    if picked.is_empty() {
        return json!({ "ok": false, "error": "가져올 인스턴스를 다시 찾아 주세요." });
    }
    let done_already = imported_origins();
    let picked: Vec<Candidate> = picked.into_iter().filter(|c| !done_already.contains(&norm(Path::new(&c.origin)))).collect();
    if picked.is_empty() {
        return json!({ "ok": false, "error": "이미 가져온 인스턴스예요." });
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 다른 것을 받는 중이에요. 끝난 뒤 다시 해 주세요." });
    };
    let first = picked[0].name.clone();
    let _ = app.emit("packs:state", json!({ "state": "running", "instanceId": null, "name": first, "text": "준비하는 중", "percent": null, "detail": "" }));
    let app2 = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let (mut made, mut errors): (Vec<instance::Instance>, Vec<String>) = (vec![], vec![]);
        for c in &picked {
            if control.cancelled() {
                break;
            }
            match import_one(&app, c, with_saves, &control).await {
                Ok((i, note)) => {
                    errors.extend(note.map(|n| format!("{}: {n}", i.name)));
                    made.push(i);
                }
                Err(e) => {
                    if !control.cancelled() {
                        logbus::log(&app, format!("가져오기 실패: {} - {e}", c.name));
                        errors.push(format!("{}: 가져오지 못했어요. {e}", c.name));
                    }
                }
            }
        }
        crate::game::end_task(&app);
        if made.is_empty() {
            let msg = if control.cancelled() { "가져오기를 취소했어요.".to_string() } else { errors.first().cloned().unwrap_or_else(|| "가져오지 못했어요.".into()) };
            let _ = app.emit("packs:state", json!({ "state": "error", "error": msg }));
        } else {
            let name = if made.len() == 1 { made[0].name.clone() } else { format!("인스턴스 {}개", made.len()) };
            let note = (!errors.is_empty()).then(|| errors.join(" / "));
            let _ = app.emit("packs:state", json!({ "state": "done", "result": { "instanceId": made[0].id, "name": name, "manual": [], "gameNote": note } }));
        }
    });
    tauri::async_runtime::spawn(async move {
        if task.await.is_err() {
            crate::game::end_task(&app2);
            let _ = app2.emit("packs:state", json!({ "state": "error", "error": "가져오기가 예상치 못하게 멈췄어요." }));
        }
    });
    json!({ "ok": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mylauncher-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn fake_cf(home: &Path, name: &str, loader: &str, pack: bool) -> PathBuf {
        let d = home.join("curseforge/minecraft/Instances").join(name);
        let mut j = json!({
            "name": name, "gameVersion": "1.20.1", "baseModLoader": { "name": loader },
            "installedAddons": [
                { "addonID": 11, "fileNameOnDisk": "pack-mod.jar", "modFolderPath": "C:\\x\\mods" },
                { "addonID": 99, "fileNameOnDisk": "mine.jar", "modFolderPath": "C:\\x\\mods" }
            ],
            "isMemoryOverride": true, "allocatedMemory": 6144,
        });
        if pack {
            j["projectID"] = json!(1229700);
            j["fileID"] = json!(9272906);
            j["installedModpack"] = json!({ "name": "큰 모드팩" });
            j["manifest"] = json!({ "version": "v1.2", "name": "큰 모드팩", "files": [{ "projectID": 11, "fileID": 5 }] });
        }
        put(&d.join("minecraftinstance.json"), &j.to_string());
        put(&d.join("mods/pack-mod.jar"), "a");
        put(&d.join("mods/mine.jar"), "bb");
        put(&d.join("config/x.toml"), "ccc");
        put(&d.join("saves/World1/level.dat"), "world");
        put(&d.join("logs/latest.log"), "log");
        put(&d.join("crash-reports/c.txt"), "crash");
        put(&d.join("options.txt"), "o");
        d
    }

    fn fake_prism(appdata: &Path, name: &str) -> PathBuf {
        let d = appdata.join("PrismLauncher/instances").join(name);
        put(&d.join("instance.cfg"), &format!("InstanceType=OneSix\nname={name}\nManagedPack=true\nManagedPackType=modrinth\nManagedPackID=AANobbMI\nManagedPackVersionID=4F2KabcD\nManagedPackVersionName=1.0\nOverrideMemory=true\nMaxMemAlloc=5000\n"));
        put(&d.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.172"}],"formatVersion":1}"#);
        put(&d.join(".minecraft/mods/a.jar"), "a");
        put(&d.join(".minecraft/saves/W/level.dat"), "w");
        d
    }

    #[test]
    fn splits_curseforge_loader_names() {
        assert_eq!(split_cf_loader("forge-47.2.0", "1.20.1"), ("forge".into(), "47.2.0".into()));
        assert_eq!(split_cf_loader("neoforge-20.4.1", "1.20.4"), ("neoforge".into(), "20.4.1".into()));
        assert_eq!(split_cf_loader("fabric-0.15.7-1.20.1", "1.20.1"), ("fabric".into(), "0.15.7".into()));
        assert_eq!(split_cf_loader("quilt-0.20.0-1.20.1", "1.20.1"), ("quilt".into(), "0.20.0".into()));
        assert_eq!(split_cf_loader("cauldron-1.2", "1.20.1").0, "vanilla");
        assert_eq!(split_cf_loader("", "1.20.1").0, "vanilla");
    }

    #[test]
    fn reads_curseforge_instance() {
        let home = temp("cf");
        let d = fake_cf(&home, "내 팩", "forge-47.2.0", true);
        let c = read_curseforge(&d).unwrap();
        assert_eq!((c.mc.as_str(), c.loader.as_str(), c.loader_version.as_str()), ("1.20.1", "forge", "47.2.0"));
        assert!(c.why.is_empty());
        let p = c.pack.unwrap();
        assert_eq!((p.provider.as_str(), p.project_id.as_str(), p.version_id.as_str(), p.version_name.as_str()), ("curseforge", "1229700", "9272906", "v1.2"));
        // 모드팩이 넣은 것만 적는다: 직접 넣은 mine.jar는 뺀다
        assert_eq!(c.tracked.unwrap(), vec!["mods/pack-mod.jar".to_string()]);
        assert_eq!(c.max_ram, Some(6144));
        // 모드팩이 아닌 인스턴스
        let d2 = fake_cf(&home, "직접", "fabric-0.15.7-1.20.1", false);
        let c2 = read_curseforge(&d2).unwrap();
        assert!(c2.pack.is_none() && c2.tracked.is_none());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn unknown_loader_or_version_blocks_import() {
        let home = temp("bad");
        let d = home.join("curseforge/minecraft/Instances/x");
        put(&d.join("minecraftinstance.json"), r#"{"name":"x","gameVersion":"","baseModLoader":null}"#);
        let c = read_curseforge(&d).unwrap();
        assert!(!c.why.is_empty());
        let d = home.join("curseforge/minecraft/Instances/y");
        put(&d.join("minecraftinstance.json"), r#"{"name":"y","gameVersion":"1.20.1","baseModLoader":{"name":"forge-"}}"#);
        assert!(!read_curseforge(&d).unwrap().why.is_empty());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn reads_prism_instance_with_managed_pack() {
        let appdata = temp("prism");
        let d = fake_prism(&appdata, "프리즘 팩");
        let c = read_prism(&d).unwrap();
        assert_eq!((c.mc.as_str(), c.loader.as_str(), c.loader_version.as_str()), ("1.21.1", "neoforge", "21.1.172"));
        assert!(c.game_dir.ends_with(".minecraft"));
        let p = c.pack.unwrap();
        assert_eq!((p.provider.as_str(), p.project_id.as_str()), ("modrinth", "AANobbMI"));
        assert_eq!(c.max_ram, Some(5000));
        let _ = std::fs::remove_dir_all(appdata);
    }

    #[test]
    fn reads_modrinth_db_and_legacy_profile() {
        let appdata = temp("mr");
        let root = appdata.join("ModrinthApp");
        std::fs::create_dir_all(root.join("profiles/Pack One/mods")).unwrap();
        put(&root.join("profiles/Pack One/mods/a.jar"), "a");
        {
            let conn = rusqlite::Connection::open(root.join("app.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE profiles (path TEXT NOT NULL, install_stage TEXT NOT NULL, name TEXT NOT NULL, game_version TEXT NOT NULL, mod_loader TEXT NOT NULL, mod_loader_version TEXT NULL, linked_project_id TEXT NULL, linked_version_id TEXT NULL, override_mc_memory_max INTEGER NULL);
                 INSERT INTO profiles VALUES ('Pack One','installed','Pack One','1.20.1','forge','1.20.1-47.2.0','AANobbMI','4F2KabcD',4096);
                 INSERT INTO profiles VALUES ('../evil','installed','Evil','1.20.1','forge','47.2.0',NULL,NULL,NULL);",
            )
            .unwrap();
        }
        // 옛 방식: 폴더에 profile.json만
        put(&root.join("profiles/Old/profile.json"), r#"{"metadata":{"name":"Old","game_version":"1.19.2","loader":"fabric","loader_version":{"id":"0.14.9"}}}"#);
        let scan = scan_defaults(&appdata, &appdata); // home은 쓰이지 않는다
        let names: Vec<&str> = scan.items.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Pack One") && names.contains(&"Old"), "{names:?}");
        assert!(!names.contains(&"Evil"), "폴더 밖을 가리키는 경로는 거른다");
        let one = scan.items.iter().find(|c| c.name == "Pack One").unwrap();
        assert_eq!((one.loader.as_str(), one.loader_version.as_str()), ("forge", "47.2.0")); // 앞의 마인크래프트 버전을 뗀다
        assert_eq!(one.pack.as_ref().unwrap().version_id, "4F2KabcD");
        assert_eq!(one.max_ram, Some(4096));
        assert!(one.why.is_empty());
        assert_eq!(scan.items.iter().find(|c| c.name == "Old").unwrap().loader, "fabric");
        // 원본 db는 그대로, 임시 복사본은 남지 않는다
        assert!(root.join("app.db").is_file());
        assert!(std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(&format!("mylauncher-import-db-{}", std::process::id()))));
        let _ = std::fs::remove_dir_all(appdata);
    }

    #[test]
    fn copy_skips_launcher_files_and_saves_and_leaves_source_untouched() {
        let home = temp("copy");
        let src = fake_cf(&home, "복사", "forge-47.2.0", true);
        let snapshot = |d: &Path| {
            let mut v = vec![];
            let mut stack = vec![d.to_path_buf()];
            while let Some(p) = stack.pop() {
                for e in std::fs::read_dir(&p).unwrap().flatten() {
                    let m = e.metadata().unwrap();
                    if m.is_dir() {
                        stack.push(e.path());
                    } else {
                        v.push((e.path(), m.len(), m.modified().unwrap()));
                    }
                }
            }
            v.sort();
            v
        };
        let before = snapshot(&src);
        // 월드 제외
        let dst = home.join("out-nosaves");
        let stats = copy_game(&src, &dst, false, &|| false, &|_, _| {}).unwrap();
        assert!(dst.join("mods/mine.jar").is_file() && dst.join("config/x.toml").is_file() && dst.join("options.txt").is_file());
        assert!(!dst.join("saves").exists() && !dst.join("logs").exists() && !dst.join("crash-reports").exists() && !dst.join("minecraftinstance.json").exists());
        assert_eq!(stats.files, 4);
        // 월드 포함
        let dst2 = home.join("out-saves");
        copy_game(&src, &dst2, true, &|| false, &|_, _| {}).unwrap();
        assert!(dst2.join("saves/World1/level.dat").is_file());
        // 원본은 파일 수·크기·수정 시각이 그대로
        assert_eq!(before, snapshot(&src));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn copy_can_be_cancelled() {
        let home = temp("cancel");
        let src = fake_cf(&home, "취소", "forge-47.2.0", false);
        let dst = home.join("out");
        let r = copy_game(&src, &dst, true, &|| true, &|_, _| {});
        assert!(r.is_err());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn links_are_not_followed() {
        let home = temp("link");
        let src = fake_cf(&home, "링크", "forge-47.2.0", false);
        let outside = home.join("outside");
        put(&outside.join("secret.txt"), "비밀");
        // 정션(폴더 연결)을 만든다: mklink /J
        let junction = src.join("mods").join("linked");
        let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&junction).arg(&outside).output().map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            let _ = std::fs::remove_dir_all(home);
            return; // 이 환경에서 연결을 못 만들면 건너뛴다
        }
        let dst = home.join("out");
        copy_game(&src, &dst, true, &|| false, &|_, _| {}).unwrap();
        assert!(!dst.join("mods/linked").exists());
        assert!(outside.join("secret.txt").is_file()); // 원본(연결 대상)도 그대로
        let _ = std::fs::remove_dir_all(src.join("mods").join("linked")); // 연결만 지운다 (대상은 지우지 않는다)
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn pick_folder_accepts_one_instance_or_a_parent() {
        let home = temp("pick");
        let d = fake_cf(&home, "하나", "forge-47.2.0", false);
        fake_cf(&home, "둘", "forge-47.2.0", false);
        assert_eq!(scan_picked(&d).items.len(), 1);
        assert_eq!(scan_picked(&home.join("curseforge/minecraft/Instances")).items.len(), 2);
        let appdata = temp("pick2");
        fake_prism(&appdata, "p");
        assert_eq!(scan_picked(&appdata.join("PrismLauncher/instances/p")).items.len(), 1);
        assert_eq!(scan_picked(&appdata.join("PrismLauncher/instances")).items.len(), 1);
        assert!(scan_picked(&home.join("curseforge")).items.is_empty());
        let _ = std::fs::remove_dir_all(home);
        let _ = std::fs::remove_dir_all(appdata);
    }

    #[test]
    fn keys_are_stable_and_path_free() {
        let k = key_of(Path::new("C:\\A\\B"));
        assert_eq!(k.len(), 16);
        assert_eq!(k, key_of(Path::new("c:/a/b/")));
        assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
    }

    // 이 PC에 실제 CurseForge 앱이 있으면 읽기만 해서 확인한다 (평소엔 건너뜀)
    #[test]
    #[ignore]
    fn live_scan_real_launchers() {
        let (home, appdata) = (env_dir("USERPROFILE").unwrap(), env_dir("APPDATA").unwrap());
        let scan = scan_defaults(&home, &appdata);
        for c in &scan.items {
            println!(
                "{} | {} | {} {} {} | pack={:?} | tracked={:?} | why={}",
                c.source,
                c.name,
                c.mc,
                c.loader,
                c.loader_version,
                c.pack.as_ref().map(|p| &p.title),
                c.tracked.as_ref().map(|t| t.len()),
                c.why
            );
        }
        println!("failed: {:?}", scan.failed);
        assert!(!scan.items.is_empty());
        // 속도: 목록 만들기(크기 재기)와, 가장 큰 인스턴스를 임시 폴더로 복사 (원본은 읽기만)
        let (n, big) = (scan.items.len(), scan.items.iter().max_by_key(|c| count_mods(&c.game_dir)).cloned().unwrap());
        let t = std::time::Instant::now();
        let _ = publish(scan);
        println!("목록 만들기: {n}개, {:?}", t.elapsed());
        let dst = std::env::temp_dir().join(format!("mylauncher-live-copy-{}", std::process::id()));
        let t = std::time::Instant::now();
        let st = copy_game(&big.game_dir, &dst, false, &|| false, &|_, _| {}).unwrap();
        println!("복사: {} (파일 {}개, {}MB) {:?}", big.name, st.files, st.bytes / 1_048_576, t.elapsed());
        let _ = std::fs::remove_dir_all(&dst);
    }
}
