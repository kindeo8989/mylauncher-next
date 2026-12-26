// CurseForge: 모드팩 검색·파일 목록·모드팩 zip(manifest.json) 읽기. API 열쇠가 필요하다.
// 열쇠는 빌드할 때 환경 변수 CURSEFORGE_API_KEY로 넣거나, 데이터 폴더의 curseforge-api-key.txt에 적어 둔다. 로그에는 찍지 않는다.
// 만든 사람이 외부 받기를 막아 둔 파일(downloadUrl 없음)은 Modrinth → GitHub → 내 PC·CDN(blocked.rs) 순서로 찾고, 안 되면 "직접 받을 파일"로 알려 준다.
use super::{https_host_in, is_sha1, safe_rel, Archive, PackFile, Plan, MAX_API_BYTES};
use crate::core::{http, paths};
use crate::game::download::DlFile;
use crate::game::instance::{safe_version, PackSource};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

pub const API: &str = "https://api.curseforge.com/v1";
pub const KEY_FILE: &str = "curseforge-api-key.txt";
const GITHUB_PARALLEL: usize = 4; // GitHub 조회를 동시에 하는 수
const MAX_GITHUB_TRIES: usize = 20; // GitHub 조회는 로그인 없이 시간당 60번까지라 한 번에 적게
const GAME_MINECRAFT: &str = "432";
const CLASS_MODPACK: &str = "4471";
pub const DOWNLOAD_HOSTS: [&str; 2] = ["edge.forgecdn.net", "mediafilez.forgecdn.net"];
const NO_KEY: &str = "지금은 CurseForge를 쓸 수 없어요. 새 런처를 받거나 런처를 준 사람에게 알려 주세요.";

fn clean_key(k: &str) -> Option<String> {
    let k = k.trim().trim_start_matches('\u{feff}').trim();
    (k.len() >= 20 && k.len() <= 200 && k.chars().all(|c| c.is_ascii_graphic())).then(|| k.to_string())
}

pub fn key() -> Option<String> {
    option_env!("CURSEFORGE_API_KEY").and_then(clean_key).or_else(|| std::fs::read_to_string(paths::user_data().join(KEY_FILE)).ok().and_then(|t| clean_key(&t)))
}

pub async fn request(url: &str, body: Option<&Value>) -> Result<Value, String> {
    let key = key().ok_or(NO_KEY)?;
    let fut = async {
        let client = http::client();
        let req = match body {
            Some(b) => client.post(url).json(b),
            None => client.get(url),
        };
        let res = req.header("x-api-key", key).header("Accept", "application/json").send().await.map_err(|e| http::short_error(&e))?;
        let status = res.status().as_u16();
        if status == 403 {
            return Err("CurseForge API 열쇠가 맞지 않아요. (403)".to_string());
        }
        if !res.status().is_success() {
            return Err(format!("HTTP {status}"));
        }
        let bytes = http::read_limited(res, MAX_API_BYTES).await.map_err(|e| e.to_string())?;
        serde_json::from_slice::<Value>(&bytes).map_err(|e| format!("JSON 오류: {e}"))
    };
    match tokio::time::timeout(Duration::from_secs(25), fut).await {
        Ok(r) => r.map_err(|e| format!("CurseForge에서 받지 못했어요. ({e})")),
        Err(_) => Err("CurseForge가 응답하지 않았어요. (시간 초과)".into()),
    }
}

// 화면의 정렬 이름 → CurseForge sortField (1 추천, 2 인기, 3 업데이트, 6 받은 수, 11 출시일). 비어 있으면 예전처럼 인기순.
fn sort_field(sort: &str) -> &'static str {
    match sort {
        "relevance" => "1",
        "downloads" => "6",
        "newest" => "11",
        "updated" => "3",
        "name" => "4",
        "author" => "5",
        "category" => "7",
        "gameversion" => "8",
        _ => "2",
    }
}

// 이름·만든 사람은 가나다·ABC 순(오름차순), 나머지는 큰 것부터
fn sort_order(sort: &str) -> &'static str {
    if matches!(sort, "name" | "author") {
        "asc"
    } else {
        "desc"
    }
}

