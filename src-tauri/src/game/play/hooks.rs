// 게임 시작 전·후 명령, Java 앞에 붙일 명령(래퍼), 게임에 줄 환경 변수.
// 전부 사용자가 설정 화면에 직접 적은 값만 쓴다. 모드팩·공유 코드·다른 런처 가져오기는 이 값을 절대 채우지 않는다
// (그쪽 코드는 인스턴스 설정에서 메모리 같은 값만 옮긴다). 값 검사는 전체 설정·인스턴스 설정이 같이 쓴다 (settings::normalize).
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const MAX_COMMAND_LEN: usize = 500;
pub const MAX_ENV_LINES: usize = 20;
const MAX_ENV_VALUE: usize = 300;
pub const PRE_TIMEOUT: Duration = Duration::from_secs(30);
pub const POST_TIMEOUT: Duration = Duration::from_secs(300);

// 게임 JVM 인자 막는 목록(settings::BLOCKED_JVM)을 환경 변수로 돌려 지나가지 못하게 막는 이름들
const BLOCKED_ENV: [&str; 4] = ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS", "CLASSPATH"];

// 한 줄 명령: 앞뒤 공백을 지운다. 제어 문자(줄바꿈 포함)가 있거나 너무 길면 버린다(빈 글자).
pub fn clean_command(v: &Value) -> String {
    let Some(t) = v.as_str().map(str::trim) else { return String::new() };
    if t.chars().count() > MAX_COMMAND_LEN || t.chars().any(|c| c.is_control()) {
        return String::new();
    }
    t.to_string()
}

// "Java 앞에 붙일 명령": 한 줄 명령이면서 따옴표가 짝이 맞아야 한다.
pub fn clean_wrapper(v: &Value) -> String {
    let t = clean_command(v);
    if split_command(&t).is_empty() {
        String::new()
    } else {
        t
    }
}

