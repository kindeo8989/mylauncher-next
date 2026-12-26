// 모드 로더를 진짜 서버에서 받아 설치해 보는 시험 (평소엔 건너뜀). 에셋은 받지 않는다. 시험용 데이터 폴더 안에만 쓰고 끝나면 지운다.
//   MYLAUNCHER_USER_DATA=임시폴더 cargo test live_client_loader -- --ignored --nocapture --test-threads=1
use super::*;
use std::collections::BTreeMap;
use std::sync::Mutex;

struct Live {
    meta: PathBuf,
    lines: Mutex<Vec<String>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.meta);
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_type().unwrap().is_dir() {
            files(&e.path(), out);
        } else {
            out.push(e.path());
        }
    }
}

impl Live {
    fn new(name: &str) -> Live {
        assert!(std::env::var_os("MYLAUNCHER_USER_DATA").is_some(), "MYLAUNCHER_USER_DATA를 임시 폴더로 정해 주세요");
        let meta = crate::core::paths::user_data().join(format!("live-{name}-{}", std::process::id())).join("meta");
        std::fs::create_dir_all(&meta).unwrap();
        Live { meta, lines: Default::default() }
    }

    fn log(&self, t: &str) {
        if !t.contains('%') {
            println!("  {t}");
        }
        self.lines.lock().unwrap().push(t.to_string());
    }

    // 본체 jar·라이브러리와 Java를 준비한다
    async fn prepare(&self, mc: &str) -> PathBuf {
        let (go, log) = (CancellationToken::new(), |t: &str| self.log(t));
        let version = ensure_version_json(&self.meta, mc, false, &go, &log).await.unwrap();
        download::download_all(core_files(&self.meta, mc, &version).unwrap(), STAGE_GAME, true, go.clone(), &log).await.unwrap();
        let (component, need) = java_requirement(&version);
        crate::game::java::ensure_java(None, &component, need, false, go, &log).await.unwrap().java
    }

    async fn install(&self, loader: &str, mc: &str, lv: &str, java: &Path, verify: bool, cancel: &CancellationToken) -> Result<String, String> {
        println!("== {loader} {mc} {lv} (검사 {verify})");
        self.lines.lock().unwrap().clear();
        let inst = Instance { mc_version: mc.into(), loader: loader.into(), loader_version: lv.into(), ..Default::default() };
        let r = install_loader(&self.meta, &inst, java, verify, cancel.clone(), &|t: &str| self.log(t)).await;
        // 퍼센트는 뒤로 가지 않는다
        let percents: Vec<u8> = self.lines.lock().unwrap().iter().filter_map(|l| l.split_once("... ")?.1.split_once('%')?.0.parse().ok()).collect();
        assert!(percents.is_sorted(), "{percents:?}");
        r
    }

    fn said(&self, what: &str) -> bool {
        self.lines.lock().unwrap().iter().any(|l| l.contains(what))
    }

    // meta의 모든 파일(런처 것은 빼고)의 지문
    fn snapshot(&self) -> BTreeMap<PathBuf, String> {
        let mut all = vec![];
        files(&self.meta, &mut all);
        all.retain(|p| !p.starts_with(self.meta.join(".mylauncher")));
        let sums = crate::core::system::par_map(&all, |p| download::sha1_file(p).unwrap());
        all.into_iter().zip(sums).collect()
    }

    fn stage_is_empty(&self) -> bool {
        std::fs::read_dir(self.meta.join(".mylauncher").join("stage")).unwrap().next().is_none()
    }

    fn srg(&self) -> PathBuf {
        let mut all = vec![];
        files(&self.meta.join("libraries"), &mut all);
        all.into_iter().find(|p| p.to_string_lossy().ends_with("-srg.jar")).unwrap()
    }

