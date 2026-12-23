// 모드팩 업데이트를 앱과 같은 코드(run_with)로 돌려 보는 시험. 모드팩은 시험이 만든 zip, 게임 설치는 가짜라서 인터넷이 필요 없다.
// 데이터 폴더는 시험용 임시 폴더다 (core/paths.rs). 만든 인스턴스는 끝나면 지운다.
use super::run::{run_with, InstallGame};
use super::*;
use crate::game::instance::Instance;
use std::io::Write;
use std::sync::Mutex;
use std::time::Duration;

const OLD_ID: &str = "1.20.1-forge-47.2.0";
const NEW_ID: &str = "1.20.1-forge-47.4.0";
const MINE: &str = "mods/mine.jar"; // 사용자가 직접 넣은 모드

// 진짜 휴지통 대신 인스턴스의 trashed 폴더로 옮긴다 (file은 <인스턴스>/mods/이름)
fn fake_trash(file: &Path) -> Result<(), String> {
    let to = file.parent().unwrap().parent().unwrap().join("trashed");
    std::fs::create_dir_all(&to).unwrap();
    std::fs::rename(file, to.join(file.file_name().unwrap())).map_err(|e| e.to_string())
}

fn write_zip(path: &Path, files: &[(&str, Vec<u8>)]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (rel, body) in files {
        z.start_file(*rel, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(body).unwrap();
    }
    z.finish().unwrap();
}

struct Pack {
    id: String,
    zip: PathBuf,
    lines: Mutex<Vec<String>>,
}

impl Drop for Pack {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.dir());
        let _ = std::fs::remove_file(&self.zip);
    }
}

impl Pack {
    // 옛 버전(Forge 47.2.0)이 깔린 인스턴스와, new_loader를 쓰는 새 버전 zip
    fn new(name: &str, new_loader: &str) -> Pack {
        let mut inst = instance::create(&format!("run-{name}"), "1.20.1", "forge", "47.2.0", None, None).unwrap();
        instance::update(&mut inst, |i| i.version_id = Some(OLD_ID.into())).unwrap();
        let zip = std::env::temp_dir().join(format!("mlw-run-{name}-{}.mrpack", std::process::id()));
        let p = Pack { id: inst.id, zip, lines: Default::default() };
        for (rel, text) in [("mods/a-1.jar", "old-a"), (MINE, "mine"), ("config/a.toml", "x=1")] {
            let f = p.dir().join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        jsonfile::write_json(&p.dir().join(TRACK_FILE), &json!({ "files": ["mods/a-1.jar"], "checker": [] }), false).unwrap();
        let index = json!({ "formatVersion": 1, "game": "minecraft", "name": "새 버전", "files": [], "dependencies": { "minecraft": "1.20.1", "forge": new_loader } }).to_string();
        let files = [("modrinth.index.json", index.as_str()), ("overrides/mods/a-2.jar", "new-a"), ("overrides/config/a.toml", "x=22"), ("overrides/config/z.toml", "z")];
        write_zip(&p.zip, &files.map(|(rel, text)| (rel, text.as_bytes().to_vec())));
        p
    }
    fn dir(&self) -> PathBuf {
        instance::dir_of(&self.id)
    }
    fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.dir().join(rel)).ok()
    }
    fn info(&self) -> Vec<u8> {
        std::fs::read(self.dir().join("instance.json")).unwrap()
    }
    fn saved(&self) -> Instance {
        instance::read(&self.id).unwrap()
    }
    // broken: 업데이트 전 기록을 남긴 뒤 config/z.toml 자리에 폴더를 만들어, 설정 파일 풀기(모드 쪽)가 실패하게 한다
    async fn update(&self, control: &Arc<RunControl>, broken: bool, game: &InstallGame) -> Result<Value, String> {
        let req = Request { source: Source::File(self.zip.clone()), title: None, icon: None, target: Some(self.id.clone()) };
        let log = |t: &str| self.lines.lock().unwrap().push(t.to_string());
        let announce = |_: &str, _: &str| {
            if broken {
                std::fs::create_dir_all(self.dir().join("config/z.toml")).unwrap();
            }
        };
        run_with(req, control, &log, &announce, game, fake_trash).await
    }
    fn line(&self, part: &str) -> Option<usize> {
        self.lines.lock().unwrap().iter().position(|l| l.contains(part))
    }
    // 업데이트 전과 똑같은지: instance.json은 한 글자도 안 바뀌고, 모드·설정·모드팩 파일 목록도 그대로
    fn assert_untouched(&self, before: &[u8]) {
        assert_eq!(self.info(), before, "instance.json이 바뀌었어요");
        assert_eq!(self.saved().version_id.as_deref(), Some(OLD_ID));
        assert_eq!((self.text("mods/a-1.jar").as_deref(), self.text(MINE).as_deref(), self.text("config/a.toml").as_deref()), (Some("old-a"), Some("mine"), Some("x=1")));
        assert!(!self.dir().join("mods/a-2.jar").exists());
        assert_eq!(jsonfile::read_json_value(&self.dir().join(TRACK_FILE)).unwrap(), json!({ "files": ["mods/a-1.jar"], "checker": [] }));
    }
    fn assert_new_mods(&self) {
        assert_eq!((self.text("mods/a-2.jar").as_deref(), self.text(MINE).as_deref(), self.text("config/a.toml").as_deref()), (Some("new-a"), Some("mine"), Some("x=22")));
        assert!(!self.dir().join("mods/a-1.jar").exists());
    }
}

