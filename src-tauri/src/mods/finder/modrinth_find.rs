// 인스턴스 관리 화면의 "모드 찾기": Modrinth에서 이 인스턴스(마인크래프트 버전 + 모드 로더)에 맞는 모드를 찾아 받는다. API 열쇠가 필요 없다.
// 받는 주소는 cdn.modrinth.com(https)만, 파일은 지문(sha1)을 확인하고, 파일 이름은 .jar만 받는다. 꼭 필요한 다른 모드(의존 모드)도 같이 받는다.
// 이미 들어 있는 모드는 파일 지문으로 Modrinth에 물어서 알아내 중복해서 받지 않는다. 서버 인스턴스·바닐라 인스턴스·게임 실행 중에는 쓰지 않는다.
use crate::core::http;
use crate::game::download::{self, DlFile};
use crate::game::instance::Instance;
use crate::mods::instance_mods::view_async;
use crate::mods::list::local_mod_name;
use crate::packs::{https_host_in, is_sha1, MAX_API_BYTES};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const API: &str = "https://api.modrinth.com/v2";
const MAX_MOD_BYTES: u64 = 512 * 1024 * 1024;
const MAX_MODS_PER_INSTALL: usize = 25; // 의존 모드를 따라가다 한없이 늘어나지 않게
const MAX_HASHED_JARS: usize = 1000;

pub(in crate::mods) fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

async fn get(url: &str) -> Result<Value, String> {
    http::get_json_limited(&http::client(), url, MAX_API_BYTES, Duration::from_secs(20)).await.map_err(|e| format!("Modrinth에서 받지 못했어요. ({e})"))
}

// Modrinth의 모드 로더 이름들 (Quilt는 Fabric 모드도 쓴다). 로더가 없는 바닐라는 None.
pub fn loaders_of(loader: &str) -> Option<Vec<&'static str>> {
    match loader {
        "forge" => Some(vec!["forge"]),
        "neoforge" => Some(vec!["neoforge"]),
        "fabric" => Some(vec!["fabric"]),
        "quilt" => Some(vec!["quilt", "fabric"]),
        // 플러그인 서버: Paper는 Bukkit·Spigot 플러그인도 쓴다. Purpur는 Paper 플러그인을, Folia는 Folia를 지원한다고 적은 플러그인만 쓴다.
        "paper" => Some(vec!["paper", "spigot", "bukkit"]),
        "purpur" => Some(vec!["purpur", "paper", "spigot", "bukkit"]),
        "folia" => Some(vec!["folia"]),
        "spigot" => Some(vec!["spigot", "bukkit"]),
        "craftbukkit" => Some(vec!["bukkit"]),
        _ => None,
    }
}

// Modrinth의 프로젝트·버전 id는 영문·숫자뿐이다. 주소에 넣기 전에 검사한다.
fn safe_mid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

// 받을 것의 종류: 모드·리소스 팩·셰이더 팩 (Modrinth의 project_type과 받을 폴더가 다르다)
#[derive(Clone, Copy, PartialEq)]
pub(in crate::mods) enum Kind {
    Mod,
    Resource,
    Shader,
    Data,  // 데이터 팩: 인스턴스가 아니라 고른 월드의 datapacks 폴더에 넣는다 (찾기 화면 전용)
    World, // 월드: saves 폴더에 zip을 풀어 넣는다 (CurseForge만, 찾기 화면 전용)
}

impl Kind {
    pub(in crate::mods) fn parse(s: &str) -> Option<Kind> {
        match s {
            "mods" => Some(Kind::Mod),
            "resourcepacks" => Some(Kind::Resource),
            "shaderpacks" => Some(Kind::Shader),
            "datapacks" => Some(Kind::Data),
            "worlds" => Some(Kind::World),
            _ => None,
        }
    }
    pub(in crate::mods) fn project_type(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::Resource => "resourcepack",
            Kind::Shader => "shader",
            Kind::Data => "datapack",
            Kind::World => "world", // Modrinth에는 없다 (월드는 CurseForge만)
        }
    }
    // 인스턴스 폴더 안의 받을 폴더. 데이터 팩은 월드마다 달라서 saves까지만 (월드는 datapack_dir가 정한다)
    pub(in crate::mods) fn dir_name(self) -> &'static str {
        match self {
            Kind::Mod => "mods",
            Kind::Resource => "resourcepacks",
            Kind::Shader => "shaderpacks",
            Kind::Data | Kind::World => "saves",
        }
    }
    pub(in crate::mods) fn label(self) -> &'static str {
        match self {
            Kind::Mod => "모드",
            Kind::Resource => "리소스 팩",
            Kind::Shader => "셰이더 팩",
            Kind::Data => "데이터 팩",
            Kind::World => "월드",
        }
    }
    pub(in crate::mods) fn max_bytes(self) -> u64 {
        match self {
            Kind::Mod => MAX_MOD_BYTES,
            Kind::Resource | Kind::Data => 1024 * 1024 * 1024,
            Kind::World => 4 * 1024 * 1024 * 1024,
            Kind::Shader => 200 * 1024 * 1024,
        }
    }
    // Modrinth 파일·버전의 로더 이름: 모드는 모드 로더, 데이터 팩은 `datapack`(모드로도 나오는 파일은 받지 않는다), 나머지는 없다
    pub(in crate::mods) fn version_loaders(self, loader: &str) -> Vec<&'static str> {
        match self {
            Kind::Mod => loaders_of(loader).unwrap_or_default(),
            Kind::Data => vec!["datapack"],
            _ => vec![],
        }
    }
}

// 월드는 CurseForge에만 있다 (Modrinth에는 월드 종류가 없다)
pub(in crate::mods) fn curseforge_only(kind: Kind, provider: &str) -> Option<Value> {
    (kind == Kind::World && provider != "curseforge").then(|| fail("월드는 CurseForge에서만 받을 수 있어요."))
}

// 데이터 팩을 넣을 폴더: 이 인스턴스의 saves 안에 실제로 있는 월드의 datapacks 폴더 (화면에서 온 월드 이름은 목록에 있는 것만 믿는다)
// 서버는 월드를 고르지 않으면 지금 쓰는 월드(level-name)에 넣고, 아직 만들어지기 전이어도 그 월드 폴더에 넣는다 (처음 켤 때 쓰인다)
pub(in crate::mods) fn datapack_dir(id: &str, world: Option<&str>) -> Result<PathBuf, String> {
    use crate::game::server::content;
    let active = content::level_name(id);
    let world = world.filter(|w| !w.is_empty()).map(String::from).or_else(|| active.clone()).ok_or("데이터 팩을 넣을 월드를 골라 주세요.")?;
    let saves = content::saves_dir(id);
    match crate::game::instance_files::world_path(&saves, &world) {
        Ok(p) => Ok(p.join("datapacks")),
        Err(_) if active.as_deref() == Some(world.as_str()) && crate::game::backup::is_safe_world_name(&world) => Ok(saves.join(&world).join("datapacks")),
        Err(_) => Err("그 월드를 찾지 못했어요.".to_string()),
    }
}

