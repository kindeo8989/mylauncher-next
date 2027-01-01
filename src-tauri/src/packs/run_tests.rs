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

// 잠겨 있어서 기록하지 못한 파일이 있으면 되돌릴 수 없으니 시작하지 않고, 그 파일을 알린다
#[tokio::test]
async fn locked_file_stops_the_update_before_it_starts() {
    use std::os::windows::fs::OpenOptionsExt;
    let (p, control) = (Pack::new("locked", "47.4.0"), Arc::new(RunControl::default()));
    let before = p.text("instance.json");
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(p.dir().join("config/a.toml")).unwrap();
    let req = Request { source: Source::File(p.zip.clone()), title: None, icon: None, target: Some(p.id.clone()) };
    let e = run_with(req, &control, &|_| {}, &|_, _| {}, &|_, _, _| Box::pin(async { Ok(NEW_ID.to_string()) }), fake_trash).await.unwrap_err();
    drop(held);
    assert!(e.contains("시작하지 않았어요") && e.contains("config/a.toml"), "{e}");
    assert_eq!((p.text("mods/a-1.jar").as_deref(), p.text("instance.json")), (Some("old-a"), before));
    assert!(!p.dir().join(unfinished::FILE).exists());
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

// ---- 도중에 꺼짐·잠긴 파일·사용자 파일 ----

const OVER_CHECKER: &str = "overrides/config/missing_mods_checker.json";
const FETCHING: &str = "모드팩이 따로 받으라고 적은 파일"; // 따로 받는 파일을 묻기 시작할 때의 줄 (모드·기록을 다 바꾼 뒤)

// 따로 받을 파일 목록. 시험에는 CurseForge 열쇠가 없어서 묻자마자 실패하고 "직접 받을 파일"이 된다
fn checker_list() -> Vec<u8> {
    json!([{ "pattern": "c-2.jar", "url": "https://www.curseforge.com/minecraft/mc-mods/cc/download/123", "destination": "mods" }]).to_string().into_bytes()
}

fn sha(b: &[u8]) -> String {
    use sha1::Digest;
    hex::encode(sha1::Sha1::digest(b))
}

fn hold(file: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(1).open(file).unwrap() // 읽기만 같이 되고 지우기는 안 된다
}

impl Pack {
    // 로그에 line이 나오는 순간 on을 부른다
    async fn update_when(&self, control: &Arc<RunControl>, line: &str, on: &(dyn Fn() + Sync)) -> Result<Value, String> {
        let req = Request { source: Source::File(self.zip.clone()), title: None, icon: None, target: Some(self.id.clone()) };
        let log = |t: &str| {
            self.lines.lock().unwrap().push(t.to_string());
            if t.contains(line) {
                on();
            }
        };
        run_with(req, control, &log, &|_, _| {}, &|_, _, _| Box::pin(async { Ok(OLD_ID.to_string()) }), fake_trash).await
    }
    // 그 줄에서 런처가 꺼진 것처럼 멈춘다 (되돌리기도 뒷정리도 없다)
    async fn killed_at(&self, line: &str) {
        use futures_util::FutureExt;
        let control = Arc::new(RunControl::default());
        let r = std::panic::AssertUnwindSafe(self.update_when(&control, line, &|| panic!("꺼짐 흉내"))).catch_unwind().await;
        assert!(r.is_err(), "그 줄이 나오지 않았어요: {line}");
    }
    async fn cancelled_at(&self, line: &str) -> String {
        let control = Arc::new(RunControl::default());
        let c = control.clone();
        self.update_when(&control, line, &move || assert!(c.cancel())).await.unwrap_err()
    }
    fn recover(&self) -> Option<String> {
        unfinished::recover_one(&self.id, fake_trash, &|_| {})
    }
    fn assert_new_mods_only(&self) {
        assert_eq!(self.names("mods"), ["a-2.jar", "mine.jar"]);
    }
    fn mark(&self) -> Option<unfinished::Mark> {
        unfinished::read(&self.dir())
    }
}

// 업데이트하다 꺼지면 플레이를 막고, 다음에 켤 때 업데이트 전으로 되돌린다. 새로 만들던 월드도 치운다.
#[tokio::test]
async fn killed_update_is_rolled_back_on_next_start() {
    let p = Pack::new("kill", "47.4.0");
    let before = p.info();
    p.repack("47.4.0", &[("overrides/mods/a-2.jar", b"new-a".to_vec()), ("overrides/saves/Map/level.dat", b"map".to_vec())]);
    p.killed_at("시간: 설정 파일 풀기").await;
    assert_eq!(p.names("mods"), ["a-1.jar", "a-2.jar", "mine.jar"]);
    assert!(unfinished::play_gate(&p.id).is_some(), "섞인 채로 켜지면 안 돼요");
    let note = p.recover().unwrap();
    assert!(note.contains("업데이트 전으로 되돌렸어요"), "{note}");
    assert_eq!((p.info(), p.names("mods"), p.names("saves")), (before, vec!["a-1.jar".to_string(), "mine.jar".into()], vec![]));
    assert_eq!((p.mark(), unfinished::play_gate(&p.id), p.recover()), (None, None, None));
}

// 따로 받는 파일을 받는 중에 꺼져도 새 모드에 옛 로더가 남지 않는다. 취소하면 업데이트 전으로 돌아간다.
#[tokio::test]
async fn new_loader_is_saved_before_checker_files() {
    let p = Pack::new("killchk", "47.4.0");
    let before = p.info();
    p.repack("47.4.0", &[("overrides/mods/a-2.jar", b"new-a".to_vec()), (OVER_CHECKER, checker_list())]);
    let e = p.cancelled_at(FETCHING).await;
    assert!(e.contains("되돌려 놓았어요"), "{e}");
    p.assert_untouched(&before);
    assert_eq!(p.mark(), None);
    p.killed_at(FETCHING).await;
    p.assert_new_mods_only();
    let i = p.saved();
    assert_eq!((i.loader_version.as_str(), i.version_id, i.source.is_some(), p.mark()), ("47.4.0", None, true, None));
}

// 되돌릴 기록이 없는 표시(타임머신을 꺼 둠): 알리기만 하고, 다시 업데이트하거나 한 번 더 누르거나 앞선 기록으로 되돌리면 풀린다
#[tokio::test]
async fn unfinished_mark_never_blocks_forever() {
    let p = Pack::new("nomark", "47.2.0");
    let mark = unfinished::Mark { started: 1000, ..Default::default() };
    let put = || unfinished::write(&p.dir(), &mark).unwrap();
    put();
    assert!(p.recover().unwrap().contains("다시 업데이트해 주세요"));
    assert_eq!(p.mark(), Some(mark.clone()));
    // 실패한 업데이트는 이미 섞여 있던 표시를 지우지 않는다 (방금 남긴 기록도 섞인 상태다)
    let e = p.cancelled_at("PC의 같은 파일 찾기").await;
    assert!(e.contains("되돌려 놓았어요"), "{e}");
    assert_eq!(p.mark(), Some(mark.clone()));
    // 섞인 뒤의 기록으로 되돌리면 그대로, 섞이기 전의 기록이면 풀린다
    unfinished::restored(&p.dir(), 1001);
    assert!(p.mark().is_some());
    unfinished::restored(&p.dir(), 999);
    assert!(p.mark().is_none());
    put();
    p.update_ok().await;
    assert_eq!(p.mark(), None);
    p.assert_new_mods();
}

// 지난번에 꺼진 채(되돌리지 못한 채) 다시 업데이트하다 또 꺼지면, 섞이기 전의 첫 기록으로 되돌린다
#[tokio::test]
async fn killed_twice_goes_back_to_the_clean_record() {
    let p = Pack::new("kill2", "47.4.0");
    let before = p.info();
    p.killed_at("시간: 설정 파일 풀기").await;
    let first = p.mark().unwrap();
    p.killed_at("시간: 설정 파일 풀기").await;
    assert_eq!(p.mark().unwrap().snapshot, first.snapshot);
    p.recover().unwrap();
    assert_eq!((p.info(), p.names("mods")), (before, vec!["a-1.jar".to_string(), "mine.jar".into()]));
}

// 새로 설치하다 꺼지면 켤 수 없고, 다음에 켤 때 휴지통으로 간다. 다 넣고 표시만 남은 것은 그대로 둔다.
#[tokio::test]
async fn killed_new_install_is_moved_away() {
    use futures_util::FutureExt;
    let p = Pack::new("killnew", "47.2.0");
    let made = Mutex::new(String::new());
    let ann = |id: &str, _: &str| *made.lock().unwrap() = id.to_string();
    for line in ["설정 파일을 푸는 중", "PC의 같은 파일 찾기"] {
        let req = Request { source: Source::File(p.zip.clone()), title: Some("killnew 새 설치".into()), icon: None, target: None };
        let control = Arc::new(RunControl::default());
        let log = |t: &str| assert!(!t.contains(line), "꺼짐 흉내");
        let game: &InstallGame = &|_, _, _| Box::pin(async { Ok(OLD_ID.to_string()) });
        let r = std::panic::AssertUnwindSafe(run_with(req, &control, &log, &ann, game, fake_trash)).catch_unwind().await;
        assert!(r.is_err(), "꺼지지 않았어요: {line} {r:?}");
        let id = made.lock().unwrap().clone();
        let dir = instance::dir_of(&id);
        assert!(instance::read(&id).is_some() && unfinished::play_gate(&id).is_some());
        let note = unfinished::recover_one(&id, fake_trash, &|_| {}).unwrap();
        assert!(note.contains("killnew 새 설치") && note.contains("휴지통"), "{note}");
        assert!(!dir.exists());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap().join("trashed").join(&id));
    }
    // 다 설치된 것(source가 적혀 있다)
    p.update_ok().await;
    unfinished::begin_new(&p.dir()).unwrap();
    assert_eq!((p.recover(), p.mark()), (None, None));
    assert!(p.dir().join("mods/a-2.jar").exists());
    unfinished::begin_new(&p.dir()).unwrap();
    assert_eq!((unfinished::play_gate(&p.id), p.mark()), (None, None));
}

