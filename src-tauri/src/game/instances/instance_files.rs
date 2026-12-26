// 인스턴스 관리 화면의 "세계"·"스크린샷" 탭: id로 지정한 인스턴스의 saves·screenshots 폴더를 다룬다 (고른 인스턴스와 상관없이).
// 세계: 목록(크기·마지막 플레이·아이콘), 백업(폴더 복사), 지우기(휴지통). 스크린샷: 목록·미리보기·열기·지우기(휴지통).
// 화면에서 온 이름은 믿지 않는다: 안전한 이름이고 그 폴더 안에 실제로 있을 때만 쓴다. 세계를 바꾸는 일은 게임이 꺼져 있을 때만 한다.
use crate::core::system;
use crate::game::{backup, instance, screenshots};
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const MAX_WORLDS: usize = 300;
pub(crate) const MAX_WALK_ENTRIES: usize = 200_000; // 세계 크기를 셀 때 훑는 파일 수 상한
pub(crate) const MAX_BACKUP_BYTES: u64 = 8 * system::GB;
const MAX_ICON_BYTES: u64 = 128 * 1024;
pub(crate) const BACKUP_PREFIX: &str = "world-"; // 모드팩 업데이트 백업(saves-…)과 겹치지 않는 이름

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn inst_dir(id: &str) -> Result<PathBuf, String> {
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    Ok(instance::dir_of(&inst.id))
}

fn shots_dir(id: &str) -> Result<PathBuf, String> {
    Ok(inst_dir(id)?.join("screenshots"))
}

fn shots_view(dir: &Path) -> Value {
    json!({ "ok": true, "shots": screenshots::list(dir) })
}

// ---- 스크린샷 ----
#[tauri::command]
pub async fn inst_shots_list(id: String) -> Value {
    match shots_dir(&id) {
        Ok(d) => shots_view(&d),
        Err(e) => fail(e),
    }
}

// 이 인스턴스의 최근 스크린샷 (홈 배경·카드 그림)
#[tauri::command]
pub async fn inst_photo(id: String, wide: bool) -> Option<String> {
    screenshots::latest_photo(shots_dir(&id).ok()?, wide).await
}

#[tauri::command]
pub async fn inst_shots_thumb(id: String, name: String) -> Option<String> {
    screenshots::thumb_in(shots_dir(&id).ok()?, name).await
}

#[tauri::command]
pub fn inst_shots_open(app: AppHandle, id: String, name: String) -> String {
    match shots_dir(&id).ok().and_then(|d| screenshots::resolve(&d, &name)) {
        Some(f) => system::open_path(&app, &f),
        None => "파일을 찾지 못했어요.".into(),
    }
}

#[tauri::command]
pub fn inst_shots_delete(id: String, name: String) -> Value {
    let dir = match shots_dir(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let Some(file) = screenshots::resolve(&dir, &name) else { return fail("파일을 찾지 못했어요.") };
    if system::move_to_trash(&file).is_err() {
        return fail("휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.");
    }
    shots_view(&dir)
}

#[tauri::command]
pub fn inst_shots_open_folder(app: AppHandle, id: String) -> String {
    match shots_dir(&id) {
        Ok(d) => {
            let _ = std::fs::create_dir_all(&d);
            system::open_path(&app, &d)
        }
        Err(e) => e,
    }
}

// ---- 세계 ----
pub(crate) fn is_real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.file_type().is_dir()).unwrap_or(false)
    // 바로가기(심볼릭 링크)는 따라가지 않는다
}

// 폴더 안 파일 크기의 합 (바로가기는 따라가지 않고, 너무 많으면 거기까지만 센다)
pub(crate) fn dir_size(dir: &Path) -> u64 {
    let (mut total, mut seen) = (0u64, 0usize);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > MAX_WALK_ENTRIES {
                return total;
            }
            // 폴더를 읽을 때 같이 받은 크기·속성을 쓴다 (파일을 다시 열지 않는다. 링크는 따라가지 않는다)
            let Ok(m) = e.metadata() else { continue };
            if m.file_type().is_dir() {
                stack.push(e.path());
            } else if m.is_file() {
                total += m.len();
            }
        }
    }
    total
}

