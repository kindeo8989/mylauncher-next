// 받기 속도와 남은 시간을 재서 "3.4MB/s · 약 2분 남음" 같은 글자로 만든다 (기존 core/speed-meter.js).
// 속도는 최근 5초 동안 받은 양으로 계산해서 값이 널뛰지 않게 하고, 받기 시작 직후 3초는 부정확해서 보여 주지 않는다.
use std::collections::VecDeque;
use std::time::Instant;

const MB: f64 = 1024.0 * 1024.0;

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
    fn meter_warmup_and_rate() {
        let mut m = SpeedMeter::default();
        assert!(m.update_at(0.0, 0, 10_000_000).is_none());
        assert!(m.update_at(1000.0, 1_000_000, 10_000_000).is_none()); // 아직 3초 전
        let text = m.update_at(4000.0, 4 * 1024 * 1024, 10_000_000).unwrap();
        assert!(text.starts_with("1.0MB/s"), "{text}");
    }
}
