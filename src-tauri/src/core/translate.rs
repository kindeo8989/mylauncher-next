// 번역: 소개·바뀐 점 글을 한국어로 바꾼다. 화면이 글 조각(문단·목록 한 줄)을 모아 보내면 조각마다 번역해서 돌려준다.
// 기본은 열쇠 없이 되는 구글 번역 무료 주소(공식이 아니라 막힐 수 있다). 설정에 DeepL 열쇠를 넣으면 DeepL을 쓴다.
// DeepL 열쇠는 윈도우 암호화(DPAPI)로 잠가 파일에 두고, 화면에는 "있다/없다"만 알려 준다. 열쇠는 로그에도 남기지 않는다.
use crate::core::{dpapi, http, paths};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

const MAX_TEXTS: usize = 600; // 한 번에 보낼 수 있는 조각 수
const MAX_TOTAL_CHARS: usize = 80_000; // 조각 글자 수 합계 한도
const MAX_ONE_CHARS: usize = 5_000; // 조각 하나의 한도 (넘으면 잘라 보낸다)
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_TRANSLATE_BYTES: usize = 4 * 1024 * 1024; // 번역 서버 답의 한도 (받으면서 센다)
const DEEPL_BATCH: usize = 40;
const GOOGLE_PARALLEL: usize = 3; // 묶음을 동시에 보낼 수

fn key_file() -> PathBuf {
    paths::user_data().join("translate").join("deepl.bin")
}

// DeepL 열쇠 모양: 영문·숫자·-·: 만, 8~100자 (무료 열쇠는 ":fx"로 끝난다)
pub fn key_ok(k: &str) -> bool {
    (8..=100).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ':')
}

fn load_key() -> Option<String> {
    let enc = std::fs::read(key_file()).ok()?;
    let s = String::from_utf8(dpapi::unprotect(&enc).ok()?).ok()?;
    key_ok(&s).then_some(s)
}

fn deepl_url(key: &str) -> &'static str {
    if key.ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    }
}

// 긴 조각은 글자 단위(바이트가 아니라)로 잘라 보낸다
fn clip(s: &str) -> String {
    s.chars().take(MAX_ONE_CHARS).collect()
}

// 구글 응답 [[["번역","원문",…],…],…]에서 번역 조각들을 이어 붙인다
pub fn google_text(v: &Value) -> Option<String> {
    let parts = v.get(0)?.as_array()?;
    let mut out = String::new();
    for p in parts {
        out.push_str(p.get(0)?.as_str().unwrap_or(""));
    }
    Some(out)
}

// 구글에 글 하나(여러 줄이어도 됨)를 보내 번역문을 받는다. 429·서버 오류면 쉬었다가 두 번까지 다시 시도한다.
async fn google_req(client: &reqwest::Client, q: &str) -> Result<String, String> {
    let mut wait = Duration::from_millis(1500);
    for attempt in 0..3 {
        let res = client
            .post("https://translate.googleapis.com/translate_a/single")
            .timeout(TIMEOUT)
            .form(&[("client", "gtx"), ("sl", "auto"), ("tl", "ko"), ("dt", "t"), ("q", q)])
            .send()
            .await
            .map_err(|e| if e.is_timeout() { "번역 서버가 답하지 않아요.".to_string() } else { "번역 서버에 연결하지 못했어요.".to_string() })?;
        let status = res.status().as_u16();
        if (status == 429 || status >= 500) && attempt < 2 {
            tokio::time::sleep(wait).await;
            wait *= 2;
            continue;
        }
        if status == 429 {
            return Err("번역을 너무 많이 해서 잠시 막혔어요. 조금 뒤에 다시 해 보세요.".into());
        }
        if !(200..300).contains(&status) {
            return Err(format!("번역 서버가 오류를 돌려줬어요 (HTTP {status})."));
        }
        let v: Value = http::read_json_limited(res, MAX_TRANSLATE_BYTES).await.map_err(|_| "번역 결과를 읽지 못했어요.".to_string())?;
        return google_text(&v).ok_or_else(|| "번역 결과 모양이 달라요.".to_string());
    }
    Err("번역 서버가 답하지 않아요.".into())
}

// 조각들을 한 요청에 담을 묶음으로 나눈다 (조각 수·글자 수 한도). 줄바꿈은 조각 사이 구분용이라 조각 안의 줄바꿈은 공백으로 바꾼다.
const BATCH_ITEMS: usize = 25;
const BATCH_CHARS: usize = 3_000;

