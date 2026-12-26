use super::*;

// 게임(본체·Java·모드 로더)을 meta에 깔고 실행할 버전 이름을 돌려주는 일. instance.json은 건드리지 않는다. (시험은 인터넷이 필요 없는 가짜를 넣는다)
pub(super) type InstallGame = dyn for<'a> Fn(&'a instance::Instance, &'a RunControl, &'a (dyn Fn(&str) + Sync)) -> BoxFuture<'a, Result<String, String>> + Sync;

// 파일 하나를 휴지통으로 보내는 일 (시험은 진짜 휴지통을 쓰지 않게 다른 것을 넣는다)
pub(super) type Trash = fn(&Path) -> Result<(), String>;

// announce(id, 이름): 어느 인스턴스에 설치하는 중인지 화면에 알린다 (인스턴스 카드에 진행 막대를 그리려고).
pub(super) async fn run(req: Request, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync), announce: &(dyn Fn(&str, &str) + Sync)) -> Result<Value, String> {
    run_with(
        req,
        control,
        log,
        announce,
        &|inst, control, log| {
            Box::pin(async move {
                let java = crate::game::settings::JavaPrefs::new(&crate::game::settings::load(), inst.settings.java_path.clone());
                crate::game::prepare_game(inst, false, &java, control, log).await.map(|(_, id)| id)
            })
        },
        system::move_to_trash,
    )
    .await
}

