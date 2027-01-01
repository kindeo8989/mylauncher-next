// 월드 zip 풀기 (찾기 화면의 "월드" 받기, CurseForge). 받은 zip을 임시 폴더에 풀어 검사한 뒤 saves 폴더로 옮긴다.
// - zip 안 경로 검사: `..`·절대 경로·드라이브(:)·링크는 거부 (packs::safe_rel), 풀었을 때 전체 크기·파일 수 제한
// - level.dat이 있는 폴더를 월드로 본다. zip 맨 위에 바로 있으면 zip 이름, 한 단계 안에 있으면 그 폴더 이름. 없으면 실패.
// - 서버에 넣을 때는 서버가 쓰는 폴더 이름(mods·plugins·config …)이면 "이름 (world)"로 바꾼다 (월드인 척한 모드가 켜지지 않게)
// - 같은 이름의 월드가 이미 있으면 덮어쓰지 않고 `이름 (2)`로. 실패·취소하면 임시 폴더를 지운다.
use crate::game::backup::is_safe_world_name;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 50_000;
const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;

// zip 안에서 월드가 놓인 폴더("" 또는 "이름/")와 그 이름
pub(in crate::mods) struct Found {
    pub root: String,
    pub name: String,
}

fn norm(name: &str) -> String {
    name.replace('\\', "/")
}

// 월드 폴더 이름으로 쓸 수 있게 다듬는다 (윈도우에서 못 쓰는 글자는 _로)
pub(in crate::mods) fn clean_name(raw: &str) -> String {
    let s: String = raw.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let s: String = s.trim().trim_end_matches('.').trim().chars().take(100).collect();
    if is_safe_world_name(&s) {
        s
    } else {
        "새 월드".into()
    }
}

// 서버 폴더 바로 아래에서 서버·모드·플러그인이 읽는 폴더 이름. 월드도 그 자리에 놓이므로(server/content.rs saves_dir) 이 이름으로는 넣지 않는다.
const SERVER_DIRS: [&str; 26] = [
    "mods",
    "plugins",
    "config",
    "defaultconfigs",
    "libraries",
    "versions",
    "cache",
    "bundler",
    "crash-reports",
    "logs",
    "datapacks",
    "resourcepacks",
    "global_packs",
    "openloader",
    "kubejs",
    "scripts",
    "groovy",
    "coremods",
    "jarmods",
    "patchouli_books",
    "schematics",
    "local",
    "serverconfig",
    "debug",
    "world_nether",
    "world_the_end",
];

fn server_safe_name(name: String) -> String {
    let low = name.to_lowercase();
    if low.starts_with('.') || low.starts_with("mylauncher") || SERVER_DIRS.contains(&low.as_str()) {
        format!("{} (world)", name.trim_start_matches('.'))
    } else {
        name
    }
}

// level.dat이 있는 폴더 찾기: 맨 위 또는 한 단계 안. 한 단계 안에 여럿이면 어느 월드인지 알 수 없어 실패한다.
pub(in crate::mods) fn find_world<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, zip_stem: &str) -> Result<Found, String> {
    if zip.len() > MAX_ENTRIES {
        return Err("월드 파일 안에 파일이 너무 많아요.".into());
    }
    let mut dirs: Vec<String> = vec![];
    for i in 0..zip.len() {
        let name = norm(zip.by_index_raw(i).map_err(|e| e.to_string())?.name());
        if name.starts_with("__MACOSX/") {
            continue;
        }
        if name == "level.dat" {
            return Ok(Found { root: String::new(), name: clean_name(zip_stem) });
        }
        if let Some(dir) = name.strip_suffix("/level.dat") {
            if !dir.contains('/') && !dir.is_empty() && !dirs.iter().any(|d| d == dir) {
                dirs.push(dir.to_string());
            }
        }
    }
    match dirs.len() {
        0 => Err("월드 파일이 아니에요. (level.dat이 없어요)".into()),
        1 => Ok(Found { root: format!("{}/", dirs[0]), name: clean_name(&dirs[0]) }),
        _ => Err("월드가 여러 개 들어 있어서 어느 것을 넣을지 알 수 없어요.".into()),
    }
}

