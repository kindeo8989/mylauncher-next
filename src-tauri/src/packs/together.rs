// 모드팩의 모드 받기와 게임·모드 로더 받기를 같이 돌리는 도구.
// 같이 돌리기(run_together)는 다른 런처에서 가져올 때 쓴다. 모드팩 설치·업데이트(run.rs)는 게임 쪽 정리까지 기다리는 control::join_settled를 쓰고, 진행률만 여기 것을 쓴다.
//  - 모드 받기가 실패·취소되면 게임 받기는 바로 멈춘다 (그 작업을 버리면 모드 로더 설치 프로그램도 같이 꺼진다).
//  - 게임 받기만 실패하면 모드 받기는 계속하고, 게임 받기의 오류는 따로 돌려준다 (처음 실행할 때 이어서 받으면 된다).
//  - 진행률 줄이 두 갈래가 되므로 하나로 합쳐서 "모드팩과 게임 받는 중... 35% · 모드팩 42% · 게임 28%" 한 줄로 보인다.
use crate::game::download::NET_WAIT_TEXT;
use std::future::Future;
use std::sync::Mutex;

// 모드 받기가 Err이면 그 오류를 바로 돌려주고 (아직 안 끝난 게임 받기는 버려진다), 아니면 둘 다 끝날 때까지 기다린다.
pub async fn run_together<MT, GT>(mods: impl Future<Output = Result<MT, String>>, game: impl Future<Output = Result<GT, String>>) -> Result<(MT, Result<GT, String>), String> {
    let (mut mods, mut game) = (std::pin::pin!(mods), std::pin::pin!(game));
    let (mut mods_done, mut game_done): (Option<MT>, Option<Result<GT, String>>) = (None, None);
    while mods_done.is_none() || game_done.is_none() {
        tokio::select! {
            r = &mut mods, if mods_done.is_none() => mods_done = Some(r?),
            r = &mut game, if game_done.is_none() => game_done = Some(r),
        }
    }
    match (mods_done, game_done) {
        (Some(m), Some(g)) => Ok((m, g)),
        _ => Err("받기가 끝나지 않았어요.".into()),
    }
}

pub const COMBINED_STAGE: &str = "모드팩과 게임 받는 중";

// 게임 받기 안의 단계(이름, 시작 퍼센트, 차지하는 퍼센트). 이름은 game/play/java.rs·game/setup/install.rs와 같다.
const GAME_STAGES: [(&str, u8, u8); 3] = [("Java 받는 중", 0, 10), ("게임 파일 받는 중", 10, 60), ("모드 로더 설치 중", 70, 30)];

// 게임 받기 전체 진행률(0~100). 모르는 단계 이름이면 None.
pub fn game_percent(stage: &str, p: u8) -> Option<u8> {
    let (_, base, span) = GAME_STAGES.iter().find(|s| s.0 == stage)?;
    Some((*base as u32 + *span as u32 * p.min(100) as u32 / 100) as u8)
}

// "<단계>... 42% · 3.4MB/s" 줄에서 (단계, 퍼센트)
pub fn parse_percent(t: &str) -> Option<(String, u8)> {
    let c = crate::re!(r"^(.+?)\.\.\. (\d{1,3})%(?: · (.+))?$").captures(t)?;
    Some((c[1].to_string(), c[2].parse::<u8>().ok()?.min(100)))
}

struct State {
    mods: u8,
    game: u8,
    w_mods: u64,
    w_game: u64,
    stage: &'static str,
    left: &'static str,
    waiting: Option<std::time::Instant>, // "인터넷 연결을 기다리는 중" 줄이 마지막으로 온 때
}

// 두 갈래의 진행률을 합친다. 모드는 받을 바이트 수, 게임은 어림값(w_game)으로 무게를 둔다. 퍼센트는 줄어들지 않는다.
pub struct Mux(Mutex<State>);

