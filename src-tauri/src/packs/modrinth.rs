// Modrinth: 모드팩 검색·버전 목록·.mrpack 읽기. API 열쇠가 필요 없다.
// .mrpack 규격: https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack
use super::{https_host_in, is_sha1, safe_rel, Archive, PackFile, Plan, MAX_API_BYTES};
use crate::core::http;
use crate::game::download::DlFile;
use crate::game::instance::{safe_version, PackSource};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

pub const API: &str = "https://api.modrinth.com/v2";
const API_V3: &str = "https://api.modrinth.com/v3"; // 단체(organization)는 v2에 없다
                                                    // 규격이 허용하는 받기 서버
pub const DOWNLOAD_HOSTS: [&str; 4] = ["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"];

pub async fn get(url: &str) -> Result<Value, String> {
    http::get_json_limited(&http::client(), url, MAX_API_BYTES, Duration::from_secs(20)).await.map_err(|e| format!("Modrinth에서 받지 못했어요. ({e})"))
}

pub async fn search(query: &str, offset: u32, f: &super::Filters) -> Result<Value, String> {
    // 정렬이 비어 있으면 검색어가 있을 때 관련성순, 없으면 받은 수순. 마인크래프트 버전·로더·분류는 고른 것만, 분류는 모두 맞는 것만.
    let index = if ["relevance", "downloads", "follows", "newest", "updated"].contains(&f.sort.as_str()) {
        f.sort.as_str()
    } else if query.trim().is_empty() {
        "downloads"
    } else {
        "relevance"
    };
    let mut groups = vec![json!(["project_type:modpack"])];
    if !f.mc.is_empty() {
        groups.push(json!([format!("versions:{}", f.mc)]));
    }
    if !f.loader.is_empty() {
        groups.push(json!([format!("categories:{}", f.loader)]));
    }
    groups.extend(f.categories.iter().map(|c| json!([format!("categories:{c}")])));
    let facets = Value::Array(groups).to_string();
    let url = url::Url::parse_with_params(&format!("{API}/search"), &[("query", query), ("facets", facets.as_str()), ("limit", "20"), ("offset", &offset.to_string()), ("index", index)])
        .map_err(|e| e.to_string())?;
    let v = get(url.as_str()).await?;
    let hits: Vec<Value> = v["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| json!({ "id": h["project_id"], "title": h["title"], "description": h["description"], "icon": h["icon_url"], "downloads": h["downloads"], "author": h["author"], "org": org_of(h), "loaders": h["categories"], "tags": h["display_categories"], "mc": h["versions"] }))
        .collect();
    Ok(json!({ "hits": hits, "total": v["total_hits"] }))
}

// project_type → 화면의 종류 이름
fn kind_of_type(t: &str) -> Option<&'static str> {
    match t {
        "modpack" => Some("modpacks"),
        "mod" => Some("mods"),
        "plugin" => Some("plugins"),
        "resourcepack" => Some("resourcepacks"),
        "shader" => Some("shaderpacks"),
        "datapack" => Some("datapacks"),
        _ => None,
    }
}

// 검색 결과 한 줄이 단체의 것이면 { id, name }, 아니면 null. 단체 것은 올린 사람의 목록에 없어서 단체 목록을 따로 봐야 한다
pub fn org_of(h: &Value) -> Value {
    match (h["organization_id"].as_str(), h["organization"].as_str().map(str::trim)) {
        (Some(id), Some(name)) if super::safe_api_id(id) && !name.is_empty() => json!({ "id": id, "name": name }),
        _ => Value::Null,
    }
}

// 제작자 페이지의 카드들: 아는 종류만, 많이 받은 순, 최대 100개
fn author_hits(v: &Value, author: &str, org: &Value) -> Vec<Value> {
    let mut list: Vec<&Value> = v.as_array().into_iter().flatten().filter(|p| p["project_type"].as_str().and_then(kind_of_type).is_some()).collect();
    list.sort_by_key(|p| std::cmp::Reverse(p["downloads"].as_u64().unwrap_or(0)));
    list.into_iter()
        .take(100)
        .map(|p| json!({ "id": p["id"], "title": p["title"], "description": p["description"], "icon": p["icon_url"], "downloads": p["downloads"], "author": author, "org": org, "loaders": p["categories"], "tags": p["display_categories"], "kind": p["project_type"].as_str().and_then(kind_of_type), "updated": p["updated"], "mc": p["game_versions"] }))
        .collect()
}

