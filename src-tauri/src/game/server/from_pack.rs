// 모드팩으로 서버 만들기: 모드팩 파일(.mrpack·CurseForge zip)을 읽어 같은 버전·모드 로더의 서버를 만들고,
// 뒤에서 모드·설정 파일을 서버 폴더에 받은 뒤 서버 파일(모드 로더)을 설치한다. 진행은 server:install, 끝은 server:installed.
// Modrinth는 모드팩이 정해 둔 "서버에서 안 쓰는 파일"을 빼고 server-overrides를 쓴다.
// 표시가 없거나 빠진 모드가 많아서(CurseForge는 아예 없다), 받은 뒤 Modrinth에서 손님 전용으로 확인된 모드는 모두 끈다(.disabled).
use super::{from_instance, model, run};
use crate::core::{paths, system};
use crate::game::control;
use crate::game::download::{self, DlFile};
use crate::mods::malware;
use crate::packs::{self, blocked, curseforge, modrinth, safe_rel};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const STAGE: &str = "모드팩 받는 중";

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 손님 전용으로 확인된 모드를 끈다. 끈 개수.
async fn disable_client_only(dir: &std::path::Path, log: &(dyn Fn(&str) + Sync)) -> usize {
    let mods = dir.join("mods");
    let Ok(rd) = std::fs::read_dir(&mods) else { return 0 };
    let files: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar")).collect();
    let m = mods.clone();
    let hashes: Vec<(String, String)> =
        tauri::async_runtime::spawn_blocking(move || files.into_iter().filter_map(|f| Some((f.clone(), download::sha1_file(&m.join(&f))?))).collect()).await.unwrap_or_default();
    if hashes.is_empty() {
        return 0;
    }
    log("손님 전용 모드를 가려내는 중...");
    let Some(found) = from_instance::server_sides(&hashes).await else {
        log("경고: 인터넷이 되지 않아 손님 전용 모드를 가리지 못했어요. 서버가 안 켜지면 모드 칸에서 확인해 주세요.");
        return 0;
    };
    let mut n = 0;
    for (file, (name, side)) in found {
        if side == "unsupported" && std::fs::rename(mods.join(&file), mods.join(format!("{file}.disabled"))).is_ok() {
            log(&format!("손님 전용이라 껐어요: {name}"));
            n += 1;
        }
    }
    n
}

// CurseForge 파일에 만든 사람이 올려 둔 서버 팩(serverPackFileId)이 있으면 받아서 경로를 돌려준다. 없거나 받지 못하면 None.
async fn download_server_pack(project_id: &str, file_id: &str, cache: &std::path::Path, token: &CancellationToken) -> Option<std::path::PathBuf> {
    let v = curseforge::request(&format!("{}/mods/{project_id}/files/{file_id}", curseforge::API), None).await.ok()?;
    let sid = v["data"]["serverPackFileId"].as_u64().filter(|n| *n > 0)?.to_string();
    let a = curseforge::archive(project_id, &sid, cache).await.ok()?;
    let nolog = |_: &str| {};
    let got = if a.blocked { blocked::get_archive(&a.file, token).await } else { download::download_curseforge(vec![a.file.clone()], STAGE, token.clone(), &nolog).await };
    if got.is_err() {
        let _ = std::fs::remove_file(&a.file.path);
        return None;
    }
    Some(a.file.path)
}

// 서버 팩 zip이 폴더 하나로 감싸져 있으면 그 폴더 이름("이름/"), 아니면 ""
fn server_pack_root(zip_path: &std::path::Path) -> String {
    let Ok(f) = std::fs::File::open(zip_path) else { return String::new() };
    let Ok(zip) = zip::ZipArchive::new(f) else { return String::new() };
    let mut top = std::collections::HashSet::new();
    let mut nested = false;
    for n in zip.file_names() {
        let n = n.replace('\\', "/");
        match n.split_once('/') {
            Some((first, rest)) => {
                top.insert(first.to_string());
                nested |= !rest.is_empty();
            }
            None => {
                top.insert(n);
            }
        }
    }
    match (top.len(), top.iter().next()) {
        (1, Some(t)) if nested && !matches!(t.as_str(), "mods" | "config" | "defaultconfigs" | "libraries") => format!("{t}/"),
        _ => String::new(),
    }
}

