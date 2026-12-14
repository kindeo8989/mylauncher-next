// 서버 모드 목록(manifest.json) 받기와 검사 (기존 game/mods.js의 앞부분).
// 모드는 내 컴퓨터에서 실행되는 프로그램이라, 목록과 주소·경로·파일 지문을 모두 검사한다.
use crate::core::http;
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const MANIFEST_URL: &str = "https://github.com/a01035261742-collab/rpg-mod-core/releases/latest/download/manifest.json";
pub const PREVIEW_MANIFEST_URL: &str = "https://github.com/a01035261742-collab/rpg-mod-core/releases/download/preview/manifest.json";
const RELEASE_PATH_PREFIX: &str = "/a01035261742-collab/rpg-mod-core/releases/download/";
const RAW_PATH_PREFIX: &str = "/a01035261742-collab/rpg-mod-core/";
const CURSEFORGE_HOSTS: [&str; 2] = ["edge.forgecdn.net", "mediafilez.forgecdn.net"];
const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_MODS: usize = 1000;
pub const MAX_CONFIGS: usize = 2000;
const MAX_MOD_BYTES: u64 = 200 * 1024 * 1024;
const MAX_CONFIG_BYTES: u64 = 2 * 1024 * 1024;
const MAX_CONFIG_PATH: usize = 200;
const MAX_CONFIG_DEPTH: usize = 4;
const CONFIG_EXTENSIONS: [&str; 10] = ["toml", "json", "json5", "cfg", "conf", "properties", "txt", "yaml", "yml", "snbt"];
const MAX_PACKS: usize = 100;
const MAX_REDIRECTS: usize = 5;

fn re(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).unwrap())
}
pub fn safe_jar_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^[A-Za-z0-9._+()\-\[\] ]{1,150}\.jar$")
}
pub fn safe_zip_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^[A-Za-z0-9._+()\-\[\] ]{1,150}\.zip$")
}
fn config_segment_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^[A-Za-z0-9._+\- ]{1,80}$")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Mod,
    Config,
    ResourcePack,
    ShaderPack,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Mod => "모드",
            Kind::Config => "설정 파일",
            Kind::ResourcePack => "리소스팩",
            Kind::ShaderPack => "셰이더팩",
        }
    }
    // 게임 폴더 안 폴더 이름 (기록 파일의 칸 이름으로도 쓴다)
    pub fn pack_dir(self) -> Option<&'static str> {
        match self {
            Kind::ResourcePack => Some("resourcepacks"),
            Kind::ShaderPack => Some("shaderpacks"),
            _ => None,
        }
    }
    fn max_bytes(self) -> u64 {
        match self {
            Kind::Config => MAX_CONFIG_BYTES,
            Kind::ResourcePack => 300 * 1024 * 1024,
            Kind::ShaderPack => 50 * 1024 * 1024,
            Kind::Mod => MAX_MOD_BYTES,
        }
    }
}

pub fn entry_kind(p: &str) -> Option<Kind> {
    if p.starts_with("mods/") {
        Some(Kind::Mod)
    } else if p.starts_with("config/") {
        Some(Kind::Config)
    } else if p.starts_with("resourcepacks/") {
        Some(Kind::ResourcePack)
    } else if p.starts_with("shaderpacks/") {
        Some(Kind::ShaderPack)
    } else {
        None
    }
}

// 받을 수 있는 주소인지: https이고, 모드 저장소 릴리스·커밋 파일, Modrinth, CurseForge 공식 서버만.
pub fn is_allowed_url(v: &str) -> bool {
    // 서명된 원격 설정이 가리키는 집 서버의 파일 주소 (https + 인증서 지문 확인, home.rs)
    if crate::mods::home::is_home_url(v) {
        return true;
    }
    let Ok(u) = url::Url::parse(v) else { return false };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return false;
    }
    let host = u.host_str().unwrap_or("");
    let path = u.path();
    if host == "cdn.modrinth.com" {
        return true;
    }
    if CURSEFORGE_HOSTS.contains(&host) {
        static R: OnceLock<Regex> = OnceLock::new();
        return re(&R, r"^/files/\d+/\d+/[^/]+$").is_match(path);
    }
    if host == "raw.githubusercontent.com" {
        return path.starts_with(RAW_PATH_PREFIX);
    }
    host == "github.com" && path.starts_with(RELEASE_PATH_PREFIX)
}