pub(super) async fn run_with(
    req: Request,
    control: &Arc<RunControl>,
    log: &(dyn Fn(&str) + Sync),
    announce: &(dyn Fn(&str, &str) + Sync),
    install_game: &InstallGame,
    trash: Trash,
) -> Result<Value, String> {
    let cache = paths::user_data().join("pack-cache");
    // 단계마다 걸린 시간을 "시간: …" 줄로 로그에 남긴다 (어디가 느린지 보려고)
    let run_started = std::time::Instant::now();
    let took = |what: &str, t: std::time::Instant| log(&format!("시간: {what} {:.1}초", t.elapsed().as_secs_f32()));
    log("모드팩 정보를 확인하는 중...");
    // FTB는 파일 목록을 바로 주고, 나머지는 압축 파일 하나를 받아서(또는 골라서) 그 안을 읽는다.
    let (archive, direct) = match &req.source {
        Source::Modrinth { version_id } => (Some(modrinth::archive(version_id, &cache).await?), None),
        Source::CurseForge { project_id, file_id } => (Some(curseforge::archive(project_id, file_id, &cache).await?), None),
        Source::Ftb { pack_id, version_id } => (None, Some(ftb::plan(pack_id, version_id).await?)),
        Source::File(p) => (
            Some(Archive {
                file: DlFile { url: String::new(), path: p.clone(), sha1: None, size: None },
                source: PackSource { provider: "file".into(), title: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), ..Default::default() },
                keep: true,
                blocked: false,
            }),
            None,
        ),
    };
    took("모드팩 정보 확인", run_started);
    control.check()?;
    // zip: (압축 파일 경로, 끝난 뒤 남겨 둘지)
    let (mut plan, source, zip): (Plan, PackSource, Option<(PathBuf, bool)>) = match (archive, direct) {
        (_, Some((plan, source))) => (plan, source, None),
        (Some(archive), None) => {
            if !archive.keep {
                log(&format!("단계: {STAGE}"));
                let t = std::time::Instant::now();
                let file = archive.file.clone();
                if archive.blocked {
                    blocked::get_archive(&file, &control.token()).await.map_err(|e| if control.cancelled() { e } else { format!("{} ({e})", curseforge::PACK_BLOCKED) })?;
                } else if archive.source.provider == "curseforge" {
                    download::download_curseforge(vec![file], STAGE, control.token(), log).await?;
                } else {
                    download::download_all(vec![file], STAGE, true, control.token(), log).await?;
                }
                took("모드팩 압축 파일 받기", t);
            }
            let zip_path = archive.file.path.clone();
            // 모드팩 종류를 알아내고 무엇을 받을지 정한다
            let t = std::time::Instant::now();
            let zp = zip_path.clone();
            let parsed =
                tauri::async_runtime::spawn_blocking(move || -> Result<ZipPlan, String> { Ok((read_zip_json(&zp, "modrinth.index.json")?, read_zip_json(&zp, "manifest.json")?, read_mmc(&zp)?)) })
                    .await
                    .map_err(|e| e.to_string())?;
            let plan = match parsed {
                Ok((Some(index), _, _)) => modrinth::parse_index(&index),
                Ok((None, Some(manifest), _)) if manifest["manifestType"] == "minecraftModpack" => curseforge::plan(&manifest, log).await,
                Ok((None, _, Some(mmc))) => Ok(mmc),
                Ok(_) => Err("모드팩 파일이 아니에요. (.mrpack, CurseForge 모드팩 zip, 프리즘 런처에서 내보낸 zip을 불러올 수 있어요)".into()),
                Err(e) => Err(e),
            };
            took("받을 목록 만들기", t);
            match plan {
                Ok(p) => (p, archive.source.clone(), Some((zip_path, archive.keep))),
                Err(e) => {
                    if !archive.keep {
                        let _ = std::fs::remove_file(&zip_path);
                    }
                    return Err(e);
                }
            }
        }
        (None, None) => return Err("모드팩을 다시 골라 주세요.".into()),
    };
    let temp_zip = TempZip(zip.as_ref().filter(|z| !z.1).map(|z| z.0.clone())); // 도중에 멈춰도(돌아가는 길이 여럿이다) 받은 압축 파일이 남지 않게
    control.check()?;
    log(&format!("모드팩: {} · 마인크래프트 {} · {} {} · 파일 {}개", plan.name, plan.mc, plan.loader, plan.loader_version, plan.files.len() + plan.extra.len()));

    // 인스턴스를 만들거나(새로 설치) 고친다(업데이트)
    let mut source = source;
    // 모드팩 이름: 찾기 화면에서 고른 이름이 먼저다 (Modrinth 파일 안의 이름은 버전 이름일 때가 있다)
    if source.title.is_empty() {
        source.title = req.title.clone().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| plan.name.clone());
    }
    // 압축 파일의 overrides에서 풀 파일과, 모드팩이 따로 받으라고 적은 파일 (만들거나 바꾸기 전에 읽는다)
    let (over_all, mut wants) = match &zip {
        Some((zip_path, _)) => system::blocking(|| override_rels(zip_path, &plan.overrides).map(|r| (r, checker::from_zip(zip_path, &plan.overrides))))?,
        None => (vec![], vec![]),
    };
    let mut loader_changed = false; // 업데이트로 마인크래프트 버전·모드 로더가 바뀌는가 (끝에서 저장할 때 쓴다)
    let mut new_mc = false;
    let (mut inst, created) = match &req.target {
        Some(id) => {
            let mut i = instance::read(id).filter(|i| i.managed.is_none()).ok_or("업데이트할 인스턴스를 찾지 못했어요.")?;
            if i.mc_version != plan.mc || i.loader != plan.loader || i.loader_version != plan.loader_version {
                loader_changed = true;
                new_mc = i.mc_version != plan.mc;
                i.mc_version = plan.mc.clone();
                i.loader = plan.loader.clone();
                i.loader_version = plan.loader_version.clone();
                i.version_id = None; // 다음 실행 때 새 로더를 설치한다
            }
            (i, false)
        }
        None => {
            let name = req.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| plan.name.clone());
            let mut made = instance::create_with(&name, &plan.mc, &plan.loader, &plan.loader_version, None, req.icon.clone(), unfinished::begin_new)?;
            made.first_options = true; // 새로 설치한 모드팩: 처음 켤 때 기본 옵션(감도·FOV 등)을 한 번 넣는다
            (made, true)
        }
    };
    let dir = instance::dir_of(&inst.id);
    // 버전을 고정한 모드(U): 그 파일은 지우지도 바꾸지도 않고, 새 모드팩의 같은 모드 파일도 받지 않는다
    let guard = if created {
        None
    } else {
        let id = inst.id.clone();
        Some(crate::core::system::blocking(move || crate::mods::pins::pack_guard(&id))).filter(|g| !g.stems.is_empty())
    };
    if let Some(g) = &guard {
        plan.files.retain(|f| !g.covers(&f.rel));
        plan.extra.retain(|e| !g.covers(&e.file.rel));
        log(&format!("버전을 고정한 모드 {}개는 그대로 둬요: {}", g.names.len(), g.names.join(", ")));
    }
    let pinned_rel = |rel: &str| guard.as_ref().is_some_and(|g| g.covers(rel));
    wants.retain(|w| !pinned_rel(&w.rel()));
    // 압축 파일의 overrides에서 풀 모드. 버전을 고정한 모드의 것(over_pinned)은 풀지 않는다
    let (over_pinned, over_mods): (Vec<String>, Vec<String>) = override_mods(&over_all).into_iter().partition(|r| pinned_rel(r));
    // 업데이트: 이미 있던 월드·서버 목록은 사용자 것이라 받지도 풀지도 않는다. 없던 것은 넣되(made), 실패하면 다시 치운다.
    let user = if created { owned::Owned::default() } else { owned::Owned::scan(&dir) };
    let (kept, made) = user.split(plan_rels(&plan).chain(&over_all));
    if !kept.is_empty() {
        plan.files.retain(|f| !user.keeps(&f.rel));
        plan.extra.retain(|e| !user.keeps(&e.file.rel));
        log(&format!("이미 있는 월드·서버 목록은 모드팩 것으로 바꾸지 않고 그대로 뒀어요: {}", short_list(&kept)));
    }
    let skip: HashSet<String> = over_pinned.iter().chain(over_all.iter().filter(|r| user.keeps(r))).map(|r| rel_key(r)).collect();
    // 지난 버전이 넣은 파일들 (새로 만든 인스턴스는 모두 비어 있다)
    let (old, old_checker, old_over, unsure) = (read_tracked(&dir), read_tracked_checker(&dir), read_tracked_overrides(&dir), track_unsure(&dir));
    // 새 버전에 없으면 지워도 되는가: 고정한 모드·월드는 남기고, 타임머신이 담지 못하는 자리(링크 너머)도 건드리지 않는다
    let can_remove = |rel: &str| !pinned_rel(rel) && !owned::is_user_area(rel) && !beyond_link(&dir, rel);
    // 업데이트: 모드팩 설정 파일을 풀 수 없으면(폴더가 링크인 경우 등) 파일을 하나도 건드리기 전에 멈춘다
    if let (false, Some((zip_path, _))) = (created, &zip) {
        crate::core::system::blocking(|| check_overrides(zip_path, &plan.overrides, &dir, &skip))?;
    }
    // 업데이트 전 상태를 파일을 바꾸기 전에 기다려서 기록한다 (실패·취소하면 이 기록으로 되돌린다). 기록을 못 하면 파일을 건드리지 않고 멈춘다.
    // 설정에서 타임머신을 꺼 둔 경우만 되돌릴 방법 없이 계속한다 (사용자가 끈 것).
    let mut snapshot: Option<i64> = None;
    if !created {
        let id = inst.id.clone();
        log("업데이트 전 상태를 기록하는 중... (처음이면 오래 걸릴 수 있어요)");
        let t = std::time::Instant::now();
        // 타임머신이 늘 담는 폴더 밖에서 바뀔 수 있는 파일도 같이 담는다 (새로 쓸 것과, 지난 버전이 넣어서 지울 것)
        let (want_rels, pending) = (wants.iter().map(checker::Want::rel).collect::<Vec<_>>(), read_tracked_pending(&dir));
        let new = plan_rels(&plan).chain(over_all.iter().filter(|r| !skip.contains(&rel_key(r)))).chain(&want_rels);
        let gone = old.iter().chain(&old_checker).chain(old_over.iter().flatten()).chain(&pending).filter(|r| can_remove(r) && safe_rel(r).is_some_and(|p| dir.join(p).is_file()));
        let touch = outside_record(new.chain(gone));
        let taken = crate::core::system::blocking(|| crate::game::timemachine::take_before(&id, "모드팩 업데이트 전", &touch, &|| control.cancelled(), log));
        took("업데이트 전 기록(타임머신)", t);
        control.check()?; // 다른 기록을 기다리다 취소했으면 "기록하지 못해서"가 아니라 취소로 끝낸다
        match taken {
            Ok(Some(t)) => snapshot = Some(t),
            Ok(None) => log("경고: 타임머신이 꺼져 있어서, 업데이트가 실패해도 자동으로 되돌리지 못해요."),
            Err(e) => return Err(format!("업데이트 전 상태를 기록하지 못해서 업데이트를 시작하지 않았어요. ({e})")),
        }
        control.check()?; // 기록하는 동안(오래 걸릴 수 있다) 취소했으면 아직 바꾼 것이 없다
    }
    // 모드팩 파일 목록 (되돌릴 때 그대로 다시 쓴다)
    let track_before = if snapshot.is_some() { std::fs::read(dir.join(TRACK_FILE)).ok() } else { None };
    // "업데이트 중" 표시 (unfinished.rs). 지난번에 끝나지 못한 표시가 남아 있으면 그때의 기록을 이어 쓴다: 방금 남긴 기록은 이미 섞인 상태다.
    let prior = if created { None } else { unfinished::read(&dir) };
    let mark = {
        let version = |s: Option<&PackSource>| s.map(|s| s.version_name.clone()).unwrap_or_default();
        let fresh = unfinished::Mark { snapshot, started: unfinished::now_ms().max(snapshot.unwrap_or(0)), ..Default::default() };
        let base = prior.clone().unwrap_or(fresh);
        let all_made = base.made.iter().chain(&made).cloned().collect();
        unfinished::Mark { from: version(inst.source.as_ref()), to: version(Some(&source)), made: all_made, ..base }
    };
    // 실패한 업데이트를 되돌려 오류 글에 결과를 덧붙인다 (취소도 같다)
    let roll_back = |e: String| -> String {
        let drop_worlds = || {
            let left = crate::core::system::blocking(|| owned::drop_made(&dir, &made, trash));
            if !left.is_empty() {
                log(&format!("경고: 만들다 만 월드를 치우지 못했어요: {}", short_list(&left)));
            }
            let _ = unfinished::write(&dir, &unfinished::Mark { made: left, ..mark.clone() });
            // 치운 것은 잊는다 (나중에 생긴 같은 이름의 월드를 건드리지 않게)
        };
        let Some(t) = snapshot else {
            // 되돌릴 기록이 없다: 표시를 남겨 플레이가 알리게 한다. (표시가 이미 지워졌으면 모드팩은 다 바뀐 것이라 그대로 둔다)
            if unfinished::read(&dir).is_some() {
                drop_worlds();
            }
            return e;
        };
        let _ = unfinished::write(&dir, &mark); // 되돌리는 중에 꺼져도 다음에 켤 때 이어서 되돌린다
        drop_worlds();
        log("업데이트가 끝나지 못해서 업데이트 전 상태로 되돌리는 중...");
        let (root, d, tb) = (crate::game::library::root(), dir.clone(), track_before.clone());
        match crate::core::system::blocking(move || rollback_update(&root, &d, t, tb.as_deref())) {
            Ok(kept) => {
                // 이번 업데이트 전부터 섞여 있었으면 그 표시는 남긴다
                let marked = prior.as_ref().map_or_else(|| unfinished::clear(&dir), |p| unfinished::write(&dir, p));
                if let Err(e) = marked {
                    log(&format!("경고: {e}"));
                }
                log("업데이트 전 상태로 되돌렸어요.");
                let note = kept_note(&kept);
                if !note.is_empty() {
                    log(&format!("경고: 되돌리지 못한 파일: {}", kept.join(", ")));
                }
                format!("{e} (업데이트 전 상태로 되돌려 놓았어요.) {note}").trim_end().to_string()
            }
            Err(re) => {
                log(&format!("경고: {re}"));
                format!("{e} {re}")
            }
        }
    };
    announce(&inst.id, &inst.name);
    // 이미 있는 모드팩을 새 버전으로 올릴 때: 설정에서 월드 백업을 켰으면 모드를 바꾸기 전에 월드를 백업한다
    if !created && crate::game::settings::load()["backupWorlds"] == true {
        let from = inst.source.as_ref().map(|s| s.version_name.clone()).filter(|v| !v.is_empty()).unwrap_or_else(|| "이전".into());
        let to = if source.version_name.is_empty() { "새버전".to_string() } else { source.version_name.clone() };
        let token = control.token();
        let backup_dir = dir.clone();
        let t = std::time::Instant::now();
        let r = crate::core::system::blocking(|| crate::game::backup::backup_before_update(&backup_dir, &from, &to, &token, log));
        took("월드 백업", t);
        r?;
    }
    // 게임(마인크래프트 본체·Java·모드 로더)도 같이 받는다. 못 받아도 모드팩은 그대로 두고, 처음 실행할 때 이어서 받는다.
    // 새로 만든 인스턴스와 마인크래프트·모드 로더가 바뀌는 업데이트는 모드 받기와 게임 받기를 같이 한다. 게임 쪽은 인스턴스 사본만 보고 meta에만 쓰므로,
    // 모드가 실패해 되돌릴 때 instance.json은 업데이트 전 그대로다. 로더가 그대로인 업데이트는 받을 게임이 없으니 모드 다음에 확인만 한다.
    let together = created || loader_changed;
    let mux = together::Mux::new(plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).map(|f| f.size.unwrap_or(0)).sum(), GAME_WEIGHT);
    // 같이 받는 동안 진행률 줄은 하나로 합친다. 모드 쪽 줄과 게임 쪽 줄을 가로채고, 나머지 글은 그대로 기록한다.
    let mods_log = |t: &str| log(&mux.mods_line(STAGE, t));
    let game_log = |t: &str| {
        mux.note_waiting(t);
        match together::parse_percent(t) {
            Some((stage, p)) => match mux.game(&stage, p) {
                Some(line) => log(&line),
                None => log(&format!(" [게임] {t}")),
            },
            None => log(&format!(" [게임] {t}")), // 앞의 빈칸 때문에 화면의 진행 글자는 바뀌지 않는다
        }
    };
    let mods_log: &(dyn Fn(&str) + Sync) = if together { &mods_log } else { log };
    let game_inst = inst.clone();
    let game_control = control.child(); // 모드가 실패하면 게임 쪽만 멈추려고
    if together {
        log(&format!("단계: {}", together::COMBINED_STAGE)); // 퍼센트 줄보다 먼저 (뒤에 나오면 화면의 퍼센트가 지워진다)
    }
    let result_started = std::time::Instant::now();
    let mods_fut = async {
        system::blocking(|| check_space(&plan, &dir, || zip.as_ref().map_or(0, |z| override_bytes(&z.0, &plan.overrides, &skip)), &|need| system::ensure_free_space(&dir, need)))?;
        // 바꾸기 전 mods 폴더의 모드들 (꺼 둔 것·사용자가 따로 넣은 것을 알아보려고, same.rs). 지난번에 받다 만 켜진 파일은 있던 것으로 보지 않는다.
        let (mc, loader) = (inst.mc_version.clone(), inst.loader.clone());
        let before = if created { vec![] } else { system::blocking(|| before_mods(&dir, &mc, &loader)) };
        let settle = |new: &[String], known: &dyn Fn(&str) -> bool| {
            system::blocking(|| same::Settle { dir: &dir, mc: &mc, loader: &loader, before: &before, pinned: &pinned_rel, known, new_mc, trash }.run(new))
        };
        if !created {
            unfinished::write(&dir, &mark)?; // 여기부터 파일을 바꾼다
        }
        let files: Vec<DlFile> = plan.files.iter().filter_map(|f| Some(DlFile { url: f.url.clone(), path: dir.join(safe_rel(&f.rel)?), sha1: f.sha1.clone(), size: f.size })).collect();
        // 받기 전에 "이번에 새로 받을 파일"을 적어 둔다: 받다가 실패·취소돼도 다음 업데이트(다른 버전이어도)가 그 파일을 모드팩 파일로 알고 치운다. 이미 있던 파일은 적지 않는다.
        let new_rels: Vec<String> = plan_rels(&plan).chain(&over_mods).cloned().collect();
        let pending = {
            let d = dir.clone();
            tauri::async_runtime::spawn_blocking(move || mark_pending(&d, &new_rels)).await.map_err(|e| e.to_string())??
        };
        if !together {
            log(&format!("단계: {STAGE}"));
        }
        // 내 PC에 똑같은 파일이 있으면 받지 않고 복사한다
        let t = std::time::Instant::now();
        let (d, token) = (dir.clone(), control.token());
        let (files, reused) = tauri::async_runtime::spawn_blocking(move || blocked::reuse_local(files, &d, &token)).await.map_err(|e| e.to_string())?;
        took("PC의 같은 파일 찾기", t);
        control.check()?;
        if reused > 0 {
            log(&format!("PC에 있던 파일 {reused}개는 받지 않고 가져왔어요. ({:.1}초)", t.elapsed().as_secs_f32()));
        }
        let t = std::time::Instant::now();
        if plan.curseforge {
            download::download_curseforge(files, STAGE, control.token(), mods_log).await?;
        } else {
            download::download_all(files, STAGE, true, control.token(), mods_log).await?;
        }
        log(&format!("시간: 모드 파일 받기 {:.1}초", t.elapsed().as_secs_f32()));
        control.check()?;
        let t = std::time::Instant::now();
        get_extra(&mut plan, &dir, control, mods_log).await?;
        if t.elapsed().as_secs() >= 1 {
            log(&format!("시간: 막힌 파일 받기 {:.1}초", t.elapsed().as_secs_f32()));
        }
        let t = std::time::Instant::now();
        let extracted = match &zip {
            Some((zip_path, _)) => {
                mods_log("모드팩 설정 파일을 푸는 중...");
                let (zp, pre, d) = (zip_path.clone(), plan.overrides.clone(), dir.clone());
                let skip = skip.clone();
                tauri::async_runtime::spawn_blocking(move || extract_overrides_except(&zp, &pre, &d, &skip)).await.map_err(|e| e.to_string())??
            }
            None => 0,
        };
        took("설정 파일 풀기", t);
        let checker_rel: Vec<String> = wants.iter().map(checker::Want::rel).collect();
        // 예전 버전에는 있었지만 새 버전에는 없는 모드팩 파일을 지운다 (직접 넣은 파일은 건드리지 않는다)
        // 이름은 대소문자를 가리지 않고 비교한다 (윈도우에서는 같은 파일이라, 대소문자만 바뀐 새 파일을 지우게 된다)
        let now: HashSet<String> = plan.files.iter().map(|f| &f.rel).chain(&checker_rel).chain(&over_mods).map(|r| rel_key(r)).collect();
        // 직접 받을 파일로 넘어간 것도 지금 파일이 그것이면 남긴다 (다르면 치워서 새로 받게 한다)
        let by_hand: HashMap<String, manual::Item> = plan.manual.iter().filter_map(|m| serde_json::from_value::<manual::Item>(m.clone()).ok()).map(|i| (rel_key(&i.rel()), i)).collect();
        let wanted = |rel: &str| now.contains(&rel_key(rel)) || by_hand.get(&rel_key(rel)).is_some_and(|i| safe_rel(rel).is_some_and(|r| !i.differs(&dir.join(r))));
        let name_of = |rel: &str| rel.rsplit(['/', '\\']).next().unwrap_or(rel).to_string();
        let mut removed = vec![];
        let mut left: Vec<String> = vec![]; // 다른 프로그램이 쓰고 있어서 치우지 못한 옛 파일
        let mut seen = HashSet::new();
        let gone = old_checker.iter().chain(&old).chain(&pending).chain(old_over.iter().flatten());
        for gone in gone.filter(|o| seen.insert(rel_key(o)) && can_remove(o)) {
            let Some(path) = safe_rel(gone).map(|r| dir.join(r)).filter(|p| p.is_file()) else { continue };
            if wanted(gone) {
                continue;
            }
            match system::blocking(|| unfinished::remove_retry(&path)) {
                Ok(()) => removed.push(name_of(gone)),
                Err(_) => left.push(gone.clone()),
            }
        }
        if !removed.is_empty() {
            log(&format!("새 버전에 없는 모드팩 파일 {}개를 지웠어요: {}", removed.len(), short_list(&removed)));
        }
        // 지난 버전에서 사용자가 직접 받아 넣은 파일(manual.rs)은 위의 목록에 없다: 새 버전에 없으면 휴지통으로 보낸다. 사용자가 다른 파일로 바꿔 둔 것은 그대로 둔다.
        let mut hand_kept: Vec<Value> = vec![]; // 고정해서 남긴 것: 고정을 풀면 다음 업데이트가 치우게 계속 적어 둔다
        let mut hand_moved = vec![];
        for item in manual::listed(&dir) {
            let rel = item.rel();
            let path = dir.join(&rel);
            if !path.is_file() || wanted(&rel) {
                continue;
            }
            if pinned_rel(&rel) {
                hand_kept.extend(serde_json::to_value(manual::Item { kept: true, ..item }).ok());
            } else if !item.differs(&path) {
                match system::blocking(|| unfinished::trash_retry(trash, &path)) {
                    Ok(()) => hand_moved.push(item.name),
                    Err(_) => left.push(rel),
                }
            }
        }
        if !hand_moved.is_empty() {
            log(&format!("직접 받아 넣은 지난 버전 파일 {}개를 휴지통으로 옮겼어요: {}", hand_moved.len(), short_list(&hand_moved)));
        }
        // 옛 기록에는 overrides에서 푼 모드가 없어서 위에서 지우지 못한다: 이번에 푼 것과 같은 모드의 옛 파일을 modId로 찾아 휴지통으로 보낸다.
        // 짐작이라서, 기록이 생긴 다음 업데이트부터는 하지 않는다. 기록을 믿을 수 없으면(unsure) 이번에 받은 모드까지 모두 이렇게 본다.
        let same_as: Vec<String> = match (created, unsure, &old_over) {
            (true, ..) | (false, false, Some(_)) => vec![],
            (false, true, _) => plan.files.iter().map(|f| &f.rel).filter(|r| rel_key(r).starts_with("mods/")).chain(&over_mods).cloned().collect(),
            (false, false, None) => over_mods.clone(),
        };
        if unsure {
            log("모드팩 파일 목록이 정확하지 않아서, 같은 모드의 옛 파일을 모드 이름표(modId)로 찾아요.");
        }
        if !same_as.is_empty() {
            let keep = |rel: &str| now.contains(&rel_key(rel)) || by_hand.contains_key(&rel_key(rel)) || pinned_rel(rel);
            let (moved, failed): (Vec<String>, Vec<String>) =
                system::blocking(|| old_same_mods(&dir, &same_as, &keep, &inst.mc_version, &inst.loader).into_iter().partition(|f| unfinished::trash_retry(trash, &dir.join("mods").join(f)).is_ok()));
            if !moved.is_empty() {
                log(&format!("새 버전과 같은 모드의 옛 파일 {}개를 휴지통으로 옮겼어요: {}", moved.len(), short_list(&moved)));
            }
            left.extend(failed.iter().map(|f| format!("mods/{f}")).filter(|r| !left.contains(r)).collect::<Vec<_>>());
        }
        // 꺼 둔 모드는 꺼 둔 채로, 사용자가 따로 올린 모드는 모드팩 것과 하나만 남긴다
        let new_mods: Vec<String> = plan.files.iter().map(|f| &f.rel).chain(&over_mods).cloned().collect();
        let mut notes = settled_notes(settle(&new_mods, &|rel| !same_as.iter().any(|s| rel_key(s) == rel_key(rel)))?, log);
        notes.extend((!left.is_empty()).then(|| {
            let names: Vec<String> = left.iter().map(|r| name_of(r)).collect();
            log(&format!("경고: 옛 파일 {}개를 치우지 못했어요. 다음 업데이트 때 다시 치워요: {}", left.len(), short_list(&names)));
            format!("다른 프로그램이 쓰고 있어서 옛 파일 {}개를 지우지 못했어요. 게임을 켜기 전에 인스턴스 폴더에서 지워 주세요: {}", names.len(), short_list(&names[..names.len().min(3)]))
        }));
        // 고정해서 남긴 모드팩 파일도 계속 모드팩 파일로 적어 둔다 (고정을 풀면 다음 업데이트가 바꾼다)
        let is_kept = |o: &String| !now.contains(&rel_key(o)) && pinned_rel(o);
        let tracked: Vec<&String> = plan.files.iter().map(|f| &f.rel).chain(old.iter().filter(|o| is_kept(o))).collect();
        let kept_over: Vec<String> = match (&old_over, &guard) {
            (Some(o), _) => o.iter().filter(|o| is_kept(o)).cloned().collect(),
            // 옛 기록: 고정해서 풀지 않은 모드의 지금 파일을 모드팩이 푼 것으로 본다
            (None, Some(g)) => {
                let stem = crate::mods::patchnotes::stem;
                let mut v: Vec<String> = g.rels.iter().filter(|r| over_pinned.iter().any(|p| stem(p) == stem(r)) && is_kept(r) && !old.contains(r)).cloned().collect();
                v.sort();
                v
            }
            (None, None) => vec![],
        };
        let overrides: Vec<&String> = over_mods.iter().chain(&kept_over).collect();
        let mut track = json!({ "files": tracked, "checker": checker_rel, "overrides": overrides });
        if !left.is_empty() {
            track["pending"] = json!(left); // 치우지 못한 것은 다음 업데이트가 다시 치운다
        }
        jsonfile::write_json(&dir.join(TRACK_FILE), &track, false)?;
        let save_manual = |list: &[Value]| manual::save(&dir, &[list, &hand_kept].concat()); // 직접 받을 파일 목록 (없으면 지운다)
        save_manual(&plan.manual);
        // 모드를 다 바꿨으면 게임을 기다리지 않고 바로 적는다: 게임을 받는 중에 런처가 꺼져도 새 모드에 옛 로더가 남지 않고, 다음 실행 때 새 로더를 설치한다.
        // 받는 동안 사용자가 바꾼 이름·설정·꾸미기가 사라지지 않게, 디스크에서 다시 읽어 모드팩이 정하는 칸만 바꿔 쓴다.
        let recommended_ram = plan.recommended_ram.or(inst.recommended_ram.filter(|_| req.target.is_some()));
        let (mc, loader, loader_version) = (inst.mc_version.clone(), inst.loader.clone(), inst.loader_version.clone());
        instance::update(&mut inst, |c| {
            if loader_changed {
                c.mc_version = mc;
                c.loader = loader;
                c.loader_version = loader_version;
                c.version_id = None; // 게임까지 다 받으면 아래에서 적는다
            }
            c.recommended_ram = recommended_ram;
            c.source = Some(source);
            if created {
                c.first_options = true;
            }
        })?;
        // 모드·파일 목록·인스턴스 정보가 다 새 버전이다: 여기서 꺼져도 켤 수 있다
        unfinished::clear(&dir)?;
        // 모드팩이 "CurseForge에서 따로 받으세요"라고 적어 둔 파일도 받는다. 못 받아도 설치는 계속한다. (받는 중에 꺼지면 화면이 빠진 파일로 알린다: checker::missing)
        wants.retain(|w| !w.switched_off(&dir)); // 꺼 둔 것은 다시 받지 않는다
        if !wants.is_empty() {
            let t = std::time::Instant::now();
            match checker::fetch(&wants, &dir, control, mods_log).await {
                Ok((_, by_hand)) => plan.manual.extend(by_hand),
                Err(e) => {
                    control.check()?;
                    log(&format!("경고: 따로 받는 파일을 받지 못했어요. 직접 받을 파일에 적어 둘게요. ({e})"));
                    plan.manual.extend(checker::all_by_hand(&wants));
                }
            }
            save_manual(&plan.manual);
            let got: Vec<String> = wants.iter().map(checker::Want::rel).collect();
            notes.extend(settled_notes(settle(&got, &|_| true)?, log));
            took("따로 받는 파일", t);
        }
        if together {
            log(&mux.mods(100)); // 작은 파일은 마지막 퍼센트 줄(1초마다)이 오기 전에 끝나서, 게임을 받는 동안 모드팩 막대가 중간에 멈춰 보인다
        }
        Ok((extracted, (!notes.is_empty()).then(|| notes.join(" "))))
    };
    let game_fut = async {
        let t = std::time::Instant::now();
        let r = install_game(&game_inst, &game_control, &game_log).await;
        if r.is_ok() {
            log(&mux.game_done());
            log(&format!("시간: 게임·모드 로더 받기 {:.1}초", t.elapsed().as_secs_f32()));
        }
        r
    };
    // 같이 받다가 모드 받기가 실패·취소되면 게임 받기가 완전히 멈춘 뒤에 돌아온다 (아래에서 되돌리거나 지우기 전에). 게임만 실패하면 모드는 계속 받는다.
    type Mods = (usize, Option<String>); // (푼 설정 파일 수, 모드에 대해 알릴 것: 치우지 못한 옛 파일, 사용자 것과 겹친 모드)
    let result: Result<(Mods, Option<Result<String, String>>), String> =
        if together { control::join_settled(mods_fut, async { Ok(Some(game_fut.await)) }, &game_control.token()).await } else { mods_fut.await.map(|n| (n, None)) };
    log(&format!("시간: 모드팩 받기 전체 {:.1}초", result_started.elapsed().as_secs_f32()));
    drop(temp_zip);
    let ((extracted, left_note), early_game) = match result {
        Ok(r) => r,
        Err(e) => {
            if created {
                crate::core::system::blocking(|| unfinished::drop_new(&dir)); // 방금 만든 반쪽짜리 인스턴스는 남기지 않는다
                return Err(e);
            }
            return Err(roll_back(e)); // 업데이트: 옛 모드와 새 모드가 섞인 채 남지 않게 직전 상태로
        }
    };
    log(&format!("모드팩 설치 완료: {} (모드 파일 {}개, 설정 파일 {}개)", inst.name, plan.files.len(), extracted));
    let game_result = match early_game {
        Some(r) => r,
        None => install_game(&inst, control, log).await,
    };
    // 모드와 인스턴스 저장이 모두 성공한 여기서만 설치 끝 표시(version_id)를 적는다
    let game_note = match game_result.and_then(|id| crate::game::save_installed(&mut inst, &id)) {
        Ok(()) => {
            log("게임도 받았어요. 바로 플레이할 수 있어요.");
            None
        }
        Err(e) => {
            let done = if created { "모드팩은 넣었어요." } else { "모드팩은 업데이트했어요." };
            let msg = if control.cancelled() {
                format!("{done} 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.")
            } else {
                format!("{done} 게임 파일은 받지 못했어요. 플레이를 누르면 이어서 받아요. ({e})")
            };
            log(&format!("경고: {msg}"));
            Some(msg)
        }
    };
    took("처음부터 끝까지", run_started);
    if !plan.manual.is_empty() {
        log(&format!("직접 받아야 하는 파일이 {}개 있어요. (만든 사람이 런처에서 받는 것을 막아 둔 파일)", plan.manual.len()));
        for m in &plan.manual {
            log(&format!(" - {} → {} 폴더에 넣어 주세요: {}", m["name"].as_str().unwrap_or(""), m["folder"].as_str().unwrap_or("mods"), m["url"].as_str().unwrap_or("")));
        }
    }
    Ok(json!({ "instanceId": inst.id, "name": inst.name, "manual": plan.manual, "gameNote": game_note, "note": left_note }))
}

