// 모드팩 받기: Modrinth·CurseForge에서 찾아 설치하거나, 받아 둔 파일(.mrpack, CurseForge zip)을 불러온다.
// 모드팩 하나가 인스턴스 하나가 된다. 어디서 받았는지(source)를 인스턴스에 적어 두고, 나중에 모드팩 업데이트를 따로 확인한다.
// 모드는 내 컴퓨터에서 실행되는 프로그램이라 검사를 한다:
//  - 받는 주소는 https의 정해진 서버만 (Modrinth 규격의 허용 목록, CurseForge CDN)
//  - 파일 경로는 인스턴스 폴더 밖으로 나갈 수 없다 (.., 절대 경로, 드라이브 글자 거부)
//  - 지문(sha1)이 있으면 받은 뒤 확인한다
// CurseForge는 API 열쇠가 필요하다. 만든 사람이 외부 받기를 막아 둔 파일은 blocked.rs의 방법으로 받고, 안 되면 "직접 받을 파일"로 알려 준다.
pub mod blocked;
pub mod checker;
pub mod curseforge;
pub mod detail;
mod ftb;
mod github;
pub mod import_local;
pub mod invite;
pub mod manual;
pub mod modrinth;
pub mod share;
mod together;

use crate::core::{jsonfile, logbus, paths, system};
use crate::game::control::{self, RunControl};
use crate::game::download::{self, DlFile};
use crate::game::instance::{self, PackSource};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub const STAGE: &str = "모드팩 받는 중";
pub const TRACK_FILE: &str = ".mylauncher-pack.json";
pub const MAX_API_BYTES: usize = 32 * 1024 * 1024;
const MAX_FILES: usize = 5000;
const EXTRA_PARALLEL: usize = 8; // 막힌 파일을 동시에 받아 보는 수
const GAME_WEIGHT: u64 = 600 * 1024 * 1024; // 합친 진행률에서 게임·모드 로더 받기가 차지하는 무게(어림)
const MAX_OVERRIDE_BYTES: u64 = 8 * system::GB;
const MAX_OVERRIDE_ENTRIES: usize = 100_000;
const SPACE_MARGIN: u64 = system::GB / 2;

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
type ZipPlan = (Option<Value>, Option<Value>, Option<Plan>);

pub fn is_sha1(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

// 윈도우의 옛 짧은 이름(8.3, 예: INSTAN~1.JSO) 모양인가.
// 이런 이름은 실제로는 다른 파일(instance.json)을 가리킬 수 있어서, 위의 "런처 파일 보호"를 우회할 수 있다.
fn looks_short_name(part: &str) -> bool {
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
        if part.is_empty() || part == "." || part == ".." || bad_char || reserved || part.ends_with('.') || part.ends_with(' ') || looks_short_name(part) {
            return None;
        }
        out.push(part);
    }
    // 런처가 쓰는 파일(instance.json·server.json과 그 .bak 등)은 모드팩이 덮어쓰지 못한다
    let first = p.split(['/', '\\']).next()?.to_lowercase();
    if first.starts_with("instance.json") || first.starts_with("server.json") || first.starts_with(".mylauncher") {
        return None;
    }
    Some(out)
}

// 확인 없이 브라우저로 열어도 되는 곳 (src/lib/richText.tsx의 LINK_HOSTS와 같다)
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

