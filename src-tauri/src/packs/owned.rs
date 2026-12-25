// 모드팩 업데이트가 덮거나 지우면 안 되는 사용자의 것: 월드(saves)와 서버 목록(servers.dat).
// 타임머신 기록에도 없어서 한번 덮으면 되돌릴 수 없다. 업데이트를 시작할 때 이미 있던 것에는 아무것도 풀지 않고(섞지도 않는다), 없던 것만 새로 넣는다.
use super::*;

#[derive(Default)]
pub(super) struct Owned {
    have: HashSet<String>, // 이미 있던 것 ("saves/이름", "servers.dat", 소문자)
    all_saves: bool,       // saves 폴더를 읽지 못했다: 무엇이 있는지 모르니 모두 그대로 둔다
}

// 이 경로가 속한 사용자 것: 월드 폴더("saves/이름")나 서버 목록. 그 밖의 파일이면 None. 글자는 적힌 그대로 돌려준다.
fn top_of(rel: &str) -> Option<String> {
    let rel = rel.replace('\\', "/");
    let mut parts = rel.split('/');
    let first = parts.next()?;
    match (first.to_lowercase().as_str(), parts.next()) {
        ("saves", Some(world)) => Some(format!("{first}/{world}")),
        ("saves" | "servers.dat" | "servers.dat_old", None) => Some(first.to_string()),
        _ => None,
    }
}

pub(super) fn is_user_area(rel: &str) -> bool {
    top_of(rel).is_some()
}

impl Owned {
    pub(super) fn scan(dir: &Path) -> Owned {
        let mut have: HashSet<String> = ["saves", "servers.dat", "servers.dat_old"].into_iter().filter(|n| dir.join(n).symlink_metadata().is_ok()).map(String::from).collect();
        let mut all_saves = false;
        match std::fs::read_dir(dir.join("saves")) {
            Ok(rd) => {
                for e in rd {
                    match e {
                        Ok(e) => drop(have.insert(format!("saves/{}", e.file_name().to_string_lossy().to_lowercase()))),
                        Err(_) => all_saves = true,
                    }
                }
            }
            Err(e) => all_saves = e.kind() != std::io::ErrorKind::NotFound,
        }
        Owned { have, all_saves }
    }

    // 이미 있던 사용자 것이라 건드리지 않을 파일인가
    pub(super) fn keeps(&self, rel: &str) -> bool {
        top_of(rel).is_some_and(|t| {
            let t = t.to_lowercase();
            self.have.contains(&t) || (self.all_saves && t.starts_with("saves"))
        })
    }

    // 그대로 둔 것의 이름과, 이번 업데이트가 새로 만들 것 (월드 폴더·서버 목록 단위, 겹치지 않게)
    pub(super) fn split<'a>(&self, rels: impl Iterator<Item = &'a String>) -> (Vec<String>, Vec<String>) {
        let mut seen = HashSet::new();
        rels.filter_map(|r| top_of(r)).filter(|t| seen.insert(t.to_lowercase())).partition(|t| self.keeps(t))
    }
}

// 끝나지 못한 업데이트가 새로 만든 월드·서버 목록을 치운다 (업데이트 전에는 없던 것만 made에 들어 있다). 치우지 못한 것을 돌려준다.
pub(super) fn drop_made(dir: &Path, made: &[String], trash: Trash) -> Vec<String> {
    let there = |m: &&String| is_user_area(m) && !m.eq_ignore_ascii_case("saves") && safe_rel(m).is_some_and(|r| dir.join(r).exists());
    made.iter().filter(there).filter(|m| unfinished::trash_retry(trash, &dir.join(m)).is_err()).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_worlds_and_server_lists_are_kept() {
        let d = std::env::temp_dir().join(format!("mlw-owned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("saves/Sky")).unwrap();
        std::fs::write(d.join("servers.dat"), "x").unwrap();
        let o = Owned::scan(&d);
        for rel in ["saves/Sky/level.dat", "SAVES\\sky/region/r.mca", "servers.dat", "Servers.DAT"] {
            assert!(o.keeps(rel) && is_user_area(rel), "{rel}");
        }
        for rel in ["saves/New/level.dat", "servers.dat_old"] {
            assert!(!o.keeps(rel) && is_user_area(rel), "{rel}");
        }
        for rel in ["config/saves/x", "config/servers.dat", "savesx/a", "mods/a.jar"] {
            assert!(!o.keeps(rel) && !is_user_area(rel), "{rel}");
        }
        let rels: Vec<String> = ["saves/Sky/a", "saves/sky/b", "saves/New/a", "saves/new/b", "servers.dat", "mods/a.jar"].map(String::from).to_vec();
        assert_eq!(o.split(rels.iter()), (vec!["saves/Sky".to_string(), "servers.dat".into()], vec!["saves/New".to_string()]));
        // saves가 없으면 모두 새것, 읽을 수 없으면(폴더가 아님) 모두 그대로 둔다
        assert!(!Owned::scan(&d.join("none")).keeps("saves/Sky/a"));
        std::fs::remove_dir_all(d.join("saves")).unwrap();
        std::fs::write(d.join("saves"), "x").unwrap();
        assert!(Owned::scan(&d).keeps("saves/Any/a"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