// root 폴더 안의 파일을 dest에 푼다 (root는 떼고). 경로·크기·링크를 검사한다.
pub(in crate::mods) fn extract<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, root: &str, dest: &Path) -> Result<(), String> {
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = norm(entry.name());
        let Some(rest) = name.strip_prefix(root) else { continue };
        if rest.is_empty() || name.starts_with("__MACOSX/") {
            continue;
        }
        // 링크(심볼릭)는 풀지 않고 거부한다
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(format!("월드 파일 안에 링크가 있어요: {rest}"));
        }
        let rel = crate::packs::safe_rel(rest.trim_end_matches('/')).ok_or_else(|| format!("월드 파일 안에 올바르지 않은 경로가 있어요: {rest}"))?;
        let target = dest.join(rel);
        if entry.is_dir() || rest.ends_with('/') {
            std::fs::create_dir_all(&target).map_err(|e| format!("{rest}: {e}"))?;
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_TOTAL_BYTES {
            return Err("월드가 너무 커요. (풀면 4GB를 넘어요)".into());
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{rest}: {e}"))?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| format!("{rest}: {e}"))?;
        // 적힌 크기보다 많이 풀리는 zip(압축 폭탄)을 막는다
        let declared = entry.size();
        let written = std::io::copy(&mut (&mut entry).take(declared.saturating_add(1)), &mut out).map_err(|e| format!("{rest}: {e}"))?;
        if written > declared {
            return Err(format!("월드 파일이 올바르지 않아요: {rest}"));
        }
    }
    Ok(())
}

// saves 안에서 겹치지 않는 월드 이름: 이름 → 이름 (2) → 이름 (3) …
pub(crate) fn free_name(saves: &Path, name: &str) -> String {
    if !saves.join(name).exists() {
        return name.to_string();
    }
    for n in 2..1000 {
        let c = format!("{name} ({n})");
        if !saves.join(&c).exists() {
            return c;
        }
    }
    format!("{name} (copy)")
}