// 모드가 실패하면 게임 설치가 뒷정리까지 끝낸 다음에 되돌리고, 업데이트 전과 똑같다
#[tokio::test]
async fn mods_failure_waits_for_game_then_rolls_back() {
    let (p, control) = (Pack::new("modsfail", "47.4.0"), Arc::new(RunControl::default()));
    let before = p.info();
    let e = p
        .update(&control, true, &|_, c, log| {
            Box::pin(async move {
                c.token().cancelled().await;
                tokio::time::sleep(Duration::from_millis(100)).await; // 설치 프로그램 끄기·임시 폴더 지우기
                log("가짜 게임 설치 정리 끝");
                Err(control::CANCELLED.into())
            })
        })
        .await
        .unwrap_err();
    assert!(e.contains("되돌려 놓았어요") && !e.contains(control::CANCELLED), "{e}");
    assert!(!control.cancelled(), "사용자가 취소한 것으로 보이면 안 돼요");
    assert!(p.line("정리 끝").unwrap() < p.line("되돌리는 중").unwrap());
    p.assert_untouched(&before);
}

// 게임이 먼저 다 깔린 뒤에 모드가 실패해도 새 version_id가 옛 정보에 섞이지 않는다
#[tokio::test]
async fn mods_failure_after_game_is_done() {
    let (p, control) = (Pack::new("gamefirst", "47.4.0"), Arc::new(RunControl::default()));
    let before = p.info();
    let e = p.update(&control, true, &|_, _, _| Box::pin(async { Ok(NEW_ID.to_string()) })).await.unwrap_err();
    assert!(e.contains("되돌려 놓았어요"), "{e}");
    assert!(p.line("시간: 게임·모드 로더 받기").is_some());
    p.assert_untouched(&before);
}

// 기록할 때 잠겨 있어 담지 못한 설정 파일은 되돌릴 수 없다: 되돌렸다고만 하지 않고 그 파일을 알린다
#[cfg(windows)]
#[tokio::test]
async fn rollback_names_files_it_could_not_restore() {
    use std::os::windows::fs::OpenOptionsExt;
    let (p, control) = (Pack::new("locked", "47.4.0"), Arc::new(RunControl::default()));
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(p.dir().join("config/a.toml")).unwrap();
    let held = Mutex::new(Some(held)); // 기록이 끝나면(announce) 놓는다
    let req = Request { source: Source::File(p.zip.clone()), title: None, icon: None, target: Some(p.id.clone()) };
    let announce = |_: &str, _: &str| {
        held.lock().unwrap().take();
        std::fs::create_dir_all(p.dir().join("config/z.toml")).unwrap(); // 설정 파일 풀기가 실패하게
    };
    let e = run_with(req, &control, &|_| {}, &announce, &|_, _, _| Box::pin(async { Ok(NEW_ID.to_string()) }), fake_trash).await.unwrap_err();
    assert!(e.contains("(업데이트 전 상태로 되돌려 놓았어요.)"), "{e}");
    assert!(e.contains(KEPT_NOTE) && e.contains("config/a.toml"), "{e}");
    assert_eq!(p.text("mods/a-1.jar").as_deref(), Some("old-a")); // 담아 둔 것은 돌아온다
}