fn loader_type(loader: &str) -> Option<&'static str> {
    match loader {
        "forge" => Some("1"),
        "fabric" => Some("4"),
        "quilt" => Some("5"),
        "neoforge" => Some("6"),
        _ => None,
    }
}

// 로고 주소: 작은 그림이 비어 있으면 큰 그림을 쓴다 (둘 다 없으면 null)
pub fn logo_url(logo: &Value) -> Value {
    ["thumbnailUrl", "url"].iter().find_map(|k| logo[*k].as_str().filter(|u| !u.trim().is_empty())).map_or(Value::Null, |u| json!(u))
}

// CurseForge가 카드에 붙이는 표시 (featuredProjectTag: 1 광고, 2 숨은 명작, 3 인기, 0·없음은 표시 없음)
fn mark(h: &Value) -> Option<&'static str> {
    match h["featuredProjectTag"].as_u64() {
        Some(1) => Some("sponsored"),
        Some(2) => Some("gem"),
        Some(3) => Some("popular"),
        _ => None,
    }
}

pub async fn search(query: &str, offset: u32, f: &super::Filters) -> Result<Value, String> {
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", GAME_MINECRAFT.into()),
        ("classId", CLASS_MODPACK.into()),
        ("searchFilter", query.into()),
        ("sortField", sort_field(&f.sort).into()),
        ("sortOrder", sort_order(&f.sort).into()),
        ("pageSize", "20".into()),
        ("index", offset.to_string()),
    ];
    if !f.mc.is_empty() {
        params.push(("gameVersion", f.mc.clone()));
    }
    if let Some(t) = loader_type(&f.loader) {
        params.push(("modLoaderType", t.into()));
    }
    // CurseForge는 분류를 하나만 쓴다 (숫자 id)
    if let Some(c) = f.categories.iter().find(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_digit())) {
        params.push(("categoryId", c.clone()));
    }
    let url = url::Url::parse_with_params(&format!("{API}/mods/search"), &params).map_err(|e| e.to_string())?;
    let v = request(url.as_str(), None).await?;
    let hits: Vec<Value> = v["data"].as_array().into_iter().flatten().map(hit_json).collect();
    Ok(json!({ "hits": hits, "total": v["pagination"]["totalCount"] }))
}

// 검색 결과 한 줄 (찾기 목록·제작자 페이지가 같이 쓴다). authorId는 제작자 페이지로 가는 데 쓴다
fn hit_json(h: &Value) -> Value {
    let (mc, loaders) = hit_versions(h);
    let tags: Vec<&str> = h["categories"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect();
    json!({ "id": h["id"].as_u64().map(|i| i.to_string()), "title": h["name"], "description": h["summary"], "icon": logo_url(&h["logo"]), "downloads": h["downloadCount"], "author": h["authors"][0]["name"], "authorId": h["authors"][0]["id"].as_u64().map(|i| i.to_string()), "kind": kind_of_class(h["classId"].as_u64()), "updated": h["dateModified"], "mc": mc, "loaders": loaders, "tags": tags, "mark": mark(h) })
}

// classId → 화면의 종류 이름 (모르는 종류는 None)
fn kind_of_class(class: Option<u64>) -> Option<&'static str> {
    match class? {
        4471 => Some("modpacks"),
        6 => Some("mods"),
        5 => Some("plugins"),
        12 => Some("resourcepacks"),
        6552 => Some("shaderpacks"),
        6945 => Some("datapacks"),
        17 => Some("worlds"),
        _ => None,
    }
}

// 제작자 사진 주소로 받아도 되는 서버 (CurseForge 제작자 사진은 트위치·디스코드 등에서 온다)
const AVATAR_HOSTS: [&str; 6] = ["static-cdn.jtvnw.net", "media.forgecdn.net", "cdn.discordapp.com", "avatars.githubusercontent.com", "www.gravatar.com", "cdn.modrinth.com"];