// 압축 파일의 prefix 폴더들을 인스턴스 폴더로 푼다 (뒤 폴더가 앞 폴더를 덮어쓴다). 푼 파일 수.
// 작은 파일이 수천 개인 모드팩이 많아서, 먼저 풀 목록을 검사해 만들고 여러 일꾼이 나눠서 푼다.
pub fn extract_overrides(zip_path: &Path, prefixes: &[String], dest: &Path) -> Result<usize, String> {
    let open = || -> Result<zip::ZipArchive<std::fs::File>, String> {
        let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
        zip::ZipArchive::new(f).map_err(|e| format!("모드팩 파일을 열지 못했어요. ({e})"))
    };
    let mut zip = open()?;
    if zip.len() > MAX_OVERRIDE_ENTRIES {
        return Err("모드팩 파일 안에 파일이 너무 많아요.".into());
    }
    // 풀 목록: 같은 곳에 놓이는 파일은 뒤의 것만 남긴다 (윈도우는 대소문자를 가리지 않는다)
    let mut jobs: std::collections::HashMap<String, (usize, String, PathBuf)> = Default::default();
    let mut count = 0usize; // 푼 파일 수 (덮어쓴 것도 센다)
    let mut total = 0u64;
    for prefix in prefixes {
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = entry.name().replace('\\', "/");
            let Some(rest) = name.strip_prefix(prefix.as_str()) else { continue };
            if entry.is_dir() || rest.is_empty() {
                continue;
            }
            let Some(rel) = safe_rel(rest) else { continue }; // 이상한 경로는 풀지 않는다
            total += entry.size();
            if total > MAX_OVERRIDE_BYTES {
                return Err("모드팩에 든 파일이 너무 커요.".into());
            }
            let target = dest.join(rel);
            count += 1;
            jobs.insert(target.to_string_lossy().to_lowercase(), (i, rest.to_string(), target));
        }
    }
    let mut jobs: Vec<_> = jobs.into_values().collect();
    jobs.sort_by_key(|j| j.0);
    let dirs: HashSet<&Path> = jobs.iter().filter_map(|j| j.2.parent()).collect();
    for dir in dirs {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // 압축 파일은 일꾼마다 따로 연다
    let parts: Vec<_> = jobs.chunks(jobs.len().div_ceil(8).max(1)).collect();
    let results = crate::core::system::par_map(&parts, |part| -> Result<(), String> {
        let mut zip = open()?;
        for (i, rest, target) in part.iter() {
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

fn read_tracked(dir: &Path) -> Vec<String> {
    jsonfile::read_json_value(&dir.join(TRACK_FILE)).and_then(|v| serde_json::from_value(v["files"].clone()).ok()).unwrap_or_default()
}

// 모드팩이 따로 받으라고 적어 둔 파일(checker.rs)로 넣은 것
fn read_tracked_checker(dir: &Path) -> Vec<String> {
    jsonfile::read_json_value(&dir.join(TRACK_FILE)).and_then(|v| serde_json::from_value(v["checker"].clone()).ok()).unwrap_or_default()
}

// 모드팩 변경 내역 한 줄: 버전 이름, 날짜(YYYY-MM-DD, 모르면 빈 글자), 적힌 글(마크다운·HTML일 수 있다)
pub struct RawLog {
    pub version: String,
    pub date: String,
    pub text: String,
}

// 모드팩 출처별 최신 변경 내역 (최신 순). 인스턴스의 모드팩 패치노트 탭이 쓴다.
pub async fn changelog_entries(provider: &str, project_id: &str) -> Result<Vec<RawLog>, String> {
    if !safe_api_id(project_id) {
        return Err("모드팩 정보가 올바르지 않아요.".into());
    }
    match provider {
        "modrinth" => modrinth::changelogs(project_id).await,
        "curseforge" => curseforge::changelogs(project_id).await,
        "ftb" => ftb::changelogs(project_id).await,
        _ => Err("변경 내역을 가져올 수 없는 곳이에요.".into()),
    }
}

// 어떤 요청으로 설치하는지
pub enum Source {
    Modrinth { version_id: String },
    CurseForge { project_id: String, file_id: String },
    Ftb { pack_id: String, version_id: String },
    File(PathBuf),
}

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

fn read_mmc(zip_path: &Path) -> Result<Option<Plan>, String> {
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

// announce(id, 이름): 어느 인스턴스에 설치하는 중인지 화면에 알린다 (인스턴스 카드에 진행 막대를 그리려고).
async fn run(req: Request, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync), announce: &(dyn Fn(&str, &str) + Sync)) -> Result<Value, String> {
    let cache = paths::user_data().join("pack-cache");
    log("모드팩 정보를 확인하는 중...");
    // FTB는 파일 목록을 바로 주고, 나머지는 압축 파일 하나를 받아서(또는 골라서) 그 안을 읽는다.
    let (archive, direct) = match &req.source {
        Source::Modrinth { version_id } => (Some(modrinth::archive(version_id, &cache).await?), None),
        Source::CurseForge { project_id, file_id } => (Some(curseforge::archive(project_id, file_id, &cache).await?), None),
        Source::Ftb { pack_id, version_id } => (None, Some(ftb::plan(pack_id, version_id).await?)),
        Source::File(p) => (
            Some(Archive {
                file: DlFile { url: String::new(), path: p.clone(), sha1: None, size: None },
                source: PackSource { provider: "file".into(), title: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), ..Default::default() },
                keep: true,
                blocked: false,
            }),
            None,
        ),
    };
    control.check()?;
    // zip: (압축 파일 경로, 끝난 뒤 남겨 둘지)
    let (mut plan, source, zip): (Plan, PackSource, Option<(PathBuf, bool)>) = match (archive, direct) {
        (_, Some((plan, source))) => (plan, source, None),
        (Some(archive), None) => {
            if !archive.keep {
                log(&format!("단계: {STAGE}"));
                let file = archive.file.clone();
                if archive.blocked {
                    blocked::get_archive(&file, &control.token()).await.map_err(|e| if control.cancelled() { e } else { format!("{} ({e})", curseforge::PACK_BLOCKED) })?;
                } else if archive.source.provider == "curseforge" {
                    download::download_curseforge(vec![file], STAGE, control.token(), log).await?;
                } else {
                    download::download_all(vec![file], STAGE, true, control.token(), log).await?;
                }
            }
            let zip_path = archive.file.path.clone();
            // 모드팩 종류를 알아내고 무엇을 받을지 정한다
            let zp = zip_path.clone();
            let parsed =
                tauri::async_runtime::spawn_blocking(move || -> Result<ZipPlan, String> { Ok((read_zip_json(&zp, "modrinth.index.json")?, read_zip_json(&zp, "manifest.json")?, read_mmc(&zp)?)) })
                    .await
                    .map_err(|e| e.to_string())?;
            let plan = match parsed {
                Ok((Some(index), _, _)) => modrinth::parse_index(&index),
                Ok((None, Some(manifest), _)) if manifest["manifestType"] == "minecraftModpack" => curseforge::plan(&manifest, log).await,
                Ok((None, _, Some(mmc))) => Ok(mmc),
                Ok(_) => Err("모드팩 파일이 아니에요. (.mrpack, CurseForge 모드팩 zip, 프리즘 런처에서 내보낸 zip을 불러올 수 있어요)".into()),
                Err(e) => Err(e),
            };
            match plan {
                Ok(p) => (p, archive.source.clone(), Some((zip_path, archive.keep))),
                Err(e) => {
                    if !archive.keep {
                        let _ = std::fs::remove_file(&zip_path);
                    }
                    return Err(e);
                }
            }
        }
        (None, None) => return Err("모드팩을 다시 골라 주세요.".into()),
    };
    let cleanup = || {
        if let Some((p, false)) = &zip {
            let _ = std::fs::remove_file(p);
        }
    };
    control.check()?;
    log(&format!("모드팩: {} · 마인크래프트 {} · {} {} · 파일 {}개", plan.name, plan.mc, plan.loader, plan.loader_version, plan.files.len() + plan.extra.len()));

    // 인스턴스를 만들거나(새로 설치) 고친다(업데이트)
    let mut source = source;
    // 모드팩 이름: 찾기 화면에서 고른 이름이 먼저다 (Modrinth 파일 안의 이름은 버전 이름일 때가 있다)
    if source.title.is_empty() {
        source.title = req.title.clone().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| plan.name.clone());
    }
    let (mut inst, created) = match &req.target {
        Some(id) => {
            let mut i = instance::read(id).filter(|i| i.managed.is_none()).ok_or("업데이트할 인스턴스를 찾지 못했어요.")?;
            if i.mc_version != plan.mc || i.loader != plan.loader || i.loader_version != plan.loader_version {
                i.mc_version = plan.mc.clone();
                i.loader = plan.loader.clone();
                i.loader_version = plan.loader_version.clone();
                i.version_id = None; // 다음 실행 때 새 로더를 설치한다
            }
            (i, false)
        }
        None => {
            let name = req.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| plan.name.clone());
            let mut made = instance::create(&name, &plan.mc, &plan.loader, &plan.loader_version, None, req.icon.clone())?;
            made.first_options = true; // 새로 설치한 모드팩: 처음 켤 때 기본 옵션(감도·FOV 등)을 한 번 넣는다
            (made, true)
        }
    };
    let dir = instance::dir_of(&inst.id);
    // 버전을 고정한 모드(U): 그 파일은 지우지도 바꾸지도 않고, 새 모드팩의 같은 모드 파일도 받지 않는다
    let guard = if created {
        None
    } else {
        let id = inst.id.clone();
        Some(crate::core::system::blocking(move || crate::mods::pins::pack_guard(&id))).filter(|g| !g.stems.is_empty())
    };
    if let Some(g) = &guard {
        plan.files.retain(|f| !g.covers(&f.rel));
        plan.extra.retain(|e| !g.covers(&e.file.rel));
        log(&format!("버전을 고정한 모드 {}개는 그대로 둬요: {}", g.names.len(), g.names.join(", ")));
    }
    let pinned_rel = |rel: &str| guard.as_ref().is_some_and(|g| g.covers(rel));
    if !created {
        let id = inst.id.clone();
        crate::core::system::blocking(move || crate::game::timemachine::auto_blocking(&id, "모드팩 업데이트 전"));
    }
    announce(&inst.id, &inst.name);
    // 이미 있는 모드팩을 새 버전으로 올릴 때: 설정에서 월드 백업을 켰으면 모드를 바꾸기 전에 월드를 백업한다
    if !created && crate::game::settings::load()["backupWorlds"] == true {
        let from = inst.source.as_ref().map(|s| s.version_name.clone()).filter(|v| !v.is_empty()).unwrap_or_else(|| "이전".into());
        let to = if source.version_name.is_empty() { "새버전".to_string() } else { source.version_name.clone() };
        let token = control.token();
        let backup_dir = dir.clone();
        let r = crate::core::system::blocking(|| crate::game::backup::backup_before_update(&backup_dir, &from, &to, &token, log));
        r?;
    }
    // 게임(마인크래프트 본체·Java·모드 로더)도 같이 받는다. 못 받아도 모드팩은 그대로 두고, 처음 실행할 때 이어서 받는다.
    let java = crate::game::settings::JavaPrefs::new(&crate::game::settings::load(), inst.settings.java_path.clone());
    // 새로 만든 인스턴스는 모드 받기와 게임 받기를 같이 한다. 이미 있는 인스턴스를 고칠 때는 모드가 실패해도 설정이 바뀌지 않게 차례대로 한다.
    let together = created;
    let mux = together::Mux::new(plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).map(|f| f.size.unwrap_or(0)).sum(), GAME_WEIGHT);
    // 같이 받는 동안 진행률 줄은 하나로 합친다. 모드 쪽 줄과 게임 쪽 줄을 가로채고, 나머지 글은 그대로 기록한다.
    let mods_log = |t: &str| match together::parse_percent(t) {
        Some((stage, p)) if stage == STAGE => log(&mux.mods(p)),
        _ => log(t),
    };
    let game_log = |t: &str| match together::parse_percent(t) {
        Some((stage, p)) => match mux.game(&stage, p) {
            Some(line) => log(&line),
            None => log(&format!(" [게임] {t}")),
        },
        None => log(&format!(" [게임] {t}")), // 앞의 빈칸 때문에 화면의 진행 글자는 바뀌지 않는다
    };
    let mods_log: &(dyn Fn(&str) + Sync) = if together { &mods_log } else { log };
    let mut game_inst = inst.clone();
    let result_started = std::time::Instant::now();
    let mods_fut = async {
        let need: u64 = plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).map(|f| f.size.unwrap_or(0)).sum::<u64>() + SPACE_MARGIN;
        system::ensure_free_space(&dir, need)?;
        let old = read_tracked(&dir);
        let old_checker = read_tracked_checker(&dir);
        let files: Vec<DlFile> = plan.files.iter().filter_map(|f| Some(DlFile { url: f.url.clone(), path: dir.join(safe_rel(&f.rel)?), sha1: f.sha1.clone(), size: f.size })).collect();
        log(&format!("단계: {}", if together { together::COMBINED_STAGE } else { STAGE }));
        // 내 PC에 똑같은 파일이 있으면 받지 않고 복사한다
        let t = std::time::Instant::now();
        let (d, token) = (dir.clone(), control.token());
        let (files, reused) = tauri::async_runtime::spawn_blocking(move || blocked::reuse_local(files, &d, &token)).await.map_err(|e| e.to_string())?;
        control.check()?;
        if reused > 0 {
            log(&format!("PC에 있던 파일 {reused}개는 받지 않고 가져왔어요. ({:.1}초)", t.elapsed().as_secs_f32()));
        }
        let t = std::time::Instant::now();
        if plan.curseforge {
            download::download_curseforge(files, STAGE, control.token(), mods_log).await?;
        } else {
            download::download_all(files, STAGE, true, control.token(), mods_log).await?;
        }
        log(&format!("시간: 모드 파일 받기 {:.1}초", t.elapsed().as_secs_f32()));
        control.check()?;
        let t = std::time::Instant::now();
        get_extra(&mut plan, &dir, control, mods_log).await?;
        if t.elapsed().as_secs() >= 1 {
            log(&format!("시간: 막힌 파일 받기 {:.1}초", t.elapsed().as_secs_f32()));
        }
        let extracted = match &zip {
            Some((zip_path, _)) => {
                log("모드팩 설정 파일을 푸는 중...");
                let (zp, pre, d) = (zip_path.clone(), plan.overrides.clone(), dir.clone());
                tauri::async_runtime::spawn_blocking(move || extract_overrides(&zp, &pre, &d)).await.map_err(|e| e.to_string())??
            }
            None => 0,
        };
        // 모드팩이 "CurseForge에서 따로 받으세요"라고 적어 둔 파일도 받는다. 못 받아도 설치는 계속한다.
        let mut wants = match &zip {
            Some((zip_path, _)) => checker::from_zip(zip_path, &plan.overrides),
            None => vec![],
        };
        wants.retain(|w| !pinned_rel(&w.rel()));
        let checker_rel: Vec<String> = wants.iter().map(checker::Want::rel).collect();
        // 예전 버전에는 있었지만 새 버전에는 없는 모드팩 파일을 지운다 (직접 넣은 파일은 건드리지 않는다)
        let now: HashSet<&str> = plan.files.iter().map(|f| f.rel.as_str()).chain(checker_rel.iter().map(String::as_str)).collect();
        for gone in old_checker.iter().filter(|o| !now.contains(o.as_str()) && !pinned_rel(o)) {
            if let Some(rel) = safe_rel(gone) {
                let _ = std::fs::remove_file(dir.join(rel));
            }
        }
        for gone in old.iter().filter(|o| !now.contains(o.as_str()) && !pinned_rel(o)) {
            if let Some(rel) = safe_rel(gone) {
                let _ = std::fs::remove_file(dir.join(rel));
            }
        }
        // 고정해서 남긴 모드팩 파일도 계속 모드팩 파일로 적어 둔다 (고정을 풀면 다음 업데이트가 바꾼다)
        let kept = old.iter().filter(|o| !now.contains(o.as_str()) && pinned_rel(o));
        let tracked: Vec<&String> = plan.files.iter().map(|f| &f.rel).chain(kept).collect();
        jsonfile::write_json(&dir.join(TRACK_FILE), &json!({ "files": tracked, "checker": checker_rel }), false)?;
        if !wants.is_empty() {
            match checker::fetch(&wants, &dir, control, mods_log).await {
                Ok((_, by_hand)) => plan.manual.extend(by_hand),
                Err(e) => {
                    control.check()?;
                    log(&format!("경고: 따로 받는 파일을 받지 못했어요. 직접 받을 파일에 적어 둘게요. ({e})"));
                    plan.manual.extend(checker::all_by_hand(&wants));
                }
            }
        }
        Ok(extracted)
    };
    // 게임 받기는 따로 받은 인스턴스 사본으로 한다 (끝난 뒤 로더 정보만 가져온다)
    let game_fut = async {
        let t = std::time::Instant::now();
        let r = crate::game::install_game(&mut game_inst, false, &java, control, &game_log).await.map(|_| ());
        if r.is_ok() {
            log(&mux.game_done());
            log(&format!("시간: 게임·모드 로더 받기 {:.1}초", t.elapsed().as_secs_f32()));
        }
        r
    };
    // 같이 받다가 모드 받기가 실패·취소되면 여기서 게임 받기도 버려진다 (아래에서 지우기 전에 이미 멈춘 상태)
    let (result, early_game): (Result<usize, String>, Option<Result<(), String>>) = if together {
        match together::run_together(mods_fut, game_fut).await {
            Ok((n, g)) => (Ok(n), Some(g)),
            Err(e) => (Err(e), None),
        }
    } else {
        drop(game_fut); // 차례대로 할 때는 쓰지 않는다 (인스턴스 사본을 빌린 채로 남기지 않으려고)
        (mods_fut.await, None)
    };
    log(&format!("시간: 모드팩 받기 전체 {:.1}초", result_started.elapsed().as_secs_f32()));
    cleanup();
    let extracted = match result {
        Ok(n) => n,
        Err(e) => {
            if created {
                let _ = std::fs::remove_dir_all(&dir); // 방금 만든 반쪽짜리 인스턴스는 남기지 않는다
            }
            return Err(e);
        }
    };
    manual::save(&dir, &plan.manual); // 직접 받을 파일 목록 (없으면 지운다)
    inst.recommended_ram = plan.recommended_ram.or(inst.recommended_ram.filter(|_| req.target.is_some() && plan.recommended_ram.is_none()));
    inst.source = Some(source);
    if let Some(Ok(())) = early_game {
        inst.version_id = game_inst.version_id.clone(); // 같이 받은 모드 로더 정보
    }
    instance::write(&inst)?;
    log(&format!("모드팩 설치 완료: {} (모드 파일 {}개, 설정 파일 {}개)", inst.name, plan.files.len(), extracted));
    let game_result = match early_game {
        Some(r) => r,
        None => crate::game::install_game(&mut inst, false, &java, control, log).await.map(|_| ()),
    };
    let game_note = match game_result {
        Ok(()) => {
            log("게임도 받았어요. 바로 플레이할 수 있어요.");
            None
        }
        Err(e) => {
            let msg = if control.cancelled() {
                "게임 받기를 취소했어요. 모드팩은 받아 두었고, 처음 실행할 때 게임을 이어서 받아요.".to_string()
            } else {
                format!("게임은 받지 못했어요. 처음 실행할 때 이어서 받아요. ({e})")
            };
            log(&format!("경고: {msg}"));
            Some(msg)
        }
    };
    if !plan.manual.is_empty() {
        log(&format!("직접 받아야 하는 파일이 {}개 있어요. (만든 사람이 런처에서 받는 것을 막아 둔 파일)", plan.manual.len()));
        for m in &plan.manual {
            log(&format!(" - {} → {} 폴더에 넣어 주세요: {}", m["name"].as_str().unwrap_or(""), m["folder"].as_str().unwrap_or("mods"), m["url"].as_str().unwrap_or("")));
        }
    }
    Ok(json!({ "instanceId": inst.id, "name": inst.name, "manual": plan.manual, "gameNote": game_note }))
}