#[test]
fn kept_note_lists_three_names() {
    let v = |n: usize| (1..=n).map(|i| format!("config/{i}.toml")).collect::<Vec<_>>();
    assert_eq!(kept_note(&[]), "");
    assert!(kept_note(&v(1)).contains(": config/1.toml. "));
    let many = kept_note(&v(5));
    assert!(many.contains("config/3.toml 외 2개") && !many.contains("config/4.toml"), "{many}");
}

// 받는 중에 취소: 둘 다 멈추고 업데이트 전으로
#[tokio::test]
async fn cancel_rolls_back() {
    let (p, control) = (Pack::new("cancel", "47.4.0"), Arc::new(RunControl::default()));
    let before = p.info();
    let user = control.clone();
    let e = p
        .update(&control, false, &move |_, c, log| {
            user.cancel(); // 사용자가 X를 누름
            Box::pin(async move {
                c.token().cancelled().await;
                log("가짜 게임 설치 정리 끝");
                Err(control::CANCELLED.into())
            })
        })
        .await
        .unwrap_err();
    assert!(e.contains("되돌려 놓았어요"), "{e}");
    assert!(control.cancelled());
    assert!(p.line("정리 끝").unwrap() < p.line("되돌리는 중").unwrap());
    p.assert_untouched(&before);
}

// 게임만 실패하면 모드는 끝까지 바뀌고, version_id는 비어서 다음 실행 때 다시 설치한다
#[tokio::test]
async fn game_failure_keeps_the_new_pack() {
    let (p, control) = (Pack::new("gamefail", "47.4.0"), Arc::new(RunControl::default()));
    let r = p.update(&control, false, &|_, _, _| Box::pin(async { Err("인터넷 끊김".to_string()) })).await.unwrap();
    let note = r["gameNote"].as_str().unwrap();
    assert!(note.contains("모드팩은 업데이트했어요") && note.contains("인터넷 끊김"), "{note}");
    p.assert_new_mods();
    let i = p.saved();
    assert_eq!((i.loader_version.as_str(), i.version_id), ("47.4.0", None));
}

