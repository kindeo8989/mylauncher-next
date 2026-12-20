// 모드팩 상세 화면(인스턴스의 모드·리소스 팩·셰이더 팩 상세도 소개와 바뀐 점을 같이 쓴다): 소개 글·사진, 버전마다 바뀐 점, 들어 있는 모드 목록.
// 들어 있는 모드는 모드팩 파일을 통째로 받지 않고, zip의 목록 부분과 설명 파일 하나만 나눠 받아(Range) 읽는다.
// 소개와 바뀐 점은 만든 사람이 쓴 HTML·마크다운 그대로 보낸다. 화면(lib/richText.tsx)이 허용한 모양만 골라 그린다.
use super::{curseforge, ftb, https_host_in, modrinth, safe_api_id, MAX_API_BYTES};
use crate::core::http;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

const MAX_TEXT: usize = 400_000;
const MAX_GALLERY: usize = 40;
const TAIL: u64 = 65_557; // zip 끝 정보(EOCD)는 마지막 64KB 안에 있다
const MAX_DIRECTORY: u64 = 16 * 1024 * 1024;
const MAX_ENTRY: u64 = 16 * 1024 * 1024;
const MAX_ITEMS: usize = 3000;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn cut(v: &Value) -> String {
    v.as_str().unwrap_or("").chars().take(MAX_TEXT).collect()
}

// 대표 사진 주소는 정해진 서버만 (tauri.conf.json img-src·richText.tsx IMAGE_HOSTS 중 앞의 3곳)
const IMAGE_HOSTS: [&str; 3] = ["cdn.modrinth.com", "media.forgecdn.net", "cdn.feed-the-beast.com"];
fn image(v: &Value) -> Option<String> {
    v.as_str().filter(|u| https_host_in(u, &IMAGE_HOSTS)).map(String::from)
}

// ⋯ 메뉴의 [링크]: 이름과 주소. 열 수 있는 https 주소만 담는다 (처음 보는 사이트는 열 때 화면이 한 번 묻는다)
fn link_list(items: &[(&str, &Value)]) -> Vec<Value> {
    items.iter().filter_map(|(name, u)| u.as_str().filter(|u| super::web_link_trust(u).is_some()).map(|u| json!({ "name": name, "url": u }))).collect()
}

async fn modrinth_detail(id: &str) -> Result<Value, String> {
    let p = modrinth::get(&format!("{}/project/{id}", modrinth::API)).await?;
    let mut gallery: Vec<&Value> = p["gallery"].as_array().into_iter().flatten().collect();
    gallery.sort_by_key(|g| (g["featured"] != true, g["ordering"].as_i64().unwrap_or(0)));
    let shots: Vec<Value> = gallery
        .iter()
        .take(MAX_GALLERY)
        .filter_map(|g| {
            let small = image(&g["url"])?;
            Some(json!({ "url": image(&g["raw_url"]).unwrap_or_else(|| small.clone()), "thumb": small, "title": g["title"], "text": g["description"] }))
        })
        .collect();
    let slug = p["slug"].as_str().filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || "!@$()`.+,\"-_'".contains(c))).unwrap_or(id);
    let kind = p["project_type"].as_str().filter(|k| ["mod", "resourcepack", "shader"].contains(k)).unwrap_or("modpack");
    Ok(
        json!({ "body": cut(&p["body"]), "format": "md", "gallery": shots, "page": format!("https://modrinth.com/{kind}/{slug}"), "links": link_list(&[("위키", &p["wiki_url"]), ("이슈 알리기", &p["issues_url"]), ("소스 코드", &p["source_url"]), ("디스코드", &p["discord_url"])]), "created": p["published"], "updated": p["updated"], "tags": p["categories"], "follows": p["followers"], "mc": p["game_versions"], "loaders": p["loaders"] }),
    )
}

