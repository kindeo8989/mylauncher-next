// 마인크래프트 본체와 모드 로더(Forge·NeoForge·Fabric·Quilt)를 설치한다. 폴더 모양은 공식 런처와 같다 (공용 폴더 meta 아래):
//   versions/<버전>/<버전>.json·.jar, libraries/<maven 경로>, assets/indexes·objects, assets/log_configs,
//   versions/<로더 버전 이름>/<로더 버전 이름>.json
// 어떤 버전·로더를 깔지는 인스턴스(instance.rs)가 정한다.
use crate::core::http;
use crate::core::relpath;
use crate::core::system::HiddenWindow;
use crate::game::download::{self, DlFile};
use crate::game::instance::Instance;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncBufReadExt;
use tokio_util::sync::CancellationToken;

// 기본(서버) 인스턴스의 버전. 서버와 같은 Forge 버전이라 설치 파일 지문(sha1)·크기도 고정해 둔다.
pub const MC_VERSION: &str = "1.20.1";
pub const FORGE_VERSION: &str = "47.4.26";
const FORGE_INSTALLER_SHA1: &str = "27b38c97615d138101caa13c01e6bfda6176dea3";
const FORGE_INSTALLER_SIZE: u64 = 8_837_089;
pub const VERSION_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES: &str = "https://resources.download.minecraft.net";
pub const STAGE_GAME: &str = "게임 파일 받는 중";
pub const STAGE_FORGE: &str = "모드 로더 설치 중";

fn version_json(meta: &Path, id: &str) -> PathBuf {
    meta.join("versions").join(id).join(format!("{id}.json"))
}

// 이 인스턴스의 게임 본체와 모드 로더가 이미 깔려 있는지. 파일이 하나라도 없으면 false.
pub fn is_installed(meta: &Path, inst: &Instance) -> bool {
    let mc = &inst.mc_version;
    let vanilla = version_json(meta, mc).exists() && meta.join("versions").join(mc).join(format!("{mc}.jar")).exists();
    // 설치 끝 표시(version_id)가 있어야 설치됨으로 본다. 바닐라도 같다: json과 jar만 있고 받다 멈춘 경우를 거른다.
    match &inst.version_id {
        Some(id) => vanilla && version_json(meta, id).exists(),
        None => false,
    }
}

// 라이브러리·인자의 rules: 이 PC(윈도우 64비트)와 기능(features)에 맞는지.
pub fn rules_allow(rules: &Value, features: &dyn Fn(&str) -> bool) -> bool {
    let Some(list) = rules.as_array() else { return true };
    let mut allowed = false;
    for r in list {
        let mut matches = true;
        if let Some(os) = r["os"].as_object() {
            if let Some(name) = os.get("name").and_then(|v| v.as_str()) {
                matches &= name == "windows";
            }
            if let Some(arch) = os.get("arch").and_then(|v| v.as_str()) {
                matches &= arch == "x86_64" || (arch == "x86" && cfg!(target_arch = "x86"));
            }
        }
        if let Some(f) = r["features"].as_object() {
            for (k, v) in f {
                matches &= features(k) == v.as_bool().unwrap_or(false);
            }
        }
        if matches {
            allowed = r["action"] == "allow";
        }
    }
    allowed
}

// "group:artifact:version[:classifier][@ext]" → maven 경로
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let p: Vec<&str> = coords.split(':').collect();
    // 칸마다 글자·숫자와 . _ + - 만 (경로 글자·드라이브·예약 이름이 끼지 못하게), 확장자도 모양을 본다
    if !(3..=4).contains(&p.len()) || !p.iter().all(|c| relpath::is_safe_coord(c)) || !relpath::is_safe_ext(ext) {
        return None;
    }
    let file = if p.len() >= 4 { format!("{}-{}-{}.{ext}", p[1], p[2], p[3]) } else { format!("{}-{}.{ext}", p[1], p[2]) };
    let path = format!("{}/{}/{}/{}", p[0].replace('.', "/"), p[1], p[2], file);
    relpath::is_safe_rel(&path).then_some(path)
}

// 버전 정보에 적힌 파일 경로가 이상할 때의 오류 (조용히 건너뛰면 라이브러리가 빠진 채 켜지거나 설치가 어긋난다)
pub fn bad_path_error(what: &str) -> String {
    let what: String = what.chars().filter(|c| !c.is_control()).take(80).collect();
    format!("버전 정보의 파일 경로가 이상해요. 받은 파일이 잘못됐을 수 있어요. ({what})")
}

async fn get_json(url: &str, cancel: &CancellationToken) -> Result<Value, String> {
    let client = http::client();
    tokio::select! {
        _ = cancel.cancelled() => Err(crate::game::control::CANCELLED.into()),
        r = http::get_json_limited(&client, url, 64 * 1024 * 1024, Duration::from_secs(15)) => r.map_err(|e| format!("{url} 받기 실패: {e}")),
    }
}

// 옛 버전(1.12.2 이하)의 윈도우용 네이티브 파일 정보: downloads.classifiers["natives-windows"(-64)]
pub fn legacy_native(lib: &Value) -> Option<&Value> {
    let key = lib["natives"]["windows"].as_str()?.replace("${arch}", "64");
    let c = &lib["downloads"]["classifiers"][key.as_str()];
    c.is_object().then_some(c)
}

