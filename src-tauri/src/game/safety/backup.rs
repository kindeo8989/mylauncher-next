// 모드팩 업데이트 전 월드(saves) 백업과 복원 (기존 game/world-backup.js).
// 백업은 게임 폴더 안 mylauncher-backups\saves-<옛버전>-to-<새버전>-<날짜>\ 에 둔다 (그 안에 월드 폴더들).
// 월드 칸에서 직접 만든 백업 world-<월드>-<날짜>\ (game/instances/instance_files.rs)는 그 폴더가 월드 내용 그 자체다. 목록·복원은 둘 다 안다.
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
// 월드 칸의 직접 백업. 월드 이름에 '-'가 있어도 되게 날짜는 끝에서만 자른다. (자동 정리는 이 이름을 세지도 지우지도 않는다)
fn world_re() -> &'static Regex {
    crate::re!(r"^world-([^\\/]+)-(\d{8}-\d{6})$")
}

fn is_real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir()) // 링크·정션은 아니라고 본다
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
    // 이름의 날짜가 미래(하루 넘게 앞)인 폴더는 가짜일 수 있어 "가장 새 것"으로 치지도, 지우지도 않는다 (진짜 백업을 밀어내지 못하게)
    let limit = chrono::Local::now().timestamp_millis() + 24 * 3600 * 1000;
    let mut names: Vec<String> =
        rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| pat.captures(n).is_some_and(|c| parse_stamp_ms(&c[1]) <= limit)).collect();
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

// 백업이 지금 월드와 같은가: 파일 목록·크기·고친 시각이 모두 같을 때만 (복사해도 고친 시각은 그대로 남는다).
// 시각이 "백업보다 나중인지"로 보면, 옛 월드를 복원하거나 다른 곳에서 가져온 월드(고친 시각이 옛날)를 놓친다. 못 읽으면 다른 것으로 본다.
fn same_as_backup(saves: &Path, files: &[(PathBuf, u64)], backup: &Path) -> bool {
    let Ok((old, _)) = list_files(backup) else { return false };
    let old: std::collections::HashMap<PathBuf, u64> = old.into_iter().collect();
    let time = |p: PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    old.len() == files.len() && files.iter().all(|(rel, size)| old.get(rel) == Some(size) && time(saves.join(rel)).is_some_and(|t| Some(t) == time(backup.join(rel))))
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
    // 같은 버전 이름의 백업이 이미 있어도, 그 백업을 만든 뒤에 월드가 바뀌었으면 새로 만든다 (옛 백업은 그대로 둔다).
    if root.exists() {
        let newest = std::fs::read_dir(&root)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                (n.starts_with(&prefix) && pat.is_match(&n)).then(|| (pat.captures(&n).unwrap()[1].to_string(), e.path()))
            })
            .max();
        if let Some((_, path)) = newest {
            if same_as_backup(&saves, &files, &path) {
                return Ok(BackupResult::Exists);
            }
        }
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
            log("이 업데이트의 월드 백업이 이미 있고 그 뒤로 월드가 바뀌지 않아서 건너뛰어요.");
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

// 월드 폴더 이름 → 게임 속 이름 (다른 것만. 화면에 보여 주기만 하고, 복원은 폴더 이름으로 한다)
fn titles_of(worlds: impl IntoIterator<Item = (String, PathBuf)>) -> serde_json::Map<String, Value> {
    worlds.into_iter().filter(|(_, dir)| is_real_dir(dir)).filter_map(|(w, dir)| crate::game::world_check::level_name(&dir).filter(|t| *t != w).map(|t| (w, t.into()))).collect()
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
        if let Some(c) = world_re().captures(&name) {
            if is_safe_world_name(&c[1]) && is_real_dir(&e.path()) {
                let at = parse_stamp_ms(&c[2]);
                let titles = titles_of([(c[1].to_string(), e.path())]);
                out.push((at, json!({ "name": name, "kind": "world", "from": null, "to": null, "at": at, "worlds": [&c[1]], "titles": titles })));
            }
            continue;
        }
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
        let titles = titles_of(worlds.iter().map(|w| (w.clone(), e.path().join(w))));
        out.push((at, json!({ "name": name, "kind": kind, "from": v.as_ref().map(|c| c[1].to_string()), "to": v.as_ref().map(|c| c[2].to_string()), "at": at, "worlds": worlds, "titles": titles })));
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out.into_iter().map(|(_, v)| v).collect()
}

const WORLD_INTACT: &str = " (지금 월드는 그대로예요.)";

