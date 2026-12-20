// 플러그인 서버(Paper·Purpur·Folia): 모드 대신 플러그인(plugins 폴더)을 쓰는 서버. 모드 없는 일반 클라이언트도 들어올 수 있다.
// 서버 jar는 각 프로젝트의 공식 API에서 바로 받는다. (Spigot·CraftBukkit은 BuildTools로 직접 만들어야 해서 2단계에서 따로 한다)
//   Paper·Folia: fill.papermc.io v3 (빌드 번호·채널·sha256)   Purpur: api.purpurmc.org v2 (빌드 번호·md5)
// loader_version에는 **빌드 번호**(숫자)를 적는다.
use super::model::Launch;
use crate::core::http;
use crate::game::control;
use crate::game::download::{self, DlFile};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

// 플러그인 서버 전체. Paper·Purpur·Folia는 공식 API에서 jar를 받고(빌드 번호), Spigot·CraftBukkit은 BuildTools로 직접 만든다(buildtools.rs).
pub const LOADERS: [&str; 5] = ["paper", "purpur", "folia", "spigot", "craftbukkit"];
const FILL: &str = "https://fill.papermc.io/v3/projects";
const PURPUR: &str = "https://api.purpurmc.org/v2/purpur";
const HOSTS: [&str; 2] = ["fill-data.papermc.io", "api.purpurmc.org"];
const MAX_API: usize = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

pub fn is_plugin_loader(loader: &str) -> bool {
    LOADERS.contains(&loader)
}

// 모드 대신 플러그인을 넣는 폴더 이름
pub const PLUGINS_DIR: &str = "plugins";

pub fn label(loader: &str) -> &'static str {
    match loader {
        "paper" => "Paper",
        "purpur" => "Purpur",
        "folia" => "Folia",
        "spigot" => "Spigot",
        "craftbukkit" => "CraftBukkit",
        _ => "서버",
    }
}

pub fn jar_name(loader: &str) -> String {
    format!("{loader}.jar")
}

// 만들 때 로더 버전 검사: Paper 계열은 빌드 번호(숫자), Spigot 계열은 마인크래프트 버전과 같은 글자
pub fn loader_version_ok(loader: &str, mc: &str, lv: &str) -> bool {
    if super::buildtools::is_buildtools_loader(loader) {
        lv == mc
    } else {
        safe_build(lv)
    }
}

// 빌드 번호 글자인지 (주소에 넣기 전에 검사)
pub fn safe_build(b: &str) -> bool {
    !b.is_empty() && b.len() <= 8 && b.chars().all(|c| c.is_ascii_digit())
}

// 받을 파일 하나: 주소 · 지문(sha256 또는 없음) · 크기
#[derive(Debug, PartialEq)]
pub struct Build {
    pub url: String,
    pub sha256: Option<String>,
    pub size: Option<u64>,
}

fn is_sha256(h: &str) -> bool {
    h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())
}

// Paper·Folia 빌드 정보(JSON)에서 서버 jar 정보. 주소는 정해진 서버만, 지문이 있으면 모양이 맞아야 한다.
pub fn parse_fill_build(v: &Value) -> Option<Build> {
    let d = &v["downloads"]["server:default"];
    let url = d["url"].as_str()?;
    if !crate::packs::https_host_in(url, &HOSTS) {
        return None;
    }
    let sha256 = d["checksums"]["sha256"].as_str().filter(|h| is_sha256(h)).map(|h| h.to_lowercase());
    sha256.as_ref()?; // Paper는 지문을 항상 준다. 없으면 믿을 수 없는 응답으로 본다.
    Some(Build { url: url.to_string(), sha256, size: d["size"].as_u64() })
}

fn fill_project(loader: &str) -> Result<&'static str, String> {
    match loader {
        "paper" => Ok("paper"),
        "folia" => Ok("folia"),
        _ => Err("모르는 서버 종류예요.".into()),
    }
}

async fn api(url: &str) -> Result<Value, String> {
    http::get_json_limited(&http::client(), url, MAX_API, TIMEOUT).await.map_err(|e| format!("{e}"))
}

