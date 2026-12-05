// 런처 설정(게임 해상도, 메모리, Java 등)을 검사하고 파일로 저장·읽는다 (기존 game/settings.js).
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
    json!({
        "closeOnLaunch": false, "closeToTray": false, "hideToTray": false,
        "width": 854, "height": 480, "fullScreen": false, "autoConnect": false, "autoConnectOnlyOnline": true, "syncGameLanguage": false,
        "playAfterUpdate": false, "backupWorlds": false, "backupNoticeSeen": false,
        "maxRam": DEFAULT_MAX_RAM, "minRamAuto": true, "minRam": DEFAULT_MAX_RAM,
        "javaPath": null, "javaPaths": {}, "jvmArgs": DEFAULT_JVM_ARGS, "previewChannel": false,
        "autoCheckUpdate": true, "lastSeenVersion": null, "downloadParallel": DEFAULT_DOWNLOAD_PARALLEL
    })
}

// 한 번에 받는 파일 수 (설정 "동시에 받는 파일 수")
pub const DEFAULT_DOWNLOAD_PARALLEL: i64 = 20;
pub const MIN_DOWNLOAD_PARALLEL: i64 = 1;
pub const MAX_DOWNLOAD_PARALLEL: i64 = 64;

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
            if let Some(p) = o.get(&slot.to_string()).and_then(|p| normalize_java_path(p)) {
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
    json!({
        "closeOnLaunch": t("closeOnLaunch"),
        "closeToTray": t("closeToTray"),
        "hideToTray": t("hideToTray") && !t("closeOnLaunch"),
        "width": clamp_int(&g("width"), 320, 7680, 854),
        "height": clamp_int(&g("height"), 240, 4320, 480),
        "fullScreen": t("fullScreen"),
        "autoConnect": t("autoConnect"),
        "autoConnectOnlyOnline": s.get("autoConnectOnlyOnline") != Some(&Value::Bool(false)), // 기본 켜짐: 서버가 켜져 있을 때만 바로 접속
        "syncGameLanguage": t("syncGameLanguage"), // 켜면 게임을 켤 때 options.txt의 언어를 런처 언어(한국어)로 맞춘다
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
        "lastSeenVersion": last_seen,
        "downloadParallel": clamp_int(&g("downloadParallel"), MIN_DOWNLOAD_PARALLEL, MAX_DOWNLOAD_PARALLEL, DEFAULT_DOWNLOAD_PARALLEL),
    })
}

// 화면에서 보낸 바뀐 항목을 합친다. Java 경로는 화면이 보내도 무시한다 ("Java 고르기"로만 바꾼다).
pub fn apply_changes(current: &Value, changes: &Value, total: i64) -> Value {
    let mut merged = current.as_object().cloned().unwrap_or_default();
    if let Some(c) = changes.as_object() {
        for (k, v) in c {
            merged.insert(k.clone(), v.clone());
        }
        // "런처 닫기"와 "트레이로 숨기기"는 같이 켤 수 없다: 방금 켠 쪽이 이긴다.
        if c.get("hideToTray") == Some(&Value::Bool(true)) && c.get("closeOnLaunch") != Some(&Value::Bool(true)) {
            merged.insert("closeOnLaunch".into(), Value::Bool(false));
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

pub fn load() -> Value {
    let raw = jsonfile::read_json_value(&settings_path()).unwrap_or(Value::Null);
    normalize(&raw, total_ram())
}

pub fn save(v: &Value) -> Result<(), String> {
    jsonfile::write_json(&settings_path(), v, true)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(get(json!(0)), 1);
        assert_eq!(get(json!(-5)), 1);
        assert_eq!(get(json!(1000)), 64);
        assert_eq!(get(json!("abc")), 20);
        // 화면에서 바꾼 값이 합쳐져 저장 모양으로 돌아온다
        assert_eq!(apply_changes(&defaults(), &json!({ "downloadParallel": "30" }), 16384)["downloadParallel"], 30);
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
