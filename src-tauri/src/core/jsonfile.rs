// 설정·기록 파일을 읽고 쓰는 공통 도구 (기존 core/json-file.js).
// 읽기: 맨 앞 BOM(메모장이 붙이는 보이지 않는 표시)을 뗀다.
// 쓰기: 임시 파일에 먼저 쓰고, 디스크에 확실히 기록(sync)한 뒤 이름을 바꿔 끼운다(쓰는 도중 꺼져도 원래 파일이 안 깨짐).
// 중요한 파일(설정·인스턴스·서버 정보)은 *_protected를 쓴다: 바로 전 파일을 .bak로 남기고, 깨졌으면 .bak에서 되살린다.
use serde::{de::DeserializeOwned, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

const IO_RETRIES: u32 = 4;
const IO_RETRY_MS: u64 = 80;
const RENAME_RETRIES: u32 = 5;
const RENAME_RETRY_MS: u64 = 40;

pub fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn read_json<T: DeserializeOwned>(file: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    serde_json::from_str(strip_bom(&text)).map_err(|e| e.to_string())
}

pub fn read_json_value(file: &Path) -> Option<serde_json::Value> {
    read_json(file).ok()
}

fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

pub fn backup_path(file: &Path) -> PathBuf {
    with_suffix(file, ".bak")
}

pub fn write_atomic(file: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // 임시 이름이 쓸 때마다 달라야 같은 파일을 동시에 써도 서로의 임시 파일을 덮지 않는다 (끝은 .tmp 그대로: 타임머신이 .tmp를 건너뛴다)
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let temp = with_suffix(file, &format!(".{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&temp)?;
        f.write_all(data)?;
        f.sync_all() // 전원이 꺼져도 내용이 디스크에 남게 한다 (이게 없으면 이름만 바뀌고 내용은 빈 파일이 될 수 있다)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(e.to_string());
    }
    rename_retry(&temp, file).map_err(|e| {
        let _ = std::fs::remove_file(&temp); // 이름을 못 바꿔도 임시 파일은 남기지 않는다
        e.to_string()
    })
}

// 이름 바꾸기: 백신·OneDrive 등이 잠깐 잡은 것(윈도우 오류 5 접근 거부·32 공유 위반·33 잠금 위반)이면 짧게 몇 번 다시 해 본다. 다른 오류는 바로 실패.
pub fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < RENAME_RETRIES && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(RENAME_RETRY_MS));
            }
            r => return r,
        }
    }
}

pub fn write_json<T: Serialize>(file: &Path, value: &T, pretty: bool) -> Result<(), String> {
    let text = if pretty { serde_json::to_string_pretty(value) } else { serde_json::to_string(value) }.map_err(|e| e.to_string())?;
    write_atomic(file, text.as_bytes())
}

// 중요한 JSON 파일 쓰기: 지금 파일이 멀쩡하면 .bak로 복사해 둔 뒤 새로 쓴다.
// (지금 파일이 이미 깨졌으면 멀쩡한 .bak를 덮지 않는다)
pub fn write_json_protected<T: Serialize>(file: &Path, value: &T, pretty: bool) -> Result<(), String> {
    if read_json::<serde_json::Value>(file).is_ok() {
        let _ = std::fs::copy(file, backup_path(file));
    }
    write_json(file, value, pretty)
}

// 중요한 JSON 파일 읽기 (JSON 문법이 깨졌는지만 본다. 모양 검사는 부르는 쪽이 한다).
// - 파일이 없으면 Ok(None).
// - 깨졌으면 .bak에서 되살린다(되살린 내용을 원래 자리에 다시 쓴다).
// - .bak도 없거나 깨졌으면 깨진 파일을 "이름.broken"으로 옮겨 보관하고 Ok(None) (조용히 덮어써 잃지 않게).
// 무슨 일이 있었는지는 logs\launcher.log에 남긴다.
// 파일을 읽다가 입출력 오류(백신이 잠깐 잡음·권한·공유 위반 등)가 나면 깨진 것이 아니다: 복구·.broken 이동은 하지 않고,
// 잠깐 기다리며 몇 번 다시 읽어 본다. 그래도 못 읽으면 None만 돌려주고 파일은 그대로 둔다.
pub fn read_json_protected(file: &Path) -> Option<serde_json::Value> {
    match read_json_protected_status(file) {
        Protected::Ok(v) => Some(v),
        Protected::Missing | Protected::Unreadable => None,
    }
}

