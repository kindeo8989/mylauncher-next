// 홈 소식 카드의 공지 (기존 news/notices.js + notice-images.js).
// 공지는 Supabase의 notices 표에 관리자가 쓴 글이고, "공개"로 켠 글만 받는다. 인터넷에서 온 내용은 믿지 않는다:
// 종류·길이를 검사하고, HTML과 마크다운은 글자만 남긴다. 사진은 검사한 뒤 새 JPEG로 다시 만들어서 그것만 화면에 넘긴다.
use crate::core::{http, jsonfile};
use base64::Engine;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const SUPABASE_URL: &str = "https://pudbxkjkmltlldaiswzd.supabase.co";
// 공개 키(publishable key)는 "읽기용" 키라 코드에 들어가도 괜찮다. 글을 쓰고 지우는 힘은 없다.
const SUPABASE_KEY: &str = "sb_publishable_n5-FGIrRMp8wONgpwCo0pw_pNq_Rq1j";
const IMAGE_BUCKET: &str = "mylauncher-news";
const NOTICE_HOST: &str = "pudbxkjkmltlldaiswzd.supabase.co";
// 모든 분류가 모두에게 보인다. "런처"만 화면에서 런처 소식으로 나누고, 나머지는 "전체 공지"다 (src/lib/news/newsKind.ts)
// "모드팩"은 지금 같이 하는 모드팩 소식 (관리 페이지 admin/news-admin.html의 분류. pack_code 칸에 공유 코드가 있다)
const LABELS: [&str; 6] = ["공지", "업데이트", "이벤트", "점검", "런처", "모드팩"];
const MAX_RESPONSE_CHARS: usize = 1_500_000;
const MAX_NOTICES: usize = 10;
const MAX_TITLE: usize = 60;
const MAX_BODY: usize = 200;
const MAX_DETAIL: usize = 3000;
const MAX_LINK: usize = 500;
const MAX_IMAGE_BYTES: usize = 3 * 1024 * 1024;
const IMAGE_WIDTH: u32 = 640;
const JPEG_QUALITY: u8 = 80;
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);

// with_pack: 새 칸 pack_code(공유 코드)까지 요청한다. Supabase 표에 그 칸이 아직 없으면 400이 오므로, 그때는 칸 없이 다시 요청한다(fetch_notices).
fn notice_url(with_pack: bool) -> String {
    let pack = if with_pack { ",pack_code" } else { "" };
    format!("{SUPABASE_URL}/rest/v1/notices?select=id,created_at,category,title,summary,body,image_id,is_main,link{pack}&published=eq.true&order=created_at.desc&limit=10")
}

fn uuid_re() -> &'static Regex {
    crate::re!(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
}

fn truncate(t: String, max: usize) -> String {
    if t.chars().count() > max {
        format!("{}…", t.chars().take(max - 1).collect::<String>().trim_end())
    } else {
        t
    }
}

