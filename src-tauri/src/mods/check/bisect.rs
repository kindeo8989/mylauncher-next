// 튕기는 모드 자동으로 찾기 (S): 모드를 절반씩 꺼 가며 게임을 여러 번 켜서 문제를 일으키는 모드 하나를 찾는다.
//  - 후보(suspects) = 시작할 때 켜져 있던 모드. 판마다 후보 절반쯤을 끄고(D) 켠다.
//    문제가 그대로 나면 범인은 켜 둔 후보에, 안 나면 꺼 둔 후보에 있다. 후보가 1개가 되면 그 모드를 끄고 마지막 확인 판을 한다
//    (그래도 튕기면 모드 때문이 아니라고 알린다).
//  - 끈 모드를 꼭 필요로 하는 모드(필수 의존, jar 안 jar 포함)도 같이 끈다. 아니면 "모드가 빠졌다"는 다른 이유로 튕긴다.
//  - 이미 범인이 아닌 것으로 밝혀진 모드는 켜 둔다 (두 모드가 같이 있어야 나는 문제도 한쪽은 찾게).
//  - 문제 판단: 시작할 때 받은 튕김 지문(crash_groups)과 같은 이유로 튕기면 "문제 있음", 다른 이유로 튕기면 "문제 없음"으로 보고 기록에 남긴다.
//    튕기지 않고 꺼지면 사람에게 묻는다 (월드에 들어가야 나는 문제도 있어서).
//  - 진행 기록 <인스턴스>/.mylauncher-bisect.json. 런처가 꺼져도 이어서 하거나 되돌릴 수 있다.
//    파일은 이름 끝의 .disabled만 바꾸고, 끝나거나 그만두면 시작할 때 켜짐·꺼짐으로 되돌린다.
//  - 찾는 동안에는 그 인스턴스의 모드·팩 칸을 바꾸지 못한다 (server::content::blocked).
use crate::core::jsonfile;
use crate::game::instance;
use crate::mods::conflicts::JarInfo;
use crate::mods::list::{local_mod_name, rename_local_mod};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = ".mylauncher-bisect.json";
const MIN_SUSPECTS: usize = 2;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Round {
    pub off: usize,      // 이번 판에 꺼 둔 후보 수
    pub suspects: usize, // 판을 시작할 때 후보 수
    pub result: String,  // bad(문제 있음) | good(문제 없음) | other(다른 이유로 튕김)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub fp: Option<String>, // 원래 튕김 지문 (없으면 튕기기만 하면 문제 있음으로 본다)
    pub title: String,      // 원래 튕김 원인 줄
    pub started: String,
    pub original: Vec<String>,                   // 시작할 때 켜져 있던 jar (끝의 .disabled 없는 이름)
    pub requires: BTreeMap<String, Vec<String>>, // jar → 꼭 필요한 modId
    pub provides: BTreeMap<String, Vec<String>>, // jar → 주는 modId
    pub names: BTreeMap<String, String>,         // jar → 보여 줄 이름
    pub suspects: Vec<String>,
    pub off: Vec<String>, // 이번 판에 꺼 둔 jar (후보 아닌 것도 의존 때문에 들어갈 수 있다)
    pub phase: String,    // test(게임을 켜서 볼 차례) | ask(사람에게 물음) | done
    pub other: String,    // ask일 때: 다른 이유로 튕겼으면 그 원인 줄 (비면 정상 종료)
    pub rounds: Vec<Round>,
    pub culprit: Option<String>,
    pub verify: bool,  // 후보가 하나로 좁혀져, 그 모드를 끈 채로 마지막 확인을 하는 판
    pub not_mod: bool, // 확인에서 범인을 꺼도 그대로 튕김: 모드 때문이 아님
}

fn file_of(id: &str) -> PathBuf {
    instance::dir_of(id).join(FILE)
}

pub fn load(id: &str) -> Option<State> {
    if !instance::safe_id(id) {
        return None;
    }
    jsonfile::read_json(&file_of(id)).ok()
}

fn save(id: &str, s: &State) -> Result<(), String> {
    save_at(&instance::dir_of(id), s)
}

fn save_at(dir: &Path, s: &State) -> Result<(), String> {
    jsonfile::write_json(&dir.join(FILE), s, false).map_err(|_| "진행 기록을 저장하지 못했어요.".to_string())
}

// 찾는 중이면 모드 칸을 바꾸지 못하게 (server::content::blocked가 부른다)
pub fn active(id: &str) -> bool {
    instance::safe_id(id) && file_of(id).is_file()
}

// 같은 인스턴스에 명령이 겹치지 않게
static LOCK: Mutex<()> = Mutex::new(());

// ---- 나누기 (파일을 건드리지 않는 계산) ----

