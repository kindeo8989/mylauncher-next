// 모드 자동 동기화 본체 (기존 game/mods.js의 syncMods): 서버 목록과 mods·config·리소스팩·셰이더팩 폴더를 맞춘다.
// 1) 받을 파일을 가려내고 2) 임시 폴더(mylauncher-staging)에 여러 개씩 받은 뒤 3) 전부 성공하면 기록(journal)을 남기며 한꺼번에 옮긴다.
// 옮기다 실패하면 모두 원래대로 되돌린다. 지난번에 옮기다 끊겼다면(전원 꺼짐) 다음 시작 때 먼저 되돌린다.
use crate::core::speed::SpeedMeter;
use crate::core::{http, system};
use crate::game::control::CANCELLED;
use crate::mods::manifest::{self, Item, Kind};
use crate::mods::state::{self, HashCache};
use futures_util::StreamExt;
use serde_json::{json, Value};
use sha2::Digest;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

const MOD_SPACE_MARGIN: u64 = 512 * 1024 * 1024;
const MAX_PARALLEL: usize = 6;
const STAGING_DIR: &str = "mylauncher-staging";
const JOURNAL_FILE: &str = "journal.json";
const KEPT_DIR: &str = "mylauncher-replaced"; // 휴지통으로 보내지 못한 옛 파일을 지우지 않고 두는 폴더
const RETRY_DELAYS_MS: [u64; 2] = [1000, 3000];
const LAST_MANIFEST_FILE: &str = "mylauncher-last-manifest.json";
const OFFLINE_NOTICE: &str = "알림: 모드 목록을 확인하지 못해 지난번 모드로 켜요.";
pub const MC: &str = crate::game::install::MC_VERSION;
pub const FORGE: &str = crate::game::install::FORGE_VERSION;

// ---- 적용 기록(journal) ----
// 기록은 파일이라 믿지 않는다 (L-19): 되돌릴 때 쓰는 경로는 모두 다시 검사한다.
// - dest(되돌릴 파일): 게임 폴더 안의 안전한 상대 경로여야 하고, 첫 폴더는 mods·config·resourcepacks·shaderpacks 중 하나(또는 상태 파일 하나)여야 하며,
//   그 아래 길에 바로가기·폴더 연결(링크)이 없어야 한다.
// - backup(옛 파일을 맡겨 둔 곳): 임시 폴더(staging)의 old 안에 있어야 하고, 링크가 없어야 한다.
// 이상한 항목은 건너뛰고 알린다 (나머지 안전한 항목은 계속 되돌린다).
const SYNC_DIRS: [&str; 4] = ["mods", "config", "resourcepacks", "shaderpacks"];

// base 안의 상대 경로 조각들 (안전하지 않으면 None). raw는 base로 시작하는 절대 경로여야 한다.
fn rel_parts(base: &Path, raw: &str) -> Option<Vec<String>> {
    use std::path::Component;
    let rel = Path::new(raw).strip_prefix(base).ok()?;
    let mut parts = vec![];
    for c in rel.components() {
        let Component::Normal(s) = c else { return None };
        parts.push(s.to_str()?.to_string());
    }
    crate::core::relpath::is_safe_rel(&parts.join("/")).then_some(parts)
}

// skip개의 조각 뒤부터 길에 링크(바로가기·폴더 연결)가 있으면 true
fn has_link_below(base: &Path, parts: &[String], skip: usize) -> bool {
    let mut cur = base.to_path_buf();
    for (i, p) in parts.iter().enumerate() {
        cur = cur.join(p);
        if i >= skip && std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink()) {
            return true;
        }
    }
    false
}

fn journal_dest(game: &Path, raw: &str) -> Option<PathBuf> {
    let parts = rel_parts(game, raw)?;
    let top_ok = (parts.len() == 1 && parts[0] == state::STATE_FILE) || (parts.len() >= 2 && SYNC_DIRS.contains(&parts[0].as_str()));
    // 첫 폴더 자체가 링크인 것(사용자가 모드 폴더를 다른 드라이브로 옮긴 경우)은 사용자의 선택이라 허용한다. 그 아래는 링크 금지.
    (top_ok && !has_link_below(game, &parts, 1)).then(|| Path::new(raw).to_path_buf())
}

fn journal_backup(staging: &Path, raw: &str) -> Option<PathBuf> {
    let parts = rel_parts(staging, raw)?;
    (parts.len() >= 2 && parts[0] == "old" && !has_link_below(staging, &parts, 0)).then(|| Path::new(raw).to_path_buf())
}

// 되돌린다. 돌려주는 값은 "되돌리다 실패한 개수"(이상해서 건너뛴 항목은 세지 않는다).
fn undo_journal(game: &Path, staging: &Path, entries: &[Value], log: &(dyn Fn(&str) + Sync)) -> usize {
    let mut failed = 0;
    for e in entries.iter().rev() {
        let (Some(dest), Some(backup)) = (e["dest"].as_str(), e["backup"].as_str()) else { continue };
        let (Some(dest), Some(backup)) = (journal_dest(game, dest), journal_backup(staging, backup)) else {
            log("되돌리기 기록에 이상한 경로가 있어서 그 항목은 건너뛰었어요.");
            continue;
        };
        let (dest, backup) = (dest.as_path(), backup.as_path());
        let r = if e["hadOld"] == true {
            if backup.exists() {
                let _ = std::fs::remove_file(dest);
                std::fs::rename(backup, dest)
            } else {
                Ok(())
            }
        } else {
            std::fs::remove_file(dest).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
        };
        if let Err(err) = r {
            failed += 1;
            log(&format!("되돌리기 실패: {} ({err})", dest.file_name().unwrap_or_default().to_string_lossy()));
        }
    }
    failed
}

fn rm_dir(d: &Path) {
    for _ in 0..10 {
        match std::fs::remove_dir_all(d) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

// 임시 폴더 안 old(바뀌거나 지워진 옛 파일을 맡겨 둔 곳)의 파일들. 링크는 따라가지도 건드리지도 않는다.
fn old_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_symlink() => {}
            Ok(m) if m.is_dir() && depth < 8 => old_files(&p, out, depth + 1),
            Ok(m) if m.is_file() => out.push(p),
            _ => {}
        }
    }
}

// 휴지통으로 보내지 못한 옛 파일을 지우지 않고 game/mylauncher-replaced/<시각>/ 으로 옮겨 둔다. 옮겼으면 true.
fn keep_old(game: &Path, old: &Path) -> bool {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let to = game.join(KEPT_DIR).join(secs.to_string());
    std::fs::create_dir_all(&to).is_ok() && std::fs::rename(old, to.join("old")).is_ok()
}

