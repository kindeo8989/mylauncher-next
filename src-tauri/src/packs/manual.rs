// 직접 받아야 하는 파일: CurseForge에서 만든 사람이 런처 받기를 막아 둔 모드.
// 런처가 대신 받지 않는다. 사용자가 브라우저로 받으면, 다운로드 폴더에서 찾아 인스턴스에 넣어 준다 (프리즘 런처와 같은 방식).
//  - 목록은 인스턴스의 .mylauncher-manual.json에 적어 둔다 (모드팩이 덮어쓸 수 없는 이름).
//  - 다운로드 폴더의 맨 위 파일만 본다. 이름이 같거나(브라우저가 "(1)"을 붙여도 되게) 크기가 같은 파일을 후보로 삼고,
//    지문(sha1)이 맞을 때만 가져온다. 지문을 모르는 파일은 이름이 정확히 같을 때만 가져온다.
//  - 다운로드 폴더의 원본은 지우지 않고 복사한다.
use super::{is_sha1, safe_rel};
use crate::core::jsonfile;
use crate::game::download::sha1_file;
use crate::game::instance;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const FILE: &str = ".mylauncher-manual.json";
const MAX_SCAN: usize = 5000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    pub name: String,
    pub folder: String, // mods | resourcepacks | shaderpacks
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    // 만든 사람의 GitHub 저장소 주소 (모드 페이지에 적혀 있을 때만). 직접 받을 때 참고용 링크.
    #[serde(rename = "sourceUrl")]
    pub source_url: Option<String>,
}

impl Item {
    fn target(&self, dir: &Path) -> Option<PathBuf> {
        if self.name.contains(['/', '\\']) || !["mods", "resourcepacks", "shaderpacks"].contains(&self.folder.as_str()) {
            return None;
        }
        Some(dir.join(safe_rel(&format!("{}/{}", self.folder, self.name))?))
    }
}

pub fn save(dir: &Path, items: &[Value]) {
    let list: Vec<Item> = items.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
    if list.is_empty() {
        let _ = std::fs::remove_file(dir.join(FILE));
    } else {
        let _ = jsonfile::write_json(&dir.join(FILE), &list, true);
    }
}

// 아직 인스턴스에 없는 파일들
pub fn pending(dir: &Path) -> Vec<Item> {
    let list: Vec<Item> = jsonfile::read_json(&dir.join(FILE)).unwrap_or_default();
    list.into_iter()
        .filter(|i| i.target(dir).is_some_and(|t| !t.exists()))
        .map(|mut i| {
            i.url = i.url.map(|u| download_page(&u));
            // 파일에 적힌 소스 주소는 믿지 않고, GitHub 저장소 주소만 다시 만들어 쓴다
            i.source_url = i.source_url.and_then(|s| super::github::repo_of(&s)).map(|(o, r)| format!("https://github.com/{o}/{r}"));
            i
        })
        .collect()
}

// CurseForge의 파일 설명 페이지(…/files/123) 주소를 받기 페이지(…/download/123)로 바꾼다.
// 받기 페이지는 열면 몇 초 뒤 브라우저가 알아서 받기 시작한다. (예전에 저장된 목록의 주소도 여기서 바뀐다)
pub fn download_page(url: &str) -> String {
    match url.rsplit_once("/files/") {
        Some((head, id)) if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => format!("{head}/download/{id}"),
        _ => url.to_string(),
    }
}

// 다운로드 폴더(맨 위)의 파일 목록: (경로, 이름, 크기)
fn scan(downloads: &Path) -> Vec<(PathBuf, String, u64)> {
    let Ok(rd) = std::fs::read_dir(downloads) else { return vec![] };
    rd.flatten()
        .take(MAX_SCAN)
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (e.path(), e.file_name().to_string_lossy().to_string(), m.len()))
        })
        .collect()
}

// 이 항목에 맞는 파일을 찾는다.
fn find(item: &Item, files: &[(PathBuf, String, u64)]) -> Option<PathBuf> {
    let ext = Path::new(&item.name).extension().map(|e| e.to_string_lossy().to_lowercase());
    match item.sha1.as_deref().filter(|s| is_sha1(s)) {
        Some(want) => files
            .iter()
            .filter(|(p, name, size)| {
                let same_ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()) == ext;
                same_ext && (name == &item.name || item.size == Some(*size))
            })
            .find(|(p, _, _)| sha1_file(p).is_some_and(|got| got.eq_ignore_ascii_case(want)))
            .map(|(p, _, _)| p.clone()),
        None => files.iter().find(|(_, name, size)| name == &item.name && item.size.is_none_or(|s| s == *size)).map(|(p, _, _)| p.clone()),
    }
}