// 글자만 남긴다: HTML 태그, 마크다운 그림·링크·제목 표시, 주소, 제어 문자를 정리한다.
pub fn plain_text(v: &str, max: usize, keep_lines: bool) -> String {
    macro_rules! rep {
        ($t:expr, $p:expr, $r:expr) => {
            crate::re!($p).replace_all(&$t, $r).to_string()
        };
    }
    let mut t = v.to_string();
    t = rep!(t, r"<!--[\s\S]*?-->", "");
    t = rep!(t, r"</?[A-Za-z][^>]*>", " ");
    t = rep!(t, r"!\[[^\]]*\]\([^)]*\)", "");
    t = rep!(t, r"\[([^\]]*)\]\([^)]*\)", "$1");
    t = rep!(t, r"(?m)^#{1,6}\s*", "");
    t = rep!(t, r"\*\*|__|`", "");
    t = rep!(t, r"https?://[^\s)]+", "");
    t = rep!(t, r"\(\s*\)", "");
    t = t.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    t = t
        .chars()
        .filter(|c| {
            let n = *c as u32;
            !(n <= 8 || n == 0x0b || n == 0x0c || (0x0e..=0x1f).contains(&n) || n == 0x7f)
        })
        .collect();
    t = if keep_lines {
        let t = t.replace("\r\n", "\n").replace('\r', "\n");
        let t = rep!(t, r"[^\S\n]+", " ");
        let t = rep!(t, r" ?\n ?", "\n");
        rep!(t, r"\n{3,}", "\n\n").trim().to_string()
    } else {
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    truncate(t, max)
}

// "자세히 보기" 링크: https 주소만, 아이디·비밀번호가 섞인 주소나 너무 긴 주소는 버린다.
pub fn clean_link(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    if s.len() > MAX_LINK {
        return None;
    }
    let u = url::Url::parse(s.trim()).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || !u.host_str()?.contains('.') {
        return None;
    }
    let h = u.to_string();
    // 내부 주소·이상한 포트는 소개 글 링크와 같은 검사로 버린다 (처음 보는 사이트는 열 때 한 번 묻는다)
    (h.len() <= MAX_LINK && crate::packs::web_link_trust(&h).is_some()).then_some(h)
}

// 날짜를 "2026-10-17" 모양으로 (이 PC의 시간대 기준)
fn format_date(iso: &str) -> Option<(String, i64)> {
    let d = chrono::DateTime::parse_from_rfc3339(iso).ok().or_else(|| chrono::DateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S%.f%#z").ok())?;
    let local = d.with_timezone(&chrono::Local);
    Some((local.format("%Y-%m-%d").to_string(), d.timestamp_millis()))
}

fn start_of_day(date: &str) -> i64 {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).and_then(|d| d.and_local_timezone(chrono::Local).single()).map(|d| d.timestamp_millis()).unwrap_or(0)
}

// ---- "지금 같이 하는 모드팩": 공지에 붙은 공개 모드팩 공유 코드(ML1-…) ----
// 코드는 pack_code 칸에서 읽고, 없거나 이상하면 공지 본문(원문)에서 처음 나오는 코드를 읽는다.
// 인터넷에서 온 글이라 믿지 않는다: share::decode를 통과한 것만 share::encode로 깨끗하게 다시 만들어 쓴다.
fn clean_pack_code(text: &str) -> Option<String> {
    let (provider, project, version) = crate::packs::share::decode(text).ok()?;
    crate::packs::share::encode(&provider, &project, &version)
}

// 글 속에서 코드 모양(ML1-AAAAA-BBBBB…)을 찾아 검사를 통과하는 첫 번째를 돌려준다.
fn find_pack_code(text: &str) -> Option<String> {
    crate::re!(r"(?i)ML1(?:-[A-Z2-7]{1,5})+").find_iter(text).find_map(|m| clean_pack_code(m.as_str()))
}

pub fn pack_code_of(column: &Value, body: &Value) -> Option<String> {
    let from_column = column.as_str().filter(|c| c.chars().count() <= 200).and_then(clean_pack_code);
    from_column.or_else(|| body.as_str().and_then(find_pack_code))
}

pub fn to_notice(row: &Value) -> Option<Value> {
    let id = row["id"].as_i64().filter(|_| row["id"].is_i64() || row["id"].is_u64())?;
    let cat = row["category"].as_str().filter(|c| LABELS.contains(c))?;
    let (date, time) = format_date(row["created_at"].as_str()?)?;
    let summary = plain_text(row["summary"].as_str().unwrap_or(""), MAX_BODY, false);
    let body = plain_text(row["body"].as_str().unwrap_or(""), MAX_DETAIL, true);
    let image = row["image_id"].as_str().map(|s| s.to_lowercase()).filter(|s| uuid_re().is_match(s));
    let title = plain_text(row["title"].as_str().unwrap_or(""), MAX_TITLE, false);
    let mut n = json!({
        "id": id,
        "title": if title.is_empty() { "(제목 없음)".into() } else { title },
        "date": date,
        "label": cat,
        "body": if summary.is_empty() { plain_text(row["body"].as_str().unwrap_or(""), MAX_BODY, false) } else { summary.clone() },
        "detail": if body.is_empty() { summary } else { body },
        "image": image,
        "link": clean_link(&row["link"]),
        "time": time,
        "packCode": pack_code_of(&row["pack_code"], &row["body"]),
    });
    if row["is_main"] == true {
        n["main"] = true.into();
    }
    Some(n)
}

// 패치노트 한 건을 "업데이트" 소식으로 바꾼다.
pub fn update_notice(kind: &str, entry: Option<&Value>, published_at: Option<i64>) -> Option<Value> {
    let e = entry?;
    let version = e["version"].as_str()?;
    let date = e["date"].as_str().filter(|d| crate::re!(r"^\d{4}-\d{2}-\d{2}$").is_match(d))?;
    let lines: Vec<String> = e["notes"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).filter(|l| !l.trim().is_empty()).map(String::from).collect();
    let same_day = published_at.and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string() == date).unwrap_or(false);
    Some(json!({
        "id": format!("update-{kind}-{version}"),
        "title": plain_text(&format!("{} {version} 업데이트", if kind == "mods" { "모드팩" } else { "런처" }), MAX_TITLE, false),
        "date": date,
        "label": "업데이트",
        "body": plain_text(&lines.join(" · "), MAX_BODY, false),
        "detail": plain_text(&lines.join("\n"), MAX_DETAIL, true),
        "image": null,
        "time": if same_day { published_at.unwrap() } else { start_of_day(date) },
        "auto": true,
    }))
}

