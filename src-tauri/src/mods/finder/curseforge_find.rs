// 인스턴스 관리 화면의 "찾아서 받기" (CurseForge): 이 인스턴스에 맞는 모드·리소스 팩·셰이더 팩을 CurseForge에서 찾아 받는다.
// API 열쇠가 필요하다 (packs/curseforge.rs의 열쇠를 같이 쓴다. 열쇠가 없으면 안내만 한다). 받는 주소는 forgecdn(https)만, 지문(sha1)을 확인한다.
// 만든 사람이 외부 받기를 막은 파일은 Modrinth → 내 PC → CDN(packs/blocked.rs) 순서로 받아 보고, 안 되면 사이트 페이지를 열어 직접 받도록 안내한다. 모드는 꼭 필요한 의존 모드도 같이 받는다.
// 의존 모드가 이미 들어 있으면(꺼 둔 것·이름이 다른 것 포함) 받지 않는다: 파일 지문으로 CurseForge에 묻고, 그래도 모르는 것은 받은 뒤 modId로 본다. 고른 모드 자신은 파일 이름으로만 본다.
use crate::game::download::{self, DlFile};
use crate::game::instance::Instance;
use crate::mods::instance_mods::view_async;
use crate::mods::modrinth_find::{datapack_dir, editable, fail, file_name_ok, hash_jars, safe_category, step_for, target, Installed, Kind, Step};
use crate::packs::curseforge::{hash_of, logo_url, request, API, DOWNLOAD_HOSTS};
use crate::packs::{https_host_in, same};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use tokio_util::sync::CancellationToken;

const GAME_MINECRAFT: &str = "432";
const MAX_MODS_PER_INSTALL: usize = 25;

// 플러그인 서버(Paper·Spigot …)의 로더인지: CurseForge에서는 모드(6)가 아니라 Bukkit 플러그인(5) 분류에서 찾는다
fn is_plugin(kind: Kind, loader: &str) -> bool {
    kind == Kind::Mod && crate::game::server::paper::is_plugin_loader(loader)
}

const PLUGIN_CLASS: &str = "5";

fn class_id(kind: Kind, plugin: bool) -> &'static str {
    if plugin {
        return PLUGIN_CLASS;
    }
    match kind {
        Kind::Mod => "6",
        Kind::Resource => "12",
        Kind::Shader => "6552",
        Kind::Data => "6945",
        Kind::World => "17",
    }
}

// CurseForge의 modLoaderType (Quilt는 Fabric 모드도 쓰므로 Fabric으로 찾는다). 로더가 없으면 None.
fn loader_type(loader: &str) -> Option<&'static str> {
    match loader {
        "forge" => Some("1"),
        "fabric" | "quilt" => Some("4"),
        "neoforge" => Some("6"),
        _ => None,
    }
}

// 화면의 정렬 이름 → CurseForge sortField (1 추천, 2 인기, 3 업데이트, 6 받은 수, 11 출시일)
fn sort_field(sort: &str, has_query: bool) -> &'static str {
    match sort {
        "downloads" => "6",
        "follows" => "2",
        "newest" => "11",
        "updated" => "3",
        "name" => "4",
        "author" => "5",
        "category" => "7",
        "gameversion" => "8",
        "popularity" => "2",
        "relevance" => "1",
        _ if has_query => "1",
        _ => "6",
    }
}

// CurseForge의 id는 숫자뿐이다. 주소에 넣기 전에 검사한다.
fn safe_num(s: &str) -> bool {
    !s.is_empty() && s.len() <= 10 && s.chars().all(|c| c.is_ascii_digit())
}

fn need_key() -> Option<Value> {
    crate::packs::curseforge::key().is_none().then(|| fail("지금은 CurseForge를 쓸 수 없어요. 새 런처를 받거나 런처를 준 사람에게 알려 주세요."))
}

pub(in crate::mods) async fn categories(kind: Kind, plugin: bool) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let url = format!("{API}/categories?gameId={GAME_MINECRAFT}&classId={}", class_id(kind, plugin && kind == Kind::Mod));
    match request(&url, None).await {
        Err(e) => fail(e),
        Ok(v) => {
            // 최상위 분류(바로 아래 분류)만 보여 준다. 분류 자체(class)는 뺀다.
            let list: Vec<Value> =
                v["data"].as_array().into_iter().flatten().filter(|c| c["isClass"] != true).filter_map(|c| Some(json!({ "id": c["id"].as_u64()?.to_string(), "name": c["name"].as_str()? }))).collect();
            json!({ "ok": true, "categories": list })
        }
    }
}

pub(in crate::mods) async fn search(id: &str, kind: Kind, query: &str, offset: u32, sort: &str, categories: &[String]) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let (inst, _, _) = match target(id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    search_run(kind, query, offset, sort, &inst.mc_version, &inst.loader, categories).await
}