// 인스턴스와 로더 이름들, 받을 폴더. 안 되는 인스턴스는 이유를 오류로. 로더 이름은 모드만 쓴다 (팩은 빈 목록).
pub(in crate::mods) fn target(id: &str, kind: Kind) -> Result<(Instance, Vec<&'static str>, PathBuf), String> {
    let inst = crate::game::server::content::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    // 서버 인스턴스는 모드를 서버 목록이 정한다. 리소스 팩·셰이더 팩은 내가 넣을 수 있다.
    if inst.managed.is_some() && kind == Kind::Mod {
        return Err("서버 인스턴스의 모드는 서버 목록이 정해요. 여기서 받을 수 없어요.".into());
    }
    if kind == Kind::Mod && loaders_of(&inst.loader).is_none() {
        return Err("바닐라 인스턴스에는 모드를 넣을 수 없어요. 버전 탭에서 모드 로더를 먼저 고르세요.".into());
    }
    let loaders = kind.version_loaders(&inst.loader);
    let dir = if matches!(kind, Kind::Data | Kind::World) {
        crate::game::server::content::saves_dir(&inst.id)
    } else if kind == Kind::Mod {
        crate::game::server::content::mods_dir(&inst.id)
    } else {
        crate::game::server::content::dir_of(&inst.id).join(kind.dir_name())
    };
    Ok((inst, loaders, dir))
}

pub(in crate::mods) fn editable(id: &str, kind: Kind) -> Result<(Instance, Vec<&'static str>, PathBuf), String> {
    let t = target(id, kind)?;
    if let Some(why) = crate::game::server::content::blocked(id) {
        return Err(why);
    }
    Ok(t)
}

// sha1: 주 파일의 지문. 찾기 화면이 CurseForge의 같은 파일과 짝지을 때 쓴다 (없으면 null)
fn version_row(x: &Value) -> Value {
    let files = x["files"].as_array().map(Vec::as_slice).unwrap_or_default();
    let sha1 = files.iter().find(|f| f["primary"] == true).or(files.first()).and_then(|f| f["hashes"]["sha1"].as_str()).filter(|s| is_sha1(s)).map(str::to_lowercase);
    json!({ "id": x["id"], "name": x["name"], "number": x["version_number"], "type": x["version_type"], "date": x["date_published"], "mc": x["game_versions"], "loaders": x["loaders"], "downloads": x["downloads"], "sha1": sha1 })
}

const SORTS: [&str; 5] = ["relevance", "downloads", "follows", "newest", "updated"];

// 분류 이름은 영문 소문자·숫자·-·+만 (주소 조건에 넣기 전에 검사)
pub(in crate::mods) fn safe_category(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '+')
}

// 받을 수 있는 분류 목록 (종류별). 화면의 "분류" 필터에 쓴다.
#[tauri::command]
pub async fn inst_find_categories(provider: String, kind: String, plugin: Option<bool>) -> Value {
    let Some(kind) = Kind::parse(&kind) else { return fail("알 수 없는 종류예요.") };
    if let Some(e) = curseforge_only(kind, &provider) {
        return e;
    }
    if provider == "curseforge" {
        return crate::mods::curseforge_find::categories(kind, plugin.unwrap_or(false)).await;
    }
    match get(&format!("{API}/tag/category")).await {
        Err(e) => fail(e),
        Ok(v) => {
            let names: Vec<Value> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["project_type"] == if plugin == Some(true) && kind == Kind::Mod { "plugin" } else { kind.project_type() })
                .filter_map(|c| c["name"].as_str())
                .filter(|n| safe_category(n))
                .map(|n| json!({ "id": n, "name": n }))
                .collect();
            json!({ "ok": true, "categories": names })
        }
    }
}