async fn curseforge_detail(id: &str) -> Result<Value, String> {
    let (pu, du) = (format!("{}/mods/{id}", curseforge::API), format!("{}/mods/{id}/description", curseforge::API));
    let (p, d) = tokio::join!(curseforge::request(&pu, None), curse_text(&du));
    let p = p?["data"].clone();
    let shots: Vec<Value> = p["screenshots"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_GALLERY)
        .filter_map(|g| {
            let url = image(&g["url"])?;
            Some(json!({ "thumb": image(&g["thumbnailUrl"]).unwrap_or_else(|| url.clone()), "url": url, "title": g["title"], "text": g["description"] }))
        })
        .collect();
    let tags: Vec<&str> = p["categories"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect();
    let page = p["links"]["websiteUrl"].as_str().filter(|u| https_host_in(u, &["www.curseforge.com"]));
    // 지원하는 마인크래프트 버전·로더: 최신 파일 목록(버전·로더·종류마다 하나)에서 모은다 (버전 칸의 고르기 칸에 있는 버전만 보이려고)
    let (mc, loaders) = curseforge::hit_versions(&p);
    let mc: Vec<String> = mc.into_iter().filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).collect();
    Ok(
        json!({ "body": d.unwrap_or_default(), "format": "html", "gallery": shots, "page": page, "links": link_list(&[("위키", &p["links"]["wikiUrl"]), ("이슈 알리기", &p["links"]["issuesUrl"]), ("소스 코드", &p["links"]["sourceUrl"])]), "created": p["dateCreated"], "updated": p["dateModified"], "tags": tags, "mc": mc, "loaders": loaders }),
    )
}

async fn curse_text(url: &str) -> Result<String, String> {
    Ok(cut(&curseforge::request(url, None).await?["data"]))
}

async fn ftb_detail(id: &str) -> Result<Value, String> {
    let p = ftb::get(&format!("{}/{id}", ftb::API)).await?;
    let art: Vec<&Value> = p["art"].as_array().into_iter().flatten().collect();
    let banner = art.iter().find(|a| a["type"] == "splash").and_then(|a| image(&a["url"]));
    let tags: Vec<&str> = p["tags"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect();
    let when = |v: &Value| v.as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.to_rfc3339());
    Ok(json!({ "body": cut(&p["description"]), "format": "md", "gallery": [], "banner": banner, "page": Value::Null, "created": when(&p["released"]), "updated": when(&p["updated"]), "tags": tags }))
}

// 소개 글 · 사진 · 만든 날 · 홈페이지
#[tauri::command]
pub async fn packs_detail(provider: String, project_id: String) -> Value {
    if !safe_api_id(&project_id) {
        return fail("모드팩을 다시 골라 주세요.");
    }
    let r = match provider.as_str() {
        "modrinth" => modrinth_detail(&project_id).await,
        "curseforge" => curseforge_detail(&project_id).await,
        "ftb" => ftb_detail(&project_id).await,
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(mut v) => {
            v["ok"] = true.into();
            v
        }
        Err(e) => fail(e),
    }
}

// 한 버전의 바뀐 점 (만든 사람이 쓴 글)
#[tauri::command]
pub async fn packs_changelog(provider: String, project_id: String, version_id: String) -> Value {
    if !safe_api_id(&project_id) || !safe_api_id(&version_id) {
        return fail("모드팩 버전을 다시 골라 주세요.");
    }
    let r: Result<(String, &str), String> = match provider.as_str() {
        "modrinth" => modrinth::get(&format!("{}/version/{version_id}", modrinth::API)).await.map(|v| (cut(&v["changelog"]), "md")),
        "curseforge" => curse_text(&format!("{}/mods/{project_id}/files/{version_id}/changelog", curseforge::API)).await.map(|t| (t, "html")),
        "ftb" => ftb::get(&format!("{}/{project_id}/{version_id}/changelog", ftb::API)).await.map(|v| (cut(&v["content"]), "md")),
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok((text, format)) => json!({ "ok": true, "text": text, "format": format }),
        Err(e) => fail(e),
    }
}

