// 모드별 로딩 시간 (Y, Forge만·대략): 마지막 실행의 logs/debug.log에서 FML 일꾼(modloading-worker-N) 줄을 읽는다.
// FML은 모드 생성자를 부른 직후 "Attempting to inject @EventBusSubscriber classes into the eventbus for <modid>"를 남긴다.
// 같은 일꾼의 바로 앞 모드 줄(AutomaticEventSubscriber)부터 이 줄까지 ≈ 그 모드의 생성자 시간.
// 다른 단계(레지스트리·설정·리소스)는 모드별로 찍히지 않아 빠진다 → 화면에 "대략·생성 단계만"이라고 적는다.
use crate::game::instance;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

const INJECT: &str = "Attempting to inject @EventBusSubscriber classes into the eventbus for ";
const SUBSCRIBER: &str = "AutomaticEventSubscriber";
const WORKER: &str = "[modloading-worker-";
const TOP: usize = 10;
const MAX_LOG_BYTES: u64 = 512 * 1024 * 1024; // 아주 큰 로그는 읽지 않는다

#[derive(Debug, Clone, PartialEq)]
pub struct ModTime {
    pub mod_id: String,
    pub ms: u64,
}

// "[0412월2026 01:41:38.229] ..." → 하루 안의 밀리초. 날짜 부분은 언어마다 달라 시각(HH:MM:SS.mmm)만 읽는다.
fn time_ms(line: &str) -> Option<u64> {
    let head = line.strip_prefix('[')?.split(']').next()?;
    let t = head.rsplit(' ').next()?;
    let (hms, ms) = t.split_once('.')?;
    let mut p = hms.split(':').map(|x| x.parse::<u64>().ok());
    let (h, m, s) = (p.next()??, p.next()??, p.next()??);
    if p.next().is_some() || ms.len() != 3 || h > 23 || m > 59 || s > 60 {
        return None;
    }
    Some(((h * 60 + m) * 60 + s) * 1000 + ms.parse::<u64>().ok()?)
}

// "[modloading-worker-3/DEBUG]" → "3"
fn worker(line: &str) -> Option<&str> {
    let rest = &line[line.find(WORKER)? + WORKER.len()..];
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    (end > 0).then(|| &rest[..end])
}

// 줄들 → 모드별 시간 (같은 modId가 두 번이면 더한다). 큰 것부터.
pub fn parse<I: IntoIterator<Item = String>>(lines: I) -> Vec<ModTime> {
    let mut last: HashMap<String, u64> = HashMap::new(); // 일꾼 → 마지막 모드 줄 시각
    let mut total: HashMap<String, u64> = HashMap::new();
    for line in lines {
        if !line.contains(SUBSCRIBER) {
            continue;
        }
        let (Some(w), Some(t)) = (worker(&line), time_ms(&line)) else { continue };
        if let Some(i) = line.find(INJECT) {
            let id = line[i + INJECT.len()..].trim();
            if let Some(prev) = last.get(w) {
                let d = if t >= *prev { t - prev } else { t + 86_400_000 - prev }; // 자정을 넘긴 경우
                if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.') {
                    *total.entry(id.to_string()).or_default() += d;
                }
            }
        }
        last.insert(w.to_string(), t);
    }
    let mut v: Vec<ModTime> = total.into_iter().map(|(mod_id, ms)| ModTime { mod_id, ms }).collect();
    v.sort_by(|a, b| b.ms.cmp(&a.ms).then_with(|| a.mod_id.cmp(&b.mod_id)));
    v
}

fn read_log(path: &Path) -> Result<Vec<ModTime>, String> {
    let meta = std::fs::metadata(path).map_err(|_| "아직 기록이 없어요. 게임을 한 번 켜면 보여요.".to_string())?;
    if meta.len() > MAX_LOG_BYTES {
        return Err("로그가 너무 커서 읽지 않았어요.".into());
    }
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    // 글자가 깨진 줄이 있어도 멈추지 않게 바이트로 읽고 바꾼다
    let lines = BufReader::new(f).split(b'\n').map_while(Result::ok).map(|b| String::from_utf8_lossy(&b).into_owned());
    Ok(parse(lines))
}

#[tauri::command]
pub async fn inst_load_times(id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    if inst.loader != "forge" {
        return json!({ "ok": true, "supported": false });
    }
    let log = instance::dir_of(&inst.id).join("logs").join("debug.log");
    let when = std::fs::metadata(&log).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);
    let r = tauri::async_runtime::spawn_blocking(move || read_log(&log)).await.unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(all) => {
            let sum: u64 = all.iter().map(|m| m.ms).sum();
            let top: Vec<Value> = all.iter().take(TOP).map(|m| json!({ "modId": m.mod_id, "ms": m.ms })).collect();
            json!({ "ok": true, "supported": true, "has": !all.is_empty(), "count": all.len(), "sumMs": sum, "top": top, "when": when })
        }
        Err(e) => json!({ "ok": true, "supported": true, "has": false, "reason": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(t: &str, w: u32, msg: &str) -> String {
        format!("[0412월2026 {t}] [modloading-worker-{w}/DEBUG] [net.minecraftforge.fml.javafmlmod.AutomaticEventSubscriber/LOADING]: {msg}")
    }

    #[test]
    fn times_per_worker() {
        let lines = vec![
            "[0412월2026 01:41:30.000] [main/INFO] [x]: 시작".to_string(),
            l("01:41:38.229", 0, &format!("{INJECT}first")),            // 일꾼 0의 첫 모드: 앞 줄이 없어 건너뜀
            l("01:41:38.300", 1, &format!("{INJECT}other_first")),      // 일꾼 1의 첫 모드
            l("01:41:38.240", 0, "Auto-subscribing a.B to FORGE"),     // first의 구독 줄
            "[0412월2026 01:41:39.000] [modloading-worker-0/INFO] [create/]: 모드가 남긴 줄".to_string(),
            l("01:41:41.240", 0, &format!("{INJECT}create")),           // 3000ms
            l("01:41:38.350", 1, &format!("{INJECT}jei")),              // 50ms
            l("01:41:41.250", 0, &format!("{INJECT}tiny")),             // 10ms
            l("01:41:41.300", 0, &format!("{INJECT}bad id!")),          // 이상한 이름은 버린다
        ];
        let v = parse(lines);
        assert_eq!(v, vec![ModTime { mod_id: "create".into(), ms: 3000 }, ModTime { mod_id: "jei".into(), ms: 50 }, ModTime { mod_id: "tiny".into(), ms: 10 }]);
    }

    #[test]
    fn midnight_and_bad_lines() {
        let v = parse(vec![l("23:59:59.900", 2, &format!("{INJECT}a")), l("00:00:00.100", 2, &format!("{INJECT}b")), "[깨진 줄".into(), l("99:00:00.000", 2, &format!("{INJECT}c"))]);
        assert_eq!(v, vec![ModTime { mod_id: "b".into(), ms: 200 }]);
        assert_eq!(time_ms("[0412월2026 01:02:03.004] x"), Some(3_723_004));
        assert_eq!(time_ms("[2026-04-12 01:02:03] x"), None);
    }

    // 실제 로그로 확인: MLW_DEBUG_LOG=<debug.log> cargo test live_load_times -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_load_times() {
        let p = std::env::var("MLW_DEBUG_LOG").expect("MLW_DEBUG_LOG");
        let v = read_log(Path::new(&p)).unwrap();
        println!("mods={} sum={}ms", v.len(), v.iter().map(|m| m.ms).sum::<u64>());
        for m in v.iter().take(10) {
            println!("{:>6}ms {}", m.ms, m.mod_id);
        }
    }
}
