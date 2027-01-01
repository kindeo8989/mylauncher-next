// 여러 파일을 동시에 받는다. 이미 있는 파일은 크기·지문(sha1)으로 확인해 건너뛰고, 받은 파일도 지문을 확인한다.
// 진행률은 1초에 한 번 "<단계>... 42% · 3.4MB/s · 약 2분 남음" 줄로 알린다 (화면 play.js가 이 모양을 읽는다).
use crate::core::speed::{SpeedMeter, Throttle};
use futures_util::{stream, StreamExt};
use sha1::Digest;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

// 지금 하는 일이 인터넷에서 받은 바이트 수 (packs/received.rs가 지켜볼 때만 있다)
tokio::task_local! {
    pub static RECEIVED: Arc<AtomicU64>;
}

// 못 받은 파일이 있을 때의 오류 글 끝. 받은 파일이 그대로 남아 이어받는 곳에서만 맞는 말이라, 받던 것을 지우거나 되돌리는 모드팩 설치·업데이트(packs/run.rs)는 뺀다.
pub const RESUME_HINT: &str = ". 다시 누르면 못 받은 파일만 이어서 받아요";

#[derive(Clone, Debug)]
pub struct DlFile {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

pub fn sha1_file(path: &Path) -> Option<String> {
    sha1_file_until(path, &|| false)
}

// stop이 참이 되면 읽다 말고 None (받기를 취소했을 때 큰 파일을 끝까지 읽느라 기다리지 않게)
pub fn sha1_file_until(path: &Path, stop: &dyn Fn() -> bool) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = sha1::Sha1::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        if stop() {
            return None;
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

// 적힌 크기들의 합 (모르는 크기는 0). 모드팩이 어마어마한 수를 적어도 넘치지 않는다.
pub fn total_size(sizes: impl Iterator<Item = Option<u64>>) -> u64 {
    sizes.fold(0, |sum, s| sum.saturating_add(s.unwrap_or(0)))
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
// range_from이 0보다 크면 그 바이트부터 이어받기를 요청한다(Range). 위치가 맞으려면 압축 없이 받아야 하므로 identity도 같이 보낸다.
// head는 요청 하나가 연결부터 응답 머리말까지 쓸 수 있는 시간. 주소가 넘어가면 다음 요청에서 새로 잰다.
async fn open(client: &reqwest::Client, key: Option<&Keyed>, url: &str, need_trusted: bool, range_from: u64, head: Duration) -> Result<reqwest::Response, String> {
    let send = |b: reqwest::RequestBuilder| within_head(head, async move { b.send().await.map_err(|e| crate::core::http::short_error(&e)) });
    let ranged = |b: reqwest::RequestBuilder| {
        if range_from > 0 {
            b.header("range", format!("bytes={range_from}-")).header("accept-encoding", "identity")
        } else {
            b
        }
    };
    let mut cur = first_hop(url, need_trusted)?;
    for _ in 0..=crate::core::trusted::MAX_REDIRECTS {
        let mut res = None;
        if let Some(k) = key.filter(|_| cur.host_str() == Some(KEY_HOST)) {
            let r = send(ranged(client.get(cur.clone()).header("x-api-key", &k.key))).await?;
            // 열쇠를 받아 주지 않으면 예전처럼 열쇠 없이 받아 본다
            if !matches!(r.status().as_u16(), 401 | 403) {
                res = Some(r);
            }
        }
        let res = match res {
            Some(r) => r,
            None => send(ranged(client.get(cur.clone()))).await?,
        };
        if !res.status().is_redirection() {
            return Ok(res);
        }
        let loc = res.headers().get("location").and_then(|l| l.to_str().ok()).ok_or("넘어갈 주소가 없어요")?;
        cur = next_hop(&cur, loc)?;
    }
    Err("주소가 너무 많이 넘어가요".into())
}

// 응답 머리말을 limit까지만 기다린다.
async fn within_head<T>(limit: Duration, answer: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::time::timeout(limit, answer).await.unwrap_or_else(|_| Err(format!("시간 초과: 서버가 {}초 동안 답하지 않았어요", limit.as_secs())))
}

// 받을 응답을 시험에서 바꿔 끼울 수 있게 줄여 둔 모양 (진짜는 reqwest 응답에서 만든다).
struct Source {
    status: u16,
    content_length: Option<u64>,
    content_range: Option<String>,
    body: futures_util::stream::BoxStream<'static, Result<Vec<u8>, String>>,
}

fn source_of(res: reqwest::Response) -> Source {
    let content_range = res.headers().get("content-range").and_then(|v| v.to_str().ok()).map(String::from);
    let (status, content_length) = (res.status().as_u16(), res.content_length());
    let body = res.bytes_stream().map(|c| c.map(|b| b.to_vec()).map_err(|e| crate::core::http::short_error(&e))).boxed();
    Source { status, content_length, content_range, body }
}

// "bytes 100-199/200" → (시작, 전체 크기). 전체를 모르면("*") 크기는 None.
fn parse_content_range(v: &str) -> Option<(u64, Option<u64>)> {
    let rest = v.trim().strip_prefix("bytes")?.trim_start();
    let (range, total) = rest.split_once('/')?;
    let (start, _end) = range.split_once('-')?;
    let total = match total.trim() {
        "*" => None,
        t => Some(t.parse().ok()?),
    };
    Some((start.trim().parse().ok()?, total))
}

// 받는 동안 지킬 설정 (설정 > 네트워크): 멈춤 시간과 속도 제한. 속도 제한은 같이 받는 모든 파일이 하나를 나눠 쓴다.
pub struct Pace {
    stall: Duration,
    // 나만 멈췄을 때 일찍 끊는 시간과, 그동안 다른 파일들이 받아야 하는 양 (next_chunk)
    early: Duration,
    early_others: u64,
    head: Duration, // 응답 머리말을 기다리는 시간
    slow: Duration, // 한 시도가 이보다 오래 걸리면 로그에 남긴다
    wait: Duration, // 끊긴 인터넷을 기다리는 상한 (0이면 기다리지 않고 시도 횟수만 쓴다)
    throttle: Throttle,
}

const SLOW_TRY: Duration = Duration::from_secs(10);
const EARLY_STALL: Duration = Duration::from_secs(10);
const EARLY_OTHERS_BYTES: u64 = 10 * 1024 * 1024;

// 머리말 제한은 멈춤 제한과 같다. 연결하는 시간도 들어가므로, 연결 제한을 다 쓰고도 10초는 답을 기다리게 한다 (기본값이면 30초).
fn head_limit(stall_secs: u64, connect_secs: u64) -> Duration {
    Duration::from_secs(stall_secs.max(connect_secs + 10))
}

impl Pace {
    pub fn current() -> Pace {
        let conf = crate::core::http::conf();
        Pace {
            stall: Duration::from_secs(conf.stall_secs),
            early: EARLY_STALL,
            early_others: EARLY_OTHERS_BYTES,
            head: head_limit(conf.stall_secs, conf.connect_secs),
            slow: SLOW_TRY,
            wait: NET_WAIT_LIMIT,
            throttle: Throttle::new(conf.limit_bps),
        }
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

// 받은 양. resumed는 done 중 "이미 있던 .part에서 이어받아 한꺼번에 더해진 바이트"라서 속도 계산에서는 뺀다.
#[derive(Default)]
struct Progress {
    done: AtomicU64,
    resumed: AtomicU64,
    fresh: AtomicU64, // 이 묶음이 인터넷에서 새로 받은 바이트. done과 달리 실패해도 줄지 않는다.
    trace: Trace,
    net: Net,
}

// ---- 끊긴 인터넷 기다리기 ----
// 서버가 아예 답하지 않는 실패(연결 실패·시간 초과·받다가 끊김)는 시도 횟수에 넣지 않고 다시 연결되길 기다린다.
// 상한은 파일이 아니라 묶음 전체에서 서버별로 잰다: 끊긴 것을 알아챈 때부터 NET_WAIT_LIMIT까지라 파일이 많아도 시간이 곱해지지 않는다.
// HTTP 상태 오류(404 등)·지문 불일치·너무 큼·디스크 오류는 기다리지 않는다.
const NET_WAIT_LIMIT: Duration = Duration::from_secs(90);
// 상한을 넘긴 서버는 파일 DEAD_PROBES개만 한 번씩 더 해 보고, 그래도 답이 없으면 남은 파일은 바로 실패한다
const DEAD_PROBES: u32 = 3;
// 진행률 줄의 속도 자리에 넣는 글
pub const NET_WAIT_TEXT: &str = "인터넷 연결을 기다리는 중";

#[derive(Default)]
struct Net(std::sync::Mutex<NetState>);

#[derive(Default)]
struct NetState {
    since: Option<Instant>, // 아무 서버도 답하지 않기 시작한 때
    hosts: std::collections::HashMap<String, Host>,
}

#[derive(Default)]
struct Host {
    since: Option<Instant>, // 이 서버가 답하지 않기 시작한 때
    answers: u64,           // 이 서버가 답한 횟수 (시도하는 동안 늘었으면 인터넷은 살아 있다)
    probes: u32,            // 상한을 넘긴 뒤 포기한 횟수
    last: String,
}

enum Verdict {
    Counted,              // 보통 실패: 시도 횟수에 넣는다
    Wait { first: bool }, // 끊긴 것 같음: 횟수에 넣지 않고 기다린다
    GiveUp,               // 상한을 넘김
}

fn down_for(all: Option<Instant>, host: Option<Instant>) -> Duration {
    all.into_iter().chain(host).map(|t| t.elapsed()).max().unwrap_or_default()
}

impl Net {
    fn answered(&self, host: &str) {
        let mut s = self.0.lock().unwrap();
        s.since = None;
        if !s.hosts.contains_key(host) {
            s.hosts.insert(host.to_string(), Host::default());
        }
        let h = s.hosts.get_mut(host).unwrap();
        (h.since, h.probes) = (None, 0);
        h.answers += 1;
    }

    // 시도해도 되면 지금까지 답한 횟수, 상한을 넘겼고 더 확인하지 않으면 마지막 오류
    fn begin(&self, host: &str, limit: Duration) -> Result<u64, String> {
        let s = self.0.lock().unwrap();
        let h = s.hosts.get(host);
        match h {
            Some(h) if !limit.is_zero() && h.probes >= DEAD_PROBES && down_for(s.since, h.since) >= limit => Err(h.last.clone()),
            _ => Ok(h.map_or(0, |h| h.answers)),
        }
    }

    // 서버가 답하지 않은 실패
    fn failed(&self, host: &str, answers: u64, limit: Duration, error: &str) -> Verdict {
        let mut guard = self.0.lock().unwrap();
        let s = &mut *guard;
        let h = s.hosts.entry(host.to_string()).or_default();
        if limit.is_zero() || h.answers != answers {
            return Verdict::Counted;
        }
        h.last = error.to_string();
        let first = s.since.is_none();
        let now = Instant::now();
        s.since.get_or_insert(now);
        h.since.get_or_insert(now);
        if down_for(s.since, h.since) >= limit {
            h.probes += 1;
            Verdict::GiveUp
        } else {
            Verdict::Wait { first }
        }
    }

    // 지금 아무 서버도 답하지 않아 기다리는 중인지 (화면 글자용)
    fn waiting(&self) -> bool {
        self.0.lock().unwrap().since.is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
    }
}

// 연결이 안 됐거나 답이 없어서 난 요청 오류인지 (core/http.rs short_error·within_head의 글 머리)
fn is_net_error(e: &str) -> bool {
    ["연결 실패", "시간 초과", "요청 실패"].iter().any(|p| e.starts_with(p))
}

// ---- 예비 주소 ----
// 같은 파일을 받을 수 있는 다른 주소 (Modrinth .mrpack의 downloads). 부르는 쪽이 허용한 서버의 주소만 넣는다.
// 지문이 있는 파일에만 쓴다.
type Mirrors = std::collections::HashMap<String, Vec<String>>;
static MIRRORS: std::sync::LazyLock<std::sync::Mutex<Mirrors>> = std::sync::LazyLock::new(Default::default);

pub fn set_mirrors(url: &str, others: Vec<String>) {
    if !others.is_empty() {
        MIRRORS.lock().unwrap().insert(url.to_string(), others);
    }
}

// 차례로 써 볼 주소 (첫 것이 원래 주소)
pub fn urls_of(f: &DlFile) -> Vec<String> {
    let mut urls = vec![f.url.clone()];
    if f.sha1.is_some() {
        urls.extend(MIRRORS.lock().unwrap().get(&f.url).into_iter().flatten().cloned());
    }
    urls
}

// 본문의 다음 조각을 기다린다. stall 동안 안 오면 멈춘 것이다.
// may_cut_early인 파일은 early 동안 안 왔는데 바로 그동안 다른 파일들이 early_others 이상 받았으면(회선은 멀쩡) 거기서 끊는다.
// 회선 전체가 잠깐 조용한 때는 다른 파일도 못 받으므로 stall까지 마저 기다린다. stall이 early 이하면 stall만 쓴다.
async fn next_chunk<S: futures_util::Stream + Unpin>(body: &mut S, pace: &Pace, fresh: &AtomicU64, may_cut_early: bool) -> Result<Option<S::Item>, String> {
    let mut left = pace.stall;
    if may_cut_early && pace.early < pace.stall {
        let before = fresh.load(Ordering::Relaxed); // 기다리는 동안 이 파일은 받는 것이 없으니 늘어난 만큼이 다른 파일 몫이다
        if let Ok(next) = tokio::time::timeout(pace.early, body.next()).await {
            return Ok(next);
        }
        if fresh.load(Ordering::Relaxed) - before >= pace.early_others {
            return Err(format!("다른 파일은 잘 받는데 이 파일만 {}초 동안 멈췄어요", pace.early.as_secs()));
        }
        left -= pace.early;
    }
    tokio::time::timeout(left, body.next()).await.map_err(|_| format!("응답이 {}초 동안 멈췄어요", pace.stall.as_secs()))
}

// 나만 멈춘 것을 일찍 끊어 보는 시도 (첫 바퀴의 앞 2번)
const EARLY_TRIES: u64 = 2;

// ---- 느린 받기 기록 ----
// 실패했거나 오래 걸린 시도를 로그에 남긴다. 줄은 모두 빈칸으로 시작해서 화면의 진행 글자를 바꾸지 않는다.
// 한 묶음(download_with 한 번)에 적는 줄 수를 정해 두고, 나머지는 마지막 요약에서 개수만 알린다.
// 크거나 느려서 오래 걸린 정상 파일이 문제 있는 줄을 밀어내지 않게 따로 센다.
const TROUBLE_LINES: usize = 15;
const LONG_LINES: usize = 5;

#[derive(Default)]
struct Trace {
    round2: AtomicBool,
    seen: std::sync::Mutex<Seen>,
}

#[derive(Default)]
struct Seen {
    failed: usize, // 실패한 시도
    late: usize,   // 받았지만 답이 오래 없던 시도
    long: usize,   // 계속 받느라 오래 걸린 시도
    longest: Duration,
}

// 한 시도에 걸린 시간
#[derive(Default)]
struct Took {
    all: Duration,
    head: Duration,
    body: Duration,
    silent: Duration, // 답을 기다린 것 중 가장 긴 시간 (머리말 포함)
}

impl Trace {
    // 시도 하나가 끝났다. 로그에 남길 것이면 그 줄을 돌려준다 (주소는 서버 이름만).
    fn note(&self, f: &DlFile, attempt: u64, took: &Took, slow: Duration, got: u64, error: Option<&str>) -> Option<String> {
        if error.is_none() && took.all < slow {
            return None;
        }
        let mut s = self.seen.lock().unwrap();
        s.longest = s.longest.max(took.silent);
        let (count, most, result) = match error {
            Some(e) => (&mut s.failed, TROUBLE_LINES, format!("실패({e})")),
            None if took.silent >= slow / 2 => (&mut s.late, TROUBLE_LINES, "성공(응답이 늦음)".to_string()),
            None => (&mut s.long, LONG_LINES, "성공(크거나 느린 파일)".to_string()),
        };
        *count += 1;
        let shown = if most == LONG_LINES { s.long } else { s.failed + s.late };
        if shown > most {
            return None;
        }
        let host = url::Url::parse(&f.url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "?".into());
        let round = if self.round2.load(Ordering::Relaxed) { 2 } else { 1 };
        let sec = |d: Duration| format!("{:.1}초", d.as_secs_f32());
        let line = format!(
            " 받기 기록: {} ({host}) {round}바퀴 {attempt}번째 시도 {result} · 전체 {} · 머리말 {} · 본문 {} · 가장 긴 무응답 {} · 받은 양 {got}바이트",
            file_name(f),
            sec(took.all),
            sec(took.head),
            sec(took.body),
            sec(took.silent)
        );
        Some(line.replace("...", "…")) // "...": 진행률 줄로 잘못 읽히지 않게
    }

    // 묶음이 끝났을 때의 요약. 남길 시도가 없었으면 None.
    fn summary(&self, stage: &str) -> Option<String> {
        let s = self.seen.lock().unwrap();
        let hidden = (s.failed + s.late).saturating_sub(TROUBLE_LINES) + s.long.saturating_sub(LONG_LINES);
        let more = if hidden > 0 { format!(" (외 {hidden}개는 적지 않음)") } else { String::new() };
        (s.failed + s.late + s.long > 0).then(|| {
            let longest = s.longest.as_secs_f32();
            format!(" 받기 요약({stage}): 실패한 시도 {}번 · 응답이 늦은 시도 {}번 · 크거나 느린 파일 {}번 · 가장 긴 무응답 {longest:.1}초{more}", s.failed, s.late, s.long)
        })
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_one(client: &reqwest::Client, key: Option<&Keyed>, pace: &Pace, f: &DlFile, prog: &Progress, cancel: &CancellationToken, tries: u64, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    // 같은 파일이 저장돼 있으면 받지 않고 하드 링크로 잇는다 (인스턴스의 모드·팩만, game/setup/dedup.rs). 링크한 파일도 지문을 확인한다.
    if let Some(want) = f.sha1.clone() {
        let (path, stop) = (f.path.clone(), cancel.clone());
        if tokio::task::spawn_blocking(move || crate::game::dedup::link_from_store(&path, &want, &|| stop.is_cancelled())).await.unwrap_or(false) {
            prog.done.fetch_add(f.size.unwrap_or(0), Ordering::Relaxed);
            return Ok(());
        }
    }
    let urls = urls_of(f);
    let open_fn = |i: usize, from: u64| {
        let url = urls[i].clone();
        async move { open(client, key, &url, f.sha1.is_none(), from, pace.head).await.map(source_of) }
    };
    fetch_urls(&open_fn, &urls, pace, f, prog, cancel, tries, 500, log).await
}

// 받다 만 .part가 이만큼 오래되면 믿지 않고 지운다.
const PART_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

fn part_path(path: &Path) -> PathBuf {
    let mut tmp = path.to_path_buf().into_os_string();
    tmp.push(".part");
    PathBuf::from(tmp)
}

// 같은 .part를 두 받기가 동시에 만지지 않게 파일 경로마다 하나씩 잠근다 (같은 파일이 목록에 두 번 있을 수 있다: 에셋 등).
async fn lock_part(tmp: &Path) -> tokio::sync::OwnedMutexGuard<()> {
    type Locks = std::collections::HashMap<String, std::sync::Weak<tokio::sync::Mutex<()>>>;
    static LOCKS: std::sync::LazyLock<std::sync::Mutex<Locks>> = std::sync::LazyLock::new(Default::default);
    let lock = {
        let mut map = LOCKS.lock().unwrap();
        let key = tmp.to_string_lossy().to_lowercase();
        map.get(&key).and_then(std::sync::Weak::upgrade).unwrap_or_else(|| {
            map.retain(|_, w| w.strong_count() > 0);
            let new = Arc::new(tokio::sync::Mutex::new(()));
            map.insert(key, Arc::downgrade(&new));
            new
        })
    };
    lock.lock_owned().await
}

// 이어받을 수 있는 .part인지 보고, 맞으면 이미 있는 바이트를 지문 계산기에 다시 읽어 넣는다(저장해 둔 계산 상태는 믿지 않는다).
// 돌려주는 파일은 검사한 바로 그 파일이고, 여기에 덧붙여 쓴다 (다시 열지 않는다).
// 쓸 수 없으면(링크·0바이트·예상 크기 이상·상한 초과·7일 넘음·못 읽음) 이름만 지우고 None. 없으면 None. 취소되면 .part를 그대로 두고 None.
fn prepare_part(tmp: &Path, size: u64, cap: u64, stop: &dyn Fn() -> bool) -> Option<(u64, sha1::Sha1, std::fs::File)> {
    use std::io::Read;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    // 0x0020_0000: 바로 가기(심볼릭 링크)를 따라가지 않고 그 자체를 연다
    let mut file = std::fs::OpenOptions::new().read(true).append(true).custom_flags(0x0020_0000).open(tmp).ok()?;
    let meta = file.metadata().ok()?;
    let linked = meta.file_attributes() & 0x400 != 0 || crate::game::dedup::handle_info(&file).is_none_or(|i| i.1 != 1);
    let stale = meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|e| e > PART_MAX_AGE);
    let n = meta.len();
    if !meta.is_file() || linked || stale || n == 0 || n >= size || n > cap {
        let _ = std::fs::remove_file(tmp);
        return None;
    }
    let mut h = sha1::Sha1::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut left = n;
    let read = (|| -> std::io::Result<()> {
        while left > 0 && !stop() {
            let want = buf.len().min(left as usize);
            let k = file.read(&mut buf[..want])?;
            if k == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            h.update(&buf[..k]);
            left -= k as u64;
        }
        Ok(())
    })();
    if read.is_err() {
        let _ = std::fs::remove_file(tmp);
        return None;
    }
    if left > 0 {
        return None;
    }
    Some((n, h, file))
}

// 다 받고 지문까지 맞는 .part면 그 크기 (제자리에 놓지 못하고 남은 것: 다시 받지 않는다). 링크는 쓰지 않는다.
fn complete_part(tmp: &Path, want: &str, size: Option<u64>, cap: u64, stop: &dyn Fn() -> bool) -> Option<u64> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    let file = std::fs::OpenOptions::new().read(true).custom_flags(0x0020_0000).open(tmp).ok()?;
    let meta = file.metadata().ok()?;
    let linked = meta.file_attributes() & 0x400 != 0 || crate::game::dedup::handle_info(&file).is_none_or(|i| i.1 != 1);
    let n = meta.len();
    if !meta.is_file() || linked || n > cap || size.is_some_and(|s| s != n) {
        return None;
    }
    sha1_file_until(tmp, stop).filter(|got| got.eq_ignore_ascii_case(want)).map(|_| n)
}

// 받은 .part를 제자리에 놓는다. 백신 등이 잠깐 잡은 것(윈도우 오류 5·32·33)이면 점점 길게 쉬며 이름만 다시 바꾼다 (모두 약 2.5초).
// 취소한 뒤에는 바꾸지 않는다. 시작한 이름 바꾸기는 끝까지 기다려 뒤늦게 파일이 생기지 않게 한다.
const PLACE_RETRIES: u32 = 6;
const PLACE_STEP: Duration = Duration::from_millis(40);

async fn place(tmp: &Path, to: &Path, cancel: &CancellationToken) -> Result<(), String> {
    let mut n = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(crate::game::control::CANCELLED.into());
        }
        match tokio::fs::rename(tmp, to).await {
            Ok(()) => return Ok(()),
            Err(e) if n < PLACE_RETRIES && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                tokio::select! {
                    _ = cancel.cancelled() => {}
                    _ = tokio::time::sleep(PLACE_STEP * (1 << n)) => {}
                }
                n += 1;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.1}MB", bytes as f64 / (1024.0 * 1024.0))
}

// 이어받기 로그를 남길 만큼 이미 받았는지 (1MB 이상). 작은 파일은 이어받아도 로그에 적지 않는다.
const RESUME_LOG_MIN: u64 = 1024 * 1024;

fn worth_logging_resume(base: u64) -> bool {
    base >= RESUME_LOG_MIN
}

const TOO_BIG: &str = "받을 파일이 너무 커요";

// 파일 하나를 받는다. open_fn(from)은 from바이트부터(0이면 처음부터) 받는 응답을 돌려준다.
// 지문과 크기를 둘 다 아는 파일은 받다 만 .part가 있으면 이어받는다(서버가 206과 맞는 Content-Range를 줄 때만). 끝은 언제나 지문 확인.
// .part는 취소·연결 끊김·멈춤·모자라게 끝남에서는 남기고(다음에 이어받음), 지문 불일치·잘못된 Content-Range·상한 초과에서는 바로 지운다.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
async fn fetch_core<O, Fut>(open_fn: &O, pace: &Pace, f: &DlFile, prog: &Progress, cancel: &CancellationToken, tries: u64, backoff_ms: u64, log: &(dyn Fn(&str) + Sync)) -> Result<(), String>
where
    O: Fn(u64) -> Fut,
    Fut: std::future::Future<Output = Result<Source, String>>,
{
    fetch_urls(&|_, from| open_fn(from), std::slice::from_ref(&f.url), pace, f, prog, cancel, tries, backoff_ms, log).await
}

// open_fn(i, from)은 urls[i]를 받는다. 주소가 여럿이면 실패할 때마다 다음 주소로 돌고, 주소마다 tries번까지 해 본다.
#[allow(clippy::too_many_arguments)]
async fn fetch_urls<O, Fut>(
    open_fn: &O,
    urls: &[String],
    pace: &Pace,
    f: &DlFile,
    prog: &Progress,
    cancel: &CancellationToken,
    tries: u64,
    backoff_ms: u64,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(), String>
where
    O: Fn(usize, u64) -> Fut,
    Fut: std::future::Future<Output = Result<Source, String>>,
{
    if cancel.is_cancelled() {
        return Err(crate::game::control::CANCELLED.into()); // 폴더도 만들지 않는다
    }
    if let Some(dir) = f.path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    let tmp = part_path(&f.path);
    // 어떤 파일이든 받는 크기에 상한을 둔다 (디스크가 차는 것 방지)
    let cap = max_bytes(f.sha1.is_some(), f.size);
    let name = file_name(f);
    let mut last_err: String;
    let mut range_ignored = false; // 이어받기를 요청했는데 처음부터 보낸 적이 있다 (끊으면 처음부터라 일찍 끊지 않는다)
    let _part_lock = tokio::select! {
        _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()),
        g = lock_part(&tmp) => g,
    };
    let files: Vec<DlFile> = urls.iter().map(|u| DlFile { url: u.clone(), ..f.clone() }).collect();
    let hosts: Vec<String> = urls.iter().map(|u| url::Url::parse(u).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default()).collect();
    let mut used = vec![0u64; urls.len()]; // 주소마다 센 시도
    let mut dead = vec![false; urls.len()];
    let (mut cur, mut tried, mut waits) = (0usize, 0u64, 0u32);
    let unreachable = |host: &str, e: &str| format!("{host}에 {}초 동안 연결되지 않았어요 ({e})", pace.wait.as_secs());
    // cur 다음부터 돌며 아직 해 볼 주소
    let next_of = |cur: usize, used: &[u64], dead: &[bool]| (1..=urls.len()).map(|k| (cur + k) % urls.len()).find(|&i| !dead[i] && used[i] < tries);
    if tries == 0 {
        return Err(format!("{name} 받기 실패: 시도할 횟수가 0이에요"));
    }
    // 늘 끝난다: 보통 실패는 used가, 포기한 서버는 dead가 늘고, 기다림은 서버별 상한(pace.wait)을 넘기면 포기로 바뀐다. 해 볼 주소가 없으면 break
    loop {
        if cancel.is_cancelled() {
            return Err(crate::game::control::CANCELLED.into());
        }
        let (f, host, attempt) = (&files[cur], hosts[cur].as_str(), used[cur]);
        let answers = match prog.net.begin(host, pace.wait) {
            Ok(n) => n,
            Err(e) => {
                last_err = unreachable(host, &e);
                dead[cur] = true;
                match next_of(cur, &used, &dead) {
                    Some(i) => {
                        cur = i;
                        continue;
                    }
                    None => break,
                }
            }
        };
        tried += 1;
        let mut net_fail = false; // 서버가 답하지 않았거나 받다가 끊김
        let mut got: u64 = 0; // 이번에 새로 받은 바이트
        let mut base: u64 = 0; // 이어받기로 이미 있던 바이트 (진행률에 더한 만큼)
        let (began, mut took) = (Instant::now(), Took::default());
        let result: Result<(), String> = async {
            let mut hasher = sha1::Sha1::new();
            let mut from = 0u64;
            let mut part = None; // 이어받을 때만: 검사를 마친 열린 .part
            if let Some(want) = f.sha1.clone() {
                let (t, stop, size) = (tmp.clone(), cancel.clone(), f.size);
                if let Some(n) = tokio::task::spawn_blocking(move || complete_part(&t, &want, size, cap, &|| stop.is_cancelled())).await.unwrap_or(None) {
                    base = n;
                    prog.done.fetch_add(n, Ordering::Relaxed);
                    prog.resumed.fetch_add(n, Ordering::Relaxed);
                    return place(&tmp, &f.path, cancel).await;
                }
                // 지문을 읽다가 취소한 것이면 완성된 .part를 아래에서 지우지 않게 여기서 끝낸다
                if cancel.is_cancelled() {
                    return Err(crate::game::control::CANCELLED.to_string());
                }
            }
            if let (Some(_), Some(size)) = (&f.sha1, f.size) {
                let (t, stop) = (tmp.clone(), cancel.clone());
                if let Some((n, h, file)) = tokio::task::spawn_blocking(move || prepare_part(&t, size, cap, &|| stop.is_cancelled())).await.unwrap_or(None) {
                    (from, hasher, part) = (n, h, Some(file));
                }
            }
            let asked = Instant::now();
            let res = tokio::select! {
                _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.to_string()),
                r = open_fn(cur, from) => r,
            };
            took.head = asked.elapsed();
            took.silent = took.head;
            let res = res.inspect_err(|e| net_fail = is_net_error(e))?;
            prog.net.answered(host);
            if !(200..300).contains(&res.status) {
                if from > 0 && res.status == 416 {
                    let _ = tokio::fs::remove_file(&tmp).await; // 이어받을 자리가 서버 파일과 맞지 않음
                }
                return Err(format!("HTTP {}", res.status));
            }
            let append = match (res.status, from) {
                (206, 0) => {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err("서버가 요청하지 않은 일부만 보냈어요".into());
                }
                (206, _) => {
                    let ok = res.content_range.as_deref().and_then(parse_content_range).is_some_and(|(start, total)| start == from && total.is_none_or(|t| Some(t) == f.size));
                    if !ok {
                        let _ = tokio::fs::remove_file(&tmp).await;
                        return Err("이어받기 응답(Content-Range)이 맞지 않아요".into());
                    }
                    true
                }
                (200, _) => {
                    // 서버가 Range를 무시하고 전부 보냄(또는 처음부터 받는 중): 처음부터 다시 받는다
                    range_ignored |= from > 0;
                    hasher = sha1::Sha1::new();
                    false
                }
                (other, _) => {
                    if from > 0 {
                        let _ = tokio::fs::remove_file(&tmp).await;
                    }
                    return Err(format!("HTTP {other}"));
                }
            };
            let start = if append { from } else { 0 };
            if res.content_length.is_some_and(|l| l.saturating_add(start) > cap) {
                if append {
                    let _ = tokio::fs::remove_file(&tmp).await;
                }
                return Err(TOO_BIG.into());
            }
            let mut out = match part.filter(|_| append) {
                Some(file) => tokio::fs::File::from_std(file),
                None => {
                    // 남아 있던 .part는 비우지 않고 이름을 지운 뒤 새 파일만 만든다 (다른 파일에 이어진 링크여도 그 파일은 그대로)
                    let _ = tokio::fs::remove_file(&tmp).await;
                    tokio::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).await.map_err(|e| e.to_string())?
                }
            };
            if append {
                base = from;
                prog.done.fetch_add(base, Ordering::Relaxed);
                prog.resumed.fetch_add(base, Ordering::Relaxed);
                // 작은 파일은 로그에 "0.0MB부터"만 남아 지저분하므로, 이미 받은 양이 1MB 이상일 때만 적는다
                if worth_logging_resume(base) {
                    log(&format!("{name} 이어받기: {}부터 (전체 {})", mb(base), mb(f.size.unwrap_or(0))));
                }
            }
            let mut s = res.body;
            // 일찍 끊으려면 다음 시도에서 이어받을 수 있어야 한다 (지문·크기를 알고, 남은 시도가 있을 때)
            let early_size = f.size.filter(|_| f.sha1.is_some() && !range_ignored && attempt < EARLY_TRIES && attempt + 1 < tries && !prog.trace.round2.load(Ordering::Relaxed));
            let body_began = Instant::now();
            let streamed: Result<(), String> = async {
                loop {
                    let waiting = Instant::now();
                    // 본문이 오기 시작했고 아직 다 받지 않았을 때만 일찍 끊는다
                    let may_cut_early = got > 0 && early_size.is_some_and(|size| base + got < size);
                    let next = tokio::select! {
                        _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.to_string()),
                        n = next_chunk(&mut s, pace, &prog.fresh, may_cut_early) => n,
                    };
                    took.silent = took.silent.max(waiting.elapsed());
                    let Some(chunk) = next.inspect_err(|_| net_fail = true)? else { return Ok(()) };
                    let chunk = chunk.inspect_err(|_| net_fail = true)?;
                    prog.net.answered(host);
                    prog.fresh.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                    // 속도 제한이 있으면 제한에 맞게 쉬었다가 쓴다 (쉬는 동안에도 취소는 바로 먹는다)
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.to_string()),
                        _ = pace.throttle.wait(chunk.len() as u64) => {}
                    }
                    hasher.update(&chunk);
                    out.write_all(&chunk).await.map_err(|e| e.to_string())?;
                    got += chunk.len() as u64;
                    let _ = RECEIVED.try_with(|c| c.fetch_add(chunk.len() as u64, Ordering::Relaxed));
                    prog.done.fetch_add(chunk.len() as u64, Ordering::Relaxed); // 실패하면 바깥에서 base+got만큼 빼므로 먼저 더한다
                    if base + got > cap {
                        return Err(TOO_BIG.into());
                    }
                }
            }
            .await;
            took.body = body_began.elapsed();
            // 끊겨도 지금까지 쓴 것은 디스크에 남겨 다음에 이어받게 한다
            let flushed = out.flush().await.map_err(|e| e.to_string());
            drop(out);
            if let Err(e) = streamed {
                if e == TOO_BIG {
                    let _ = tokio::fs::remove_file(&tmp).await;
                }
                return Err(e);
            }
            flushed?;
            let total = base + got;
            // 지문 없이 크기만 아는 파일은 크기로 끊긴 것을 가린다 (지문이 있으면 지문이 확인한다)
            if !size_matches(f.sha1.is_some(), f.size, total) {
                let _ = tokio::fs::remove_file(&tmp).await;
                net_fail = f.size.is_some_and(|s| total < s);
                return Err(format!("받은 파일 크기가 달라요 ({total}바이트, 예상 {}바이트)", f.size.unwrap_or(0)));
            }
            if let Some(want) = &f.sha1 {
                let have = hex::encode(hasher.finalize());
                if !have.eq_ignore_ascii_case(want) {
                    // 예상보다 모자라게 끝났으면 끊긴 것이므로 남겨서 이어받게 한다
                    if f.size.is_some_and(|s| total < s) {
                        net_fail = true;
                        return Err(format!("받은 파일이 모자라요 ({total}바이트, 예상 {}바이트)", f.size.unwrap_or(0)));
                    }
                    let _ = tokio::fs::remove_file(&tmp).await;
                    return Err("받은 파일의 지문(sha1)이 맞지 않아요".into());
                }
            }
            place(&tmp, &f.path, cancel).await
        }
        .await;
        if !matches!(&result, Err(e) if e == crate::game::control::CANCELLED) {
            took.all = began.elapsed();
            let error = result.as_ref().err().map(String::as_str);
            if let Some(line) = prog.trace.note(f, tried, &took, pace.slow, got, error) {
                log(&line);
            }
        }
        match result {
            Ok(()) => return Ok(()),
            Err(e) => {
                // 이번 시도에서 더한 바이트는 모두 뺀다 (이어받는 바이트는 다음 시도에서 다시 한 번만 더해진다)
                prog.done.fetch_sub(base + got, Ordering::Relaxed);
                prog.resumed.fetch_sub(base, Ordering::Relaxed);
                if e == crate::game::control::CANCELLED {
                    return Err(e); // 취소: .part는 남긴다
                }
                let verdict = if net_fail { prog.net.failed(host, answers, pace.wait, &e) } else { Verdict::Counted };
                last_err = e;
                let waiting = matches!(verdict, Verdict::Wait { .. });
                let pause = match verdict {
                    Verdict::Counted => {
                        used[cur] += 1;
                        backoff_ms * used[cur]
                    }
                    Verdict::Wait { first } => {
                        if first {
                            log(&format!(" 받기 기록: 서버가 답하지 않아 다시 연결되길 기다려요 (최대 {}초)", pace.wait.as_secs()));
                        }
                        backoff_ms * (1 << waits.min(4)).min(10)
                    }
                    Verdict::GiveUp => {
                        last_err = unreachable(host, &last_err);
                        dead[cur] = true;
                        0
                    }
                };
                let Some(next) = next_of(cur, &used, &dead) else { break };
                // 다른 주소가 남아 있으면 바로 해 보고, 한 바퀴 돌았을 때만 쉰다. 쉬는 동안 취소하면 바로 깬다.
                if next <= cur {
                    waits += u32::from(waiting);
                    tokio::select! {
                        _ = cancel.cancelled() => {}
                        _ = tokio::time::sleep(Duration::from_millis(pause)) => {}
                    }
                }
                cur = next;
            }
        }
    }
    Err(format!("{name} 받기 실패: {last_err}"))
}

