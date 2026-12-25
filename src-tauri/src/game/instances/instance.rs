// 인스턴스: 마인크래프트 버전 + 모드 로더 + 자기만의 게임 폴더(mods·config·saves) 한 묶음.
// 프리즘 런처처럼 여러 개를 만들어 두고 골라서 실행한다. 정보는 instances/<id>/instance.json에 둔다.
// RPG 서버 인스턴스(rpg-server)는 서버 모드 목록(rpg-mod-core)으로 관리된다. 없을 수도 있다.
use crate::core::{jsonfile, paths, system};
use crate::game::library;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::AppHandle;

pub const SERVER_ID: &str = "rpg-server";
pub const MANAGED_RPG: &str = "rpg-mod-core";
pub const LOADERS: [&str; 5] = ["vanilla", "forge", "neoforge", "fabric", "quilt"];
const INFO_FILE: &str = "instance.json";
const ACTIVE_FILE: &str = "instances.json";
const MAX_INSTANCES: usize = 200;

// 이 인스턴스만의 화면 분위기 (없으면 전체 설정을 따른다). 화면(public/theme.js)이 인스턴스를 고르면 잠깐 덮어쓴다.
// 이 칸은 instance.json에서 읽을 때마다 값을 검사한다. (화면 쪽 타입: src/pages/instances/types.ts InstanceLook)
pub const LOOK_PALETTES: [&str; 9] = ["torch", "forest", "gold", "overworld", "nether", "end", "custom", "fromBg", "fromSkin"];
pub const LOOK_THEMES: [&str; 2] = ["light", "dark"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>, // LOOK_PALETTES 중 하나
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>, // palette가 custom일 때의 색 (#rrggbb)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>, // LOOK_THEMES 중 하나 (밝게·어둡게)
}

pub fn is_hex_color(v: &str) -> bool {
    v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl Look {
    // 정해진 값만 남긴다. 아무것도 안 남으면 None (= 전체 설정을 따른다)
    pub fn cleaned(self) -> Option<Look> {
        let palette = self.palette.filter(|p| LOOK_PALETTES.contains(&p.as_str()));
        let custom = self.custom.filter(|c| is_hex_color(c)).map(|c| c.to_ascii_lowercase());
        let custom = if palette.as_deref() == Some("custom") { custom } else { None };
        let palette = if palette.as_deref() == Some("custom") && custom.is_none() { None } else { palette };
        let theme = self.theme.filter(|t| LOOK_THEMES.contains(&t.as_str()));
        let out = Look { palette, custom, theme };
        (out != Look::default()).then_some(out)
    }
}

// 모드팩에서 만든 인스턴스면 어디서 받았는지 (모드팩 업데이트 확인에 쓴다)
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PackSource {
    pub provider: String, // "modrinth" | "curseforge" | "file"
    pub project_id: String,
    pub version_id: String,
    pub version_name: String,
    pub title: String,
}

// 인스턴스만의 설정. 적어 둔 항목만 전체 설정을 덮어쓴다 (없는 항목은 전체 설정을 따른다).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_ram: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_ram: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_screen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub java_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jvm_args: Option<String>,
    // 게임을 켜면 바로 들어갈 서버 주소 ("주소" 또는 "주소:포트"). 마인크래프트 1.20 이상에서 동작한다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_connect: Option<String>,
    // 자동 접속은 서버가 켜져 있을 때만 (없으면 전체 설정을 따른다)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_connect_only_online: Option<bool>,
    // 게임 시작 전·후 명령, Java 앞에 붙일 명령, 환경 변수 (빈 글자면 "이 인스턴스는 쓰지 않음"). 직접 적은 값만 (game/play/hooks.rs)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_launch_cmd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post_exit_cmd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrapper_cmd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env_vars: Option<String>,
    // 실행 전 모드 확인 (mods/check/conflicts.rs). 없으면 전체 설정을 따른다
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mod_check: Option<bool>,
}

const OVERRIDE_KEYS: [&str; 14] =
    ["maxRam", "minRam", "width", "height", "fullScreen", "javaPath", "jvmArgs", "autoConnect", "autoConnectOnlyOnline", "preLaunchCmd", "postExitCmd", "wrapperCmd", "envVars", "modCheck"];

// 서버 주소 검사: "주소" 또는 "주소:포트" (영문·숫자·점·하이픈). 알맞게 다듬어 돌려주고, 이상하면 None.
pub fn clean_server_address(v: &str) -> Option<String> {
    let t = v.trim();
    let (host, port) = match t.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (t, None),
    };
    let host_ok = !host.is_empty() && host.len() <= 253 && crate::re!(r"^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$").is_match(host) && !host.contains("..");
    let port_ok = port.is_none_or(|p| p.len() <= 5 && p.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n)));
    (host_ok && port_ok).then(|| t.to_string())
}

// 전체 설정에 인스턴스 설정을 덮어쓴 뒤, 전체 설정과 같은 규칙으로 검사한다 (메모리 상한, 막힌 JVM 인자 등).
pub fn effective_settings(global: &Value, o: &Overrides) -> Value {
    let mut merged = global.clone();
    if let (Some(m), Ok(Value::Object(mut over))) = (merged.as_object_mut(), serde_json::to_value(o)) {
        over.remove("autoConnect"); // 전체 설정의 autoConnect는 켜기/끄기(참·거짓)라서 서버 주소와 섞지 않는다
        if over.contains_key("minRam") {
            m.insert("minRamAuto".into(), false.into());
        } else if over.contains_key("maxRam") {
            m.insert("minRamAuto".into(), true.into()); // 최대만 따로 정했으면 최소는 최대를 따라간다
        }
        m.extend(over);
    }
    crate::game::settings::normalize(&merged, crate::game::settings::total_ram())
}

