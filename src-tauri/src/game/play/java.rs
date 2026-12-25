// 게임에 쓸 Java를 찾고 확인하고, 없으면 Mojang에서 런처 전용 Java를 받는다.
// 마인크래프트 버전마다 필요한 Java가 다르다 (1.16 이하 Java 8, 1.17~1.20.4 Java 17, 1.20.5 이상 Java 21 …).
// 어떤 묶음(component)이 필요한지는 버전 정보(json)에 적혀 있고, 묶음마다 runtime/<묶음 이름> 폴더에 따로 둔다.
use crate::core::http;
use crate::core::system::HiddenWindow;
use crate::game::download::{self, DlFile};
use crate::game::library;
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
    exe_in(&bundled_dir(component))
}
fn exe_in(dir: &Path) -> PathBuf {
    dir.join("bin").join("java.exe")
}

// "받는 중" 표시: 받기 전에 Java 폴더 안에 두고 끝까지 받았을 때만 지운다. 남아 있으면 받다 만 Java라서 쓰지 않는다
// (java.exe와 몇 파일만 있어도 `java -version`은 될 수 있다). 폴더 안에 두어 게임 폴더를 옮기거나 Java 폴더를 지울 때 같이 따라간다.
fn installing_marker(dir: &Path) -> PathBuf {
    dir.join(".mylauncher-installing")
}

// 런처 전용 Java가 끝까지 받아져 있는지 (실행해 보지는 않는다)
pub fn bundled_complete(component: &str) -> bool {
    let dir = bundled_dir(component);
    exe_in(&dir).exists() && !installing_marker(&dir).exists()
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

// 표시를 지운다. 백신 등이 잠깐 잡았을 수 있어 몇 번 다시 해 본다.
async fn clear_marker(marker: &Path) -> bool {
    for _ in 0..5 {
        match std::fs::remove_file(marker) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => tokio::time::sleep(Duration::from_millis(100)).await,
            _ => return true,
        }
    }
    false
}

// 같은 Java를 게임과 서버(또는 서버 둘)가 같이 받지 않게 폴더마다 하나씩 잠근다. 표시는 이 잠금을 잡은 쪽만 만들고 지운다.
fn install_lock(dir: &Path) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    type Locks = std::collections::HashMap<PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>;
    static LOCKS: std::sync::LazyLock<std::sync::Mutex<Locks>> = std::sync::LazyLock::new(Default::default);
    LOCKS.lock().unwrap().entry(dir.to_path_buf()).or_default().clone()
}

// Java를 알아내고 받는 방법 (시험에서 바꿔 끼운다)
trait Source: Sync {
    fn major(&self, exe: &Path) -> impl std::future::Future<Output = Result<u32, String>> + Send;
    fn list(&self) -> impl std::future::Future<Output = Result<Vec<DlFile>, String>> + Send;
    fn get(&self, files: Vec<DlFile>) -> impl std::future::Future<Output = Result<(), String>> + Send;
}

struct Mojang<'a> {
    component: &'a str,
    cancel: &'a CancellationToken,
    log: &'a (dyn Fn(&str) + Sync),
}

impl Source for Mojang<'_> {
    async fn major(&self, exe: &Path) -> Result<u32, String> {
        java_major(exe).await
    }
    async fn list(&self) -> Result<Vec<DlFile>, String> {
        fetch_manifest(self.component, self.cancel).await
    }
    // 이미 있는 파일도 지문까지 본다: 크기만 맞고 내용이 깨진 파일(받는 도중 PC가 꺼짐 등)도 다시 받게. 처음 받을 때는 볼 파일이 없어 그대로다.
    async fn get(&self, files: Vec<DlFile>) -> Result<(), String> {
        download::download_all(files, STAGE_JAVA, true, self.cancel.clone(), self.log).await
    }
}

// 바로 쓸 수 있는 런처 전용 Java의 큰 번호. 받다 만 것이거나 맞지 않으면 None. 인터넷은 쓰지 않는다.
async fn ready_major(dir: &Path, need: u32, src: &impl Source) -> Option<u32> {
    let marker = installing_marker(dir);
    if marker.exists() {
        return None;
    }
    let major = src.major(&exe_in(dir)).await.ok().filter(|m| java_ok(need, *m))?;
    // 알아보는 사이에 다른 쪽이 받기 시작했을 수 있어 한 번 더 본다
    (!marker.exists()).then_some(major)
}