pub(crate) fn mtime_ms(p: &Path) -> i64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub(crate) fn world_icon(dir: &Path) -> Value {
    let p = dir.join("icon.png");
    match std::fs::metadata(&p) {
        Ok(m) if m.is_file() && m.len() <= MAX_ICON_BYTES => {
            std::fs::read(&p).map(|b| json!(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))).unwrap_or(Value::Null)
        }
        _ => Value::Null,
    }
}

pub fn list_worlds(saves: &Path) -> Vec<Value> {
    let Ok(rd) = std::fs::read_dir(saves) else { return vec![] };
    let mut out: Vec<(i64, Value)> = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        if !backup::is_safe_world_name(&name) || !is_real_dir(&p) {
            continue;
        }
        let played = mtime_ms(&p.join("level.dat")).max(0);
        let played = if played > 0 { played } else { mtime_ms(&p) };
        // name은 폴더 이름(명령에 쓴다), title은 게임 속 이름(보여 주기만 한다. 못 읽으면 폴더 이름)
        let title = crate::game::world_check::level_name(&p).unwrap_or_else(|| name.clone());
        out.push((played, json!({ "name": name, "title": title, "size": dir_size(&p), "playedMs": played, "icon": world_icon(&p) })));
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    out.into_iter().take(MAX_WORLDS).map(|x| x.1).collect()
}

async fn worlds_view(saves: PathBuf) -> Value {
    let list = tauri::async_runtime::spawn_blocking(move || list_worlds(&saves)).await.unwrap_or_default();
    json!({ "ok": true, "worlds": list })
}

// 지울·백업할 세계 폴더: 안전한 이름이고 saves 안에 실제로 있는 폴더만
pub(crate) fn world_path(saves: &Path, name: &str) -> Result<PathBuf, String> {
    let p = saves.join(name);
    if !backup::is_safe_world_name(name) || !is_real_dir(&p) {
        return Err("세계를 찾지 못했어요.".into());
    }
    Ok(p)
}

