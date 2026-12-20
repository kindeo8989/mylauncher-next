// 게임 폴더 안의 기록 파일들 (기존 mods.js·mod-list.js와 같은 이름·같은 모양이라 기존 런처와 함께 써도 된다).
//  - mylauncher-mods.json: 런처가 설치한 모드·팩 이름, 끝까지 받은 모드팩 버전, 목록 지문
//  - mylauncher-hashes.json: 파일 지문 기록 (크기·수정 시각이 같으면 다시 계산하지 않는다)
//  - <데이터 폴더>\mod-settings.json: 켜 둔 선택 모드·팩, "내 설정 유지" 설정 파일
use super::manifest::{entry_kind, safe_config_path, safe_jar_re, safe_pack_file_name, safe_zip_re, Kind};
use crate::core::{jsonfile, paths};
use serde_json::{json, Map, Value};
use sha2::Digest;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const STATE_FILE: &str = "mylauncher-mods.json";
const HASH_CACHE_FILE: &str = "mylauncher-hashes.json";
const MAX_HASH_ENTRIES: usize = 2000;

pub fn state_data(game: &Path) -> Map<String, Value> {
    jsonfile::read_json_value(&game.join(STATE_FILE)).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

pub fn read_state(game: &Path) -> Vec<String> {
    state_data(game).get("files").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|n| n.as_str()).filter(|n| safe_jar_re().is_match(n)).map(String::from).collect()).unwrap_or_default()
}

pub fn read_pack_state(game: &Path, kind: Kind) -> Vec<String> {
    let Some(dir) = kind.pack_dir() else { return vec![] };
    state_data(game).get(dir).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|n| n.as_str()).filter(|n| safe_zip_re().is_match(n)).map(String::from).collect()).unwrap_or_default()
}

pub fn safe_version(v: &str) -> bool {
    crate::re!(r"^[0-9A-Za-z][0-9A-Za-z.+-]{0,31}$").is_match(v)
}

// 마지막으로 모드 받기를 끝까지 마친 모드팩 버전
pub fn read_state_version(game: &Path) -> Option<String> {
    state_data(game).get("version").and_then(|v| v.as_str()).filter(|v| safe_version(v)).map(String::from)
}

