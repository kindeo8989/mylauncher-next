// 인스턴스 관리 화면의 "리소스 팩"·"셰이더 팩" 탭: id로 지정한 인스턴스의 resourcepacks·shaderpacks 폴더를 다룬다.
// 보기·추가(zip 복사)·지우기(휴지통)·폴더 열기만 한다. 어떤 팩을 쓸지는 게임 안(옵션)에서 고른다.
// 서버 인스턴스에도 내가 넣은 팩은 넣고 지울 수 있다. 서버 목록이 받은 팩(상태 파일에 적힌 것)은 지우지 못한다 (모드 화면에서 끈다). 게임이 켜져 있는 동안에는 바꾸지 않는다.
use crate::core::system;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const MAX_ADD: usize = 100; // 한 번에 추가할 수 있는 파일 수
const MAX_LIST: usize = 1000;

// 팩 종류: 폴더 이름과 파일 하나의 크기 상한 (이보다 크면 팩이 아닌 파일일 가능성이 크다)
#[derive(Clone, Copy)]
enum Kind {
    Resource,
    Shader,
}

impl Kind {
    fn parse(s: &str) -> Option<Kind> {
        match s {
            "resourcepacks" => Some(Kind::Resource),
            "shaderpacks" => Some(Kind::Shader),
            _ => None,
        }
    }
    fn dir_name(self) -> &'static str {
        match self {
            Kind::Resource => "resourcepacks",
            Kind::Shader => "shaderpacks",
        }
    }
    fn max_bytes(self) -> u64 {
        match self {
            Kind::Resource => 1024 * 1024 * 1024,
            Kind::Shader => 200 * 1024 * 1024,
        }
    }
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 팩 이름 검사: 폴더·위쪽 폴더·윈도우가 못 쓰는 글자는 거부한다.
pub(in crate::mods) fn safe_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && name == name.trim() && !name.contains("..") && !name.chars().any(|c| c.is_control() || "<>:\"|?*/\\".contains(c))
}

pub(in crate::mods) fn is_zip(name: &str) -> bool {
    name.len() > 4 && name.to_lowercase().ends_with(".zip")
}

// 팩 폴더
fn dir_of(id: &str, kind: &str) -> Result<(Kind, PathBuf), String> {
    let kind = Kind::parse(kind).ok_or("알 수 없는 팩 종류예요.")?;
    let inst = crate::game::server::content::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    Ok((kind, crate::game::server::content::dir_of(&inst.id).join(kind.dir_name())))
}

fn editable(id: &str, kind: &str) -> Result<(Kind, PathBuf), String> {
    let (k, dir) = dir_of(id, kind)?;
    if let Some(why) = crate::game::server::content::blocked(id) {
        return Err(why);
    }
    Ok((k, dir))
}

// 목록: zip 파일과 폴더. 이름순.
pub fn list_packs(dir: &Path) -> Vec<Value> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(String, Value)> = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !safe_name(&name) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        if m.is_file() && is_zip(&name) {
            out.push((name.to_lowercase(), json!({ "name": name, "size": m.len(), "folder": false })));
        } else if m.is_dir() {
            out.push((name.to_lowercase(), json!({ "name": name, "size": 0, "folder": true })));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.into_iter().take(MAX_LIST).map(|x| x.1).collect()
}

// 서버 목록이 받은 팩의 이름들 (서버 인스턴스만 있다. 상태 파일에 적혀 있다)
fn server_packs(dir: &Path) -> Vec<String> {
    let kind = match dir.file_name().and_then(|n| n.to_str()) {
        Some("resourcepacks") => crate::mods::manifest::Kind::ResourcePack,
        Some("shaderpacks") => crate::mods::manifest::Kind::ShaderPack,
        _ => return vec![],
    };
    dir.parent().map(|game| crate::mods::state::read_pack_state(game, kind)).unwrap_or_default()
}

// 팩 안의 그림(pack.png): zip 안이나 폴더 안에서 읽어 작은 PNG data URL로. 없으면 null (그러면 화면이 인터넷에서 찾는다).
fn local_icon(dir: &Path, name: &str, folder: bool) -> Value {
    let icon = if folder {
        let p = dir.join(name).join("pack.png");
        std::fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() <= crate::mods::meta::MAX_LOGO_BYTES).and_then(|_| std::fs::read(&p).ok())
    } else {
        std::fs::File::open(dir.join(name)).ok().and_then(|f| zip::ZipArchive::new(f).ok()).and_then(|mut z| crate::mods::meta::read_entry(&mut z, "pack.png", crate::mods::meta::MAX_LOGO_BYTES))
    };
    icon.and_then(|b| crate::mods::meta::to_icon(&b)).map(Value::from).unwrap_or(Value::Null)
}