// 마인크래프트 버전(mc)·모드 로더(loader)로 찾는다. 빈 값은 그 조건을 쓰지 않는다. 로더는 모드만 쓴다.
pub(in crate::mods) async fn search_run(kind: Kind, query: &str, offset: u32, sort: &str, mc: &str, loader: &str, categories: &[String]) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    // CurseForge는 분류를 하나만 고른다 (둘 이상 보내도 첫 번째만 쓴다)
    if categories.len() > 8 || !categories.iter().all(|c| safe_num(c) || safe_category(c)) {
        return fail("분류 이름이 올바르지 않아요.");
    }
    let q: String = query.chars().filter(|c| !c.is_control()).take(100).collect();
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", GAME_MINECRAFT.into()),
        ("classId", class_id(kind, is_plugin(kind, loader)).into()),
        ("searchFilter", q.clone()),
        ("sortField", sort_field(sort, !q.trim().is_empty()).into()),
        ("sortOrder", if matches!(sort, "name" | "author") { "asc" } else { "desc" }.into()),
        ("pageSize", "20".into()),
        ("index", offset.min(9_980).to_string()),
    ];
    if !mc.is_empty() {
        params.push(("gameVersion", mc.to_string()));
    }
    if kind == Kind::Mod {
        if let Some(t) = loader_type(loader) {
            params.push(("modLoaderType", t.into()));
        }
    }
    if let Some(c) = categories.iter().find(|c| safe_num(c)) {
        params.push(("categoryId", c.clone()));
    }
    let url = match url::Url::parse_with_params(&format!("{API}/mods/search"), &params) {
        Ok(u) => u,
        Err(e) => return fail(e.to_string()),
    };
    match request(url.as_str(), None).await {
        Err(e) => fail(e),
        Ok(v) => {
            let hits: Vec<Value> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|h| {
                    let tags: Vec<&str> = h["categories"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect();
                    Some(json!({ "id": h["id"].as_u64()?.to_string(), "title": h["name"], "description": h["summary"], "icon": logo_url(&h["logo"]), "downloads": h["downloadCount"], "author": h["authors"][0]["name"], "authorId": h["authors"][0]["id"].as_u64().map(|i| i.to_string()), "tags": tags, "updated": h["dateModified"] }))
                })
                .collect();
            json!({ "ok": true, "hits": hits, "total": v["pagination"]["totalCount"] })
        }
    }
}

// 파일의 로더 이름들 (gameVersions에는 마인크래프트 버전과 로더 이름이 섞여 있다)
fn file_loaders(f: &Value) -> Vec<String> {
    f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|v| !v.chars().next().is_some_and(|c| c.is_ascii_digit())).map(|v| v.to_lowercase()).collect()
}

// 이 인스턴스에 맞는 파일인지: 마인크래프트 버전이 맞고, 모드는 로더도 맞아야 한다
fn file_compatible(f: &Value, inst: &Instance, kind: Kind) -> bool {
    // 로더가 없는 바닐라 인스턴스에는 모드가 맞지 않는다 (플러그인 서버는 로더가 있다)
    (kind != Kind::Mod || loader_type(&inst.loader).is_some() || is_plugin(kind, &inst.loader)) && file_matches(f, &inst.mc_version, &inst.loader, kind)
}

// 마인크래프트 버전과 (모드는) 모드 로더가 맞는지. 빈 값은 그 조건을 보지 않는다.
pub(in crate::mods) fn file_matches(f: &Value, mc_version: &str, loader: &str, kind: Kind) -> bool {
    let mc = mc_version.is_empty() || f["gameVersions"].as_array().is_some_and(|g| g.iter().any(|v| v == mc_version));
    // 플러그인(Bukkit) 파일은 로더 이름이 없고 마인크래프트 버전만 맞으면 된다
    if kind != Kind::Mod || loader.is_empty() || is_plugin(kind, loader) {
        return mc;
    }
    let loaders = file_loaders(f);
    let want: &[&str] = match loader {
        "forge" => &["forge"],
        "neoforge" => &["neoforge"],
        "fabric" => &["fabric"],
        "quilt" => &["quilt", "fabric"],
        _ => &[],
    };
    mc && loaders.iter().any(|l| want.contains(&l.as_str()))
}

fn release_type(f: &Value) -> &'static str {
    match f["releaseType"].as_u64() {
        Some(2) => "beta",
        Some(3) => "alpha",
        _ => "release",
    }
}

// 이 인스턴스에 맞는 파일 목록 (최신 순). page쪽(50개씩)과 사이트가 알려 준 전체 수
async fn compatible_files(project_id: &str, inst: &Instance, kind: Kind, page: u32) -> Result<(Vec<Value>, u64), String> {
    files_for(project_id, &inst.mc_version, &inst.loader, kind, page, |f| file_compatible(f, inst, kind)).await
}