// 받는 도중 넘어간(리다이렉트) 주소도 믿을 수 있는 곳인지.
pub fn is_allowed_redirect(v: &str) -> bool {
    let Ok(u) = url::Url::parse(v) else { return false };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let h = u.host_str().unwrap_or("");
    h == "github.com" || h.ends_with(".githubusercontent.com") || h == "cdn.modrinth.com" || CURSEFORGE_HOSTS.contains(&h)
}

pub fn safe_mod_file_name(p: &str) -> Option<String> {
    let name = p.strip_prefix("mods/")?;
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    (safe_jar_re().is_match(name) && name == name.trim()).then(|| name.to_string())
}

pub fn safe_config_path(p: &str) -> Option<String> {
    if p.len() > MAX_CONFIG_PATH {
        return None;
    }
    let rest = p.strip_prefix("config/")?;
    let segs: Vec<&str> = rest.split('/').collect();
    if segs.is_empty() || segs.len() > MAX_CONFIG_DEPTH {
        return None;
    }
    for s in &segs {
        if !config_segment_re().is_match(s) || s.starts_with('.') || *s != s.trim() || s.contains("..") {
            return None;
        }
    }
    let last = segs.last()?;
    let ext = last.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    CONFIG_EXTENSIONS.contains(&ext.as_str()).then(|| segs.join("/"))
}

pub fn safe_pack_file_name(p: &str, kind: Kind) -> Option<String> {
    let dir = kind.pack_dir()?;
    let name = p.strip_prefix(dir)?.strip_prefix('/')?;
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    (safe_zip_re().is_match(name) && name == name.trim()).then(|| name.to_string())
}

pub fn entry_name(path: &str) -> Option<String> {
    match entry_kind(path)? {
        Kind::Config => safe_config_path(path),
        k @ (Kind::ResourcePack | Kind::ShaderPack) => safe_pack_file_name(path, k),
        Kind::Mod => safe_mod_file_name(path),
    }
}

// 목록이 올바른 모양인지 검사한다. 문제가 있으면 이유.
pub fn validate(m: &Value) -> Result<(), String> {
    if !m.is_object() {
        return Err("모드 목록이 올바르지 않아요.".into());
    }
    if m["schema"] != 1 {
        return Err(format!("지원하지 않는 모드 목록 형식이에요. (schema {})", if m["schema"].is_null() { "undefined".into() } else { m["schema"].to_string() }));
    }
    if !m["minecraft"].is_string() {
        return Err("모드 목록에 마인크래프트 버전이 없어요.".into());
    }
    if m["loader"]["type"] != "forge" || !m["loader"]["version"].is_string() {
        return Err("모드 목록에 Forge 정보가 없어요.".into());
    }
    let files = m["files"].as_array().ok_or("모드 목록의 파일 목록이 올바르지 않아요.")?;
    let count = |k: Kind| files.iter().filter(|f| f["path"].as_str().and_then(entry_kind) == Some(k)).count();
    let (mods, configs) = (count(Kind::Mod), count(Kind::Config));
    if mods > MAX_MODS {
        return Err(format!("모드가 너무 많아요: {mods}개 (최대 {MAX_MODS}개)"));
    }
    if configs > MAX_CONFIGS {
        return Err(format!("설정 파일이 너무 많아요: {configs}개 (최대 {MAX_CONFIGS}개)"));
    }
    let packs = count(Kind::ResourcePack) + count(Kind::ShaderPack);
    if packs > MAX_PACKS {
        return Err(format!("리소스팩·셰이더팩이 너무 많아요: {packs}개 (최대 {MAX_PACKS}개)"));
    }
    let sha_re = crate::re!(r"^[0-9a-fA-F]{64}$");
    let mut names = std::collections::HashSet::new();
    for f in files {
        let path = f["path"].as_str().unwrap_or("");
        let kind = entry_kind(path);
        let label = kind.map(|k| k.label()).unwrap_or("모드");
        let Some(name) = entry_name(path) else {
            return Err(format!("허용되지 않는 {label} 경로예요: {}", if f["path"].is_null() { "undefined".into() } else { path.to_string() }));
        };
        let kind = kind.unwrap();
        if !names.insert(format!("{kind:?}/{name}").to_lowercase()) {
            return Err(format!("{label} 이름이 겹쳐요: {name}"));
        }
        if !f["url"].as_str().is_some_and(is_allowed_url) {
            return Err(format!("허용되지 않는 받기 주소예요: {}", f["url"].as_str().unwrap_or("undefined")));
        }
        if !f["sha256"].as_str().is_some_and(|s| sha_re.is_match(s)) {
            return Err(format!("파일 지문(sha256)이 올바르지 않아요: {name}"));
        }
        let size_ok = f["size"].as_u64().is_some_and(|s| s >= 1 && s <= kind.max_bytes()) && (f["size"].is_u64());
        if !size_ok {
            return Err(format!("파일 크기가 올바르지 않아요: {name}"));
        }
        if !f["optional"].is_boolean() {
            return Err(format!("optional 값이 올바르지 않아요: {name}"));
        }
        if !f["overwrite"].is_null() && !f["overwrite"].is_boolean() {
            return Err(format!("overwrite 값이 올바르지 않아요: {name}"));
        }
    }
    Ok(())
}

