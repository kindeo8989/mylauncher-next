// 게임 창구 (기존 game/game.js의 startGame + ipc/game.js): 게임 시작·취소, 비정상 종료 안내와 문제 보고, 로그 복사, 게임 폴더 열기.
pub mod autoconnect;
pub mod backup;
pub mod crash_groups;
pub mod control;
pub mod dedup;
pub mod download;
pub mod gpu;
pub mod hooks;
pub mod install;
pub mod instance;
pub mod instance_export;
pub mod instance_files;
pub mod instance_logs;
pub mod java;
pub mod launch;
pub mod game_options;
pub mod loadtime;
pub mod metrics;
pub mod layout_upgrade;
pub mod library;
pub mod move_library;
pub mod report;
pub mod screenshots;
pub mod search;
pub mod server;
pub mod settings;
pub mod settings_cmd;
pub mod startup_time;
pub mod timemachine;
pub mod usage;
pub mod versions;
pub mod wake;
pub mod world_check;

use crate::core::{crash_log, logbus, paths, system};
use crate::Flags;
use control::RunControl;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncBufReadExt;

const GAME_INSTALL_BYTES: u64 = 2 * system::GB; // 처음 설치 전에 남아 있어야 하는 공간

// 켜진 게임 하나 (인스턴스마다 하나까지)
#[derive(Clone)]
struct GameRun {
    name: String,
    started: SystemTime,
    max_mb: i64,
    server: Option<String>, // 자동 접속한 서버 주소 (같은 계정으로 같은 서버에 두 번 들어가면 먼저 들어간 쪽이 튕긴다)
}

// 게임 상태. 받기·준비·긴 작업(prep)은 한 번에 하나, 켜진 게임(games)은 인스턴스마다 하나씩 여러 개.
#[derive(Default)]
struct GameState {
    prep: bool,
    prep_id: Option<String>, // 게임 준비면 그 인스턴스. 모드팩 받기 같은 다른 긴 작업이면 None (모든 인스턴스를 바꾸지 못하게 막는다)
    games: HashMap<String, GameRun>,
    control: Option<Arc<RunControl>>,
    last_crash: Option<(report::CrashFiles, PathBuf)>, // (오류 파일, 게임 로그)
    last_exit: Option<(Option<i32>, String)>,
    last_report: Option<PathBuf>,
    last_instance: Option<String>, // 마지막으로 게임을 시작한 인스턴스 (충돌 안내·문제 보고는 이 인스턴스 기준)
}

static STATE: Mutex<Option<GameState>> = Mutex::new(None);

fn with_state<T>(f: impl FnOnce(&mut GameState) -> T) -> T {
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
    with_state(|s| busy_in(s, id))
}

