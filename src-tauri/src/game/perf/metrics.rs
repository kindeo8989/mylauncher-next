// 게임 메모리 그래프와 부족 경고 (X). 게임이 켜져 있는 동안 2초마다 잰다. 최근 10분만 메모리에 두고 파일에는 남기지 않는다.
// - 게임 프로세스 메모리(작업 집합): 작업 관리자에 보이는 값. Java 안쪽(heap)보다 항상 크다.
// - Java heap: Java 9 이상이면 실행 인자에 -Xlog:gc를 더해 <인스턴스>/logs/gc.log를 읽는다 (GC 뒤에 남은 양).
//   사용자가 GC 로그 인자를 직접 적었으면 더하지 않는다. Java 8은 이 인자가 없어서 프로세스 메모리만 보인다.
// - 경고: GC를 해도 heap이 최대 메모리의 90% 넘게 1분 → 메모리 올리기 권함 / PC 남은 메모리 1GB 미만 → 다른 프로그램 닫기 권함.
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const GC_LOG: &str = "logs/gc.log"; // 게임 폴더가 작업 폴더라 상대 경로로 준다 (윈도우 경로의 ':'가 -Xlog를 깨뜨린다)
const EVERY: Duration = Duration::from_secs(2);
const KEEP_SECS: u64 = 600;
const HEAP_WINDOW_SECS: f64 = 60.0;
const HEAP_FULL_PERCENT: u64 = 90;
const PC_LOW_MB: u64 = 1024;
const PC_LOW_SAMPLES: usize = 3;

// 실행 인자에 더할 GC 로그 인자. Java 8 이하이거나 사용자가 GC 로그를 직접 정했으면 None.
pub fn gc_log_arg(java_major: u32, user_args: &[String]) -> Option<String> {
    let own = user_args.iter().any(|a| {
        let a = a.to_lowercase();
        a.starts_with("-xlog") || a.contains("verbose:gc") || a.contains("printgc") || a.starts_with("-xloggc")
    });
    (java_major >= 9 && !own).then(|| format!("-Xlog:gc:file={GC_LOG}:uptime,level,tags:filecount=2,filesize=10m"))
}

// GC 로그를 쓸 폴더(<게임 폴더>/logs)를 미리 만든다. 없으면 Java가 -Xlog를 열지 못해 켜지지도 않는다 (새 인스턴스).
// 만들 수 없으면 false: 그때는 GC 로그 인자를 넣지 않는다.
pub fn prepare_gc_log_dir(game: &Path) -> bool {
    match Path::new(GC_LOG).parent() {
        Some(p) => std::fs::create_dir_all(game.join(p)).is_ok(),
        None => true,
    }
}

// GC 한 번: (게임이 켜진 뒤 초, GC 뒤 heap MB, 잡아 둔 heap MB)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gc {
    pub t: f64,
    pub after_mb: u64,
    pub committed_mb: u64,
}

fn to_mb(n: &str, unit: &str) -> Option<u64> {
    let n: u64 = n.parse().ok()?;
    Some(match unit {
        "K" => n / 1024,
        "M" => n,
        "G" => n * 1024,
        _ => n / (1024 * 1024),
    })
}

// "[12.345s][info][gc] GC(7) Pause Young (Normal) (G1 Evacuation Pause) 900M->300M(1024M) 3.1ms" (Java 17·21·25에서 확인한 모양)
pub fn parse_gc_line(line: &str) -> Option<Gc> {
    let c = crate::re!(r"^\[(\d+(?:\.\d+)?)s\].*\bGC\(\d+\) Pause .*?(\d+)([KMG]?)->(\d+)([KMG]?)\((\d+)([KMG]?)\)").captures(line)?;
    Some(Gc { t: c[1].parse().ok()?, after_mb: to_mb(&c[4], &c[5])?, committed_mb: to_mb(&c[6], &c[7])? })
}