// 서버 팩에 든 시작 스크립트·설치 프로그램·eula.txt는 쓰지 않는다 (런처가 직접 서버를 켜고, EULA는 사용자가 동의해야 한다)
// 지우는 것은 휴지통으로 보낸다 (모드팩 단계를 다시 할 때 사용자가 놓아 둔 파일이 있을 수 있다)
fn clean_server_pack(dir: &std::path::Path) -> Result<(), String> {
    clean_server_pack_with(dir, &system::move_to_trash)
}

fn clean_server_pack_with(dir: &std::path::Path, delete: &dyn Fn(&std::path::Path) -> Result<(), String>) -> Result<(), String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(()) };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let junk = e.file_type().map(|t| t.is_file()).unwrap_or(false)
            && (name == "eula.txt" || [".bat", ".sh", ".ps1", ".command", ".cmd"].iter().any(|x| name.ends_with(x)) || (name.contains("installer") && name.ends_with(".jar")));
        if junk {
            let path = e.path();
            delete(&path).map_err(|err| format!("서버 팩에 든 {}을(를) 치우지 못했어요. ({err})", e.file_name().to_string_lossy()))?;
        }
    }
    Ok(())
}

// 모드팩이 넣은 위험한 서버 설정을 없앤다 (서버 팩이든 일반 모드팩이든, 풀고 난 뒤 곧바로).
// - 관리자·화이트리스트·유저 캐시 파일: 만든 사람의 계정이 관리자로 남거나, 이름이 엉뚱한 UUID로 이어지는 것을 막는다.
// - server.properties: 원격 콘솔(rcon)·관리 서버는 끄고 비밀번호는 비운다. 꺼 둔 online-mode는 켠다(프록시 서버면 사용자가 게임 규칙 칸에서 끈다. 적혀 있지 않으면 기본값이 켜짐이라 그대로).
// 지우는 것은 휴지통으로 보낸다. 지우거나 바꾼 것을 쉬운 말로 돌려준다. 지우거나 저장하지 못하면 오류(그대로 두고 서버를 쓰게 하지 않는다).
const PACK_DANGEROUS_FILES: [&str; 5] = ["ops.json", "ops.txt", "whitelist.json", "white-list.txt", "usercache.json"];

pub fn clean_pack_settings(dir: &std::path::Path) -> Result<Vec<String>, String> {
    clean_pack_settings_with(dir, &system::move_to_trash)
}

// delete: 지우는 방법 (실제로는 휴지통으로 보낸다. 시험에서만 다른 것을 넣는다)
fn clean_pack_settings_with(dir: &std::path::Path, delete: &dyn Fn(&std::path::Path) -> Result<(), String>) -> Result<Vec<String>, String> {
    let mut notes = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut names: Vec<(String, std::path::PathBuf)> =
            rd.flatten().filter(|e| e.file_type().map(|t| !t.is_dir()).unwrap_or(false)).map(|e| (e.file_name().to_string_lossy().to_string(), e.path())).collect();
        names.sort();
        for (name, path) in names {
            if PACK_DANGEROUS_FILES.contains(&name.to_lowercase().as_str()) {
                delete(&path).map_err(|e| format!("모드팩이 넣은 {name}을(를) 지우지 못했어요. ({e})"))?;
                notes.push(format!("모드팩이 넣은 {name}을(를) 지웠어요. (관리자·접속 허용 목록은 직접 정하세요)"));
            }
        }
    }
    let file = dir.join("server.properties");
    // 못 읽으면 멈춘다 (위험한 설정이 남은 채 켜지지 않게). 고칠 줄 말고는 바이트를 그대로 둔다 (UTF-8이 아닌 파일도)
    if let Some(mut bytes) = super::props::read_file(&file)? {
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        // 키를 읽기 전에: 자바 버전마다 다르게 읽히는 줄부터 뺀다 (런처가 못 본 설정이 서버에서 켜지지 않게)
        let cleaned = super::props::drop_lone_backslashes(&bytes);
        let mut changed = cleaned != bytes;
        if changed {
            bytes = cleaned;
            notes.push("모드팩의 server.properties: 자바 버전마다 다르게 읽히는 줄을 정리했어요.".into());
        }
        for (key, safe, what) in
            [("enable-rcon", "false", "원격 콘솔(rcon)을 껐어요."), ("rcon.password", "", "원격 콘솔 비밀번호를 비웠어요."), ("management-server-enabled", "false", "관리 서버를 껐어요.")]
        {
            if super::props::get(&text(&bytes), key).is_some_and(|v| v != safe) {
                bytes = super::props::set_bytes(&bytes, key, safe);
                changed = true;
                notes.push(format!("모드팩의 server.properties: {what}"));
            }
        }
        if !super::props::flag(&text(&bytes), "online-mode", true) {
            bytes = super::props::set_bytes(&bytes, "online-mode", "true");
            changed = true;
            notes.push("모드팩이 꺼 둔 정품 계정 확인(online-mode)을 켰어요. 프록시를 쓰는 서버라면 게임 규칙 칸에서 '정품 계정만 허용'을 꺼 주세요.".into());
        }
        if changed {
            crate::core::jsonfile::write_atomic(&file, &bytes).map_err(|e| format!("모드팩의 위험한 서버 설정을 고쳐 저장하지 못했어요. ({e})"))?;
        }
    }
    Ok(notes)
}

