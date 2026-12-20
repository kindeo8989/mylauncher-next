// 런처가 꺼졌다 켜져도 켜져 있던 게임·서버를 알아보게 하는 기록.
// 게임·서버 프로세스를 만든 바로 뒤에 <데이터 폴더>/alive.json에 적고, 끝나면 지운다.
// 런처를 켤 때(main.rs setup) 기록을 읽어서, 프로세스 번호(pid)가 살아 있고 "프로세스를 만든 시각"까지 같은 것만 다시 이어받는다
// (윈도우는 pid를 다시 쓰므로 번호만으로는 다른 프로그램을 우리 게임으로 착각할 수 있다).
// 적는 것은 종류·id·이름·pid·만든 시각·메모리·접속 서버·포트뿐이다. 토큰·명령줄·계정 정보는 적지 않는다.
// 기록을 못 써도 게임·서버 켜기는 계속된다 (그러면 런처가 꺼진 뒤 알아보지 못할 뿐이다).
use super::*;
use serde::{Deserialize, Serialize};
use std::time::UNIX_EPOCH;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};

const MAX_ITEMS: usize = 64;
// 1601-01-01(윈도우 시각의 시작)부터 1970-01-01까지, 100나노초 단위
const UNIX_EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Game,
    Server,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub pid: u32,
    pub created: u64, // 프로세스를 만든 시각 (FILETIME)
    #[serde(default)]
    pub max_mb: i64,
    #[serde(default)]
    pub server: Option<String>, // 게임이 자동 접속한 서버 주소
    #[serde(default)]
    pub port: u16, // 서버 포트
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    items: Vec<Entry>,
}

static LOCK: Mutex<()> = Mutex::new(()); // 읽고-고쳐-쓰기를 한 번에 하나만

fn default_file() -> PathBuf {
    paths::user_data().join("alive.json")
}

// 없거나 깨졌으면 빈 목록 (다음에 적을 때 새로 만든다). 있는데 잠깐 못 읽은 것(백신이 잡고 있음 등)은 오류다:
// 빈 목록으로 보고 덮어쓰면 켜져 있는 다른 게임·서버를 잊는다.
fn load(file: &Path) -> Result<Vec<Entry>, String> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice::<File>(&bytes).map(|f| f.items).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("켜진 게임·서버 기록을 읽지 못했어요. ({e})")),
    }
}

fn save(file: &Path, items: &[Entry]) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(&File { items: items.to_vec() }).map_err(|e| e.to_string())?;
    crate::core::jsonfile::write_atomic(file, &data)
}

fn update(file: &Path, f: impl FnOnce(&mut Vec<Entry>)) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut items = load(file)?;
    let before = items.clone();
    f(&mut items);
    if items == before {
        return Ok(());
    }
    save(file, &items)
}

fn record_in(file: &Path, e: Entry) -> Result<(), String> {
    update(file, |items| {
        items.retain(|i| !(i.kind == e.kind && i.id == e.id));
        items.push(e);
        let extra = items.len().saturating_sub(MAX_ITEMS);
        items.drain(..extra);
    })
}

fn forget_in(file: &Path, kind: Kind, id: &str, pid: u32) -> Result<(), String> {
    // 같은 id를 새로 켠 기록(다른 pid)은 지우지 않는다
    update(file, |items| items.retain(|i| !(i.kind == kind && i.id == id && i.pid == pid)))
}

// 켠 프로세스를 적는다. 못 적어도 오류만 돌려주고 (부르는 쪽은 무시한다) 켜기는 계속된다.
pub fn record(kind: Kind, id: &str, name: &str, pid: u32, max_mb: i64, server: Option<String>, port: u16) -> Result<(), String> {
    let created = process_created(pid).ok_or("프로세스를 만든 시각을 읽지 못했어요.")?;
    record_in(&default_file(), Entry { kind, id: id.into(), name: name.into(), pid, created, max_mb, server, port })
}