// 실패한 새 설치는 폴더째 없어진다
#[tokio::test]
async fn failed_new_install_leaves_nothing() {
    let p = Pack::new("failnew", "47.2.0");
    let made = Mutex::new(String::new());
    let ann = |id: &str, _: &str| {
        *made.lock().unwrap() = id.to_string();
        std::fs::create_dir_all(instance::dir_of(id).join("config/z.toml")).unwrap();
    };
    let req = Request { source: Source::File(p.zip.clone()), title: Some("failnew 새 설치".into()), icon: None, target: None };
    let game: &InstallGame = &|_, c, _| {
        Box::pin(async move {
            c.token().cancelled().await;
            Err("멈춤".into())
        })
    };
    run_with(req, &Arc::new(RunControl::default()), &|_| {}, &ann, game, fake_trash).await.unwrap_err();
    let id = made.lock().unwrap().clone();
    assert!(!id.is_empty() && !instance::dir_of(&id).exists());
}

// 다른 프로그램이 잡고 있어 지우지 못한 옛 모드는 잊지 않고 알리고, 다음 업데이트가 치운다
#[tokio::test]
async fn locked_old_mod_is_removed_next_time() {
    let p = Pack::new("lockedold", "47.2.0");
    p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": [] }));
    let held = hold(&p.dir().join("mods/a-1.jar"));
    let r = p.update(&Arc::new(RunControl::default()), false, &|_, _, _| Box::pin(async { Ok(OLD_ID.to_string()) })).await.unwrap();
    drop(held);
    assert!(r["note"].as_str().unwrap().contains("a-1.jar"), "{r}");
    assert!(p.line("경고: 옛 파일 1개를 치우지 못했어요").is_some());
    assert_eq!((p.names("mods"), p.track()["pending"].clone()), (vec!["a-1.jar".to_string(), "a-2.jar".into(), "mine.jar".into()], json!(["mods/a-1.jar"])));
    p.update_ok().await;
    p.assert_new_mods_only();
    assert!(p.track().get("pending").is_none());
    // 잠깐만 잡힌 것은 다시 해 봐서 지운다
    let p = Pack::new("lockshort", "47.2.0");
    p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": [] }));
    let held = Mutex::new(Some(hold(&p.dir().join("mods/a-1.jar"))));
    let release = || {
        let h = held.lock().unwrap().take();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(h);
        });
    };
    p.update_when(&Arc::new(RunControl::default()), "시간: 설정 파일 풀기", &release).await.unwrap();
    p.assert_new_mods_only();
}

