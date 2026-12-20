// Log4Shell(CVE-2021-44228) 막기: 로그에 `${jndi:...}` 같은 글이 찍히면 서버가 남의 코드를 받아 실행하는 구멍.
// 친구·낯선 사람이 채팅·이름으로 그런 글을 보낼 수 있어서, 런처가 켜는 서버는 켤 때마다 log4j 버전에 맞는 막기를 붙인다.
// 버전은 공식 버전 json의 log4j-core 라이브러리 이름에서 읽는다.
//   없음 / 2.17 이상            → 아무것도 하지 않는다
//   2.10 이상 2.17 미만 (2.14.1) → 켜는 인자 하나(-Dlog4j2.formatMsgNoLookups=true)
//   2.7 이상 2.10 미만 (2.8.1)   → 그 인자 + 설정 파일 "112" (%msg{nolookups}, 이 버전은 인자가 안 먹는다)
//   2.7 미만 (2.0-beta9, 2.0-rc2) → 그 인자 + 설정 파일 "17" (${...} 글이 든 줄을 버리는 필터)
//   log4j-core는 있는데 버전을 못 읽음 → 인자
// 설정 파일은 서버 폴더에 상대 이름으로 걸어 둔다(서버는 그 폴더에서 켜지고, 한글 경로 문제도 피한다).
use crate::core::jsonfile::write_atomic;
use serde_json::Value;
use std::path::Path;

const XML_17: &str = include_str!("log4j/mylauncher-log4j2-17.xml");
const XML_112: &str = include_str!("log4j/mylauncher-log4j2-112.xml");
pub const FILE_17: &str = "mylauncher-log4j2-17.xml";
pub const FILE_112: &str = "mylauncher-log4j2-112.xml";
pub const NO_LOOKUPS_FLAG: &str = "-Dlog4j2.formatMsgNoLookups=true";

// 막기의 세기 (뒤로 갈수록 센 것이라 여러 log4j가 있으면 가장 센 것을 쓴다)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Defence {
    None,
    Flag,
    Xml112,
    Xml17,
}

impl Defence {
    // 켜는 인자 (사용자 JVM 인자 뒤, -jar 앞에 붙는다)
    pub fn args(self) -> Vec<String> {
        match self {
            Defence::None => vec![],
            Defence::Flag => vec![NO_LOOKUPS_FLAG.into()],
            Defence::Xml112 => vec![NO_LOOKUPS_FLAG.into(), format!("-Dlog4j.configurationFile={FILE_112}")],
            Defence::Xml17 => vec![NO_LOOKUPS_FLAG.into(), format!("-Dlog4j.configurationFile={FILE_17}")],
        }
    }

    // 서버 폴더에 써 둘 설정 파일 (이름, 내용)
    fn file(self) -> Option<(&'static str, &'static str)> {
        match self {
            Defence::Xml112 => Some((FILE_112, XML_112)),
            Defence::Xml17 => Some((FILE_17, XML_17)),
            _ => None,
        }
    }

    // 로그에 보일 한 줄. 막기가 없으면 None.
    pub fn note(self) -> Option<&'static str> {
        match self {
            Defence::None => None,
            Defence::Flag => Some("Log4Shell 막기를 켰어요."),
            Defence::Xml112 | Defence::Xml17 => Some("Log4Shell 막기를 켰어요. (로그 설정 파일을 서버 폴더에 써 둬요)"),
        }
    }
}

// "2.14.1"·"2.0-beta9" → (2, 14)·(2, 0). 읽을 수 없으면 None.
fn major_minor(v: &str) -> Option<(u32, u32)> {
    let mut it = v.trim().split('.');
    let num = |s: &str| -> Option<u32> {
        let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        d.parse().ok()
    };
    let major = num(it.next()?)?;
    let minor = num(it.next()?)?;
    Some((major, minor))
}

// log4j-core 버전 하나에 맞는 막기. None이면 버전을 읽지 못한 것(→ 인자만).
pub fn defence_for_version(v: &str) -> Defence {
    match major_minor(v) {
        Some(m) if m < (2, 7) => Defence::Xml17,
        Some(m) if m < (2, 10) => Defence::Xml112,
        Some(m) if m < (2, 17) => Defence::Flag,
        Some(_) => Defence::None,
        None => Defence::Flag,
    }
}

