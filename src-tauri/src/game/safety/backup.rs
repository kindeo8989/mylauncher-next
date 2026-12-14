// 모드팩 업데이트 전 월드(saves) 백업과 복원 (기존 game/world-backup.js).
// 백업은 게임 폴더 안 mylauncher-backups\saves-<옛버전>-to-<새버전>-<날짜>\ 에 둔다.
// 원칙: 임시 이름으로 다 복사한 뒤에야 진짜 이름으로 바꾼다. 도중에 멈추거나 실패하면 반쯤 복사된 폴더를 남기지 않는다.
use crate::core::system;
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

pub const BACKUP_DIR: &str = "mylauncher-backups";
#[cfg(test)] // 시험에서만 쓴다 (실제 개수는 설정에서 온다)
pub const KEEP_BACKUPS: usize = 2;
const KEEP_RESTORE_BACKUPS: usize = 3;
const SPACE_MARGIN: u64 = system::GB / 2;

fn backup_re() -> &'static Regex {
    // 경로 구분자(\ /)가 든 이름은 백업 폴더 밖을 가리킬 수 있으므로 받지 않는다.
    crate::re!(r"^saves-[^\\/]+-to-[^\\/]+-(\d{8}-\d{6})$")
}
fn restore_re() -> &'static Regex {
    crate::re!(r"^restore-before-(\d{8}-\d{6})$")
}

fn safe(v: &str) -> String {
    v.chars().map(|c| if c.is_ascii_alphanumeric() || ".+-".contains(c) { c } else { '_' }).take(40).collect()
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

// 폴더 안의 일반 파일만 (상대 경로, 크기) 목록으로 센다. 게임이 잡고 있는 session.lock은 뺀다.
fn list_files(dir: &Path) -> std::io::Result<(Vec<(PathBuf, u64)>, u64)> {
    let mut out = vec![];
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let ft = e.file_type()?;
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() && e.file_name() != "session.lock" {
                let size = e.metadata()?.len();
                out.push((e.path().strip_prefix(dir).unwrap().to_path_buf(), size));
                total += size;
            }
        }
    }
    Ok((out, total))
}

fn prune(root: &Path, keep: usize, pat: &Regex) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root) else { return vec![] };
    let mut names: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| pat.is_match(n)).collect();
    names.sort_by(|a, b| pat.captures(b).unwrap()[1].cmp(&pat.captures(a).unwrap()[1]));
    let old: Vec<String> = names.into_iter().skip(keep).collect();
    for n in &old {
        let _ = std::fs::remove_dir_all(root.join(n));
    }
    old
}

fn copy_tree(from: &Path, to: &Path, files: &[(PathBuf, u64)], total: u64, label: &str, cancel: Option<&CancellationToken>, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let mut copied = 0;
    let mut last = Instant::now();
    for (rel, size) in files {
        if cancel.is_some_and(|c| c.is_cancelled()) {
            return Err(crate::game::control::CANCELLED.into());
        }
        let target = to.join(rel);
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        std::fs::copy(from.join(rel), &target).map_err(|e| e.to_string())?;
        copied += size;
        if last.elapsed().as_millis() > 1500 {
            last = Instant::now();
            log(&format!("{label} {}%", copied * 100 / total.max(1)));
        }
    }
    Ok(())
}

pub enum BackupResult {
    Done { name: String, bytes: u64, removed: Vec<String> },
    None,
    Exists,
    Space { bytes: u64 },
}

// 설정 "월드 백업 보관 개수"만큼 남긴다 (기본 2개, 0이면 지우지 않는다)
pub fn backup_worlds(game: &Path, from: &str, to: &str, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<BackupResult, String> {
    backup_worlds_keep(game, from, to, cancel, log, crate::game::settings::backup_keep())
}

pub fn backup_worlds_keep(game: &Path, from: &str, to: &str, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync), keep: usize) -> Result<BackupResult, String> {
    let saves = game.join("saves");
    let root = game.join(BACKUP_DIR);
    if !saves.exists() {
        return Ok(BackupResult::None);
    }
    let (files, bytes) = list_files(&saves).map_err(|e| e.to_string())?;
    if files.is_empty() {
        return Ok(BackupResult::None);
    }
    let prefix = format!("saves-{}-to-{}-", safe(from), safe(to));
    let pat = backup_re();
    if root.exists()
        && std::fs::read_dir(&root).map_err(|e| e.to_string())?.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with(&prefix) && pat.is_match(&n)
        })
    {
        return Ok(BackupResult::Exists);
    }
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
        if e.file_name().to_string_lossy().starts_with(".tmp-saves-") {
            let _ = std::fs::remove_dir_all(e.path()); // 예전에 중간에 멈춘 찌꺼기
        }
    }
    if let Some(free) = system::free_bytes(&root) {
        if free < bytes + SPACE_MARGIN {
            return Ok(BackupResult::Space { bytes });
        }
    }
    let name = format!("{prefix}{}", stamp());
    let temp = root.join(format!(".tmp-{name}"));
    log(&format!("월드 백업 중... ({}MB, 모드팩 {from} → {to} 업데이트 전)", bytes / 1024 / 1024));
    if let Err(e) = copy_tree(&saves, &temp, &files, bytes, "월드 백업 중...", Some(cancel), log).and_then(|_| std::fs::rename(&temp, root.join(&name)).map_err(|e| e.to_string())) {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(e);
    }
    let removed = prune(&root, keep, pat);
    Ok(BackupResult::Done { name, bytes, removed })
}

