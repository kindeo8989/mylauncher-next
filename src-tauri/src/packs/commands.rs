use super::*;

pub(super) fn source_of(provider: &str, project_id: &str, version_id: &str) -> Result<Source, String> {
    if !safe_api_id(project_id) || !safe_api_id(version_id) {
        return Err("모드팩 버전을 다시 골라 주세요.".into());
    }
    match provider {
        "modrinth" => Ok(Source::Modrinth { version_id: version_id.into() }),
        "curseforge" => Ok(Source::CurseForge { project_id: project_id.into(), file_id: version_id.into() }),
        "ftb" => Ok(Source::Ftb { pack_id: project_id.into(), version_id: version_id.into() }),
        _ => Err("모르는 곳이에요.".into()),
    }
}

#[tauri::command]
pub fn packs_install(app: AppHandle, provider: String, project_id: String, version_id: String, title: String, icon: Option<String>) -> Value {
    match source_of(&provider, &project_id, &version_id) {
        Ok(source) => start(app, Request { source, title: Some(title), icon, target: None }),
        Err(e) => fail(e),
    }
}

// 받아 둔 모드팩 파일(.mrpack, CurseForge zip)을 골라서 설치한다.
#[tauri::command]
pub async fn packs_import_file(app: AppHandle) -> Value {
    use tauri_plugin_dialog::DialogExt;
    // 개발용 빌드에서만: 환경 변수 MYLAUNCHER_TEST_IMPORT=파일 이면 파일 고르기 창 없이 그 파일을 불러온다 (자동 시험용). 배포판에는 이 코드가 없다.
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("MYLAUNCHER_TEST_IMPORT").map(PathBuf::from).filter(|p| p.is_file()) {
        return start(app, Request { source: Source::File(p), title: None, icon: None, target: None });
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dlg = app.dialog().file().set_title("모드팩 파일 선택").add_filter("모드팩·인스턴스 (.mrpack, .zip)", &["mrpack", "zip"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(path) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return json!({ "ok": false, "canceled": true }) };
    start(app, Request { source: Source::File(path), title: None, icon: None, target: None })
}

// 모드팩 파일(.mrpack, .zip)인지 확인한다 (끌어다 놓은 파일용).
pub(super) fn is_pack_file(p: &Path) -> bool {
    p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mrpack") || e.eq_ignore_ascii_case("zip"))
}

// 창에 끌어다 놓은 모드팩 파일을 새 인스턴스로 설치한다. 파일 고르기 창 없이 경로를 바로 받는다.
#[tauri::command]
pub fn packs_import_path(app: AppHandle, path: String) -> Value {
    let p = PathBuf::from(path);
    if !is_pack_file(&p) {
        return fail("모드팩 파일(.mrpack, .zip)만 끌어다 놓을 수 있어요.");
    }
    start(app, Request { source: Source::File(p), title: None, icon: None, target: None })
}

// 인스턴스의 모드팩에 새 버전이 있는지 확인한다 (런처 업데이트와는 별개).
#[tauri::command]
pub async fn packs_check_update(id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return json!({ "ok": true, "hasUpdate": false, "tracked": false }) };
    let Some(src) = inst.source.clone() else { return json!({ "ok": true, "hasUpdate": false, "tracked": false }) };
    let list = match src.provider.as_str() {
        "modrinth" => modrinth::versions(&src.project_id).await,
        "curseforge" => curseforge::versions(&src.project_id).await,
        "ftb" => ftb::versions(&src.project_id).await,
        _ => return json!({ "ok": true, "hasUpdate": false, "tracked": false }),
    };
    match list {
        Ok(l) => match pick_update(&l, &inst.mc_version, &inst.loader, &src.version_id) {
            Some(latest) => json!({ "ok": true, "tracked": true, "hasUpdate": true, "latest": latest, "current": src.version_name }),
            None => json!({ "ok": true, "tracked": true, "hasUpdate": false, "current": src.version_name }),
        },
        Err(e) => fail(e),
    }
}

// 번호의 첫 x.y.z (끝의 0은 뺀다: 1.0과 1.0.0은 같다). 화면 instances/packButton.ts의 core와 같은 규칙
fn version_core(v: &Value) -> Option<Vec<u64>> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"[0-9]+(?:\.[0-9]+)+").unwrap());
    let mut n: Vec<u64> = RE.find(v["number"].as_str()?)?.as_str().split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    while n.last() == Some(&0) {
        n.pop();
    }
    Some(n)
}