// 런처 전용 Java를 쓸 수 있게 한다: 이미 있으면 그대로, 없거나 받다 만 것이면 받는다.
async fn bundled_ready(dir: &Path, need: u32, src: &impl Source, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<u32, String> {
    if let Some(m) = ready_major(dir, need, src).await {
        return Ok(m);
    }
    log(&format!("단계: {STAGE_JAVA}"));
    let lock = install_lock(dir);
    let _one = match lock.try_lock() {
        Ok(g) => g,
        Err(_) => {
            log("다른 게임이나 서버가 같은 Java를 받고 있어서 끝나기를 기다려요.");
            let g = tokio::select! { _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()), g = lock.lock() => g };
            if let Some(m) = ready_major(dir, need, src).await {
                return Ok(m); // 기다리는 동안 다 받아졌다
            }
            g
        }
    };
    let marker = installing_marker(dir);
    if marker.exists() {
        log("지난번에 Java를 끝까지 받지 못해서, 빠지거나 깨진 파일을 마저 받아요.");
    } else {
        log("Mojang 서버에서 Java를 받는 중... (Java 종류마다 처음 한 번만, 약 50~100MB)");
    }
    let files = src.list().await?;
    // 목록을 받은 뒤, 파일을 받기 바로 전에 표시한다. 표시를 못 만들면 받지 않는다: 받다 끊겨도 알 수 없게 되고, 그 폴더에는 어차피 Java도 쓸 수 없다.
    if !marker.exists() {
        crate::core::jsonfile::write_atomic(&marker, b"").map_err(|e| format!("런처 전용 Java 폴더에 쓰지 못했어요. ({e})"))?;
    }
    src.get(files).await?;
    if !clear_marker(&marker).await {
        // 다 받은 것은 맞으니 이번에는 쓴다. 다음에 켤 때 파일을 한 번 더 확인하게 된다.
        log("경고: Java 받는 중 표시를 지우지 못했어요. 다음에 켤 때 Java 파일을 다시 확인해요.");
    }
    match src.major(&exe_in(dir)).await? {
        m if java_ok(need, m) => Ok(m),
        m => Err(format!("런처 전용 Java를 설치하지 못했어요. (Java {m})")),
    }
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
    // 받다 만 Java는 아래 bundled_ready가 지문까지 확인하며 마저 받는다
    if verify && bundled_complete(component) {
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
    let src = Mojang { component, cancel: &cancel, log };
    let install_error = match bundled_ready(&bundled_dir(component), need, &src, &cancel, log).await {
        Ok(major) => return Ok(JavaChoice { java: exe, major, bundled: true }),
        Err(e) if cancel.is_cancelled() => return Err(e),
        Err(e) => e,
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

    // 인터넷 없이 받는 척하는 Java: 파일 둘(bin/java.exe, lib/modules). java.exe만 있어도 버전은 17로 읽힌다.
    #[derive(Default)]
    struct Fake {
        dir: PathBuf,
        stop_midway: bool,                     // java.exe만 받고 끊긴다
        offline: bool,                         // 목록도 못 받는다
        slow: bool,                            // 두 파일 사이에 오래 걸린다
        lists: std::sync::atomic::AtomicUsize, // 인터넷에 물은 횟수
        marked: std::sync::atomic::AtomicBool, // 받기 시작할 때 표시가 있었다
    }
    impl Source for Fake {
        async fn major(&self, exe: &Path) -> Result<u32, String> {
            std::fs::read_to_string(exe).ok().and_then(|t| t.parse().ok()).ok_or_else(|| "Java를 실행하지 못했어요.".into())
        }
        async fn list(&self) -> Result<Vec<DlFile>, String> {
            self.lists.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.offline {
                return Err("Java 목록을 받지 못했어요.".into());
            }
            Ok(vec![])
        }
        async fn get(&self, _: Vec<DlFile>) -> Result<(), String> {
            self.marked.store(installing_marker(&self.dir).exists(), std::sync::atomic::Ordering::SeqCst);
            std::fs::create_dir_all(self.dir.join("bin")).unwrap();
            std::fs::create_dir_all(self.dir.join("lib")).unwrap();
            std::fs::write(exe_in(&self.dir), "17").unwrap();
            if self.stop_midway {
                return Err("연결이 끊겼어요.".into());
            }
            if self.slow {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            std::fs::write(self.dir.join("lib").join("modules"), "all").unwrap();
            Ok(())
        }
    }
    impl Fake {
        fn asked(&self) -> usize {
            self.lists.load(std::sync::atomic::Ordering::SeqCst)
        }
        async fn ready(&self) -> Result<u32, String> {
            bundled_ready(&self.dir, 17, self, &CancellationToken::new(), &|_| {}).await
        }
        fn whole(&self) -> bool {
            self.dir.join("lib").join("modules").is_file() && !installing_marker(&self.dir).exists()
        }
    }
    fn java_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mln-java-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    // 받다 끊긴 Java는 버전이 읽혀도 쓰지 않고, 다음에 마저 받는다
    #[tokio::test]
    async fn half_downloaded_java_is_not_used() {
        let d = java_dir("half");
        let cut = Fake { dir: d.clone(), stop_midway: true, ..Default::default() };
        assert!(cut.ready().await.is_err());
        assert!(cut.marked.load(std::sync::atomic::Ordering::SeqCst), "받기 전에 표시가 있어야 한다");
        assert_eq!(cut.major(&exe_in(&d)).await, Ok(17)); // 반쪽이지만 버전은 읽힌다
        let offline = Fake { dir: d.clone(), offline: true, ..Default::default() };
        assert!(offline.ready().await.is_err(), "받다 만 Java를 썼어요");
        let good = Fake { dir: d.clone(), ..Default::default() };
        assert_eq!(good.ready().await, Ok(17));
        assert!(good.whole());
        let _ = std::fs::remove_dir_all(&d);
    }

    // 다 받은 Java(표시 없음: 예전부터 쓰던 사람)는 인터넷에 묻지 않고 그대로 쓴다. 목록을 못 받은 것만으로는 표시하지 않는다
    #[tokio::test]
    async fn complete_java_needs_no_network() {
        let d = java_dir("whole");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(exe_in(&d), "17").unwrap();
        let offline = Fake { dir: d.clone(), offline: true, ..Default::default() };
        assert_eq!((offline.ready().await, offline.asked()), (Ok(17), 0));
        std::fs::write(exe_in(&d), "실행이 잠깐 안 됨").unwrap();
        assert!(offline.ready().await.is_err() && !installing_marker(&d).exists());
        std::fs::write(exe_in(&d), "17").unwrap();
        assert_eq!(offline.ready().await, Ok(17));
        let _ = std::fs::remove_dir_all(&d);
    }

    // 게임과 서버가 같은 Java를 같이 찾으면 한 번만 받고, 나중 것은 다 받을 때까지 기다린다
    #[tokio::test]
    async fn two_at_once_install_once() {
        let d = java_dir("twice");
        let f = Fake { dir: d.clone(), slow: true, ..Default::default() };
        let second = async {
            tokio::time::sleep(Duration::from_millis(60)).await; // 이때 java.exe는 있고 나머지는 아직이다
            let r = f.ready().await;
            (r, f.whole())
        };
        let (a, b) = tokio::join!(f.ready(), second);
        assert_eq!((a, b, f.asked()), (Ok(17), (Ok(17), true), 1));
        // 기다리던 쪽은 앞의 것이 실패하면 스스로 받는다
        let _ = std::fs::remove_dir_all(&d);
        let cut = Fake { dir: d.clone(), stop_midway: true, ..Default::default() };
        let (a, b) = tokio::join!(cut.ready(), f.ready());
        assert!(a.is_err() && b == Ok(17) && f.whole());
        let _ = std::fs::remove_dir_all(&d);
    }

    // 표시를 만들 수 없으면(폴더 자리에 파일이 있음) 받지 않고 오류
    #[tokio::test]
    async fn no_marker_no_download() {
        let d = java_dir("nomark");
        std::fs::write(&d, "folder가 아님").unwrap();
        assert!(Fake { dir: d.clone(), ..Default::default() }.ready().await.is_err_and(|e| e.contains("쓰지 못했어요")));
        let _ = std::fs::remove_file(&d);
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
