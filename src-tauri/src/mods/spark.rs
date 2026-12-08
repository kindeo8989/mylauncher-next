// spark 프로파일 요약 (W): spark 모드가 내 PC에 저장한 .sparkprofile을 읽어 "어느 모드가 시간을 많이 썼는지" 보인다.
// 파일은 압축 없는 protobuf spark.SamplerData (lucko/spark spark_sampler.proto). 필요한 칸만 아래에 손으로 적었다
// (protoc 없이 prost로 읽는다. 모르는 칸은 prost가 건너뛴다).
// 트리는 납작한 배열로 온다: ThreadNode.children = 모든 StackTraceNode(자식이 부모보다 앞, post-order),
// children_refs = 그 배열의 번호. 시간(times)은 그 노드 아래 전부를 포함한 값이라, 자기 시간 = 내 시간 − 자식 시간 합.
// class_sources: 클래스 이름 → 모드 id (spark가 모드 로더에게 물어 채움).
// spark 설치·명령 실행은 사용자가 한다. 바깥 서버로 올리는 명령(upload)은 안내하지 않는다.
use crate::game::instance;
use prost::Message;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const TOP: usize = 5;
const OTHER: &str = "마인크래프트·자바"; // 모드를 알 수 없는 코드

#[derive(Clone, PartialEq, Message)]
pub struct SamplerData {
    #[prost(message, optional, tag = "1")]
    pub metadata: Option<SamplerMetadata>,
    #[prost(message, repeated, tag = "2")]
    pub threads: Vec<ThreadNode>,
    #[prost(map = "string, string", tag = "3")]
    pub class_sources: HashMap<String, String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SamplerMetadata {
    #[prost(int32, tag = "15")]
    pub sampler_mode: i32, // 0 = EXECUTION(시간), 1 = ALLOCATION, 2 = LOCK
}

#[derive(Clone, PartialEq, Message)]
pub struct ThreadNode {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(message, repeated, tag = "3")]
    pub children: Vec<StackTraceNode>,
    #[prost(double, repeated, tag = "4")]
    pub times: Vec<f64>,
    #[prost(int32, repeated, tag = "5")]
    pub children_refs: Vec<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StackTraceNode {
    #[prost(string, tag = "3")]
    pub class_name: String,
    #[prost(string, tag = "4")]
    pub method_name: String,
    #[prost(double, repeated, tag = "8")]
    pub times: Vec<f64>,
    #[prost(int32, repeated, tag = "9")]
    pub children_refs: Vec<i32>,
}

#[derive(Debug, PartialEq)]
pub struct Summary {
    pub threads: Vec<String>,
    pub busy: f64,           // 쉬는 시간을 뺀 합
    pub idle: f64,           // 쉬는 시간
    pub by: Vec<(String, f64)>, // 모드(또는 OTHER) → 자기 시간 합, 큰 것부터
}

fn is_idle(class: &str, method: &str) -> bool {
    matches!(class, "java.lang.Thread" | "jdk.internal.misc.Unsafe" | "sun.misc.Unsafe" | "java.lang.Object" | "java.util.concurrent.locks.LockSupport")
        && matches!(method, "sleep" | "sleep0" | "sleepNanos" | "sleepNanos0" | "park" | "parkNanos" | "wait" | "wait0" | "yield" | "yield0" | "onSpinWait")
}

pub fn summarize(d: &SamplerData) -> Result<Summary, String> {
    if d.metadata.as_ref().is_some_and(|m| m.sampler_mode != 0) {
        return Err("시간을 잰 파일이 아니에요 (메모리·잠금 측정). profiler start로 다시 재 주세요.".into());
    }
    let sum = |t: &[f64]| t.iter().filter(|x| x.is_finite() && **x > 0.0).sum::<f64>();
    let mut by: HashMap<String, f64> = HashMap::new();
    let mut idle = 0.0;
    for th in &d.threads {
        let nodes = &th.children;
        let get = |r: &i32| usize::try_from(*r).ok().filter(|i| *i < nodes.len());
        // (노드 번호, 물려받은 주인). 깊이 우선으로 내려가며 각 노드의 자기 시간을 주인에게 더한다.
        // post-order라 자식 번호는 부모보다 작아야 한다 → 그렇지 않은 번호는 버려 고리를 막는다.
        let mut stack: Vec<(usize, Option<&str>)> = th.children_refs.iter().filter_map(get).map(|i| (i, None)).collect();
        let mut seen = 0usize;
        while let Some((i, owner)) = stack.pop() {
            seen += 1;
            if seen > nodes.len() * 2 + 16 {
                return Err("파일 모양이 이상해요.".into());
            }
            let n = &nodes[i];
            let owner = d.class_sources.get(&n.class_name).map(String::as_str).filter(|s| !s.is_empty()).or(owner);
            let kids: Vec<usize> = n.children_refs.iter().filter_map(get).filter(|c| *c < i).collect();
            let own = (sum(&n.times) - kids.iter().map(|c| sum(&nodes[*c].times)).sum::<f64>()).max(0.0);
            if is_idle(&n.class_name, &n.method_name) {
                idle += sum(&n.times); // 쉬는 함수 아래는 모두 쉬는 시간
                continue;
            }
            *by.entry(owner.unwrap_or(OTHER).to_string()).or_default() += own;
            stack.extend(kids.into_iter().map(|c| (c, owner)));
        }
    }
    let busy: f64 = by.values().sum();
    let mut by: Vec<(String, f64)> = by.into_iter().filter(|(_, t)| *t > 0.0).collect();
    by.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(Summary { threads: d.threads.iter().map(|t| t.name.clone()).collect(), busy, idle, by })
}

// spark가 저장하는 곳: <게임 폴더>/config/spark (모드 로더마다 다를 수 있어 spark 폴더도 본다)
fn newest_profile(game: &Path) -> Option<(PathBuf, u64)> {
    let mut best: Option<(PathBuf, u64)> = None;
    for dir in [game.join("config").join("spark"), game.join("spark")] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("sparkprofile") || !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let t = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
            if best.as_ref().is_none_or(|(_, bt)| t > *bt) {
                best = Some((p, t));
            }
        }
    }
    best
}

