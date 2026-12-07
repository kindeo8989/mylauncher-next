// CurseForge API가 받는 주소를 주지 않는 파일(만든 사람이 외부 받기를 막아 둔 파일)을 받는 방법.
// Modrinth·GitHub에서도 못 찾은 파일만 여기로 온다: 내 PC의 똑같은 파일 → CurseForge CDN → (둘 다 안 되면) 직접 받을 파일.
//  - 지문(sha1)을 모르는 파일은 다루지 않는다. 받은 뒤에는 늘 지문을 확인한다.
//  - CDN 주소는 파일 번호와 이름으로 만든다: edge.forgecdn.net/files/<번호÷1000>/<나머지>/<이름>
//  - API 열쇠는 보내지 않고, 런처 이름(User-Agent)은 다른 요청과 똑같이 보낸다.
//  - 한 번만 받아 본다 (거부당해도 다시 시도하지 않는다). 서명된 원격 설정(curseforgeCdn: false)으로 끌 수 있다.
use super::PackFile;
use crate::game::download::{self, sha1_file, DlFile};
use crate::game::instance;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

const MAX_SCAN: usize = 5000;

// 막힌 파일 하나. file.url이 비어 있으면 CDN에서 받지 않는다(꺼져 있거나 주소를 만들 수 없음). manual은 끝내 못 받았을 때 쓸 "직접 받을 파일" 항목.
#[derive(Clone, Debug)]
pub struct Extra {
    pub file: PackFile,
    pub manual: Value,
}

// 파일 정보(API의 file)로 CDN 주소를 만든다. 원격 설정으로 꺼져 있거나, 지문이 없거나, 이름이 이상하면 None.
pub fn cdn_url(f: &Value) -> Option<String> {
    if crate::update::config::curseforge_cdn_off() {
        return None;
    }
    build_url(f)
}

fn build_url(f: &Value) -> Option<String> {
    super::curseforge::hash_of(f)?;
    let id = f["id"].as_u64().filter(|i| *i > 0)?;
    let name = f["fileName"].as_str().filter(|n| !n.contains(['/', '\\']) && super::safe_rel(n).is_some())?;
    let mut u = url::Url::parse("https://edge.forgecdn.net/files").ok()?;
    u.path_segments_mut().ok()?.push(&(id / 1000).to_string()).push(&(id % 1000).to_string()).push(name);
    Some(u.into())
}

// 찾아볼 폴더: 이 런처의 인스턴스들과 CurseForge 앱·Modrinth 앱·프리즘 런처 인스턴스들의 같은 종류 폴더
fn local_dirs(folder: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = instance::list().iter().map(|i| instance::dir_of(&i.id).join(folder)).collect();
    let children = |dir: PathBuf| std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        out.extend(children(PathBuf::from(home).join("curseforge").join("minecraft").join("Instances")).into_iter().map(|d| d.join(folder)));
    }
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        for root in super::import_local::modrinth_roots(&appdata) {
            out.extend(children(root.join("profiles")).into_iter().map(|d| d.join(folder)));
        }
        for dir in super::import_local::prism_instance_dirs(&appdata) {
            out.extend(children(dir).into_iter().flat_map(|d| [d.join(".minecraft").join(folder), d.join("minecraft").join(folder)]));
        }
    }
    out
}

// 새로 받을 파일 중 내 PC에 똑같은 것(크기·지문)이 있으면 받지 않고 복사한다. 원본은 읽기만 한다.
// 모드·리소스 팩·셰이더 팩 폴더 바로 아래의, 아직 없는 파일만. 돌려주는 값: (그래도 받아야 하는 파일, 복사한 개수)
pub fn reuse_local(files: Vec<DlFile>, dir: &Path, cancel: &CancellationToken) -> (Vec<DlFile>, usize) {
    const FOLDERS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
    let folder_of = |f: &DlFile| {
        let parent = f.path.strip_prefix(dir).ok()?.parent()?.to_str()?;
        FOLDERS.into_iter().find(|n| *n == parent)
    };
    let wanted: std::collections::HashSet<&str> = files.iter().filter(|f| !f.path.exists()).filter_map(folder_of).collect();
    if wanted.is_empty() {
        return (files, 0);
    }
    let index = build_index(&wanted.into_iter().map(String::from).collect::<Vec<_>>());
    reuse_from(files, &index, folder_of, cancel)
}

fn reuse_from(files: Vec<DlFile>, index: &LocalIndex, folder_of: impl Fn(&DlFile) -> Option<&'static str> + Sync, cancel: &CancellationToken) -> (Vec<DlFile>, usize) {
    let copied = crate::core::system::par_map(&files, |f| {
        let (Some(folder), Some(sha1), Some(size)) = (folder_of(f), f.sha1.as_deref(), f.size) else { return false };
        if f.path.exists() {
            return false;
        }
        let candidates = index.get(folder).and_then(|by_size| by_size.get(&size));
        candidates.into_iter().flatten().any(|src| !cancel.is_cancelled() && copy_checked(src, &f.path, sha1))
    });
    let count = copied.iter().filter(|c| **c).count();
    (files.into_iter().zip(copied).filter(|(_, c)| !c).map(|(f, _)| f).collect(), count)
}