fn busy_in(s: &GameState, id: &str) -> bool {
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
fn publish(app: &AppHandle) {
    let (busy, runs) = with_state(|s| (s.prep || !s.games.is_empty(), runs_json(s)));
    app.state::<Flags>().busy.store(busy, Ordering::SeqCst);
    let _ = app.emit("game:state", if busy { "running" } else { "idle" });
    let _ = app.emit("game:runs", runs);
}

fn runs_json(s: &GameState) -> Value {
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

fn begin(app: &AppHandle, exclusive: bool) -> Option<Arc<RunControl>> {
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

fn end_prep(app: &AppHandle) {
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
fn last_instance() -> instance::Instance {
    with_state(|s| s.last_instance.clone()).and_then(|id| instance::read(&id)).unwrap_or_else(instance::active)
}

// 설정 키(새 인스턴스 기본 옵션) → options.txt 줄. 화면 설정 `WindowPanel`의 목록과 같이 고친다.
const DEFAULT_OPTION_LINES: [(&str, &str); 4] = [
    ("optTutorialOff", "tutorialStep:none"),
    ("optAutoJumpOff", "autoJump:false"),
    ("optSkipMpWarning", "skipMultiplayerWarning:true"),
    ("optNarratorOff", "narrator:0"),
];

// 처음 켜는 게임이면 한국어·접근성 안내 끔으로 시작하고, 설정에서 켜 둔 기본 옵션을 더한다 (options.txt가 이미 있으면 그대로 둔다).
pub fn ensure_default_options(game: &Path, s: &serde_json::Value, log: &dyn Fn(&str)) -> bool {
    use std::io::Write;
    let file = game.join("options.txt");
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(mut f) => {
            let mut text = String::from("version:3465\nlang:ko_kr\nonboardAccessibility:false\n");
            for (key, name, fallback) in [("optVolume", "master", 100), ("optMusic", "music", 0)] {
                let v = s[key].as_i64().unwrap_or(fallback).clamp(0, 100);
                text.push_str(&format!("soundCategory_{name}:{}\n", v as f64 / 100.0));
            }
            for (key, line) in DEFAULT_OPTION_LINES {
                if s[key] != false {
                    text.push_str(line);
                    text.push('\n');
                }
            }
            let _ = f.write_all(text.as_bytes());
            log("게임 기본 설정을 만들었어요.");
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(e) => {
            log(&format!("게임 기본 설정을 만들지 못했어요. ({e})"));
            false
        }
    }
}

// 새 인스턴스를 처음 켤 때 한 번 넣는 마우스·화면 값 (설정 "새 인스턴스 기본 옵션", 화면 GameSection과 같이 고친다).
// options.txt 줄 값으로 바꾼다. 게임 기본값과 같은 것은 넣지 않는다 (모드팩이 정해 둔 값을 괜히 덮지 않게).
pub fn first_option_lines(s: &serde_json::Value) -> Vec<(String, String)> {
    let int = |k: &str, min: i64, max: i64, def: i64| s[k].as_i64().unwrap_or(def).clamp(min, max);
    let mut out = Vec::new();
    let sens = int("optMouseSens", 0, 200, 100); // 게임 화면의 %: options.txt에는 0~1 (0.5 = 100%)
    if sens != 100 {
        out.push(("mouseSensitivity".to_string(), format!("{}", sens as f64 / 200.0)));
    }
    if s["optInvertMouse"] == true {
        out.push(("invertYMouse".to_string(), "true".to_string()));
    }
    let fov = int("optFov", 30, 110, 70); // options.txt에는 (fov - 70) / 40
    if fov != 70 {
        out.push(("fov".to_string(), format!("{}", (fov - 70) as f64 / 40.0)));
    }
    let gui = int("optGuiScale", 0, 4, 0); // 0 = 자동
    if gui != 0 {
        out.push(("guiScale".to_string(), gui.to_string()));
    }
    out
}

// 처음 켜는 새 인스턴스(Instance.first_options)면 위 값을 options.txt에 한 번 넣는다. 줄 순서·나머지 값은 그대로.
// 돌려주는 값: 넣은 줄 수
pub fn apply_first_options(game: &Path, s: &serde_json::Value, log: &dyn Fn(&str)) -> usize {
    let want = first_option_lines(s);
    if want.is_empty() {
        return 0;
    }
    let path = game.join("options.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (out, changed) = game_options::merge(&text, &want);
    if changed == 0 {
        return 0;
    }
    match std::fs::write(&path, out) {
        Ok(()) => {
            log(&format!("새 인스턴스 기본 옵션(감도·FOV 등)을 넣었어요. ({changed}줄)"));
            changed
        }
        Err(e) => {
            log(&format!("새 인스턴스 기본 옵션을 넣지 못했어요. ({e})"));
            0
        }
    }
}

// 런처 화면 언어 (지금은 한국어 하나뿐)
const LAUNCHER_LANG: &str = "ko_kr";

// options.txt의 `lang:` 줄을 주어진 언어로 맞춘다. 없으면 덧붙이고, 파일이 없으면 만들지 않는다 (처음 켜기는 ensure_default_options가 한다).
// 다른 줄은 그대로 둔다. 이미 같으면 파일을 쓰지 않는다.
pub fn sync_language(game: &Path, lang: &str, log: &dyn Fn(&str)) -> bool {
    let file = game.join("options.txt");
    let Ok(text) = std::fs::read_to_string(&file) else { return false };
    let want = format!("lang:{lang}");
    let mut found = false;
    let mut changed = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("lang:") {
                found = true;
                if l != want {
                    changed = true;
                    return want.clone();
                }
            }
            l.to_string()
        })
        .collect();
    if !found {
        lines.push(want);
        changed = true;
    }
    if !changed {
        return false;
    }
    match std::fs::write(&file, lines.join("\n") + "\n") {
        Ok(()) => {
            log("게임 언어를 런처 언어에 맞췄어요.");
            true
        }
        Err(e) => {
            log(&format!("게임 언어를 맞추지 못했어요. ({e})"));
            false
        }
    }
}

#[tauri::command]
pub fn game_installed() -> bool {
    let inst = instance::active();
    !inst.id.is_empty() && install::is_installed(&library::meta_dir(), &inst)
}

#[tauri::command]
pub fn game_cancel() -> bool {
    with_state(|s| s.control.as_ref().map(|c| c.cancel()).unwrap_or(false))
}

#[tauri::command]
pub fn game_open_folder(app: AppHandle) -> String {
    let dir = library::game_dir();
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

// 화면에서 "게임 시작"을 요청하면 바로 돌려주고(진행 상황은 로그로), 뒤에서 시작 과정을 돌린다.
// world: 켜자마자 들어갈 월드 폴더 이름 (지금 고른 인스턴스의 saves에 실제로 있을 때만 쓴다)
// mode는 정해진 셋('play' 게임 실행, 'update' 업데이트만, 'verify' 무결성 검사) 중 하나로만 받는다.
#[tauri::command]
pub fn game_start(app: AppHandle, mode: String, world: Option<String>) {
    let log = {
        let app = app.clone();
        move |t: &str| logbus::log(&app, t)
    };
    let flags = app.state::<Flags>();
    if flags.restoring.load(Ordering::SeqCst) {
        log("월드를 복원하는 중이라 지금은 시작할 수 없어요. 끝난 뒤 다시 눌러 주세요.");
        let _ = app.emit("game:state", "idle");
        return;
    }
    if flags.library_moving.load(Ordering::SeqCst) {
        log("게임 폴더를 옮기는 중이라 지금은 시작할 수 없어요. 끝난 뒤 다시 눌러 주세요.");
        let _ = app.emit("game:state", "idle");
        return;
    }
    let mode = match mode.as_str() {
        "update" | "verify" => mode,
        _ => "play".to_string(),
    };
    let active = instance::active();
    if active.id.is_empty() {
        log("켤 인스턴스가 없어요. 먼저 인스턴스를 만들어 주세요.");
        publish(&app);
        return;
    }
    let multi = settings::load()["multiGame"] != false;
    // 받기·준비는 한 번에 하나. 같은 인스턴스는 두 번 켜지 않는다 (같은 폴더를 두 게임이 쓰면 월드·설정이 깨진다).
    let refused = with_state(|s| {
        if s.prep {
            Some("다른 것을 받거나 준비하는 중이에요. 끝난 뒤 다시 눌러 주세요.")
        } else if s.games.contains_key(&active.id) {
            Some("이 인스턴스는 이미 켜져 있어요.")
        } else if !s.games.is_empty() && (!multi || mode != "play") {
            Some(if multi { "다른 게임이 켜져 있어서 받기·검사는 끝난 뒤에 할 수 있어요." } else { "다른 게임이 켜져 있어요. 설정 › 게임에서 '게임 여러 개 같이 켜기'를 켜면 같이 켤 수 있어요." })
        } else {
            None
        }
    });
    if let Some(why) = refused {
        log(&format!("알림: {why}")); // "알림: "으로 시작하면 화면이 토스트로도 보인다
        publish(&app);
        return;
    }
    let control = Arc::new(RunControl::default());
    with_state(|s| {
        s.prep = true;
        s.prep_id = Some(active.id.clone());
        s.control = Some(control.clone());
    });
    publish(&app);
    let guard_app = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let log = {
            let app = app.clone();
            move |t: &str| logbus::log(&app, t)
        };
        match start(&app, &mode, world, &control, &log).await {
            Ok(Some(l)) => {
                // 준비가 끝나고 게임 프로세스가 떴다: 준비 칸을 비우고 켜진 게임 목록에 넣는다
                with_state(|s| {
                    s.prep = false;
                    s.prep_id = None;
                    s.control = None;
                    s.games.insert(l.id.clone(), GameRun { name: l.name.clone(), started: l.started, max_mb: l.max_mb, server: l.server.clone() });
                });
                publish(&app);
                watch_game(app.clone(), l);
            }
            Ok(None) => end_prep(&app),
            Err(e) => {
                if control.cancelled() {
                    log("받기를 취소했어요.");
                } else {
                    log(&format!("오류: {e}"));
                    crash_log::write(&app, "game-start", &e);
                }
                end_prep(&app);
            }
        }
    });
    // 시작 작업이 도중에 비정상 종료(panic)하면 '게임 중' 상태가 영원히 남아 런처를 못 끄므로, 여기서 상태를 풀어 준다.
    tauri::async_runtime::spawn(async move {
        if task.await.is_err() {
            crash_log::write(&guard_app, "game-start-panic", "게임 시작 작업이 비정상 종료했어요.");
            logbus::log(&guard_app, "오류: 시작 작업이 예상치 못하게 멈췄어요. 문제 보고를 보내 주세요.");
            end_prep(&guard_app);
        }
    });
}

// 인스턴스의 게임을 받는다: 마인크래프트 본체 → 필요한 Java → 모드 로더. 이미 깔려 있으면 건너뛴다 (verify면 파일을 다시 확인한다).
// 게임을 켤 때(start)와 모드팩을 받을 때(packs) 같이 쓴다. 로그인은 필요 없다. 돌려주는 값: (쓸 Java, 실행할 버전 이름)
pub async fn install_game(
    inst: &mut instance::Instance,
    verify: bool,
    java: &settings::JavaPrefs,
    control: &Arc<RunControl>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(java::JavaChoice, String), String> {
    let meta = library::meta_dir();
    std::fs::create_dir_all(&meta).map_err(|e| e.to_string())?;
    let installed = !verify && install::is_installed(&meta, inst);

    // 이 버전에 필요한 Java는 버전 정보에 적혀 있다 (버전 정보가 없으면 먼저 받는다).
    let version = install::ensure_version_json(&meta, &inst.mc_version, verify, &control.token(), log).await?;
    control.check()?;
    let (component, need) = install::java_requirement(&version);
    let choice = java::ensure_java(java.for_need(need).as_deref(), &component, need, verify, control.token(), log).await?;
    control.check()?;
    log(&format!("Java {} 확인{}", choice.major, if choice.bundled { " (런처 전용 Java)" } else { " (직접 고른 Java 또는 컴퓨터의 Java)" }));
    if !java::java_ok(need, choice.major) {
        return Err(format!("이 버전에는 Java {need}이(가) 필요해요. (현재 Java {})", choice.major));
    }

    let fid = if installed {
        let id = inst.version_id.clone().unwrap_or_else(|| inst.mc_version.clone());
        log(&format!("게임과 모드 로더가 이미 설치되어 있어요. 설치 확인은 건너뛰어요. ({id})"));
        id
    } else {
        log(&format!("단계: {}", install::STAGE_GAME));
        system::ensure_free_space(&meta, GAME_INSTALL_BYTES)?;
        install::install_vanilla(&meta, &inst.mc_version, &version, verify, control.token(), log).await?;
        control.check()?;
        let id = install::install_loader(&meta, inst, &choice.java, verify, control.token(), log).await?;
        inst.version_id = Some(id.clone());
        instance::write(inst)?;
        id
    };
    Ok((choice, fid))
}

// 게임 시작: 로그인 확인 → 본체 받기 → Java 확인 → 모드 로더 설치 → (기본 인스턴스면) 모드 맞추기 → 실행.
// 켜진 게임 프로세스와 지켜볼 때 필요한 것
struct Launched {
    child: tokio::process::Child,
    token: String,
    started: SystemTime,
    post: Option<PostExit>,
    id: String,
    name: String,
    max_mb: i64,
    server: Option<String>,
    tag: bool, // 다른 게임이 같이 켜져 있어 게임 로그 줄에 인스턴스 이름을 붙인다
}

async fn start(app: &AppHandle, mode: &str, world: Option<String>, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync)) -> Result<Option<Launched>, String> {
    let mut inst = instance::active();
    let s = instance::effective_settings(&settings::load(), &inst.settings); // 인스턴스만의 설정이 있으면 그것이 먼저
    let managed = inst.managed.as_deref() == Some(instance::MANAGED_RPG);
    with_state(|s| s.last_instance = Some(inst.id.clone()));
    log(&format!("인스턴스: {} (마인크래프트 {}{})", inst.name, inst.mc_version, if inst.loader == "vanilla" { String::new() } else { format!(" · {} {}", inst.loader, inst.loader_version) }));

    let verify = mode == "verify";
    let update_only = mode == "update" || verify;
    if verify {
        log("게임 파일을 검사해요. 게임·모드 로더·모드 파일을 확인하고 깨진 파일은 다시 받아요. 게임은 켜지 않아요.");
    } else if update_only {
        log("업데이트만 해요. 다 받아도 게임은 켜지 않아요.");
    }
    // 게임을 켤 때만 로그인을 확인한다. 오프라인 실행은 하지 않는다.
    // 로그인 확인(인터넷 요청)과 게임·Java 확인은 서로 기다릴 필요가 없어서 동시에 한다.
    // 로그인이 실패하면 받던 것을 바로 멈추고 안내한다 (큰 파일을 받기 전에 알리던 것과 같다).
    // (개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_OFFLINE=이름 이면 시험용 임시 계정으로 실행 명령을 확인한다. 배포판에는 이 코드가 없다.)
    let login = async {
        if update_only {
            return Ok::<Option<crate::account::auth::McSession>, String>(None);
        }
        #[cfg(debug_assertions)]
        let session = match std::env::var("MYLAUNCHER_TEST_OFFLINE") {
            Ok(name) => Some(crate::account::auth::McSession { name, id: "00000000000040008000000000000001".into(), access_token: "0".into(), xuid: "0".into() }),
            Err(_) => crate::account::auth::get_session().await?,
        };
        #[cfg(not(debug_assertions))]
        let session = crate::account::auth::get_session().await?;
        control.check()?;
        let session = session.ok_or("로그인이 필요해요. Microsoft 계정으로 로그인한 뒤 다시 시작해 주세요.")?;
        log(&format!("정품 계정으로 실행: {}", session.name));
        Ok(Some(session))
    };

    let meta = library::meta_dir();
    let game = instance::dir_of(&inst.id);
    std::fs::create_dir_all(&game).map_err(|e| e.to_string())?;
    log(&format!("게임 폴더: {}", game.display()));
    // 마인크래프트 본체·모드 로더·Java: 이미 깔려 있으면 건너뛴다 (모드팩을 받을 때도 같은 함수로 미리 받아 둔다)
    let java_prefs = settings::JavaPrefs::new(&settings::load(), inst.settings.java_path.clone());
    let (account, (choice, fid)) = tokio::try_join!(login, install_game(&mut inst, verify, &java_prefs, control, log))?;

    if managed {
        log("단계: 모드 확인 중");
        crate::mods::sync::sync_for_start(app, &game, log, verify, s["backupWorlds"] == true, s["previewChannel"] == true, control.token()).await?;
        control.check()?;
    }

    if update_only {
        log(if verify { "무결성 검사 완료. 게임은 켜지 않았어요." } else { "업데이트 완료. 게임은 켜지 않았어요." });
        with_state(|st| st.control = None);
        return Ok(None);
    }
    log("다 받았어요. 게임을 켜요.");
    ensure_default_options(&game, &s, log);
    // 새로 만든 인스턴스는 처음 한 번만 감도·FOV 등을 넣고 표시를 지운다 (그다음부터 게임 안에서 바꾼 값을 건드리지 않는다)
    if inst.first_options {
        apply_first_options(&game, &s, log);
        inst.first_options = false;
        if let Some(mut saved) = instance::read(&inst.id) {
            saved.first_options = false;
            let _ = instance::write(&saved);
        }
    }
    if s["syncGameLanguage"] == true {
        sync_language(&game, LAUNCHER_LANG, log);
    }
    // 런처 게임 설정(키 배치·감도 등)을 맞춘다 (인스턴스 설정에서 끌 수 있다)
    if s["gameOptionsSync"] != false {
        game_options::apply(&game, &inst.mc_version, log);
    }
    let account = account.unwrap();
    let mut extra = settings::parse_jvm_args(s["jvmArgs"].as_str().unwrap_or(""));
    extra.retain(|a| !launch::UTF8_JVM_ARGS.contains(&a.as_str()));
    // 메모리 그래프용 GC 로그 (Java 9 이상, 사용자가 직접 정하지 않았을 때만. game/metrics.rs)
    // logs 폴더가 없으면 Java가 켜지지 않으니 먼저 만들고, 못 만들면 인자를 넣지 않는다
    let gc_log = metrics::gc_log_arg(choice.major, &extra).filter(|_| metrics::prepare_gc_log_dir(&game)).map(|a| extra.push(a)).is_some();
    let (min_mem, max_mem) = (s["minRam"].as_i64().unwrap_or(1024), s["maxRam"].as_i64().unwrap_or(4096));
    let server = crate::update::config::server_address();
    instance::mark_played(&inst.id);
    // 화면에서 온 월드 이름은 믿지 않는다: 안전한 이름이고 이 인스턴스의 saves에 있을 때만
    let world = world.filter(|w| backup::is_safe_world_name(w) && game.join("saves").join(w).join("level.dat").is_file());
    // 내 서버 화면의 [접속하기]가 걸어 둔 주소가 있으면 그것이 먼저 (한 번만)
    let join = autoconnect::take_join();
    let world = if join.is_some() { None } else { world };
    let want_addr = if join.is_some() {
        join
    } else if world.is_some() {
        None
    } else if managed {
        (s["autoConnect"] == true).then(|| format!("{}:{}", server.0, server.1))
    } else {
        inst.settings.auto_connect.clone()
    };
    let auto_address: Option<String> = match want_addr {
        Some(addr) => {
            let (address, note) = autoconnect::resolve(&addr, s["autoConnectOnlyOnline"] != false, |h, p| async move { crate::home::server::check(&h, p).await }).await;
            if let Some(n) = note {
                log(&n);
            }
            address
        }
        None => None,
    };
    let input = launch::LaunchInput {
        meta: &meta,
        game: &game,
        version_id: &fid,
        name: &account.name,
        uuid: &account.id,
        access_token: &account.access_token,
        xuid: &account.xuid,
        min_mem,
        max_mem,
        extra_jvm: extra,
        width: s["width"].as_i64().unwrap_or(854),
        height: s["height"].as_i64().unwrap_or(480),
        fullscreen: s["fullScreen"] == true,
        // 서버 인스턴스는 설정의 "자동 접속"과 서버 주소, 그 밖의 인스턴스는 인스턴스 설정에 적은 서버 주소
        quick_play_multiplayer: auto_address.clone(),
        quick_play_singleplayer: world,
    };
    let args = launch::build_args(&input)?;
    // 시작 전 명령 (직접 적은 것만). 실패하거나 30초가 넘어도 게임은 그대로 켠다.
    let hooks = hooks::from_settings(&s);
    let mut ctx_env = hooks::context_env(&inst.name, &game, &inst.mc_version);
    if !hooks.pre.is_empty() {
        log("시작 전 명령을 실행해요.");
        match system::blocking(|| hooks::run_command(&hooks.pre, &game, &ctx_env, hooks::PRE_TIMEOUT)) {
            Ok(()) => log("시작 전 명령을 마쳤어요."),
            Err(e) => log(&format!("알림: 시작 전 명령이 잘 끝나지 않았어요 ({e}). 게임은 그대로 켜요.")),
        }
        control.check()?;
    }
    // 여기부터는 취소할 수 없다 (게임 프로세스를 만드는 중이다).
    control.mark_launched();
    with_state(|st| st.control = None);
    let started = SystemTime::now();
    // 다른 게임이 켜져 있으면 런처를 닫지 않는다 (닫으면 그 게임을 지켜볼 수 없다)
    let others = with_state(|st| st.games.len());
    let close_on_launch = s["closeOnLaunch"] == true && others == 0;
    if s["closeOnLaunch"] == true && others > 0 {
        log("다른 게임이 켜져 있어서 런처를 닫지 않아요.");
    }
    if !hooks.wrapper.is_empty() {
        log(&format!("Java 앞에 붙일 명령을 써요: {}", hooks.wrapper[0]));
    }
    if !hooks.env.is_empty() {
        log(&format!("환경 변수 {}개를 게임에 줘요.", hooks.env.len()));
    }
    // 노트북 외장 그래픽 (설정이 꺼져 있으면 예전에 적은 것을 지운다)
    if let Some(m) = system::blocking(|| gpu::before_launch(&choice.java, s["gpuHighPerf"] == true)) {
        log(&m);
    }
    let child = launch::spawn(&choice.java, &game, &args, close_on_launch, &hooks.wrapper, &hooks.env)
        .map_err(|e| if hooks.wrapper.is_empty() { e } else { format!("{e} (Java 앞에 붙일 명령을 확인해 주세요)") })?;
    log(&format!("게임 프로세스 시작 (PID {}) · 메모리 {min_mem}~{max_mem}MB", child.id().unwrap_or(0)));
    if !close_on_launch {
        // Java 앞에 다른 명령을 붙였으면 그 프로세스는 Java가 아니라 메모리를 재지 않는다 (GC 로그는 읽는다)
        metrics::start(app, child.id().filter(|_| hooks.wrapper.is_empty()), max_mem.max(0) as u64, &game, gc_log, &inst.id);
    }
    if close_on_launch {
        // 런처가 닫혀도 게임이 계속 실행되게 떨어진 프로세스로 띄웠다. 런처를 끈다.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            app.state::<Flags>().quitting.store(true, Ordering::SeqCst);
            app.exit(0);
        });
        return Ok(None);
    }
    // 게임이 켜졌다: 설정에서 켠 경우 런처를 트레이로 숨긴다 (게임이 모두 끝나면 다시 띄운다)
    if others > 0 {
        // 이미 첫 게임 때 숨기거나 내렸다
    } else if s["hideToTray"] == true {
        app.state::<crate::core::tray::TrayHider>().game_started(app);
    } else if s["minimizeOnLaunch"] == true {
        // 런처 창을 작업 표시줄로 내린다 (게임이 끝나면 on_exit가 다시 올린다)
        for w in app.webview_windows().into_values() {
            if w.minimize().is_ok() {
                MINIMIZED_BY_GAME.store(true, Ordering::SeqCst);
            }
        }
    }
    // 끝난 뒤 명령은 게임이 꺼질 때 (런처가 이미 닫혔다면 실행되지 않는다)
    ctx_env.push(("MYLAUNCHER_EXIT_CODE".into(), String::new()));
    let post = (!hooks.post.is_empty()).then(|| PostExit { cmd: hooks.post.clone(), dir: game.clone(), env: ctx_env });
    Ok(Some(Launched { child, token: account.access_token, started, post, id: inst.id.clone(), name: inst.name.clone(), max_mb: max_mem, server: auto_address, tag: others > 0 }))
}