// 게임을 받는 동안에도 모드가 끝나면 새 정보가 이미 적혀 있다 (여기서 런처가 꺼지거나 취소해도 새 모드 + 옛 로더가 되지 않는다). 끝나면 version_id까지 적는다.
#[tokio::test]
async fn pack_is_saved_before_the_game_is_done() {
    for cancel in [false, true] {
        let (p, control) = (Pack::new(if cancel { "gamecancel" } else { "saved" }, "47.4.0"), Arc::new(RunControl::default()));
        let (id, user) = (p.id.clone(), control.clone());
        let r = p
            .update(&control, false, &move |inst, c, _| {
                assert_eq!((inst.loader_version.as_str(), &inst.version_id), ("47.4.0", &None)); // 새 로더를 적은 사본
                let (id, user) = (id.clone(), user.clone());
                Box::pin(async move {
                    for _ in 0..500 {
                        let i = instance::read(&id).unwrap();
                        if i.loader_version == "47.4.0" {
                            assert_eq!(i.version_id, None);
                            if cancel {
                                user.cancel(); // 모드는 다 받고 게임만 남았을 때 X를 누름
                            }
                            c.check()?;
                            return Ok(NEW_ID.to_string());
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                    Err("모드가 끝났는데 저장되지 않았어요".into())
                })
            })
            .await
            .unwrap();
        p.assert_new_mods();
        assert_eq!(p.saved().loader_version, "47.4.0");
        if cancel {
            assert!(r["gameNote"].as_str().unwrap().contains("게임 파일 받기는 취소했어요"), "{r}");
            assert_eq!(p.saved().version_id, None);
        } else {
            assert_eq!(r["gameNote"], Value::Null);
            assert_eq!(p.saved().version_id.as_deref(), Some(NEW_ID));
        }
    }
}

// 로더가 그대로인 업데이트: 전처럼 모드를 다 바꾼 뒤에 게임을 확인하고, version_id는 그대로
#[tokio::test]
async fn same_loader_runs_in_order() {
    let (p, control) = (Pack::new("same", "47.2.0"), Arc::new(RunControl::default()));
    let id = p.id.clone();
    p.update(&control, false, &move |inst, _, _| {
        assert!(instance::dir_of(&id).join("mods/a-2.jar").exists() && instance::read(&id).unwrap().source.is_some());
        let v = inst.version_id.clone().unwrap();
        Box::pin(async move { Ok(v) })
    })
    .await
    .unwrap();
    p.assert_new_mods();
    assert_eq!(p.saved().version_id.as_deref(), Some(OLD_ID));
    assert!(p.line(together::COMBINED_STAGE).is_none());
    // 모드가 실패하면 게임은 시작도 하지 않는다
    let p = Pack::new("samefail", "47.2.0");
    let before = p.info();
    p.update(&control, true, &|_, _, _| panic!("게임을 시작하면 안 돼요")).await.unwrap_err();
    p.assert_untouched(&before);
}

// 업데이트에서도 진행률은 한 줄이고, 뒤로 가거나 사라지지 않는다
#[tokio::test]
async fn update_progress_never_goes_back() {
    let (p, control) = (Pack::new("progress", "47.4.0"), Arc::new(RunControl::default()));
    p.update(&control, false, &|_, _, log| {
        Box::pin(async move {
            for (stage, percents) in [("Java 받는 중", [0, 50, 100]), ("게임 파일 받는 중", [0, 40, 100]), ("모드 로더 설치 중", [0, 60, 100])] {
                log(&format!("단계: {stage}"));
                for p in percents {
                    log(&format!("{stage}... {p}% · 3.4MB/s"));
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            Ok(NEW_ID.into())
        })
    })
    .await
    .unwrap();
    let lines = p.lines.lock().unwrap();
    let start = lines.iter().position(|l| *l == format!("단계: {}", together::COMBINED_STAGE)).unwrap();
    let mut percents = vec![];
    for l in &lines[start + 1..] {
        match together::parse_percent(l) {
            Some((stage, n)) if !l.starts_with(' ') => {
                assert_eq!(stage, together::COMBINED_STAGE);
                percents.push(n);
            }
            // 화면이 퍼센트를 지우는 줄 (start의 log와 같은 규칙)
            _ => assert!(l.starts_with(' ') || !(l.starts_with("단계: ") || l.ends_with("...")), "{l}"),
        }
    }
    assert!(percents.len() >= 9 && percents.is_sorted(), "{percents:?}");
}

// ---- 압축 파일의 overrides/mods로 넣는 모드 ----

// 모드 정보(mods.toml)가 든 jar. nested: jar 안 jar로 든 모드의 id
fn jar(ids: &[&str], nested: Option<&str>) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let opt = zip::write::SimpleFileOptions::default();
    if !ids.is_empty() {
        z.start_file("META-INF/mods.toml", opt).unwrap();
        z.write_all(ids.iter().map(|i| format!("[[mods]]\nmodId=\"{i}\"\nversion=\"1\"\n")).collect::<String>().as_bytes()).unwrap();
    }
    if let Some(n) = nested {
        z.start_file("META-INF/jarjar/inner.jar", opt).unwrap();
        z.write_all(&jar(&[n], None)).unwrap();
    }
    z.finish().unwrap().into_inner()
}

impl Pack {
    fn put(&self, rel: &str, body: &[u8]) {
        std::fs::write(self.dir().join(rel), body).unwrap();
    }
    // 새 버전 zip의 모드를 바꾼다 (경로는 zip 안 경로 그대로)
    fn repack(&self, loader: &str, mods: &[(&str, Vec<u8>)]) {
        let index = json!({ "formatVersion": 1, "game": "minecraft", "name": "새 버전", "files": [], "dependencies": { "minecraft": "1.20.1", "forge": loader } }).to_string();
        let mut files = vec![("modrinth.index.json", index.into_bytes()), ("overrides/config/z.toml", b"z".to_vec())];
        files.extend(mods.iter().cloned());
        write_zip(&self.zip, &files);
    }
    fn set_track(&self, v: Value) {
        jsonfile::write_json(&self.dir().join(TRACK_FILE), &v, false).unwrap();
    }
    fn track(&self) -> Value {
        jsonfile::read_json_value(&self.dir().join(TRACK_FILE)).unwrap()
    }
    // 폴더에 든 파일 이름들 (이름순)
    fn names(&self, folder: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.dir().join(folder)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort_by_key(|n| n.to_lowercase());
        v
    }
    // 로더가 그대로인 업데이트 (게임은 이미 깔려 있다)
    async fn update_ok(&self) {
        self.update(&Arc::new(RunControl::default()), false, &|_, _, _| Box::pin(async { Ok(OLD_ID.to_string()) })).await.unwrap();
    }
}

// (a)(c) 새 형식 기록: 기록에 있던 옛 모드만 지우고, 사용자가 넣은 모드는 id가 같아도 건드리지 않는다
#[tokio::test]
async fn old_override_mods_are_removed_by_record() {
    let p = Pack::new("ovnew", "47.2.0");
    p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": ["mods/x-1.jar", "mods/same.jar", "mods/client-1.jar"] }));
    for f in ["mods/x-1.jar", "mods/x-mine.jar"] {
        p.put(f, &jar(&["xmod"], None));
    }
    p.put("mods/same.jar", b"same-old");
    p.put("mods/client-1.jar", b"client-old");
    p.repack("47.2.0", &[("overrides/mods/x-2.jar", jar(&["xmod"], None)), ("overrides/mods/same.jar", b"same-new".to_vec()), ("client-overrides/mods/client-2.jar", b"client-new".to_vec())]);
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["client-2.jar", "mine.jar", "same.jar", "x-2.jar", "x-mine.jar"]);
    assert_eq!(p.text("mods/same.jar").as_deref(), Some("same-new"));
    assert_eq!(p.track(), json!({ "files": [], "checker": [], "overrides": ["mods/client-2.jar", "mods/same.jar", "mods/x-2.jar"] }));
    assert!(p.names("trashed").is_empty(), "짐작으로 치우면 안 돼요");
    // 이번에 적은 기록으로 다음 업데이트도 옛 것을 지운다
    p.repack("47.2.0", &[("overrides/mods/x-3.jar", jar(&["xmod"], None))]);
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["mine.jar", "x-3.jar", "x-mine.jar"]);
}

// (b) 옛 형식 기록(overrides 칸 없음): 새로 푼 모드와 id가 같은 옛 파일만 휴지통으로
#[tokio::test]
async fn old_override_mods_are_found_by_id_once() {
    let p = Pack::new("ovold", "47.2.0");
    p.put("mods/x-1.jar", &jar(&["xmod"], None));
    p.put("mods/combo-1.jar", &jar(&["combo", "comboextra"], None));
    // 남아야 하는 것: 다른 모드, 못 읽는 jar, 모드가 더 든 jar, 안쪽 모드만 겹치는 jar, 꺼 둔 모드
    p.put("mods/other.jar", &jar(&["other"], None));
    p.put("mods/broken.jar", b"not a jar");
    p.put("mods/more.jar", &jar(&["xmod", "users"], None));
    p.put("mods/second.jar", &jar(&["users", "xmod"], None));
    p.put("mods/inner.jar", &jar(&["wrap"], Some("xmod")));
    p.put("mods/inneronly.jar", &jar(&[], Some("xmod")));
    p.put("mods/x-0.jar.disabled", &jar(&["xmod"], None));
    let new = [("overrides/mods/x-2.jar", jar(&["xmod"], Some("other"))), ("overrides/mods/combo-2.jar", jar(&["combo", "comboextra"], None)), ("overrides/mods/noid.jar", b"zzz".to_vec())];
    p.repack("47.2.0", &new);
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["broken.jar", "combo-2.jar", "inner.jar", "inneronly.jar", "mine.jar", "more.jar", "noid.jar", "other.jar", "second.jar", "x-0.jar.disabled", "x-2.jar"]);
    assert_eq!(p.names("trashed"), ["combo-1.jar", "x-1.jar"]);
    assert!(p.line("2개를 휴지통으로 옮겼어요: combo-1.jar, x-1.jar").is_some());
    assert_eq!(p.track()["overrides"], json!(["mods/combo-2.jar", "mods/noid.jar", "mods/x-2.jar"]));
    // 이제 새 형식이라, 나중에 사용자가 넣은 같은 모드는 건드리지 않는다
    p.put("mods/x-mine.jar", &jar(&["xmod"], None));
    p.update_ok().await;
    assert!(p.dir().join("mods/x-mine.jar").exists());
}