// 파일 하나를 한 번만 받아 본다 (다시 시도하지 않고, 열쇠도 보내지 않는다). 막힌 파일용.
pub async fn download_once(f: &DlFile, cancel: &CancellationToken) -> Result<(), String> {
    let (client, prog, pace) = (crate::core::http::client_no_redirect(), Progress::default(), Pace { wait: Duration::ZERO, ..Pace::current() });
    // 취소는 fetch_one 안에서 바로 알아챈다. 밖에서 버리면(select) 하던 파일 작업이 돌아온 뒤에도 남아 파일이 뒤늦게 생긴다.
    fetch_one(&client, None, &pace, f, &prog, cancel, 1, &|_| {}).await
}

// CurseForge API가 알려 준 주소를 받을 때: edge.forgecdn.net에는 API 열쇠를 같이 보낸다.
pub async fn download_curseforge(files: Vec<DlFile>, stage: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let key = crate::packs::curseforge::key().map(|key| Keyed { key });
    download_with(files, stage, true, key, None, true, None, cancel, log).await
}

// 모드팩의 파일을 dir 아래에 받는다. 적힌 크기의 합보다 많이 받고 있는데 dir의 디스크가 거의 꽉 차면 멈춘다 (LOW_DISK 오류).
// curseforge: 주소를 CurseForge API가 알려 준 것 (열쇠를 같이 보낸다)
pub async fn download_pack(files: Vec<DlFile>, stage: &str, curseforge: bool, dir: &Path, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let key = crate::packs::curseforge::key().filter(|_| curseforge).map(|key| Keyed { key });
    download_with(files, stage, true, key, None, true, Some(&|| crate::core::system::free_bytes(dir)), cancel, log).await
}

