// 서버 모드 폴더를 서버 기준으로 되돌리기 (RPG 서버 인스턴스 전용).
// 평소 동기화는 서버 목록에 없는 모드를 지우지 않고 알리기만 한다. 이 기능은 한 번 눌러서 서버 목록과 똑같이 맞춘다:
//  - 직접 넣은 모드(서버 목록에도, 런처가 설치한 기록에도 없는 jar)는 휴지통으로
//  - 꺼 둔 필수 서버 모드는 다시 켜기
//  - 없거나 내용이 다른 서버 모드는 다시 받기 (동기화를 무결성 검사로 돌린다)
// 골라 쓰는 모드(optional)의 켜기·끄기 선택은 그대로 둔다. config 폴더는 건드리지 않는다 (이번 범위 밖).
use crate::core::{logbus, system};
use crate::game::instance;
use crate::mods::{manifest, state, sync};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub trash: Vec<String>,      // 휴지통으로 갈 직접 넣은 모드 (꺼 둔 것은 .disabled까지 적는다)
    pub enable: Vec<String>,     // 다시 켤 필수 서버 모드 (켠 뒤의 이름)
    pub redownload: Vec<String>, // 다시 받을 서버 모드
}

fn base(name: &str) -> &str {
    name.strip_suffix(".disabled").unwrap_or(name)
}

