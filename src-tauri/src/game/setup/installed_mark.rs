// Forge·NeoForge가 끝까지 깔렸다는 표시. 같은 로더로 새 인스턴스를 만들 때 공식 설치 프로그램(20초쯤)을 다시 돌리지 않으려고 쓴다.
//  - 파일: meta/.mylauncher/installed/<loader>-<mc>-<lv>.json. 설치가 성공한 바로 뒤에만 쓰고, 설치 프로그램을 돌리기 전에 지운다.
//    (설치 프로그램은 임시 폴더에서 돌고 끝난 뒤 meta로 옮긴다: loader_stage.rs. 표시는 다 옮긴 뒤 meta의 파일로 만들어서 임시 폴더 경로가 들어가지 않는다)
//  - 목록에는 버전 json, 그 라이브러리, 처리 단계가 만든 결과물의 크기와 지문(sha1)을 적는다. 건너뛰기 전에 모두 다시 계산해서 맞는지 본다.
//  - 하나라도 없거나 다르면 건너뛰지 않는다. 조금이라도 모르겠으면 표시를 쓰지 않는다 (느릴 뿐, 예전과 같다).
use super::{download, install};
use crate::core::{jsonfile, relpath, system};
use crate::game::instance::safe_version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const FORMAT: u32 = 1; // 표시 파일의 모양을 바꾸면 올린다 (옛 표시는 믿지 않게 된다)

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub loader: String,
    pub mc: String,
    pub lv: String,
}

#[derive(Serialize, Deserialize)]
struct Mark {
    format: u32,
    #[serde(flatten)]
    key: Key,
    vid: String, // 실행할 버전 이름 (versions/<vid>)
    files: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    path: String, // meta 기준, 폴더 구분은 /
    size: u64,
    sha1: String,
}

fn mark_file(meta: &Path, key: &Key) -> Option<PathBuf> {
    let safe = [&key.loader, &key.mc, &key.lv].iter().all(|v| safe_version(v));
    safe.then(|| meta.join(".mylauncher").join("installed").join(format!("{}-{}-{}.json", key.loader, key.mc, key.lv)))
}

fn version_rel(vid: &str) -> String {
    format!("versions/{vid}/{vid}.json")
}

// 이미 끝까지 깔려 있으면 버전 이름. verify(파일 검사)면 늘 None이라 설치 프로그램이 돈다.
fn find(meta: &Path, key: &Key, verify: bool, cancel: &CancellationToken) -> Option<String> {
    if verify {
        return None;
    }
    let mark: Mark = jsonfile::read_json(&mark_file(meta, key)?).ok()?;
    if mark.format != FORMAT || mark.key != *key || !safe_version(&mark.vid) {
        return None;
    }
    // 표시에 적힌 경로는 믿지 않는다. 버전 json이 목록에 없으면 우리가 쓴 표시가 아니다 (빈 목록도 여기서 걸린다)
    if !mark.files.iter().all(|f| relpath::is_safe_rel(&f.path)) || !mark.files.iter().any(|f| f.path == version_rel(&mark.vid)) {
        return None;
    }
    // 크기를 먼저 다 보고(빠름), 그다음 지문. 하나라도 틀리면 나머지는 계산하지 않는다
    if !mark.files.iter().all(|f| std::fs::metadata(meta.join(&f.path)).is_ok_and(|m| m.is_file() && m.len() == f.size)) {
        return None;
    }
    let bad = AtomicBool::new(false);
    system::par_map(&mark.files, |f| {
        if !bad.load(Relaxed) && (cancel.is_cancelled() || !download::sha1_file(&meta.join(&f.path)).is_some_and(|got| got.eq_ignore_ascii_case(&f.sha1))) {
            bad.store(true, Relaxed);
        }
    });
    (!bad.into_inner()).then_some(mark.vid)
}

