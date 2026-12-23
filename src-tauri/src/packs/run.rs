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
    let cleanup = || {
        if let Some((p, false)) = &zip {
            let _ = std::fs::remove_file(p);
        }
    };
    control.check()?;
    log(&format!("모드팩: {} · 마인크래프트 {} · {} {} · 파일 {}개", plan.name, plan.mc, plan.loader, plan.loader_version, plan.files.len() + plan.extra.len()));

    // 인스턴스를 만들거나(새로 설치) 고친다(업데이트)
    let mut source = source;
    // 모드팩 이름: 찾기 화면에서 고른 이름이 먼저다 (Modrinth 파일 안의 이름은 버전 이름일 때가 있다)
    if source.title.is_empty() {
        source.title = req.title.clone().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| plan.name.clone());
    }
    let mut loader_changed = false; // 업데이트로 마인크래프트 버전·모드 로더가 바뀌는가 (끝에서 저장할 때 쓴다)
    let (mut inst, created) = match &req.target {
        Some(id) => {
            let mut i = instance::read(id).filter(|i| i.managed.is_none()).ok_or("업데이트할 인스턴스를 찾지 못했어요.")?;
            if i.mc_version != plan.mc || i.loader != plan.loader || i.loader_version != plan.loader_version {
                loader_changed = true;
                i.mc_version = plan.mc.clone();
                i.loader = plan.loader.clone();
                i.loader_version = plan.loader_version.clone();
                i.version_id = None; // 다음 실행 때 새 로더를 설치한다
            }
            (i, false)
        }
        None => {
            let name = req.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| plan.name.clone());
            let mut made = instance::create(&name, &plan.mc, &plan.loader, &plan.loader_version, None, req.icon.clone())?;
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
    // 업데이트: 모드팩 설정 파일을 풀 수 없으면(폴더가 링크인 경우 등) 파일을 하나도 건드리기 전에 멈춘다
    if let (false, Some((zip_path, _))) = (created, &zip) {
        let (zp, pre, d) = (zip_path.clone(), plan.overrides.clone(), dir.clone());
        if let Err(e) = crate::core::system::blocking(move || check_overrides(&zp, &pre, &d)) {
            cleanup();
            return Err(e);
        }
    }
    // 업데이트 전 상태를 파일을 바꾸기 전에 기다려서 기록한다 (실패·취소하면 이 기록으로 되돌린다). 기록을 못 하면 파일을 건드리지 않고 멈춘다.
    // 설정에서 타임머신을 꺼 둔 경우만 되돌릴 방법 없이 계속한다 (사용자가 끈 것).
    let mut snapshot: Option<i64> = None;
    if !created {
        let id = inst.id.clone();
        log("업데이트 전 상태를 기록하는 중... (처음이면 오래 걸릴 수 있어요)");
        let t = std::time::Instant::now();
        let taken = crate::core::system::blocking(move || crate::game::timemachine::take_before(&id, "모드팩 업데이트 전"));
        took("업데이트 전 기록(타임머신)", t);
        match taken {
            Ok(Some(t)) => snapshot = Some(t),
            Ok(None) => log("경고: 타임머신이 꺼져 있어서, 업데이트가 실패해도 자동으로 되돌리지 못해요."),
            Err(e) => return Err(format!("업데이트 전 상태를 기록하지 못해서 업데이트를 시작하지 않았어요. ({e})")),
        }
    }
    let track_before = if snapshot.is_some() { std::fs::read(dir.join(TRACK_FILE)).ok() } else { None }; // 모드팩 파일 목록 (타임머신 기록에 없다)
                                                                                                         // 실패한 업데이트를 되돌려 오류 글에 결과를 덧붙인다 (취소도 같다)
    let roll_back = |e: String| -> String {
        let Some(t) = snapshot else { return e };
        log("업데이트가 끝나지 못해서 업데이트 전 상태로 되돌리는 중...");
        let (root, d, tb) = (crate::game::library::root(), dir.clone(), track_before.clone());
        match crate::core::system::blocking(move || rollback_update(&root, &d, t, tb.as_deref())) {
            Ok(kept) => {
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
    let game_log = |t: &str| match together::parse_percent(t) {
        Some((stage, p)) => match mux.game(&stage, p) {
            Some(line) => log(&line),
            None => log(&format!(" [게임] {t}")),
        },
        None => log(&format!(" [게임] {t}")), // 앞의 빈칸 때문에 화면의 진행 글자는 바뀌지 않는다
    };
    let mods_log: &(dyn Fn(&str) + Sync) = if together { &mods_log } else { log };
    let game_inst = inst.clone();
    let game_control = control.child(); // 모드가 실패하면 게임 쪽만 멈추려고
    if together {
        log(&format!("단계: {}", together::COMBINED_STAGE)); // 퍼센트 줄보다 먼저 (뒤에 나오면 화면의 퍼센트가 지워진다)
    }
    let result_started = std::time::Instant::now();
    let mods_fut = async {
        let need: u64 = plan.files.iter().chain(plan.extra.iter().map(|e| &e.file)).map(|f| f.size.unwrap_or(0)).sum::<u64>() + SPACE_MARGIN;
        system::ensure_free_space(&dir, need)?;
        let old = read_tracked(&dir);
        let old_checker = read_tracked_checker(&dir);
        let old_over = read_tracked_overrides(&dir);
        // 압축 파일의 overrides에서 풀 모드. 버전을 고정한 모드의 것(over_pinned)은 풀지 않는다
        let over = match &zip {
            Some((zip_path, _)) => {
                let (zp, pre) = (zip_path.clone(), plan.overrides.clone());
                tauri::async_runtime::spawn_blocking(move || override_mods(&zp, &pre)).await.map_err(|e| e.to_string())??
            }
            None => vec![],
        };
        let (over_pinned, over_mods): (Vec<String>, Vec<String>) = over.into_iter().partition(|r| pinned_rel(r));
        let files: Vec<DlFile> = plan.files.iter().filter_map(|f| Some(DlFile { url: f.url.clone(), path: dir.join(safe_rel(&f.rel)?), sha1: f.sha1.clone(), size: f.size })).collect();
        // 받기 전에 "이번에 새로 받을 파일"을 적어 둔다: 받다가 실패·취소돼도 다음 업데이트(다른 버전이어도)가 그 파일을 모드팩 파일로 알고 치운다. 이미 있던 파일은 적지 않는다.
        let new_rels: Vec<String> = plan.files.iter().map(|f| f.rel.clone()).chain(over_mods.iter().cloned()).collect();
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
                let skip: HashSet<String> = over_pinned.iter().map(|r| rel_key(r)).collect();
                tauri::async_runtime::spawn_blocking(move || extract_overrides_except(&zp, &pre, &d, &skip)).await.map_err(|e| e.to_string())??
            }
            None => 0,
        };
        took("설정 파일 풀기", t);
        // 모드팩이 "CurseForge에서 따로 받으세요"라고 적어 둔 파일도 받는다. 못 받아도 설치는 계속한다.
        let mut wants = match &zip {
            Some((zip_path, _)) => checker::from_zip(zip_path, &plan.overrides),
            None => vec![],
        };
        wants.retain(|w| !pinned_rel(&w.rel()));
        let checker_rel: Vec<String> = wants.iter().map(checker::Want::rel).collect();
        // 예전 버전에는 있었지만 새 버전에는 없는 모드팩 파일을 지운다 (직접 넣은 파일은 건드리지 않는다)
        // 이름은 대소문자를 가리지 않고 비교한다 (윈도우에서는 같은 파일이라, 대소문자만 바뀐 새 파일을 지우게 된다)
        let now: HashSet<String> = plan.files.iter().map(|f| &f.rel).chain(&checker_rel).chain(&over_mods).map(|r| rel_key(r)).collect();
        let mut removed = vec![];
        for gone in old_checker.iter().chain(&old).chain(&pending).chain(old_over.iter().flatten()).filter(|o| !now.contains(&rel_key(o)) && !pinned_rel(o)) {
            if let Some(rel) = safe_rel(gone) {
                if std::fs::remove_file(dir.join(rel)).is_ok() {
                    removed.push(gone.rsplit(['/', '\\']).next().unwrap_or(gone).to_string());
                }
            }
        }
        if !removed.is_empty() {
            log(&format!("새 버전에 없는 모드팩 파일 {}개를 지웠어요: {}", removed.len(), short_list(&removed)));
        }
        // 옛 기록에는 overrides에서 푼 모드가 없어서 위에서 지우지 못한다: 이번에 푼 것과 같은 모드의 옛 파일을 modId로 찾아 휴지통으로 보낸다.
        // 짐작이라서, 기록이 생긴 다음 업데이트부터는 하지 않는다.
        if !created && old_over.is_none() && !over_mods.is_empty() {
            let by_hand: HashSet<String> = plan.manual.iter().map(|m| rel_key(&format!("{}/{}", m["folder"].as_str().unwrap_or("mods"), m["name"].as_str().unwrap_or("")))).collect();
            let keep = |rel: &str| now.contains(&rel_key(rel)) || by_hand.contains(&rel_key(rel)) || pinned_rel(rel);
            let (moved, failed): (Vec<String>, Vec<String>) =
                system::blocking(|| old_same_mods(&dir, &over_mods, &keep, &inst.mc_version, &inst.loader).into_iter().partition(|f| trash(&dir.join("mods").join(f)).is_ok()));
            if !moved.is_empty() {
                log(&format!("새 버전과 같은 모드의 옛 파일 {}개를 휴지통으로 옮겼어요: {}", moved.len(), short_list(&moved)));
            }
            if !failed.is_empty() {
                log(&format!("경고: 같은 모드의 옛 파일 {}개를 치우지 못했어요. 모드 칸에서 지워 주세요: {}", failed.len(), short_list(&failed)));
            }
        }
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
        jsonfile::write_json(&dir.join(TRACK_FILE), &json!({ "files": tracked, "checker": checker_rel, "overrides": overrides }), false)?;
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
            took("따로 받는 파일", t);
        }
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
        manual::save(&dir, &plan.manual); // 직접 받을 파일 목록 (없으면 지운다)
        if together {
            log(&mux.mods(100)); // 작은 파일은 마지막 퍼센트 줄(1초마다)이 오기 전에 끝나서, 게임을 받는 동안 모드팩 막대가 중간에 멈춰 보인다
        }
        Ok(extracted)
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
    let result: Result<(usize, Option<Result<String, String>>), String> =
        if together { control::join_settled(mods_fut, async { Ok(Some(game_fut.await)) }, &game_control.token()).await } else { mods_fut.await.map(|n| (n, None)) };
    log(&format!("시간: 모드팩 받기 전체 {:.1}초", result_started.elapsed().as_secs_f32()));
    cleanup();
    let (extracted, early_game) = match result {
        Ok(r) => r,
        Err(e) => {
            if created {
                let _ = std::fs::remove_dir_all(&dir); // 방금 만든 반쪽짜리 인스턴스는 남기지 않는다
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
    Ok(json!({ "instanceId": inst.id, "name": inst.name, "manual": plan.manual, "gameNote": game_note }))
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
