// 모드팩을 처음부터 끝까지 실제 서버에서 받아 보는 시험 (평소엔 건너뜀). 받은 파일은 임시 폴더에만 두고 끝나면 지운다.
//   MYLAUNCHER_USER_DATA=임시폴더 cargo test live_modpack_modrinth -- --ignored --nocapture
//   MYLAUNCHER_USER_DATA=임시폴더 cargo test live_modpack_curseforge -- --ignored --nocapture   (CurseForge 열쇠가 있을 때만 돈다)
use super::{curseforge, modrinth, read_zip_json};
use crate::game::download::{download_all, download_curseforge, DlFile};
use tokio_util::sync::CancellationToken;

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("mln-live-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn total_size(dir: &std::path::Path) -> (usize, u64) {
    let (mut n, mut bytes) = (0, 0);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let m = e.metadata().unwrap();
            if m.is_dir() {
                stack.push(e.path());
            } else {
                n += 1;
                bytes += m.len();
            }
        }
    }
    (n, bytes)
}

// Modrinth 모드팩(Fabulously Optimized): .mrpack 받기 → 파일 목록 → 모든 파일 받기 (지문 확인 포함)
#[tokio::test]
#[ignore]
async fn live_modpack_modrinth() {
    let d = temp_dir("modrinth");
    let vs = modrinth::versions("1KVo5zza").await.unwrap();
    let version = vs[0]["id"].as_str().unwrap();
    println!("Fabulously Optimized {} (mc {})", vs[0]["number"], vs[0]["mc"]);
    let a = modrinth::archive(version, &d).await.unwrap();
    let log = |t: &str| println!("{t}");
    download_all(vec![a.file.clone()], "모드팩 받는 중", true, CancellationToken::new(), &log).await.unwrap();
    let index = read_zip_json(&a.file.path, "modrinth.index.json").unwrap().expect("modrinth.index.json");
    let plan = modrinth::parse_index(&index).unwrap();
    println!("로더 {} {} / mc {} / 파일 {}개", plan.loader, plan.loader_version, plan.mc, plan.files.len());
    let files: Vec<DlFile> = plan.files.iter().map(|f| DlFile { url: f.url.clone(), path: d.join("mods").join(super::safe_rel(&f.rel).unwrap()), sha1: f.sha1.clone(), size: f.size }).collect();
    download_all(files.clone(), "모드 받는 중", true, CancellationToken::new(), &log).await.unwrap();
    for f in &files {
        assert!(f.path.is_file(), "받지 못함: {}", f.url);
        assert_eq!(crate::game::download::sha1_file(&f.path), f.sha1, "지문 다름: {}", f.url);
    }
    let (n, bytes) = total_size(&d);
    println!("받은 파일 {n}개(모드팩 zip 포함), {:.1}MB", bytes as f64 / 1_048_576.0);
    let _ = std::fs::remove_dir_all(&d);
}

// CurseForge 모드팩: 열쇠가 없으면 건너뛴다. 검색 첫 모드팩의 최신 파일 zip + 모드 파일 일부를 받는다.
#[tokio::test]
#[ignore]
async fn live_modpack_curseforge() {
    if curseforge::key().is_none() {
        println!("CurseForge 열쇠가 없어 건너뜀");
        return;
    }
    let d = temp_dir("curseforge");
    let r = curseforge::search("", 0, &super::Filters::default()).await.unwrap();
    let project = r["hits"][0]["id"].as_str().unwrap().to_string();
    println!("모드팩 {} ({project})", r["hits"][0]["title"]);
    let vs = curseforge::versions(&project).await.unwrap();
    let file_id = vs[0]["id"].as_str().map(String::from).unwrap_or_else(|| vs[0]["id"].to_string());
    let a = curseforge::archive(&project, &file_id, &d).await.unwrap();
    let log = |t: &str| println!("{t}");
    if a.blocked {
        println!("만든 사람이 받기를 막은 모드팩이라 zip 받기는 건너뜀(CDN 경로)");
    }
    download_curseforge(vec![a.file.clone()], "모드팩 받는 중", CancellationToken::new(), &log).await.unwrap();
    let manifest = read_zip_json(&a.file.path, "manifest.json").unwrap().expect("manifest.json");
    let plan = curseforge::plan(&manifest, &log).await.unwrap();
    println!("파일 {}개, 직접 받을 것 {}개", plan.files.len(), plan.manual.len());
    // 전부 받으면 너무 오래 걸려 앞의 30개만 받는다
    let files: Vec<DlFile> = plan.files.iter().take(30).map(|f| DlFile { url: f.url.clone(), path: d.join(super::safe_rel(&f.rel).unwrap()), sha1: f.sha1.clone(), size: f.size }).collect();
    download_curseforge(files.clone(), "모드 받는 중", CancellationToken::new(), &log).await.unwrap();
    assert!(files.iter().all(|f| f.path.is_file()));
    let (n, bytes) = total_size(&d);
    println!("받은 파일 {n}개, {:.1}MB", bytes as f64 / 1_048_576.0);
    let _ = std::fs::remove_dir_all(&d);
}