fn notice_time(n: &Value) -> i64 {
    n["time"].as_i64().unwrap_or_else(|| start_of_day(n["date"].as_str().unwrap_or("")))
}

// 메인 공지가 맨 위, 나머지는 올라온 시각 최신순. "메인"이 없으면 사람이 쓴 공지 중 가장 최신 것이 메인이다.
pub fn order_notices(mut list: Vec<Value>) -> Vec<Value> {
    let main_idx = list.iter().position(|n| n["main"] == true).or_else(|| list.iter().position(|n| n["auto"] != true));
    let main = main_idx.map(|i| list.remove(i));
    list.sort_by_key(|n| std::cmp::Reverse(notice_time(n)));
    main.into_iter().chain(list).collect()
}

// 홈 맨 앞에 보일 모드팩: 코드가 있는 공지 중 가장 최근 것 하나. 없으면 null. (화면 타입: bridge/types.ts FeaturedPack)
// 여기서도 코드를 한 번 더 검사한다 (캐시에서 온 것도 같은 검사를 거친다).
pub fn featured_pack(list: &[Value]) -> Value {
    let best = list.iter().filter(|n| n["auto"] != true).filter_map(|n| Some((n, n["packCode"].as_str().and_then(clean_pack_code)?))).max_by_key(|(n, _)| notice_time(n));
    match best {
        Some((n, code)) => json!({ "code": code, "title": n["title"], "date": n["date"], "noticeId": n["id"] }),
        None => Value::Null,
    }
}

fn clean_cached(item: &Value) -> Option<Value> {
    let label = item["label"].as_str().filter(|l| LABELS.contains(l))?;
    let date = item["date"].as_str().filter(|d| crate::re!(r"^\d{4}-\d{2}-\d{2}$").is_match(d))?;
    let id = item["id"].as_i64().filter(|_| item["id"].is_i64() || item["id"].is_u64())?;
    let title = plain_text(item["title"].as_str().unwrap_or(""), MAX_TITLE, false);
    let mut n = json!({
        "id": id, "title": if title.is_empty() { "(제목 없음)".into() } else { title }, "date": date, "label": label,
        "body": plain_text(item["body"].as_str().unwrap_or(""), MAX_BODY, false),
        "detail": plain_text(item["detail"].as_str().unwrap_or(""), MAX_DETAIL, true),
        "image": item["image"].as_str().filter(|s| uuid_re().is_match(s)),
        "link": clean_link(&item["link"]),
        "packCode": item["packCode"].as_str().and_then(clean_pack_code),
    });
    if let Some(t) = item["time"].as_i64() {
        n["time"] = t.into();
    }
    if item["main"] == true {
        n["main"] = true.into();
    }
    Some(n)
}

