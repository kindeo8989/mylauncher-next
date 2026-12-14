// 게임 로딩 시간 기록 (P): 게임이 꺼진 뒤 logs/latest.log에서 "시작 ~ 메인 화면"까지 걸린 시간을 읽어 인스턴스마다 남긴다.
// 이 PC의 실제 로그로 확인한 줄만 쓴다 (2026-12-09):
//  1. ModernFix가 있으면 "[ModernFix/]: Game took 63.922 seconds to start" — Java가 켜진 때부터라 가장 정확 (exact)
//  2. 없으면 첫 줄 ~ 월드에 들어가기 전 **마지막** "Sound engine started" (대략). 리소스를 두 번 불러오는 모드팩(Frelsia)은
//     소리 엔진이 두 번 켜져서 첫 줄을 쓰면 크게 짧아진다. 실제 세 모드팩에서 ModernFix 값보다 5~10% 짧았다 (로그 앞 Java 시작 시간 등).
//  월드 들어감: "Starting integrated minecraft server" 또는 "Connecting to <주소>, <포트>" — 그 뒤 소리 엔진(리소스 팩 바꾸기)은 세지 않는다.
// 비교: 바로 앞 기록과 메모리·JVM 인자·모드 수가 다르고 시간 차이가 크면 "빨라졌어요/느려졌어요"를 보인다.
use crate::core::{jsonfile, paths};
use crate::game::{instance, settings};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

const FILE: &str = "startup-times.json";
const KEEP: usize = 10;
const MAX_LINES: usize = 400_000;
const PERF_MODS: [&str; 2] = ["modernfix", "ferritecore"];
const PERF_SUGGEST_AT: usize = 100;

#[derive(Debug, PartialEq)]
pub struct Measured {
    pub secs: f64,
    pub exact: bool,
}

// 줄 앞 시각 → 초. Forge "[0812월2026 22:10:11.069]" (앞 두 자리가 날짜), 바닐라·Fabric "[22:10:11]".
fn time_of(line: &str) -> Option<f64> {
    let c = crate::re!(r"^\[(?:(\d{2})\S*\s)?(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,3}))?\]").captures(line)?;
    let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<f64>().ok());
    let ms = c.get(5).map(|m| format!("0.{}", m.as_str()).parse::<f64>().unwrap_or(0.0)).unwrap_or(0.0);
    let day = n(1).unwrap_or(0.0);
    Some(day * 86_400.0 + n(2)? * 3600.0 + n(3)? * 60.0 + n(4)? + ms)
}

pub fn measure<I: IntoIterator<Item = String>>(lines: I) -> Option<Measured> {
    let (mut first, mut sound) = (None, None);
    for line in lines.into_iter().take(MAX_LINES) {
        if let Some(c) = crate::re!(r"\[ModernFix/\]: Game took ([0-9]+(?:\.[0-9]+)?) seconds to start").captures(&line) {
            return c[1].parse().ok().map(|secs| Measured { secs, exact: true });
        }
        if first.is_none() {
            first = time_of(&line);
            continue;
        }
        if line.contains("Starting integrated minecraft server") || crate::re!(r"Connecting to [^,\s]+, \d+").is_match(&line) {
            break;
        }
        if line.contains("Sound engine started") {
            sound = time_of(&line).or(sound);
        }
    }
    let (a, b) = (first?, sound?);
    let mut d = b - a;
    if d < 0.0 {
        d += 86_400.0; // 날짜 없는 로그가 자정을 넘김
    }
    (d > 0.0 && d < 3.0 * 3600.0).then_some(Measured { secs: (d * 10.0).round() / 10.0, exact: false })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    pub at: String,
    pub secs: f64,
    pub exact: bool,
    pub mods: usize,
    pub max_ram: i64,
    pub jvm_args: String,
}

fn file() -> PathBuf {
    paths::user_data().join(FILE)
}

fn load() -> HashMap<String, Vec<Entry>> {
    jsonfile::read_json(&file()).unwrap_or_default()
}