// 게임이 끝난 뒤에 실행할 명령과 그 재료
struct PostExit {
    cmd: String,
    dir: PathBuf,
    env: Vec<(String, String)>,
}

// "게임을 켠 뒤 런처 최소화"로 창을 내려 뒀다 (게임이 끝나면 다시 올린다)
static MINIMIZED_BY_GAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// 게임이 끝난 뒤 명령을 뒤에서 실행한다 (제한 5분). 실패해도 기록만 한다.
fn run_post_exit(app: &AppHandle, post: PostExit, code: Option<i32>) {
    let mut env = post.env;
    if let Some(e) = env.iter_mut().find(|(k, _)| k == "MYLAUNCHER_EXIT_CODE") {
        e.1 = code.map(|c| c.to_string()).unwrap_or_default();
    }
    let app = app.clone();
    std::thread::spawn(move || match hooks::run_command(&post.cmd, &post.dir, &env, hooks::POST_TIMEOUT) {
        Ok(()) => logbus::log(&app, "끝난 뒤 명령을 마쳤어요."),
        Err(e) => logbus::log(&app, format!("알림: 끝난 뒤 명령이 잘 끝나지 않았어요 ({e}).")),
    });
}

// 게임 프로세스를 지켜본다: 게임이 내보내는 글자를 로그로 보여 주고(토큰은 가림), 끝나면 비정상 종료인지 본다.
fn watch_game(app: AppHandle, l: Launched) {
    let Launched { mut child, token, started, post, id, name, tag, .. } = l;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    // 게임 두 개가 같이 켜져 있으면 줄 앞에 인스턴스 이름을 붙여 섞여도 알아볼 수 있게 한다
    let prefix = if tag { format!("[게임] [{name}] ") } else { "[게임] ".to_string() };
    // 먼저 켜진 게임도 다음 게임이 켜진 뒤에는 이름을 붙이게, 줄마다 다른 게임이 켜져 있는지 본다
    let own = id.clone();
    let pump = move |app: AppHandle, token: String, stream: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>| {
        let (prefix, own, name) = (prefix.clone(), own.clone(), name.clone());
        async move {
        let Some(s) = stream else { return };
        let mut reader = tokio::io::BufReader::new(s);
        let mut buf = vec![];
        // 게임은 켜지는 동안 로그를 1초에 수백 줄씩 낸다. 한 줄마다 화면에 보내면 런처가 CPU를 많이 써서,
        // 0.1초 동안(또는 200줄까지) 모았다가 한 번에 보낸다. 줄이 끊기면 0.1초 뒤에 남은 것을 보낸다.
        const FLUSH_AFTER: Duration = Duration::from_millis(100);
        const FLUSH_LINES: usize = 200;
        let mut batch: Vec<String> = vec![];
        let mut first_at = std::time::Instant::now();
        loop {
            let wait = if batch.is_empty() { Duration::from_secs(3600) } else { FLUSH_AFTER.saturating_sub(first_at.elapsed()) };
            // read_until은 도중에 멈춰도 읽은 바이트를 buf에 남겨 두므로, 시간이 다 되어 멈춰도 줄이 잘리지 않는다
            match tokio::time::timeout(wait, reader.read_until(b'\n', &mut buf)).await {
                Err(_) => logbus::log_many(&app, std::mem::take(&mut batch)),
                Ok(Ok(0)) | Ok(Err(_)) => break,
                Ok(Ok(_)) => {
                    let line = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                    buf.clear();
                    if !line.is_empty() {
                        crate::mods::e4mc::watch_line(&app, &own, &name, &line); // 친구와 같이 하기: e4mc 주소 찾기
                        if batch.is_empty() {
                            first_at = std::time::Instant::now();
                        }
                        let multi = with_state(|s| s.games.keys().any(|k| *k != own));
                        let head = if multi { format!("[게임] [{name}] ") } else { prefix.clone() };
                        batch.push(format!("{head}{}", launch::hide_token(&line, &token)));
                    }
                    if batch.len() >= FLUSH_LINES || (!batch.is_empty() && first_at.elapsed() >= FLUSH_AFTER) {
                        logbus::log_many(&app, std::mem::take(&mut batch));
                    }
                }
            }
        }
        logbus::log_many(&app, batch);
        }
    };
    let t1 = tauri::async_runtime::spawn(pump(app.clone(), token.clone(), stdout.map(|s| Box::new(s) as _)));
    let t2 = tauri::async_runtime::spawn(pump(app.clone(), token, stderr.map(|s| Box::new(s) as _)));
    tauri::async_runtime::spawn(async move {
        let code = match child.wait().await {
            Ok(s) => s.code(),
            Err(e) => {
                logbus::log(&app, format!("오류: 게임을 실행하지 못했어요. ({e})"));
                None
            }
        };
        let _ = t1.await;
        let _ = t2.await;
        let others = with_state(|s| {
            s.games.remove(&id);
            s.games.len()
        });
        let who = if others > 0 || tag { format!(" ({})", instance::read(&id).map(|i| i.name).unwrap_or_default()) } else { String::new() };
        logbus::log(&app, format!("게임이 꺼졌어요{who}. (종료 코드 {})", code.map(|c| c.to_string()).unwrap_or("null".into())));
        publish(&app);
        if let Some(post) = post {
            run_post_exit(&app, post, code);
        }
        on_exit(&app, &id, code, started, others == 0);
    });
}

