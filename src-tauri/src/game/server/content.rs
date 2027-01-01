// 서버의 모드·팩 칸이 인스턴스의 칸(모드 목록·받기)을 그대로 쓰도록, 서버를 "srv.<서버 id>"라는 인스턴스 id로 보여 준다.
// 인스턴스 id는 영문 소문자·숫자·-만 쓰므로 점(.)이 든 이 id는 진짜 인스턴스와 겹치지 않는다. 폴더는 servers/<id>, 버전·로더는 server.json에서 온다.
// 모드·팩을 읽고 받는 쪽(mods/*.rs)이 instance::read·dir_of 대신 이 함수들을 부른다.
use super::{model, run};
use crate::game::instance::{self, Instance};
use std::path::PathBuf;

pub const PREFIX: &str = "srv.";

pub fn server_id(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX).filter(|s| model::safe_id(s))
}

pub fn read(id: &str) -> Option<Instance> {
    match id.strip_prefix(PREFIX) {
        None => instance::read(id),
        Some(sid) => {
            let s = model::read(sid)?;
            Some(Instance { id: id.to_string(), name: s.name, mc_version: s.mc_version, loader: s.loader, loader_version: s.loader_version, created: s.created, ..Default::default() })
        }
    }
}

pub fn dir_of(id: &str) -> PathBuf {
    match server_id(id) {
        Some(sid) => model::dir_of(sid),
        None => instance::dir_of(id),
    }
}

// 모드(플러그인) 파일을 넣는 폴더: 인스턴스·모드 서버는 mods, 플러그인 서버(Paper 등)는 plugins
pub fn mods_dir(id: &str) -> PathBuf {
    let plugin = read(id).is_some_and(|i| super::paper::is_plugin_loader(&i.loader));
    dir_of(id).join(if plugin { super::paper::PLUGINS_DIR } else { "mods" })
}

// 월드가 있는 폴더: 인스턴스는 saves, 서버는 서버 폴더 바로 아래 (월드마다 level.dat가 든 폴더)
pub fn saves_dir(id: &str) -> PathBuf {
    match server_id(id) {
        Some(sid) => model::dir_of(sid),
        None => instance::dir_of(id).join("saves"),
    }
}

// 서버가 지금 쓰는 월드 이름 (server.properties의 level-name). 서버가 아니면 None.
pub fn level_name(id: &str) -> Option<String> {
    server_id(id).map(|sid| super::worlds::level_name(&model::dir_of(sid)))
}

// 파일을 바꾸는 명령 앞에서: 서버면 꺼져 있을 때만, 인스턴스면 게임이 꺼져 있을 때만. 안 되면 이유.
pub fn blocked(id: &str) -> Option<String> {
    match server_id(id) {
        Some(_) if crate::game::library_moving() => Some(super::model::MOVING.into()),
        Some(sid) if run::state_of(sid).is_some() => Some("서버가 켜져 있어요. 서버를 끈 뒤에 바꿀 수 있어요.".into()),
        Some(sid) if run::is_installing(sid) => Some("서버 파일을 받는 중이에요.".into()),
        Some(sid) if run::world_op_active(sid) => Some("서버의 월드를 다루는 중이에요. 끝난 뒤에 바꿀 수 있어요.".into()),
        Some(_) => None,
        None if crate::game::game_busy(id) => Some("이 인스턴스의 게임이 켜져 있거나 받는 중에는 바꿀 수 없어요.".into()),
        None => crate::mods::bisect::active(id).then(|| "튕기는 모드를 찾는 중이에요. 찾기를 끝낸 뒤에 바꿀 수 있어요.".into()),
    }
}

// blocked 검사 + 그 인스턴스 잡기. 받기·타임머신 기록처럼 오래 걸리는 파일 바꾸기 명령은 처음에 이것을 받아 끝까지 들고 있는다
// (그 사이 [플레이]·인스턴스 지우기 같은 것이 끼어들지 못하게). 서버(srv.)는 run::begin_edit로 잡아 서버 켜기·친구가 켜기·받기·월드 작업을 막는다.
// blocked()에는 "바꾸는 중" 검사를 넣지 않는다: 잡은 채로 blocked()를 다시 부르는 명령(install_mod 등)이 스스로 막힌다.
pub fn lock_for_edit(id: &str) -> Result<Option<crate::game::InstanceLock>, String> {
    if let Some(why) = blocked(id) {
        return Err(why);
    }
    if let Some(sid) = server_id(id) {
        return run::begin_edit(sid).map(Some);
    }
    let lock = crate::game::lock_instance(id)?;
    crate::packs::manual::note_present(&crate::game::instance::dir_of(id)); // 직접 받아 넣은 모드를 지우거나 바꾸면 다시 받을 파일로 보이지 않게
    Ok(Some(lock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(server_id("srv.my-server"), Some("my-server"));
        assert_eq!(server_id("srv."), None);
        assert_eq!(server_id("srv.../x"), None);
        assert_eq!(server_id("rpg-server"), None);
        // 진짜 인스턴스 id로는 만들 수 없는 모양
        assert!(!crate::game::instance::safe_id("srv.my-server"));
        assert!(read("srv.no-such-server").is_none());
    }

    // 서버도 잡는다: 잡은 동안 켜기·월드 작업은 막히지만, 잡은 명령이 다시 보는 blocked()와 다른 바꾸기 명령은 막히지 않는다
    #[test]
    fn server_edit_is_locked_but_not_blocked() {
        let id = "srv.edit-content-a";
        let lock = lock_for_edit(id).unwrap();
        assert!(lock.is_some() && run::editing("edit-content-a"));
        assert_eq!(blocked(id), None);
        let second = lock_for_edit(id).unwrap();
        drop(lock);
        assert!(run::editing("edit-content-a"));
        drop(second);
        assert!(!run::editing("edit-content-a"));
    }
}
