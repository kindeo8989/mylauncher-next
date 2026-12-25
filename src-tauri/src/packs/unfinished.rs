// 끝나지 못한 모드팩 설치·업데이트 표시: 받는 도중에 런처가 꺼지면(전원·강제 종료) 옛 모드와 새 모드가 섞인 채, 또는 반만 받은 채 남는다.
//  - 표시 <인스턴스>/.mylauncher-unfinished.json. 업데이트는 파일을 바꾸기 직전에, 새 설치는 instance.json보다 먼저 쓴다.
//    모드·파일 목록·instance.json을 다 쓰면 지운다 (게임 파일은 그 뒤에 이어 받아도 된다: 플레이가 마저 받는다).
//  - 표시가 있으면 플레이를 막는다(play_gate). 런처를 켤 때 recover_at_startup이 뒤에서 정리한다:
//    업데이트는 타임머신 기록으로 되돌리고, 새 설치는 휴지통으로 보낸다. 런처는 하나만 켜지므로(single-instance) 켤 때 남아 있는 표시는 모두 멈춘 일이다.
//  - 이 표시는 그 폴더에서만 뜻이 있다: 내보내기·복제·가져오기에 따라가지 않는다 (.mylauncher 이름을 빼거나, mods/tools/upgrade.rs SKIP_TOP).
use super::*;
use crate::game::{library, timemachine};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const FILE: &str = ".mylauncher-unfinished.json";
const TRIES: u32 = 5;
const TRY_GAP: Duration = Duration::from_millis(100);
const SAME_PRESS: Duration = Duration::from_secs(3); // 이 안에 또 누른 것은 같은 누름으로 본다 (두 번 클릭으로 안내를 못 보고 지나가지 않게)

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Mark {
    pub(super) new_install: bool,
    pub(super) snapshot: Option<i64>, // 업데이트 전 타임머신 기록 (꺼 두었으면 없음)
    pub(super) started: i64,          // 파일을 바꾸기 시작한 때(ms). 이보다 앞선 기록은 섞이기 전 상태다
    pub(super) from: String,
    pub(super) to: String,
    pub(super) made: Vec<String>, // 이번에 새로 만드는 월드·서버 목록 (owned.rs)
}

pub(super) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// 있는데 읽지 못하면 "기록을 모르는 업데이트"로 본다 (새 설치로 잘못 알고 폴더를 치우지 않게)
pub(super) fn read(dir: &Path) -> Option<Mark> {
    let f = dir.join(FILE);
    f.symlink_metadata().ok()?;
    Some(jsonfile::read_json(&f).unwrap_or_else(|_| Mark { started: i64::MAX, ..Default::default() }))
}

pub(super) fn write(dir: &Path, m: &Mark) -> Result<(), String> {
    warned().remove(dir); // 새로 생긴 일은 플레이가 다시 알린다
    jsonfile::write_json(&dir.join(FILE), m, false).map_err(|e| format!("설치 중 표시를 적지 못했어요. ({e})"))
}

pub(super) fn begin_new(dir: &Path) -> Result<(), String> {
    write(dir, &Mark { new_install: true, started: now_ms(), ..Default::default() })
}

pub(super) fn clear(dir: &Path) -> Result<(), String> {
    remove_retry(&dir.join(FILE)).map_err(|e| format!("설치 중 표시를 지우지 못했어요. ({e})"))
}

// 되돌리기(타임머신)로 time의 기록을 되살린 뒤에 부른다. 섞이기 전의 기록이면 표시를 지운다.
pub fn restored(dir: &Path, time: i64) {
    if read(dir).is_some_and(|m| !m.new_install && time <= m.started) {
        let _ = clear(dir);
    }
}

// 백신·다른 프로그램이 잠깐 잡고 있으면 조금 기다렸다 다시 한다
fn retry(work: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut tries = 1;
    loop {
        match work() {
            Err(e) if tries < TRIES && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                tries += 1;
                std::thread::sleep(TRY_GAP);
            }
            r => return r,
        }
    }
}

// 파일 지우기. 이미 없으면 성공.
pub(super) fn remove_retry(file: &Path) -> std::io::Result<()> {
    retry(|| std::fs::remove_file(file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }))
}