// D에서 시작해, D 때문에 꼭 필요한 modId를 하나도 못 받게 되는 모드를 계속 더한다.
// 시작할 때 켜진 모드 중 누구도 주지 않는 modId는 처음부터 없던 것이라 따지지 않는다.
pub fn closure(s: &State, start: &BTreeSet<String>) -> BTreeSet<String> {
    let mut d = start.clone();
    loop {
        let mut grew = false;
        for m in &s.original {
            if d.contains(m) {
                continue;
            }
            let needs = s.requires.get(m).map(Vec::as_slice).unwrap_or_default();
            let broken = needs.iter().any(|id| {
                let givers: Vec<&String> = s.original.iter().filter(|o| *o != m && s.provides.get(*o).is_some_and(|p| p.contains(id))).collect();
                !givers.is_empty() && givers.iter().all(|g| d.contains(*g))
            });
            if broken {
                d.insert(m.clone());
                grew = true;
            }
        }
        if !grew {
            return d;
        }
    }
}

// 이번 판에 끌 모드: 후보 중 절반쯤이 꺼지게, 같이 끌 모드가 적은 것부터 고른다. 나눌 수 없으면 None.
pub fn split(s: &State) -> Option<BTreeSet<String>> {
    let sus: BTreeSet<String> = s.suspects.iter().cloned().collect();
    if sus.len() < 2 {
        return None;
    }
    let half = sus.len() / 2;
    let hit = |d: &BTreeSet<String>| d.intersection(&sus).count();
    let mut order: Vec<(usize, &String)> = s.suspects.iter().map(|m| (hit(&closure(s, &BTreeSet::from([m.clone()]))), m)).collect();
    order.sort();
    let mut d: BTreeSet<String> = BTreeSet::new();
    for (_, m) in order {
        if d.contains(m) {
            continue;
        }
        let mut next = d.clone();
        next.insert(m.clone());
        let next = closure(s, &next);
        if hit(&next) >= sus.len() {
            continue; // 후보를 다 끄면 아무것도 알 수 없다
        }
        d = next;
        if hit(&d) >= half {
            break;
        }
    }
    (hit(&d) > 0).then_some(d)
}

// 한 판 결과를 받아 후보를 줄인다. 끝났으면 phase=done.
pub fn apply(s: &mut State, bad: bool, result: &str) {
    let off: BTreeSet<String> = s.off.iter().cloned().collect();
    s.rounds.push(Round { off: s.suspects.iter().filter(|m| off.contains(*m)).count(), suspects: s.suspects.len(), result: result.into() });
    if s.verify {
        // 마지막 확인: 범인을 끄고도 같은 문제가 나면 모드 때문이 아니다
        s.verify = false;
        s.off.clear();
        s.other.clear();
        if bad {
            s.not_mod = true;
            s.suspects.clear();
            s.culprit = None;
        } else {
            s.culprit = s.suspects.first().cloned();
        }
        s.phase = "done".into();
        return;
    }
    // 문제가 그대로 났으면 범인은 켜 둔 후보에, 안 났으면 꺼 둔 후보에
    s.suspects.retain(|m| off.contains(m) != bad);
    s.off.clear();
    s.other.clear();
    next_round(s);
}

fn next_round(s: &mut State) {
    if s.suspects.len() == 1 {
        // 범인 후보를 (필요로 하는 모드와 함께) 끄고 한 번 더 켜 본다. 그래도 튕기면 모드 때문이 아니다.
        let d = closure(s, &BTreeSet::from([s.suspects[0].clone()]));
        s.off = d.into_iter().collect();
        s.verify = true;
        s.phase = "test".into();
        return;
    }
    if s.suspects.is_empty() {
        s.phase = "done".into();
        return;
    }
    match split(s) {
        Some(d) => {
            s.off = d.into_iter().collect();
            s.phase = "test".into();
        }
        None => s.phase = "done".into(), // 서로 꼭 필요로 해서 더 나눌 수 없다 (후보 목록을 보여 준다)
    }
}

// 남은 판 수 어림 (지금 판 포함)
pub fn rounds_left(s: &State) -> u32 {
    if s.phase == "done" {
        return 0;
    }
    let n = s.suspects.len().max(1) as f64;
    n.log2().ceil().max(1.0) as u32
}

// ---- 파일 ----

// 시작할 때 켜짐·꺼짐에서 want_off만 끈 모양으로 맞춘다. 없어진 파일은 건너뛴다.
fn arrange(dir: &Path, s: &State, want_off: &BTreeSet<String>) -> Result<(), String> {
    let mods = dir.join("mods");
    for m in &s.original {
        let on = !want_off.contains(m);
        let (now, want) = if mods.join(m).is_file() { (m.clone(), on) } else { (format!("{m}.disabled"), on) };
        if !mods.join(&now).is_file() {
            continue;
        }
        let is_on = !now.ends_with(".disabled");
        if is_on != want {
            rename_local_mod(dir, &now, want).map_err(|e| format!("{e} ({m})"))?;
        }
    }
    Ok(())
}