// 이 제작자(Modrinth 이름)의 모든 종류 목록
pub async fn by_author(name: &str) -> Result<Value, String> {
    let v = get(&format!("{API}/user/{name}/projects")).await?;
    let hits = author_hits(&v, name, &Value::Null);
    let total = hits.len();
    // 사진·가입한 날 (못 받아도 목록은 보인다). 사진은 화면이 허용한 주소(cdn.modrinth.com)만
    let user = get(&format!("{API}/user/{name}")).await.unwrap_or(Value::Null);
    let icon = user["avatar_url"].as_str().filter(|u| https_host_in(u, &["cdn.modrinth.com"]));
    Ok(json!({ "hits": hits, "total": total, "profile": { "icon": icon, "created": user["created"] } }))
}

// 이 단체(Modrinth 숫자·글자 id)의 모든 종류 목록. 단체는 v3 주소에만 있어서 거기서 번호를 받고, 내용은 v2로 받는다 (칸 모양이 제작자 것과 같게)
pub async fn by_org(id: &str) -> Result<Value, String> {
    let org = get(&format!("{API_V3}/organization/{id}")).await?;
    let name = org["name"].as_str().unwrap_or("").to_string();
    let v = get(&format!("{API_V3}/organization/{id}/projects")).await?;
    let mut list: Vec<(&str, u64)> = v.as_array().into_iter().flatten().filter_map(|p| Some((p["id"].as_str()?, p["downloads"].as_u64().unwrap_or(0)))).collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.1));
    let ids: Vec<&str> = list.into_iter().take(100).map(|p| p.0).collect();
    let full = if ids.is_empty() {
        json!([])
    } else {
        let url = url::Url::parse_with_params(&format!("{API}/projects"), &[("ids", json!(ids).to_string())]).map_err(|e| e.to_string())?;
        get(url.as_str()).await?
    };
    let hits = author_hits(&full, &name, &json!({ "id": id, "name": name }));
    let total = hits.len();
    let icon = org["icon_url"].as_str().filter(|u| https_host_in(u, &["cdn.modrinth.com"]));
    Ok(json!({ "hits": hits, "total": total, "profile": { "icon": icon, "created": Value::Null } }))
}

// 모드팩 분류 목록 (이름만)
pub async fn categories() -> Result<Vec<Value>, String> {
    let v = get(&format!("{API}/tag/category")).await?;
    Ok(v.as_array().into_iter().flatten().filter(|c| c["project_type"] == "modpack").filter_map(|c| c["name"].as_str()).map(|n| json!({ "id": n, "name": n })).collect())
}

// 최신 순 버전 목록
pub async fn versions(project_id: &str) -> Result<Vec<Value>, String> {
    let v = get(&format!("{API}/project/{project_id}/version")).await?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|x| json!({ "id": x["id"], "name": x["name"], "number": x["version_number"], "mc": x["game_versions"], "loaders": x["loaders"], "date": x["date_published"], "type": x["version_type"], "downloads": x["downloads"] }))
        .collect())
}

// 최근 버전의 변경 내역 (버전 목록에 changelog가 같이 들어 있다)
pub async fn changelogs(project_id: &str, mc: &str) -> Result<Vec<super::RawLog>, String> {
    let v = get(&format!("{API}/project/{project_id}/version")).await?;
    let mc_of = |x: &&Value| -> Vec<String> { x["game_versions"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(String::from)).collect() };
    Ok(super::pick_logs(v.as_array().into_iter().flatten().collect(), 30, mc, mc_of)
        .into_iter()
        .map(|x| super::RawLog {
            mc: mc_of(&x),
            version: x["version_number"].as_str().unwrap_or("").into(),
            date: x["date_published"].as_str().unwrap_or("").chars().take(10).collect(),
            text: x["changelog"].as_str().unwrap_or("").into(),
        })
        .collect())
}

