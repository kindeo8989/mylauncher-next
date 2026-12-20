// 여러 파일을 동시에 받는다. 이미 있는 파일은 크기·지문(sha1)으로 확인해 건너뛰고, 받은 파일도 지문을 확인한다.
// 진행률은 1초에 한 번 "<단계>... 42% · 3.4MB/s · 약 2분 남음" 줄로 알린다 (화면 play.js가 이 모양을 읽는다).
use crate::core::speed::{SpeedMeter, Throttle};
use futures_util::{stream, StreamExt};
use sha1::Digest;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub struct DlFile {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

pub fn sha1_file(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = sha1::Sha1::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex::encode(h.finalize()))
}

// 지문을 기억해 두고 크기와 고친 시각이 그대로면 다시 계산하지 않는다 (런처가 켜져 있는 동안만).
// 목록·업데이트 확인용이다. 받은 파일의 확인에는 쓰지 않는다.
pub fn sha1_file_cached(path: &Path) -> Option<String> {
    type Seen = std::collections::HashMap<PathBuf, (u64, std::time::SystemTime, String)>;
    static SEEN: std::sync::LazyLock<std::sync::Mutex<Seen>> = std::sync::LazyLock::new(Default::default);
    let m = std::fs::metadata(path).ok()?;
    let (len, time) = (m.len(), m.modified().ok()?);
    if let Some((_, _, sha1)) = SEEN.lock().unwrap().get(path).filter(|s| s.0 == len && s.1 == time) {
        return Some(sha1.clone());
    }
    let sha1 = sha1_file(path)?;
    SEEN.lock().unwrap().insert(path.to_path_buf(), (len, time, sha1.clone()));
    Some(sha1)
}

// 이미 받은 파일인지: 크기가 맞고, full_check면 지문까지 맞는지.
pub fn is_valid(f: &DlFile, full_check: bool) -> bool {
    let Ok(meta) = std::fs::metadata(&f.path) else { return false };
    if let Some(size) = f.size {
        if meta.len() != size {
            return false;
        }
    }
    match (&f.sha1, full_check || f.size.is_none()) {
        (Some(want), true) => sha1_file(&f.path).is_some_and(|got| got.eq_ignore_ascii_case(want)),
        _ => true,
    }
}

const KEY_HOST: &str = "edge.forgecdn.net";
struct Keyed {
    key: String,
}

// 리다이렉트로 넘어갈 다음 주소: 믿을 서버(core/trusted.rs)의 https 주소일 때만.
fn next_hop(cur: &url::Url, location: &str) -> Result<url::Url, String> {
    let next = cur.join(location).map_err(|_| "받는 주소가 올바르지 않아요".to_string())?;
    if crate::core::trusted::is_trusted_url(&next) {
        Ok(next)
    } else {
        Err(format!("믿을 수 없는 서버로 넘어가서 받지 않았어요: {}", next.host_str().unwrap_or("?")))
    }
}

// 처음 주소 검사: https만, 지문이 없는 파일(need_trusted)은 믿을 서버여야 한다.
fn first_hop(url: &str, need_trusted: bool) -> Result<url::Url, String> {
    let u = url::Url::parse(url).map_err(|_| "받는 주소가 올바르지 않아요".to_string())?;
    if u.scheme() != "https" {
        return Err("https 주소만 받아요".into());
    }
    if need_trusted && !crate::core::trusted::is_trusted_url(&u) {
        return Err("지문이 없는 파일은 믿을 서버에서만 받아요".into());
    }
    Ok(u)
}