// 임시 폴더를 치운다 (L-20): 바뀌거나 지워진 옛 파일은 영구 삭제하지 않고 한 번에 휴지통으로 보낸다.
// 휴지통으로 보내지 못하면 파일을 지우지 않고 game/mylauncher-replaced 로 옮겨 두고 알린다. 그것도 못 하면 임시 폴더를 그대로 둔다.
// trash는 휴지통으로 보내는 일 (시험이 바꿔 끼운다). 상태 기록 파일의 옛 복사본은 보관할 가치가 없어 보내지 않는다.
fn finish_staging(game: &Path, staging: &Path, log: &(dyn Fn(&str) + Sync), trash: &dyn Fn(&[PathBuf]) -> Result<(), String>) {
    let old = staging.join("old");
    let mut files = vec![];
    old_files(&old, &mut files, 0);
    files.retain(|f| f.file_name().is_some_and(|n| n != state::STATE_FILE));
    if !files.is_empty() {
        match trash(&files) {
            Ok(()) => log(&format!("바뀌거나 지운 옛 파일 {}개를 휴지통으로 보냈어요.", files.len())),
            Err(e) => {
                if !keep_old(game, &old) {
                    log(&format!("경고: 옛 파일 {}개를 휴지통으로 보내지 못했고 옮겨 두지도 못해서 {} 폴더에 그대로 뒀어요. ({e})", files.len(), STAGING_DIR));
                    return;
                }
                log(&format!("경고: 옛 파일 {}개를 휴지통으로 보내지 못해서 {KEPT_DIR} 폴더에 남겨 뒀어요. ({e})", files.len()));
            }
        }
    }
    rm_dir(staging);
}

fn recover_staging(staging: &Path, log: &(dyn Fn(&str) + Sync), trash: &dyn Fn(&[PathBuf]) -> Result<(), String>) {
    if !staging.exists() {
        return;
    }
    let game = staging.parent().unwrap_or(staging);
    if let Some(Value::Array(entries)) = crate::core::jsonfile::read_json_value(&staging.join(JOURNAL_FILE)) {
        if !entries.is_empty() {
            log("지난번 모드 적용이 끝나지 않아서 원래대로 되돌려요...");
            if undo_journal(game, staging, &entries, log) > 0 {
                log("일부를 되돌리지 못해서 임시 폴더를 지우지 않고 두었어요. 다음에 켤 때 다시 시도해요.");
                return;
            }
        }
    }
    finish_staging(game, staging, log, trash);
}

struct Tx {
    staging: PathBuf,
    journal: Vec<Value>,
    counter: usize,
}

impl Tx {
    fn save(&self) -> std::io::Result<()> {
        crate::core::jsonfile::write_atomic(&self.staging.join(JOURNAL_FILE), serde_json::to_string(&self.journal).unwrap().as_bytes()).map_err(std::io::Error::other)
    }
    fn begin(&mut self, dest: &Path) -> std::io::Result<()> {
        // 옛 파일은 old/<번호>/<원래 파일 이름> 에 맡긴다 (나중에 휴지통에서 이름이 보이도록)
        let backup_dir = self.staging.join("old").join(self.counter.to_string());
        std::fs::create_dir_all(&backup_dir)?;
        let had_old = dest.exists();
        let backup = backup_dir.join(dest.file_name().unwrap_or_default());
        self.counter += 1;
        self.journal.push(json!({ "dest": dest.to_string_lossy(), "hadOld": had_old, "backup": backup.to_string_lossy() }));
        self.save()?; // 바꾸기 전에 먼저 기록한다
        if had_old {
            std::fs::rename(dest, &backup)?;
        }
        Ok(())
    }
    fn install(&mut self, temp: &Path, dest: &Path) -> std::io::Result<()> {
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        self.begin(dest)?;
        std::fs::rename(temp, dest)
    }
    fn remove(&mut self, dest: &Path) -> std::io::Result<()> {
        self.begin(dest)
    }
    fn write_file(&mut self, dest: &Path, text: &str) -> std::io::Result<()> {
        let temp = self.staging.join("new").join(format!("write-{}", self.counter));
        std::fs::create_dir_all(temp.parent().unwrap())?;
        std::fs::write(&temp, text)?;
        self.install(&temp, dest)
    }
}

// 설정 파일 경로가 링크(심볼릭 링크·폴더 연결)를 거치면 게임 폴더 밖 파일을 덮어쓸 수 있어서 거부한다.
fn assert_no_link(root: &Path, file: &Path, name: &str) -> Result<(), String> {
    let bad = || format!("설정 파일 경로가 올바르지 않아요: {name}");
    let rel = file.strip_prefix(root).map_err(|_| bad())?;
    let mut cur = root.to_path_buf();
    let mut parts = vec![cur.clone()];
    for p in rel.components() {
        cur = cur.join(p);
        parts.push(cur.clone());
    }
    for p in parts {
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_symlink() => return Err(bad()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return Err(bad()),
        }
    }
    if let Ok(real_root) = std::fs::canonicalize(root) {
        let mut probe = file.to_path_buf();
        while !probe.exists() {
            match probe.parent() {
                Some(p) => probe = p.to_path_buf(),
                None => break,
            }
        }
        if let Ok(real) = std::fs::canonicalize(&probe) {
            if !real.starts_with(&real_root) {
                return Err(bad());
            }
        }
    }
    Ok(())
}

struct Job {
    item: Item,
    label: String,
    file: PathBuf,
    temp: PathBuf,
    replacing: bool,
}

struct Retryable(bool, String);

