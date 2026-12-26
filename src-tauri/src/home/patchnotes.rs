// 패치노트 (기존 news/patchnotes.js): 모드팩과 런처 모두 "최신 릴리스에 붙은 changelog.json"을 읽는다.
// 인터넷에서 온 내용은 믿지 않는다: 주소·크기·모양을 검사하고, 글자는 HTML·마크다운·주소를 걷어 낸 글자만 남긴다.
use super::notices::plain_text;
use crate::core::version::{compare_versions, parse_version_text};
use crate::core::{http, jsonfile};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MODPACK_URL: &str = "https://github.com/a01035261742-collab/rpg-mod-core/releases/latest/download/changelog.json";
// 런처 패치노트는 "최신 릴리스"와 상관없는 고정 위치(update-manifest 릴리스)에서 먼저 읽는다. 시험판 릴리스의 기록도 보이게 하려는 것이다.
// 그다음 예비 서버(Supabase), 마지막으로 옛 위치(최신 릴리스에 붙은 파일, 옛 런처가 읽던 곳)를 시도한다.
const LAUNCHER_FIXED_URL: &str = "https://github.com/kindeo8989/mylauncher-releases/releases/download/update-manifest/changelog.json";
const LAUNCHER_LEGACY_URL: &str = "https://github.com/kindeo8989/mylauncher-releases/releases/latest/download/changelog.json";

fn launcher_urls() -> Vec<String> {
    vec![LAUNCHER_FIXED_URL.to_string(), format!("https://{}{}changelog.json", crate::update::SUPABASE_HOST, crate::update::SUPABASE_RELEASES_PATH), LAUNCHER_LEGACY_URL.to_string()]
}
const MAX_RESPONSE_CHARS: usize = 1_500_000;
const MAX_ENTRIES: usize = 100;
const MAX_NOTES: usize = 40;
const MAX_NOTE_CHARS: usize = 300;
const MAX_TITLE_CHARS: usize = 60;
const MEMORY: Duration = Duration::from_secs(5 * 60);

type NotesMemo = HashMap<String, (Instant, Vec<Value>, Option<i64>)>;
static MEMO: Mutex<Option<NotesMemo>> = Mutex::new(None);

// 한 주소에서 받은 결과
enum Fetched {
    Ok(Vec<Value>, Option<i64>),
    NotFound,
    Err(String),
}

async fn fetch_changelog(url: &str) -> Fetched {
    let r: Result<Fetched, String> = async {
        let client = http::client();
        let res = http::with_retry(
            &http::RETRY_SHORT,
            || async {
                tokio::time::timeout(Duration::from_secs(10), client.get(url).header("Accept", "application/json").send())
                    .await
                    .map_err(|_| "서버가 시간 안에 응답하지 않았어요.".to_string())?
                    .map_err(|_| "서버에 연결하지 못했어요. 인터넷 연결을 확인해 보세요.".to_string())
            },
            |r| match r {
                Ok(res) => http::is_transient_status(res.status().as_u16()),
                Err(e) => http::is_transient_error_text(e),
            },
        )
        .await?;
        if !crate::update::is_allowed_url(res.url()) {
            return Err("예상과 다른 곳으로 연결돼서 받지 않았어요.".into());
        }
        let s = res.status().as_u16();
        if s == 404 {
            return Ok(Fetched::NotFound);
        }
        if s == 403 || s == 429 {
            return Err("요청 한도를 넘었어요. 잠시 뒤에 다시 시도해요.".into());
        }
        if !res.status().is_success() {
            return Err(http::status_message("패치노트", s));
        }
        let published = res.headers().get("last-modified").and_then(|v| v.to_str().ok()).and_then(|t| chrono::DateTime::parse_from_rfc2822(t).ok()).map(|d| d.timestamp_millis());
        // 받으면서 크기를 센다 (다 받은 뒤에 재지 않는다)
        let text = http::read_text_limited(res, MAX_RESPONSE_CHARS).await.map_err(|e| match e {
            http::FetchError::TooLarge => "응답이 너무 커요.".to_string(),
            _ => "응답을 읽지 못했어요.".to_string(),
        })?;
        let v: Value = serde_json::from_str(&text).map_err(|_| "응답을 읽지 못했어요.".to_string())?;
        Ok(Fetched::Ok(parse_changelog(&v)?, published))
    }
    .await;
    r.unwrap_or_else(Fetched::Err)
}

fn clean_lines(v: &Value) -> Vec<String> {
    let lead = crate::re!(r"^[\s\-*•]+");
    v.as_array().into_iter().flatten().map(|l| l.as_str().map(|s| plain_text(&lead.replace(s, ""), MAX_NOTE_CHARS, false)).unwrap_or_default()).filter(|l| !l.is_empty()).take(MAX_NOTES).collect()
}

