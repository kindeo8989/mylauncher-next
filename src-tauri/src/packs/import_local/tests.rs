use super::*;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mylauncher-import-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn fake_cf(home: &Path, name: &str, loader: &str, pack: bool) -> PathBuf {
    let d = home.join("curseforge/minecraft/Instances").join(name);
    let mut j = json!({
        "name": name, "gameVersion": "1.20.1", "baseModLoader": { "name": loader },
        "installedAddons": [
            { "addonID": 11, "fileNameOnDisk": "pack-mod.jar", "modFolderPath": "C:\\x\\mods" },
            { "addonID": 99, "fileNameOnDisk": "mine.jar", "modFolderPath": "C:\\x\\mods" }
        ],
        "isMemoryOverride": true, "allocatedMemory": 6144,
    });
    if pack {
        j["projectID"] = json!(1229700);
        j["fileID"] = json!(9272906);
        j["installedModpack"] = json!({ "name": "큰 모드팩" });
        j["manifest"] = json!({ "version": "v1.2", "name": "큰 모드팩", "files": [{ "projectID": 11, "fileID": 5 }] });
    }
    put(&d.join("minecraftinstance.json"), &j.to_string());
    put(&d.join("mods/pack-mod.jar"), "a");
    put(&d.join("mods/mine.jar"), "bb");
    put(&d.join("config/x.toml"), "ccc");
    put(&d.join("saves/World1/level.dat"), "world");
    put(&d.join("logs/latest.log"), "log");
    put(&d.join("crash-reports/c.txt"), "crash");
    put(&d.join("options.txt"), "o");
    d
}

