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
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p.zip).unwrap());
        let index = json!({ "formatVersion": 1, "game": "minecraft", "name": "새 버전", "files": [], "dependencies": { "minecraft": "1.20.1", "forge": new_loader } }).to_string();
        for (rel, text) in [("modrinth.index.json", index.as_str()), ("overrides/mods/a-2.jar", "new-a"), ("overrides/config/a.toml", "x=22"), ("overrides/config/z.toml", "z")] {
            z.start_file(rel, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap();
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
        run_with(req, control, &log, &announce, game).await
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
        assert_eq!(read_tracked(&self.dir()), vec!["mods/a-1.jar"]);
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
