// 받은 설치 파일을 "바꿀 수 없게 잡고" 확인·실행하는 도구 (L-7). installer/src-tauri/src/lock.rs와 같은 방식이다(복사해서 맞춤).
// 문제: 지문·서명을 확인한 파일을 나중에 경로로 다시 열어 실행하면, 그 사이에 같은 PC의 다른 프로그램이 파일을 바꿔치기할 수 있다.
// 해결: 실행 직전에 ① 읽기만 허용하는 손잡이(핸들)로 연다(다른 프로그램은 쓰기·지우기·이름 바꾸기가 막힘).
//       ② 그 손잡이가 정말 정해 둔 폴더의 파일인지 본다(폴더가 다른 곳으로 이어진 연결이면 거절).
//       ③ 그 손잡이로 크기·지문을 다시 확인하고, ④ 손잡이를 쥔 채 실행하고, ⑤ 설치 프로그램이 뜬 것을 본 뒤에 놓는다(런처가 끝나면 저절로 놓임).
// 런처는 설치 프로그램을 cmd로 띄우고 곧 끝나서 설치가 끝날 때까지 손잡이를 쥘 수는 없다. 대신 설치 프로그램(NSIS)은 시작하자마자
// 자기 파일을 스스로 열어 끝까지 쥐고 있고, 실행 중인 프로그램 파일은 덮어쓸 수 없다. 그래서 "떴다"를 본 뒤에 놓는다 (wait_running).
use sha2::Digest;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 다른 프로그램이 이 파일을 "읽기"로만 열 수 있다 (쓰기·지우기·이름 바꾸기는 막힘)
const FILE_SHARE_READ: u32 = 1;
const ERROR_SHARING_VIOLATION: i32 = 32;

/// 파일을 "읽기만 허용"으로 연다. 이 손잡이가 열려 있는 동안 다른 프로그램은 이 파일을 쓰거나 지우거나 이름을 바꿀 수 없고,
/// 이미 누가 쓰려고 열어 둔 파일이면 열리지 않는다. 방금 닫은 손잡이가 아직 정리 중일 수 있어 잠깐 다시 시도한다.
pub fn open_locked(path: &Path) -> Result<File, String> {
    let mut last = None;
    for i in 0..20 {
        match OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path) {
            Ok(f) => {
                // 이름이 아니라 손잡이로 확인: 보통 파일이어야 한다 (폴더·연결이 아님)
                return match f.metadata() {
                    Ok(m) if m.is_file() => Ok(f),
                    _ => Err("받은 설치 파일이 올바른 파일이 아니에요.".into()),
                };
            }
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) && i < 19 => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("받은 설치 파일을 열지 못했어요. ({e})")),
        }
    }
    Err(format!("받은 설치 파일을 열지 못했어요. ({})", last.map(|e| e.to_string()).unwrap_or_default()))
}

/// 손잡이로 처음부터 끝까지 읽어 (크기, SHA-512 16진수)를 돌려준다. 이름으로 다시 열지 않는다.
pub fn size_and_sha512(file: &mut File) -> Result<(u64, String), String> {
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut hasher = sha2::Sha512::new();
    let mut buf = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("파일을 읽지 못했어요. ({e})"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

// 윈도우가 "\\?\C:\..." 모양으로 돌려주는 경로를 "c:\..." (소문자, 앞머리 없음)로 맞춘다. 비교용.
fn plain_lower(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.to_lowercase()
}

/// 손잡이가 가리키는 파일의 진짜 경로 (바로가기·폴더 연결을 다 따라간 결과)
pub fn final_path(file: &File) -> Option<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle() as _, buf.as_mut_ptr(), buf.len() as u32, 0) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

/// 손잡이가 정말 expected 경로의 파일인가 (폴더가 다른 곳으로 이어진 연결이면 false)
pub fn is_at(file: &File, expected: &Path) -> bool {
    final_path(file).is_some_and(|p| plain_lower(&p) == plain_lower(expected))
}

/// expected 경로의 파일을 읽기 전용으로 잡고, 진짜 그 자리의 파일인지·SHA-512가 맞는지 손잡이로 확인한다.
/// 맞으면 손잡이를 돌려준다(실행이 끝날 때까지 쥐고 있을 것). expected는 canonicalize로 얻은 긴 이름 경로여야 한다.
pub fn open_and_check(expected: &Path, sha512: &str, max_bytes: u64) -> Result<File, String> {
    let mut f = open_locked(expected)?;
    if !is_at(&f, expected) {
        return Err("받은 설치 파일의 위치가 올바르지 않아요.".into());
    }
    let (size, sha) = size_and_sha512(&mut f)?;
    if size > max_bytes || sha != sha512 {
        return Err("받은 설치 파일이 확인했을 때와 달라요.".into());
    }
    Ok(f)
}

/// 지금 돌고 있는 프로그램 중에 이 파일을 실행 파일로 쓰는 것이 있는가
pub fn image_running(path: &Path) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::EnumProcesses;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    let want = plain_lower(path);
    let mut pids = vec![0u32; 4096];
    let mut bytes = 0u32;
    if unsafe { EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut bytes) } == 0 {
        return false;
    }
    let count = (bytes as usize / 4).min(pids.len());
    for &pid in &pids[..count] {
        if pid == 0 {
            continue;
        }
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            continue;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) } != 0;
        unsafe { CloseHandle(h) };
        if ok && plain_lower(Path::new(&String::from_utf16_lossy(&buf[..len as usize]))) == want {
            return true;
        }
    }
    false
}