// 목록의 파일을 받는다. full_check면 이미 있는 파일도 지문을 다시 계산한다 (무결성 검사).
// log는 진행률 줄을 받는다. 취소되면 CANCELLED 오류.
pub async fn download_all(files: Vec<DlFile>, stage: &str, full_check: bool, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    download_with(files, stage, full_check, None, None, true, None, cancel, log).await
}

// 취소 버튼도 진행률도 없는 곳용 (모드 하나 받기 등): 끊긴 인터넷을 기다리지 않고 금방 실패를 알린다.
pub async fn download_soon(files: Vec<DlFile>, stage: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    download_with(files, stage, true, None, None, false, None, cancel, log).await
}

pub async fn download_curseforge_soon(files: Vec<DlFile>, stage: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let key = crate::packs::curseforge::key().map(|key| Keyed { key });
    download_with(files, stage, true, key, None, false, None, cancel, log).await
}

// 못 받아도 되는 파일을 미리 받는다 (모드 로더 라이브러리). 동시에 parallel개까지(설정이 더 적으면 설정대로), 몇 개가 실패하면 나머지는 해 보지 않고 바로 오류로 끝낸다.
pub async fn download_ahead(files: Vec<DlFile>, stage: &str, parallel: usize, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    download_with(files, stage, true, None, Some(parallel), false, None, cancel, log).await
}