// 막힌 파일을 하나씩 받아 본다. 받은 것은 files로, 못 받은 것은 직접 받을 파일(manual)로 옮긴다. 취소할 때만 오류.
async fn get_extra(plan: &mut Plan, dir: &Path, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let extra = std::mem::take(&mut plan.extra);
    if extra.is_empty() {
        return Ok(());
    }
    let total = extra.len();
    // 내 PC의 같은 파일 목록은 한 번만 만든다 (파일마다 폴더를 다시 훑지 않는다)
    let folders: Vec<String> = extra.iter().map(|x| x.file.rel.split('/').next().unwrap_or("mods").to_string()).collect::<HashSet<_>>().into_iter().collect();
    let index = tauri::async_runtime::spawn_blocking(move || blocked::build_index(&folders)).await.map_err(|e| e.to_string())?;
    control.check()?;
    let index = &index;
    let done = std::sync::atomic::AtomicUsize::new(0);
    let done = &done;
    // 여러 개를 동시에 받아 본다. 결과는 원래 순서대로 처리한다.
    let mut results: Vec<(usize, blocked::Extra, Result<(), String>)> = stream::iter(extra.into_iter().enumerate().map(|(i, x)| {
        let token = control.token();
        async move {
            let Some(rel) = safe_rel(&x.file.rel) else { return (i, x, Err("파일 이름이 안전하지 않아요".to_string())) };
            let f = DlFile { url: x.file.url.clone(), path: dir.join(rel), sha1: x.file.sha1.clone(), size: x.file.size };
            let folder = x.file.rel.split('/').next().unwrap_or("mods").to_string();
            let r = if token.is_cancelled() { Err(control::CANCELLED.to_string()) } else { blocked::get(&f, &folder, &token, index).await };
            let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            log(&format!("막힌 파일 받는 중 ({n}/{total})..."));
            (i, x, r)
        }
    }))
    .buffer_unordered(EXTRA_PARALLEL)
    .collect()
    .await;
    control.check()?;
    results.sort_by_key(|r| r.0);
    let mut failed = 0;
    for (_, x, r) in results {
        match r {
            Ok(()) => plan.files.push(x.file),
            Err(e) => {
                log(&format!(" - {}: {e}", x.file.rel));
                failed += 1;
                plan.manual.push(x.manual);
            }
        }
    }
    log(&format!("막힌 파일 {total}개 중 {}개를 받았어요.", total - failed));
    Ok(())
}

