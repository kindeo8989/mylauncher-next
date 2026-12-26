// 서버용 모드 로더 설치: Forge·NeoForge(공식 설치 프로그램 --installServer), Quilt(공식 설치 도구 install server).
// Java는 마인크래프트 버전에 맞는 것을 쓴다 (서버를 켤 때와 같은 규칙). 설치 도구는 클라이언트 쪽과 같은 캐시(meta/.mylauncher/installers)에 받는다.
use super::model::{Launch, ServerInfo};
use crate::core::http;
use crate::core::system::HiddenWindow;
use crate::game::download::{self, DlFile};
use crate::game::{control, install as client_install, java, library, settings};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncBufReadExt;
use tokio_util::sync::CancellationToken;

pub const STAGE_LOADER: &str = "모드 로더 설치 중";
const QUILT_INSTALLERS: &str = "https://meta.quiltmc.org/v3/versions/installer";
const QUILT_HOSTS: [&str; 1] = ["maven.quiltmc.org"];
const QUILT_JAR: &str = "quilt-server-launch.jar";
const RUN_LIMIT: Duration = Duration::from_secs(20 * 60);

// 이 서버를 켤 때 쓸 Java (설치 도구를 돌릴 때도 같은 것을 쓴다)
pub async fn server_java(info: &ServerInfo, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<PathBuf, String> {
    let meta = library::meta_dir();
    let version = client_install::ensure_version_json(&meta, &info.mc_version, false, cancel, log).await?;
    let (component, need) = client_install::java_requirement(&version);
    let global = settings::load();
    let prefs = settings::JavaPrefs::new(&global, Some(info.java_path.clone()).filter(|p| !p.is_empty()));
    let choice = java::ensure_java(prefs.for_need(need).as_deref(), &component, need, false, cancel.clone(), log).await?;
    if !java::java_ok(need, choice.major) {
        return Err(format!("이 서버에는 Java {need}이(가) 필요해요. (찾은 Java: {})", choice.major));
    }
    Ok(choice.java)
}

pub(super) fn cache_dir() -> PathBuf {
    library::meta_dir().join(".mylauncher").join("installers")
}

// 설치가 끝난 서버 폴더에서 실행 방법을 찾는다.
//  Forge 1.17+·NeoForge: libraries/.../win_args.txt (없으면 unix_args.txt) 를 `@파일`로
//  그 이전 Forge: 폴더의 forge-<버전>.jar (또는 -universal.jar)
pub fn find_launch(dir: &Path, loader: &str, mc: &str, lv: &str) -> Option<Launch> {
    let full = format!("{mc}-{lv}");
    let folder = match loader {
        "forge" => format!("libraries/net/minecraftforge/forge/{full}"),
        "neoforge" if mc == "1.20.1" => format!("libraries/net/neoforged/forge/{full}"),
        "neoforge" => format!("libraries/net/neoforged/neoforge/{lv}"),
        _ => return None,
    };
    for name in ["win_args.txt", "unix_args.txt"] {
        let rel = format!("{folder}/{name}");
        if dir.join(&rel).is_file() {
            return Some(Launch::Args { args_file: rel });
        }
    }
    if loader == "forge" {
        for name in [format!("forge-{full}.jar"), format!("forge-{full}-universal.jar")] {
            if dir.join(&name).is_file() {
                return Some(Launch::Jar { jar: name });
            }
        }
    }
    None
}

async fn expected_sha1(url: &str, cancel: &CancellationToken) -> Option<String> {
    let client = http::client_no_redirect();
    let sha_url = format!("{url}.sha1");
    let text = tokio::select! {
        _ = cancel.cancelled() => return None,
        r = http::get_limited(&client, &sha_url, 200, Duration::from_secs(15), &[]) => r.ok().map(|b| String::from_utf8_lossy(&b).trim().to_lowercase()),
    };
    text.filter(|t| t.len() == 40 && t.chars().all(|c| c.is_ascii_hexdigit()))
}

// 설치 도구를 돌리고 출력의 마지막 줄들을 모아 둔다. 끝나면 종료 상태를 돌려준다.
async fn run_tool(label: &str, cmd: tokio::process::Command, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    run_tool_with(label, cmd, cancel, log, RUN_LIMIT, &|l| l.contains("Downloading") || l.contains("Extracting") || l.contains("Processor") || l.contains("Task:") || l.contains("Installing"), 8).await
}

// limit: 이보다 오래 걸리면 멈춘다 · show: 진행으로 보일 줄인지 · every: 보일 줄 중 몇 번째마다 하나씩 로그로 보낼지
pub(super) async fn run_tool_with(
    label: &str,
    mut cmd: tokio::process::Command,
    cancel: &CancellationToken,
    log: &(dyn Fn(&str) + Sync),
    limit: Duration,
    show: &(dyn Fn(&str) -> bool + Sync),
    every: u32,
) -> Result<(), String> {
    let mut child = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .creation_flags_hidden()
        .spawn()
        .map_err(|e| format!("{label} 설치 프로그램을 실행하지 못했어요. ({e})"))?;
    let mut out = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut err = tokio::io::BufReader::new(child.stderr.take().unwrap()).lines();
    let mut tail: Vec<String> = vec![];
    let (mut out_open, mut err_open) = (true, true);
    let mut shown = 0u32;
    let deadline = tokio::time::sleep(limit);
    tokio::pin!(deadline);
    let status = loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(control::CANCELLED.into());
            }
            _ = &mut deadline => {
                let _ = child.kill().await;
                return Err(format!("{label} 설치가 너무 오래 걸려서 멈췄어요."));
            }
            line = out.next_line(), if out_open => match line {
                Ok(Some(l)) => {
                    // 진행 줄은 많아서 몇 개만 보여 준다
                    if show(&l) {
                        shown += 1;
                        if shown % every == 1 || every == 1 { log(&format!("[{label}] {}", l.trim())); }
                    }
                    tail.push(l);
                    if tail.len() > 30 { tail.remove(0); }
                }
                _ => out_open = false,
            },
            line = err.next_line(), if err_open => match line {
                Ok(Some(l)) => { tail.push(l); if tail.len() > 30 { tail.remove(0); } }
                _ => err_open = false,
            },
            s = child.wait() => break s.map_err(|e| e.to_string())?,
        }
    };
    if !status.success() {
        for l in tail.iter().rev().take(8).collect::<Vec<_>>().into_iter().rev() {
            log(&format!("[{label}] {l}"));
        }
        return Err(format!("{label} 서버 설치에 실패했어요. (종료 코드 {})", status.code().map(|c| c.to_string()).unwrap_or("?".into())));
    }
    Ok(())
}