// 사용자가 직접 받아 넣은 지난 버전 모드(.mylauncher-manual.json)는 새 버전에서 휴지통으로 간다. 다른 파일로 바꿔 둔 것·고정한 것은 남는다.
#[tokio::test]
async fn hand_downloaded_mods_are_replaced() {
    let p = Pack::new("hand", "47.2.0");
    p.set_track(json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": [] }));
    let (x, pin) = (jar(&["xmod"], None), jar(&["pinned"], None));
    let item = |name: &str, body: &[u8]| json!({ "name": name, "folder": "mods", "url": "https://www.curseforge.com/x/files/1", "sha1": sha(body), "size": body.len() });
    let noid = json!({ "name": "noid-1.jar", "folder": "mods" }); // 지문도 크기도 모르는 것
    manual::save(&p.dir(), &[item("x-1.jar", &x), item("changed.jar", b"pack"), item("pin-1.jar", &pin), item("a-2.jar", b"new-a"), item("never.jar", b"n"), noid]);
    for (name, body) in [("x-1.jar", &x[..]), ("changed.jar", b"user"), ("pin-1.jar", &pin), ("a-2.jar", b"new-a"), ("noid-1.jar", b"zz")] {
        p.put(&format!("mods/{name}"), body);
    }
    let pins = p.dir().join(".mylauncher-pins.json");
    jsonfile::write_json(&pins, &json!({ "pins": [{ "key": "id:pinned", "name": "P" }] }), false).unwrap();
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["a-2.jar", "changed.jar", "mine.jar", "pin-1.jar"]);
    assert_eq!(p.names("trashed"), ["noid-1.jar", "x-1.jar"]);
    // 고정한 것은 계속 기억하지만 "받을 파일"로 보이지는 않는다. 고정을 풀면 다음 업데이트가 치운다
    assert_eq!(manual::listed(&p.dir()).iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["pin-1.jar"]);
    std::fs::rename(p.dir().join("mods/pin-1.jar"), p.dir().join("pin")).unwrap();
    assert!(manual::pending(&p.dir()).is_empty());
    std::fs::rename(p.dir().join("pin"), p.dir().join("mods/pin-1.jar")).unwrap();
    std::fs::remove_file(&pins).unwrap();
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["a-2.jar", "changed.jar", "mine.jar"]);
    assert!(manual::listed(&p.dir()).is_empty());
}

// 업데이트는 이미 있는 월드·서버 목록을 덮지도 지우지도 않는다. 없던 월드는 넣고, 실패하면 그것만 치운다.
#[tokio::test]
async fn update_keeps_worlds_and_server_list() {
    let p = Pack::new("worlds", "47.2.0");
    p.set_track(json!({ "files": ["saves/Sky/old.dat", "servers.dat_old"], "checker": [], "overrides": ["mods/a-1.jar"] }));
    std::fs::create_dir_all(p.dir().join("saves/Sky")).unwrap();
    let mine = [("saves/Sky/level.dat", "내 월드"), ("saves/Sky/old.dat", "내 것"), ("servers.dat", "내 서버"), ("servers.dat_old", "내 옛 서버")];
    for (f, t) in mine {
        p.put(f, t.as_bytes());
    }
    let pack = |f: &'static str| (f, b"pack".to_vec());
    p.repack(
        "47.2.0",
        &[
            pack("overrides/saves/sky/level.dat"),
            pack("overrides/saves/Sky/region/r.mca"),
            pack("overrides/saves/Map/level.dat"),
            pack("overrides/servers.dat"),
            pack("overrides/mods/a-2.jar"),
            (OVER_CHECKER, checker_list()),
        ],
    );
    let kept = || {
        assert_eq!(mine.map(|(f, _)| p.text(f)), mine.map(|(_, t)| Some(t.to_string())));
        assert!(!p.dir().join("saves/Sky/region").exists(), "내 월드에 섞이면 안 돼요");
    };
    for line in ["시간: 설정 파일 풀기", FETCHING] {
        p.cancelled_at(line).await;
        kept();
        assert_eq!((p.names("saves"), p.names("trashed")), (vec!["Sky".to_string()], vec!["Map".to_string()]));
        std::fs::remove_dir_all(p.dir().join("trashed")).unwrap();
    }
    p.update_ok().await;
    kept();
    assert_eq!(p.text("saves/Map/level.dat").as_deref(), Some("pack"));
    assert!(p.line("그대로 뒀어요: saves/sky, servers.dat").is_some(), "{:?}", p.lines.lock().unwrap());
    // 한번 들어간 뒤에는 그 월드도 사용자 것이다
    p.put("saves/Map/level.dat", b"played");
    p.update_ok().await;
    assert_eq!(p.text("saves/Map/level.dat").as_deref(), Some("played"));
}

