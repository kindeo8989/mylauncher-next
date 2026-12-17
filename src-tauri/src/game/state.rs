use super::*;

// 켜진 게임 하나 (인스턴스마다 하나까지)
#[derive(Clone)]
pub(super) struct GameRun {
    pub(super) name: String,
    pub(super) started: SystemTime,
    pub(super) max_mb: i64,
    pub(super) server: Option<String>, // 자동 접속한 서버 주소 (같은 계정으로 같은 서버에 두 번 들어가면 먼저 들어간 쪽이 튕긴다)
}

// 게임 상태. 받기·준비·긴 작업(prep)은 한 번에 하나, 켜진 게임(games)은 인스턴스마다 하나씩 여러 개.
#[derive(Default)]
pub(super) struct GameState {
    pub(super) prep: bool,
    pub(super) prep_id: Option<String>, // 게임 준비면 그 인스턴스. 모드팩 받기 같은 다른 긴 작업이면 None (모든 인스턴스를 바꾸지 못하게 막는다)
    pub(super) games: HashMap<String, GameRun>,
    pub(super) control: Option<Arc<RunControl>>,
    pub(super) last_crash: Option<(report::CrashFiles, PathBuf)>, // (오류 파일, 게임 로그)
    pub(super) last_exit: Option<(Option<i32>, String)>,
    pub(super) last_report: Option<PathBuf>,
    pub(super) last_instance: Option<String>, // 마지막으로 게임을 시작한 인스턴스 (충돌 안내·문제 보고는 이 인스턴스 기준)
}

pub(super) static STATE: Mutex<Option<GameState>> = Mutex::new(None);

pub(super) fn with_state<T>(f: impl FnOnce(&mut GameState) -> T) -> T {
    let mut g = STATE.lock().unwrap();
    f(g.get_or_insert_with(GameState::default))
}

// 게임이 하나라도 켜져 있거나 받기·준비·긴 작업 중. 공용 파일(meta·게임 폴더·런처 업데이트 등)을 바꾸는 명령은 이것으로 막는다.
pub fn is_running() -> bool {
    with_state(|s| s.prep || !s.games.is_empty())
}

// 이 인스턴스의 파일을 바꾸면 안 되는 때: 이 인스턴스의 게임이 켜져 있거나, 이 인스턴스를 준비하는 중,
// 또는 어느 인스턴스인지 정해지지 않은 긴 작업(모드팩 받기 등) 중. 인스턴스 하나만 바꾸는 명령은 이것으로 막는다.
pub fn is_busy(id: &str) -> bool {
    // 게임 폴더를 옮기는 중에도 모든 인스턴스의 파일을 바꾸지 못하게 한다 (옛 위치에 쓴 것이 옮기기 끝에서 지워진다)
    LIBRARY_MOVING.load(std::sync::atomic::Ordering::SeqCst) || with_state(|s| busy_in(s, id))
}

// Flags.library_moving의 거울: AppHandle 없이 is_busy가 볼 수 있게 한다 (move_library가 맞춰 둔다)
static LIBRARY_MOVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_library_moving(on: bool) {
    LIBRARY_MOVING.store(on, std::sync::atomic::Ordering::SeqCst);
}

pub(super) fn busy_in(s: &GameState, id: &str) -> bool {
    s.games.contains_key(id) || (s.prep && s.prep_id.as_deref().is_none_or(|p| p == id))
}

// 받기·준비·긴 작업 중 (켜진 게임과 상관없이)
pub fn is_preparing() -> bool {
    with_state(|s| s.prep)
}

// 그 인스턴스의 게임 프로세스가 켜져 있다
pub fn game_running(id: &str) -> bool {
    with_state(|s| s.games.contains_key(id))
}

