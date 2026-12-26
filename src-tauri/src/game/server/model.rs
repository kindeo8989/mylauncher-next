// 서버 한 개의 정보(server.json)와 폴더 관리. 인스턴스(game/instances/instance.rs)와 같은 방식이지만 폴더는 따로 둔다:
//   <게임 폴더>/servers/<id>/server.json   런처가 쓰는 정보
//   <게임 폴더>/servers/<id>/…            서버 파일 그대로 (server.jar, mods, world, server.properties, eula.txt, logs …)
use crate::core::jsonfile;
use crate::game::{instance, library, settings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

pub const MAX_SERVERS: usize = 50;
pub const DEFAULT_PORT: u16 = 25565;
pub const DEFAULT_MAX_RAM: i64 = 2048;
pub const DEFAULT_MIN_RAM: i64 = 1024;
const INFO_FILE: &str = "server.json";

// 설치가 정한 실행 방법: 실행 jar, 또는 인자 파일(@파일). 경로는 서버 폴더 안의 상대 경로만.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Launch {
    Jar { jar: String },
    Args { args_file: String },
}

// 모드팩으로 만든 서버의 "모드팩 단계가 아직 안 끝났다" 표시와, 그 단계를 다시 하는 데 필요한 최소한의 정보.
// 모드팩 파일은 이 정보로 처음과 같은 공식 서버에서 다시 받는다 (임시 파일에 기대지 않는다).
// 서버 파일 받기(설치)와 켜기는 이 표시가 있는 동안 모드팩 단계를 먼저 다시 한다 (run.rs pack_gate).
// 값이 이상하거나 모양이 틀리면 "쓸 수 없음"(provider가 빈 글자) 상태가 된다 — 표시는 남기고, 다시 할 때 오류를 낸다.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PackPending {
    pub provider: String,   // modrinth · curseforge
    pub project_id: String, // Modrinth는 빈 글자일 수 있다
    pub version_id: String,
}

pub fn safe_api_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

impl PackPending {
    pub fn new(provider: &str, project_id: &str, version_id: &str) -> Option<PackPending> {
        let p = PackPending { provider: provider.into(), project_id: project_id.into(), version_id: version_id.into() };
        p.usable().then_some(p)
    }

    // 다시 받을 수 있는 정보인가 (server.json은 믿지 않고 읽을 때마다 검사한다)
    pub fn usable(&self) -> bool {
        safe_api_id(&self.version_id)
            && match self.provider.as_str() {
                "modrinth" => self.project_id.is_empty() || safe_api_id(&self.project_id),
                "curseforge" => safe_api_id(&self.project_id),
                _ => false,
            }
    }
}