// 모드팩 파일 목록이 깨졌거나 믿을 수 없으면, 읽을 수 있는 것은 목록으로 치우고 나머지는 모드 이름표로 찾아 휴지통으로
#[tokio::test]
async fn unsure_track_finds_old_mods_by_id() {
    let whole = json!({ "files": ["mods/a-1.jar"], "checker": [], "overrides": [], "unsure": true }).to_string();
    for (name, text) in [
        ("cut", r#"{ "files": ["mods/a-1.jar""#),
        ("obj", r#"{"files":["mods/a-1.jar"],"checker":[],"overrides":{"0":"mods/x-1.jar"}}"#),
        ("num", r#"{"files":["mods/a-1.jar",null],"checker":[],"overrides":[1]}"#),
        ("mark", &whole),
    ] {
        let p = Pack::new(&format!("unsure{name}"), "47.2.0");
        p.put("mods/a-1.jar", &jar(&["amod"], None));
        p.put("mods/x-1.jar", &jar(&["xmod"], None));
        p.put("mods/f-1.jar", &jar(&["fmod"], None));
        p.put(TRACK_FILE, text.as_bytes());
        // fmod는 압축 파일이 아니라 받을 목록(files)으로 온다. 이미 같은 파일이 있어서 받지 않는다
        let f2 = jar(&["fmod"], Some("inner"));
        p.put("mods/f-2.jar", &f2);
        let index = json!({ "formatVersion": 1, "game": "minecraft", "name": "새 버전", "dependencies": { "minecraft": "1.20.1", "forge": "47.2.0" },
            "files": [{ "path": "mods/f-2.jar", "hashes": { "sha1": sha(&f2) }, "downloads": ["https://cdn.modrinth.com/data/x/versions/y/f-2.jar"], "fileSize": f2.len() }] });
        write_zip(&p.zip, &[("modrinth.index.json", index.to_string().into_bytes()), ("overrides/mods/x-2.jar", jar(&["xmod"], None)), ("overrides/mods/a-2.jar", jar(&["amod"], None))]);
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["a-2.jar", "f-2.jar", "mine.jar", "x-2.jar"], "{name}");
        assert_eq!(p.track(), json!({ "files": ["mods/f-2.jar"], "checker": [], "overrides": ["mods/a-2.jar", "mods/x-2.jar"] }), "{name}");
        assert_eq!(p.names("trashed").contains(&"a-1.jar".to_string()), name == "cut", "목록에 있는 것은 목록으로 치운다: {name}");
    }
}

// 막혀서 따로 받아 보는 파일도 받기 전에 pending에 적힌다
#[test]
fn blocked_files_are_marked_pending() {
    let p = Pack::new("extra", "47.2.0");
    let file = |rel: &str| PackFile { rel: rel.into(), url: String::new(), sha1: None, size: None };
    let plan = Plan { files: vec![file("mods/n.jar")], extra: vec![blocked::Extra { file: file("mods/x-2.jar"), manual: json!({}) }], ..Default::default() };
    let rels: Vec<String> = run::plan_rels(&plan).cloned().collect();
    assert_eq!(mark_pending(&p.dir(), &rels).unwrap(), ["mods/n.jar", "mods/x-2.jar"]);
}

// 빈 공간: 모두 받을 자리가 없으면 정말로 새로 쓸 것만 센다. 크기만 같은 파일은 다시 받으니 세고, 압축에서 풀 것도 늘어나는 만큼 센다.
#[test]
fn space_check_counts_only_what_is_written() {
    let p = Pack::new("space", "47.2.0");
    p.put("mods/have.jar", b"12345");
    p.put("mods/other.jar", b"xxxxx");
    p.put("mods/blocked.jar", b"1234567");
    p.put("mods/off.jar.disabled", b"12");
    let file = |rel: &str, body: &[u8]| PackFile { rel: rel.into(), url: String::new(), sha1: Some(sha(body)), size: Some(body.len() as u64) };
    let plan = Plan {
        files: vec![file("mods/have.jar", b"12345"), file("mods/other.jar", b"abcde"), file("mods/new.jar", &[7; 100]), file("mods/off.jar", b"12")],
        extra: vec![blocked::Extra { file: file("mods/blocked.jar", b"1234567"), manual: json!({}) }],
        overrides: vec!["overrides/".into()],
        ..Default::default()
    };
    let unpack = override_growth(&p.zip, &plan, &p.dir(), &HashSet::from(["config/z.toml".to_string()])).unwrap();
    assert_eq!(unpack, 5 + (4 - 3)); // mods/a-2.jar, 덮어쓰는 config/a.toml
    let asked = Mutex::new(vec![]);
    let check = |free: u64| {
        asked.lock().unwrap().clear();
        let r = check_space(&plan, &p.dir(), unpack, &|need| {
            asked.lock().unwrap().push(need - SPACE_MARGIN);
            (need - SPACE_MARGIN <= free).then_some(()).ok_or_else(|| "부족".into())
        });
        (r.is_ok(), asked.lock().unwrap().clone())
    };
    assert_eq!(check(119), (true, vec![119])); // 넉넉하면 지문을 계산하지 않는다
    assert_eq!(check(118), (true, vec![119, 5 + 100 + 2 + 6]));
    assert!(!check(112).0);
}

// 받을 자리에 더한 여유(SPACE_MARGIN)보다 많이 풀면, 받기 전에 그것까지 들어가는지 본다
#[test]
fn space_check_counts_big_overrides() {
    let p = Pack::new("spaceover", "47.2.0");
    p.put("mods/have.jar", b"12345");
    let file = |rel: &str, body: &[u8]| PackFile { rel: rel.into(), url: String::new(), sha1: Some(sha(body)), size: Some(body.len() as u64) };
    let mut plan = Plan { files: vec![file("mods/have.jar", b"12345"), file("mods/new.jar", &[7; 100])], ..Default::default() };
    let check = |plan: &Plan, unpack: u64, free: u64| check_space(plan, &p.dir(), unpack, &|need| (need <= free).then_some(()).ok_or_else(|| "부족".into())).is_ok();
    let big = 2 * SPACE_MARGIN;
    assert!(check(&plan, big, 100 + big + UNPACK_MARGIN)); // 이미 있는 have.jar는 빼고 센다
    assert!(!check(&plan, big, 99 + big + UNPACK_MARGIN));
    assert!(check(&plan, SPACE_MARGIN - UNPACK_MARGIN, 105 + SPACE_MARGIN)); // 여유 안에 들어가면 전과 같다
                                                                             // 어마어마한 크기를 적어도 넘치지 않는다
    plan.files.push(PackFile { size: Some(u64::MAX), ..file("mods/huge.jar", b"h") });
    assert!(!check(&plan, 1, u64::MAX - 1));
}

// 풀면 늘어나는 양: 덮어쓸 파일만큼 빼고, 줄어들면 0. 링크된 파일은 덮어도 자리가 비지 않고, 받을 파일 자리면 받을 크기를 뺀다
#[test]
fn override_growth_subtracts_replaced_files() {
    let p = Pack::new("grow", "47.2.0");
    let over = |f: &str, n: usize| (format!("overrides/{f}"), vec![1u8; n]);
    let all = [over("config/a.toml", 10), over("config/new.toml", 20), over("mods/linked.jar", 30), over("mods/listed.jar", 40), over("mods/skipped.jar", 999)];
    write_zip(&p.zip, &all.iter().map(|(f, b)| (f.as_str(), b.clone())).collect::<Vec<_>>());
    p.put("config/a.toml", &[0; 8]);
    p.put("mods/linked.jar", &[0; 30]);
    std::fs::hard_link(p.dir().join("mods/linked.jar"), p.dir().join("other")).unwrap();
    let listed = PackFile { rel: "mods/Listed.jar".into(), url: String::new(), sha1: None, size: Some(35) };
    let plan = Plan { files: vec![listed], overrides: vec!["overrides/".into()], ..Default::default() };
    let skip = HashSet::from(["mods/skipped.jar".to_string()]);
    let grow = || override_growth(&p.zip, &plan, &p.dir(), &skip).unwrap();
    assert_eq!(grow(), (10 - 8) + 20 + 30 + (40 - 35));
    p.put("config/a.toml", &[0; 500]);
    assert_eq!(grow(), 0);
    std::fs::write(&p.zip, b"not a zip").unwrap();
    assert!(override_growth(&p.zip, &plan, &p.dir(), &skip).is_err());
}

// 뒤에서 만들던 처음 기록이 있으면 기다린다고 알리고, 끝나면 이어서 업데이트한다. 기다리는 동안 취소하면 바로 멈추고 아무것도 바꾸지 않는다.
#[tokio::test]
async fn update_waits_for_the_first_record() {
    const WAITING: &str = "끝나기를 기다리는 중...";
    let p = Pack::new("waitrec", "47.4.0");
    let before = p.info();
    let turn = crate::game::timemachine::hold_for_test(&p.id);
    let began = std::time::Instant::now();
    let e = p.cancelled_at(WAITING).await;
    assert_eq!(e, control::CANCELLED);
    assert!(began.elapsed() < Duration::from_secs(20), "취소해도 계속 기다렸어요");
    p.assert_untouched(&before);
    assert_eq!(p.mark(), None);
    p.lines.lock().unwrap().clear();
    let turn = Mutex::new(Some(turn));
    p.update_when(&Arc::new(RunControl::default()), WAITING, &|| drop(turn.lock().unwrap().take())).await.unwrap();
    assert!(p.line(WAITING).is_some());
    p.assert_new_mods();
}

// 기록을 남기는 동안(오래 걸릴 수 있다) 취소하면 아무것도 바꾸지 않고 멈춘다: 되돌릴 것도 표시도 없다
#[tokio::test]
async fn cancel_while_recording_changes_nothing() {
    let p = Pack::new("cancelrec", "47.4.0");
    let before = p.info();
    let e = p.cancelled_at("시간: 업데이트 전 기록").await;
    assert!(!e.contains("되돌"), "{e}");
    assert!(p.line("되돌리는 중").is_none() && p.line("단계:").is_none());
    p.assert_untouched(&before);
    assert_eq!(p.mark(), None);
}

// 타임머신이 늘 담는 폴더 밖(scripts)의 파일도 실패하면 업데이트 전으로 돌아간다: 덮은 것은 옛 내용으로, 새로 생긴 것은 없어지고, 지운 것은 다시 생긴다.
#[tokio::test]
async fn files_outside_the_usual_folders_are_rolled_back() {
    let p = Pack::new("outside", "47.2.0");
    p.set_track(json!({ "files": ["scripts/gone.zs", "mods/a-1.jar"], "checker": [], "overrides": [] }));
    std::fs::create_dir_all(p.dir().join("scripts")).unwrap();
    for (f, t) in [("a.zs", "내가 고침"), ("gone.zs", "옛 것"), ("mine.zs", "내 것")] {
        p.put(&format!("scripts/{f}"), t.as_bytes());
    }
    p.repack("47.2.0", &[("overrides/scripts/a.zs", b"new".to_vec()), ("overrides/scripts/n.zs", b"new".to_vec()), ("overrides/mods/a-2.jar", b"new-a".to_vec()), (OVER_CHECKER, checker_list())]);
    let e = p.cancelled_at(FETCHING).await; // 덮고 지운 뒤
    assert!(e.contains("되돌려 놓았어요"), "{e}");
    assert_eq!(p.names("scripts"), ["a.zs", "gone.zs", "mine.zs"]);
    assert_eq!((p.text("scripts/a.zs").as_deref(), p.text("scripts/gone.zs").as_deref()), (Some("내가 고침"), Some("옛 것")));
    p.update_ok().await;
    assert_eq!(p.names("scripts"), ["a.zs", "mine.zs", "n.zs"]);
}

// 지난 버전이 넣은 파일이 다른 곳으로 이어진 폴더 안에 있으면 지우지 않고, 그것 때문에 업데이트가 막히지도 않는다
#[tokio::test]
async fn old_files_beyond_a_link_are_left_alone() {
    let p = Pack::new("beyond", "47.2.0");
    let real = p.dir().with_file_name("beyond-real");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("x.zs"), "바깥").unwrap();
    let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([p.dir().join("scripts"), real.clone()].map(|p| p.to_string_lossy().replace('/', "\\"))).output().unwrap();
    assert!(made.status.success());
    p.set_track(json!({ "files": ["scripts/x.zs", "mods/a-1.jar"], "checker": [], "overrides": [] }));
    p.update_ok().await;
    p.assert_new_mods_only();
    assert_eq!(std::fs::read_to_string(real.join("x.zs")).unwrap(), "바깥");
    std::fs::remove_dir(p.dir().join("scripts")).unwrap();
    let _ = std::fs::remove_dir_all(&real);
}

// ---- 꺼 둔 모드·사용자가 따로 올린 모드·직접 받은 모드 (same.rs) ----

// 버전이 적힌 모드 jar. mc: 마인크래프트 버전 조건 (""이면 적지 않는다)
fn jar_v(fabric: bool, ids: &[&str], version: &str, mc: &str) -> Vec<u8> {
    let (file, text) = if fabric {
        let depends = if mc.is_empty() { json!({}) } else { json!({ "minecraft": mc }) };
        ("fabric.mod.json", json!({ "schemaVersion": 1, "id": ids[0], "provides": ids[1..], "version": version, "depends": depends }).to_string())
    } else {
        let mut t: String = ids.iter().map(|i| format!("[[mods]]\nmodId=\"{i}\"\nversion=\"{version}\"\n")).collect();
        if !mc.is_empty() {
            t += &format!("[[dependencies.{}]]\nmodId=\"minecraft\"\nmandatory=true\nversionRange=\"{mc}\"\n", ids[0]);
        }
        ("META-INF/mods.toml", t)
    };
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    z.start_file(file, zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(text.as_bytes()).unwrap();
    z.finish().unwrap().into_inner()
}

impl Pack {
    // 새 버전 zip: fabric이면 Fabric 모드팩, files는 받을 목록(시험에서는 PC에 있는 같은 파일을 가져온다), mods는 압축 파일에 든 모드
    fn repack_v(&self, fabric: bool, files: &[(&str, &[u8])], mods: &[(&str, Vec<u8>)]) {
        let deps = if fabric { json!({ "minecraft": "1.20.1", "fabric-loader": "0.15.0" }) } else { json!({ "minecraft": "1.20.1", "forge": "47.2.0" }) };
        let list: Vec<Value> = files
            .iter()
            .map(|(f, b)| json!({ "path": format!("mods/{f}"), "hashes": { "sha1": sha(b) }, "downloads": [format!("https://cdn.modrinth.com/data/x/versions/y/{f}")], "fileSize": b.len() }))
            .collect();
        let index = json!({ "formatVersion": 1, "game": "minecraft", "name": "새 버전", "files": list, "dependencies": deps }).to_string();
        let mods: Vec<(String, Vec<u8>)> = mods.iter().map(|(f, b)| (format!("overrides/mods/{f}"), b.clone())).collect();
        let mut all = vec![("modrinth.index.json", index.into_bytes()), ("overrides/config/z.toml", b"z".to_vec())];
        all.extend(mods.iter().map(|(f, b)| (f.as_str(), b.clone())));
        write_zip(&self.zip, &all);
    }
    // 지난 버전이 이 모드들을 넣은 인스턴스 (a-1.jar·mine.jar는 치운다)
    fn with_old(name: &str, files: &[&str], over: &[&str]) -> Pack {
        let p = Pack::new(name, "47.2.0");
        for f in ["mods/a-1.jar", MINE] {
            std::fs::remove_file(p.dir().join(f)).unwrap();
        }
        let rels = |l: &[&str]| l.iter().map(|f| format!("mods/{f}")).collect::<Vec<_>>();
        p.set_track(json!({ "files": rels(files), "checker": [], "overrides": rels(over) }));
        p
    }
    fn body(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.dir().join(rel)).unwrap()
    }
}

// A1: 꺼 둔 모드팩 모드는 업데이트·다시 설치 뒤에도 꺼져 있고, 켠 것과 끈 것이 둘 다 남지 않는다
#[tokio::test]
async fn switched_off_mods_stay_off() {
    for fabric in [false, true] {
        let v = |id: &str, n: &str| jar_v(fabric, &[id], n, "");
        let p = Pack::with_old(if fabric { "offfab" } else { "offforge" }, &["f-1.jar", "g.jar"], &["x-1.jar", "same.jar", "on-1.jar", "noid-1.jar"]);
        p.put("mods/x-1.jar.disabled", &v("xmod", "1.0"));
        p.put("mods/same.jar.disabled", b"no id, old");
        p.put("mods/noid-1.jar.disabled", b"no id 1");
        p.put("mods/on-1.jar", &v("onmod", "1.0"));
        p.put("mods/f-1.jar.disabled", &v("fmod", "1.0"));
        p.put("mods/g.jar.disabled", &v("gmod", "1.0"));
        p.put("mods/user.jar.disabled", &v("usermod", "1.0"));
        let other = Pack::new(if fabric { "offfab2" } else { "offforge2" }, "47.2.0"); // f-2.jar는 다른 인스턴스에서 가져온다
        let f2 = v("fmod", "2.0");
        other.put("mods/f-2.jar", &f2);
        p.repack_v(
            fabric,
            &[("f-2.jar", &f2), ("g.jar", &v("gmod", "1.0"))],
            &[("x-2.jar", v("xmod", "2.0")), ("same.jar", b"no id, new".to_vec()), ("on-2.jar", v("onmod", "2.0")), ("noid-2.jar", b"no id 2".to_vec())],
        );
        for round in ["업데이트", "다시 설치"] {
            p.update_ok().await;
            // 이름표(modId)가 없고 파일 이름도 바뀐 noid는 같은 모드인지 알 수 없어서 전처럼 새 파일을 켠 채로 넣는다
            let want = ["f-2.jar.disabled", "g.jar.disabled", "noid-1.jar.disabled", "noid-2.jar", "on-2.jar", "same.jar.disabled", "user.jar.disabled", "x-2.jar.disabled"];
            assert_eq!(p.names("mods"), want, "{round}");
            assert_eq!(p.body("mods/same.jar.disabled"), b"no id, new");
            assert_eq!(p.body("mods/x-2.jar.disabled"), v("xmod", "2.0"));
        }
        assert_eq!(p.track()["overrides"], json!(["mods/noid-2.jar", "mods/on-2.jar", "mods/same.jar", "mods/x-2.jar"]));
        // 다음 버전에서 다시 켜 두면 켠 채로 바뀐다
        std::fs::rename(p.dir().join("mods/x-2.jar.disabled"), p.dir().join("mods/x-2.jar")).unwrap();
        p.repack_v(fabric, &[], &[("x-3.jar", v("xmod", "3.0"))]);
        p.update_ok().await;
        assert!(p.names("mods").contains(&"x-3.jar".to_string()) && !p.names("mods").iter().any(|n| n.starts_with("x-2")), "{:?}", p.names("mods"));
    }
}

// A2: 사용자가 모드팩의 모드를 따로 새 버전으로 올려 두었으면 둘이 되지 않는다. 사용자 것이 더 새것이고 맞으면 그것을, 아니면 모드팩 것을 쓴다.
#[tokio::test]
async fn user_upgraded_mod_is_never_doubled() {
    for fabric in [false, true] {
        let v = |id: &str, n: &str| jar_v(fabric, &[id], n, "");
        let wrong_mc = if fabric { "1.19.2" } else { "[1.19.2]" };
        let p = Pack::with_old(if fabric { "upfab" } else { "upforge" }, &[], &["new-1.jar", "old-1.jar", "misfit-1.jar", "off-1.jar", "eq-1.jar"]);
        p.put("mods/new-9.jar", &v("newmod", "9.0"));
        p.put("mods/old-2.jar", &v("oldmod", "2.0"));
        p.put("mods/misfit-9.jar", &jar_v(fabric, &["misfit"], "9.0", wrong_mc));
        p.put("mods/off-9.jar.disabled", &v("offmod", "9.0"));
        p.put("mods/eq-user.jar", &v("eqmod", "1.0"));
        p.put("mods/noid-user.jar", b"user, no id");
        let pack = |n: &str| {
            let j = |f: &'static str, id: &str| (f, v(id, n));
            vec![j("new-1.jar", "newmod"), j("old-1.jar", "oldmod"), j("misfit-1.jar", "misfit"), j("off-1.jar", "offmod"), j("eq-1.jar", "eqmod"), ("noid.jar", b"no id".to_vec())]
        };
        // 같은 버전 다시 설치: old는 사용자 것(2.0)이 새것이다
        p.repack_v(fabric, &[], &pack("1.0"));
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["eq-1.jar", "misfit-1.jar", "new-9.jar", "noid-user.jar", "noid.jar", "off-9.jar.disabled", "old-2.jar"]);
        assert_eq!(p.names("trashed"), ["eq-user.jar", "misfit-9.jar"]);
        assert!(p.line("그대로 뒀어요: new-9.jar, off-9.jar.disabled, old-2.jar").is_some() || p.line("3개는 모드팩 것보다 새 버전").is_some());
        assert!(p.line("2개는 모드팩에 든 같은 모드로 바꾸고 휴지통으로 옮겼어요").is_some());
        // 새 버전(3.0): old는 이제 모드팩 것이 새것이다. new·off는 여전히 사용자 것
        p.repack_v(fabric, &[], &pack("3.0"));
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["eq-1.jar", "misfit-1.jar", "new-9.jar", "noid-user.jar", "noid.jar", "off-9.jar.disabled", "old-1.jar"]);
        assert_eq!(p.names("trashed"), ["eq-user.jar", "misfit-9.jar", "old-2.jar"]);
        // 그 모드가 모드팩에서 빠지면 모드팩 것만 없어지고, 사용자 것은 남는다
        p.repack_v(fabric, &[], &[("noid.jar", b"no id".to_vec())]);
        p.update_ok().await;
        assert_eq!(p.names("mods"), ["new-9.jar", "noid-user.jar", "noid.jar", "off-9.jar.disabled"]);
    }
}