pub(in crate::mods) fn view(dir: &Path) -> Value {
    let server = server_packs(dir);
    let mut packs = list_packs(dir);
    for p in &mut packs {
        let mine = p["name"].as_str().is_some_and(|n| server.iter().any(|s| s.eq_ignore_ascii_case(n)));
        p["server"] = mine.into();
        let (name, folder) = (p["name"].as_str().unwrap_or("").to_string(), p["folder"] == true);
        p["icon"] = local_icon(dir, &name, folder);
    }
    json!({ "ok": true, "packs": packs })
}

// zip 파일들을 팩 폴더로 복사한다. 같은 이름이 있으면 덮어쓰지 않고 건너뛴다. 돌려주는 값: (넣은 이름들, 건너뛴 "이름: 이유"들)
pub fn add_files(dir: &Path, max_bytes: u64, sources: &[PathBuf]) -> (Vec<String>, Vec<String>) {
    use std::io::Read;
    let (mut added, mut skipped) = (vec![], vec![]);
    for src in sources.iter().take(MAX_ADD) {
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !safe_name(&name) || !is_zip(&name) {
            skipped.push(format!("{name}: 이름이 올바른 .zip 파일이 아니에요."));
            continue;
        }
        let size = match std::fs::metadata(src) {
            Ok(m) if m.is_file() => m.len(),
            _ => {
                skipped.push(format!("{name}: 파일을 읽지 못했어요."));
                continue;
            }
        };
        if size > max_bytes {
            skipped.push(format!("{name}: 파일이 너무 커요."));
            continue;
        }
        let mut head = [0u8; 2];
        if std::fs::File::open(src).and_then(|mut f| f.read_exact(&mut head)).is_err() || &head != b"PK" {
            skipped.push(format!("{name}: 올바른 zip 파일이 아니에요."));
            continue;
        }
        let dest = dir.join(&name);
        if dest.exists() {
            skipped.push(format!("{name}: 같은 이름의 팩이 이미 있어요."));
            continue;
        }
        let tmp = dir.join(format!("{name}.part"));
        let copied = std::fs::create_dir_all(dir).and_then(|_| std::fs::copy(src, &tmp)).and_then(|_| std::fs::rename(&tmp, &dest));
        match copied {
            Ok(()) => added.push(name),
            Err(_) => {
                let _ = std::fs::remove_file(&tmp);
                skipped.push(format!("{name}: 복사하지 못했어요."));
            }
        }
    }
    if sources.len() > MAX_ADD {
        skipped.push(format!("한 번에 {MAX_ADD}개까지만 넣을 수 있어요."));
    }
    (added, skipped)
}

async fn add_and_view(dir: PathBuf, max_bytes: u64, sources: Vec<PathBuf>) -> Value {
    let d = dir.clone();
    let (added, skipped) = tauri::async_runtime::spawn_blocking(move || add_files(&d, max_bytes, &sources)).await.unwrap_or_default();
    let mut v = view(&dir);
    v["added"] = json!(added);
    v["skipped"] = json!(skipped);
    v
}

// 팩 폴더 안의 그림을 찾을 때 쓰는 폴더 (인터넷 조회용)
pub(in crate::mods) fn dir_for_online(id: &str, kind: &str) -> Option<PathBuf> {
    dir_of(id, kind).ok().map(|x| x.1)
}

#[tauri::command]
pub async fn inst_packs_list(id: String, kind: String) -> Value {
    match dir_of(&id, &kind) {
        Err(e) => fail(e),
        Ok((_, dir)) => view(&dir),
    }
}