// local: mods 폴더의 파일 이름들, listed: 서버 목록의 모드 파일 이름(소문자, 골라 쓰기 포함), previous: 런처가 설치했다고 기록한 이름들
// required: 이번에 받아야 하는 서버 모드 (이름, 지금 파일이 목록과 같은지)
pub fn plan(local: &[String], listed: &HashSet<String>, previous: &[String], required: &[(String, bool)]) -> Plan {
    let mine: HashSet<String> = listed.iter().cloned().chain(previous.iter().map(|n| n.to_lowercase())).collect();
    let is_jar = |n: &str| base(n).to_lowercase().ends_with(".jar");
    let mut p = Plan::default();
    for name in local {
        if is_jar(name) && !mine.contains(&base(name).to_lowercase()) {
            p.trash.push(name.clone());
        }
    }
    let has = |n: &str| local.iter().any(|l| l.eq_ignore_ascii_case(n));
    for (name, same) in required {
        if has(name) {
            if !same {
                p.redownload.push(name.clone());
            }
        } else if has(&format!("{name}.disabled")) {
            p.enable.push(name.clone());
        } else {
            p.redownload.push(name.clone());
        }
    }
    p
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn view(p: &Plan, dry_run: bool) -> Value {
    json!({ "ok": true, "dryRun": dry_run, "trash": p.trash, "enable": p.enable, "redownload": p.redownload })
}

// dry_run=true: 바뀔 것만 알려 준다. false: 실제로 되돌린다 (게임 중·받는 중에는 거부).
#[tauri::command]
pub async fn mods_restore_server(app: AppHandle, dry_run: bool) -> Value {
    if crate::game::is_busy(instance::SERVER_ID) {
        return fail("게임이 켜져 있거나 받는 중에는 할 수 없어요.");
    }
    if instance::read(instance::SERVER_ID).is_none() {
        return fail("RPG 서버 인스턴스가 없어요.");
    }
    let game = instance::dir_of(instance::SERVER_ID);
    let mods_dir = game.join("mods");
    let settings = crate::game::settings::load();
    let manifest = match manifest::fetch_manifest(settings["previewChannel"] == true, &CancellationToken::new()).await {
        Ok(m) => m,
        Err(e) => return fail(format!("서버 모드 목록을 받지 못했어요. ({e})")),
    };
    let enabled = state::read_enabled_optional();
    let (local, listed, required) = {
        let (mods_dir, manifest, enabled) = (mods_dir.clone(), manifest.clone(), enabled.clone());
        match tauri::async_runtime::spawn_blocking(move || {
            let local = names(&mods_dir);
            let listed: HashSet<String> = manifest["files"].as_array().into_iter().flatten().filter_map(|f| manifest::safe_mod_file_name(f["path"].as_str()?)).map(|n| n.to_lowercase()).collect();
            let required: Vec<(String, bool)> = manifest::select_wanted(&manifest, &enabled)
                .into_iter()
                .map(|i| {
                    let file = mods_dir.join(&i.name);
                    let same = std::fs::metadata(&file).map(|m| m.len() == i.size).unwrap_or(false) && state::sha256_file(&file).as_deref() == Some(i.sha256.as_str());
                    (i.name, same)
                })
                .collect();
            (local, listed, required)
        })
        .await
        {
            Ok(v) => v,
            Err(e) => return fail(e.to_string()),
        }
    };
    let p = plan(&local, &listed, &state::read_state(&game), &required);
    if dry_run {
        return view(&p, true);
    }
    let Some(control) = crate::game::begin_task(&app) else {
        return fail("게임이 켜져 있거나, 다른 것을 받는 중이거나, 게임 폴더를 옮기는 중이에요. 끝난 뒤 다시 해 주세요.");
    };
    let log = {
        let app = app.clone();
        move |t: &str| logbus::log(&app, t)
    };
    log("서버 기준으로 되돌리는 중...");
    let result: Result<(), String> = async {
        {
            let (mods_dir, trash, enable) = (mods_dir.clone(), p.trash.clone(), p.enable.clone());
            tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
                for n in &trash {
                    system::move_to_trash(&mods_dir.join(n)).map_err(|e| format!("{n}: {e}"))?;
                }
                for n in &enable {
                    std::fs::rename(mods_dir.join(format!("{n}.disabled")), mods_dir.join(n)).map_err(|e| format!("{n}: {e}"))?;
                }
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())??;
        }
        for n in &p.trash {
            log(&format!("직접 넣은 모드를 휴지통으로: {n}"));
        }
        for n in &p.enable {
            log(&format!("꺼진 서버 모드를 다시 켬: {n}"));
        }
        log("단계: 모드 확인 중");
        // 무결성 검사로 동기화: 내용이 다른 서버 모드를 다시 받는다. 골라 쓰는 모드 선택은 그대로 쓴다.
        sync::sync_for_start(&app, &game, &log, true, false, settings["previewChannel"] == true, control.token()).await
    }
    .await;
    crate::game::end_task(&app);
    match result {
        Ok(()) => {
            log("서버 기준으로 되돌렸어요.");
            view(&p, false)
        }
        Err(e) => fail(if control.cancelled() { "되돌리기를 취소했어요.".to_string() } else { e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn plans_trash_enable_and_redownload() {
        let local = s(&["core-1.0.jar", "mine.jar", "old-launcher-installed.jar", "mine2.jar.disabled", "off-required.jar.disabled", "bad.jar", "notes.txt"]);
        let listed: HashSet<String> = ["core-1.0.jar", "off-required.jar", "bad.jar", "missing.jar", "optional-on.jar"].iter().map(|x| x.to_string()).collect();
        let previous = s(&["Old-Launcher-Installed.jar"]);
        let required = vec![("core-1.0.jar".to_string(), true), ("off-required.jar".to_string(), false), ("bad.jar".to_string(), false), ("missing.jar".to_string(), false)];
        let p = plan(&local, &listed, &previous, &required);
        // 직접 넣은 것(꺼 둔 것 포함)만 휴지통. 런처가 설치한 옛 모드·서버 모드·txt는 그대로
        assert_eq!(p.trash, s(&["mine.jar", "mine2.jar.disabled"]));
        assert_eq!(p.enable, s(&["off-required.jar"]));
        assert_eq!(p.redownload, s(&["bad.jar", "missing.jar"]));
    }

    #[test]
    fn nothing_to_do_when_already_matching() {
        let local = s(&["a.jar"]);
        let listed: HashSet<String> = ["a.jar".to_string()].into();
        assert_eq!(plan(&local, &listed, &[], &[("a.jar".to_string(), true)]), Plan::default());
    }

    #[test]
    fn optional_not_selected_is_neither_trashed_nor_downloaded() {
        // 골라 쓰기 모드를 끄고 있으면 파일이 없다. 서버 목록에는 있으니 직접 넣은 것으로 보지 않고, 받을 목록(required)에도 없다.
        let listed: HashSet<String> = ["opt.jar".to_string(), "req.jar".to_string()].into();
        let p = plan(&s(&["req.jar", "opt.jar"]), &listed, &[], &[("req.jar".to_string(), true)]);
        assert_eq!(p, Plan::default());
    }
}