// 제작자 사진을 받아 data: 주소로 (화면의 img-src를 넓히지 않으려고). 정해진 서버의 작은 그림(png·jpg·webp·gif)만, 못 받으면 None
async fn avatar_data(url: &str) -> Option<String> {
    if !https_host_in(url, &AVATAR_HOSTS) {
        return None;
    }
    let bytes = http::get_limited(&http::client_no_redirect(), url, 300_000, Duration::from_secs(10), &[]).await.ok()?;
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        return None;
    };
    use base64::Engine;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// 이 제작자(숫자 id)의 모든 종류(모드팩·모드·…) 목록. 많이 받은 순. 50개씩 최대 2번(100개)까지 한 번에 모아 준다.
// 사진은 API가 주는 avatarUrl (가입일·팔로워 수는 안 준다)
pub async fn by_author(author_id: &str) -> Result<Value, String> {
    let mut hits: Vec<Value> = vec![];
    let mut avatar: Option<String> = None;
    for page in 0..2u32 {
        let params: Vec<(&str, String)> = vec![
            ("gameId", GAME_MINECRAFT.into()),
            ("authorId", author_id.into()),
            ("sortField", "6".into()),
            ("sortOrder", "desc".into()),
            ("pageSize", "50".into()),
            ("index", (page * 50).to_string()),
        ];
        let url = url::Url::parse_with_params(&format!("{API}/mods/search"), &params).map_err(|e| e.to_string())?;
        let v = request(url.as_str(), None).await?;
        if avatar.is_none() {
            avatar = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|h| h["authors"].as_array().into_iter().flatten())
                .find(|a| a["id"].as_u64().map(|i| i.to_string()).as_deref() == Some(author_id))
                .and_then(|a| a["avatarUrl"].as_str().map(String::from));
        }
        let got: Vec<Value> = v["data"].as_array().into_iter().flatten().filter(|h| kind_of_class(h["classId"].as_u64()).is_some()).map(hit_json).collect();
        let more = v["pagination"]["totalCount"].as_u64().unwrap_or(0) > (page as u64 + 1) * 50;
        hits.extend(got);
        if !more {
            break;
        }
    }
    let icon = match avatar {
        Some(u) => avatar_data(&u).await,
        None => None,
    };
    let total = hits.len();
    Ok(json!({ "hits": hits, "total": total, "profile": { "icon": icon, "created": Value::Null } }))
}

// 모드팩 분류 목록 (id와 이름)
pub async fn categories() -> Result<Vec<Value>, String> {
    let v = request(&format!("{API}/categories?gameId={GAME_MINECRAFT}&classId={CLASS_MODPACK}"), None).await?;
    Ok(v["data"].as_array().into_iter().flatten().filter(|c| c["isClass"] != true).filter_map(|c| Some(json!({ "id": c["id"].as_u64()?.to_string(), "name": c["name"].as_str()? }))).collect())
}

// 검색 결과의 최신 파일 목록(latestFilesIndexes)에서 마인크래프트 버전과 로더를 모은다 (목록에 "MC 1.20.1 · Forge"로 보여 주려고)
pub(super) fn hit_versions(h: &Value) -> (Vec<String>, Vec<String>) {
    let mut mc: Vec<String> = vec![];
    let mut loaders: Vec<String> = vec![];
    for f in h["latestFilesIndexes"].as_array().into_iter().flatten() {
        if let Some(v) = f["gameVersion"].as_str() {
            if !mc.iter().any(|x| x == v) {
                mc.push(v.to_string());
            }
        }
        // CurseForge 로더 번호: 1 Forge, 4 Fabric, 5 Quilt, 6 NeoForge
        let l = match f["modLoader"].as_u64() {
            Some(1) => "forge",
            Some(4) => "fabric",
            Some(5) => "quilt",
            Some(6) => "neoforge",
            _ => continue,
        };
        if !loaders.iter().any(|x| x == l) {
            loaders.push(l.to_string());
        }
    }
    (mc, loaders)
}