// 버전 정보(json)를 받아 둔다. 이미 있으면 그대로 쓴다 (verify면 다시 확인).
pub async fn ensure_version_json(meta: &Path, mc: &str, verify: bool, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<Value, String> {
    let file = version_json(meta, mc);
    if verify || !file.exists() {
        log("버전 목록을 가져오는 중...");
        let manifest = get_json(VERSION_MANIFEST, cancel).await?;
        let entry = manifest["versions"].as_array().and_then(|a| a.iter().find(|v| v["id"] == mc)).ok_or(format!("버전 목록에서 {mc}을(를) 찾지 못했어요."))?;
        let json_file = DlFile { url: entry["url"].as_str().unwrap_or("").into(), path: file.clone(), sha1: entry["sha1"].as_str().map(String::from), size: None };
        download::download_all(vec![json_file], STAGE_GAME, true, cancel.clone(), log).await?;
    }
    crate::core::jsonfile::read_json(&file)
}

// 이 버전에 필요한 Java: (Mojang의 Java 묶음 이름, 큰 번호). 정보가 없는 아주 옛 버전은 Java 8.
pub fn java_requirement(version: &Value) -> (String, u32) {
    let jv = &version["javaVersion"];
    (jv["component"].as_str().unwrap_or("jre-legacy").to_string(), jv["majorVersion"].as_u64().unwrap_or(8) as u32)
}

// 본체 파일 목록을 만든다 (에셋 목록은 여기서 바로 받아 둔다).
async fn vanilla_files(meta: &Path, mc: &str, version: &Value, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<Vec<DlFile>, String> {
    let vdir = meta.join("versions").join(mc);
    let mut files = vec![];
    let c = &version["downloads"]["client"];
    files.push(DlFile { url: c["url"].as_str().unwrap_or("").into(), path: vdir.join(format!("{mc}.jar")), sha1: c["sha1"].as_str().map(String::from), size: c["size"].as_u64() });
    let libs = meta.join("libraries");
    // 경로가 이상하면 건너뛰지 않고 오류로 멈춘다 (라이브러리가 빠진 채 설치가 끝나면 안 된다)
    let mut push = |a: &Value| -> Result<(), String> {
        if let Some(path) = a["path"].as_str() {
            if !relpath::is_safe_rel(path) {
                return Err(bad_path_error(path));
            }
            if let Some(url) = a["url"].as_str() {
                files.push(DlFile { url: url.into(), path: libs.join(path), sha1: a["sha1"].as_str().map(String::from), size: a["size"].as_u64() });
            }
        }
        Ok(())
    };
    for lib in version["libraries"].as_array().into_iter().flatten() {
        if !rules_allow(&lib["rules"], &|_| false) {
            continue;
        }
        push(&lib["downloads"]["artifact"])?;
        if let Some(n) = legacy_native(lib) {
            push(n)?;
        }
    }
    if let Some(f) = log_config(meta, version, &Value::Null)?.and_then(|c| c.dl) {
        files.push(f);
    }
    let ai = &version["assetIndex"];
    let index_id = ai["id"].as_str().filter(|i| crate::game::instance::safe_version(i)).ok_or("에셋 목록 정보가 없어요.")?;
    let index_file = DlFile {
        url: ai["url"].as_str().unwrap_or("").into(),
        path: meta.join("assets").join("indexes").join(format!("{index_id}.json")),
        sha1: ai["sha1"].as_str().map(String::from),
        size: ai["size"].as_u64(),
    };
    download::download_all(vec![index_file.clone()], STAGE_GAME, true, cancel.clone(), log).await?;
    let index: Value = crate::core::jsonfile::read_json(&index_file.path)?;
    for obj in index["objects"].as_object().into_iter().flat_map(|m| m.values()) {
        let Some(hash) = obj["hash"].as_str().filter(|h| h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit())) else { continue };
        files.push(DlFile {
            url: format!("{RESOURCES}/{}/{hash}", &hash[..2]),
            path: meta.join("assets").join("objects").join(&hash[..2]).join(hash),
            sha1: Some(hash.into()),
            size: obj["size"].as_u64(),
        });
    }
    Ok(files)
}

pub async fn install_vanilla(meta: &Path, mc: &str, version: &Value, verify: bool, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let files = vanilla_files(meta, mc, version, &cancel, log).await?;
    log(&format!("{mc} 파일 확인/다운로드 중... (처음에는 수백 MB라 몇 분 걸릴 수 있어요)"));
    download::download_all(files, STAGE_GAME, verify, cancel, log).await
}

// ---- 모드 로더 ----

// 설치 프로그램 주소와 받아 둘 파일 이름. Forge 버전 글자는 "<마인크래프트>-<Forge>" 모양이다.
// NeoForge는 1.20.1만 옛 이름(net.neoforged:forge)을 쓴다.
pub fn installer_url(loader: &str, mc: &str, lv: &str) -> Option<(String, String)> {
    match loader {
        "forge" => {
            let full = format!("{mc}-{lv}");
            Some((format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"), format!("forge-{full}-installer.jar")))
        }
        "neoforge" if mc == "1.20.1" => {
            let full = format!("{mc}-{lv}");
            Some((format!("https://maven.neoforged.net/releases/net/neoforged/forge/{full}/forge-{full}-installer.jar"), format!("neoforge-{full}-installer.jar")))
        }
        "neoforge" => Some((format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{lv}/neoforge-{lv}-installer.jar"), format!("neoforge-{lv}-installer.jar"))),
        _ => None,
    }
}

// 설치 프로그램이 할 일의 수로 퍼센트를 낸다. 설치 프로그램은 라이브러리마다 "Considering library …"를, 처리 단계마다 "  MainClass: …"를 한 줄씩 찍는다.
// 라이브러리를 다 보면 절반(처리 단계가 없으면 전부), 처리 단계를 하나 끝낼 때마다 나머지를 채운다. 프로그램이 끝나기 전에는 99%를 넘지 않는다.
#[derive(Default)]
pub struct InstallSteps {
    libs: u32,
    procs: u32,
    seen_libs: u32,
    seen_procs: u32,
}

impl InstallSteps {
    fn new(profile: &Value, version: &Value) -> Self {
        let count = |v: &Value| v["libraries"].as_array().map(|l| l.len()).unwrap_or(0) as u32;
        let client = |p: &&Value| p["sides"].as_array().is_none_or(|s| s.iter().any(|x| x == "client"));
        let procs = profile["processors"].as_array().map(|l| l.iter().filter(client).count()).unwrap_or(0) as u32;
        InstallSteps { libs: count(profile) + count(version), procs, ..Default::default() }
    }

    // 진행에 관한 줄이면 퍼센트를 돌려준다
    pub fn line(&mut self, l: &str) -> Option<u8> {
        if l.starts_with("Considering library") {
            self.seen_libs += 1;
        } else if l.trim_start().starts_with("MainClass:") {
            self.seen_procs += 1;
        } else {
            return None;
        }
        Some(self.percent())
    }

    fn percent(&self) -> u8 {
        let ratio = |n: u32, of: u32| if of == 0 { 0.0 } else { (n.min(of) as f64) / of as f64 };
        let lib_part = if self.procs > 0 { 50.0 } else { 100.0 };
        // 처리 단계가 시작됐으면 라이브러리는 다 본 것이다. 시작한 단계는 아직 끝나지 않았으니 하나 뺀다
        let p = if self.seen_procs > 0 { 50.0 + 50.0 * ratio(self.seen_procs - 1, self.procs) } else { lib_part * ratio(self.seen_libs, self.libs) };
        p.min(99.0) as u8
    }
}

// 설치 프로그램 안의 install_profile.json에서 설치될 버전 이름과 할 일의 수를 읽는다. 옛 방식(1.12.2 초기 이하) 설치 프로그램이면 Err.
pub fn installer_info(jar: &Path) -> Result<(String, InstallSteps), String> {
    let f = std::fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("설치 프로그램을 열지 못했어요. ({e})"))?;
    let entry = zip.by_name("install_profile.json").map_err(|_| "설치 프로그램에 설치 정보가 없어요.".to_string())?;
    let v: Value = serde_json::from_reader(std::io::Read::take(entry, 8 * 1024 * 1024)).map_err(|e| e.to_string())?;
    let version: Value = zip.by_name("version.json").ok().and_then(|e| serde_json::from_reader(std::io::Read::take(e, 8 * 1024 * 1024)).ok()).unwrap_or(Value::Null);
    if v["install"].is_object() {
        return Err("이 Forge 버전은 너무 오래된 설치 방식이라 아직 지원하지 않아요. 같은 마인크래프트 버전의 더 최신 Forge를 골라 주세요.".into());
    }
    let id = v["version"].as_str().filter(|s| crate::game::instance::safe_version(s)).map(String::from).ok_or("설치 정보에 버전 이름이 없어요.")?;
    Ok((id, InstallSteps::new(&v, &version)))
}

// Forge·NeoForge: 공식 설치 프로그램을 화면 없이(--installClient) 실행한다. 설치 프로그램이 라이브러리를 받고 처리 단계를 돌린다.
async fn install_with_installer(meta: &Path, loader: &str, mc: &str, lv: &str, java: &Path, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<String, String> {
    let label = if loader == "neoforge" { "NeoForge" } else { "Forge" };
    log(&format!("단계: {STAGE_FORGE}"));
    log(&format!("{label} {lv} 설치 중... (처음에는 몇 분 걸릴 수 있어요)"));
    let (url, file_name) = installer_url(loader, mc, lv).ok_or("설치할 수 없는 모드 로더예요.")?;
    let cache = meta.join(".mylauncher").join("installers");
    let installer = cache.join(file_name);
    // 지문(sha1): 서버용 버전은 코드에 고정해 둔 값, 그 밖에는 maven이 옆에 올려 둔 .sha1 파일을 쓴다.
    let pinned = loader == "forge" && mc == MC_VERSION && lv == FORGE_VERSION;
    let (sha1, size) = if pinned {
        (Some(FORGE_INSTALLER_SHA1.to_string()), Some(FORGE_INSTALLER_SIZE))
    } else {
        let client = http::client_no_redirect();
        let sha_url = format!("{url}.sha1");
        let text = tokio::select! {
            _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()),
            r = http::get_limited(&client, &sha_url, 200, Duration::from_secs(15), &[]) => r.ok().map(|b| String::from_utf8_lossy(&b).trim().to_lowercase()),
        };
        let sha = text.filter(|t| t.len() == 40 && t.chars().all(|c| c.is_ascii_hexdigit()));
        if sha.is_none() {
            // 지문 없이 java -jar로 실행하는 파일이라, 믿을 서버(maven)에서 직접 받을 때만 계속한다
            if !crate::core::trusted::is_trusted(&url) {
                return Err(format!("{label} 설치 파일의 지문(sha1)을 받지 못했고 믿을 서버도 아니라서 받지 않았어요."));
            }
            log(&format!("경고: {label} 설치 파일의 지문(sha1)을 받지 못해 지문 확인 없이 받아요. (믿을 서버에서만 받아요)"));
        }
        (sha, None)
    };
    // 설치 프로그램(몇 MB)을 받는 퍼센트는 보이지 않는다. 바로 뒤에 설치 퍼센트가 0부터 다시 시작해서 거꾸로 가는 것처럼 보인다.
    let percent_line = format!("{STAGE_FORGE}...");
    let quiet = |t: &str| {
        if !t.starts_with(&percent_line) {
            log(t)
        }
    };
    download::download_all(vec![DlFile { url, path: installer.clone(), sha1, size }], STAGE_FORGE, true, cancel.clone(), &quiet).await.map_err(|e| {
        if e.contains("HTTP 404") {
            format!("{label} {lv} 설치 파일을 찾지 못했어요. 다른 버전을 골라 주세요.")
        } else {
            e
        }
    })?;
    let jar = installer.clone();
    let (vid, mut work) = tauri::async_runtime::spawn_blocking(move || installer_info(&jar)).await.map_err(|e| e.to_string())??;
    // 설치 프로그램은 공식 런처 폴더인지 이 파일로 확인한다. 없으면 빈 목록으로 만든다.
    let profiles = meta.join("launcher_profiles.json");
    if !profiles.exists() {
        crate::core::jsonfile::write_atomic(&profiles, br#"{"profiles":{}}"#)?;
    }
    let mut child = tokio::process::Command::new(java)
        .arg("-jar")
        .arg(&installer)
        .arg("--installClient")
        .arg(meta)
        .current_dir(&cache)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .creation_flags_hidden()
        .spawn()
        .map_err(|e| format!("{label} 설치 프로그램을 실행하지 못했어요. ({e})"))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut out = tokio::io::BufReader::new(stdout).lines();
    let mut err = tokio::io::BufReader::new(stderr).lines();
    let mut tail: Vec<String> = vec![];
    let mut steps = 0u32;
    let mut shown = 0u8;
    let mut shown_at = std::time::Instant::now();
    log(&format!("{STAGE_FORGE}... 0%"));
    let status = loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(crate::game::control::CANCELLED.into());
            }
            line = out.next_line() => if let Ok(Some(l)) = line {
                // 퍼센트 줄은 0.3초에 한 번만 (로그가 쏟아지지 않게)
                if let Some(p) = work.line(&l) {
                    if p > shown && shown_at.elapsed() >= Duration::from_millis(300) {
                        shown = p;
                        shown_at = std::time::Instant::now();
                        log(&format!("{STAGE_FORGE}... {p}%"));
                    }
                }
                // 처리 단계 줄만 로그에 보여 준다 (설치 프로그램은 수백 줄을 찍는다).
                if l.starts_with("  Processor") || l.contains("Downloading library") || l.starts_with("Extracting") || l.contains("Task:") {
                    steps += 1;
                    if steps % 5 == 1 { log(&format!("[{label}] {}", l.trim())); }
                }
                tail.push(l);
                if tail.len() > 30 { tail.remove(0); }
            },
            line = err.next_line() => if let Ok(Some(l)) = line { tail.push(l); if tail.len() > 30 { tail.remove(0); } },
            s = child.wait() => break s.map_err(|e| e.to_string())?,
        }
    };
    if !status.success() || !version_json(meta, &vid).exists() {
        for l in tail.iter().rev().take(8).collect::<Vec<_>>().into_iter().rev() {
            log(&format!("[{label}] {l}"));
        }
        return Err(format!("{label} 설치에 실패했어요. (종료 코드 {})", status.code().map(|c| c.to_string()).unwrap_or("?".into())));
    }
    log(&format!("{label} 설치 완료: {vid}"));
    Ok(vid)
}

// Fabric·Quilt: 공식 메타 서버가 만들어 주는 버전 정보(json)를 저장하고, 거기 적힌 라이브러리를 받는다.
pub fn profile_url(loader: &str, mc: &str, lv: &str) -> Option<String> {
    match loader {
        "fabric" => Some(format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{lv}/profile/json")),
        "quilt" => Some(format!("https://meta.quiltmc.org/v3/versions/loader/{mc}/{lv}/profile/json")),
        _ => None,
    }
}

// 라이브러리 받을 곳은 https의 알려진 maven 서버만 허용한다.
fn allowed_maven(url: &str) -> bool {
    const HOSTS: [&str; 5] = ["maven.fabricmc.net", "maven.quiltmc.org", "libraries.minecraft.net", "repo1.maven.org", "maven.minecraftforge.net"];
    url::Url::parse(url).ok().is_some_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| HOSTS.contains(&h)))
}

async fn install_with_profile(meta: &Path, loader: &str, mc: &str, lv: &str, verify: bool, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<String, String> {
    let label = if loader == "quilt" { "Quilt" } else { "Fabric" };
    log(&format!("단계: {STAGE_FORGE}"));
    log(&format!("{label} 로더 {lv} 설치 중..."));
    let url = profile_url(loader, mc, lv).ok_or("설치할 수 없는 모드 로더예요.")?;
    let profile = get_json(&url, &cancel).await.map_err(|e| {
        if e.contains("HTTP 4") {
            format!("{label} {lv}은(는) 마인크래프트 {mc}에서 쓸 수 없어요. 다른 버전을 골라 주세요.")
        } else {
            e
        }
    })?;
    let vid = profile["id"].as_str().filter(|s| crate::game::instance::safe_version(s)).ok_or("로더 정보에 버전 이름이 없어요.")?.to_string();
    if profile["inheritsFrom"].as_str() != Some(mc) {
        return Err("로더 정보가 고른 마인크래프트 버전과 맞지 않아요.".into());
    }
    let libs = meta.join("libraries");
    let mut files = vec![];
    for lib in profile["libraries"].as_array().into_iter().flatten() {
        let name = lib["name"].as_str().unwrap_or("");
        let path = maven_path(name).ok_or_else(|| bad_path_error(name))?;
        let base = lib["url"].as_str().unwrap_or("https://libraries.minecraft.net/");
        let full = format!("{}/{path}", base.trim_end_matches('/'));
        if !allowed_maven(&full) {
            return Err(format!("{label} 라이브러리 주소가 허용 목록에 없어요: {base}"));
        }
        files.push(DlFile { url: full, path: libs.join(path), sha1: lib["sha1"].as_str().map(String::from), size: lib["size"].as_u64() });
    }
    download::download_all(files, STAGE_FORGE, verify, cancel, log).await?;
    crate::core::jsonfile::write_json(&version_json(meta, &vid), &profile, true)?;
    log(&format!("{label} 설치 완료: {vid}"));
    Ok(vid)
}

// 인스턴스의 모드 로더를 설치하고, 실행할 버전 이름을 돌려준다. vanilla면 마인크래프트 버전 그대로.
pub async fn install_loader(meta: &Path, inst: &Instance, java: &Path, verify: bool, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<String, String> {
    let (mc, lv) = (inst.mc_version.as_str(), inst.loader_version.as_str());
    match inst.loader.as_str() {
        "vanilla" => Ok(mc.to_string()),
        "forge" | "neoforge" => install_with_installer(meta, &inst.loader, mc, lv, java, cancel, log).await,
        "fabric" | "quilt" => install_with_profile(meta, &inst.loader, mc, lv, verify, cancel, log).await,
        _ => Err("모르는 모드 로더예요.".into()),
    }
}

// 로더 버전 정보와 본체 정보를 합친다 (로더가 앞).
pub fn resolved_version(meta: &Path, id: &str) -> Result<(Value, Value), String> {
    let read = |vid: &str| crate::core::jsonfile::read_json::<Value>(&version_json(meta, vid));
    let child = read(id)?;
    let parent = match child["inheritsFrom"].as_str() {
        Some(p) if crate::game::instance::safe_version(p) => read(p)?,
        _ => Value::Null,
    };
    Ok((child, parent))
}

// 라이브러리 파일 위치. 버전 정보의 path가 있으면 그것을, 없으면 이름(maven 좌표)에서 만든다. 이상한 경로는 오류다.
pub fn library_file(meta: &Path, lib: &Value) -> Result<PathBuf, String> {
    let path = match lib["downloads"]["artifact"]["path"].as_str() {
        Some(p) if relpath::is_safe_rel(p) => p.to_string(),
        Some(p) => return Err(bad_path_error(p)),
        None => {
            let name = lib["name"].as_str().unwrap_or("");
            maven_path(name).ok_or_else(|| bad_path_error(name))?
        }
    };
    Ok(meta.join("libraries").join(path))
}

// ---- 게임용 log4j 설정 파일 (logging.client) ----
// 옛 버전(1.7~1.16)의 log4j는 Log4Shell에 뚫려 있고, 이 파일(Mojang이 만든 안전 설정)이 막아 준다. 없는 채로 켜면 막기 없이 켜진다.

pub struct LogConfig {
    pub arg: String,        // 실행 인자 ("-Dlog4j.configurationFile=${path}")
    pub path: PathBuf,      // meta/assets/log_configs/<id>
    pub dl: Option<DlFile>, // 받을 곳과 지문 (정보가 있을 때)
}

// 로더 버전 정보는 logging을 비워 두거나 `{}`로 둔다. 그럴 때는 본체(부모) 것을 쓴다. id가 이상하면 오류.
pub fn log_config(meta: &Path, child: &Value, parent: &Value) -> Result<Option<LogConfig>, String> {
    let has = |v: &Value| v["logging"]["client"]["argument"].is_string() && v["logging"]["client"]["file"]["id"].is_string();
    let src = if has(child) { child } else { parent };
    let c = &src["logging"]["client"];
    let (Some(arg), Some(id)) = (c["argument"].as_str(), c["file"]["id"].as_str()) else { return Ok(None) };
    if !relpath::is_safe_file_name(id) {
        return Err(bad_path_error(id));
    }
    let path = meta.join("assets").join("log_configs").join(id);
    let f = &c["file"];
    let dl = f["url"].as_str().map(|url| DlFile { url: url.into(), path: path.clone(), sha1: f["sha1"].as_str().map(String::from), size: f["size"].as_u64() });
    Ok(Some(LogConfig { arg: arg.to_string(), path, dl }))
}

// 이 버전이 Log4Shell에 뚫린 log4j-core를 쓰는지 (로더와 본체 라이브러리를 합쳐서 본다)
pub fn log4j_vulnerable(child: &Value, parent: &Value) -> bool {
    let libs: Vec<Value> = [child, parent].iter().flat_map(|v| v["libraries"].as_array().into_iter().flatten()).filter_map(|l| l["name"].as_str()).map(|n| serde_json::json!({ "name": n })).collect();
    crate::game::server::log4shell::defence_for(&serde_json::json!({ "libraries": libs })) != crate::game::server::log4shell::Defence::None
}

// 파일이 있고 지문이 맞는지 (지문을 모르면 있기만 하면 된다)
pub fn log_config_ok(c: &LogConfig) -> bool {
    match c.dl.as_ref().and_then(|d| d.sha1.as_deref()) {
        Some(want) => download::sha1_file_cached(&c.path).is_some_and(|got| got.eq_ignore_ascii_case(want)),
        None => c.path.is_file(),
    }
}

// 켜기 전에: 안전 설정 파일이 있고 맞는지 보고, 아니면 다시 받는다. 없이는 켜면 안 되는 버전(log4j가 뚫린 것)이면 오류로 멈춘다.
// 파일이 이미 맞으면 인터넷 없이도 그대로 통과한다.
pub async fn ensure_log_config(meta: &Path, version_id: &str, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let (child, parent) = resolved_version(meta, version_id)?;
    let Some(c) = log_config(meta, &child, &parent)? else { return Ok(()) };
    if log_config_ok(&c) {
        return Ok(());
    }
    if let Some(d) = c.dl.clone() {
        log("게임 로그 안전 설정 파일을 다시 받아요.");
        match download::download_all(vec![d], STAGE_GAME, true, cancel.clone(), log).await {
            Ok(()) if log_config_ok(&c) => return Ok(()),
            Ok(()) => {}
            Err(e) if cancel.is_cancelled() => return Err(e),
            Err(e) => log(&format!("로그 설정 파일 받기 실패: {e}")),
        }
    }
    if log4j_vulnerable(&child, &parent) {
        return Err("게임 로그 안전 설정 파일을 받지 못했어요. 이 버전은 그 파일이 없으면 위험해서 게임을 켜지 않았어요. 인터넷을 확인하고 다시 해 주세요.".into());
    }
    log("알림: 게임 로그 설정 파일을 받지 못해 그 설정 없이 켜요. (이 버전은 괜찮아요)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn vanilla_needs_install_mark() {
        let dir = std::env::temp_dir().join(format!("ml-inst-{}", std::process::id()));
        let v = dir.join("versions").join("1.20.1");
        std::fs::create_dir_all(&v).unwrap();
        std::fs::write(v.join("1.20.1.json"), "{}").unwrap();
        std::fs::write(v.join("1.20.1.jar"), "x").unwrap();
        let mut inst = Instance { mc_version: "1.20.1".into(), loader: "vanilla".into(), ..Default::default() };
        // json과 jar만 있고 설치 끝 표시가 없으면(받다 멈춤) 설치됨이 아니다
        assert!(!is_installed(&dir, &inst));
        inst.version_id = Some("1.20.1".into());
        assert!(is_installed(&dir, &inst));
        std::fs::remove_file(v.join("1.20.1.jar")).unwrap();
        assert!(!is_installed(&dir, &inst));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn maven_paths() {
        assert_eq!(maven_path("org.lwjgl:lwjgl:3.3.1").unwrap(), "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1.jar");
        assert_eq!(maven_path("org.lwjgl:lwjgl:3.3.1:natives-windows").unwrap(), "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-windows.jar");
        assert_eq!(maven_path("a.b:c:1@zip").unwrap(), "a/b/c/1/c-1.zip");
        assert!(maven_path("a:..:1").is_none() && maven_path("a/b:c:1").is_none());
        assert_eq!(maven_path("de.x:mcp:1.20.1-2023.1:mappings@tar.gz").unwrap(), "de/x/mcp/1.20.1-2023.1/mcp-1.20.1-2023.1-mappings.tar.gz");
    }

    // 좌표·확장자에 경로 글자·드라이브·예약 이름·이중 점이 끼면 거부
    #[test]
    fn maven_path_rejects_odd_names() {
        for bad in [
            "a:b:1@../../x",
            "a:b:1@jar/../x",
            "a:b:1@C:\\x",
            "a:b:1@",
            "a:b:1@ja r",
            "a:b:1@a..b",
            "a:b:1@.jar",
            "a:b:1@aaaaaaaaaaa",
            "a:b:1@zip\\x",
            "C:\\x:b:1",
            "a:b:1:c:d",
            "a:b",
            "a:b:",
            ":b:1",
            "a:b:1:",
            "con:b:1",
            ".a:b:1",
            "a.:b:1",
            "a:b c:1",
            "a:b:1:cl\\x",
            "a:b:1:cl/x",
            "a:b:1:C:",
            "a::1",
            "a:b:1\u{0}",
            "a..b:c:1",
        ] {
            assert!(maven_path(bad).is_none(), "{bad:?} → {:?}", maven_path(bad));
        }
    }

    // 버전 정보의 artifact path: 절대·드라이브·역슬래시·.. 는 조용히 넘기지 않고 오류
    #[test]
    fn library_file_errors_on_bad_paths() {
        let meta = Path::new("C:\\meta");
        let ok = library_file(meta, &json!({"name":"a:b:1","downloads":{"artifact":{"path":"a/b/1/b-1.jar"}}})).unwrap();
        assert!(ok.ends_with("libraries\\a\\b\\1\\b-1.jar") || ok.ends_with("libraries/a/b/1/b-1.jar"));
        assert!(library_file(meta, &json!({"name":"a:b:1"})).unwrap().ends_with("b-1.jar")); // path가 없으면 이름에서
        for bad in ["/abs/x.jar", "C:/x.jar", "C:x.jar", "a\\b.jar", "..\\x.jar", "a/../x.jar", "\\\\host\\s\\x.jar", "", "a/nul.jar", "a/x.jar."] {
            let e = library_file(meta, &json!({"name":"a:b:1","downloads":{"artifact":{"path":bad}}})).unwrap_err();
            assert!(e.contains("파일 경로가 이상해요"), "{bad:?}");
        }
        assert!(library_file(meta, &json!({"name":"a:b:1@../x"})).is_err());
        assert!(library_file(meta, &json!({})).is_err());
    }

    // 설치할 때도 같다: 이상한 path가 있으면 받기 전에 멈춘다 (건너뛰지 않는다)
    #[test]
    fn vanilla_files_stops_on_bad_path() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let cancel = CancellationToken::new();
        let meta = Path::new("C:\\meta-not-used");
        for bad in ["C:/evil.jar", "/evil.jar", "a\\b.jar", "../evil.jar"] {
            let v = json!({"downloads":{"client":{}},"libraries":[{"name":"a:b:1","downloads":{"artifact":{"path":bad,"url":"https://libraries.minecraft.net/x","sha1":"0"}}}]});
            let e = rt.block_on(vanilla_files(meta, "1.0", &v, &cancel, &|_| {})).err().unwrap();
            assert!(e.contains("파일 경로가 이상해요"), "{bad}");
        }
        // 네이티브(옛 버전)의 path도 같다
        let v = json!({"downloads":{"client":{}},"libraries":[{"name":"a:b:1","natives":{"windows":"natives-windows"},"downloads":{"classifiers":{"natives-windows":{"path":"C:/x.jar","url":"https://libraries.minecraft.net/x"}}}}]});
        assert!(rt.block_on(vanilla_files(meta, "1.0", &v, &cancel, &|_| {})).is_err());
        // 로그 설정 id도 같다
        let v = json!({"downloads":{"client":{}},"libraries":[],"logging":{"client":{"argument":"-Dx=${path}","file":{"id":"..\\x.xml","url":"https://piston-data.mojang.com/x"}}}});
        assert!(rt.block_on(vanilla_files(meta, "1.0", &v, &cancel, &|_| {})).is_err());
    }

    // 진짜 버전 정보로 검사기가 멀쩡한 것을 거부하지 않는지 (인터넷 필요: cargo test live_ -- --ignored)
    // Mojang 버전 전체(release는 모두, 나머지는 일부)·Fabric·Quilt 프로필·Forge/NeoForge 설치 프로그램 속 정보를 훑는다.
    fn check_version_json(v: &Value, what: &str, bad: &mut Vec<String>, libs_seen: &mut usize) {
        let meta = Path::new("C:\\meta");
        for lib in v["libraries"].as_array().into_iter().flatten() {
            *libs_seen += 1;
            if lib["name"].as_str().is_some() || lib["downloads"]["artifact"]["path"].is_string() {
                if let Err(e) = library_file(meta, lib) {
                    bad.push(format!("{what}: {} {e}", lib["name"]));
                }
            }
            for a in [&lib["downloads"]["artifact"], legacy_native(lib).unwrap_or(&Value::Null)] {
                if let Some(p) = a["path"].as_str() {
                    if !relpath::is_safe_rel(p) {
                        bad.push(format!("{what}: path {p}"));
                    }
                }
            }
        }
        if let Err(e) = log_config(meta, v, &Value::Null) {
            bad.push(format!("{what}: logging {e}"));
        }
    }

    // 진짜 안전 설정 파일 다시 받기: 없을 때·망가졌을 때 (임시 폴더에만 쓴다)
    #[test]
    #[ignore]
    fn live_log_config_download() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let cancel = CancellationToken::new();
        let d = std::env::temp_dir().join(format!("mln-live-logcfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        rt.block_on(async {
            let manifest = get_json(VERSION_MANIFEST, &cancel).await.unwrap();
            for mc in ["1.7.10", "1.12.2", "1.16.5", "1.20.1"] {
                let url = manifest["versions"].as_array().unwrap().iter().find(|v| v["id"] == mc).unwrap()["url"].as_str().unwrap();
                let v = get_json(url, &cancel).await.unwrap();
                let vd = d.join("versions").join(mc);
                std::fs::create_dir_all(&vd).unwrap();
                std::fs::write(vd.join(format!("{mc}.json")), v.to_string()).unwrap();
                let c = log_config(&d, &v, &Value::Null).unwrap().unwrap();
                let _ = std::fs::remove_file(&c.path);
                ensure_log_config(&d, mc, &cancel, &|_| {}).await.unwrap();
                assert!(log_config_ok(&c), "{mc}: 없을 때");
                std::fs::write(&c.path, b"broken").unwrap();
                ensure_log_config(&d, mc, &cancel, &|_| {}).await.unwrap();
                assert!(log_config_ok(&c), "{mc}: 망가졌을 때");
                println!("{mc}: {} 다시 받기 확인, log4j 뚫림 {}", c.path.file_name().unwrap().to_string_lossy(), log4j_vulnerable(&v, &Value::Null));
            }
        });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[ignore]
    fn live_paths_real_metadata() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let client = http::client();
        let get = |url: String, max: usize| {
            let c = client.clone();
            async move { http::get_limited(&c, &url, max, Duration::from_secs(60), &[]).await.map_err(|e| format!("{url}: {e}")) }
        };
        let (mut bad, mut libs, mut docs) = (vec![], 0usize, 0usize);
        rt.block_on(async {
            let manifest: Value = serde_json::from_slice(&get(VERSION_MANIFEST.into(), 8 << 20).await.unwrap()).unwrap();
            let all = manifest["versions"].as_array().unwrap();
            let mut n = 0;
            for (i, e) in all.iter().enumerate() {
                if e["type"] != "release" && i % 6 != 0 {
                    continue;
                }
                let v: Value = serde_json::from_slice(&get(e["url"].as_str().unwrap().into(), 4 << 20).await.unwrap()).unwrap();
                check_version_json(&v, e["id"].as_str().unwrap(), &mut bad, &mut libs);
                n += 1;
            }
            docs += n;
            // Fabric·Quilt 프로필 (여러 마인크래프트 버전)
            for (loader, base) in [("fabric", "https://meta.fabricmc.net/v2/versions"), ("quilt", "https://meta.quiltmc.org/v3/versions")] {
                for mc in ["1.14.4", "1.16.5", "1.18.2", "1.20.1", "1.21.1", "1.21.4"] {
                    let lv: Value = serde_json::from_slice(&get(format!("{base}/loader/{mc}"), 1 << 20).await.unwrap()).unwrap();
                    let Some(ver) = lv[0]["loader"]["version"].as_str() else { continue };
                    let url = profile_url(loader, mc, ver).unwrap();
                    let p: Value = serde_json::from_slice(&get(url, 4 << 20).await.unwrap()).unwrap();
                    for l in p["libraries"].as_array().into_iter().flatten() {
                        if maven_path(l["name"].as_str().unwrap_or("")).is_none() {
                            bad.push(format!("{loader} {mc}: {}", l["name"]));
                        }
                    }
                    check_version_json(&p, &format!("{loader} {mc}"), &mut bad, &mut libs);
                    docs += 1;
                }
            }
            // Forge·NeoForge 설치 프로그램 속 version.json·install_profile.json
            for (loader, mc, lv) in
                [("forge", "1.20.1", "47.4.26"), ("forge", "1.12.2", "14.23.5.2860"), ("forge", "1.16.5", "36.2.39"), ("forge", "1.7.10", "10.13.4.1614-1.7.10"), ("neoforge", "1.21.1", "21.1.172")]
            {
                let Some((url, _)) = installer_url(loader, mc, lv) else { continue };
                let Ok(bytes) = get(url.clone(), 80 << 20).await else {
                    println!("받지 못함(건너뜀): {url}");
                    continue;
                };
                let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
                for name in ["version.json", "install_profile.json"] {
                    let Ok(e) = zip.by_name(name) else { continue };
                    let v: Value = serde_json::from_reader(std::io::Read::take(e, 16 << 20)).unwrap();
                    let vi = if v["versionInfo"].is_object() { v["versionInfo"].clone() } else { v };
                    for l in vi["libraries"].as_array().into_iter().flatten() {
                        if maven_path(l["name"].as_str().unwrap_or("")).is_none() {
                            bad.push(format!("{loader} {mc} {name}: {}", l["name"]));
                        }
                    }
                    check_version_json(&vi, &format!("{loader} {mc} {name}"), &mut bad, &mut libs);
                    docs += 1;
                }
            }
        });
        println!("검사한 버전 정보 {docs}개, 라이브러리 {libs}개, 거부 {}개", bad.len());
        for b in &bad {
            println!("거부됨: {b}");
        }
        assert!(bad.is_empty());
    }

    #[test]
    fn rules() {
        assert!(rules_allow(&Value::Null, &|_| false));
        assert!(rules_allow(&json!([{"action":"allow","os":{"name":"windows"}}]), &|_| false));
        assert!(!rules_allow(&json!([{"action":"allow","os":{"name":"osx"}}]), &|_| false));
        assert!(!rules_allow(&json!([{"action":"allow"},{"action":"disallow","os":{"name":"windows"}}]), &|_| false));
        assert!(rules_allow(&json!([{"action":"allow","features":{"has_custom_resolution":true}}]), &|f| f == "has_custom_resolution"));
        assert!(!rules_allow(&json!([{"action":"allow","features":{"is_demo_user":true}}]), &|_| false));
    }

    #[test]
    fn installer_progress() {
        // 처리 단계가 있는 설치 프로그램: 서버 전용 단계는 세지 않는다
        let lib = serde_json::json!({ "name": "a" });
        let profile = serde_json::json!({ "libraries": [lib, lib], "processors": [{ "sides": ["server"] }, { "sides": ["client"] }, {}] });
        let mut w = InstallSteps::new(&profile, &serde_json::json!({ "libraries": [lib, lib] }));
        assert_eq!((w.libs, w.procs), (4, 2));
        assert_eq!(w.line("Considering library a:b:1"), Some(12));
        assert_eq!(w.line("  Downloading library from https://x"), None);
        assert_eq!(w.line("Considering library a:b:2"), Some(25));
        assert_eq!(w.line("  MainClass: x.Main"), Some(50)); // 첫 단계 시작
        assert_eq!(w.line("  MainClass: y.Main"), Some(75));
        assert_eq!(w.line("  MainClass: z.Main"), Some(99)); // 세어 둔 것보다 많아도 99까지
                                                             // 처리 단계가 없으면(1.12.2) 라이브러리만으로 끝까지
        let mut old = InstallSteps::new(&serde_json::json!({ "libraries": [] }), &serde_json::json!({ "libraries": [lib, lib] }));
        assert_eq!((old.line("Considering library a"), old.line("Considering library b")), (Some(50), Some(99)));
        // 설치 정보가 비어 있어도 나누기 오류가 없다
        assert_eq!(InstallSteps::new(&Value::Null, &Value::Null).line("Considering library a"), Some(0));
    }

    #[test]
    fn loader_urls() {
        assert_eq!(installer_url("forge", "1.20.1", "47.4.26").unwrap().0, "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.26/forge-1.20.1-47.4.26-installer.jar");
        assert_eq!(installer_url("neoforge", "1.21.1", "21.1.200").unwrap().0, "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.200/neoforge-21.1.200-installer.jar");
        assert!(installer_url("neoforge", "1.20.1", "47.1.106").unwrap().0.contains("/net/neoforged/forge/1.20.1-47.1.106/"));
        assert!(installer_url("fabric", "1.20.1", "0.16.0").is_none());
        assert_eq!(profile_url("fabric", "1.20.1", "0.16.14").unwrap(), "https://meta.fabricmc.net/v2/versions/loader/1.20.1/0.16.14/profile/json");
        assert!(allowed_maven("https://maven.fabricmc.net/a/b.jar") && !allowed_maven("http://maven.fabricmc.net/a") && !allowed_maven("https://evil.example/a"));
    }

    #[test]
    fn java_and_natives() {
        assert_eq!(java_requirement(&json!({"javaVersion":{"component":"java-runtime-delta","majorVersion":21}})), ("java-runtime-delta".into(), 21));
        assert_eq!(java_requirement(&json!({})), ("jre-legacy".into(), 8));
        let lib = json!({"natives":{"windows":"natives-windows-${arch}"},"downloads":{"classifiers":{"natives-windows-64":{"path":"x.jar"}}}});
        assert_eq!(legacy_native(&lib).unwrap()["path"], "x.jar");
        assert!(legacy_native(&json!({"name":"a:b:1"})).is_none());
    }
}