impl Mux {
    pub fn new(mods_bytes: u64, game_bytes: u64) -> Self {
        Self::labeled(COMBINED_STAGE, "모드팩", mods_bytes, game_bytes)
    }
    // stage는 합친 줄의 단계 이름, left는 게임 아닌 쪽의 이름
    pub fn labeled(stage: &'static str, left: &'static str, mods_bytes: u64, game_bytes: u64) -> Self {
        Mux(Mutex::new(State { mods: 0, game: 0, w_mods: mods_bytes.max(1), w_game: game_bytes.max(1), stage, left, waiting: None }))
    }
    fn line(s: &State) -> String {
        let total = s.w_mods as u128 + s.w_game as u128;
        let p = ((s.mods as u128 * s.w_mods as u128 + s.game as u128 * s.w_game as u128) / total) as u8;
        // 기다리는 줄은 1초마다 다시 온다. 그동안에는 두 갈래 퍼센트 앞에 기다리는 중이라고 붙인다 (화면은 installTrack.ts splitWait가 나눈다)
        let wait = if s.waiting.is_some_and(|t| t.elapsed().as_secs() < 2) { format!("{NET_WAIT_TEXT} · ") } else { String::new() };
        format!("{}... {p}% · {wait}{} {}% · 게임 {}%", s.stage, s.left, s.mods, s.game)
    }
    // 어느 쪽이든 받기 줄을 보고 기다리는 중인지 적어 둔다
    pub fn note_waiting(&self, t: &str) {
        if t.contains(NET_WAIT_TEXT) {
            self.0.lock().unwrap().waiting = Some(std::time::Instant::now());
        }
    }
    pub fn mods(&self, p: u8) -> String {
        let mut s = self.0.lock().unwrap();
        s.mods = s.mods.max(p);
        Self::line(&s)
    }
    // 모드 쪽 로그 한 줄. stage의 퍼센트는 합친 줄로 바꾸고, 그 밖의 진행 줄("…푸는 중..." 등)은 앞에 빈칸을 붙여 기록만 한다:
    // 그대로 보내면 화면이 새 일로 알고 게임 쪽까지 합친 퍼센트를 지운다. 보통 글은 그대로.
    pub fn mods_line(&self, stage: &str, t: &str) -> String {
        self.note_waiting(t);
        match parse_percent(t) {
            Some((s, p)) if s == stage => self.mods(p),
            Some(_) => format!(" {t}"),
            None if t.starts_with("단계: ") || t.ends_with("...") => format!(" {t}"),
            None => t.to_string(),
        }
    }
    // 게임 받기의 단계 퍼센트 줄. 모르는 단계면 None (그대로 기록만 한다).
    pub fn game(&self, stage: &str, p: u8) -> Option<String> {
        let g = game_percent(stage, p)?;
        let mut s = self.0.lock().unwrap();
        s.game = s.game.max(g);
        Some(Self::line(&s))
    }
    pub fn game_done(&self) -> String {
        let mut s = self.0.lock().unwrap();
        s.game = 100;
        Self::line(&s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    // 버려질 때 표시를 남기는 작업: 중간에 멈췄는지 알아보려고
    struct Flag(Arc<AtomicBool>);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    // 표시는 작업을 만들 때 넣어 둔다 (한 번도 실행되지 않고 버려져도 남도록)
    fn never_ends(dropped: Arc<AtomicBool>) -> impl Future<Output = Result<u8, String>> {
        let flag = Flag(dropped);
        async move {
            let _flag = flag;
            tokio::time::sleep(Duration::from_secs(3600)).await;
            Ok(0)
        }
    }

    #[tokio::test]
    async fn both_ok() {
        let r = run_together(async { Ok::<_, String>(1) }, async { Ok::<_, String>(2) }).await.unwrap();
        assert_eq!((r.0, r.1.unwrap()), (1, 2));
    }

    // 모드 받기가 실패하면 게임 받기는 버려지고, 오류가 그대로 나온다
    #[tokio::test]
    async fn mods_failure_stops_game() {
        let dropped = Arc::new(AtomicBool::new(false));
        let mods = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            Err::<u8, _>("모드 받기 실패".to_string())
        };
        let r = run_together(mods, never_ends(dropped.clone())).await;
        assert_eq!(r.unwrap_err(), "모드 받기 실패");
        assert!(dropped.load(Ordering::SeqCst), "게임 받기가 멈추지 않았어요");
    }

    // 사용자가 취소해서 모드 받기가 취소 오류로 끝나는 경우도 같다
    #[tokio::test]
    async fn cancel_stops_game() {
        let dropped = Arc::new(AtomicBool::new(false));
        let r = run_together(async { Err::<u8, _>(crate::game::control::CANCELLED.to_string()) }, never_ends(dropped.clone())).await;
        assert_eq!(r.unwrap_err(), crate::game::control::CANCELLED);
        assert!(dropped.load(Ordering::SeqCst));
    }

    // 게임 받기만 실패하면 모드 받기는 끝까지 간다
    #[tokio::test]
    async fn game_failure_keeps_mods() {
        let mods = async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            Ok::<_, String>(7)
        };
        let game = async { Err::<u8, _>("게임 받기 실패".to_string()) };
        let (m, g) = run_together(mods, game).await.unwrap();
        assert_eq!(m, 7);
        assert_eq!(g.unwrap_err(), "게임 받기 실패");
    }