// last: 켜진 게임이 더 없다 (숨긴 창은 마지막 게임이 꺼질 때 다시 띄운다)
fn on_exit(app: &AppHandle, id: &str, code: Option<i32>, started: SystemTime, last: bool) {
    if last {
        app.state::<crate::core::tray::TrayHider>().game_ended(app); // 숨겨 둔 창을 다시 띄운다 (튕김 안내 창도 보이게)
        if MINIMIZED_BY_GAME.swap(false, Ordering::SeqCst) {
            for w in app.webview_windows().into_values() {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }
    }
    // 튕김 안내·문제 보고는 방금 꺼진 게임 기준
    with_state(|s| s.last_instance = Some(id.to_string()));
    let id = id.to_string();
    instance::add_play_time(&id, started.elapsed().map(|d| d.as_secs()).unwrap_or(0));
    // 튕기는 모드 찾기(S) 중이면 모드 절반이 꺼진 판이라 로딩 시간·튕김 묶음·고친 방법에 넣지 않는다
    let bisecting = crate::mods::bisect::active(&id);
    if !bisecting {
        let id = id.clone();
        std::thread::spawn(move || startup_time::record(&id)); // 로딩 시간 기록 (P)
    }
    let game = instance::dir_of(&id);
    // 게임 안에서 맞춰 둔 키·감도를 바꿨으면 화면이 런처 설정에도 저장할지 묻는다
    if let Some(inst) = instance::read(&id) {
        let on = instance::effective_settings(&settings::load(), &inst.settings)["gameOptionsSync"] != false;
        let n = if on { game_options::changed_in_game(&game, &inst.mc_version) } else { 0 };
        if n > 0 {
            let _ = app.emit("game:options-changed", json!({ "id": id, "name": inst.name, "count": n }));
        }
    }
    let crash = report::find_crash_files(&game, started);
    with_state(|s| s.last_exit = Some((code, system::now_ko())));
    if bisecting {
        let crashed = report::is_abnormal_exit(code, &crash);
        let cause = if crashed {
            let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
            let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
            let gl = report::read_tail(&game.join("logs").join("latest.log"), report::GAME_LOG_BYTES);
            crash_groups::cause_of(cr.as_deref(), jv.as_deref(), gl.as_deref(), code)
        } else {
            Default::default()
        };
        if crashed {
            with_state(|s| s.last_crash = Some((crash.clone(), game.join("logs").join("latest.log"))));
        }
        if crate::mods::bisect::on_exit(app, &id, crashed, &cause.fp, &cause.title) {
            if !last {
                for w in app.webview_windows().into_values() {
                    let _ = w.show();
                    let _ = w.unminimize();
                }
            }
            return;
        }
    }
    if !report::is_abnormal_exit(code, &crash) {
        // 전에 튕긴 인스턴스가 1분 넘게 잘 돌았으면 그 사이 바꾼 것을 "고친 방법"으로 (O)
        if started.elapsed().is_ok_and(|d| d.as_secs() >= 60) {
            let id = id.clone();
            std::thread::spawn(move || crash_groups::on_good_exit(&id));
        }
        return;
    }
    with_state(|s| s.last_crash = Some((crash.clone(), game.join("logs").join("latest.log"))));
    if !last {
        // 다른 게임이 아직 켜져 있어 창이 숨어 있을 수 있다: 튕김 안내가 보이게 창을 띄운다
        for w in app.webview_windows().into_values() {
            let _ = w.show();
            let _ = w.unminimize();
        }
    }
    // 친구가 버튼을 누르지 않고 창을 닫아도 남도록 문제 보고 파일을 바로 저장해 둔다.
    let file = write_problem_report(app);
    with_state(|s| s.last_report = file.clone());
    // 같은 원인으로 튕긴 적이 있는지 (O)
    let group = {
        let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
        let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
        let gl = report::read_tail(&game.join("logs").join("latest.log"), report::GAME_LOG_BYTES);
        let name = instance::read(&id).map(|i| i.name).unwrap_or_default();
        crash_groups::on_crash(&id, &name, cr.as_deref(), jv.as_deref(), gl.as_deref(), code)
    };
    let _ = app.emit(
        "game:crashed",
        json!({
            "code": code,
            "crashReport": crash.crash_report.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()),
            "reportSaved": file.is_some(),
            "causes": crash_causes(),
            "server": last_instance().managed.is_some(),
            "id": id,
            "group": group,
        }),
    );
}