fn make_entry(version: String, date: String, title: &Value, lines: &Value) -> Value {
    let mut e = json!({ "version": version, "date": date, "notes": clean_lines(lines) });
    if let Some(t) = title.as_str() {
        let t = plain_text(&t.split_whitespace().collect::<Vec<_>>().join(" "), MAX_TITLE_CHARS, false);
        if !t.is_empty() {
            e["title"] = t.into();
        }
    }
    e
}

fn date_of(v: &Value) -> String {
    let re = crate::re!(r"^\d{4}-\d{2}-\d{2}$");
    v.as_str().map(|s| s.trim()).filter(|s| re.is_match(s)).unwrap_or("").to_string()
}

fn sort_entries(mut e: Vec<Value>) -> Vec<Value> {
    e.sort_by(|a, b| compare_versions(b["version"].as_str().unwrap_or(""), a["version"].as_str().unwrap_or("")));
    e.truncate(MAX_ENTRIES);
    e
}

// changelog.json: { versions: [{ version, date, title?, changes: [..] }] }
pub fn parse_changelog(v: &Value) -> Result<Vec<Value>, String> {
    let list = v["versions"].as_array().ok_or("패치노트의 모양이 올바르지 않아요.")?;
    Ok(sort_entries(list.iter().filter_map(|i| Some(make_entry(parse_version_text(i["version"].as_str()?)?, date_of(&i["date"]), &i["title"], &i["changes"]))).collect()))
}

fn read_cache(file: &Path) -> (Vec<Value>, Option<i64>) {
    let Some(v) = jsonfile::read_json_value(file) else { return (vec![], None) };
    let entries = v["entries"].as_array().into_iter().flatten().filter_map(|e| Some(make_entry(parse_version_text(e["version"].as_str()?)?, date_of(&e["date"]), &e["title"], &e["notes"]))).collect();
    (sort_entries(entries), v["publishedAt"].as_i64())
}

// 마크다운·HTML로 적힌 변경 내역을 한 줄씩의 글로 바꾼다 (제목 표시·목록 기호·태그·주소를 걷어 낸다).
pub fn notes_from_text(text: &str) -> Vec<String> {
    let t = crate::re!(r"(?i)<br\s*/?>|</p>|</li>|</h[1-6]>|</div>")
        .replace_all(
            text, "
",
        )
        .to_string();
    let lead = crate::re!(r"^[\s#>\-*•]+");
    let version_like = crate::re!(r"^[vV]?\d");
    // 마크다운의 글자 지우개(\[ \* \_ 등): 기호를 글자 그대로 쓰려고 붙인 \ 는 화면에 보이지 않아야 한다
    let md_escape = crate::re!(r"\\([\\`*_{}\[\]()#+\-.!|<>~])");
    // "자세한 건 [여기](주소)" 같은 링크 문장: 주소를 걷어 내면 "here."만 남아 가리키는 곳이 없어지므로 문장째 뺀다
    let here_link = crate::re!(r"(?i)[^.!?\n]*\[\s*(here|click here|this link|link)\s*\]\([^)]*\)[^.!?\n]*[.!?]?");
    let mut out = vec![];
    let mut section = String::new(); // 마크다운 제목(Added·Updated 등)을 뒤따르는 줄 앞에 붙인다
    for raw in t.lines() {
        let line = here_link.replace_all(raw, "");
        let line = line.trim();
        let body = md_escape.replace_all(&plain_text(&lead.replace(line, ""), MAX_NOTE_CHARS, false), "$1").to_string();
        if body.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            let low = body.to_lowercase();
            if low.contains("more information") {
                break; // FTB 변경 내역 끝의 안내·홍보 링크 부분
            }
            section = match low.as_str() {
                "added" | "new" | "additions" => "추가".into(),
                "updated" | "changed" | "changes" => "변경".into(),
                "removed" | "deleted" => "삭제".into(),
                "fixed" | "fixes" | "bugfixes" | "bug fixes" => "수정".into(),
                _ if version_like.is_match(&body) => String::new(), // 버전 번호 제목은 구분으로 쓰지 않는다
                _ => body,
            };
            continue;
        }
        out.push(if section.is_empty() { body } else { format!("{section} · {body}") });
        if out.len() >= MAX_NOTES {
            break;
        }
    }
    out
}

fn pack_entry(raw: &crate::packs::RawLog) -> Option<Value> {
    let version: String = raw.version.trim().chars().take(60).collect(); // 인스턴스에 적어 둔 버전 이름과 같은 모양으로 자른다
    if version.is_empty() {
        return None;
    }
    Some(json!({ "version": version, "date": date_of(&json!(raw.date)), "notes": notes_from_text(&raw.text), "mc": raw.mc }))
}

