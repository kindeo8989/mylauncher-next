// 모드팩으로 서버 만들기: 모드팩 파일(.mrpack·CurseForge zip)을 읽어 같은 버전·모드 로더의 서버를 만들고,
// 뒤에서 모드·설정 파일을 서버 폴더에 받은 뒤 서버 파일(모드 로더)을 설치한다. 진행은 server:install, 끝은 server:installed.
// Modrinth는 모드팩이 정해 둔 "서버에서 안 쓰는 파일"을 빼고 server-overrides를 쓴다.
// 표시가 없거나 빠진 모드가 많아서(CurseForge는 아예 없다), 받은 뒤 Modrinth에서 손님 전용으로 확인된 모드는 모두 끈다(.disabled).
use super::{from_instance, model, run};
use crate::core::{paths, system};
use crate::game::download::{self, DlFile};
use crate::packs::{self, blocked, curseforge, modrinth, safe_rel};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const STAGE: &str = "모드팩 받는 중";
const SPACE_MARGIN: u64 = system::GB / 2;

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn safe_api_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

// 손님 전용으로 확인된 모드를 끈다. 끈 개수.
async fn disable_client_only(dir: &std::path::Path, log: &(dyn Fn(&str) + Sync)) -> usize {
    let mods = dir.join("mods");
    let Ok(rd) = std::fs::read_dir(&mods) else { return 0 };
    let files: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_lowercase().ends_with(".jar")).collect();
    let m = mods.clone();
    let hashes: Vec<(String, String)> = tauri::async_runtime::spawn_blocking(move || files.into_iter().filter_map(|f| Some((f.clone(), download::sha1_file(&m.join(&f))?))).collect()).await.unwrap_or_default();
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

// 모드팩 파일에서 서버를 만든다. 모드팩 파일(작은 zip)을 받아 읽을 때까지 기다리고, 모드는 뒤에서 받는다.
#[tauri::command]
pub async fn server_from_pack(app: AppHandle, provider: String, project_id: String, version_id: String, title: String) -> Value {
    if !safe_api_id(&version_id) || !(provider == "modrinth" && project_id.is_empty() || safe_api_id(&project_id)) {
        return fail("모드팩 정보가 올바르지 않아요.");
    }
    let cache = paths::user_data().join("pack-cache");
    let nolog = |_: &str| {};
    let archive = match provider.as_str() {
        "modrinth" => modrinth::archive(&version_id, &cache).await,
        "curseforge" => curseforge::archive(&project_id, &version_id, &cache).await,
        _ => return fail("이 모드팩은 서버로 만들 수 없어요."),
    };
    let archive = match archive {
        Ok(a) => a,
        Err(e) => return fail(e),
    };
    let token = CancellationToken::new();
    let got = if archive.blocked {
        blocked::get_archive(&archive.file, &token).await
    } else if provider == "curseforge" {
        download::download_curseforge(vec![archive.file.clone()], STAGE, token.clone(), &nolog).await
    } else {
        download::download_all(vec![archive.file.clone()], STAGE, true, token.clone(), &nolog).await
    };
    if let Err(e) = got {
        return fail(e);
    }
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
            return fail(e);
        }
    };
    let taken: Vec<u16> = model::list().iter().map(|s| s.port).collect();
    let name = if title.trim().is_empty() { plan.name.clone() } else { title };
    let server = match model::create(&name, &plan.mc, &plan.loader, &plan.loader_version, model::next_free_port(&taken)) {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&zip);
            return fail(e);
        }
    };
    let id = server.id.clone();
    let dir = model::dir_of(&id);
    let skipped = plan.extra.len() + plan.manual.len(); // 만든 사람이 받기를 막아 둔 파일(서버에서는 받지 않는다)
    let pre: run::PreStep = Box::new(move |cancel, log| {
        Box::pin(async move {
            let need: u64 = plan.files.iter().map(|f| f.size.unwrap_or(0)).sum::<u64>() + SPACE_MARGIN;
            system::ensure_free_space(&dir, need)?;
            let files: Vec<DlFile> = plan.files.iter().filter_map(|f| Some(DlFile { url: f.url.clone(), path: dir.join(safe_rel(&f.rel)?), sha1: f.sha1.clone(), size: f.size })).collect();
            log(&format!("단계: {STAGE}"));
            let r = if plan.curseforge { download::download_curseforge(files, STAGE, cancel.clone(), log).await } else { download::download_all(files, STAGE, true, cancel.clone(), log).await };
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
        })
    });
    let sid = id.clone();
    tauri::async_runtime::spawn(async move {
        let r = run::install_now_pre(&app, &sid, CancellationToken::new(), Some(pre)).await;
        let payload = match r {
            Ok(_) => json!({ "id": sid, "ok": true }),
            Err(e) => json!({ "id": sid, "ok": false, "error": e }),
        };
        let _ = app.emit("server:installed", payload);
    });
    json!({ "ok": true, "created": id, "name": server.name })
}