fn view(id: &str, s: &State) -> Value {
    let name = |m: &String| s.names.get(m).cloned().unwrap_or_else(|| m.trim_end_matches(".jar").to_string());
    let off_suspects = s.suspects.iter().filter(|m| s.off.contains(m)).count();
    json!({
        "id": id,
        "instance": instance::read(id).map(|i| i.name).unwrap_or_default(),
        "phase": s.phase,
        "title": s.title,
        "byCrash": s.fp.is_some(),
        "total": s.original.len(),
        "suspects": s.suspects.len(),
        "offSuspects": off_suspects,
        "off": s.off.len(),
        "round": s.rounds.len() + 1,
        "left": rounds_left(s),
        "other": s.other,
        "otherRounds": s.rounds.iter().filter(|r| r.result == "other").count(),
        "culprit": s.culprit.as_ref().map(|m| json!({ "file": m, "name": name(m) })),
        "verifying": s.verify,
        "notMod": s.not_mod,
        // 끝났는데 하나로 못 좁혔으면 남은 후보 (최대 20)
        "candidates": if s.phase == "done" && s.culprit.is_none() { s.suspects.iter().take(20).map(|m| json!({ "file": m, "name": name(m) })).collect::<Vec<_>>() } else { vec![] },
        // 범인을 끄면 같이 꺼야 하는 모드 (그 모드를 꼭 필요로 하는 것)
        "dependents": s.culprit.as_ref().map(|c| closure(s, &BTreeSet::from([c.clone()])).into_iter().filter(|m| m != c).map(|m| name(&m)).collect::<Vec<_>>()).unwrap_or_default(),
    })
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn ok_view(id: &str, s: &State) -> Value {
    json!({ "ok": true, "state": view(id, s) })
}

fn check_editable(id: &str) -> Result<(), String> {
    if crate::game::is_busy(id) {
        return Err("게임이 켜져 있거나 받는 중이에요. 끝난 뒤에 해 주세요.".into());
    }
    Ok(())
}

// 시작: 지금 켜진 모드 목록과 의존을 읽어 첫 판을 준비한다
fn start_blocking(id: &str, fp: Option<String>, title: String) -> Result<State, String> {
    let _g = LOCK.lock().unwrap();
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if inst.managed.is_some() {
        return Err("서버 모드는 서버 목록이 정해서 여기서 찾을 수 없어요.".into());
    }
    if active(id) {
        return Err("이미 찾는 중이에요.".into());
    }
    check_editable(id)?;
    if let Some(why) = crate::game::server::content::blocked(id) {
        return Err(why);
    }
    let jars: BTreeMap<String, JarInfo> = crate::mods::conflicts::jar_infos(id)?;
    let dir = instance::dir_of(id);
    let names: BTreeMap<String, String> = crate::mods::compare::mod_entries(id, &dir.join("mods")).into_iter().filter(|e| e.enabled).map(|e| (e.file.clone(), e.name)).collect();
    let mut s = State { fp, title, started: chrono::Utc::now().to_rfc3339(), ..Default::default() };
    for (file, info) in &jars {
        let Some((base, disabled)) = local_mod_name(file) else { continue };
        if disabled {
            continue;
        }
        s.original.push(base.clone());
        s.requires.insert(base.clone(), info.requires.clone());
        s.provides.insert(base.clone(), info.provides.clone());
        if let Some(n) = names.get(&base) {
            s.names.insert(base.clone(), n.clone());
        }
    }
    if s.original.len() < MIN_SUSPECTS {
        return Err("켜진 모드가 2개 이상일 때 찾을 수 있어요.".into());
    }
    s.suspects = s.original.clone();
    next_round(&mut s);
    if s.phase == "done" {
        return Err("모드끼리 서로 꼭 필요로 해서 나눠 볼 수 없어요.".into());
    }
    // 시작 전 상태를 되돌리기 기록으로도 남긴다 (설정에서 꺼 두었으면 건너뜀)
    crate::game::timemachine::auto_blocking(id, "튕기는 모드 찾기 전");
    save(id, &s)?;
    if let Err(e) = arrange(&dir, &s, &s.off.iter().cloned().collect()) {
        let _ = arrange(&dir, &s, &BTreeSet::new());
        let _ = std::fs::remove_file(file_of(id));
        return Err(e);
    }
    Ok(s)
}

// 이 기록 모양대로 있어야 할 꺼짐 모드 (끝났으면 모두 켜짐)
fn off_of(s: &State) -> BTreeSet<String> {
    if s.phase == "done" {
        BTreeSet::new()
    } else {
        s.off.iter().cloned().collect()
    }
}

// 결과를 넣고 다음 판을 준비하거나 끝낸다 (끝나면 파일은 처음 모양으로)
// 파일을 먼저 맞추고, 맞춘 뒤에만 기록을 저장한다 (B8): 파일을 못 바꿨는데 기록만 다음 판으로 가면 엉뚱한 결론이 난다.
// 실패하면 기록은 그대로 두고(s도 안 바뀜) 이미 바꾼 파일은 원래 판 모양으로 되돌린다. 같은 답을 다시 하면 된다.
fn advance(id: &str, s: &mut State, bad: bool, result: &str) -> Result<(), String> {
    advance_at(&instance::dir_of(id), s, bad, result)
}

fn advance_at(dir: &Path, s: &mut State, bad: bool, result: &str) -> Result<(), String> {
    let mut next = s.clone();
    apply(&mut next, bad, result);
    if let Err(e) = arrange(dir, &next, &off_of(&next)) {
        let _ = arrange(dir, s, &off_of(s));
        return Err(format!("모드 파일을 바꾸지 못해서 이번 답은 반영하지 않았어요. 문제를 해결한 뒤 같은 답을 다시 눌러 주세요. ({e})"));
    }
    if let Err(e) = save_at(dir, &next) {
        let _ = arrange(dir, s, &off_of(s));
        return Err(e);
    }
    *s = next;
    Ok(())
}

// 기록과 모드 파일을 다시 맞춘다 (런처가 꺼졌거나 파일이 잠겨서 어긋났을 수 있다). 게임을 켜기 전·다시 해 보기 전에 부른다.
fn sync_files(id: &str, s: &State) -> Result<(), String> {
    arrange(&instance::dir_of(id), s, &off_of(s)).map_err(|e| format!("모드 파일을 찾기 기록대로 맞추지 못했어요. ({e})"))
}

// 게임을 켜기 전에 부른다: 찾는 중이고 게임을 켜서 볼 차례면 파일을 기록대로 맞춘다. 못 맞추면 오류 (그대로 켜면 엉뚱한 결과가 나온다).
pub fn prepare_start(id: &str) -> Result<(), String> {
    if !instance::safe_id(id) || !active(id) {
        return Ok(());
    }
    let _g = LOCK.lock().unwrap();
    match load(id) {
        Some(s) if s.phase == "test" => sync_files(id, &s),
        _ => Ok(()),
    }
}

// 게임이 꺼졌을 때 이번 판을 어떻게 볼지 (파일을 건드리지 않는 판단)
#[derive(Debug, PartialEq)]
pub enum Exit {
    Ignore,      // 볼 차례가 아님
    Bad,         // 원래와 같은 이유로 튕김: 바로 다음 판
    Ask(String), // 사람에게 묻기 (다른 이유로 튕겼으면 그 원인 줄, 아니면 빈 글자)
}

pub fn exit_outcome(s: &State, crashed: bool, fp: &str, title: &str) -> Exit {
    if s.phase != "test" {
        return Exit::Ignore;
    }
    match (&s.fp, crashed) {
        // 원래 지문과 같은 이유로 튕김
        (Some(f), true) if f == fp => Exit::Bad,
        // 지문 없이 시작했으면 (튕김 창에서 묶지 못한 튕김) 튕기기만 하면 문제 있음 (architecture.md)
        (None, true) => Exit::Bad,
        // 다른 이유로 튕김: 원래 문제가 났는지 모르니 그 줄을 보여 주고 사람이 고르게 한다
        (Some(_), true) => Exit::Ask(title.chars().take(200).collect()),
        // 정상 종료는 묻는다 (월드에 들어가야 나는 문제가 있어서)
        (_, false) => Exit::Ask(String::new()),
    }
}

// game/watch.rs on_exit가 부른다: 찾는 중인 인스턴스면 결과를 넣고 화면에 알린다 (참이면 보통 튕김 안내를 띄우지 않는다)
pub fn on_exit(app: &tauri::AppHandle, id: &str, crashed: bool, fp: &str, title: &str) -> bool {
    use tauri::Emitter;
    let _g = LOCK.lock().unwrap();
    let Some(mut s) = load(id) else { return false };
    let r = match exit_outcome(&s, crashed, fp, title) {
        Exit::Ignore => return true, // 이미 물었거나 끝났는데 게임을 켠 것: 결과로 치지 않는다
        Exit::Bad => advance(id, &mut s, true, "bad").or_else(|e| {
            // 파일을 못 바꿨으면 이번 결과를 사람이 다시 답하게 한다 (기록은 이번 판 그대로)
            s.phase = "ask".into();
            s.other.clear();
            save(id, &s).and(Err(e))
        }),
        Exit::Ask(other) => {
            s.phase = "ask".into();
            s.other = other;
            save(id, &s)
        }
    };
    let mut v = view(id, &s);
    if let Err(e) = r {
        v["error"] = json!(e);
    }
    let _ = app.emit("bisect:update", v);
    true
}

#[tauri::command]
pub async fn bisect_start(id: String, fp: Option<String>, title: Option<String>) -> Value {
    let fp = fp.filter(|f| f.len() == 16 && f.chars().all(|c| c.is_ascii_hexdigit()));
    let title: String = title.unwrap_or_default().chars().take(200).collect();
    let id2 = id.clone();
    match tauri::async_runtime::spawn_blocking(move || start_blocking(&id2, fp, title)).await {
        Ok(Ok(s)) => ok_view(&id, &s),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("시작하지 못했어요."),
    }
}

// 런처를 켤 때: 찾다가 만 인스턴스 (이어서 하거나 되돌리게)
#[tauri::command]
pub fn bisect_list() -> Value {
    let list: Vec<Value> = instance::list().iter().filter_map(|i| load(&i.id).map(|s| view(&i.id, &s))).collect();
    json!({ "ok": true, "list": list })
}

// 사람이 답함: bad = 문제가 났다, good = 안 났다
#[tauri::command]
pub async fn bisect_answer(id: String, bad: bool) -> Value {
    let id2 = id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let _g = LOCK.lock().unwrap();
        check_editable(&id2)?;
        let mut s = load(&id2).ok_or("찾는 중이 아니에요.")?;
        if s.phase != "ask" {
            return Err("지금은 답할 차례가 아니에요.".to_string());
        }
        let result = if bad {
            "bad"
        } else if s.other.is_empty() {
            "good"
        } else {
            "other"
        };
        advance(&id2, &mut s, bad, result)?;
        Ok(s)
    })
    .await;
    match r {
        Ok(Ok(s)) => ok_view(&id, &s),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("저장하지 못했어요."),
    }
}

