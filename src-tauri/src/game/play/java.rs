// 게임에 쓸 Java를 찾고 확인하고, 없으면 Mojang에서 런처 전용 Java를 받는다.
// 마인크래프트 버전마다 필요한 Java가 다르다 (1.16 이하 Java 8, 1.17~1.20.4 Java 17, 1.20.5 이상 Java 21 …).
// 어떤 묶음(component)이 필요한지는 버전 정보(json)에 적혀 있고, 묶음마다 runtime/<묶음 이름> 폴더에 따로 둔다.
use crate::game::download::{self, DlFile};
use crate::game::library;
use crate::core::http;
use crate::core::system::HiddenWindow;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const DEFAULT_COMPONENT: &str = "java-runtime-gamma"; // Java 17 (기본 인스턴스 1.20.1용)
const JAVA_INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
pub const STAGE_JAVA: &str = "Java 받는 중";

pub fn safe_component(c: &str) -> bool {
    crate::re!(r"^[a-z][a-z0-9-]{1,40}$").is_match(c)
}
pub fn bundled_dir(component: &str) -> PathBuf {
    library::runtime_dir(if safe_component(component) { component } else { DEFAULT_COMPONENT })
}
pub fn bundled_exe(component: &str) -> PathBuf {
    bundled_dir(component).join("bin").join("java.exe")
}

// 지금 고른 인스턴스에 필요한 Java: (묶음 이름, 큰 번호). 버전 정보가 아직 없으면 기본값(Java 17).
pub fn active_requirement() -> (String, u32) {
    let inst = crate::game::instance::active();
    let file = library::meta_dir().join("versions").join(&inst.mc_version).join(format!("{}.json", inst.mc_version));
    match crate::core::jsonfile::read_json_value(&file) {
        Some(v) => crate::game::install::java_requirement(&v),
        None => (DEFAULT_COMPONENT.into(), 17),
    }
}

// 필요한 Java가 need일 때 Java m을 써도 되는지. Java 8이 필요한 옛 버전은 정확히 8이어야 하고, 그 밖에는 같거나 높으면 된다.
pub fn java_ok(need: u32, m: u32) -> bool {
    if need <= 8 {
        m == 8
    } else {
        m >= need
    }
}