// 상태가 바뀔 때마다: 런처 끄기를 막는 깃발, 옛 이벤트(game:state, 하나라도 하는 중이면 running), 인스턴스별 목록(game:runs)
pub(super) fn publish(app: &AppHandle) {
    let (busy, runs) = with_state(|s| (s.prep || !s.games.is_empty(), runs_json(s)));
    app.state::<Flags>().busy.store(busy, Ordering::SeqCst);
    let _ = app.emit("game:state", if busy { "running" } else { "idle" });
    let _ = app.emit("game:runs", runs);
}

pub(super) fn runs_json(s: &GameState) -> Value {
    let mut games: Vec<(&String, &GameRun)> = s.games.iter().collect();
    games.sort_by_key(|(_, g)| g.started);
    json!({
        "prep": s.prep,
        "prepId": s.prep_id,
        "games": games.iter().map(|(id, g)| json!({ "id": id, "name": g.name })).collect::<Vec<_>>(),
        "allowMulti": settings::load()["multiGame"] != false,
    })
}

// 화면이 처음 켤 때 한 번 묻는다 (그 뒤로는 game:runs 이벤트)
#[tauri::command]
pub fn game_runs() -> Value {
    with_state(|s| runs_json(s))
}

// 게임 말고 다른 긴 작업(모드팩 받기·가져오기)을 시작한다. 다른 받기·준비·작업 중이면 None. 켜진 게임이 있어도 된다.
// 작업 중에는 게임 시작·런처 종료가 막히고, 화면의 취소 버튼(game_cancel)으로 멈출 수 있다.
pub fn begin_task(app: &AppHandle) -> Option<Arc<RunControl>> {
    begin(app, false)
}

// 모든 인스턴스의 파일을 바꾸는 작업(같은 파일 합치기 등): 게임이 하나라도 켜져 있어도 None
pub fn begin_exclusive_task(app: &AppHandle) -> Option<Arc<RunControl>> {
    begin(app, true)
}

pub(super) fn begin(app: &AppHandle, exclusive: bool) -> Option<Arc<RunControl>> {
    // 게임 폴더를 옮기는 중에는 새 작업을 받지 않는다 (옛 위치에 만든 것이 옮기기 끝에서 지워진다)
    if app.state::<Flags>().library_moving.load(Ordering::SeqCst) {
        return None;
    }
    let control = with_state(|s| {
        if s.prep || (exclusive && !s.games.is_empty()) {
            return None;
        }
        s.prep = true;
        s.prep_id = None;
        let c = Arc::new(RunControl::default());
        s.control = Some(c.clone());
        Some(c)
    })?;
    publish(app);
    Some(control)
}

pub fn end_task(app: &AppHandle) {
    end_prep(app);
}

pub(super) fn end_prep(app: &AppHandle) {
    with_state(|s| {
        s.prep = false;
        s.prep_id = None;
        s.control = None;
    });
    publish(app);
}

// 같이 켤 때 알릴 것 (막지 않는다): 메모리 합이 모자람, 같은 서버에 자동 접속
#[derive(Debug, PartialEq)]
pub enum SecondWarning {
    Memory { need_mb: i64, total_mb: i64 },
    SameServer { other: String },
}

pub fn second_warnings(others: &[(String, i64, Option<String>)], max_mb: i64, server: Option<&str>, total_mb: i64) -> Vec<SecondWarning> {
    let mut out = vec![];
    if others.is_empty() {
        return out;
    }
    // 켜진 게임들의 최대 메모리 + 이번 것 + Windows·런처 몫 2GB
    let need = others.iter().map(|o| o.1.max(0)).sum::<i64>() + max_mb.max(0) + 2048;
    if total_mb > 0 && need > total_mb {
        out.push(SecondWarning::Memory { need_mb: need, total_mb });
    }
    if let Some(addr) = server {
        if let Some(o) = others.iter().find(|o| o.2.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(addr))) {
            out.push(SecondWarning::SameServer { other: o.0.clone() });
        }
    }
    out
}