// 받은 모드팩 압축 파일: 끝나면 지운다 (사용자가 고른 파일이면 None)
struct TempZip(Option<PathBuf>);
impl Drop for TempZip {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

// 빈 공간 확인. 모두 새로 받아도 되면 그대로 통과하고, 모자랄 때만 정말로 새로 쓸 양을 센다 (지문을 계산해야 해서 큰 모드팩은 시간이 걸린다).
// 빼는 것은 내용까지 맞게 이미 있는 파일뿐이다: PC의 같은 파일은 받지 않아도 복사하느라 자리를 쓴다. 압축 파일에서 풀 것(unpack)은 다시 쓰니 모두 센다.
pub(super) fn check_space(plan: &Plan, dir: &Path, unpack: impl FnOnce() -> u64, enough: &dyn Fn(u64) -> Result<(), String>) -> Result<(), String> {
    let files: Vec<&PackFile> = plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).collect();
    let size = |f: &PackFile| f.size.unwrap_or(0);
    if enough(files.iter().map(|f| size(f)).sum::<u64>() + SPACE_MARGIN).is_ok() {
        return Ok(());
    }
    let have = system::par_map(&files, |f| safe_rel(&f.rel).is_some_and(|r| download::is_valid(&DlFile { url: String::new(), path: dir.join(r), sha1: f.sha1.clone(), size: f.size }, true)));
    let new: u64 = files.iter().zip(have).filter(|(_, have)| !have).map(|(f, _)| size(f)).sum();
    enough(new + unpack() + SPACE_MARGIN)
}