fn read_cache(file: &Path) -> Vec<Value> {
    jsonfile::read_json_value(file).and_then(|v| v["notices"].as_array().cloned()).unwrap_or_default().iter().filter_map(clean_cached).take(MAX_NOTICES).collect()
}

fn status_error(s: u16) -> String {
    format!("공지 서버 응답 오류 ({s})")
}

// pack_code 칸을 넣어 요청하고, 표에 그 칸이 아직 없어서 400이 오면 예전 칸만으로 다시 요청한다 (공지 전체가 실패하지 않게).
async fn fetch_notices() -> Result<Vec<Value>, String> {
    match fetch_notices_at(notice_url(true)).await {
        Err(e) if e == status_error(400) => fetch_notices_at(notice_url(false)).await,
        r => r,
    }
}

async fn fetch_notices_at(url: String) -> Result<Vec<Value>, String> {
    let client = http::client();
    let res = tokio::time::timeout(Duration::from_secs(10), client.get(url).header("Accept", "application/json").header("apikey", SUPABASE_KEY).send())
        .await
        .map_err(|_| "공지 서버가 시간 안에 응답하지 않았어요.".to_string())?
        .map_err(|_| "공지 서버에 연결하지 못했어요. 인터넷 연결을 확인해 보세요.".to_string())?;
    if res.url().host_str() != Some(NOTICE_HOST) {
        return Err("공지 서버가 예상과 다른 곳으로 연결했어요.".into());
    }
    let s = res.status().as_u16();
    if s == 429 {
        return Err("공지 서버 요청 한도를 넘었어요. 잠시 뒤에 다시 시도해요.".into());
    }
    if s == 401 || s == 403 {
        return Err("공지 서버가 요청을 받아 주지 않아요. (키나 접근 규칙을 확인해 주세요)".into());
    }
    if !res.status().is_success() {
        return Err(status_error(s));
    }
    // 받으면서 크기를 센다 (다 받은 뒤에 재지 않는다)
    let text = http::read_text_limited(res, MAX_RESPONSE_CHARS).await.map_err(|e| match e {
        http::FetchError::TooLarge => "공지 응답이 너무 커요.".to_string(),
        _ => "공지 응답을 읽지 못했어요.".to_string(),
    })?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "공지 응답을 읽지 못했어요.".to_string())?;
    let rows = v.as_array().ok_or("공지 목록의 모양이 올바르지 않아요.")?;
    Ok(rows.iter().filter_map(to_notice).take(MAX_NOTICES).collect())
}

// 공지를 가져온다. 실패하면 마지막으로 저장해 둔 공지를 대신 돌려준다. 결과: { ok, notices, fromCache, error? }
pub async fn load_notices(cache_file: &Path) -> Value {
    match fetch_notices().await {
        Ok(list) => {
            let _ = jsonfile::write_json(cache_file, &json!({ "notices": list }), true);
            json!({ "ok": true, "notices": list, "fromCache": false })
        }
        Err(e) => {
            let cached = read_cache(cache_file);
            json!({ "ok": false, "error": e, "fromCache": !cached.is_empty(), "notices": cached })
        }
    }
}

// ---- 사진 ----
fn image_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.jpg"))
}
fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 3 && b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff
}
fn is_png(b: &[u8]) -> bool {
    b.len() > 8 && b[..8] == [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
}

fn read_cached_image(dir: &Path, id: &str) -> Option<Vec<u8>> {
    let b = std::fs::read(image_path(dir, id)).ok()?;
    (is_jpeg(&b) && b.len() <= MAX_IMAGE_BYTES).then_some(b)
}

// 저장해 둔 사진을 붙여서 화면에 보낼 모양으로 만든다 (사진이 아직 없으면 imageUrl은 null).
pub fn attach_cached_images(list: &[Value], dir: &Path) -> Vec<Value> {
    list.iter()
        .map(|n| {
            let url = n["image"].as_str().and_then(|id| read_cached_image(dir, id)).map(|j| format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(j)));
            json!({ "id": n["id"], "title": n["title"], "date": n["date"], "label": n["label"], "body": n["body"], "detail": n["detail"].as_str().unwrap_or(""), "imageUrl": url, "link": n["link"] })
        })
        .collect()
}