// 모드팩 단계에 필요한 것: 받아 둔 모드팩 파일(.mrpack·zip), 읽은 계획, (CurseForge) 서버 팩 파일
struct Fetched {
    zip: std::path::PathBuf,
    plan: packs::Plan,
    server_zip: Option<std::path::PathBuf>,
}

// 모드팩 파일을 공식 서버에서 받아 읽는다 (처음 만들 때와 모드팩 단계를 다시 할 때 같은 길). 실패하면 받은 파일은 지운다.
async fn fetch(provider: &str, project_id: &str, version_id: &str, token: &CancellationToken) -> Result<Fetched, String> {
    let cache = paths::user_data().join("pack-cache");
    let nolog = |_: &str| {};
    let archive = match provider {
        "modrinth" => modrinth::archive(version_id, &cache).await,
        "curseforge" => curseforge::archive(project_id, version_id, &cache).await,
        _ => return Err("이 모드팩은 서버로 만들 수 없어요.".into()),
    }?;
    let got = if archive.blocked {
        blocked::get_archive(&archive.file, token).await
    } else if provider == "curseforge" {
        download::download_curseforge(vec![archive.file.clone()], STAGE, token.clone(), &nolog).await
    } else {
        download::download_all(vec![archive.file.clone()], STAGE, true, token.clone(), &nolog).await
    };
    got?;
    let zip = archive.file.path.clone();
    let z = zip.clone();
    let parsed = tauri::async_runtime::spawn_blocking(move || Ok::<_, String>((packs::read_zip_json(&z, "modrinth.index.json")?, packs::read_zip_json(&z, "manifest.json")?))).await;
    let plan = match parsed {
        Ok(Ok((Some(index), _))) => modrinth::parse_index_for(&index, true),
        Ok(Ok((None, Some(manifest)))) if manifest["manifestType"] == "minecraftModpack" => curseforge::plan(&manifest, &nolog).await,
        Ok(Ok(_)) => Err("모드팩 파일이 아니에요.".into()),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(e.to_string()),
    };
    let plan = match plan {
        Ok(p) => p,
        Err(e) => {
            let _ = std::fs::remove_file(&zip);
            return Err(e);
        }
    };
    // CurseForge: 만든 사람이 올려 둔 서버 팩이 있으면 그걸 쓴다 (모드 목록이 가장 정확하다)
    let server_zip = if provider == "curseforge" { download_server_pack(project_id, version_id, &cache, token).await } else { None };
    Ok(Fetched { zip, plan, server_zip })
}

// 모드팩 단계: 파일을 다 넣은 뒤 서버 폴더 전체를 악성코드 검사한다. 끝까지 성공해야 "모드팩 단계 안 끝남"이 지워진다.
// 받기가 실패·취소되면 검사하지 않는다: 표시가 남아 서버가 켜지지 않고, 다시 할 때 검사한다.
async fn pack_step(f: Fetched, id: String, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let dir = model::dir_of(&id);
    fill(f, dir.clone(), cancel.clone(), log).await?;
    scan_step(&id, dir, &cancel, log, system::move_to_trash).await
}

