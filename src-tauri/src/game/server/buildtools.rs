// Spigot·CraftBukkit 서버: 이 두 서버의 jar는 배포할 수 없어서(저작권) 사용자 PC에서 공식 도구 BuildTools로 직접 만든다.
//   1) GitHub의 SpigotMC/BuildTools 최신 릴리스에서 BuildTools.jar를 받는다 (GitHub이 알려 주는 sha256으로 확인)
//   2) 서버가 쓸 Java로 `BuildTools.jar --rev <버전>`을 돌린다 (처음엔 5~15분, Git·Maven·Mojang 파일을 스스로 받는다)
//   3) 만들어진 jar를 서버 폴더에 놓고, 같은 버전은 캐시해 두었다가 다음 서버에서 복사만 한다
// loader_version에는 마인크래프트 버전을 그대로 적는다 (Spigot에는 빌드 번호가 없다).
use super::model::{Launch, ServerInfo};
use crate::core::http;
use crate::game::download::{self, DlFile};
use crate::game::{control, library};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const LOADERS: [&str; 2] = ["spigot", "craftbukkit"];
const RELEASE_API: &str = "https://api.github.com/repos/SpigotMC/BuildTools/releases/latest";
const ASSET_PREFIX: &str = "https://github.com/SpigotMC/BuildTools/releases/download/";
const HUB_VERSIONS: &str = "https://hub.spigotmc.org/versions";
const STAGE_BUILD: &str = "서버 직접 만드는 중";
const BUILD_LIMIT: Duration = Duration::from_secs(45 * 60);
const NEED_FREE: u64 = 3 * 1024 * 1024 * 1024; // Git 저장소·Maven 저장소·빌드 결과

pub fn is_buildtools_loader(loader: &str) -> bool {
    LOADERS.contains(&loader)
}

fn compile_name(loader: &str) -> &'static str {
    if loader == "craftbukkit" {
        "craftbukkit"
    } else {
        "spigot"
    }
}

#[derive(Debug, PartialEq)]
pub struct Tool {
    pub tag: String,
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
}

// GitHub 릴리스 정보에서 BuildTools.jar: 주소는 SpigotMC/BuildTools 릴리스 파일만, sha256(digest)이 꼭 있어야 한다.
pub fn parse_release(v: &Value) -> Option<Tool> {
    let tag: String = v["tag_name"].as_str()?.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-').collect();
    let a = v["assets"].as_array()?.iter().find(|a| a["name"] == "BuildTools.jar")?;
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(ASSET_PREFIX) && crate::packs::https_host_in(u, &["github.com"]))?;
    let sha256 = a["digest"].as_str()?.strip_prefix("sha256:").filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))?.to_lowercase();
    (!tag.is_empty()).then(|| Tool { tag, url: url.to_string(), sha256, size: a["size"].as_u64() })
}

// 고를 수 있는 버전: BuildTools가 만들 수 있는 마인크래프트 버전이면 그 버전 하나 (Spigot 쪽 목록에 있어야 한다). 없으면 빈 목록.
pub async fn versions(mc: &str) -> Result<Vec<Value>, String> {
    if !crate::game::instance::safe_version(mc) {
        return Ok(vec![]);
    }
    match http::get_json_limited(&http::client(), &format!("{HUB_VERSIONS}/{mc}.json"), 1024 * 1024, Duration::from_secs(15)).await {
        Ok(v) if v["refs"].is_object() => Ok(vec![json!({ "version": mc, "recommended": true })]),
        _ => Ok(vec![]),
    }
}

fn root() -> PathBuf {
    library::meta_dir().join(".mylauncher").join("buildtools")
}

// 만들어 둔 jar를 두는 곳 (버전마다 한 번만 만든다)
fn built_cache(loader: &str, mc: &str) -> PathBuf {
    root().join("built").join(format!("{loader}-{mc}.jar"))
}