// 마인크래프트 버전이 바뀌는 업데이트에서는 옛 버전용 사용자 모드가 더 새 버전이어도 남기지 않는다
#[tokio::test]
async fn user_mod_for_the_old_minecraft_is_replaced() {
    let p = Pack::with_old("upmc", &[], &["x-1.jar", "y-1.jar"]);
    instance::update(&mut p.saved(), |i| i.mc_version = "1.19.2".into()).unwrap();
    p.put("mods/x-9.jar", &jar_v(false, &["xmod"], "9.0", "[1.19.2,1.20)"));
    p.put("mods/y-9.jar", &jar_v(false, &["ymod"], "9.0", "[1.19,1.21)"));
    p.repack_v(false, &[], &[("x-2.jar", jar_v(false, &["xmod"], "2.0", "[1.20.1]")), ("y-2.jar", jar_v(false, &["ymod"], "2.0", "[1.20.1]"))]);
    p.update_ok().await;
    assert_eq!((p.names("mods"), p.names("trashed")), (vec!["x-2.jar".to_string(), "y-9.jar".into()], vec!["x-9.jar".to_string()]));
}

// A2: 고정한 사용자 모드는 옛 버전이어도 건드리지 않고, 모드 구성이 서로 다른 파일은 전처럼 둘 다 둔다
#[tokio::test]
async fn pinned_and_different_mods_are_left_alone() {
    let v = |ids: &[&str], n: &str| jar_v(false, ids, n, "");
    let p = Pack::with_old("uppin", &[], &["pin-pack-1.jar", "many-1.jar"]);
    p.put("mods/mypin-1.jar", &v(&["pinmod"], "1.0"));
    p.put("mods/many-user.jar", &v(&["many", "userextra"], "1.0"));
    jsonfile::write_json(&p.dir().join(".mylauncher-pins.json"), &json!({ "pins": [{ "key": "id:pinmod", "name": "P" }] }), false).unwrap();
    p.repack_v(false, &[], &[("pin-pack-2.jar", v(&["pinmod"], "2.0")), ("many-2.jar", v(&["many"], "2.0"))]);
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["many-2.jar", "many-user.jar", "mypin-1.jar"]);
    assert!(p.names("trashed").is_empty());
}