pub fn missing_image_ids(list: &[Value], dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in list.iter().filter_map(|n| n["image"].as_str()) {
        if uuid_re().is_match(id) && read_cached_image(dir, id).is_none() && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    out
}

fn is_allowed_image_url(u: &url::Url) -> bool {
    u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.port().is_none() && u.host_str() == Some(NOTICE_HOST)
}

async fn download_image(id: &str) -> Result<Vec<u8>, String> {
    if !uuid_re().is_match(id) {
        return Err("사진 번호가 올바르지 않아요.".into());
    }
    let client = http::client_no_redirect();
    let fut = async {
        let mut url = url::Url::parse(&format!("{SUPABASE_URL}/storage/v1/object/public/{IMAGE_BUCKET}/{id}.jpg")).unwrap();
        for _ in 0..=3 {
            let res = client.get(url.clone()).send().await.map_err(|e| http::short_error(&e))?;
            let s = res.status().as_u16();
            if (300..400).contains(&s) {
                let loc = res.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("사진 서버가 이동할 주소를 알려 주지 않았어요.")?;
                let next = url.join(loc).map_err(|e| e.to_string())?;
                if !is_allowed_image_url(&next) {
                    return Err("허용되지 않은 사진 서버로 넘어가요.".to_string());
                }
                url = next;
                continue;
            }
            if !res.status().is_success() {
                return Err(format!("사진 서버 응답 오류 ({s})"));
            }
            let ty = res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim().to_lowercase();
            if ty != "image/png" && ty != "image/jpeg" {
                return Err("PNG나 JPEG 사진이 아니에요.".into());
            }
            // 받으면서 크기를 센다 (다 받은 뒤에 재지 않는다)
            let bytes = http::read_limited(res, MAX_IMAGE_BYTES).await.map_err(|e| match e {
                http::FetchError::TooLarge => "사진이 너무 커요.".to_string(),
                e => e.to_string(),
            })?;
            if !is_png(&bytes) && !is_jpeg(&bytes) {
                return Err("사진 형식이 올바르지 않아요.".into());
            }
            return Ok(bytes.to_vec());
        }
        Err("사진 주소가 너무 많이 넘어가요.".into())
    };
    tokio::time::timeout(Duration::from_secs(10), fut).await.map_err(|_| "시간 초과".to_string())?
}

// 사진을 열어서(깨진 파일이면 여기서 걸러진다) 폭 640px 이하의 새 JPEG로 다시 만든다.
pub fn reencode(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = crate::core::img::open_bytes(bytes, None, crate::core::img::NOTICE).ok_or("사진을 열지 못했어요.".to_string())?;
    let img = if img.width() > IMAGE_WIDTH { img.resize(IMAGE_WIDTH, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(vec![]);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

static FAILURES: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

// 없는 사진을 받아서 줄여 저장한다. 하나가 실패해도 나머지는 계속한다. 사진 하나를 저장할 때마다 on_saved를 부른다.
pub async fn download_missing_images(ids: Vec<String>, dir: PathBuf, on_saved: impl Fn()) {
    for id in ids {
        let recent = FAILURES.lock().unwrap().get_or_insert_with(HashMap::new).get(&id).is_some_and(|t| t.elapsed() < RETRY_AFTER);
        if recent {
            continue;
        }
        let r: Result<(), String> = async {
            let raw = download_image(&id).await?;
            let jpeg = tauri::async_runtime::spawn_blocking(move || reencode(&raw)).await.map_err(|e| e.to_string())??;
            if !is_jpeg(&jpeg) || jpeg.len() > MAX_IMAGE_BYTES {
                return Err("다시 만든 사진이 올바르지 않아요.".into());
            }
            jsonfile::write_atomic(&image_path(&dir, &id), &jpeg)
        }
        .await;
        match r {
            Ok(()) => {
                FAILURES.lock().unwrap().get_or_insert_with(HashMap::new).remove(&id);
                on_saved();
            }
            Err(e) => {
                FAILURES.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.clone(), Instant::now());
                eprintln!("공지 사진 받기 실패: {e}");
            }
        }
    }
}

// 지금 공지에 없는 사진 파일을 지운다 ("번호.jpg" 모양의 파일만).
pub fn prune_images(dir: &Path, keep: &[String]) {
    let re = crate::re!(r"^([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\.jpg(\.tmp)?$");
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(c) = re.captures(&name) else { continue };
        if keep.iter().any(|k| k == &c[1]) && c.get(2).is_none() {
            continue;
        }
        let _ = std::fs::remove_file(e.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_rules() {
        assert_eq!(plain_text("<b>안녕</b> [링크](https://x.com) ![그림](a.png) https://evil.com &amp; 끝", 200, false), "안녕 링크 & 끝");
        assert_eq!(plain_text("## 제목\n\n\n\n본문", 200, true), "제목\n\n본문");
        assert_eq!(plain_text("가나다라마바사", 4, false), "가나다…");
        assert!(clean_link(&json!("http://x.com")).is_none());
        assert!(clean_link(&json!("https://user:pw@x.com")).is_none());
        assert_eq!(clean_link(&json!("https://x.com/a")).unwrap(), "https://x.com/a");
        for bad in ["https://192.168.0.1/a", "https://localhost/a", "https://x.com:8443/a", "https://nas.local/a"] {
            assert!(clean_link(&json!(bad)).is_none(), "{bad}");
        }
    }

    #[test]
    fn notice_rows_and_order() {
        let row =
            json!({ "id": 3, "created_at": "2026-10-17T03:00:00+00:00", "category": "공지", "title": "<i>점검</i>", "summary": "", "body": "본문", "image_id": "BAD", "is_main": false, "link": null });
        let n = to_notice(&row).unwrap();
        assert_eq!(n["title"], "점검");
        assert_eq!(n["body"], "본문");
        assert_eq!(n["image"], Value::Null);
        assert!(to_notice(&json!({ "id": 1, "category": "광고", "created_at": "2026-10-17T00:00:00Z" })).is_none());
        let u = update_notice("mods", Some(&json!({ "version": "1.2", "date": "2026-10-20", "notes": ["a", "b"] })), None).unwrap();
        let ordered = order_notices(vec![u.clone(), n.clone()]);
        assert_eq!(ordered[0]["id"], 3); // 사람이 쓴 공지가 메인
        assert_eq!(ordered[1]["id"], "update-mods-1.2");
    }

    fn code(p: &str, a: &str, b: &str) -> String {
        crate::packs::share::encode(p, a, b).unwrap()
    }

    fn pc(r: &Value) -> Value {
        to_notice(r).unwrap()["packCode"].clone()
    }

    fn row(id: i64, date: &str, body: &str, pack: Value) -> Value {
        json!({ "id": id, "created_at": date, "category": "공지", "title": format!("글{id}"), "summary": "", "body": body, "image_id": null, "is_main": false, "link": null, "pack_code": pack })
    }

    #[test]
    fn pack_code_from_column_or_body() {
        let a = code("modrinth", "AANobbMI", "4F2KabcD");
        let b = code("curseforge", "1229700", "9272906");
        // pack_code 칸이 먼저
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", "본문", json!(a))), json!(a));
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", &format!("코드 {b}"), json!(a))), json!(a));
        // 칸이 없거나 비면 본문의 코드 (소문자·줄바꿈이 섞여도 깨끗한 모양으로 다시 만든다)
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", &format!("오늘은 이걸로 해요!\n{}\n재밌게 놀아요", b.to_lowercase()), Value::Null)), json!(b));
        // 관리 페이지의 "모드팩" 분류
        let mut r = row(1, "2026-12-01T00:00:00Z", "본문", json!(a));
        r["category"] = json!("모드팩");
        assert_eq!(to_notice(&r).unwrap()["label"], "모드팩");
        assert_eq!(pc(&r), json!(a));
        // 칸이 깨졌으면 본문으로
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", &format!("{a}"), json!("ML1-AAAAA-BBBBB"))), json!(a));
        // 코드 없음·깨진 코드·모르는 글
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", "그냥 공지", Value::Null)), Value::Null);
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", "ML1-AAAAA-BBBBB-CCCCC", json!(5))), Value::Null);
        assert_eq!(pc(&row(1, "2026-12-01T00:00:00Z", "ML1-", json!("x".repeat(500)))), Value::Null);
    }

    #[test]
    fn body_with_several_codes_uses_first_valid_one() {
        let a = code("modrinth", "AANobbMI", "4F2KabcD");
        let b = code("ftb", "105", "12345");
        let body = format!("틀린 것 ML1-ZZZZZ-ZZZZZ 먼저, 그다음 {a} 그리고 {b}");
        assert_eq!(find_pack_code(&body), Some(a));
        assert_eq!(find_pack_code("ML1-"), None);
    }

    #[test]
    fn featured_pack_is_latest_notice_with_code() {
        let a = code("modrinth", "AANobbMI", "4F2KabcD");
        let b = code("curseforge", "1229700", "9272906");
        let list: Vec<Value> = vec![
            to_notice(&row(1, "2026-12-01T00:00:00Z", "", json!(a))).unwrap(),
            to_notice(&row(2, "2026-12-10T00:00:00Z", "코드 없음", Value::Null)).unwrap(),
            to_notice(&row(3, "2026-12-05T00:00:00Z", &b, Value::Null)).unwrap(),
        ];
        let f = featured_pack(&list);
        assert_eq!(f["code"], json!(b));
        assert_eq!(f["noticeId"], 3);
        assert_eq!(f["title"], "글3");
        assert_eq!(featured_pack(&[list[1].clone()]), Value::Null);
        assert_eq!(featured_pack(&[]), Value::Null);
    }

    #[test]
    fn cache_path_rechecks_pack_code() {
        let a = code("modrinth", "AANobbMI", "4F2KabcD");
        let n = to_notice(&row(1, "2026-12-01T00:00:00Z", "", json!(a))).unwrap();
        // 저장했다 읽어도 코드가 남는다
        assert_eq!(clean_cached(&n).unwrap()["packCode"], json!(a));
        // 캐시 파일이 고쳐져서 코드가 깨졌으면 버린다 (뒤의 글자 하나를 바꾼다)
        let mut bad = n.clone();
        bad["packCode"] = json!(a.replace("ML1-", "ML1-A"));
        assert_eq!(clean_cached(&bad).unwrap()["packCode"], Value::Null);
        bad["packCode"] = json!("<script>");
        assert_eq!(clean_cached(&bad).unwrap()["packCode"], Value::Null);
        // 캐시에서도 featured는 같은 검사를 거친다
        assert_eq!(featured_pack(&[bad]), Value::Null);
        assert_eq!(featured_pack(&[n])["code"], json!(a));
    }

    #[test]
    fn notice_url_has_pack_column_only_when_asked() {
        assert!(notice_url(true).contains(",link,pack_code&"));
        assert!(!notice_url(false).contains("pack_code"));
        assert_eq!(status_error(400), "공지 서버 응답 오류 (400)");
    }

    #[test]
    fn reencodes_png_to_small_jpeg() {
        let img = image::RgbImage::from_pixel(1000, 500, image::Rgb([200, 100, 50]));
        let mut png = std::io::Cursor::new(vec![]);
        image::DynamicImage::ImageRgb8(img).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let jpeg = reencode(&png.into_inner()).unwrap();
        assert!(is_jpeg(&jpeg));
        assert_eq!(image::load_from_memory(&jpeg).unwrap().width(), 640);
        assert!(reencode(b"not an image").is_err());
    }
}