// 압축 파일의 prefixes 폴더에서 풀 파일들의 크기 합 (skip은 풀지 않는 것)
pub(super) fn override_bytes(zip_path: &Path, prefixes: &[String], skip: &HashSet<String>) -> u64 {
    let Some(mut zip) = std::fs::File::open(zip_path).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return 0 };
    let mut total = 0u64;
    for i in 0..zip.len() {
        let Ok(e) = zip.by_index_raw(i) else { continue };
        let name = e.name().replace('\\', "/");
        if prefixes.iter().any(|p| name.strip_prefix(p.as_str()).is_some_and(|rest| !skip.contains(&rel_key(rest)))) {
            total = total.saturating_add(e.size());
        }
    }
    total
}

// 받을 파일들의 경로 (막혀서 따로 받아 볼 파일도)
pub(super) fn plan_rels(plan: &Plan) -> impl Iterator<Item = &String> {
    plan.files.iter().map(|f| &f.rel).chain(plan.extra.iter().map(|e| &e.file.rel))
}

// 바꾸기 전 mods 폴더의 모드들. 모드팩이 넣은 것: 파일 목록에 있거나, 사용자가 직접 받아 넣은 것 그대로인 것 (manual.rs)
pub(super) fn before_mods(dir: &Path, mc: &str, loader: &str) -> Vec<same::Have> {
    let sure: HashSet<String> = read_tracked(dir).iter().chain(&read_tracked_checker(dir)).chain(read_tracked_overrides(dir).iter().flatten()).map(|r| rel_key(r)).collect();
    let pending: HashSet<String> = read_tracked_pending(dir).iter().map(|r| rel_key(r)).collect();
    let hand: HashMap<String, manual::Item> = manual::listed(dir).into_iter().map(|i| (rel_key(&i.rel()), i)).collect();
    let by_hand = |rel: &str| hand.get(&rel_key(rel)).is_some_and(|i| [dir.join(rel), dir.join(format!("{rel}.disabled"))].iter().any(|p| p.is_file() && !i.differs(p)));
    let ours = |rel: &str| sure.contains(&rel_key(rel)) || pending.contains(&rel_key(rel)) || by_hand(rel);
    same::scan(&dir.join("mods"), mc, loader, &ours, &|rel| pending.contains(&rel_key(rel)) && !sure.contains(&rel_key(rel)))
}