// 화면에서 받은 값을 검사해서 저장할 모양으로 만든다. 검사는 전체 설정의 규칙을 그대로 쓴다.
pub fn clean_overrides(raw: &Value) -> Overrides {
    let mut picked: serde_json::Map<String, Value> =
        raw.as_object().map(|o| o.iter().filter(|(k, v)| OVERRIDE_KEYS.contains(&k.as_str()) && !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    let auto_connect = picked.remove("autoConnect").and_then(|v| v.as_str().and_then(clean_server_address));
    let wanted: Overrides = serde_json::from_value(Value::Object(picked.clone())).unwrap_or_default();
    let checked = effective_settings(&crate::game::settings::defaults(), &wanted);
    let keep: serde_json::Map<String, Value> = picked.keys().filter(|k| !checked[k.as_str()].is_null()).map(|k| (k.clone(), checked[k.as_str()].clone())).collect();
    let mut out: Overrides = serde_json::from_value(Value::Object(keep)).unwrap_or_default();
    out.auto_connect = auto_connect;
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: String,             // LOADERS 중 하나
    pub loader_version: String,     // vanilla면 빈 글자
    pub version_id: Option<String>, // 설치가 끝난 실행 버전 이름 (versions/<이름>)
    pub managed: Option<String>,    // "rpg-mod-core"면 서버 모드 목록으로 관리
    pub source: Option<PackSource>,
    pub icon: Option<String>,
    pub created: String,
    pub last_played: Option<String>,
    pub play_seconds: u64, // 게임을 켜 둔 시간을 모두 더한 값 (런처가 켜져 있는 동안 끝난 것만 센다)
    pub settings: Overrides,
    // 모드팩이 알려 준 권장 메모리(MB). FTB 모드팩만 알려 준다.
    pub recommended_ram: Option<i64>,
    // 다른 런처(CurseForge 앱·Modrinth 앱·프리즘)에서 가져온 인스턴스면 원본 폴더 (이미 가져왔는지 알아보려고)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    // 모드팩을 처음 시작할 때 메모리를 정하는 창을 이미 띄웠다 (한 번만 묻는다)
    pub ram_asked: bool,
    // 이 인스턴스만의 홈 배경 id (없으면 전체 설정을 따른다). 게임 설정이 아니라서 Overrides 밖에 둔다.
    // 이 PC에만 있는 그림이라 내보내기·공유 코드에 담지 않는다
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    // 이 인스턴스만의 화면 분위기(포인트 색·밝기). 색 값뿐이라 가져가도 되지만 내보내기·공유 코드에는 담지 않는다
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    // 처음 켤 때 설정의 "새 인스턴스 기본 옵션"(감도·FOV 등)을 한 번 넣어야 한다 (game/options.rs apply_first_options).
    // 직접 만들기·모드팩 설치만 켠다. 이 값이 없던 예전 인스턴스와 복제·가져오기는 false라서 건드리지 않는다.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub first_options: bool,
}

static ACTIVE: Mutex<Option<String>> = Mutex::new(None);

pub fn safe_id(id: &str) -> bool {
    crate::re!(r"^[a-z0-9][a-z0-9-]{0,47}$").is_match(id)
}

// 버전 글자(마인크래프트·로더): 경로나 주소에 그대로 들어가므로 안전한 글자만 받는다.
pub fn safe_version(v: &str) -> bool {
    crate::re!(r"^[0-9A-Za-z][0-9A-Za-z._+-]{0,63}$").is_match(v) && !v.contains("..")
}

pub fn clean_name(name: &str) -> Option<String> {
    let n: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(60).collect();
    (!n.is_empty()).then_some(n)
}

pub fn dir_of(id: &str) -> PathBuf {
    library::instances_dir().join(id)
}

pub fn read(id: &str) -> Option<Instance> {
    if !safe_id(id) {
        return None;
    }
    read_at(id, &dir_of(id).join(INFO_FILE))
}

// 예전 판은 CurseForge 모드팩의 NeoForge 1.20.1 버전을 "1.20.1-47.1.106"으로 저장했다. 그대로면 설치 파일 주소가 틀려서 앞의 마인크래프트 버전을 뗀다.
pub fn clean_loader_version(loader: &str, mc: &str, lv: String) -> String {
    match crate::game::versions::forge_part(&lv, mc) {
        Some(v) if loader == "neoforge" => v.to_string(),
        _ => lv,
    }
}

fn read_at(id: &str, file: &std::path::Path) -> Option<Instance> {
    let mut i: Instance = serde_json::from_value(jsonfile::read_json_protected(file)?).ok()?;
    i.id = id.to_string(); // 폴더 이름이 기준이다
    i.look = i.look.take().and_then(Look::cleaned); // 파일을 손으로 고쳤어도 이상한 값은 버린다
    i.loader_version = clean_loader_version(&i.loader, &i.mc_version, i.loader_version);
    (LOADERS.contains(&i.loader.as_str()) && safe_version(&i.mc_version) && (i.loader == "vanilla" || safe_version(&i.loader_version))).then_some(i)
}

// instance.json을 읽고-고치고-쓰는 일이 서로 덮어쓰지 않게 하나씩 하게 하는 잠금 (write·update·modify가 쓴다).
// 이 잠금을 쥔 채로(고치는 함수 `change` 안에서) write·update·modify를 다시 부르면 멈추므로 부르지 않는다.
static INFO_LOCK: Mutex<()> = Mutex::new(());

fn info_lock() -> std::sync::MutexGuard<'static, ()> {
    INFO_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

// 통째로 쓴다 (새로 만들 때). 이미 있는 인스턴스의 칸 하나를 바꿀 때는 modify·update를 쓴다 (그 사이 바뀐 다른 칸을 지우지 않게).
pub fn write(i: &Instance) -> Result<(), String> {
    if !safe_id(&i.id) {
        return Err("인스턴스 이름표(id)가 올바르지 않아요.".into());
    }
    let _g = info_lock();
    jsonfile::write_json_protected(&dir_of(&i.id).join(INFO_FILE), i, true)
}

// 디스크에서 다시 읽어 `change`가 만지는 칸만 바꿔 저장한다 (잠금 안에서). 저장한 최신 모습을 돌려준다. 없으면 Err.
pub fn modify(id: &str, change: impl FnOnce(&mut Instance)) -> Result<Instance, String> {
    if !safe_id(id) {
        return Err("인스턴스를 찾지 못했어요.".into());
    }
    let file = dir_of(id).join(INFO_FILE);
    modify_at(id, &file, change)
}

fn modify_at(id: &str, file: &std::path::Path, change: impl FnOnce(&mut Instance)) -> Result<Instance, String> {
    let _g = info_lock();
    let mut cur = read_at(id, file).ok_or("인스턴스를 찾지 못했어요.")?;
    change(&mut cur);
    jsonfile::write_json_protected(file, &cur, true)?;
    Ok(cur)
}

// 오래 걸리는 일(받기·설치)이 끝날 때 instance.json을 쓰는 방법: 처음 읽어 둔 Instance를 통째로 쓰면 그 사이 사용자가 바꾼
// 이름·설정·꾸미기·메모리가 사라지므로, 쓰기 직전에 디스크에서 다시 읽어 `change`가 만지는 칸만 바꿔 저장한다.
// 저장한 최신 모습을 `inst`에 되돌려 담는다. 디스크에서 못 읽으면(처음 만드는 중 등) 가진 것을 기준으로 한다.
pub fn update(inst: &mut Instance, change: impl FnOnce(&mut Instance)) -> Result<(), String> {
    if !safe_id(&inst.id) {
        return Err("인스턴스 이름표(id)가 올바르지 않아요.".into());
    }
    update_at(inst, &dir_of(&inst.id).join(INFO_FILE), change)
}

fn update_at(inst: &mut Instance, file: &std::path::Path, change: impl FnOnce(&mut Instance)) -> Result<(), String> {
    let _g = info_lock();
    let mut cur = read_at(&inst.id, file).unwrap_or_else(|| inst.clone());
    change(&mut cur);
    jsonfile::write_json_protected(file, &cur, true)?;
    *inst = cur;
    Ok(())
}

pub fn list() -> Vec<Instance> {
    let mut out: Vec<Instance> = std::fs::read_dir(library::instances_dir())
        .map(|d| d.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).filter_map(|e| read(&e.file_name().to_string_lossy())).collect())
        .unwrap_or_default();
    // 기본(서버) 인스턴스를 맨 앞에, 나머지는 최근에 한 순서
    out.sort_by(|a, b| (b.id == SERVER_ID).cmp(&(a.id == SERVER_ID)).then(b.last_played.cmp(&a.last_played)).then(a.name.cmp(&b.name)));
    out
}

fn server_default() -> Instance {
    Instance {
        id: SERVER_ID.into(),
        name: "RPG 서버".into(),
        mc_version: crate::game::install::MC_VERSION.into(),
        loader: "forge".into(),
        loader_version: crate::game::install::FORGE_VERSION.into(),
        managed: Some(MANAGED_RPG.into()),
        created: chrono::Utc::now().to_rfc3339(),
        ..Default::default()
    }
}

// RPG 서버 인스턴스를 저절로 만들지 정한다. 새로 설치한 사람에게는 만들지 않는다(홈에서 추가).
//  - 1.x에서 옮겨 온 게임 폴더가 있으면(instance.json이 아직 없다) 만든다: 월드·모드가 그 안에 있다
//  - 예전 버전에서 업데이트한 사람("look")도 만든다: 늘 있던 것이 사라지면 안 된다
// 지운 사람(폴더가 없고 설정을 끝낸 사람)에게는 다시 만들지 않는다.
fn should_create_server(dir_exists: bool, mode: &str) -> bool {
    dir_exists || mode == "look"
}

// 켤 때 한 번: RPG 서버 인스턴스를 챙기고(있는 사람만), 고른 인스턴스를 읽는다.
pub fn init() -> Result<(), String> {
    match read(SERVER_ID) {
        None => {
            if should_create_server(dir_of(SERVER_ID).is_dir(), crate::core::first_run::mode()) {
                write(&server_default())?
            }
        }
        // 서버 버전이 올라가면(런처 업데이트) 기본 인스턴스도 따라간다
        Some(mut cur) => {
            let want = server_default();
            if cur.mc_version != want.mc_version || cur.loader_version != want.loader_version || cur.loader != want.loader || cur.managed != want.managed {
                cur.mc_version = want.mc_version;
                cur.loader = want.loader;
                cur.loader_version = want.loader_version;
                cur.managed = want.managed;
                cur.version_id = None;
                write(&cur)?;
            }
        }
    }
    let saved = jsonfile::read_json_value(&paths::user_data().join(ACTIVE_FILE)).and_then(|v| v["active"].as_str().map(String::from));
    *ACTIVE.lock().unwrap() = saved.filter(|id| read(id).is_some()).or_else(|| list().first().map(|i| i.id.clone()));
    Ok(())
}

// 고른 인스턴스의 id. 인스턴스가 하나도 없으면 빈 글자.
pub fn active_id() -> String {
    ACTIVE.lock().unwrap().clone().unwrap_or_default()
}

// 고른 인스턴스의 폴더. 하나도 없으면 있을 수 없는 이름의 폴더(목록에 잡히지 않는다)라서 어떤 월드·모드도 건드리지 않는다.
pub fn active_dir() -> PathBuf {
    let id = active_id();
    dir_of(if id.is_empty() { ".none" } else { &id })
}

// 고른 인스턴스. 하나도 없으면 빈 인스턴스(id가 빈 글자, 바닐라)라서 서버 모드·게임 시작이 걸리지 않는다.
pub fn active() -> Instance {
    read(&active_id()).unwrap_or_else(|| Instance { loader: "vanilla".into(), ..Default::default() })
}

// 고른 인스턴스가 없거나 지워졌으면 남은 것 중 첫 번째를 고른다 (하나도 없으면 "없음").
pub fn ensure_active() {
    let id = active_id();
    if !id.is_empty() && read(&id).is_some() {
        return;
    }
    match list().first() {
        Some(i) => {
            let _ = set_active(&i.id.clone());
        }
        None => *ACTIVE.lock().unwrap() = None,
    }
}

pub fn is_managed_active() -> bool {
    active().managed.as_deref() == Some(MANAGED_RPG)
}

pub fn set_active(id: &str) -> Result<(), String> {
    if read(id).is_none() {
        return Err("인스턴스를 찾지 못했어요.".into());
    }
    jsonfile::write_json(&paths::user_data().join(ACTIVE_FILE), &json!({ "active": id }), true)?;
    *ACTIVE.lock().unwrap() = Some(id.to_string());
    Ok(())
}

// 이름에서 폴더 이름(id)을 만든다. 한글 이름처럼 쓸 글자가 없으면 "instance". 겹치면 -2, -3 …
pub fn make_id(name: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let mut base: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base: String = base.trim_matches('-').chars().take(32).collect();
    let base = if base.is_empty() { "instance".to_string() } else { base };
    if !exists(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|c| !exists(c)).unwrap()
}

// 마인크래프트 버전·모드 로더·로더 버전이 올바른 글자인지 (만들기와 버전 바꾸기가 같이 쓴다)
pub fn check_version(mc_version: &str, loader: &str, loader_version: &str) -> Result<(), String> {
    if !LOADERS.contains(&loader) {
        return Err("모드 로더를 다시 골라 주세요.".into());
    }
    if !safe_version(mc_version) {
        return Err("마인크래프트 버전을 다시 골라 주세요.".into());
    }
    if loader != "vanilla" && !safe_version(loader_version) {
        return Err("모드 로더 버전을 다시 골라 주세요.".into());
    }
    Ok(())
}

pub fn create(name: &str, mc_version: &str, loader: &str, loader_version: &str, source: Option<PackSource>, icon: Option<String>) -> Result<Instance, String> {
    create_with(name, mc_version, loader, loader_version, source, icon, |_| Ok(()))
}

// before(새 폴더): instance.json을 쓰기 전에 할 일 (모드팩 설치가 "설치 중" 표시를 먼저 둔다). 실패하면 인스턴스를 만들지 않는다.
pub fn create_with(
    name: &str,
    mc_version: &str,
    loader: &str,
    loader_version: &str,
    source: Option<PackSource>,
    icon: Option<String>,
    before: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<Instance, String> {
    let name = clean_name(name).ok_or("이름을 입력해 주세요.")?;
    check_version(mc_version, loader, loader_version)?;
    if list().len() >= MAX_INSTANCES {
        return Err("인스턴스가 너무 많아요. 쓰지 않는 것을 지운 뒤 다시 해 주세요.".into());
    }
    let id = make_id(&name, &|c| dir_of(c).exists());
    let inst = Instance {
        id,
        name,
        mc_version: mc_version.into(),
        loader: loader.into(),
        loader_version: if loader == "vanilla" { String::new() } else { loader_version.into() },
        source,
        icon: icon.filter(|u| valid_icon(u)),
        created: chrono::Utc::now().to_rfc3339(),
        ..Default::default()
    };
    let dir = dir_of(&inst.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    before(&dir).and_then(|_| write(&inst)).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })?;
    ensure_active(); // 첫 인스턴스면 바로 고른다
    Ok(inst)
}

pub fn mark_played(id: &str) {
    let _ = modify(id, |i| i.last_played = Some(chrono::Utc::now().to_rfc3339()));
}

// 게임이 끝났을 때: 켜 둔 시간을 더한다
pub fn add_play_time(id: &str, seconds: u64) {
    let _ = modify(id, |i| i.play_seconds = i.play_seconds.saturating_add(seconds));
}

fn to_view(i: &Instance) -> Value {
    let mut v = serde_json::to_value(i).unwrap_or(Value::Null);
    v["installed"] = crate::game::install::is_installed(&library::meta_dir(), i).into();
    v["locked"] = false.into();
    v["manualCount"] = crate::packs::manual::pending(&dir_of(&i.id)).len().into();
    v["checkerCount"] = if i.managed.is_none() { crate::packs::checker::missing(&dir_of(&i.id)).len() } else { 0 }.into();
    // 가져온 모드팩인데 모드팩이 넣은 파일 목록을 모르면(프리즘·Modrinth 앱) 모드팩 칸에서 안내한다
    v["packUntracked"] = (i.origin.is_some() && i.source.is_some() && !dir_of(&i.id).join(crate::packs::TRACK_FILE).exists()).into();
    v
}

fn view_all() -> Value {
    ensure_active();
    json!({ "ok": true, "active": active_id(), "instances": list().iter().map(to_view).collect::<Vec<_>>() })
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 이 인스턴스만의 화면 분위기를 저장한다 (null이면 전체 설정을 따른다). 이상한 값은 Rust가 버린다
#[tauri::command]
pub fn instance_set_look(id: String, look: Option<Look>) -> Value {
    match modify(&id, |i| i.look = look.and_then(Look::cleaned)) {
        Ok(i) => json!({ "ok": true, "look": i.look }),
        Err(e) => fail(e),
    }
}

// 아이콘 그리기(화면의 그림판)로 만든 그림만 받는다: PNG data 주소(valid_icon의 150KB 안).
pub fn drawn_icon_ok(u: &str) -> bool {
    u.starts_with("data:image/png;base64,") && valid_icon(u)
}

// 인스턴스 아이콘을 바꾼다 (null이면 지움). 게임이 켜져 있거나 받는 중이면 거부, 쓸 수 없는 값은 조용히 지우지 않고 거절한다.
#[tauri::command]
pub fn instance_set_icon(id: String, icon: Option<String>) -> Value {
    if crate::game::is_busy(&id) {
        return fail("게임이 켜져 있거나 받는 중에는 아이콘을 바꿀 수 없어요.");
    }
    if icon.as_deref().is_some_and(|u| !drawn_icon_ok(u)) {
        return fail("이 그림은 아이콘으로 쓸 수 없어요.");
    }
    match modify(&id, |i| i.icon = icon) {
        Ok(_) => json!({ "ok": true }),
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub async fn instances_list() -> Value {
    view_all()
}

fn moving_library(app: &AppHandle) -> bool {
    use tauri::Manager;
    app.state::<crate::Flags>().library_moving.load(std::sync::atomic::Ordering::SeqCst)
}

#[tauri::command]
pub fn instance_create(app: AppHandle, name: String, mc_version: String, loader: String, loader_version: String, icon: Option<String>) -> Value {
    if moving_library(&app) {
        return fail("게임 폴더를 옮기는 중이라 지금은 만들 수 없어요. 끝난 뒤 다시 해 주세요.");
    }
    match create(&name, &mc_version, &loader, &loader_version, None, icon).and_then(|i| {
        modify(&i.id, |c| c.first_options = true) // 직접 만든 인스턴스: 처음 켤 때 기본 옵션을 넣는다
    }) {
        Ok(i) => {
            let mut v = view_all();
            v["created"] = i.id.into();
            v
        }
        Err(e) => fail(e),
    }
}

// RPG 서버: 개발이 멈춰서 새로 추가하는 길은 막았다. 이미 있는 사람은 그대로 쓰므로 있으면 고르기만 한다.
// (화면에는 더 이상 이 명령을 부르는 곳이 없다. 만약 부르면 없을 때 거절한다.)
#[tauri::command]
pub fn instance_add_server(app: AppHandle) -> Value {
    if moving_library(&app) {
        return fail("게임 폴더를 옮기는 중이라 지금은 할 수 없어요. 끝난 뒤 다시 해 주세요.");
    }
    if crate::game::is_preparing() {
        return fail("받거나 준비하는 중이에요. 끝난 뒤 다시 해 주세요.");
    }
    if read(SERVER_ID).is_none() {
        return fail(NO_NEW_SERVER);
    }
    let _ = set_active(SERVER_ID);
    let mut v = view_all();
    v["created"] = SERVER_ID.into();
    v
}

// RPG 서버를 새로 추가하려 할 때의 안내
const NO_NEW_SERVER: &str = "RPG 서버는 더 이상 새로 추가할 수 없어요. 이미 쓰고 있던 사람만 계속 쓸 수 있어요.";

#[tauri::command]
pub async fn instance_select(id: String) -> Value {
    // 게임 중에도 다른 인스턴스를 고를 수 있다 (같이 켜기). 받기·준비 중에만 막는다.
    if crate::game::is_preparing() {
        return fail("받거나 준비하는 중에는 인스턴스를 바꿀 수 없어요.");
    }
    match set_active(&id) {
        Ok(()) => view_all(),
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub fn instance_rename(id: String, name: String) -> Value {
    let Some(n) = clean_name(&name) else { return fail("이름을 바꾸지 못했어요.") };
    match modify(&id, |i| i.name = n) {
        Ok(_) => view_all(),
        Err(_) if read(&id).is_none() => fail("이름을 바꾸지 못했어요."),
        Err(e) => fail(e),
    }
}

// 폴더를 치운 인스턴스의 기억 파일(모드 정보)과 타임머신 기록도 지운다 (기록은 뒤에서)
pub fn forget(id: &str) {
    let _ = std::fs::remove_file(paths::user_data().join("mod-meta").join(format!("{id}.json")));
    crate::game::timemachine::forget(id);
}

// 인스턴스 지우기: 폴더째 휴지통으로 보낸다. RPG 서버도 지울 수 있다(새로 추가하는 길은 막혀 있어서 지우면 되살릴 수 없다).
// id는 read()가 검사해서 인스턴스 폴더 밖의 경로는 올 수 없다.
#[tauri::command]
pub async fn instance_delete(id: String) -> Value {
    if crate::game::is_busy(&id) {
        return fail("게임이 켜져 있거나 받는 중에는 지울 수 없어요.");
    }
    // 지우는 동안 이 인스턴스를 잡아 둔다 (그 사이 플레이·모드 받기가 시작되지 않게)
    let _lock = match crate::game::lock_instance(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    if read(&id).is_none() {
        return fail("인스턴스를 찾지 못했어요.");
    }
    let dir = dir_of(&id);
    // 휴지통으로 보낸다 (월드는 되살릴 수 없으니 영구 삭제하지 않는다). 못 보내면 지우지 않고 이유를 알린다.
    let removed =
        tauri::async_runtime::spawn_blocking(move || crate::core::system::move_dir_to_trash_warn(&dir).map_err(|e| format!("지우지 못했어요. 다른 프로그램이 폴더를 쓰고 있을 수 있어요. ({e})")))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
    match removed {
        Ok(()) => {
            forget(&id);
            view_all()
        }
        Err(e) => fail(e),
    }
}

// 인스턴스의 마인크래프트 버전·모드 로더 바꾸기. 설치한 기록(version_id)을 지워서 다음에 켤 때 새 버전을 받게 한다.
// 모드·월드 파일은 건드리지 않는다 (새 버전과 안 맞을 수 있다는 안내는 화면이 한다). 서버 인스턴스는 서버 목록이 버전을 정하므로 바꿀 수 없다.
#[tauri::command]
pub fn instance_change_version(id: String, mc_version: String, loader: String, loader_version: String) -> Value {
    if crate::game::is_busy(&id) {
        return fail("게임이 켜져 있거나 받는 중에는 버전을 바꿀 수 없어요.");
    }
    let Some(i) = read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    if i.id == SERVER_ID || i.managed.is_some() {
        return fail("서버 인스턴스의 버전은 서버가 정해요. 바꿀 수 없어요.");
    }
    if let Err(e) = check_version(&mc_version, &loader, &loader_version) {
        return fail(e);
    }
    let loader_version = if loader == "vanilla" { String::new() } else { loader_version };
    if i.mc_version == mc_version && i.loader == loader && i.loader_version == loader_version {
        return view_all(); // 바뀐 게 없다
    }
    crate::game::timemachine::auto_blocking(&id, "버전 바꾸기 전");
    let r = modify(&id, |i| {
        i.mc_version = mc_version;
        i.loader = loader;
        i.loader_version = loader_version;
        i.version_id = None;
    });
    match r {
        Ok(_) => view_all(),
        Err(e) => fail(e),
    }
}

// 인스턴스 설정 창: 인스턴스만의 값(overrides)과, 비교해 보여 줄 전체 설정 값.
#[tauri::command]
pub async fn instance_settings_get(id: String) -> Value {
    let Some(i) = read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let g = crate::game::settings::load();
    let total = crate::game::settings::total_ram();
    let global: serde_json::Map<String, Value> = OVERRIDE_KEYS.iter().filter(|k| **k != "autoConnect").map(|k| (k.to_string(), g[*k].clone())).collect();
    json!({ "ok": true, "name": i.name, "overrides": i.settings, "global": global, "ramStep": crate::game::settings::RAM_STEP, "ramFloor": crate::game::settings::MAX_RAM_FLOOR, "ramCeiling": crate::game::settings::ram_ceiling(total) })
}

#[tauri::command]
pub fn instance_settings_set(id: String, overrides: Value) -> Value {
    match modify(&id, |i| i.settings = clean_overrides(&overrides)) {
        Ok(i) => json!({ "ok": true, "overrides": i.settings }),
        Err(e) => fail(e),
    }
}

// 모드팩이 권장하는 메모리로 바꾸기 (메모리 안내 창의 "바꾸고 시작"): 이 인스턴스만 따로 정한다.
#[tauri::command]
pub fn instance_set_max_ram(id: String, max_ram: i64) -> Value {
    let r = modify(&id, |i| {
        let mut cur = serde_json::to_value(&i.settings).unwrap_or(Value::Null);
        cur["maxRam"] = max_ram.into();
        i.settings = clean_overrides(&cur);
    });
    match r {
        Ok(i) => json!({ "ok": true, "overrides": i.settings }),
        Err(e) => fail(e),
    }
}

// 인스턴스에 쓸 Java 고르기: 실제로 실행되는 Java인지 확인하고 경로와 버전을 돌려준다 (저장은 설정 창의 저장 버튼이 한다).
#[tauri::command]
pub async fn instance_pick_java(app: AppHandle) -> Value {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("Java 실행 파일 선택 (javaw.exe)").add_filter("Java", &["exe"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(path) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
    let Some(norm) = crate::game::settings::normalize_java_path(&Value::String(path.to_string_lossy().into())) else { return fail("java.exe 또는 javaw.exe 파일을 골라 주세요.") };
    match crate::game::java::detect_java(&crate::game::java::resolve_java(&norm)).await {
        Ok((major, _)) => json!({ "ok": true, "path": norm, "major": major }),
        Err(_) => fail("이 파일은 Java로 실행되지 않아요."),
    }
}

#[tauri::command]
pub fn instance_open_folder(app: AppHandle, id: String) -> String {
    if read(&id).is_none() {
        return "인스턴스를 찾지 못했어요.".into();
    }
    system::open_path(&app, &dir_of(&id))
}

// 인스턴스 그림: 모드팩이 알려 준 https 주소, 또는 직접 고른 작은 그림(data 주소, 화면이 128px로 줄여 보낸다)
fn valid_icon(u: &str) -> bool {
    let data = ["png", "jpeg", "webp"].iter().any(|t| u.starts_with(&format!("data:image/{t};base64,")));
    (u.starts_with("https://") && u.len() < 500) || (data && u.len() < 150_000 && u.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=:;,".contains(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(palette: Option<&str>, custom: Option<&str>, theme: Option<&str>) -> Look {
        Look { palette: palette.map(Into::into), custom: custom.map(Into::into), theme: theme.map(Into::into) }
    }

    #[test]
    fn heals_neoforge_version_saved_with_mc_prefix() {
        let dir = std::env::temp_dir().join(format!("mlw-inst-neo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let read = |mc: &str, loader: &str, lv: &str| {
            let i = Instance { name: "a".into(), mc_version: mc.into(), loader: loader.into(), loader_version: lv.into(), ..Default::default() };
            jsonfile::write_json_protected(&dir.join(INFO_FILE), &i, true).unwrap();
            read_at("t1", &dir.join(INFO_FILE)).unwrap().loader_version
        };
        assert_eq!(read("1.20.1", "neoforge", "1.20.1-47.1.106"), "47.1.106");
        assert_eq!(read("1.20.1", "neoforge", "47.1.106"), "47.1.106");
        assert_eq!(read("1.21.1", "neoforge", "21.1.172"), "21.1.172");
        assert_eq!(read("1.7.10", "forge", "10.13.4.1614-1.7.10"), "10.13.4.1614-1.7.10");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_keeps_fields_the_user_changed_meanwhile() {
        let dir = std::env::temp_dir().join(format!("mlw-inst-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join(INFO_FILE);
        let started = Instance { id: "t1".into(), name: "처음 이름".into(), mc_version: "1.20.1".into(), loader: "forge".into(), loader_version: "47.2.0".into(), ..Default::default() };
        jsonfile::write_json_protected(&file, &started, true).unwrap();
        // 오래 걸리는 설치가 처음 읽어 둔 사본
        let mut held = read_at("t1", &file).unwrap();
        // 그 사이 사용자가 이름·메모리·꾸미기를 바꿨다
        let mut edited = held.clone();
        edited.name = "바꾼 이름".into();
        edited.settings.max_ram = Some(6144);
        edited.look = Some(look(Some("forest"), None, None));
        jsonfile::write_json_protected(&file, &edited, true).unwrap();
        // 설치가 끝나면서 version_id만 바꿔 저장한다
        update_at(&mut held, &file, |c| c.version_id = Some("1.20.1-forge-47.2.0".into())).unwrap();
        let after = read_at("t1", &file).unwrap();
        assert_eq!(after.version_id.as_deref(), Some("1.20.1-forge-47.2.0"));
        assert_eq!(after.name, "바꾼 이름");
        assert_eq!(after.settings.max_ram, Some(6144));
        assert_eq!(after.look, Some(look(Some("forest"), None, None)));
        // 가진 사본도 최신 모습으로 맞춰진다
        assert_eq!(held.name, "바꾼 이름");
        // 디스크에 파일이 없으면 가진 것을 기준으로 쓴다
        let _ = std::fs::remove_dir_all(&dir);
        let mut fresh = started.clone();
        update_at(&mut fresh, &file, |c| c.version_id = Some("x".into())).unwrap();
        assert_eq!(read_at("t1", &file).unwrap().name, "처음 이름");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // B7: 플레이 시간 더하기와 이름 바꾸기가 동시에 일어나도 서로 덮어쓰지 않는다 (잠금 없이는 둘 중 하나가 자주 사라졌다)
    #[test]
    fn concurrent_modify_does_not_lose_updates() {
        let dir = std::env::temp_dir().join(format!("mlw-inst-conc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(INFO_FILE);
        let started = Instance { id: "t2".into(), name: "n0".into(), mc_version: "1.20.1".into(), loader: "vanilla".into(), ..Default::default() };
        jsonfile::write_json_protected(&file, &started, true).unwrap();
        let (f1, f2) = (file.clone(), file.clone());
        let t1 = std::thread::spawn(move || (0..100).for_each(|_| drop(modify_at("t2", &f1, |i| i.play_seconds += 1).unwrap())));
        let t2 = std::thread::spawn(move || (0..100).for_each(|n| drop(modify_at("t2", &f2, |i| i.name = format!("n{n}")).unwrap())));
        t1.join().unwrap();
        t2.join().unwrap();
        let after = read_at("t2", &file).unwrap();
        assert_eq!(after.play_seconds, 100);
        assert_eq!(after.name, "n99");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn drawn_icon_accepts_only_small_png_data() {
        let ok = format!("data:image/png;base64,{}", "iVBORw0KGgo".repeat(100));
        assert!(drawn_icon_ok(&ok));
        // PNG가 아닌 data·https·다른 글자·너무 큰 것은 안 된다
        assert!(!drawn_icon_ok("data:image/webp;base64,AAAA"));
        assert!(!drawn_icon_ok("data:image/jpeg;base64,AAAA"));
        assert!(!drawn_icon_ok("https://cdn.modrinth.com/a.png"));
        assert!(!drawn_icon_ok("data:image/png;base64,AA AA"));
        assert!(!drawn_icon_ok("data:image/png;base64,<script>"));
        assert!(!drawn_icon_ok(&format!("data:image/png;base64,{}", "A".repeat(150_000))));
        assert!(!drawn_icon_ok(""));
    }

    #[test]
    fn look_keeps_only_known_values() {
        // 정해진 값은 그대로, 색은 소문자로
        assert_eq!(look(Some("forest"), None, Some("dark")).cleaned(), Some(look(Some("forest"), None, Some("dark"))));
        assert_eq!(look(Some("custom"), Some("#AABBCC"), None).cleaned(), Some(look(Some("custom"), Some("#aabbcc"), None)));
        assert_eq!(look(Some("fromBg"), None, None).cleaned(), Some(look(Some("fromBg"), None, None)));
        for p in ["overworld", "nether", "end", "fromSkin"] {
            assert_eq!(look(Some(p), Some("#aabbcc"), None).cleaned(), Some(look(Some(p), None, None)), "{p}");
            // custom이 아니면 색은 버린다
        }
        // 이상한 값은 버리고, 남는 게 없으면 None
        assert_eq!(look(Some("red"), Some("#fff"), Some("system")).cleaned(), None);
        assert_eq!(look(Some("custom"), Some("red"), None).cleaned(), None); // custom인데 색이 이상하면 palette도 버린다
        assert_eq!(look(Some("custom"), Some("#12345"), Some("light")).cleaned(), Some(look(None, None, Some("light"))));
        assert_eq!(look(Some("gold"), Some("#aabbcc"), None).cleaned(), Some(look(Some("gold"), None, None))); // custom이 아니면 색은 버린다
        assert_eq!(Look::default().cleaned(), None);
    }

    #[test]
    fn look_json_from_a_hand_edited_file() {
        let i: Instance = serde_json::from_value(json!({ "look": { "palette": 5, "theme": "dark" } })).unwrap_or_default();
        // 값 모양이 틀리면 칸 전체를 읽지 못해도 인스턴스는 열린다 (default)
        assert!(i.look.is_none() || i.look.clone().unwrap().cleaned().is_some());
        let ok: Instance = serde_json::from_value(json!({ "look": { "palette": "torch", "evil": "x" } })).unwrap();
        assert_eq!(ok.look.and_then(Look::cleaned), Some(look(Some("torch"), None, None)));
    }

    #[test]
    fn instance_overrides() {
        let g = crate::game::settings::defaults();
        // 아무것도 안 적으면 전체 설정 그대로
        let base = effective_settings(&g, &Overrides::default());
        assert_eq!(base["width"], g["width"]);
        let o = clean_overrides(&json!({ "width": 1920, "height": 99999, "fullScreen": true, "jvmArgs": "-Dx=1", "unknown": 1, "javaPath": null }));
        assert_eq!((o.width, o.height, o.full_screen), (Some(1920), Some(4320), Some(true))); // 범위를 넘으면 잘린다
        assert!(o.max_ram.is_none() && o.java_path.is_none());
        let e = effective_settings(&g, &o);
        assert_eq!((e["width"].as_i64(), e["fullScreen"].as_bool(), e["maxRam"].as_i64()), (Some(1920), Some(true), base["maxRam"].as_i64())); // 메모리 상한은 PC마다 달라서 덮어쓰지 않은 결과와 비교한다
                                                                                                                                               // 최대 메모리만 따로 정하면 최소도 따라간다
        let m = clean_overrides(&json!({ "maxRam": 2048 }));
        let e = effective_settings(&g, &m);
        assert_eq!((e["maxRam"].as_i64(), e["minRam"].as_i64()), (Some(2048), Some(2048)));
        // 서버 주소는 따로 검사한다: 이상한 값은 버리고 나머지 설정은 지키며, 전체 설정의 참·거짓 autoConnect와 섞이지 않는다
        let a = clean_overrides(&json!({ "autoConnect": " play.example.com:25565 ", "width": 1000 }));
        assert_eq!((a.auto_connect.as_deref(), a.width), (Some("play.example.com:25565"), Some(1000)));
        assert!(clean_overrides(&json!({ "autoConnect": "bad host!", "width": 1000 })).auto_connect.is_none());
        let mut g2 = g.clone();
        g2["autoConnect"] = true.into();
        assert_eq!(effective_settings(&g2, &a)["autoConnect"], true);
        for ok in ["a.b", "a.b:25565", "localhost", "1.2.3.4:1"] {
            assert!(clean_server_address(ok).is_some(), "{ok}");
        }
        for bad in ["", "a b", "a..b", ".a", "a.", "a:0", "a:70000", "a:", "a:b", "a/b", "http://a"] {
            assert!(clean_server_address(bad).is_none(), "{bad}");
        }
        // 저장한 모양에는 정한 항목만 남는다
        assert_eq!(serde_json::to_value(&m).unwrap(), json!({ "maxRam": 2048 }));
    }

    #[test]
    fn command_overrides() {
        let mut g = crate::game::settings::defaults();
        g["preLaunchCmd"] = "echo global".into();
        g["envVars"] = "A=1".into();
        // 안 적으면 전체 설정을 따른다
        let none = effective_settings(&g, &Overrides::default());
        assert_eq!((none["preLaunchCmd"].clone(), none["envVars"].clone()), (json!("echo global"), json!("A=1")));
        // 적으면 이 인스턴스만 바뀐다. 빈 글자는 "이 인스턴스는 쓰지 않음"
        let o = clean_overrides(&json!({ "preLaunchCmd": " echo mine ", "postExitCmd": "a\nb", "wrapperCmd": "\"x", "envVars": "" }));
        assert_eq!((o.pre_launch_cmd.as_deref(), o.post_exit_cmd.as_deref(), o.wrapper_cmd.as_deref(), o.env_vars.as_deref()), (Some("echo mine"), Some(""), Some(""), Some("")));
        let e = effective_settings(&g, &o);
        assert_eq!((e["preLaunchCmd"].clone(), e["envVars"].clone()), (json!("echo mine"), json!("")));
        // 파일에 직접 적힌 이상한 값도 실행 직전 effective_settings에서 다시 걸러진다
        let raw = Overrides { pre_launch_cmd: Some("a\nb".into()), env_vars: Some("JAVA_TOOL_OPTIONS=-javaagent:x".into()), ..Default::default() };
        let e = effective_settings(&g, &raw);
        assert_eq!((e["preLaunchCmd"].clone(), e["envVars"].clone()), (json!(""), json!("")));
    }

    #[test]
    fn version_check() {
        assert!(check_version("1.20.1", "forge", "47.4.26").is_ok() && check_version("1.21", "vanilla", "").is_ok());
        assert!(check_version("1.20.1", "forge", "").is_err() && check_version("../x", "vanilla", "").is_err() && check_version("1.20.1", "bad", "1").is_err());
    }

    #[test]
    fn server_instance_is_optional() {
        assert!(!should_create_server(false, "full")); // 새로 설치한 사람
        assert!(!should_create_server(false, "none")); // 지운 사람
        assert!(should_create_server(false, "look")); // 예전 버전에서 업데이트한 사람
        assert!(should_create_server(true, "none")); // 1.x에서 옮겨 온 폴더가 있다
    }

    #[test]
    fn ids_and_versions() {
        assert!(safe_id("rpg-server") && safe_id("a1") && !safe_id("-a") && !safe_id("A") && !safe_id("a/b") && !safe_id(""));
        assert!(safe_version("1.20.1") && safe_version("47.4.26") && safe_version("0.16.14+build.1") && safe_version("24w14a"));
        assert!(!safe_version("../x") && !safe_version("1..2") && !safe_version("") && !safe_version("a b") && !safe_version("a/b"));
        assert_eq!(make_id("All the Mods 9!", &|_| false), "all-the-mods-9");
        assert_eq!(make_id("내 인스턴스", &|_| false), "instance");
        assert_eq!(make_id("Test", &|c| c == "test" || c == "test-2"), "test-3");
        assert_eq!(clean_name("  a\tb  ").unwrap(), "ab");
        assert!(clean_name("   ").is_none());
    }
}