// 정렬(sort: relevance·downloads·follows·newest·updated, 빈 값이면 검색어가 있을 때 관련성순·없으면 받은 수순)과 분류(categories, 모두 맞는 것만)로 찾는다.
#[tauri::command]
pub async fn inst_find_search(provider: String, id: String, kind: String, query: String, offset: u32, sort: String, categories: Vec<String>) -> Value {
    let Some(kind) = Kind::parse(&kind) else { return fail("알 수 없는 종류예요.") };
    if let Some(e) = curseforge_only(kind, &provider) {
        return e;
    }
    if provider == "curseforge" {
        return crate::mods::curseforge_find::search(&id, kind, &query, offset, &sort, &categories).await;
    }
    let (inst, loaders, _) = match target(&id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    search_run(kind, &query, offset, &sort, &inst.mc_version, &loaders, &categories, crate::game::server::content::server_id(&id).is_some()).await
}

// 인스턴스 없이 필터 값(마인크래프트 버전·모드 로더)으로 찾는다 (찾기 화면). 빈 값은 그 조건을 쓰지 않는다. 로더는 모드만 쓴다.
// 모드팩은 packs_search가 맡으므로 여기서 받지 않는다.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // 화면에서 오는 찾기 조건이 하나씩 따로 온다
pub async fn find_search(provider: String, kind: String, query: String, offset: u32, sort: String, mc: String, loader: String, categories: Vec<String>) -> Value {
    let Some(kind) = Kind::parse(&kind) else { return fail("알 수 없는 종류예요.") };
    if let Some(e) = curseforge_only(kind, &provider) {
        return e;
    }
    let f = match crate::packs::clean_filters(&sort, &mc, &loader, &categories) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    if provider == "curseforge" {
        return crate::mods::curseforge_find::search_run(kind, &query, offset, &f.sort, &f.mc, &f.loader, &f.categories).await;
    }
    let loaders = if kind == Kind::Mod { loaders_of(&f.loader).unwrap_or_default() } else { vec![] };
    // 플러그인 서버용 로더(paper 등)면 내 PC(클라이언트)용이 아니라 서버용 파일을 찾는다
    let server = kind == Kind::Mod && crate::game::server::paper::is_plugin_loader(&f.loader);
    search_run(kind, &query, offset.min(10_000), &f.sort, &f.mc, &loaders, &f.categories, server).await
}

// Modrinth 찾기 조건(facets) 만들기. 마인크래프트 버전이 맞는 것만. 모드는 로더도 맞고 내 PC(클라이언트)에서 쓰는 것만. 고른 분류는 하나씩 모두 맞아야 한다.
// mc가 비면 버전을 거르지 않고, loaders가 비면 로더를 거르지 않는다.
// server가 true면 내 PC(클라이언트)용이 아니라 서버에서 쓰는 모드만 (서버에서 쓸 수 없다고 적힌 모드는 뺀다)
fn search_facets(kind: Kind, mc: &str, loaders: &[&str], categories: &[String], server: bool) -> String {
    // 플러그인 서버(Paper 등)의 플러그인은 Modrinth에서 project_type이 plugin이다 (mod로 거르면 LuckPerms 같은 것이 빠진다)
    let plugin = kind == Kind::Mod && loaders.iter().any(|l| ["paper", "purpur", "folia", "spigot", "bukkit"].contains(l));
    let mut groups = vec![json!([format!("project_type:{}", if plugin { "plugin" } else { kind.project_type() })])];
    if !mc.is_empty() {
        groups.push(json!([format!("versions:{mc}")]));
    }
    if kind == Kind::Mod {
        if !loaders.is_empty() {
            groups.push(json!(loaders.iter().map(|l| format!("categories:{l}")).collect::<Vec<_>>()));
        }
        groups.push(if server { json!(["server_side:required", "server_side:optional"]) } else { json!(["client_side:required", "client_side:optional"]) });
    }
    groups.extend(categories.iter().map(|c| json!([format!("categories:{c}")])));
    Value::Array(groups).to_string()
}

#[allow(clippy::too_many_arguments)]
async fn search_run(kind: Kind, query: &str, offset: u32, sort: &str, mc: &str, loaders: &[&str], categories: &[String], server: bool) -> Value {
    if categories.len() > 8 || !categories.iter().all(|c| safe_category(c)) {
        return fail("분류 이름이 올바르지 않아요.");
    }
    if !sort.is_empty() && !SORTS.contains(&sort) {
        return fail("정렬 방법이 올바르지 않아요.");
    }
    let facets = search_facets(kind, mc, loaders, categories, server);
    let index = if !sort.is_empty() {
        sort
    } else if query.trim().is_empty() {
        "downloads"
    } else {
        "relevance"
    };
    let url = match url::Url::parse_with_params(&format!("{API}/search"), &[("query", query), ("facets", &facets), ("limit", "20"), ("offset", &offset.to_string()), ("index", index)]) {
        Ok(u) => u,
        Err(e) => return fail(e.to_string()),
    };
    match get(url.as_str()).await {
        Err(e) => fail(e),
        Ok(v) => {
            let hits: Vec<Value> = v["hits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|h| json!({ "id": h["project_id"], "title": h["title"], "description": h["description"], "icon": h["icon_url"], "downloads": h["downloads"], "author": h["author"], "org": crate::packs::modrinth::org_of(h), "follows": h["follows"], "tags": h["display_categories"], "updated": h["date_modified"] }))
                .collect();
            json!({ "ok": true, "hits": hits, "total": v["total_hits"] })
        }
    }
}

// 이 인스턴스에 맞는 버전들 (최신 순)
async fn compatible_versions(project_id: &str, inst: &Instance, loaders: &[&str]) -> Result<Vec<Value>, String> {
    versions_for(project_id, &inst.mc_version, loaders).await
}

// 마인크래프트 버전·로더 이름으로 거른 버전들 (최신 순). 로더 이름은 모드만 쓴다 (리소스 팩·셰이더 팩은 마인크래프트 버전만 본다). 빈 값은 거르지 않는다.
pub(in crate::mods) async fn versions_for(project_id: &str, mc: &str, loaders: &[&str]) -> Result<Vec<Value>, String> {
    let mut params: Vec<(&str, String)> = vec![];
    if !mc.is_empty() {
        params.push(("game_versions", json!([mc]).to_string()));
    }
    if !loaders.is_empty() {
        params.push(("loaders", json!(loaders).to_string()));
    }
    let url = url::Url::parse_with_params(&format!("{API}/project/{project_id}/version"), &params).map_err(|e| e.to_string())?;
    Ok(get(url.as_str()).await?.as_array().cloned().unwrap_or_default())
}

// 인스턴스 없이 버전 목록 (찾기 화면). mc·loader가 비면 그 조건은 거르지 않는다. page쪽 50개(없으면 첫 쪽)와 전체 수(total)
#[tauri::command]
pub async fn find_versions(provider: String, kind: String, project_id: String, mc: String, loader: String, page: Option<u32>) -> Value {
    let page = page.unwrap_or(0);
    let Some(kind) = Kind::parse(&kind) else { return fail("알 수 없는 종류예요.") };
    if let Some(e) = curseforge_only(kind, &provider) {
        return e;
    }
    let f = match crate::packs::clean_filters("", &mc, &loader, &[]) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    if provider == "curseforge" {
        return crate::mods::curseforge_find::versions_run(kind, &project_id, &f.mc, &f.loader, page).await;
    }
    if !safe_mid(&project_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    let loaders = kind.version_loaders(&f.loader);
    match versions_for(&project_id, &f.mc, &loaders).await {
        Err(e) => fail(e),
        Ok(list) => page_out(&list, page),
    }
}

// Modrinth는 버전을 한 번에 다 준다: 그중 page쪽 50개와 전체 수
fn page_out(list: &[Value], page: u32) -> Value {
    let rows: Vec<Value> = list.iter().skip(crate::packs::page_index(page)).take(crate::packs::VERSION_PAGE).map(version_row).collect();
    json!({ "ok": true, "versions": rows, "total": list.len() })
}

#[tauri::command]
pub async fn inst_find_versions(provider: String, id: String, kind: String, project_id: String, page: Option<u32>) -> Value {
    let page = page.unwrap_or(0);
    let Some(kind) = Kind::parse(&kind) else { return fail("알 수 없는 종류예요.") };
    if let Some(e) = curseforge_only(kind, &provider) {
        return e;
    }
    if provider == "curseforge" {
        return crate::mods::curseforge_find::versions(&id, kind, &project_id, page).await;
    }
    let (inst, loaders, _) = match target(&id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_mid(&project_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    match compatible_versions(&project_id, &inst, &loaders).await {
        Err(e) => fail(e),
        Ok(list) => page_out(&list, page),
    }
}

// 모드는 .jar, 리소스 팩·셰이더 팩은 .zip 파일만 받는다
pub(in crate::mods) fn file_name_ok(kind: Kind, name: &str) -> bool {
    match kind {
        Kind::Mod => matches!(local_mod_name(name), Some((base, false)) if base == name),
        _ => crate::mods::instance_packs::safe_name(name) && crate::mods::instance_packs::is_zip(name),
    }
}

// 버전 하나에서 받을 파일: (파일 이름, 받기 정보)
pub(in crate::mods) fn pick_file(v: &Value, dir: &std::path::Path, kind: Kind) -> Result<(String, DlFile), String> {
    let files = v["files"].as_array().ok_or("받을 파일 정보가 없어요.")?;
    let f = files.iter().find(|f| f["primary"] == true).or(files.first()).ok_or("받을 파일 정보가 없어요.")?;
    let name = f["filename"].as_str().unwrap_or("");
    if !file_name_ok(kind, name) {
        return Err(format!("{} 파일이 아니에요: {name}", kind.label()));
    }
    let name = name.to_string();
    let url = f["url"].as_str().filter(|u| https_host_in(u, &["cdn.modrinth.com"])).ok_or("받는 주소가 올바르지 않아요.")?;
    let sha1 = f["hashes"]["sha1"].as_str().filter(|s| is_sha1(s)).ok_or("파일 지문(sha1)이 없어요.")?;
    let size = f["size"].as_u64();
    if size.is_some_and(|s| s > kind.max_bytes()) {
        return Err("파일이 너무 커요.".into());
    }
    Ok((name.clone(), DlFile { url: url.into(), path: dir.join(&name), sha1: Some(sha1.to_lowercase()), size }))
}

pub(in crate::mods) async fn post_json(path: &str, body: &Value) -> Result<Value, String> {
    let r = http::client().post(format!("{API}/{path}")).json(body).timeout(Duration::from_secs(30)).send().await.map_err(|e| format!("Modrinth에서 받지 못했어요. ({})", http::short_error(&e)))?;
    if !r.status().is_success() {
        return Err(format!("Modrinth에서 받지 못했어요. (HTTP {})", r.status().as_u16()));
    }
    if r.content_length().is_some_and(|n| n as usize > MAX_API_BYTES) {
        return Err("Modrinth의 응답이 너무 커요.".into());
    }
    http::read_json_limited::<Value>(r, MAX_API_BYTES).await.map_err(|e| format!("Modrinth의 응답을 읽지 못했어요. ({e})"))
}

// 이 버전이 인스턴스의 마인크래프트 버전과 모드 로더에 맞는지
fn compatible(v: &Value, inst: &Instance, loaders: &[&str]) -> bool {
    // 로더 이름이 없으면(팩) 마인크래프트 버전만 본다
    v["game_versions"].as_array().is_some_and(|g| g.iter().any(|x| x == inst.mc_version.as_str()))
        && (loaders.is_empty() || v["loaders"].as_array().is_some_and(|l| l.iter().any(|x| loaders.iter().any(|w| x == w))))
}

// mods 폴더의 모든 모드 파일(켜 둔 것·꺼 둔 것)의 (파일 이름, sha1)
pub(in crate::mods) async fn hash_jars(dir: PathBuf) -> Vec<(String, String)> {
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
        let jars: Vec<_> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .filter(|e| local_mod_name(&e.file_name().to_string_lossy()).is_some())
            .take(MAX_HASHED_JARS)
            .map(|e| e.path())
            .collect();
        // 여러 개를 동시에 계산하고, 안 바뀐 파일은 기억해 둔 값을 쓴다
        crate::core::system::par_map(&jars, |p| Some((p.file_name()?.to_string_lossy().to_string(), download::sha1_file_cached(p)?))).into_iter().flatten().collect()
    })
    .await
    .unwrap_or_default()
}

// 업데이트 확인: 들어 있는 모드 파일의 지문으로 Modrinth에 물어, 이 인스턴스에 맞는 더 새 버전이 있는 모드를 돌려준다.
// Modrinth에 없는 모드(직접 넣은 것)는 목록에 나오지 않는다. 돌려주는 값: { updates: [{ file, versionId, number, type, size }] }
#[tauri::command]
pub async fn inst_mods_check_updates(id: String) -> Value {
    let (inst, loaders, dir) = match target(&id, Kind::Mod) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let hashed = hash_jars(dir).await;
    if hashed.is_empty() {
        return json!({ "ok": true, "updates": [] });
    }
    let hashes: Vec<&String> = hashed.iter().map(|h| &h.1).collect();
    let latest = match post_json("version_files/update", &json!({ "hashes": hashes, "algorithm": "sha1", "loaders": loaders, "game_versions": [inst.mc_version] })).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut updates = vec![];
    let pinned = {
        let id = id.clone();
        tauri::async_runtime::spawn_blocking(move || crate::mods::pins::pinned_files(&id)).await.unwrap_or_default()
    };
    for (file, hash) in &hashed {
        let Some(v) = latest.get(hash) else { continue };
        let files = v["files"].as_array().cloned().unwrap_or_default();
        let Some(f) = files.iter().find(|f| f["primary"] == true).or(files.first()) else { continue };
        // 같은 파일이면 최신이다
        if f["hashes"]["sha1"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(hash)) || !compatible(v, &inst, &loaders) {
            continue;
        }
        let Some(vid) = v["id"].as_str().filter(|s| safe_mid(s)) else { continue };
        // 고정한 모드는 새 버전이 있다는 것만 알린다 (화면이 흐리게 보이고 [모두 업데이트]에서 뺀다)
        updates.push(json!({ "file": file, "versionId": vid, "number": v["version_number"], "type": v["version_type"], "size": f["size"], "pinned": pinned.contains(file) }));
    }
    json!({ "ok": true, "updates": updates })
}

type Trash = dyn Fn(&std::path::Path) -> Result<(), String>;

#[derive(Debug, PartialEq)]
enum SwapError {
    Malware(String, bool), // 새 파일에 흔적 (이유, 휴지통으로 보냈는지). 옛 파일은 손대지 않았다
    Failed(String),        // 바꾸지 못함. 옛 파일은 그대로
}

// mods 밖 임시 자리에 받은 새 파일(fresh)을 검사하고, 깨끗할 때만 옛 파일(old_file)을 대신하게 한다.
// 꺼 둔 모드면 새 파일도 꺼 둔 이름으로 넣는다. 돌려주는 값: 알릴 말 (옛 파일을 휴지통으로 못 보냈을 때)
fn check_and_swap(dir: &std::path::Path, fresh: &std::path::Path, old_file: &str, new_base: &str, disabled: bool, trash: &Trash) -> Result<Option<String>, SwapError> {
    if let Some((_, why)) = crate::mods::malware::check_many(&[fresh.to_path_buf()]).0.into_iter().next() {
        return Err(SwapError::Malware(why, trash(fresh).is_ok()));
    }
    let failed = |e: &str| SwapError::Failed(e.to_string());
    let old = dir.join(old_file);
    let target = if disabled { format!("{new_base}.disabled") } else { new_base.to_string() };
    let dest = dir.join(&target);
    if target != old_file {
        // 새 파일을 먼저 넣고 옛 파일을 보낸다. 윈도우의 rename은 있는 파일을 덮으므로 한 번 더 본다.
        if dest.exists() {
            return Err(SwapError::Failed(format!("{target} 파일이 이미 있어서 바꿀 수 없어요.")));
        }
        std::fs::rename(fresh, &dest).map_err(|_| failed("새 파일을 옮기지 못했어요. 옛 파일은 그대로예요."))?;
        return Ok(trash(&old).is_err().then(|| format!("새 버전은 받았지만 옛 파일({old_file})을 휴지통으로 보내지 못했어요. 직접 지워 주세요.")));
    }
    // 이름이 같으면 옛 파일을 먼저 비켜야 한다. 새 파일을 못 옮기면 사본으로 되돌린다.
    let backup = fresh.with_extension("old");
    std::fs::copy(&old, &backup).map_err(|_| failed("옛 파일을 따로 복사하지 못해 바꾸지 않았어요."))?;
    trash(&old).map_err(|_| failed("옛 파일을 휴지통으로 보내지 못해 바꾸지 않았어요. 다른 프로그램이 쓰고 있는지 확인해 주세요."))?;
    if std::fs::rename(fresh, &dest).is_err() {
        return Err(match std::fs::rename(&backup, &old) {
            Ok(()) => failed("새 파일을 옮기지 못했어요. 옛 파일은 그대로예요."),
            Err(_) => failed("새 파일을 옮기지 못했어요. 옛 파일은 휴지통에서 되돌릴 수 있어요."),
        });
    }
    Ok(None)
}

// 모드 하나를 새 버전으로 바꾼다: 새 파일을 임시 자리에 받아 지문·악성코드 흔적을 확인한 뒤 옛 파일을 휴지통으로 보낸다. 꺼 둔 모드면 새 파일도 꺼 둔 채로 둔다.
// 같은 프로젝트의 버전만 받는다 (지금 파일의 지문으로 프로젝트를 확인). 새 버전이 따로 필요로 하는 의존 모드는 받지 않는다.
#[tauri::command]
pub async fn inst_mod_update(id: String, file_name: String, version_id: String) -> Value {
    let (inst, loaders, dir) = match editable(&id, Kind::Mod) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    // 기록·받기가 끝날 때까지 이 인스턴스를 잡는다 (그 사이 [플레이]가 눌리지 않게)
    let _lock = match crate::game::server::content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "모드 업데이트 전").await;
    let Some((old_base, was_disabled)) = local_mod_name(&file_name) else { return fail("바꿀 수 없는 파일 이름이에요.") };
    if !safe_mid(&version_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    let old_path = dir.join(&file_name);
    if !old_path.is_file() {
        return fail("모드 파일을 찾지 못했어요.");
    }
    let (id2, f2) = (id.clone(), file_name.clone());
    if tauri::async_runtime::spawn_blocking(move || crate::mods::pins::pinned_files(&id2).contains(&f2)).await.unwrap_or(false) {
        return fail("버전을 고정한 모드예요. 업데이트하려면 먼저 고정을 풀어 주세요.");
    }
    let p = old_path.clone();
    let Some(old_hash) = tauri::async_runtime::spawn_blocking(move || download::sha1_file(&p)).await.ok().flatten() else { return fail("모드 파일을 읽지 못했어요.") };
    let cur = match post_json("version_files", &json!({ "hashes": [old_hash], "algorithm": "sha1" })).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let Some(project) = cur[&old_hash]["project_id"].as_str().map(String::from) else { return fail("Modrinth에 없는 모드라서 업데이트할 수 없어요.") };
    let v = match get(&format!("{API}/version/{version_id}")).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    if v["project_id"] != project.as_str() || !compatible(&v, &inst, &loaders) {
        return fail("이 모드의 새 버전이 아니거나, 이 인스턴스와 맞지 않는 버전이에요.");
    }
    let (new_name, file) = match pick_file(&v, &dir, Kind::Mod) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let renamed = new_name != old_base;
    if renamed && (dir.join(&new_name).exists() || dir.join(format!("{new_name}.disabled")).exists()) {
        return fail(format!("{new_name} 파일이 이미 있어서 바꿀 수 없어요."));
    }
    // 검사 전에는 mods에 넣지 않는다: 같은 드라이브의 런처 전용 임시 폴더에 받는다 (이름이 같아도 옛 파일이 덮이지 않게)
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let tmp = crate::game::server::content::dir_of(&id).join(format!(".tmp-mod-{stamp}"));
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        return fail(format!("임시 폴더를 만들지 못했어요. ({e})"));
    }
    let fresh = tmp.join(&new_name);
    let file = DlFile { path: fresh.clone(), ..file };
    let swapped = match download::download_soon(vec![file], "모드 받는 중", CancellationToken::new(), &|_| {}).await {
        Err(e) => Err(SwapError::Failed(e)),
        Ok(()) => {
            let (d, f, n) = (dir.clone(), file_name.clone(), new_name.clone());
            tauri::async_runtime::spawn_blocking(move || check_and_swap(&d, &fresh, &f, &n, was_disabled, &crate::core::system::move_to_trash))
                .await
                .unwrap_or_else(|_| Err(SwapError::Failed("모드를 바꾸는 중 멈췄어요.".into())))
        }
    };
    let _ = std::fs::remove_dir_all(&tmp);
    let note = match swapped {
        Ok(note) => note,
        Err(SwapError::Failed(e)) => return fail(e),
        Err(SwapError::Malware(why, trashed)) => {
            use crate::mods::malware::Fate;
            crate::mods::malware::notify(&id, &[(new_name, why, if trashed { Fate::Trashed } else { Fate::NotAdded })]); // 임시 자리의 파일이라 mods에는 들어가지 않았다
            return fail("새 버전에서 악성코드 흔적을 찾아서 바꾸지 않았어요. 옛 파일은 그대로예요.");
        }
    };
    let mut r = view_async(id, dir).await;
    r["updated"] = json!(new_name);
    if let Some(note) = note {
        r["skipped"] = json!([note]);
    }
    r
}

// 들어 있는 모드: Modrinth 프로젝트 id → 그 프로젝트의 버전 id들 (CurseForge는 모드 번호 → 파일 번호들)
pub(in crate::mods) type Installed = HashMap<String, Vec<String>>;

// version_files 응답(지문 → 버전)에서 뽑는다
fn installed_of(res: &Value) -> Installed {
    let mut out = Installed::new();
    for x in res.as_object().into_iter().flat_map(|o| o.values()) {
        if let (Some(p), Some(v)) = (x["project_id"].as_str(), x["id"].as_str().filter(|v| safe_mid(v))) {
            out.entry(p.to_string()).or_default().push(v.to_string());
        }
    }
    out
}

// 이미 들어 있는 모드(켜 둔 것·꺼 둔 것). 파일 지문으로 묻고, 못 알아내면 빈 목록 (그러면 같은 파일 이름만 건너뛴다).
async fn installed_projects(dir: PathBuf) -> Installed {
    let hashes: Vec<String> = hash_jars(dir).await.into_iter().map(|h| h.1).collect();
    if hashes.is_empty() {
        return Installed::new();
    }
    let res = post_json("version_files", &json!({ "hashes": hashes, "algorithm": "sha1" })).await;
    res.map(|v| installed_of(&v)).unwrap_or_default()
}

const ALREADY: &str = "이 모드는 이미 들어 있어요. (다른 버전일 수 있어요) 바꾸려면 먼저 모드 목록에서 지워 주세요.";

// 고른 모드의 상태: Ok(false) 없음(새로 받기), Ok(true) 같은 버전이 있음(빠진 필수 모드만 받기), Err 다른 버전이 있음
fn repair_only(installed: &Installed, project_id: &str, version_id: &str) -> Result<bool, &'static str> {
    match installed.get(project_id) {
        None => Ok(false),
        Some(v) if v.iter().any(|x| x == version_id) => Ok(true),
        Some(_) => Err(ALREADY),
    }
}

#[derive(Debug, PartialEq)]
pub(in crate::mods) enum Step {
    Download,
    Follow(String), // 받지 않고 들어 있는 버전의 필수 의존 모드만 살핀다
    Skip,
}

// repair: 빠진 필수 모드를 채우는 중이면, 들어 있는 모드 뒤에 빠진 것이 더 있는지도 따라간다
pub(in crate::mods) fn step_for(installed: &Installed, project_id: &str, repair: bool) -> Step {
    match installed.get(project_id).and_then(|v| v.first()) {
        None => Step::Download,
        Some(v) if repair => Step::Follow(v.clone()),
        Some(_) => Step::Skip,
    }
}

// 리소스 팩·셰이더 팩 받기: 고른 버전의 zip 하나 (의존 팩은 없다). 같은 이름의 파일이 있으면 받지 않는다.
async fn install_pack(id: String, kind: Kind, project_id: String, version_id: String, world: Option<String>) -> Value {
    let (inst, loaders, mut dir) = match editable(&id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if kind == Kind::Data {
        dir = match datapack_dir(&id, world.as_deref()) {
            Ok(d) => d,
            Err(e) => return fail(e),
        };
    }
    if !safe_mid(&project_id) || !safe_mid(&version_id) {
        return fail("정보가 올바르지 않아요.");
    }
    let v = match get(&format!("{API}/version/{version_id}")).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    if v["project_id"] != project_id.as_str() || !compatible(&v, &inst, &loaders) {
        return fail("이 인스턴스의 마인크래프트 버전과 맞지 않는 버전이에요.");
    }
    let (name, file) = match pick_file(&v, &dir, kind) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    if file.path.exists() {
        return fail(format!("{name} 파일이 이미 있어요."));
    }
    if kind == Kind::Data {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return fail(format!("데이터 팩 폴더를 만들지 못했어요. ({e})"));
        }
    }
    if let Err(e) = download::download_soon(vec![file], "받는 중", CancellationToken::new(), &|_| {}).await {
        return fail(e);
    }
    if kind == Kind::Data {
        return json!({ "ok": true, "added": [name] });
    }
    crate::mods::online::remember(&id, kind.dir_name(), &dir, "modrinth", &[(name.clone(), project_id)]);
    let mut r = crate::mods::instance_packs::view(&dir);
    r["added"] = json!([name]);
    r
}

// world: 데이터 팩을 넣을 월드 이름 (데이터 팩일 때만, 필수)
#[tauri::command]
pub async fn inst_find_install(provider: String, id: String, kind: String, project_id: String, version_id: String, world: Option<String>) -> Value {
    // 기록·받기가 끝날 때까지 이 인스턴스를 잡는다 (그 사이 [플레이]가 눌리지 않게)
    let _lock = match crate::game::server::content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "받기 전").await;
    if provider == "curseforge" {
        return match Kind::parse(&kind) {
            Some(k) => crate::mods::curseforge_find::install(&id, k, &project_id, &version_id, world.as_deref()).await,
            None => fail("알 수 없는 종류예요."),
        };
    }
    match Kind::parse(&kind) {
        Some(Kind::Mod) => install_mod(id, project_id, version_id).await,
        Some(Kind::World) => fail("월드는 CurseForge에서만 받을 수 있어요."),
        Some(k) => install_pack(id, k, project_id, version_id, world).await,
        None => fail("알 수 없는 종류예요."),
    }
}