// 한 번 잰 값
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub t: u64,               // 게임이 켜진 뒤 초
    pub proc_mb: Option<u64>, // 게임 프로세스 (Java 앞에 다른 명령을 붙였으면 모른다)
    pub heap_mb: Option<u64>, // 마지막 GC 뒤 heap
    pub free_mb: u64,         // PC 남은 메모리
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Warning {
    Heap { suggest_mb: Option<u64> }, // None이면 이미 이 PC에서 줄 수 있는 만큼 줬다
    Pc,
}

impl Warning {
    fn kind(&self) -> &'static str {
        match self {
            Warning::Heap { .. } => "heap",
            Warning::Pc => "pc",
        }
    }
}

// 올려 볼 값: 1.5배를 1GB 단위로 올림, PC 상한 안에서. 지금보다 크지 않으면 None.
pub fn suggest_ram(max_mb: u64, ceiling_mb: u64) -> Option<u64> {
    let want = (max_mb * 3 / 2).div_ceil(1024) * 1024;
    let s = want.min(ceiling_mb / 1024 * 1024);
    (s > max_mb).then_some(s)
}

// 경고 규칙 (시험할 수 있게 함수 하나). now: 지금 게임이 켜진 뒤 초.
// heap: 최근 1분 안의 GC가 3번 이상이고, 그 1분이 다 차 있고(첫 GC가 1분 전쯤), GC 뒤 남은 양이 모두 최대 메모리의 90% 이상.
// PC: 최근 3번(약 6초) 모두 PC 남은 메모리가 1GB 미만.
pub fn check(points: &[Point], gcs: &[Gc], now: f64, max_mb: u64, ceiling_mb: u64) -> Option<Warning> {
    let recent: Vec<&Gc> = gcs.iter().filter(|g| g.t >= now - HEAP_WINDOW_SECS && g.t <= now).collect();
    let covered = recent.first().is_some_and(|g| g.t <= now - HEAP_WINDOW_SECS * 0.75);
    if recent.len() >= 3 && covered && max_mb > 0 && recent.iter().all(|g| g.after_mb * 100 >= max_mb * HEAP_FULL_PERCENT) {
        return Some(Warning::Heap { suggest_mb: suggest_ram(max_mb, ceiling_mb) });
    }
    let last = &points[points.len().saturating_sub(PC_LOW_SAMPLES)..];
    if last.len() == PC_LOW_SAMPLES && last.iter().all(|p| p.free_mb < PC_LOW_MB) {
        return Some(Warning::Pc);
    }
    None
}

// ---- 재기 ----

// (작업 집합 MB). 프로세스를 열 수 없으면(끝났으면) None.
fn process_mb(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut code = 0u32;
        let alive = GetExitCodeProcess(h, &mut code) != 0 && code == STILL_ACTIVE;
        let mut mem: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = GetProcessMemoryInfo(h, &mut mem, mem.cb) != 0;
        CloseHandle(h);
        (alive && ok).then_some(mem.WorkingSetSize as u64 / (1024 * 1024))
    }
}

// (PC 전체 MB, 남은 MB)
fn pc_mb() -> (u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut s) } == 0 {
        return (0, u64::MAX);
    }
    (s.ullTotalPhys / 1024 / 1024, s.ullAvailPhys / 1024 / 1024)
}

// gc.log를 지난번에 읽은 곳부터 읽는다. 파일이 바뀌었으면(작아졌으면) 처음부터. 게임을 켜기 전에 쓴 옛 파일은 읽지 않는다.
#[derive(Default)]
struct GcTail {
    offset: u64,
    rest: String,
}

impl GcTail {
    fn read(&mut self, path: &Path, since: std::time::SystemTime) -> Vec<Gc> {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(m) = std::fs::metadata(path) else { return vec![] };
        if m.modified().is_ok_and(|t| t < since) {
            return vec![];
        }
        if m.len() < self.offset {
            *self = GcTail::default();
        }
        let Ok(mut f) = std::fs::File::open(path) else { return vec![] };
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return vec![];
        }
        let mut buf = vec![];
        let Ok(n) = f.take(4 << 20).read_to_end(&mut buf) else { return vec![] };
        self.offset += n as u64;
        self.rest.push_str(&String::from_utf8_lossy(&buf));
        let mut out = vec![];
        while let Some(i) = self.rest.find('\n') {
            let line: String = self.rest.drain(..=i).collect();
            out.extend(parse_gc_line(line.trim_end()));
        }
        out
    }
}

