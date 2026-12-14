// 인스턴스 화면의 "로그" 칸: id로 지정한 인스턴스의 게임 로그(logs)와 충돌 보고서(crash-reports, hs_err_pid)를 보여 준다. 읽기만 한다.
// 화면에서 온 이름은 믿지 않는다: 목록에 있는 파일만 연다. 토큰처럼 비밀이 될 수 있는 글자는 문제 보고와 같은 규칙으로 가린다 (복사해서 남에게 보내기 쉬워서).
use crate::game::{instance, report};
use crate::core::system;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const MAX_FILES: usize = 60;
const MAX_TEXT: u64 = 512 * 1024; // 로그는 끝부분만 보여 준다
const MAX_UNPACKED: u64 = 64 * 1024 * 1024; // 압축된 예전 로그(.gz)를 풀어 볼 크기 상한

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

fn inst_dir(id: &str) -> Result<PathBuf, String> {
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    Ok(instance::dir_of(&inst.id))
}

struct LogFile {
    name: String,
    kind: &'static str, // log · crash
    path: PathBuf,
    mtime: u64,
    size: u64,
}

// 볼 수 있는 파일들 (최근 순). 바로가기(심볼릭 링크)는 넣지 않는다.
fn list(dir: &Path) -> Vec<LogFile> {
    let mut out = vec![];
    let mut add = |sub: PathBuf, kind: &'static str, ok: &dyn Fn(&str) -> bool| {
        let Ok(rd) = std::fs::read_dir(sub) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !e.file_type().map(|t| t.is_file()).unwrap_or(false) || !ok(&name.to_lowercase()) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
            out.push(LogFile { name, kind, path: e.path(), mtime, size: m.len() });
        }
    };
    add(dir.join("logs"), "log", &|n| n.ends_with(".log") || n.ends_with(".log.gz"));
    add(dir.join("crash-reports"), "crash", &|n| n.ends_with(".txt"));
    add(dir.to_path_buf(), "crash", &|n| n.starts_with("hs_err_pid") && n.ends_with(".log"));
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| b.name.cmp(&a.name)));
    out.truncate(MAX_FILES);
    out
}

fn read(f: &LogFile) -> Option<String> {
    if !f.name.to_lowercase().ends_with(".gz") {
        return report::read_tail(&f.path, MAX_TEXT);
    }
    let file = std::fs::File::open(&f.path).ok()?;
    let mut buf = vec![];
    flate2::read::MultiGzDecoder::new(file).take(MAX_UNPACKED).read_to_end(&mut buf).ok()?;
    let start = buf.len().saturating_sub(MAX_TEXT as usize);
    let text = String::from_utf8_lossy(&buf[start..]).to_string();
    if start == 0 {
        return Some(text);
    }
    let cut = text.find('\n').map(|i| i + 1).unwrap_or(0);
    Some(format!("... (앞부분 {}KB 생략)\n{}", start / 1024, &text[cut..]))
}

#[tauri::command]
pub async fn inst_logs_list(id: String) -> Value {
    match inst_dir(&id) {
        Err(e) => fail(e),
        Ok(d) => json!({ "ok": true, "files": list(&d).iter().map(|f| json!({ "name": f.name, "kind": f.kind, "mtimeMs": f.mtime, "size": f.size })).collect::<Vec<_>>() }),
    }
}

#[tauri::command]
pub async fn inst_logs_read(id: String, kind: String, name: String) -> Value {
    let dir = match inst_dir(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let Some(f) = list(&dir).into_iter().find(|f| f.kind == kind && f.name == name) else { return fail("파일을 찾지 못했어요. 새로고침해 주세요.") };
        match read(&f) {
            Some(text) => json!({ "ok": true, "text": report::clean_report_text(&text, std::env::var("USERPROFILE").ok().as_deref()) }),
            None => fail("로그를 읽지 못했어요."),
        }
    })
    .await
    .unwrap_or_else(|e| fail(e.to_string()))
}

#[tauri::command]
pub fn inst_logs_open_folder(app: AppHandle, id: String) -> String {
    match inst_dir(&id) {
        Ok(d) => {
            let logs = d.join("logs");
            let _ = std::fs::create_dir_all(&logs);
            system::open_path(&app, &logs)
        }
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn lists_and_reads_logs() {
        let dir = std::env::temp_dir().join(format!("mylauncher-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::create_dir_all(dir.join("crash-reports")).unwrap();
        std::fs::write(dir.join("logs/latest.log"), "a\n--accessToken secret\n").unwrap();
        std::fs::write(dir.join("logs/notes.txt"), "x").unwrap(); // 로그가 아니다
        std::fs::write(dir.join("options.txt"), "x").unwrap();
        std::fs::write(dir.join("hs_err_pid12.log"), "jvm").unwrap();
        std::fs::write(dir.join("crash-reports/crash-1.txt"), "boom").unwrap();
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(dir.join("logs/2026-01-01-1.log.gz")).unwrap(), flate2::Compression::fast());
        gz.write_all("old\n".repeat(400_000).as_bytes()).unwrap();
        gz.finish().unwrap();
        let files = list(&dir);
        let mut names: Vec<(&str, &str)> = files.iter().map(|f| (f.kind, f.name.as_str())).collect();
        names.sort();
        assert_eq!(names, [("crash", "crash-1.txt"), ("crash", "hs_err_pid12.log"), ("log", "2026-01-01-1.log.gz"), ("log", "latest.log")]);
        let text = read(files.iter().find(|f| f.name.ends_with(".gz")).unwrap()).unwrap();
        assert!(text.starts_with("... (앞부분") && text.ends_with("old\n") && text.len() as u64 <= MAX_TEXT + 100);
        let latest = read(files.iter().find(|f| f.name == "latest.log").unwrap()).unwrap();
        assert!(!report::clean_report_text(&latest, None).contains("secret"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