// ---- 인터넷에 있는 zip에서 목록과 파일 하나만 읽기 ----
async fn range(url: &str, hosts: &[&str], spec: &str, max: u64) -> Result<(Vec<u8>, u64), String> {
    let fut = async {
        let mut res = http::client().get(url).header("Range", format!("bytes={spec}")).send().await.map_err(|e| http::short_error(&e))?;
        // 다른 서버로 넘어갔어도 정해진 서버 안이어야 한다
        if !https_host_in(res.url().as_str(), hosts) {
            return Err("예상과 다른 곳으로 연결돼서 받지 않았어요.".to_string());
        }
        if res.status().as_u16() != 206 {
            return Err(format!("나눠 받기를 할 수 없는 파일이에요. (HTTP {})", res.status().as_u16()));
        }
        let total = res.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()).and_then(|t| t.parse::<u64>().ok()).ok_or("파일 크기를 알 수 없어요.")?;
        let mut out = vec![];
        while let Some(chunk) = res.chunk().await.map_err(|e| http::short_error(&e))? {
            if (out.len() + chunk.len()) as u64 > max {
                return Err("응답이 너무 커요.".into());
            }
            out.extend_from_slice(&chunk);
        }
        Ok((out, total))
    };
    match tokio::time::timeout(Duration::from_secs(40), fut).await {
        Ok(r) => r.map_err(|e| format!("모드팩 파일을 읽지 못했어요. ({e})")),
        Err(_) => Err("모드팩 파일을 읽지 못했어요. (시간 초과)".into()),
    }
}

// 실제 주소(다른 서버로 넘겨 주면 그곳)와 크기. CurseForge의 edge 서버는 나눠 받기를 넘겨 주지 못해서(404) 실제 주소를 먼저 알아낸다.
async fn locate(url: &str, hosts: &[&str]) -> Result<(String, u64), String> {
    let res = http::client().head(url).timeout(Duration::from_secs(20)).send().await.map_err(|e| format!("모드팩 파일을 찾지 못했어요. ({})", http::short_error(&e)))?;
    if !https_host_in(res.url().as_str(), hosts) {
        return Err("예상과 다른 곳으로 연결돼서 받지 않았어요.".into());
    }
    if !res.status().is_success() {
        return Err(format!("모드팩 파일을 찾지 못했어요. (HTTP {})", res.status().as_u16()));
    }
    let total = res.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).filter(|n| *n > 0).ok_or("모드팩 파일의 크기를 알 수 없어요.")?;
    Ok((res.url().to_string(), total))
}

fn u16_at(b: &[u8], i: usize) -> Option<u64> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u64)
}
fn u32_at(b: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64)
}

// zip 끝 정보: (목록 크기, 목록 시작 위치)
fn end_record(tail: &[u8]) -> Option<(u64, u64)> {
    let at = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (size, offset) = (u32_at(tail, at + 12)?, u32_at(tail, at + 16)?);
    (offset != 0xffff_ffff && size <= MAX_DIRECTORY).then_some((size, offset))
}

pub struct Entry {
    pub name: String,
    raw: Vec<u8>, // 목록에 적힌 그대로 (파일 하나를 꺼낼 때 쓴다)
    packed: u64,
    size: u64,
    offset: u64,
}

fn parse_directory(b: &[u8]) -> Vec<Entry> {
    let mut out = vec![];
    let mut i = 0;
    while b.get(i..i + 4) == Some(b"PK\x01\x02") {
        let (Some(packed), Some(size), Some(n), Some(m), Some(k), Some(offset)) = (u32_at(b, i + 20), u32_at(b, i + 24), u16_at(b, i + 28), u16_at(b, i + 30), u16_at(b, i + 32), u32_at(b, i + 42))
        else {
            break;
        };
        let len = 46 + (n + m + k) as usize;
        let (Some(name), Some(raw)) = (b.get(i + 46..i + 46 + n as usize), b.get(i..i + len)) else { break };
        out.push(Entry { name: String::from_utf8_lossy(name).replace('\\', "/"), raw: raw.to_vec(), packed, size, offset });
        i += len;
        if out.len() >= 100_000 {
            break;
        }
    }
    out
}