// 화면에서 요청하면 바로 돌려주고, 뒤에서 설치한다. 진행 상황은 로그(game:log)와 packs:state 알림으로 보낸다.
fn start(app: AppHandle, req: Request) -> Value {
    // 모드팩 업데이트(이미 있는 인스턴스를 바꿈)는 그 인스턴스의 게임이 꺼져 있어야 한다. 새로 설치는 게임 중에도 된다.
    if req.target.as_deref().is_some_and(crate::game::is_busy) {
        return json!({ "ok": false, "error": "이 인스턴스의 게임이 켜져 있어요. 게임을 끈 뒤 업데이트해 주세요." });
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 다른 것을 받는 중이에요. 끝난 뒤 다시 해 주세요." });
    };
    // 화면에 보낼 진행 상태: 어느 인스턴스인지(아직 없으면 null), 이름, 지금 하는 일, 퍼센트(모르면 null)
    let title = req.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "모드팩".into());
    let who: Arc<std::sync::Mutex<(Option<String>, String)>> = Arc::new(std::sync::Mutex::new((None, title)));
    let progress = {
        let (app, who) = (app.clone(), who.clone());
        move |text: &str, percent: Option<u8>, detail: &str| {
            let (id, name) = who.lock().unwrap().clone();
            let _ = app.emit("packs:state", json!({ "state": "running", "instanceId": id, "name": name, "text": text, "percent": percent, "detail": detail }));
        }
    };
    progress("준비하는 중", None, "");
    let app2 = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let log = {
            let app = app.clone();
            let progress = progress.clone();
            move |t: &str| {
                logbus::log(&app, t);
                // 진행률 줄("모드팩 받는 중... 42% · 3.4MB/s · 약 2분 남음")과 단계 줄을 화면용 진행 상태로도 보낸다
                if let Some(c) = crate::re!(r"^(.+?)\.\.\. (\d{1,3})%(?: · (.+))?$").captures(t) {
                    progress(&c[1], c[2].parse::<u8>().ok().map(|p| p.min(100)), c.get(3).map(|m| m.as_str()).unwrap_or(""));
                } else if let Some(stage) = t.strip_prefix("단계: ") {
                    progress(stage, None, ""); // "게임 파일 받는 중", "모드 로더 설치 중" 등 퍼센트가 없는 단계
                } else if t.ends_with("...") && !t.starts_with(' ') {
                    progress(t.trim_end_matches('.'), None, "");
                }
            }
        };
        let announce = {
            let (who, progress) = (who.clone(), progress.clone());
            move |id: &str, name: &str| {
                *who.lock().unwrap() = (Some(id.to_string()), name.to_string());
                progress("받는 중", None, "");
            }
        };
        let r = run(req, &control, &log, &announce).await;
        crate::game::end_task(&app);
        match r {
            Ok(v) => {
                // 설치·업데이트한 인스턴스 모드 악성코드 흔적 검사 (T, 뒤에서)
                if let Some(id) = who.lock().unwrap().0.clone() {
                    crate::mods::malware::check_instance_later(id);
                }
                let _ = app.emit("packs:state", json!({ "state": "done", "result": v }));
            }
            Err(e) => {
                let msg = if control.cancelled() { "받기를 취소했어요.".to_string() } else { e };
                log(&format!("모드팩 오류: {msg}"));
                let _ = app.emit("packs:state", json!({ "state": "error", "error": msg }));
            }
        }
    });
    // 작업이 비정상 종료(panic)해도 '받는 중' 상태가 남지 않게 한다
    tauri::async_runtime::spawn(async move {
        if task.await.is_err() {
            crate::game::end_task(&app2);
            let _ = app2.emit("packs:state", json!({ "state": "error", "error": "모드팩 설치가 예상치 못하게 멈췄어요." }));
        }
    });
    json!({ "ok": true })
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn safe_api_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