// ---- 디스크가 꽉 차기 전에 멈추기 (모드팩 파일만) ----
// 모드팩이 크기를 적지 않거나 작게 적으면 받기 전의 빈 공간 확인을 지나간다. 크기를 맞게 적은 모드팩은 여기서 멈추지 않는다.
const LOW_DISK_BYTES: u64 = 256 * 1024 * 1024;
pub const LOW_DISK: &str = "모드팩이 적어 둔 크기보다 많이 보내는데 디스크가 거의 꽉 차서 받기를 멈췄어요. 공간을 비운 뒤 다시 시도해 주세요.";

// 남은 공간을 재는 일 (시험은 다른 것을 넣는다)
type FreeSpace<'a> = &'a (dyn Fn() -> Option<u64> + Sync);

struct LowDisk<'a> {
    free: Option<FreeSpace<'a>>, // None이면 지켜보지 않는다
    stop: CancellationToken,     // 받는 일에 넘기는 취소 표시. 사용자가 취소하면 같이 취소된다
    fired: AtomicBool,
}

impl<'a> LowDisk<'a> {
    fn new(free: Option<FreeSpace<'a>>, cancel: &CancellationToken) -> Self {
        LowDisk { free, stop: cancel.child_token(), fired: AtomicBool::new(false) }
    }
    fn check(&self, done: u64, total: u64) {
        if done > total && self.free.and_then(|free| free()).is_some_and(|b| b < LOW_DISK_BYTES) {
            self.fired.store(true, Ordering::Relaxed);
            self.stop.cancel();
        }
    }
    // 여기서 멈춘 것을 사용자가 취소한 것과 구분한다
    fn explain(&self, r: Result<(), String>, cancel: &CancellationToken) -> Result<(), String> {
        r.map_err(|e| if e == crate::game::control::CANCELLED && self.fired.load(Ordering::Relaxed) && !cancel.is_cancelled() { LOW_DISK.into() } else { e })
    }
}

// ahead: 미리 받기(download_ahead)일 때 동시에 받을 수. patient: 끊긴 인터넷을 기다릴지. free: 디스크가 꽉 차는지 지켜볼 때만 (LowDisk)
#[allow(clippy::too_many_arguments)]
async fn download_with(
    files: Vec<DlFile>,
    stage: &str,
    full_check: bool,
    key: Option<Keyed>,
    ahead: Option<usize>,
    patient: bool,
    free: Option<FreeSpace<'_>>,
    cancel: CancellationToken,
    log: &(dyn Fn(&str) + Sync),
) -> Result<(), String> {
    // 이미 있는 파일 확인(무결성 검사면 지문까지)은 파일이 수천 개라 여러 일꾼이 나눠서 한다
    let ok = crate::core::system::blocking(|| crate::core::system::par_map(&files, |f| is_valid(f, full_check)));
    let todo: Vec<DlFile> = files.into_iter().zip(ok).filter(|(_, ok)| !ok).map(|(f, _)| f).collect();
    if todo.is_empty() {
        return Ok(());
    }
    let prog = Arc::new(Progress::default());
    let client = crate::core::http::client_no_redirect(); // 리다이렉트는 open이 직접 검사하며 따라간다
    let mut pace = Pace::current();
    if !patient {
        pace.wait = Duration::ZERO;
    }
    let pace = Arc::new(pace);
    let key = key.as_ref();
    let guard = LowDisk::new(free, &cancel);
    let fetch = |f: DlFile, tries: u64| {
        let (client, prog, cancel, pace) = (client.clone(), prog.clone(), guard.stop.clone(), pace.clone());
        async move { fetch_one(&client, key, &pace, &f, &prog, &cancel, tries, log).await }
    };
    let result = drive(todo, stage, ahead, &prog, &guard, fetch, log).await;
    guard.explain(result, &cancel)
}

// 받을 목록을 fetch로 받으며 1초에 한 번 진행률을 알리고 디스크를 살핀다
async fn drive<F, Fut>(todo: Vec<DlFile>, stage: &str, ahead: Option<usize>, prog: &Progress, guard: &LowDisk<'_>, fetch: F, log: &(dyn Fn(&str) + Sync)) -> Result<(), String>
where
    F: Fn(DlFile, u64) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let total = total_size(todo.iter().map(|f| f.size));
    let mut meter = SpeedMeter::default();
    let mut last = Instant::now() - Duration::from_secs(2);
    // 동시에 받는 파일 수가 0이면 제한 없이 전부 한꺼번에
    let parallel = match crate::game::settings::download_parallel() {
        0 => todo.len().max(1),
        n => n,
    };
    // 진행률: 실패한 시도의 바이트는 fetch_one이 done에서 빼므로 다시 받아도 두 번 세지 않는다
    let mut tick = || {
        if last.elapsed() >= Duration::from_secs(1) {
            last = Instant::now();
            let done = prog.done.load(Ordering::Relaxed);
            guard.check(done, total); // 크기를 하나도 몰라도(total 0) 본다
            if total == 0 {
                return;
            }
            let d = done.min(total);
            // 이어받아 처음부터 있던 바이트는 속도·남은 시간에서 뺀다 (한꺼번에 늘어 속도가 튀는 것 방지)
            let r = prog.resumed.load(Ordering::Relaxed).min(d);
            let speed = meter.update(d - r, total - r);
            let speed = if prog.net.waiting() { Some(NET_WAIT_TEXT.to_string()) } else { speed };
            log(&format!("{stage}... {}%{}", d as u128 * 100 / total as u128, speed.map(|s| format!(" · {s}")).unwrap_or_default()));
        }
    };
    let on_round2 = |left: usize| {
        prog.trace.round2.store(true, Ordering::Relaxed);
        log(&format!(" 받기 기록: 못 받은 파일 {left}개를 둘째 바퀴로 다시 받아요"));
    };
    let result = match ahead {
        Some(n) => run_ahead(todo, n.min(parallel), fetch, &mut tick).await,
        None => run_rounds(todo, parallel, ROUND2_PAUSE, &guard.stop, fetch, &on_round2, &mut tick).await,
    };
    if let Some(line) = prog.trace.summary(stage) {
        log(&line);
    }
    result
}

// 미리 받기: 한 바퀴만 돈다. 서버가 막혔을 때 오래 기다리지 않게, AHEAD_GIVE_UP개가 실패하면 남은 파일은 시도하지 않는다.
const AHEAD_TRIES: u64 = 2;
const AHEAD_GIVE_UP: usize = 3;

async fn run_ahead<F, Fut>(todo: Vec<DlFile>, parallel: usize, fetch: F, tick: &mut (dyn FnMut() + Send)) -> Result<(), String>
where
    F: Fn(DlFile, u64) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let bad = std::sync::atomic::AtomicUsize::new(0);
    let guarded = |f: DlFile, tries: u64| {
        let (get, bad) = (fetch(f, tries), &bad);
        async move {
            if bad.load(Ordering::Relaxed) >= AHEAD_GIVE_UP {
                return Err("앞의 파일을 받지 못해 건너뜀".to_string());
            }
            get.await.inspect_err(|_| {
                bad.fetch_add(1, Ordering::Relaxed);
            })
        }
    };
    let failed = run_batch(todo, parallel, AHEAD_TRIES, &guarded, tick).await?;
    match failed.first() {
        None => Ok(()),
        Some((_, e)) => Err(format!("{}개를 못 받음, 첫 오류: {e}", failed.len())),
    }
}

// 첫 바퀴는 파일마다 3번, 못 받은 파일만 다시 도는 둘째 바퀴는 2번(조금 쉬었다가, 동시에 적게) 시도한다.
const ROUND1_TRIES: u64 = 3;
const ROUND2_TRIES: u64 = 2;
const ROUND2_PARALLEL: usize = 4;
const ROUND2_PAUSE: Duration = Duration::from_secs(2);

fn file_name(f: &DlFile) -> String {
    f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// 파일 하나가 실패해도 나머지는 계속 받는다. 취소(CANCELLED)가 나오면 새 파일은 시작하지 않고, 그 밖의 실패는 모아서 돌려준다.
// 취소돼도 하던 것들이 스스로 멈출 때까지 기다린 뒤 돌아온다. 그냥 버리면 다른 스레드에서 하던 파일 작업(링크·이름 바꾸기)이 계속돼서,
// 업데이트를 되돌리거나 폴더를 지운 뒤에 파일이 뒤늦게 생긴다. 받는 쪽은 기다리는 곳마다 취소를 같이 보므로 금방 끝난다.
async fn run_batch<F, Fut>(files: Vec<DlFile>, parallel: usize, tries: u64, fetch: &F, tick: &mut (dyn FnMut() + Send)) -> Result<Vec<(DlFile, String)>, String>
where
    F: Fn(DlFile, u64) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let mut failed = Vec::new();
    let stopped = AtomicBool::new(false);
    let mut work = stream::iter(files.into_iter().take_while(|_| !stopped.load(Ordering::Relaxed)).map(|f| {
        let fut = fetch(f.clone(), tries);
        async move { (f, fut.await) }
    }))
    .buffer_unordered(parallel.max(1));
    let mut ticker = tokio::time::interval(Duration::from_millis(250));
    loop {
        tokio::select! {
            r = work.next() => match r {
                Some((_, Ok(()))) => {}
                Some((_, Err(e))) if e == crate::game::control::CANCELLED => {
                    stopped.store(true, Ordering::Relaxed);
                    while work.next().await.is_some() {}
                    return Err(e);
                }
                Some((f, Err(e))) => failed.push((f, e)),
                None => break,
            },
            _ = ticker.tick() => tick(),
        }
    }
    Ok(failed)
}