// 마인크래프트 버전·로더로 거른 파일 목록 (최신 순). 빈 값은 거르지 않는다. page쪽(50개씩)과 사이트가 알려 준 전체 수
pub(in crate::mods) async fn files_for(project_id: &str, mc: &str, loader: &str, kind: Kind, page: u32, keep: impl Fn(&Value) -> bool) -> Result<(Vec<Value>, u64), String> {
    let mut url = format!("{API}/mods/{project_id}/files?pageSize={}&index={}", crate::packs::VERSION_PAGE, crate::packs::page_index(page));
    if !mc.is_empty() {
        url.push_str(&format!("&gameVersion={mc}"));
    }
    if kind == Kind::Mod {
        if let Some(t) = loader_type(loader) {
            url.push_str(&format!("&modLoaderType={t}"));
        }
    }
    let v = request(&url, None).await?;
    let total = v["pagination"]["totalCount"].as_u64().unwrap_or(0);
    let mut list: Vec<Value> = v["data"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| keep(f)).collect();
    list.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    Ok((list, total))
}

pub(in crate::mods) async fn versions(id: &str, kind: Kind, project_id: &str, page: u32) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    let (inst, _, _) = match target(id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_num(project_id) {
        return fail("정보가 올바르지 않아요.");
    }
    versions_out(compatible_files(project_id, &inst, kind, page).await)
}

// 인스턴스 없이 버전 목록 (찾기 화면)
pub(in crate::mods) async fn versions_run(kind: Kind, project_id: &str, mc: &str, loader: &str, page: u32) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    if !safe_num(project_id) {
        return fail("정보가 올바르지 않아요.");
    }
    versions_out(files_for(project_id, mc, loader, kind, page, |f| file_matches(f, mc, loader, kind)).await)
}

fn versions_out(files: Result<(Vec<Value>, u64), String>) -> Value {
    match files {
        Err(e) => fail(e),
        Ok((list, total)) => {
            let rows: Vec<Value> = list
                .iter()
                .take(50)
                .filter_map(|f| {
                    let mc: Vec<&str> = f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).collect();
                    Some(json!({ "id": f["id"].as_u64()?.to_string(), "name": f["displayName"], "number": f["displayName"], "type": release_type(f), "date": f["fileDate"], "mc": mc, "loaders": file_loaders(f).into_iter().filter(|l| ["forge", "neoforge", "fabric", "quilt"].contains(&l.as_str())).collect::<Vec<_>>(), "downloads": f["downloadCount"], "sha1": hash_of(f) }))
                })
                .collect();
            json!({ "ok": true, "versions": rows, "total": total })
        }
    }
}

// 파일 하나에서 받을 것: (파일 이름, 받기 정보). 만든 사람이 외부 받기를 막은 파일(downloadUrl 없음)은 Blocked.
pub(in crate::mods) enum Pick {
    Blocked,
    Bad(String),
}

pub(in crate::mods) fn pick_file(f: &Value, dir: &Path, kind: Kind) -> Result<(String, DlFile), Pick> {
    let name = f["fileName"].as_str().unwrap_or("");
    if !file_name_ok(kind, name) {
        return Err(Pick::Bad(format!("{} 파일이 아니에요: {name}", kind.label())));
    }
    let Some(url) = f["downloadUrl"].as_str() else { return Err(Pick::Blocked) };
    if !https_host_in(url, &DOWNLOAD_HOSTS) {
        return Err(Pick::Bad("받는 주소가 올바르지 않아요.".into()));
    }
    let sha1 = hash_of(f).ok_or_else(|| Pick::Bad("파일 지문(sha1)이 없어요.".into()))?;
    let size = f["fileLength"].as_u64();
    if size.is_some_and(|s| s > kind.max_bytes()) {
        return Err(Pick::Bad("파일이 너무 커요.".into()));
    }
    Ok((name.to_string(), DlFile { url: url.into(), path: dir.join(name), sha1: Some(sha1), size }))
}

// 받기가 막힌 CurseForge 파일과 지문(sha1)이 똑같은 파일을 Modrinth(cdn.modrinth.com)에서 찾는다. 없으면 None.
async fn modrinth_copy(f: &Value, dir: &Path, kind: Kind) -> Option<(String, DlFile)> {
    let name = f["fileName"].as_str()?;
    let sha1 = hash_of(f)?;
    let size = f["fileLength"].as_u64();
    if size.is_some_and(|s| s > kind.max_bytes()) {
        return None;
    }
    let url = crate::packs::modrinth::urls_by_sha1(std::slice::from_ref(&sha1)).await.remove(&sha1)?;
    Some((name.to_string(), DlFile { url, path: dir.join(name), sha1: Some(sha1), size }))
}