#[tauri::command]
pub async fn inst_pack_delete(id: String, kind: String, name: String) -> Value {
    let (k, dir) = match editable(&id, &kind) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let _lock = match crate::game::server::content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "팩 지우기 전").await;
    // 목록에 있는 이름만 지운다 (경로 문자가 섞인 이름은 목록에 없다)
    if !list_packs(&dir).iter().any(|p| p["name"] == name.as_str()) {
        return fail("팩을 찾지 못했어요.");
    }
    if server_packs(&dir).iter().any(|s| s.eq_ignore_ascii_case(&name)) {
        return fail("서버가 받은 팩이라 여기서 지울 수 없어요. 모드 화면의 선택 팩에서 끄세요.");
    }
    // [되돌리기]에 쓸 기록 (모드 지우기와 같다. 폴더로 된 팩은 담지 않아 None)
    let undo = {
        let (id, dir, name) = (id.clone(), dir.clone(), name.clone());
        tauri::async_runtime::spawn_blocking(move || crate::mods::instance_mods::keep_for_undo(&id, &dir, k.dir_name(), &[name])).await.unwrap_or_default()
    };
    if system::move_to_trash(&dir.join(&name)).is_err() {
        return fail("휴지통으로 보내지 못했어요. 다른 프로그램이 쓰고 있는지 확인해 주세요.");
    }
    let mut v = view(&dir);
    v["undo"] = json!(undo);
    v
}

// "파일 추가" 버튼: 파일 고르기 창에서 zip을 여러 개 고른다.
#[tauri::command]
pub async fn inst_packs_add(app: AppHandle, id: String, kind: String) -> Value {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    let (k, dir) = match editable(&id, &kind) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "팩 넣기 전").await;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let title = if matches!(k, Kind::Resource) { "추가할 리소스 팩 선택 (.zip)" } else { "추가할 셰이더 팩 선택 (.zip)" };
    let mut dlg = app.dialog().file().set_title(title).add_filter("팩", &["zip"]);
    if let Some(w) = app.get_webview_window("main") {
        dlg = dlg.set_parent(&w);
    }
    dlg.pick_files(move |f| {
        let _ = tx.send(f);
    });
    let picked: Vec<PathBuf> = rx.await.ok().flatten().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect();
    if picked.is_empty() {
        return json!({ "ok": false, "canceled": true });
    }
    // 고르는 창이 열려 있는 동안은 잡지 않고, 고른 뒤에 다시 검사하며 잡는다
    let _lock = match crate::game::server::content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    add_and_view(dir, k.max_bytes(), picked).await
}

// 끌어다 놓기
#[tauri::command]
pub async fn inst_packs_add_paths(id: String, kind: String, files: Vec<String>) -> Value {
    let (k, dir) = match editable(&id, &kind) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let _lock = match crate::game::server::content::lock_for_edit(&id) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    crate::game::timemachine::auto(&id, "팩 넣기 전").await;
    add_and_view(dir, k.max_bytes(), files.into_iter().map(PathBuf::from).collect()).await
}

#[tauri::command]
pub fn inst_packs_open_folder(app: AppHandle, id: String, kind: String) -> String {
    let dir = match dir_of(&id, &kind) {
        Ok((_, d)) => d,
        Err(e) => return e,
    };
    let _ = std::fs::create_dir_all(&dir);
    system::open_path(&app, &dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_adds_packs() {
        let root = std::env::temp_dir().join(format!("mln-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (src, dir) = (root.join("src"), root.join("resourcepacks"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(dir.join("FolderPack")).unwrap();
        std::fs::write(src.join("한글 팩.zip"), b"PKxx").unwrap();
        std::fs::write(src.join("fake.zip"), b"nope").unwrap();
        std::fs::write(src.join("a.txt"), b"PK").unwrap();
        std::fs::write(dir.join("old.zip"), b"PK").unwrap();
        std::fs::write(src.join("old.zip"), b"PKnew").unwrap();
        let files: Vec<PathBuf> = ["한글 팩.zip", "fake.zip", "a.txt", "old.zip"].iter().map(|n| src.join(n)).collect();
        let (added, skipped) = add_files(&dir, 1024, &files);
        assert_eq!(added, vec!["한글 팩.zip"]);
        assert_eq!(skipped.len(), 3);
        assert_eq!(std::fs::read(dir.join("old.zip")).unwrap(), b"PK"); // 덮어쓰지 않는다
        let names: Vec<String> = list_packs(&dir).iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, vec!["FolderPack", "old.zip", "한글 팩.zip"]);
        assert!(!safe_name("../x.zip") && !safe_name("a/b.zip") && safe_name("a b.zip"));
        let _ = std::fs::remove_dir_all(root);
    }
}