// 최신 순 버전 목록에서 "업데이트할 버전"을 고른다. 같은 마인크래프트 버전(과 모드 로더)용만 본다:
// 모드팩이 새 마인크래프트 버전으로 넘어간 것은 월드가 깨질 수 있어서 자동으로 권하지 않는다.
// 지금 쓰는 것보다 덜 안정된 버전도 권하지 않는다: 정식을 쓰면 정식만, 베타를 쓰면 정식·베타 (화면 instances/packButton.ts와 같은 규칙).
// 알파·베타를 쓸 때는 날짜만 새것인 더 낮은 번호(15.0.0-beta를 쓰는데 14.2.0)도 뺀다.
// 지금 버전이 그중 가장 새것이면(또는 맞는 버전이 없으면) None.
pub fn pick_update(list: &[Value], mc: &str, loader: &str, current_id: &str) -> Option<Value> {
    let risk = |v: &Value| match v["type"].as_str() {
        Some("beta") => 1,
        Some("alpha") => 2,
        _ => 0,
    };
    let current = list.iter().find(|v| v["id"].as_str() == Some(current_id));
    let mine = current.map_or(0, risk);
    let core = current.filter(|_| mine > 0).and_then(version_core);
    let lower = |v: &Value| core.as_ref().zip(version_core(v)).is_some_and(|(c, n)| n < *c);
    let fits = |v: &&Value| {
        let has = |key: &str, want: &str| v[key].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(want))));
        let loaders_known = v["loaders"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| !s.is_empty())));
        risk(v) <= mine && !lower(v) && has("mc", mc) && (loader == "vanilla" || !loaders_known || has("loaders", loader))
    };
    let newest = list.iter().find(fits)?;
    (newest["id"].as_str() != Some(current_id)).then(|| newest.clone())
}

#[tauri::command]
pub fn packs_update(app: AppHandle, id: String, version_id: String) -> Value {
    let Some(src) = instance::read(&id).filter(|i| i.managed.is_none()).and_then(|i| i.source) else { return fail("모드팩으로 만든 인스턴스가 아니에요.") };
    match source_of(&src.provider, &src.project_id, &version_id) {
        Ok(source) => start(app, Request { source, title: None, icon: None, target: Some(id) }),
        Err(e) => fail(e),
    }
}

// 실패한 설치·업데이트를 같은 것으로 다시 한다 (retry.rs). 받는 방법과 검사는 처음과 같다.
#[tauri::command]
pub async fn packs_retry(app: AppHandle) -> Value {
    match retry::take_request() {
        Ok(req) => start(app, req),
        Err(e) => fail(e),
    }
}