#[tauri::command]
pub fn packs_providers() -> Value {
    json!({ "modrinth": true, "curseforge": curseforge::key().is_some(), "curseforgeKeyFile": paths::user_data().join(curseforge::KEY_FILE).to_string_lossy() })
}

// 모드팩 찾기 필터: 정렬(relevance·downloads·follows·newest·updated, 빈 값이면 자동), 마인크래프트 버전, 모드 로더, 분류. 비어 있으면 그 조건은 쓰지 않는다.
// FTB는 정렬·필터를 지원하지 않아 무시한다.
#[derive(Default)]
pub struct Filters {
    pub sort: String,
    pub mc: String,
    pub loader: String,
    pub categories: Vec<String>,
}

// 분류는 영문 소문자·숫자·-·+만 (주소 조건에 넣기 전에 검사)
fn safe_filter_word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '+')
}

// 버전 목록의 한 쪽 크기 (찾기 화면의 버전 칸)
pub(crate) const VERSION_PAGE: usize = 50;
// page쪽의 첫 줄 번호 (너무 큰 쪽은 막는다)
pub(crate) fn page_index(page: u32) -> usize {
    page.min(10_000) as usize * VERSION_PAGE
}

// 한 번에 다 받는 목록(Modrinth·FTB)을 마인크래프트 버전·로더로 거르고 page쪽만. 빈 값은 거르지 않는다
fn page_rows(list: Vec<Value>, mc: &str, loader: &str, page: u32) -> (Vec<Value>, u64) {
    let has = |v: &Value, key: &str, want: &str| want.is_empty() || v[key].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(want))));
    let kept: Vec<Value> = list.into_iter().filter(|v| has(v, "mc", mc) && has(v, "loaders", loader)).collect();
    let total = kept.len() as u64;
    (kept.into_iter().skip(page_index(page)).take(VERSION_PAGE).collect(), total)
}

pub(crate) fn clean_filters(sort: &str, mc: &str, loader: &str, categories: &[String]) -> Result<Filters, String> {
    if !sort.is_empty() && !["relevance", "downloads", "follows", "newest", "updated", "popularity", "category", "gameversion", "name", "author"].contains(&sort) {
        return Err("정렬 방법이 올바르지 않아요.".into());
    }
    if !mc.is_empty() && !instance::safe_version(mc) {
        return Err("마인크래프트 버전이 올바르지 않아요.".into());
    }
    if !loader.is_empty() && !["forge", "neoforge", "fabric", "quilt", "paper", "purpur", "folia", "spigot", "craftbukkit"].contains(&loader) {
        return Err("모드 로더가 올바르지 않아요.".into());
    }
    if categories.len() > 8 || !categories.iter().all(|c| safe_filter_word(c)) {
        return Err("분류 이름이 올바르지 않아요.".into());
    }
    Ok(Filters { sort: sort.into(), mc: mc.into(), loader: loader.into(), categories: categories.to_vec() })
}