// Modrinth에도 없는 막힌 파일: 내 PC의 똑같은 파일이나 CDN에서 받을 정보 (지문을 모르거나 너무 크면 None)
fn blocked_file(f: &Value, dir: &Path, kind: Kind) -> Option<(String, DlFile)> {
    // 데이터 팩은 월드 안 폴더라 내 PC·CDN 찾기의 폴더 규칙(인스턴스 폴더 바로 아래)과 맞지 않는다
    if kind == Kind::Data {
        return None;
    }
    let name = f["fileName"].as_str().filter(|n| file_name_ok(kind, n))?;
    let sha1 = hash_of(f)?;
    let size = f["fileLength"].as_u64().filter(|s| *s <= kind.max_bytes())?;
    Some((name.to_string(), DlFile { url: crate::packs::blocked::cdn_url(f).unwrap_or_default(), path: dir.join(name), sha1: Some(sha1), size: Some(size) }))
}

const BLOCKED_MSG: &str = "만든 사람이 런처에서 받는 것을 막아 두었어요. CurseForge 페이지에서 직접 받은 뒤 '파일 추가'로 넣어 주세요.";

// 막힌 파일의 사이트 페이지 주소 (열 수 있는 주소는 www.curseforge.com만)
async fn page_url(project_id: &str) -> Option<String> {
    let v = request(&format!("{API}/mods/{project_id}"), None).await.ok()?;
    v["data"]["links"]["websiteUrl"].as_str().filter(|u| https_host_in(u, &["www.curseforge.com"])).map(String::from)
}

async fn blocked_fail(project_id: &str) -> Value {
    let mut r = fail(BLOCKED_MSG);
    if let Some(u) = page_url(project_id).await {
        r["openUrl"] = u.into();
    }
    r
}

// 파일에 적힌 마인크래프트 버전들 중 가장 새 것 (정식 버전 모양만 본다. 못 알아내면 None)
pub(in crate::mods) fn world_mc(f: &Value) -> Option<String> {
    use crate::core::version::{compare_versions, parse_version_text};
    f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter_map(parse_version_text).max_by(|a, b| compare_versions(a, b))
}

// 월드의 버전 규칙: 인스턴스가 같거나 더 새 버전이면 넣을 수 있다 (더 새 버전은 화면이 먼저 확인을 받는다). 더 옛 버전은 거부. 버전을 모르면 넣을 수 있다.
pub(in crate::mods) fn world_version_ok(world: Option<&str>, inst_mc: &str) -> Result<(), String> {
    use crate::core::version::{compare_versions, parse_version_text};
    let (Some(w), Some(i)) = (world, parse_version_text(inst_mc)) else { return Ok(()) };
    if compare_versions(&i, w) == std::cmp::Ordering::Less {
        return Err(format!("이 월드는 마인크래프트 {w}용이에요. 이 인스턴스({inst_mc})는 월드보다 옛 버전이라 열면 월드가 망가질 수 있어서 넣지 않아요."));
    }
    Ok(())
}

// 월드 받기: zip을 임시 폴더에 받아 풀고 검사한 뒤 saves로 옮긴다 (mods/finder/world_zip.rs). 같은 이름의 월드는 덮어쓰지 않고 `이름 (2)`로.
async fn install_world(id: &str, project_id: &str, file_id: &str) -> Value {
    let (inst, _, saves) = match editable(id, Kind::World) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if !safe_num(project_id) || !safe_num(file_id) {
        return fail("정보가 올바르지 않아요.");
    }
    let file = match request(&format!("{API}/mods/{project_id}/files/{file_id}"), None).await {
        Ok(v) => v["data"].clone(),
        Err(e) => return fail(e),
    };
    if file["modId"].as_u64().map(|m| m.to_string()).as_deref() != Some(project_id) {
        return fail("이 파일의 정보를 받지 못했어요.");
    }
    let wmc = world_mc(&file);
    if let Err(e) = world_version_ok(wmc.as_deref(), &inst.mc_version) {
        return fail(e);
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let tmp = crate::game::server::content::dir_of(id).join(format!(".tmp-world-{stamp}"));
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        return fail(format!("임시 폴더를 만들지 못했어요. ({e})"));
    }
    let clean = |tmp: &Path| {
        let _ = std::fs::remove_dir_all(tmp);
    };
    let (name, dl) = match pick_file(&file, &tmp, Kind::World) {
        Ok(x) => x,
        Err(Pick::Blocked) => {
            clean(&tmp);
            return blocked_fail(project_id).await;
        }
        Err(Pick::Bad(e)) => {
            clean(&tmp);
            return fail(e);
        }
    };
    if let Err(e) = download::download_curseforge_soon(vec![dl], "월드 받는 중", CancellationToken::new(), &|_| {}).await {
        clean(&tmp);
        return fail(e);
    }
    let (zip, stem, t2) = (tmp.join(&name), name.trim_end_matches(".zip").to_string(), tmp.clone());
    let saves2 = saves.clone();
    let server = crate::game::server::content::server_id(id).is_some();
    let placed = tauri::async_runtime::spawn_blocking(move || crate::mods::world_zip::install_zip(&zip, &stem, &saves, server, &t2)).await.unwrap_or_else(|_| Err("월드를 푸는 중 멈췄어요.".into()));
    clean(&tmp);
    match placed {
        Err(e) => fail(e),
        Ok(world) => {
            let mut warnings: Vec<String> = vec![];
            if wmc.is_none() {
                warnings.push("월드의 마인크래프트 버전을 알 수 없어요. 열어 보고 이상하면 백업에서 되돌리세요.".into());
            } else if wmc.as_deref() != Some(inst.mc_version.as_str()) {
                warnings.push(format!("이 월드는 {}용이에요. 처음 열면 {}으로 바뀌고 그 뒤에는 옛 버전에서 열 수 없어요.", wmc.unwrap_or_default(), inst.mc_version));
            }
            // 월드의 level.dat에서 만든 모드를 읽어 이 인스턴스에 없는 것을 알린다 (game/safety/world_check.rs). 읽지 못하면 예전 안내.
            let (dir, iid, mc) = (saves2.join(&world), inst.id.clone(), inst.mc_version.clone());
            let found = tauri::async_runtime::spawn_blocking(move || crate::game::world_check::warnings_for(&dir, &iid, &mc)).await.unwrap_or_default();
            if !found.is_empty() {
                warnings.extend(found);
            } else if file_loaders(&file).iter().any(|l| ["forge", "neoforge", "fabric", "quilt"].contains(&l.as_str())) {
                warnings.push("모드로 만든 월드예요. 같은 모드가 없으면 모드 블록이 사라져요.".into());
            }
            json!({ "ok": true, "added": [world], "skipped": [], "warnings": warnings })
        }
    }
}