// read_json_protected의 결과를 셋으로 나눈 것: 읽음 / 파일이 없음(깨져서 .broken으로 옮긴 것 포함) / 파일이 있는데 못 읽음(입출력 오류·옮기지도 못한 깨진 파일).
// 못 읽은 것(Unreadable)에는 기본값을 합쳐 저장하면 안 된다: 원래 파일이 그 값으로 덮인다.
#[derive(Debug)]
pub enum Protected {
    Ok(serde_json::Value),
    Missing,
    Unreadable,
}

pub fn read_json_protected_status(file: &Path) -> Protected {
    let mut text = None;
    for attempt in 0..IO_RETRIES {
        match std::fs::read(file) {
            Ok(bytes) => {
                // 글자로 읽을 수 없는 내용(UTF-8이 아님)은 입출력 오류가 아니라 깨진 파일이다
                text = Some(String::from_utf8(bytes).map_err(|e| e.to_string()));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Protected::Missing,
            Err(e) => {
                if attempt + 1 == IO_RETRIES {
                    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    crate::core::crash_log::write_plain("file-read", &format!("{name}을(를) 읽지 못했어요({e}). 깨진 것이 아니라서 파일은 그대로 뒀어요."));
                    return Protected::Unreadable;
                }
                std::thread::sleep(std::time::Duration::from_millis(IO_RETRY_MS));
            }
        }
    }
    let Some(text) = text else { return Protected::Unreadable };
    let main_err = match text {
        Err(e) => e,
        Ok(t) => match serde_json::from_str::<serde_json::Value>(strip_bom(&t)) {
            Ok(v) => return Protected::Ok(v),
            Err(e) => e.to_string(),
        },
    };
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let bak = backup_path(file);
    if let Ok(text) = std::fs::read_to_string(&bak) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(strip_bom(&text)) {
            let restored = std::fs::read(&bak).map_err(|e| e.to_string()).and_then(|bytes| write_atomic(file, &bytes));
            crate::core::crash_log::write_plain("file-restore", &format!("{name}이(가) 깨져서({main_err}) 바로 전 저장본(.bak)으로 되살렸어요. {}", restored.err().unwrap_or_default()));
            return Protected::Ok(v);
        }
    }
    let broken = with_suffix(file, ".broken");
    let _ = std::fs::remove_file(&broken);
    let moved = std::fs::rename(file, &broken);
    crate::core::crash_log::write_plain(
        "file-broken",
        &format!("{name}이(가) 깨졌고({main_err}) 되살릴 저장본도 없어요. {}", if moved.is_ok() { "깨진 파일은 .broken으로 보관했어요." } else { "깨진 파일을 옮기지 못했어요." }),
    );
    if moved.is_ok() {
        Protected::Missing
    } else {
        Protected::Unreadable
    }
}