fn crash_causes() -> Vec<Value> {
    let Some((crash, game_log)) = with_state(|s| s.last_crash.clone()) else { return vec![] };
    let s = instance::effective_settings(&settings::load(), &last_instance().settings); // 튕긴 인스턴스에 실제로 쓰인 메모리
    let cr = crash.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
    let jv = crash.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES));
    let gl = report::read_tail(&game_log, report::GAME_LOG_BYTES);
    report::diagnose(&report::CrashInfo {
        crash_report: cr.as_deref(),
        jvm_crash: jv.as_deref(),
        game_log: gl.as_deref(),
        max_ram: s["maxRam"].as_i64().unwrap_or(0),
        total_ram: settings::total_ram(),
    })
}

fn home_dir() -> Option<String> {
    std::env::var("USERPROFILE").ok()
}

// 문제 보고 파일을 만들어 데이터 폴더\reports에 저장한다. 실패하면 기록만 하고 None.
pub fn write_problem_report(app: &AppHandle) -> Option<PathBuf> {
    let inst = last_instance(); // 마지막으로 게임을 시작한 인스턴스
    let game = instance::dir_of(&inst.id);
    let s = instance::effective_settings(&settings::load(), &inst.settings);
    let mut mods: Vec<String> =
        std::fs::read_dir(game.join("mods")).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar")).collect()).unwrap_or_default();
    mods.sort();
    let (crash, last_exit) = with_state(|st| (st.last_crash.clone(), st.last_exit.clone()));
    let crash_files = crash.as_ref().map(|c| c.0.clone()).unwrap_or_default();
    let info = report::ReportInfo {
        created_at: system::now_ko(),
        launcher_version: paths::app_version().into(),
        minecraft: inst.mc_version.clone(),
        forge: settings_cmd::loader_text(&inst),
        os: system::os_text(),
        total_ram: settings::total_ram(),
        max_ram: s["maxRam"].as_i64().unwrap_or(0),
        instance: inst.name.clone(),
        modpack_version: if inst.managed.is_some() {
            crate::mods::state::read_state_version(&game)
        } else {
            inst.source.as_ref().filter(|s| s.provider != "file").map(|s| format!("{} {} ({})", s.title, s.version_name, s.provider))
        },
        last_exit,
        causes: if crash.is_some() { crash_causes() } else { vec![] },
        net_check: crate::home::net::last_report_lines(),
        mod_files: mods,
        launcher_lines: app.state::<logbus::LogMemory>().lines(),
        crash_report: crash_files.crash_report.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES)),
        crash_report_name: crash_files.crash_report.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()),
        jvm_crash: crash_files.jvm_crash.as_ref().and_then(|p| report::read_tail(p, report::CRASH_REPORT_BYTES)),
        game_log: report::read_tail(&game.join("logs").join("latest.log"), report::GAME_LOG_BYTES),
        launcher_errors: report::read_tail(&paths::user_data().join("logs").join("launcher.log"), report::LAUNCHER_ERROR_BYTES),
    };
    let text = report::build_report(&info, home_dir().as_deref());
    match report::save_report(&paths::user_data().join("reports"), &text) {
        Ok(f) => Some(f),
        Err(e) => {
            crash_log::write(app, "problem-report", &e);
            None
        }
    }
}

