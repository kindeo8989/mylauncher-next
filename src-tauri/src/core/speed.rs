// 받기 속도와 남은 시간을 재서 "3.4MB/s · 약 2분 남음" 같은 글자로 만든다 (기존 core/speed-meter.js).
// 속도는 최근 5초 동안 받은 양으로 계산해서 값이 널뛰지 않게 하고, 받기 시작 직후 3초는 부정확해서 보여 주지 않는다.
use std::collections::VecDeque;
use std::time::Instant;

const MB: f64 = 1024.0 * 1024.0;

// 받기 속도 제한: 여러 파일이 같이 쓰는 하나의 "시간표". 바이트를 쓰기 전에 wait를 부르면 제한 속도를 넘지 않게 기다리게 한다.
pub struct Throttle {
    limit_bps: u64, // 0이면 제한 없음
    next: std::sync::Mutex<Instant>,
}

impl Throttle {
    pub fn new(limit_bps: u64) -> Throttle {
        Throttle { limit_bps, next: std::sync::Mutex::new(Instant::now()) }
    }

    // bytes만큼 쓰려면 지금부터 얼마나 기다려야 하는가 (자리를 미리 잡아 둔다)
    pub fn reserve(&self, bytes: u64, now: Instant) -> std::time::Duration {
        if self.limit_bps == 0 {
            return std::time::Duration::ZERO;
        }
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        let start = (*next).max(now);
        *next = start + std::time::Duration::from_secs_f64(bytes as f64 / self.limit_bps as f64);
        start.saturating_duration_since(now)
    }

    pub async fn wait(&self, bytes: u64) {
        let delay = self.reserve(bytes, Instant::now());
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
    }
}

pub fn format_speed(bps: f64) -> String {
    if bps >= MB {
        format!("{:.1}MB/s", bps / MB)
    } else {
        format!("{}KB/s", ((bps / 1024.0).round() as u64).max(1))
    }
}

// 남은 시간: 초는 5초 단위로 올림해서 숫자가 정신없이 바뀌지 않게 한다.
pub fn format_eta(seconds: f64) -> String {
    if seconds < 60.0 {
        return format!("약 {}초 남음", ((seconds / 5.0).ceil() * 5.0).max(5.0) as u64);
    }
    let minutes = (seconds / 60.0).ceil() as u64;
    if minutes < 60 {
        return format!("약 {minutes}분 남음");
    }
    format!("약 {}시간 {}분 남음", minutes / 60, minutes % 60)
}

pub struct SpeedMeter {
    samples: VecDeque<(f64, u64)>, // (ms, bytes)
    start: Instant,
    window_ms: f64,
    warmup_ms: f64,
}

impl Default for SpeedMeter {
    fn default() -> Self {
        SpeedMeter { samples: VecDeque::new(), start: Instant::now(), window_ms: 5000.0, warmup_ms: 3000.0 }
    }
}

impl SpeedMeter {
    // 지금까지 받은 양과 전체를 알린다. 보여 줄 값이 아직 없으면 None.
    pub fn update(&mut self, done: u64, total: u64) -> Option<String> {
        let t = self.start.elapsed().as_secs_f64() * 1000.0;
        self.update_at(t, done, total)
    }

    pub fn update_at(&mut self, t: f64, done: u64, total: u64) -> Option<String> {
        if let Some(&(_, last)) = self.samples.back() {
            if done < last {
                self.samples.clear(); // 받은 양이 줄어들면(다시 받기 등) 처음부터 다시 잰다
            }
        }
        self.samples.push_back((t, done));
        while let Some(&(st, _)) = self.samples.front() {
            if t - st > self.window_ms {
                self.samples.pop_front();
            } else {
                break;
            }
        }
        let (ft, fb) = *self.samples.front()?;
        let elapsed = t - ft;
        if self.samples.len() < 2 || elapsed < self.warmup_ms {
            return None;
        }
        let bps = (done - fb) as f64 / elapsed * 1000.0;
        if bps <= 0.0 {
            return None;
        }
        let mut parts = vec![format_speed(bps)];
        if total > done {
            parts.push(format_eta((total - done) as f64 / bps));
        }
        Some(parts.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_text() {
        assert_eq!(format_speed(3.4 * MB), "3.4MB/s");
        assert_eq!(format_speed(100.0), "1KB/s");
        assert_eq!(format_eta(3.0), "약 5초 남음");
        assert_eq!(format_eta(61.0), "약 2분 남음");
        assert_eq!(format_eta(3700.0), "약 1시간 2분 남음");
    }

    #[test]
    fn throttle_spaces_out_bytes() {
        use std::time::Duration;
        let now = Instant::now();
        // 제한 없음: 기다리지 않는다
        assert_eq!(Throttle::new(0).reserve(10_000_000, now), Duration::ZERO);
        // 초당 1MB: 첫 조각은 바로, 그다음 조각은 앞 조각이 끝날 때까지 기다린다 (여러 파일이 같은 시간표를 쓴다)
        let t = Throttle::new(1024 * 1024);
        let first = t.reserve(512 * 1024, now);
        assert!(first < Duration::from_millis(50), "{first:?}");
        let second = t.reserve(512 * 1024, now);
        assert!(second >= Duration::from_millis(450) && second <= Duration::from_millis(550), "{second:?}");
        let third = t.reserve(512 * 1024, now);
        assert!(third >= Duration::from_millis(950) && third <= Duration::from_millis(1050), "{third:?}");
        // 한참 지난 뒤에는 밀린 시간표가 쌓여 있지 않다
        assert!(t.reserve(1024, now + Duration::from_secs(60)) < Duration::from_millis(50));
    }

    #[test]
    fn meter_warmup_and_rate() {
        let mut m = SpeedMeter::default();
        assert!(m.update_at(0.0, 0, 10_000_000).is_none());
        assert!(m.update_at(1000.0, 1_000_000, 10_000_000).is_none()); // 아직 3초 전
        let text = m.update_at(4000.0, 4 * 1024 * 1024, 10_000_000).unwrap();
        assert!(text.starts_with("1.0MB/s"), "{text}");
    }
}