    // 끝난 설치가 멀쩡한지: 표시(있어야 할 파일이 모두 있을 때만 생긴다), 모든 jar·zip의 내용, 남은 임시 폴더 경로
    fn check(&self, loader: &str, mc: &str, lv: &str, vid: &str) {
        assert!(version_json(&self.meta, vid).is_file());
        assert!(self.meta.join(format!(".mylauncher/installed/{loader}-{mc}-{lv}.json")).is_file(), "있어야 할 파일이 빠졌다");
        assert!(self.stage_is_empty());
        let mut all = vec![];
        files(&self.meta.join("libraries"), &mut all);
        files(&self.meta.join("versions"), &mut all);
        let traces = [r".mylauncher\stage", ".mylauncher/stage", r".mylauncher\\stage"];
        let traced = |b: &[u8]| traces.iter().any(|t| b.windows(t.len()).any(|w| w == t.as_bytes()));
        let zips = crate::core::system::par_map(&all, |p| {
            let bytes = std::fs::read(p).unwrap();
            assert!(!traced(&bytes), "임시 폴더 경로가 남음: {}", p.display());
            if !p.extension().is_some_and(|e| e == "jar" || e == "zip") {
                return 0;
            }
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            for i in 0..zip.len() {
                let mut b = vec![];
                std::io::Read::read_to_end(&mut zip.by_index(i).unwrap(), &mut b).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                // 처리 단계가 만든 jar 안에도 경로가 남지 않았는지 (다른 jar까지 보면 느리다)
                assert!(!p.to_string_lossy().contains("client") || !traced(&b), "임시 폴더 경로가 남음: {}", p.display());
            }
            1
        });
        println!("  확인: {vid} 파일 {}개, zip {}개 모두 정상", all.len(), zips.iter().sum::<i32>());
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_client_loader_install() {
    let go = CancellationToken::new();
    // 둘째 버전은 같은 마인크래프트의 다른 로더 버전: 같이 쓰는 파일(-srg.jar)을 건드리지 않고, 첫 버전의 표시도 계속 맞아야 한다
    for (loader, mc, lv, second) in [("forge", "1.20.1", "47.4.0", Some("47.4.20")), ("neoforge", "1.21.1", "21.1.172", Some("21.1.200")), ("forge", "1.12.2", "14.23.5.2860", None)] {
        let l = Live::new(&format!("{loader}-{mc}"));
        let java = l.prepare(mc).await;
        let vid = l.install(loader, mc, lv, &java, false, &go).await.unwrap();
        l.check(loader, mc, lv, &vid);
        let Some(second) = second else { continue };
        let before = l.snapshot();
        let time = std::fs::metadata(l.srg()).unwrap().modified().unwrap();
        let vid2 = l.install(loader, mc, second, &java, false, &go).await.unwrap();
        l.check(loader, mc, second, &vid2);
        let after = l.snapshot();
        assert!(before.iter().all(|(p, s)| after.get(p) == Some(s)), "첫 버전의 파일이 바뀌었다");
        assert_eq!(std::fs::metadata(l.srg()).unwrap().modified().unwrap(), time);
        assert_eq!(l.install(loader, mc, lv, &java, false, &go).await.unwrap(), vid);
        assert!(l.said("이미 깔려 있어서"));
    }
}

// 처리 단계가 -srg.jar를 쓰는 도중에 취소하거나 버려도 meta의 파일은 하나도 바뀌지 않는다
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_client_loader_cancel() {
    let l = Live::new("cancel");
    let java = l.prepare("1.20.1").await;
    let go = CancellationToken::new();
    let run = |cancel: CancellationToken| {
        let (l, java) = (&l, &java);
        async move { l.install("forge", "1.20.1", "47.4.0", java, true, &cancel).await }
    };
    run(go.clone()).await.unwrap();
    let before = l.snapshot();
    let whole = std::fs::metadata(l.srg()).unwrap().len();
    let half = async || loop {
        let mut all = vec![];
        files(&l.meta.join(".mylauncher").join("stage"), &mut all);
        let size = all.iter().filter(|p| p.to_string_lossy().ends_with("-srg.jar")).filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).next().unwrap_or(0);
        if size > 0 {
            break size;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    let stop = CancellationToken::new();
    let (r, size) = tokio::join!(run(stop.clone()), async {
        let size = half().await;
        stop.cancel();
        size
    });
    assert_eq!(r.unwrap_err(), crate::game::control::CANCELLED);
    println!("취소: 임시 폴더의 srg가 {size}바이트일 때 (전체 {whole}) → meta {}개 비교", before.len());
    assert!(size < whole && l.snapshot() == before && l.stage_is_empty());
    // 같이 돌던 다른 쪽이 실패하면 이렇게 그냥 버려진다
    let size = tokio::select! {
        _ = run(go.clone()) => panic!("버리기 전에 끝났다"),
        size = half() => size,
    };
    println!("버림: 임시 폴더의 srg가 {size}바이트일 때 (전체 {whole})");
    assert!(size < whole && l.snapshot() == before);
    // 망가진 srg를 게임이 쓰는 중이면 그대로 두고 오류, 놓으면 고쳐진다. 멀쩡한 것을 쓰는 중이면 문제없이 끝난다
    use std::os::windows::fs::OpenOptionsExt;
    let hold = || std::fs::OpenOptions::new().read(true).share_mode(3).open(l.srg()).unwrap();
    let held = hold();
    run(go.clone()).await.unwrap();
    drop(held);
    std::fs::write(l.srg(), b"half").unwrap();
    let held = hold();
    println!("쓰는 중: {}", run(go.clone()).await.unwrap_err());
    assert_eq!(std::fs::read(l.srg()).unwrap(), b"half");
    drop(held);
    run(go.clone()).await.unwrap();
    assert!(l.snapshot() == before && l.stage_is_empty());
}

// 옛 Forge는 모드팩이 적은 짧은 버전으로도 설치 파일을 찾는다 (진짜 버전 글자는 뒤에 "-1.7.10" 등이 더 붙기도 한다). 옛 방식이라 설치는 거절된다.
#[tokio::test]
#[ignore]
async fn live_client_loader_old_forge() {
    let live = Live::new("old-forge");
    let versions = [
        ("1.7.10", "10.13.4.1614"),
        ("1.7.10", "10.13.4.1614-1.7.10"),
        ("1.7.10", "10.13.2.1291"),
        ("1.8", "11.14.4.1577"),
        ("1.8.9", "11.15.1.2318"),
        ("1.9", "12.16.1.1938"),
        ("1.9.4", "12.17.0.2317"),
        ("1.10.2", "12.18.3.2511"),
        ("1.12.2", "14.23.5.2847"),
    ];
    for (mc, lv) in versions {
        let e = live.install("forge", mc, lv, Path::new("java"), false, &CancellationToken::new()).await.unwrap_err();
        println!("  -> {e}");
        assert!(e.contains("아직 지원하지 않아요"), "{mc} {lv}: {e}");
        // 다른 Forge를 고르라는 말은 되는 버전이 있을 때만 (1.12.2의 14.23.5.2851부터)
        assert_eq!(e.contains("더 최신 Forge"), mc == "1.12.2", "{e}");
    }
}