// 컴퓨터에 설치된 Java를 절대 경로로 찾는다. 'java'라는 이름만으로 실행하면 윈도우가 현재 폴더부터 찾을 수 있어서
// PATH의 폴더를 차례로 직접 살펴본다. 상대 경로나 네트워크 경로는 건너뛴다. 없으면 JAVA_HOME\bin을 본다.
pub fn find_system_java_in(env_path: &str, java_home: Option<&str>, is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut dirs: Vec<String> = env_path.split(';').map(|d| d.trim().trim_matches('"').to_string()).collect();
    if let Some(h) = java_home {
        dirs.push(Path::new(h.trim().trim_matches('"')).join("bin").to_string_lossy().to_string());
    }
    for dir in dirs {
        let p = Path::new(&dir);
        if dir.is_empty() || !p.is_absolute() || dir.starts_with("\\\\") || dir.starts_with("//") {
            continue;
        }
        let candidate = p.join("java.exe");
        if is_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn find_system_java() -> Option<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("JAVA_HOME").ok();
    find_system_java_in(&path, home.as_deref(), &|p| p.is_file())
}

// 설정에서 고른 Java. javaw.exe(창 없는 Java)를 골랐으면 같은 폴더의 java.exe를 대신 쓴다 (게임 로그를 볼 수 있게).
pub fn resolve_java(java_path: &str) -> PathBuf {
    let p = PathBuf::from(java_path);
    let lower = java_path.to_lowercase();
    if lower.ends_with("javaw.exe") || lower.ends_with("javaw") {
        if let Some(sibling) = p.parent().map(|d| d.join("java.exe")) {
            if sibling.exists() {
                return sibling;
            }
        }
    }
    p
}

// `java -version` 글자에서 큰 번호와 64비트 여부를 읽는다.
pub fn parse_java_version(text: &str) -> Option<(u32, bool)> {
    let re = crate::re!(r#"version "(\d+)(?:\.(\d+))?"#);
    let c = re.captures(text)?;
    let first: u32 = c[1].parse().ok()?;
    let major = if first == 1 { c.get(2)?.as_str().parse().ok()? } else { first };
    Some((major, text.to_lowercase().contains("64-bit")))
}

// 쓸 Java를 실제로 실행해서 (큰 번호, 64비트)를 알아낸다.
pub async fn detect_java(java: &Path) -> Result<(u32, bool), String> {
    let out = tokio::time::timeout(Duration::from_secs(10), tokio::process::Command::new(java).arg("-version").creation_flags_hidden().output())
        .await
        .map_err(|_| "Java를 실행하지 못했어요.".to_string())?
        .map_err(|_| "Java를 실행하지 못했어요.".to_string())?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    parse_java_version(&text).ok_or_else(|| "Java 버전을 읽지 못했어요.".into())
}

// 같은 파일(경로·크기·수정 시각이 같음)이면 `java -version`을 다시 실행하지 않고 지난번에 알아낸 큰 번호를 쓴다.
// 켤 때마다 프로세스를 하나 띄우는 시간(0.1~0.3초)을 아끼려는 것이다. 파일이 바뀌면 열쇠가 달라져 다시 실행한다.
fn java_cache_key(java: &Path) -> Option<String> {
    let m = std::fs::metadata(java).ok()?;
    let secs = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}|{}|{}", java.to_string_lossy().to_lowercase(), m.len(), secs))
}

fn java_cache_file() -> PathBuf {
    crate::core::paths::user_data().join("java-detect.json")
}

async fn java_major(java: &Path) -> Result<u32, String> {
    let key = java_cache_key(java);
    let file = java_cache_file();
    let mut cache: serde_json::Map<String, serde_json::Value> = crate::core::jsonfile::read_json_value(&file).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    if let Some(m) = key.as_ref().and_then(|k| cache.get(k)).and_then(|v| v.as_u64()) {
        return Ok(m as u32);
    }
    let major = detect_java(java).await?.0;
    if let Some(k) = key {
        if cache.len() > 50 {
            cache.clear(); // 오래된 항목이 쌓이지 않게
        }
        cache.insert(k, major.into());
        let _ = crate::core::jsonfile::write_atomic(&file, serde_json::Value::Object(cache).to_string().as_bytes());
    }
    Ok(major)
}

// Mojang의 Java 목록에서 이 PC용 Java 17 파일 목록을 받는다.
async fn fetch_manifest(component: &str, cancel: &CancellationToken) -> Result<Vec<DlFile>, String> {
    let client = http::client();
    let key = if cfg!(target_arch = "aarch64") {
        "windows-arm64"
    } else if cfg!(target_arch = "x86") {
        "windows-x86"
    } else {
        "windows-x64"
    };
    let get = |url: String| {
        let client = client.clone();
        async move { http::get_json_limited(&client, &url, 20 * 1024 * 1024, Duration::from_secs(15)).await.map_err(|e| format!("Java 목록을 받지 못했어요. ({e})")) }
    };
    let index = tokio::select! { _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()), r = get(JAVA_INDEX_URL.into()) => r? };
    let target = &index[key][component][0];
    let url = target["manifest"]["url"].as_str().ok_or_else(|| format!("이 컴퓨터({key})용 Java를 Mojang에서 찾지 못했어요."))?;
    let detail = tokio::select! { _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()), r = get(url.into()) => r? };
    manifest_files(&detail, &bundled_dir(component))
}