// 플레이 버튼을 누르기 전에 화면이 묻는다: 다른 게임이 켜져 있으면 막을지·알릴 것
#[tauri::command]
pub fn game_check_second() -> Value {
    let inst = instance::active();
    let (others, prep, mine) = with_state(|s| {
        let o: Vec<(String, i64, Option<String>)> = s.games.iter().filter(|(id, _)| **id != inst.id).map(|(_, g)| (g.name.clone(), g.max_mb, g.server.clone())).collect();
        (o, s.prep, s.games.contains_key(&inst.id))
    });
    if prep || mine || others.is_empty() {
        return json!({ "ok": true, "others": others.len(), "warnings": [] });
    }
    if settings::load()["multiGame"] == false {
        return json!({ "ok": false, "error": "다른 게임이 켜져 있어요. 설정 › 게임에서 '게임 여러 개 같이 켜기'를 켜면 같이 켤 수 있어요." });
    }
    let s = instance::effective_settings(&settings::load(), &inst.settings);
    let max_mb = s["maxRam"].as_i64().unwrap_or(4096);
    // 이번 게임이 자동 접속할 주소 (서버 인스턴스는 설정의 자동 접속, 그 밖은 인스턴스에 적은 주소)
    let server = if inst.managed.as_deref() == Some(instance::MANAGED_RPG) {
        (s["autoConnect"] == true).then(|| {
            let a = crate::update::config::server_address();
            format!("{}:{}", a.0, a.1)
        })
    } else {
        inst.settings.auto_connect.clone()
    };
    let warnings: Vec<Value> = second_warnings(&others, max_mb, server.as_deref(), settings::total_ram())
        .into_iter()
        .map(|w| match w {
            SecondWarning::Memory { need_mb, total_mb } => json!({ "kind": "memory", "needMb": need_mb, "totalMb": total_mb }),
            SecondWarning::SameServer { other } => json!({ "kind": "server", "other": other }),
        })
        .collect();
    json!({ "ok": true, "others": others.len(), "warnings": warnings })
}

// 마지막으로 게임을 시작한 인스턴스 (없으면 지금 고른 인스턴스)
pub(super) fn last_instance() -> instance::Instance {
    with_state(|s| s.last_instance.clone()).and_then(|id| instance::read(&id)).unwrap_or_else(instance::active)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, mb: i64, server: Option<&str>) -> GameRun {
        GameRun { name: name.into(), started: SystemTime::now(), max_mb: mb, server: server.map(String::from) }
    }

    #[test]
    fn busy_is_per_instance() {
        let mut s = GameState::default();
        assert!(!busy_in(&s, "a"));
        // a가 켜져 있으면 a만 막고 b는 된다
        s.games.insert("a".into(), run("A", 4096, None));
        assert!(busy_in(&s, "a") && !busy_in(&s, "b"));
        // b를 준비하는 중이면 b도 막는다
        s.prep = true;
        s.prep_id = Some("b".into());
        assert!(busy_in(&s, "b") && !busy_in(&s, "c"));
        // 어느 인스턴스인지 모를 긴 작업(모드팩 받기)은 모두 막는다
        s.prep_id = None;
        assert!(busy_in(&s, "c"));
    }

    #[test]
    fn second_launch_warnings() {
        let others = vec![("A".to_string(), 8192, Some("play.example.com:25565".to_string()))];
        // 8 + 8 + 2GB > 16GB → 메모리 경고, 같은 서버 → 서버 경고
        let w = second_warnings(&others, 8192, Some("PLAY.example.com:25565"), 16384);
        assert_eq!(w, vec![SecondWarning::Memory { need_mb: 18432, total_mb: 16384 }, SecondWarning::SameServer { other: "A".into() }]);
        // 넉넉하고 다른 서버면 없음
        assert!(second_warnings(&others, 4096, Some("other:25565"), 32768).is_empty());
        // 켜진 게임이 없으면 없음
        assert!(second_warnings(&[], 99999, None, 1024).is_empty());
    }
}