// 서버 모드로 관리하지 않는 인스턴스의 "모드팩" 탭: 그 모드팩을 받은 곳(Modrinth·CurseForge·FTB)의 변경 내역
async fn load_pack(inst: crate::game::instance::Instance, fresh: bool) -> Value {
    let Some(src) = inst.source.clone().filter(|s| s.provider != "file" && !s.project_id.is_empty()) else {
        let note = if inst.source.is_some() {
            "파일로 불러온 모드팩이라 변경 내역을 가져올 수 없어요."
        } else {
            "이 인스턴스는 모드팩으로 만든 것이 아니라서 변경 내역이 없어요."
        };
        return json!({ "ok": true, "entries": [], "publishedAt": null, "fromCache": false, "note": note });
    };
    let key = format!("pack:{}:{}:{}", src.provider, src.project_id, inst.mc_version);
    if !fresh {
        if let Some((at, e, _)) = MEMO.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
            if at.elapsed() < MEMORY {
                return json!({ "ok": true, "entries": e, "publishedAt": null, "fromCache": false });
            }
        }
    }
    match crate::packs::changelog_entries(&src.provider, &src.project_id, &inst.mc_version).await {
        Ok(list) => {
            let entries: Vec<Value> = list.iter().filter_map(pack_entry).take(MAX_ENTRIES).collect();
            MEMO.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, (Instant::now(), entries.clone(), None));
            json!({ "ok": true, "entries": entries, "publishedAt": null, "fromCache": false })
        }
        Err(e) => json!({ "ok": false, "error": e, "entries": [], "publishedAt": null, "fromCache": false }),
    }
}