// (d) 버전을 고정한 모드: 지우지도, 새 버전을 풀지도 않고 기록에 남긴다. 고정을 풀면 다음 업데이트가 바꾼다
#[tokio::test]
async fn pinned_override_mod_stays() {
    for new_format in [true, false] {
        let p = Pack::new(if new_format { "ovpin" } else { "ovpinold" }, "47.2.0");
        if new_format {
            p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": ["mods/x-1.jar"] }));
        }
        p.put("mods/x-1.jar", &jar(&["xmod"], None));
        let pins = p.dir().join(".mylauncher-pins.json");
        jsonfile::write_json(&pins, &json!({ "pins": [{ "key": "id:xmod", "name": "X" }] }), false).unwrap();
        p.repack("47.2.0", &[("overrides/mods/x-2.jar", jar(&["xmod"], None)), ("overrides/mods/y-1.jar", jar(&["ymod"], None))]);
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["mine.jar", "x-1.jar", "y-1.jar"]);
        assert_eq!(p.track()["overrides"], json!(["mods/y-1.jar", "mods/x-1.jar"]));
        std::fs::remove_file(&pins).unwrap();
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["mine.jar", "x-2.jar", "y-1.jar"]);
        assert!(p.names("trashed").is_empty());
    }
}

// (e) 되돌리지도 못한 채 실패해도, 이번에 새로 푼 모드가 pending에 남아 다음 업데이트(다른 버전)가 치운다
#[tokio::test]
async fn failed_update_remembers_new_override_mods() {
    for new_format in [true, false] {
        let p = Pack::new(if new_format { "ovfail" } else { "ovfailold" }, "47.2.0");
        if new_format {
            p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": ["mods/x-1.jar"] }));
        }
        p.put("mods/x-1.jar", &jar(&["xmod"], None));
        p.repack("47.4.0", &[("overrides/mods/x-2.jar", jar(&["xmod"], None)), ("overrides/mods/mine.jar", b"pack-mine".to_vec())]);
        // 되돌리기 전에 타임머신 기록을 없애서 되돌리기도 실패하게 한다 (타임머신이 꺼진 때처럼 섞인 채 남는다)
        let records = crate::game::library::root().join(crate::game::dedup::STORE_PARENT).join("records").join(&p.id);
        let e = p
            .update(&Arc::new(RunControl::default()), true, &move |_, c, _| {
                let records = records.clone();
                Box::pin(async move {
                    c.token().cancelled().await;
                    std::fs::remove_dir_all(records).unwrap();
                    Err(control::CANCELLED.into())
                })
            })
            .await
            .unwrap_err();
        assert!(e.contains(ROLLBACK_FAILED), "{e}");
        assert_eq!(p.names("mods"), ["a-1.jar", "mine.jar", "x-1.jar", "x-2.jar"]);
        assert_eq!(p.track()["pending"], json!(["mods/x-2.jar"])); // 이미 있던 mine.jar는 적지 않는다
        assert_eq!(p.track().get("overrides").is_some(), new_format, "실패한 업데이트가 기록 형식을 바꾸면 안 돼요");
        std::fs::remove_dir(p.dir().join("config/z.toml")).unwrap();
        p.repack("47.2.0", &[("overrides/mods/x-3.jar", jar(&["xmod"], None))]);
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["mine.jar", "x-3.jar"]);
        assert_eq!(p.track(), json!({ "files": [], "checker": [], "overrides": ["mods/x-3.jar"] }));
        assert_eq!(p.names("trashed").len(), if new_format { 0 } else { 1 });
    }
}