/// path의 프로그램이 뜰 때까지 기다린다 (최대 timeout). 떴으면 true.
pub fn wait_running(path: &Path, timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        if image_running(path) {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    // 시험 폴더: 임시 폴더 안의 새 폴더 (긴 이름 경로로)
    fn scratch() -> PathBuf {
        let base = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        for i in 0..100 {
            let dir = base.join(format!("mln-lock-test-{}-{i}", std::process::id()));
            if std::fs::create_dir(&dir).is_ok() {
                return dir;
            }
        }
        panic!("시험 폴더를 만들 수 없어요");
    }

    fn sha(bytes: &[u8]) -> String {
        hex::encode(sha2::Sha512::digest(bytes))
    }

    // 윈도우에 들어 있는 해롭지 않은 프로그램을 시험 폴더로 복사한다
    fn copy_harmless(dir: &Path, name: &str) -> PathBuf {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let to = dir.join(name);
        std::fs::copy(root.join("System32").join(name), &to).unwrap();
        to
    }

    #[test]
    fn hash_through_handle_and_wrong_hash_is_refused() {
        let dir = scratch();
        let p = dir.join("x.bin");
        std::fs::write(&p, b"abc").unwrap();
        let f = open_and_check(&p, &sha(b"abc"), 100).expect("맞는 지문");
        drop(f);
        // 지문이 다르면(그 사이에 바뀐 파일) 거절
        assert!(open_and_check(&p, &sha(b"abd"), 100).is_err());
        // 크기 한도를 넘으면 거절
        assert!(open_and_check(&p, &sha(b"abc"), 2).is_err());
        // 폴더는 파일로 열 수 없다
        assert!(open_locked(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 확인 뒤에 파일을 바꿔치기하려는 시도(쓰기·덮어쓰기·이름 바꾸기·지우기)는 손잡이를 쥐는 동안 모두 막힌다
    #[test]
    fn held_handle_blocks_swapping() {
        let dir = scratch();
        let p = dir.join("setup.bin");
        std::fs::write(&p, b"good").unwrap();
        let held = open_and_check(&p, &sha(b"good"), 100).unwrap();
        assert!(OpenOptions::new().write(true).open(&p).is_err(), "쓰기로 열림");
        assert!(std::fs::write(&p, b"evil").is_err(), "덮어써짐");
        assert!(std::fs::rename(&p, dir.join("moved.bin")).is_err(), "이름이 바뀜");
        assert!(std::fs::remove_file(&p).is_err(), "지워짐");
        assert_eq!(std::fs::read(&p).unwrap(), b"good");
        drop(held);
        // 놓으면 다시 바꿀 수 있다
        std::fs::write(&p, b"evil").expect("손잡이를 놓은 뒤에는 쓸 수 있어야 함");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 이미 누가 쓰려고 열어 둔 파일은 잡히지 않는다 (확인 전에 바꿔치기 중이었다는 뜻)
    #[test]
    fn open_fails_if_someone_has_it_for_writing() {
        let dir = scratch();
        let p = dir.join("y.bin");
        let writer = OpenOptions::new().write(true).create(true).truncate(false).share_mode(7).open(&p).unwrap();
        assert!(open_locked(&p).is_err());
        drop(writer);
        assert!(open_locked(&p).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 폴더가 다른 곳으로 이어진 연결(junction)이면 그 자리의 파일이 아니라고 본다
    #[test]
    fn junction_in_the_way_is_refused() {
        let dir = scratch();
        let real = dir.join("real");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("setup.bin"), b"good").unwrap();
        let link = dir.join("link");
        let ok = Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&real).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        assert!(ok, "시험용 연결을 만들지 못했어요");
        // link\setup.bin으로 열면 진짜 경로는 real\setup.bin이라 거절된다
        assert!(open_and_check(&link.join("setup.bin"), &sha(b"good"), 100).is_err());
        // 진짜 경로로 열면 된다
        assert!(open_and_check(&real.join("setup.bin"), &sha(b"good"), 100).is_ok());
        let _ = Command::new("cmd").args(["/C", "rmdir"]).arg(&link).status();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 실제 시험: 손잡이를 쥔 채 실행되고, 실행 중인 것을 알아보고, 끝나면 알아본 것이 사라진다
    #[test]
    fn runs_while_held_and_is_noticed() {
        let dir = scratch();
        let exe = copy_harmless(&dir, "ping.exe");
        let bytes = std::fs::read(&exe).unwrap();
        let held = open_and_check(&exe, &sha(&bytes), 100 * 1024 * 1024).unwrap();
        assert!(!image_running(&exe));
        let mut child = Command::new(&exe).args(["-n", "4", "127.0.0.1"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("손잡이를 쥔 채 실행되어야 함");
        assert!(wait_running(&exe, Duration::from_secs(5)), "실행 중인 것을 알아보지 못함");
        assert!(std::fs::remove_file(&exe).is_err());
        child.wait().unwrap();
        assert!(!image_running(&exe));
        assert!(!wait_running(&exe, Duration::from_millis(120)));
        drop(held);
        std::fs::remove_file(&exe).expect("놓은 뒤에는 지워져야 함");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