// 파일 받기 요청을 보낸다. client는 리다이렉트를 따라가지 않는 것이고, 넘어가는 주소는 여기서 한 단계씩 믿을 서버인지 보며 따라간다.
// 열쇠가 있고 CurseForge의 edge 주소이면 그 요청에만 열쇠를 붙인다 (넘어간 서버에는 보내지 않는다).
async fn open(client: &reqwest::Client, key: Option<&Keyed>, url: &str, need_trusted: bool) -> Result<reqwest::Response, String> {
    let short = |e: reqwest::Error| crate::core::http::short_error(&e);
    let mut cur = first_hop(url, need_trusted)?;
    for _ in 0..=crate::core::trusted::MAX_REDIRECTS {
        let mut res = None;
        if let Some(k) = key.filter(|_| cur.host_str() == Some(KEY_HOST)) {
            let r = client.get(cur.clone()).header("x-api-key", &k.key).send().await.map_err(short)?;
            // 열쇠를 받아 주지 않으면 예전처럼 열쇠 없이 받아 본다
            if !matches!(r.status().as_u16(), 401 | 403) {
                res = Some(r);
            }
        }
        let res = match res {
            Some(r) => r,
            None => client.get(cur.clone()).send().await.map_err(short)?,
        };
        if !res.status().is_redirection() {
            return Ok(res);
        }
        let loc = res.headers().get("location").and_then(|l| l.to_str().ok()).ok_or("넘어갈 주소가 없어요")?;
        cur = next_hop(&cur, loc)?;
    }
    Err("주소가 너무 많이 넘어가요".into())
}

// 받는 동안 지킬 설정 (설정 > 네트워크): 멈춤 시간과 속도 제한. 속도 제한은 같이 받는 모든 파일이 하나를 나눠 쓴다.
pub struct Pace {
    stall: Duration,
    throttle: Throttle,
}

impl Pace {
    pub fn current() -> Pace {
        let conf = crate::core::http::conf();
        Pace { stall: Duration::from_secs(conf.stall_secs), throttle: Throttle::new(conf.limit_bps) }
    }
}

// 지문이 없고 크기를 아는 파일이 받은 크기와 같은지. 지문이 있거나 크기를 모르면 따지지 않는다.
fn size_matches(has_sha1: bool, size: Option<u64>, got: u64) -> bool {
    has_sha1 || size.is_none_or(|s| s == got)
}

// 받아도 되는 최대 바이트. 적힌 크기가 가끔 틀려도(지문은 맞는) 받아지던 파일이 계속 받아지도록, 지문이 있으면 크기의 2배와 크기+64MiB 중 큰 쪽까지 여유를 둔다.
// 지문이 없고 크기를 알면 그 크기까지만(넘으면 어차피 크기가 달라 실패한다). 크기를 모르면 MAX_UNVERIFIED_BYTES.
const SLACK_BYTES: u64 = 64 * 1024 * 1024;
fn max_bytes(has_sha1: bool, size: Option<u64>) -> u64 {
    let unknown = crate::core::trusted::MAX_UNVERIFIED_BYTES;
    match (has_sha1, size) {
        (true, Some(s)) => s.saturating_mul(2).max(s.saturating_add(SLACK_BYTES)).min(unknown),
        (false, Some(s)) => s,
        (_, None) => unknown,
    }
}

