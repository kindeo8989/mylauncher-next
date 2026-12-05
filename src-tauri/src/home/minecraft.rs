// 마인크래프트 공식 소식·자바판 패치노트 (소식 화면의 "마인크래프트" 탭).
// 마인크래프트 런처가 쓰는 공개 목록(launchercontent.mojang.com)에서 읽는다. 주소는 여기 고정하고, 화면에는 글자·사진 주소만 보낸다.
// 인터넷에서 온 내용은 믿지 않는다: 주소·크기를 검사하고, 목록의 글자는 HTML을 걷어 낸다 (패치노트 본문 HTML은 화면의 richText가 허용한 태그만 그린다).
use super::notices::plain_text;
use crate::core::{http, jsonfile, paths};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HOST: &str = "launchercontent.mojang.com";
const NEWS_URL: &str = "https://launchercontent.mojang.com/v2/news.json";
const PATCHES_URL: &str = "https://launchercontent.mojang.com/v2/javaPatchNotes.json";
const MAX_LIST_BYTES: usize = 3_000_000;
const MAX_BODY_BYTES: usize = 3_000_000;
const MAX_BODY_CHARS: usize = 400_000;
const KEEP_NEWS: usize = 30;
const KEEP_SNAPSHOTS: usize = 40;
const MEMORY: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
struct State {
    at: Option<Instant>,
    list: Value,
    links: HashMap<String, String>, // 소식 id → 읽을거리 주소
    paths: HashMap<String, String>, // 패치노트 id → 본문 파일 경로
}
static STATE: Mutex<Option<State>> = Mutex::new(None);

fn cache_file() -> std::path::PathBuf {
    paths::user_data().join("minecraft-news.json")
}

// "/v2/images/x.png" 같은 사이트 안 경로만 사진으로 쓴다
fn image_url(v: &Value) -> Option<String> {
    let p = v["url"].as_str()?;
    crate::re!(r"^/[A-Za-z0-9_./-]{1,200}$").is_match(p).then(|| format!("https://{HOST}{p}")).filter(|_| !p.contains(".."))
}

fn date_of(v: &Value) -> String {
    v.as_str().and_then(|s| s.get(..10)).filter(|d| crate::re!(r"^\d{4}-\d{2}-\d{2}$").is_match(d)).unwrap_or("").to_string()
}

fn text_of(v: &Value, max: usize) -> String {
    plain_text(v.as_str().unwrap_or(""), max, false).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn safe_link(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    crate::packs::https_host_in(s, &["www.minecraft.net", "minecraft.net"]).then(|| s.to_string())
}

// 자바판과 관련 있는 소식만 (윈도우판·던전스 소식은 뺀다)
fn is_java(e: &Value) -> bool {
    e["newsType"].as_array().is_some_and(|t| t.iter().any(|x| x == "Java")) && e["category"].as_str() != Some("Minecraft Dungeons II")
}

fn parse_news(v: &Value) -> (Vec<Value>, HashMap<String, String>) {
    let mut links = HashMap::new();
    let mut out: Vec<Value> = v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| is_java(e))
        .filter_map(|e| {
            let id = e["id"].as_str().filter(|i| crate::re!(r"^[A-Za-z0-9]{6,80}$").is_match(i))?.to_string();
            let title = text_of(&e["title"], 120);
            if title.is_empty() {
                return None;
            }
            let link = safe_link(&e["readMoreLink"]);
            if let Some(l) = &link {
                links.insert(id.clone(), l.clone());
            }
            Some(json!({ "id": id, "title": title, "date": date_of(&e["date"]), "text": text_of(&e["text"], 240), "image": image_url(&e["newsPageImage"]), "link": link.is_some() }))
        })
        .collect();
    out.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    out.truncate(KEEP_NEWS);
    (out, links)
}

fn parse_patches(v: &Value) -> (Vec<Value>, HashMap<String, String>) {
    let mut paths = HashMap::new();
    let mut all: Vec<Value> = v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e["id"].as_str().filter(|i| crate::re!(r"^[A-Za-z0-9._-]{1,80}$").is_match(i))?.to_string();
            let path = e["contentPath"].as_str().filter(|p| crate::re!(r"^[A-Za-z0-9_./-]{1,120}\.json$").is_match(p) && !p.contains(".."))?;
            let kind = if e["type"] == "release" { "release" } else { "snapshot" };
            paths.insert(id.clone(), path.to_string());
            Some(json!({ "id": id, "title": text_of(&e["title"], 120), "version": text_of(&e["version"], 40), "type": kind, "date": date_of(&e["date"]), "text": text_of(&e["shortText"], 240), "image": image_url(&e["image"]) }))
        })
        .collect();
    all.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    let mut snaps = 0;
    all.retain(|p| {
        p["type"] == "release" || {
            snaps += 1;
            snaps <= KEEP_SNAPSHOTS
        }
    });
    (all, paths)
}