pub(super) fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    retry(|| std::fs::rename(from, to))
}

pub(super) fn trash_retry(trash: Trash, path: &Path) -> Result<(), String> {
    let mut last = Ok(());
    for i in 0..TRIES {
        if i > 0 {
            std::thread::sleep(TRY_GAP);
        }
        last = trash(path);
        if last.is_ok() || !path.exists() {
            return Ok(());
        }
    }
    last
}

// 설치에 실패한 새 인스턴스를 지운다. instance.json부터 지워서 반쪽이 목록에 남지 않게 하고, 다 못 지웠으면 다음에 켤 때 치우게 표시한다.
pub(super) fn drop_new(dir: &Path) {
    let info = dir.join("instance.json");
    let _ = remove_retry(&jsonfile::backup_path(&info)); // 사본이 있으면 거기서 되살아난다
    let _ = remove_retry(&info);
    let _ = std::fs::remove_dir_all(dir);
    if dir.exists() {
        let _ = begin_new(dir);
    }
}

// ---- 플레이 막기 ----

// 플레이를 막고 알린 인스턴스 폴더와 그때 (이번 실행 동안만)
static WARNED: LazyLock<Mutex<HashMap<PathBuf, Instant>>> = LazyLock::new(Default::default);

fn warned() -> MutexGuard<'static, HashMap<PathBuf, Instant>> {
    WARNED.lock().unwrap_or_else(|e| e.into_inner())
}

const HALF_INSTALL: &str = "설치가 끝나지 않은 모드팩이라 켤 수 없어요. 인스턴스를 지우고 다시 설치해 주세요.";
const HALF_UPDATE: &str = "업데이트가 끝나지 않아서 모드가 섞여 있을 수 있어요. 모드팩을 다시 업데이트하거나 '예전 상태로'에서 되돌려 주세요. 그래도 켜려면 플레이를 한 번 더 눌러 주세요.";

// 플레이해도 되면 None, 아니면 이유. 업데이트하다 멈춘 것은 알린 뒤 한 번 더 누르면 사용자가 정한 것으로 보고 표시를 지운다 (영영 못 켜는 일이 없게).
pub fn play_gate(id: &str) -> Option<&'static str> {
    gate(id, Instant::now())
}

fn gate(id: &str, now: Instant) -> Option<&'static str> {
    let dir = instance::dir_of(id);
    let mark = read(&dir)?;
    if mark.new_install {
        if !finished(id) {
            return Some(HALF_INSTALL);
        }
        let _ = clear(&dir);
        return None;
    }
    let first = *warned().entry(dir.clone()).or_insert(now);
    if now.duration_since(first) < SAME_PRESS {
        return Some(HALF_UPDATE);
    }
    let _ = clear(&dir);
    None
}

// 새 설치는 마지막에 instance.json의 source를 적는다. 그것이 있으면 다 넣고 표시만 못 지운 것이다.
fn finished(id: &str) -> bool {
    instance::read(id).is_some_and(|i| i.source.is_some())
}

// ---- 켤 때 정리 ----

// 표시가 남은 인스턴스 폴더들 (instance.json을 쓰기 전에 꺼진 폴더도 있어서 목록이 아니라 폴더를 본다)
fn marked() -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(library::instances_dir()) else { return vec![] };
    rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|id| instance::safe_id(id) && instance::dir_of(id).join(FILE).exists()).collect()
}