async fn fetch_one(client: &reqwest::Client, key: Option<&Keyed>, pace: &Pace, f: &DlFile, done: &AtomicU64, cancel: &CancellationToken, tries: u64) -> Result<(), String> {
    // 같은 파일이 저장돼 있으면 받지 않고 하드 링크로 잇는다 (인스턴스의 모드·팩만, game/setup/dedup.rs). 링크한 파일도 지문을 확인한다.
    if let Some(want) = f.sha1.clone() {
        let path = f.path.clone();
        if tokio::task::spawn_blocking(move || crate::game::dedup::link_from_store(&path, &want)).await.unwrap_or(false) {
            done.fetch_add(f.size.unwrap_or(0), Ordering::Relaxed);
            return Ok(());
        }
    }
    if let Some(dir) = f.path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    let mut last_err = String::new();
    for attempt in 0..tries {
        if cancel.is_cancelled() {
            return Err(crate::game::control::CANCELLED.into());
        }
        let mut got: u64 = 0;
        let result: Result<(), String> = async {
            let res = open(client, key, &f.url, f.sha1.is_none()).await?;
            // 어떤 파일이든 받는 크기에 상한을 둔다 (디스크가 차는 것 방지)
            let cap = max_bytes(f.sha1.is_some(), f.size);
            if !res.status().is_success() {
                return Err(format!("HTTP {}", res.status().as_u16()));
            }
            if res.content_length().is_some_and(|l| l > cap) {
                return Err("받을 파일이 너무 커요".into());
            }
            let mut tmp = f.path.clone().into_os_string();
            tmp.push(".part");
            let tmp = PathBuf::from(tmp);
            let mut out = tokio::fs::File::create(&tmp).await.map_err(|e| e.to_string())?;
            let mut hasher = sha1::Sha1::new();
            let mut s = res.bytes_stream();
            loop {
                let next = tokio::select! {
                    _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.to_string()),
                    n = tokio::time::timeout(pace.stall, s.next()) => n.map_err(|_| format!("응답이 {}초 동안 멈췄어요", pace.stall.as_secs()))?,
                };
                let Some(chunk) = next else { break };
                let chunk = chunk.map_err(|e| crate::core::http::short_error(&e))?;
                // 속도 제한이 있으면 제한에 맞게 쉬었다가 쓴다 (쉬는 동안에도 취소는 바로 먹는다)
                tokio::select! {
                    _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.to_string()),
                    _ = pace.throttle.wait(chunk.len() as u64) => {}
                }
                hasher.update(&chunk);
                out.write_all(&chunk).await.map_err(|e| e.to_string())?;
                got += chunk.len() as u64;
                done.fetch_add(chunk.len() as u64, Ordering::Relaxed); // 실패하면 바깥에서 got만큼 빼므로 먼저 더한다
                if got > cap {
                    drop(out);
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err("받을 파일이 너무 커요".into());
                }
            }
            out.flush().await.map_err(|e| e.to_string())?;
            drop(out);
            // 지문 없이 크기만 아는 파일은 크기로 끊긴 것을 가린다 (지문이 있으면 지문이 확인한다)
            if !size_matches(f.sha1.is_some(), f.size, got) {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(format!("받은 파일 크기가 달라요 ({got}바이트, 예상 {}바이트)", f.size.unwrap_or(0)));
            }
            if let Some(want) = &f.sha1 {
                let have = hex::encode(hasher.finalize());
                if !have.eq_ignore_ascii_case(want) {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err("받은 파일의 지문(sha1)이 맞지 않아요".into());
                }
            }
            tokio::fs::rename(&tmp, &f.path).await.map_err(|e| e.to_string())
        }
        .await;
        match result {
            Ok(()) => return Ok(()),
            Err(e) if e == crate::game::control::CANCELLED => return Err(e),
            Err(e) => {
                done.fetch_sub(got, Ordering::Relaxed); // 다시 받을 것이므로 진행률에서 뺀다
                last_err = e;
                if attempt + 1 < tries {
                    tokio::time::sleep(Duration::from_millis(500 * (attempt + 1))).await;
                }
            }
        }
    }
    let name = f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Err(format!("{name} 받기 실패: {last_err}"))
}

// 파일 하나를 한 번만 받아 본다 (다시 시도하지 않고, 열쇠도 보내지 않는다). 막힌 파일용.
pub async fn download_once(f: &DlFile, cancel: &CancellationToken) -> Result<(), String> {
    let (client, done, pace) = (crate::core::http::client_no_redirect(), AtomicU64::new(0), Pace::current());
    tokio::select! {
        _ = cancel.cancelled() => Err(crate::game::control::CANCELLED.to_string()),
        r = fetch_one(&client, None, &pace, f, &done, cancel, 1) => r,
    }
}

// CurseForge API가 알려 준 주소를 받을 때: edge.forgecdn.net에는 API 열쇠를 같이 보낸다.
pub async fn download_curseforge(files: Vec<DlFile>, stage: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let key = crate::packs::curseforge::key().map(|key| Keyed { key });
    download_with(files, stage, true, key, cancel, log).await
}

// 목록의 파일을 받는다. full_check면 이미 있는 파일도 지문을 다시 계산한다 (무결성 검사).
// log는 진행률 줄을 받는다. 취소되면 CANCELLED 오류.
pub async fn download_all(files: Vec<DlFile>, stage: &str, full_check: bool, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    download_with(files, stage, full_check, None, cancel, log).await
}