// 같은 모드를 정리한 결과를 로그에 적고, 사용자가 알아야 할 것(사용자 파일을 남겼거나 휴지통으로 보냄)을 돌려준다
pub(super) fn settled_notes(s: same::Settled, log: &(dyn Fn(&str) + Sync)) -> Vec<String> {
    let mut out = vec![];
    if !s.off.is_empty() {
        log(&format!("꺼 둔 모드 {}개는 새 파일도 꺼 두었어요: {}", s.off.len(), short_list(&s.off)));
    }
    if !s.kept.is_empty() {
        log(&format!("모드팩 것을 넣지 않은 모드: {}", short_list(&s.unused)));
        out.push(format!("직접 넣은 모드 {}개는 모드팩 것보다 새 버전이거나 고정해 둬서 그대로 뒀어요: {}.", s.kept.len(), short_names(&s.kept)));
    }
    if !s.moved.is_empty() {
        out.push(format!("직접 넣은 모드 {}개는 모드팩에 든 같은 모드로 바꾸고 휴지통으로 옮겼어요: {}.", s.moved.len(), short_names(&s.moved)));
    }
    if !s.stuck.is_empty() {
        out.push(format!("다른 프로그램이 쓰고 있어서 같은 모드의 옛 파일 {}개를 치우지 못했어요. 게임을 켜기 전에 인스턴스 폴더에서 지워 주세요: {}.", s.stuck.len(), short_names(&s.stuck)));
    }
    out.iter().for_each(|t| log(t));
    out
}