// 그 마인크래프트 버전이 이 서버 종류에 있는지 (Paper·Folia는 프로젝트 정보의 버전 묶음에서 찾는다)
async fn fill_has_version(project: &str, mc: &str) -> Result<bool, String> {
    let p = api(&format!("{FILL}/{project}")).await.map_err(|e| format!("버전 목록을 받지 못했어요. ({e})"))?;
    Ok(p["versions"].as_object().is_some_and(|groups| groups.values().filter_map(|g| g.as_array()).flatten().any(|v| v.as_str() == Some(mc))))
}

// 고를 수 있는 빌드 목록 (최신 순). 안정(STABLE) 빌드가 있으면 그것만, 없으면(새 버전) 모두. 가장 새 안정 빌드가 추천.
// 그 마인크래프트 버전을 지원하지 않으면 빈 목록.
pub async fn builds(loader: &str, mc: &str) -> Result<Vec<Value>, String> {
    if super::buildtools::is_buildtools_loader(loader) {
        return super::buildtools::versions(mc).await;
    }
    let item = |v: &str, mark: bool| json!({ "version": v, "recommended": mark });
    if loader == "purpur" {
        let list = api(&format!("{PURPUR}/{mc}")).await;
        let Ok(list) = list else { return Ok(vec![]) }; // 없는 버전은 404
        let mut all: Vec<String> = list["builds"]["all"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|b| safe_build(b)).map(String::from).collect();
        all.sort_by_key(|b| std::cmp::Reverse(b.parse::<u64>().unwrap_or(0)));
        let latest = list["builds"]["latest"].as_str().map(String::from).or_else(|| all.first().cloned());
        return Ok(all.iter().take(60).map(|b| item(b, latest.as_deref() == Some(b.as_str()))).collect());
    }
    let project = fill_project(loader)?;
    if !fill_has_version(project, mc).await? {
        return Ok(vec![]);
    }
    let list = api(&format!("{FILL}/{project}/versions/{mc}/builds")).await.map_err(|e| format!("빌드 목록을 받지 못했어요. ({e})"))?;
    let mut all: Vec<(u64, bool)> = list.as_array().into_iter().flatten().filter_map(|b| Some((b["id"].as_u64()?, b["channel"] == "STABLE"))).collect();
    all.sort_by_key(|b| std::cmp::Reverse(b.0));
    let any_stable = all.iter().any(|b| b.1);
    let rec = all.iter().find(|b| b.1).map(|b| b.0);
    Ok(all.into_iter().filter(|b| !any_stable || b.1).take(60).map(|(id, _)| item(&id.to_string(), rec == Some(id))).collect())
}

// 받을 파일 정보 얻기
async fn resolve(loader: &str, mc: &str, build: &str) -> Result<Build, String> {
    if !safe_build(build) {
        return Err(format!("{} 빌드 번호를 다시 골라 주세요.", label(loader)));
    }
    if loader == "purpur" {
        let v = api(&format!("{PURPUR}/{mc}/{build}")).await.map_err(|_| format!("Purpur {mc} 빌드 {build}을(를) 찾지 못했어요. 다른 빌드를 골라 주세요."))?;
        if v["result"] != "SUCCESS" {
            return Err(format!("Purpur 빌드 {build}은(는) 만들다 실패한 빌드예요. 다른 빌드를 골라 주세요."));
        }
        let url = format!("{PURPUR}/{mc}/{build}/download");
        return Ok(Build { url, sha256: None, size: None });
    }
    let project = fill_project(loader)?;
    let v = api(&format!("{FILL}/{project}/versions/{mc}/builds/{build}")).await.map_err(|_| format!("{} {mc} 빌드 {build}을(를) 찾지 못했어요. 다른 빌드를 골라 주세요.", label(loader)))?;
    parse_fill_build(&v).ok_or_else(|| format!("{} 빌드 {build}의 받을 파일 정보가 올바르지 않아요.", label(loader)))
}

fn sha256_file(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex::encode(h.finalize()))
}