    // 둘이 정말 같이 도는지: 각각 100ms씩 기다려도 합쳐서 200ms가 걸리지 않는다
    #[tokio::test]
    async fn runs_at_the_same_time() {
        let start = std::time::Instant::now();
        let w = || async {
            tokio::time::sleep(Duration::from_millis(150)).await;
            Ok::<_, String>(())
        };
        let (_, g) = run_together(w(), w()).await.unwrap();
        g.unwrap();
        assert!(start.elapsed() < Duration::from_millis(280), "{:?}", start.elapsed());
    }

    // 같이 받는 동안 모드 쪽의 다른 진행 줄이 화면의 합친 퍼센트를 지우지 않는다
    #[test]
    fn mods_side_lines_keep_the_percent() {
        let m = Mux::new(1000, 1000);
        assert!(m.mods_line("모드팩 받는 중", "모드팩 받는 중... 50% · 3.4MB/s").starts_with("모드팩과 게임 받는 중... 25% "));
        for t in ["모드팩 설정 파일을 푸는 중...", "막힌 파일 받는 중 (1/3)...", "단계: 다른 일", "다른 일... 10%"] {
            assert_eq!(m.mods_line("모드팩 받는 중", t), format!(" {t}"));
        }
        for t in ["알림: 글", "시간: 설정 파일 풀기 1.2초"] {
            assert_eq!(m.mods_line("모드팩 받는 중", t), t);
        }
    }

    // 끊긴 인터넷을 기다리는 동안에는 합친 줄에도 그 말이 보인다
    #[test]
    fn combined_line_shows_waiting() {
        let m = Mux::new(1000, 1000);
        let line = m.mods_line("모드팩 받는 중", &format!("모드팩 받는 중... 50% · {NET_WAIT_TEXT}"));
        assert_eq!(line, format!("모드팩과 게임 받는 중... 25% · {NET_WAIT_TEXT} · 모드팩 50% · 게임 0%"));
    }

    #[test]
    fn progress_is_combined_and_never_goes_back() {
        assert_eq!(parse_percent("모드팩 받는 중... 42% · 3.4MB/s"), Some(("모드팩 받는 중".into(), 42)));
        assert_eq!(parse_percent("게임 파일 받는 중... 7%"), Some(("게임 파일 받는 중".into(), 7)));
        assert_eq!(parse_percent("단계: 모드팩 받는 중"), None);
        assert_eq!(game_percent("게임 파일 받는 중", 50), Some(40));
        assert_eq!(game_percent("모드 로더 설치 중", 100), Some(100));
        assert_eq!(game_percent("모르는 단계", 10), None);
        let m = Mux::new(1000, 1000);
        assert!(m.mods(50).starts_with("모드팩과 게임 받는 중... 25% · 모드팩 50% · 게임 0%"));
        assert!(m.game("게임 파일 받는 중", 100).unwrap().starts_with("모드팩과 게임 받는 중... 60% ")); // (모드 50 + 게임 70) / 2
        assert!(m.mods(10).contains("모드팩 50%")); // 줄어들지 않는다
        assert!(m.game_done().starts_with("모드팩과 게임 받는 중... 75% "));
        assert_eq!(m.game("모르는 단계", 1), None);
    }
}