// 이 버전의 .mrpack 파일 정보
pub async fn archive(version_id: &str, cache: &Path) -> Result<Archive, String> {
    let v = get(&format!("{API}/version/{version_id}")).await?;
    let files = v["files"].as_array().ok_or("모드팩 파일 정보가 없어요.")?;
    let f = files.iter().find(|f| f["primary"] == true).or(files.first()).ok_or("모드팩 파일 정보가 없어요.")?;
    let url = f["url"].as_str().filter(|u| https_host_in(u, &["cdn.modrinth.com"])).ok_or("모드팩 파일 주소가 올바르지 않아요.")?;
    Ok(Archive {
        file: DlFile {
            url: url.into(),
            path: cache.join(format!("modrinth-{version_id}.mrpack")),
            sha1: f["hashes"]["sha1"].as_str().filter(|s| is_sha1(s)).map(String::from),
            size: f["size"].as_u64(),
        },
        source: PackSource {
            provider: "modrinth".into(),
            project_id: v["project_id"].as_str().unwrap_or("").into(),
            version_id: version_id.into(),
            version_name: v["version_number"].as_str().unwrap_or("").chars().take(60).collect(),
            title: String::new(),
        },
        keep: false,
        blocked: false,
    })
}

// 지문(sha1)이 같은 파일이 Modrinth에 있으면 받는 주소를 돌려준다. (CurseForge에서 받기가 막힌 파일을 정식 경로로 대신 받을 때 쓴다)
// 지문이 완전히 같은 파일만 쓰고, 주소는 cdn.modrinth.com만 받는다. 못 찾거나 인터넷 오류면 빈 목록.
pub async fn urls_by_sha1(hashes: &[String]) -> std::collections::HashMap<String, String> {
    let hashes: Vec<&String> = hashes.iter().filter(|h| is_sha1(h)).collect();
    if hashes.is_empty() {
        return Default::default();
    }
    let res = http::client().post(format!("{API}/version_files")).json(&json!({ "hashes": hashes, "algorithm": "sha1" })).timeout(Duration::from_secs(30)).send().await;
    let Ok(res) = res else { return Default::default() };
    if !res.status().is_success() || res.content_length().is_some_and(|n| n as usize > MAX_API_BYTES) {
        return Default::default();
    }
    match http::read_json_limited::<Value>(res, MAX_API_BYTES).await {
        Ok(v) => hashes.iter().filter_map(|h| Some((h.to_lowercase(), url_for_sha1(&v, h)?))).collect(),
        Err(_) => Default::default(),
    }
}

// version_files 응답(지문 → 버전)에서 이 지문과 같은 파일의 받는 주소
fn url_for_sha1(resp: &Value, want: &str) -> Option<String> {
    let version = resp.get(want).or_else(|| resp.get(want.to_lowercase()))?;
    version["files"]
        .as_array()?
        .iter()
        .find(|f| f["hashes"]["sha1"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(want)))
        .and_then(|f| f["url"].as_str())
        .filter(|u| https_host_in(u, &["cdn.modrinth.com"]))
        .map(String::from)
}

// modrinth.index.json → 받을 것 목록
pub fn parse_index(index: &Value) -> Result<Plan, String> {
    parse_index_for(index, false)
}