// 앞 기록과 비교: 설정이 바뀌었고 10% 넘게·5초 넘게 다르면
pub fn change(last: &Entry, prev: &Entry) -> Option<Value> {
    let mut what = vec![];
    if last.max_ram != prev.max_ram {
        what.push(format!("메모리 {} → {}", gb(prev.max_ram), gb(last.max_ram)));
    }
    if last.jvm_args.trim() != prev.jvm_args.trim() {
        what.push("JVM 인자".to_string());
    }
    if last.mods != prev.mods {
        what.push(format!("모드 {} → {}개", prev.mods, last.mods));
    }
    let delta = last.secs - prev.secs;
    if what.is_empty() || delta.abs() < 5.0 || delta.abs() < prev.secs * 0.1 || last.exact != prev.exact {
        return None;
    }
    Some(json!({ "delta": (delta * 10.0).round() / 10.0, "what": what, "undoRam": (last.max_ram != prev.max_ram).then_some(prev.max_ram) }))
}

fn gb(mb: i64) -> String {
    if mb % 1024 == 0 {
        format!("{}GB", mb / 1024)
    } else {
        format!("{:.1}GB", mb as f64 / 1024.0)
    }
}

fn enabled_mods(game: &Path) -> usize {
    std::fs::read_dir(game.join("mods")).map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".jar")).count()).unwrap_or(0)
}

// game/watch.rs on_exit에서 (뒤 스레드). 로그에 끝난 줄이 없으면(로딩 중에 끔·튕김) 남기지 않는다.
pub fn record(id: &str) {
    let Some(inst) = instance::read(id) else { return };
    let game = instance::dir_of(id);
    let Ok(f) = std::fs::File::open(game.join("logs").join("latest.log")) else { return };
    let lines = BufReader::new(f).split(b'\n').map_while(Result::ok).map(|b| String::from_utf8_lossy(&b).into_owned());
    let Some(m) = measure(lines) else { return };
    let eff = instance::effective_settings(&settings::load(), &inst.settings);
    let e = Entry {
        at: chrono::Utc::now().to_rfc3339(),
        secs: m.secs,
        exact: m.exact,
        mods: enabled_mods(&game),
        max_ram: eff["maxRam"].as_i64().unwrap_or(0),
        jvm_args: eff["jvmArgs"].as_str().unwrap_or("").to_string(),
    };
    let mut all = load();
    let list = all.entry(id.to_string()).or_default();
    list.insert(0, e);
    list.truncate(KEEP);
    all.retain(|k, _| instance::safe_id(k));
    let _ = jsonfile::write_json(&file(), &all, false);
}

// 성능 모드 권하기 (P-2): 모드가 많은데 ModernFix·FerriteCore가 둘 다 없으면 (자동으로 넣지 않는다)
pub fn perf_hint(id: &str) -> Option<Value> {
    let inst = instance::read(id);
    // ModernFix·FerriteCore는 1.16부터 있다 (더 옛 버전엔 찾아도 없음)
    inst.filter(|i| matches!(i.loader.as_str(), "forge" | "neoforge" | "fabric" | "quilt") && crate::core::version::compare_versions(&i.mc_version, "1.16").is_ge()).and_then(|_| {
        let entries = crate::mods::compare::mod_entries(id, &instance::dir_of(id).join("mods"));
        let on = entries.iter().filter(|e| e.enabled).count();
        let has = entries.iter().any(|e| e.enabled && e.mod_id.as_deref().is_some_and(|m| PERF_MODS.contains(&m)));
        (on >= PERF_SUGGEST_AT && !has).then(|| json!({ "mods": on, "query": "modernfix" }))
    })
}