fn crash_file_to_show() -> Option<PathBuf> {
    with_state(|s| s.last_crash.as_ref().map(|(c, log)| c.crash_report.clone().unwrap_or_else(|| log.clone())))
}

#[tauri::command]
pub fn problem_open_crash(app: AppHandle) -> String {
    match crash_file_to_show() {
        Some(f) if f.exists() => system::open_path(&app, &f),
        _ => "열 수 있는 오류 보고서가 없어요.".into(),
    }
}

#[tauri::command]
pub fn problem_copy_crash(app: AppHandle) -> bool {
    let Some(text) = crash_file_to_show().and_then(|f| report::read_tail(&f, report::CRASH_REPORT_BYTES)) else { return false };
    system::copy_text(&app, &report::clean_report_text(&text, home_dir().as_deref()))
}

#[tauri::command]
pub async fn problem_report(app: AppHandle) -> Value {
    let Some(file) = write_problem_report(&app) else { return json!({ "ok": false, "error": "문제 보고 파일을 만들지 못했어요." }) };
    with_state(|s| s.last_report = Some(file.clone()));
    let _ = system::reveal(&app, &file);
    json!({ "ok": true, "fileName": file.file_name().map(|n| n.to_string_lossy().to_string()) })
}

#[tauri::command]
pub fn problem_show_report(app: AppHandle) -> String {
    match with_state(|s| s.last_report.clone()) {
        Some(f) if f.exists() => system::reveal(&app, &f).err().unwrap_or_default(),
        _ => "저장된 보고 파일이 없어요.".into(),
    }
}