fn fake_prism(appdata: &Path, name: &str) -> PathBuf {
    let d = appdata.join("PrismLauncher/instances").join(name);
    put(&d.join("instance.cfg"), &format!("InstanceType=OneSix\nname={name}\nManagedPack=true\nManagedPackType=modrinth\nManagedPackID=AANobbMI\nManagedPackVersionID=4F2KabcD\nManagedPackVersionName=1.0\nOverrideMemory=true\nMaxMemAlloc=5000\n"));
    put(&d.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.172"}],"formatVersion":1}"#);
    put(&d.join(".minecraft/mods/a.jar"), "a");
    put(&d.join(".minecraft/saves/W/level.dat"), "w");
    d
}

#[test]
fn splits_curseforge_loader_names() {
    assert_eq!(split_cf_loader("forge-47.2.0", "1.20.1"), ("forge".into(), "47.2.0".into()));
    assert_eq!(split_cf_loader("neoforge-20.4.1", "1.20.4"), ("neoforge".into(), "20.4.1".into()));
    assert_eq!(split_cf_loader("fabric-0.15.7-1.20.1", "1.20.1"), ("fabric".into(), "0.15.7".into()));
    assert_eq!(split_cf_loader("quilt-0.20.0-1.20.1", "1.20.1"), ("quilt".into(), "0.20.0".into()));
    assert_eq!(split_cf_loader("cauldron-1.2", "1.20.1").0, "vanilla");
    assert_eq!(split_cf_loader("", "1.20.1").0, "vanilla");
}

#[test]
fn reads_curseforge_instance() {
    let home = temp("cf");
    let d = fake_cf(&home, "내 팩", "forge-47.2.0", true);
    let c = read_curseforge(&d).unwrap();
    assert_eq!((c.mc.as_str(), c.loader.as_str(), c.loader_version.as_str()), ("1.20.1", "forge", "47.2.0"));
    assert!(c.why.is_empty());
    let p = c.pack.unwrap();
    assert_eq!((p.provider.as_str(), p.project_id.as_str(), p.version_id.as_str(), p.version_name.as_str()), ("curseforge", "1229700", "9272906", "v1.2"));
    // 모드팩이 넣은 것만 적는다: 직접 넣은 mine.jar는 뺀다
    assert_eq!(c.tracked.unwrap(), vec!["mods/pack-mod.jar".to_string()]);
    assert_eq!(c.max_ram, Some(6144));
    // 모드팩이 아닌 인스턴스
    let d2 = fake_cf(&home, "직접", "fabric-0.15.7-1.20.1", false);
    let c2 = read_curseforge(&d2).unwrap();
    assert!(c2.pack.is_none() && c2.tracked.is_none());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn unknown_loader_or_version_blocks_import() {
    let home = temp("bad");
    let d = home.join("curseforge/minecraft/Instances/x");
    put(&d.join("minecraftinstance.json"), r#"{"name":"x","gameVersion":"","baseModLoader":null}"#);
    let c = read_curseforge(&d).unwrap();
    assert!(!c.why.is_empty());
    let d = home.join("curseforge/minecraft/Instances/y");
    put(&d.join("minecraftinstance.json"), r#"{"name":"y","gameVersion":"1.20.1","baseModLoader":{"name":"forge-"}}"#);
    assert!(!read_curseforge(&d).unwrap().why.is_empty());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn reads_prism_instance_with_managed_pack() {
    let appdata = temp("prism");
    let d = fake_prism(&appdata, "프리즘 팩");
    let c = read_prism(&d).unwrap();
    assert_eq!((c.mc.as_str(), c.loader.as_str(), c.loader_version.as_str()), ("1.21.1", "neoforge", "21.1.172"));
    assert!(c.game_dir.ends_with(".minecraft"));
    let p = c.pack.unwrap();
    assert_eq!((p.provider.as_str(), p.project_id.as_str()), ("modrinth", "AANobbMI"));
    assert_eq!(c.max_ram, Some(5000));
    let _ = std::fs::remove_dir_all(appdata);
}

#[test]
fn reads_modrinth_db_and_legacy_profile() {
    let appdata = temp("mr");
    let root = appdata.join("ModrinthApp");
    std::fs::create_dir_all(root.join("profiles/Pack One/mods")).unwrap();
    put(&root.join("profiles/Pack One/mods/a.jar"), "a");
    {
        let conn = rusqlite::Connection::open(root.join("app.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE profiles (path TEXT NOT NULL, install_stage TEXT NOT NULL, name TEXT NOT NULL, game_version TEXT NOT NULL, mod_loader TEXT NOT NULL, mod_loader_version TEXT NULL, linked_project_id TEXT NULL, linked_version_id TEXT NULL, override_mc_memory_max INTEGER NULL);
             INSERT INTO profiles VALUES ('Pack One','installed','Pack One','1.20.1','forge','1.20.1-47.2.0','AANobbMI','4F2KabcD',4096);
             INSERT INTO profiles VALUES ('../evil','installed','Evil','1.20.1','forge','47.2.0',NULL,NULL,NULL);",
        )
        .unwrap();
    }
    // 옛 방식: 폴더에 profile.json만
    put(&root.join("profiles/Old/profile.json"), r#"{"metadata":{"name":"Old","game_version":"1.19.2","loader":"fabric","loader_version":{"id":"0.14.9"}}}"#);
    let scan = scan_defaults(&appdata, &appdata); // home은 쓰이지 않는다
    let names: Vec<&str> = scan.items.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"Pack One") && names.contains(&"Old"), "{names:?}");
    assert!(!names.contains(&"Evil"), "폴더 밖을 가리키는 경로는 거른다");
    let one = scan.items.iter().find(|c| c.name == "Pack One").unwrap();
    assert_eq!((one.loader.as_str(), one.loader_version.as_str()), ("forge", "47.2.0")); // 앞의 마인크래프트 버전을 뗀다
    assert_eq!(one.pack.as_ref().unwrap().version_id, "4F2KabcD");
    assert_eq!(one.max_ram, Some(4096));
    assert!(one.why.is_empty());
    assert_eq!(scan.items.iter().find(|c| c.name == "Old").unwrap().loader, "fabric");
    // 원본 db는 그대로, 임시 복사본은 남지 않는다
    assert!(root.join("app.db").is_file());
    assert!(std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(&format!("mylauncher-import-db-{}", std::process::id()))));
    let _ = std::fs::remove_dir_all(appdata);
}

#[test]
fn copy_skips_launcher_files_and_saves_and_leaves_source_untouched() {
    let home = temp("copy");
    let src = fake_cf(&home, "복사", "forge-47.2.0", true);
    let snapshot = |d: &Path| {
        let mut v = vec![];
        let mut stack = vec![d.to_path_buf()];
        while let Some(p) = stack.pop() {
            for e in std::fs::read_dir(&p).unwrap().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    stack.push(e.path());
                } else {
                    v.push((e.path(), m.len(), m.modified().unwrap()));
                }
            }
        }
        v.sort();
        v
    };
    let before = snapshot(&src);
    // 월드 제외
    let dst = home.join("out-nosaves");
    let stats = copy_game(&src, &dst, false, &|| false, &|_, _| {}).unwrap();
    assert!(dst.join("mods/mine.jar").is_file() && dst.join("config/x.toml").is_file() && dst.join("options.txt").is_file());
    assert!(!dst.join("saves").exists() && !dst.join("logs").exists() && !dst.join("crash-reports").exists() && !dst.join("minecraftinstance.json").exists());
    assert_eq!(stats.files, 4);
    // 월드 포함
    let dst2 = home.join("out-saves");
    copy_game(&src, &dst2, true, &|| false, &|_, _| {}).unwrap();
    assert!(dst2.join("saves/World1/level.dat").is_file());
    // 원본은 파일 수·크기·수정 시각이 그대로
    assert_eq!(before, snapshot(&src));
    let _ = std::fs::remove_dir_all(home);
}

// 다른 런처의 게임이 월드를 열어 두었을 때처럼 session.lock을 잠가 둔다 (열리지만 읽기·복사는 실패한다)
#[test]
fn open_world_does_not_stop_the_copy() {
    let home = temp("lock");
    let src = fake_cf(&home, "켜 둔 월드", "forge-47.2.0", false);
    let lock = src.join("saves/World1/session.lock");
    put(&lock, "lock");
    let held = std::fs::OpenOptions::new().read(true).write(true).open(&lock).unwrap();
    held.lock().unwrap();
    assert!(std::fs::copy(&lock, home.join("x")).is_err(), "이 시험은 복사가 안 되는 파일이 있어야 한다");
    let dst = home.join("out");
    copy_game(&src, &dst, true, &|| false, &|_, _| {}).unwrap();
    assert!(dst.join("saves/World1/level.dat").is_file() && !dst.join("saves/World1/session.lock").exists());
    drop(held);
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn copy_can_be_cancelled() {
    let home = temp("cancel");
    let src = fake_cf(&home, "취소", "forge-47.2.0", false);
    let dst = home.join("out");
    let r = copy_game(&src, &dst, true, &|| true, &|_, _| {});
    assert!(r.is_err());
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn links_are_not_followed() {
    let home = temp("link");
    let src = fake_cf(&home, "링크", "forge-47.2.0", false);
    let outside = home.join("outside");
    put(&outside.join("secret.txt"), "비밀");
    // 정션(폴더 연결)을 만든다: mklink /J
    let junction = src.join("mods").join("linked");
    let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&junction).arg(&outside).output().map(|o| o.status.success()).unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_dir_all(home);
        return; // 이 환경에서 연결을 못 만들면 건너뛴다
    }
    let dst = home.join("out");
    copy_game(&src, &dst, true, &|| false, &|_, _| {}).unwrap();
    assert!(!dst.join("mods/linked").exists());
    assert!(outside.join("secret.txt").is_file()); // 원본(연결 대상)도 그대로
    let _ = std::fs::remove_dir_all(src.join("mods").join("linked")); // 연결만 지운다 (대상은 지우지 않는다)
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn pick_folder_accepts_one_instance_or_a_parent() {
    let home = temp("pick");
    let d = fake_cf(&home, "하나", "forge-47.2.0", false);
    fake_cf(&home, "둘", "forge-47.2.0", false);
    assert_eq!(scan_picked(&d).items.len(), 1);
    assert_eq!(scan_picked(&home.join("curseforge/minecraft/Instances")).items.len(), 2);
    let appdata = temp("pick2");
    fake_prism(&appdata, "p");
    assert_eq!(scan_picked(&appdata.join("PrismLauncher/instances/p")).items.len(), 1);
    assert_eq!(scan_picked(&appdata.join("PrismLauncher/instances")).items.len(), 1);
    assert!(scan_picked(&home.join("curseforge")).items.is_empty());
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(appdata);
}

#[test]
fn keys_are_stable_and_path_free() {
    let k = key_of(Path::new("C:\\A\\B"));
    assert_eq!(k.len(), 16);
    assert_eq!(k, key_of(Path::new("c:/a/b/")));
    assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
}

// 이 PC에 실제 CurseForge 앱이 있으면 읽기만 해서 확인한다 (평소엔 건너뜀)
#[test]
#[ignore]
fn live_scan_real_launchers() {
    let (home, appdata) = (env_dir("USERPROFILE").unwrap(), env_dir("APPDATA").unwrap());
    let scan = scan_defaults(&home, &appdata);
    for c in &scan.items {
        println!(
            "{} | {} | {} {} {} | pack={:?} | tracked={:?} | why={}",
            c.source,
            c.name,
            c.mc,
            c.loader,
            c.loader_version,
            c.pack.as_ref().map(|p| &p.title),
            c.tracked.as_ref().map(|t| t.len()),
            c.why
        );
    }
    println!("failed: {:?}", scan.failed);
    assert!(!scan.items.is_empty());
    // 속도: 목록 만들기(크기 재기)와, 가장 큰 인스턴스를 임시 폴더로 복사 (원본은 읽기만)
    let (n, big) = (scan.items.len(), scan.items.iter().max_by_key(|c| count_mods(&c.game_dir)).cloned().unwrap());
    let t = std::time::Instant::now();
    let _ = publish(scan);
    println!("목록 만들기: {n}개, {:?}", t.elapsed());
    let dst = std::env::temp_dir().join(format!("mylauncher-live-copy-{}", std::process::id()));
    let t = std::time::Instant::now();
    let st = copy_game(&big.game_dir, &dst, false, &|| false, &|_, _| {}).unwrap();
    println!("복사: {} (파일 {}개, {}MB) {:?}", big.name, st.files, st.bytes / 1_048_576, t.elapsed());
    let _ = std::fs::remove_dir_all(&dst);
}

// 화면이 "이름: 못 한 것"으로 붙이므로 하나만 골랐을 때는 이름을 또 적지 않는다
#[test]
fn done_words_name_each_thing_once() {
    let e = |n: &str, t: &str| (n.to_string(), t.to_string());
    assert_eq!(done_words(1, "가", 1, &[]), ("가".into(), None));
    assert_eq!(done_words(1, "가", 1, &[e("가", "파일은 가져왔어요.")]), ("가".into(), Some("파일은 가져왔어요.".into())));
    assert_eq!(done_words(2, "가", 1, &[e("나", "가져오지 못했어요.")]), ("인스턴스 1개".into(), Some("나: 가져오지 못했어요.".into())));
    assert_eq!(done_words(2, "가", 2, &[e("가", "x"), e("나", "y")]), ("인스턴스 2개".into(), Some("가: x / 나: y".into())));
}

// 원본은 건드리지 않으므로, 흔적을 찾았을 때만 원래 런처에서도 지우라고 알린다. 화면(packResult.ts)은 "지워 주세요"를 보고 할 일로 보인다
#[test]
fn origin_note_only_when_something_was_found() {
    assert_eq!(origin_note(&[]), None);
    assert!(origin_note(&["가".into()]).is_some_and(|n| n.contains("'가'") && n.ends_with("지워 주세요.")));
    assert!(origin_note(&["가".into(), "나".into()]).is_some_and(|n| n.contains("'가', '나'")));
}
