// 다른 런처(CurseForge 앱·Modrinth 앱·프리즘 런처)에 이미 설치된 인스턴스를 찾아서, 복사해 MyLauncher 인스턴스로 만든다.
// 원본은 읽기만 한다 (쓰기·옮기기·지우기 없음). 복사본은 새 인스턴스 폴더에 만들고, 실패·취소하면 그 폴더를 지운다.
//  - import_scan: 기본 위치에서 찾아 목록으로 돌려준다. 화면에는 경로를 보내지 않고 key만 보낸다.
//  - import_pick_folder: 사용자가 고른 폴더(인스턴스 하나 또는 인스턴스들이 든 폴더)에서 찾는다.
//  - import_run: 고른 것을 하나씩 차례로 복사한다. 게임 본체·로더는 첫 플레이 때 기존 흐름이 받는다(version_id 비움).
use super::PackSource;
use crate::core::{jsonfile, logbus, system};
use crate::game::control::RunControl;
use crate::game::instance::{self, Overrides};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

mod copy;
mod read;
mod scan;
#[cfg(test)]
mod tests;

use copy::*;
use read::*;
pub(super) use read::{modrinth_roots, split_cf_loader};
pub(super) use scan::prism_instance_dirs;
use scan::*;
const TOGETHER_STAGE: &str = "가져오면서 게임 받는 중";
const SPACE_MARGIN: u64 = system::GB / 2;
const MAX_JSON: u64 = 64 * 1024 * 1024;
const SCAN_ENTRY_CAP: usize = 60_000; // 크기를 어림잡을 때 세는 파일 수 (이 이상이면 멈추고 어림값)
const MAX_PICK_CHILDREN: usize = 300;

// 인스턴스 폴더 맨 위에서 가져오지 않는 것 (소문자). 런처 전용 파일·기록·캐시.
const SKIP_TOP: [&str; 9] = ["logs", "crash-reports", ".cache", "minecraftinstance.json", "profile.json", "instance.json", "instance.cfg", "mmc-pack.json", "modlist.html"];

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub key: String,
    pub source: &'static str, // curseforge | modrinth | prism
    pub name: String,
    pub mc: String,
    pub loader: String,
    pub loader_version: String,
    pub game_dir: PathBuf,
    pub origin: String, // 원본 폴더 (이미 가져왔는지 알아볼 때 쓴다)
    pub pack: Option<PackSource>,
    pub tracked: Option<Vec<String>>, // 모드팩이 넣은 파일 목록 (알 수 있을 때만)
    pub max_ram: Option<i64>,
    pub why: String, // 가져올 수 없는 이유 (비어 있으면 가능)
}

static FOUND: Mutex<Option<HashMap<String, Candidate>>> = Mutex::new(None);

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn key_of(p: &Path) -> String {
    let mut h = Sha1::new();
    h.update(norm(p).as_bytes());
    hex::encode(h.finalize())[..16].to_string()
}

fn read_json_limited(p: &Path) -> Option<Value> {
    if std::fs::metadata(p).ok()?.len() > MAX_JSON {
        return None;
    }
    jsonfile::read_json_value(p)
}

fn is_reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0 // 심볼릭 링크·폴더 연결(정션)
}

// ---- 화면에 보낼 모양 ----

fn view(c: &Candidate, already: bool) -> Value {
    // 가져올 수 없는 것(이미 가져옴·이유 있음)은 화면에 크기가 안 나오니 재지 않는다
    let ok = c.why.is_empty() && !already;
    let (saves, (bytes, truncated)) = if ok {
        std::thread::scope(|s| {
            let h = s.spawn(|| measure_saves(&c.game_dir).0);
            (h.join().unwrap_or(0), measure(&c.game_dir, false, SCAN_ENTRY_CAP))
        })
    } else {
        (0, (0, false))
    };
    json!({
        "key": c.key, "source": c.source, "name": c.name, "mc": c.mc, "loader": c.loader, "loaderVersion": c.loader_version,
        "modCount": count_mods(&c.game_dir), "bytes": bytes, "saveBytes": saves, "approx": truncated,
        "pack": c.pack.as_ref().map(|p| p.title.clone()), "already": already, "ok": ok, "why": c.why,
    })
}