// 파일 하나를 임시 파일로 받는다. 크기·지문(sha256)이 목록과 같아야 한다.
async fn download_one(client: &reqwest::Client, job: &Job, received: &AtomicU64, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), Retryable> {
    let it = &job.item;
    let fail = |retry: bool, msg: String| Retryable(retry, format!("{}: {msg}", it.name));
    if let Some(p) = job.temp.parent() {
        std::fs::create_dir_all(p).map_err(|e| fail(false, e.to_string()))?;
    }
    // 집 서버 파일은 그 서버 인증서 지문을 확인하는 연결로 받는다 (home.rs)
    let home_client = match crate::mods::home::client_for(&it.url) {
        Some(Ok(c)) => Some(c),
        Some(Err(e)) => return Err(fail(false, e)),
        None => None,
    };
    let client = home_client.as_ref().unwrap_or(client);
    let result: Result<(), (bool, String)> = async {
        let res = manifest::fetch_checked(client, &it.url, Duration::from_secs(120), cancel).await.map_err(|e| (e.contains("시간 초과") || e.contains("연결"), e))?;
        let s = res.status().as_u16();
        if !res.status().is_success() {
            return Err((s >= 500 || s == 429, format!("서버 응답 오류 ({s})")));
        }
        let mut out = tokio::fs::File::create(&job.temp).await.map_err(|e| (false, e.to_string()))?;
        let mut h = sha2::Sha256::new();
        let mut got: u64 = 0;
        let mut last = Instant::now();
        let mut stream = res.bytes_stream();
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err((false, CANCELLED.into())),
                n = tokio::time::timeout(Duration::from_secs(120), stream.next()) => n.map_err(|_| (true, "시간 초과".to_string()))?,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|e| (true, http::short_error(&e)))?;
            got += chunk.len() as u64;
            if got > it.size {
                return Err((false, "목록에 적힌 크기보다 큰 파일이에요.".into()));
            }
            h.update(&chunk);
            out.write_all(&chunk).await.map_err(|e| (false, e.to_string()))?;
            received.store(got, Ordering::Relaxed);
            if last.elapsed() > Duration::from_secs(1) {
                last = Instant::now();
                log(&format!("{} 받는 중... {:.1}/{:.1}MB", job.label, got as f64 / 1048576.0, it.size as f64 / 1048576.0));
            }
        }
        out.flush().await.map_err(|e| (false, e.to_string()))?;
        if got != it.size {
            return Err((false, format!("크기가 달라요. (목록 {}, 받은 {got})", it.size)));
        }
        if hex::encode(h.finalize()) != it.sha256 {
            return Err((false, "파일 지문(sha256)이 목록과 달라요.".into()));
        }
        Ok(())
    }
    .await;
    if let Err((retry, msg)) = result {
        for _ in 0..10 {
            if std::fs::remove_file(&job.temp).is_ok() || !job.temp.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        return Err(if msg == CANCELLED { Retryable(false, CANCELLED.into()) } else { fail(retry && !cancel.is_cancelled(), msg) });
    }
    Ok(())
}

async fn download_with_retry(client: &reqwest::Client, job: &Job, received: &AtomicU64, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let mut attempt = 0;
    loop {
        match download_one(client, job, received, cancel, log).await {
            Ok(()) => return Ok(()),
            Err(Retryable(retry, msg)) => {
                if !retry || attempt >= RETRY_DELAYS_MS.len() || cancel.is_cancelled() {
                    return Err(msg);
                }
                received.store(0, Ordering::Relaxed);
                let d = RETRY_DELAYS_MS[attempt];
                log(&format!("{} 연결이 불안정해서 {}초 뒤 다시 받아요... ({}/{}번째)", job.label, d / 1000, attempt + 2, RETRY_DELAYS_MS.len() + 1));
                tokio::select! { _ = cancel.cancelled() => return Err(msg), _ = tokio::time::sleep(Duration::from_millis(d)) => {} }
                attempt += 1;
            }
        }
    }
}

pub struct SyncOptions {
    pub enabled_optional: Vec<String>,
    pub enabled_packs: Vec<String>,
    pub protected_configs: Vec<String>,
    pub verify: bool,
    pub preview: bool,
    pub backup_worlds: bool,
}

// 게임 시작에서 부른다: 설정을 읽어 동기화한다.
pub async fn sync_for_start(_app: &AppHandle, game: &Path, log: &(dyn Fn(&str) + Sync), verify: bool, backup_worlds: bool, preview: bool, cancel: CancellationToken) -> Result<(), String> {
    let opts = SyncOptions {
        enabled_optional: state::read_enabled_optional(),
        enabled_packs: state::read_enabled_packs(),
        protected_configs: state::read_protected_configs(),
        verify,
        preview,
        backup_worlds,
    };
    sync_mods(game, log, &opts, cancel).await.map(|_| ())
}

// 지난번에 끝까지 맞춘 모드가 지금도 그대로인가 (모드 목록을 받지 못했을 때만 본다).
// 남겨 둔 목록이 멀쩡하고, 기록(버전·지문·모드 이름)과 맞고, 모드·팩 파일이 크기·지문까지 같고, 설정 파일이 있어야 true.
fn last_sync_still_ok(hashes: &mut HashCache, game: &Path, opts: &SyncOptions) -> bool {
    let Some(m) = crate::core::jsonfile::read_json_value(&game.join(LAST_MANIFEST_FILE)) else { return false };
    if manifest::validate(&m).is_err() || m["minecraft"].as_str() != Some(MC) || m["loader"]["version"].as_str() != Some(FORGE) {
        return false;
    }
    let data = state::state_data(game);
    let version = m["version"].as_str().unwrap_or("");
    if state::read_state_version(game).as_deref() != Some(version) || data.get("fingerprint").and_then(|v| v.as_str()) != Some(manifest::fingerprint(&m).as_str()) {
        return false;
    }
    // 그사이 선택 모드를 켜거나 껐으면 지난번 모드와 달라서 쓸 수 없다
    let required = manifest::select_wanted(&m, &opts.enabled_optional);
    let wanted: HashSet<String> = required.iter().map(|r| r.name.to_lowercase()).collect();
    let recorded: HashSet<String> = state::read_state(game).iter().map(|n| n.to_lowercase()).collect();
    if wanted != recorded {
        return false;
    }
    let packs = manifest::select_packs(&m, &opts.enabled_packs);
    for kind in [Kind::ResourcePack, Kind::ShaderPack] {
        let want: HashSet<String> = packs.iter().filter(|p| p.kind == kind).map(|p| p.name.to_lowercase()).collect();
        let had: HashSet<String> = state::read_pack_state(game, kind).iter().map(|n| n.to_lowercase()).collect();
        if want != had {
            return false;
        }
    }
    let mods_dir = game.join("mods");
    let same = |hashes: &mut HashCache, base: &Path, item: &Item| {
        let file = item.name.split('/').fold(base.to_path_buf(), |p, s| p.join(s));
        std::fs::metadata(&file).is_ok_and(|meta| meta.len() == item.size) && hashes.sha256(&file).as_deref() == Some(item.sha256.as_str())
    };
    if !required.iter().all(|i| same(hashes, &mods_dir, i)) {
        return false;
    }
    if !packs.iter().all(|i| same(hashes, &game.join(i.kind.pack_dir().unwrap_or("resourcepacks")), i)) {
        return false;
    }
    let config_dir = game.join("config");
    manifest::select_configs(&m).iter().all(|i| i.name.split('/').fold(config_dir.clone(), |p, s| p.join(s)).is_file())
}

pub async fn sync_mods(game: &Path, log: &(dyn Fn(&str) + Sync), opts: &SyncOptions, cancel: CancellationToken) -> Result<Value, String> {
    let mut hashes = HashCache::open(game, !opts.verify);
    let r = sync_with(&mut hashes, game, log, opts, cancel).await;
    hashes.save(); // 중간에 실패·취소해도 그때까지 계산한 지문은 남긴다
    r
}

