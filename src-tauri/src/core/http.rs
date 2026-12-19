// 인터넷 요청 공통 도구. 모든 요청에 런처 이름(User-Agent)과 시간 제한을 붙이고, 응답 크기를 제한해 읽는다.
use futures_util::StreamExt;
use std::time::Duration;

// ---- 네트워크 설정 (설정 > 네트워크) ----
// 프록시·연결 제한 시간·받기 멈춤 시간·받기 속도 제한. 설정 파일에서 읽고, 설정이 저장될 때마다 reload로 다시 맞춘다.
#[derive(Clone, Debug, PartialEq)]
pub struct NetConf {
    pub proxy: Option<String>, // 켜져 있고 주소가 맞을 때만
    pub connect_secs: u64,
    pub stall_secs: u64,
    pub limit_bps: u64, // 초당 바이트, 0이면 제한 없음
}

impl NetConf {
    // 값은 settings::normalize를 거쳐 온 것이라 믿을 수 있지만, 그래도 범위를 한 번 더 맞춘다.
    pub fn from_settings(s: &serde_json::Value) -> NetConf {
        let n = |k: &str, min: i64, max: i64, d: i64| s[k].as_i64().unwrap_or(d).clamp(min, max);
        let proxy = if s["proxyEnabled"] == true { crate::game::settings::normalize_proxy(&s["proxyAddress"]) } else { None };
        NetConf {
            proxy,
            connect_secs: n("connectTimeoutSec", 5, 60, crate::game::settings::DEFAULT_CONNECT_TIMEOUT) as u64,
            stall_secs: n("stallTimeoutSec", 10, 120, crate::game::settings::DEFAULT_STALL_TIMEOUT) as u64,
            limit_bps: n("downloadLimitMB", 0, crate::game::settings::MAX_DOWNLOAD_LIMIT_MB, 0) as u64 * 1024 * 1024,
        }
    }
}

// 프록시와 연결 시간을 붙인 요청 도구 틀. 프록시 주소가 이상해서 만들지 못하면 프록시 없이 만든다.
pub fn builder_with(conf: &NetConf) -> reqwest::ClientBuilder {
    let b = reqwest::Client::builder().user_agent(crate::core::paths::user_agent()).connect_timeout(Duration::from_secs(conf.connect_secs));
    match conf.proxy.as_deref().and_then(|p| reqwest::Proxy::all(p).ok()) {
        // 내 PC 안의 주소는 프록시를 거치지 않는다
        Some(px) => b.proxy(px.no_proxy(reqwest::NoProxy::from_string("localhost,127.0.0.1,::1"))),
        None => b,
    }
}

// 연결 진단처럼 틀을 직접 꾸며 쓰는 곳용: 프록시만 붙인다.
pub fn with_proxy(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    match conf().proxy.as_deref().and_then(|p| reqwest::Proxy::all(p).ok()) {
        Some(px) => b.proxy(px.no_proxy(reqwest::NoProxy::from_string("localhost,127.0.0.1,::1"))),
        None => b,
    }
}

fn build(conf: &NetConf) -> reqwest::Client {
    builder_with(conf).build().or_else(|_| builder_with(&NetConf { proxy: None, ..conf.clone() }).build()).expect("http client")
}

// 한 번만 만들고 복제해서 쓴다 (복제는 가볍고 연결 묶음을 같이 쓴다). 다시 쓰면 연결·인증서 목록을 매번 새로 읽지 않는다.
// 설정이 바뀌면 reload가 새로 만들어 끼운다.
static STATE: std::sync::LazyLock<std::sync::RwLock<(NetConf, reqwest::Client)>> = std::sync::LazyLock::new(|| {
    let conf = NetConf::from_settings(&crate::game::settings::load());
    let client = build(&conf);
    std::sync::RwLock::new((conf, client))
});

pub fn client() -> reqwest::Client {
    STATE.read().unwrap_or_else(|e| e.into_inner()).1.clone()
}

pub fn conf() -> NetConf {
    STATE.read().unwrap_or_else(|e| e.into_inner()).0.clone()
}

// 설정이 저장될 때 부른다. 바뀐 것이 없으면 아무것도 하지 않는다 (연결 묶음을 버리지 않으려고).
pub fn reload(settings: &serde_json::Value) {
    let conf = NetConf::from_settings(settings);
    if STATE.read().unwrap_or_else(|e| e.into_inner()).0 == conf {
        return;
    }
    let client = build(&conf);
    *STATE.write().unwrap_or_else(|e| e.into_inner()) = (conf, client);
}