// 다운로드 폴더에서 찾아 인스턴스로 복사한다. 가져온 파일 이름들을 돌려준다.
pub fn import_from(dir: &Path, downloads: &Path) -> Vec<String> {
    let files = scan(downloads);
    let mut done = vec![];
    for item in pending(dir) {
        let (Some(target), Some(src)) = (item.target(dir), find(&item, &files)) else { continue };
        let Some(parent) = target.parent() else { continue };
        if std::fs::create_dir_all(parent).is_err() {
            continue;
        }
        // 복사 도중에 꺼져도 반쪽 파일이 모드 폴더에 남지 않게 임시 이름으로 복사한 뒤 바꾼다
        let tmp = parent.join(format!("{}.part", item.name));
        if std::fs::copy(&src, &tmp).is_ok() && std::fs::rename(&tmp, &target).is_ok() {
            done.push(item.name);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    done
}

fn view(dir: &Path, imported: Vec<String>) -> Value {
    json!({ "ok": true, "imported": imported, "remaining": pending(dir) })
}

fn dir_for(id: &str) -> Option<PathBuf> {
    instance::read(id).map(|_| instance::dir_of(id))
}

#[tauri::command]
pub async fn packs_manual_list(id: String) -> Value {
    match dir_for(&id) {
        Some(d) => view(&d, vec![]),
        None => json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }),
    }
}

#[tauri::command]
pub async fn packs_manual_import(app: AppHandle, id: String) -> Value {
    let Some(dir) = dir_for(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let Ok(downloads) = app.path().download_dir() else { return json!({ "ok": false, "error": "다운로드 폴더를 찾지 못했어요." }) };
    let d = dir.clone();
    let imported = tauri::async_runtime::spawn_blocking(move || import_from(&d, &downloads)).await.unwrap_or_default();
    view(&dir, imported)
}

// 아직 못 받은 파일의 페이지를 브라우저로 모두 연다 (CurseForge 주소만).
#[tauri::command]
pub async fn packs_manual_open_all(app: AppHandle, id: String) -> Value {
    use tauri_plugin_opener::OpenerExt;
    let Some(dir) = dir_for(&id) else { return json!({ "ok": false, "error": "인스턴스를 찾지 못했어요." }) };
    let mut opened = 0;
    for item in pending(&dir) {
        let Some(url) = item.url.filter(|u| super::https_host_in(u, &["www.curseforge.com"])) else { continue };
        if app.opener().open_url(url, None::<&str>).is_ok() {
            opened += 1;
            tokio::time::sleep(std::time::Duration::from_millis(400)).await; // 브라우저가 탭을 순서대로 열게 조금씩 쉰다
        }
    }
    json!({ "ok": true, "opened": opened })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha1::Digest;

    fn sha(b: &[u8]) -> String {
        hex::encode(sha1::Sha1::digest(b))
    }

    fn tempfile_dir(base: &Path, name: &str) -> PathBuf {
        let p = base.join(name);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn imports_only_verified_files() {
        let d = std::env::temp_dir().join(format!("mln-manual-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (inst, dl) = (d.join("inst"), d.join("dl"));
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        save(
            &inst,
            &[
                json!({ "name": "a.jar", "folder": "mods", "url": "https://www.curseforge.com/x", "sha1": sha(b"aaa"), "size": 3 }),
                json!({ "name": "b.jar", "folder": "mods", "sha1": sha(b"bbb"), "size": 3 }),
                json!({ "name": "c.zip", "folder": "shaderpacks" }),
                json!({ "name": "../evil.jar", "folder": "mods" }),
                json!({ "name": "d.jar", "folder": "config" }),
            ],
        );
        assert_eq!(pending(&inst).len(), 3); // 이상한 이름·폴더는 목록에서 빠진다
        // 소스 주소는 GitHub 저장소일 때만 남는다
        let s = tempfile_dir(&d, "src");
        save(
            &s,
            &[
                json!({ "name": "g.jar", "folder": "mods", "sourceUrl": "https://github.com/o/r/tree/main" }),
                json!({ "name": "h.jar", "folder": "mods", "sourceUrl": "https://evil.example/o/r" }),
            ],
        );
        let p = pending(&s);
        assert_eq!(p[0].source_url.as_deref(), Some("https://github.com/o/r"));
        assert_eq!(p[1].source_url, None);
        assert_eq!(download_page("https://www.curseforge.com/minecraft/mc-mods/entityculling/files/4763646"), "https://www.curseforge.com/minecraft/mc-mods/entityculling/download/4763646");
        assert_eq!(download_page("https://www.curseforge.com/minecraft/mc-mods/x/download/1"), "https://www.curseforge.com/minecraft/mc-mods/x/download/1");
        assert_eq!(download_page("https://www.curseforge.com/minecraft/mc-mods/x/files/all"), "https://www.curseforge.com/minecraft/mc-mods/x/files/all");
        std::fs::write(dl.join("a (1).jar"), b"aaa").unwrap(); // 브라우저가 이름을 바꿔도 크기·지문으로 찾는다
        std::fs::write(dl.join("b.jar"), b"xxx").unwrap(); // 이름은 같지만 지문이 다르다 → 가져오지 않는다
        std::fs::write(dl.join("c.zip"), b"ccc").unwrap(); // 지문을 모르면 이름이 같을 때만
        let mut got = import_from(&inst, &dl);
        got.sort();
        assert_eq!(got, vec!["a.jar", "c.zip"]);
        assert_eq!(std::fs::read(inst.join("mods").join("a.jar")).unwrap(), b"aaa");
        assert!(inst.join("shaderpacks").join("c.zip").exists() && !inst.join("mods").join("b.jar").exists());
        assert!(dl.join("a (1).jar").exists()); // 원본은 그대로
        assert_eq!(pending(&inst).iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["b.jar"]);
        save(&inst, &[]);
        assert!(!inst.join(FILE).exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