// 파일 이름에서 모드를 가리키는 짧은 이름(id). 버전이 바뀌어도 같은 id가 나오게 한다.
// 예: embeddium-0.3.31+mc1.20.1.jar → embeddium, epic-fight-20.14.17-mc1.20.1-forge.jar → epic-fight
pub fn mod_id_from_file_name(file: &str) -> String {
    let base = if file.to_lowercase().ends_with(".jar") { &file[..file.len() - 4] } else { file };
    let mut parts = vec![];
    for part in base.split('-') {
        let lower = part.to_lowercase();
        let mc = lower.starts_with("mc") && lower[2..].starts_with(|c: char| c.is_ascii_digit());
        if part.starts_with(|c: char| c.is_ascii_digit()) || mc || matches!(lower.as_str(), "forge" | "fabric" | "neoforge" | "quilt") {
            break;
        }
        parts.push(part);
    }
    let id = parts.join("-");
    if id.is_empty() {
        file.to_lowercase()
    } else {
        id.to_lowercase()
    }
}

// 직접 넣은 jar 중 서버 모드와 같은 모드를 찾는다 (같은 모드가 두 개면 게임이 튕긴다).
pub fn find_duplicate_mods(local: &[String], server: &[String]) -> Vec<(String, String)> {
    let by_id: std::collections::HashMap<String, &String> = server.iter().map(|n| (mod_id_from_file_name(n), n)).collect();
    local.iter().filter_map(|f| by_id.get(&mod_id_from_file_name(f)).map(|s| (f.clone(), (*s).clone()))).collect()
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub name: String, // 모드·팩: 파일 이름, 설정: config 안의 상대 경로
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub overwrite: bool,
}

fn item(f: &Value, kind: Kind, name: String) -> Item {
    Item {
        kind,
        name,
        url: f["url"].as_str().unwrap_or("").into(),
        sha256: f["sha256"].as_str().unwrap_or("").to_lowercase(),
        size: f["size"].as_u64().unwrap_or(0),
        overwrite: f["overwrite"] != false,
    }
}

fn files(m: &Value) -> impl Iterator<Item = &Value> {
    m["files"].as_array().into_iter().flatten()
}

// 이번에 받을 모드: 필수는 항상, 선택은 켜 둔 것(id)만. 서버 전용은 제외.
pub fn select_wanted(m: &Value, enabled: &[String]) -> Vec<Item> {
    files(m)
        .filter(|f| f["path"].as_str().and_then(entry_kind) == Some(Kind::Mod) && f["side"] != "server")
        .filter_map(|f| {
            let name = safe_mod_file_name(f["path"].as_str()?)?;
            (f["optional"] != true || enabled.contains(&mod_id_from_file_name(&name))).then(|| item(f, Kind::Mod, name))
        })
        .collect()
}

// 이번에 받을 설정 파일: 서버 전용과 선택은 제외.
pub fn select_configs(m: &Value) -> Vec<Item> {
    files(m)
        .filter(|f| f["path"].as_str().and_then(entry_kind) == Some(Kind::Config) && f["side"] != "server" && f["optional"] != true)
        .filter_map(|f| Some(item(f, Kind::Config, safe_config_path(f["path"].as_str()?)?)))
        .collect()
}