async fn sync_with(hashes: &mut HashCache, game: &Path, log: &(dyn Fn(&str) + Sync), opts: &SyncOptions, cancel: CancellationToken) -> Result<Value, String> {
    let mods_dir = game.join("mods");
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    log("모드 목록을 가져오는 중...");
    let m = match manifest::fetch_manifest(opts.preview, &cancel).await {
        Ok(m) => m,
        Err(e) => {
            if cancel.is_cancelled() {
                return Err(CANCELLED.into());
            }
            // GitHub에 닿지 못해도, 지난번에 끝까지 맞춘 모드가 그대로 있으면 그걸로 켠다 (무결성 검사 때는 안 한다).
            if !opts.verify && crate::core::system::blocking(|| last_sync_still_ok(hashes, game, opts)) {
                log(&format!("경고: {e}"));
                log(OFFLINE_NOTICE);
                return Ok(json!({ "downloaded": 0, "skipped": 0, "removed": 0, "unknown": [], "offline": true }));
            }
            return Err(e);
        }
    };
    let (mmc, mforge) = (m["minecraft"].as_str().unwrap_or(""), m["loader"]["version"].as_str().unwrap_or(""));
    if mmc != MC || mforge != FORGE {
        return Err(format!("런처 업데이트가 필요해요. (모드 목록: 마인크래프트 {mmc}, Forge {mforge} / 런처: {MC}, {FORGE})"));
    }
    let version = m["version"].as_str().unwrap_or("");
    log(&format!("모드 목록 {} {version} 확인", m["pack"].as_str().unwrap_or("")));
    if m["source"] == "home" {
        log(&format!("집 서버에서 받은 모드 목록이에요. (번호 {})", m["seq"]));
    } else if let Some(e) = m["homeError"].as_str() {
        log(&format!("경고: 집 서버에서 모드 목록을 받지 못해 GitHub 목록을 써요. ({e})"));
    }
    if m["channel"] == "preview" {
        log("먼저 받아 보기: 시험판 모드 목록을 쓰고 있어요. 문제가 생기면 설정에서 끌 수 있어요.");
    } else if m["previewMissing"] == true {
        log("먼저 받아 보기: 시험판 모드 목록이 아직 없어서 정식 목록을 써요.");
    }

    // 모드팩 버전이나 목록 내용이 바뀐 업데이트이면, 모드를 바꾸기 전에 월드를 백업한다 (설정에서 켠 경우만).
    let fp = manifest::fingerprint(&m);
    if opts.backup_worlds && !opts.verify {
        let prev = state::read_state_version(game);
        let prev_fp = state::state_data(game).get("fingerprint").and_then(|v| v.as_str()).map(String::from);
        if let Some(prev) = prev {
            let changed = prev != version || prev_fp.as_ref().is_some_and(|p| p != &fp);
            if state::safe_version(version) && changed {
                match crate::core::system::blocking(|| crate::game::backup::backup_worlds(game, &prev, version, &cancel, log)) {
                    Ok(crate::game::backup::BackupResult::Done { name, bytes, removed }) => {
                        log(&format!("월드 백업 완료: {name} ({}MB){}", bytes / 1024 / 1024, if removed.is_empty() { String::new() } else { format!(" · 오래된 백업 {}개 지움", removed.len()) }))
                    }
                    Ok(crate::game::backup::BackupResult::Space { bytes }) => {
                        log(&format!("경고: 디스크 공간이 모자라서 월드 백업을 건너뛰었어요. (월드 {}MB) 모드 업데이트는 계속해요.", bytes / 1024 / 1024))
                    }
                    Ok(crate::game::backup::BackupResult::Exists) => log("이 업데이트의 월드 백업이 이미 있고 그 뒤로 월드가 바뀌지 않아서 건너뛰어요."),
                    Ok(crate::game::backup::BackupResult::None) => {}
                    Err(e) => {
                        if cancel.is_cancelled() {
                            return Err(e);
                        }
                        log(&format!("경고: 월드 백업을 하지 못했어요. ({e}) 모드 업데이트는 계속해요."));
                    }
                }
            }
        }
    }

    let required = manifest::select_wanted(&m, &opts.enabled_optional);
    let configs = manifest::select_configs(&m);
    let packs = manifest::select_packs(&m, &opts.enabled_packs);
    let config_dir = game.join("config");
    let protected: HashSet<&String> = opts.protected_configs.iter().collect();
    let everything: Vec<(Item, PathBuf, String)> = required
        .iter()
        .map(|i| (i.clone(), mods_dir.clone(), String::new()))
        .chain(configs.iter().map(|i| (i.clone(), config_dir.clone(), "config/".into())))
        .chain(packs.iter().map(|i| (i.clone(), game.join(i.kind.pack_dir().unwrap()), format!("{}/", i.kind.pack_dir().unwrap()))))
        .collect();
    for p in &packs {
        let _ = std::fs::create_dir_all(game.join(p.kind.pack_dir().unwrap()));
    }
    let staging = game.join(STAGING_DIR);
    recover_staging(&staging, log, &system::move_many_to_trash);

    let (mut downloaded, mut skipped, mut removed, mut configs_dl, mut packs_dl) = (0, 0, 0, 0, 0);
    let total_n = everything.len();
    let mut jobs = vec![];
    for (i, (item, base, prefix)) in everything.into_iter().enumerate() {
        let label = format!("[{}/{total_n}] {prefix}{}", i + 1, item.name);
        let file = item.name.split('/').fold(base.clone(), |p, s| p.join(s));
        let is_config = item.kind == Kind::Config;
        if is_config {
            assert_no_link(&config_dir, &file, &item.name)?;
        }
        let meta = std::fs::metadata(&file).ok();
        let exists = meta.is_some();
        let same_size = meta.as_ref().is_some_and(|m| m.len() == item.size);
        if same_size && crate::core::system::blocking(|| hashes.sha256(&file)).as_deref() == Some(item.sha256.as_str()) {
            skipped += 1;
            log(&format!("{label} 이미 최신"));
        } else if is_config && exists && (!item.overwrite || protected.contains(&format!("config/{}", item.name))) {
            skipped += 1;
            log(&format!("{label} {}", if item.overwrite { "내 설정을 그대로 둬요" } else { "이미 있어서 그대로 둬요" }));
        } else {
            if !file.starts_with(&base) {
                return Err("받을 위치가 올바르지 않아요.".into());
            }
            jobs.push(Job { temp: staging.join("new").join(i.to_string()), item, label, file, replacing: exists });
        }
    }

    // 받아야 할 파일을 6개씩 동시에 받는다.
    let total: u64 = jobs.iter().map(|j| j.item.size).sum();
    if total > 0 {
        system::ensure_free_space(game, total + MOD_SPACE_MARGIN)?;
    }
    let stop = cancel.child_token(); // 하나라도 실패하면 나머지도 멈춘다
    let client = http::client_no_redirect();
    let done_bytes = Arc::new(AtomicU64::new(0));
    let progress: Arc<Vec<AtomicU64>> = Arc::new(jobs.iter().map(|_| AtomicU64::new(0)).collect());
    let meter = Mutex::new((SpeedMeter::default(), -1i64, Instant::now() - Duration::from_secs(5)));
    let report = |force: bool| {
        if total == 0 {
            return;
        }
        let now_bytes = done_bytes.load(Ordering::Relaxed) + progress.iter().map(|p| p.load(Ordering::Relaxed)).sum::<u64>();
        let percent = ((now_bytes * 100) / total).min(100) as i64;
        let mut g = meter.lock().unwrap();
        if percent <= g.1 || (!force && g.2.elapsed() < Duration::from_millis(700)) {
            return;
        }
        g.1 = percent;
        g.2 = Instant::now();
        let speed = g.0.update(now_bytes.min(total), total);
        drop(g);
        log(&format!("모드 받는 중... {percent}%{}", speed.map(|s| format!(" · {s}")).unwrap_or_default()));
    };
    if cancel.is_cancelled() {
        return Err(CANCELLED.into());
    }
    let jobs_ref = &jobs;
    let results = futures_util::stream::iter((0..jobs.len()).map(|idx| {
        let (client, stop, progress, done_bytes) = (client.clone(), stop.clone(), progress.clone(), done_bytes.clone());
        let report = &report;
        async move {
            let job = &jobs_ref[idx];
            if stop.is_cancelled() {
                return Err(CANCELLED.to_string());
            }
            let r = {
                let fut = download_with_retry(&client, job, &progress[idx], &stop, log);
                tokio::pin!(fut);
                let mut tick = tokio::time::interval(Duration::from_millis(300));
                loop {
                    tokio::select! {
                        r = &mut fut => break r,
                        _ = tick.tick() => report(false),
                    }
                }
            };
            progress[idx].store(0, Ordering::Relaxed);
            match r {
                Ok(()) => {
                    done_bytes.fetch_add(job.item.size, Ordering::Relaxed);
                    log(&format!("{} 받음", job.label));
                    report(true);
                    Ok(())
                }
                Err(e) => {
                    stop.cancel();
                    Err(e)
                }
            }
        }
    }))
    .buffer_unordered(MAX_PARALLEL)
    .collect::<Vec<_>>()
    .await;
    let first_err = results.into_iter().find_map(|r| r.err());
    if first_err.is_some() || cancel.is_cancelled() {
        rm_dir(&staging); // 실제 폴더는 아직 그대로다
        return Err(if cancel.is_cancelled() { CANCELLED.into() } else { first_err.unwrap() });
    }

    // 여기까지 오면 필요한 파일이 전부 임시 폴더에 있다. 이제 실제 폴더를 바꾸는데, 하나라도 실패하면 모두 원래대로 되돌린다.
    let _ = std::fs::create_dir_all(&staging);
    let mut tx = Tx { staging: staging.clone(), journal: vec![], counter: 0 };
    let listed: HashSet<String> = m["files"].as_array().into_iter().flatten().filter_map(|f| manifest::safe_mod_file_name(f["path"].as_str()?)).map(|n| n.to_lowercase()).collect();
    let previous = state::read_state(game);
    let applied: Result<(), String> = (|| {
        for j in &jobs {
            tx.install(&j.temp, &j.file).map_err(|e| e.to_string())?;
            downloaded += 1;
            if j.item.kind == Kind::Config {
                configs_dl += 1;
            }
            if j.item.kind.pack_dir().is_some() {
                packs_dl += 1;
            }
            log(&format!("{} {}", j.label, if j.replacing { "서버 내용으로 바꿨어요" } else { "완료" }));
        }
        // 옛 모드 정리: 런처가 설치했다고 기록한 파일 중 이번에 받을 목록에 없는 것만 지운다.
        let wanted: HashSet<String> = required.iter().map(|r| r.name.to_lowercase()).collect();
        for name in &previous {
            if wanted.contains(&name.to_lowercase()) {
                continue;
            }
            let file = mods_dir.join(name);
            if file.parent() != Some(mods_dir.as_path()) {
                continue;
            }
            if file.exists() {
                tx.remove(&file).map_err(|e| e.to_string())?;
                removed += 1;
                log(&if listed.contains(&name.to_lowercase()) { format!("끈 선택 모드 삭제: {name}") } else { format!("옛 모드 삭제: {name}") });
            }
        }
        let mut record = serde_json::Map::new();
        record.insert("files".into(), json!(required.iter().map(|r| r.name.clone()).collect::<Vec<_>>()));
        for kind in [Kind::ResourcePack, Kind::ShaderPack] {
            let dir_name = kind.pack_dir().unwrap();
            let pack_dir = game.join(dir_name);
            let wanted_packs: Vec<String> = packs.iter().filter(|p| p.kind == kind).map(|p| p.name.clone()).collect();
            let keep: HashSet<String> = wanted_packs.iter().map(|n| n.to_lowercase()).collect();
            for name in state::read_pack_state(game, kind) {
                if keep.contains(&name.to_lowercase()) {
                    continue;
                }
                let file = pack_dir.join(&name);
                if file.parent() == Some(pack_dir.as_path()) && file.exists() {
                    tx.remove(&file).map_err(|e| e.to_string())?;
                    removed += 1;
                    log(&format!("옛 {} 삭제: {name}", kind.label()));
                }
            }
            record.insert(dir_name.into(), json!(wanted_packs));
        }
        record.insert("fingerprint".into(), json!(fp));
        if state::safe_version(version) {
            record.insert("version".into(), json!(version));
        }
        tx.write_file(&game.join(state::STATE_FILE), &serde_json::to_string_pretty(&Value::Object(record)).unwrap()).map_err(|e| e.to_string())?;
        Ok(())
    })();
    match applied {
        Ok(()) => {
            // 다 끝났으니 되돌릴 것이 없다고 먼저 적고(도중에 꺼져도 되돌리지 않게), 옛 파일을 휴지통으로 보낸 뒤 임시 폴더를 치운다
            tx.journal.clear();
            let _ = tx.save();
            finish_staging(game, &staging, log, &system::move_many_to_trash);
        }
        Err(e) => {
            if undo_journal(game, &staging, &tx.journal, log) == 0 {
                finish_staging(game, &staging, log, &system::move_many_to_trash);
            } else {
                log("일부를 되돌리지 못해서 임시 폴더를 지우지 않고 두었어요. 다음에 켤 때 다시 시도해요.");
            }
            return Err(e);
        }
    }
    for j in &jobs {
        hashes.remember(&j.file, &j.item.sha256);
    }
    // 끝까지 맞춘 목록을 남겨 둔다: 다음에 GitHub에 닿지 못하면 이 목록으로 파일이 그대로인지 확인하고 켠다.
    let _ = crate::core::jsonfile::write_json(&game.join(LAST_MANIFEST_FILE), &m, false);

    // 목록에도 없고 런처가 설치한 것도 아닌 jar는 건드리지 않고 알려만 준다.
    let mine: HashSet<String> = listed.iter().cloned().chain(previous.iter().map(|n| n.to_lowercase())).collect();
    let unknown: Vec<String> = std::fs::read_dir(&mods_dir)
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar") && !mine.contains(&n.to_lowercase())).collect())
        .unwrap_or_default();
    if !unknown.is_empty() {
        log(&format!("알림: 목록에 없는 모드 {}개가 있어요 (지우지 않았어요): {}", unknown.len(), unknown.join(", ")));
    }
    let dups = manifest::find_duplicate_mods(&unknown, &required.iter().map(|r| r.name.clone()).collect::<Vec<_>>());
    for (file, server) in &dups {
        log(&format!("경고: 같은 모드가 두 개예요: 직접 넣은 {file} ↔ 서버 모드 {server}. 게임이 튕길 수 있어요. 모드 화면에서 옮길 수 있어요."));
    }
    let mut included = vec![];
    if configs_dl > 0 {
        included.push(format!("설정 파일 {configs_dl}개"));
    }
    if packs_dl > 0 {
        included.push(format!("리소스팩·셰이더팩 {packs_dl}개"));
    }
    let inc = if included.is_empty() { String::new() } else { format!(" ({} 포함)", included.join(", ")) };
    // 이번 업데이트로 바뀐 모드(추가·버전 바뀜·삭제)를 한눈에 보이게 적는다. 처음 설치(이전 기록 없음)는 건너뛴다.
    let required_names: Vec<String> = required.iter().map(|r| r.name.clone()).collect();
    if let Some(line) = describe_mod_changes(&previous, &required_names) {
        log(&line);
    }
    log(&format!("모드 동기화 완료: 받음 {downloaded}{inc}, 건너뜀 {skipped}, 삭제 {removed}"));
    if packs_dl > 0 {
        log("리소스팩은 게임의 옵션 → 리소스 팩에서 켤 수 있어요.");
    }
    Ok(json!({ "downloaded": downloaded, "skipped": skipped, "removed": removed, "unknown": unknown }))
}