// 파일 하나짜리 zip을 메모리에 다시 만들어 푼다 (압축 푸는 일은 zip 라이브러리에 맡긴다)
fn unpack(mut local: Vec<u8>, e: &Entry) -> Option<Vec<u8>> {
    let header = 30 + (u16_at(&local, 26)? + u16_at(&local, 28)?) as usize;
    local.truncate(header + e.packed as usize);
    let at = local.len() as u32;
    let mut raw = e.raw.clone();
    raw[42..46].copy_from_slice(&0u32.to_le_bytes());
    let raw_len = raw.len() as u32;
    local.extend(raw);
    local.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    local.extend(raw_len.to_le_bytes());
    local.extend(at.to_le_bytes());
    local.extend([0, 0]);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(local)).ok()?;
    let mut out = vec![];
    zip.by_index(0).ok()?.take(MAX_ENTRY).read_to_end(&mut out).ok()?;
    Some(out)
}

// 설명 파일(json) 하나와 zip 안의 파일 이름들
async fn remote_json(url: &str, hosts: &[&str], wanted: &str) -> Result<(Value, Vec<String>), String> {
    // 끝에서부터 받기(-N)를 모르는 서버가 있어 크기를 먼저 알아낸 뒤 위치로 받는다
    let (url, total) = locate(url, hosts).await?;
    let url = url.as_str();
    let (tail, _) = range(url, hosts, &format!("{}-{}", total.saturating_sub(TAIL), total - 1), TAIL + 1024).await?;
    let (size, offset) = end_record(&tail).ok_or("모드팩 파일의 목록을 읽지 못했어요.")?;
    let tail_start = total - tail.len() as u64;
    let dir = if offset >= tail_start {
        let from = (offset - tail_start) as usize;
        tail.get(from..from + size as usize).map(|s| s.to_vec()).ok_or("모드팩 파일의 목록을 읽지 못했어요.")?
    } else {
        range(url, hosts, &format!("{offset}-{}", offset + size - 1), MAX_DIRECTORY).await?.0
    };
    let entries = parse_directory(&dir);
    let e = entries.iter().find(|e| e.name == wanted).ok_or("모드팩 설명 파일이 없어요.")?;
    if e.packed > MAX_ENTRY || e.size > MAX_ENTRY {
        return Err("모드팩 설명 파일이 너무 커요.".into());
    }
    // 파일 앞머리의 덧붙은 정보 길이는 목록과 다를 수 있어 넉넉히 받는다
    let last = (e.offset + 30 + e.raw.len() as u64 + e.packed + 2048).min(total) - 1;
    let (local, _) = range(url, hosts, &format!("{}-{last}", e.offset), MAX_ENTRY + 300_000).await?;
    let text = unpack(local, e).ok_or("모드팩 설명 파일을 풀지 못했어요.")?;
    let v = serde_json::from_slice(&text).map_err(|e| format!("모드팩 설명 파일을 읽지 못했어요. ({e})"))?;
    Ok((v, entries.into_iter().map(|e| e.name).collect()))
}

// 넣을 폴더로 종류를 나눈다
fn kind_of(path: &str) -> Option<&'static str> {
    let p = path.trim_start_matches("./");
    let file = p.rsplit('/').next().unwrap_or("");
    if file.is_empty() {
        return None;
    }
    match p.split('/').next().unwrap_or("") {
        "mods" => file.to_lowercase().trim_end_matches(".disabled").ends_with(".jar").then_some("mods"),
        "resourcepacks" => file.to_lowercase().ends_with(".zip").then_some("resourcepacks"),
        "shaderpacks" => file.to_lowercase().ends_with(".zip").then_some("shaderpacks"),
        "datapacks" => file.to_lowercase().ends_with(".zip").then_some("datapacks"),
        _ => None,
    }
}

fn item(kind: &str, file: &str) -> Value {
    json!({ "kind": kind, "file": file, "name": Value::Null, "author": Value::Null, "icon": Value::Null, "text": Value::Null, "url": Value::Null })
}