pub fn plan_batches(texts: &[String]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    let mut cur: Vec<usize> = vec![];
    let mut chars = 0;
    for (i, t) in texts.iter().enumerate() {
        let n = t.chars().count() + 1;
        if !cur.is_empty() && (cur.len() >= BATCH_ITEMS || chars + n > BATCH_CHARS) {
            out.push(std::mem::take(&mut cur));
            chars = 0;
        }
        cur.push(i);
        chars += n;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// 묶음 하나를 번역한다. 번역문을 줄로 나눈 개수가 보낸 개수와 다르면 하나씩 다시 번역한다 (엉뚱한 조각에 붙는 일을 막는다).
async fn google_batch(client: &reqwest::Client, items: &[String]) -> Result<Vec<String>, String> {
    if items.len() > 1 {
        let q = items.iter().map(|t| one_line(t)).collect::<Vec<_>>().join("\n");
        let got = google_req(client, &q).await?;
        let lines: Vec<&str> = got.split('\n').collect();
        if lines.len() == items.len() {
            return Ok(lines.iter().map(|l| l.trim().to_string()).collect());
        }
    }
    let mut out = Vec::with_capacity(items.len());
    for t in items {
        out.push(google_req(client, &one_line(t)).await?);
    }
    Ok(out)
}

async fn google(texts: &[String]) -> Result<Vec<String>, String> {
    let client = http::client();
    // 같은 글은 한 번만 번역한다
    let mut uniq: Vec<String> = vec![];
    let mut at: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let slot: Vec<usize> = texts
        .iter()
        .map(|t| {
            *at.entry(t.as_str()).or_insert_with(|| {
                uniq.push(t.clone());
                uniq.len() - 1
            })
        })
        .collect();
    let batches = plan_batches(&uniq);
    let jobs: Vec<Vec<String>> = batches.iter().map(|ix| ix.iter().map(|&i| uniq[i].clone()).collect()).collect();
    let results: Vec<Result<Vec<String>, String>> = futures_util::stream::iter(jobs.into_iter().map(|items| {
        let c = client.clone();
        async move { google_batch(&c, &items).await }
    }))
    .buffered(GOOGLE_PARALLEL)
    .collect()
    .await;
    let mut done = vec![String::new(); uniq.len()];
    for (ix, r) in batches.iter().zip(results) {
        for (&i, t) in ix.iter().zip(r?) {
            done[i] = t;
        }
    }
    Ok(slot.into_iter().map(|i| done[i].clone()).collect())
}

async fn deepl(key: &str, texts: &[String]) -> Result<Vec<String>, String> {
    let client = http::client();
    let mut out = Vec::with_capacity(texts.len());
    for chunk in texts.chunks(DEEPL_BATCH) {
        let res = client
            .post(deepl_url(key))
            .timeout(TIMEOUT)
            .header("Authorization", format!("DeepL-Auth-Key {key}"))
            .json(&json!({ "text": chunk, "target_lang": "KO" }))
            .send()
            .await
            .map_err(|e| if e.is_timeout() { "DeepL이 답하지 않아요.".to_string() } else { "DeepL에 연결하지 못했어요.".to_string() })?;
        match res.status().as_u16() {
            200 => {}
            403 => return Err("DeepL 열쇠가 맞지 않아요. 설정에서 다시 확인해 주세요.".into()),
            456 => return Err("DeepL 이번 달 번역 한도를 다 썼어요.".into()),
            429 => return Err("DeepL 요청이 너무 많아요. 잠시 뒤에 다시 해 보세요.".into()),
            s => return Err(format!("DeepL이 오류를 돌려줬어요 (HTTP {s}).")),
        }
        let v: Value = http::read_json_limited(res, MAX_TRANSLATE_BYTES).await.map_err(|_| "DeepL 결과를 읽지 못했어요.".to_string())?;
        let list = v["translations"].as_array().ok_or("DeepL 결과 모양이 달라요.")?;
        if list.len() != chunk.len() {
            return Err("DeepL 결과 개수가 맞지 않아요.".into());
        }
        out.extend(list.iter().map(|t| t["text"].as_str().unwrap_or("").to_string()));
    }
    Ok(out)
}

#[derive(Serialize)]
pub struct Translated {
    pub texts: Vec<String>,
    pub engine: &'static str, // "deepl" | "google"
}

// 글 조각들을 한국어로. 돌려주는 개수와 순서는 보낸 것과 같다.
#[tauri::command]
pub async fn translate_texts(texts: Vec<String>) -> Result<Translated, String> {
    if texts.len() > MAX_TEXTS || texts.iter().map(|t| t.chars().count()).sum::<usize>() > MAX_TOTAL_CHARS {
        return Err("글이 너무 길어서 번역할 수 없어요.".into());
    }
    let texts: Vec<String> = texts.iter().map(|t| clip(t)).collect();
    let (out, engine) = match load_key() {
        Some(k) => (deepl(&k, &texts).await?, "deepl"),
        None => (google(&texts).await?, "google"),
    };
    Ok(Translated { texts: out, engine })
}

// 설정 칸에서 쓰는 DeepL 열쇠 상태 (열쇠 값은 화면에 보내지 않는다)
#[tauri::command]
pub fn translate_key_status() -> bool {
    load_key().is_some()
}

// 열쇠를 저장한다. 빈 글자면 지운다.
#[tauri::command]
pub fn translate_key_set(key: String) -> Result<bool, String> {
    let key = key.trim();
    if key.is_empty() {
        match std::fs::remove_file(key_file()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("열쇠를 지우지 못했어요: {e}")),
        }
        return Ok(false);
    }
    if !key_ok(key) {
        return Err("열쇠 모양이 맞지 않아요. DeepL 계정 페이지의 인증 키를 그대로 붙여 넣어 주세요.".into());
    }
    let enc = dpapi::protect(key.as_bytes()).map_err(|_| "이 PC에서는 암호화 저장을 쓸 수 없어 열쇠를 저장하지 않아요.".to_string())?;
    std::fs::create_dir_all(key_file().parent().unwrap()).map_err(|e| e.to_string())?;
    crate::core::jsonfile::write_atomic(&key_file(), &enc)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_shape() {
        assert!(key_ok("12345678-abcd-1234-abcd-1234567890ab:fx"));
        assert!(!key_ok("짧"));
        assert!(!key_ok("abc def ghi jkl"));
        assert!(!key_ok(&"a".repeat(101)));
    }

    #[test]
    fn deepl_free_or_pro() {
        assert!(deepl_url("abcdefgh:fx").contains("api-free"));
        assert!(!deepl_url("abcdefgh").contains("api-free"));
    }

    #[test]
    fn google_response_joins_segments() {
        let v: Value = serde_json::from_str(r#"[[["안녕 ","Hello ",null],["세상","world",null]],null,"en"]"#).unwrap();
        assert_eq!(google_text(&v).as_deref(), Some("안녕 세상"));
        assert!(google_text(&json!({})).is_none());
    }

    #[test]
    fn clip_counts_chars() {
        let s = "가".repeat(MAX_ONE_CHARS + 10);
        assert_eq!(clip(&s).chars().count(), MAX_ONE_CHARS);
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;

    #[test]
    fn batches_respect_limits_and_order() {
        let texts: Vec<String> = (0..60).map(|i| format!("text {i}")).collect();
        let b = plan_batches(&texts);
        assert!(b.iter().all(|x| x.len() <= BATCH_ITEMS));
        assert_eq!(b.concat(), (0..60).collect::<Vec<_>>());
        let long = vec!["a".repeat(2000), "b".repeat(2000), "c".to_string()];
        assert_eq!(plan_batches(&long), vec![vec![0], vec![1, 2]]);
        assert!(plan_batches(&[]).is_empty());
    }

    #[test]
    fn newlines_inside_a_text_become_spaces() {
        assert_eq!(one_line("a\n  b\tc"), "a b c");
    }
}

#[cfg(test)]
mod live {
    // 실제 구글 번역 주소 시험: cargo test live_translate -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_translate_batches_keep_order() {
        let texts: Vec<String> = (0..60).map(|i| format!("Attack speed is capped at {i} percent.")).chain(["Hello".to_string(), "Hello".to_string()]).collect();
        let t = std::time::Instant::now();
        let out = super::google(&texts).await.unwrap();
        println!("{}개 {:?}", out.len(), t.elapsed());
        assert_eq!(out.len(), texts.len());
        assert_eq!(out[0], out[0].trim());
        assert!(out[7].contains('7'), "{}", out[7]);
        assert_eq!(out[60], out[61]);
        println!("{} / {}", out[0], out[59]);
    }
}