// 모드팩 업데이트 전 백업 (서버 모드팩이 아닌 인스턴스용): 결과를 로그로 알린다. 백업을 못 해도 업데이트는 계속하고, 취소했을 때만 Err.
pub fn backup_before_update(game: &Path, from: &str, to: &str, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    match backup_worlds(game, from, to, cancel, log) {
        Ok(BackupResult::Done { name, bytes, removed }) => {
            log(&format!("월드 백업 완료: {name} ({}MB){}", bytes / 1024 / 1024, if removed.is_empty() { String::new() } else { format!(" · 오래된 백업 {}개 지움", removed.len()) }));
            Ok(())
        }
        Ok(BackupResult::Space { bytes }) => {
            log(&format!("경고: 디스크 공간이 모자라서 월드 백업을 건너뛰었어요. (월드 {}MB) 모드팩 업데이트는 계속해요.", bytes / 1024 / 1024));
            Ok(())
        }
        Ok(BackupResult::Exists) => {
            log("이 업데이트의 월드 백업이 이미 있어서 건너뛰어요.");
            Ok(())
        }
        Ok(BackupResult::None) => Ok(()),
        Err(e) if cancel.is_cancelled() => Err(e),
        Err(e) => {
            log(&format!("경고: 월드 백업을 하지 못했어요. ({e}) 모드팩 업데이트는 계속해요."));
            Ok(())
        }
    }
}

pub fn is_safe_world_name(n: &str) -> bool {
    !(n.is_empty() || n.chars().count() > 200 || n == "." || n == ".." || n != n.trim()) && !n.chars().any(|c| (c as u32) < 32 || "\\/:*?\"<>|".contains(c))
}

fn parse_stamp_ms(t: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(t, "%Y%m%d-%H%M%S").ok().and_then(|d| d.and_local_timezone(chrono::Local).single()).map(|d| d.timestamp_millis()).unwrap_or(0)
}

// 복원할 수 있는 백업 목록 (최근 것이 앞)
pub fn list_backups(game: &Path) -> Vec<Value> {
    let root = game.join(BACKUP_DIR);
    let Ok(rd) = std::fs::read_dir(&root) else { return vec![] };
    let (bre, rre) = (backup_re(), restore_re());
    let ver = crate::re!(r"^saves-(.+)-to-(.+)-\d{8}-\d{6}$");
    let mut out: Vec<(i64, Value)> = vec![];
    for e in rd.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let (kind, st) = if let Some(c) = bre.captures(&name) {
            ("update", c[1].to_string())
        } else if let Some(c) = rre.captures(&name) {
            ("restore", c[1].to_string())
        } else {
            continue;
        };
        let Ok(inner) = std::fs::read_dir(e.path()) else { continue };
        let mut worlds: Vec<String> = inner.flatten().filter(|w| w.path().is_dir()).map(|w| w.file_name().to_string_lossy().to_string()).filter(|w| is_safe_world_name(w)).collect();
        if worlds.is_empty() {
            continue;
        }
        worlds.sort();
        let v = ver.captures(&name);
        let at = parse_stamp_ms(&st);
        out.push((at, json!({ "name": name, "kind": kind, "from": v.as_ref().map(|c| c[1].to_string()), "to": v.as_ref().map(|c| c[2].to_string()), "at": at, "worlds": worlds })));
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out.into_iter().map(|(_, v)| v).collect()
}