// 띄어쓰기로 나누되 "큰따옴표" 안은 한 덩어리로 둔다. 따옴표가 짝이 안 맞으면 빈 목록.
pub fn split_command(text: &str) -> Vec<String> {
    let (mut out, mut cur, mut in_q, mut has) = (vec![], String::new(), false, false);
    for c in text.chars() {
        match c {
            '"' => {
                in_q = !in_q;
                has = true;
            }
            c if c.is_whitespace() && !in_q => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if in_q {
        return vec![];
    }
    if has {
        out.push(cur);
    }
    out.retain(|s| !s.is_empty());
    out
}

fn env_line(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let (name, value) = line.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    let ok_name = crate::re!(r"^[A-Za-z_][A-Za-z0-9_]{0,63}$").is_match(name) && !BLOCKED_ENV.iter().any(|b| b.eq_ignore_ascii_case(name));
    (ok_name && value.chars().count() <= MAX_ENV_VALUE && !value.chars().any(|c| c.is_control())).then(|| (name.to_string(), value.to_string()))
}

// 환경 변수 목록 글자("이름=값"을 한 줄에 하나): 알맞은 줄만 남기고 최대 20줄.
pub fn clean_env(v: &Value) -> String {
    parse_env(v.as_str().unwrap_or("")).iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n")
}

pub fn parse_env(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(env_line).take(MAX_ENV_LINES).collect()
}

// 설정 한 벌에서 꺼낸 실행 재료
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Hooks {
    pub pre: String,
    pub post: String,
    pub wrapper: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub fn from_settings(s: &Value) -> Hooks {
    let text = |k: &str| s[k].as_str().unwrap_or("").to_string();
    Hooks { pre: text("preLaunchCmd"), post: text("postExitCmd"), wrapper: split_command(&text("wrapperCmd")), env: parse_env(&text("envVars")) }
}

// 이름만 적힌 프로그램을 현재 폴더에서 먼저 찾지 않게 하는 Windows 환경 변수
const NO_CWD_SEARCH: &str = "NoDefaultCurrentDirectoryInExePath";

// 시스템 폴더의 프로그램 전체 경로 (이름만 쓰면 다른 폴더의 같은 이름 파일이 걸릴 수 있다)
fn system32_exe(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join(name)
}

// 명령 한 줄을 cmd로 실행하고 끝날 때까지 기다린다 (창은 띄우지 않는다). 제한 시간이 지나면 멈춘다.
// 실패하면 화면에 보일 이유를 돌려준다. 블로킹이라 spawn_blocking 안에서 부른다.
pub fn run_command(text: &str, dir: &Path, env: &[(String, String)], timeout: Duration) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(system32_exe("cmd.exe"));
    c.raw_arg("/D /S /C").raw_arg(format!("\"{text}\""));
    c.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000);
    for (k, v) in env {
        c.env(k, v);
    }
    // 인스턴스 폴더(현재 폴더)는 모드팩이 파일을 넣을 수 있다. cmd가 이름만 적힌 프로그램을 현재 폴더에서 먼저 찾지 않게 한다.
    // 사용자 환경 변수가 덮지 못하게 맨 뒤에 넣는다. 이 명령이 띄우는 프로그램도 이 값을 물려받는다.
    c.env(NO_CWD_SEARCH, "1");
    let mut child = c.spawn().map_err(|e| format!("실행하지 못했어요. ({e})"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(()),
            Ok(Some(st)) => return Err(format!("종료 코드 {}", st.code().map(|c| c.to_string()).unwrap_or_else(|| "알 수 없음".into()))),
            Ok(None) if start.elapsed() >= timeout => {
                // cmd가 띄운 프로그램까지 같이 멈추려고 프로세스 묶음째 끝낸다
                let _ = Command::new(system32_exe("taskkill.exe"))
                    .args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(0x0800_0000)
                    .status();
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{}초가 넘어서 멈췄어요", timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

// 환경 변수 값은 사용자가 %MYLAUNCHER_INSTANCE_NAME% 로 쓰면 cmd가 풀어서 명령으로 읽는다. 이름에 든 cmd 특수 글자와 줄바꿈은 _로 바꿔 넘긴다.
fn cmd_safe(text: &str) -> String {
    text.chars().map(|c| if matches!(c, '&' | '|' | '<' | '>' | '^' | '"' | '%' | '\r' | '\n') { '_' } else { c }).collect()
}

// 명령에 알려 줄 정보 (MYLAUNCHER_ 로 시작하는 환경 변수)
pub fn context_env(name: &str, dir: &Path, mc_version: &str) -> Vec<(String, String)> {
    vec![("MYLAUNCHER_INSTANCE_NAME".into(), cmd_safe(name)), ("MYLAUNCHER_INSTANCE_DIR".into(), dir.to_string_lossy().to_string()), ("MYLAUNCHER_MC_VERSION".into(), mc_version.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn command_cleaning() {
        assert_eq!(clean_command(&json!("  echo hi  ")), "echo hi");
        assert_eq!(clean_command(&json!("a\nb")), ""); // 줄바꿈은 안 된다
        assert_eq!(clean_command(&json!("x".repeat(501))), "");
        assert_eq!(clean_command(&json!(5)), "");
        assert_eq!(clean_wrapper(&json!("\"C:\\Program Files\\tool.exe\" --x")), "\"C:\\Program Files\\tool.exe\" --x");
        assert_eq!(clean_wrapper(&json!("\"C:\\unclosed")), ""); // 따옴표가 안 닫히면 버린다
    }

    #[test]
    fn context_name_is_cmd_safe() {
        let env = context_env("a&b|c<d>e^f\"g%h\ni\r", Path::new("C:\\x"), "1.20.1");
        assert_eq!(env[0].1, "a_b_c_d_e_f_g_h_i_");
        assert_eq!(context_env("내 서버 (1)", Path::new("C:\\x"), "1.20.1")[0].1, "내 서버 (1)");
    }

    #[test]
    fn splitting() {
        assert_eq!(split_command("a b  c"), vec!["a", "b", "c"]);
        assert_eq!(split_command("\"C:\\Program Files\\x.exe\" --flag 1"), vec!["C:\\Program Files\\x.exe", "--flag", "1"]);
        assert!(split_command("\"open").is_empty());
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn env_rules() {
        let t = clean_env(&json!("A=1\n bad line \nB = two words \n1X=no\nJAVA_TOOL_OPTIONS=-javaagent:x.jar\n_java_options=-x\nC=a\u{7}b\nD=ok"));
        assert_eq!(t, "A=1\nB=two words\nD=ok"); // 이름이 틀린 줄·막힌 이름·제어 문자가 든 줄은 버린다
        let many: String = (0..30).map(|i| format!("V{i}=1\n")).collect();
        assert_eq!(parse_env(&many).len(), MAX_ENV_LINES);
        assert_eq!(parse_env(&format!("A={}", "x".repeat(301))).len(), 0);
        assert_eq!(clean_env(&json!(null)), "");
    }

    #[test]
    fn from_settings_reads_all() {
        let h = from_settings(&json!({ "preLaunchCmd": "echo a", "postExitCmd": "echo b", "wrapperCmd": "tool.exe -x", "envVars": "A=1" }));
        assert_eq!(h, Hooks { pre: "echo a".into(), post: "echo b".into(), wrapper: vec!["tool.exe".into(), "-x".into()], env: vec![("A".into(), "1".into())] });
        assert_eq!(from_settings(&json!({})), Hooks::default());
    }

    // 인스턴스 폴더에 심어 둔 같은 이름의 파일이 이름만 적은 명령에 걸리지 않는다 (진짜 cmd로 확인). .\ 로 적으면 실행된다.
    #[test]
    fn planted_files_in_instance_dir_are_not_run() {
        let d = std::env::temp_dir().join(format!("mln-hook-plant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("scripts")).unwrap();
        let sys = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        std::fs::copy(sys.join("hostname.exe"), d.join("whoami.exe")).unwrap(); // whoami인 척하는 다른 프로그램
        std::fs::write(d.join("hello.bat"), "@echo PLANTED> planted.flag\r\n").unwrap();
        std::fs::write(d.join("scripts").join("sub.bat"), "@echo SUB> sub.flag\r\n").unwrap();
        let t = Duration::from_secs(20);
        // 진짜 whoami는 사용자 이름을, 심어 둔 hostname 복사본은 컴퓨터 이름을 적는다.
        // 사용자 환경 변수로 값을 0으로 줘도 덮어쓰이지 않는다.
        let off = vec![(NO_CWD_SEARCH.to_string(), "0".to_string())];
        assert!(run_command("whoami > out.txt", &d, &off, t).is_ok());
        let o = std::fs::read_to_string(d.join("out.txt")).unwrap();
        assert!(!o.trim().is_empty() && !o.trim().eq_ignore_ascii_case(&std::env::var("COMPUTERNAME").unwrap_or_default()), "심어 둔 whoami.exe가 실행됐어요: {o:?}");
        // 이름만 적은 .bat은 현재 폴더에서 찾지 않는다 (못 찾아서 실패)
        assert!(run_command("hello", &d, &[], t).is_err());
        assert!(!d.join("planted.flag").exists());
        // 명시한 상대 경로는 된다
        assert!(run_command(".\\hello.bat", &d, &[], t).is_ok());
        assert!(d.join("planted.flag").exists());
        assert!(run_command("scripts\\sub.bat", &d, &[], t).is_ok());
        assert!(d.join("scripts").join("sub.flag").exists() || d.join("sub.flag").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn running_commands() {
        let dir = std::env::temp_dir();
        assert!(run_command("exit 0", &dir, &[], Duration::from_secs(10)).is_ok());
        assert_eq!(run_command("exit 3", &dir, &[], Duration::from_secs(10)), Err("종료 코드 3".into()));
        // 환경 변수가 명령에 전해진다
        let env = vec![("ML_TEST_X".to_string(), "yes".to_string())];
        assert!(run_command("if \"%ML_TEST_X%\"==\"yes\" (exit 0) else (exit 9)", &dir, &env, Duration::from_secs(10)).is_ok());
        // 따옴표가 든 명령도 그대로 실행된다
        assert!(run_command("cd /d \"%TEMP%\" && exit 0", &dir, &[], Duration::from_secs(10)).is_ok());
        // 오래 걸리면 멈춘다
        let t = Instant::now();
        let r = run_command("ping -n 20 127.0.0.1 >nul", &dir, &[], Duration::from_secs(1));
        assert!(r.is_err() && t.elapsed() < Duration::from_secs(8), "{r:?}");
    }
}
