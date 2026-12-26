// FTB(Feed The Beast) 모드팩: FTB의 공개 목록 서버에서 찾고 받는다. 열쇠가 필요 없다.
// 다른 곳과 달리 압축 파일 하나가 아니라 파일 목록(모드·설정 하나하나의 주소와 지문)을 준다.
use super::{https_host_in, is_sha1, safe_rel, PackFile, Plan, MAX_API_BYTES};
use crate::core::http;
use crate::game::instance::{safe_version, PackSource};
use serde_json::{json, Value};
use std::time::Duration;

pub const API: &str = "https://api.feed-the-beast.com/v1/modpacks/public/modpack";
pub const DOWNLOAD_HOSTS: [&str; 4] = ["files.feed-the-beast.com", "cdn.feed-the-beast.com", "edge.forgecdn.net", "mediafilez.forgecdn.net"];
const PAGE: usize = 20;

pub async fn get(url: &str) -> Result<Value, String> {
    let v = http::get_json_limited(&http::client(), url, MAX_API_BYTES, Duration::from_secs(25)).await.map_err(|e| format!("FTB에서 받지 못했어요. ({e})"))?;
    if v["status"] == "error" {
        return Err("FTB에서 모드팩 정보를 찾지 못했어요.".into());
    }
    Ok(v)
}

fn hit(p: &Value) -> Option<Value> {
    let icon = p["art"].as_array()?.iter().find(|a| a["type"] == "square").and_then(|a| a["url"].as_str()).filter(|u| https_host_in(u, &["cdn.feed-the-beast.com"]));
    Some(
        json!({ "id": p["id"].as_u64()?.to_string(), "title": p["name"].as_str()?, "description": p["synopsis"], "icon": icon, "downloads": p["installs"], "author": p["authors"][0]["name"], "loaders": [] }),
    )
}

// 목록 서버는 번호만 주므로, 모드팩마다 정보를 따로 받아 온다 (한꺼번에).
pub async fn search(query: &str, offset: u32) -> Result<Value, String> {
    let url = if query.trim().is_empty() {
        format!("{API}/popular/installs/FTB/100")
    } else {
        url::Url::parse_with_params(&format!("{API}/search/100"), &[("term", query.trim())]).map_err(|e| e.to_string())?.to_string()
    };
    let list = get(&url).await?;
    let ids: Vec<u64> = list["packs"].as_array().into_iter().flatten().filter_map(|x| x.as_u64()).collect();
    let page: Vec<u64> = ids.iter().skip(offset as usize).take(PAGE).copied().collect();
    let details = futures_util::future::join_all(page.iter().map(|id| async move { get(&format!("{API}/{id}")).await })).await;
    let hits: Vec<Value> = details.into_iter().filter_map(|d| d.ok()).filter_map(|d| hit(&d)).collect();
    Ok(json!({ "hits": hits, "total": ids.len() }))
}

fn target<'a>(v: &'a Value, kind: &str) -> Option<(&'a str, &'a str)> {
    v["targets"].as_array()?.iter().find(|t| t["type"] == kind).and_then(|t| Some((t["name"].as_str()?, t["version"].as_str()?)))
}

// 최신 순 버전 목록
pub async fn versions(pack_id: &str) -> Result<Vec<Value>, String> {
    let p = get(&format!("{API}/{pack_id}")).await?;
    let mut list: Vec<&Value> = p["versions"].as_array().into_iter().flatten().filter(|v| v["private"] != true).collect();
    list.sort_by_key(|v| std::cmp::Reverse(v["updated"].as_u64().unwrap_or(0)));
    Ok(list
        .into_iter()
        .filter_map(|v| {
            let mc = target(v, "game").map(|t| t.1).unwrap_or("");
            let loader = target(v, "modloader").map(|t| t.0).unwrap_or("");
            Some(json!({ "id": v["id"].as_u64()?.to_string(), "name": v["name"], "number": v["name"], "mc": [mc], "loaders": [loader], "date": v["updated"], "type": v["type"] }))
        })
        .collect())
}