// 공식 버전 json에서 log4j-core 버전들 ("org.apache.logging.log4j:log4j-core:2.14.1" 또는 뒤에 :classifier)
fn log4j_core_versions(version: &Value) -> Vec<String> {
    version["libraries"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| l["name"].as_str())
                .filter_map(|n| {
                    let mut p = n.split(':');
                    (p.next()? == "org.apache.logging.log4j" && p.next()? == "log4j-core").then(|| p.next().unwrap_or("").to_string())
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn defence_for(version: &Value) -> Defence {
    log4j_core_versions(version).iter().map(|v| defence_for_version(v)).max().unwrap_or(Defence::None)
}

// 서버를 켤 때 쓰는 막기: defence_for 결과에 더해, 아무 문제가 없어 보여도(없음·2.17 이상) 최소한 인자(Flag)는 붙인다.
// 이유: 로더가 공식 버전 json에 안 보이는 옛 log4j를 따로 들고 올 수 있다. 인자는 모든 버전에 해롭지 않다.
// 인자는 사용자 JVM 인자 뒤에 한 번만 붙는다(Defence::args가 한 번만 내므로 겹치지 않는다).
// 주의: defence_for 자체는 "뚫린 log4j가 있나" 판단(setup/install.rs log4j_vulnerable)에도 쓰여서 그대로 둔다.
pub fn defence_for_server(version: &Value) -> Defence {
    defence_for(version).max(Defence::Flag)
}

// 켜기 직전에 필요한 설정 파일을 서버 폴더에 (덮어)쓴다. 쓰지 못하면 오류 → 서버를 켜지 않는다(막기 없이 켜지 않게).
pub fn prepare(dir: &Path, defence: Defence) -> Result<(), String> {
    let Some((name, text)) = defence.file() else { return Ok(()) };
    std::fs::create_dir_all(dir).map_err(|e| format!("Log4Shell 막기 파일을 쓰지 못했어요. ({e})"))?;
    write_atomic(&dir.join(name), text.as_bytes()).map_err(|e| format!("Log4Shell 막기 파일({name})을 쓰지 못했어요. 서버를 켜지 않았어요. ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn version_with(v: Option<&str>) -> Value {
        let mut libs = vec![json!({ "name": "com.mojang:authlib:1.5.25" })];
        if let Some(v) = v {
            libs.push(json!({ "name": format!("org.apache.logging.log4j:log4j-core:{v}") }));
            libs.push(json!({ "name": format!("org.apache.logging.log4j:log4j-api:{v}") }));
        }
        json!({ "libraries": libs })
    }

    #[test]
    fn chooses_by_version() {
        let d = |v: &str| defence_for(&version_with(Some(v)));
        assert_eq!(d("2.0-beta9"), Defence::Xml17);
        assert_eq!(d("2.0-rc2"), Defence::Xml17);
        assert_eq!(d("2.8.1"), Defence::Xml112);
        assert_eq!(d("2.14.1"), Defence::Flag);
        assert_eq!(d("2.15.0"), Defence::Flag);
        assert_eq!(d("2.16.0"), Defence::Flag);
        assert_eq!(d("2.17.0"), Defence::None);
        assert_eq!(d("2.19.0"), Defence::None);
        assert_eq!(d("garbage"), Defence::Flag);
        assert_eq!(d(""), Defence::Flag);
        assert_eq!(defence_for(&version_with(None)), Defence::None);
        assert_eq!(defence_for(&json!({})), Defence::None);
        // log4j-api만 있고 core가 없으면 아무것도 하지 않는다
        assert_eq!(defence_for(&json!({ "libraries": [{ "name": "org.apache.logging.log4j:log4j-api:2.8.1" }] })), Defence::None);
        // 분류(classifier)가 붙어도 읽는다. 여러 개면 가장 센 것
        assert_eq!(defence_for(&json!({ "libraries": [{ "name": "org.apache.logging.log4j:log4j-core:2.17.1" }, { "name": "org.apache.logging.log4j:log4j-core:2.8.1:x" }] })), Defence::Xml112);
    }

    #[test]
    fn args_per_defence() {
        assert!(Defence::None.args().is_empty());
        assert_eq!(Defence::Flag.args(), [NO_LOOKUPS_FLAG]);
        assert_eq!(Defence::Xml112.args(), [NO_LOOKUPS_FLAG, "-Dlog4j.configurationFile=mylauncher-log4j2-112.xml"]);
        assert_eq!(Defence::Xml17.args(), [NO_LOOKUPS_FLAG, "-Dlog4j.configurationFile=mylauncher-log4j2-17.xml"]);
    }

    #[test]
    fn server_always_gets_the_flag_exactly_once() {
        let flag_count = |d: Defence| d.args().iter().filter(|a| a.as_str() == NO_LOOKUPS_FLAG).count();
        for v in [None, Some("2.0-beta9"), Some("2.8.1"), Some("2.14.1"), Some("2.17.0"), Some("2.19.0"), Some("garbage")] {
            let ver = version_with(v);
            let d = defence_for_server(&ver);
            assert_eq!(flag_count(d), 1, "{v:?}");
            // 더 센 막기는 그대로 (줄어들지 않는다)
            assert!(d >= defence_for(&ver), "{v:?}");
        }
        // 막기가 필요 없던 경우는 인자만, 설정 파일은 없다
        assert_eq!(defence_for_server(&version_with(None)), Defence::Flag);
        assert_eq!(defence_for_server(&version_with(Some("2.17.1"))), Defence::Flag);
        assert_eq!(defence_for_server(&json!({})), Defence::Flag);
        assert_eq!(defence_for_server(&version_with(Some("2.8.1"))), Defence::Xml112);
        assert_eq!(defence_for_server(&version_with(Some("2.0-rc2"))), Defence::Xml17);
        // 판단용 defence_for는 그대로 None을 돌려준다(설치 쪽이 뚫림 여부로 씀)
        assert_eq!(defence_for(&version_with(None)), Defence::None);
    }

    #[test]
    fn embedded_files_have_the_defence() {
        assert!(XML_17.contains("RegexFilter") && XML_17.contains(r"\$\{"));
        assert!(XML_112.contains("%msg{nolookups}") && !XML_112.contains("RegexFilter"));
    }

    #[test]
    fn tampered_file_is_overwritten() {
        let dir = std::env::temp_dir().join(format!("mlw-log4shell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (d, name, text) in [(Defence::Xml17, FILE_17, XML_17), (Defence::Xml112, FILE_112, XML_112)] {
            std::fs::write(dir.join(name), "<Configuration/>").unwrap(); // 누가 고쳐 둔 파일
            prepare(&dir, d).unwrap();
            assert_eq!(std::fs::read_to_string(dir.join(name)).unwrap(), text);
        }
        // 파일이 필요 없는 막기는 아무것도 쓰지 않는다
        let empty = dir.join("none");
        prepare(&empty, Defence::Flag).unwrap();
        assert!(!empty.exists());
        // 쓸 수 없으면 오류 (같은 이름의 폴더가 있어 덮어쓸 수 없다)
        let blocked = dir.join("blocked");
        std::fs::create_dir_all(blocked.join(FILE_17)).unwrap();
        assert!(prepare(&blocked, Defence::Xml17).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 실제 서버 확인 시험(평소엔 건너뜀): 공격 모양의 글을 실행 인자로 주고, 이 PC 안의 확인용 포트로 연결하려 드는지 본다.
    // EULA에 동의하지 않으므로 서버는 기록 몇 줄만 남기고 스스로 꺼진다.
    // MYLAUNCHER_USER_DATA=임시폴더 JAVA8=java.exe JAVA17=java.exe cargo test live_log4shell -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_log4shell() {
        use super::super::{install, model, run};
        assert!(std::env::var_os("MYLAUNCHER_USER_DATA").is_some(), "MYLAUNCHER_USER_DATA를 임시 폴더로 정해 주세요");
        let token = tokio_util::sync::CancellationToken::new();
        let mut bad = vec![];
        for (loader, mc, lv) in [
            ("vanilla", "1.8.9", ""),
            ("vanilla", "1.12.2", ""),
            ("vanilla", "1.16.5", ""),
            ("vanilla", "1.18", ""),
            ("forge", "1.12.2", "14.23.5.2855"),
            ("forge", "1.16.5", "36.2.0"),
            ("fabric", "1.16.5", "0.12.7"),
            ("paper", "1.12.2", "1620"),
            ("paper", "1.16.5", "777"),
        ] {
            let name = format!("{loader} {mc} {lv}");
            let mut info = model::create(&name, mc, loader, lv, 25999).unwrap();
            (info.min_ram, info.max_ram) = (512, 1024);
            if let Err(e) = install::install(&mut info, token.clone(), &|_| {}).await {
                println!("{name}: 설치 못 함 {e}");
                bad.push(name);
                continue;
            }
            let dir = model::dir_of(&info.id);
            let version = crate::game::install::ensure_version_json(&crate::game::library::meta_dir(), mc, false, &token, &|_| {}).await.unwrap();
            let java = std::env::var(if mc.starts_with("1.18") { "JAVA17" } else { "JAVA8" }).unwrap();
            let chosen = defence_for(&version);
            for d in [Defence::None, chosen] {
                prepare(&dir, d).unwrap();
                let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let mut args = run::command_args(&info, "", d).unwrap();
                args.push(format!("${{jndi:ldap://127.0.0.1:{}/x}}", l.local_addr().unwrap().port()));
                let mut c = tokio::process::Command::new(&java);
                let child = c.args(&args).current_dir(&dir).stdin(std::process::Stdio::null()).kill_on_drop(true).output();
                let hit = tokio::spawn(async move { l.accept().await.is_ok() });
                let out = tokio::time::timeout(std::time::Duration::from_secs(240), child).await;
                let text = out.ok().and_then(|o| o.ok()).map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or("(시간 초과)".into());
                let connected = hit.is_finished();
                hit.abort();
                let eula = text.lines().find(|l| l.to_lowercase().contains("eula")).unwrap_or("-").to_string();
                println!("{name} {d:?}: 연결 시도 {connected} | {}", eula.chars().take(140).collect::<String>());
                std::fs::write(dir.join(format!("probe-{d:?}.txt")), &text).unwrap();
                if d != Defence::None && (connected || !eula.contains("]: ")) {
                    bad.push(format!("{name} {d:?}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