// 화면에 보일 파일 이름들 (3개까지만)
fn short_names(names: &[String]) -> String {
    let more = names.len().saturating_sub(3);
    let head = names[..names.len() - more].join(", ");
    if more > 0 {
        format!("{head} 외 {more}개")
    } else {
        head
    }
}

// 로그에 적을 파일 이름들 (많으면 앞의 20개만)
fn short_list(names: &[String]) -> String {
    let more = names.len().saturating_sub(20);
    let head = names[..names.len() - more].join(", ");
    if more > 0 {
        format!("{head} 외 {more}개")
    } else {
        head
    }
}

// 막힌 파일을 하나씩 받아 본다. 받은 것은 files로, 못 받은 것은 직접 받을 파일(manual)로 옮긴다. 취소할 때만 오류.
pub(super) async fn get_extra(plan: &mut Plan, dir: &Path, control: &Arc<RunControl>, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let extra = std::mem::take(&mut plan.extra);
    if extra.is_empty() {
        return Ok(());
    }
    let total = extra.len();
    // 내 PC의 같은 파일 목록은 한 번만 만든다 (파일마다 폴더를 다시 훑지 않는다)
    let folders: Vec<String> = extra.iter().map(|x| x.file.rel.split('/').next().unwrap_or("mods").to_string()).collect::<HashSet<_>>().into_iter().collect();
    let index = tauri::async_runtime::spawn_blocking(move || blocked::build_index(&folders)).await.map_err(|e| e.to_string())?;
    control.check()?;
    let index = &index;
    let done = std::sync::atomic::AtomicUsize::new(0);
    let done = &done;
    // 여러 개를 동시에 받아 본다. 결과는 원래 순서대로 처리한다.
    let mut results: Vec<(usize, blocked::Extra, Result<(), String>)> = stream::iter(extra.into_iter().enumerate().map(|(i, x)| {
        let token = control.token();
        async move {
            let Some(rel) = safe_rel(&x.file.rel) else { return (i, x, Err("파일 이름이 안전하지 않아요".to_string())) };
            let f = DlFile { url: x.file.url.clone(), path: dir.join(rel), sha1: x.file.sha1.clone(), size: x.file.size };
            let folder = x.file.rel.split('/').next().unwrap_or("mods").to_string();
            let r = if token.is_cancelled() { Err(control::CANCELLED.to_string()) } else { blocked::get(&f, &folder, &token, index).await };
            let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            log(&format!("막힌 파일 받는 중 ({n}/{total})..."));
            (i, x, r)
        }
    }))
    .buffer_unordered(EXTRA_PARALLEL)
    .collect()
    .await;
    control.check()?;
    results.sort_by_key(|r| r.0);
    let mut failed = 0;
    for (_, x, r) in results {
        match r {
            Ok(()) => plan.files.push(x.file),
            Err(e) => {
                log(&format!(" - {}: {e}", x.file.rel));
                failed += 1;
                plan.manual.push(x.manual);
            }
        }
    }
    log(&format!("막힌 파일 {total}개 중 {}개를 받았어요.", total - failed));
    Ok(())
}