// zip 안(overrides)에 직접 든 모드·팩
fn bundled(names: &[String], prefixes: &[String]) -> Vec<Value> {
    names
        .iter()
        .filter_map(|n| {
            let rel = prefixes.iter().find_map(|p| n.strip_prefix(p.as_str()))?;
            let kind = kind_of(rel)?;
            let mut v = item(kind, rel.rsplit('/').next().unwrap_or(rel));
            v["bundled"] = true.into();
            Some(v)
        })
        .collect()
}

async fn modrinth_contents(version_id: &str) -> Result<Vec<Value>, String> {
    let a = modrinth::archive(version_id, std::path::Path::new("")).await?;
    let (index, names) = remote_json(&a.file.url, &["cdn.modrinth.com"], "modrinth.index.json").await?;
    let files: Vec<&Value> = index["files"].as_array().into_iter().flatten().take(MAX_ITEMS).collect();
    // 받는 주소(cdn.modrinth.com/data/<번호>/versions/…)에서 모드 번호를 안다
    let project =
        |f: &Value| f["downloads"][0].as_str().and_then(|u| u.strip_prefix("https://cdn.modrinth.com/data/")).and_then(|r| r.split('/').next()).filter(|id| safe_api_id(id)).map(String::from);
    let mut ids: Vec<String> = files.iter().filter_map(|f| project(f)).collect();
    ids.sort();
    ids.dedup();
    let chunks = ids.chunks(100).map(|c| {
        let url = url::Url::parse_with_params(&format!("{}/projects", modrinth::API), &[("ids", json!(c).to_string())]);
        async move {
            match url {
                Ok(u) => modrinth::get(u.as_str()).await.unwrap_or(Value::Null),
                Err(_) => Value::Null,
            }
        }
    });
    let found: Vec<Value> = futures_util::future::join_all(chunks).await;
    let info: HashMap<&str, &Value> = found.iter().flat_map(|v| v.as_array().into_iter().flatten()).filter_map(|p| Some((p["id"].as_str()?, p))).collect();
    let mut out: Vec<Value> = files
        .iter()
        .filter_map(|f| {
            let path = f["path"].as_str()?;
            let mut v = item(kind_of(path)?, path.rsplit('/').next().unwrap_or(path));
            if let Some(p) = project(f).and_then(|id| info.get(id.as_str()).copied()) {
                v["name"] = p["title"].clone();
                v["text"] = p["description"].clone();
                v["icon"] = image(&p["icon_url"]).into();
                v["url"] = p["slug"].as_str().map(|s| format!("https://modrinth.com/mod/{s}")).into();
            }
            Some(v)
        })
        .collect();
    out.extend(bundled(&names, &["overrides/".into(), "client-overrides/".into()]));
    Ok(out)
}

// CurseForge 모드 번호·파일 번호 → 이름·만든 사람·그림·파일 이름
async fn curse_items(wanted: &[(u64, u64)]) -> Result<Vec<Value>, String> {
    if wanted.is_empty() {
        return Ok(vec![]);
    }
    let (file_ids, mod_ids): (Vec<u64>, Vec<u64>) = wanted.iter().map(|w| (w.1, w.0)).unzip();
    let (fb, mb) = (json!({ "fileIds": file_ids }), json!({ "modIds": mod_ids, "filterPcOnly": true }));
    let (fu, mu) = (format!("{}/mods/files", curseforge::API), format!("{}/mods", curseforge::API));
    let (files, mods) = tokio::join!(curseforge::request(&fu, Some(&fb)), curseforge::request(&mu, Some(&mb)));
    let (files, mods) = (files?, mods?);
    let info: HashMap<u64, &Value> = mods["data"].as_array().into_iter().flatten().filter_map(|x| Some((x["id"].as_u64()?, x))).collect();
    let by_id: HashMap<u64, &Value> = files["data"].as_array().into_iter().flatten().filter_map(|f| Some((f["id"].as_u64()?, f))).collect();
    Ok(wanted
        .iter()
        .map(|(m, f)| {
            let p = info.get(m).copied().unwrap_or(&Value::Null);
            let kind = match p["classId"].as_u64() {
                Some(12) => "resourcepacks",
                Some(6552) => "shaderpacks",
                Some(6945) => "datapacks",
                Some(17) => "worlds",
                _ => "mods",
            };
            let mut v = item(kind, by_id.get(f).and_then(|x| x["fileName"].as_str()).unwrap_or(""));
            v["name"] = p["name"].clone();
            v["text"] = p["summary"].clone();
            v["author"] = p["authors"][0]["name"].clone();
            v["icon"] = image(&curseforge::logo_url(&p["logo"])).into();
            v["url"] = p["links"]["websiteUrl"].as_str().filter(|u| https_host_in(u, &["www.curseforge.com"])).into();
            v
        })
        .collect())
}

