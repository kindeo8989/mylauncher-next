// 서버 파일 설치. 바닐라(공식 server.jar)·Fabric(공식 서버 실행 jar)은 여기서, Forge·NeoForge·Quilt는 loader.rs, Paper·Purpur·Folia는 paper.rs에서 설치한다.
// Java는 서버를 켤 때 고른다(run.rs). 여기서는 서버 폴더에 파일만 받는다.
use super::model::{self, Launch, ServerInfo};
use crate::core::http;
use crate::game::download::{self, DlFile};
use crate::game::{control, install as client_install, library};
use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

// 지금 만들 수 있는 서버 종류
pub const SUPPORTED: [&str; 10] = ["vanilla", "fabric", "forge", "neoforge", "quilt", "paper", "purpur", "folia", "spigot", "craftbukkit"];
pub const STAGE_SERVER: &str = "서버 파일 받는 중";
const VANILLA_JAR: &str = "server.jar";
const FABRIC_JAR: &str = "fabric-server-launch.jar";
const SERVER_HOSTS: [&str; 2] = ["piston-data.mojang.com", "launcher.mojang.com"];
const FABRIC_INSTALLERS: &str = "https://meta.fabricmc.net/v2/versions/installer";
const NEED_FREE: u64 = 600 * 1024 * 1024;

pub fn fabric_url(mc: &str, loader: &str, installer: &str) -> String {
    format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader}/{installer}/server/jar")
}

// 버전 정보(json)의 서버 jar 정보: (주소, sha1, 크기). 서버 jar가 없는 아주 옛 버전은 None.
pub fn vanilla_server_file(version: &serde_json::Value) -> Option<(String, String, Option<u64>)> {
    let s = &version["downloads"]["server"];
    let url = s["url"].as_str()?;
    let sha1 = s["sha1"].as_str().filter(|h| h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit()))?;
    crate::packs::https_host_in(url, &SERVER_HOSTS).then(|| (url.to_string(), sha1.to_lowercase(), s["size"].as_u64()))
}

// 서버 jar인지 확인 (지문이 없거나 약할 때): zip이 열리고 Main-Class가 있는지만 본다. label은 안내 글에 쓸 이름(Fabric·Paper …).
pub fn check_server_jar(jar: &Path, label: &str) -> Result<(), String> {
    let size = std::fs::metadata(jar).map_err(|e| e.to_string())?.len();
    if size < 1024 {
        return Err(format!("받은 {label} 서버 파일이 너무 작아요."));
    }
    let f = std::fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| format!("받은 {label} 서버 파일이 올바르지 않아요."))?;
    let mut manifest = String::new();
    let entry = zip.by_name("META-INF/MANIFEST.MF").map_err(|_| format!("받은 {label} 서버 파일에 실행 정보가 없어요."))?;
    std::io::Read::read_to_string(&mut std::io::Read::take(entry, 64 * 1024), &mut manifest).map_err(|e| e.to_string())?;
    if !manifest.lines().any(|l| l.trim_start().starts_with("Main-Class:")) {
        return Err(format!("받은 {label} 서버 파일에 실행 정보(Main-Class)가 없어요."));
    }
    Ok(())
}

pub fn check_fabric_jar(jar: &Path) -> Result<(), String> {
    check_server_jar(jar, "Fabric")
}

async fn fabric_installer_version(cancel: &CancellationToken) -> Result<String, String> {
    let client = http::client();
    let list = tokio::select! {
        _ = cancel.cancelled() => return Err(control::CANCELLED.into()),
        r = http::get_json_limited(&client, FABRIC_INSTALLERS, 2 * 1024 * 1024, Duration::from_secs(15)) => r.map_err(|e| format!("Fabric 설치 도구 목록을 받지 못했어요. ({e})"))?,
    };
    list.as_array()
        .into_iter()
        .flatten()
        .find(|v| v["stable"] == true)
        .and_then(|v| v["version"].as_str())
        .filter(|v| crate::game::instance::safe_version(v))
        .map(String::from)
        .ok_or_else(|| "Fabric 설치 도구 버전을 찾지 못했어요.".into())
}

pub const PACK_UNFINISHED: &str = "모드팩 모드를 아직 다 받지 못한 서버예요. 다시 받기를 눌러 모드팩부터 이어서 받아 주세요.";