fn not_running(id: &str) -> Result<(), String> {
    if crate::game::is_busy(id) {
        return Err("게임이 켜져 있거나 받는 중에는 세계를 바꿀 수 없어요.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn inst_worlds_list(id: String) -> Value {
    match inst_dir(&id) {
        Ok(d) => worlds_view(d.join("saves")).await,
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub async fn inst_world_delete(id: String, name: String) -> Value {
    let saves = match inst_dir(&id).map(|d| d.join("saves")).and_then(|s| not_running(&id).map(|_| s)) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    // 검사 뒤 끝날 때까지 이 인스턴스를 잡아 둔다 (그 사이 플레이가 시작되지 않게)
    let _lock = match crate::game::lock_instance(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    let p = match world_path(&saves, &name) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let moved = tauri::async_runtime::spawn_blocking(move || system::move_dir_to_trash_warn(&p)).await;
    if !matches!(moved, Ok(Ok(()))) {
        return fail("휴지통으로 보내지 못했어요. 게임이나 다른 프로그램이 쓰고 있는지 확인해 주세요.");
    }
    worlds_view(saves).await
}

pub(crate) const TOO_BIG: &str = "세계가 너무 커서 백업할 수 없어요.";

// 폴더 통째로 복사 (바로가기는 건너뛴다). budget은 남은 복사 허용 바이트 (넘으면 TOO_BIG).
pub(crate) fn copy_dir(from: &Path, to: &Path, budget: &mut u64) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let m = src.symlink_metadata().map_err(|e| e.to_string())?;
        if m.file_type().is_dir() {
            copy_dir(&src, &dst, budget)?;
        } else if m.is_file() {
            *budget = budget.checked_sub(m.len()).ok_or(TOO_BIG)?;
            std::fs::copy(&src, &dst).map_err(|why| format!("{}: {why}", e.file_name().to_string_lossy()))?;
        }
    }
    Ok(())
}

// 세계 백업: 인스턴스 폴더의 mylauncher-backups\world-<이름>-<날짜>\ 로 복사한다 (게임이 꺼져 있을 때만). 만든 폴더 이름을 돌려준다.
#[tauri::command]
pub async fn inst_world_backup(id: String, name: String) -> Value {
    let (root, saves) = match inst_dir(&id).and_then(|d| not_running(&id).map(|_| d)) {
        Ok(d) => (d.join(backup::BACKUP_DIR), d.join("saves")),
        Err(e) => return fail(e),
    };
    // 백업이 끝날 때까지 이 인스턴스를 잡아 둔다 (복사 도중 플레이가 시작되면 반쯤 바뀐 월드가 백업된다)
    let _lock = match crate::game::lock_instance(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    let p = match world_path(&saves, &name) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let label = format!("{BACKUP_PREFIX}{name}-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let done = label.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let (tmp, dest) = (root.join(format!(".tmp-{label}")), root.join(&label));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut budget = MAX_BACKUP_BYTES;
        let res = copy_dir(&p, &tmp, &mut budget).and_then(|_| std::fs::rename(&tmp, &dest).map_err(|e| e.to_string()));
        if res.is_err() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        res
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(()) => {
            let mut v = worlds_view(saves).await;
            v["backup"] = done.into();
            v
        }
        Err(e) => fail(format!("백업하지 못했어요. ({e})")),
    }
}

#[tauri::command]
pub fn inst_worlds_open_folder(app: AppHandle, id: String) -> String {
    match inst_dir(&id) {
        Ok(d) => {
            let saves = d.join("saves");
            let _ = std::fs::create_dir_all(&saves);
            system::open_path(&app, &saves)
        }
        Err(e) => e,
    }
}

// 백업 폴더 열기 (세계 탭의 "백업 폴더 열기")
#[tauri::command]
pub fn inst_backups_open_folder(app: AppHandle, id: String) -> String {
    match inst_dir(&id) {
        Ok(d) => {
            let root = d.join(backup::BACKUP_DIR);
            let _ = std::fs::create_dir_all(&root);
            system::open_path(&app, &root)
        }
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_backs_up_worlds() {
        let root = std::env::temp_dir().join(format!("mln-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let saves = root.join("saves");
        std::fs::create_dir_all(saves.join("내 세계/region")).unwrap();
        std::fs::write(saves.join("내 세계/level.dat"), b"1234").unwrap();
        std::fs::write(saves.join("내 세계/region/r.0.0.mca"), b"123456").unwrap();
        std::fs::write(saves.join("not-a-world.txt"), b"x").unwrap();
        let l = list_worlds(&saves);
        assert_eq!(l.len(), 1);
        assert_eq!((l[0]["name"].as_str(), l[0]["size"].as_u64()), (Some("내 세계"), Some(10)));
        assert_eq!(l[0]["title"], "내 세계"); // level.dat이 깨졌으면 폴더 이름
        assert!(world_path(&saves, "내 세계").is_ok());
        for bad in ["..", "../x", "a/b", "없는 세계", "not-a-world.txt"] {
            assert!(world_path(&saves, bad).is_err(), "{bad}");
        }
        let (to, mut budget) = (root.join("copy"), 100u64);
        copy_dir(&saves.join("내 세계"), &to, &mut budget).unwrap();
        assert_eq!((budget, std::fs::read(to.join("region/r.0.0.mca")).unwrap().len()), (90, 6));
        let mut small = 5u64;
        assert!(copy_dir(&saves.join("내 세계"), &root.join("copy2"), &mut small).is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