// "읽고-고쳐-쓰기"용 보호 읽기: 없으면 Ok(None), 읽었으면 Ok(Some), 못 읽거나 모양이 안 맞으면 Err.
// Err일 때는 기본값을 합쳐 저장하면 안 된다 (원래 파일이 그 값으로 덮인다). 깨진 파일은 .bak로 되살리거나 .broken으로 보관한 뒤 Ok(None).
pub fn read_protected_as<T: DeserializeOwned>(file: &Path) -> Result<Option<T>, String> {
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match read_json_protected_status(file) {
        Protected::Missing => Ok(None),
        Protected::Unreadable => Err(format!("{name}을(를) 읽지 못했어요. 다른 프로그램이 쓰고 있는지 보고 잠시 뒤에 다시 해 주세요. (저장은 하지 않았어요)")),
        Protected::Ok(v) => serde_json::from_value(v).map(Some).map_err(|_| format!("{name}의 모양이 이상해서 저장하지 않았어요.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mlw-json-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn bom_and_atomic_write() {
        let dir = temp_dir("bom");
        let f = dir.join("a").join("x.json");
        write_json(&f, &serde_json::json!({"k": 1}), true).unwrap();
        let leftovers = |d: &Path| std::fs::read_dir(d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(leftovers(f.parent().unwrap()), 0);
        std::fs::write(&f, "\u{feff}{\"k\":2}").unwrap();
        let v: serde_json::Value = read_json(&f).unwrap();
        assert_eq!(v["k"], 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    // 파일을 공유 없이 열어 잠깐 잡고 있어도(백신 흉내) 저장이 다시 해 보고 성공한다. 오래 잡으면 실패하고 임시 파일은 남지 않는다.
    #[cfg(windows)]
    #[test]
    fn write_atomic_retries_while_target_is_locked() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("lock");
        let f = dir.join("l.json");
        write_json(&f, &serde_json::json!({"k": 1}), false).unwrap();
        let lock = || std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
        let h = lock();
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(h);
        });
        write_json(&f, &serde_json::json!({"k": 2}), false).expect("잠깐 잡힌 건 다시 해 보고 성공해야 한다");
        t.join().unwrap();
        assert_eq!(read_json::<serde_json::Value>(&f).unwrap()["k"], 2);
        // 계속 잡혀 있으면 실패한다. 시간을 정해 풀면 디스크가 바쁠 때 먼저 풀려 버리므로, 쓰기가 끝날 때까지 잡고 있는다
        let h = lock();
        assert!(write_json(&f, &serde_json::json!({"k": 3}), false).is_err());
        drop(h);
        assert_eq!(read_json::<serde_json::Value>(&f).unwrap()["k"], 2);
        let left = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(left, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn concurrent_writes_do_not_share_temp_file() {
        let dir = temp_dir("conc");
        let f = dir.join("c.json");
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let f = f.clone();
                std::thread::spawn(move || (0..30).map(|i| write_json(&f, &serde_json::json!({ "t": t, "i": i }), false)).filter(|r| r.is_err()).count())
            })
            .collect();
        // 같은 파일을 동시에 써도 임시 파일이 겹쳐 실패하지 않고, 마지막 결과는 온전한 JSON이다 (윈도우는 바꿔 끼우는 순간 잠깐 거부할 수 있어 실패 수는 따지지 않는다)
        for t in threads {
            let _ = t.join().unwrap();
        }
        assert!(read_json::<serde_json::Value>(&f).is_ok());
        let left = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(left, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn protected_restores_from_backup() {
        let dir = temp_dir("bak");
        let f = dir.join("s.json");
        assert!(read_json_protected(&f).is_none()); // 없는 파일
        write_json_protected(&f, &serde_json::json!({"k": 1}), true).unwrap();
        write_json_protected(&f, &serde_json::json!({"k": 2}), true).unwrap();
        // .bak에는 바로 전 것(1)이 있다
        assert_eq!(read_json::<serde_json::Value>(&backup_path(&f)).unwrap()["k"], 1);
        // 파일이 깨지면 .bak에서 되살리고, 원래 자리도 고쳐 둔다
        std::fs::write(&f, "{\"k\": ").unwrap();
        let v = read_json_protected(&f).unwrap();
        assert_eq!(v["k"], 1);
        assert_eq!(read_json::<serde_json::Value>(&f).unwrap()["k"], 1);
        // 깨진 파일 위에 저장해도 멀쩡한 .bak는 덮지 않는다
        std::fs::write(&f, "garbage").unwrap();
        write_json_protected(&f, &serde_json::json!({"k": 3}), true).unwrap();
        assert_eq!(read_json::<serde_json::Value>(&backup_path(&f)).unwrap()["k"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn protected_io_error_is_not_corruption() {
        let dir = temp_dir("io");
        let f = dir.join("s.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(backup_path(&f), "{\"k\": 1}").unwrap();
        // 파일 자리에 폴더가 있어 읽기가 입출력 오류로 실패: .bak 복구도 .broken 이동도 하지 않는다
        std::fs::create_dir_all(&f).unwrap();
        assert!(read_json_protected(&f).is_none());
        assert!(f.is_dir());
        assert!(!with_suffix(&f, ".broken").exists());
        assert_eq!(std::fs::read_to_string(backup_path(&f)).unwrap(), "{\"k\": 1}");
        // UTF-8이 아닌 내용은 깨진 파일이라 .bak로 되살린다
        std::fs::remove_dir_all(&f).unwrap();
        std::fs::write(&f, [0xff, 0xfe, 0x00, 0x9f]).unwrap();
        assert_eq!(read_json_protected(&f).unwrap()["k"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn protected_status_tells_missing_from_unreadable() {
        let dir = temp_dir("status");
        let f = dir.join("s.json");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(matches!(read_json_protected_status(&f), Protected::Missing)); // 없음
        std::fs::write(&f, "not json").unwrap();
        assert!(matches!(read_json_protected_status(&f), Protected::Missing)); // 깨져서 .broken으로 옮김
        std::fs::create_dir_all(&f).unwrap();
        assert!(matches!(read_json_protected_status(&f), Protected::Unreadable)); // 있는데 못 읽음
        std::fs::remove_dir_all(&f).unwrap();
        std::fs::write(&f, "{\"k\":1}").unwrap();
        assert!(matches!(read_json_protected_status(&f), Protected::Ok(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn protected_keeps_broken_file_when_no_backup() {
        let dir = temp_dir("broken");
        let f = dir.join("s.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&f, "not json").unwrap();
        assert!(read_json_protected(&f).is_none());
        assert!(!f.exists());
        assert_eq!(std::fs::read_to_string(with_suffix(&f, ".broken")).unwrap(), "not json");
        let _ = std::fs::remove_dir_all(dir);
    }
}