// 서버 파일을 받고 info의 installed·launch를 채운 뒤 저장한다 (이미 받은 서버 파일이 맞으면 건너뛴다).
pub async fn install(info: &mut ServerInfo, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    // 모드팩 단계가 끝나지 않은 서버는 설치 완료로 만들지 않는다 (run.rs pack_gate가 먼저 끝내고 표시를 지운다)
    if info.pack_pending.is_some() {
        return Err(PACK_UNFINISHED.into());
    }
    if !SUPPORTED.contains(&info.loader.as_str()) {
        return Err("이 모드 로더의 서버는 아직 받을 수 없어요.".into());
    }
    let dir = model::dir_of(&info.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::core::system::ensure_free_space(&dir, NEED_FREE)?;
    log(&format!("단계: {STAGE_SERVER}"));
    let (mc, loader) = (info.mc_version.clone(), info.loader.clone());
    match loader.as_str() {
        "vanilla" => {
            let meta = library::meta_dir();
            let version = client_install::ensure_version_json(&meta, &mc, false, &cancel, log).await?;
            let (url, sha1, size) = vanilla_server_file(&version).ok_or_else(|| format!("마인크래프트 {mc}은(는) 서버 파일이 없어서 서버로 쓸 수 없어요."))?;
            log(&format!("마인크래프트 {mc} 서버 파일을 받는 중..."));
            download::download_all(vec![DlFile { url, path: dir.join(VANILLA_JAR), sha1: Some(sha1), size }], STAGE_SERVER, true, cancel, log).await?;
            info.launch = Some(Launch::Jar { jar: VANILLA_JAR.into() });
        }
        "fabric" => {
            let installer = fabric_installer_version(&cancel).await?;
            let url = fabric_url(&mc, &info.loader_version, &installer);
            log(&format!("Fabric {} 서버 파일을 받는 중...", info.loader_version));
            let jar = dir.join(FABRIC_JAR);
            let _ = std::fs::remove_file(&jar); // 지문이 없어서 늘 새로 받는다
            download::download_all(vec![DlFile { url, path: jar.clone(), sha1: None, size: None }], STAGE_SERVER, false, cancel, log).await.map_err(|e| {
                if e.contains("HTTP 400") || e.contains("HTTP 404") {
                    format!("Fabric {}은(는) 마인크래프트 {mc} 서버에서 쓸 수 없어요. 다른 버전을 골라 주세요.", info.loader_version)
                } else {
                    e
                }
            })?;
            if let Err(e) = check_fabric_jar(&jar) {
                let _ = std::fs::remove_file(&jar);
                return Err(e);
            }
            info.launch = Some(Launch::Jar { jar: FABRIC_JAR.into() });
        }
        "forge" | "neoforge" => info.launch = Some(super::loader::install_forge_like(info, &dir, &cancel, log).await?),
        "quilt" => info.launch = Some(super::loader::install_quilt(info, &dir, &cancel, log).await?),
        "spigot" | "craftbukkit" => info.launch = Some(super::buildtools::install(info, &dir, &cancel, log).await?),
        "paper" | "purpur" | "folia" => info.launch = Some(super::paper::install(&loader, &mc, &info.loader_version, &dir, STAGE_SERVER, cancel, log).await?),
        _ => return Err("이 모드 로더의 서버는 아직 받을 수 없어요.".into()),
    }
    // 받는 동안 설정에서 바꾼 것(이름·포트·메모리)을 옛 값으로 덮어쓰지 않게 설치한 결과만 적는다
    let launch = info.launch.take();
    *info = model::update(&info.id, |s| {
        s.installed = true;
        s.launch = launch;
        Ok(())
    })?;
    log("서버 파일 준비 완료");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-srv-install-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn vanilla_file_from_version_json() {
        let sha = "a".repeat(40);
        let ok = json!({ "downloads": { "server": { "url": "https://piston-data.mojang.com/v1/objects/x/server.jar", "sha1": sha, "size": 5 } } });
        assert_eq!(vanilla_server_file(&ok).unwrap().2, Some(5));
        // 서버 jar가 없는 옛 버전, 지문이 이상한 것, 허용되지 않은 주소는 거부
        assert!(vanilla_server_file(&json!({ "downloads": {} })).is_none());
        assert!(vanilla_server_file(&json!({ "downloads": { "server": { "url": "https://piston-data.mojang.com/a", "sha1": "zz" } } })).is_none());
        assert!(vanilla_server_file(&json!({ "downloads": { "server": { "url": "https://evil.example/a", "sha1": sha } } })).is_none());
        assert!(vanilla_server_file(&json!({ "downloads": { "server": { "url": "http://piston-data.mojang.com/a", "sha1": sha } } })).is_none());
    }

    #[test]
    fn fabric_urls_and_jar_check() {
        assert_eq!(fabric_url("1.20.1", "0.16.14", "1.0.1"), "https://meta.fabricmc.net/v2/versions/loader/1.20.1/0.16.14/1.0.1/server/jar");
        let d = tmp("fabric");
        let big = vec![0u8; 2000];
        make_zip(&d.join("ok.jar"), &[("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\nMain-Class: net.fabricmc.installer.ServerLauncher\n"), ("pad.bin", &big)]);
        assert!(check_fabric_jar(&d.join("ok.jar")).is_ok());
        make_zip(&d.join("nomain.jar"), &[("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\n"), ("pad.bin", &big)]);
        assert!(check_fabric_jar(&d.join("nomain.jar")).is_err());
        std::fs::write(d.join("notzip.jar"), vec![1u8; 3000]).unwrap();
        assert!(check_fabric_jar(&d.join("notzip.jar")).is_err());
        std::fs::write(d.join("tiny.jar"), b"x").unwrap();
        assert!(check_fabric_jar(&d.join("tiny.jar")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    // 실제 서버 확인 시험(평소엔 건너뜀): MYLAUNCHER_USER_DATA=임시폴더 cargo test live_server_ -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_server_install() {
        for (loader, mc, lv) in [("vanilla", "1.20.1", ""), ("fabric", "1.20.1", "0.16.14"), ("paper", "1.20.1", "196"), ("purpur", "1.20.1", "2062"), ("folia", "1.20.1", "17")] {
            let mut info = model::create(&format!("live {loader}"), mc, loader, lv, 25999).unwrap();
            install(&mut info, CancellationToken::new(), &|l| println!("[{loader}] {l}")).await.unwrap();
            assert!(info.installed);
            let Some(Launch::Jar { jar }) = &info.launch else { panic!("jar 실행 방법이어야 해요") };
            let size = std::fs::metadata(model::dir_of(&info.id).join(jar)).unwrap().len();
            println!("{loader}: {jar} {size} bytes");
            assert!(size > 10_000);
        }
    }

    #[test]
    fn supported_loaders() {
        assert_eq!(SUPPORTED, ["vanilla", "fabric", "forge", "neoforge", "quilt", "paper", "purpur", "folia", "spigot", "craftbukkit"]);
    }
}