// 끝난 프로세스를 지운다 (pid가 같은 기록만)
pub fn forget(kind: Kind, id: &str, pid: u32) {
    let _ = forget_in(&default_file(), kind, id, pid);
}

// ---- 프로세스 열쇠 ----

// 열어 둔 프로세스 핸들. 열고 있는 동안은 pid가 다른 프로그램에 다시 쓰이지 않으므로, 확인한 프로세스만 가리킨다.
pub struct ProcHandle {
    h: HANDLE,
    pid: u32,
    created: u64,
}

// 핸들은 어느 스레드에서 써도 된다 (읽기·기다리기·끝내기만 한다)
unsafe impl Send for ProcHandle {}
unsafe impl Sync for ProcHandle {}

impl Drop for ProcHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.h) };
    }
}

pub enum Open {
    Alive(ProcHandle),
    Gone,               // 없거나 이미 끝났거나 pid를 다른 프로그램이 쓴다
    Unverified(String), // 있는데 확인·끝내기 권한이 없다 (관리자 권한으로 켠 것 등)
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

fn created_of(h: HANDLE) -> Option<u64> {
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    (unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) } != 0).then(|| ft(c))
}

impl ProcHandle {
    // pid를 열고, 만든 시각이 expected와 같을 때만 살아 있는 것으로 본다. expected가 None이면 시각을 확인하지 않고 연다.
    pub fn open(pid: u32, expected: Option<u64>) -> Open {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) };
        if h.is_null() {
            return match unsafe { GetLastError() } {
                ERROR_INVALID_PARAMETER => Open::Gone, // 그 pid의 프로세스가 없다
                ERROR_ACCESS_DENIED => Open::Unverified("프로세스에 접근할 권한이 없어요.".into()),
                e => Open::Unverified(format!("프로세스를 열지 못했어요. (오류 {e})")),
            };
        }
        let Some(created) = created_of(h) else {
            unsafe { CloseHandle(h) };
            return Open::Unverified("프로세스를 만든 시각을 읽지 못했어요.".into());
        };
        let p = ProcHandle { h, pid, created };
        if expected.is_some_and(|x| x != created) || p.exited() {
            return Open::Gone; // pid를 다른 프로그램이 쓰고 있거나, 이미 끝났다
        }
        Open::Alive(p)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn created(&self) -> u64 {
        self.created
    }

    pub fn exited(&self) -> bool {
        unsafe { WaitForSingleObject(self.h, 0) == WAIT_OBJECT_0 }
    }

    // 강제로 끈다 (저장 없이). 열어서 확인한 이 프로세스에만 쓴다.
    pub fn terminate(&self) -> bool {
        unsafe { TerminateProcess(self.h, 1) != 0 }
    }
}

pub fn process_created(pid: u32) -> Option<u64> {
    match ProcHandle::open(pid, None) {
        Open::Alive(p) => Some(p.created),
        _ => None,
    }
}

fn filetime_now() -> u64 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    UNIX_EPOCH_AS_FILETIME + d.as_secs() * 10_000_000 + (d.subsec_nanos() / 100) as u64
}

// 프로세스를 만든 지 얼마나 되었나
pub fn age_of(created: u64) -> Duration {
    Duration::from_nanos(filetime_now().saturating_sub(created).saturating_mul(100))
}

pub fn system_time_of(created: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_nanos(created.saturating_sub(UNIX_EPOCH_AS_FILETIME).saturating_mul(100))
}

// ---- 기록 읽어서 살아 있는 것 찾기 ----

pub struct Found {
    pub entry: Entry,
    pub handle: ProcHandle,
}