// Java 목록(files)에서 받을 파일 목록을 만들고 폴더를 만든다.
fn manifest_files(detail: &serde_json::Value, dir: &Path) -> Result<Vec<DlFile>, String> {
    let mut files = vec![];
    // 이름을 먼저 전부 검사한다 (폴더를 만들기 전에). 이상한 이름은 건너뛰지 않고 오류로 멈춘다.
    let entries = detail["files"].as_object().ok_or("Java 목록 모양이 이상해요.")?;
    if let Some(bad) = entries.keys().find(|n| !crate::core::relpath::is_safe_rel(n)) {
        return Err(format!("Java 목록의 파일 경로가 이상해요. ({})", bad.chars().filter(|c| !c.is_control()).take(80).collect::<String>()));
    }
    for (name, f) in entries {
        if f["type"] == "directory" {
            let _ = std::fs::create_dir_all(dir.join(name));
            continue;
        }
        if f["type"] != "file" {
            continue;
        }
        let raw = &f["downloads"]["raw"];
        let (Some(url), Some(sha1)) = (raw["url"].as_str(), raw["sha1"].as_str()) else { continue };
        files.push(DlFile { url: url.into(), path: dir.join(name), sha1: Some(sha1.into()), size: raw["size"].as_u64() });
    }
    Ok(files)
}

pub async fn install_bundled(component: &str, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    log(&format!("단계: {STAGE_JAVA}"));
    log("Mojang 서버에서 Java를 받는 중... (Java 종류마다 처음 한 번만, 약 50~100MB)");
    let files = fetch_manifest(component, &cancel).await?;
    download::download_all(files, STAGE_JAVA, false, cancel, log).await
}

pub struct JavaChoice {
    pub java: PathBuf,
    pub major: u32,
    pub bundled: bool,
}