// 리다이렉트(다른 주소로 넘기기)를 따라가지 않는 요청 도구 (스킨·공지 사진처럼 주소를 검사한 곳만 받을 때)
pub fn client_no_redirect() -> reqwest::Client {
    let conf = conf();
    let no_redirect = |c: &NetConf| builder_with(c).redirect(reqwest::redirect::Policy::none()).build();
    // 프록시 때문에 만들지 못하면 프록시 없이 만든다 (따라가지 않는 규칙은 그대로)
    no_redirect(&conf).or_else(|_| no_redirect(&NetConf { proxy: None, ..conf.clone() })).expect("http client")
}

#[derive(Debug)]
pub enum FetchError {
    Timeout,
    Status(u16),
    TooLarge,
    Other(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Timeout => write!(f, "시간 초과"),
            FetchError::Status(s) => write!(f, "HTTP {s}"),
            FetchError::TooLarge => write!(f, "응답이 너무 커요."),
            FetchError::Other(e) => write!(f, "{e}"),
        }
    }
}

impl From<reqwest::Error> for FetchError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            FetchError::Timeout
        } else if let Some(s) = e.status() {
            FetchError::Status(s.as_u16())
        } else {
            FetchError::Other(short_error(&e))
        }
    }
}

// reqwest 오류 글자는 주소가 섞여 길어서, 원인만 짧게 꺼낸다.
pub fn short_error(e: &reqwest::Error) -> String {
    use std::error::Error;
    let mut msg = if e.is_connect() {
        "연결 실패".to_string()
    } else if e.is_timeout() {
        "시간 초과".to_string()
    } else {
        "요청 실패".to_string()
    };
    let mut src = e.source();
    while let Some(s) = src {
        let t = s.to_string();
        if !t.is_empty() && !t.contains("http") {
            msg = format!("{msg}: {t}");
            break;
        }
        src = s.source();
    }
    msg
}

// GET으로 받아 최대 max_bytes까지만 읽는다. 시간이 timeout을 넘으면 멈춘다.
pub async fn get_limited(client: &reqwest::Client, url: &str, max_bytes: usize, timeout: Duration, headers: &[(&str, &str)]) -> Result<Vec<u8>, FetchError> {
    let fut = async {
        let mut req = client.get(url);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let res = req.send().await?;
        let status = res.status();
        if !status.is_success() {
            return Err(FetchError::Status(status.as_u16()));
        }
        if let Some(len) = res.content_length() {
            if len as usize > max_bytes {
                return Err(FetchError::TooLarge);
            }
        }
        let mut out = Vec::new();
        let mut stream = res.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            if out.len() + chunk.len() > max_bytes {
                return Err(FetchError::TooLarge);
            }
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    };
    match tokio::time::timeout(timeout, fut).await {
        Ok(r) => r,
        Err(_) => Err(FetchError::Timeout),
    }
}

pub async fn get_json_limited(client: &reqwest::Client, url: &str, max_bytes: usize, timeout: Duration) -> Result<serde_json::Value, FetchError> {
    let bytes = get_limited(client, url, max_bytes, timeout, &[("Accept", "application/json")]).await?;
    serde_json::from_slice(&bytes).map_err(|e| FetchError::Other(format!("JSON 오류: {e}")))
}

// ---- 일시 오류 재시도·안내 ----
// GitHub 같은 서버가 잠깐 502/503/504를 내는 일이 있다. 이럴 때는 몇 초 쉬고 다시 해 본다.
pub const RETRY_SHORT: [Duration; 1] = [Duration::from_secs(2)];

// 다시 해 볼 만한 서버 상태인가 (요청 시간 초과 408, 서버 쪽 5xx). 404·403 같은 건 다시 해도 소용없다.
pub fn is_transient_status(s: u16) -> bool {
    s == 408 || (500..600).contains(&s)
}