async fn download_with(files: Vec<DlFile>, stage: &str, full_check: bool, key: Option<Keyed>, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    // 이미 있는 파일 확인(무결성 검사면 지문까지)은 파일이 수천 개라 여러 일꾼이 나눠서 한다
    let ok = crate::core::system::blocking(|| crate::core::system::par_map(&files, |f| is_valid(f, full_check)));
    let todo: Vec<DlFile> = files.into_iter().zip(ok).filter(|(_, ok)| !ok).map(|(f, _)| f).collect();
    // (아래 진행률 계산이 todo를 넘겨주기 전에 전체 크기를 먼저 구한다)
    if todo.is_empty() {
        return Ok(());
    }
    let total: u64 = todo.iter().map(|f| f.size.unwrap_or(0)).sum();
    let done = Arc::new(AtomicU64::new(0));
    let client = crate::core::http::client_no_redirect(); // 리다이렉트는 open이 직접 검사하며 따라간다
    let pace = Arc::new(Pace::current());
    let key = key.as_ref();
    let mut meter = SpeedMeter::default();
    let mut last = Instant::now() - Duration::from_secs(2);
    // 동시에 받는 파일 수가 0이면 제한 없이 전부 한꺼번에
    let parallel = match crate::game::settings::download_parallel() {
        0 => todo.len().max(1),
        n => n,
    };
    // 진행률: 실패한 시도의 바이트는 fetch_one이 done에서 빼므로 다시 받아도 두 번 세지 않는다
    let mut tick = || {
        if total > 0 && last.elapsed() >= Duration::from_secs(1) {
            last = Instant::now();
            let d = done.load(Ordering::Relaxed).min(total);
            let speed = meter.update(d, total);
            log(&format!("{stage}... {}%{}", d * 100 / total, speed.map(|s| format!(" · {s}")).unwrap_or_default()));
        }
    };
    let fetch = |f: DlFile, tries: u64| {
        let (client, done, cancel, pace) = (client.clone(), done.clone(), cancel.clone(), pace.clone());
        async move { fetch_one(&client, key, &pace, &f, &done, &cancel, tries).await }
    };
    run_rounds(todo, parallel, ROUND2_PAUSE, &cancel, fetch, &mut tick).await
}

// 첫 바퀴는 파일마다 3번, 못 받은 파일만 다시 도는 둘째 바퀴는 2번(조금 쉬었다가, 동시에 적게) 시도한다.
const ROUND1_TRIES: u64 = 3;
const ROUND2_TRIES: u64 = 2;
const ROUND2_PARALLEL: usize = 4;
const ROUND2_PAUSE: Duration = Duration::from_secs(2);

fn file_name(f: &DlFile) -> String {
    f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// 파일 하나가 실패해도 나머지는 계속 받는다. 취소(CANCELLED)가 나오면 바로 멈추고, 그 밖의 실패는 모아서 돌려준다.
async fn run_batch<F, Fut>(files: Vec<DlFile>, parallel: usize, tries: u64, fetch: &F, tick: &mut (dyn FnMut() + Send)) -> Result<Vec<(DlFile, String)>, String>
where
    F: Fn(DlFile, u64) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let mut failed = Vec::new();
    let mut work = stream::iter(files.into_iter().map(|f| {
        let fut = fetch(f.clone(), tries);
        async move { (f, fut.await) }
    }))
    .buffer_unordered(parallel.max(1));
    let mut ticker = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            r = work.next() => match r {
                Some((_, Ok(()))) => {}
                Some((_, Err(e))) if e == crate::game::control::CANCELLED => return Err(e),
                Some((f, Err(e))) => failed.push((f, e)),
                None => break,
            },
            _ = ticker.tick() => tick(),
        }
    }
    Ok(failed)
}