// 흔적이 있는 파일은 휴지통(안 되면 격리 폴더)으로 보내고 알린 뒤 계속한다. 옮기지 못한 파일이 있거나 검사가 멈췄으면 오류 (서버를 켜지 못하게).
// trash: 지우는 방법 (시험에서만 다른 것을 넣는다)
async fn scan_step(id: &str, dir: std::path::PathBuf, cancel: &CancellationToken, log: &(dyn Fn(&str) + Sync), trash: fn(&std::path::Path) -> Result<(), String>) -> Result<(), String> {
    if cancel.is_cancelled() {
        return Err(control::CANCELLED.into());
    }
    log("악성코드 검사 중...");
    let found = tauri::async_runtime::spawn_blocking(move || malware::check_server_dir(&dir, &trash)).await.map_err(|_| "악성코드 검사를 끝내지 못했어요. 다시 시도해 주세요.")?;
    malware::notify(&format!("{}{id}", super::content::PREFIX), &found);
    found.iter().for_each(|(name, _, fate)| log(&format!("경고: {}", malware::found_line(name, *fate))));
    let left: Vec<&str> = found.iter().filter(|f| f.2 == malware::Fate::Left).map(|f| f.0.as_str()).collect();
    if !left.is_empty() {
        return Err(format!("악성코드 흔적이 있는 파일을 옮기지 못했어요. 서버 폴더에서 직접 지운 뒤 다시 시도해 주세요: {}", left.join(", ")));
    }
    if cancel.is_cancelled() {
        return Err(control::CANCELLED.into()); // 검사하는 사이에 취소했다
    }
    Ok(())
}