// 표시를 지운다. 잡혀 있어서 못 지우면 못 쓰는 내용으로 덮고, 그것도 안 되면 오류 (옛 표시를 남긴 채 설치 프로그램을 돌리지 않는다).
fn forget(meta: &Path, key: &Key) -> Result<(), String> {
    let Some(file) = mark_file(meta, key) else { return Ok(()) }; // 이름이 이상하면 읽지도 쓰지도 않는다
    for _ in 0..5 {
        match std::fs::remove_file(&file) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) if file.is_dir() => return Ok(()), // 폴더는 표시로 읽히지 않는다
            Err(_) => std::thread::sleep(Duration::from_millis(40)),
        }
    }
    jsonfile::write_atomic(&file, b"{}").map_err(|e| format!("예전 모드 로더 설치 기록을 지우지 못했어요. 잠시 뒤 다시 해 주세요. ({e})"))
}

// 처리 단계(processors)가 만드는 파일의 maven 좌표. 클라이언트 쪽 단계가 쓰는 {이름} 가운데 data의 client 값이 [좌표]인 것이다.
// 서버 전용 단계만 쓰는 것(MC_UNPACKED)은 data에 있어도 클라이언트 설치에서는 만들어지지 않아서 뺀다.
fn processor_results(profile: &Value) -> Result<Vec<String>, String> {
    let steps: Vec<&Value> = profile["processors"].as_array().into_iter().flatten().filter(|p| p["sides"].as_array().is_none_or(|s| s.iter().any(|x| x == "client"))).collect();
    let coord = |s: &str| s.strip_prefix('[').and_then(|s| s.strip_suffix(']')).map(String::from);
    let mut out = vec![];
    for (name, v) in profile["data"].as_object().into_iter().flatten() {
        let token = format!("{{{name}}}");
        let used = steps
            .iter()
            .any(|p| p["args"].as_array().into_iter().flatten().any(|a| a.as_str().is_some_and(|a| a.contains(&token))) || p["outputs"].as_object().is_some_and(|o| o.contains_key(&token)));
        if let Some(c) = v["client"].as_str().and_then(coord).filter(|_| used) {
            out.push(c);
        }
    }
    // outputs에 적힌 것은 모두 어느 파일인지 알아야 한다
    for key in steps.iter().flat_map(|p| p["outputs"].as_object().into_iter().flatten()).map(|(k, _)| k) {
        if let Some(c) = coord(key) {
            out.push(c);
        } else {
            let known = key.strip_prefix('{').and_then(|k| k.strip_suffix('}')).and_then(|k| profile["data"][k]["client"].as_str()).and_then(coord);
            known.ok_or_else(|| format!("처리 결과물의 위치를 알 수 없어요: {key}"))?;
        }
    }
    if !steps.is_empty() && out.is_empty() {
        return Err("처리 단계는 있는데 결과물을 알 수 없어요.".into());
    }
    Ok(out)
}

// 확인할 파일 목록 (meta 기준 경로). 여기 적힌 것은 모두 있어야 한다.
// 주소(url)가 빈 라이브러리(1.12.2의 forge jar 등)도 설치 프로그램이 안에서 꺼내거나 만들어 두므로 예외로 두지 않는다.
// 게임을 켤 때 없는 라이브러리는 말없이 빠지기 때문에(launch.rs), 여기서 없으면 표시를 쓰지 않는 쪽이 안전하다.
fn needed_files(meta: &Path, vid: &str, version: &Value, profile: &Value) -> Result<Vec<String>, String> {
    let mut out = vec![version_rel(vid)];
    for lib in version["libraries"].as_array().into_iter().flatten() {
        if !install::rules_allow(&lib["rules"], &|_| false) {
            continue; // 이 PC에서 쓰지 않는 것
        }
        if let Some(path) = install::legacy_native(lib).and_then(|n| n["path"].as_str()) {
            out.push(format!("libraries/{path}"));
        }
        if lib["natives"].is_object() && lib["downloads"]["artifact"].is_null() {
            continue; // 네이티브만 있는 옛 라이브러리
        }
        let file = install::library_file(meta, lib)?;
        let rel = file.strip_prefix(meta).map_err(|e| e.to_string())?;
        out.push(rel.to_string_lossy().replace('\\', "/"));
    }
    for c in processor_results(profile)? {
        out.push(format!("libraries/{}", install::maven_path(&c).ok_or_else(|| install::bad_path_error(&c))?));
    }
    out.sort();
    out.dedup();
    match out.iter().find(|p| !relpath::is_safe_rel(p)) {
        Some(bad) => Err(install::bad_path_error(bad)),
        None => Ok(out),
    }
}