struct Session {
    instance: String,
    max_mb: u64,
    total_mb: u64,
    gc_log: bool,
    running: bool,
    points: VecDeque<Point>,
    gcs: VecDeque<Gc>,
    warning: Option<Warning>,
    warned: Vec<&'static str>,
    seq: u64,
}

// 인스턴스마다 마지막 게임 하나 (게임을 같이 켜면 따로 잰다)
static NOW: LazyLock<Mutex<HashMap<String, Session>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

// 게임을 켠 직후 부른다. pid가 None이면(Java 앞에 다른 명령) 프로세스 메모리는 재지 않는다.
pub fn start(app: &AppHandle, pid: Option<u32>, max_mb: u64, game: &Path, gc_log: bool, instance: &str) {
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let (total_mb, _) = pc_mb();
    let key = instance.to_string();
    NOW.lock()
        .unwrap()
        .insert(key.clone(), Session { instance: instance.into(), max_mb, total_mb, gc_log, running: true, points: VecDeque::new(), gcs: VecDeque::new(), warning: None, warned: vec![], seq });
    let (app, log_path, since) = (app.clone(), game.join(GC_LOG), std::time::SystemTime::now() - Duration::from_secs(2));
    let ceiling = crate::game::settings::ram_ceiling(total_mb as i64).max(0) as u64;
    tauri::async_runtime::spawn(async move {
        let started = Instant::now();
        let mut tail = GcTail::default();
        let mut misses = 0;
        loop {
            tokio::time::sleep(EVERY).await;
            let new_gcs = if gc_log { tail.read(&log_path, since) } else { vec![] };
            let proc_mb = pid.and_then(process_mb);
            let (_, free_mb) = pc_mb();
            // 프로세스가 끝났으면(또는 게임 상태가 꺼짐) 멈춘다. 마지막 값은 개요에 남겨 둔다.
            if (pid.is_some() && proc_mb.is_none()) || !crate::game::game_running(&key) {
                misses += 1;
                if misses >= 2 {
                    finish(&key, seq);
                    return;
                }
                continue;
            }
            misses = 0;
            let t = started.elapsed().as_secs();
            let fire = {
                let mut g = NOW.lock().unwrap();
                let Some(s) = g.get_mut(&key).filter(|s| s.seq == seq) else { return };
                s.gcs.extend(new_gcs);
                let heap_mb = s.gcs.back().map(|g| g.after_mb);
                s.points.push_back(Point { t, proc_mb, heap_mb, free_mb });
                while s.points.front().is_some_and(|p| p.t + KEEP_SECS < t) {
                    s.points.pop_front();
                }
                let last_gc_t = s.gcs.back().map(|g| g.t).unwrap_or(0.0);
                while s.gcs.front().is_some_and(|g| g.t + (KEEP_SECS as f64) < last_gc_t) {
                    s.gcs.pop_front();
                }
                // GC 로그의 시각(JVM이 켜진 뒤)이 런처가 잰 시각과 조금 다를 수 있어 마지막 GC 시각을 '지금'으로 쓴다
                let points: Vec<Point> = s.points.iter().copied().collect();
                let gcs: Vec<Gc> = s.gcs.iter().copied().collect();
                let w = check(&points, &gcs, last_gc_t, s.max_mb, ceiling);
                if let Some(w) = w {
                    s.warning = Some(w);
                }
                w.filter(|w| !s.warned.contains(&w.kind())).inspect(|w| s.warned.push(w.kind()))
            };
            if let Some(w) = fire {
                let mut v = warning_json(&w, max_mb);
                v["instance"] = crate::game::instance::read(&key).map(|i| i.name).unwrap_or_default().into(); // 게임을 같이 켰을 때 어느 것인지
                let _ = app.emit("game:memory-warning", v);
            }
        }
    });
}