pub fn sha256_file(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = sha2::Sha256::new();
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

fn mtime_ms(meta: &std::fs::Metadata) -> f64 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

// 지문 기록. trust=false("무결성 검사")면 기록을 믿지 않고 전부 다시 계산한다.
pub struct HashCache {
    game: PathBuf,
    entries: BTreeMap<String, (u64, f64, String)>,
    trust: bool,
    changed: bool,
}

impl HashCache {
    pub fn open(game: &Path, trust: bool) -> Self {
        let mut entries = BTreeMap::new();
        let re = crate::re!(r"^[0-9a-f]{64}$");
        if let Some(Value::Object(m)) = jsonfile::read_json_value(&game.join(HASH_CACHE_FILE)) {
            for (k, e) in m {
                if let (Some(size), Some(mt), Some(sha)) = (e["size"].as_u64(), e["mtimeMs"].as_f64(), e["sha256"].as_str()) {
                    if re.is_match(sha) {
                        entries.insert(k, (size, mt, sha.to_string()));
                    }
                }
            }
        }
        HashCache { game: game.into(), entries, trust, changed: false }
    }

    fn key(&self, target: &Path) -> String {
        target.strip_prefix(&self.game).unwrap_or(target).to_string_lossy().replace('\\', "/")
    }

    pub fn sha256(&mut self, target: &Path) -> Option<String> {
        let meta = std::fs::metadata(target).ok()?;
        let key = self.key(target);
        let mt = mtime_ms(&meta);
        if self.trust {
            if let Some((size, m, sha)) = self.entries.get(&key) {
                // 1.x부터 소수로 적어 온 시각이라 JSON에 적었다 읽으면 끝자리가 달라질 수 있다 (1밀리초 안이면 같은 시각)
                if *size == meta.len() && (*m - mt).abs() < 1.0 {
                    return Some(sha.clone());
                }
            }
        }
        let sha = sha256_file(target)?;
        self.entries.insert(key, (meta.len(), mt, sha.clone()));
        self.changed = true;
        Some(sha)
    }

    pub fn remember(&mut self, target: &Path, sha: &str) {
        if let Ok(meta) = std::fs::metadata(target) {
            let key = self.key(target);
            self.entries.insert(key, (meta.len(), mtime_ms(&meta), sha.into()));
            self.changed = true;
        }
    }

    pub fn save(&mut self) {
        let game = self.game.clone();
        let before = self.entries.len();
        self.entries.retain(|k, _| game.join(k).exists());
        if self.entries.len() != before {
            self.changed = true;
        }
        if !self.changed {
            return;
        }
        let skip = self.entries.len().saturating_sub(MAX_HASH_ENTRIES);
        let data: Map<String, Value> = self.entries.iter().skip(skip).map(|(k, (s, m, h))| (k.clone(), json!({ "size": s, "mtimeMs": m, "sha256": h }))).collect();
        if jsonfile::write_json(&game.join(HASH_CACHE_FILE), &Value::Object(data), false).is_ok() {
            self.changed = false;
        }
    }
}

// ---- mod-settings.json (켜 둔 선택 모드·팩, 내 설정 유지) ----
pub fn mod_settings_path() -> PathBuf {
    paths::user_data().join("mod-settings.json")
}

fn settings_file() -> Map<String, Value> {
    jsonfile::read_json_protected(&mod_settings_path()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn dedupe(list: Vec<String>, max: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for x in list {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out.truncate(max);
    out
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub fn sanitize_ids(ids: Vec<String>) -> Vec<String> {
    let re = crate::re!(r"^[a-z0-9][a-z0-9_-]{0,60}$");
    dedupe(ids.into_iter().filter(|i| re.is_match(i)).collect(), 50)
}
pub fn sanitize_pack_paths(p: Vec<String>) -> Vec<String> {
    dedupe(p.into_iter().filter(|x| entry_kind(x).is_some_and(|k| safe_pack_file_name(x, k).is_some())).collect(), 100)
}
pub fn sanitize_config_paths(p: Vec<String>) -> Vec<String> {
    dedupe(p.into_iter().filter(|x| safe_config_path(x).is_some()).collect(), 200)
}

pub fn read_enabled_optional() -> Vec<String> {
    sanitize_ids(strings(settings_file().get("enabledOptional")))
}
pub fn read_enabled_packs() -> Vec<String> {
    sanitize_pack_paths(strings(settings_file().get("enabledOptionalPacks")))
}
pub fn read_protected_configs() -> Vec<String> {
    sanitize_config_paths(strings(settings_file().get("protectedConfigs")))
}

// 세 가지 목록 (선택 모드 id, 선택 팩 경로, 지킬 설정 경로)
#[derive(Default, PartialEq, Debug)]
struct Lists {
    ids: Vec<String>,
    packs: Vec<String>,
    configs: Vec<String>,
}

fn write_settings_file(path: &Path, l: Lists) -> Result<(), String> {
    let mut data = Map::new();
    data.insert("enabledOptional".into(), json!(l.ids));
    if !l.packs.is_empty() {
        data.insert("enabledOptionalPacks".into(), json!(l.packs));
    }
    if !l.configs.is_empty() {
        data.insert("protectedConfigs".into(), json!(l.configs));
    }
    jsonfile::write_json_protected(path, &Value::Object(data), true)
}

// 읽고-고쳐-쓰기를 한 번에 하나씩, 한 잠금 안에서 한다. 못 읽으면 저장하지 않고 오류를 돌려준다 (비어 있는 것으로 보고 덮어쓰지 않게).
// 깨졌으면 바로 전 저장본(.bak)에서 되살린 위에 고치고, 되살릴 것이 없으면 깨진 파일을 .broken으로 보관하고 새로 시작한다.
static SETTINGS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn update_settings_at(path: &Path, change: impl FnOnce(&mut Lists)) -> Result<(), String> {
    let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let map = jsonfile::read_protected_as::<Map<String, Value>>(path).map_err(|_| "서버 모드 선택 기록을 읽지 못해서 바꾸지 않았어요. 잠시 뒤에 다시 해 주세요.".to_string())?.unwrap_or_default();
    let mut l = Lists {
        ids: sanitize_ids(strings(map.get("enabledOptional"))),
        packs: sanitize_pack_paths(strings(map.get("enabledOptionalPacks"))),
        configs: sanitize_config_paths(strings(map.get("protectedConfigs"))),
    };
    change(&mut l);
    write_settings_file(path, l)
}

fn toggled(mut cur: Vec<String>, item: &str, on: bool) -> Vec<String> {
    cur.retain(|x| x != item);
    if on {
        cur.push(item.into());
    }
    cur
}

// 선택 모드 하나를 켜거나 끈다 (id는 호출하는 쪽이 서버 목록에 있는 것만 넘긴다)
pub fn set_enabled_optional(id: &str, on: bool) -> Result<(), String> {
    update_settings_at(&mod_settings_path(), |l| l.ids = sanitize_ids(toggled(std::mem::take(&mut l.ids), id, on)))
}
pub fn set_enabled_pack(path: &str, on: bool) -> Result<(), String> {
    update_settings_at(&mod_settings_path(), |l| l.packs = sanitize_pack_paths(toggled(std::mem::take(&mut l.packs), path, on)))
}
pub fn set_protected_config(path: &str, on: bool) -> Result<(), String> {
    update_settings_at(&mod_settings_path(), |l| l.configs = sanitize_config_paths(toggled(std::mem::take(&mut l.configs), path, on)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizers() {
        assert_eq!(sanitize_ids(vec!["jei".into(), "JEI".into(), "../x".into(), "jei".into()]), vec!["jei"]);
        assert_eq!(sanitize_pack_paths(vec!["shaderpacks/a.zip".into(), "mods/a.jar".into()]), vec!["shaderpacks/a.zip"]);
        assert_eq!(sanitize_config_paths(vec!["config/a.toml".into(), "config/../a.toml".into()]), vec!["config/a.toml"]);
        assert!(safe_version("1.2.0-beta.1"));
        assert!(!safe_version("../x"));
    }

    // A10: 읽고-고쳐-쓰기가 겹쳐도 서로를 지우지 않고, 못 읽으면 저장하지 않으며, 깨졌으면 사본에서 되살린다
    #[test]
    fn settings_update_is_serialized_and_safe() {
        let d = std::env::temp_dir().join(format!("mlw-modset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("mod-settings.json");
        let threads: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|id| {
                let f = f.clone();
                std::thread::spawn(move || {
                    for _ in 0..30 {
                        update_settings_at(&f, |l| l.ids = sanitize_ids(toggled(std::mem::take(&mut l.ids), id, true))).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let read = |p: &Path| {
            let m = jsonfile::read_json_protected(p).and_then(|v| v.as_object().cloned()).unwrap_or_default();
            sanitize_ids(strings(m.get("enabledOptional")))
        };
        let mut ids = read(&f);
        ids.sort();
        assert_eq!(ids, vec!["a", "b"]);
        // 깨졌어도 사본(.bak)에서 되살린 위에 고친다 (둘 다 사라지지 않음)
        std::fs::write(&f, "{ 깨진").unwrap();
        update_settings_at(&f, |l| l.ids = sanitize_ids(toggled(std::mem::take(&mut l.ids), "c", true))).unwrap();
        let mut ids = read(&f);
        ids.sort();
        assert_eq!(ids, vec!["a", "b", "c"]);
        // 못 읽으면(파일 자리에 폴더) 저장하지 않고 오류
        let blocked = d.join("blocked.json");
        std::fs::create_dir_all(&blocked).unwrap();
        assert!(update_settings_at(&blocked, |l| l.ids.push("z".into())).is_err());
        assert!(blocked.is_dir());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn hash_cache_reuses() {
        let d = std::env::temp_dir().join(format!("mlw-hash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        let f = d.join("mods").join("a.jar");
        std::fs::write(&f, b"abc").unwrap();
        let mut c = HashCache::open(&d, true);
        let h = c.sha256(&f).unwrap();
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        c.save();
        let c2 = HashCache::open(&d, true);
        assert!(c2.entries.contains_key("mods/a.jar"));
        let _ = std::fs::remove_dir_all(d);
    }
}