// 로그 복사. 너무 길지 않을 때만(약 2MB) 클립보드에 넣는다.
#[tauri::command]
pub fn clipboard_copy(app: AppHandle, text: String) -> bool {
    if text.is_empty() || text.chars().count() > 2_000_000 {
        return false;
    }
    system::copy_text(&app, &text)
}

// ---- 월드 백업 창구 (설정 > 저장 위치의 월드 백업) ----
#[tauri::command]
pub fn backups_open_folder(app: AppHandle) -> String {
    let dir = library::game_dir().join(backup::BACKUP_DIR);
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

#[tauri::command]
pub fn backups_list() -> Vec<Value> {
    backup::list_backups(&library::game_dir())
}

// 월드 하나를 백업에서 복원한다. 게임 중·폴더 옮기는 중·이미 복원 중이면 하지 않는다.
#[tauri::command]
pub async fn backups_restore(app: AppHandle, backup: Value, world: Value) -> Value {
    let (Some(b), Some(w)) = (backup.as_str().map(String::from), world.as_str().map(String::from)) else {
        return json!({ "ok": false, "error": "요청이 올바르지 않아요." });
    };
    if is_running() {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이라 복원할 수 없어요. 끝난 뒤 다시 해 주세요." });
    }
    let flags = app.state::<Flags>();
    if flags.library_moving.load(Ordering::SeqCst) {
        return json!({ "ok": false, "error": "게임 폴더를 옮기는 중이라 복원할 수 없어요." });
    }
    if flags.restoring.swap(true, Ordering::SeqCst) {
        return json!({ "ok": false, "error": "이미 복원하는 중이에요." });
    }
    let a = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || backup::restore_world(&library::game_dir(), &b, &w, &|t| a.state::<logbus::LogMemory>().add(t))).await.unwrap_or_else(|e| Err(e.to_string()));
    flags.restoring.store(false, Ordering::SeqCst);
    match r {
        Ok(safety) => json!({ "ok": true, "safety": safety }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[cfg(test)]
mod sync_language_tests {
    use super::*;

    #[test]
    fn lang_line_is_replaced_added_or_left() {
        let d = std::env::temp_dir().join(format!("ml-lang-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("options.txt");
        assert!(!sync_language(&d, "ko_kr", &|_| {})); // 파일이 없으면 만들지 않는다
        assert!(!f.exists());
        std::fs::write(&f, "fov:70\nlang:en_us\nguiScale:2\n").unwrap();
        assert!(sync_language(&d, "ko_kr", &|_| {}));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "fov:70\nlang:ko_kr\nguiScale:2\n");
        assert!(!sync_language(&d, "ko_kr", &|_| {})); // 이미 같으면 그대로
        std::fs::write(&f, "fov:70\n").unwrap();
        assert!(sync_language(&d, "ko_kr", &|_| {}));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "fov:70\nlang:ko_kr\n");
        let _ = std::fs::remove_dir_all(&d);
    }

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

#[cfg(test)]
mod first_options_tests {
    use super::*;

    #[test]
    fn default_values_write_nothing() {
        // 아무것도 안 바꿨으면(게임 기본값) 모드팩 값을 덮지 않는다
        assert!(first_option_lines(&json!({})).is_empty());
        assert!(first_option_lines(&json!({ "optMouseSens": 100, "optFov": 70, "optGuiScale": 0, "optInvertMouse": false })).is_empty());
    }

    #[test]
    fn values_become_options_txt_lines() {
        let lines = first_option_lines(&json!({ "optMouseSens": 150, "optInvertMouse": true, "optFov": 90, "optGuiScale": 3 }));
        let got: Vec<(&str, &str)> = lines.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(got, vec![("mouseSensitivity", "0.75"), ("invertYMouse", "true"), ("fov", "0.5"), ("guiScale", "3")]);
        // 범위 밖은 끝값으로
        let lines = first_option_lines(&json!({ "optFov": 200, "optMouseSens": -5 }));
        assert_eq!(lines, vec![("mouseSensitivity".to_string(), "0".to_string()), ("fov".to_string(), "1".to_string())]);
    }

    #[test]
    fn apply_keeps_other_lines() {
        let d = std::env::temp_dir().join(format!("mlw-firstopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("options.txt"), "version:3465\r\nfov:0.25\r\nkey_key.jump:key.keyboard.space\r\n").unwrap();
        let n = apply_first_options(&d, &json!({ "optFov": 90, "optGuiScale": 2 }), &|_| {});
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(d.join("options.txt")).unwrap(), "version:3465\r\nfov:0.5\r\nkey_key.jump:key.keyboard.space\r\nguiScale:2\r\n");
        let _ = std::fs::remove_dir_all(&d);
    }
}