fn finish(key: &str, seq: u64) {
    if let Some(s) = NOW.lock().unwrap().get_mut(key).filter(|s| s.seq == seq) {
        s.running = false;
    }
}

fn warning_json(w: &Warning, max_mb: u64) -> Value {
    match w {
        Warning::Heap { suggest_mb } => json!({ "kind": "heap", "maxMb": max_mb, "suggestMb": suggest_mb }),
        Warning::Pc => json!({ "kind": "pc", "maxMb": max_mb, "suggestMb": null }),
    }
}

// 화면: 지금(또는 마지막) 게임의 메모리. points는 [초, 프로세스MB|null, heapMB|null, PC남은MB].
#[tauri::command]
pub fn game_memory(id: String) -> Value {
    let g = NOW.lock().unwrap();
    let Some(s) = g.get(&id).filter(|s| s.instance == id) else { return json!({ "ok": true, "has": false }) };
    let points: Vec<Value> = s.points.iter().map(|p| json!([p.t, p.proc_mb, p.heap_mb, p.free_mb])).collect();
    json!({
        "ok": true, "has": true, "running": s.running, "maxMb": s.max_mb, "totalMb": s.total_mb, "gcLog": s.gc_log,
        "points": points, "warning": s.warning.as_ref().map(|w| warning_json(w, s.max_mb)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gc(t: f64, after: u64) -> Gc {
        Gc { t, after_mb: after, committed_mb: 4096 }
    }
    fn pt(t: u64, free: u64) -> Point {
        Point { t, proc_mb: Some(3000), heap_mb: None, free_mb: free }
    }

    #[test]
    fn reads_real_gc_lines() {
        // Java 17·21·25에서 실제로 나온 줄
        assert_eq!(parse_gc_line("[0.347s][info][gc] GC(0) Pause Young (Normal) (G1 Evacuation Pause) 32M->2M(64M) 2.276ms"), Some(Gc { t: 0.347, after_mb: 2, committed_mb: 64 }));
        assert_eq!(parse_gc_line("[0.535s][info][gc] GC(20) Pause Full (G1 Compaction Pause) 164M->145M(224M) 8.444ms").unwrap().after_mb, 145);
        assert_eq!(parse_gc_line("[1.2s][info][gc] GC(9) Pause Young (Normal) (G1 Evacuation Pause) (Evacuation Failure: Allocation) 3G->3G(4G) 9.1ms").unwrap().after_mb, 3072);
        assert_eq!(parse_gc_line("[9.0s][info][gc] GC(3) Pause Remark 900M->880M(1024M) 1.0ms").unwrap().after_mb, 880);
        assert_eq!(parse_gc_line("[0.006s][info][gc] Using G1"), None);
        assert_eq!(parse_gc_line("[0.471s][info][gc] GC(50) Concurrent Mark Cycle 5.522ms"), None);
        assert_eq!(parse_gc_line("[12:00:00] [Render thread/INFO]: 1M->2M(3M)"), None);
    }

    #[test]
    fn gc_arg_only_for_java9_and_not_user_set() {
        assert!(gc_log_arg(17, &[]).unwrap().starts_with("-Xlog:gc:file=logs/gc.log:"));
        assert_eq!(gc_log_arg(8, &[]), None);
        assert_eq!(gc_log_arg(21, &["-Xlog:gc*:file=my.log".into()]), None);
        assert_eq!(gc_log_arg(21, &["-verbose:gc".into()]), None);
        assert!(gc_log_arg(21, &["-XX:+UseG1GC".into()]).is_some());
    }

    #[test]
    fn gc_log_dir_made_for_new_instance() {
        let game = std::env::temp_dir().join(format!("mylauncher-gclog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(&game).unwrap(); // logs 폴더가 없는 새 인스턴스
        assert!(prepare_gc_log_dir(&game));
        assert!(game.join("logs").is_dir());
        assert!(prepare_gc_log_dir(&game)); // 이미 있어도 괜찮다
                                            // 폴더 대신 파일이 있으면 만들 수 없다 → false (인자를 넣지 않는다)
        let bad = game.join("file-game");
        std::fs::write(&bad, "x").unwrap();
        assert!(!prepare_gc_log_dir(&bad));
        let _ = std::fs::remove_dir_all(&game);
    }

    #[test]
    fn heap_warning_edges() {
        let max = 4096; // 90% = 3686.4MB
        let full: Vec<Gc> = (0..=6).map(|i| gc(100.0 + i as f64 * 10.0, 3700)).collect(); // 100~160초, 1분 내내 90% 넘음
        assert_eq!(check(&[], &full, 160.0, max, 12288), Some(Warning::Heap { suggest_mb: Some(6144) }));
        // 한 번이라도 90% 아래로 내려가면 아니다
        let mut dip = full.clone();
        dip[3].after_mb = 3600;
        assert_eq!(check(&[], &dip, 160.0, max, 12288), None);
        // 1분이 다 차지 않았으면(방금 시작) 아니다
        assert_eq!(check(&[], &full[4..], 160.0, max, 12288), None);
        // GC가 3번이 안 되면 아니다
        assert_eq!(check(&[], &[gc(100.0, 4000), gc(160.0, 4000)], 160.0, max, 12288), None);
        // PC 상한에 이미 닿았으면 올릴 값이 없다
        assert_eq!(check(&[], &full, 160.0, max, 4096), Some(Warning::Heap { suggest_mb: None }));
    }

    #[test]
    fn pc_warning_edges_and_suggest() {
        assert_eq!(check(&[pt(2, 900), pt(4, 800), pt(6, 1000)], &[], 6.0, 4096, 12288), Some(Warning::Pc));
        assert_eq!(check(&[pt(2, 900), pt(4, 1024), pt(6, 1000)], &[], 6.0, 4096, 12288), None); // 1GB 딱이면 아니다
        assert_eq!(check(&[pt(4, 800), pt(6, 1000)], &[], 6.0, 4096, 12288), None); // 3번이 안 됐다
        assert_eq!(suggest_ram(4096, 12288), Some(6144));
        assert_eq!(suggest_ram(6144, 7000), None); // 상한(6GB로 내림)보다 크지 않다
        assert_eq!(suggest_ram(3000, 16384), Some(5120));
    }

    #[test]
    fn tail_reads_only_new_lines_and_restarts() {
        let d = std::env::temp_dir().join(format!("mlw-gc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("gc.log");
        let since = std::time::SystemTime::now() - Duration::from_secs(5);
        std::fs::write(&f, "[0.1s][info][gc] Using G1\n[1.0s][info][gc] GC(0) Pause Young (Normal) (G1 Evacuation Pause) 32M->2M(64M) 2ms\n[2.0s][info][gc] GC(1) Pa").unwrap();
        let mut t = GcTail::default();
        assert_eq!(t.read(&f, since).len(), 1);
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&f).unwrap().write_all(b"use Young (Normal) (G1 Evacuation Pause) 40M->9M(64M) 2ms\n").unwrap();
        assert_eq!(t.read(&f, since), vec![Gc { t: 2.0, after_mb: 9, committed_mb: 64 }]); // 잘린 줄을 이어 붙인다
        std::fs::write(&f, "[0.5s][info][gc] GC(0) Pause Young (Normal) (G1 Evacuation Pause) 8M->1M(64M) 2ms\n").unwrap(); // 새 파일
        assert_eq!(t.read(&f, since).len(), 1);
        // 게임을 켜기 전에 쓴 옛 파일은 읽지 않는다
        assert!(GcTail::default().read(&f, std::time::SystemTime::now() + Duration::from_secs(60)).is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}