// CurseForge 파일 받기 주소가 열쇠 없이도 허용 목록 안에서 리다이렉트를 따라가 받아지는지 (공개 파일 하나, 서버가 막으면 건너뜀)
#[tokio::test]
#[ignore]
async fn live_curseforge_public_file() {
    let d = temp_dir("cf-public");
    // JEI 1.20.1 (공개 CDN 주소, 지문 없이 → 믿을 서버 + 리다이렉트 검사만 지난다)
    let f = DlFile { url: "https://edge.forgecdn.net/files/4712/568/jei-1.20.1-forge-15.3.0.4.jar".into(), path: d.join("jei.jar"), sha1: None, size: None };
    match download_all(vec![f.clone()], "공개 파일", false, CancellationToken::new(), &|_| {}).await {
        Ok(()) => println!("받음 {} bytes", std::fs::metadata(&f.path).unwrap().len()),
        Err(e) => println!("받지 못함(서버가 열쇠 없이 막았을 수 있음): {e}"),
    }
    let _ = std::fs::remove_dir_all(&d);
}

// 모드팩 설치·업데이트를 앱과 같은 코드(run)로 끝까지 해 보고 단계별 시간을 본다. 게임·Java·모드 로더까지 받는다(수 GB일 수 있음).
// 같은 폴더로 다시 돌리면 "두 번째 설치"가 되고, BENCH_TARGET에 인스턴스 id를 주면 "업데이트"가 된다. 폴더는 지우지 않는다.
// 업데이트 시간: 옛 버전을 먼저 설치하고(인스턴스 id는 bench), 같은 폴더에서 새 버전 id와 BENCH_TARGET=bench로 한 번 더 돌린다.
//   MYLAUNCHER_USER_DATA=임시폴더 BENCH_MODRINTH=버전id [BENCH_TARGET=인스턴스id] cargo test live_install_timing -- --ignored --nocapture
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_install_timing() {
    assert!(std::env::var_os("MYLAUNCHER_USER_DATA").is_some(), "MYLAUNCHER_USER_DATA를 임시 폴더로 정해 주세요");
    let version_id = std::env::var("BENCH_MODRINTH").expect("BENCH_MODRINTH(모드팩 버전 id)를 정해 주세요");
    let req = super::Request { source: super::Source::Modrinth { version_id }, title: Some("bench".into()), icon: None, target: std::env::var("BENCH_TARGET").ok() };
    let started = std::time::Instant::now();
    let log = |t: &str| {
        // 1초마다 나오는 진행률 줄은 빼고 본다
        if !t.contains("%") {
            println!("[{:7.1}] {t}", started.elapsed().as_secs_f32());
        }
    };
    let r = super::run::run(req, &Default::default(), &log, &|_, _| {}).await.unwrap();
    println!("결과: {} / 직접 받을 파일 {}개 / 게임 {}", r["instanceId"], r["manual"].as_array().map_or(0, Vec::len), r["gameNote"]);
    // 끝난 뒤 확인: 새 로더와 version_id, 열리지 않는 jar가 없는지
    let inst = crate::game::instance::read(r["instanceId"].as_str().unwrap()).unwrap();
    println!("인스턴스: {} · {} {} · version_id {:?}", inst.mc_version, inst.loader, inst.loader_version, inst.version_id);
    let meta = crate::game::library::meta_dir();
    let (mut jars, mut broken, mut stack) = (0, vec![], vec![crate::game::instance::dir_of(&inst.id).join("mods"), meta.join("libraries"), meta.join("versions")]);
    while let Some(d) = stack.pop() {
        for p in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "jar") {
                jars += 1;
                if !std::fs::File::open(&p).is_ok_and(|f| zip::ZipArchive::new(f).is_ok()) {
                    broken.push(p);
                }
            }
        }
    }
    println!("jar {jars}개 중 깨진 것 {}개 {broken:?}", broken.len());
    assert!(crate::game::install::is_installed(&meta, &inst) && broken.is_empty());
}