pub fn read_profile(path: &Path) -> Result<Summary, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_FILE_BYTES {
        return Err("파일이 너무 커요.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let d = SamplerData::decode(bytes.as_slice()).map_err(|_| "spark 파일을 읽지 못했어요. (spark 버전이 다르거나 망가진 파일)".to_string())?;
    summarize(&d)
}

#[tauri::command]
pub async fn inst_spark_summary(id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    if !["forge", "neoforge", "fabric", "quilt"].contains(&inst.loader.as_str()) {
        return json!({ "ok": true, "supported": false });
    }
    let iid = inst.id.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let game = instance::dir_of(&iid);
        let mods = super::compare::mod_entries(&iid, &game.join("mods"));
        let installed = mods.iter().any(|m| m.enabled && m.mod_id.as_deref().is_some_and(|x| x.eq_ignore_ascii_case("spark")));
        let Some((file, when)) = newest_profile(&game) else { return json!({ "ok": true, "supported": true, "installed": installed, "has": false }) };
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match read_profile(&file) {
            Ok(s) => {
                // 모드 id → 이 인스턴스의 켜진 파일 (끄고 다시 해 보기용)
                let file_of = |mid: &str| mods.iter().find(|m| m.enabled && m.mod_id.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(mid))).map(|m| (m.file.clone(), m.name.clone()));
                let top: Vec<Value> = s
                    .by
                    .iter()
                    .take(TOP)
                    .map(|(m, t)| {
                        let pct = if s.busy > 0.0 { t / s.busy * 100.0 } else { 0.0 };
                        let f = (m != OTHER).then(|| file_of(m)).flatten();
                        json!({ "modId": m, "name": f.as_ref().map(|x| x.1.clone()), "file": f.map(|x| x.0), "pct": (pct * 10.0).round() / 10.0, "other": m == OTHER })
                    })
                    .collect();
                let idle_pct = if s.busy + s.idle > 0.0 { s.idle / (s.busy + s.idle) * 100.0 } else { 0.0 };
                json!({ "ok": true, "supported": true, "installed": installed, "has": true, "file": name, "when": when, "threads": s.threads, "top": top, "idlePct": idle_pct.round() })
            }
            Err(e) => json!({ "ok": true, "supported": true, "installed": installed, "has": false, "file": name, "when": when, "reason": e }),
        }
    })
    .await;
    r.unwrap_or_else(|_| json!({ "ok": false, "error": "읽지 못했어요." }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(class: &str, method: &str, t: f64, kids: &[i32]) -> StackTraceNode {
        StackTraceNode { class_name: class.into(), method_name: method.into(), times: vec![t / 2.0, t / 2.0], children_refs: kids.to_vec() }
    }

    // 트리: main(100) → [tick(60) → [createTick(40) → [vanillaHelper(30)]], sleep(30)], 자기 시간: main 10, tick 20, create 10, helper 30(주인 create)
    fn sample() -> SamplerData {
        let nodes = vec![
            node("net.minecraft.Helper", "help", 30.0, &[]),              // 0
            node("com.simibubi.create.Tick", "tick", 40.0, &[0]),         // 1
            node("net.minecraft.Level", "tick", 60.0, &[1]),              // 2
            node("java.lang.Thread", "sleep", 30.0, &[]),                 // 3
            node("net.minecraft.Main", "run", 100.0, &[2, 3]),            // 4
        ];
        SamplerData {
            metadata: Some(SamplerMetadata { sampler_mode: 0 }),
            threads: vec![ThreadNode { name: "Render thread".into(), children: nodes, times: vec![100.0], children_refs: vec![4] }],
            class_sources: HashMap::from([("com.simibubi.create.Tick".to_string(), "create".to_string())]),
        }
    }

    #[test]
    fn self_time_goes_to_nearest_mod() {
        // 실제 파일과 같은 길(바이트로 쓰고 다시 읽기)로 확인
        let bytes = sample().encode_to_vec();
        let d = SamplerData::decode(bytes.as_slice()).unwrap();
        let s = summarize(&d).unwrap();
        assert_eq!(s.threads, vec!["Render thread".to_string()]);
        assert_eq!(s.idle, 30.0);
        assert_eq!(s.busy, 70.0);
        assert_eq!(s.by, vec![("create".to_string(), 40.0), (OTHER.to_string(), 30.0)]);
    }

    #[test]
    fn rejects_other_modes_and_bad_refs() {
        let mut d = sample();
        d.metadata = Some(SamplerMetadata { sampler_mode: 1 });
        assert!(summarize(&d).is_err());
        // 자기 자신·뒤 번호·없는 번호를 가리키는 참조는 버린다 (무한 반복 없음)
        let mut d = sample();
        d.threads[0].children[0].children_refs = vec![0, 4, 99, -1];
        let s = summarize(&d).unwrap();
        assert_eq!(s.busy, 70.0);
        // 망가진 바이트
        assert!(SamplerData::decode(&b"\xff\xff\xff"[..]).is_err());
    }

    // 실제 파일로 확인: MLW_SPARK=<.sparkprofile> cargo test live_spark -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_spark() {
        let p = std::env::var("MLW_SPARK").expect("MLW_SPARK");
        let s = read_profile(Path::new(&p)).unwrap();
        println!("threads={:?} busy={} idle={}", s.threads, s.busy, s.idle);
        for (m, t) in s.by.iter().take(10) {
            println!("{:>6.1}% {m}", t / s.busy * 100.0);
        }
    }
}