// 최근 버전 8개와 내 게임 버전(mc)용 최근 8개의 변경 내역 (버전마다 따로 받는다. 마크다운으로 온다)
pub async fn changelogs(pack_id: &str, mc: &str) -> Result<Vec<super::RawLog>, String> {
    let p = get(&format!("{API}/{pack_id}")).await?;
    let mut list: Vec<&Value> = p["versions"].as_array().into_iter().flatten().filter(|v| v["private"] != true).collect();
    list.sort_by_key(|v| std::cmp::Reverse(v["updated"].as_u64().unwrap_or(0)));
    let mc_of = |v: &&Value| -> Vec<String> { target(v, "game").map(|t| t.1.to_string()).into_iter().collect() };
    let list = super::pick_logs(list, 8, mc, mc_of);
    let texts = futures_util::future::join_all(list.iter().map(|v| async move {
        let id = v["id"].as_u64()?;
        let c = get(&format!("{API}/{pack_id}/{id}/changelog")).await.ok()?;
        c["content"].as_str().map(String::from)
    }))
    .await;
    Ok(list
        .iter()
        .zip(texts)
        .map(|(v, text)| super::RawLog {
            mc: mc_of(v),
            version: v["name"].as_str().unwrap_or("").into(),
            date: v["updated"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            text: text.unwrap_or_default(),
        })
        .collect())
}

// 버전 정보(json) → 받을 것 목록
pub fn parse_version(v: &Value, name: &str) -> Result<Plan, String> {
    let mc = target(v, "game").filter(|t| t.0 == "minecraft" && safe_version(t.1)).ok_or("모드팩에 마인크래프트 버전이 없어요.")?.1.to_string();
    let (loader, lv) = match target(v, "modloader") {
        Some((n, ver)) if ["forge", "neoforge", "fabric", "quilt"].contains(&n) && safe_version(ver) => (n.to_string(), ver.to_string()),
        Some(_) => return Err("모드팩의 모드 로더를 알 수 없어요.".into()),
        None => ("vanilla".into(), String::new()),
    };
    let list = v["files"].as_array().ok_or("모드팩에 파일 목록이 없어요.")?;
    if list.len() > super::MAX_FILES {
        return Err("모드팩의 파일이 너무 많아요.".into());
    }
    // 모드팩이 알려 준 권장 메모리 (2048~32768MB일 때만 믿는다)
    let recommended_ram = v["specs"]["recommended"].as_i64().filter(|n| (2048..=32768).contains(n));
    let mut plan = Plan { name: name.chars().take(60).collect(), mc, loader, loader_version: lv, recommended_ram, ..Default::default() };
    for f in list {
        if f["serveronly"] == true {
            continue;
        }
        let dir = f["path"].as_str().unwrap_or("").replace('\\', "/");
        let dir = dir.trim_start_matches("./").trim_matches('/');
        let file_name = f["name"].as_str().unwrap_or("");
        let rel = if dir.is_empty() || dir == "." { file_name.to_string() } else { format!("{dir}/{file_name}") };
        if file_name.contains(['/', '\\']) || safe_rel(&rel).is_none() {
            return Err(format!("모드팩에 안전하지 않은 파일 경로가 있어요: {rel}"));
        }
        let sha1 = f["sha1"].as_str().filter(|s| is_sha1(s)).map(|s| s.to_lowercase());
        match f["url"].as_str().filter(|u| !u.is_empty()) {
            Some(url) if https_host_in(url, &DOWNLOAD_HOSTS) => plan.files.push(PackFile { rel, url: url.into(), sha1, size: f["size"].as_u64() }),
            Some(url) => return Err(format!("허용되지 않은 받기 주소가 있어요: {url}")),
            // 주소가 없는 파일(CurseForge에서 직접 받아야 하는 모드)은 직접 받을 파일로 안내한다
            None => {
                let folder = dir.split('/').next().unwrap_or("mods");
                plan.manual.push(json!({ "name": file_name, "folder": folder, "url": Value::Null, "sha1": sha1, "size": f["size"].as_u64() }));
            }
        }
    }
    Ok(plan)
}

pub async fn plan(pack_id: &str, version_id: &str) -> Result<(Plan, PackSource), String> {
    let pack = get(&format!("{API}/{pack_id}")).await?;
    let v = get(&format!("{API}/{pack_id}/{version_id}")).await?;
    let name = pack["name"].as_str().unwrap_or("FTB 모드팩");
    let plan = parse_version(&v, name)?;
    let source = PackSource {
        provider: "ftb".into(),
        project_id: pack_id.into(),
        version_id: version_id.into(),
        version_name: v["name"].as_str().unwrap_or("").chars().take(60).collect(),
        title: plan.name.clone(),
    };
    Ok((plan, source))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version() {
        let sha = "b".repeat(40);
        let v = json!({
            "targets": [{ "name": "minecraft", "version": "1.18.2", "type": "game" }, { "name": "forge", "version": "40.2.34", "type": "modloader" }, { "name": "java", "version": "17", "type": "runtime" }],
            "files": [
                { "path": "./mods", "name": "a.jar", "url": "https://files.feed-the-beast.com/blob/aa/a.jar", "sha1": sha, "size": 5 },
                { "path": "./config/x", "name": "b.cfg", "url": "https://edge.forgecdn.net/files/1/2/b.cfg", "sha1": sha, "size": 1 },
                { "path": "./mods", "name": "server.jar", "url": "https://files.feed-the-beast.com/s.jar", "sha1": sha, "serveronly": true },
                { "path": "./mods", "name": "manual.jar", "url": "", "sha1": sha, "size": 9 }
            ]
        });
        let p = parse_version(&v, "Pack").unwrap();
        assert_eq!((p.mc.as_str(), p.loader.as_str(), p.loader_version.as_str()), ("1.18.2", "forge", "40.2.34"));
        assert_eq!(p.files.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), vec!["mods/a.jar", "config/x/b.cfg"]);
        assert_eq!((p.manual.len(), p.manual[0]["folder"].as_str()), (1, Some("mods")));
        assert_eq!(p.recommended_ram, None);
        let mut with_specs = v.clone();
        with_specs["specs"] = json!({ "minimum": 4096, "recommended": 6144 });
        assert_eq!(parse_version(&with_specs, "Pack").unwrap().recommended_ram, Some(6144));
        with_specs["specs"]["recommended"] = 99.into();
        assert_eq!(parse_version(&with_specs, "Pack").unwrap().recommended_ram, None);
        let mut bad = v.clone();
        bad["files"][0]["path"] = "./../x".into();
        assert!(parse_version(&bad, "P").is_err());
        bad = v.clone();
        bad["files"][0]["url"] = "https://evil.example/a.jar".into();
        assert!(parse_version(&bad, "P").is_err());
    }

    // 실제 서버 확인 (평소엔 건너뜀): cargo test live_ftb -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_ftb() {
        let r = search("", 0).await.unwrap();
        let first = &r["hits"][0];
        println!("total {}, hits {}, first {} ({}) icon {}", r["total"], r["hits"].as_array().unwrap().len(), first["title"], first["id"], first["icon"]);
        let id = first["id"].as_str().unwrap();
        let vs = versions(id).await.unwrap();
        println!("versions {}, newest {} mc {} loaders {}", vs.len(), vs[0]["name"], vs[0]["mc"], vs[0]["loaders"]);
        let (p, s) = plan(id, vs[0]["id"].as_str().unwrap()).await.unwrap();
        println!("plan {} {} {} {} files {} manual {} source {:?}", p.name, p.mc, p.loader, p.loader_version, p.files.len(), p.manual.len(), s.version_name);
        let s2 = search("stone", 0).await.unwrap();
        println!("search 'stone': {}", s2["hits"].as_array().unwrap().iter().map(|h| h["title"].as_str().unwrap_or("")).collect::<Vec<_>>().join(", "));
        assert!(!p.files.is_empty());
    }
}