// 옛 형식 기록(overrides 칸 없음)에서도 꺼 둔 모드는 꺼진 채로 바뀐다
#[tokio::test]
async fn switched_off_mod_stays_off_with_an_old_record() {
    let p = Pack::with_old("offold", &[], &[]);
    p.set_track(json!({ "files": [], "checker": [] }));
    p.put("mods/x-1.jar.disabled", &jar_v(false, &["xmod"], "1.0", ""));
    p.repack_v(false, &[], &[("x-2.jar", jar_v(false, &["xmod"], "2.0", ""))]);
    p.update_ok().await;
    assert_eq!((p.names("mods"), p.names("trashed")), (vec!["x-2.jar.disabled".to_string()], vec!["x-1.jar.disabled".to_string()]));
}

// 바꿔야 할 사용자 모드를 다른 프로그램이 잡고 있으면 알린다. 사용자 파일이라 다음 업데이트가 지울 목록(pending)에는 적지 않는다
#[tokio::test]
async fn locked_user_mod_is_reported() {
    let p = Pack::with_old("userlock", &[], &["x-1.jar"]);
    p.put("mods/x-2.jar", &jar_v(false, &["xmod"], "2.0", ""));
    p.repack_v(false, &[], &[("x-3.jar", jar_v(false, &["xmod"], "3.0", ""))]);
    let held = hold(&p.dir().join("mods/x-2.jar"));
    let r = p.update(&Arc::new(RunControl::default()), false, &|_, _, _| Box::pin(async { Ok(OLD_ID.to_string()) })).await.unwrap();
    drop(held);
    assert!(r["note"].as_str().unwrap().contains("치우지 못했어요") && r["note"].as_str().unwrap().contains("x-2.jar"), "{r}");
    assert_eq!((p.names("mods"), p.track().get("pending").is_some()), (vec!["x-2.jar".to_string(), "x-3.jar".into()], false));
}