// CurseForge 파일 종류 번호: 1 정식, 2 베타, 3 알파
fn release_type(f: &Value) -> &'static str {
    match f["releaseType"].as_u64() {
        Some(2) => "beta",
        Some(3) => "alpha",
        _ => "release",
    }
}

fn file_view(f: &Value) -> Value {
    // gameVersions에는 마인크래프트 버전과 로더 이름이 섞여 있다
    let all: Vec<&str> = f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
    let (mc, loaders): (Vec<&str>, Vec<&str>) = all.iter().partition(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()));
    json!({ "id": f["id"].as_u64().map(|i| i.to_string()), "name": f["displayName"], "number": f["displayName"], "mc": mc, "loaders": loaders.iter().map(|l| l.to_lowercase()).collect::<Vec<_>>(), "date": f["fileDate"], "type": release_type(f), "downloads": f["downloadCount"] })
}

pub async fn versions(project_id: &str) -> Result<Vec<Value>, String> {
    let v = request(&format!("{API}/mods/{project_id}/files?pageSize=50"), None).await?;
    let mut list: Vec<&Value> = v["data"].as_array().into_iter().flatten().collect();
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    Ok(list.into_iter().map(file_view).collect())
}

// 마인크래프트 버전·로더로 거른 page쪽(50개씩) 파일과 사이트가 알려 준 전체 수. 빈 값은 거르지 않는다
pub async fn versions_page(project_id: &str, mc: &str, loader: &str, page: u32) -> Result<(Vec<Value>, u64), String> {
    let mut url = format!("{API}/mods/{project_id}/files?pageSize={}&index={}", super::VERSION_PAGE, super::page_index(page));
    if !mc.is_empty() {
        url.push_str(&format!("&gameVersion={mc}"));
    }
    let lt = match loader {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    };
    if let Some(t) = lt {
        url.push_str(&format!("&modLoaderType={t}"));
    }
    let v = request(&url, None).await?;
    let total = v["pagination"]["totalCount"].as_u64().unwrap_or(0);
    let mut list: Vec<&Value> = v["data"].as_array().into_iter().flatten().collect();
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    Ok((list.into_iter().map(file_view).collect(), total))
}

// 최근 파일 8개와 내 게임 버전(mc)용 최근 8개의 변경 내역 (파일마다 따로 받는다. HTML로 온다)
pub async fn changelogs(project_id: &str, mc: &str) -> Result<Vec<super::RawLog>, String> {
    let v = request(&format!("{API}/mods/{project_id}/files?pageSize=50"), None).await?;
    let mc_of = |f: &&Value| -> Vec<String> { file_view(f)["mc"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(String::from)).collect() };
    let mut list: Vec<&Value> = v["data"].as_array().into_iter().flatten().collect();
    // 최근 50개 안에 내 게임 버전용이 없으면 그것만 따로 물어본다 (못 받아도 나머지는 보인다)
    let mine = if mc.is_empty() || list.iter().any(|f| mc_of(f).iter().any(|m| m == mc)) {
        Value::Null
    } else {
        request(&format!("{API}/mods/{project_id}/files?pageSize=50&gameVersion={mc}"), None).await.unwrap_or_default()
    };
    list.extend(mine["data"].as_array().into_iter().flatten());
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    let list = super::pick_logs(list, 8, mc, mc_of);
    let texts = futures_util::future::join_all(list.iter().map(|f| async move {
        let id = f["id"].as_u64()?;
        let c = request(&format!("{API}/mods/{project_id}/files/{id}/changelog"), None).await.ok()?;
        c["data"].as_str().map(String::from)
    }))
    .await;
    Ok(list
        .iter()
        .zip(texts)
        .map(|(f, text)| super::RawLog {
            mc: mc_of(f),
            version: f["displayName"].as_str().unwrap_or("").into(),
            date: f["fileDate"].as_str().unwrap_or("").chars().take(10).collect(),
            text: text.unwrap_or_default(),
        })
        .collect())
}

pub fn hash_of(f: &Value) -> Option<String> {
    f["hashes"].as_array()?.iter().find(|h| h["algo"] == 1).and_then(|h| h["value"].as_str()).filter(|s| is_sha1(s)).map(|s| s.to_lowercase())
}