// 쓸 Java를 정한다. 직접 고른 Java가 이 버전에 맞으면 그대로 쓰고, 아니면 런처 전용 Java(필요한 묶음)를 쓴다 (없으면 받는다).
// 런처 전용 Java를 받지 못했을 때만(인터넷 문제 등) 컴퓨터에 설치된 맞는 Java를 대신 쓴다. 취소는 대신 쓰지 않고 멈춘다.
// verify가 true(무결성 검사)이고 런처 전용 Java를 쓸 때는, 이미 깔린 Java 파일도 지문(sha1)을 다시 확인해서 깨진 것은 다시 받는다.
pub async fn ensure_java(java_path: Option<&str>, component: &str, need: u32, verify: bool, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<JavaChoice, String> {
    if !safe_component(component) {
        return Err("이 버전에 필요한 Java 정보를 읽지 못했어요.".into());
    }
    if let Some(p) = java_path {
        let java = resolve_java(p);
        match java_major(&java).await {
            Ok(major) if java_ok(need, major) => return Ok(JavaChoice { java, major, bundled: false }),
            Ok(major) => log(&format!("직접 고른 Java {major}은(는) 이 버전(Java {need} 필요)에 맞지 않아서 런처 전용 Java를 써요.")),
            Err(e) => log(&format!("직접 고른 Java를 실행하지 못해 런처 전용 Java를 써요. ({e})")),
        }
    }
    let exe = bundled_exe(component);
    if verify && exe.exists() {
        log("런처 전용 Java 파일을 확인해요.");
        let r = match fetch_manifest(component, &cancel).await {
            Ok(files) => download::download_all(files, STAGE_JAVA, true, cancel.clone(), log).await,
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            if cancel.is_cancelled() {
                return Err(e);
            }
            // 인터넷 문제 등으로 확인하지 못해도 이미 깔린 Java로 계속한다 (게임 파일 검사는 그대로 이어간다)
            log(&format!("경고: 런처 전용 Java를 확인하지 못했어요. ({e})"));
        }
    }
    let existing = java_major(&exe).await.unwrap_or(0);
    if java_ok(need, existing) {
        return Ok(JavaChoice { java: exe, major: existing, bundled: true });
    }
    let install_error = match install_bundled(component, cancel.clone(), log).await {
        Ok(()) => match java_major(&exe).await {
            Ok(m) if java_ok(need, m) => return Ok(JavaChoice { java: exe, major: m, bundled: true }),
            Ok(m) => format!("런처 전용 Java를 설치하지 못했어요. (Java {m})"),
            Err(e) => e,
        },
        Err(e) => {
            if cancel.is_cancelled() {
                return Err(e);
            }
            e
        }
    };
    if let Some(sys) = find_system_java() {
        let m = java_major(&sys).await.unwrap_or(0);
        if java_ok(need, m) {
            log(&format!("런처 전용 Java를 받지 못해서 컴퓨터의 Java {m}을 대신 써요. ({install_error})"));
            return Ok(JavaChoice { java: sys, major: m, bundled: false });
        }
    }
    Err(install_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_rules() {
        assert!(java_ok(17, 17) && java_ok(17, 21) && !java_ok(17, 8) && java_ok(8, 8) && !java_ok(8, 17) && !java_ok(21, 17));
        assert!(safe_component("java-runtime-gamma") && safe_component("jre-legacy") && !safe_component("../x") && !safe_component(""));
    }

    // 이상한 이름이 하나라도 있으면 폴더도 만들기 전에 오류 (폴더 갈래에서 먼저 만들던 구멍)
    #[test]
    fn manifest_rejects_bad_names_before_creating_dirs() {
        let d = std::env::temp_dir().join(format!("mln-javam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let file = |n: &str| (n.to_string(), serde_json::json!({"type":"file","downloads":{"raw":{"url":"https://x/y","sha1":"0","size":1}}}));
        let dir_entry = |n: &str| (n.to_string(), serde_json::json!({"type":"directory"}));
        let mk = |items: Vec<(String, serde_json::Value)>| serde_json::json!({ "files": items.into_iter().collect::<serde_json::Map<_, _>>() });
        let ok = mk(vec![dir_entry("bin"), file("bin/java.exe"), file("legal/java.base/LICENSE"), file("lib/jrt-fs.jar")]);
        assert_eq!(manifest_files(&ok, &d.join("a")).unwrap().len(), 3);
        assert!(d.join("a").join("bin").is_dir());
        for bad in ["..", "../x", "C:/x", "C:x", "/abs", "a\\b", "x/nul", "a/../b", ""] {
            let m = mk(vec![dir_entry("zz-first"), dir_entry(bad), file("bin/java.exe")]);
            let e = manifest_files(&m, &d.join("b")).unwrap_err();
            assert!(e.contains("파일 경로가 이상해요"), "{bad:?}");
        }
        assert!(!d.join("b").exists(), "이상한 이름이 있는데 폴더를 만들었어요");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 진짜 Java 목록의 모든 이름이 검사를 통과하는지 (인터넷 필요: cargo test live_ -- --ignored)
    #[test]
    #[ignore]
    fn live_java_manifest_names() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let client = http::client();
        let (mut names, mut bad) = (0usize, vec![]);
        rt.block_on(async {
            let get = |url: String| {
                let c = client.clone();
                async move { http::get_json_limited(&c, &url, 20 << 20, Duration::from_secs(60)).await.unwrap() }
            };
            let index = get(JAVA_INDEX_URL.into()).await;
            for (platform, comps) in index.as_object().unwrap() {
                if !platform.starts_with("windows") {
                    continue;
                }
                for (comp, list) in comps.as_object().unwrap() {
                    let Some(url) = list[0]["manifest"]["url"].as_str() else { continue };
                    let detail = get(url.into()).await;
                    for name in detail["files"].as_object().unwrap().keys() {
                        names += 1;
                        if !crate::core::relpath::is_safe_rel(name) {
                            bad.push(format!("{platform}/{comp}: {name}"));
                        }
                    }
                }
            }
        });
        println!("검사한 Java 파일 이름 {names}개, 거부 {}개", bad.len());
        for b in &bad {
            println!("거부됨: {b}");
        }
        assert!(names > 100 && bad.is_empty());
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_java_version("openjdk version \"17.0.8\" 2023-07-18\nOpenJDK 64-Bit Server VM"), Some((17, true)));
        assert_eq!(parse_java_version("java version \"1.8.0_381\""), Some((8, false)));
        assert_eq!(parse_java_version("nothing"), None);
    }

    #[test]
    fn system_java_skips_relative_and_network_dirs() {
        let found = find_system_java_in("bin;\\\\pc\\share;C:\\Java\\bin", None, &|p| p.starts_with("C:\\Java") || p.starts_with("\\\\pc"));
        assert_eq!(found.unwrap(), PathBuf::from("C:\\Java\\bin\\java.exe"));
        let home = find_system_java_in("", Some("\"D:\\jdk\""), &|p| p == Path::new("D:\\jdk\\bin\\java.exe"));
        assert!(home.is_some());
    }
}