// 서버 jar를 받아 dir에 두고 실행 방법을 돌려준다. 이미 받은 파일은 늘 새로 받는다 (Purpur는 지문이 없어서, Paper는 빌드가 바뀔 수 있어서).
pub async fn install(loader: &str, mc: &str, build: &str, dir: &Path, stage: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<Launch, String> {
    let name = label(loader);
    let b = tokio::select! {
        _ = cancel.cancelled() => return Err(control::CANCELLED.into()),
        r = resolve(loader, mc, build) => r?,
    };
    if !crate::packs::https_host_in(&b.url, &HOSTS) {
        return Err("받는 주소가 올바르지 않아요.".into());
    }
    log(&format!("{name} {mc} (빌드 {build}) 서버 파일을 받는 중..."));
    let jar = dir.join(jar_name(loader));
    let _ = std::fs::remove_file(&jar);
    download::download_all(vec![DlFile { url: b.url, path: jar.clone(), sha1: None, size: b.size }], stage, false, cancel, log).await?;
    if let Some(want) = &b.sha256 {
        if !sha256_file(&jar).is_some_and(|got| got.eq_ignore_ascii_case(want)) {
            let _ = std::fs::remove_file(&jar);
            return Err(format!("받은 {name} 서버 파일이 올바르지 않아요. (지문이 달라요) 다시 받아 주세요."));
        }
    }
    if let Err(e) = super::install::check_server_jar(&jar, name) {
        let _ = std::fs::remove_file(&jar);
        return Err(e);
    }
    Ok(Launch::Jar { jar: jar_name(loader) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_kinds() {
        assert!(is_plugin_loader("paper") && is_plugin_loader("purpur") && is_plugin_loader("folia"));
        assert!(is_plugin_loader("spigot") && is_plugin_loader("craftbukkit"));
        assert!(!is_plugin_loader("forge") && !is_plugin_loader("vanilla") && !is_plugin_loader("bukkit"));
        assert!(
            loader_version_ok("spigot", "1.20.1", "1.20.1")
                && !loader_version_ok("spigot", "1.20.1", "196")
                && loader_version_ok("paper", "1.20.1", "196")
                && !loader_version_ok("paper", "1.20.1", "1.20.1")
        );
        assert_eq!(jar_name("paper"), "paper.jar");
    }

    #[test]
    fn build_numbers() {
        assert!(safe_build("196") && safe_build("2062"));
        for bad in ["", "1a", "../1", "-1", "123456789", "1 2"] {
            assert!(!safe_build(bad), "{bad}");
        }
    }

    #[test]
    fn fill_build_parse() {
        let sha = "a".repeat(64);
        let ok = json!({ "downloads": { "server:default": { "url": "https://fill-data.papermc.io/v1/objects/x/paper-1.20.1-196.jar", "checksums": { "sha256": sha }, "size": 5 } } });
        let b = parse_fill_build(&ok).unwrap();
        assert_eq!((b.sha256.as_deref(), b.size), (Some(sha.as_str()), Some(5)));
        // 지문이 없거나 이상한 것, 허용되지 않은 주소, http는 거부
        let url = "https://fill-data.papermc.io/v1/objects/x/a.jar";
        assert!(parse_fill_build(&json!({ "downloads": { "server:default": { "url": url } } })).is_none());
        assert!(parse_fill_build(&json!({ "downloads": { "server:default": { "url": url, "checksums": { "sha256": "zz" } } } })).is_none());
        assert!(parse_fill_build(&json!({ "downloads": { "server:default": { "url": "https://evil.example/a.jar", "checksums": { "sha256": sha } } } })).is_none());
        assert!(parse_fill_build(&json!({ "downloads": { "server:default": { "url": "http://fill-data.papermc.io/a.jar", "checksums": { "sha256": sha } } } })).is_none());
        assert!(parse_fill_build(&json!({ "downloads": {} })).is_none());
    }

    // 실제 서버 확인 시험(평소엔 건너뜀): cargo test live_paper_ -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_paper_lists() {
        for loader in LOADERS {
            let list = builds(loader, "1.20.1").await.unwrap();
            println!("{loader} 1.20.1: {} builds, first {:?}", list.len(), list.first());
            assert!(!list.is_empty(), "{loader}");
        }
        assert!(builds("paper", "1.2.3").await.unwrap().is_empty());
        assert!(builds("purpur", "1.2.3").await.unwrap().is_empty());
        let b = resolve("paper", "1.20.1", "196").await.unwrap();
        println!("{b:?}");
        assert!(b.sha256.is_some());
    }
}
