// 예상 못 한 오류를 데이터 폴더의 logs\launcher.log에 남긴다 (기존 런처 core/crash-log.js).
// 토큰처럼 긴 글자는 가린다. 파일이 너무 커지면(1MB) 새로 시작한다.
use std::io::Write;
use tauri::{AppHandle, Runtime};

const MAX_BYTES: u64 = 1024 * 1024;

// 40자 넘게 이어진 영문·숫자·기호 덩어리(토큰 모양)를 가린다.
pub fn mask_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.chars().count() >= 40 {
            out.push_str("[가림]");
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '+' | '/' | '=') {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

pub fn write<R: Runtime>(app: &AppHandle<R>, kind: &str, detail: &str) {
    let _ = app;
    let dir = crate::core::paths::user_data().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("launcher.log");
    if std::fs::metadata(&file).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = std::fs::remove_file(&file);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "[{now}] {kind}: {}", mask_secrets(detail));
    }
}

#[cfg(test)]
mod tests {
    use super::mask_secrets;

    #[test]
    fn hides_long_tokens_but_keeps_normal_text() {
        let token = "eyJhbGciOiJIUzI1NiJ9.abcdefghijklmnopqrstuvwxyz0123456789";
        let out = mask_secrets(&format!("로그인 실패: token={token} 다시 시도"));
        assert!(!out.contains("abcdefghijklmnop"));
        assert!(out.contains("[가림]"));
        assert!(out.contains("로그인 실패"));
        assert_eq!(mask_secrets("short text 123"), "short text 123");
    }
}