fn take_alive_in(file: &Path) -> (Vec<Found>, Vec<String>) {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let items = match load(file) {
        Ok(items) => items,
        Err(e) => return (vec![], vec![e]), // 기록은 그대로 둔다
    };
    let (mut alive, mut notes) = (vec![], vec![]);
    for e in items.iter().filter(|e| e.pid != 0).take(MAX_ITEMS) {
        match ProcHandle::open(e.pid, Some(e.created)) {
            Open::Alive(handle) => alive.push(Found { entry: e.clone(), handle }),
            Open::Gone => {}
            // 확인할 수 없으면 우리 것으로 보지 않는다: 켜진 것으로 잘못 알면 영원히 끌 수 없다. 기록은 지운다.
            Open::Unverified(why) => notes.push(format!("'{}' 프로세스를 다시 찾지 못했어요. {why}", e.name)),
        }
    }
    let keep: Vec<Entry> = alive.iter().map(|f| f.entry.clone()).collect();
    if keep != items {
        let _ = save(file, &keep);
    }
    (alive, notes)
}

// 런처를 켤 때: 지난번에 켠 것 중 아직 살아 있는 것. 죽은 기록·확인 못 한 기록은 파일에서 치운다.
pub fn take_alive() -> (Vec<Found>, Vec<String>) {
    take_alive_in(&default_file())
}

// ---- 게임·서버를 다시 이어받기 (main.rs setup에서 한 번) ----

pub fn restore(app: &AppHandle) {
    let (found, notes) = take_alive();
    for n in notes {
        logbus::log(app, format!("알림: {n}"));
    }
    let mut games = false;
    for f in found {
        match f.entry.kind {
            Kind::Game => games |= restore_game(app, f),
            Kind::Server => server::run::adopt_found(app, f.entry, f.handle),
        }
    }
    if games {
        publish(app);
    }
}

fn restore_game(app: &AppHandle, f: Found) -> bool {
    let Found { entry: e, handle } = f;
    // 목록에 있는 인스턴스만 믿는다 (파일에 적힌 이름을 그대로 쓰지 않는다)
    let Some(inst) = instance::read(&e.id) else {
        forget(Kind::Game, &e.id, e.pid);
        return false;
    };
    let started = system_time_of(e.created);
    let added = with_state(|s| {
        if s.games.contains_key(&e.id) {
            return false;
        }
        s.games.insert(e.id.clone(), GameRun { name: inst.name.clone(), started, max_mb: e.max_mb, server: e.server.clone(), found: true });
        true
    });
    if !added {
        return false;
    }
    logbus::log(app, format!("켜져 있던 게임 '{}'을(를) 다시 찾았어요. 런처가 꺼졌다 켜져서 지난 게임 로그는 이어지지 않아요.", inst.name));
    watch_found_game(app.clone(), e.id, e.pid, handle);
    true
}

