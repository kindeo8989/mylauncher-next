// 런처 설정(게임 해상도, 메모리, Java 등)을 검사하고 파일로 저장·읽는다 (기존 game/config/settings.js).
// 설정 파일은 사용자가 직접 고칠 수도 있어서, 읽을 때마다 값을 다시 검사하고 이상하면 기본값으로 되돌린다.
// 파일 위치와 모양은 기존 런처와 같다: <데이터 폴더>\launcher-settings.json
use crate::core::{jsonfile, paths};
use serde_json::{json, Map, Value};

pub const DEFAULT_MAX_RAM: i64 = 4096;
const LEGACY_MIN_RAM: i64 = 1024;
pub const RAM_STEP: i64 = 512;
pub const RAM_FLOOR: i64 = 1024;
pub const MAX_RAM_FLOOR: i64 = 2048;
pub const RECOMMENDED_RAM: i64 = 4096;
const RESERVED_RAM: i64 = 4096;
pub const DEFAULT_JVM_ARGS: &str = "-XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M";
const LEGACY_JVM_ARGS: &str = "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200";
const MAX_JVM_ARGS_LENGTH: usize = 1000;

pub fn defaults() -> Value {
    let mut d = json!({
        "closeOnLaunch": false, "closeToTray": false, "hideToTray": false, "minimizeOnLaunch": false,
        "preLaunchCmd": "", "postExitCmd": "", "wrapperCmd": "", "envVars": "", "backupKeep": DEFAULT_BACKUP_KEEP,
        "width": 854, "height": 480, "fullScreen": false, "autoConnect": false, "autoConnectOnlyOnline": true, "syncGameLanguage": true, "gpuHighPerf": false,
        "optMusic": 0, "optVolume": 100, "optTutorialOff": true, "optAutoJumpOff": true, "optSkipMpWarning": true, "optNarratorOff": true,
        "playAfterUpdate": false, "backupWorlds": false, "backupNoticeSeen": false,
        "maxRam": DEFAULT_MAX_RAM, "minRamAuto": true, "minRam": DEFAULT_MAX_RAM,
        "javaPath": null, "javaPaths": {}, "jvmArgs": DEFAULT_JVM_ARGS, "previewChannel": false,
        "autoCheckUpdate": true, "updateCheckMinutes": DEFAULT_UPDATE_CHECK_MINUTES, "lastSeenVersion": null, "downloadParallel": DEFAULT_DOWNLOAD_PARALLEL,
        "proxyEnabled": false, "proxyAddress": "", "connectTimeoutSec": DEFAULT_CONNECT_TIMEOUT, "stallTimeoutSec": DEFAULT_STALL_TIMEOUT, "downloadLimitMB": 0
    });
    merge(&mut d, normalize_home_bg(&Map::new()));
    merge(&mut d, json!({ "optMouseSens": 100, "optInvertMouse": false, "optFov": 70, "optGuiScale": 0, "dedupOffered": false }));
    merge(&mut d, json!({ "dedupNew": true, "multiGame": true, "e4mcAgreed": false, "modCheck": true, "timeMachine": true }));
    d
}

// json! 하나에 항목이 너무 많으면 컴파일러 한계를 넘어서, 홈 배경 값은 따로 만들어 합친다
fn merge(into: &mut Value, more: Value) {
    if let (Some(a), Value::Object(b)) = (into.as_object_mut(), more) {
        a.extend(b);
    }
}

// 배경 id는 모양만 본다. 목록에 없는 id는 화면이 기본 배경으로 보이고, 지울 때는 home/background.rs가 비운다
// (게임 폴더가 잠깐 없을 때 고른 값이 지워지지 않게 여기서 파일을 확인하지 않는다)
fn normalize_home_bg(s: &Map<String, Value>) -> Value {
    let g = |k: &str| s.get(k).cloned().unwrap_or(Value::Null);
    json!({
        "homeBg": s.get("homeBg").and_then(|v| v.as_str()).filter(|v| crate::home::background::safe_id(v)).unwrap_or(""),
        "homeBgDim": clamp_int(&g("homeBgDim"), 0, MAX_BG_DIM, DEFAULT_BG_DIM),
        "homeBgFit": if g("homeBgFit") == "contain" { "contain" } else { "cover" },
        "homeBgMotion": s.get("homeBgMotion") != Some(&Value::Bool(false)),
        "homeBgSound": s.get("homeBgSound") == Some(&Value::Bool(true)),
        "homeBgVolume": clamp_int(&g("homeBgVolume"), 0, 100, DEFAULT_BG_VOLUME),
        // 다른 프로그램을 쓸 때: 일시정지(기본) / 소리만 끄기 / 계속
        "homeBgAway": match g("homeBgAway").as_str() { Some("mute") => "mute", Some("play") => "play", _ => "pause" },
        "homeBgBattery": s.get("homeBgBattery") != Some(&Value::Bool(false)), // 배터리로 쓸 때 멈추기
        // 시간대별 분위기 (설정 > 테마 > 시간대). 끄면 아래 값은 쓰지 않는다
        "lookByTime": s.get("lookByTime") == Some(&Value::Bool(true)),
        "lookTimes": normalize_look_times(s.get("lookTimes")),
    })
}

// 시간대 이름 (화면 src/lib/settings/lookTime.ts의 PERIODS와 같다)
pub const LOOK_PERIODS: [&str; 4] = ["dawn", "day", "dusk", "night"];

