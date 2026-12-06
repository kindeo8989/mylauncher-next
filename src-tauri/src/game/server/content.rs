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

// 파일을 바꾸는 명령 앞에서: 서버면 꺼져 있을 때만, 인스턴스면 게임이 꺼져 있을 때만. 안 되면 이유.
pub fn blocked(id: &str) -> Option<String> {
    match server_id(id) {
        Some(sid) if run::state_of(sid).is_some() => Some("서버가 켜져 있어요. 서버를 끈 뒤에 바꿀 수 있어요.".into()),
        Some(sid) if run::is_installing(sid) => Some("서버 파일을 받는 중이에요.".into()),
        Some(_) => None,
        None => crate::game::is_running().then(|| "게임이 켜져 있거나 받는 중에는 바꿀 수 없어요.".into()),
    }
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
}