pub const PACK_BLOCKED: &str = "이 모드팩은 만든 사람이 런처에서 받는 것을 막아 두었어요. CurseForge 사이트에서 zip을 받은 뒤 '파일 불러오기'를 써 주세요.";

pub async fn archive(project_id: &str, file_id: &str, cache: &Path) -> Result<Archive, String> {
    let v = request(&format!("{API}/mods/{project_id}/files/{file_id}"), None).await?;
    let f = &v["data"];
    let listed = f["downloadUrl"].as_str().filter(|u| https_host_in(u, &DOWNLOAD_HOSTS)).map(String::from);
    let blocked = listed.is_none();
    let url = listed.or_else(|| super::blocked::cdn_url(f)).ok_or(PACK_BLOCKED)?;
    Ok(Archive {
        file: DlFile { url, path: cache.join(format!("curseforge-{file_id}.zip")), sha1: hash_of(f), size: f["fileLength"].as_u64() },
        source: PackSource {
            provider: "curseforge".into(),
            project_id: project_id.into(),
            version_id: file_id.into(),
            version_name: f["displayName"].as_str().unwrap_or("").chars().take(60).collect(),
            title: String::new(),
        },
        keep: false,
        blocked,
    })
}

// manifest.json의 앞부분: (이름, 마인크래프트 버전, 로더, 로더 버전, 풀 폴더 이름)
pub fn parse_manifest(m: &Value) -> Result<(String, String, String, String, String), String> {
    if m["manifestType"] != "minecraftModpack" {
        return Err("CurseForge 모드팩 파일이 아니에요.".into());
    }
    let mc = m["minecraft"]["version"].as_str().filter(|v| safe_version(v)).ok_or("모드팩에 마인크래프트 버전이 없어요.")?.to_string();
    let loaders = m["minecraft"]["modLoaders"].as_array();
    let primary = loaders.and_then(|l| l.iter().find(|x| x["primary"] == true).or(l.first())).and_then(|x| x["id"].as_str());
    let (loader, lv) = match primary.filter(|id| id.contains('-')).map(|id| super::import_local::split_cf_loader(id, &mc)) {
        Some((name, v)) if name != "vanilla" && safe_version(&v) => (name, v),
        Some(_) => return Err("모드팩의 모드 로더를 알 수 없어요.".into()),
        None => ("vanilla".into(), String::new()),
    };
    let overrides = m["overrides"].as_str().unwrap_or("overrides");
    if overrides.is_empty() || overrides.contains(['/', '\\', ':']) || overrides.starts_with('.') {
        return Err("모드팩의 설정 폴더 이름이 올바르지 않아요.".into());
    }
    let name = match (m["name"].as_str(), m["version"].as_str()) {
        (Some(n), _) => n.chars().take(60).collect(),
        _ => "모드팩".to_string(),
    };
    Ok((name, mc, loader, lv, overrides.to_string()))
}

// 종류(classId)별로 넣을 폴더
fn folder_of(class_id: Option<u64>) -> &'static str {
    match class_id {
        Some(12) => "resourcepacks",
        Some(6552) => "shaderpacks",
        _ => "mods",
    }
}

// 파일 하나를 받을 목록에 넣는다. 받는 주소가 없는(막힌) 파일은 manual에, CDN 주소는 cdn에 적는다. folder·file_name은 검사한 것만.
pub(super) fn push_file(plan: &mut Plan, cdn: &mut HashMap<String, String>, f: &Value, info: Option<&Value>, folder: &str, file_name: &str) {
    match f["downloadUrl"].as_str().filter(|u| https_host_in(u, &DOWNLOAD_HOSTS)) {
        Some(url) => plan.files.push(PackFile { rel: format!("{folder}/{file_name}"), url: url.into(), sha1: hash_of(f), size: f["fileLength"].as_u64() }),
        None => {
            if let (Some(h), Some(u)) = (hash_of(f), super::blocked::cdn_url(f)) {
                cdn.insert(h, u);
            }
            let page = info.and_then(|x| x["links"]["websiteUrl"].as_str()).filter(|u| https_host_in(u, &["www.curseforge.com"]));
            let source = info.and_then(|x| x["links"]["sourceUrl"].as_str()).filter(|u| u.len() <= 300);
            let url = page.zip(f["id"].as_u64()).map(|(p, id)| format!("{}/download/{id}", p.trim_end_matches('/')));
            plan.manual.push(json!({ "name": file_name, "folder": folder, "url": url, "sha1": hash_of(f), "size": f["fileLength"].as_u64(), "sourceUrl": source }));
        }
    }
}