// 결과: { ok, entries, publishedAt, fromCache, error? }. 오류를 던지지 않는다.
pub async fn load(kind: &str, id: Option<&str>, cache_dir: &Path, fresh: bool) -> Value {
    // server: 고른 인스턴스와 상관없이 RPG 서버 모드, pack: 그 인스턴스(id)의 모드팩
    if kind == "pack" {
        return match id.and_then(crate::game::instance::read) {
            Some(inst) => load_pack(inst, fresh).await,
            None => json!({ "ok": false, "error": "인스턴스를 찾지 못했어요.", "entries": [], "fromCache": false }),
        };
    }
    let server = kind == "server";
    let kind = if server { "mods" } else { kind };
    if kind != "mods" && kind != "launcher" {
        return json!({ "ok": false, "error": "알 수 없는 패치노트 종류예요.", "entries": [], "fromCache": false });
    }
    if kind == "mods" && !server && !crate::game::instance::is_managed_active() {
        return load_pack(crate::game::instance::active(), fresh).await;
    }
    if !fresh {
        if let Some((at, e, p)) = MEMO.lock().unwrap().get_or_insert_with(HashMap::new).get(kind) {
            if at.elapsed() < MEMORY {
                return json!({ "ok": true, "entries": e, "publishedAt": p, "fromCache": false });
            }
        }
    }
    let cache_file = cache_dir.join(format!("patchnotes-{kind}.json"));
    // 주소를 차례로 시도해서 처음 성공한 것을 쓴다. 404(아직 없음)는 다음 주소로 넘어간다.
    let urls: Vec<String> = if kind == "mods" { vec![MODPACK_URL.to_string()] } else { launcher_urls() };
    let (mut found, mut last_err) = (None, None);
    for url in &urls {
        match fetch_changelog(url).await {
            Fetched::Ok(entries, published) => {
                found = Some((entries, published));
                break;
            }
            Fetched::NotFound => {}
            Fetched::Err(e) => last_err = Some(e),
        }
    }
    let r: Result<(Vec<Value>, Option<i64>), String> = match (found, last_err) {
        (Some(ok), _) => Ok(ok),
        (None, Some(e)) => Err(e),
        (None, None) if kind == "mods" => Ok((vec![], None)),
        (None, None) => Err("런처 패치노트(changelog.json)가 아직 올라와 있지 않아요.".into()),
    };
    match r {
        Ok((entries, published)) => {
            MEMO.lock().unwrap().get_or_insert_with(HashMap::new).insert(kind.into(), (Instant::now(), entries.clone(), published));
            let _ = jsonfile::write_json(&cache_file, &json!({ "entries": entries, "publishedAt": published }), true);
            json!({ "ok": true, "entries": entries, "publishedAt": published, "fromCache": false })
        }
        Err(e) => {
            let (entries, published) = read_cache(&cache_file);
            json!({ "ok": false, "error": e, "fromCache": !entries.is_empty(), "entries": entries, "publishedAt": published })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 실제 GitHub의 고정 위치 패치노트를 앱의 읽기 규칙으로 받아 확인한다 (인터넷 필요): cargo test live_patchnotes -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_patchnotes_include_test_versions() {
        let Fetched::Ok(entries, _) = fetch_changelog(LAUNCHER_FIXED_URL).await else { panic!("고정 위치 패치노트를 받지 못했어요") };
        let versions: Vec<&str> = entries.iter().filter_map(|e| e["version"].as_str()).collect();
        println!("패치노트 {}개, 맨 위 {}", versions.len(), versions[0]);
        assert!(versions.contains(&"1.0.5") && versions.contains(&"1.0.10"), "시험판 기록이 있어야 해요");
    }

    #[test]
    fn launcher_changelog_sources_are_allowed_and_ordered() {
        let urls = launcher_urls();
        assert_eq!(urls.len(), 3);
        // 고정 위치가 먼저, 옛 위치(최신 릴리스)가 마지막
        assert!(urls[0].contains("/download/update-manifest/") && urls[2].contains("/latest/download/"));
        for u in &urls {
            assert!(crate::update::is_allowed_url(&url::Url::parse(u).unwrap()), "{u}");
        }
    }

    #[test]
    fn pack_changelog_text() {
        let md = "## 1.16.1\n\n### Added\n\n- FTB Worlds\n- [링크 글자](https://x.example/a) 포함\n\n### Updated\n\n- FerriteCore (`a.jar` -> `b.jar`)";
        let n = notes_from_text(md);
        assert_eq!(n[0], "추가 · FTB Worlds");
        assert!(n.iter().any(|l| l.contains("링크 글자") && !l.contains("https")));
        assert!(n.iter().any(|l| l.starts_with("변경 · FerriteCore")));
        // "[here](주소)" 링크 문장은 통째로 빠진다
        assert_eq!(notes_from_text("- Big update! You can read all the changelogs [here](https://x.example/a)."), vec!["Big update!".to_string()]);
        // 마크다운 글자 지우개(\[)는 보이지 않는다
        assert_eq!(notes_from_text(r"- \[Stability Update] fix \*stars\*"), vec!["[Stability Update] fix *stars*".to_string()]);
        assert!(!n.iter().any(|l| l.contains("Twitter")), "More Information 뒤는 버린다");
        let html = "<p>고침</p><ul><li>모드 <b>추가</b></li><li>설정 변경</li></ul><br/>끝";
        assert_eq!(notes_from_text(html), vec!["고침", "모드 추가", "설정 변경", "끝"]);
        assert!(notes_from_text("").is_empty());
        let e = pack_entry(&crate::packs::RawLog { version: "  ⚠️ 5.4.1 for 1.20.1 (CurseForge) ".into(), date: "2026-11-01".into(), text: "- a".into(), mc: vec!["1.20.1".into()] }).unwrap();
        assert_eq!(e["mc"], json!(["1.20.1"]));
        assert_eq!((e["date"].as_str(), e["notes"][0].as_str()), (Some("2026-11-01"), Some("a")));
        assert!(pack_entry(&crate::packs::RawLog { version: " ".into(), date: String::new(), text: String::new(), mc: vec![] }).is_none());
    }

    // 새 게임 버전용만 잔뜩 올라와도 내 게임 버전용이 빠지지 않는다
    #[test]
    fn logs_keep_my_game_version() {
        let list: Vec<(u8, &str)> = vec![(1, "26.3"), (2, "26.3"), (3, "26.3"), (4, "1.20.1"), (5, "1.21"), (6, ""), (7, "1.20.1")];
        let pick = |mc: &str| crate::packs::pick_logs(list.clone(), 2, mc, |v| Some(v.1.to_string()).filter(|m| !m.is_empty()).into_iter().collect()).iter().map(|v| v.0).collect::<Vec<_>>();
        assert_eq!(pick("1.20.1"), vec![1, 2, 4, 6]);
        assert_eq!(pick(""), vec![1, 2]);
    }

    #[test]
    fn changelog_parsing() {
        let v = json!({ "versions": [
            { "version": "v0.9.0", "date": "2026-10-01", "changes": ["- 고침", "<b>굵게</b>", ""] },
            { "version": "1.0.0", "date": "bad", "title": "  첫  정식 ", "changes": [] },
            { "version": "nope" }
        ]});
        let e = parse_changelog(&v).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0]["version"], "1.0.0");
        assert_eq!(e[0]["title"], "첫 정식");
        assert_eq!(e[0]["date"], "");
        assert_eq!(e[1]["notes"], json!(["고침", "굵게"]));
        assert!(parse_changelog(&json!({})).is_err());
    }
}
