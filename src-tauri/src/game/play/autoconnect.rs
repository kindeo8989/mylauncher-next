// 게임을 켜면 바로 서버에 들어가는 기능(자동 접속)에서, 서버가 꺼져 있으면 들어가지 않고 메인 화면으로 시작하게 한다.
// 켜기 직전에 서버 상태를 확인한다 (최대 3초). 꺼져 있거나 확인하지 못하면 주소를 넣지 않는다.
use serde_json::Value;
use std::future::Future;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CHECK_LIMIT: Duration = Duration::from_secs(3);
pub const OFFLINE_NOTE: &str = "알림: 서버가 꺼져 있어 메인 화면으로 시작해요";
// 도메인의 SRV를 확인하지 못해 진짜 서버 자리를 모를 때 (home/server.rs)
pub const UNSURE_NOTE: &str = "알림: 서버가 켜져 있는지 확인하지 못해 메인 화면으로 시작해요";

// 내 서버 화면의 [접속하기]: 다음 게임 시작에 한 번만 이 주소로 바로 들어간다. 90초 안에 게임이 켜지지 않으면 버린다.
static JOIN_ONCE: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const JOIN_LIFETIME: Duration = Duration::from_secs(90);

pub fn arm_join(addr: &str) {
    *JOIN_ONCE.lock().unwrap() = Some((addr.to_string(), Instant::now()));
}

pub fn disarm_join() {
    *JOIN_ONCE.lock().unwrap() = None;
}

// 게임을 켤 때 부른다. 있으면 한 번만 돌려주고 비운다.
pub fn take_join() -> Option<String> {
    JOIN_ONCE.lock().unwrap().take().filter(|(_, t)| t.elapsed() < JOIN_LIFETIME).map(|(a, _)| a)
}

// "주소" 또는 "주소:포트" → (주소, 포트). 포트가 없으면 25565.
pub fn split_address(addr: &str) -> Option<(String, u16)> {
    match addr.rsplit_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)).filter(|(h, _): &(String, u16)| !h.is_empty()),
        None => Some((addr.to_string(), 25565)).filter(|(h, _)| !h.is_empty()),
    }
}

// (넣을 주소, 알릴 말). only_online이 꺼져 있으면 확인 없이 그대로 쓴다.
pub async fn resolve<F, Fut>(addr: &str, only_online: bool, check: F) -> (Option<String>, Option<String>)
where
    F: FnOnce(String, u16) -> Fut,
    Fut: Future<Output = Value>,
{
    if !only_online {
        return (Some(addr.to_string()), None);
    }
    let Some((host, port)) = split_address(addr) else { return (Some(addr.to_string()), None) };
    let status = tokio::time::timeout(CHECK_LIMIT, check(host, port)).await.ok();
    match status {
        Some(v) if v["online"] == true => (Some(addr.to_string()), None),
        Some(v) if v["reason"] == crate::home::server::SRV_UNKNOWN => (None, Some(UNSURE_NOTE.to_string())),
        _ => (None, Some(OFFLINE_NOTE.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn online_offline_and_timeout() {
        let on = resolve("a.com:25565", true, |_, _| async { json!({ "online": true }) }).await;
        assert_eq!(on, (Some("a.com:25565".into()), None));
        let off = resolve("a.com", true, |_, _| async { json!({ "online": false, "reason": "refused" }) }).await;
        assert_eq!(off, (None, Some(OFFLINE_NOTE.into())));
        let unsure = resolve("a.com", true, |_, _| async { json!({ "online": false, "reason": "srv-unknown" }) }).await;
        assert_eq!(unsure, (None, Some(UNSURE_NOTE.into())));
        let slow = resolve("a.com", true, |_, _| async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            json!({ "online": true })
        })
        .await;
        assert_eq!(slow.0, None);
    }

    #[tokio::test]
    async fn switch_off_skips_check() {
        let r = resolve("a.com", false, |_, _| async { panic!("확인하면 안 돼요") }).await;
        assert_eq!(r, (Some("a.com".into()), None));
    }

    #[test]
    fn only_online_defaults_on_and_instance_can_override() {
        use crate::game::instance::{clean_overrides, effective_settings};
        let g = crate::game::settings::defaults();
        assert_eq!(effective_settings(&g, &Default::default())["autoConnectOnlyOnline"], true);
        let o = clean_overrides(&json!({ "autoConnectOnlyOnline": false }));
        assert_eq!(o.auto_connect_only_online, Some(false));
        assert_eq!(effective_settings(&g, &o)["autoConnectOnlyOnline"], false);
        let mut g2 = g.clone();
        g2["autoConnectOnlyOnline"] = false.into();
        assert_eq!(effective_settings(&g2, &Default::default())["autoConnectOnlyOnline"], false);
    }

    #[test]
    fn splits_addresses() {
        assert_eq!(split_address("a.com:1234"), Some(("a.com".into(), 1234)));
        assert_eq!(split_address("a.com"), Some(("a.com".into(), 25565)));
        assert_eq!(split_address(":1"), None);
        assert_eq!(split_address("a.com:x"), None);
    }
}

#[cfg(test)]
mod join_tests {
    use super::*;

    #[test]
    fn join_is_used_once() {
        disarm_join();
        assert_eq!(take_join(), None);
        arm_join("localhost:25565");
        assert_eq!(take_join().as_deref(), Some("localhost:25565"));
        assert_eq!(take_join(), None); // 한 번만
        arm_join("localhost:1");
        disarm_join();
        assert_eq!(take_join(), None);
    }
}
