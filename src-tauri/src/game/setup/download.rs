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
    client: reqwest::Client, // 리다이렉트를 따라가지 않는다
    key: String,
}

// 파일 받기 요청을 보낸다. 열쇠가 있고 CurseForge의 edge 주소이면 열쇠를 붙이되, 다른 서버로 넘어갈 때는(리다이렉트) 열쇠 없이 보낸다.
async fn open(client: &reqwest::Client, key: Option<&Keyed>, url: &str) -> Result<reqwest::Response, String> {
    let short = |e: reqwest::Error| crate::core::http::short_error(&e);
    if let Some(k) = key.filter(|_| crate::packs::https_host_in(url, &[KEY_HOST])) {
        let res = k.client.get(url).header("x-api-key", &k.key).send().await.map_err(short)?;
        if res.status().is_redirection() {
            let next = res.headers().get("location").and_then(|l| l.to_str().ok()).and_then(|l| res.url().join(l).ok());
            let next = next.filter(|u| crate::packs::https_host_in(u.as_str(), &crate::packs::curseforge::DOWNLOAD_HOSTS)).ok_or("받는 주소가 올바르지 않아요")?;
            return client.get(next).send().await.map_err(short);
        }
        // 열쇠를 받아 주지 않으면 예전처럼 열쇠 없이 받아 본다
        if !matches!(res.status().as_u16(), 401 | 403) {
            return Ok(res);
        }
    }
    client.get(url).send().await.map_err(short)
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
            let res = open(client, key, &f.url).await?;
            if !res.status().is_success() {
                return Err(format!("HTTP {}", res.status().as_u16()));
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
                done.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            }
            out.flush().await.map_err(|e| e.to_string())?;
            drop(out);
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
    let (client, done, pace) = (crate::core::http::client(), AtomicU64::new(0), Pace::current());
    tokio::select! {
        _ = cancel.cancelled() => Err(crate::game::control::CANCELLED.to_string()),
        r = fetch_one(&client, None, &pace, f, &done, cancel, 1) => r,
    }
}

// CurseForge API가 알려 준 주소를 받을 때: edge.forgecdn.net에는 API 열쇠를 같이 보낸다.
pub async fn download_curseforge(files: Vec<DlFile>, stage: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let key = crate::packs::curseforge::key().map(|key| Keyed { client: crate::core::http::client_no_redirect(), key });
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
    let client = crate::core::http::client();
    let pace = Arc::new(Pace::current());
    let key = key.as_ref();
    let mut meter = SpeedMeter::default();
    let mut last = Instant::now() - Duration::from_secs(2);
    // 동시에 받는 파일 수가 0이면 제한 없이 전부 한꺼번에
    let parallel = match crate::game::settings::download_parallel() {
        0 => todo.len().max(1),
        n => n,
    };
    let mut work = stream::iter(todo.into_iter().map(|f| {
        let (client, done, cancel, pace) = (client.clone(), done.clone(), cancel.clone(), pace.clone());
        async move { fetch_one(&client, key, &pace, &f, &done, &cancel, 3).await }
    }))
    .buffer_unordered(parallel);
    let mut ticker = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            r = work.next() => match r {
                Some(Ok(())) => {}
                Some(Err(e)) => return Err(e),
                None => break,
            },
            _ = ticker.tick() => {
                if total > 0 && last.elapsed() >= Duration::from_secs(1) {
                    last = Instant::now();
                    let d = done.load(Ordering::Relaxed).min(total);
                    let speed = meter.update(d, total);
                    log(&format!("{stage}... {}%{}", d * 100 / total, speed.map(|s| format!(" · {s}")).unwrap_or_default()));
                }
            }
        }
    }
    Ok(())
}
