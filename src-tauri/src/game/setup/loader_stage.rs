// Forge·NeoForge 설치 프로그램을 돌리기 전에 라이브러리를 미리 받고, meta가 아니라 임시 폴더에 설치한 뒤 다 되면 meta로 옮긴다.
//  - 미리 받기: 설치 프로그램은 라이브러리를 하나씩 받아서 느리다. 지문(sha1)을 아는 것만 여러 개씩 받아 두면 설치 프로그램은 지문만 보고 넘어간다.
//  - 임시 폴더: 설치 프로그램은 여러 Forge가 같이 쓰는 파일(…-srg.jar)을 제자리에 다시 쓴다. 도중에 멈추면 반쪽 파일이 남으므로 meta에서 바로 돌리지 않는다.
//  - 위치: meta/.mylauncher/stage/<번호> (meta와 같은 드라이브라 이름만 바꿔 옮긴다). 한 번에 하나만 쓴다: stage.lock을 잡은 쪽만 만들고, 남은 폴더도 그때 치운다.
use super::download::{self, DlFile};
use crate::core::{jsonfile, relpath, system, trusted};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const AHEAD_PARALLEL: usize = 8;
const LOCK_WAIT: Duration = Duration::from_secs(30); // 방금 취소한 설치가 뒷정리를 끝낼 때까지 기다리는 시간
const STAGE_ROOM: u64 = 512 * 1024 * 1024; // 복사하는 것 말고 설치 프로그램이 새로 만드는 파일의 자리 (보통 100~200MB)

// ---- 미리 받기 ----

pub struct Lib {
    rel: String, // libraries 기준 경로
    url: String,
    sha1: String,
    size: Option<u64>,
}

// 설치 프로그램 안의 두 json에서 미리 받아도 되는 라이브러리만 고른다. 조건에 안 맞는 것은 빼고 설치 프로그램에 맡긴다.
pub fn libs_to_fetch(profile: &Value, version: &Value) -> Vec<Lib> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for lib in [profile, version].into_iter().flat_map(|v| v["libraries"].as_array().into_iter().flatten()) {
        let a = &lib["downloads"]["artifact"];
        let (Some(rel), Some(url), Some(sha1)) = (a["path"].as_str(), a["url"].as_str(), a["sha1"].as_str()) else { continue };
        let known = sha1.len() == 40 && sha1.chars().all(|c| c.is_ascii_hexdigit());
        if known && relpath::is_safe_rel(rel) && trusted::is_trusted(url) && seen.insert(rel.to_lowercase()) {
            out.push(Lib { rel: rel.into(), url: url.into(), sha1: sha1.into(), size: a["size"].as_u64() });
        }
    }
    out
}

// 라이브러리를 미리 받는다. 실패해도 설치 프로그램이 받으면 되므로 로그만 남긴다. 취소만 오류로 돌려준다.
pub async fn fetch_ahead(meta: &Path, libs: &[Lib], stage: &str, label: &str, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let started = Instant::now();
    let root = meta.join("libraries");
    let files: Vec<DlFile> =
        libs.iter().filter(|l| stays_inside(meta, &format!("libraries/{}", l.rel))).map(|l| DlFile { url: l.url.clone(), path: root.join(&l.rel), sha1: Some(l.sha1.clone()), size: l.size }).collect();
    let count = files.len();
    match download::download_ahead(files, stage, AHEAD_PARALLEL, cancel.clone(), log).await {
        _ if cancel.is_cancelled() => return Err(crate::game::control::CANCELLED.into()),
        Ok(()) => log(&format!("시간: {label} 라이브러리 {count}개 미리 받기 {:.1}초", started.elapsed().as_secs_f32())),
        Err(e) => log(&format!("알림: {label} 라이브러리를 미리 다 받지 못해서 나머지는 설치 프로그램이 받아요. ({e})")),
    }
    Ok(())
}

// ---- 임시 폴더 ----