// 받기 전체: 첫 바퀴 → 못 받은 파일만 둘째 바퀴 → 그래도 남으면 몇 개인지 알리는 오류.
async fn run_rounds<F, Fut>(todo: Vec<DlFile>, parallel: usize, retry_pause: Duration, cancel: &CancellationToken, fetch: F, tick: &mut (dyn FnMut() + Send)) -> Result<(), String>
where
    F: Fn(DlFile, u64) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let failed = run_batch(todo, parallel, ROUND1_TRIES, &fetch, tick).await?;
    if failed.is_empty() {
        return Ok(());
    }
    tokio::select! {
        _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.to_string()),
        _ = tokio::time::sleep(retry_pause) => {}
    }
    let retry: Vec<DlFile> = failed.into_iter().map(|(f, _)| f).collect();
    let failed = run_batch(retry, parallel.min(ROUND2_PARALLEL), ROUND2_TRIES, &fetch, tick).await?;
    if failed.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = failed.iter().take(3).map(|(f, _)| file_name(f)).collect();
    let more = failed.len() - names.len();
    let list = if more > 0 { format!("{} 외 {more}개", names.join(", ")) } else { names.join(", ") };
    Err(format!("파일 {}개를 받지 못했어요 ({list}). 마지막 오류: {}. 다시 누르면 못 받은 파일만 이어서 받아요", failed.len(), failed[0].1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn df(name: &str) -> DlFile {
        DlFile { url: format!("https://x/{name}"), path: PathBuf::from(name), sha1: None, size: None }
    }

    #[tokio::test]
    async fn one_failure_does_not_stop_others_and_retry_fixes_it() {
        use std::sync::Mutex;
        let calls: Mutex<Vec<(String, u64)>> = Mutex::new(vec![]);
        let seen: Mutex<std::collections::HashMap<String, u32>> = Mutex::new(Default::default());
        let files: Vec<DlFile> = ["a", "b", "c", "d"].iter().map(|n| df(n)).collect();
        let fetch = |f: DlFile, tries: u64| {
            let n = file_name(&f);
            calls.lock().unwrap().push((n.clone(), tries));
            // b는 첫 바퀴에서 실패하고 둘째 바퀴에서 성공
            let c = {
                let mut m = seen.lock().unwrap();
                let c = m.entry(n.clone()).or_insert(0);
                *c += 1;
                *c
            };
            async move {
                if n == "b" && c <= 1 {
                    Err("HTTP 500".to_string())
                } else {
                    Ok(())
                }
            }
        };
        let cancel = CancellationToken::new();
        let r = run_rounds(files, 2, Duration::ZERO, &cancel, fetch, &mut || {}).await;
        assert!(r.is_ok(), "{r:?}");
        let c = calls.lock().unwrap();
        // 나머지 셋은 한 번씩만, b만 다시 (둘째 바퀴 시도 횟수)
        assert_eq!(c.iter().filter(|(n, _)| n == "a" || n == "c" || n == "d").count(), 3);
        assert_eq!(c.iter().filter(|(n, t)| n == "b" && *t == ROUND2_TRIES).count(), 1);
    }

    #[tokio::test]
    async fn persistent_failure_is_reported_and_others_finish() {
        use std::sync::Mutex;
        let finished: Mutex<Vec<String>> = Mutex::new(vec![]);
        let files: Vec<DlFile> = ["a", "bad1", "c", "bad2", "e", "bad3", "bad4"].iter().map(|n| df(n)).collect();
        let fetch = |f: DlFile, _t: u64| {
            let n = file_name(&f);
            if !n.starts_with("bad") {
                finished.lock().unwrap().push(n.clone());
            }
            async move {
                if n.starts_with("bad") {
                    Err("HTTP 404".to_string())
                } else {
                    Ok(())
                }
            }
        };
        let cancel = CancellationToken::new();
        let e = run_rounds(files, 3, Duration::ZERO, &cancel, fetch, &mut || {}).await.unwrap_err();
        assert_eq!(finished.lock().unwrap().len(), 3); // 실패가 있어도 나머지는 끝까지 받음
        assert!(e.contains("파일 4개를 받지 못했어요"), "{e}");
        assert!(e.contains("외 1개"), "{e}"); // 이름은 세 개까지만
        assert!(e.contains("HTTP 404") && e.contains("다시 누르면"), "{e}");
    }

    #[tokio::test]
    async fn cancel_stops_without_second_round() {
        use std::sync::atomic::AtomicUsize;
        let calls = AtomicUsize::new(0);
        let files: Vec<DlFile> = ["a", "b", "c"].iter().map(|n| df(n)).collect();
        let fetch = |f: DlFile, _t: u64| {
            calls.fetch_add(1, Ordering::Relaxed);
            let n = file_name(&f);
            async move {
                if n == "b" {
                    Err(crate::game::control::CANCELLED.to_string())
                } else {
                    Err("HTTP 500".to_string())
                }
            }
        };
        let cancel = CancellationToken::new();
        let r = run_rounds(files, 1, Duration::ZERO, &cancel, fetch, &mut || {}).await;
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        assert_eq!(calls.load(Ordering::Relaxed), 2); // a 실패 → b 취소에서 멈춤, c는 시작 안 함
    }

    #[tokio::test]
    async fn cancel_during_pause_stops() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let r = run_rounds(vec![df("a")], 1, Duration::from_secs(60), &cancel, |_f, _t| async { Err("x".to_string()) }, &mut || {}).await;
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
    }

    #[test]
    fn size_check_only_without_sha1() {
        assert!(size_matches(false, Some(10), 10));
        assert!(!size_matches(false, Some(10), 4)); // 끊긴 파일
        assert!(!size_matches(false, Some(10), 11));
        assert!(size_matches(false, None, 4)); // 크기를 모르면 따지지 않는다
        assert!(size_matches(true, Some(10), 4)); // 지문이 있으면 지문이 확인한다 (동작 그대로)
    }

    #[test]
    fn download_size_caps() {
        const MIB: u64 = 1024 * 1024;
        let unknown = crate::core::trusted::MAX_UNVERIFIED_BYTES;
        // 지문 있음 + 크기 앎: 작은 파일은 크기+64MiB, 큰 파일은 2배
        assert_eq!(max_bytes(true, Some(10 * MIB)), 74 * MIB);
        assert_eq!(max_bytes(true, Some(100 * MIB)), 200 * MIB);
        assert_eq!(max_bytes(true, Some(0)), 64 * MIB);
        // 적힌 크기가 조금 틀려도 (실제가 1.5배) 받아진다
        assert!(max_bytes(true, Some(20 * MIB)) >= 30 * MIB);
        // 지문 있음 + 크기 모름: 기존 상한
        assert_eq!(max_bytes(true, None), unknown);
        assert_eq!(max_bytes(false, None), unknown);
        // 지문 없음 + 크기 앎: 크기까지만
        assert_eq!(max_bytes(false, Some(5 * MIB)), 5 * MIB);
        // 어마어마한 크기를 적어도 넘치지 않고 기존 상한을 넘지 않는다
        assert_eq!(max_bytes(true, Some(u64::MAX)), unknown);
    }

    #[test]
    fn first_hop_policy() {
        // 지문이 있으면 처음 주소는 가리지 않는다 (https만)
        assert!(first_hop("https://example.com/a.jar", false).is_ok());
        assert!(first_hop("http://piston-data.mojang.com/a.jar", false).is_err());
        // 지문이 없으면 믿을 서버만
        assert!(first_hop("https://maven.minecraftforge.net/a.jar", true).is_ok());
        assert!(first_hop("https://edge.forgecdn.net/files/1/2/a.zip", true).is_ok());
        assert!(first_hop("https://example.com/a.jar", true).is_err());
        assert!(first_hop("https://github.com.evil.com/a.jar", true).is_err());
        assert!(first_hop("http://maven.minecraftforge.net/a.jar", true).is_err());
        assert!(first_hop("file:///c:/a.jar", true).is_err());
    }

    #[test]
    fn redirects_are_checked_each_hop() {
        let cur = url::Url::parse("https://github.com/o/r/releases/download/v1/a.jar").unwrap();
        let ok = next_hop(&cur, "https://release-assets.githubusercontent.com/x?y=1").unwrap();
        assert_eq!(ok.host_str(), Some("release-assets.githubusercontent.com"));
        // 같은 서버 안의 상대 주소
        assert_eq!(next_hop(&cur, "/other/a.jar").unwrap().as_str(), "https://github.com/other/a.jar");
        // 믿을 수 없는 서버, http로 내리기, 열쇠 달린 주소는 거부
        assert!(next_hop(&cur, "https://evil.example/a.jar").is_err());
        assert!(next_hop(&cur, "http://github.com/a.jar").is_err());
        assert!(next_hop(&cur, "//evil.example/a.jar").is_err());
        assert!(next_hop(&cur, "https://user:pw@github.com/a.jar").is_err());
        let edge = url::Url::parse("https://edge.forgecdn.net/files/1/2/a.jar").unwrap();
        assert!(next_hop(&edge, "https://mediafilez.forgecdn.net/files/1/2/a.jar").is_ok());
        assert!(next_hop(&edge, "https://evil.example/files/1/2/a.jar").is_err());
    }
}