#[tauri::command]
pub async fn inst_startup_time(id: String) -> Value {
    if !instance::safe_id(&id) {
        return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." });
    }
    tauri::async_runtime::spawn_blocking(move || {
        let list = load().remove(&id).unwrap_or_default();
        let (last, prev) = (list.first(), list.get(1));
        let perf = perf_hint(&id);
        json!({ "ok": true, "last": last, "prev": prev, "change": last.zip(prev).and_then(|(a, b)| change(a, b)), "perf": perf })
    })
    .await
    .unwrap_or_else(|_| json!({ "ok": false }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }

    #[test]
    fn modernfix_line_wins() {
        let log = "[0812월2026 22:10:11.069] [main/INFO] [cpw.mods.modlauncher.Launcher/MODLAUNCHER]: start\n[0812월2026 22:11:07.540] [Render thread/INFO] [net.minecraft.client.sounds.SoundEngine/SOUNDS]: Sound engine started\n[0812월2026 22:11:10.363] [Render thread/WARN] [ModernFix/]: Game took 63.922 seconds to start\n";
        assert_eq!(measure(lines(log)), Some(Measured { secs: 63.922, exact: true }));
    }

    #[test]
    fn last_sound_before_world() {
        // Frelsia 실제 로그 모양: 소리 엔진이 두 번 켜진다 → 두 번째까지. 월드에 들어간 뒤(리소스 팩 바꿈)는 안 센다.
        let log = "[0412월2026 01:39:47.770] [main/INFO] [cpw]: a\n[0412월2026 01:43:38.382] [Sound engine/INFO] [x/SOUNDS]: Sound engine started\n[0412월2026 01:41:34.250] [w/INFO] [Essential - Connection/]: Connecting to Essential Connection Manager...\n[0412월2026 01:44:59.458] [Sound engine/INFO] [x/SOUNDS]: Sound engine started\n[0412월2026 01:50:00.000] [Server thread/INFO] [x]: Starting integrated minecraft server version 1.20.1\n[0412월2026 01:55:00.000] [Sound engine/INFO] [x/SOUNDS]: Sound engine started\n";
        assert_eq!(measure(lines(log)), Some(Measured { secs: 311.7, exact: false }));
        // 바닐라·Fabric 모양, 자정 넘김
        let v = "[23:59:50] [main/INFO]: Loading Minecraft\n[00:00:20] [Render thread/INFO]: Sound engine started\n[00:01:00] [Render thread/INFO]: Connecting to play.example.com, 25565\n";
        assert_eq!(measure(lines(v)), Some(Measured { secs: 30.0, exact: false }));
        // 끝난 줄이 없으면(로딩 중 튕김) 없음
        assert_eq!(measure(lines("[10:00:00] [main/INFO]: a\n[10:00:05] [main/ERROR]: crash\n")), None);
    }

    #[test]
    fn compares_after_settings_change() {
        let prev = Entry { secs: 100.0, exact: true, mods: 200, max_ram: 4096, jvm_args: "a".into(), ..Default::default() };
        let faster = Entry { secs: 60.0, max_ram: 8192, ..prev.clone() };
        let c = change(&faster, &prev).unwrap();
        assert_eq!(c["delta"], -40.0);
        assert_eq!(c["undoRam"], 4096);
        assert_eq!(c["what"][0], "메모리 4GB → 8GB");
        // 설정이 같으면 비교하지 않음, 차이가 작으면 없음
        assert!(change(&Entry { secs: 60.0, ..prev.clone() }, &prev).is_none());
        assert!(change(&Entry { secs: 103.0, max_ram: 8192, ..prev.clone() }, &prev).is_none());
        let slower = Entry { secs: 130.0, mods: 260, ..prev.clone() };
        assert_eq!(change(&slower, &prev).unwrap()["undoRam"], Value::Null);
    }
}

// 이 PC의 실제 latest.log를 읽기만 해서 잰다
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_startup_times() {
        // mod-meta 기억 파일을 쓰므로 맨 먼저 임시 데이터 폴더로 (user_data는 처음 한 번만 정해진다)
        std::env::set_var("MYLAUNCHER_USER_DATA", std::env::temp_dir().join("mlw-startup-live"));
        let root = std::env::var("MLW_GAME_ROOT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        for i in instance::list() {
            let Ok(f) = std::fs::File::open(instance::dir_of(&i.id).join("logs").join("latest.log")) else { continue };
            let lines = BufReader::new(f).split(b'\n').map_while(Result::ok).map(|b| String::from_utf8_lossy(&b).into_owned());
            println!("{}: {:?}", i.name, measure(lines));
        }
        for i in instance::list() {
            println!("perf {} ({}): {:?}", i.name, i.loader, perf_hint(&i.id));
        }
    }
}