// server.json의 packPending: 없거나 null이면 None. 모양이 틀린 값은 "쓸 수 없음" 표시로 남긴다 (None으로 두면 모드팩 없이 설치되어 버린다).
fn pack_pending_lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<PackPending>, D::Error> {
    let v = Value::deserialize(d)?;
    if v.is_null() {
        return Ok(None);
    }
    let p: PackPending = serde_json::from_value(v).unwrap_or_default();
    Ok(Some(if p.usable() { p } else { PackPending::default() }))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerInfo {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: String, // instance::LOADERS 중 하나, 또는 플러그인 서버(paper·purpur·folia)
    // 플러그인 서버는 loader_version이 빌드 번호
    pub loader_version: String,
    pub port: u16,
    pub max_ram: i64,
    pub min_ram: i64,
    pub jvm_args: String,  // 비면 전체 설정을 따른다
    pub java_path: String, // 비면 전체 설정·런처 전용 Java를 따른다
    pub auto_restart: bool,
    pub upnp: bool,          // 켤 때 공유기 포트 자동 열기 (upnp.rs). 사용자가 켠 서버만
    pub playit: bool,        // 켤 때 playit 터널로 열기 (playit.rs). 사용자가 켠 서버만
    pub eula_accepted: bool, // 사용자가 EULA 창에서 직접 동의했을 때만 true
    pub installed: bool,
    pub launch: Option<Launch>,
    pub created: String,
    pub last_started: Option<String>,
    pub play_time: u64, // 서버를 켜 둔 시간(초)을 모두 더한 값
    pub icon: Option<String>,
    pub remote_start: bool, // 친구가 켤 수 있게 (sleep.rs): 꺼져 있는 동안 런처가 포트를 지키고 링크를 가진 친구의 요청으로 켠다
    pub remote_key: String, // 그 링크의 열쇠 (base64url 32바이트). 바꾸면 예전 링크는 안 된다
    // 모드팩 단계(모드 받기·설정 정리)가 끝나지 않았으면 있다. 끝까지 성공해야만 지워진다. 옛 server.json에는 없다.
    #[serde(deserialize_with = "pack_pending_lenient", skip_serializing_if = "Option::is_none")]
    pub pack_pending: Option<PackPending>,
}

// 게임 폴더 안의 서버 폴더 이름 (게임 폴더 옮기기 move_library.rs도 쓴다)
pub const FOLDER: &str = "servers";
pub const MOVING: &str = "게임 폴더를 옮기는 중이에요. 끝난 뒤 다시 해 주세요.";

pub fn servers_dir() -> PathBuf {
    library::root().join(FOLDER)
}

pub fn dir_of(id: &str) -> PathBuf {
    servers_dir().join(id)
}

// 서버가 쓸 수 있는 종류: 인스턴스와 같은 모드 로더 + 플러그인 서버
pub fn loader_known(loader: &str) -> bool {
    instance::LOADERS.contains(&loader) || super::paper::is_plugin_loader(loader)
}

// 만들 때 버전 글자 검사. 플러그인 서버의 로더 버전은 빌드 번호(숫자)여야 한다.
pub fn check_version(mc_version: &str, loader: &str, loader_version: &str) -> Result<(), String> {
    if super::paper::is_plugin_loader(loader) {
        if !instance::safe_version(mc_version) {
            return Err("마인크래프트 버전을 다시 골라 주세요.".into());
        }
        if !super::paper::loader_version_ok(loader, mc_version, loader_version) {
            return Err(format!("{} 버전을 다시 골라 주세요.", super::paper::label(loader)));
        }
        return Ok(());
    }
    instance::check_version(mc_version, loader, loader_version)
}

pub fn safe_id(id: &str) -> bool {
    instance::safe_id(id)
}

// 서버 폴더 안의 상대 경로인지 (절대 경로·.. ·역슬래시 금지)
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty() && p.len() <= 200 && !p.starts_with('/') && !p.contains('\\') && !p.contains(':') && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

fn launch_ok(l: &Launch) -> bool {
    match l {
        Launch::Jar { jar } => safe_rel(jar),
        Launch::Args { args_file } => safe_rel(args_file),
    }
}

pub fn read(id: &str) -> Option<ServerInfo> {
    if !safe_id(id) {
        return None;
    }
    let mut s: ServerInfo = serde_json::from_value(jsonfile::read_json_protected(&dir_of(id).join(INFO_FILE))?).ok()?;
    s.id = id.to_string(); // 폴더 이름이 기준이다
    s.loader_version = instance::clean_loader_version(&s.loader, &s.mc_version, s.loader_version);
    if !loader_known(&s.loader) || !instance::safe_version(&s.mc_version) || (s.loader != "vanilla" && !instance::safe_version(&s.loader_version)) {
        return None;
    }
    if !port_valid(s.port as i64) {
        s.port = DEFAULT_PORT;
    }
    if s.launch.as_ref().is_some_and(|l| !launch_ok(l)) {
        s.launch = None;
        s.installed = false;
    }
    Some(s)
}

static INFO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// 이미 있는 서버의 칸을 바꾼다. 읽고 고치고 쓰는 동안 잠가서, 거의 같이 온 두 저장이 서로의 칸을 지우지 않게 한다 (instance::modify와 같은 방식).
// change 안에서 update를 또 부르면 멈춘다.
pub fn update(id: &str, change: impl FnOnce(&mut ServerInfo) -> Result<(), String>) -> Result<ServerInfo, String> {
    let _g = INFO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut s = read(id).ok_or("서버를 찾지 못했어요.")?;
    change(&mut s)?;
    write(&s)?;
    Ok(s)
}

// 통째로 쓴다 (새로 만들 때). 이미 있는 서버의 칸은 update로 바꾼다.
pub fn write(s: &ServerInfo) -> Result<(), String> {
    if !safe_id(&s.id) {
        return Err("서버 이름표(id)가 올바르지 않아요.".into());
    }
    jsonfile::write_json_protected(&dir_of(&s.id).join(INFO_FILE), s, true)
}

pub fn list() -> Vec<ServerInfo> {
    let mut out: Vec<ServerInfo> = std::fs::read_dir(servers_dir())
        .map(|d| d.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).filter_map(|e| read(&e.file_name().to_string_lossy())).collect())
        .unwrap_or_default();
    out.sort_by(|a, b| b.last_started.cmp(&a.last_started).then(a.name.cmp(&b.name)));
    out
}