// 들어 있는 모드(켜 둔 것·꺼 둔 것): 모드 번호 → 파일 번호들. 못 알아내면 받기 기록만 (그러면 받은 뒤 modId로 한 번 더 본다)
async fn installed_mods(id: &str, dir: &Path) -> Installed {
    let names: Vec<String> = hash_jars(dir.to_path_buf()).await.into_iter().map(|h| h.0).collect();
    let d = dir.to_path_buf();
    let prints = tauri::async_runtime::spawn_blocking(move || crate::mods::online::prints(&d, &names)).await.unwrap_or_default();
    let prints: Vec<u32> = prints.into_values().collect();
    let found = if prints.is_empty() { None } else { crate::mods::online::curse_files(&prints).await };
    installed_from(&found.unwrap_or_default(), &crate::mods::online::got_ids(id, Kind::Mod.dir_name(), dir, "curseforge"))
}

fn installed_from(found: &[(u32, u64, u64)], got: &[String]) -> Installed {
    let mut out = Installed::new();
    for (_, project, file) in found {
        out.entry(project.to_string()).or_default().push(file.to_string());
    }
    for project in got {
        out.entry(project.clone()).or_insert_with(|| vec![String::new()]); // 파일 번호는 모른다
    }
    out
}

pub(in crate::mods) async fn install(id: &str, kind: Kind, project_id: &str, file_id: &str, world: Option<&str>) -> Value {
    if let Some(e) = need_key() {
        return e;
    }
    if kind == Kind::World {
        return install_world(id, project_id, file_id).await;
    }
    let (inst, _, mut dir) = match editable(id, kind) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    if kind == Kind::Data {
        dir = match datapack_dir(id, world) {
            Ok(d) => d,
            Err(e) => return fail(e),
        };
    }
    if !safe_num(project_id) || !safe_num(file_id) {
        return fail("정보가 올바르지 않아요.");
    }
    let mut plan: Vec<(String, DlFile)> = vec![];
    let mut main_url = String::new(); // 고른 파일의 받는 주소
    let mut extra: Vec<(String, String, DlFile)> = vec![]; // 막힌 파일: (모드 번호, 이름, 받기 정보)
    let mut from: Vec<(String, String)> = vec![]; // 파일 이름 → 모드 번호 (받기 기록)
    let mut notes: Vec<String> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: Vec<(String, Option<String>)> = vec![(project_id.to_string(), Some(file_id.to_string()))];
    let here = |name: &str| dir.join(name).exists() || dir.join(format!("{name}.disabled")).exists();
    // 이 파일의 필수 의존 모드들
    let needed = |file: &Value| -> Vec<(String, Option<String>)> {
        let deps = file["dependencies"].as_array().into_iter().flatten().filter(|d| d["relationType"] == 3);
        deps.filter_map(|d| d["modId"].as_u64()).map(|m| (m.to_string(), None)).collect()
    };
    let mut installed: Option<Installed> = None; // 의존 모드가 있을 때만 알아본다
    let mut repair = false; // 고른 파일은 이미 있어서 빠진 의존 모드만 채우는 중
    while let Some((pid, fid)) = queue.pop() {
        if !seen.insert(pid.clone()) {
            continue;
        }
        if pid != project_id && installed.is_none() {
            installed = Some(installed_mods(id, &dir).await);
        }
        // have: 이미 들어 있어 받지 않고, 그 모드의 필수 의존 모드만 살핀다
        let (have, fid) = match installed.as_ref().filter(|_| pid != project_id).map(|i| step_for(i, &pid, repair)) {
            None | Some(Step::Download) => (false, fid),
            Some(Step::Follow(f)) => (true, Some(f).filter(|f| safe_num(f) && f != "0")),
            Some(Step::Skip) => continue,
        };
        if seen.len() > MAX_MODS_PER_INSTALL * 4 {
            notes.push("의존 모드가 너무 많아 일부는 받지 않았어요".into());
            break;
        }
        if plan.len() + extra.len() >= MAX_MODS_PER_INSTALL {
            notes.push("의존 모드가 너무 많아 일부는 받지 않았어요".into());
            break;
        }
        let main = pid == project_id;
        let file = match fid {
            Some(f) => request(&format!("{API}/mods/{pid}/files/{f}"), None).await.ok().map(|v| v["data"].clone()),
            None => compatible_files(&pid, &inst, kind, 0).await.ok().and_then(|(l, _)| l.iter().find(|f| f["releaseType"] == 1).or(l.first()).cloned()),
        };
        let Some(file) = file.filter(|f| f["modId"].as_u64().map(|m| m.to_string()).as_deref() == Some(pid.as_str())) else {
            if main {
                return fail("이 파일의 정보를 받지 못했어요.");
            }
            notes.push(format!("의존 모드 {pid}: 이 인스턴스에 맞는 파일을 찾지 못했어요"));
            continue;
        };
        if !have && !file_compatible(&file, &inst, kind) {
            if main {
                return fail("이 인스턴스의 마인크래프트 버전·모드 로더와 맞지 않는 파일이에요.");
            }
            notes.push(format!("의존 모드 {pid}: 이 인스턴스와 맞지 않아요"));
            continue;
        }
        if have {
            queue.extend(needed(&file));
            continue;
        }
        // 받기가 막힌 파일은 Modrinth에 지문이 똑같은 파일이 있으면 그쪽에서 받는다
        let picked = match pick_file(&file, &dir, kind) {
            Err(Pick::Blocked) => match modrinth_copy(&file, &dir, kind).await {
                Some(p) => Ok(p),
                None => Err(Pick::Blocked),
            },
            r => r,
        };
        match picked {
            Ok((name, f)) => {
                if main {
                    main_url = f.url.clone();
                    repair = here(&name);
                }
                from.push((name.clone(), pid.clone()));
                plan.push((name, f));
            }
            Err(Pick::Blocked) => match blocked_file(&file, &dir, kind) {
                Some((name, f)) => {
                    repair |= main && here(&name);
                    from.push((name.clone(), pid.clone()));
                    extra.push((pid.clone(), name, f));
                }
                None if main => return blocked_fail(&pid).await,
                None => notes.push(format!("의존 모드 {pid}: {BLOCKED_MSG}")),
            },
            Err(Pick::Bad(e)) if main => return fail(e),
            Err(Pick::Bad(e)) => notes.push(format!("의존 모드 {pid}: {e}")),
        }
        // 꼭 필요한 의존 모드(relationType 3)는 모드일 때만 따라간다
        if kind == Kind::Mod {
            queue.extend(needed(&file));
        }
    }
    // 받기 전에 들어 있던 모드들의 이름표: 지문으로 못 알아본 의존 모드를 받은 뒤 한 번 더 본다
    let before = if kind == Kind::Mod && plan.len() + extra.len() > 1 { same::scan(&dir, &inst.mc_version, &inst.loader, &|_| false, &|_| false) } else { vec![] };
    // 같은 이름의 파일이 이미 있으면 받지 않는다 (모드는 꺼 둔 파일 포함)
    let mut files = vec![];
    let mut names = vec![];
    let mut main_had = false; // 고른 파일은 이미 있고 빠진 것만 받는 중
    for (name, f) in plan {
        if f.path.exists() || dir.join(format!("{name}.disabled")).exists() {
            main_had |= f.url == main_url;
            notes.push(format!("{name}: 같은 이름의 파일이 이미 있어요"));
        } else {
            names.push(name);
            files.push(f);
        }
    }
    // 막힌 파일을 먼저 받아 본다: 고른 파일(맨 앞)을 못 받으면 의존 모드도 받지 않고 멈춘다
    let mut blocked_main = false;
    let sub = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let index = if extra.is_empty() {
        Default::default()
    } else {
        let folders = vec![sub.clone()];
        tauri::async_runtime::spawn_blocking(move || crate::packs::blocked::build_index(&folders)).await.unwrap_or_default()
    };
    for (pid, name, f) in extra {
        if f.path.exists() || dir.join(format!("{name}.disabled")).exists() {
            notes.push(format!("{name}: 같은 이름의 파일이 이미 있어요"));
            continue;
        }
        match crate::packs::blocked::get(&f, &sub, &CancellationToken::new(), &index).await {
            Ok(()) => names.push(name),
            Err(_) if pid == project_id => {
                blocked_main = true;
                break;
            }
            Err(_) => notes.push(format!("의존 모드 {pid}: {BLOCKED_MSG}")),
        }
    }
    if blocked_main {
        check_mods(id, kind, &dir, &mut names).await;
        return blocked_fail(project_id).await;
    }
    if names.is_empty() && !notes.is_empty() {
        return fail(notes.join(" / "));
    }
    if kind == Kind::Data {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return fail(format!("데이터 팩 폴더를 만들지 못했어요. ({e})"));
        }
    }
    let got = download::download_curseforge_soon(files, "받는 중", CancellationToken::new(), &|_| {}).await;
    // 일부만 받고 실패해도 받은 모드는 검사한다
    notes.extend(check_mods(id, kind, &dir, &mut names).await);
    let deps: Vec<String> = names.iter().filter(|n| from.iter().any(|(f, pid)| f == *n && pid != project_id)).cloned().collect();
    let twice = same::drop_added(&dir, &before, &deps, &inst.mc_version, &inst.loader);
    names.retain(|n| !twice.contains(n));
    notes.extend(twice.iter().map(|n| format!("{n}: 같은 모드가 이미 들어 있어요")));
    if let Err(e) = got {
        return fail(e);
    }
    if kind == Kind::Data {
        return json!({ "ok": true, "added": names, "skipped": notes });
    }
    from.retain(|(n, _)| names.contains(n));
    crate::mods::online::remember(id, kind.dir_name(), &dir, "curseforge", &from);
    let mut r = if kind == Kind::Mod { view_async(id.to_string(), dir).await } else { crate::mods::instance_packs::view(&dir) };
    r["added"] = json!(names);
    r["depsOnly"] = json!(main_had);
    r["skipped"] = json!(notes);
    r
}