// 이번에 받을 리소스팩·셰이더팩: 서버 전용 제외, 선택 팩은 켜 둔 것(목록 path)만.
pub fn select_packs(m: &Value, enabled: &[String]) -> Vec<Item> {
    files(m)
        .filter_map(|f| {
            let path = f["path"].as_str()?;
            let kind = entry_kind(path)?;
            kind.pack_dir()?;
            if f["side"] == "server" || (f["optional"] == true && !enabled.iter().any(|e| e == path)) {
                return None;
            }
            Some(item(f, kind, safe_pack_file_name(path, kind)?))
        })
        .collect()
}

// 목록의 "지문": 모든 파일의 경로·지문을 정렬해 하나로 해시한다.
pub fn fingerprint(m: &Value) -> String {
    use sha2::Digest;
    let mut lines: Vec<String> = files(m).map(|f| format!("{}\t{}", f["path"].as_str().unwrap_or(""), f["sha256"].as_str().unwrap_or(""))).collect();
    lines.sort();
    hex::encode(sha2::Sha256::digest(lines.join("\n").as_bytes()))
}

// 주소를 받되, 서버가 다른 주소로 보내면 따라가기 전에 매번 믿을 수 있는 곳인지 검사한다 (최대 5번).
pub async fn fetch_checked(client: &reqwest::Client, url: &str, timeout: Duration, cancel: &CancellationToken) -> Result<reqwest::Response, String> {
    let mut current = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let res = tokio::select! {
            _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()),
            r = tokio::time::timeout(timeout, client.get(&current).send()) => r.map_err(|_| "시간 초과".to_string())?.map_err(|e| http::short_error(&e))?,
        };
        let s = res.status().as_u16();
        if !(300..400).contains(&s) {
            return Ok(res);
        }
        let loc = res.headers().get("location").and_then(|v| v.to_str().ok()).ok_or("서버가 이동할 주소를 알려 주지 않았어요.")?;
        let next = url::Url::parse(&current).and_then(|b| b.join(loc)).map_err(|_| "서버가 알려 준 이동 주소가 올바르지 않아요.".to_string())?;
        if !is_allowed_redirect(next.as_str()) {
            return Err(format!("허용되지 않는 주소로 넘어가려고 해요: {}", next.host_str().unwrap_or("")));
        }
        current = next.to_string();
    }
    Err("주소가 너무 많이 넘어가요.".into())
}

async fn get_manifest_from(url: &str, cancel: &CancellationToken) -> Result<Value, (Option<u16>, String)> {
    let client = http::client_no_redirect();
    let res = fetch_checked(&client, url, Duration::from_secs(15), cancel).await.map_err(|e| (None, e))?;
    let status = res.status().as_u16();
    if !res.status().is_success() {
        return Err((Some(status), format!("서버 응답 오류 ({status})")));
    }
    if res.content_length().is_some_and(|l| l as usize > MAX_MANIFEST_BYTES) {
        return Err((None, "모드 목록이 너무 커요.".into()));
    }
    let bytes = tokio::time::timeout(Duration::from_secs(15), res.bytes()).await.map_err(|_| (None, "시간 초과".into()))?.map_err(|e| (None, http::short_error(&e)))?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err((None, "모드 목록이 너무 커요.".into()));
    }
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| (None, format!("JSON 오류: {e}")))?;
    validate(&v).map_err(|e| (None, e))?;
    Ok(v)
}