pub fn port_valid(p: i64) -> bool {
    (1024..=65535).contains(&p)
}

// 다른 서버가 아직 안 쓰는 가장 작은 포트 (25565부터)
pub fn next_free_port(taken: &[u16]) -> u16 {
    (DEFAULT_PORT..=65535).find(|p| !taken.contains(p)).unwrap_or(DEFAULT_PORT)
}

// 메모리(MB): 최대는 이 PC에서 쓸 수 있는 범위로, 최소는 최대를 넘지 않게
pub fn clean_ram(max: i64, min: i64, total: i64) -> (i64, i64) {
    let ceiling = settings::ram_ceiling(total).max(1024);
    let max = max.clamp(1024, ceiling);
    (max, min.clamp(512, max))
}

pub fn create(name: &str, mc_version: &str, loader: &str, loader_version: &str, port: u16) -> Result<ServerInfo, String> {
    create_with(name, mc_version, loader, loader_version, port, None)
}

// pack_pending은 처음 저장할 때 같이 적는다 (만들어진 뒤 표시가 없는 순간이 생기지 않게)
pub fn create_with(name: &str, mc_version: &str, loader: &str, loader_version: &str, port: u16, pack_pending: Option<PackPending>) -> Result<ServerInfo, String> {
    if crate::game::library_moving() {
        return Err(MOVING.into());
    }
    let name = instance::clean_name(name).ok_or("이름을 입력해 주세요.")?;
    check_version(mc_version, loader, loader_version)?;
    if !super::install::SUPPORTED.contains(&loader) {
        return Err("이 모드 로더의 서버는 아직 만들 수 없어요.".into());
    }
    if !port_valid(port as i64) {
        return Err("포트는 1024~65535 사이로 적어 주세요.".into());
    }
    let existing = list();
    if existing.len() >= MAX_SERVERS {
        return Err("서버가 너무 많아요. 쓰지 않는 것을 지운 뒤 다시 해 주세요.".into());
    }
    let id = instance::make_id(&name, &|c| dir_of(c).exists());
    let (max_ram, min_ram) = clean_ram(DEFAULT_MAX_RAM, DEFAULT_MIN_RAM, settings::total_ram());
    let s = ServerInfo {
        id,
        name,
        mc_version: mc_version.into(),
        loader: loader.into(),
        loader_version: if loader == "vanilla" { String::new() } else { loader_version.into() },
        port,
        max_ram,
        min_ram,
        created: chrono::Utc::now().to_rfc3339(),
        pack_pending,
        ..Default::default()
    };
    std::fs::create_dir_all(dir_of(&s.id)).map_err(|e| e.to_string())?;
    write(&s)?;
    Ok(s)
}