// 받기 전체: 첫 바퀴 → 못 받은 파일만 둘째 바퀴 → 그래도 남으면 몇 개인지 알리는 오류.
// on_round2는 둘째 바퀴를 시작할 때 남은 파일 수로 한 번 부른다.
async fn run_rounds<F, Fut>(
    todo: Vec<DlFile>,
    parallel: usize,
    retry_pause: Duration,
    cancel: &CancellationToken,
    fetch: F,
    on_round2: &(dyn Fn(usize) + Sync),
    tick: &mut (dyn FnMut() + Send),
) -> Result<(), String>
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
    on_round2(failed.len());
    let retry: Vec<DlFile> = failed.into_iter().map(|(f, _)| f).collect();
    let failed = run_batch(retry, parallel.min(ROUND2_PARALLEL), ROUND2_TRIES, &fetch, tick).await?;
    if failed.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = failed.iter().take(3).map(|(f, _)| file_name(f)).collect();
    let more = failed.len() - names.len();
    let list = if more > 0 { format!("{} 외 {more}개", names.join(", ")) } else { names.join(", ") };
    Err(format!("파일 {}개를 받지 못했어요 ({list}). 마지막 오류: {}{RESUME_HINT}", failed.len(), failed[0].1))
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
        let round2 = Mutex::new(vec![]);
        let r = run_rounds(files, 2, Duration::ZERO, &cancel, fetch, &|left| round2.lock().unwrap().push(left), &mut || {}).await;
        assert_eq!(*round2.lock().unwrap(), vec![1]);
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
        let e = run_rounds(files, 3, Duration::ZERO, &cancel, fetch, &|_| {}, &mut || {}).await.unwrap_err();
        assert_eq!(finished.lock().unwrap().len(), 3); // 실패가 있어도 나머지는 끝까지 받음
        assert!(e.contains("파일 4개를 받지 못했어요"), "{e}");
        assert!(e.contains("외 1개"), "{e}"); // 이름은 세 개까지만
        assert!(e.contains("HTTP 404") && e.contains("다시 누르면"), "{e}");
        // 모드팩 설치처럼 이어받지 않는 곳에서 그 말만 뺄 수 있다
        assert!(e.replace(RESUME_HINT, "").ends_with("마지막 오류: HTTP 404"), "{e}");
    }

    // 미리 받기: 실패가 쌓이면 남은 파일은 시도하지 않고, 한두 개 실패로는 나머지를 멈추지 않는다
    #[tokio::test]
    async fn ahead_gives_up_after_some_failures() {
        use std::sync::atomic::AtomicUsize;
        for (bad, tried) in [(2, 10), (10, AHEAD_GIVE_UP)] {
            let calls = AtomicUsize::new(0);
            let files: Vec<DlFile> = (0..10).map(|i| df(&i.to_string())).collect();
            let fetch = |f: DlFile, tries: u64| {
                let calls = &calls;
                async move {
                    calls.fetch_add(1, Ordering::Relaxed);
                    assert_eq!(tries, AHEAD_TRIES);
                    if file_name(&f).parse::<usize>().unwrap() < bad {
                        Err("HTTP 500".to_string())
                    } else {
                        Ok(())
                    }
                }
            };
            let e = run_ahead(files, 1, fetch, &mut || {}).await.unwrap_err();
            assert_eq!(calls.into_inner(), tried);
            assert!(e.contains(&format!("{bad}개를 못 받음, 첫 오류: HTTP 500")), "{e}");
        }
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
        let r = run_rounds(files, 1, Duration::ZERO, &cancel, fetch, &|_| {}, &mut || {}).await;
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        assert_eq!(calls.load(Ordering::Relaxed), 2); // a 실패 → b 취소에서 멈춤, c는 시작 안 함
    }

    // 취소하면 다른 스레드에서 하던 파일 작업이 끝난 뒤에 돌아온다 (돌아온 뒤에 파일이 새로 생기지 않는다)
    #[tokio::test]
    async fn cancel_waits_for_file_work_in_flight() {
        let dir = tdir("late");
        let late = dir.join("late.jar");
        let fetch = |f: DlFile, _t: u64| {
            let late = late.clone();
            async move {
                if file_name(&f) == "cancelled" {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    return Err(crate::game::control::CANCELLED.to_string());
                }
                tokio::task::spawn_blocking(move || {
                    std::thread::sleep(Duration::from_millis(200));
                    std::fs::write(late, b"x").unwrap();
                })
                .await
                .map_err(|e| e.to_string())
            }
        };
        let r = run_rounds(vec![df("cancelled"), df("work")], 2, Duration::ZERO, &CancellationToken::new(), fetch, &|_| {}, &mut || {}).await;
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        assert!(late.exists(), "파일 작업이 끝나기 전에 돌아왔어요");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 진짜 받기로: 하나는 store에서 잇는 중(지문 계산), 하나는 답 없는 서버를 기다리는 중에 취소. 바로 돌아오고, 그 뒤에 모드가 생기지 않는다.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn no_mod_appears_after_cancel() {
        let hole = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("https://{}/x.jar", hole.local_addr().unwrap());
        let root = crate::game::library::root();
        let big = vec![5u8; 200_000_000];
        let h = sha(&big);
        let sp = crate::game::dedup::store_dir(&root).join(&h[..2]).join(&h);
        std::fs::create_dir_all(sp.parent().unwrap()).unwrap();
        std::fs::write(&sp, &big).unwrap();
        let mods = root.join("instances").join(format!("late-{}", std::process::id())).join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let files = vec![
            DlFile { url: url.clone(), path: mods.join("net.jar"), sha1: Some(sha(b"n")), size: Some(1) },
            DlFile { url: url.clone(), path: mods.join("big.jar"), sha1: Some(h.clone()), size: Some(big.len() as u64) },
        ];
        let once = DlFile { path: mods.join("once.jar"), ..files[1].clone() };
        let soon = || {
            let cancel = CancellationToken::new();
            let c = cancel.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(30)).await;
                c.cancel();
            });
            cancel
        };
        let (batch, single) = (soon(), soon());
        let began = Instant::now();
        let r = tokio::join!(download_all(files, "시험", true, batch, &|_| {}), download_once(&once, &single));
        let waited = began.elapsed();
        assert_eq!(r, (Err(crate::game::control::CANCELLED.to_string()), Err(crate::game::control::CANCELLED.to_string())));
        let count = || std::fs::read_dir(&mods).unwrap().count();
        let at_return = count();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let later = count();
        let _ = std::fs::remove_dir_all(mods.parent().unwrap());
        let _ = std::fs::remove_file(&sp);
        assert_eq!((at_return, later), (0, 0));
        assert!(waited < Duration::from_millis(1000), "취소가 늦어요: {waited:?}");
    }

    #[tokio::test]
    async fn cancel_during_pause_stops() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let r = run_rounds(vec![df("a")], 1, Duration::from_secs(60), &cancel, |_f, _t| async { Err("x".to_string()) }, &|_| {}, &mut || {}).await;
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

    // ---- 이어받기 시험 (가짜 응답, 진짜 서버 없음) ----
    use std::collections::VecDeque;
    use std::sync::Mutex;

    fn tdir(tag: &str) -> PathBuf {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("mylauncher-dl-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn data() -> Vec<u8> {
        (0..1000u32).map(|i| (i % 251) as u8).collect()
    }

    fn sha(d: &[u8]) -> String {
        hex::encode(sha1::Sha1::digest(d))
    }

    fn pace() -> Pace {
        Pace {
            stall: Duration::from_secs(5),
            early: EARLY_STALL,
            early_others: EARLY_OTHERS_BYTES,
            head: Duration::from_secs(5),
            slow: Duration::from_secs(60),
            wait: Duration::ZERO,
            throttle: Throttle::new(0),
        }
    }

    fn file(dir: &Path, d: &[u8]) -> DlFile {
        DlFile { url: "https://x/a.jar".into(), path: dir.join("a.jar"), sha1: Some(sha(d)), size: Some(d.len() as u64) }
    }

    fn src(status: u16, range: Option<&str>, chunks: Vec<Result<Vec<u8>, String>>) -> Source {
        Source { status, content_length: None, content_range: range.map(String::from), body: stream::iter(chunks).boxed() }
    }

    fn ok(d: &[u8]) -> Vec<Result<Vec<u8>, String>> {
        d.chunks(100).map(|c| Ok(c.to_vec())).collect()
    }

    // 준비한 응답을 차례로 내주고, 요청마다 from(이어받기 시작 위치)을 적어 둔다.
    #[derive(Default)]
    struct Script {
        q: Mutex<VecDeque<Source>>,
        froms: Mutex<Vec<u64>>,
    }

    impl Script {
        fn new(v: Vec<Source>) -> Script {
            Script { q: Mutex::new(v.into()), froms: Mutex::default() }
        }
        fn opener(&self) -> impl Fn(u64) -> std::future::Ready<Result<Source, String>> + '_ {
            move |from| {
                self.froms.lock().unwrap().push(from);
                std::future::ready(self.q.lock().unwrap().pop_front().ok_or_else(|| "준비한 응답이 없어요".to_string()))
            }
        }
        fn froms(&self) -> Vec<u64> {
            self.froms.lock().unwrap().clone()
        }
    }

    async fn run(s: &Script, f: &DlFile, prog: &Progress, tries: u64, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
        fetch_core(&s.opener(), &pace(), f, prog, &CancellationToken::new(), tries, 0, log).await
    }

    fn part_of(f: &DlFile) -> PathBuf {
        part_path(&f.path)
    }

    #[tokio::test]
    async fn resume_with_206() {
        let (d, dir) = (data(), tdir("r206"));
        let f = file(&dir, &d);
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        let s = Script::new(vec![src(206, Some("bytes 400-999/1000"), ok(&d[400..]))]);
        let (prog, logs) = (Progress::default(), Mutex::new(vec![]));
        run(&s, &f, &prog, 1, &|l| logs.lock().unwrap().push(l.to_string())).await.unwrap();
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert!(!part_of(&f).exists());
        assert_eq!(s.froms(), vec![400]);
        assert_eq!((prog.done.load(Ordering::Relaxed), prog.resumed.load(Ordering::Relaxed)), (1000, 400));
        // 1MB보다 적게 이어받으면 로그에 적지 않는다
        assert!(logs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn resume_log_only_for_big_part() {
        assert!(!worth_logging_resume(0) && !worth_logging_resume(RESUME_LOG_MIN - 1) && worth_logging_resume(RESUME_LOG_MIN));
        let dir = tdir("rlog");
        let d: Vec<u8> = (0..(3 * 1024 * 1024u32)).map(|i| (i % 251) as u8).collect();
        let f = file(&dir, &d);
        let from = 2 * 1024 * 1024;
        std::fs::write(part_of(&f), &d[..from]).unwrap();
        let range = format!("bytes {from}-{}/{}", d.len() - 1, d.len());
        let s = Script::new(vec![src(206, Some(&range), d[from..].chunks(64 * 1024).map(|c| Ok(c.to_vec())).collect())]);
        let logs = Mutex::new(vec![]);
        run(&s, &f, &Progress::default(), 1, &|l| logs.lock().unwrap().push(l.to_string())).await.unwrap();
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        let l = logs.lock().unwrap();
        assert_eq!(l.len(), 1);
        assert!(l[0].contains("a.jar") && l[0].contains("이어받기: 2.0MB부터 (전체 3.0MB)") && !l[0].contains("https"), "{l:?}");
    }

    #[tokio::test]
    async fn range_ignored_200_restarts_whole_file() {
        let (d, dir) = (data(), tdir("r200"));
        let f = file(&dir, &d);
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        let s = Script::new(vec![src(200, None, ok(&d))]);
        let prog = Progress::default();
        run(&s, &f, &prog, 1, &|_| {}).await.unwrap();
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert_eq!(s.froms(), vec![400]);
        assert_eq!((prog.done.load(Ordering::Relaxed), prog.resumed.load(Ordering::Relaxed)), (1000, 0));
        // 이어받지 않았으니 처음부터 센다
    }

    #[tokio::test]
    async fn wrong_content_range_deletes_part_and_restarts() {
        let (d, dir) = (data(), tdir("rbad"));
        let f = file(&dir, &d);
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        // 첫 시도: 시작이 틀린 Content-Range → .part 지움. 둘째 시도: 처음부터
        let s = Script::new(vec![src(206, Some("bytes 0-999/1000"), ok(&d)), src(200, None, ok(&d))]);
        let prog = Progress::default();
        run(&s, &f, &prog, 2, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![400, 0]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert_eq!((prog.done.load(Ordering::Relaxed), prog.resumed.load(Ordering::Relaxed)), (1000, 0));
    }

    #[tokio::test]
    async fn wrong_total_or_missing_range_header_is_rejected() {
        let (d, dir) = (data(), tdir("rtot"));
        let f = file(&dir, &d);
        for header in [Some("bytes 400-999/2000"), None, Some("junk")] {
            std::fs::write(part_of(&f), &d[..400]).unwrap();
            let s = Script::new(vec![src(206, header, ok(&d[400..]))]);
            let e = run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap_err();
            assert!(e.contains("Content-Range"), "{e}");
            assert!(!part_of(&f).exists());
        }
    }

    #[tokio::test]
    async fn dropped_connection_keeps_part_and_next_try_resumes() {
        let (d, dir) = (data(), tdir("rdrop"));
        let f = file(&dir, &d);
        let mut first = ok(&d[..300]);
        first.push(Err("연결이 끊겼어요".into()));
        let s = Script::new(vec![src(200, None, first), src(206, Some("bytes 300-999/1000"), ok(&d[300..]))]);
        let prog = Progress::default();
        run(&s, &f, &prog, 2, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![0, 300]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        // 실패한 시도의 300바이트는 빠졌다가 이어받을 때 한 번만 더해진다 (1000을 넘지 않는다)
        assert_eq!((prog.done.load(Ordering::Relaxed), prog.resumed.load(Ordering::Relaxed)), (1000, 300));
    }

    #[tokio::test]
    async fn early_end_without_error_keeps_part() {
        let (d, dir) = (data(), tdir("rshort"));
        let f = file(&dir, &d);
        let s = Script::new(vec![src(200, None, ok(&d[..500]))]);
        let e = run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap_err();
        assert!(e.contains("모자라요"), "{e}");
        assert_eq!(std::fs::metadata(part_of(&f)).unwrap().len(), 500);
    }

    #[tokio::test]
    async fn cancel_keeps_part_then_resume() {
        let (d, dir) = (data(), tdir("rcancel"));
        let f = file(&dir, &d);
        let hang = stream::iter(ok(&d[..300])).chain(stream::pending()).boxed();
        let s = Script::new(vec![Source { status: 200, content_length: None, content_range: None, body: hang }]);
        let (prog, cancel) = (Progress::default(), CancellationToken::new());
        let c2 = cancel.clone();
        let (op, pc) = (s.opener(), pace());
        let (r, _) = tokio::join!(fetch_core(&op, &pc, &f, &prog, &cancel, 1, 0, &|_| {}), async {
            // 300바이트를 다 받은 뒤에 취소한다 (시간만 재면 PC가 바쁠 때 받기 전에 취소된다)
            while prog.done.load(Ordering::Relaxed) < 300 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            c2.cancel();
        });
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        assert_eq!(std::fs::metadata(part_of(&f)).unwrap().len(), 300);
        assert_eq!(prog.done.load(Ordering::Relaxed), 0);
        // 다시 받으면 이어받는다
        let s2 = Script::new(vec![src(206, Some("bytes 300-999/1000"), ok(&d[300..]))]);
        run(&s2, &f, &prog, 1, &|_| {}).await.unwrap();
        assert_eq!(s2.froms(), vec![300]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
    }

    #[tokio::test]
    async fn final_sha1_mismatch_deletes_part_and_restarts() {
        let (d, dir) = (data(), tdir("rsha"));
        let f = file(&dir, &d);
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        let bad = vec![7u8; 600]; // 서버 파일이 바뀐 경우: 이어받은 결과의 지문이 다르다
        let s = Script::new(vec![src(206, Some("bytes 400-999/1000"), ok(&bad)), src(200, None, ok(&d))]);
        let prog = Progress::default();
        run(&s, &f, &prog, 2, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![400, 0]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert_eq!((prog.done.load(Ordering::Relaxed), prog.resumed.load(Ordering::Relaxed)), (1000, 0));
        // 한 번뿐이면 실패하고 .part도 없다
        let f2 = DlFile { path: dir.join("b.jar"), ..f.clone() };
        let s = Script::new(vec![src(200, None, ok(&vec![7u8; 1000]))]);
        let e = run(&s, &f2, &Progress::default(), 1, &|_| {}).await.unwrap_err();
        assert!(e.contains("지문"), "{e}");
        assert!(!part_of(&f2).exists() && !f2.path.exists());
    }

    #[tokio::test]
    async fn oversize_is_deleted() {
        let dir = tdir("rbig");
        // 지문이 없고 크기를 아는 파일은 크기까지만 받는다 (이어받기 대상 아님)
        let f = DlFile { url: "https://x/a.jar".into(), path: dir.join("a.jar"), sha1: None, size: Some(10) };
        let s = Script::new(vec![src(200, None, vec![Ok(vec![1u8; 8]), Ok(vec![1u8; 8])])]);
        let prog = Progress::default();
        let e = run(&s, &f, &prog, 1, &|_| {}).await.unwrap_err();
        assert!(e.contains("너무 커요"), "{e}");
        assert!(!part_of(&f).exists());
        assert_eq!(prog.done.load(Ordering::Relaxed), 0);
        // 지문이 있어도 이어받는 응답이 상한을 넘게 크다고 하면 지운다
        let (d, dir) = (data(), tdir("rbig2"));
        let f = file(&dir, &d);
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        let mut big = src(206, Some("bytes 400-999/1000"), ok(&d[400..]));
        big.content_length = Some(500 * 1024 * 1024);
        let e = run(&Script::new(vec![big]), &f, &Progress::default(), 1, &|_| {}).await.unwrap_err();
        assert!(e.contains("너무 커요"), "{e}");
        assert!(!part_of(&f).exists());
    }

    #[tokio::test]
    async fn unusable_parts_are_ignored_and_deleted() {
        let (d, dir) = (data(), tdir("rold"));
        let f = file(&dir, &d);
        // 7일 넘은 .part
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(8 * 24 * 3600);
        std::fs::File::options().write(true).open(part_of(&f)).unwrap().set_modified(old).unwrap();
        let s = Script::new(vec![src(200, None, ok(&d))]);
        run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![0]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        // 크기 이상·빈 .part
        for len in [1000usize, 1500, 0] {
            let _ = std::fs::remove_file(&f.path);
            std::fs::write(part_of(&f), vec![0u8; len]).unwrap();
            let s = Script::new(vec![src(200, None, ok(&d))]);
            run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap();
            assert_eq!(s.froms(), vec![0], "len {len}");
        }
        // 지문은 있지만 크기를 모르면 이어받지 않는다 (옛 방식으로 처음부터)
        let g = DlFile { size: None, ..f.clone() };
        let _ = std::fs::remove_file(&g.path);
        std::fs::write(part_of(&g), &d[..400]).unwrap();
        let s = Script::new(vec![src(200, None, ok(&d))]);
        run(&s, &g, &Progress::default(), 1, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![0]);
        assert_eq!(std::fs::read(&g.path).unwrap(), d);
    }

    #[tokio::test]
    async fn range_not_satisfiable_deletes_part() {
        let (d, dir) = (data(), tdir("r416"));
        let f = file(&dir, &d);
        std::fs::write(part_of(&f), &d[..400]).unwrap();
        let s = Script::new(vec![src(416, None, vec![]), src(200, None, ok(&d))]);
        run(&s, &f, &Progress::default(), 2, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![400, 0]);
    }

    #[test]
    fn content_range_parsing() {
        assert_eq!(parse_content_range("bytes 400-999/1000"), Some((400, Some(1000))));
        assert_eq!(parse_content_range("bytes 400-999/*"), Some((400, None)));
        assert_eq!(parse_content_range("bytes */1000"), None);
        assert_eq!(parse_content_range("items 1-2/3"), None);
        assert_eq!(parse_content_range(""), None);
    }

    // 진짜 서버(Mojang)가 Range 요청에 206과 맞는 Content-Range를 주는지. `cargo test live_ -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_range_request_returns_206() {
        let client = crate::core::http::client_no_redirect();
        let get = |u: String| {
            let client = client.clone();
            async move { open(&client, None, &u, true, 0, Duration::from_secs(30)).await.unwrap().json::<serde_json::Value>().await.unwrap() }
        };
        let manifest = get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into()).await;
        let ver = get(manifest["versions"][0]["url"].as_str().unwrap().into()).await;
        let url = ver["downloads"]["client"]["url"].as_str().unwrap().to_string();
        let size = ver["downloads"]["client"]["size"].as_u64().unwrap();
        let res = open(&client, None, &url, true, 1000, Duration::from_secs(30)).await.unwrap();
        let cr = res.headers().get("content-range").and_then(|v| v.to_str().ok()).map(String::from);
        println!("status {} content-range {cr:?} (파일 {size}바이트)", res.status());
        assert_eq!(res.status().as_u16(), 206);
        assert_eq!(parse_content_range(&cr.unwrap()), Some((1000, Some(size))));
        // 본문은 읽지 않고 버린다
    }

    // ---- 머리말 대기 제한·느린 받기 기록 ----
    #[test]
    fn head_limit_leaves_room_to_connect() {
        assert_eq!(head_limit(30, 10), Duration::from_secs(30)); // 기본값
        assert_eq!(head_limit(10, 60), Duration::from_secs(70)); // 연결 제한보다 짧아지지 않는다
    }

    #[tokio::test]
    async fn silent_header_times_out_then_retry_succeeds() {
        let (d, dir) = (data(), tdir("head"));
        let f = DlFile { url: "https://files.example/secret/a.jar?token=1".into(), ..file(&dir, &d) };
        let pc = Pace { head: Duration::from_millis(50), ..pace() };
        let calls = AtomicU64::new(0);
        let open_fn = |_from: u64| {
            let (first, d) = (calls.fetch_add(1, Ordering::Relaxed) == 0, d.clone());
            within_head(pc.head, async move {
                if first {
                    std::future::pending::<()>().await;
                }
                Ok(src(200, None, ok(&d)))
            })
        };
        let (prog, logs) = (Progress::default(), Mutex::new(vec![]));
        fetch_core(&open_fn, &pc, &f, &prog, &CancellationToken::new(), 3, 0, &|l| logs.lock().unwrap().push(l.to_string())).await.unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert_eq!(prog.done.load(Ordering::Relaxed), 1000);
        // 실패한 첫 시도만 적는다. 주소는 서버 이름만.
        let l = logs.lock().unwrap();
        assert_eq!(l.len(), 1, "{l:?}");
        assert!(l[0].starts_with(" 받기 기록: a.jar (files.example) 1바퀴 1번째 시도 실패(시간 초과"), "{l:?}");
        assert!(l[0].ends_with("받은 양 0바이트") && !["https", "secret", "token"].iter().any(|w| l[0].contains(w)), "{l:?}");
        assert!(prog.trace.summary("받는 중").unwrap().contains("실패한 시도 1번"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 진짜 요청 도구로도: 연결은 받아 주고 답하지 않는 서버(내 PC 안)
    #[tokio::test]
    async fn real_request_without_answer_times_out() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let e = within_head(Duration::from_millis(200), async { c.get(url).send().await.map_err(|e| e.to_string()) }).await.unwrap_err();
        assert!(e.contains("시간 초과"), "{e}");
    }

    #[tokio::test]
    async fn cancel_while_waiting_for_header_stops_at_once() {
        let (d, dir) = (data(), tdir("headcancel"));
        let f = file(&dir, &d);
        let (prog, cancel, logs) = (Progress::default(), CancellationToken::new(), Mutex::new(vec![]));
        let (c2, pc) = (cancel.clone(), pace());
        let open_fn = |_from: u64| std::future::pending::<Result<Source, String>>();
        let log = |l: &str| logs.lock().unwrap().push(l.to_string());
        let both = async {
            tokio::join!(fetch_core(&open_fn, &pc, &f, &prog, &cancel, 3, 0, &log), async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                c2.cancel();
            })
        };
        let (r, _) = tokio::time::timeout(Duration::from_secs(2), both).await.expect("취소해도 멈추지 않았어요");
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        assert!(logs.lock().unwrap().is_empty() && prog.trace.summary("받는 중").is_none()); // 취소는 적지 않는다
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn silence_in_body_is_measured() {
        let (d, dir) = (data(), tdir("gap"));
        let f = file(&dir, &d);
        let pc = Pace { slow: Duration::from_millis(100), ..pace() };
        let body = stream::iter(ok(&d)).enumerate().then(|(i, c)| async move {
            tokio::time::sleep(Duration::from_millis(if i == 5 { 200 } else { 0 })).await;
            c
        });
        let s = Script::new(vec![Source { status: 200, content_length: None, content_range: None, body: body.boxed() }]);
        let (prog, logs) = (Progress::default(), Mutex::new(vec![]));
        fetch_core(&s.opener(), &pc, &f, &prog, &CancellationToken::new(), 1, 0, &|l| logs.lock().unwrap().push(l.to_string())).await.unwrap();
        let l = logs.lock().unwrap();
        assert!(l.len() == 1 && l[0].contains("성공(응답이 늦음)") && l[0].ends_with("받은 양 1000바이트"), "{l:?}");
        assert!(prog.trace.seen.lock().unwrap().longest >= Duration::from_millis(150));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn fast_file_leaves_no_log() {
        let (d, dir) = (data(), tdir("quiet"));
        let f = file(&dir, &d);
        let (prog, logs) = (Progress::default(), Mutex::new(vec![]));
        run(&Script::new(vec![src(200, None, ok(&d))]), &f, &prog, 1, &|l| logs.lock().unwrap().push(l.to_string())).await.unwrap();
        assert!(logs.lock().unwrap().is_empty() && prog.trace.summary("받는 중").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trace_lines_are_capped_and_do_not_touch_progress() {
        let sec = Duration::from_secs;
        let (t, f) = (Trace::default(), df("이상한... 42%.jar"));
        let steady = Took { all: sec(40), head: sec(1), body: sec(39), silent: sec(1) };
        let late = Took { all: sec(13), head: sec(12), body: sec(1), silent: sec(12) };
        let mut lines: Vec<String> = (0..30).filter_map(|_| t.note(&f, 1, &steady, SLOW_TRY, 9, None)).collect();
        assert_eq!(lines.len(), LONG_LINES);
        assert!(lines[0].contains("성공(크거나 느린 파일)"), "{}", lines[0]);
        // 정상 파일이 많아도 문제 있는 줄은 따로 남는다
        lines.extend(t.note(&f, 1, &late, SLOW_TRY, 9, None));
        t.round2.store(true, Ordering::Relaxed);
        lines.extend((0..30).filter_map(|_| t.note(&f, 2, &Took::default(), SLOW_TRY, 0, Some("HTTP 500"))));
        assert_eq!(lines.len(), LONG_LINES + TROUBLE_LINES);
        assert!(lines[LONG_LINES].contains("성공(응답이 늦음)") && lines.last().unwrap().contains("2바퀴 2번째 시도 실패(HTTP 500)"));
        let sum = t.summary("게임 파일 받는 중").unwrap();
        assert!(sum.contains("실패한 시도 30번 · 응답이 늦은 시도 1번 · 크거나 느린 파일 30번 · 가장 긴 무응답 12.0초 (외 41개는 적지 않음)"), "{sum}");
        lines.push(sum);
        // 진행률 줄로 읽히지 않는다 (빈칸으로 시작, "..." 없음)
        for l in &lines {
            assert!(l.starts_with(' ') && !l.contains("..."), "{l}");
        }
    }

    // ---- 나만 멈췄을 때 일찍 끊기 ----
    // 실제 시간이 아니라 어느 말로 끊겼는지를 본다: EARLY는 일찍 끊은 것, FULL은 멈춤 시간을 다 기다린 것.
    const EARLY: &str = "다른 파일은 잘 받는데 이 파일만";
    const FULL: &str = "실패(응답이";
    const OTHERS: u64 = 500;

    fn quick() -> Pace {
        Pace { stall: Duration::from_millis(300), early: Duration::from_millis(50), early_others: OTHERS, ..pace() }
    }

    fn body(status: u16, range: Option<&str>, body: futures_util::stream::BoxStream<'static, Result<Vec<u8>, String>>) -> Source {
        Source { status, content_length: None, content_range: range.map(String::from), body }
    }

    // d를 보낸 뒤 멈춘다. 멈춘 동안 다른 파일들이 others바이트를 받은 것으로 한다 (멈춘 자리를 읽을 때 더하므로 시간과 상관없다).
    fn hang(status: u16, range: Option<&str>, d: &[u8], prog: &Arc<Progress>, others: u64) -> Source {
        let p = prog.clone();
        let quiet = stream::once(async move {
            p.fresh.fetch_add(others, Ordering::Relaxed);
            std::future::pending().await
        });
        body(status, range, stream::iter(ok(d)).chain(quiet).boxed())
    }

    fn rest(d: &[u8], from: usize) -> Source {
        src(206, Some(&format!("bytes {from}-999/1000")), ok(&d[from..]))
    }

    async fn run_quick(pc: &Pace, s: &Script, f: &DlFile, prog: &Progress, tries: u64) -> (Result<(), String>, Vec<String>) {
        let logs = Mutex::new(vec![]);
        let r = fetch_core(&s.opener(), pc, f, prog, &CancellationToken::new(), tries, 0, &|l| logs.lock().unwrap().push(l.to_string())).await;
        (r, logs.into_inner().unwrap())
    }

    fn cuts(logs: &[String]) -> Vec<&'static str> {
        logs.iter()
            .filter_map(|l| {
                if l.contains(EARLY) {
                    Some("early")
                } else if l.contains(FULL) {
                    Some("full")
                } else {
                    None
                }
            })
            .collect()
    }

    #[tokio::test]
    async fn lone_stall_cuts_early_twice_and_resumes() {
        let (d, dir) = (data(), tdir("early"));
        let f = file(&dir, &d);
        let prog = Arc::new(Progress::default());
        let s = Script::new(vec![hang(200, None, &d[..300], &prog, OTHERS), hang(206, Some("bytes 300-999/1000"), &d[300..600], &prog, OTHERS), rest(&d, 600)]);
        let (r, logs) = run_quick(&quick(), &s, &f, &prog, 3).await;
        r.unwrap();
        assert_eq!(s.froms(), vec![0, 300, 600]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert_eq!(cuts(&logs), vec!["early", "early"], "{logs:?}");
        assert_eq!(prog.done.load(Ordering::Relaxed), 1000);
        // 다른 파일 몫(2번) + 이 파일이 새로 받은 1000바이트. 이어받을 때 있던 양은 세지 않고, 실패해도 줄지 않는다.
        assert_eq!(prog.fresh.load(Ordering::Relaxed), 2 * OTHERS + 1000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 진짜로 옆 파일이 받는 바이트가 세어진다
    #[tokio::test]
    async fn bytes_of_another_file_count() {
        let (d, dir) = (data(), tdir("other"));
        let f = file(&dir, &d);
        let g = DlFile { path: dir.join("b.jar"), ..f.clone() };
        let prog = Progress::default();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let quiet = stream::once(async move {
            let _ = tx.send(()); // 내가 멈춘 뒤에야 옆 파일이 온다
            std::future::pending().await
        });
        let a = Script::new(vec![body(200, None, stream::iter(ok(&d[..300])).chain(quiet).boxed()), rest(&d, 300)]);
        let whole = d.clone();
        let other = stream::once(async move {
            let _ = rx.await;
            Ok(whole)
        });
        let b = Script::new(vec![body(200, None, other.boxed())]);
        let pc = Pace { stall: Duration::from_secs(5), early: Duration::from_millis(500), ..quick() };
        let ((ra, logs), (rb, _)) = tokio::join!(run_quick(&pc, &a, &f, &prog, 3), run_quick(&pc, &b, &g, &prog, 3));
        assert_eq!((ra, rb), (Ok(()), Ok(())));
        assert_eq!(cuts(&logs), vec!["early"], "{logs:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn whole_line_quiet_waits_full_stall() {
        let (d, dir) = (data(), tdir("quietline"));
        let f = file(&dir, &d);
        let prog = Arc::new(Progress::default());
        prog.fresh.store(1 << 30, Ordering::Relaxed); // 멈추기 전에 받은 것은 치지 않는다
        let s = Script::new(vec![hang(200, None, &d[..300], &prog, OTHERS - 1), rest(&d, 300)]);
        let (r, logs) = run_quick(&quick(), &s, &f, &prog, 3).await;
        r.unwrap();
        assert_eq!(cuts(&logs), vec!["full"], "{logs:?}");
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn no_early_cut_when_it_cannot_resume_or_has_no_body_yet() {
        let (d, dir) = (data(), tdir("noearly"));
        let good = file(&dir, &d);
        let cases = [
            ("지문 모름", DlFile { sha1: None, ..good.clone() }, 300),
            ("크기 모름", DlFile { size: None, ..good.clone() }, 300),
            ("본문 0바이트", good.clone(), 0),
            ("다 받은 뒤", good.clone(), 1000),
        ];
        for (name, f, sent) in cases {
            let _ = std::fs::remove_file(&f.path);
            let _ = std::fs::remove_file(part_of(&f));
            let prog = Arc::new(Progress::default());
            let s = Script::new(vec![hang(200, None, &d[..sent], &prog, OTHERS), src(200, None, ok(&d))]);
            // 이어받는 파일은 둘째 요청에 206을 줘야 하는 경우가 있어 결과는 보지 않는다
            let (_, logs) = run_quick(&quick(), &s, &f, &prog, 2).await;
            assert_eq!(cuts(&logs).first(), Some(&"full"), "{name}: {logs:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn third_try_last_try_and_second_round_wait_full_stall() {
        let (d, dir) = (data(), tdir("tries"));
        let f = file(&dir, &d);
        // 3번째 시도
        let prog = Arc::new(Progress::default());
        let s = Script::new(vec![
            hang(200, None, &d[..200], &prog, OTHERS),
            hang(206, Some("bytes 200-999/1000"), &d[200..400], &prog, OTHERS),
            hang(206, Some("bytes 400-999/1000"), &d[400..600], &prog, OTHERS),
            rest(&d, 600),
        ]);
        let (r, logs) = run_quick(&quick(), &s, &f, &prog, 4).await;
        r.unwrap();
        assert_eq!(cuts(&logs), vec!["early", "early", "full"], "{logs:?}");
        // 뒤에 시도가 없으면 끊지 않는다 (미리 받기는 2번만 한다)
        let _ = std::fs::remove_file(&f.path);
        let prog = Arc::new(Progress::default());
        let s = Script::new(vec![hang(200, None, &d[..200], &prog, OTHERS), hang(206, Some("bytes 200-999/1000"), &d[200..400], &prog, OTHERS)]);
        let (r, logs) = run_quick(&quick(), &s, &f, &prog, 2).await;
        assert!(r.is_err());
        assert_eq!(cuts(&logs), vec!["early", "full"], "{logs:?}");
        // 둘째 바퀴
        let _ = std::fs::remove_file(part_of(&f));
        let prog = Arc::new(Progress::default());
        prog.trace.round2.store(true, Ordering::Relaxed);
        let s = Script::new(vec![hang(200, None, &d[..300], &prog, OTHERS), rest(&d, 300)]);
        let (r, logs) = run_quick(&quick(), &s, &f, &prog, 2).await;
        r.unwrap();
        assert_eq!(cuts(&logs), vec!["full"], "{logs:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn server_that_ignored_range_gets_full_stall() {
        let (d, dir) = (data(), tdir("ignored"));
        let f = file(&dir, &d);
        let prog = Arc::new(Progress::default());
        // 1번째: 일찍 끊음. 2번째: 이어받기를 무시하고 200 → 그 시도부터 일찍 끊지 않는다
        let s = Script::new(vec![hang(200, None, &d[..300], &prog, OTHERS), hang(200, None, &d[..500], &prog, OTHERS), rest(&d, 500)]);
        let (r, logs) = run_quick(&quick(), &s, &f, &prog, 4).await;
        r.unwrap();
        assert_eq!(s.froms(), vec![0, 300, 500]);
        assert_eq!(cuts(&logs), vec!["early", "full"], "{logs:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn short_user_stall_time_comes_first() {
        let (d, dir) = (data(), tdir("userstall"));
        let f = file(&dir, &d);
        let pc = Pace { stall: Duration::from_millis(50), early: Duration::from_millis(100), ..quick() };
        let prog = Arc::new(Progress::default());
        let s = Script::new(vec![hang(200, None, &d[..300], &prog, OTHERS), rest(&d, 300)]);
        let (r, logs) = run_quick(&pc, &s, &f, &prog, 3).await;
        r.unwrap();
        assert_eq!(cuts(&logs), vec!["full"], "{logs:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 조금씩이라도 오면, 전체가 early보다 오래 걸려도 끊지 않는다
    #[tokio::test]
    async fn trickle_is_not_cut() {
        let (d, dir) = (data(), tdir("trickle"));
        let f = file(&dir, &d);
        let prog = Arc::new(Progress::default());
        let p = prog.clone();
        let slow = stream::iter(ok(&d)).then(move |c| {
            let p = p.clone();
            async move {
                p.fresh.fetch_add(OTHERS, Ordering::Relaxed);
                tokio::time::sleep(Duration::from_millis(150)).await;
                c
            }
        });
        let s = Script::new(vec![body(200, None, slow.boxed())]);
        let pc = Pace { stall: Duration::from_secs(10), early: Duration::from_secs(1), ..quick() };
        let began = Instant::now();
        let (r, logs) = run_quick(&pc, &s, &f, &prog, 3).await;
        r.unwrap();
        assert!(began.elapsed() > pc.early && logs.is_empty(), "{logs:?}");
        assert_eq!(s.froms(), vec![0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- .part가 다른 파일에 이어진 링크일 때 ----
    #[tokio::test]
    async fn hard_linked_part_is_not_appended_to() {
        let (d, dir) = (data(), tdir("hlres"));
        let f = file(&dir, &d);
        let other = dir.join("other.bin");
        std::fs::write(&other, &d[..400]).unwrap();
        std::fs::hard_link(&other, part_of(&f)).unwrap();
        let s = Script::new(vec![src(200, None, ok(&d))]);
        run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![0]); // 이어받지 않고 처음부터
        assert_eq!(std::fs::read(&other).unwrap(), &d[..400]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn hard_linked_part_is_not_truncated_from_scratch() {
        let (d, dir) = (data(), tdir("hlnew"));
        let f = DlFile { size: None, ..file(&dir, &d) }; // 크기를 모르면 늘 처음부터 받는다
        let other = dir.join("other.bin");
        std::fs::write(&other, b"keep me").unwrap();
        std::fs::hard_link(&other, part_of(&f)).unwrap();
        let s = Script::new(vec![src(200, None, ok(&d))]);
        run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"keep me");
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 심볼릭 링크는 만들 권한(개발자 모드)이 없는 PC가 있어 그때는 건너뛴다
    #[tokio::test]
    async fn symlinked_part_is_not_followed() {
        let (d, dir) = (data(), tdir("symp"));
        let f = file(&dir, &d);
        let other = dir.join("other.bin");
        std::fs::write(&other, &d[..400]).unwrap();
        if std::os::windows::fs::symlink_file(&other, part_of(&f)).is_err() {
            eprintln!("심볼릭 링크를 만들 수 없어 건너뜀");
            return;
        }
        let s = Script::new(vec![src(200, None, ok(&d))]);
        run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap();
        assert_eq!(s.froms(), vec![0]);
        assert_eq!(std::fs::read(&other).unwrap(), &d[..400]);
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 같은 파일이 두 번 동시에 받아져도 둘 다 성공한다 (한 번씩만 시도)
    #[tokio::test]
    async fn same_path_twice_at_once_both_succeed() {
        let (d, dir) = (data(), tdir("twice"));
        let f = file(&dir, &d);
        let slow = |d: &[u8]| Source {
            status: 200,
            content_length: None,
            content_range: None,
            body: stream::iter(ok(d))
                .then(|c| async {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    c
                })
                .boxed(),
        };
        let (a, b) = (Script::new(vec![slow(&d)]), Script::new(vec![slow(&d)]));
        let (pa, pb) = (Progress::default(), Progress::default());
        let (ra, rb) = tokio::join!(run(&a, &f, &pa, 1, &|_| {}), run(&b, &f, &pb, 1, &|_| {}));
        assert_eq!((ra, rb), (Ok(()), Ok(())));
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert!(!part_of(&f).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- 디스크가 꽉 차기 전에 멈추기 ----
    // 1000바이트까지 보내고 멈춰 있는 파일 둘과 다 받는 파일 하나를 받는다. 돌려주는 것: (결과, 파일마다 시도한 횟수의 합, 남은 공간을 잰 횟수)
    async fn with_disk(tag: &str, size: Option<u64>, free: Option<u64>, finish: bool, user_cancels: bool) -> (Result<(), String>, u64, u64) {
        let (d, dir) = (data(), tdir(tag));
        let (prog, cancel, tries_made, probed, pc) = (Progress::default(), CancellationToken::new(), AtomicU64::new(0), AtomicU64::new(0), pace());
        let probe = || {
            probed.fetch_add(1, Ordering::Relaxed);
            if user_cancels {
                cancel.cancel(); // 디스크를 재는 바로 그때 사용자도 취소했다
            }
            free
        };
        let guard = LowDisk::new(Some(&probe), &cancel);
        let fetch = |f: DlFile, tries: u64| {
            let (d, prog, guard, tries_made, pc) = (d.clone(), &prog, &guard, &tries_made, &pc);
            async move {
                tries_made.fetch_add(1, Ordering::Relaxed);
                let open = move |_from: u64| {
                    let tail = stream::once(tokio::time::sleep(Duration::from_millis(1500))).filter_map(|_| std::future::ready(None));
                    let chunks = stream::iter(ok(&d));
                    let body = if finish { chunks.chain(tail).boxed() } else { chunks.chain(stream::pending()).boxed() };
                    std::future::ready(Ok(Source { status: 200, content_length: None, content_range: None, body }))
                };
                fetch_core(&open, pc, &f, prog, &guard.stop, tries, 0, &|_| {}).await
            }
        };
        let todo: Vec<DlFile> = ["a", "b"].iter().map(|n| DlFile { size, path: dir.join(n), ..file(&dir, &data()) }).collect();
        let r = tokio::time::timeout(Duration::from_secs(4), drive(todo, "시험", None, &prog, &guard, fetch, &|_| {})).await.expect("멈추지 않았어요");
        let r = guard.explain(r, &cancel);
        let _ = std::fs::remove_dir_all(&dir);
        (r, tries_made.into_inner(), probed.load(Ordering::Relaxed))
    }

    #[tokio::test]
    async fn low_disk_stops_packs_that_hide_their_size() {
        // 크기를 안 적음, 작게 적음: 멈추고 둘째 바퀴를 돌지 않는다
        for (tag, size) in [("diskno", None), ("disksmall", Some(10))] {
            let (r, tries, _) = with_disk(tag, size, Some(LOW_DISK_BYTES - 1), false, false).await;
            let e = r.unwrap_err();
            assert_eq!((e.as_str(), tries), (LOW_DISK, 2), "{tag}");
            assert!(!e.contains(RESUME_HINT) && !e.contains(crate::game::control::CANCELLED));
        }
    }

    #[tokio::test]
    async fn low_disk_leaves_other_downloads_alone() {
        // 크기가 맞으면 디스크가 꽉 차도 재 보지도 않는다
        assert_eq!(with_disk("diskright", Some(1000), Some(0), true, false).await, (Ok(()), 2, 0));
        // 크기를 안 적었어도 자리가 있거나 잴 수 없으면 계속 받는다
        for free in [Some(LOW_DISK_BYTES), None] {
            let (r, tries, probed) = with_disk("diskfree", None, free, true, false).await;
            assert!(r.is_ok() && tries == 2 && probed > 0, "{r:?} {probed}");
        }
    }

    #[tokio::test]
    async fn user_cancel_is_not_called_low_disk() {
        let (r, tries, _) = with_disk("diskcancel", None, Some(0), false, true).await;
        assert_eq!((r, tries), (Err(crate::game::control::CANCELLED.to_string()), 2));
    }

    #[test]
    fn total_size_does_not_overflow() {
        assert_eq!(total_size([Some(1), None, Some(2)].into_iter()), 3);
        assert_eq!(total_size([Some(u64::MAX), Some(2)].into_iter()), u64::MAX);
    }

    // ---- 끊긴 인터넷·예비 주소·다 받은 파일 ----
    type Answer = Result<Source, String>;

    // 준비한 답(오류 포함)을 차례로 내주고, 다 쓰면 연결 실패
    fn answers(v: Vec<Answer>, froms: &Mutex<Vec<u64>>) -> impl Fn(u64) -> std::future::Ready<Answer> + '_ {
        let q = Mutex::new(VecDeque::from(v));
        move |from| {
            froms.lock().unwrap().push(from);
            std::future::ready(q.lock().unwrap().pop_front().unwrap_or_else(|| Err("연결 실패".into())))
        }
    }

    fn patient(ms: u64) -> Pace {
        Pace { wait: Duration::from_millis(ms), ..pace() }
    }

    #[tokio::test]
    async fn outage_then_back_resumes_from_part() {
        let (d, dir) = (data(), tdir("outage"));
        let f = file(&dir, &d);
        let mut v = vec![Ok(src(200, None, ok(&d[..300]).into_iter().chain([Err("요청 실패: reset".to_string())]).collect()))];
        v.extend((0..8).map(|_| Err("연결 실패".to_string())));
        v.push(Ok(rest(&d, 300)));
        let (froms, prog, logs) = (Mutex::new(vec![]), Progress::default(), Mutex::new(vec![]));
        let r = fetch_core(&answers(v, &froms), &patient(20_000), &f, &prog, &CancellationToken::new(), 3, 1, &|l| logs.lock().unwrap().push(l.to_string())).await;
        r.unwrap();
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        assert_eq!(*froms.lock().unwrap(), [vec![0], vec![300; 9]].concat());
        assert_eq!(prog.done.load(Ordering::Relaxed), 1000);
        assert_eq!(logs.lock().unwrap().iter().filter(|l| l.starts_with(" 받기 기록: 서버가 답하지 않아")).count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 계속 끊겨 있으면 상한에서 실패한다. 파일이 많아도 시간이 곱해지지 않는다 (파일마다 따로 기다리면 200/4 × 0.3초 = 15초)
    #[tokio::test]
    async fn outage_limit_is_for_the_whole_batch() {
        let dir = tdir("dead");
        let files: Vec<DlFile> = (0..200).map(|i| DlFile { url: "https://x/a".into(), path: dir.join(i.to_string()), sha1: None, size: None }).collect();
        let (pc, prog, cancel, calls) = (patient(300), Progress::default(), CancellationToken::new(), AtomicU64::new(0));
        let fetch = |f: DlFile, tries: u64| {
            let (pc, prog, cancel, calls) = (&pc, &prog, &cancel, &calls);
            async move {
                let open = |_from: u64| {
                    calls.fetch_add(1, Ordering::Relaxed);
                    std::future::ready(Err::<Source, _>("연결 실패".to_string()))
                };
                fetch_core(&open, pc, &f, prog, cancel, tries, 10, &|_| {}).await
            }
        };
        let began = Instant::now();
        let e = run_rounds(files, 4, Duration::ZERO, &cancel, fetch, &|_| {}, &mut || {}).await.unwrap_err();
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(300), "기다리지 않았어요: {took:?}");
        assert!(took < Duration::from_secs(3), "시간이 곱해졌어요: {took:?}");
        assert!(e.contains("파일 200개를 받지 못했어요") && e.contains("초 동안 연결되지 않았어요"), "{e}");
        assert!(calls.load(Ordering::Relaxed) < 100, "{}", calls.load(Ordering::Relaxed));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 상한을 넘긴 서버가 있어도 다른 서버의 파일은 받고, 답이 온 서버는 다시 정상으로 본다
    #[test]
    fn dead_server_does_not_block_others() {
        let net = Net::default();
        let limit = Duration::from_nanos(1);
        net.failed("a", 0, limit, "연결 실패");
        std::thread::sleep(Duration::from_millis(2));
        for _ in 0..DEAD_PROBES {
            net.failed("a", 0, limit, "연결 실패");
        }
        assert!(net.begin("a", limit).is_err());
        assert!(net.begin("b", limit).is_ok());
        net.answered("b");
        assert!(!net.waiting());
        net.answered("a");
        assert!(net.begin("a", limit).is_ok());
    }

    #[tokio::test]
    async fn cancel_while_waiting_for_network_stops_at_once() {
        let (d, dir) = (data(), tdir("cwait"));
        let f = file(&dir, &d);
        let cancel = CancellationToken::new();
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(700)).await;
            c.cancel();
        });
        let froms = Mutex::new(vec![]);
        let began = Instant::now();
        // 쉬는 시간 0.2·0.4·0.8초: 세 번째 쉬는 중에 취소
        let r = fetch_core(&answers(vec![], &froms), &patient(60_000), &f, &Progress::default(), &cancel, 3, 200, &|_| {}).await;
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        assert!(began.elapsed() < Duration::from_millis(1100), "{:?}", began.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn status_errors_are_not_waited_for() {
        for status in [404, 410] {
            let (d, dir) = (data(), tdir("gone"));
            let f = file(&dir, &d);
            let froms = Mutex::new(vec![]);
            let v = (0..3).map(|_| Ok(src(status, None, vec![]))).collect();
            let began = Instant::now();
            let e = fetch_core(&answers(v, &froms), &patient(60_000), &f, &Progress::default(), &CancellationToken::new(), 3, 1, &|_| {}).await.unwrap_err();
            assert!(e.ends_with(&format!("HTTP {status}")), "{e}");
            assert_eq!(froms.lock().unwrap().len(), 3);
            assert!(began.elapsed() < Duration::from_secs(1));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // 첫 주소가 안 되면(없음·끊김·지문 틀림) 쉬지 않고 다음 주소로. .part는 이어받는다.
    #[tokio::test]
    async fn next_address_is_used_when_one_fails() {
        let d = data();
        let urls = ["https://a/x".to_string(), "https://b/x".to_string()];
        type First = fn(&[u8]) -> Answer;
        let cases: [(First, u64); 4] =
            [(|_| Ok(src(404, None, vec![])), 0), (|_| Err("연결 실패".into()), 0), (|_| Ok(src(200, None, ok(&[1u8; 1000]))), 0), (|d| Ok(src(200, None, ok(&d[..300]))), 300)];
        for (first, from) in cases {
            let dir = tdir("mirror");
            let f = file(&dir, &d);
            let asked = Mutex::new(vec![]);
            let open = |i: usize, at: u64| {
                asked.lock().unwrap().push((i, at));
                std::future::ready(match (i, at) {
                    (0, _) => first(&d),
                    (_, 0) => Ok(src(200, None, ok(&d))),
                    _ => Ok(rest(&d, at as usize)),
                })
            };
            let began = Instant::now();
            fetch_urls(&open, &urls, &patient(60_000), &f, &Progress::default(), &CancellationToken::new(), 3, 2000, &|_| {}).await.unwrap();
            assert_eq!(*asked.lock().unwrap(), vec![(0, 0), (1, from)]);
            assert!(began.elapsed() < Duration::from_secs(1));
            assert_eq!(std::fs::read(&f.path).unwrap(), d);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // 대상 파일을 다른 프로그램이 잡고 있는 상태
    fn hold(path: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::write(path, b"old").unwrap();
        std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
    }

    #[tokio::test]
    async fn briefly_locked_target_only_renames_again() {
        let (d, dir) = (data(), tdir("lockb"));
        let f = file(&dir, &d);
        let held = hold(&f.path);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(held);
        });
        let s = Script::new(vec![src(200, None, ok(&d))]);
        run(&s, &f, &Progress::default(), 1, &|_| {}).await.unwrap();
        release.join().unwrap();
        assert_eq!(std::fs::read(&f.path).unwrap(), d);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn complete_part_is_not_downloaded_again() {
        for known_size in [true, false] {
            let (d, dir) = (data(), tdir("lockl"));
            let f = DlFile { size: known_size.then_some(1000), ..file(&dir, &d) };
            let held = Mutex::new(Some(hold(&f.path)));
            let (s, prog) = (Script::new(vec![src(200, None, ok(&d))]), Progress::default());
            // 첫 시도가 실패했다고 적힐 때 놓아준다
            run(&s, &f, &prog, 3, &|l| {
                if l.contains("실패(") {
                    held.lock().unwrap().take();
                }
            })
            .await
            .unwrap();
            assert_eq!(s.froms(), vec![0]);
            assert_eq!(std::fs::read(&f.path).unwrap(), d);
            assert_eq!(prog.done.load(Ordering::Relaxed), 1000);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test]
    async fn cancel_while_target_is_locked_leaves_part_only() {
        let (d, dir) = (data(), tdir("lockc"));
        let f = file(&dir, &d);
        let held = hold(&f.path);
        let cancel = CancellationToken::new();
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            c.cancel();
        });
        let s = Script::new(vec![src(200, None, ok(&d))]);
        let r = fetch_core(&s.opener(), &pace(), &f, &Progress::default(), &cancel, 3, 0, &|_| {}).await;
        assert_eq!(r, Err(crate::game::control::CANCELLED.to_string()));
        drop(held);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(std::fs::read(&f.path).unwrap(), b"old");
        assert_eq!(std::fs::read(part_of(&f)).unwrap(), d);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