async fn fetch(url: &str) -> Result<Value, String> {
    let client = http::client();
    http::get_json_limited(&client, url, MAX_LIST_BYTES, Duration::from_secs(15)).await.map_err(|e| format!("{e}"))
}

#[tauri::command]
pub async fn mc_news(fresh: bool) -> Value {
    if !fresh {
        if let Some(s) = STATE.lock().unwrap().as_ref() {
            if s.at.is_some_and(|t| t.elapsed() < MEMORY) {
                return s.list.clone();
            }
        }
    }
    let (n, p) = tokio::join!(fetch(NEWS_URL), fetch(PATCHES_URL));
    match (n, p) {
        (Ok(n), Ok(p)) => {
            let (news, links) = parse_news(&n);
            let (patches, paths) = parse_patches(&p);
            let list = json!({ "ok": true, "news": news, "patches": patches });
            let _ = jsonfile::write_json(&cache_file(), &list, false);
            *STATE.lock().unwrap() = Some(State { at: Some(Instant::now()), list: list.clone(), links, paths });
            list
        }
        (n, p) => {
            let err = n.err().or(p.err()).unwrap_or_default();
            // 못 받았으면 저장해 둔 것을 보여 준다 (본문·링크는 다시 받아야 열린다)
            match jsonfile::read_json_value(&cache_file()) {
                Some(mut list) if list["news"].is_array() => {
                    list["ok"] = true.into();
                    list["fromCache"] = true.into();
                    list
                }
                _ => json!({ "ok": false, "error": err, "news": [], "patches": [] }),
            }
        }
    }
}

// 패치노트 본문 (HTML). 화면이 id만 보내고, 파일 경로는 받아 둔 목록에서 찾는다.
#[tauri::command]
pub async fn mc_patch_body(id: String) -> Value {
    let path = STATE.lock().unwrap().as_ref().and_then(|s| s.paths.get(&id).cloned());
    let Some(path) = path else { return json!({ "ok": false, "error": "목록을 새로 받은 뒤에 열 수 있어요." }) };
    match fetch_body(&path).await {
        Ok(body) => json!({ "ok": true, "body": body }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

async fn fetch_body(path: &str) -> Result<String, String> {
    let client = http::client();
    let url = format!("https://{HOST}/v2/{path}");
    let v = http::get_json_limited(&client, &url, MAX_BODY_BYTES, Duration::from_secs(20)).await.map_err(|e| format!("{e}"))?;
    let body = v["body"].as_str().ok_or("본문이 없어요.")?;
    Ok(body.chars().take(MAX_BODY_CHARS).collect())
}

#[tauri::command]
pub fn mc_open_link(app: tauri::AppHandle, id: String) -> String {
    let link = STATE.lock().unwrap().as_ref().and_then(|s| s.links.get(&id).cloned());
    let Some(link) = link else { return "열 수 있는 링크가 없어요.".into() };
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(link, None::<&str>).map(|_| String::new()).unwrap_or_else(|_| "링크를 열지 못했어요.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_keeps_java_and_checks_links() {
        let v = json!({ "entries": [
            { "id": "abc123456", "title": "<b>Realms</b>", "category": "Minecraft: Java Edition", "date": "2026-11-27", "text": "hi", "newsType": ["Java"], "readMoreLink": "https://www.minecraft.net/a", "newsPageImage": { "url": "/v2/images/a.png" } },
            { "id": "def123456", "title": "Win only", "date": "2026-11-20", "newsType": ["Bedrock"] },
            { "id": "ghi123456", "title": "Evil", "date": "2026-11-10", "newsType": ["Java"], "readMoreLink": "https://evil.example/a", "newsPageImage": { "url": "/../x.png" } },
        ] });
        let (list, links) = parse_news(&v);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["title"], "Realms");
        assert_eq!(list[0]["image"], "https://launchercontent.mojang.com/v2/images/a.png");
        assert_eq!(list[1]["link"], false);
        assert_eq!(list[1]["image"], Value::Null);
        assert!(links.contains_key("abc123456") && !links.contains_key("ghi123456"));
    }

    #[test]
    fn patches_keep_releases_and_limit_snapshots() {
        let mut entries = vec![json!({ "id": "r1", "title": "R", "version": "1", "type": "release", "date": "2020-01-01T00:00:00Z", "contentPath": "javaPatchNotes/r1.json" })];
        for i in 0..60 {
            entries.push(json!({ "id": format!("s{i}"), "title": "S", "version": "x", "type": "snapshot", "date": format!("2026-01-{:02}T00:00:00Z", i % 28 + 1), "contentPath": format!("javaPatchNotes/s{i}.json") }));
        }
        entries.push(json!({ "id": "bad", "type": "release", "contentPath": "../etc.json" }));
        let (list, paths) = parse_patches(&json!({ "entries": entries }));
        assert_eq!(list.len(), 1 + KEEP_SNAPSHOTS);
        assert!(paths.contains_key("r1") && !paths.contains_key("bad"));
    }
}
