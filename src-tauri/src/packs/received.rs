// 인터넷에서 파일 조각을 실제로 받은 때를 화면에 알린다 (설치 화면의 "마지막으로 받은 지 2초").
// 진행률 줄은 받는 것이 없어도 1초마다 다시 나오므로 그걸로는 알 수 없다. 여기서는 받은 바이트가 늘어난 초에만 packs:received를 보낸다.
use crate::game::download::RECEIVED;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

// work가 받는 것을 지켜본다. 이 일 안에서 받은 것만 센다 (동시에 도는 다른 받기는 세지 않는다).
pub async fn watched<T>(app: &AppHandle, work: impl Future<Output = T>) -> T {
    watch(
        Duration::from_secs(1),
        || {
            let _ = app.emit("packs:received", ());
        },
        work,
    )
    .await
}

async fn watch<T>(every: Duration, tell: impl Fn(), work: impl Future<Output = T>) -> T {
    let count = Arc::new(AtomicU64::new(0));
    let mut work = Box::pin(RECEIVED.scope(count.clone(), work));
    let mut ticker = tokio::time::interval(every);
    let mut seen = 0;
    loop {
        tokio::select! {
            biased;
            r = &mut work => return r,
            _ = ticker.tick() => {
                let now = count.load(Ordering::Relaxed);
                if now != seen {
                    seen = now;
                    tell();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn got(n: u64) {
        let _ = RECEIVED.try_with(|c| c.fetch_add(n, Ordering::Relaxed));
    }

    // 받은 것이 있을 때만 알린다: 조용히 멈춰 있는 동안에는 한 번도 알리지 않는다
    #[tokio::test]
    async fn tells_only_when_bytes_arrive() {
        let told = AtomicU64::new(0);
        let tell = || {
            told.fetch_add(1, Ordering::Relaxed);
        };
        let r = watch(Duration::from_millis(10), tell, async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            assert_eq!(told.load(Ordering::Relaxed), 0, "받은 것이 없는데 알렸어요");
            got(100);
            tokio::time::sleep(Duration::from_millis(60)).await;
            assert_eq!(told.load(Ordering::Relaxed), 1);
            tokio::time::sleep(Duration::from_millis(60)).await;
            assert_eq!(told.load(Ordering::Relaxed), 1, "멈춰 있는데 또 알렸어요");
            7
        })
        .await;
        assert_eq!(r, 7);
        got(1); // 지켜보는 일 밖에서는 아무 일도 없다
        assert_eq!(told.load(Ordering::Relaxed), 1);
    }
}