// 폴더 종류(mods 등) → (파일 크기 → 그 크기의 파일들). 막힌 파일마다 폴더를 다시 훑지 않도록 설치 한 번에 한 번만 만든다.
pub type LocalIndex = HashMap<String, HashMap<u64, Vec<PathBuf>>>;

fn index_dirs(dirs: &[PathBuf]) -> HashMap<u64, Vec<PathBuf>> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for e in dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flat_map(|rd| rd.flatten().take(MAX_SCAN)) {
        if let Ok(m) = e.metadata() {
            if m.is_file() {
                by_size.entry(m.len()).or_default().push(e.path());
            }
        }
    }
    by_size
}

// 막힌 파일이 들어갈 폴더 종류들에 대해 내 PC의 파일 목록을 한 번에 만든다 (오래 걸릴 수 있어 별도 스레드에서 부른다)
pub fn build_index(folders: &[String]) -> LocalIndex {
    folders.iter().map(|f| (f.clone(), index_dirs(&local_dirs(f)))).collect()
}

// 크기가 같은 파일만 지문을 계산해 본다 (크기를 모르면 찾지 않는다)
fn find_indexed(candidates: &[PathBuf], sha1: &str) -> Option<PathBuf> {
    candidates.iter().find(|p| sha1_file(p).is_some_and(|got| got.eq_ignore_ascii_case(sha1))).cloned()
}

#[cfg(test)]
fn find_in(dirs: &[PathBuf], size: Option<u64>, sha1: &str) -> Option<PathBuf> {
    let size = size?;
    find_indexed(index_dirs(dirs).get(&size)?, sha1)
}

fn part_path(p: &Path) -> PathBuf {
    let mut tmp = p.to_path_buf().into_os_string();
    tmp.push(".part");
    PathBuf::from(tmp)
}

// 복사 도중에 꺼져도 반쪽 파일이 남지 않게 임시 이름으로 복사하고, 지문을 다시 확인한 뒤 바꾼다
fn copy_checked(src: &Path, dest: &Path, sha1: &str) -> bool {
    let Some(parent) = dest.parent() else { return false };
    let tmp = part_path(dest);
    let ok = std::fs::create_dir_all(parent).is_ok() && std::fs::copy(src, &tmp).is_ok() && sha1_file(&tmp).is_some_and(|got| got.eq_ignore_ascii_case(sha1)) && std::fs::rename(&tmp, dest).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
    ok
}

// 막힌 파일 하나를 받는다. 취소되면 CANCELLED 오류.
pub async fn get(f: &DlFile, folder: &str, cancel: &CancellationToken, index: &LocalIndex) -> Result<(), String> {
    let Some(sha1) = f.sha1.clone() else { return Err("파일 지문(sha1)을 몰라요".into()) };
    let file = f.clone();
    // 크기가 같은 후보만 꺼내 간다 (크기를 모르면 찾지 않는다)
    let candidates: Vec<PathBuf> = f.size.and_then(|s| index.get(folder)?.get(&s).cloned()).unwrap_or_default();
    let have = tauri::async_runtime::spawn_blocking(move || download::is_valid(&file, true) || find_indexed(&candidates, &sha1).is_some_and(|src| copy_checked(&src, &file.path, &sha1)))
        .await
        .unwrap_or(false);
    if have {
        return Ok(());
    }
    if f.url.is_empty() {
        return Err("받을 곳이 없어요".into());
    }
    once(f, cancel).await
}

// 막힌 모드팩 압축 파일 (이미 받아 둔 것이 있으면 그대로 쓴다)
pub async fn get_archive(f: &DlFile, cancel: &CancellationToken) -> Result<(), String> {
    if f.sha1.is_none() {
        return Err("파일 지문(sha1)을 몰라요".into());
    }
    if download::is_valid(f, true) {
        return Ok(());
    }
    once(f, cancel).await
}