// manifest.json → 받을 것 목록. 파일마다 받는 주소·지문은 API에 물어본다.
pub async fn plan(m: &Value, log: &(dyn Fn(&str) + Sync)) -> Result<Plan, String> {
    let (name, mc, loader, lv, overrides) = parse_manifest(m)?;
    let wanted: Vec<(u64, u64)> = m["files"].as_array().into_iter().flatten().filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?))).collect();
    if wanted.len() > super::MAX_FILES {
        return Err("모드팩의 파일이 너무 많아요.".into());
    }
    let mut plan = Plan { name, mc, loader, loader_version: lv, overrides: vec![format!("{overrides}/")], curseforge: true, ..Default::default() };
    if wanted.is_empty() {
        return Ok(plan);
    }
    log(&format!("CurseForge에서 모드 {}개의 정보를 받는 중...", wanted.len()));
    let file_ids: Vec<u64> = wanted.iter().map(|w| w.1).collect();
    let mod_ids: Vec<u64> = wanted.iter().map(|w| w.0).collect();
    let t = std::time::Instant::now();
    let files = request(&format!("{API}/mods/files"), Some(&json!({ "fileIds": file_ids }))).await?;
    let mods = request(&format!("{API}/mods"), Some(&json!({ "modIds": mod_ids, "filterPcOnly": true }))).await?;
    log(&format!("시간: CurseForge 목록 조회 {:.1}초", t.elapsed().as_secs_f32()));
    let info: HashMap<u64, &Value> = mods["data"].as_array().into_iter().flatten().filter_map(|x| Some((x["id"].as_u64()?, x))).collect();
    let by_id: HashMap<u64, &Value> = files["data"].as_array().into_iter().flatten().filter_map(|f| Some((f["id"].as_u64()?, f))).collect();
    let mut cdn: HashMap<String, String> = HashMap::new(); // 막힌 파일의 지문 → CDN 주소
    for (mod_id, file_id) in wanted {
        let Some(f) = by_id.get(&file_id) else { return Err(format!("모드 파일 정보를 받지 못했어요. (파일 번호 {file_id})")) };
        let folder = folder_of(info.get(&mod_id).and_then(|x| x["classId"].as_u64()));
        let file_name = f["fileName"].as_str().unwrap_or("");
        let rel = format!("{folder}/{file_name}");
        if file_name.contains(['/', '\\']) || safe_rel(&rel).is_none() {
            return Err(format!("모드팩에 안전하지 않은 파일 이름이 있어요: {file_name}"));
        }
        push_file(&mut plan, &mut cdn, f, info.get(&mod_id).copied(), folder, file_name);
    }
    resolve_blocked(&mut plan, &cdn, log).await;
    Ok(plan)
}