// 백업에서 월드 하나를 복원한다. 지금 월드는 지우지 않고 restore-before-<날짜>로 옮겨 둔다. 결과: 옮겨 둔 백업 이름(없었으면 None)
// 실패했을 때 지금 월드가 그대로일 때만 오류 글 끝에 "지금 월드는 그대로예요"가 붙는다. 못 돌려놨으면 어디 있는지를 알려 준다.
pub fn restore_world(game: &Path, backup: &str, world: &str, log: &(dyn Fn(&str) + Sync)) -> Result<Option<String>, String> {
    restore_world_with(game, backup, world, log, &|a, b| std::fs::rename(a, b))
}

// rename을 바꿔 끼울 수 있게 한 몸통 (시험에서 이름 바꾸기 실패를 흉내 낸다)
fn restore_world_with(game: &Path, backup: &str, world: &str, log: &(dyn Fn(&str) + Sync), ren: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<Option<String>, String> {
    restore_inner(game, backup, world, log, ren).map_err(|(e, intact)| if intact { format!("{e}{WORLD_INTACT}") } else { e })
}

// Err = (오류 글, 지금 월드가 그대로인가)
fn restore_inner(game: &Path, backup: &str, world: &str, log: &(dyn Fn(&str) + Sync), ren: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<Option<String>, (String, bool)> {
    let root = game.join(BACKUP_DIR);
    let single = world_re().captures(backup).map(|c| c[1].to_string()); // world- 백업이 담은 월드 이름
    if !(single.is_some() || backup_re().is_match(backup) || restore_re().is_match(backup)) {
        return Err(("백업 이름이 올바르지 않아요.".into(), true));
    }
    if !is_safe_world_name(world) {
        return Err(("월드 이름이 올바르지 않아요.".into(), true));
    }
    let source = match &single {
        Some(w) if w == world => root.join(backup),
        Some(_) => return Err(("백업에서 그 월드를 찾지 못했어요.".into(), true)),
        None => root.join(backup).join(world),
    };
    if !is_real_dir(&root.join(backup)) || !is_real_dir(&source) {
        return Err(("백업에서 그 월드를 찾지 못했어요.".into(), true));
    }
    let saves = game.join("saves");
    let current = saves.join(world);
    let (files, bytes) = list_files(&source).map_err(|e| (e.to_string(), true))?;
    if let Some(free) = system::free_bytes(&root) {
        if free < bytes + SPACE_MARGIN {
            return Err((format!("디스크 공간이 모자라요. (필요 약 {}MB)", (bytes + SPACE_MARGIN) / 1024 / 1024), true));
        }
    }
    for e in std::fs::read_dir(&root).map_err(|e| (e.to_string(), true))?.flatten() {
        if e.file_name().to_string_lossy().starts_with(".tmp-restore-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let st = stamp();
    let temp = root.join(format!(".tmp-restore-{st}"));
    log(&format!("월드 복원 준비 중... ({world}, {}MB)", bytes / 1024 / 1024));
    if let Err(e) = copy_tree(&source, &temp, &files, bytes, "월드 복원 준비 중...", None, log) {
        let _ = std::fs::remove_dir_all(&temp);
        return Err((e, true));
    }
    std::fs::create_dir_all(&saves).map_err(|e| (e.to_string(), true))?;
    let mut safety = None;
    let mut safety_dir = None;
    let r = (|| -> std::io::Result<()> {
        if current.exists() {
            let name = format!("restore-before-{st}");
            let dir = root.join(&name);
            std::fs::create_dir_all(&dir)?;
            safety_dir = Some(dir.clone()); // 옮기다 실패해도 뒷정리가 이 폴더를 알게 먼저 적어 둔다
            ren(&current, &dir.join(world))?;
            safety = Some(name);
        }
        ren(&temp, &current)
    })();
    if let Err(e) = r {
        // 원래 월드를 제자리에 되돌린다. 되돌리기까지 실패하면 안전 폴더는 절대 지우지 않는다 (원래 월드가 거기에만 있다).
        let mut back_err = None;
        if let Some(d) = &safety_dir {
            if d.join(world).exists() && !current.exists() {
                if let Err(e2) = ren(&d.join(world), &current) {
                    back_err = Some(e2);
                }
            }
            if !d.join(world).exists() {
                let _ = std::fs::remove_dir_all(d); // 원래 월드는 제자리에 있고 이 폴더는 비었다
            }
        }
        let _ = std::fs::remove_dir_all(&temp);
        if let Some(d) = safety_dir.as_ref().filter(|d| d.join(world).exists()) {
            let why = back_err.map(|e| format!(" ({e})")).unwrap_or_default();
            return Err((
                format!(
                    "월드를 바꾸지 못했고, 원래 월드도 제자리에 돌려놓지 못했어요{why}. 원래 월드는 지워지지 않았어요: {} 폴더 안의 \"{world}\"를 saves 폴더로 옮겨 주세요. 원인: {e}",
                    d.display()
                ),
                false,
            ));
        }
        return Err((format!("월드를 바꾸지 못했어요. 게임이나 다른 프로그램이 월드 폴더를 쓰고 있을 수 있어요. ({e})"), true));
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

    fn tmp_game(tag: &str) -> PathBuf {
        let g = std::env::temp_dir().join(format!("mlw-bak-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        std::fs::create_dir_all(g.join("saves").join("World1")).unwrap();
        std::fs::write(g.join("saves").join("World1").join("level.dat"), b"v1").unwrap();
        g
    }

    // A9: 같은 버전 이름의 백업이 있어도, 그 뒤에 월드가 바뀌었으면 새 백업을 만든다. 안 바뀌었으면 건너뛴다.
    #[test]
    fn same_version_backup_is_remade_only_when_world_changed() {
        let g = tmp_game("a9");
        let c = CancellationToken::new();
        let root = g.join(BACKUP_DIR);
        let run = || backup_worlds_keep(&g, "1.0", "1.1", &c, &|_| {}, usize::MAX).unwrap();
        assert!(matches!(run(), BackupResult::Done { .. }));
        let made = list_backups(&g);
        assert_eq!(made.len(), 1);
        // 바뀐 게 없으면 건너뛴다
        let old = "saves-1.0-to-1.1-20200101-000000";
        std::fs::rename(root.join(made[0]["name"].as_str().unwrap()), root.join(old)).unwrap();
        assert!(matches!(run(), BackupResult::Exists));
        // 내용이 바뀌었으면 고친 시각이 백업보다 옛날이어도(복원했거나 가져온 월드) 새로 만든다. 옛 백업은 그대로 남는다
        let level = g.join("saves").join("World1").join("level.dat");
        std::fs::write(&level, b"v2").unwrap();
        std::fs::File::options().write(true).open(&level).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)).unwrap();
        assert!(matches!(run(), BackupResult::Done { .. }));
        let names: Vec<String> = list_backups(&g).iter().map(|b| b["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names.len(), 2);
        assert!(names.iter().any(|n| n == old));
        let new_name = names.iter().find(|n| *n != old).unwrap();
        assert_eq!(std::fs::read(root.join(new_name).join("World1").join("level.dat")).unwrap(), b"v2");
        assert_eq!(std::fs::read(root.join(old).join("World1").join("level.dat")).unwrap(), b"v1");
        // 방금 만든 백업 뒤로 안 바뀌었으니 또 건너뛴다
        assert!(matches!(run(), BackupResult::Exists));
        let _ = std::fs::remove_dir_all(g);
    }

    // A2: 새 월드를 넣지 못하고 원래 월드를 되돌리지도 못하면, 원래 월드가 든 안전 폴더를 지우지 않고 위치를 알려 준다.
    #[test]
    fn failed_restore_that_cannot_roll_back_keeps_safety_folder() {
        let g = tmp_game("a2");
        let c = CancellationToken::new();
        backup_worlds_keep(&g, "1.0", "1.1", &c, &|_| {}, usize::MAX).unwrap();
        let name = list_backups(&g)[0]["name"].as_str().unwrap().to_string();
        std::fs::write(g.join("saves").join("World1").join("level.dat"), b"precious").unwrap();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        // 1번째(원래 월드 → 안전 폴더)만 성공, 2번째(새 월드 넣기)와 3번째(되돌리기)는 실패
        let ren = |a: &Path, b: &Path| {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                std::fs::rename(a, b)
            } else {
                Err(std::io::Error::other("막힘"))
            }
        };
        let err = restore_world_with(&g, &name, "World1", &|_| {}, &ren).unwrap_err();
        assert!(err.contains("restore-before-") && err.contains("World1"), "{err}");
        assert!(!err.contains("그대로예요"), "{err}");
        let kept: Vec<_> = std::fs::read_dir(g.join(BACKUP_DIR)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("restore-before-")).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path().join("World1").join("level.dat")).unwrap(), b"precious");
        let _ = std::fs::remove_dir_all(g);
    }

    // 새 월드 넣기만 실패하면 원래 월드는 제자리로 돌아오고 안전 폴더는 치워진다 ("그대로예요" 안내가 붙는다)
    #[test]
    fn failed_restore_with_rollback_puts_world_back() {
        let g = tmp_game("a2b");
        let c = CancellationToken::new();
        backup_worlds_keep(&g, "1.0", "1.1", &c, &|_| {}, usize::MAX).unwrap();
        let name = list_backups(&g)[0]["name"].as_str().unwrap().to_string();
        std::fs::write(g.join("saves").join("World1").join("level.dat"), b"precious").unwrap();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let ren = |a: &Path, b: &Path| if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 { Err(std::io::Error::other("막힘")) } else { std::fs::rename(a, b) };
        let err = restore_world_with(&g, &name, "World1", &|_| {}, &ren).unwrap_err();
        assert!(err.contains("그대로예요"), "{err}");
        assert_eq!(std::fs::read(g.join("saves").join("World1").join("level.dat")).unwrap(), b"precious");
        assert!(!std::fs::read_dir(g.join(BACKUP_DIR)).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("restore-before-")));
        let _ = std::fs::remove_dir_all(g);
    }

    // 월드 칸의 직접 백업(world-…): 목록에 나오고 복원된다. 이름에 '-'가 있어도 되고, 자동 정리는 건드리지 않는다
    #[test]
    fn world_tab_backup_is_listed_and_restored() {
        let g = tmp_game("world");
        let root = g.join(BACKUP_DIR);
        for n in ["world-World1-20260101-000000", "world-내-세계 - 2-20260102-000000"] {
            std::fs::create_dir_all(root.join(n).join("region")).unwrap();
            std::fs::write(root.join(n).join("level.dat"), b"old").unwrap();
            std::fs::write(root.join(n).join("region").join("r.mca"), b"chunk").unwrap();
        }
        let list = list_backups(&g);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0]["kind"].as_str(), list[0]["worlds"][0].as_str()), (Some("world"), Some("내-세계 - 2")));
        assert_eq!(list[1]["worlds"][0].as_str(), Some("World1"));
        // 지금 월드는 restore-before-…로 옮겨 두고 백업 내용이 들어온다
        let safety = restore_world(&g, "world-World1-20260101-000000", "World1", &|_| {}).unwrap().unwrap();
        assert_eq!(std::fs::read(g.join("saves/World1/level.dat")).unwrap(), b"old");
        assert_eq!(std::fs::read(g.join("saves/World1/region/r.mca")).unwrap(), b"chunk");
        assert_eq!(std::fs::read(root.join(safety).join("World1/level.dat")).unwrap(), b"v1");
        // 지워서 없는 월드도 복원된다 (옮겨 둘 것은 없다)
        assert!(restore_world(&g, "world-내-세계 - 2-20260102-000000", "내-세계 - 2", &|_| {}).unwrap().is_none());
        assert_eq!(std::fs::read(g.join("saves").join("내-세계 - 2").join("level.dat")).unwrap(), b"old");
        assert!(root.join("world-World1-20260101-000000").join("level.dat").exists()); // 백업은 남는다

        // 자동 정리: 0개만 남기라고 해도 world- 백업은 그대로
        backup_worlds_keep(&g, "1.0", "1.1", &CancellationToken::new(), &|_| {}, 0).unwrap();
        assert!(prune(&root, 0, restore_re()).len() == 1);
        assert!(root.join("world-World1-20260101-000000").exists());
        let _ = std::fs::remove_dir_all(g);
    }

    // 수상한 world- 이름은 목록에 안 나오고 복원도 거부한다
    #[test]
    fn suspicious_world_backup_names_are_refused() {
        let g = tmp_game("worldbad");
        let root = g.join(BACKUP_DIR);
        for n in ["world-..-20260101-000000", "world- x-20260101-000000", "world-20260101-000000", ".tmp-world-World1-20260101-000000"] {
            std::fs::create_dir_all(root.join(n)).unwrap();
        }
        assert!(list_backups(&g).is_empty());
        std::fs::create_dir_all(root.join("world-World1-20260101-000000")).unwrap();
        for (b, w) in [
            ("world-..-20260101-000000", ".."),
            ("world-a/../../x-20260101-000000", "x"),
            ("world-World1-20260101-000000", "Other"),
            ("world-World1-20260101-000000", ".."),
            (".tmp-world-World1-20260101-000000", "World1"),
        ] {
            assert!(restore_world(&g, b, w, &|_| {}).is_err(), "{b} {w}");
        }
        assert_eq!(std::fs::read(g.join("saves/World1/level.dat")).unwrap(), b"v1");
        let _ = std::fs::remove_dir_all(g);
    }

    // C5: 미래 날짜로 꾸민 가짜 폴더가 진짜 백업을 밀어내지 못한다
    #[test]
    fn prune_ignores_future_dated_fakes() {
        let root = std::env::temp_dir().join(format!("mlw-prune-fake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let real: Vec<String> = (1..=2).map(|i| format!("saves-1.{i}-to-1.{}-2026010{i}-000000", i + 1)).collect();
        let fake = ["saves-a-to-b-20990101-000000", "saves-c-to-d-20991231-235959"];
        for n in real.iter().map(String::as_str).chain(fake) {
            std::fs::create_dir_all(root.join(n)).unwrap();
        }
        assert!(prune(&root, 2, backup_re()).is_empty());
        for n in real.iter().map(String::as_str).chain(fake) {
            assert!(root.join(n).exists(), "{n}");
        }
        let _ = std::fs::remove_dir_all(root);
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