// server=true면 서버에서 못 쓰는 파일(env.server=unsupported)을 빼고 서버용 설정 폴더(server-overrides)를 쓴다
pub fn parse_index_for(index: &Value, server: bool) -> Result<Plan, String> {
    if index["formatVersion"] != 1 || index["game"] != "minecraft" {
        return Err("지원하지 않는 모드팩 형식이에요.".into());
    }
    let deps = &index["dependencies"];
    let mc = deps["minecraft"].as_str().filter(|v| safe_version(v)).ok_or("모드팩에 마인크래프트 버전이 없어요.")?.to_string();
    let (loader, lv) = [("forge", "forge"), ("neoforge", "neoforge"), ("fabric-loader", "fabric"), ("quilt-loader", "quilt")]
        .iter()
        .find_map(|(key, name)| deps[*key].as_str().map(|v| (name.to_string(), v.to_string())))
        .unwrap_or(("vanilla".into(), String::new()));
    if loader != "vanilla" && !safe_version(&lv) {
        return Err("모드팩의 모드 로더 버전이 올바르지 않아요.".into());
    }
    let list = index["files"].as_array().ok_or("모드팩에 파일 목록이 없어요.")?;
    if list.len() > super::MAX_FILES {
        return Err("모드팩의 파일이 너무 많아요.".into());
    }
    let mut files = vec![];
    for f in list {
        if f["env"][if server { "server" } else { "client" }] == "unsupported" {
            continue; // 이쪽에서 쓰지 않는 파일
        }
        let rel = f["path"].as_str().unwrap_or("").replace('\\', "/");
        if safe_rel(&rel).is_none() {
            return Err(format!("모드팩에 안전하지 않은 파일 경로가 있어요: {rel}"));
        }
        // 정해진 서버의 주소만 적힌 차례대로. 첫 주소가 안 될 때 나머지를 쓴다 (download.rs)
        let mut urls = f["downloads"].as_array().into_iter().flatten().filter_map(|u| u.as_str()).filter(|u| https_host_in(u, &DOWNLOAD_HOSTS));
        let url = urls.next().ok_or(format!("받을 수 있는 주소가 없는 파일이 있어요: {rel}"))?;
        crate::game::download::set_mirrors(url, urls.filter(|u| *u != url).map(String::from).collect());
        let sha1 = f["hashes"]["sha1"].as_str().filter(|s| is_sha1(s)).ok_or(format!("지문(sha1)이 없는 파일이 있어요: {rel}"))?;
        files.push(PackFile { rel, url: url.into(), sha1: Some(sha1.to_lowercase()), size: f["fileSize"].as_u64() });
    }
    Ok(Plan {
        name: index["name"].as_str().unwrap_or("모드팩").chars().take(60).collect(),
        mc,
        loader,
        loader_version: lv,
        files,
        overrides: vec!["overrides/".into(), if server { "server-overrides/" } else { "client-overrides/" }.into()],
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(files: Value) -> Value {
        json!({ "formatVersion": 1, "game": "minecraft", "versionId": "1.0", "name": "Test Pack", "dependencies": { "minecraft": "1.20.1", "fabric-loader": "0.16.14" }, "files": files })
    }

    #[test]
    fn parses_index() {
        let sha = "a".repeat(40);
        let p = parse_index(&index(json!([
            { "path": "mods/a.jar", "hashes": { "sha1": sha }, "downloads": ["https://evil.example/a.jar", "https://cdn.modrinth.com/data/x/a.jar"], "fileSize": 10 },
            { "path": "mods/server.jar", "hashes": { "sha1": sha }, "env": { "client": "unsupported" }, "downloads": ["https://cdn.modrinth.com/s.jar"] }
        ])))
        .unwrap();
        assert_eq!((p.mc.as_str(), p.loader.as_str(), p.loader_version.as_str(), p.files.len()), ("1.20.1", "fabric", "0.16.14", 1));
        assert_eq!(p.files[0].url, "https://cdn.modrinth.com/data/x/a.jar");
    }

    // 예비 주소: 정해진 서버의 https 주소만 적힌 차례로 남는다
    #[test]
    fn keeps_allowed_backup_addresses() {
        use crate::game::download::{urls_of, DlFile};
        let sha = "c".repeat(40);
        let p = parse_index(&index(json!([{ "path": "mods/m.jar", "hashes": { "sha1": sha }, "downloads": [
            "https://cdn.modrinth.com/data/m/m.jar", "https://evil.example/m.jar", "http://github.com/m.jar", "https://github.com/o/r/m.jar"
        ] }])))
        .unwrap();
        let f = DlFile { url: p.files[0].url.clone(), path: "m.jar".into(), sha1: p.files[0].sha1.clone(), size: None };
        assert_eq!(urls_of(&f), ["https://cdn.modrinth.com/data/m/m.jar", "https://github.com/o/r/m.jar"]);
        assert_eq!(urls_of(&DlFile { sha1: None, ..f }).len(), 1); // 지문이 없으면 예비 주소를 쓰지 않는다
    }

    #[test]
    fn finds_url_by_sha1() {
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let resp = json!({
            a.clone(): { "files": [
                { "hashes": { "sha1": b }, "url": "https://cdn.modrinth.com/other.jar" },
                { "hashes": { "sha1": a.to_uppercase() }, "url": "https://cdn.modrinth.com/data/x/a.jar" }
            ] },
            b.clone(): { "files": [{ "hashes": { "sha1": b }, "url": "https://evil.example/b.jar" }] }
        });
        assert_eq!(url_for_sha1(&resp, &a).as_deref(), Some("https://cdn.modrinth.com/data/x/a.jar")); // 지문이 같은 파일만
        assert_eq!(url_for_sha1(&resp, &b), None); // 정해진 서버가 아니면 쓰지 않는다
        assert_eq!(url_for_sha1(&resp, &"c".repeat(40)), None);
        assert_eq!(url_for_sha1(&json!({ a.clone(): { "files": [{ "hashes": { "sha1": b }, "url": "https://cdn.modrinth.com/z.jar" }] } }), &a), None);
        // 응답의 파일 지문이 다르면 거부
    }

    #[test]
    fn rejects_bad_index() {
        let sha = "a".repeat(40);
        assert!(parse_index(&index(json!([{ "path": "../a.jar", "hashes": { "sha1": sha }, "downloads": ["https://cdn.modrinth.com/a.jar"] }]))).is_err());
        assert!(parse_index(&index(json!([{ "path": "mods/a.jar", "hashes": { "sha1": sha }, "downloads": ["https://evil.example/a.jar"] }]))).is_err());
        assert!(parse_index(&index(json!([{ "path": "mods/a.jar", "hashes": {}, "downloads": ["https://cdn.modrinth.com/a.jar"] }]))).is_err());
        assert!(parse_index(&json!({ "formatVersion": 2, "game": "minecraft" })).is_err());
    }

    // 실제 서버 확인 (평소엔 건너뜀): cargo test live_modrinth -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_modrinth() {
        let r = search("", 0, &crate::packs::Filters::default()).await.unwrap();
        let first = &r["hits"][0];
        println!("total {}, first {} ({})", r["total"], first["title"], first["id"]);
        let vs = versions(first["id"].as_str().unwrap()).await.unwrap();
        println!("versions {}, newest {} mc {} loaders {}", vs.len(), vs[0]["number"], vs[0]["mc"], vs[0]["loaders"]);
        let a = archive(vs[0]["id"].as_str().unwrap(), Path::new("x")).await.unwrap();
        println!("archive {} size {:?} sha1 {}", a.file.url, a.file.size, a.file.sha1.is_some());
        assert!(a.file.sha1.is_some());
    }

    #[test]
    fn org_comes_only_when_whole() {
        assert_eq!(org_of(&json!({ "organization": "Cobbled Studios", "organization_id": "xDVugH2u" })), json!({ "id": "xDVugH2u", "name": "Cobbled Studios" }));
        assert_eq!(org_of(&json!({ "organization": null, "organization_id": null })), Value::Null);
        assert_eq!(org_of(&json!({ "organization": "x", "organization_id": "../user" })), Value::Null);
        let org = json!({ "id": "o", "name": "O" });
        let hits = author_hits(
            &json!([{ "id": "a", "project_type": "mod", "downloads": 1 }, { "id": "b", "project_type": "modpack", "downloads": 9 }, { "id": "c", "project_type": "minecraft_java_server", "downloads": 99 }]),
            "O",
            &org,
        );
        assert_eq!(hits.iter().map(|h| h["id"].as_str().unwrap()).collect::<Vec<_>>(), ["b", "a"]); // 모르는 종류는 빼고 많이 받은 순
        assert_eq!((&hits[0]["org"], &hits[0]["author"], &hits[0]["kind"]), (&org, &json!("O"), &json!("modpacks")));
    }

    // 실제 서버 확인: 단체가 올린 모드팩은 단체 목록에 있다. cargo test live_modrinth_org -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_modrinth_org() {
        let r = search("Cobblemon Official", 0, &crate::packs::Filters::default()).await.unwrap();
        let hit = r["hits"].as_array().unwrap().iter().find(|h| h["org"].is_object()).expect("단체 모드팩이 없어요");
        let a = by_org(hit["org"]["id"].as_str().unwrap()).await.unwrap();
        println!("{} / {}: {}", hit["title"], hit["org"]["name"], a["total"]);
        assert!(a["hits"].as_array().unwrap().iter().any(|h| h["id"] == hit["id"]));
    }

    // 실제 서버 확인: 제작자의 모드팩 목록. cargo test live_modrinth_author -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_modrinth_author() {
        let r = search("", 0, &crate::packs::Filters::default()).await.unwrap();
        let who = r["hits"][0]["author"].as_str().unwrap().to_string();
        let a = by_author(&who).await.unwrap();
        println!("{who}: {} modpacks, first {}, profile {}", a["total"], a["hits"][0]["title"], a["profile"]);
        assert!(a["total"].as_u64().unwrap() >= 1);
        assert!(a["profile"]["created"].is_string());
    }
}