async fn once(f: &DlFile, cancel: &CancellationToken) -> Result<(), String> {
    let r = download::download_once(f, cancel).await;
    if r.is_err() {
        let _ = tokio::fs::remove_file(part_path(&f.path)).await;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sha1::Digest;

    fn file(id: u64, name: &str) -> Value {
        json!({ "id": id, "fileName": name, "hashes": [{ "algo": 1, "value": "a".repeat(40) }] })
    }

    #[test]
    fn cdn_address_rules() {
        assert_eq!(build_url(&file(8169164, "a.jar")).unwrap(), "https://edge.forgecdn.net/files/8169/164/a.jar");
        // 나머지의 앞자리 0은 쓰지 않는다
        assert_eq!(build_url(&file(8169004, "a.jar")).unwrap(), "https://edge.forgecdn.net/files/8169/4/a.jar");
        // 이름의 특수문자는 주소용으로 바꾼다
        let u = build_url(&file(7283583, "A #1 100% [b]+c.zip")).unwrap();
        assert!(u.starts_with("https://edge.forgecdn.net/files/7283/583/A%20%231%20100%25"), "{u}");
        assert!(crate::packs::https_host_in(&u, &crate::packs::curseforge::DOWNLOAD_HOSTS));
        for bad in ["", "..", "../a.jar", "a\\b.jar", "a/b.jar", "c:a.jar"] {
            assert!(build_url(&file(1, bad)).is_none(), "{bad}");
        }
        // 지문이나 번호를 모르면 받지 않는다
        assert!(build_url(&json!({ "id": 5, "fileName": "a.jar", "hashes": [] })).is_none());
        assert!(build_url(&json!({ "fileName": "a.jar", "hashes": [{ "algo": 1, "value": "a".repeat(40) }] })).is_none());
    }

    // 미리 만든 목록에서 같은 파일을 찾아 복사한다 (인터넷 없이). 같은 크기라도 지문이 다르면 받으러 가고, 주소가 없으면 실패한다.
    #[tokio::test]
    async fn get_uses_prebuilt_index() {
        let d = std::env::temp_dir().join(format!("mln-blocked-idx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("same.jar"), b"aaa").unwrap();
        std::fs::write(src.join("other.jar"), b"bbb").unwrap();
        let index: LocalIndex = HashMap::from([("mods".to_string(), index_dirs(std::slice::from_ref(&src)))]);
        let sha = hex::encode(sha1::Sha1::digest(b"aaa"));
        let want = |name: &str, sha: &str| DlFile { url: String::new(), path: d.join("out").join(name), sha1: Some(sha.to_string()), size: Some(3) };
        let token = CancellationToken::new();
        let ok = want("x.jar", &sha);
        assert!(get(&ok, "mods", &token, &index).await.is_ok() && ok.path.exists());
        // 크기만 같고 지문이 다르면 찾지 못하고, 받을 주소도 없으니 실패
        let bad = want("y.jar", &"0".repeat(40));
        assert!(get(&bad, "mods", &token, &index).await.is_err() && !bad.path.exists());
        // 다른 폴더 종류의 목록에는 없다
        assert!(get(&want("z.jar", &sha), "shaderpacks", &token, &index).await.is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn reuse_copies_only_exact_missing_files() {
        let d = std::env::temp_dir().join(format!("mln-reuse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (src, dest) = (d.join("src"), d.join("dest"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(dest.join("mods")).unwrap();
        std::fs::write(src.join("other-name.jar"), b"aaa").unwrap();
        std::fs::write(dest.join("mods/have.jar"), b"old").unwrap();
        let sha = hex::encode(sha1::Sha1::digest(b"aaa"));
        let f = |rel: &str, sha1: &str| DlFile { url: String::new(), path: dest.join(rel), sha1: Some(sha1.into()), size: Some(3) };
        let index: LocalIndex = [("mods".to_string(), index_dirs(std::slice::from_ref(&src)))].into();
        let files = vec![f("mods/new.jar", &sha), f("mods/wrong.jar", &"0".repeat(40)), f("mods/have.jar", &sha), f("config/c.jar", &sha)];
        let folder = |f: &DlFile| (f.path.parent() == Some(dest.join("mods").as_path())).then_some("mods");
        let (rest, count) = reuse_from(files, &index, folder, &CancellationToken::new());
        assert_eq!(count, 1);
        assert_eq!(std::fs::read(dest.join("mods/new.jar")).unwrap(), b"aaa");
        let left: Vec<_> = rest.iter().map(|f| f.path.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(left, ["wrong.jar", "have.jar", "c.jar"]);
        assert_eq!(std::fs::read(dest.join("mods/have.jar")).unwrap(), b"old"); // 있는 파일은 덮어쓰지 않는다
        assert!(!dest.join("mods/wrong.jar").exists() && src.join("other-name.jar").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn local_copy_needs_same_hash() {
        let d = std::env::temp_dir().join(format!("mln-blocked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (a, out) = (d.join("a"), d.join("out"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::write(a.join("x.jar.disabled"), b"aaa").unwrap();
        std::fs::write(a.join("y.jar"), b"bbb").unwrap();
        let sha = hex::encode(sha1::Sha1::digest(b"aaa"));
        let dirs = [d.join("none"), a.clone()];
        let src = find_in(&dirs, Some(3), &sha).unwrap();
        assert!(src.ends_with("x.jar.disabled"));
        assert!(find_in(&dirs, Some(4), &sha).is_none() && find_in(&dirs, None, &sha).is_none() && find_in(&dirs, Some(3), &"0".repeat(40)).is_none());
        assert!(copy_checked(&src, &out.join("x.jar"), &sha) && out.join("x.jar").exists());
        // 지문이 다르면 아무것도 남기지 않는다
        assert!(!copy_checked(&a.join("y.jar"), &out.join("z.jar"), &sha));
        assert!(!out.join("z.jar").exists() && !out.join("z.jar.part").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