// 화면에서 받은 바뀐 항목을 검사해서 합친다. 모르는 항목은 무시한다. (이름·포트·메모리·Java·JVM 인자·자동 다시 켜기)
pub fn apply_changes(cur: &ServerInfo, changes: &Value, taken_ports: &[u16], total: i64) -> Result<ServerInfo, String> {
    let mut s = cur.clone();
    if let Some(n) = changes.get("name").and_then(|v| v.as_str()) {
        s.name = instance::clean_name(n).ok_or("이름을 입력해 주세요.")?;
    }
    if let Some(p) = changes.get("port").and_then(|v| v.as_i64()) {
        if !port_valid(p) {
            return Err("포트는 1024~65535 사이로 적어 주세요.".into());
        }
        if taken_ports.contains(&(p as u16)) {
            return Err(format!("포트 {p}은(는) 다른 서버가 쓰고 있어요."));
        }
        s.port = p as u16;
    }
    let max = changes.get("maxRam").and_then(|v| v.as_i64()).unwrap_or(s.max_ram);
    let min = changes.get("minRam").and_then(|v| v.as_i64()).unwrap_or(s.min_ram);
    (s.max_ram, s.min_ram) = clean_ram(max, min, total);
    if let Some(j) = changes.get("jvmArgs").and_then(|v| v.as_str()) {
        s.jvm_args = settings::parse_jvm_args(j).join(" "); // 인스턴스와 같은 검사 (막힌 인자는 빠진다)
    }
    if let Some(j) = changes.get("javaPath") {
        s.java_path = if j.as_str().is_some_and(|t| t.trim().is_empty()) || j.is_null() {
            String::new()
        } else {
            settings::normalize_java_path(j).ok_or("java.exe 또는 javaw.exe 파일을 골라 주세요.")?
        };
    }
    if let Some(b) = changes.get("autoRestart").and_then(|v| v.as_bool()) {
        s.auto_restart = b;
    }
    if let Some(b) = changes.get("upnp").and_then(|v| v.as_bool()) {
        s.upnp = b;
    }
    if let Some(b) = changes.get("playit").and_then(|v| v.as_bool()) {
        s.playit = b;
    }
    if let Some(b) = changes.get("remoteStart").and_then(|v| v.as_bool()) {
        s.remote_start = b;
        if b && !super::sleep::key_ok(&s.remote_key) {
            s.remote_key = super::sleep::new_key();
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // 거의 같이 온 두 저장이 서로의 칸을 지우지 않는다
    #[test]
    fn updates_at_the_same_time_keep_each_other() {
        let s = create_with(&format!("same time {}", std::process::id()), "1.20.1", "vanilla", "", 25973, None).unwrap();
        for n in 0..10u64 {
            std::thread::scope(|t| {
                t.spawn(|| update(&s.id, |x| Ok(x.play_time = n + 1)).unwrap());
                t.spawn(|| update(&s.id, |x| Ok(x.jvm_args = format!("-Dn={n}"))).unwrap());
            });
            let now = read(&s.id).unwrap();
            assert_eq!((now.play_time, now.jvm_args), (n + 1, format!("-Dn={n}")));
        }
        assert!(update(&s.id, |x| (x.name = "바뀌면 안 됨".into(), Err::<(), _>("안 돼요".to_string())).1).is_err());
        assert_eq!(read(&s.id).unwrap().name, s.name);
        let _ = std::fs::remove_dir_all(dir_of(&s.id));
    }

    #[test]
    fn pack_pending_loads_old_files_and_distrusts_bad_values() {
        let base = json!({ "id": "a", "name": "A", "mcVersion": "1.20.1", "loader": "fabric", "loaderVersion": "0.16.14", "port": 25565, "installed": false });
        // 옛 server.json(칸이 없음)·null은 그대로 불러온다
        assert_eq!(serde_json::from_value::<ServerInfo>(base.clone()).unwrap().pack_pending, None);
        let mut v = base.clone();
        v["packPending"] = json!(null);
        assert_eq!(serde_json::from_value::<ServerInfo>(v).unwrap().pack_pending, None);
        // 올바른 값은 그대로, 칸이 없으면 저장할 때도 적지 않는다
        let mut v = base.clone();
        v["packPending"] = json!({ "provider": "curseforge", "projectId": "123", "versionId": "456" });
        let s: ServerInfo = serde_json::from_value(v).unwrap();
        assert_eq!(s.pack_pending, PackPending::new("curseforge", "123", "456"));
        assert!(serde_json::to_value(&s).unwrap()["packPending"]["versionId"] == "456");
        assert!(serde_json::to_value(serde_json::from_value::<ServerInfo>(base.clone()).unwrap()).unwrap().get("packPending").is_none());
        // 이상한 값(엉뚱한 모양·경로 글자·모르는 출처)은 지워지지 않고 "쓸 수 없음"으로 남는다 (모드팩 없이 설치되지 않게)
        for bad in [
            json!("yes"),
            json!(true),
            json!(5),
            json!({}),
            json!({ "provider": "evil", "projectId": "1", "versionId": "2" }),
            json!({ "provider": "modrinth", "projectId": "../x", "versionId": "2" }),
            json!({ "provider": "modrinth", "projectId": "", "versionId": "a/b" }),
        ] {
            let mut v = base.clone();
            v["packPending"] = bad.clone();
            let s: ServerInfo = serde_json::from_value(v).unwrap();
            let p = s.pack_pending.unwrap_or_else(|| panic!("{bad}"));
            assert!(!p.usable(), "{bad}");
        }
    }

    #[test]
    fn pack_pending_survives_write_and_read() {
        let pending = PackPending::new("modrinth", "", "Zz9").unwrap();
        let s = create_with(&format!("pend {}", std::process::id()), "1.20.1", "fabric", "0.16.14", 25991, Some(pending.clone())).unwrap();
        assert_eq!(read(&s.id).unwrap().pack_pending, Some(pending));
        // 다른 항목을 바꿔 저장해도 표시는 남는다
        let n = apply_changes(&read(&s.id).unwrap(), &json!({ "name": "다른 이름" }), &[], 16384).unwrap();
        write(&n).unwrap();
        assert!(read(&s.id).unwrap().pack_pending.is_some());
        // 옛 모양(칸 없음)으로 직접 적은 파일도 읽힌다
        let raw = json!({ "name": "old", "mcVersion": "1.20.1", "loader": "fabric", "loaderVersion": "0.16.14", "port": 25565 });
        std::fs::write(dir_of(&s.id).join(INFO_FILE), raw.to_string()).unwrap();
        assert_eq!(read(&s.id).unwrap().pack_pending, None);
        // 앞에 마인크래프트 버전이 붙어 저장된 NeoForge 버전은 고쳐 읽는다
        let raw = json!({ "name": "neo", "mcVersion": "1.20.1", "loader": "neoforge", "loaderVersion": "1.20.1-47.1.106", "port": 25565 });
        std::fs::write(dir_of(&s.id).join(INFO_FILE), raw.to_string()).unwrap();
        assert_eq!(read(&s.id).unwrap().loader_version, "47.1.106");
        let _ = std::fs::remove_dir_all(dir_of(&s.id));
    }

    #[test]
    fn rel_paths() {
        assert!(safe_rel("server.jar") && safe_rel("libraries/net/x/win_args.txt"));
        for bad in ["", "../a", "a/../b", "/a", "C:/a", "a\\b", "a//b", "./a", "a/."] {
            assert!(!safe_rel(bad), "{bad}");
        }
    }

    #[test]
    fn plugin_server_versions() {
        assert!(check_version("1.20.1", "paper", "196").is_ok() && check_version("1.20.1", "purpur", "2062").is_ok());
        assert!(check_version("1.20.1", "paper", "").is_err() && check_version("1.20.1", "paper", "../1").is_err() && check_version("1.20.1", "paper", "latest").is_err());
        assert!(check_version("1.20.1", "forge", "47.4.26").is_ok() && check_version("1.20.1", "spigot", "1").is_err() && check_version("1.20.1", "spigot", "1.20.1").is_ok());
        assert!(loader_known("folia") && loader_known("forge") && !loader_known("bukkit"));
    }

    #[test]
    fn ports() {
        assert!(port_valid(25565) && port_valid(1024) && port_valid(65535) && !port_valid(80) && !port_valid(70000));
        assert_eq!(next_free_port(&[]), 25565);
        assert_eq!(next_free_port(&[25565, 25566]), 25567);
        assert_eq!(next_free_port(&[25566]), 25565);
    }

    #[test]
    fn ram_rules() {
        assert_eq!(clean_ram(4096, 1024, 16384), (4096, 1024));
        assert_eq!(clean_ram(100, 9999, 16384), (1024, 1024)); // 최대는 1GB 아래로 못 내리고, 최소는 최대를 못 넘는다
        assert!(clean_ram(999_999, 1024, 8192).0 <= 8192);
    }

    #[test]
    fn launch_shape() {
        let l = Launch::Args { args_file: "libraries/a/win_args.txt".into() };
        assert_eq!(serde_json::to_value(&l).unwrap(), json!({ "kind": "args", "argsFile": "libraries/a/win_args.txt" }));
        let back: Launch = serde_json::from_value(json!({ "kind": "jar", "jar": "server.jar" })).unwrap();
        assert_eq!(back, Launch::Jar { jar: "server.jar".into() });
    }

    #[test]
    fn changes_are_checked() {
        let cur = ServerInfo { id: "a".into(), name: "A".into(), port: 25565, max_ram: 2048, min_ram: 1024, ..Default::default() };
        let ok = apply_changes(
            &cur,
            &json!({ "name": " 새 이름 ", "port": 25570, "maxRam": 4096, "jvmArgs": "-XX:+UseG1GC -Xmx9G -Dfoo=bar", "autoRestart": true, "upnp": true, "playit": true, "unknown": 1 }),
            &[25565],
            16384,
        )
        .unwrap();
        assert_eq!((ok.name.as_str(), ok.port, ok.max_ram, ok.auto_restart, ok.upnp, ok.playit), ("새 이름", 25570, 4096, true, true, true));
        assert_eq!(ok.jvm_args, "-XX:+UseG1GC"); // -Xmx와 허용되지 않은 -D는 빠진다
        assert!(apply_changes(&cur, &json!({ "port": 80 }), &[], 16384).is_err());
        assert!(apply_changes(&cur, &json!({ "port": 25566 }), &[25566], 16384).is_err());
        assert!(apply_changes(&cur, &json!({ "name": "  " }), &[], 16384).is_err());
        assert!(apply_changes(&cur, &json!({ "javaPath": "notjava.txt" }), &[], 16384).is_err());
        assert_eq!(apply_changes(&cur, &json!({ "javaPath": "" }), &[], 16384).unwrap().java_path, "");
    }
}
