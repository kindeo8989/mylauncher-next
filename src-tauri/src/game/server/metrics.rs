// 켜진 서버의 자원 표시: 메모리(작업 집합)와 CPU. 화면이 보는 서버만 2초마다 묻는다.
// 새 크레이트 없이 windows-sys의 GetProcessMemoryInfo·GetProcessTimes를 쓴다.
use super::run;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

// 서버마다 지난번에 잰 (CPU 시간 100ns 단위, 잰 때). CPU %는 두 번 잰 값의 차이로 낸다.
static LAST: LazyLock<Mutex<HashMap<String, (u64, Instant)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// (CPU 시간 합 100ns 단위, 메모리 바이트). 프로세스를 열지 못하면 None.
#[cfg(windows)]
fn sample(pid: u32) -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut creation, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
        let times_ok = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user) != 0;
        let mut mem: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let mem_ok = GetProcessMemoryInfo(h, &mut mem, mem.cb) != 0;
        CloseHandle(h);
        if !times_ok || !mem_ok {
            return None;
        }
        let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        Some((ft(kernel) + ft(user), mem.WorkingSetSize as u64))
    }
}

#[cfg(not(windows))]
fn sample(_pid: u32) -> Option<(u64, u64)> {
    None
}

// CPU 사용률(%): 지난번 이후 쓴 CPU 시간 ÷ 흐른 시간 ÷ 코어 수 (작업 관리자와 같은 방식)
pub fn cpu_percent(prev: (u64, Instant), now_cpu: u64, now: Instant, cores: usize) -> f64 {
    let wall = now.duration_since(prev.1).as_secs_f64();
    if wall <= 0.0 || cores == 0 {
        return 0.0;
    }
    let used = now_cpu.saturating_sub(prev.0) as f64 / 10_000_000.0; // 초
    (used / wall / cores as f64 * 100.0).clamp(0.0, 100.0)
}

#[tauri::command]
pub fn server_metrics(id: String) -> Value {
    let Some((pid, secs)) = run::process_of(&id) else {
        LAST.lock().unwrap().remove(&id);
        return json!({ "ok": true, "running": false });
    };
    let Some((cpu, mem)) = sample(pid) else { return json!({ "ok": true, "running": true, "uptimeSecs": secs }) };
    let now = Instant::now();
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let pct = LAST.lock().unwrap().insert(id, (cpu, now)).map(|prev| cpu_percent(prev, cpu, now, cores));
    json!({ "ok": true, "running": true, "memMb": mem / (1024 * 1024), "cpu": pct.map(|p| (p * 10.0).round() / 10.0), "uptimeSecs": secs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cpu_math() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(2);
        // 2초 동안 CPU를 1초(= 1천만 틱) 썼고 코어가 4개 → 12.5%
        assert!((cpu_percent((0, t0), 10_000_000, t1, 4) - 12.5).abs() < 0.01);
        // 시간이 거꾸로 가거나 같으면 0
        assert_eq!(cpu_percent((5, t1), 10, t0, 4), 0.0);
        // 100%를 넘지 않는다
        assert_eq!(cpu_percent((0, t0), 1_000_000_000, t1, 1), 100.0);
    }

    #[cfg(windows)]
    #[test]
    fn samples_own_process() {
        let (cpu, mem) = sample(std::process::id()).expect("자기 프로세스는 잴 수 있어요");
        assert!(mem > 1024 * 1024 && cpu > 0);
    }
}