// Forge·NeoForge
pub async fn install_forge_like(info: &ServerInfo, dir: &Path, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<Launch, String> {
    let (loader, mc, lv) = (info.loader.as_str(), info.mc_version.as_str(), info.loader_version.as_str());
    let label = if loader == "neoforge" { "NeoForge" } else { "Forge" };
    if lv.is_empty() || !crate::game::instance::safe_version(lv) {
        return Err(format!("{label} 버전을 골라 주세요."));
    }
    let lv = &tokio::select! {
        _ = cancel.cancelled() => return Err(control::CANCELLED.into()),
        v = crate::game::versions::installer_version(loader, mc, lv) => v,
    };
    let (url, file_name) = client_install::installer_url(loader, mc, lv).ok_or("설치할 수 없는 모드 로더예요.")?;
    let installer = cache_dir().join(file_name);
    let sha1 = expected_sha1(&url, cancel).await;
    if sha1.is_none() {
        // 지문 없이 java -jar로 실행하는 파일이라, 믿을 서버(maven)에서 직접 받을 때만 계속한다
        if !crate::core::trusted::is_trusted(&url) {
            return Err(format!("{label} 설치 파일의 지문(sha1)을 받지 못했고 믿을 서버도 아니라서 받지 않았어요."));
        }
        log(&format!("경고: {label} 설치 파일의 지문(sha1)을 받지 못해 지문 확인 없이 받아요. (믿을 서버에서만 받아요)"));
    }
    log(&format!("{label} {lv} 설치 프로그램을 받는 중..."));
    let quiet = |t: &str| {
        if !t.starts_with(&format!("{STAGE_LOADER}...")) {
            log(t)
        }
    };
    download::download_all(vec![DlFile { url, path: installer.clone(), sha1, size: None }], STAGE_LOADER, true, cancel.clone(), &quiet).await.map_err(|e| {
        if e.contains("HTTP 404") {
            format!("{label} {lv} 설치 파일을 찾지 못했어요. 다른 버전을 골라 주세요.")
        } else {
            e
        }
    })?;
    // 아주 옛 방식의 설치 프로그램은 거부한다 (클라이언트와 같은 규칙)
    let jar = installer.clone();
    tauri::async_runtime::spawn_blocking(move || client_install::installer_info(&jar).map(|_| ())).await.map_err(|e| e.to_string())??;
    let java = server_java(info, cancel, log).await?;
    log(&format!("단계: {STAGE_LOADER}"));
    log(&format!("{label} {lv} 서버 설치 중... (처음에는 몇 분 걸릴 수 있어요)"));
    let mut cmd = tokio::process::Command::new(&java);
    cmd.arg("-jar").arg(&installer).arg("--installServer").arg(dir).current_dir(dir);
    run_tool(label, cmd, cancel, log).await?;
    let launch = find_launch(dir, loader, mc, lv).ok_or_else(|| format!("{label} 설치는 끝났지만 서버를 켤 파일을 찾지 못했어요."))?;
    log(&format!("{label} 설치 완료"));
    Ok(launch)
}

// 실행 jar가 zip이고 Main-Class가 있는지 (Quilt의 실행 jar는 라이브러리를 가리키는 작은 파일이라 크기는 보지 않는다)
fn check_launcher_jar(jar: &Path) -> Result<(), String> {
    let f = std::fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut manifest = String::new();
    let entry = zip.by_name("META-INF/MANIFEST.MF").map_err(|e| e.to_string())?;
    std::io::Read::read_to_string(&mut std::io::Read::take(entry, 64 * 1024), &mut manifest).map_err(|e| e.to_string())?;
    if manifest.lines().any(|l| l.trim_start().starts_with("Main-Class:")) {
        Ok(())
    } else {
        Err("Main-Class 없음".into())
    }
}

// Quilt 설치 도구의 주소와 버전 (공식 메타 서버가 알려 준다, 허용된 maven 주소만)
fn pick_quilt_installer(list: &serde_json::Value) -> Option<(String, String)> {
    list.as_array()?.iter().find_map(|v| {
        let (url, ver) = (v["url"].as_str()?, v["version"].as_str()?);
        (crate::game::instance::safe_version(ver) && crate::packs::https_host_in(url, &QUILT_HOSTS)).then(|| (url.to_string(), ver.to_string()))
    })
}

pub async fn install_quilt(info: &ServerInfo, dir: &Path, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<Launch, String> {
    let (mc, lv) = (info.mc_version.as_str(), info.loader_version.as_str());
    if lv.is_empty() || !crate::game::instance::safe_version(lv) {
        return Err("Quilt 버전을 골라 주세요.".into());
    }
    let client = http::client();
    let list = tokio::select! {
        _ = cancel.cancelled() => return Err(control::CANCELLED.into()),
        r = http::get_json_limited(&client, QUILT_INSTALLERS, 2 * 1024 * 1024, Duration::from_secs(15)) => r.map_err(|e| format!("Quilt 설치 도구 목록을 받지 못했어요. ({e})"))?,
    };
    let (url, ver) = pick_quilt_installer(&list).ok_or("Quilt 설치 도구를 찾지 못했어요.")?;
    let installer = cache_dir().join(format!("quilt-installer-{ver}.jar"));
    let sha1 = expected_sha1(&url, cancel).await;
    if sha1.is_none() && !crate::core::trusted::is_trusted(&url) {
        return Err("Quilt 설치 도구의 지문(sha1)을 받지 못했고 믿을 서버도 아니라서 받지 않았어요.".into());
    }
    log(&format!("Quilt 설치 도구 {ver}를 받는 중..."));
    download::download_all(vec![DlFile { url, path: installer.clone(), sha1, size: None }], STAGE_LOADER, true, cancel.clone(), &|t: &str| {
        if !t.starts_with(&format!("{STAGE_LOADER}...")) {
            log(t)
        }
    })
    .await?;
    let java = server_java(info, cancel, log).await?;
    log(&format!("단계: {STAGE_LOADER}"));
    log(&format!("Quilt {lv} 서버 설치 중..."));
    let _ = std::fs::remove_file(dir.join(QUILT_JAR));
    let mut cmd = tokio::process::Command::new(&java);
    cmd.arg("-jar").arg(&installer).args(["install", "server", mc, lv, "--download-server"]).arg(format!("--install-dir={}", dir.display())).current_dir(dir);
    run_tool("Quilt", cmd, cancel, log).await.map_err(|e| {
        if e.contains("종료 코드") {
            format!("{e} Quilt {lv}이(가) 마인크래프트 {mc}에서 쓸 수 없는 버전일 수 있어요.")
        } else {
            e
        }
    })?;
    let jar = dir.join(QUILT_JAR);
    check_launcher_jar(&jar).map_err(|_| "Quilt 설치는 끝났지만 서버 실행 파일이 올바르지 않아요.".to_string())?;
    log("Quilt 설치 완료");
    Ok(Launch::Jar { jar: QUILT_JAR.into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-srv-loader-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(d: &Path, rel: &str) {
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[test]
    fn forge_args_file_is_found() {
        let d = tmp("forge");
        touch(&d, "libraries/net/minecraftforge/forge/1.20.1-47.4.26/unix_args.txt");
        assert_eq!(find_launch(&d, "forge", "1.20.1", "47.4.26"), Some(Launch::Args { args_file: "libraries/net/minecraftforge/forge/1.20.1-47.4.26/unix_args.txt".into() }));
        touch(&d, "libraries/net/minecraftforge/forge/1.20.1-47.4.26/win_args.txt");
        assert!(matches!(find_launch(&d, "forge", "1.20.1", "47.4.26"), Some(Launch::Args { args_file }) if args_file.ends_with("win_args.txt")));
        assert_eq!(find_launch(&d, "forge", "1.20.1", "47.0.0"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn neoforge_folders_by_version() {
        let d = tmp("neo");
        touch(&d, "libraries/net/neoforged/forge/1.20.1-47.1.106/win_args.txt");
        touch(&d, "libraries/net/neoforged/neoforge/21.1.172/win_args.txt");
        assert!(matches!(find_launch(&d, "neoforge", "1.20.1", "47.1.106"), Some(Launch::Args { .. })));
        assert!(matches!(find_launch(&d, "neoforge", "1.21.1", "21.1.172"), Some(Launch::Args { .. })));
        assert_eq!(find_launch(&d, "neoforge", "1.21.1", "21.1.1"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn old_forge_uses_jar() {
        let d = tmp("oldforge");
        touch(&d, "forge-1.12.2-14.23.5.2860.jar");
        assert_eq!(find_launch(&d, "forge", "1.12.2", "14.23.5.2860"), Some(Launch::Jar { jar: "forge-1.12.2-14.23.5.2860.jar".into() }));
        touch(&d, "forge-1.16.5-36.2.39-universal.jar");
        assert_eq!(find_launch(&d, "forge", "1.16.5", "36.2.39"), Some(Launch::Jar { jar: "forge-1.16.5-36.2.39-universal.jar".into() }));
        assert_eq!(find_launch(&d, "fabric", "1.20.1", "0.1"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn quilt_installer_must_come_from_quilt_maven() {
        let ok = json!([{ "url": "https://maven.quiltmc.org/repository/release/org/quiltmc/quilt-installer/0.11.0/quilt-installer-0.11.0.jar", "version": "0.11.0" }]);
        assert_eq!(pick_quilt_installer(&ok).unwrap().1, "0.11.0");
        // 허용되지 않은 주소는 건너뛰고 다음 것을 쓴다
        let mixed = json!([{ "url": "https://evil.example/a.jar", "version": "9.9.9" }, { "url": "https://maven.quiltmc.org/x.jar", "version": "0.10.0" }]);
        assert_eq!(pick_quilt_installer(&mixed).unwrap().1, "0.10.0");
        assert!(pick_quilt_installer(&json!([{ "url": "http://maven.quiltmc.org/x.jar", "version": "1.0" }])).is_none());
        assert!(pick_quilt_installer(&json!([])).is_none());
    }

    // 실제 서버 확인 시험(평소엔 건너뜀): MYLAUNCHER_USER_DATA=임시폴더 cargo test live_loader -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_loader_install() {
        for (loader, mc) in [("forge", "1.20.1"), ("neoforge", "1.21.1"), ("quilt", "1.20.1")] {
            let r = crate::game::versions::versions_loader(loader.into(), mc.into()).await;
            let list = r["versions"].as_array().expect("버전 목록");
            let pick = list.iter().find(|x| x["recommended"] == true).unwrap_or(&list[0]);
            let lv = pick["version"].as_str().unwrap().to_string();
            println!("[{loader}] {mc} {lv}");
            let mut info = super::super::model::create(&format!("live {loader}"), mc, loader, &lv, 25998).unwrap();
            super::super::install::install(&mut info, CancellationToken::new(), &|l| println!("[{loader}] {l}")).await.unwrap();
            assert!(info.installed);
            println!("[{loader}] launch = {:?}", info.launch);
        }
    }
}