// 받기가 막힌 파일 중 Modrinth에 지문이 똑같은 파일이 있으면 그쪽에서 받는다 (정식 API, cdn.modrinth.com만).
// 못 찾은 파일은 내 PC·CDN에서 받아 볼 목록(extra)에 넣고, 지문을 모르는 파일만 바로 "직접 받을 파일"에 남긴다.
pub(super) async fn resolve_blocked(plan: &mut Plan, cdn: &HashMap<String, String>, log: &(dyn Fn(&str) + Sync)) {
    let hashes: Vec<String> = plan.manual.iter().filter_map(|m| m["sha1"].as_str().map(String::from)).collect();
    if hashes.is_empty() {
        return;
    }
    log(&format!("받기가 막힌 모드 {}개를 Modrinth에서 찾는 중...", hashes.len()));
    let t = std::time::Instant::now();
    let found = super::modrinth::urls_by_sha1(&hashes).await;
    log(&format!("시간: 막힌 모드 Modrinth에서 찾기 {:.1}초", t.elapsed().as_secs_f32()));
    let total = plan.manual.len();
    let mut left = vec![];
    let items = std::mem::take(&mut plan.manual);
    // Modrinth에서 못 찾은 파일은 모드 페이지의 소스 주소가 GitHub이면 그 릴리스에서 찾는다 (받아 보고 지문이 같을 때만).
    // 조회 횟수 제한 때문에 적게(MAX_GITHUB_TRIES), 대신 몇 개씩 동시에 묻는다.
    let jobs: Vec<(usize, String, String, String, Option<u64>)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let h = m["sha1"].as_str().map(str::to_lowercase)?;
            if found.contains_key(&h) {
                return None;
            }
            let src = m["sourceUrl"].as_str().filter(|s| super::github::repo_of(s).is_some())?;
            Some((i, src.to_string(), m["name"].as_str().unwrap_or("").to_string(), h, m["size"].as_u64()))
        })
        .take(MAX_GITHUB_TRIES)
        .collect();
    let mut github: HashMap<usize, String> = HashMap::new();
    if !jobs.is_empty() {
        log(&format!("GitHub에서 {}개를 찾아보는 중...", jobs.len()));
        let t = std::time::Instant::now();
        let mut work = futures_util::StreamExt::buffer_unordered(
            futures_util::stream::iter(jobs.into_iter().map(|(i, src, name, h, size)| async move { (i, super::github::find(&src, &name, &h, size).await) })),
            GITHUB_PARALLEL,
        );
        while let Some((i, url)) = futures_util::StreamExt::next(&mut work).await {
            if let Some(u) = url {
                github.insert(i, u);
            }
        }
        log(&format!("시간: 막힌 모드 GitHub에서 찾기 {:.1}초", t.elapsed().as_secs_f32()));
    }
    for (i, mut m) in items.into_iter().enumerate() {
        let sha1 = m["sha1"].as_str().map(str::to_lowercase);
        let (name, folder) = (m["name"].as_str().unwrap_or("").to_string(), m["folder"].as_str().unwrap_or("").to_string());
        let size = m["size"].as_u64();
        let url = sha1.as_ref().and_then(|h| found.get(h)).cloned().or_else(|| github.remove(&i));
        match url {
            Some(url) => plan.files.push(PackFile { rel: format!("{folder}/{name}"), url, sha1, size }),
            None => {
                // 직접 받을 때 참고할 링크는 GitHub 저장소 주소만 남긴다
                let repo = m["sourceUrl"].as_str().and_then(super::github::repo_of).map(|(o, r)| format!("https://github.com/{o}/{r}"));
                m["sourceUrl"] = repo.into();
                match sha1 {
                    Some(h) => {
                        let url = cdn.get(&h).cloned().unwrap_or_default();
                        plan.extra.push(super::blocked::Extra { file: PackFile { rel: format!("{folder}/{name}"), url, sha1: Some(h), size }, manual: m });
                    }
                    None => left.push(m),
                }
            }
        }
    }
    let rest = plan.extra.len() + left.len();
    log(&format!("받기가 막힌 모드 {total}개 중 {}개를 Modrinth·GitHub에서 찾았어요. 나머지 {rest}개는 다른 방법으로 받아 볼게요.", total - rest));
    plan.manual = left;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_and_key() {
        let m = json!({ "manifestType": "minecraftModpack", "name": "Pack", "version": "1", "overrides": "overrides", "minecraft": { "version": "1.20.1", "modLoaders": [{ "id": "fabric-0.1" }, { "id": "forge-47.2.0", "primary": true }] } });
        assert_eq!(parse_manifest(&m).unwrap(), ("Pack".into(), "1.20.1".into(), "forge".into(), "47.2.0".into(), "overrides".into()));
        // NeoForge 1.20.1은 로더 버전 앞에 마인크래프트 버전이 붙어 온다. 옛 Forge의 뒤에 붙은 것은 진짜 버전의 일부다
        let loader = |mc: &str, id: &str| {
            let v = json!({ "manifestType": "minecraftModpack", "minecraft": { "version": mc, "modLoaders": [{ "id": id, "primary": true }] } });
            parse_manifest(&v).map(|p| (p.2, p.3)).unwrap()
        };
        let (name, lv) = loader("1.20.1", "neoforge-1.20.1-47.1.106");
        assert_eq!(lv, "47.1.106");
        assert!(crate::game::install::installer_url(&name, "1.20.1", &lv).unwrap().0.ends_with("/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"));
        assert_eq!(loader("1.21.1", "neoforge-21.1.172"), ("neoforge".into(), "21.1.172".into()));
        assert_eq!(loader("1.7.10", "forge-10.13.4.1614-1.7.10"), ("forge".into(), "10.13.4.1614-1.7.10".into()));
        let mut bad = m.clone();
        bad["overrides"] = "../x".into();
        assert!(parse_manifest(&bad).is_err());
        bad = m.clone();
        bad["minecraft"]["modLoaders"] = json!([{ "id": "weird-1.0", "primary": true }]);
        assert!(parse_manifest(&bad).is_err());
        assert!(parse_manifest(&json!({ "manifestType": "other" })).is_err());
        assert_eq!(folder_of(Some(12)), "resourcepacks");
        assert_eq!(folder_of(Some(6)), "mods");
        assert!(clean_key("  $2a$10$abcdefghijklmnopqrstuv \n").is_some() && clean_key("short").is_none() && clean_key("has space in the middle of key").is_none());
        let f = json!({ "hashes": [{ "algo": 2, "value": "md5" }, { "algo": 1, "value": "A".repeat(40) }] });
        assert_eq!(hash_of(&f).unwrap(), "a".repeat(40));
    }

    // 실제 서버 확인 (평소엔 건너뜀, 열쇠 필요): cargo test live_curseforge -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_curseforge() {
        if key().is_none() {
            println!("열쇠가 없어 건너뜀");
            return;
        }
        let r = search("", 0, &crate::packs::Filters::default()).await.unwrap();
        let first = &r["hits"][0];
        println!("total {}, first {} ({})", r["total"], first["title"], first["id"]);
        for h in r["hits"].as_array().into_iter().flatten() {
            println!("  mark {} {}", h["mark"], h["title"]);
        }
        let vs = versions(first["id"].as_str().unwrap()).await.unwrap();
        println!("files {}, newest {} mc {} loaders {}", vs.len(), vs[0]["name"], vs[0]["mc"], vs[0]["loaders"]);
    }

    // 실제 서버 확인 (열쇠 필요): 검색 결과의 제작자 id로 그 제작자의 모드팩만 오는지. cargo test live_curseforge_author -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_curseforge_author() {
        if key().is_none() {
            println!("열쇠가 없어 건너뜀");
            return;
        }
        let r = search("", 0, &crate::packs::Filters::default()).await.unwrap();
        let first = &r["hits"][0];
        let (name, id) = (first["author"].as_str().unwrap(), first["authorId"].as_str().expect("검색 결과에 authorId가 없어요"));
        let a = by_author(id).await.unwrap();
        println!("{name} ({id}): {} modpacks", a["total"]);
        assert!(a["total"].as_u64().unwrap() >= 1);
        println!("avatar {}", a["profile"]["icon"].as_str().map_or("none".into(), |u| u.chars().take(30).collect::<String>()));
        for h in a["hits"].as_array().unwrap() {
            println!("  {} by {}", h["title"], h["author"]);
        }
        // 함께 만든 모드팩은 첫 제작자가 다를 수 있어서, 이 제작자가 첫 제작자인 것이 하나라도 있으면 된다
        assert!(a["hits"].as_array().unwrap().iter().any(|h| h["author"] == name && h["authorId"] == id));
    }
}