// 하나를 정리하고 사용자에게 알릴 말을 돌려준다
pub(super) fn recover_one(id: &str, trash: Trash, log: &dyn Fn(&str)) -> Option<String> {
    let dir = instance::dir_of(id);
    let mut mark = read(&dir)?;
    let name = instance::read(id).map(|i| i.name);
    if mark.new_install {
        if finished(id) {
            let _ = clear(&dir);
            return None;
        }
        return match trash_retry(trash, &dir) {
            Ok(()) => {
                instance::forget(id);
                name.map(|n| format!("'{n}' 설치가 도중에 멈춰서 받다 만 것을 휴지통으로 옮겼어요. 다시 설치해 주세요."))
            }
            Err(e) => {
                log(&format!("경고: 받다 만 인스턴스를 치우지 못했어요: {id} ({e})"));
                name.map(|n| format!("'{n}' 설치가 도중에 멈췄는데 치우지 못했어요. 인스턴스를 지우고 다시 설치해 주세요."))
            }
        };
    }
    let name = name.unwrap_or_else(|| id.to_string());
    log(&format!("끝나지 못한 모드팩 업데이트를 찾았어요: {name} ({} → {})", mark.from, mark.to));
    mark.made = owned::drop_made(&dir, &mark.made, trash);
    let Some(time) = mark.snapshot else {
        let _ = write(&dir, &mark);
        return Some(format!("'{name}' 업데이트가 도중에 멈췄어요. 모드팩을 다시 업데이트해 주세요."));
    };
    match timemachine::rollback_to(&library::root(), &dir, time).and_then(|_| clear(&dir)) {
        Ok(()) => Some(format!("'{name}' 업데이트가 도중에 멈춰서 업데이트 전으로 되돌렸어요.")),
        Err(e) => {
            log(&format!("경고: {ROLLBACK_FAILED}: {name} ({e})"));
            let _ = write(&dir, &mark);
            Some(format!("'{name}' 업데이트가 도중에 멈췄는데 되돌리지 못했어요. 다시 업데이트하거나 '예전 상태로'에서 되돌려 주세요."))
        }
    }
}

// 런처를 켤 때 한 번 (게임·인스턴스를 준비한 뒤, 켤 때 업데이트보다 먼저). 표시가 없으면 폴더만 훑고 끝난다.
// 정리하는 동안은 받기와 같은 작업 표시를 쥐어서 플레이·다른 작업·런처 업데이트가 끼어들지 못한다.
pub fn recover_at_startup(app: &AppHandle) {
    use tauri::Listener;
    let ids = marked();
    if ids.is_empty() {
        return;
    }
    let Some(_control) = crate::game::begin_task(app) else { return };
    let (ready_tx, ready) = tokio::sync::oneshot::channel();
    app.once("main-ready", move |_| {
        let _ = ready_tx.send(());
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let a = app.clone();
        let notes = tauri::async_runtime::spawn_blocking(move || {
            let log = |t: &str| logbus::log(&a, t);
            // 다시 찾은 게임이 켜져 있으면 그 폴더는 건드리지 않는다 (다음에 켤 때 한다)
            ids.iter().filter(|id| !crate::game::game_running(id)).filter_map(|id| recover_one(id, system::move_to_trash, &log)).collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        instance::ensure_active(); // 고른 인스턴스를 치웠을 수 있다
        crate::game::end_task(&app); // 화면이 이 알림을 받으면 인스턴스 목록을 다시 읽는다
        if notes.is_empty() || ready.await.is_err() {
            return;
        }
        // 화면이 로그를 듣기 시작한 뒤에 알린다
        tokio::time::sleep(Duration::from_secs(1)).await;
        logbus::log(&app, format!("알림! {}", notes.join(" ")));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // 업데이트하다 멈춘 것: 한 번 알리고, 바로 이은 누름(두 번 클릭)은 막고, 잠시 뒤 다시 누르면 표시를 지우고 켠다
    #[test]
    fn second_press_starts_the_game() {
        let id = "gate-test";
        let dir = instance::dir_of(id);
        std::fs::create_dir_all(&dir).unwrap();
        let t = Instant::now();
        let at = |ms: u64| gate(id, t + Duration::from_millis(ms));
        assert_eq!(at(0), None); // 표시가 없으면 그냥 켠다
        std::fs::write(dir.join(FILE), "깨진 표시").unwrap(); // 못 읽는 표시도 업데이트로 본다
        assert_eq!((at(0), at(500)), (Some(HALF_UPDATE), Some(HALF_UPDATE)));
        assert_eq!((at(3500), read(&dir)), (None, None));
        // 그 뒤에 또 멈추면 처음부터 다시 알린다
        write(&dir, &Mark::default()).unwrap();
        assert_eq!(at(9000), Some(HALF_UPDATE));
        // 받다 만 새 설치는 몇 번을 눌러도 켜지 않는다
        begin_new(&dir).unwrap();
        assert_eq!((at(0), at(99_000)), (Some(HALF_INSTALL), Some(HALF_INSTALL)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