fn measure_saves(game: &Path) -> (u64, bool) {
    let saves = game.join("saves");
    let mut total = 0u64;
    let mut stack = vec![saves];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if is_reparse(&m) {
                continue;
            }
            seen += 1;
            if seen > SCAN_ENTRY_CAP {
                return (total, true);
            }
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    (total, false)
}

fn imported_origins() -> std::collections::HashSet<String> {
    instance::list().iter().filter_map(|i| i.origin.as_deref().map(|o| norm(Path::new(o)))).collect()
}

fn publish(scan: Scan) -> Value {
    let already = imported_origins();
    let mut map = HashMap::new();
    let mut items = vec![];
    let mut seen = std::collections::HashSet::new();
    let unique: Vec<Candidate> = scan.items.into_iter().filter(|c| seen.insert(c.key.clone())).collect();
    // 크기 재기가 느리니 인스턴스마다 동시에 한다 (순서는 그대로)
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Value>>> = unique.iter().map(|_| Mutex::new(None)).collect();
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(c) = unique.get(i) else { return };
                *slots[i].lock().unwrap() = Some(view(c, already.contains(&norm(Path::new(&c.origin)))));
            });
        }
    });
    for (c, slot) in unique.into_iter().zip(slots) {
        items.push(slot.into_inner().unwrap().unwrap_or(Value::Null));
        map.insert(c.key.clone(), c);
    }
    let mut found = FOUND.lock().unwrap();
    found.get_or_insert_with(HashMap::new).extend(map);
    json!({ "ok": true, "items": items, "failed": scan.failed.iter().map(|(s, r)| json!({ "source": s, "reason": r })).collect::<Vec<_>>() })
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_dir())
}