// 시간대마다 { bg?: 배경 id, dim?: 0~60, theme?: "light"|"dark" }. 정해진 칸·값만 남긴다 (칸이 없으면 전체 설정을 따른다)
fn normalize_look_times(raw: Option<&Value>) -> Value {
    let mut out = Map::new();
    for period in LOOK_PERIODS {
        let src = raw.and_then(|v| v.get(period)).and_then(|v| v.as_object());
        let mut one = Map::new();
        if let Some(src) = src {
            if let Some(bg) = src.get("bg").and_then(|v| v.as_str()).filter(|v| crate::home::background::safe_id(v)) {
                one.insert("bg".into(), bg.into());
            }
            if let Some(dim) = src.get("dim").and_then(|v| v.as_i64()) {
                one.insert("dim".into(), dim.clamp(0, MAX_BG_DIM).into());
            }
            if let Some(theme) = src.get("theme").and_then(|v| v.as_str()).filter(|v| matches!(*v, "light" | "dark")) {
                one.insert("theme".into(), theme.into());
            }
        }
        out.insert(period.into(), Value::Object(one));
    }
    Value::Object(out)
}

// 월드 백업을 몇 개 남기는지 (0이면 지우지 않고 모두 남긴다). 화면의 목록(RunPanel)과 같다.
pub const BACKUP_KEEP_CHOICES: [i64; 5] = [2, 3, 5, 10, 0];
pub const DEFAULT_BACKUP_KEEP: i64 = 2;

// 런처 업데이트를 켜 두는 동안 확인하는 간격(분). 화면의 목록(SettingsPage)과 같다.
pub const UPDATE_CHECK_CHOICES: [i64; 4] = [15, 30, 60, 180];
pub const DEFAULT_UPDATE_CHECK_MINUTES: i64 = 30;

// 네트워크 설정 (설정 > 네트워크)
pub const DEFAULT_CONNECT_TIMEOUT: i64 = 10; // 서버에 연결하는 데 기다리는 시간(초)
pub const DEFAULT_STALL_TIMEOUT: i64 = 30; // 받는 중 데이터가 안 오면 멈췄다고 보는 시간(초)
pub const MAX_DOWNLOAD_LIMIT_MB: i64 = 1000; // 0이면 제한 없음

// 홈 배경 (설정 > 모양). 파일은 home/background.rs가 맡는다
pub const DEFAULT_BG_DIM: i64 = 20; // 배경을 어둡게 하는 정도(%)
pub const MAX_BG_DIM: i64 = 60;
pub const DEFAULT_BG_VOLUME: i64 = 30;