// 고를 수 있는 분류 목록: { categories: [{ id, name }] } (FTB는 빈 목록)
#[tauri::command]
pub async fn packs_categories(provider: String) -> Value {
    let r = match provider.as_str() {
        "modrinth" => modrinth::categories().await,
        "curseforge" => curseforge::categories().await,
        "ftb" => Ok(vec![]),
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(list) => json!({ "ok": true, "categories": list }),
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub async fn packs_search(provider: String, query: String, offset: u32, sort: Option<String>, mc: Option<String>, loader: Option<String>, categories: Option<Vec<String>>) -> Value {
    let q: String = query.chars().filter(|c| !c.is_control()).take(100).collect();
    let filters = match clean_filters(sort.as_deref().unwrap_or(""), mc.as_deref().unwrap_or(""), loader.as_deref().unwrap_or(""), &categories.unwrap_or_default()) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    let r = match provider.as_str() {
        "modrinth" => modrinth::search(&q, offset.min(10_000), &filters).await,
        "curseforge" => curseforge::search(&q, offset.min(10_000), &filters).await,
        "ftb" => ftb::search(&q, offset.min(10_000)).await,
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(mut v) => {
            v["ok"] = true.into();
            v
        }
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub async fn packs_versions(provider: String, project_id: String, mc: Option<String>, loader: Option<String>, page: Option<u32>) -> Value {
    if !safe_api_id(&project_id) {
        return fail("모드팩을 다시 골라 주세요.");
    }
    // 쪽을 주면(상세의 버전 칸) 거른 뒤 그 쪽 50개와 전체 수. 안 주면 예전처럼 받은 목록 그대로 (빠른 설치·업데이트가 쓴다)
    if let Some(page) = page {
        let f = match clean_filters("", mc.as_deref().unwrap_or(""), loader.as_deref().unwrap_or(""), &[]) {
            Ok(f) => f,
            Err(e) => return fail(e),
        };
        let r = match provider.as_str() {
            "curseforge" => curseforge::versions_page(&project_id, &f.mc, &f.loader, page).await,
            "modrinth" => modrinth::versions(&project_id).await.map(|l| page_rows(l, &f.mc, &f.loader, page)),
            "ftb" => ftb::versions(&project_id).await.map(|l| page_rows(l, &f.mc, &f.loader, page)),
            _ => Err("모르는 곳이에요.".into()),
        };
        return match r {
            Ok((v, total)) => json!({ "ok": true, "versions": v, "total": total }),
            Err(e) => fail(e),
        };
    }
    let r = match provider.as_str() {
        "modrinth" => modrinth::versions(&project_id).await,
        "curseforge" => curseforge::versions(&project_id).await,
        "ftb" => ftb::versions(&project_id).await,
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(v) => json!({ "ok": true, "versions": v }),
        Err(e) => fail(e),
    }
}

fn source_of(provider: &str, project_id: &str, version_id: &str) -> Result<Source, String> {
    if !safe_api_id(project_id) || !safe_api_id(version_id) {
        return Err("모드팩 버전을 다시 골라 주세요.".into());
    }
    match provider {
        "modrinth" => Ok(Source::Modrinth { version_id: version_id.into() }),
        "curseforge" => Ok(Source::CurseForge { project_id: project_id.into(), file_id: version_id.into() }),
        "ftb" => Ok(Source::Ftb { pack_id: project_id.into(), version_id: version_id.into() }),
        _ => Err("모르는 곳이에요.".into()),
    }
}

#[tauri::command]
pub fn packs_install(app: AppHandle, provider: String, project_id: String, version_id: String, title: String, icon: Option<String>) -> Value {
    match source_of(&provider, &project_id, &version_id) {
        Ok(source) => start(app, Request { source, title: Some(title), icon, target: None }),
        Err(e) => fail(e),
    }
}

// 받아 둔 모드팩 파일(.mrpack, CurseForge zip)을 골라서 설치한다.
#[tauri::command]
pub async fn packs_import_file(app: AppHandle) -> Value {
    use tauri_plugin_dialog::DialogExt;
    // 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_IMPORT=파일 이면 파일 고르기 창 없이 그 파일을 불러온다 (자동 시험용). 배포판에는 이 코드가 없다.
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("MYLAUNCHER_TEST_IMPORT").map(PathBuf::from).filter(|p| p.is_file()) {
        return start(app, Request { source: Source::File(p), title: None, icon: None, target: None });
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("모드팩 파일 선택").add_filter("모드팩·인스턴스 (.mrpack, .zip)", &["mrpack", "zip"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(path) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
    start(app, Request { source: Source::File(path), title: None, icon: None, target: None })
}

// 모드팩 파일(.mrpack, .zip)인지 확인한다 (끌어다 놓은 파일용).
fn is_pack_file(p: &Path) -> bool {
    p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mrpack") || e.eq_ignore_ascii_case("zip"))
}

// 창에 끌어다 놓은 모드팩 파일을 새 인스턴스로 설치한다. 파일 고르기 창 없이 경로를 바로 받는다.
#[tauri::command]
pub fn packs_import_path(app: AppHandle, path: String) -> Value {
    let p = PathBuf::from(path);
    if !is_pack_file(&p) {
        return fail("모드팩 파일(.mrpack, .zip)만 끌어다 놓을 수 있어요.");
    }
    start(app, Request { source: Source::File(p), title: None, icon: None, target: None })
}

// 인스턴스의 모드팩에 새 버전이 있는지 확인한다 (런처 업데이트와는 별개).
#[tauri::command]
pub async fn packs_check_update(id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return json!({ "ok": true, "hasUpdate": false, "tracked": false }) };
    let Some(src) = inst.source.clone() else { return json!({ "ok": true, "hasUpdate": false, "tracked": false }) };
    let list = match src.provider.as_str() {
        "modrinth" => modrinth::versions(&src.project_id).await,
        "curseforge" => curseforge::versions(&src.project_id).await,
        "ftb" => ftb::versions(&src.project_id).await,
        _ => return json!({ "ok": true, "hasUpdate": false, "tracked": false }),
    };
    match list {
        Ok(l) => match pick_update(&l, &inst.mc_version, &inst.loader, &src.version_id) {
            Some(latest) => json!({ "ok": true, "tracked": true, "hasUpdate": true, "latest": latest, "current": src.version_name }),
            None => json!({ "ok": true, "tracked": true, "hasUpdate": false, "current": src.version_name }),
        },
        Err(e) => fail(e),
    }
}

// 최신 순 버전 목록에서 "업데이트할 버전"을 고른다. 같은 마인크래프트 버전(과 모드 로더)용만 본다:
// 모드팩이 새 마인크래프트 버전으로 넘어간 것은 월드가 깨질 수 있어서 자동으로 권하지 않는다.
// 지금 버전이 그중 가장 새것이면(또는 맞는 버전이 없으면) None.
pub fn pick_update(list: &[Value], mc: &str, loader: &str, current_id: &str) -> Option<Value> {
    let fits = |v: &&Value| {
        let has = |key: &str, want: &str| v[key].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(want))));
        let loaders_known = v["loaders"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| !s.is_empty())));
        has("mc", mc) && (loader == "vanilla" || !loaders_known || has("loaders", loader))
    };
    let newest = list.iter().find(fits)?;
    (newest["id"].as_str() != Some(current_id)).then(|| newest.clone())
}

#[tauri::command]
pub fn packs_update(app: AppHandle, id: String, version_id: String) -> Value {
    let Some(src) = instance::read(&id).filter(|i| i.managed.is_none()).and_then(|i| i.source) else { return fail("모드팩으로 만든 인스턴스가 아니에요.") };
    match source_of(&src.provider, &src.project_id, &version_id) {
        Ok(source) => start(app, Request { source, title: None, icon: None, target: Some(id) }),
        Err(e) => fail(e),
    }
}

// 직접 받아야 하는 파일의 웹 페이지를 연다 (CurseForge·Modrinth 주소만).
// 모드팩 업데이트 전 "이번 업데이트로 바뀌는 것" (M): 새 버전의 파일 목록을 읽어 지금 모드팩 파일 목록과 비교한다.
// Modrinth·CurseForge는 모드팩 파일(수 MB)을 pack-cache에 받아 읽는다 (업데이트할 때 그대로 다시 쓴다). 막힌 파일은 비교하지 않는다.
#[tauri::command]
pub async fn packs_update_preview(id: String, version_id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let Some(src) = inst.source.clone() else { return fail("모드팩으로 만든 인스턴스가 아니에요.") };
    let source = match source_of(&src.provider, &src.project_id, &version_id) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let quiet = |_: &str| {};
    let plan = async {
        let cache = paths::user_data().join("pack-cache");
        let cancel = tokio_util::sync::CancellationToken::new();
        let archive = match &source {
            Source::Modrinth { version_id } => modrinth::archive(version_id, &cache).await?,
            Source::CurseForge { project_id, file_id } => curseforge::archive(project_id, file_id, &cache).await?,
            Source::Ftb { pack_id, version_id } => return ftb::plan(pack_id, version_id).await.map(|p| p.0),
            Source::File(_) => return Err("비교할 수 없어요.".to_string()),
        };
        if archive.blocked {
            return Err("이 모드팩은 미리 볼 수 없어요.".to_string());
        }
        if !archive.keep {
            if archive.source.provider == "curseforge" {
                download::download_curseforge(vec![archive.file.clone()], STAGE, cancel, &quiet).await?;
            } else {
                download::download_all(vec![archive.file.clone()], STAGE, true, cancel, &quiet).await?;
            }
        }
        let zp = archive.file.path.clone();
        let (index, manifest) = tauri::async_runtime::spawn_blocking(move || Ok::<_, String>((read_zip_json(&zp, "modrinth.index.json")?, read_zip_json(&zp, "manifest.json")?)))
            .await
            .map_err(|e| e.to_string())??;
        match (index, manifest) {
            (Some(index), _) => modrinth::parse_index(&index),
            (None, Some(m)) if m["manifestType"] == "minecraftModpack" => curseforge::plan(&m, &quiet).await,
            _ => Err("모드팩 파일을 읽지 못했어요.".to_string()),
        }
    };
    match plan.await {
        Ok(plan) => {
            let mut old = read_tracked(&instance::dir_of(&id));
            let mut new: Vec<String> = plan.files.iter().map(|f| f.rel.clone()).collect();
            // 버전을 고정한 모드(U)는 바뀌지 않으므로 비교에서 빼고 이름만 알린다
            let id2 = id.clone();
            let guard = tauri::async_runtime::spawn_blocking(move || crate::mods::pins::pack_guard(&id2)).await.ok();
            if let Some(g) = &guard {
                old.retain(|r| !g.covers(r));
                new.retain(|r| !g.covers(r));
            }
            let mut v = crate::mods::patchnotes::summary(&crate::mods::patchnotes::pack_changes(&old, &new));
            v["pinned"] = json!(guard.map(|g| g.names).unwrap_or_default());
            v["ok"] = json!(true);
            v["known"] = json!(!old.is_empty()); // 예전 목록이 없으면(아주 옛 설치) 모두 "추가"로 보여 비교가 맞지 않는다
            v
        }
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub fn packs_open_link(app: AppHandle, url: String) -> String {
    use tauri_plugin_opener::OpenerExt;
    if !https_host_in(&url, LINK_HOSTS) {
        return "열 수 없는 주소예요.".into();
    }
    app.opener().open_url(url, None::<&str>).map(|_| String::new()).unwrap_or_else(|e| e.to_string())
}

// 소개 글 속 링크가 열어도 되는 주소인지: https, 계정·포트 없음, 이름 있는 바깥 서버 (내 컴퓨터·IP 주소는 안 됨)
// 확인 없이 열어도 되는 곳이면 Some(true), 한 번 물어야 하면 Some(false), 못 여는 주소면 None.
pub fn web_link_trust(url: &str) -> Option<bool> {
    if url.len() > 2048 {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let url::Host::Domain(host) = u.host()? else { return None };
    if !host.contains('.') || host.ends_with(".localhost") || host.ends_with(".local") {
        return None;
    }
    Some(LINK_HOSTS.contains(&host))
}

// 소개 글 속 링크 열기. 처음 보는 사이트면 confirmed=false일 때 열지 않고 사이트 이름을 돌려준다 (화면이 한 번 묻는다).
#[tauri::command]
pub fn packs_open_web_link(app: AppHandle, url: String, confirmed: bool) -> Value {
    use tauri_plugin_opener::OpenerExt;
    let Some(trusted) = web_link_trust(&url) else { return json!({ "ok": false, "error": "열 수 없는 주소예요." }) };
    if !trusted && !confirmed {
        let host = url::Url::parse(&url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        return json!({ "ok": false, "needConfirm": true, "host": host });
    }
    match app.opener().open_url(url, None::<&str>) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": format!("브라우저를 열지 못했어요. ({e})") }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn web_links_are_checked() {
        assert_eq!(web_link_trust("https://github.com/a/b/issues"), Some(true));
        assert_eq!(web_link_trust("https://www.youtube.com/watch?v=abcdefghijk"), Some(true));
        assert_eq!(web_link_trust("https://discord.gg/abc"), Some(false));
        for bad in ["http://discord.gg/abc", "https://user@discord.gg/", "https://discord.gg:8443/", "https://127.0.0.1/", "https://localhost/", "https://a.localhost/", "https://[::1]/", "file:///C:/x", "javascript:alert(1)"] {
            assert_eq!(web_link_trust(bad), None, "{bad}");
        }
    }

    #[test]
    fn version_pages_filter_then_slice() {
        let list: Vec<Value> = (0..120).map(|i| json!({ "id": i.to_string(), "mc": [if i % 2 == 0 { "1.20.1" } else { "26.3" }], "loaders": ["Fabric"] })).collect();
        let (p0, total) = page_rows(list.clone(), "", "", 0);
        assert_eq!((p0.len(), total), (50, 120));
        let (p2, _) = page_rows(list.clone(), "", "", 2);
        assert_eq!((p2.len(), p2[0]["id"].as_str()), (20, Some("100")));
        let (p, total) = page_rows(list.clone(), "26.3", "fabric", 1); // 로더는 대소문자를 보지 않는다
        assert_eq!((p.len(), total, p[0]["id"].as_str()), (10, 60, Some("101")));
        assert!(page_rows(list, "", "forge", 0).0.is_empty());
        assert_eq!(page_index(u32::MAX), 10_000 * VERSION_PAGE);
    }

    #[test]
    fn search_filters_are_checked() {
        assert!(clean_filters("", "", "", &[]).is_ok());
        assert!(clean_filters("newest", "1.20.1", "fabric", &["lightweight".into(), "16x".into()]).is_ok());
        assert!(clean_filters("bogus", "", "", &[]).is_err());
        assert!(clean_filters("", "../x", "", &[]).is_err());
        assert!(clean_filters("", "", "vanilla", &[]).is_err());
        assert!(clean_filters("", "", "", &["A b".into()]).is_err());
    }

    #[test]
    fn dropped_pack_files_are_checked() {
        let dir = std::env::temp_dir().join(format!("mlw-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, ok) in [("a.zip", true), ("b.MRPACK", true), ("c.jar", false), ("d", false)] {
            let f = dir.join(name);
            std::fs::write(&f, b"x").unwrap();
            assert_eq!(is_pack_file(&f), ok, "{name}");
        }
        assert!(!is_pack_file(&dir.join("missing.zip")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_paths() {
        assert_eq!(safe_rel("mods/a.jar").unwrap(), PathBuf::from("mods").join("a.jar"));
        assert!(safe_rel("config\\x\\y.toml").is_some());
        for bad in
            ["../a", "mods/../../a", "/abs", "\\abs", "C:/x", "mods//a", "mods/.", "", "instance.json", ".mylauncher-pack.json", "mods/a?.jar", "mods/CON", "mods/nul.txt", "mods/a.", "mods/com1.jar"]
        {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        assert!(safe_rel("mods/console.jar").is_some() && safe_rel("mods/company.jar").is_some());
        // 짧은 이름(8.3)·서버 정보 파일·저장본도 막는다
        for bad in ["INSTAN~1.JSO", "mods/PROGRA~1/a.jar", "SERVER~2.JSO", "server.json", "instance.json.bak", "Instance.JSON.broken"] {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        for ok in ["mods/name~v1.jar", "mods/Mod~1.0.2.jar", "config/a~b.toml", "mods/~1"] {
            assert!(safe_rel(ok).is_some(), "{ok}");
        }
        assert!(https_host_in("https://cdn.modrinth.com/data/a.jar", &["cdn.modrinth.com"]));
        assert!(!https_host_in("http://cdn.modrinth.com/a", &["cdn.modrinth.com"]) && !https_host_in("https://cdn.modrinth.com.evil.io/a", &["cdn.modrinth.com"]));
        assert!(!https_host_in("https://user@cdn.modrinth.com/a", &["cdn.modrinth.com"]) && !https_host_in("https://cdn.modrinth.com:444/a", &["cdn.modrinth.com"]));
    }

    #[test]
    fn update_stays_on_same_minecraft_version() {
        let list = vec![
            json!({ "id": "c", "number": "15.0", "mc": ["26.3"], "loaders": ["fabric"] }),
            json!({ "id": "b", "number": "5.5", "mc": ["1.20.1"], "loaders": ["fabric"] }),
            json!({ "id": "a", "number": "5.4", "mc": ["1.20.1"], "loaders": ["fabric"] }),
            json!({ "id": "f", "number": "5.5-forge", "mc": ["1.20.1"], "loaders": ["forge"] }),
        ];
        assert_eq!(pick_update(&list, "1.20.1", "fabric", "a").unwrap()["id"], "b"); // 26.3용은 건너뛴다
        assert!(pick_update(&list, "1.20.1", "fabric", "b").is_none()); // 이미 그 버전에서 가장 새것
        assert_eq!(pick_update(&list, "1.20.1", "forge", "x").unwrap()["id"], "f");
        assert!(pick_update(&list, "1.19.2", "fabric", "a").is_none()); // 맞는 버전이 없다
                                                                        // 로더 정보가 없는 목록(FTB 등)은 마인크래프트 버전만 본다
        assert_eq!(pick_update(&[json!({ "id": "n", "mc": ["1.20.1"], "loaders": [""] })], "1.20.1", "neoforge", "o").unwrap()["id"], "n");
    }

    #[test]
    fn prism_export() {
        let pack = json!({ "components": [{ "uid": "org.lwjgl3", "version": "3.3.1" }, { "uid": "net.minecraft", "version": "1.20.1" }, { "uid": "net.minecraftforge", "version": "47.4.20" }], "formatVersion": 1 });
        let p = parse_mmc(&pack, "Soulrend/", Some("InstanceType=OneSix\nname=Soulrend RPG\niconKey=x")).unwrap();
        assert_eq!((p.name.as_str(), p.mc.as_str(), p.loader.as_str(), p.loader_version.as_str()), ("Soulrend RPG", "1.20.1", "forge", "47.4.20"));
        assert_eq!(p.overrides, vec!["Soulrend/.minecraft/", "Soulrend/minecraft/"]);
        let v = parse_mmc(&json!({ "components": [{ "uid": "net.minecraft", "version": "1.21.1" }] }), "", None).unwrap();
        assert_eq!((v.loader.as_str(), v.name.as_str(), v.overrides[0].as_str()), ("vanilla", "불러온 인스턴스", ".minecraft/"));
        assert!(parse_mmc(&json!({ "components": [] }), "", None).is_err());
    }

    #[test]
    fn overrides_stay_inside_instance() {
        let d = std::env::temp_dir().join(format!("mln-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let zip_path = d.join("p.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, body) in [
            ("overrides/config/a.toml", "a"),
            ("overrides/../evil.txt", "x"),
            ("client-overrides/config/a.toml", "b"),
            ("overrides/instance.json", "{}"),
            ("other/skip.txt", "s"),
            ("modrinth.index.json", "{\"k\":1}"),
        ] {
            w.start_file(name, opt).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        let dest = d.join("inst");
        let n = extract_overrides(&zip_path, &["overrides/".into(), "client-overrides/".into()], &dest).unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(dest.join("config").join("a.toml")).unwrap(), "b"); // 뒤 폴더가 덮어쓴다
        assert!(!d.join("evil.txt").exists() && !dest.join("instance.json").exists() && !dest.join("skip.txt").exists());
        assert_eq!(read_zip_json(&zip_path, "modrinth.index.json").unwrap().unwrap()["k"], 1);
        assert!(read_zip_json(&zip_path, "manifest.json").unwrap().is_none());
        let _ = std::fs::remove_dir_all(d);
    }
}