// 받은 모드의 악성코드 흔적 검사 (모드일 때만). 찾은 것은 names에서 빼고, 건너뜀에 적을 글을 돌려준다.
async fn check_mods(id: &str, kind: Kind, dir: &Path, names: &mut Vec<String>) -> Vec<String> {
    if kind != Kind::Mod {
        return vec![];
    }
    let found = crate::mods::malware::check_downloaded(id, names.iter().map(|n| dir.join(n)).collect()).await;
    crate::mods::malware::drop_found(names, &found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, url: Value) -> Value {
        json!({ "fileName": name, "downloadUrl": url, "hashes": [{ "algo": 1, "value": "c".repeat(40) }], "fileLength": 10, "gameVersions": ["1.20.1", "Fabric"], "modId": 5, "releaseType": 1 })
    }

    #[test]
    fn picks_files_and_reports_blocked() {
        let dir = Path::new("mods");
        let ok = file("a.jar", json!("https://edge.forgecdn.net/files/1/2/a.jar"));
        assert_eq!(pick_file(&ok, dir, Kind::Mod).ok().unwrap().0, "a.jar");
        assert!(matches!(pick_file(&file("a.jar", Value::Null), dir, Kind::Mod), Err(Pick::Blocked)));
        assert_eq!(blocked_file(&file("a.jar", Value::Null), dir, Kind::Mod).unwrap().0, "a.jar");
        assert!(blocked_file(&file("../a.jar", Value::Null), dir, Kind::Mod).is_none() && blocked_file(&json!({ "fileName": "a.jar", "fileLength": 1 }), dir, Kind::Mod).is_none());
        assert!(matches!(pick_file(&file("a.jar", json!("https://evil.example/a.jar")), dir, Kind::Mod), Err(Pick::Bad(_))));
        assert!(matches!(pick_file(&file("../a.jar", json!("https://edge.forgecdn.net/a.jar")), dir, Kind::Mod), Err(Pick::Bad(_))));
        assert!(matches!(pick_file(&file("a.zip", json!("https://edge.forgecdn.net/a.zip")), dir, Kind::Mod), Err(Pick::Bad(_))));
        assert!(pick_file(&file("Pack.zip", json!("https://mediafilez.forgecdn.net/a.zip")), dir, Kind::Resource).is_ok());
    }

    // B1: 이미 들어 있는 의존 모드(파일 이름이 달라도, 꺼 두었어도)는 받지 않는다. 빠진 것을 채우는 중이면 그 뒤의 의존 모드만 살핀다
    #[test]
    fn installed_dependencies_are_not_downloaded_again() {
        let installed = installed_from(&[(11, 306612, 77), (12, 306612, 78)], &["238222".into(), "306612".into()]);
        assert_eq!(step_for(&installed, "999", false), Step::Download);
        assert_eq!(step_for(&installed, "306612", false), Step::Skip);
        assert_eq!(step_for(&installed, "238222", false), Step::Skip);
        assert_eq!(step_for(&installed, "306612", true), Step::Follow("77".into()));
        assert_eq!(step_for(&Installed::new(), "306612", false), Step::Download);
        // 못 알아냈으면 받는다
    }

    // B1: 지문으로 못 알아본 것(다른 사이트에서 받은 파일)은 받은 뒤 modId로 알아보고 방금 받은 쪽만 지운다
    #[test]
    fn downloaded_dependency_with_a_known_mod_id_is_dropped() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("mlw-cfdep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        let put = |name: &str, id: &str, nested: bool| {
            let mut z = zip::ZipWriter::new(std::fs::File::create(d.join("mods").join(name)).unwrap());
            let opt = zip::write::SimpleFileOptions::default();
            if !id.is_empty() {
                z.start_file("fabric.mod.json", opt).unwrap();
                z.write_all(json!({ "id": id, "version": "1" }).to_string().as_bytes()).unwrap();
            }
            if nested {
                z.start_file("META-INF/jars/lib2.jar", opt).unwrap();
                z.write_all(b"x").unwrap();
            }
            z.finish().unwrap();
        };
        put("lib-modrinth.jar.disabled", "lib", false);
        put("noid.jar", "", false);
        let before = same::scan(&d.join("mods"), "1.20.1", "fabric", &|_| false, &|_| false);
        for (n, id) in [("lib-cf.jar", "lib"), ("other.jar", "other"), ("noid-2.jar", "")] {
            put(n, id, n == "lib-cf.jar");
        }
        let got = ["lib-cf.jar", "other.jar", "noid-2.jar"].map(String::from);
        assert_eq!(same::drop_added(&d.join("mods"), &before, &got, "1.20.1", "fabric"), ["lib-cf.jar"]);
        let mut left: Vec<String> = std::fs::read_dir(d.join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["lib-modrinth.jar.disabled", "noid-2.jar", "noid.jar", "other.jar"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn compatibility_and_sorting() {
        let inst = Instance { mc_version: "1.20.1".into(), loader: "quilt".into(), ..Default::default() };
        let f = file("a.jar", Value::Null);
        assert!(file_compatible(&f, &inst, Kind::Mod)); // Quilt는 Fabric 모드도 쓴다
        assert!(!file_compatible(&f, &Instance { mc_version: "1.19.4".into(), ..inst.clone() }, Kind::Mod));
        assert!(!file_compatible(&f, &Instance { loader: "forge".into(), ..inst.clone() }, Kind::Mod));
        assert!(file_compatible(&f, &Instance { loader: "vanilla".into(), ..inst.clone() }, Kind::Resource)); // 팩은 로더를 보지 않는다
        assert_eq!((sort_field("downloads", false), sort_field("", true), sort_field("", false), sort_field("newest", true)), ("6", "1", "6", "11"));
        assert_eq!(
            (sort_field("name", false), sort_field("author", false), sort_field("category", false), sort_field("gameversion", false), sort_field("popularity", false)),
            ("4", "5", "7", "8", "2")
        );
        assert!(safe_num("123") && !safe_num("12a") && !safe_num(""));
        assert_eq!((loader_type("quilt"), loader_type("neoforge"), loader_type("vanilla")), (Some("4"), Some("6"), None));
        // 플러그인 서버: Bukkit 플러그인 분류(5), 로더 이름 없이 마인크래프트 버전만 본다
        assert_eq!(
            (class_id(Kind::Mod, is_plugin(Kind::Mod, "paper")), class_id(Kind::Mod, is_plugin(Kind::Mod, "forge")), class_id(Kind::Resource, is_plugin(Kind::Resource, "paper"))),
            ("5", "6", "12")
        );
        let bukkit = json!({ "gameVersions": ["1.20.1", "Bukkit"] });
        assert!(file_matches(&bukkit, "1.20.1", "purpur", Kind::Mod) && !file_matches(&bukkit, "1.19.4", "purpur", Kind::Mod) && !file_matches(&bukkit, "1.20.1", "forge", Kind::Mod));
    }
}

#[cfg(test)]
mod world_tests {
    use super::*;

    #[test]
    fn world_version_rules() {
        let f = json!({ "gameVersions": ["1.20.1", "1.19.2", "Forge"] });
        assert_eq!(world_mc(&f).as_deref(), Some("1.20.1")); // 여러 버전이면 가장 새 것
        assert_eq!(world_mc(&json!({ "gameVersions": ["Fabric"] })), None);
        // 같은 버전·더 새 버전 인스턴스는 넣을 수 있고, 더 옛 버전은 거부, 모르면 허용
        assert!(world_version_ok(Some("1.20.1"), "1.20.1").is_ok());
        assert!(world_version_ok(Some("1.19.2"), "1.20.1").is_ok());
        assert!(world_version_ok(Some("26.3"), "1.20.1").is_err());
        assert!(world_version_ok(Some("1.20.1"), "1.19.4").is_err());
        assert!(world_version_ok(None, "1.19.4").is_ok());
        assert!(world_version_ok(Some("1.20.1"), "23w31a").is_ok()); // 스냅샷은 비교하지 않는다
    }
}