// 직접 받아야 하는 파일의 웹 페이지를 연다 (CurseForge·Modrinth 주소만).
// 모드팩 업데이트 전 "이번 업데이트로 바뀌는 것" (M): 새 버전의 파일 목록을 읽어 지금 모드팩 파일 목록과 비교한다.
// Modrinth·CurseForge는 모드팩 파일(수 MB)을 pack-cache에 받아 읽는다 (업데이트할 때 그대로 다시 쓴다). 막힌 파일은 비교하지 않는다.
#[tauri::command]
pub async fn packs_update_preview(id: String, version_id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let Some(src) = inst.source.clone() else { return fail("모드팩으로 만든 인스턴스가 아니에요.") };
    let source = match source_of(&src.provider, &src.project_id, &version_id) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let quiet = |_: &str| {};
    let plan = async {
        let cache = paths::user_data().join("pack-cache");
        let cancel = tokio_util::sync::CancellationToken::new();
        let archive = match &source {
            Source::Modrinth { version_id } => modrinth::archive(version_id, &cache).await?,
            Source::CurseForge { project_id, file_id } => curseforge::archive(project_id, file_id, &cache).await?,
            Source::Ftb { pack_id, version_id } => return ftb::plan(pack_id, version_id).await.map(|p| p.0),
            Source::File(_) => return Err("비교할 수 없어요.".to_string()),
        };
        if archive.blocked {
            return Err("이 모드팩은 미리 볼 수 없어요.".to_string());
        }
        if !archive.keep {
            if archive.source.provider == "curseforge" {
                download::download_curseforge(vec![archive.file.clone()], STAGE, cancel, &quiet).await?;
            } else {
                download::download_all(vec![archive.file.clone()], STAGE, true, cancel, &quiet).await?;
            }
        }
        let zp = archive.file.path.clone();
        let (index, manifest) =
            tauri::async_runtime::spawn_blocking(move || Ok::<_, String>((read_zip_json(&zp, "modrinth.index.json")?, read_zip_json(&zp, "manifest.json")?))).await.map_err(|e| e.to_string())??;
        match (index, manifest) {
            (Some(index), _) => modrinth::parse_index(&index),
            (None, Some(m)) if m["manifestType"] == "minecraftModpack" => curseforge::plan(&m, &quiet).await,
            _ => Err("모드팩 파일을 읽지 못했어요.".to_string()),
        }
    };
    match plan.await {
        Ok(plan) => {
            let mut old = read_tracked(&instance::dir_of(&id));
            let mut new: Vec<String> = plan.files.iter().map(|f| f.rel.clone()).collect();
            // 버전을 고정한 모드(U)는 바뀌지 않으므로 비교에서 빼고 이름만 알린다
            let id2 = id.clone();
            let guard = tauri::async_runtime::spawn_blocking(move || crate::mods::pins::pack_guard(&id2)).await.ok();
            if let Some(g) = &guard {
                old.retain(|r| !g.covers(r));
                new.retain(|r| !g.covers(r));
            }
            let mut v = crate::mods::patchnotes::summary(&crate::mods::patchnotes::pack_changes(&old, &new));
            v["pinned"] = json!(guard.map(|g| g.names).unwrap_or_default());
            v["ok"] = json!(true);
            v["known"] = json!(!old.is_empty()); // 예전 목록이 없으면(아주 옛 설치) 모두 "추가"로 보여 비교가 맞지 않는다
            v
        }
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub fn packs_open_link(app: AppHandle, url: String) -> String {
    if !https_host_in(&url, LINK_HOSTS) {
        return BAD_LINK.into();
    }
    open_in_browser(&app, &url).err().unwrap_or_default()
}

const BAD_LINK: &str = "열 수 없는 주소예요.";

// 브라우저에 넘길 주소: 검사할 때 읽은 모양 그대로 (적힌 글자에는 줄바꿈·따옴표·역슬래시가 섞여 있을 수 있다).
// 여는 부품(open)은 주소를 먼저 폴더 경로로 보아서, "https://github.com/?/../../…/Windows" 같은 것은 브라우저 대신 내 PC의 폴더를 연다 → 내 PC의 폴더·파일로 읽히는 주소는 열지 않는다.
fn browser_url(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok().filter(|u| u.scheme() == "https")?.to_string();
    (!Path::new(&u).exists()).then_some(u)
}

// 이미 검사한(https_host_in·web_link_trust 등) 주소를 기본 브라우저로 연다. 남이 적은 링크는 모두 이것으로 연다.
pub fn open_in_browser(app: &AppHandle, url: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let u = browser_url(url).ok_or(BAD_LINK)?;
    app.opener().open_url(u, None::<&str>).map_err(|e| format!("브라우저를 열지 못했어요. ({e})"))
}

// 바깥 인터넷 이름으로 보이는지: 점이 있어야 하고, 끝점·내부망 이름(.local·.lan·.internal 등)·끝이 숫자인 이름은 안 된다.
fn internal_free(host: &str) -> bool {
    const INTERNAL: [&str; 9] = ["localhost", "local", "lan", "internal", "intranet", "home", "corp", "private", "arpa"];
    if !host.contains('.') || host.ends_with('.') || host.starts_with('.') || host.contains("..") {
        return false;
    }
    let last = host.rsplit('.').next().unwrap_or("");
    !(INTERNAL.contains(&last) || last.chars().all(|c| c.is_ascii_digit()))
}

// 소개 글 속 링크가 열어도 되는 주소인지: https, 계정·포트 없음, 이름 있는 바깥 서버 (내 컴퓨터·IP 주소는 안 됨)
// 확인 없이 열어도 되는 곳이면 Some(true), 한 번 물어야 하면 Some(false), 못 여는 주소면 None.
pub fn web_link_trust(url: &str) -> Option<bool> {
    if url.len() > 2048 {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let url::Host::Domain(host) = u.host()? else { return None };
    if !internal_free(host) {
        return None;
    }
    Some(LINK_HOSTS.contains(&host))
}

// 열기 전 검사 (열어도 되면 None, 아니면 화면에 돌려줄 답). 공지·모드 원본 링크도 같은 검사를 쓴다.
pub fn link_gate(url: &str, confirmed: bool) -> Option<Value> {
    let Some(trusted) = web_link_trust(url) else { return Some(json!({ "ok": false, "error": "열 수 없는 주소예요." })) };
    if !trusted && !confirmed {
        let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        return Some(json!({ "ok": false, "needConfirm": true, "host": host }));
    }
    None
}

// 검사한 뒤 기본 브라우저로 연다.
pub fn open_checked(app: &AppHandle, url: String, confirmed: bool) -> Value {
    if let Some(stop) = link_gate(&url, confirmed) {
        return stop;
    }
    match open_in_browser(app, &url) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

// 소개 글 속 링크 열기. 처음 보는 사이트면 confirmed=false일 때 열지 않고 사이트 이름을 돌려준다 (화면이 한 번 묻는다).
#[tauri::command]
pub fn packs_open_web_link(app: AppHandle, url: String, confirmed: bool) -> Value {
    open_checked(&app, url, confirmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_gets_the_checked_address() {
        assert_eq!(browser_url("h\nttps:\\\\github.com\\a").as_deref(), Some("https://github.com/a"));
        assert_eq!(browser_url("https://github.com/a\" --x").as_deref(), Some("https://github.com/a%22%20--x"));
        for same in ["https://github.com/a/b?x=1&y=%ED%95%9C#part", "https://www.curseforge.com/minecraft/mc-mods/jei/files/123"] {
            assert_eq!(browser_url(same).as_deref(), Some(same));
        }
        let korean = browser_url("https://namu.wiki/w/한글 문서?글=값#끝").unwrap();
        assert_eq!(browser_url(&korean).as_deref(), Some(korean.as_str()));
        assert_eq!(browser_url("file:///C:/Windows"), None);
        // 윈도우가 내 PC의 폴더·파일로 읽는 주소는 열지 않는다 (지금 폴더의 드라이브에서 찾는다)
        let dir = std::env::current_dir().unwrap().to_string_lossy()[3..].replace('\\', "/");
        let up = dir.split('/').count() + 4; // 지금 폴더에서 드라이브 맨 위까지 (너무 많으면 경로가 길어져 윈도우가 못 찾는다)
        for (cut, file) in [("?/", ""), ("#/", ""), ("?/", "/Cargo.toml"), ("#/", "/Cargo.toml")] {
            let bad = format!("https://github.com/{cut}{}{dir}{file}", "../".repeat(up));
            assert!(Path::new(&bad).exists(), "{bad}"); // 이 시험이 헛돌지 않는지
                                                        // 막거나, 바꾼 주소가 더는 내 PC의 것이 아니거나 (폴더 이름의 빈칸은 %20이 된다)
            assert!(browser_url(&bad).is_none_or(|u| !Path::new(&u).exists()), "{bad}");
        }
        // 드라이브 맨 위의 폴더 (이름에 바뀔 글자가 없을 때)
        let top = dir.split('/').next().unwrap();
        if top.chars().all(|c| c.is_ascii_alphanumeric()) {
            assert_eq!(browser_url(&format!("https://github.com/?/{}{top}", "../".repeat(up))), None);
        }
    }
}