// 이전에 설치한 모드 파일 이름들과 이번 목록을 모드 id(manifest::mod_id_from_file_name)로 비교해 바뀐 점을 한 줄로 만든다.
// 추가 = 이번에만 있음, 삭제 = 이전에만 있음, 바뀜 = 같은 id인데 파일 이름(버전)이 다름. 바뀐 게 없거나 이전 기록이 없으면 None.
pub fn describe_mod_changes(previous: &[String], wanted: &[String]) -> Option<String> {
    if previous.is_empty() {
        return None;
    }
    let stem = |n: &str| n.strip_suffix(".jar").or_else(|| n.strip_suffix(".JAR")).unwrap_or(n).to_string();
    let id = |n: &str| manifest::mod_id_from_file_name(n);
    let (mut added, mut changed, mut gone) = (vec![], vec![], vec![]);
    for w in wanted {
        match previous.iter().find(|p| id(p) == id(w)) {
            None => added.push(stem(w)),
            Some(p) if !p.eq_ignore_ascii_case(w) => changed.push(format!("{} → {}", stem(p), stem(w))),
            _ => {}
        }
    }
    for p in previous {
        if !wanted.iter().any(|w| id(w) == id(p)) {
            gone.push(stem(p));
        }
    }
    let mut parts = vec![];
    if !added.is_empty() {
        parts.push(format!("추가 {}", added.join(", ")));
    }
    if !changed.is_empty() {
        parts.push(format!("버전 바뀜 {}", changed.join(", ")));
    }
    if !gone.is_empty() {
        parts.push(format!("삭제 {}", gone.join(", ")));
    }
    (!parts.is_empty()).then(|| format!("바뀐 모드: {}", parts.join(" · ")))
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn journal_undo_restores_files() {
        let d = std::env::temp_dir().join(format!("mlw-tx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        let old = d.join("mods").join("a.jar");
        std::fs::write(&old, b"old").unwrap();
        let staging = d.join(STAGING_DIR);
        std::fs::create_dir_all(staging.join("new")).unwrap();
        let temp = staging.join("new").join("0");
        std::fs::write(&temp, b"new").unwrap();
        let mut tx = Tx { staging: staging.clone(), journal: vec![], counter: 0 };
        tx.install(&temp, &old).unwrap();
        tx.install(
            &{
                let t = staging.join("new").join("1");
                std::fs::write(&t, b"b").unwrap();
                t
            },
            &d.join("mods").join("b.jar"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"new");
        // 전원이 꺼진 것처럼 기록만 남기고, 다음 시작 때 되돌린다
        recover_staging(&staging, &|_| {}, &|_| Ok(()));
        assert_eq!(std::fs::read(&old).unwrap(), b"old");
        assert!(!d.join("mods").join("b.jar").exists());
        assert!(!staging.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 시험용 게임 폴더 (긴 이름 경로)
    fn game_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-sync-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::create_dir_all(d.join("config")).unwrap();
        d
    }

    fn entry(dest: &Path, backup: &Path, had_old: bool) -> Value {
        json!({ "dest": dest.to_string_lossy(), "hadOld": had_old, "backup": backup.to_string_lossy() })
    }

    // L-19: 기록에 이상한 경로가 섞여 있어도 게임 폴더 밖은 건드리지 않고, 안전한 항목은 모두 되돌린다
    #[test]
    fn undo_skips_bad_entries_but_restores_the_rest() {
        let d = game_dir("bad");
        let outside = std::env::temp_dir().join(format!("mlw-sync-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        let canary = outside.join("canary.jar");
        std::fs::write(&canary, b"keep").unwrap();
        let staging = d.join(STAGING_DIR);
        std::fs::create_dir_all(staging.join("old").join("0")).unwrap();
        std::fs::create_dir_all(staging.join("old").join("1")).unwrap();
        // 안전한 항목 둘: 바뀐 모드 되돌리기, 새로 받은 모드 지우기
        let good = d.join("mods").join("a.jar");
        std::fs::write(&good, b"new").unwrap();
        std::fs::write(staging.join("old").join("0").join("a.jar"), b"old").unwrap();
        let fresh = d.join("mods").join("b.jar");
        std::fs::write(&fresh, b"b").unwrap();
        // 이상한 항목들: 폴더 밖 파일 지우기, .. 로 나가기, 맡긴 곳이 임시 폴더 밖(남의 파일을 옮겨 오기), 허용하지 않는 폴더, 임시 폴더 안에 쓰기
        let evil_backup = outside.join("evil-backup.jar");
        std::fs::write(&evil_backup, b"evil").unwrap();
        let in_saves = d.join("saves");
        std::fs::create_dir_all(&in_saves).unwrap();
        std::fs::write(in_saves.join("level.dat"), b"world").unwrap();
        let entries = vec![
            entry(&good, &staging.join("old").join("0").join("a.jar"), true),
            entry(&canary, &staging.join("old").join("1").join("x"), false),
            entry(&d.join("mods").join("..").join("..").join("mlw-sync-outside").join("canary.jar"), &staging.join("old").join("1").join("x"), false),
            entry(&d.join("mods").join("c.jar"), &evil_backup, true),
            entry(&in_saves.join("level.dat"), &staging.join("old").join("1").join("x"), false),
            entry(&staging.join("old").join("0").join("zzz"), &staging.join("old").join("1").join("x"), false),
            entry(&fresh, &staging.join("old").join("1").join("b.jar"), false),
        ];
        let msgs = Mutex::new(vec![]);
        let failed = undo_journal(&d, &staging, &entries, &|m| msgs.lock().unwrap().push(m.to_string()));
        assert_eq!(failed, 0);
        assert_eq!(std::fs::read(&good).unwrap(), b"old", "안전한 항목은 되돌려져야 함");
        assert!(!fresh.exists(), "새로 받은 모드는 지워져야 함");
        assert_eq!(std::fs::read(&canary).unwrap(), b"keep", "폴더 밖 파일이 지워짐");
        assert_eq!(std::fs::read(&evil_backup).unwrap(), b"evil", "임시 폴더 밖 파일이 옮겨짐");
        assert!(!d.join("mods").join("c.jar").exists());
        assert_eq!(std::fs::read(in_saves.join("level.dat")).unwrap(), b"world", "허용하지 않는 폴더가 지워짐");
        assert_eq!(msgs.lock().unwrap().iter().filter(|m| m.contains("이상한 경로")).count(), 5);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&outside);
    }

    // L-19: 길에 폴더 연결(junction)이 있으면 그 항목은 건드리지 않는다
    #[test]
    fn undo_refuses_links_on_the_way() {
        let d = game_dir("link");
        let outside = std::env::temp_dir().join(format!("mlw-sync-linkout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("victim.jar"), b"keep").unwrap();
        let link = d.join("mods").join("sub");
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "시험용 연결을 만들지 못했어요");
        let staging = d.join(STAGING_DIR);
        std::fs::create_dir_all(staging.join("old").join("0")).unwrap();
        let entries = vec![entry(&link.join("victim.jar"), &staging.join("old").join("0").join("victim.jar"), false)];
        assert_eq!(undo_journal(&d, &staging, &entries, &|_| {}), 0);
        assert_eq!(std::fs::read(outside.join("victim.jar")).unwrap(), b"keep", "연결을 따라가서 지움");
        // 맡긴 곳 쪽 연결도 거절
        let linked_old = staging.join("old").join("9");
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&linked_old)
            .arg(&outside)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok);
        assert!(journal_backup(&staging, &linked_old.join("victim.jar").to_string_lossy()).is_none());
        let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&link).status();
        let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&linked_old).status();
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn journal_paths_rules() {
        let d = game_dir("rules");
        let s = |p: PathBuf| p.to_string_lossy().to_string();
        assert!(journal_dest(&d, &s(d.join("mods").join("a.jar"))).is_some());
        assert!(journal_dest(&d, &s(d.join("config").join("sub").join("a.toml"))).is_some());
        assert!(journal_dest(&d, &s(d.join("resourcepacks").join("p.zip"))).is_some());
        assert!(journal_dest(&d, &s(d.join(state::STATE_FILE))).is_some());
        for bad in [d.join("mods"), d.join("saves").join("a"), d.join("other.txt"), d.parent().unwrap().join("x.jar"), d.join("mods").join("..").join("x"), d.join("mods").join("con.jar")] {
            assert!(journal_dest(&d, &s(bad.clone())).is_none(), "{bad:?}");
        }
        assert!(journal_dest(&d, "mods/a.jar").is_none(), "상대 경로");
        let st = d.join(STAGING_DIR);
        assert!(journal_backup(&st, &s(st.join("old").join("3").join("a.jar"))).is_some());
        for bad in [st.join("new").join("0"), st.join("old"), st.join(JOURNAL_FILE), d.join("mods").join("a.jar")] {
            assert!(journal_backup(&st, &s(bad.clone())).is_none(), "{bad:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    // L-20: 바뀌거나 지워진 옛 파일은 한 번에 휴지통으로 보낸다 (시험은 실제 휴지통 대신 기록만 한다)
    #[test]
    fn replaced_files_go_to_the_trash_in_one_call() {
        let d = game_dir("trash");
        let staging = d.join(STAGING_DIR);
        for (i, n) in ["a.jar", "b.jar", "c.jar"].iter().enumerate() {
            let dir = staging.join("old").join(i.to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(n), b"old").unwrap();
        }
        // 상태 기록 파일의 옛 복사본은 보내지 않는다
        std::fs::create_dir_all(staging.join("old").join("9")).unwrap();
        std::fs::write(staging.join("old").join("9").join(state::STATE_FILE), b"{}").unwrap();
        std::fs::create_dir_all(staging.join("new")).unwrap();
        std::fs::write(staging.join("new").join("0"), b"temp").unwrap();
        let calls = Mutex::new(vec![]);
        finish_staging(&d, &staging, &|_| {}, &|files| {
            calls.lock().unwrap().push(files.to_vec());
            Ok(())
        });
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1, "휴지통 작업은 한 번이어야 함");
        let mut names: Vec<String> = calls[0].iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, ["a.jar", "b.jar", "c.jar"]);
        assert!(calls[0].iter().all(|p| p.starts_with(&staging)));
        assert!(!staging.exists());
        assert!(!d.join(KEPT_DIR).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    // L-20: 휴지통으로 보내지 못하면 파일을 지우지 않는다
    #[test]
    fn failed_trash_keeps_the_files() {
        let d = game_dir("keep");
        let staging = d.join(STAGING_DIR);
        let dir = staging.join("old").join("0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jar"), b"precious").unwrap();
        let msgs = Mutex::new(vec![]);
        finish_staging(&d, &staging, &|m| msgs.lock().unwrap().push(m.to_string()), &|_| Err("휴지통을 쓸 수 없어요".to_string()));
        assert!(!staging.exists());
        let kept: Vec<PathBuf> = std::fs::read_dir(d.join(KEPT_DIR)).unwrap().flatten().map(|e| e.path().join("old").join("0").join("a.jar")).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(&kept[0]).unwrap(), b"precious");
        assert!(msgs.lock().unwrap().iter().any(|m| m.contains("남겨 뒀어요")));
        // 다 끝났다고 적힌 채(기록이 빈) 꺼졌다 켜져도 옛 파일은 휴지통으로 가거나 남는다: 지워지지 않는다
        let _ = std::fs::remove_dir_all(&d);
    }

    // L-20: 적용이 끝난 뒤 꺼졌다 켜져도(기록이 비어 있음) 옛 파일은 되돌려지지 않고 휴지통으로 간다
    #[test]
    fn crash_after_commit_still_recycles_old_files() {
        let d = game_dir("crash");
        let staging = d.join(STAGING_DIR);
        let dir = staging.join("old").join("0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jar"), b"old").unwrap();
        std::fs::write(d.join("mods").join("a.jar"), b"new").unwrap();
        std::fs::write(staging.join(JOURNAL_FILE), b"[]").unwrap();
        let sent = Mutex::new(0usize);
        recover_staging(&staging, &|_| {}, &|files| {
            *sent.lock().unwrap() += files.len();
            Ok(())
        });
        assert_eq!(*sent.lock().unwrap(), 1);
        assert_eq!(std::fs::read(d.join("mods").join("a.jar")).unwrap(), b"new");
        assert!(!staging.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    // 실제 흐름: 바꾸기 → 기록 → 끝내기. 옛 파일의 원래 이름이 휴지통에 보이도록 old/<번호>/<이름> 에 맡긴다
    #[test]
    fn tx_keeps_original_file_names_for_the_trash() {
        let d = game_dir("tx");
        let staging = d.join(STAGING_DIR);
        let old = d.join("mods").join("a.jar");
        std::fs::write(&old, b"old").unwrap();
        let mut tx = Tx { staging: staging.clone(), journal: vec![], counter: 0 };
        let t = staging.join("new").join("0");
        std::fs::create_dir_all(t.parent().unwrap()).unwrap();
        std::fs::write(&t, b"new").unwrap();
        tx.install(&t, &old).unwrap();
        tx.remove(&{
            let gone = d.join("mods").join("gone.jar");
            std::fs::write(&gone, b"x").unwrap();
            gone
        })
        .unwrap();
        tx.journal.clear();
        tx.save().unwrap();
        let seen = Mutex::new(vec![]);
        finish_staging(&d, &staging, &|_| {}, &|files| {
            seen.lock().unwrap().extend(files.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()));
            Ok(())
        });
        let mut seen = seen.lock().unwrap().clone();
        seen.sort();
        assert_eq!(seen, ["a.jar", "gone.jar"]);
        assert_eq!(std::fs::read(&old).unwrap(), b"new");
        assert!(!d.join("mods").join("gone.jar").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn offline_start_uses_last_sync_only_when_files_match() {
        let d = std::env::temp_dir().join(format!("mlw-offline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::create_dir_all(d.join("config")).unwrap();
        let jar = b"jar-bytes";
        let sha = |b: &[u8]| hex::encode(sha2::Sha256::digest(b));
        let m = json!({ "schema": 1, "pack": "RPG", "version": "1.2.0", "minecraft": MC, "loader": { "type": "forge", "version": FORGE },
        "files": [
          { "path": "mods/rpgcore-1.0.jar", "url": "https://cdn.modrinth.com/data/x/y.jar", "sha256": sha(jar), "size": jar.len(), "optional": false },
          { "path": "config/a.toml", "url": "https://raw.githubusercontent.com/a01035261742-collab/rpg-mod-core/abc/config/a.toml", "sha256": sha(b"c"), "size": 1, "optional": false }
        ]});
        let opts = SyncOptions { enabled_optional: vec![], enabled_packs: vec![], protected_configs: vec![], verify: false, preview: false, backup_worlds: false };
        let check = || last_sync_still_ok(&mut HashCache::open(&d, false), &d, &opts);
        assert!(!check()); // 남겨 둔 목록이 없다
        std::fs::write(d.join("mods").join("rpgcore-1.0.jar"), jar).unwrap();
        std::fs::write(d.join("config").join("a.toml"), b"c").unwrap();
        crate::core::jsonfile::write_json(&d.join(LAST_MANIFEST_FILE), &m, false).unwrap();
        let record = json!({ "files": ["rpgcore-1.0.jar"], "resourcepacks": [], "shaderpacks": [], "fingerprint": manifest::fingerprint(&m), "version": "1.2.0" });
        crate::core::jsonfile::write_json(&d.join(state::STATE_FILE), &record, false).unwrap();
        assert!(check());
        // 모드 파일이 바뀌었으면 쓰지 않는다
        std::fs::write(d.join("mods").join("rpgcore-1.0.jar"), b"jar-bytez").unwrap();
        assert!(!check());
        std::fs::write(d.join("mods").join("rpgcore-1.0.jar"), jar).unwrap();
        assert!(check());
        // 기록의 지문이 목록과 다르면(목록이 바뀌었으면) 쓰지 않는다
        let mut other = record.clone();
        other["fingerprint"] = "x".into();
        crate::core::jsonfile::write_json(&d.join(state::STATE_FILE), &other, false).unwrap();
        assert!(!check());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn describes_mod_changes() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // 처음 설치(이전 기록 없음)는 설명하지 않는다
        assert!(describe_mod_changes(&[], &v(&["a-1.0.jar"])).is_none());
        // 바뀐 게 없으면 None
        assert!(describe_mod_changes(&v(&["rpgcore-1.0.jar"]), &v(&["rpgcore-1.0.jar"])).is_none());
        let line = describe_mod_changes(&v(&["rpgcore-1.0.jar", "epic-fight-1.2.jar", "old-mod-3.jar"]), &v(&["rpgcore-1.1.jar", "epic-fight-1.2.jar", "newmod-1.0.jar"])).unwrap();
        assert_eq!(line, "바뀐 모드: 추가 newmod-1.0 · 버전 바뀜 rpgcore-1.0 → rpgcore-1.1 · 삭제 old-mod-3");
        // 대소문자만 다른 같은 파일은 바뀐 것이 아니다
        assert!(describe_mod_changes(&v(&["RPGCore-1.0.jar"]), &v(&["rpgcore-1.0.jar"])).is_none());
    }
}