async fn curseforge_contents(project_id: &str, version_id: &str) -> Result<Vec<Value>, String> {
    let a = curseforge::archive(project_id, version_id, std::path::Path::new("")).await?;
    let (m, names) = remote_json(&a.file.url, &curseforge::DOWNLOAD_HOSTS, "manifest.json").await?;
    let wanted: Vec<(u64, u64)> = m["files"].as_array().into_iter().flatten().take(MAX_ITEMS).filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?))).collect();
    let mut out = curse_items(&wanted).await?;
    let overrides = m["overrides"].as_str().unwrap_or("overrides");
    out.extend(bundled(&names, &[format!("{overrides}/")]));
    Ok(out)
}

async fn ftb_contents(project_id: &str, version_id: &str) -> Result<Vec<Value>, String> {
    let v = ftb::get(&format!("{}/{project_id}/{version_id}", ftb::API)).await?;
    let mut out = vec![];
    let mut curse: Vec<(u64, u64)> = vec![];
    for f in v["files"].as_array().into_iter().flatten().filter(|f| f["serveronly"] != true).take(MAX_ITEMS) {
        let dir = f["path"].as_str().unwrap_or("").trim_start_matches("./").trim_matches('/');
        let file = f["name"].as_str().unwrap_or("");
        let Some(kind) = kind_of(&format!("{dir}/{file}")) else { continue };
        match (f["curseforge"]["project"].as_u64(), f["curseforge"]["file"].as_u64()) {
            (Some(p), Some(id)) if curseforge::key().is_some() => curse.push((p, id)),
            _ => out.push(item(kind, file)),
        }
    }
    out.extend(curse_items(&curse).await.unwrap_or_default());
    Ok(out)
}

// 이 버전에 들어 있는 모드·리소스 팩·셰이더 팩 (이름순). 모드팩 파일을 통째로 받지 않는다.
#[tauri::command]
pub async fn packs_contents(provider: String, project_id: String, version_id: String) -> Value {
    if !safe_api_id(&project_id) || !safe_api_id(&version_id) {
        return fail("모드팩 버전을 다시 골라 주세요.");
    }
    let r = match provider.as_str() {
        "modrinth" => modrinth_contents(&version_id).await,
        "curseforge" => curseforge_contents(&project_id, &version_id).await,
        "ftb" => ftb_contents(&project_id, &version_id).await,
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(mut list) => {
            list.sort_by_cached_key(|v| v["name"].as_str().or(v["file"].as_str()).unwrap_or("").to_lowercase());
            json!({ "ok": true, "items": list })
        }
        Err(e) => fail(e),
    }
}