// 백업에서 월드 하나를 복원한다. 지금 월드는 지우지 않고 restore-before-<날짜>로 옮겨 둔다. 결과: 옮겨 둔 백업 이름(없었으면 None)
pub fn restore_world(game: &Path, backup: &str, world: &str, log: &(dyn Fn(&str) + Sync)) -> Result<Option<String>, String> {
    let root = game.join(BACKUP_DIR);
    if !(backup_re().is_match(backup) || restore_re().is_match(backup)) {
        return Err("백업 이름이 올바르지 않아요.".into());
    }
    if !is_safe_world_name(world) {
        return Err("월드 이름이 올바르지 않아요.".into());
    }
    let source = root.join(backup).join(world);
    match std::fs::symlink_metadata(&source) {
        Ok(m) if m.is_dir() => {}
        _ => return Err("백업에서 그 월드를 찾지 못했어요.".into()),
    }
    let saves = game.join("saves");
    let current = saves.join(world);
    let (files, bytes) = list_files(&source).map_err(|e| e.to_string())?;
    if let Some(free) = system::free_bytes(&root) {
        if free < bytes + SPACE_MARGIN {
            return Err(format!("디스크 공간이 모자라요. (필요 약 {}MB)", (bytes + SPACE_MARGIN) / 1024 / 1024));
        }
    }
    for e in std::fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
        if e.file_name().to_string_lossy().starts_with(".tmp-restore-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let st = stamp();
    let temp = root.join(format!(".tmp-restore-{st}"));
    log(&format!("월드 복원 준비 중... ({world}, {}MB)", bytes / 1024 / 1024));
    if let Err(e) = copy_tree(&source, &temp, &files, bytes, "월드 복원 준비 중...", None, log) {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(e);
    }
    std::fs::create_dir_all(&saves).map_err(|e| e.to_string())?;
    let mut safety = None;
    let mut safety_dir = None;
    let r = (|| -> std::io::Result<()> {
        if current.exists() {
            let name = format!("restore-before-{st}");
            let dir = root.join(&name);
            std::fs::create_dir_all(&dir)?;
            std::fs::rename(&current, dir.join(world))?;
            safety = Some(name);
            safety_dir = Some(dir);
        }
        std::fs::rename(&temp, &current)
    })();
    if let Err(e) = r {
        if let Some(d) = &safety_dir {
            if d.join(world).exists() && !current.exists() {
                let _ = std::fs::rename(d.join(world), &current);
            }
            let _ = std::fs::remove_dir_all(d);
        }
        let _ = std::fs::remove_dir_all(&temp);
        return Err(format!("월드를 바꾸지 못했어요. 게임이나 다른 프로그램이 월드 폴더를 쓰고 있을 수 있어요. ({e})"));
    }
    prune(&root, KEEP_RESTORE_BACKUPS, restore_re());
    log(&format!("월드 복원 완료: {world}{}", safety.as_ref().map(|s| format!(" (이전 월드는 {BACKUP_DIR}\\{s}에 있어요)")).unwrap_or_default()));
    Ok(safety)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_and_restore_roundtrip() {
        let g = std::env::temp_dir().join(format!("mlw-bak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        std::fs::create_dir_all(g.join("saves").join("World1")).unwrap();
        std::fs::write(g.join("saves").join("World1").join("level.dat"), b"v1").unwrap();
        std::fs::write(g.join("saves").join("World1").join("session.lock"), b"x").unwrap();
        let c = CancellationToken::new();
        let r = backup_worlds_keep(&g, "1.0", "1.1", &c, &|_| {}, KEEP_BACKUPS).unwrap();
        assert!(matches!(r, BackupResult::Done { .. }));
        assert!(matches!(backup_worlds_keep(&g, "1.0", "1.1", &c, &|_| {}, KEEP_BACKUPS).unwrap(), BackupResult::Exists));
        let list = list_backups(&g);
        assert_eq!(list[0]["worlds"][0], "World1");
        std::fs::write(g.join("saves").join("World1").join("level.dat"), b"v2").unwrap();
        let safety = restore_world(&g, list[0]["name"].as_str().unwrap(), "World1", &|_| {}).unwrap();
        assert!(safety.is_some());
        assert_eq!(std::fs::read(g.join("saves").join("World1").join("level.dat")).unwrap(), b"v1");
        assert!(restore_world(&g, "../x", "World1", &|_| {}).is_err());
        assert!(!is_safe_world_name("a/b"));
        assert!(backup_re().is_match("saves-1.0-to-1.1-20260101-000000"));
        assert!(!backup_re().is_match("saves-..\\..\\x-to-y-20260101-000000"));
        assert!(!backup_re().is_match("saves-a/b-to-c-20260101-000000"));
        let _ = std::fs::remove_dir_all(g);
    }

    #[test]
    fn prune_keeps_requested_count() {
        let root = std::env::temp_dir().join(format!("mlw-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let names: Vec<String> = (1..=6).map(|i| format!("saves-1.{i}-to-1.{}-2026010{i}-000000", i + 1)).collect();
        let make = || names.iter().for_each(|n| std::fs::create_dir_all(root.join(n)).unwrap());
        let left = || {
            let mut v: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            v.sort();
            v
        };
        make();
        assert_eq!(prune(&root, 3, backup_re()).len(), 3);
        assert_eq!(left(), names[3..].to_vec()); // 가장 새 것 3개가 남는다
        make();
        assert!(prune(&root, usize::MAX, backup_re()).is_empty()); // 0(무제한)은 지우지 않는다
        assert_eq!(left().len(), 6);
        let _ = std::fs::remove_dir_all(root);
    }
}