// 프록시 주소를 "http://주소:포트" 모양으로 맞춘다. 맞지 않으면 None.
// http·https 프록시만 받고, 아이디·비밀번호는 설정 파일에 그대로 남기 싫어서 받지 않는다.
pub fn normalize_proxy(v: &Value) -> Option<String> {
    let raw = v.as_str()?.trim();
    if raw.is_empty() || raw.len() > 200 || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let text = if raw.contains("://") { raw.to_string() } else { format!("http://{raw}") };
    let url = reqwest::Url::parse(&text).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() || !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    let host = url.host_str()?;
    // 포트를 안 적으면 http는 80, https는 443으로 짐작하지 않고 그대로 둔다 (프록시는 보통 포트가 따로 있다)
    Some(match url.port() {
        Some(p) => format!("{}://{host}:{p}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

// 한 번에 받는 파일 수 (설정 "동시에 받는 파일 수")
pub const DEFAULT_DOWNLOAD_PARALLEL: i64 = 20;
pub const MIN_DOWNLOAD_PARALLEL: i64 = 0; // 0이면 제한 없음 (받을 파일을 전부 한꺼번에)
pub const MAX_DOWNLOAD_PARALLEL: i64 = 64;

// 월드 백업을 남길 개수 (0이면 모두 남긴다)
pub fn backup_keep() -> usize {
    match load()["backupKeep"].as_i64().unwrap_or(DEFAULT_BACKUP_KEEP) {
        0 => usize::MAX,
        n => n as usize,
    }
}

// 새로 받는 모드·팩도 같은 파일이 저장돼 있으면 하드 링크로 합친다 (game/setup/dedup.rs)
pub fn dedup_new() -> bool {
    load()["dedupNew"] != false
}

pub fn download_parallel() -> usize {
    load()["downloadParallel"].as_i64().unwrap_or(DEFAULT_DOWNLOAD_PARALLEL) as usize
}

// 정수를 범위 안으로 맞춘다. 숫자가 아니면 기본값.
fn clamp_int(v: &Value, min: i64, max: i64, fallback: i64) -> i64 {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) if !s.trim().is_empty() => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    match n {
        Some(n) if n.is_finite() => (n.round() as i64).clamp(min, max),
        _ => fallback,
    }
}

// 이 PC에서 최대 메모리로 정할 수 있는 가장 큰 값(MB): 전체 메모리에서 윈도우 몫을 뺀 것.
pub fn ram_ceiling(total: i64) -> i64 {
    MAX_RAM_FLOOR.max(((total - RESERVED_RAM) as f64 / RAM_STEP as f64).floor() as i64 * RAM_STEP)
}

// 모드 목록의 권장 메모리(2048~32768MB 정수만)
pub fn recommended_memory_of(manifest: &Value) -> Option<i64> {
    let v = &manifest["recommendedMemoryMb"];
    let n = if v.is_i64() || v.is_u64() {
        v.as_i64()?
    } else {
        let f = v.as_f64()?;
        if f.fract() != 0.0 {
            return None;
        }
        f as i64
    };
    (2048..=32768).contains(&n).then_some(n)
}

// 게임 시작 전 메모리 안내: 최대 메모리가 권장값보다 작고, 이 PC에서 더 올릴 수 있을 때만.
pub fn memory_advice(recommended: Option<i64>, max_ram: i64, total: i64) -> Value {
    let Some(rec) = recommended else { return Value::Null };
    if max_ram >= rec {
        return Value::Null;
    }
    let ceiling = ram_ceiling(total);
    let target = ((rec as f64 / RAM_STEP as f64).ceil() as i64 * RAM_STEP).min(ceiling);
    if target <= max_ram {
        return Value::Null;
    }
    json!({ "recommended": rec, "current": max_ram, "target": target, "limited": target < rec })
}

// 모드가 많을수록 메모리가 더 필요하다 (어림값). 모드팩이 권장값을 알려 주지 않을 때(Modrinth·CurseForge·가져온 모드팩) 이 값을 쓴다.
pub fn ram_for_mods(n: usize) -> i64 {
    if n >= 300 {
        8192
    } else if n >= 150 {
        6144
    } else {
        4096
    }
}

// 모드팩을 처음 시작할 때 메모리를 정하는 창에 보일 값. 권장값은 모드팩이 알려 준 값(FTB), 없으면 모드 수로 어림한다.
// 이 PC의 상한(ram_ceiling)을 넘지 않는다. estimated가 참이면 화면에 "모드 N개 기준 추정값"이라고 적는다.
pub fn first_ram_plan(recommended: Option<i64>, mods: usize, current: i64, total: i64) -> Value {
    let estimated = recommended.is_none();
    let rec = recommended.unwrap_or_else(|| ram_for_mods(mods));
    let ceiling = ram_ceiling(total);
    let target = ((rec as f64 / RAM_STEP as f64).ceil() as i64 * RAM_STEP).clamp(MAX_RAM_FLOOR, ceiling);
    json!({
        "recommended": rec, "target": target, "current": current, "estimated": estimated, "modCount": mods, "limited": target < rec,
        "range": { "totalRam": total, "ramStep": RAM_STEP, "floor": MAX_RAM_FLOOR, "ceiling": ceiling, "recommendedRam": target },
    })
}

fn normalize_ram(v: &Value, total: i64, fallback: i64, floor: i64) -> i64 {
    let ceiling = floor.max(ram_ceiling(total));
    let n = clamp_int(v, floor, ceiling, fallback.min(ceiling));
    ((n as f64 / RAM_STEP as f64).round() as i64) * RAM_STEP
}

// Java 실행 파일 경로: 드라이브 글자로 시작하는 절대 경로의 java.exe / javaw.exe만 인정한다.
pub fn normalize_java_path(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    if s.len() > 500 || s.chars().any(|c| (c as u32) < 0x20 || c == '"') {
        return None;
    }
    if s.starts_with("\\\\") || s.starts_with("//") || s.starts_with("\\/") || s.starts_with("/\\") {
        return None; // 네트워크 경로는 받지 않는다
    }
    let b = s.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !(b[2] == b'\\' || b[2] == b'/') {
        return None;
    }
    let base = s.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    matches!(base.as_str(), "java" | "javaw" | "java.exe" | "javaw.exe").then(|| s.to_string())
}

// 버전별 Java 칸: 마인크래프트가 필요로 하는 Java 버전이 8·17·21·25 중 어느 칸에 드는지 (8 이하 → 8, 17 이하 → 17, 21 이하 → 21, 그 위 → 25)
pub const JAVA_SLOTS: [u32; 4] = [8, 17, 21, 25];

pub fn java_slot(need: u32) -> u32 {
    match need {
        0..=8 => 8,
        9..=17 => 17,
        18..=21 => 21,
        _ => 25,
    }
}

// 칸 목록 {"8": 경로, ...}: 모르는 칸·이상한 경로는 버린다
fn normalize_java_paths(v: &Value) -> Value {
    let mut out = Map::new();
    if let Some(o) = v.as_object() {
        for slot in JAVA_SLOTS {
            if let Some(p) = o.get(&slot.to_string()).and_then(normalize_java_path) {
                out.insert(slot.to_string(), Value::String(p));
            }
        }
    }
    Value::Object(out)
}

// 게임에 쓸 Java를 고르는 재료. 순서: 인스턴스 설정에서 따로 고른 Java → 필요한 버전의 칸 → 예전에 고른 Java(모든 버전용).
// 아무것도 없거나 맞지 않으면 쓰는 쪽(java::ensure_java)이 런처 전용 Java로 넘어간다.
#[derive(Default, Clone)]
pub struct JavaPrefs {
    pub instance: Option<String>,
    pub slots: std::collections::BTreeMap<u32, String>,
    pub legacy: Option<String>,
}

impl JavaPrefs {
    // global은 settings::load()의 결과, instance는 인스턴스 설정의 Java 경로
    pub fn new(global: &Value, instance: Option<String>) -> JavaPrefs {
        let slots = JAVA_SLOTS.iter().filter_map(|s| Some((*s, global["javaPaths"][s.to_string()].as_str()?.to_string()))).collect();
        JavaPrefs { instance: instance.and_then(|p| normalize_java_path(&Value::String(p))), slots, legacy: global["javaPath"].as_str().map(String::from) }
    }

    pub fn for_need(&self, need: u32) -> Option<String> {
        self.instance.clone().or_else(|| self.slots.get(&java_slot(need)).cloned()).or_else(|| self.legacy.clone())
    }
}

const BLOCKED_JVM: [&str; 10] = [
    "-xx:onerror",
    "-xx:onoutofmemoryerror",
    "-xx:vmoptionsfile",
    "-xx:flags",
    "-xx:errorfile",
    "-xx:heapdumppath",
    "-xx:logfile",
    "-xx:arguments",
    "-xx:sharedarchivefile",
    "-xx:sharedclasslistfile",
];

fn allowed_jvm(arg: &str) -> bool {
    [crate::re!(r"^-XX:[+-]?[A-Za-z0-9_]+(=[A-Za-z0-9_.,+-]+)?$"), crate::re!(r"^-Xss[0-9]+[kKmMgG]?$"), crate::re!(r"(?i)^-Xm[sx]")].iter().any(|r| r.is_match(arg))
}

// 허용 목록 모양이 아니거나 막는 목록에 있으면 true.
pub fn is_blocked_jvm_arg(arg: &str) -> bool {
    let lower = arg.to_lowercase();
    let hits = |s: &str| BLOCKED_JVM.iter().any(|n| s == *n || (s.starts_with(n) && matches!(s.as_bytes().get(n.len()), Some(b':' | b'=' | b'/'))));
    if hits(&lower) {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("-xx:+").or_else(|| lower.strip_prefix("-xx:-")) {
        let bare = format!("-xx:{rest}");
        if BLOCKED_JVM.iter().any(|n| bare == *n || bare.starts_with(&format!("{n}="))) {
            return true;
        }
    }
    !allowed_jvm(arg)
}

fn remove_blocked_jvm_args(text: &str) -> String {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if !parts.iter().any(|p| is_blocked_jvm_arg(p)) {
        return text.to_string();
    }
    parts.into_iter().filter(|p| !is_blocked_jvm_arg(p)).collect::<Vec<_>>().join(" ")
}

pub fn parse_jvm_args(text: &str) -> Vec<String> {
    let re = crate::re!(r"^-[A-Za-z0-9:+=._,\-/]+$");
    let cut: String = text.chars().take(MAX_JVM_ARGS_LENGTH).collect();
    cut.split_whitespace().filter(|a| re.is_match(a) && !a.to_lowercase().starts_with("-xms") && !a.to_lowercase().starts_with("-xmx") && !is_blocked_jvm_arg(a)).map(String::from).collect()
}

// 어떤 값이 들어와도 항상 올바른 설정 모양으로 만들어 돌려준다.
pub fn normalize(raw: &Value, total: i64) -> Value {
    let empty = Map::new();
    let s = raw.as_object().unwrap_or(&empty);
    let g = |k: &str| s.get(k).cloned().unwrap_or(Value::Null);
    let t = |k: &str| s.get(k) == Some(&Value::Bool(true));
    let on = |k: &str| s.get(k) != Some(&Value::Bool(false));
    let max_ram = normalize_ram(&g("maxRam"), total, DEFAULT_MAX_RAM, MAX_RAM_FLOOR);
    let min_ram_auto = match s.get("minRamAuto") {
        Some(Value::Bool(b)) => *b,
        _ => !s.contains_key("minRam") || s.get("minRam").and_then(|v| v.as_i64()) == Some(LEGACY_MIN_RAM),
    };
    let min_ram = if min_ram_auto { max_ram } else { normalize_ram(&g("minRam"), total, LEGACY_MIN_RAM, RAM_FLOOR).min(max_ram) };
    let jvm = match s.get("jvmArgs") {
        Some(Value::String(j)) if j != LEGACY_JVM_ARGS => remove_blocked_jvm_args(&j.chars().take(MAX_JVM_ARGS_LENGTH).collect::<String>()),
        _ => DEFAULT_JVM_ARGS.to_string(),
    };
    let ver_re = crate::re!(r"^[0-9A-Za-z.+-]{1,40}$");
    let last_seen = s.get("lastSeenVersion").and_then(|v| v.as_str()).filter(|v| ver_re.is_match(v)).map(String::from);
    let mut out = json!({
        "closeOnLaunch": t("closeOnLaunch"),
        "closeToTray": t("closeToTray"),
        "hideToTray": t("hideToTray") && !t("closeOnLaunch"),
        "minimizeOnLaunch": t("minimizeOnLaunch") && !t("closeOnLaunch") && !t("hideToTray"), // 닫기·트레이로 숨기기·최소화는 하나만
        // 게임 시작 전·후 명령, Java 앞에 붙일 명령, 환경 변수 (직접 적은 값만. 검사는 game/play/hooks.rs)
        "preLaunchCmd": crate::game::hooks::clean_command(&g("preLaunchCmd")),
        "postExitCmd": crate::game::hooks::clean_command(&g("postExitCmd")),
        "wrapperCmd": crate::game::hooks::clean_wrapper(&g("wrapperCmd")),
        "envVars": crate::game::hooks::clean_env(&g("envVars")),
        "backupKeep": g("backupKeep").as_i64().filter(|n| BACKUP_KEEP_CHOICES.contains(n)).unwrap_or(DEFAULT_BACKUP_KEEP),
        "width": clamp_int(&g("width"), 320, 7680, 854),
        "height": clamp_int(&g("height"), 240, 4320, 480),
        "fullScreen": t("fullScreen"),
        "gpuHighPerf": t("gpuHighPerf"), // 노트북에서 게임을 고성능(외장) 그래픽으로 켜기 (game/play/gpu.rs)
        "autoConnect": t("autoConnect"),
        "autoConnectOnlyOnline": s.get("autoConnectOnlyOnline") != Some(&Value::Bool(false)), // 기본 켜짐: 서버가 켜져 있을 때만 바로 접속
        "syncGameLanguage": s.get("syncGameLanguage") != Some(&Value::Bool(false)), // 기본 켜짐. 켜면 게임을 켤 때 options.txt의 언어를 런처 언어(한국어)로 맞춘다
        // 새 인스턴스 기본 옵션 (기본 켜짐)
        "optMusic": clamp_int(&g("optMusic"), 0, 100, 0), "optVolume": clamp_int(&g("optVolume"), 0, 100, 100), "optTutorialOff": on("optTutorialOff"),
        "optAutoJumpOff": on("optAutoJumpOff"), "optSkipMpWarning": on("optSkipMpWarning"), "optNarratorOff": on("optNarratorOff"),
        "playAfterUpdate": t("playAfterUpdate"),
        "backupWorlds": t("backupWorlds"),
        "backupNoticeSeen": t("backupNoticeSeen"),
        "maxRam": max_ram,
        "minRamAuto": min_ram_auto,
        "minRam": min_ram,
        "javaPath": normalize_java_path(&g("javaPath")),
        "javaPaths": normalize_java_paths(&g("javaPaths")),
        "jvmArgs": jvm,
        "previewChannel": t("previewChannel"),
        "autoCheckUpdate": match s.get("autoCheckUpdate") { None | Some(Value::Null) => true, Some(v) => v == &Value::Bool(true) },
        "updateCheckMinutes": g("updateCheckMinutes").as_i64().filter(|m| UPDATE_CHECK_CHOICES.contains(m)).unwrap_or(DEFAULT_UPDATE_CHECK_MINUTES),
        "lastSeenVersion": last_seen,
        "downloadParallel": clamp_int(&g("downloadParallel"), MIN_DOWNLOAD_PARALLEL, MAX_DOWNLOAD_PARALLEL, DEFAULT_DOWNLOAD_PARALLEL),
        "proxyEnabled": t("proxyEnabled"),
        "proxyAddress": normalize_proxy(&g("proxyAddress")).unwrap_or_default(),
        "connectTimeoutSec": clamp_int(&g("connectTimeoutSec"), 5, 60, DEFAULT_CONNECT_TIMEOUT),
        "stallTimeoutSec": clamp_int(&g("stallTimeoutSec"), 10, 120, DEFAULT_STALL_TIMEOUT),
        "downloadLimitMB": clamp_int(&g("downloadLimitMB"), 0, MAX_DOWNLOAD_LIMIT_MB, 0),
    });
    merge(&mut out, normalize_home_bg(s));
    merge(&mut out, json!({ "e4mcAgreed": t("e4mcAgreed"), "modCheck": on("modCheck"), "timeMachine": on("timeMachine") })); // modCheck: 실행 전 모드 확인 (mods/check/conflicts.rs)
                                                                                                                             // 친구와 같이 하기(e4mc 중계 서버)에 동의함 (mods/e4mc.rs)
                                                                                                                             // 새 인스턴스를 처음 켤 때 한 번 넣는 마우스·화면 값 (게임 기본값과 같으면 넣지 않는다. game/options.rs first_option_lines)
    merge(
        &mut out,
        json!({ "optMouseSens": clamp_int(&g("optMouseSens"), 0, 200, 100), "optInvertMouse": t("optInvertMouse"), "optFov": clamp_int(&g("optFov"), 30, 110, 70), "optGuiScale": clamp_int(&g("optGuiScale"), 0, 4, 0) }),
    );
    // 런처 업데이트 뒤 "같은 파일 합치기"를 한 번 권했는지 (lib/play/playFlow.ts offerDedup)
    merge(&mut out, json!({ "dedupOffered": t("dedupOffered") }));
    merge(&mut out, json!({ "dedupNew": on("dedupNew"), "multiGame": on("multiGame") })); // multiGame: 다른 인스턴스 게임 같이 켜기 (game/session.rs) // 새로 받는 모드도 같은 파일이 있으면 받지 않고 합치기 (game/setup/dedup.rs)
    out
}

// 화면에서 보낸 바뀐 항목을 합친다. Java 경로는 화면이 보내도 무시한다 ("Java 고르기"로만 바꾼다).
pub fn apply_changes(current: &Value, changes: &Value, total: i64) -> Value {
    let mut merged = current.as_object().cloned().unwrap_or_default();
    if let Some(c) = changes.as_object() {
        for (k, v) in c {
            merged.insert(k.clone(), v.clone());
        }
        // "런처 닫기"·"트레이로 숨기기"·"최소화"는 같이 켤 수 없다: 방금 켠 쪽이 이긴다.
        let on = |k: &str| c.get(k) == Some(&Value::Bool(true));
        if on("hideToTray") && !on("closeOnLaunch") {
            merged.insert("closeOnLaunch".into(), Value::Bool(false));
        }
        if on("minimizeOnLaunch") {
            for other in ["closeOnLaunch", "hideToTray"] {
                if !on(other) {
                    merged.insert(other.into(), Value::Bool(false));
                }
            }
        }
    }
    merged.insert("javaPath".into(), current["javaPath"].clone());
    merged.insert("javaPaths".into(), current["javaPaths"].clone());
    normalize(&Value::Object(merged), total)
}

pub fn settings_path() -> std::path::PathBuf {
    paths::user_data().join("launcher-settings.json")
}

pub fn total_ram() -> i64 {
    crate::core::system::total_ram_mb() as i64
}

// 마지막으로 잘 읽거나 저장한 설정. 파일이 순간적으로 안 읽힐 때 읽기용 load()가 기본값 대신 이것을 쓴다.
static LAST_GOOD: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

fn last_good() -> Option<Value> {
    LAST_GOOD.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn remember(v: &Value) {
    *LAST_GOOD.lock().unwrap_or_else(|p| p.into_inner()) = Some(v.clone());
}

// 파일 읽기: 없음(처음 켬)·깨져서 .broken으로 옮긴 것은 기본값으로 Ok, 파일이 있는데 못 읽었으면 Err (깨졌으면 .bak로 되살린다)
fn read_file(file: &std::path::Path, total: i64) -> Result<Value, String> {
    match jsonfile::read_json_protected_status(file) {
        jsonfile::Protected::Ok(raw) => Ok(normalize(&raw, total)),
        jsonfile::Protected::Missing => Ok(normalize(&Value::Null, total)),
        jsonfile::Protected::Unreadable => Err("설정 파일이 있는데 읽지 못했어요.".into()),
    }
}

// 읽기용: 못 읽었으면 마지막으로 잘 읽은 값, 그것도 없으면 기본값
pub fn load() -> Value {
    let total = total_ram();
    match read_file(&settings_path(), total) {
        Ok(v) => {
            remember(&v);
            v
        }
        Err(_) => last_good().unwrap_or_else(|| normalize(&Value::Null, total)),
    }
}

// 바꿔서 저장하려고 읽을 때: 파일이 있는데 못 읽었으면 Err. 이때 기본값에 합쳐 저장하면 설정이 다 날아가므로 저장하지 않는다.
pub fn load_for_save() -> Result<Value, String> {
    let v = read_file(&settings_path(), total_ram())?;
    remember(&v);
    Ok(v)
}

pub fn save(v: &Value) -> Result<(), String> {
    jsonfile::write_json_protected(&settings_path(), v, true)?;
    remember(v);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // 설정 파일이 없거나 깨져 옮긴 것은 기본값으로 저장해도 되지만, 있는데 못 읽은 것은 Err (저장 거부 근거)
    #[test]
    fn read_file_tells_missing_from_unreadable() {
        let dir = std::env::temp_dir().join(format!("mlw-settings-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("launcher-settings.json");
        assert_eq!(read_file(&f, 16384).unwrap()["width"], 854); // 처음 켬: 기본값
        std::fs::write(&f, "{\"width\": 1000}").unwrap();
        assert_eq!(read_file(&f, 16384).unwrap()["width"], 1000);
        std::fs::write(&f, "깨짐").unwrap();
        assert_eq!(read_file(&f, 16384).unwrap()["width"], 854); // 깨져서 .broken으로 옮김: 기본값
        assert!(dir.join("launcher-settings.json.broken").exists());
        std::fs::create_dir_all(&f).unwrap(); // 파일 자리에 폴더: 못 읽음
        assert!(read_file(&f, 16384).is_err());
        assert!(f.is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }

    // 화면의 [기본값으로]는 defaults()에 있는 칸만 돌린다: normalize가 아는 칸이 빠지거나 값이 다르면 안 된다
    #[test]
    fn defaults_cover_every_setting() {
        let (d, n) = (defaults(), normalize(&Value::Null, 16384));
        for (k, v) in n.as_object().unwrap() {
            assert_eq!(d.get(k), Some(v), "{k}");
        }
    }

    #[test]
    fn normalizes_bad_values() {
        let s = normalize(&json!({ "width": "abc", "height": 99999, "maxRam": 3000, "javaPath": "\\\\pc\\java.exe", "jvmArgs": "-XX:+UseG1GC -XX:OnError=calc -Dfoo=bar" }), 16384);
        assert_eq!(s["width"], 854);
        assert_eq!(s["height"], 4320);
        assert_eq!(s["maxRam"], 3072);
        assert_eq!(s["minRam"], 3072); // 자동이면 최대와 같다
        assert_eq!(s["javaPath"], Value::Null);
        assert_eq!(s["jvmArgs"], "-XX:+UseG1GC");
        assert_eq!(s["autoCheckUpdate"], true);
    }

    #[test]
    fn download_parallel_stays_in_range() {
        let get = |v: Value| normalize(&json!({ "downloadParallel": v }), 16384)["downloadParallel"].clone();
        assert_eq!(normalize(&json!({}), 16384)["downloadParallel"], 20); // 기본
        assert_eq!(get(json!(8)), 8);
        assert_eq!(get(json!("12")), 12); // 화면이 글자로 보내도 된다
        assert_eq!(get(json!(0)), 0); // 0은 제한 없음
        assert_eq!(get(json!(-5)), 0);
        assert_eq!(get(json!(1000)), 64);
        assert_eq!(get(json!("abc")), 20);
        // 화면에서 바꾼 값이 합쳐져 저장 모양으로 돌아온다
        assert_eq!(apply_changes(&defaults(), &json!({ "downloadParallel": "30" }), 16384)["downloadParallel"], 30);
    }

    #[test]
    fn network_settings_rules() {
        let n = normalize(&json!({}), 16384);
        assert_eq!(
            (n["proxyEnabled"].clone(), n["proxyAddress"].clone(), n["connectTimeoutSec"].clone(), n["stallTimeoutSec"].clone(), n["downloadLimitMB"].clone()),
            (json!(false), json!(""), json!(10), json!(30), json!(0))
        );
        // 프록시 주소: 주소만 적어도 http://가 붙고, 이상한 것·아이디 비밀번호가 든 것은 버린다
        assert_eq!(normalize_proxy(&json!("127.0.0.1:7890")), Some("http://127.0.0.1:7890".into()));
        assert_eq!(normalize_proxy(&json!(" https://proxy.example.com:8080/ ")), Some("https://proxy.example.com:8080".into())); // 바깥 공백은 지운다
        assert_eq!(normalize_proxy(&json!("proxy .example.com:8080")), None); // 안쪽 공백은 안 된다
        assert_eq!(normalize_proxy(&json!("https://proxy.example.com:8080/")), Some("https://proxy.example.com:8080".into()));
        assert_eq!(normalize_proxy(&json!("socks5://127.0.0.1:1080")), None);
        assert_eq!(normalize_proxy(&json!("http://user:pw@127.0.0.1:8080")), None);
        assert_eq!(normalize_proxy(&json!("http://127.0.0.1:8080/path")), None);
        assert_eq!(normalize_proxy(&json!("")), None);
        assert_eq!(normalize_proxy(&json!(5)), None);
        // 숫자 범위
        let s = apply_changes(&defaults(), &json!({ "connectTimeoutSec": 1, "stallTimeoutSec": "500", "downloadLimitMB": -3, "proxyEnabled": true, "proxyAddress": "나쁜 주소" }), 16384);
        assert_eq!((s["connectTimeoutSec"].clone(), s["stallTimeoutSec"].clone(), s["downloadLimitMB"].clone()), (json!(5), json!(120), json!(0)));
        assert_eq!((s["proxyEnabled"].clone(), s["proxyAddress"].clone()), (json!(true), json!("")));
        // 켜기만 하고 주소가 없어도 저장은 된다 (실제로는 프록시를 쓰지 않는다)
    }

    #[test]
    fn java_path_rules() {
        assert!(normalize_java_path(&json!("C:\\Java\\bin\\javaw.exe")).is_some());
        assert!(normalize_java_path(&json!("\\Java\\bin\\java.exe")).is_none());
        assert!(normalize_java_path(&json!("C:\\evil\\calc.exe")).is_none());
    }

    #[test]
    fn java_slots_and_choice() {
        assert_eq!([8, 16, 17, 18, 21, 22, 25, 30].map(java_slot), [8, 17, 17, 21, 21, 25, 25, 25]);
        let s = normalize(
            &json!({ "javaPath": "C:\\old\\javaw.exe", "javaPaths": { "17": "C:\\j17\\bin\\javaw.exe", "21": "\\\\pc\\java.exe", "99": "C:\\j99\\java.exe", "8": "C:\\evil\\calc.exe" } }),
            16384,
        );
        assert_eq!(s["javaPaths"], json!({ "17": "C:\\j17\\bin\\javaw.exe" })); // 네트워크 경로·모르는 칸·java가 아닌 파일은 버린다
        let p = JavaPrefs::new(&s, None);
        assert_eq!(p.for_need(17).as_deref(), Some("C:\\j17\\bin\\javaw.exe")); // 맞는 칸
        assert_eq!(p.for_need(21).as_deref(), Some("C:\\old\\javaw.exe")); // 칸이 없으면 예전에 고른 Java
        let p = JavaPrefs::new(&s, Some("C:\\inst\\java.exe".into()));
        assert_eq!(p.for_need(17).as_deref(), Some("C:\\inst\\java.exe")); // 인스턴스에서 따로 고른 것이 먼저
        assert_eq!(JavaPrefs::new(&normalize(&json!({}), 16384), None).for_need(8), None);
        // 화면이 보내도 Java 칸은 "고르기"로만 바뀐다
        let next = apply_changes(&s, &json!({ "javaPaths": { "8": "C:\\x\\java.exe" } }), 16384);
        assert_eq!(next["javaPaths"], s["javaPaths"]);
    }

    #[test]
    fn hide_to_tray_turns_off_close_on_launch() {
        let cur = normalize(&json!({ "closeOnLaunch": true }), 16384);
        let next = apply_changes(&cur, &json!({ "hideToTray": true, "javaPath": "C:\\x\\java.exe" }), 16384);
        assert_eq!(next["closeOnLaunch"], false);
        assert_eq!(next["hideToTray"], true);
        assert_eq!(next["javaPath"], Value::Null);
    }

    #[test]
    fn launcher_after_launch_is_one_of_three() {
        let cur = normalize(&json!({ "hideToTray": true }), 16384);
        // 최소화를 켜면 트레이로 숨기기·닫기는 꺼진다
        let next = apply_changes(&cur, &json!({ "minimizeOnLaunch": true }), 16384);
        assert_eq!((next["minimizeOnLaunch"].clone(), next["hideToTray"].clone(), next["closeOnLaunch"].clone()), (json!(true), json!(false), json!(false)));
        // 반대로 닫기를 켜면 최소화가 꺼진다
        let back = apply_changes(&next, &json!({ "closeOnLaunch": true }), 16384);
        assert_eq!((back["closeOnLaunch"].clone(), back["minimizeOnLaunch"].clone()), (json!(true), json!(false)));
        // 파일을 직접 고쳐서 여럿을 켜 둬도 하나만 남는다 (닫기 > 트레이로 숨기기 > 최소화)
        let n = normalize(&json!({ "closeOnLaunch": true, "hideToTray": true, "minimizeOnLaunch": true }), 16384);
        assert_eq!((n["closeOnLaunch"].clone(), n["hideToTray"].clone(), n["minimizeOnLaunch"].clone()), (json!(true), json!(false), json!(false)));
        assert_eq!(normalize(&json!({}), 16384)["minimizeOnLaunch"], false);
    }

    #[test]
    fn command_settings_are_cleaned() {
        let n = normalize(&json!({}), 16384);
        assert_eq!((n["preLaunchCmd"].clone(), n["postExitCmd"].clone(), n["wrapperCmd"].clone(), n["envVars"].clone()), (json!(""), json!(""), json!(""), json!("")));
        let s = apply_changes(&defaults(), &json!({ "preLaunchCmd": "  echo a ", "postExitCmd": "a\nb", "wrapperCmd": "\"x", "envVars": "A=1\nbad\n_JAVA_OPTIONS=-x" }), 16384);
        assert_eq!((s["preLaunchCmd"].clone(), s["postExitCmd"].clone(), s["wrapperCmd"].clone(), s["envVars"].clone()), (json!("echo a"), json!(""), json!(""), json!("A=1")));
    }

    #[test]
    fn home_background_values() {
        let d = normalize(&json!({}), 16384);
        assert_eq!(
            (d["homeBg"].clone(), d["homeBgDim"].clone(), d["homeBgFit"].clone(), d["homeBgMotion"].clone(), d["homeBgSound"].clone(), d["homeBgVolume"].clone()),
            (json!(""), json!(20), json!("cover"), json!(true), json!(false), json!(30))
        );
        let s = apply_changes(&defaults(), &json!({ "homeBg": "../secret", "homeBgDim": 99, "homeBgFit": "stretch", "homeBgVolume": -1 }), 16384);
        assert_eq!((s["homeBg"].clone(), s["homeBgDim"].clone(), s["homeBgFit"].clone(), s["homeBgVolume"].clone()), (json!(""), json!(60), json!("cover"), json!(0)));
        let s = apply_changes(&defaults(), &json!({ "homeBg": "bg-0123", "homeBgFit": "contain", "homeBgSound": true, "homeBgMotion": false }), 16384);
        assert_eq!((s["homeBg"].clone(), s["homeBgFit"].clone(), s["homeBgSound"].clone(), s["homeBgMotion"].clone()), (json!("bg-0123"), json!("contain"), json!(true), json!(false)));
        assert_eq!((d["homeBgAway"].clone(), d["homeBgBattery"].clone()), (json!("pause"), json!(true)));
        // 시간대별 분위기: 꺼진 채로, 시간대 네 칸은 비어 있다
        assert_eq!((d["lookByTime"].clone(), d["lookTimes"].clone()), (json!(false), json!({ "dawn": {}, "day": {}, "dusk": {}, "night": {} })));
        let t = apply_changes(
            &defaults(),
            &json!({ "lookByTime": true, "lookTimes": {
            "dawn": { "bg": "bg-0123", "dim": 99, "theme": "light" },
            "day": { "bg": "../secret", "dim": -5, "theme": "system" },
            "dusk": { "dim": "x", "evil": 1 },
            "night": { "theme": "dark" },
            "noon": { "theme": "dark" }
        } }),
            16384,
        );
        assert_eq!(t["lookByTime"], json!(true));
        assert_eq!(t["lookTimes"], json!({ "dawn": { "bg": "bg-0123", "dim": 60, "theme": "light" }, "day": { "dim": 0 }, "dusk": {}, "night": { "theme": "dark" } }));
        assert_eq!(apply_changes(&defaults(), &json!({ "lookTimes": "nope", "lookByTime": 1 }), 16384)["lookTimes"], d["lookTimes"]);
        let s = apply_changes(&defaults(), &json!({ "homeBgAway": "mute", "homeBgBattery": false }), 16384);
        assert_eq!((s["homeBgAway"].clone(), s["homeBgBattery"].clone()), (json!("mute"), json!(false)));
        assert_eq!(apply_changes(&defaults(), &json!({ "homeBgAway": "nope" }), 16384)["homeBgAway"], json!("pause"));
    }

    #[test]
    fn backup_keep_choices() {
        let get = |v: Value| normalize(&json!({ "backupKeep": v }), 16384)["backupKeep"].clone();
        assert_eq!(normalize(&json!({}), 16384)["backupKeep"], 2); // 기본: 예전과 같다
        assert_eq!((get(json!(5)), get(json!(0)), get(json!(10))), (json!(5), json!(0), json!(10)));
        assert_eq!((get(json!(4)), get(json!(-1)), get(json!("3")), get(json!(null))), (json!(2), json!(2), json!(2), json!(2)));
    }

    #[test]
    fn ram_estimate_boundaries() {
        assert_eq!([0, 149, 150, 299, 300, 900].map(ram_for_mods), [4096, 4096, 6144, 6144, 8192, 8192]);
        // 추정값은 이 PC 상한을 넘지 않는다 (16GB PC의 상한은 12GB, 8GB PC는 4GB)
        let p = first_ram_plan(None, 400, 4096, 16384);
        assert_eq!((p["target"].as_i64(), p["estimated"].as_bool(), p["limited"].as_bool()), (Some(8192), Some(true), Some(false)));
        let small = first_ram_plan(None, 400, 4096, 8192);
        assert_eq!((small["target"].as_i64(), small["limited"].as_bool()), (Some(4096), Some(true)));
        // 모드팩이 알려 준 값(FTB)이 먼저, 추정이 아니다
        let ftb = first_ram_plan(Some(6000), 400, 4096, 32768);
        assert_eq!((ftb["target"].as_i64(), ftb["estimated"].as_bool()), (Some(6144), Some(false)));
    }

    #[test]
    fn memory_advice_rules() {
        assert_eq!(memory_advice(Some(6144), 4096, 16384)["target"], 6144);
        assert_eq!(memory_advice(Some(6144), 8192, 16384), Value::Null);
        assert_eq!(memory_advice(Some(16384), 4096, 8192), Value::Null); // 이 PC 상한(4096)을 이미 씀
        assert_eq!(parse_jvm_args("-Xmx8G -XX:+UseG1GC -Djava.x=1"), vec!["-XX:+UseG1GC"]);
    }
}