// 서버에서 모드 목록을 가져와 검사한다. preview면 시험판 목록을 먼저 보고, 없으면(404) 정식 목록을 쓴다.
// 돌려주는 목록에는 channel('preview'|'stable')이 붙고, 시험판을 원했지만 없었으면 previewMissing이 true다.
pub async fn fetch_manifest(preview: bool, cancel: &CancellationToken) -> Result<Value, String> {
    let wrap = |e: String| format!("모드 목록을 가져오지 못했어요: {e}");
    let mut preview_missing = false;
    // 집 서버가 있으면 먼저 본다 (정식 목록만). 못 받으면 이유를 붙여 GitHub 목록으로 돌아간다.
    let mut home_error = None;
    if !preview {
        match crate::mods::home::fetch(cancel).await {
            Some(Ok(mut v)) => {
                v["channel"] = "stable".into();
                v["source"] = "home".into();
                return Ok(v);
            }
            Some(Err(_)) if cancel.is_cancelled() => return Err(crate::game::control::CANCELLED.into()),
            Some(Err(e)) => home_error = Some(e),
            None => {}
        }
    }
    if preview {
        match get_manifest_from(PREVIEW_MANIFEST_URL, cancel).await {
            Ok(mut v) => {
                v["channel"] = "preview".into();
                return Ok(v);
            }
            Err((Some(404), _)) => preview_missing = true,
            Err((_, e)) => return Err(wrap(e)),
        }
    }
    let mut v = get_manifest_from(MANIFEST_URL, cancel).await.map_err(|(_, e)| wrap(e))?;
    v["channel"] = "stable".into();
    if preview_missing {
        v["previewMissing"] = true.into();
    }
    if let Some(e) = home_error {
        v["homeError"] = e.into();
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> Value {
        json!({ "schema": 1, "pack": "RPG", "version": "1.2.0", "minecraft": "1.20.1", "loader": { "type": "forge", "version": "47.4.26" },
        "files": [
          { "path": "mods/geckolib-forge-1.20.1-4.4.9.jar", "url": "https://cdn.modrinth.com/data/x/y.jar", "sha256": "a".repeat(64), "size": 10, "optional": false },
          { "path": "config/jei/jei-client.toml", "url": "https://raw.githubusercontent.com/a01035261742-collab/rpg-mod-core/abc/config/x.toml", "sha256": "b".repeat(64), "size": 5, "optional": false, "overwrite": false },
          { "path": "shaderpacks/BSL.zip", "url": "https://edge.forgecdn.net/files/1/2/BSL.zip", "sha256": "c".repeat(64), "size": 5, "optional": true }
        ]})
    }

    #[test]
    fn validates_good_and_rejects_bad() {
        assert!(validate(&good()).is_ok());
        let mut bad = good();
        bad["files"][0]["path"] = "mods/../evil.jar".into();
        assert!(validate(&bad).unwrap_err().contains("허용되지 않는"));
        let mut bad = good();
        bad["files"][0]["url"] = "https://evil.com/x.jar".into();
        assert!(validate(&bad).unwrap_err().contains("받기 주소"));
        let mut bad = good();
        bad["files"][1]["path"] = "config/x.exe".into();
        assert!(validate(&bad).is_err());
        let mut bad = good();
        bad["files"][0]["size"] = (300u64 * 1024 * 1024).into();
        assert!(validate(&bad).unwrap_err().contains("크기"));
    }

    #[test]
    fn url_rules() {
        assert!(is_allowed_url("https://github.com/a01035261742-collab/rpg-mod-core/releases/download/v1/a.jar"));
        assert!(!is_allowed_url("https://github.com/other/repo/releases/download/v1/a.jar"));
        assert!(!is_allowed_url("http://cdn.modrinth.com/a.jar"));
        assert!(!is_allowed_url("https://edge.forgecdn.net/other/a.jar"));
        assert!(is_allowed_redirect("https://objects.githubusercontent.com/x"));
        assert!(!is_allowed_redirect("https://evil.com/x"));
    }

    #[test]
    fn ids_and_selection() {
        assert_eq!(mod_id_from_file_name("embeddium-0.3.31+mc1.20.1.jar"), "embeddium");
        assert_eq!(mod_id_from_file_name("epic-fight-20.14.17-mc1.20.1-forge.jar"), "epic-fight");
        assert_eq!(mod_id_from_file_name("geckolib-forge-1.20.1-4.4.9.jar"), "geckolib");
        let m = good();
        assert_eq!(select_wanted(&m, &[]).len(), 1);
        assert!(!select_configs(&m)[0].overwrite);
        assert!(select_packs(&m, &[]).is_empty());
        assert_eq!(select_packs(&m, &["shaderpacks/BSL.zip".into()]).len(), 1);
        let d = find_duplicate_mods(&["geckolib-1.0.jar".into()], &["geckolib-forge-1.20.1-4.4.9.jar".into()]);
        assert_eq!(d.len(), 1);
        assert_eq!(safe_config_path("config/a/b/c/d/e.toml"), None);
        assert_eq!(safe_config_path("config/.hidden/x.toml"), None);
    }
}