// 옮기고 이름을 바꾼 뒤에 취소되거나 꺼져도 업데이트 전 그대로 돌아온다
#[tokio::test]
async fn settled_mods_are_rolled_back() {
    let v = |id: &str, n: &str| jar_v(false, &[id], n, "");
    let p = Pack::with_old("settleback", &[], &["x-1.jar", "u-1.jar", "k-1.jar"]);
    p.put("mods/x-1.jar.disabled", &v("xmod", "1.0"));
    p.put("mods/u-2.jar", &v("umod", "2.0"));
    p.put("mods/k-9.jar", &v("kmod", "9.0"));
    let (names, track) = (p.names("mods"), p.track());
    let same = || {
        assert_eq!((p.names("mods"), p.track()), (names.clone(), track.clone()));
        assert_eq!((p.body("mods/x-1.jar.disabled"), p.body("mods/u-2.jar")), (v("xmod", "1.0"), v("umod", "2.0")));
    };
    p.repack_v(false, &[], &[("x-3.jar", v("xmod", "3.0")), ("u-3.jar", v("umod", "3.0")), ("k-3.jar", v("kmod", "3.0"))]);
    write_zip_more(&p.zip, OVER_CHECKER, checker_list());
    let e = p.cancelled_at(FETCHING).await; // 다 바꾼 뒤
    assert!(e.contains("되돌려 놓았어요"), "{e}");
    assert_eq!(p.names("trashed"), ["u-2.jar", "x-1.jar.disabled"]);
    same();
    std::fs::remove_dir_all(p.dir().join("trashed")).unwrap();
    p.killed_at("시간: 설정 파일 풀기").await;
    p.recover().unwrap();
    same();
    p.update_ok().await;
    assert_eq!(p.names("mods"), ["k-9.jar", "u-3.jar", "x-3.jar.disabled"]);
}