async fn ensure_tool(cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<PathBuf, String> {
    let client = http::client();
    let release = tokio::select! {
        _ = cancel.cancelled() => return Err(control::CANCELLED.into()),
        r = http::get_json_limited(&client, RELEASE_API, 2 * 1024 * 1024, Duration::from_secs(20)) => r.map_err(|e| format!("BuildTools 정보를 받지 못했어요. ({e})"))?,
    };
    let tool = parse_release(&release).ok_or("BuildTools 받을 정보가 올바르지 않아요.")?;
    let path = root().join("tools").join(format!("BuildTools-{}.jar", tool.tag));
    log(&format!("BuildTools {}를 받는 중...", tool.tag));
    let _ = std::fs::remove_file(path.with_extension("jar.part"));
    download::download_all(vec![DlFile { url: tool.url, path: path.clone(), sha1: None, size: tool.size }], super::install::STAGE_SERVER, false, cancel.clone(), &|t: &str| {
        if !t.starts_with(&format!("{}...", super::install::STAGE_SERVER)) {
            log(t)
        }
    })
    .await?;
    let ok = sha256_of(&path).is_some_and(|got| got.eq_ignore_ascii_case(&tool.sha256));
    if !ok {
        let _ = std::fs::remove_file(&path);
        return Err("받은 BuildTools 파일이 올바르지 않아요. (지문이 달라요) 다시 시도해 주세요.".into());
    }
    Ok(path)
}

fn sha256_of(path: &Path) -> Option<String> {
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

fn jar_name(loader: &str) -> String {
    format!("{loader}.jar")
}

// 서버 jar를 만들어(또는 캐시에서 가져와) dir에 놓고 실행 방법을 돌려준다.
pub async fn install(info: &ServerInfo, dir: &Path, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<Launch, String> {
    let (loader, mc) = (info.loader.as_str(), info.mc_version.as_str());
    let label = if loader == "craftbukkit" { "CraftBukkit" } else { "Spigot" };
    let cached = built_cache(loader, mc);
    let target = dir.join(jar_name(loader));
    if cached.is_file() && super::install::check_server_jar(&cached, label).is_ok() {
        log(&format!("이미 만들어 둔 {label} {mc} 파일을 써요."));
    } else {
        crate::core::system::ensure_free_space(&root(), NEED_FREE)?;
        let tool = ensure_tool(cancel, log).await?;
        let java = super::loader::server_java(info, cancel, log).await?;
        log(&format!("단계: {STAGE_BUILD}"));
        log(&format!("{label} {mc}을(를) 직접 만들어요. 처음엔 5~15분 걸리고, 필요한 파일을 알아서 받아요."));
        let work = root().join("work").join(format!("{loader}-{mc}"));
        let out = work.join("out");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let mut cmd = tokio::process::Command::new(&java);
        cmd.arg("-jar").arg(&tool).args(["--rev", mc, "--compile", compile_name(loader), "--nogui"]).arg("--output-dir").arg(&out).current_dir(&work);
        let run = super::loader::run_tool_with("BuildTools", cmd, cancel, log, BUILD_LIMIT, &|l| !l.trim().is_empty(), 40).await;
        let built = out.join(format!("{}-{mc}.jar", compile_name(loader)));
        let result = match run {
            Ok(()) if built.is_file() => super::install::check_server_jar(&built, label).and_then(|_| {
                std::fs::create_dir_all(cached.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
                std::fs::copy(&built, &cached).map(|_| ()).map_err(|e| e.to_string())
            }),
            Ok(()) => Err(format!("{label} 만들기는 끝났는데 서버 파일을 찾지 못했어요.")),
            Err(e) => Err(e),
        };
        let _ = std::fs::remove_dir_all(&work); // Git 저장소가 커서 만든 뒤에는 치운다
        result?;
    }
    let _ = std::fs::remove_file(&target);
    std::fs::copy(&cached, &target).map_err(|e| format!("서버 파일을 옮기지 못했어요. ({e})"))?;
    Ok(Launch::Jar { jar: jar_name(loader) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_parse() {
        let sha = "b".repeat(64);
        let url = "https://github.com/SpigotMC/BuildTools/releases/download/build/b202/BuildTools.jar";
        let ok = json!({ "tag_name": "build/b202", "assets": [{ "name": "BuildTools.exe" }, { "name": "BuildTools.jar", "browser_download_url": url, "digest": format!("sha256:{sha}"), "size": 9 }] });
        let t = parse_release(&ok).unwrap();
        assert_eq!((t.tag.as_str(), t.sha256.as_str(), t.size), ("buildb202", sha.as_str(), Some(9)));
        // 지문이 없거나 이상함 · 다른 저장소 주소 · http는 거부
        let bad = |a: Value| parse_release(&json!({ "tag_name": "b1", "assets": [a] })).is_none();
        assert!(bad(json!({ "name": "BuildTools.jar", "browser_download_url": url })));
        assert!(bad(json!({ "name": "BuildTools.jar", "browser_download_url": url, "digest": "sha256:zz" })));
        assert!(bad(json!({ "name": "BuildTools.jar", "browser_download_url": "https://github.com/evil/x/releases/download/a/BuildTools.jar", "digest": format!("sha256:{sha}") })));
        assert!(bad(json!({ "name": "BuildTools.jar", "browser_download_url": url.replace("https", "http"), "digest": format!("sha256:{sha}") })));
    }

    #[test]
    fn loader_names() {
        assert!(is_buildtools_loader("spigot") && is_buildtools_loader("craftbukkit") && !is_buildtools_loader("paper"));
        assert_eq!((compile_name("spigot"), compile_name("craftbukkit")), ("spigot", "craftbukkit"));
        assert_eq!(jar_name("spigot"), "spigot.jar");
    }

    // 실제 서버 확인 시험(평소엔 건너뜀): cargo test live_buildtools_ -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_buildtools_lists() {
        assert_eq!(versions("1.20.1").await.unwrap().len(), 1);
        assert!(versions("1.2.3").await.unwrap().is_empty());
        let v: Value = http::get_json_limited(&http::client(), RELEASE_API, 2 * 1024 * 1024, Duration::from_secs(20)).await.unwrap();
        println!("{:?}", parse_release(&v));
        assert!(parse_release(&v).is_some());
    }

    // GitHub 릴리스는 release-assets.githubusercontent.com으로 넘어간다 (지문 없는 받기 + 리다이렉트 검사). MYLAUNCHER_USER_DATA=임시폴더 cargo test live_buildtools_download -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_buildtools_download() {
        assert!(std::env::var_os("MYLAUNCHER_USER_DATA").is_some(), "MYLAUNCHER_USER_DATA를 임시 폴더로 정해 주세요");
        let p = ensure_tool(&CancellationToken::new(), &|t: &str| println!("{t}")).await.unwrap();
        println!("{} {} bytes", p.display(), std::fs::metadata(&p).unwrap().len());
        assert!(std::fs::metadata(&p).unwrap().len() > 1_000_000);
    }
}