// 이번 판을 다시 해 본다 (물음에 답하기 어려울 때)
#[tauri::command]
pub fn bisect_retry(id: String) -> Value {
    let _g = LOCK.lock().unwrap();
    let Some(mut s) = load(&id) else { return fail("찾는 중이 아니에요.") };
    if s.phase != "ask" {
        return ok_view(&id, &s);
    }
    if let Err(e) = check_editable(&id) {
        return fail(e);
    }
    // 다시 켜기 전에 파일이 기록대로인지 맞춘다. 못 맞추면 "다시 해 보기"로 넘어가지 않고 이유를 알린다.
    if let Err(e) = sync_files(&id, &s) {
        return fail(e);
    }
    s.phase = "test".into();
    s.other.clear();
    match save(&id, &s) {
        Ok(()) => ok_view(&id, &s),
        Err(e) => fail(e),
    }
}

// 끝내기: 모드를 시작할 때 모양으로 돌리고 기록을 지운다. disable이면 찾은 모드(와 그것을 꼭 필요로 하는 모드)를 끈다.
#[tauri::command]
pub async fn bisect_stop(id: String, disable: bool) -> Value {
    let id2 = id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let _g = LOCK.lock().unwrap();
        check_editable(&id2)?;
        let s = load(&id2).ok_or("찾는 중이 아니에요.")?;
        let off = match (&s.culprit, disable) {
            (Some(c), true) => closure(&s, &BTreeSet::from([c.clone()])),
            _ => BTreeSet::new(),
        };
        let dir = instance::dir_of(&id2);
        arrange(&dir, &s, &off)?;
        std::fs::remove_file(file_of(&id2)).map_err(|_| "진행 기록을 지우지 못했어요.".to_string())?;
        Ok::<usize, String>(off.len())
    })
    .await;
    match r {
        Ok(Ok(n)) => json!({ "ok": true, "disabled": n }),
        Ok(Err(e)) => fail(e),
        Err(_) => fail("되돌리지 못했어요."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(mods: &[(&str, &[&str])]) -> State {
        let mut s = State::default();
        for (m, req) in mods {
            let f = format!("{m}.jar");
            s.original.push(f.clone());
            s.provides.insert(f.clone(), vec![m.to_string()]);
            s.requires.insert(f, req.iter().map(|r| r.to_string()).collect());
        }
        s.suspects = s.original.clone();
        s
    }

    // 범인이 하나인 가짜 게임: 범인이 켜져 있으면 문제가 난다
    fn run_until_done(s: &mut State, culprit: &str) -> usize {
        next_round(s);
        let mut n = 0;
        while s.phase == "test" {
            let on = !s.off.contains(&culprit.to_string());
            apply(s, on, if on { "bad" } else { "good" });
            n += 1;
            assert!(n < 50);
        }
        n
    }

    #[test]
    fn finds_single_culprit_fast() {
        let names: Vec<String> = (0..400).map(|i| format!("m{i:03}")).collect();
        let refs: Vec<(&str, &[&str])> = names.iter().map(|n| (n.as_str(), &[][..])).collect();
        for target in ["m000.jar", "m199.jar", "m399.jar"] {
            let mut s = st(&refs);
            let n = run_until_done(&mut s, target);
            assert_eq!(s.culprit.as_deref(), Some(target));
            assert!(n <= 10, "{n}판"); // 마지막 확인 1판 포함
        }
    }

    #[test]
    fn dependents_go_off_together() {
        // addon은 lib가 꼭 필요하다: lib를 끄면 addon도 꺼진다
        let s = st(&[("lib", &[]), ("addon", &["lib"]), ("other", &["minecraft_not_given"]), ("x", &[])]);
        let d = closure(&s, &BTreeSet::from(["lib.jar".to_string()]));
        assert_eq!(d, BTreeSet::from(["lib.jar".to_string(), "addon.jar".to_string()]));
        // 아무도 주지 않는 modId는 따지지 않는다
        assert_eq!(closure(&s, &BTreeSet::from(["x.jar".to_string()])).len(), 1);
        // 같은 modId를 두 jar가 주면 하나만 꺼서는 깨지지 않는다
        let mut s2 = st(&[("a", &[]), ("b", &[]), ("c", &["shared"])]);
        s2.provides.get_mut("a.jar").unwrap().push("shared".into());
        s2.provides.get_mut("b.jar").unwrap().push("shared".into());
        assert_eq!(closure(&s2, &BTreeSet::from(["a.jar".to_string()])).len(), 1);
        assert_eq!(closure(&s2, &BTreeSet::from(["a.jar".to_string(), "b.jar".to_string()])).len(), 3);
    }

    #[test]
    fn finds_library_culprit_with_dependents() {
        // 범인이 라이브러리면 그것을 쓰는 모드는 함께 꺼지지만, 찾는 것은 라이브러리 하나
        let mut mods: Vec<(String, Vec<String>)> = (0..30).map(|i| (format!("m{i:02}"), vec![])).collect();
        mods.push(("lib".into(), vec![]));
        for i in 0..10 {
            mods[i].1.push("lib".into());
        }
        let refs: Vec<(String, Vec<&str>)> = mods.iter().map(|(n, r)| (n.clone(), r.iter().map(String::as_str).collect())).collect();
        let refs2: Vec<(&str, &[&str])> = refs.iter().map(|(n, r)| (n.as_str(), r.as_slice())).collect();
        let mut s = st(&refs2);
        run_until_done(&mut s, "lib.jar");
        assert_eq!(s.culprit.as_deref(), Some("lib.jar"));
        // 라이브러리를 쓰는 모드가 범인이어도 찾는다
        let mut s = st(&refs2);
        run_until_done(&mut s, "m03.jar");
        assert_eq!(s.culprit.as_deref(), Some("m03.jar"));
    }

    #[test]
    fn split_never_turns_off_every_suspect() {
        // 둘이 서로 꼭 필요로 하면 나눌 수 없다
        let s = st(&[("a", &["b"]), ("b", &["a"])]);
        assert!(split(&s).is_none());
        let mut s = st(&[("a", &["b"]), ("b", &["a"])]);
        next_round(&mut s);
        assert_eq!((s.phase.as_str(), s.culprit.is_none()), ("done", true));
    }

    #[test]
    fn exit_outcome_by_fingerprint() {
        let mut s = st(&[("a", &[]), ("b", &[]), ("c", &[])]);
        next_round(&mut s);
        s.fp = Some("0123456789abcdef".into());
        // 같은 이유로 튕김 → 바로 다음 판
        assert_eq!(exit_outcome(&s, true, "0123456789abcdef", "원인"), Exit::Bad);
        // 다른 이유로 튕김 → 그 원인 줄을 보여 주며 묻기 (200자까지)
        let long = "가".repeat(300);
        assert_eq!(exit_outcome(&s, true, "ffffffffffffffff", &long), Exit::Ask("가".repeat(200)));
        // 정상 종료 → 묻기
        assert_eq!(exit_outcome(&s, false, "", ""), Exit::Ask(String::new()));
        // 지문 없이 시작했으면 튕기기만 하면 문제 있음, 정상 종료는 묻기
        s.fp = None;
        assert_eq!(exit_outcome(&s, true, "", "원인"), Exit::Bad);
        assert_eq!(exit_outcome(&s, true, "0123456789abcdef", "원인"), Exit::Bad);
        assert_eq!(exit_outcome(&s, false, "", ""), Exit::Ask(String::new()));
        // 물어보는 중이거나 끝났으면 결과로 치지 않는다
        for phase in ["ask", "done"] {
            s.phase = phase.into();
            assert_eq!(exit_outcome(&s, true, "0123456789abcdef", ""), Exit::Ignore);
        }
    }

    #[test]
    fn rounds_are_recorded_and_counted() {
        let names: Vec<String> = (0..16).map(|i| format!("m{i:02}")).collect();
        let refs: Vec<(&str, &[&str])> = names.iter().map(|n| (n.as_str(), &[][..])).collect();
        let mut s = st(&refs);
        next_round(&mut s);
        assert_eq!((s.phase.as_str(), s.off.len(), rounds_left(&s)), ("test", 8, 4));
        // 문제 없음 → 꺼 둔 쪽만 후보로 남는다
        let off = s.off.clone();
        apply(&mut s, false, "good");
        let mut sus = s.suspects.clone();
        sus.sort();
        assert_eq!(sus, off);
        assert_eq!(s.rounds, vec![Round { off: 8, suspects: 16, result: "good".into() }]);
        assert_eq!(rounds_left(&s), 3);
        // 문제 있음 → 켜 둔 쪽만 남는다
        let off: BTreeSet<String> = s.off.iter().cloned().collect();
        let before = s.suspects.clone();
        apply(&mut s, true, "bad");
        assert!(s.suspects.iter().all(|m| !off.contains(m) && before.contains(m)));
        assert_eq!(s.suspects.len(), 4);
        // 하나로 좁혀지면 범인을 끄고 마지막 확인 판 (그래도 튕기면 모드 때문이 아님)
        while s.phase == "test" && !s.verify {
            apply(&mut s, true, "bad");
        }
        assert!(s.verify && s.suspects.len() == 1 && s.off.contains(&s.suspects[0]));
        let mut ok = s.clone();
        apply(&mut ok, false, "good");
        assert_eq!((ok.phase.as_str(), rounds_left(&ok), ok.rounds.len()), ("done", 0, 5));
        assert!(ok.culprit.is_some() && !ok.not_mod);
        apply(&mut s, true, "bad");
        assert_eq!((s.phase.as_str(), s.culprit.is_none(), s.not_mod), ("done", true, true));
    }

    #[test]
    fn finds_one_of_two_mods_that_crash_together() {
        // 두 모드가 같이 켜져 있어야만 튕기는 경우: 범인이 아닌 것으로 밝혀진 모드는 켜 두므로 둘 중 하나를 찾는다
        let names: Vec<String> = (0..20).map(|i| format!("m{i:02}")).collect();
        let refs: Vec<(&str, &[&str])> = names.iter().map(|n| (n.as_str(), &[][..])).collect();
        for (x, y) in [("m00.jar", "m19.jar"), ("m03.jar", "m04.jar"), ("m07.jar", "m12.jar")] {
            let mut s = st(&refs);
            next_round(&mut s);
            let mut n = 0;
            while s.phase == "test" {
                let bad = !s.off.iter().any(|m| m == x || m == y);
                apply(&mut s, bad, if bad { "bad" } else { "good" });
                n += 1;
                assert!(n < 20);
            }
            let c = s.culprit.clone().unwrap();
            assert!(c == x || c == y, "{c}");
        }
    }

    #[test]
    fn view_matches_ui_shape() {
        // 화면 lib/mods/bisect.ts BisectState와 칸 이름이 같아야 한다 (두 곳 같이 고칠 것)
        let mut s = st(&[("a", &[]), ("b", &[]), ("c", &[])]);
        next_round(&mut s);
        let v = view("no-such-instance", &s);
        let ts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/mods/bisect.ts")).unwrap();
        let body = &ts[ts.find("interface BisectState").unwrap()..];
        let body = &body[..body.find("\n}").unwrap()];
        for k in v.as_object().unwrap().keys() {
            assert!(body.contains(&format!("  {k}:")), "BisectState에 {k} 칸이 없어요");
        }
        assert_eq!(v["phase"], "test");
        assert_eq!((v["total"].as_u64(), v["suspects"].as_u64(), v["round"].as_u64()), (Some(3), Some(3), Some(1)));
        // 끝났는데 하나로 못 좁혔으면 후보를 보여 준다
        let mut s = st(&[("a", &["b"]), ("b", &["a"])]);
        next_round(&mut s);
        let v = view("no-such-instance", &s);
        assert_eq!((v["culprit"].is_null(), v["candidates"].as_array().map(Vec::len)), (true, Some(2)));
        // 범인을 끄면 같이 꺼야 하는 모드
        let mut s = st(&[("lib", &[]), ("addon", &["lib"]), ("x", &[])]);
        s.culprit = Some("lib.jar".into());
        s.phase = "done".into();
        assert_eq!(view("no-such-instance", &s)["dependents"], json!(["addon"]));
    }

    // B8: 파일을 못 맞추면 기록을 다음 판으로 넘기지 않고, 이미 바꾼 파일도 원래 판 모양으로 되돌린다. 풀리면 같은 답이 통한다
    #[test]
    fn answer_is_applied_only_when_files_are_arranged() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = std::env::temp_dir().join(format!("mlw-bisect-adv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mods = tmp.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let names: Vec<String> = (0..8).map(|i| format!("m{i}")).collect();
        let refs: Vec<(&str, &[&str])> = names.iter().map(|n| (n.as_str(), &[][..])).collect();
        let mut s = st(&refs);
        for m in &s.original {
            std::fs::write(mods.join(m), b"x").unwrap();
        }
        next_round(&mut s);
        arrange(&tmp, &s, &off_of(&s)).unwrap();
        save_at(&tmp, &s).unwrap();
        let first_off = s.off.clone();
        // 문제 없음으로 답하면 다음 판에서 꺼질 모드가 달라진다. 바뀌어야 할 파일 하나를 다른 프로그램이 잡고 있다.
        let mut want = s.clone();
        apply(&mut want, false, "good");
        let (old_off, new_off) = (off_of(&s), off_of(&want));
        let moving: Vec<&String> = old_off.symmetric_difference(&new_off).collect();
        assert!(moving.len() >= 2);
        let locked = moving[moving.len() - 1].clone();
        let path = if old_off.contains(&locked) { mods.join(format!("{locked}.disabled")) } else { mods.join(&locked) };
        let hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let before = s.clone();
        let err = advance_at(&tmp, &mut s, false, "good").unwrap_err();
        assert!(err.contains("반영하지 않았어요"), "{err}");
        assert_eq!(s, before); // 메모리 기록도
        assert_eq!(jsonfile::read_json::<State>(&tmp.join(FILE)).unwrap(), before); // 파일 기록도 그대로
        let disabled = |m: &String| mods.join(format!("{m}.disabled")).is_file();
        assert!(s.original.iter().all(|m| disabled(m) == first_off.contains(m)), "파일이 원래 판 모양으로 돌아와야 해요");
        drop(hold);
        advance_at(&tmp, &mut s, false, "good").unwrap();
        assert_eq!(s.rounds.len(), 1);
        assert_eq!(jsonfile::read_json::<State>(&tmp.join(FILE)).unwrap(), s);
        let now_off = off_of(&s);
        assert!(s.original.iter().all(|m| disabled(m) == now_off.contains(m)));
        // 어긋난 파일은 기록대로 다시 맞출 수 있다 (게임을 켜기 전·다시 해 보기)
        std::fs::rename(mods.join(format!("{}.disabled", now_off.iter().next().unwrap())), mods.join(now_off.iter().next().unwrap())).unwrap();
        arrange(&tmp, &s, &off_of(&s)).unwrap();
        assert!(s.original.iter().all(|m| disabled(m) == now_off.contains(m)));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn arrange_skips_missing_files() {
        // 찾는 중에 사라진 파일은 건너뛰고 나머지는 맞춘다
        let tmp = std::env::temp_dir().join(format!("mlw-bisect-missing-{}", std::process::id()));
        let mods = tmp.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("b.jar"), b"x").unwrap();
        let s = st(&[("a", &[]), ("b", &[])]);
        arrange(&tmp, &s, &BTreeSet::from(["a.jar".to_string(), "b.jar".to_string()])).unwrap();
        assert!(mods.join("b.jar.disabled").is_file() && !mods.join("a.jar").exists() && !mods.join("a.jar.disabled").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn arrange_and_restore_files() {
        let tmp = std::env::temp_dir().join(format!("mlw-bisect-{}", std::process::id()));
        let mods = tmp.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        for f in ["a.jar", "b.jar", "c.jar.disabled"] {
            std::fs::write(mods.join(f), b"x").unwrap();
        }
        let s = st(&[("a", &[]), ("b", &[])]);
        arrange(&tmp, &s, &BTreeSet::from(["a.jar".to_string()])).unwrap();
        assert!(mods.join("a.jar.disabled").is_file() && mods.join("b.jar").is_file());
        arrange(&tmp, &s, &BTreeSet::new()).unwrap();
        assert!(mods.join("a.jar").is_file() && mods.join("b.jar").is_file());
        assert!(mods.join("c.jar.disabled").is_file()); // 처음부터 꺼져 있던 것은 그대로
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