// 살아 있는 동안 stage.lock을 잡고 있고, 버려지면 폴더를 지운다. 뒤에서 도는 복사·옮기기도 이것을 나눠 쥐고 있어서, 그 일이 끝나기 전에는 지워지지 않는다.
pub struct Stage {
    root: PathBuf,
    _lock: File, // 아래 drop이 폴더를 지운 다음에 풀린다. 런처가 갑자기 꺼져도 윈도우가 풀어 준다
}

impl Drop for Stage {
    fn drop(&mut self) {
        // 방금 끈 설치 프로그램이 파일을 놓는 데 잠깐 걸릴 수 있다. 그래도 남으면 다음 설치 때 치운다
        for _ in 0..5 {
            if std::fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Stage {
    // 다른 설치가 쓰는 중이면 끝나기를 기다렸다가, 남은 임시 폴더를 치우고 새로 만든다.
    pub async fn open(meta: &Path, cancel: &CancellationToken) -> Result<Arc<Stage>, String> {
        Self::open_within(meta, cancel, LOCK_WAIT).await
    }

    async fn open_within(meta: &Path, cancel: &CancellationToken, wait: Duration) -> Result<Arc<Stage>, String> {
        let make_error = |e: std::io::Error| format!("설치용 임시 폴더를 만들지 못했어요. ({e})");
        if !stays_inside(meta, ".mylauncher/stage/x") {
            return Err(OUTSIDE.into());
        }
        let own = meta.join(".mylauncher");
        std::fs::create_dir_all(own.join("stage")).map_err(make_error)?;
        let started = Instant::now();
        let lock = loop {
            // share_mode(0): 잡고 있는 동안 다른 쪽은 (다른 프로그램이라도) 열지 못한다
            match OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(own.join("stage.lock")) {
                Ok(f) => break f,
                Err(e) if !in_use(&e) => return Err(make_error(e)),
                Err(_) if started.elapsed() >= wait => return Err("다른 모드 로더 설치가 아직 끝나지 않았어요. 잠시 뒤 다시 해 주세요.".into()),
                Err(_) => tokio::select! {
                    _ = cancel.cancelled() => return Err(crate::game::control::CANCELLED.into()),
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                },
            }
        };
        blocking(move || {
            static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let all = own.join("stage");
            // 잠금을 잡았으니 여기 있는 것은 모두 도중에 꺼진 설치가 남긴 것이다. 아직 못 지우는 것은 다음에 치운다 (링크면 링크만 지워진다)
            for old in std::fs::read_dir(&all).into_iter().flatten().flatten() {
                let _ = std::fs::remove_dir_all(old.path());
            }
            let root = all.join(format!("{}-{}", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir(&root).map_err(make_error)?;
            Ok(Arc::new(Stage { root, _lock: lock }))
        })
        .await?
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

// 설치 프로그램에 필요한 것만 복사한다: 마인크래프트 본체 json·jar, 지문이 맞는 라이브러리, 빈 런처 프로필(공식 런처 폴더인지 이 파일로 확인한다).
// 링크로 잇지 않는다: 설치 프로그램이 제자리에 쓰면 meta의 원본까지 바뀐다. 없는 파일은 설치 프로그램이 받는다.
pub async fn fill(stage: &Arc<Stage>, meta: &Path, mc: &str, libs: Vec<Lib>, stop: &CancellationToken) -> Result<(), String> {
    let (stage, meta, stop) = (stage.clone(), meta.to_path_buf(), stop.clone());
    let mut files: Vec<(String, Option<String>)> = ["json", "jar"].iter().map(|ext| (format!("versions/{mc}/{mc}.{ext}"), None)).collect();
    files.extend(libs.into_iter().map(|l| (format!("libraries/{}", l.rel), Some(l.sha1))));
    blocking(move || {
        files.retain(|(rel, _)| meta.join(rel).is_file());
        let bytes: u64 = files.iter().filter_map(|(rel, _)| std::fs::metadata(meta.join(rel)).ok()).map(|m| m.len()).sum();
        system::ensure_free_space(&stage.root, bytes + STAGE_ROOM)?;
        let copied = system::par_map(&files, |(rel, sha1)| {
            if stop.is_cancelled() {
                return Err(crate::game::control::CANCELLED.to_string());
            }
            let to = stage.root.join(rel);
            let copy = || -> std::io::Result<()> {
                std::fs::create_dir_all(to.parent().unwrap_or(&stage.root))?;
                std::fs::copy(meta.join(rel), &to)?;
                if sha1.as_ref().is_some_and(|want| !download::sha1_file(&to).is_some_and(|got| got.eq_ignore_ascii_case(want))) {
                    std::fs::remove_file(&to)?; // 깨진 라이브러리는 넣지 않는다
                }
                Ok(())
            };
            copy().map_err(|e| format!("설치용 임시 폴더에 파일을 복사하지 못했어요. ({e})"))
        });
        copied.into_iter().collect::<Result<(), String>>()?;
        std::fs::write(stage.root.join("launcher_profiles.json"), br#"{"profiles":{}}"#).map_err(|e| e.to_string())
    })
    .await?
}

// ---- meta로 옮기기 ----

const OUTSIDE: &str = "게임 폴더 안에 다른 곳으로 이어진 링크가 있어서 모드 로더를 설치하지 않았어요. 링크를 없앤 뒤 다시 해 주세요.";

#[derive(Debug, Default, PartialEq)]
pub struct Moved {
    pub added: usize,
    pub replaced: usize,
    pub kept: usize, // 이미 같은 내용이라 건드리지 않은 것
}

// 설치가 성공한 뒤에만 부른다. 시작하면 끝까지 하고, 도중에 실패하면 바꾼 것을 되돌린다.
pub async fn publish(stage: &Arc<Stage>, meta: &Path, vid: &str, stop: &CancellationToken) -> Result<Moved, String> {
    let (stage, meta, vid, stop) = (stage.clone(), meta.to_path_buf(), vid.to_string(), stop.clone());
    blocking(move || if stop.is_cancelled() { Err(crate::game::control::CANCELLED.into()) } else { move_into(&stage.root, &meta, &vid) }).await?
}

fn move_into(from: &Path, meta: &Path, vid: &str) -> Result<Moved, String> {
    // 버전 json이 있으면 설치된 것으로 보므로(is_installed) 이 파일은 맨 마지막에 옮긴다
    let last = format!("versions/{vid}/{vid}.json");
    jsonfile::read_json::<Value>(&from.join(&last)).map_err(|e| format!("설치된 버전 정보를 읽지 못했어요. ({e})"))?;
    let mut rels = vec![];
    list_files(from, "libraries", &mut rels)?;
    list_files(from, &format!("versions/{vid}"), &mut rels)?;
    rels.retain(|r| *r != last);
    rels.push(last);
    if !rels.iter().all(|r| stays_inside(meta, r)) {
        return Err(OUTSIDE.into());
    }
    // 있던 파일과 비교해서 같은 것은 뺀다. 같은 마인크래프트 버전의 다른 Forge와 켜져 있는 게임이 쓰는 파일은 대부분 여기서 빠진다
    let old = system::par_map(&rels, |r| {
        let to = meta.join(r);
        if std::fs::symlink_metadata(&to).is_err() {
            Old::None
        } else if same_file(&from.join(r), &to) {
            Old::Same
        } else {
            Old::Differs
        }
    });
    let todo: Vec<(&String, bool)> = rels.iter().zip(&old).filter(|(_, o)| **o != Old::Same).map(|(r, o)| (r, *o == Old::Differs)).collect();
    let replaced: Vec<&String> = todo.iter().filter(|t| t.1).map(|t| t.0).collect();
    // 바꿀 파일을 누가 쓰고 있으면 하나도 바꾸기 전에 멈춘다. 그다음 되돌릴 사본을 만든다
    if let Some(busy) = replaced.iter().find(|r| !can_replace(&meta.join(r))) {
        return Err(busy_error(busy));
    }
    let backup = |r: &str| from.join("old").join(r);
    for r in &replaced {
        let to = backup(r);
        std::fs::create_dir_all(to.parent().unwrap_or(from)).and_then(|_| std::fs::copy(meta.join(r), &to)).map_err(|e| format!("바꿀 파일의 사본을 만들지 못했어요. ({e})"))?;
    }
    for (i, (r, _)) in todo.iter().enumerate() {
        let to = meta.join(r);
        let moved = std::fs::create_dir_all(to.parent().unwrap_or(meta)).and_then(|_| jsonfile::rename_retry(&from.join(r), &to));
        if let Err(e) = moved {
            // 새로 더한 파일은 온전한 것이라 둔다. 있던 파일만 원래 내용으로 되돌린다
            let failed = todo[..i].iter().filter(|t| t.1).filter(|(r, _)| jsonfile::rename_retry(&backup(r), &meta.join(r)).is_err()).count();
            let why = if in_use(&e) { busy_error(r) } else { format!("설치한 파일을 게임 폴더로 옮기지 못했어요. ({e})") };
            return Err(if failed == 0 { why } else { format!("{why} 파일 {failed}개는 되돌리지 못했어요. 게임 파일 검사를 해 주세요.") });
        }
    }
    Ok(Moved { added: todo.len() - replaced.len(), replaced: replaced.len(), kept: rels.len() - todo.len() })
}

#[derive(PartialEq)]
enum Old {
    None,
    Same,
    Differs,
}

fn busy_error(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    format!("켜져 있는 게임이나 다른 프로그램이 모드 로더 파일을 쓰고 있어서 설치하지 못했어요. 원래 파일은 그대로 뒀어요. 게임을 끄고 다시 해 주세요. ({name})")
}

// 다른 프로그램이 잡고 있을 때의 윈도우 오류 (접근 거부·공유 위반·잠금 위반·매핑된 파일)
fn in_use(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1224))
}

// 지우기 권한(DELETE)으로 열리면 이름 바꾸기로 바꿀 수 있다. 자바가 연 jar는 여기서 걸린다. 백신이 잠깐 잡은 것일 수 있어 몇 번 본다.
fn can_replace(path: &Path) -> bool {
    (0..5).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        !OpenOptions::new().access_mode(0x0001_0000).share_mode(7).open(path).is_err_and(|e| in_use(&e))
    })
}

fn same_file(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| std::fs::symlink_metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len());
    size(a).is_some() && size(a) == size(b) && download::sha1_file(a).is_some_and(|x| Some(x) == download::sha1_file(b))
}

// 설치 결과 파일 목록 (from 기준, 폴더 구분은 /). 링크나 이상한 이름이 있으면 오류.
fn list_files(from: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), String> {
    let dir = from.join(rel);
    if std::fs::symlink_metadata(&dir).is_err() {
        return Ok(());
    }
    for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let kind = e.file_type().map_err(|e| e.to_string())?;
        let path = format!("{rel}/{}", e.file_name().to_string_lossy());
        if kind.is_symlink() || !relpath::is_safe_rel(&path) {
            return Err(super::install::bad_path_error(&path));
        }
        if kind.is_dir() {
            list_files(from, &path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

// base/rel을 쓸 때 중간에 있는 링크(정션 포함) 때문에 base 밖에 쓰게 되지 않는지. 아직 없는 폴더는 있는 데까지만 본다.
fn stays_inside(base: &Path, rel: &str) -> bool {
    let Ok(root) = base.canonicalize() else { return false };
    let path = base.join(rel);
    let there = path.ancestors().skip(1).find(|p| std::fs::symlink_metadata(p).is_ok());
    there.and_then(|p| p.canonicalize().ok()).is_some_and(|p| p.starts_with(root))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VID: &str = "1.20.1-forge-47.4.0";
    const JSON: &str = "versions/1.20.1-forge-47.4.0/1.20.1-forge-47.4.0.json";
    const SRG: &str = "libraries/net/minecraft/client/1/client-1-srg.jar";
    const LIB: &str = "libraries/a/b/1/b-1.jar";
    const SHA_X: &str = "11f6ad8ec52a2984abaafd7c3b516503785c2072"; // "x"의 sha1

    struct Tmp(PathBuf);

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Tmp {
        fn new(name: &str) -> Tmp {
            let d = std::env::temp_dir().join(format!("ml-stage-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("meta")).unwrap();
            Tmp(d)
        }
        fn meta(&self) -> PathBuf {
            self.0.join("meta")
        }
        fn stages(&self) -> usize {
            std::fs::read_dir(self.meta().join(".mylauncher").join("stage")).unwrap().count()
        }
    }

    fn put(base: &Path, rel: &str, text: &str) {
        let p = base.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn get(base: &Path, rel: &str) -> String {
        std::fs::read_to_string(base.join(rel)).unwrap()
    }

    fn go() -> CancellationToken {
        CancellationToken::new()
    }

    async fn open(t: &Tmp) -> Arc<Stage> {
        Stage::open(&t.meta(), &go()).await.unwrap()
    }

    // 자바처럼 지우기를 허락하지 않고 연다 (읽기·쓰기만 같이 쓰기)
    fn hold(p: PathBuf) -> File {
        OpenOptions::new().read(true).share_mode(3).open(p).unwrap()
    }

    fn junction(link: &Path, to: &Path) {
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\"); // mklink는 / 를 옵션으로 읽는다
        let done = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(win(link)).arg(win(to)).output().unwrap();
        assert!(done.status.success());
    }

    #[test]
    fn picks_only_safe_libraries() {
        let lib = |path: &str, url: &str, sha1: Value| json!({ "name": "a:b:1", "downloads": { "artifact": { "path": path, "url": url, "sha1": sha1, "size": 5 } } });
        let ok = "https://maven.minecraftforge.net/a.jar";
        let profile = json!({ "libraries": [
            lib("a/ok.jar", ok, json!(SHA_X)),
            lib("../evil.jar", ok, json!(SHA_X)),
            lib("C:/evil.jar", ok, json!(SHA_X)),
            lib("a\\evil.jar", ok, json!(SHA_X)),
            lib("a/http.jar", "http://maven.minecraftforge.net/a.jar", json!(SHA_X)),
            lib("a/host.jar", "https://evil.example/a.jar", json!(SHA_X)),
            lib("a/empty.jar", "", json!(SHA_X)),
            lib("a/nosha.jar", ok, Value::Null),
            lib("a/badsha.jar", ok, json!("xyz")),
            { "name": "old:style:1", "url": "https://maven.minecraftforge.net/" }
        ]});
        let version = json!({ "libraries": [lib("A/OK.jar", ok, json!(SHA_X)), lib("b/two.jar", "https://libraries.minecraft.net/b.jar", json!(SHA_X))] });
        let libs = libs_to_fetch(&profile, &version);
        assert_eq!(libs.iter().map(|l| l.rel.as_str()).collect::<Vec<_>>(), ["a/ok.jar", "b/two.jar"]);
        assert_eq!((libs[0].url.as_str(), libs[0].size), (ok, Some(5)));
        assert!(libs_to_fetch(&Value::Null, &json!({ "libraries": [] })).is_empty());
    }

    // 이미 있고 지문이 맞으면 인터넷 없이 끝나고, 취소했으면 멈춘다
    #[tokio::test]
    async fn fetch_ahead_stops_only_on_cancel() {
        let t = Tmp::new("ahead");
        put(&t.meta(), "libraries/a/x.jar", "x");
        let libs = [Lib { rel: "a/x.jar".into(), url: "https://libraries.minecraft.net/x".into(), sha1: SHA_X.into(), size: Some(1) }];
        let stop = go();
        fetch_ahead(&t.meta(), &libs, "단계", "Forge", &stop, &|_| {}).await.unwrap();
        stop.cancel();
        assert_eq!(fetch_ahead(&t.meta(), &libs, "단계", "Forge", &stop, &|_| {}).await.unwrap_err(), crate::game::control::CANCELLED);
    }

    #[tokio::test]
    async fn fills_with_real_copies() {
        let t = Tmp::new("fill");
        let meta = t.meta();
        for (rel, text) in [("versions/1/1.json", "{}"), ("versions/1/1.jar", "jar"), ("versions/2/2.jar", "other"), ("libraries/a/ok.jar", "x"), ("libraries/a/broken.jar", "y"), (SRG, "srg")] {
            put(&meta, rel, text);
        }
        let lib = |rel: &str| Lib { rel: rel.into(), url: String::new(), sha1: SHA_X.into(), size: None };
        let s = open(&t).await;
        fill(&s, &meta, "1", vec![lib("a/ok.jar"), lib("a/broken.jar"), lib("a/missing.jar")], &go()).await.unwrap();
        let mut got = vec![];
        list_files(s.root(), "libraries", &mut got).unwrap();
        list_files(s.root(), "versions", &mut got).unwrap();
        got.sort();
        assert_eq!(got, ["libraries/a/ok.jar", "versions/1/1.jar", "versions/1/1.json"]);
        assert!(s.root().join("launcher_profiles.json").is_file());
        // 링크가 아니라 사본이다: 임시 폴더 쪽을 제자리에서 바꿔도 meta는 그대로
        put(s.root(), "libraries/a/ok.jar", "changed");
        assert_eq!(get(&meta, "libraries/a/ok.jar"), "x");
        let stop = go();
        stop.cancel();
        assert_eq!(fill(&s, &meta, "1", vec![], &stop).await.unwrap_err(), crate::game::control::CANCELLED);
    }

    #[tokio::test]
    async fn keeps_same_files_and_replaces_different_ones() {
        let t = Tmp::new("publish");
        let meta = t.meta();
        put(&meta, SRG, "srg");
        put(&meta, LIB, "old");
        put(&meta, "libraries/other/1.jar", "other");
        let s = open(&t).await;
        for (rel, text) in [(SRG, "srg"), (LIB, "new"), ("libraries/n/1.jar", "n"), (JSON, "{}"), ("versions/1.20.1/1.20.1.jar", "mc"), ("launcher_profiles.json", "{}")] {
            put(s.root(), rel, text);
        }
        // 같은 파일은 게임이 쓰고 있어도 상관없다
        let game = hold(meta.join(SRG));
        let moved = publish(&s, &meta, VID, &go()).await.unwrap();
        assert_eq!(moved, Moved { added: 2, replaced: 1, kept: 1 });
        assert!(s.root().join(SRG).is_file(), "같은 파일은 옮기지 않는다");
        assert_eq!((get(&meta, LIB), get(&meta, "libraries/n/1.jar"), get(&meta, JSON), get(&meta, "libraries/other/1.jar")), ("new".into(), "n".into(), "{}".into(), "other".into()));
        // 로더의 버전 폴더와 라이브러리만 옮긴다
        assert!(!meta.join("versions/1.20.1").exists() && !meta.join("launcher_profiles.json").exists());
        drop((game, s));
        assert_eq!(t.stages(), 0);
    }

    #[tokio::test]
    async fn busy_file_stops_before_any_change() {
        let t = Tmp::new("busy");
        let meta = t.meta();
        put(&meta, SRG, "old srg");
        put(&meta, LIB, "old");
        let s = open(&t).await;
        for (rel, text) in [(SRG, "new srg"), (LIB, "new"), ("libraries/n/1.jar", "n"), (JSON, "{}")] {
            put(s.root(), rel, text);
        }
        let game = hold(meta.join(SRG));
        let e = publish(&s, &meta, VID, &go()).await.unwrap_err();
        assert!(e.contains("게임을 끄고 다시") && e.contains("client-1-srg.jar"), "{e}");
        assert_eq!((get(&meta, SRG), get(&meta, LIB)), ("old srg".into(), "old".into()));
        assert!(!meta.join("libraries/n/1.jar").exists() && !meta.join(JSON).exists());
        drop(game);
        assert_eq!(publish(&s, &meta, VID, &go()).await.unwrap().replaced, 2);
    }

    // 옮기는 도중에 실패하면 이미 바꾼 파일을 되돌리고, 버전 json은 (맨 마지막이라) 옮기지 않은 상태다
    #[tokio::test]
    async fn failure_in_the_middle_rolls_back() {
        let t = Tmp::new("rollback");
        let meta = t.meta();
        put(&meta, LIB, "old");
        put(&meta, "libraries/z", "폴더 자리에 있는 파일"); // libraries/z/1.jar를 만들 수 없게 한다
        put(&meta, JSON, r#"{"old":1}"#);
        let s = open(&t).await;
        for (rel, text) in [(LIB, "new"), ("libraries/z/1.jar", "z"), (JSON, "{}")] {
            put(s.root(), rel, text);
        }
        assert!(publish(&s, &meta, VID, &go()).await.is_err());
        assert_eq!((get(&meta, LIB), get(&meta, JSON)), ("old".into(), r#"{"old":1}"#.into()));
        assert!(!s.root().join(LIB).exists(), "이 시험은 LIB를 한 번 바꾼 뒤에 실패해야 한다");
    }

    #[tokio::test]
    async fn unfinished_or_cancelled_result_is_not_moved() {
        let t = Tmp::new("unfinished");
        let meta = t.meta();
        let s = open(&t).await;
        put(s.root(), LIB, "new");
        assert!(publish(&s, &meta, VID, &go()).await.is_err()); // 버전 json이 없다
        put(s.root(), JSON, "{");
        assert!(publish(&s, &meta, VID, &go()).await.is_err()); // 반쪽
        put(s.root(), JSON, "{}");
        let stop = go();
        stop.cancel();
        assert_eq!(publish(&s, &meta, VID, &stop).await.unwrap_err(), crate::game::control::CANCELLED);
        assert!(!meta.join("libraries").exists() && !meta.join("versions").exists());
    }

    // 정션으로 임시 폴더나 meta 밖을 가리키면 하나도 옮기지 않는다
    #[tokio::test]
    async fn links_are_refused() {
        let t = Tmp::new("links");
        let (meta, out) = (t.meta(), t.0.join("outside"));
        put(&out, "1.jar", "outside");
        {
            let s = open(&t).await;
            put(s.root(), LIB, "new");
            put(s.root(), JSON, "{}");
            junction(&s.root().join("libraries/link"), &out);
            assert!(publish(&s, &meta, VID, &go()).await.is_err());
            assert!(!meta.join(LIB).exists());
        }
        assert_eq!(get(&out, "1.jar"), "outside"); // 임시 폴더를 지울 때 링크 너머는 지우지 않는다
        let s = open(&t).await;
        put(s.root(), LIB, "new");
        put(s.root(), JSON, "{}");
        junction(&meta.join("libraries"), &out);
        assert_eq!(publish(&s, &meta, VID, &go()).await.unwrap_err(), OUTSIDE);
        assert!(!out.join("a").exists() && !stays_inside(&meta, LIB) && stays_inside(&meta, JSON));
        std::fs::remove_dir(meta.join("libraries")).unwrap();
    }

    #[tokio::test]
    async fn clears_leftovers_but_not_a_running_install() {
        let t = Tmp::new("left");
        put(&t.meta(), ".mylauncher/stage/123-0/libraries/half.jar", "half"); // 갑자기 꺼진 런처가 남긴 것
        let first = open(&t).await;
        assert_eq!(t.stages(), 1);
        put(first.root(), LIB, "mine");
        // 첫 번째가 도는 동안 두 번째는 폴더를 건드리지 못하고 기다린다
        assert!(Stage::open_within(&t.meta(), &go(), Duration::ZERO).await.is_err_and(|e| e.contains("아직 끝나지 않았어요")));
        let stop = go();
        stop.cancel();
        assert!(Stage::open(&t.meta(), &stop).await.is_err_and(|e| e == crate::game::control::CANCELLED));
        assert_eq!(get(first.root(), LIB), "mine");
        let old = first.root().to_path_buf();
        let (second, ()) = tokio::join!(open(&t), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            drop(first);
        });
        assert!(!old.exists() && second.root().is_dir() && t.stages() == 1);
    }
}
