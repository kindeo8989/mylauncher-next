// 인스턴스 폴더 크기 재기·복사 (원본에는 쓰지 않는다)
use super::*;

// ---- 크기·복사 ----

pub(super) fn skipped_top(name: &str, with_saves: bool) -> bool {
    let n = name.to_lowercase();
    SKIP_TOP.contains(&n.as_str()) || n.starts_with("profileimage") || n.starts_with(".mylauncher") || (!with_saves && n == "saves")
}

// 가져올 파일 (경로, 크기) 목록 걷기. 링크는 따라가지 않고 건너뛴다. cap을 넘으면 멈추고 truncated.
pub(super) fn walk(root: &Path, with_saves: bool, cap: usize, mut each: impl FnMut(&Path, &Path, u64) -> Result<(), String>) -> Result<bool, String> {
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
            // 그 런처의 게임이 월드를 열어 두면 session.lock은 잠겨 있어 복사하지 못한다 (게임이 켤 때 새로 만드니 없어도 된다)
            if name == "session.lock" {
                continue;
            }
            let child = rel.join(&name);
            if m.is_dir() {
                stack.push(child);
            } else if m.is_file() {
                if crate::packs::safe_rel(&child.to_string_lossy().replace('\\', "/")).is_none() {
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

pub(super) fn count_mods(game: &Path) -> usize {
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
pub(super) type Entry = (PathBuf, PathBuf, u64);

pub(super) fn collect(src: &Path, with_saves: bool) -> Vec<Entry> {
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
pub(super) fn copy_files(list: &[Entry], dst: &Path, cancelled: &(dyn Fn() -> bool + Sync), progress: &(dyn Fn(u64, u64) + Sync)) -> Result<CopyStats, String> {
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