// 이미 있는 zip에 파일 하나를 더한다
fn write_zip_more(path: &Path, rel: &str, body: Vec<u8>) {
    let mut z = zip::ZipWriter::new_append(std::fs::OpenOptions::new().read(true).write(true).open(path).unwrap()).unwrap();
    z.start_file(rel, zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(&body).unwrap();
    z.finish().unwrap();
}

// 모드팩이 따로 받으라고 적은 파일(checker)도 꺼 두었으면 다시 받지 않는다
#[tokio::test]
async fn switched_off_checker_file_is_not_fetched_again() {
    let p = Pack::with_old("offchk", &[], &[]);
    p.set_track(json!({ "files": [], "checker": ["mods/c-2.jar"], "overrides": [] }));
    p.put("mods/c-2.jar.disabled", b"c");
    p.repack_v(false, &[], &[]);
    write_zip_more(&p.zip, OVER_CHECKER, checker_list());
    p.update_ok().await;
    assert!(p.line(FETCHING).is_none(), "꺼 둔 파일을 다시 받으려고 해요");
    assert_eq!((p.names("mods"), p.track()["checker"].clone()), (vec!["c-2.jar.disabled".to_string()], json!(["mods/c-2.jar"])));
    assert!(manual::pending(&p.dir()).is_empty());
}

// A3: 직접 받아 넣은 모드를 끄거나, 지우거나, 새 버전으로 바꾸면 다운로드 폴더에 옛 파일이 있어도 다시 넣지 않는다
#[tokio::test]
async fn hand_downloaded_mod_does_not_come_back() {
    let p = Pack::with_old("handback", &[], &[]);
    let dl = p.dir().with_file_name(format!("{}-dl", p.id));
    std::fs::create_dir_all(&dl).unwrap();
    let old = |id: &str| jar_v(false, &[id], "1.0", "");
    let item = |name: &str, body: &[u8]| json!({ "name": name, "folder": "mods", "url": "https://www.curseforge.com/x/files/1", "sha1": sha(body), "size": body.len() });
    let ids = ["offm", "gone", "raised"];
    let list: Vec<Value> = ids.iter().map(|i| item(&format!("{i}-1.jar"), &old(i))).collect();
    for i in ids {
        std::fs::write(dl.join(format!("{i}-1.jar")), old(i)).unwrap();
    }
    let import = || manual::import_from(&p.dir(), &dl, true, Some(&p.id));
    let mods = |f: &str| p.dir().join("mods").join(f);
    // before: 이 칸(done)이 생기기 전의 목록. 넣은 파일이 이미 폴더에 있고, 사용자가 모드를 바꾸는 명령이 인스턴스를 잡을 때 기억한다
    for before in [false, true] {
        for n in p.names("mods") {
            std::fs::remove_file(mods(&n)).unwrap();
        }
        manual::save(&p.dir(), &[]);
        if before {
            for i in ids {
                std::fs::write(mods(&format!("{i}-1.jar")), old(i)).unwrap();
            }
            jsonfile::write_json(&p.dir().join(".mylauncher-manual.json"), &list, true).unwrap();
            drop(crate::game::server::content::lock_for_edit(&p.id).unwrap());
        } else {
            manual::save(&p.dir(), &list);
            assert_eq!(import().imported.len(), 3);
        }
        std::fs::rename(mods("offm-1.jar"), mods("offm-1.jar.disabled")).unwrap();
        std::fs::remove_file(mods("gone-1.jar")).unwrap();
        std::fs::remove_file(mods("raised-1.jar")).unwrap();
        std::fs::write(mods("raised-2.jar"), jar_v(false, &["raised"], "2.0", "")).unwrap();
        assert!(manual::pending(&p.dir()).is_empty(), "before={before}: {:?}", manual::pending(&p.dir()));
        assert!(import().imported.is_empty());
        assert_eq!(p.names("mods"), ["offm-1.jar.disabled", "raised-2.jar"]);
    }
    let _ = std::fs::remove_dir_all(&dl);
}

// A3: 모드팩 업데이트 뒤 새 버전을 직접 받아 넣을 때도, 꺼 둔 모드는 꺼진 채로, 사용자가 올려 둔 모드는 둘이 되지 않게
#[tokio::test]
async fn new_hand_file_respects_the_users_copy() {
    let p = Pack::with_old("handnew", &[], &[]);
    let dl = p.dir().with_file_name(format!("{}-dl", p.id));
    std::fs::create_dir_all(&dl).unwrap();
    let v = |id: &str, n: &str| jar_v(false, &[id], n, "");
    let item = |name: &str, body: &[u8]| json!({ "name": name, "folder": "mods", "sha1": sha(body), "size": body.len() });
    p.put("mods/off-1.jar.disabled", &v("offm", "1.0"));
    p.put("mods/raised-9.jar", &v("raised", "9.0"));
    for (f, id) in [("off-2.jar", "offm"), ("raised-2.jar", "raised")] {
        std::fs::write(dl.join(f), v(id, "2.0")).unwrap();
    }
    manual::save(&p.dir(), &[item("off-2.jar", &v("offm", "2.0")), item("raised-2.jar", &v("raised", "2.0"))]);
    let o = manual::import_with(&p.dir(), &dl, true, Some(&p.id), fake_trash);
    assert_eq!((o.imported, o.skipped, p.names("trashed")), (vec!["off-2.jar".to_string()], vec!["raised-2.jar".to_string()], vec!["off-1.jar.disabled".to_string()]));
    assert_eq!(p.names("mods"), ["off-2.jar.disabled", "raised-9.jar"]);
    assert!(manual::pending(&p.dir()).is_empty());
    let _ = std::fs::remove_dir_all(&dl);
}