fn read_profile(jar: &Path) -> Result<Value, String> {
    let f = std::fs::File::open(jar).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let entry = zip.by_name("install_profile.json").map_err(|e| e.to_string())?;
    serde_json::from_reader(std::io::Read::take(entry, 8 * 1024 * 1024)).map_err(|e| e.to_string())
}

// 방금 설치가 끝난 로더의 표시를 쓴다. 있어야 할 파일이 하나라도 없으면 쓰지 않고 이유를 돌려준다.
fn record(meta: &Path, key: &Key, vid: &str, jar: &Path, cancel: &CancellationToken) -> Result<(), String> {
    let file = mark_file(meta, key).filter(|_| safe_version(vid)).ok_or("버전 이름이 이상해요.")?;
    let version: Value = jsonfile::read_json(&meta.join(version_rel(vid)))?;
    let paths = needed_files(meta, vid, &version, &read_profile(jar)?)?;
    let files = system::par_map(&paths, |rel| {
        if cancel.is_cancelled() {
            return Err(crate::game::control::CANCELLED.to_string());
        }
        let path = meta.join(rel);
        let size = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len());
        match (size, download::sha1_file(&path)) {
            (Some(size), Some(sha1)) => Ok(Entry { path: rel.clone(), size, sha1 }),
            _ => Err(format!("설치 뒤에 있어야 할 파일이 없어요: {rel}")),
        }
    });
    let files = files.into_iter().collect::<Result<Vec<_>, _>>()?;
    jsonfile::write_json(&file, &Mark { format: FORMAT, key: key.clone(), vid: vid.into(), files }, true)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