// 사용자에게 보일 서버 오류 문구. 5xx는 "서버 쪽 일시 문제", 그 밖(404 등)은 "아직 없음"으로 쉬운 말로 알려 준다.
// 숫자(상태 코드)는 런처 주인이 원인을 찾을 수 있게 맨 끝 괄호에만 둔다.
pub fn status_message(what: &str, s: u16) -> String {
    if is_transient_status(s) {
        format!("{what} 서버(GitHub)가 일시적으로 불안정해요. 잠시 뒤에 다시 시도해 주세요. ({s})")
    } else if s == 429 {
        format!("요청이 너무 많아서 서버가 잠깐 막았어요. 몇 분 뒤에 다시 시도해 주세요. ({s})")
    } else if s == 401 || s == 403 {
        format!("서버가 {what} 요청을 거절했어요. 잠시 뒤에 다시 시도해 주세요. ({s})")
    } else {
        format!("서버에서 {what}{} 찾지 못했어요. 아직 올라오지 않았을 수 있어요. ({s})", eul(what))
    }
}

// 받침이 있으면 "을", 없으면 "를" (한글이 아니면 "을(를)")
pub fn eul(word: &str) -> &'static str {
    match word.chars().last() {
        Some(c @ '가'..='힣') => {
            if (c as u32 - 0xAC00).is_multiple_of(28) {
                "를"
            } else {
                "을"
            }
        }
        _ => "을(를)",
    }
}

// f를 실행하고, again(결과)가 true이면 delays의 간격만큼 쉬었다가 다시 실행한다. 간격이 다 떨어지면 마지막 결과를 돌려준다.
pub async fn with_retry<T, F, Fut, P>(delays: &[Duration], mut f: F, again: P) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
    P: Fn(&Result<T, String>) -> bool,
{
    let mut tried = 0;
    loop {
        let r = f().await;
        if tried < delays.len() && again(&r) {
            tokio::time::sleep(delays[tried]).await;
            tried += 1;
            continue;
        }
        return r;
    }
}

// 연결이 안 되거나 시간이 초과된 오류 글자인가 (short_error가 만든 글자 기준)
pub fn is_transient_error_text(e: &str) -> bool {
    ["연결 실패", "시간 초과", "연결하지 못했", "응답하지 않았", "느려서"].iter().any(|k| e.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn transient_status_and_messages() {
        assert!(is_transient_status(504) && is_transient_status(503) && is_transient_status(408));
        assert!(!is_transient_status(404) && !is_transient_status(403) && !is_transient_status(429));
        assert!(status_message("설치 파일", 504).contains("일시적으로 불안정"));
        assert!(status_message("설치 파일", 504).contains("(504)"));
        assert_eq!(status_message("설치 파일", 410), "서버에서 설치 파일을 찾지 못했어요. 아직 올라오지 않았을 수 있어요. (410)");
        assert!(status_message("설치 파일", 429).contains("너무 많아서") && status_message("설치 파일", 403).contains("거절"));
        assert!(status_message("패치노트", 404).starts_with("서버에서 패치노트를 찾지"));
        assert!(is_transient_error_text("연결 실패: dns") && is_transient_error_text("시간 초과"));
        assert!(!is_transient_error_text("서명이 맞지 않아요"));
    }

    #[tokio::test]
    async fn retries_until_success_or_limit() {
        let zero = [Duration::ZERO; 3];
        let n = AtomicUsize::new(0);
        let r = with_retry(
            &zero,
            || {
                let c = n.fetch_add(1, Ordering::SeqCst);
                async move {
                    if c < 2 {
                        Err("시간 초과".to_string())
                    } else {
                        Ok(7)
                    }
                }
            },
            |r| matches!(r, Err(e) if is_transient_error_text(e)),
        )
        .await;
        assert_eq!(r, Ok(7));
        assert_eq!(n.load(Ordering::SeqCst), 3);

        // 계속 실패하면 처음 1번 + 재시도 3번 = 4번 하고 마지막 오류를 돌려준다
        let n = AtomicUsize::new(0);
        let r: Result<u8, String> = with_retry(
            &zero,
            || {
                n.fetch_add(1, Ordering::SeqCst);
                async { Err("연결 실패".to_string()) }
            },
            |r| r.is_err(),
        )
        .await;
        assert!(r.is_err());
        assert_eq!(n.load(Ordering::SeqCst), 4);

        // 다시 해 볼 필요가 없는 오류는 1번만 한다
        let n = AtomicUsize::new(0);
        let r: Result<u8, String> = with_retry(
            &zero,
            || {
                n.fetch_add(1, Ordering::SeqCst);
                async { Err("404".to_string()) }
            },
            |r| matches!(r, Err(e) if is_transient_error_text(e)),
        )
        .await;
        assert!(r.is_err());
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }
}