// 모드팩 단계 본체: 모드·설정 파일을 서버 폴더에 받고, 위험한 설정을 정리한다.
// 몇 번을 다시 해도 안전하다: 받기는 지문이 맞는 파일을 건너뛰고, 풀기는 같은 모드팩 파일로 덮어쓰고, 정리는 늘 다시 한다.
async fn fill(f: Fetched, dir: std::path::PathBuf, cancel: CancellationToken, log: &(dyn Fn(&str) + Sync)) -> Result<(), String> {
    let Fetched { zip, mut plan, server_zip } = f;
    let skipped = plan.extra.len() + plan.manual.len(); // 만든 사람이 받기를 막아 둔 파일(서버에서는 받지 않는다)
    plan.extra.clear(); // 받지 않을 파일의 자리까지 비우라고 하지 않게
    if let Some(sz) = server_zip {
        // 서버 팩: 통째로 푼다 (모드·설정 모두 만든 사람이 고른 것)
        let root = server_pack_root(&sz);
        let space = system::blocking(|| {
            let plan = packs::Plan { overrides: vec![root.clone()], ..Default::default() };
            let grow = packs::override_growth(&sz, &plan, &dir, &Default::default())?;
            system::ensure_free_space(&dir, grow.saturating_add(packs::UNPACK_MARGIN))
        });
        if let Err(e) = space {
            let _ = std::fs::remove_file(&sz);
            let _ = std::fs::remove_file(&zip);
            return Err(e);
        }
        log("단계: 서버 팩 푸는 중");
        log("만든 사람이 올려 둔 서버 팩을 써요.");
        let (z, d) = (sz.clone(), dir.clone());
        let r = tauri::async_runtime::spawn_blocking(move || {
            let n = packs::extract_overrides(&z, &[root], &d)?;
            clean_server_pack(&d)?;
            let notes = clean_pack_settings(&d)?;
            Ok::<_, String>((n, notes))
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        let _ = std::fs::remove_file(&sz);
        let _ = std::fs::remove_file(&zip);
        let (n, notes) = r?;
        log(&format!("서버 팩의 파일 {n}개를 넣었어요."));
        notes.iter().for_each(|l| log(l));
        return Ok(());
    }
    let space = system::blocking(|| {
        let grow = packs::override_growth(&zip, &plan, &dir, &Default::default())?;
        packs::check_space(&plan, &dir, grow, &|need| system::ensure_free_space(&dir, need))
    });
    if let Err(e) = space {
        let _ = std::fs::remove_file(&zip);
        return Err(e);
    }
    let files: Vec<DlFile> = plan.files.iter().filter_map(|f| Some(DlFile { url: f.url.clone(), path: dir.join(safe_rel(&f.rel)?), sha1: f.sha1.clone(), size: f.size })).collect();
    log(&format!("단계: {STAGE}"));
    // 실패해도 받은 파일은 지우지 않는다 (다시 하면 이어서 받는다)
    let r = download::download_pack(files, STAGE, plan.curseforge, &dir, cancel.clone(), log).await;
    let r = r.map_err(|e| if e == download::LOW_DISK { format!("{e} 계속 안 되면 이 서버를 지워 주세요.") } else { e });
    let extracted = match r {
        Ok(()) => {
            log("모드팩 설정 파일을 푸는 중...");
            let (z, pre, d) = (zip.clone(), plan.overrides.clone(), dir.clone());
            tauri::async_runtime::spawn_blocking(move || packs::extract_overrides(&z, &pre, &d)).await.map_err(|e| e.to_string()).and_then(|r| r)
        }
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&zip);
    let extracted = extracted?;
    // 모드팩의 overrides에도 관리자·rcon 같은 위험한 설정이 들어 있을 수 있다
    for l in clean_pack_settings(&dir)? {
        log(&l);
    }
    {
        let n = disable_client_only(&dir, log).await;
        if n > 0 {
            log(&format!("손님 전용 모드 {n}개를 껐어요."));
        }
    }
    if skipped > 0 {
        log(&format!("경고: 만든 사람이 받기를 막아 둔 모드 {skipped}개는 받지 않았어요. 서버가 안 켜지면 모드를 직접 넣어 주세요."));
    }
    log(&format!("모드 {}개, 설정 파일 {extracted}개를 넣었어요.", plan.files.len()));
    Ok(())
}

// 처음 만들 때의 모드팩 단계: 방금 받은 모드팩을 그대로 쓴다.
fn first_pre(f: Fetched, id: String) -> run::PreStep {
    Box::new(move |cancel, log| Box::pin(pack_step(f, id, cancel, log)))
}

pub const PACK_GONE: &str = "이 서버의 모드팩을 다시 받을 수 없어요. 서버를 지우고 모드팩으로 다시 만들어 주세요.";

// 인터넷이 잠깐 끊긴 것일 수도 있으니, 받기에 실패했을 때는 먼저 다시 해 보라고 한다.
pub const PACK_RETRY: &str = "모드팩을 다시 받지 못했어요. 인터넷을 확인하고 다시 시도해 주세요. 계속 안 되면 서버를 지우고 모드팩으로 다시 만들어 주세요.";

// 모드팩 단계가 끝나지 않은 서버의 단계를 다시 한다 (run.rs pack_gate가 부른다). 기록을 쓸 수 없으면 PACK_GONE,
// 모드팩을 다시 받지 못하면 PACK_RETRY 오류를 낸다. 어느 쪽도 일반 설치로 넘어가지 않는다.
pub fn redo_pre(id: &str, p: &model::PackPending) -> Result<run::PreStep, String> {
    if !p.usable() || !model::safe_id(id) {
        return Err(PACK_GONE.into());
    }
    let (p, id) = (p.clone(), id.to_string());
    Ok(Box::new(move |cancel, log| {
        Box::pin(async move {
            log("모드팩을 다시 받는 중...");
            let f = fetch(&p.provider, &p.project_id, &p.version_id, &cancel).await.map_err(|e| if e == control::CANCELLED { e } else { format!("{PACK_RETRY} ({e})") })?;
            pack_step(f, id, cancel, log).await
        })
    }))
}

// 모드팩 파일에서 서버를 만든다. 모드팩 파일(작은 zip)을 받아 읽을 때까지 기다리고, 모드는 뒤에서 받는다.
// 서버를 만들 때 "모드팩 단계 안 끝남"을 server.json에 같이 적고, 단계가 끝까지 성공해야 지워진다 (끊기거나 실패하면 다시 받기·켜기가 이어서 한다).
#[tauri::command]
pub async fn server_from_pack(app: AppHandle, provider: String, project_id: String, version_id: String, title: String) -> Value {
    let Some(pending) = model::PackPending::new(&provider, &project_id, &version_id) else {
        return fail(if matches!(provider.as_str(), "modrinth" | "curseforge") { "모드팩 정보가 올바르지 않아요." } else { "이 모드팩은 서버로 만들 수 없어요." });
    };
    let token = CancellationToken::new();
    let fetched = match fetch(&provider, &project_id, &version_id, &token).await {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    let used_server_pack = fetched.server_zip.is_some();
    let taken: Vec<u16> = model::list().iter().map(|s| s.port).collect();
    let name = if title.trim().is_empty() { fetched.plan.name.clone() } else { title };
    let p = &fetched.plan;
    let server = match model::create_with(&name, &p.mc, &p.loader, &p.loader_version, model::next_free_port(&taken), Some(pending)) {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&fetched.zip);
            if let Some(sz) = &fetched.server_zip {
                let _ = std::fs::remove_file(sz);
            }
            return fail(e);
        }
    };
    let id = server.id.clone();
    let pre = first_pre(fetched, id.clone());
    let sid = id.clone();
    tauri::async_runtime::spawn(async move {
        let r = run::install_now_pre(&app, &sid, CancellationToken::new(), Some(pre)).await;
        let payload = match r {
            Ok(_) => json!({ "id": sid, "ok": true }),
            Err(e) => json!({ "id": sid, "ok": false, "error": e }),
        };
        let _ = app.emit("server:installed", payload);
    });
    json!({ "ok": true, "created": id, "name": server.name, "serverPack": used_server_pack })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn rm(p: &std::path::Path) -> Result<(), String> {
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }

    // 서버에서는 받지 않는 막힌 파일이 아무리 커도 공간이 모자란다고 하지 않는다. 풀 것이 너무 크면 받기 전에 거부한다
    #[tokio::test]
    async fn blocked_files_need_no_space() {
        let root = std::env::temp_dir().join(format!("mln-srvspace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("server");
        std::fs::create_dir_all(&dir).unwrap();
        let file = |rel: &str| packs::PackFile { rel: rel.into(), url: String::new(), sha1: None, size: Some(u64::MAX / 2) };
        let run = |plan: packs::Plan| {
            let zip = root.join("p.zip");
            zip_of(&zip, &["overrides/config/a.toml"]);
            fill(Fetched { zip, plan, server_zip: None }, dir.clone(), CancellationToken::new(), &|_| {})
        };
        let over = || vec!["overrides/".to_string()];
        run(packs::Plan { extra: vec![packs::blocked::Extra { file: file("mods/big.jar"), manual: Value::Null }], overrides: over(), ..Default::default() }).await.unwrap();
        assert!(dir.join("config/a.toml").is_file());
        let e = run(packs::Plan { files: vec![file("mods/big.jar")], overrides: over(), ..Default::default() }).await.unwrap_err();
        assert!(e.contains("공간이 부족"), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn zip_of(path: &std::path::Path, names: &[&str]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for n in names {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b"x").unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn server_pack_root_folder_and_cleanup() {
        let d = std::env::temp_dir().join(format!("mlw-srvpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let wrapped = d.join("a.zip");
        zip_of(&wrapped, &["Pack-1.0/mods/a.jar", "Pack-1.0/start.bat"]);
        assert_eq!(server_pack_root(&wrapped), "Pack-1.0/");
        let flat = d.join("b.zip");
        zip_of(&flat, &["mods/a.jar", "config/x.toml"]);
        assert_eq!(server_pack_root(&flat), "");
        // 시작 스크립트·설치 프로그램·eula.txt만 지운다
        for f in ["start.bat", "run.sh", "eula.txt", "forge-installer.jar", "keep.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        clean_server_pack_with(&d, &rm).unwrap();
        assert!(d.join("keep.txt").exists() && !d.join("start.bat").exists() && !d.join("eula.txt").exists() && !d.join("forge-installer.jar").exists() && !d.join("run.sh").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn pack_dangerous_settings_are_removed() {
        let d = std::env::temp_dir().join(format!("mlw-packclean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("config")).unwrap();
        for f in ["ops.json", "OPS.TXT", "Whitelist.json", "white-list.txt", "usercache.json", "banned-players.json", "keep.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        std::fs::write(d.join("config").join("ops.json"), b"x").unwrap(); // 안쪽 폴더는 건드리지 않는다
        std::fs::write(d.join("server.properties"), "motd=hi\r\nenable-rcon=true\r\nrcon.password=secret\r\nmanagement-server-enabled=true\r\nonline-mode=false\r\nwhite-list=true\r\n").unwrap();
        let notes = clean_pack_settings_with(&d, &rm).unwrap();
        for f in ["ops.json", "OPS.TXT", "Whitelist.json", "white-list.txt", "usercache.json"] {
            assert!(!d.join(f).exists(), "{f}");
        }
        assert!(d.join("banned-players.json").exists() && d.join("keep.txt").exists() && d.join("config").join("ops.json").exists());
        let text = std::fs::read_to_string(d.join("server.properties")).unwrap();
        let p = |k: &str| super::super::props::get(&text, k);
        assert_eq!((p("enable-rcon").as_deref(), p("rcon.password").as_deref(), p("management-server-enabled").as_deref()), (Some("false"), Some(""), Some("false")));
        // 꺼 둔 online-mode는 켠다. 나머지는 그대로, 줄바꿈 모양도 그대로
        assert_eq!((p("online-mode").as_deref(), p("white-list").as_deref(), p("motd").as_deref()), (Some("true"), Some("true"), Some("hi")));
        assert!(text.contains("\r\n"));
        assert!(notes.iter().any(|n| n.contains("원격 콘솔(rcon)을 껐")) && notes.iter().any(|n| n.contains("online-mode") && n.contains("켰어요")));
        // 다시 해도 바뀌는 것이 없다
        assert!(clean_pack_settings_with(&d, &rm).unwrap().is_empty());
        // 없는 키는 만들지 않는다 / server.properties가 없어도 된다
        std::fs::write(d.join("server.properties"), "motd=hi\n").unwrap();
        assert!(clean_pack_settings_with(&d, &rm).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(d.join("server.properties")).unwrap(), "motd=hi\n");
        std::fs::remove_file(d.join("server.properties")).unwrap();
        assert!(clean_pack_settings_with(&d, &rm).unwrap().is_empty() && !d.join("server.properties").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    // 자바 Properties만 이해하는 모양으로 숨긴 위험한 설정도 같이 고친다
    #[test]
    fn pack_hidden_settings_are_cleaned() {
        let d = std::env::temp_dir().join(format!("mlw-packhide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let cases: [(&str, &str); 6] = [
            ("\\u0065nable-rcon=true\n\\u0072con.password=x\n\\u006fnline-mode=false\nmanagement-server-enabled=\\u0074rue\n", "유니코드"),
            ("enable-\\\n   rcon=true\nrcon.\\\npassword=x\nonline-\\\n  mode=false\nmanagement-server-enabled=\\\ntrue\n", "이어붙이기"),
            ("motd=a\renable-rcon=true\rrcon.password=x\ronline-mode=false\rmanagement-server-enabled=true\r", "홀로 쓴 CR"),
            ("enable-rcon:true\nrcon.password x\nonline-mode : false\nmanagement-server-enabled\ttrue\n", "구분자"),
            ("enable-rcon=true\nenable-rcon=false\n  rcon.password=x\nrcon.password=\nonline-mode=true\nonline-mode=false\nmanagement-server-enabled=false\n", "마지막 값이 이김(앞은 안전)"),
            ("enable-rcon=false\n\\u0065nable-rcon=true\nrcon.password=\nrcon.password=x\nonline-mode=true\nonline-mode=false\nmanagement-server-enabled=true\n", "마지막 값이 이김(뒤가 위험)"),
        ];
        for (text, name) in cases {
            std::fs::write(d.join("server.properties"), text).unwrap();
            let notes = clean_pack_settings_with(&d, &rm).unwrap();
            let after = std::fs::read(d.join("server.properties")).unwrap();
            let after = String::from_utf8_lossy(&after).into_owned();
            let p = |k: &str| super::super::props::get(&after, k);
            assert_eq!(p("enable-rcon").as_deref(), Some("false"), "{name}: {after:?}");
            assert_eq!(p("rcon.password").as_deref(), Some(""), "{name}: {after:?}");
            assert_ne!(p("management-server-enabled").as_deref(), Some("true"), "{name}: {after:?}");
            // 고친 뒤 파일에는 숨긴 모양이 남지 않는다
            assert!(!after.contains('\r'), "{name}: {after:?}");
            assert_eq!(p("online-mode").as_deref(), Some("true"), "{name}: {after:?}");
            assert!(notes.iter().any(|n| n.contains("online-mode")), "{name}: 알림 없음 {notes:?}");
            assert!(name.contains("앞은 안전") || notes.iter().any(|n| n.contains("원격 콘솔(rcon)을 껐")), "{name}: {notes:?}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    // 백슬래시만 있는 줄로 자바 17 이상에서만 켜지게 숨긴 설정 (줄 끝 세 가지)
    #[test]
    fn pack_lone_backslash_settings_are_cleaned() {
        let d = std::env::temp_dir().join(format!("mlw-packlone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("server.properties");
        for nl in ["\n", "\r\n", "\r"] {
            let mut t = b"motd=\xBE\xC8\n".to_vec(); // CP949 글자도 그대로
            t.extend_from_slice("\\\n#x\\\nenable-rcon=true\n \t\\\n#y\\\nonline-mode=false\n".replace('\n', nl).as_bytes());
            std::fs::write(&file, t).unwrap();
            let notes = clean_pack_settings_with(&d, &rm).unwrap();
            let after = std::fs::read(&file).unwrap();
            let end = if nl == "\r\n" { "\r\n" } else { "\n" };
            let mut want = format!("{end}#x\\{end}enable-rcon=false{end}#y\\{end}online-mode=true{end}").into_bytes();
            want.splice(0..0, b"motd=\xBE\xC8".iter().copied());
            assert_eq!(after, want, "{nl:?}");
            assert_eq!(notes.len(), 3, "{notes:?}");
        }
        // 뺀 줄만 있어도 저장한다. 뺄 것이 없으면 그대로
        std::fs::write(&file, "k=a\\\n  \\\n#x\\\nb=c\n").unwrap();
        assert_eq!(clean_pack_settings_with(&d, &rm).unwrap().len(), 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "k=a\\\n#x\\\nb=c\n");
        assert!(clean_pack_settings_with(&d, &rm).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    // 모드팩 단계 끝의 악성코드 검사: 서버 폴더 전체를 보고, 옮기지 못하거나 검사가 멈추면 오류
    #[tokio::test]
    async fn pack_scan_covers_the_whole_server_folder() {
        let d = std::env::temp_dir().join(format!("mlw-packscan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let deep = "libraries/a/b/c/d/e/f";
        for f in ["mods", deep] {
            std::fs::create_dir_all(d.join(f)).unwrap();
        }
        let evil = malware::tests::infected_jar();
        let put = |f: &str| std::fs::write(d.join(f), &evil).unwrap();
        let lines = std::sync::Mutex::new(vec![]);
        let log = |l: &str| lines.lock().unwrap().push(l.to_string());
        let go = CancellationToken::new();
        let no = |_: &std::path::Path| Err("휴지통 안 됨".to_string());
        // 깨끗한 서버
        zip_of(&d.join("mods/ok.jar"), &["a.txt"]);
        scan_step("none", d.clone(), &go, &log, rm).await.unwrap();
        assert!(d.join("mods/ok.jar").exists() && !lines.lock().unwrap().iter().any(|l| l.contains("흔적")));
        // mods·꺼 둔 것·깊은 폴더·맨 위: 치우고 계속한다
        let bad = ["mods/bad.jar".to_string(), "mods/off.jar.disabled".into(), format!("{deep}/lib.jar"), "server.zip".into()];
        bad.iter().for_each(|f| put(f));
        scan_step("none", d.clone(), &go, &log, rm).await.unwrap();
        for f in &bad {
            assert!(!d.join(f).exists() && lines.lock().unwrap().iter().any(|l| l.starts_with("경고") && l.contains(f.as_str())), "{f}");
        }
        assert!(d.join("mods/ok.jar").exists());
        // 휴지통이 안 되면 서버 폴더의 격리 폴더로
        put("mods/bad.jar");
        scan_step("none", d.clone(), &go, &log, no).await.unwrap();
        assert!(!d.join("mods/bad.jar").exists() && d.join(malware::QUARANTINE_DIR).join("bad.jar.blocked").is_file());
        // 둘 다 안 되면(잠긴 파일) 어느 파일인지 말하는 오류
        put(&bad[2]);
        let hold = crate::update::lock::open_locked(&d.join(&bad[2])).unwrap();
        let e = scan_step("none", d.clone(), &go, &log, no).await.unwrap_err();
        assert!(e.contains(&bad[2]) && e.contains("직접 지운"), "{e}");
        drop(hold);
        // 검사가 멈추면 깨끗하다고 보지 않는다
        assert!(scan_step("none", d.clone(), &go, &log, |_| panic!("시험")).await.unwrap_err().contains("검사를 끝내지 못했어요"));
        // 취소했으면 검사하지 않는다
        go.cancel();
        assert_eq!(scan_step("none", d.clone(), &go, &log, rm).await.unwrap_err(), control::CANCELLED);
        assert!(d.join(&bad[2]).exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