// 이미 깔려 있으면 바로 버전 이름을 돌려주고, 아니면 옛 표시를 지우고 run(설치 프로그램)을 돌린 뒤 표시를 쓴다.
// jar: run이 받아 두는 설치 프로그램 (안의 install_profile.json을 읽는다)
pub async fn install_once(
    meta: &Path,
    key: Key,
    jar: PathBuf,
    verify: bool,
    cancel: CancellationToken,
    log: &(dyn Fn(&str) + Sync),
    run: impl Future<Output = Result<String, String>>,
) -> Result<String, String> {
    let label = if key.loader == "neoforge" { "NeoForge" } else { "Forge" };
    let started = Instant::now();
    let (m, k, c) = (meta.to_path_buf(), key.clone(), cancel.clone());
    let found = blocking(move || find(&m, &k, verify, &c)).await?;
    if cancel.is_cancelled() {
        return Err(crate::game::control::CANCELLED.into());
    }
    if let Some(vid) = found {
        log(&format!("단계: {}", install::STAGE_FORGE));
        log(&format!("{label} {}은(는) 이미 깔려 있어서 다시 설치하지 않아요. (확인 {:.1}초)", key.lv, started.elapsed().as_secs_f32()));
        return Ok(vid);
    }
    let (m, k) = (meta.to_path_buf(), key.clone());
    blocking(move || forget(&m, &k)).await??;
    let vid = run.await?;
    // 설치는 이미 성공했다. 표시를 못 쓰거나 여기서 취소해도 설치는 성공으로 둔다 (다음에 설치 프로그램이 한 번 더 돌 뿐이다)
    let (m, v) = (meta.to_path_buf(), vid.clone());
    if let Err(e) = blocking(move || record(&m, &key, &v, &jar, &cancel)).await.and_then(|r| r) {
        log(&format!("알림: {label} 설치 기록을 남기지 못해서 다음에도 설치 프로그램을 돌려요. ({e})"));
    }
    Ok(vid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    const VID: &str = "1.20.1-forge-47.4.0";
    const LIB: &str = "libraries/a/b/1/b-1.jar";
    const PATCHED: &str = "libraries/net/minecraftforge/forge/1.20.1-47.4.0/forge-1.20.1-47.4.0-client.jar";
    const SRG: &str = "libraries/net/minecraft/client/1.20.1/client-1.20.1-srg.jar";

    // 설치 프로그램이 끝난 뒤의 meta 폴더를 흉내 낸다
    struct Fake {
        meta: PathBuf,
        jar: PathBuf,
        key: Key,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.meta);
        }
    }

    fn profile() -> Value {
        json!({
            "data": {
                "MC_UNPACKED": { "client": "[net.minecraft:client:1.20.1:unpacked]" },
                "MC_SRG": { "client": "[net.minecraft:client:1.20.1:srg]" },
                "PATCHED": { "client": "[net.minecraftforge:forge:1.20.1-47.4.0:client]" },
                "PATCHED_SHA": { "client": "'00'" },
                "BINPATCH": { "client": "/data/client.lzma" }
            },
            "processors": [
                { "sides": ["server"], "args": ["--output", "{MC_UNPACKED}"], "outputs": { "{ROOT}/run.bat": "'00'" } },
                { "args": ["--output", "{MC_SRG}"] },
                { "sides": ["client"], "args": ["--clean", "{MC_SRG}", "--apply", "{BINPATCH}"], "outputs": { "{PATCHED}": "{PATCHED_SHA}" } }
            ]
        })
    }

    impl Fake {
        fn new(name: &str) -> Fake {
            let meta = std::env::temp_dir().join(format!("ml-mark-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&meta);
            let f = Fake { jar: meta.join("installer.jar"), meta, key: Key { loader: "forge".into(), mc: "1.20.1".into(), lv: "47.4.0".into() } };
            let version = json!({ "id": VID, "inheritsFrom": "1.20.1", "libraries": [
                { "name": "a:b:1", "downloads": { "artifact": { "path": "a/b/1/b-1.jar", "url": "" } } },
                { "name": "mac:only:1", "rules": [{ "action": "allow", "os": { "name": "osx" } }] }
            ]});
            f.put(&version_rel(VID), version.to_string().as_bytes());
            for p in [LIB, PATCHED, SRG] {
                f.put(p, p.as_bytes());
            }
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&f.jar).unwrap());
            zip.start_file("install_profile.json", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(profile().to_string().as_bytes()).unwrap();
            zip.finish().unwrap();
            f
        }

        fn put(&self, rel: &str, data: &[u8]) {
            let p = self.meta.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        }

        fn mark(&self) -> PathBuf {
            mark_file(&self.meta, &self.key).unwrap()
        }

        fn record(&self) -> Result<(), String> {
            record(&self.meta, &self.key, VID, &self.jar, &CancellationToken::new())
        }

        fn find(&self) -> Option<String> {
            find(&self.meta, &self.key, false, &CancellationToken::new())
        }

        // 표시의 한 칸을 바꿔 쓴다
        fn edit(&self, change: impl FnOnce(&mut Value)) {
            let mut v: Value = jsonfile::read_json(&self.mark()).unwrap();
            change(&mut v);
            std::fs::write(self.mark(), v.to_string()).unwrap();
        }

        // install_once를 가짜 설치 프로그램으로 돌린다. (결과, 설치 프로그램이 돌았는지, 로그)
        fn once(&self, verify: bool, cancel: &CancellationToken, result: Result<String, String>) -> (Result<String, String>, bool, String) {
            let ran = AtomicBool::new(false);
            let lines = std::sync::Mutex::new(vec![]);
            let run = async {
                ran.store(true, Relaxed);
                assert!(!self.mark().exists(), "설치 프로그램을 돌리기 전에 옛 표시가 지워져야 한다");
                result
            };
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let log = |t: &str| lines.lock().unwrap().push(t.to_string());
            let r = rt.block_on(install_once(&self.meta, self.key.clone(), self.jar.clone(), verify, cancel.clone(), &log, run));
            (r, ran.into_inner(), lines.into_inner().unwrap().join("\n"))
        }
    }

    #[test]
    fn records_and_finds() {
        let f = Fake::new("ok");
        assert_eq!(f.find(), None); // 표시가 없던 기존 사용자
        f.record().unwrap();
        assert_eq!(f.find().as_deref(), Some(VID));
        let v: Value = jsonfile::read_json(&f.mark()).unwrap();
        let paths: Vec<&str> = v["files"].as_array().unwrap().iter().map(|e| e["path"].as_str().unwrap()).collect();
        // 맥 전용 라이브러리와 서버 전용 결과물(MC_UNPACKED)은 들어가지 않는다
        assert_eq!(paths, [LIB, SRG, PATCHED, &version_rel(VID)]);
        // 취소했으면 맞아도 건너뛰지 않고, 표시도 쓰지 않는다
        let stop = CancellationToken::new();
        stop.cancel();
        assert_eq!(find(&f.meta, &f.key, false, &stop), None);
        assert!(record(&f.meta, &f.key, VID, &f.jar, &stop).is_err());
    }

    #[test]
    fn missing_or_changed_file_is_not_trusted() {
        for (i, rel) in [LIB, PATCHED, SRG, &version_rel(VID)].into_iter().enumerate() {
            let f = Fake::new(&format!("files{i}"));
            f.record().unwrap();
            let old = std::fs::read(f.meta.join(rel)).unwrap();
            let mut same_size = old.clone();
            same_size[0] ^= 1;
            f.put(rel, &same_size); // 크기는 같고 내용만 다름
            assert_eq!(f.find(), None, "{rel}");
            f.put(rel, &old);
            assert!(f.find().is_some());
            std::fs::remove_file(f.meta.join(rel)).unwrap();
            assert_eq!(f.find(), None, "{rel}");
        }
    }

    #[test]
    fn no_mark_when_a_needed_file_is_missing() {
        for (i, rel) in [LIB, PATCHED, SRG].into_iter().enumerate() {
            let f = Fake::new(&format!("need{i}"));
            std::fs::remove_file(f.meta.join(rel)).unwrap();
            assert!(f.record().unwrap_err().contains(rel));
            assert!(!f.mark().exists());
        }
    }

    #[test]
    fn odd_marks_are_not_trusted() {
        let f = Fake::new("odd");
        let changes: [(&str, Value); 8] = [
            ("format", json!(FORMAT + 1)),
            ("loader", json!("neoforge")),
            ("mc", json!("1.20.2")),
            ("lv", json!("47.4.20")),
            ("vid", json!("../x")),
            ("vid", json!("1.20.1-forge-47.4.20")),
            ("files", json!([])),
            ("files", Value::Null),
        ];
        for (name, value) in changes {
            f.record().unwrap();
            f.edit(|v| v[name] = value.clone());
            assert_eq!(f.find(), None, "{name} {value}");
        }
        for text in ["", "{", "[]", "{}", "null"] {
            std::fs::write(f.mark(), text).unwrap();
            assert_eq!(f.find(), None, "{text:?}");
        }
        // 다른 로더 버전의 표시를 그대로 옮겨 놓아도 안 된다
        f.record().unwrap();
        let other = Key { lv: "47.4.20".into(), ..f.key.clone() };
        std::fs::copy(f.mark(), mark_file(&f.meta, &other).unwrap()).unwrap();
        assert_eq!(find(&f.meta, &other, false, &CancellationToken::new()), None);
        assert!(mark_file(&f.meta, &Key { lv: "../x".into(), ..f.key.clone() }).is_none());
    }

    // 크기와 지문이 맞는 진짜 파일이라도 경로가 이상하면 믿지 않는다
    #[test]
    fn bad_paths_are_not_trusted() {
        let f = Fake::new("path");
        let abs = f.meta.join(LIB).to_string_lossy().to_string();
        for bad in ["libraries/../libraries/a/b/1/b-1.jar", "libraries\\a\\b\\1\\b-1.jar", abs.as_str(), &abs.replace('\\', "/")] {
            f.record().unwrap();
            assert!(f.meta.join(bad).is_file(), "{bad}");
            f.edit(|v| v["files"][0]["path"] = json!(bad));
            assert_eq!(f.find(), None, "{bad}");
        }
    }

    #[test]
    fn skips_only_when_whole_and_not_verify() {
        let f = Fake::new("once");
        let go = CancellationToken::new();
        let ok = || Ok(VID.to_string());
        // 표시가 없는 첫 번째는 설치 프로그램이 돌고 표시가 생긴다 → 두 번째는 건너뛴다
        assert!(f.once(false, &go, ok()).1);
        let (r, ran, log) = f.once(false, &go, Err("돌면 안 된다".into()));
        assert!(r.unwrap() == VID && !ran && log.contains("Forge 47.4.0은(는) 이미 깔려 있어서"), "{log}");
        // 파일 검사면 돌고, 표시도 다시 쓴다
        assert!(f.once(true, &go, ok()).1 && f.mark().exists());
        // 결과물이 없어 표시를 못 써도 설치는 성공이다
        std::fs::remove_file(f.meta.join(PATCHED)).unwrap();
        let (r, ran, log) = f.once(false, &go, ok());
        assert!(r.is_ok() && ran && !f.mark().exists() && log.contains("설치 기록을 남기지 못해서"), "{log}");
    }

    #[test]
    fn failed_or_cancelled_install_leaves_no_mark() {
        let f = Fake::new("fail");
        let go = CancellationToken::new();
        f.record().unwrap();
        assert!(f.once(true, &go, Err("설치 실패".into())).0.is_err());
        assert!(!f.mark().exists() && f.find().is_none());
        // 시작 전에 취소했으면 설치 프로그램을 돌리지 않는다
        go.cancel();
        let (r, ran, _) = f.once(false, &go, Ok(VID.into()));
        assert!(r.unwrap_err() == crate::game::control::CANCELLED && !ran && !f.mark().exists());
    }

    // 다른 프로그램이 표시를 잡고 있어 지울 수도 덮을 수도 없으면, 설치 프로그램을 돌리지 않고 오류로 멈춘다
    #[test]
    fn locked_mark_stops_the_install() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fake::new("lock");
        f.record().unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(f.mark()).unwrap(); // 읽기만 허용
        let (r, ran, _) = f.once(true, &CancellationToken::new(), Ok(VID.into()));
        assert!(r.unwrap_err().contains("지우지 못했어요") && !ran);
        drop(held);
        forget(&f.meta, &f.key).unwrap();
        assert!(!f.mark().exists());
        forget(&f.meta, &f.key).unwrap(); // 없어도 괜찮다
    }

    #[test]
    fn unknown_results_make_no_list() {
        assert!(processor_results(&json!({ "processors": [] })).unwrap().is_empty()); // 1.12.2: 처리 단계 없음
        assert_eq!(processor_results(&profile()).unwrap(), ["net.minecraft:client:1.20.1:srg", "net.minecraftforge:forge:1.20.1-47.4.0:client"]);
        assert_eq!(processor_results(&json!({ "processors": [{ "outputs": { "[a:b:1@txt]": "'00'" } }] })).unwrap(), ["a:b:1@txt"]);
        assert!(processor_results(&json!({ "processors": [{ "args": ["x"] }] })).is_err());
        assert!(processor_results(&json!({ "processors": [{ "outputs": { "{ROOT}/x.jar": "'00'" } }] })).is_err());
    }
}