async fn install_mod(id: String, project_id: String, version_id: String) -> Value {
    let (inst, loaders, dir) = match editable(&id, Kind::Mod) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_mid(&project_id) || !safe_mid(&version_id) {
        return fail("모드 정보가 올바르지 않아요.");
    }
    let installed = installed_projects(dir.clone()).await;
    let repair = match repair_only(&installed, &project_id, &version_id) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    // 받을 목록 만들기: 고른 버전 + 꼭 필요한 의존 모드 (이 인스턴스에 맞는 최신 버전)
    let mut plan: Vec<(String, String, DlFile)> = vec![]; // (프로젝트 id, 파일 이름, 받기 정보)
    let mut seen: HashSet<String> = HashSet::new();
    let mut missing: Vec<String> = vec![];
    let mut queue: Vec<(String, Option<String>)> = vec![(project_id.clone(), Some(version_id.clone()))];
    while let Some((pid, vid)) = queue.pop() {
        if !seen.insert(pid.clone()) {
            continue;
        }
        // have: 이미 들어 있어 받지 않는 것의 버전
        let have = match step_for(&installed, &pid, repair) {
            Step::Download => None,
            Step::Follow(v) => Some(if pid == project_id { version_id.clone() } else { v }),
            Step::Skip => continue,
        };
        let vid = have.clone().or(vid);
        if plan.len() >= MAX_MODS_PER_INSTALL || seen.len() > MAX_MODS_PER_INSTALL * 4 {
            missing.push("의존 모드가 너무 많아 일부는 받지 않았어요".into());
            break;
        }
        let version = match vid {
            Some(v) => get(&format!("{API}/version/{v}")).await.ok(),
            None => compatible_versions(&pid, &inst, &loaders).await.ok().and_then(|l| l.iter().find(|x| x["version_type"] == "release").or(l.first()).cloned()),
        };
        let Some(v) = version.filter(|v| v["project_id"] == pid.as_str()) else {
            if pid == project_id {
                return fail("이 모드의 버전 정보를 받지 못했어요.");
            }
            missing.push(format!("의존 모드 {pid}: 이 인스턴스에 맞는 버전을 찾지 못했어요"));
            continue;
        };
        if have.is_none() && !compatible(&v, &inst, &loaders) {
            if pid == project_id {
                return fail("이 인스턴스의 마인크래프트 버전·모드 로더와 맞지 않는 버전이에요.");
            }
            missing.push(format!("의존 모드 {pid}: 이 인스턴스와 맞지 않아요"));
            continue;
        }
        if have.is_none() {
            match pick_file(&v, &dir, Kind::Mod) {
                Ok((name, file)) => plan.push((pid.clone(), name, file)),
                Err(e) => {
                    if pid == project_id {
                        return fail(e);
                    }
                    missing.push(format!("의존 모드 {pid}: {e}"));
                    continue;
                }
            }
        }
        for d in v["dependencies"].as_array().into_iter().flatten() {
            if d["dependency_type"] != "required" {
                continue;
            }
            if let Some(dp) = d["project_id"].as_str().filter(|p| safe_mid(p)) {
                queue.push((dp.to_string(), d["version_id"].as_str().filter(|x| safe_mid(x)).map(String::from)));
            }
        }
    }
    // 같은 이름의 파일이 이미 있으면 받지 않는다 (꺼 둔 파일 포함)
    let mut files = vec![];
    let mut names = vec![];
    let mut skipped = vec![];
    let mut from: Vec<(String, String)> = vec![]; // 파일 이름 → 프로젝트 번호 (받기 기록)
    for (pid, name, f) in plan {
        if f.path.exists() || dir.join(format!("{name}.disabled")).exists() {
            skipped.push(format!("{name}: 같은 이름의 파일이 이미 있어요"));
        } else {
            from.push((name.clone(), pid));
            names.push(name);
            files.push(f);
        }
    }
    // 채울 것이 없으면(받을 파일이 없으면) 이미 들어 있다고, 못 찾은 것이 있으면 그 까닭을 알린다
    if repair && files.is_empty() {
        return fail(if missing.is_empty() { ALREADY.to_string() } else { missing.join(" / ") });
    }
    let got = if files.is_empty() { Ok(()) } else { download::download_soon(files, "모드 받는 중", CancellationToken::new(), &|_| {}).await };
    // 받은 jar 악성코드 흔적 검사 (T): 있으면 휴지통으로. 일부만 받고 실패해도 받은 것은 검사한다.
    let found = crate::mods::malware::check_downloaded(&id, names.iter().map(|n| dir.join(n)).collect()).await;
    skipped.extend(crate::mods::malware::drop_found(&mut names, &found));
    if let Err(e) = got {
        return fail(e);
    }
    from.retain(|(n, _)| names.contains(n));
    crate::mods::online::remember(&id, Kind::Mod.dir_name(), &dir, "modrinth", &from);
    let mut r = view_async(id, dir).await;
    r["added"] = json!(names);
    r["depsOnly"] = json!(repair);
    missing.extend(skipped);
    r["skipped"] = json!(missing);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_facets_for_instance_and_find_screen() {
        let cats = vec!["adventure".to_string()];
        // 인스턴스 쪽(버전·로더가 다 있음)
        let f = search_facets(Kind::Mod, "1.20.1", &["forge"], &cats, false);
        assert_eq!(f, r#"[["project_type:mod"],["versions:1.20.1"],["categories:forge"],["client_side:required","client_side:optional"],["categories:adventure"]]"#);
        // 찾기 화면: 버전·로더를 안 고르면 그 조건이 없다
        let s = search_facets(Kind::Mod, "1.20.1", &["fabric"], &[], true);
        assert!(s.contains("server_side:required") && !s.contains("client_side"));
        let f = search_facets(Kind::Mod, "", &[], &[], false);
        assert_eq!(f, r#"[["project_type:mod"],["client_side:required","client_side:optional"]]"#);
        // 리소스 팩·셰이더 팩은 로더·클라이언트 조건을 붙이지 않는다
        let f = search_facets(Kind::Shader, "1.20.1", &["forge"], &[], false);
        assert_eq!(f, r#"[["project_type:shader"],["versions:1.20.1"]]"#);
    }

    #[test]
    fn data_packs_use_datapack_loader_and_known_worlds_only() {
        assert!(Kind::parse("datapacks") == Some(Kind::Data) && Kind::Data.project_type() == "datapack");
        // 데이터 팩은 모드 로더가 아니라 `datapack` 파일만, 모드는 모드 로더, 나머지는 로더를 보지 않는다
        assert_eq!(Kind::Data.version_loaders("forge"), vec!["datapack"]);
        assert_eq!(Kind::Mod.version_loaders("quilt"), vec!["quilt", "fabric"]);
        assert!(Kind::Shader.version_loaders("forge").is_empty());
        let facets = search_facets(Kind::Data, "1.20.1", &[], &[], false);
        assert_eq!(facets, r#"[["project_type:datapack"],["versions:1.20.1"]]"#);
        // 월드를 안 골랐거나, 목록에 없는 이름·경로 탈출은 거부
        assert!(datapack_dir("no-such-instance", None).is_err());
        assert!(datapack_dir("no-such-instance", Some("")).is_err());
        assert!(datapack_dir("no-such-instance", Some("World")).is_err());
        assert!(datapack_dir("no-such-instance", Some("../..")).is_err());
        let zip = json!({ "files": [{ "filename": "Pack.zip", "url": "https://cdn.modrinth.com/data/x/p.zip", "hashes": { "sha1": "b".repeat(40) } }] });
        assert_eq!(pick_file(&zip, std::path::Path::new("datapacks"), Kind::Data).unwrap().0, "Pack.zip");
        assert!(!file_name_ok(Kind::Data, "a.jar"));
    }

    #[test]
    fn plugin_search_uses_plugin_type() {
        let f: Value = serde_json::from_str(&search_facets(Kind::Mod, "1.20.1", &["paper", "spigot", "bukkit"], &[], true)).unwrap();
        assert_eq!(f[0][0], "project_type:plugin");
        let g: Value = serde_json::from_str(&search_facets(Kind::Mod, "1.20.1", &["fabric"], &[], true)).unwrap();
        assert_eq!(g[0][0], "project_type:mod");
    }

    #[test]
    fn dependency_retry_decisions() {
        let res = json!({ "h1": { "project_id": "main", "id": "v1" }, "h2": { "project_id": "lib", "id": "l1" } });
        let installed = installed_of(&res);
        // 없음 → 새로 받기, 같은 버전 → 빠진 것만, 다른 버전 → 거절
        assert_eq!(repair_only(&installed, "other", "v1"), Ok(false));
        assert_eq!(repair_only(&installed, "main", "v1"), Ok(true));
        assert_eq!(repair_only(&installed, "main", "v2"), Err(ALREADY));
        // 새로 받을 때는 들어 있는 것을 건너뛰고, 채울 때는 그 뒤의 의존 모드까지 살핀다
        assert_eq!(step_for(&installed, "lib", false), Step::Skip);
        assert_eq!(step_for(&installed, "lib", true), Step::Follow("l1".into()));
        assert_eq!(step_for(&installed, "gone", true), Step::Download);
    }

    // 업데이트 시험용 폴더: mods에 옛 파일, 임시 자리에 새 파일. trash는 진짜 휴지통 대신 지우기만 한다.
    fn swap_dirs(tag: &str, old: &str, new: &str, bytes: &[u8]) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("mlw-swap-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (mods, tmp) = (root.join("mods"), root.join(".tmp-mod-1"));
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(mods.join(old), b"old").unwrap();
        std::fs::write(tmp.join(new), bytes).unwrap();
        (root, mods, tmp.join(new))
    }

    fn fake_trash(p: &std::path::Path) -> Result<(), String> {
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }

    #[test]
    fn update_swaps_same_other_and_disabled_names() {
        for (tag, old, new, disabled, want) in [
            ("same", "a.jar", "a.jar", false, "a.jar"),
            ("other", "a-1.jar", "a-2.jar", false, "a-2.jar"),
            ("off-same", "a.jar.disabled", "a.jar", true, "a.jar.disabled"),
            ("off-other", "a-1.jar.disabled", "a-2.jar", true, "a-2.jar.disabled"),
        ] {
            let (root, mods, fresh) = swap_dirs(tag, old, new, b"new");
            assert_eq!(check_and_swap(&mods, &fresh, old, new, disabled, &fake_trash), Ok(None), "{tag}");
            let names: Vec<String> = std::fs::read_dir(&mods).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            assert_eq!(names, [want], "{tag}");
            assert_eq!(std::fs::read(mods.join(want)).unwrap(), b"new", "{tag}");
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn update_keeps_old_file_when_new_one_is_bad_or_cannot_replace() {
        let bad = crate::mods::malware::tests::infected_jar();
        for (tag, new) in [("bad-same", "a.jar"), ("bad-other", "b.jar")] {
            let (root, mods, fresh) = swap_dirs(tag, "a.jar", new, &bad);
            assert!(matches!(check_and_swap(&mods, &fresh, "a.jar", new, false, &fake_trash), Err(SwapError::Malware(_, true))), "{tag}");
            assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"old");
            assert!(!fresh.exists() && (new == "a.jar" || !mods.join(new).exists()), "{tag}");
            let _ = std::fs::remove_dir_all(&root);
        }
        // 옛 파일을 휴지통으로 못 보내면 덮지 않는다
        let (root, mods, fresh) = swap_dirs("locked", "a.jar", "a.jar", b"new");
        assert!(matches!(check_and_swap(&mods, &fresh, "a.jar", "a.jar", false, &|_| Err("x".into())), Err(SwapError::Failed(_))));
        assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"old");
        // 새 이름의 파일이 이미 있으면 덮지 않는다
        std::fs::write(mods.join("b.jar"), b"mine").unwrap();
        assert!(matches!(check_and_swap(&mods, &fresh, "a.jar", "b.jar", false, &fake_trash), Err(SwapError::Failed(_))));
        assert_eq!((std::fs::read(mods.join("a.jar")).unwrap(), std::fs::read(mods.join("b.jar")).unwrap()), (b"old".to_vec(), b"mine".to_vec()));
        // 새 파일을 옮기지 못하면 옛 파일을 되돌린다
        std::fs::remove_file(&fresh).unwrap();
        assert!(matches!(check_and_swap(&mods, &fresh, "a.jar", "a.jar", false, &fake_trash), Err(SwapError::Failed(_))));
        assert_eq!(std::fs::read(mods.join("a.jar")).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn loader_names_and_ids() {
        assert_eq!(loaders_of("quilt"), Some(vec!["quilt", "fabric"]));
        assert_eq!(loaders_of("forge"), Some(vec!["forge"]));
        assert!(loaders_of("vanilla").is_none());
        assert!(safe_mid("AANobbMI") && !safe_mid("../x") && !safe_mid("") && !safe_mid("a/b"));
    }

    #[test]
    fn picks_only_safe_files() {
        let sha = "b".repeat(40);
        let dir = std::path::Path::new("mods");
        let ok = json!({ "files": [{ "primary": true, "filename": "a-1.0.jar", "url": "https://cdn.modrinth.com/data/x/a.jar", "hashes": { "sha1": sha }, "size": 10 }] });
        assert_eq!(pick_file(&ok, dir, Kind::Mod).unwrap().0, "a-1.0.jar");
        // 팩은 .zip만, 모드는 .jar만
        let zip = json!({ "files": [{ "filename": "Pack 16x.zip", "url": "https://cdn.modrinth.com/data/x/p.zip", "hashes": { "sha1": sha } }] });
        assert_eq!(pick_file(&zip, dir, Kind::Resource).unwrap().0, "Pack 16x.zip");
        assert!(pick_file(&zip, dir, Kind::Mod).is_err() && pick_file(&ok, dir, Kind::Shader).is_err());
        assert!(safe_category("16x") && safe_category("path-tracing") && !safe_category("A b") && !safe_category("../x") && Kind::parse("mods") == Some(Kind::Mod) && Kind::parse("x").is_none());
        for bad in [
            json!({ "files": [{ "filename": "a.jar", "url": "https://evil.example/a.jar", "hashes": { "sha1": sha } }] }),
            json!({ "files": [{ "filename": "../a.jar", "url": "https://cdn.modrinth.com/a.jar", "hashes": { "sha1": sha } }] }),
            json!({ "files": [{ "filename": "a.zip", "url": "https://cdn.modrinth.com/a.zip", "hashes": { "sha1": sha } }] }),
            json!({ "files": [{ "filename": "a.jar", "url": "https://cdn.modrinth.com/a.jar", "hashes": {} }] }),
            json!({ "files": [{ "filename": "a.jar", "url": "https://cdn.modrinth.com/a.jar", "hashes": { "sha1": sha }, "size": 99999999999u64 }] }),
        ] {
            assert!(pick_file(&bad, dir, Kind::Mod).is_err());
        }
    }

    // 실제 서버 확인 (평소엔 건너뜀): cargo test live_find_mods -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_find_mods() {
        let inst = Instance { mc_version: "1.20.1".into(), loader: "fabric".into(), ..Default::default() };
        let loaders = loaders_of("fabric").unwrap();
        let vs = compatible_versions("AANobbMI", &inst, &loaders).await.unwrap(); // Sodium
        println!("sodium versions {}, newest {}", vs.len(), vs[0]["version_number"]);
        let (name, f) = pick_file(&vs[0], std::path::Path::new("mods"), Kind::Mod).unwrap();
        println!("{name} {} {:?}", f.url, f.size);
    }

    // 실제 서버 확인: 받기 → 빠진 의존 모드만 다시 받기 → 업데이트(켠 것·꺼 둔 것). 옛 파일은 진짜 휴지통으로 간다.
    // MYLAUNCHER_USER_DATA=임시폴더 cargo test live_repair_and_update -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_repair_and_update() {
        assert!(std::env::var_os("MYLAUNCHER_USER_DATA").is_some(), "MYLAUNCHER_USER_DATA를 임시 폴더로 정해 주세요");
        let inst = crate::game::instance::create("live repair", "1.20.1", "fabric", "0.16.14", None, None).unwrap();
        let dir = crate::game::instance::dir_of(&inst.id).join("mods");
        let jars = || {
            let mut n: Vec<String> = std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
            n.sort();
            n
        };
        let main = "PtjYWJkn"; // Sodium Extra (Sodium이 꼭 필요하다)
        let vs = compatible_versions(main, &inst, &loaders_of("fabric").unwrap()).await.unwrap();
        let (new, old) = (vs[0]["id"].as_str().unwrap().to_string(), vs[1]["id"].as_str().unwrap().to_string());
        let get_it = |v: String| inst_find_install("modrinth".into(), inst.id.clone(), "mods".into(), main.into(), v, None);
        let r = get_it(old.clone()).await;
        assert_eq!(r["ok"], true, "{r}");
        let first = jars();
        println!("처음: {first:?}");
        let main_file = first.iter().find(|n| n.contains("extra")).unwrap().clone();
        let dep = first.iter().find(|n| n.starts_with("sodium-") && !n.contains("extra")).unwrap().clone();
        // 의존 모드만 못 받은 상태를 흉내 낸다
        std::fs::remove_file(dir.join(&dep)).unwrap();
        let r = get_it(old.clone()).await;
        assert_eq!((r["ok"].as_bool(), r["depsOnly"].as_bool(), &r["added"]), (Some(true), Some(true), &json!([dep])), "{r}");
        assert_eq!(jars(), first);
        assert_eq!(get_it(old).await["error"], ALREADY);
        assert_eq!(get_it(new.clone()).await["error"], ALREADY);
        // 꺼 둔 모드를 업데이트하면 새 파일도 꺼져 있다
        let off = format!("{main_file}.disabled");
        std::fs::rename(dir.join(&main_file), dir.join(&off)).unwrap();
        let r = inst_mod_update(inst.id.clone(), off.clone(), new).await;
        assert_eq!(r["ok"], true, "{r}");
        println!("업데이트 뒤: {:?}", jars());
        assert!(!dir.join(&off).exists() && dir.join(format!("{}.disabled", r["updated"].as_str().unwrap())).is_file());
        let left = std::fs::read_dir(dir.parent().unwrap()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".tmp-mod-"));
        assert!(!left, "임시 폴더가 남았어요");
    }

    // 실제 서버 확인: 찾기 화면의 종류별 검색·버전 목록 (Modrinth). CurseForge는 열쇠가 있을 때만 결과가 나오므로 값만 찍는다.
    // cargo test live_find_screen -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_find_screen() {
        for kind in ["mods", "resourcepacks", "shaderpacks", "datapacks"] {
            let r = find_search("modrinth".into(), kind.into(), String::new(), 0, "downloads".into(), "1.20.1".into(), String::new(), vec![]).await;
            assert_eq!(r["ok"], true, "{kind}: {r}");
            let hits = r["hits"].as_array().or_else(|| r["results"].as_array()).cloned().unwrap_or_default();
            println!("{kind}: {} hits, keys {:?}", hits.len(), r.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()));
            assert!(!hits.is_empty(), "{kind}: 결과가 없어요");
            let id = hits[0]["id"].as_str().unwrap_or_default().to_string();
            let v = find_versions("modrinth".into(), kind.into(), id.clone(), "1.20.1".into(), String::new(), None).await;
            println!("  {id}: versions ok={} n={}", v["ok"], v["versions"].as_array().map_or(0, |a| a.len()));
            assert_eq!(v["ok"], true, "{kind}: {v}");
        }
        // CurseForge 아이콘: 작은 그림(thumbnailUrl)이 빈 모드도 큰 그림(url)으로 보인다 (Traveler's Lantern)
        let r = find_search("curseforge".into(), "mods".into(), "Traveler's Lantern".into(), 0, "relevance".into(), String::new(), String::new(), vec![]).await;
        if let Some(h) = r["hits"].as_array().and_then(|a| a.iter().find(|h| h["id"] == "1717907")) {
            println!("traveler's lantern icon: {}", h["icon"]);
            assert!(h["icon"].as_str().is_some_and(|u| u.starts_with("https://media.forgecdn.net/")), "{h}");
        } else {
            println!("traveler's lantern: 찾지 못함 {}", r["error"]);
        }
        // 쪽 넘기기: 두 번째 쪽은 첫 쪽과 다르고, 전체 수는 50보다 크다 (Sodium)
        for provider in ["modrinth", "curseforge"] {
            let id = if provider == "modrinth" { "AANobbMI" } else { "394468" };
            let a = find_versions(provider.into(), "mods".into(), id.into(), String::new(), String::new(), Some(0)).await;
            let b = find_versions(provider.into(), "mods".into(), id.into(), String::new(), String::new(), Some(1)).await;
            println!(
                "{provider} sodium: ok={} total={} page0={} page1={} {}",
                a["ok"],
                a["total"],
                a["versions"].as_array().map_or(0, |x| x.len()),
                b["versions"].as_array().map_or(0, |x| x.len()),
                a["error"].as_str().unwrap_or("")
            );
            if a["ok"] == true {
                assert!(a["total"].as_u64().unwrap_or(0) > 50, "{provider}: {a}");
                assert_ne!(a["versions"][0]["id"], b["versions"][0]["id"]);
            }
        }
        let p = crate::packs::packs_versions("curseforge".into(), "466901".into(), Some("1.20.1".into()), Some("fabric".into()), Some(1)).await;
        println!("curseforge prominence page1: ok={} total={} n={} {}", p["ok"], p["total"], p["versions"].as_array().map_or(0, |x| x.len()), p["error"].as_str().unwrap_or(""));
        for kind in ["mods", "datapacks", "worlds"] {
            let r = find_search("curseforge".into(), kind.into(), String::new(), 0, "downloads".into(), "1.20.1".into(), String::new(), vec![]).await;
            println!("curseforge {kind}: ok={} hits={} {}", r["ok"], r["hits"].as_array().map_or(0, |a| a.len()), r["error"].as_str().unwrap_or(""));
        }
    }
}