// (f) 이름의 대소문자만 다른 새 파일은 옛것으로 보고 지우지 않는다 (윈도우에서는 같은 파일이다)
#[tokio::test]
async fn case_only_rename_keeps_the_new_file() {
    for new_format in [true, false] {
        let p = Pack::new(if new_format { "ovcase" } else { "ovcaseold" }, "47.2.0");
        if new_format {
            p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": ["mods/Foo.jar"] }));
        }
        p.put("mods/Foo.jar", &jar(&["foo"], None));
        p.repack("47.2.0", &[("overrides/Mods/foo.jar", jar(&["foo", "foonew"], None)), ("overrides/mods/A-1.jar", b"new-a".to_vec())]);
        p.update_ok().await;
        assert_eq!(p.names("mods").iter().map(|n| n.to_lowercase()).collect::<Vec<_>>(), ["a-1.jar", "foo.jar", "mine.jar"]);
        assert_eq!(p.text("mods/a-1.jar").as_deref(), Some("new-a"));
        assert_eq!(std::fs::read(p.dir().join("mods/foo.jar")).unwrap(), jar(&["foo", "foonew"], None));
        assert!(p.names("trashed").is_empty());
        assert_eq!(p.track()["overrides"], json!(["mods/A-1.jar", "mods/foo.jar"]));
    }
}
