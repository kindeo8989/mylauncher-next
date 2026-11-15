// 2.0 이전 런처(MyLauncher-Web 1.x)의 게임 폴더를 새 모양으로 한 번 옮긴다.
//
// 옛 모양:  <게임 폴더>/game      게임 본체·라이브러리·에셋과 월드·모드·스크린샷이 한곳에
// 새 모양:  <게임 폴더>/meta      versions, libraries, assets (모든 인스턴스가 같이 쓴다)
//           <게임 폴더>/instances/rpg-server   나머지 전부 (mods, config, saves, screenshots, options.txt …)
//
// 같은 드라이브 안에서 폴더 이름만 바꾸는 방식(rename)이라 수 GB여도 금방 끝나고, 다시 받지 않는다.
// 이미 새 쪽에 같은 이름이 있으면 덮어쓰지 않고 옛 쪽에 남겨 둔다 (아무것도 지우지 않는다).
// 옮기기가 다 끝나 game 폴더가 비면 그 폴더만 지운다. 켤 때마다 불리지만 game 폴더가 없으면 바로 끝난다.
use std::path::Path;

use super::instance::SERVER_ID;

// 모든 인스턴스가 같이 쓰는 게임 본체 쪽 폴더
const SHARED: [&str; 3] = ["versions", "libraries", "assets"];

// root: 게임 폴더(library::root). 돌려주는 값은 오류 기록에 남길 안내 줄들.
pub fn migrate(root: &Path) -> Vec<String> {
    let old = root.join("game");
    if !old.is_dir() {
        return vec![];
    }
    let mut notes = vec![];
    let meta = root.join("meta");
    let inst = root.join("instances").join(SERVER_ID);
    for dir in [&meta, &inst] {
        if let Err(e) = std::fs::create_dir_all(dir) {
            notes.push(format!("옛 게임 폴더를 옮길 자리를 만들지 못했어요: {} ({e})", dir.display()));
            return notes;
        }
    }
    let entries: Vec<_> = match std::fs::read_dir(&old) {
        Ok(d) => d.flatten().collect(),
        Err(e) => {
            notes.push(format!("옛 게임 폴더를 읽지 못했어요: {e}"));
            return notes;
        }
    };
    let mut moved = 0;
    for entry in entries {
        let name = entry.file_name();
        let shared = SHARED.iter().any(|s| name.eq_ignore_ascii_case(s));
        let dest = if shared { meta.join(&name) } else { inst.join(&name) };
        match move_into(&entry.path(), &dest) {
            Ok(n) => moved += n,
            Err(e) => notes.push(format!("옮기지 못하고 옛 자리에 남겼어요: {} ({e})", entry.path().display())),
        }
    }
    // 다 옮겼으면 빈 game 폴더를 지운다 (비어 있지 않으면 지워지지 않는다)
    let emptied = std::fs::remove_dir(&old).is_ok();
    notes.push(format!(
        "옛 게임 폴더를 새 모양으로 옮겼어요: {moved}개{}",
        if emptied { "" } else { " (옮기지 못한 것은 game 폴더에 남아 있어요)" }
    ));
    notes
}

// src를 dest로 옮긴다. dest가 없으면 통째로, 둘 다 폴더면 안쪽 항목을 하나씩 (새 쪽에 이미 있는 것은 건드리지 않는다).
// 돌려주는 값: 옮긴 항목 수
fn move_into(src: &Path, dest: &Path) -> Result<usize, String> {
    if !dest.exists() {
        std::fs::rename(src, dest).map_err(|e| e.to_string())?;
        return Ok(1);
    }
    if !(src.is_dir() && dest.is_dir()) {
        return Err("새 자리에 같은 이름의 파일이 이미 있어요".into());
    }
    let mut n = 0;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let target = dest.join(entry.file_name());
        if target.exists() {
            // 폴더끼리면 한 단계 더 들어가서 빠진 것만 채운다
            if entry.path().is_dir() && target.is_dir() {
                n += move_into(&entry.path(), &target)?;
            }
            continue;
        }
        std::fs::rename(entry.path(), &target).map_err(|e| e.to_string())?;
        n += 1;
    }
    let _ = std::fs::remove_dir(src); // 비었으면 지운다
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mlw-upgrade-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn moves_old_game_folder_into_new_layout() {
        let root = tmp("basic");
        let g = root.join("game");
        for d in ["versions/1.20.1", "libraries/net", "assets/indexes", "mods", "saves/My World", "screenshots"] {
            fs::create_dir_all(g.join(d)).unwrap();
        }
        fs::write(g.join("mods/a.jar"), b"jar").unwrap();
        fs::write(g.join("saves/My World/level.dat"), b"world").unwrap();
        fs::write(g.join("options.txt"), b"opt").unwrap();
        fs::write(g.join("versions/1.20.1/1.20.1.json"), b"{}").unwrap();

        let notes = migrate(&root);
        assert!(notes.last().unwrap().contains("옮겼어요"));
        assert!(!g.exists(), "빈 game 폴더는 지워진다");
        assert!(root.join("meta/versions/1.20.1/1.20.1.json").is_file());
        assert!(root.join("meta/libraries/net").is_dir());
        assert!(root.join("meta/assets/indexes").is_dir());
        let inst = root.join("instances").join(SERVER_ID);
        assert_eq!(fs::read(inst.join("mods/a.jar")).unwrap(), b"jar");
        assert_eq!(fs::read(inst.join("saves/My World/level.dat")).unwrap(), b"world");
        assert_eq!(fs::read(inst.join("options.txt")).unwrap(), b"opt");
        // 두 번째로 켜면 아무 일도 하지 않는다
        assert!(migrate(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn never_overwrites_what_the_new_layout_already_has() {
        let root = tmp("merge");
        let g = root.join("game");
        fs::create_dir_all(g.join("mods")).unwrap();
        fs::write(g.join("mods/a.jar"), b"old").unwrap();
        fs::write(g.join("mods/b.jar"), b"old-b").unwrap();
        fs::write(g.join("options.txt"), b"old-opt").unwrap();
        let inst = root.join("instances").join(SERVER_ID);
        fs::create_dir_all(inst.join("mods")).unwrap();
        fs::write(inst.join("mods/a.jar"), b"new").unwrap();
        fs::write(inst.join("options.txt"), b"new-opt").unwrap();

        migrate(&root);
        assert_eq!(fs::read(inst.join("mods/a.jar")).unwrap(), b"new", "새 쪽 파일은 그대로");
        assert_eq!(fs::read(inst.join("mods/b.jar")).unwrap(), b"old-b", "빠진 것만 채운다");
        assert_eq!(fs::read(inst.join("options.txt")).unwrap(), b"new-opt");
        assert_eq!(fs::read(g.join("mods/a.jar")).unwrap(), b"old", "못 옮긴 옛 파일은 지우지 않고 남긴다");
        assert!(g.join("options.txt").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