// zip 하나를 월드로 넣는다. server: saves가 서버 폴더인지. 돌려주는 값: 넣은 월드 이름. 임시 폴더(tmp)는 늘 지운다.
pub(in crate::mods) fn install_zip(zip_path: &Path, zip_stem: &str, saves: &Path, server: bool, tmp: &Path) -> Result<String, String> {
    let result = (|| {
        let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("월드 파일을 열지 못했어요. ({e})"))?;
        let found = find_world(&mut zip, zip_stem)?;
        let out: PathBuf = tmp.join("world");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        extract(&mut zip, &found.root, &out)?;
        if !out.join("level.dat").is_file() {
            return Err("월드 파일이 아니에요. (level.dat이 없어요)".to_string());
        }
        std::fs::create_dir_all(saves).map_err(|e| e.to_string())?;
        let name = free_name(saves, &if server { server_safe_name(found.name) } else { found.name });
        std::fs::rename(&out, saves.join(&name)).map_err(|e| format!("월드를 옮기지 못했어요. ({e})"))?;
        Ok(name)
    })();
    let _ = std::fs::remove_dir_all(tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        for (n, data) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
        p
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mylauncher-world-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn world_at_top_or_one_folder_deep() {
        let d = scratch("ok");
        let saves = d.join("saves");
        // 맨 위: zip 이름이 월드 이름
        let top = make(&d, "Top Map.zip", &[("level.dat", b"x"), ("region/r.0.0.mca", b"y")]);
        assert_eq!(install_zip(&top, "Top Map", &saves, false, &d.join("t1")).unwrap(), "Top Map");
        assert!(saves.join("Top Map/region/r.0.0.mca").is_file());
        // 한 단계 안: 그 폴더 이름. 같은 이름이 이미 있으면 (2)
        let deep = make(&d, "deep.zip", &[("My World/level.dat", b"x"), ("My World/data/a.dat", b"y"), ("__MACOSX/x", b"z")]);
        assert_eq!(install_zip(&deep, "deep", &saves, false, &d.join("t2")).unwrap(), "My World");
        assert_eq!(install_zip(&deep, "deep", &saves, false, &d.join("t3")).unwrap(), "My World (2)");
        assert!(saves.join("My World (2)/data/a.dat").is_file());
        assert!(!d.join("t2").exists() && !d.join("t3").exists()); // 임시 폴더는 지웠다
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_zips_are_refused_and_leave_nothing() {
        let d = scratch("bad");
        let saves = d.join("saves");
        for (tag, files) in [
            ("escape", vec![("level.dat", &b"x"[..]), ("../evil.txt", b"y")]),
            ("absolute", vec![("level.dat", b"x"), ("/evil.txt", b"y")]),
            ("drive", vec![("level.dat", b"x"), ("C:/evil.txt", b"y")]),
            ("nolevel", vec![("region/r.0.0.mca", b"y")]),
            ("two", vec![("A/level.dat", b"x"), ("B/level.dat", b"x")]),
        ] {
            let z = make(&d, &format!("{tag}.zip"), &files);
            let tmp = d.join(format!("t-{tag}"));
            assert!(install_zip(&z, tag, &saves, false, &tmp).is_err(), "{tag}");
            assert!(!tmp.exists(), "{tag}: 임시 폴더가 남았어요");
            assert!(!d.join("evil.txt").exists());
            assert!(saves.read_dir().map(|mut r| r.next().is_none()).unwrap_or(true), "{tag}: saves에 남았어요");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    // 월드인 척한 mods 폴더가 서버의 모드 폴더가 되지 않는다. 인스턴스(saves)와 보통 이름은 그대로
    #[test]
    fn server_folders_are_not_taken_by_worlds() {
        let d = scratch("server");
        for (i, dir) in ["mods", "Plugins", "CONFIG", ".fabric", "mylauncher-x"].into_iter().enumerate() {
            let z = make(&d, &format!("{i}.zip"), &[(&format!("{dir}/level.dat"), b"x"), (&format!("{dir}/evil.jar"), b"y")]);
            let (server, saves) = (d.join(format!("server{i}")), d.join(format!("saves{i}")));
            let name = install_zip(&z, "z", &server, true, &d.join("t")).unwrap();
            assert_eq!(name, format!("{} (world)", dir.trim_start_matches('.')));
            assert!(!server.join(dir).exists() && server.join(&name).join("level.dat").is_file());
            assert_eq!(install_zip(&z, "z", &saves, false, &d.join("t")).unwrap(), dir);
        }
        // zip 맨 위에 level.dat이 있으면 zip 이름이 월드 이름이 된다
        let top = make(&d, "mods.zip", &[("level.dat", b"x")]);
        assert_eq!(install_zip(&top, "mods", &d.join("s"), true, &d.join("t")).unwrap(), "mods (world)");
        let plain = make(&d, "plain.zip", &[("My World/level.dat", b"x")]);
        assert_eq!(install_zip(&plain, "plain", &d.join("s"), true, &d.join("t")).unwrap(), "My World");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_are_cleaned_and_made_unique() {
        assert_eq!(clean_name("a:b*c"), "a_b_c");
        assert_eq!(clean_name("  .. "), "새 월드");
        assert_eq!(clean_name("Map."), "Map");
        let d = scratch("names");
        std::fs::create_dir_all(d.join("W")).unwrap();
        assert_eq!(free_name(&d, "W"), "W (2)");
        assert_eq!(free_name(&d, "Other"), "Other");
        let _ = std::fs::remove_dir_all(&d);
    }
}