#[tauri::command]
pub async fn import_scan() -> Value {
    let (Some(home), Some(appdata)) = (env_dir("USERPROFILE"), env_dir("APPDATA")) else { return json!({ "ok": true, "items": [], "failed": [] }) };
    match tauri::async_runtime::spawn_blocking(move || publish(scan_defaults(&home, &appdata))).await {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

// 다른 곳(예: 직접 옮겨 둔 폴더)을 고른다.
#[tauri::command]
pub async fn import_pick_folder(app: AppHandle) -> Value {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    // 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_IMPORT_DIR=폴더면 고르기 창 없이 그 폴더를 쓴다 (자동 시험용)
    #[cfg(debug_assertions)]
    let test = env_dir("MYLAUNCHER_TEST_IMPORT_DIR");
    #[cfg(not(debug_assertions))]
    let test: Option<PathBuf> = None;
    let dir = match test {
        Some(d) => d,
        None => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let mut dlg = app.dialog().file().set_title("다른 런처의 인스턴스 폴더 선택");
            if let Some(w) = app.get_webview_window("main") {
                dlg = dlg.set_parent(&w);
            }
            dlg.pick_folder(move |f| {
                let _ = tx.send(f);
            });
            let Some(p) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
            p
        }
    };
    match tauri::async_runtime::spawn_blocking(move || {
        let scan = scan_picked(&dir);
        if scan.items.is_empty() && scan.failed.is_empty() {
            return json!({ "ok": false, "error": "이 폴더에서 인스턴스를 찾지 못했어요. CurseForge 앱·Modrinth 앱·프리즘 런처의 인스턴스 폴더를 골라 주세요." });
        }
        publish(scan)
    })
    .await
    {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

// ---- 가져오기 ----

fn size_text(b: u64) -> String {
    if b >= system::GB {
        format!("{:.1}GB", b as f64 / system::GB as f64)
    } else {
        format!("{:.0}MB", b as f64 / 1_048_576.0)
    }
}

fn emit_state(app: &AppHandle, id: &str, name: &str, text: &str, percent: Option<u8>, detail: &str) {
    let _ = app.emit("packs:state", json!({ "state": "running", "instanceId": id, "name": name, "text": text, "percent": percent, "detail": detail }));
}

// 모드팩 로고 주소 (Modrinth·CurseForge). 화면이 그림을 그릴 수 있는 서버(CSP에 있는 곳)의 https 주소만. 못 찾으면 None.
pub async fn pack_icon(provider: &str, project_id: &str) -> Option<String> {
    if !super::safe_api_id(project_id) {
        return None;
    }
    let url = match provider {
        "modrinth" => super::modrinth::get(&format!("{}/project/{project_id}", super::modrinth::API)).await.ok()?["icon_url"].as_str()?.to_string(),
        "curseforge" => {
            let v = super::curseforge::request(&format!("{}/mods/{project_id}", super::curseforge::API), None).await.ok()?;
            super::curseforge::logo_url(&v["data"]["logo"]).as_str()?.to_string()
        }
        _ => return None,
    };
    (url.len() < 500 && super::https_host_in(&url, &["cdn.modrinth.com", "media.forgecdn.net"])).then_some(url)
}

// 켤 때 한 번(화면이 부른다): 출처(Modrinth·CurseForge)를 아는 모드팩 인스턴스 중 로고가 없는 것에 로고를 채운다. 채운 개수.
#[tauri::command]
pub async fn import_fix_icons() -> Value {
    let todo: Vec<instance::Instance> =
        instance::list().into_iter().filter(|i| i.icon.is_none()).filter(|i| i.source.as_ref().is_some_and(|s| s.provider != "file" && !s.project_id.is_empty())).collect();
    let mut fixed = 0;
    for i in todo {
        let src = i.source.clone().unwrap();
        if let Some(url) = pack_icon(&src.provider, &src.project_id).await {
            // 그 사이에 바뀌었을 수 있으니 다시 읽어서 로고만 바꾼다
            let mut set = false;
            if instance::modify(&i.id, |cur| {
                if cur.icon.is_none() {
                    cur.icon = Some(url);
                    set = true;
                }
            })
            .is_ok()
                && set
            {
                fixed += 1;
            }
        }
    }
    json!({ "ok": true, "fixed": fixed })
}

// 한 개 가져오기: 파일을 복사하면서 게임(본체·Java·모드 로더)도 같이 받는다. 만들던 인스턴스 폴더는 복사가 실패·취소되면 지운다.
// 게임만 못 받았으면 인스턴스는 남기고 안내 글을 돌려준다 (처음 실행할 때 이어서 받는다).
async fn import_one(app: &AppHandle, c: &Candidate, with_saves: bool, control: &Arc<RunControl>) -> Result<(instance::Instance, Option<String>), String> {
    if !c.why.is_empty() {
        return Err(c.why.clone());
    }
    if !c.game_dir.is_dir() {
        return Err("원본 폴더를 찾지 못했어요. 폴더가 옮겨졌거나 지워졌을 수 있어요.".into());
    }
    let entries = system::blocking(|| collect(&c.game_dir, with_saves));
    let bytes: u64 = entries.iter().map(|e| e.2).sum();
    system::ensure_free_space(&crate::game::library::instances_dir(), bytes + SPACE_MARGIN)?;
    let mut inst = instance::create(&c.name, &c.mc, &c.loader, &c.loader_version, c.pack.clone(), None)?;
    let dir = instance::dir_of(&inst.id);
    let name = inst.name.clone();
    let id = inst.id.clone();
    logbus::log(app, format!("'{name}' 복사를 시작해요. (원본: {})", c.origin));
    logbus::log(app, format!("단계: {TOGETHER_STAGE}"));
    emit_state(app, &id, &name, TOGETHER_STAGE, Some(0), "");
    // 복사는 받기보다 훨씬 빨라서 합친 진행률에서는 가볍게 센다
    let mux = Arc::new(super::together::Mux::labeled(TOGETHER_STAGE, "복사", bytes / 8, super::GAME_WEIGHT));
    let show = {
        let (app, id, name) = (app.clone(), id.clone(), name.clone());
        move |line: &str| {
            if let Some((_, p)) = super::together::parse_percent(line) {
                emit_state(&app, &id, &name, TOGETHER_STAGE, Some(p), line.split_once(" · ").map_or("", |s| s.1));
            }
        }
    };
    let copy_fut = async {
        let (dir, control, mux, show) = (dir.clone(), control.clone(), mux.clone(), show.clone());
        tauri::async_runtime::spawn_blocking(move || {
            copy_files(&entries, &dir, &|| control.cancelled(), &|done, total| {
                show(&mux.mods((done * 100).checked_div(total).map_or(100, |v| v.min(100) as u8)));
            })
        })
        .await
        .map_err(|e| e.to_string())?
    };
    let java = crate::game::settings::JavaPrefs::new(&crate::game::settings::load(), None);
    let mut game_inst = inst.clone(); // 게임 받기는 사본으로 하고, 끝난 뒤 로더 정보만 가져온다
    let game_log = |t: &str| match super::together::parse_percent(t).and_then(|(stage, p)| mux.game(&stage, p)) {
        Some(line) => show(&line),
        None => logbus::log(app, format!(" [게임] {t}")), // 앞의 빈칸 때문에 화면의 진행 글자는 바뀌지 않는다
    };
    let game_fut = async {
        let r = crate::game::install_game(&mut game_inst, false, &java, control, &game_log).await.map(|_| ());
        if r.is_ok() {
            show(&mux.game_done());
        }
        r
    };
    let result = match super::together::run_together(copy_fut, game_fut).await {
        Ok((stats, game)) => {
            async {
                // 모드팩 로고 (못 받아도 가져오기는 계속한다)
                let icon = match &c.pack {
                    Some(p) => Some(pack_icon(&p.provider, &p.project_id).await),
                    None => None,
                };
                let version_id = game.is_ok().then(|| game_inst.version_id.clone());
                // 복사하는 동안 사용자가 바꾼 이름·설정이 사라지지 않게, 디스크에서 다시 읽어 가져오기가 정하는 칸만 바꿔 쓴다
                instance::update(&mut inst, |cur| {
                    cur.origin = Some(c.origin.clone());
                    if let Some(ram) = c.max_ram {
                        cur.settings = Overrides { max_ram: instance::clean_overrides(&json!({ "maxRam": ram })).max_ram, ..cur.settings.clone() };
                    }
                    if let Some(i) = icon {
                        cur.icon = i;
                    }
                    if let Some(v) = version_id {
                        cur.version_id = v;
                    }
                })?;
                if let Some(list) = &c.tracked {
                    jsonfile::write_json(&dir.join(super::TRACK_FILE), &json!({ "files": list }), false)?;
                }
                logbus::log(app, format!("가져오기 완료: {name} (파일 {}개, {})", stats.files, size_text(stats.bytes)));
                let note = game.err().map(|e| {
                    if control.cancelled() {
                        "파일은 가져왔어요. 게임 파일 받기는 취소했어요. 플레이를 누르면 이어서 받아요.".to_string()
                    } else {
                        format!("파일은 가져왔어요. 게임 파일은 받지 못했어요. 플레이를 누르면 이어서 받아요. ({e})")
                    }
                });
                if let Some(n) = &note {
                    logbus::log(app, format!("경고: {n}"));
                }
                Ok(note)
            }
            .await
        }
        Err(e) => Err(e),
    };
    match result {
        Ok(note) => Ok((inst, note)),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir); // 방금 만든 복사본이라 휴지통이 아니라 바로 지운다
            Err(e)
        }
    }
}

// 끝났을 때의 (이름, 못 한 것). 화면이 "이름: 못 한 것"으로 붙여 보이므로, 하나만 골랐으면 못 한 것에 이름을 또 적지 않는다.
// 여러 개를 골랐으면 하나만 들어왔어도 "인스턴스 1개"라고 한다 (다른 것의 실패가 들어온 것의 이름 뒤에 붙지 않게)
fn done_words(picked: usize, first: &str, made: usize, errors: &[(String, String)]) -> (String, Option<String>) {
    if picked == 1 {
        return (first.to_string(), errors.first().map(|(_, e)| e.clone()));
    }
    let note = errors.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join(" / ");
    (format!("인스턴스 {made}개"), (!note.is_empty()).then_some(note))
}

// 가져온 모드에서 악성코드 흔적을 찾았을 때의 안내. 우리 것은 복사본만 치웠고 원본은 건드리지 않으므로, 원래 런처에서 켜면 그대로 실행된다.
fn origin_note(infected: &[String]) -> Option<String> {
    let names = infected.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(", ");
    (!infected.is_empty()).then(|| format!("악성코드 흔적이 있던 모드가 원래 런처의 {names} 폴더에는 그대로 남아 있어요. 거기서도 지워 주세요."))
}

#[tauri::command]
pub fn import_run(app: AppHandle, keys: Vec<String>, with_saves: bool) -> Value {
    let picked: Vec<Candidate> = {
        let found = FOUND.lock().unwrap();
        let map = found.as_ref();
        let mut seen = std::collections::HashSet::new();
        keys.iter().filter(|k| seen.insert((*k).clone())).filter_map(|k| map.and_then(|m| m.get(k)).cloned()).collect()
    };
    if picked.is_empty() {
        return json!({ "ok": false, "error": "가져올 인스턴스를 다시 찾아 주세요." });
    }
    let done_already = imported_origins();
    let picked: Vec<Candidate> = picked.into_iter().filter(|c| !done_already.contains(&norm(Path::new(&c.origin)))).collect();
    if picked.is_empty() {
        return json!({ "ok": false, "error": "이미 가져온 인스턴스예요." });
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return json!({ "ok": false, "error": "게임이 켜져 있거나, 다른 것을 받는 중이거나, 게임 폴더를 옮기는 중이에요. 끝난 뒤 다시 해 주세요." });
    };
    let first = picked[0].name.clone();
    let _ = app.emit("packs:state", json!({ "state": "running", "instanceId": null, "name": first, "text": "준비하는 중", "percent": null, "detail": "" }));
    let app2 = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let (mut made, mut errors): (Vec<instance::Instance>, Vec<(String, String)>) = (vec![], vec![]);
        let mut infected: Vec<String> = vec![]; // 악성코드 흔적을 찾은 것의 원래 이름
        for c in &picked {
            if control.cancelled() {
                break;
            }
            match super::received::watched(&app, import_one(&app, c, with_saves, &control)).await {
                Ok((i, note)) => {
                    errors.extend(note.map(|n| (i.name.clone(), n)));
                    // 가져온 모드 악성코드 흔적 검사 (T). 끝나기 전에 게임을 켤 수 없게 end_task 전에 기다린다.
                    // 게임 받기를 취소해도 인스턴스는 남는다: 그때는 취소로 더 건너뛸 수 없으니 짧게만 기다린다
                    let log = |t: &str| {
                        logbus::log(&app, t);
                        if let Some(stage) = t.strip_prefix("단계: ") {
                            emit_state(&app, &i.id, &i.name, stage, None, "");
                        }
                    };
                    if !crate::mods::malware::check_before_done(i.id.clone(), !control.cancelled(), &control, &log).await.is_empty() {
                        infected.push(c.name.clone());
                    }
                    made.push(i);
                }
                Err(e) => {
                    if !control.cancelled() {
                        logbus::log(&app, format!("가져오기 실패: {} - {e}", c.name));
                        errors.push((c.name.clone(), format!("가져오지 못했어요. {e}")));
                    }
                }
            }
        }
        crate::game::end_task(&app);
        if made.is_empty() {
            let msg = if control.cancelled() {
                "가져오기를 취소했어요.".to_string()
            } else {
                errors.first().map(|(n, e)| format!("{n}: {e}")).unwrap_or_else(|| "가져오지 못했어요.".into())
            };
            let _ = app.emit("packs:state", json!({ "state": "error", "error": msg }));
        } else {
            let (name, note) = done_words(picked.len(), &made[0].name, made.len(), &errors);
            let origin = origin_note(&infected);
            if let Some(n) = &origin {
                logbus::log(&app, format!("경고: {n}"));
            }
            let _ = app.emit("packs:state", json!({ "state": "done", "result": { "instanceId": made[0].id, "name": name, "manual": [], "gameNote": note, "note": origin } }));
        }
    });
    tauri::async_runtime::spawn(async move {
        if task.await.is_err() {
            crate::game::end_task(&app2);
            let _ = app2.emit("packs:state", json!({ "state": "error", "error": "가져오기가 예상치 못하게 멈췄어요." }));
        }
    });
    json!({ "ok": true })
}