// 다시 찾은 게임이 끝나길 기다린다 (프로세스 핸들을 1초마다 본다). 튕김 분석·메모리 그래프는 하지 않는다.
fn watch_found_game(app: AppHandle, id: String, pid: u32, handle: ProcHandle) {
    tauri::async_runtime::spawn(async move {
        while !handle.exited() {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let name = with_state(|s| s.games.remove(&id).map(|g| g.name)).unwrap_or_default();
        forget(Kind::Game, &id, pid);
        logbus::log(&app, format!("다시 찾았던 게임이 꺼졌어요. ({name})"));
        publish(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mylauncher-alive-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("alive.json")
    }

    fn entry(kind: Kind, id: &str, pid: u32, created: u64) -> Entry {
        Entry { kind, id: id.into(), name: id.into(), pid, created, max_mb: 4096, server: Some("a.b:25565".into()), port: 25565 }
    }

    fn sleeper() -> std::process::Child {
        use crate::core::system::HiddenWindow;
        std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags_hidden().spawn().unwrap()
    }

    #[test]
    fn record_and_forget_round_trip() {
        let f = temp("rt");
        record_in(&f, entry(Kind::Game, "g1", 10, 5)).unwrap();
        record_in(&f, entry(Kind::Server, "s1", 11, 6)).unwrap();
        record_in(&f, entry(Kind::Game, "g1", 12, 7)).unwrap(); // 같은 게임을 다시 켜면 바뀐다
        let items = load(&f).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|i| i.id == "g1" && i.pid == 12));
        forget_in(&f, Kind::Game, "g1", 10).unwrap(); // 옛 pid로는 새 기록이 지워지지 않는다
        assert_eq!(load(&f).unwrap().len(), 2);
        forget_in(&f, Kind::Game, "g1", 12).unwrap();
        assert_eq!(load(&f).unwrap().len(), 1);
    }

    #[test]
    fn broken_file_is_empty_and_recovers() {
        let f = temp("broken");
        std::fs::write(&f, "{ 깨진 기록").unwrap();
        assert!(load(&f).unwrap().is_empty());
        let (alive, _) = take_alive_in(&f);
        assert!(alive.is_empty());
        record_in(&f, entry(Kind::Game, "g", 1, 1)).unwrap();
        assert_eq!(load(&f).unwrap().len(), 1);
    }

    #[test]
    fn unreadable_file_is_not_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = temp("locked");
        record_in(&f, entry(Kind::Server, "s", 1, 1)).unwrap();
        let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap(); // 다른 프로그램이 잡고 있다
        assert!(record_in(&f, entry(Kind::Game, "g", 2, 2)).is_err());
        let (alive, notes) = take_alive_in(&f);
        assert!(alive.is_empty() && notes.len() == 1);
        drop(hold);
        assert_eq!(load(&f).unwrap().len(), 1); // 옛 기록이 그대로 있다
    }

    #[test]
    fn file_has_no_secrets() {
        let f = temp("keys");
        record_in(&f, entry(Kind::Game, "g", 1, 1)).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        let mut keys: Vec<&str> = v["items"][0].as_object().unwrap().keys().map(|k| k.as_str()).collect();
        keys.sort();
        assert_eq!(keys, ["created", "id", "kind", "max_mb", "name", "pid", "port", "server"]);
    }

    #[test]
    fn dead_pid_is_dropped_and_file_cleaned() {
        let f = temp("dead");
        let mut c = sleeper();
        let created = process_created(c.id()).expect("만든 시각");
        record_in(&f, entry(Kind::Server, "s", c.id(), created)).unwrap();
        c.kill().unwrap();
        c.wait().unwrap();
        let (alive, _) = take_alive_in(&f);
        assert!(alive.is_empty());
        assert!(load(&f).unwrap().is_empty()); // 죽은 기록은 치웠다
    }

    #[test]
    fn reused_pid_with_other_time_is_not_adopted() {
        let f = temp("reuse");
        let mut c = sleeper();
        let created = process_created(c.id()).unwrap();
        record_in(&f, entry(Kind::Game, "wrong", c.id(), created + 1)).unwrap(); // pid는 같지만 만든 시각이 다르다
        let (alive, _) = take_alive_in(&f);
        assert!(alive.is_empty());
        assert!(load(&f).unwrap().is_empty());
        record_in(&f, entry(Kind::Game, "right", c.id(), created)).unwrap();
        let (alive, _) = take_alive_in(&f);
        assert_eq!(alive.len(), 1);
        assert_eq!(alive[0].entry.id, "right");
        assert!(!alive[0].handle.exited());
        assert_eq!(load(&f).unwrap().len(), 1); // 살아 있는 것은 남긴다
        assert!(alive[0].handle.terminate());
        c.wait().unwrap();
        assert!(alive[0].handle.exited());
    }

    #[test]
    fn times_convert() {
        let now = filetime_now();
        assert!(age_of(now).as_secs() < 2);
        let t = system_time_of(now);
        assert!(SystemTime::now().duration_since(t).unwrap_or_default().as_secs() < 2);
        assert!(process_created(std::process::id()).is_some());
        assert!(matches!(ProcHandle::open(std::process::id(), Some(1)), Open::Gone));
    }
}