// 화면에서 요청하면 바로 돌려주고, 뒤에서 설치한다. 진행 상황은 로그(game:log)와 packs:state 알림으로 보낸다.
pub(super) fn start(app: AppHandle, req: Request) -> Value {
    // 모드팩 업데이트(이미 있는 인스턴스를 바꿈)는 그 인스턴스의 게임이 꺼져 있어야 한다. 새로 설치는 게임 중에도 된다.
    if req.target.as_deref().is_some_and(crate::game::is_busy) {
        return json!({ "ok": false, "error": "이 인스턴스의 게임이 켜져 있어요. 게임을 끈 뒤 업데이트해 주세요." });
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return json!({ "ok": false, "error": "게임이 켜져 있거나, 다른 것을 받는 중이거나, 게임 폴더를 옮기는 중이에요. 끝난 뒤 다시 해 주세요." });
    };
    retry::forget();
    let (again, update) = (req.clone(), req.target.is_some());
    // 화면에 보낼 진행 상태: 어느 인스턴스인지(아직 없으면 null), 이름, 지금 하는 일, 퍼센트(모르면 null)
    let title = req.title.clone().filter(|t| !t.trim().is_empty()).or_else(|| Some(instance::read(req.target.as_deref()?)?.name)).unwrap_or_else(|| "모드팩".into());
    let target = req.target.clone(); // 업데이트는 어느 인스턴스인지 처음부터 안다 (who의 id는 파일을 바꾸기 시작할 때 채워지고, 실패했을 때 어디까지 갔는지 아는 데 쓴다)
    let who: Arc<std::sync::Mutex<(Option<String>, String)>> = Arc::new(std::sync::Mutex::new((None, title)));
    let progress = {
        let (app, who) = (app.clone(), who.clone());
        move |text: &str, percent: Option<u8>, detail: &str| {
            let (id, name) = who.lock().unwrap().clone();
            let id = id.or_else(|| target.clone());
            let _ = app.emit("packs:state", json!({ "state": "running", "instanceId": id, "name": name, "text": text, "percent": percent, "detail": detail, "update": update }));
        }
    };
    progress("준비하는 중", None, "");
    let app2 = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let log = {
            let app = app.clone();
            let progress = progress.clone();
            move |t: &str| {
                logbus::log(&app, t);
                // 진행률 줄("모드팩 받는 중... 42% · 3.4MB/s · 약 2분 남음")과 단계 줄을 화면용 진행 상태로도 보낸다
                if let Some(c) = crate::re!(r"^(.+?)\.\.\. (\d{1,3})%(?: · (.+))?$").captures(t) {
                    progress(&c[1], c[2].parse::<u8>().ok().map(|p| p.min(100)), c.get(3).map(|m| m.as_str()).unwrap_or(""));
                } else if let Some(stage) = t.strip_prefix("단계: ") {
                    progress(stage, None, ""); // "게임 파일 받는 중", "모드 로더 설치 중" 등 퍼센트가 없는 단계
                } else if t.ends_with("...") && !t.starts_with(' ') {
                    progress(t.trim_end_matches('.'), None, "");
                }
            }
        };
        let announce = {
            let (who, progress) = (who.clone(), progress.clone());
            move |id: &str, name: &str| {
                *who.lock().unwrap() = (Some(id.to_string()), name.to_string());
                progress("받는 중", None, "");
            }
        };
        let r = received::watched(&app, run(req, &control, &log, &announce)).await;
        // 실패(취소 아님)면 같은 것을 다시 시도할 수 있게 기억한다. 일이 끝났다고 알리기 전에 해야 그 사이 시작된 새 일의 기억을 덮지 않는다.
        let after = match &r {
            Err(e) if !control.cancelled() => retry::remember(again, who.lock().unwrap().0.clone(), e),
            _ => None,
        };
        crate::game::end_task(&app);
        // 설치·업데이트한 인스턴스 모드 악성코드 흔적 검사 (T, 뒤에서). 실패·취소해도 남은 모드가 있을 수 있다.
        if let Some(id) = who.lock().unwrap().0.clone() {
            crate::mods::malware::check_instance_later(id);
        }
        match r {
            Ok(v) => {
                let _ = app.emit("packs:state", json!({ "state": "done", "result": v }));
            }
            Err(e) => {
                // 취소해도 "되돌리지 못했어요"는 화면에 남긴다 (사용자가 '되돌리기'로 직접 고쳐야 한다). 되돌리지 못한 파일 이름도 남긴다
                let msg = if control.cancelled() && !e.contains(ROLLBACK_FAILED) {
                    let note = e.find(KEPT_NOTE).map(|at| format!(" {}", &e[at..])).unwrap_or_default();
                    format!("받기를 취소했어요.{note}")
                } else {
                    e.replace(download::RESUME_HINT, "")
                };
                log(&format!("모드팩 오류: {msg}"));
                let _ = app.emit("packs:state", json!({ "state": "error", "error": msg, "update": update, "retry": after.is_some(), "after": after }));
            }
        }
    });
    // 작업이 비정상 종료(panic)해도 '받는 중' 상태가 남지 않게 한다
    tauri::async_runtime::spawn(async move {
        if task.await.is_err() {
            crate::game::end_task(&app2);
            let _ = app2.emit("packs:state", json!({ "state": "error", "error": "모드팩 설치가 예상치 못하게 멈췄어요." }));
        }
    });
    json!({ "ok": true })
}