// 응답이 너무 크지 않은지 확인하는 상한은 다른 모드팩 요청과 같다
const _: () = assert!(MAX_API_BYTES > MAX_TEXT);

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_one_entry_from_zip_parts() {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        for (n, t) in [("overrides/mods/a.jar", "jar"), ("manifest.json", "{\"a\":1}"), ("overrides/config/b.txt", "cfg"), ("overrides/shaderpacks/s.zip", "z")] {
            w.start_file(n, o).unwrap();
            w.write_all(t.as_bytes()).unwrap();
        }
        let b = w.finish().unwrap().into_inner();
        let (size, offset) = end_record(&b).unwrap();
        let dir = parse_directory(&b[offset as usize..(offset + size) as usize]);
        assert_eq!(dir.len(), 4);
        let e = dir.iter().find(|e| e.name == "manifest.json").unwrap();
        let end = (e.offset as usize + 30 + e.raw.len() + e.packed as usize + 2048).min(b.len());
        assert_eq!(unpack(b[e.offset as usize..end].to_vec(), e).unwrap(), b"{\"a\":1}");
        let names: Vec<String> = dir.into_iter().map(|e| e.name).collect();
        let kinds: Vec<String> = bundled(&names, &["overrides/".into()]).iter().map(|v| v["kind"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, ["mods", "shaderpacks"]);
        assert!(end_record(b"not a zip").is_none());
    }

    #[test]
    fn kinds_and_images_are_checked() {
        assert_eq!(kind_of("mods/a.jar"), Some("mods"));
        assert_eq!(kind_of("mods/readme.txt"), None);
        assert_eq!(kind_of("config/a.json"), None);
        assert!(image(&json!("https://media.forgecdn.net/a.png")).is_some());
        assert!(image(&json!("https://evil.example/a.png")).is_none());
        assert!(image(&json!("http://media.forgecdn.net/a.png")).is_none());
    }

    // 실제 서버 확인: 상세에 지원하는 마인크래프트 버전이 온다 (버전 칸의 고르기 칸). cargo test live_detail_mc -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_detail_mc() {
        for (p, id) in [("modrinth", "AANobbMI"), ("curseforge", "394468"), ("curseforge", "466901")] {
            let d = packs_detail(p.into(), id.into()).await;
            let mc: Vec<&str> = d["mc"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
            println!("{p} {id}: ok={} mc {} {:?}… loaders {} {}", d["ok"], mc.len(), &mc[..mc.len().min(6)], d["loaders"], d["error"].as_str().unwrap_or(""));
            if d["ok"] == true {
                assert!(!mc.is_empty(), "{p} {id}");
            }
        }
    }

    // 실제 서버 확인 (인터넷 필요): cargo test live_pack_detail -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_pack_detail() {
        let d = packs_detail("modrinth".into(), "1KVo5zza".into()).await;
        println!("{} body {} gallery {}", d["ok"], d["body"].as_str().unwrap_or("").len(), d["gallery"].as_array().map(|g| g.len()).unwrap_or(0));
        assert_eq!(d["ok"], true);
        let vs = modrinth::versions("1KVo5zza").await.unwrap();
        let v = vs.iter().find(|v| v["type"] == "release").unwrap()["id"].as_str().unwrap().to_string();
        let c = packs_contents("modrinth".into(), "1KVo5zza".into(), v.clone()).await;
        println!("{} items {}", c["error"], c["items"].as_array().map(|g| g.len()).unwrap_or(0));
        assert!(c["items"].as_array().unwrap().len() > 10);
        let l = packs_changelog("modrinth".into(), "1KVo5zza".into(), v).await;
        assert_eq!(l["ok"], true);
        let fv = ftb::versions("100").await.unwrap()[0]["id"].as_str().unwrap().to_string();
        let f = packs_contents("ftb".into(), "100".into(), fv).await;
        println!("ftb {} items {}", f["error"], f["items"].as_array().map(|g| g.len()).unwrap_or(0));
        assert!(f["items"].as_array().unwrap().len() > 10);
        assert_eq!(packs_detail("ftb".into(), "100".into()).await["ok"], true);
        if curseforge::key().is_some() {
            let d = packs_detail("curseforge".into(), "285109".into()).await;
            println!("cf {} body {}", d["error"], d["body"].as_str().unwrap_or("").len());
            let vs = curseforge::versions("285109").await.unwrap();
            let id = vs[0]["id"].as_str().unwrap().to_string();
            let c = packs_contents("curseforge".into(), "285109".into(), id.clone()).await;
            println!("cf {} items {}", c["error"], c["items"].as_array().map(|g| g.len()).unwrap_or(0));
            assert_eq!(packs_changelog("curseforge".into(), "285109".into(), id).await["ok"], true);
        }
    }
}
