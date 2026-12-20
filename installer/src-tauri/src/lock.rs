// 받은 설치 파일을 "바꿀 수 없게 잡고" 확인·실행하는 도구 (L-7).
// 문제: 지문·서명을 확인한 파일을 나중에 경로로 다시 열어 실행하면, 그 사이에 같은 PC의 다른 프로그램이 파일을 바꿔치기할 수 있다.
// 해결: ① 처음 보는 새 폴더(이름을 맞힐 수 없음)에 받고, ② 읽기만 허용하는 손잡이(핸들)로 연 뒤(다른 프로그램은 쓰기·지우기·이름 바꾸기가 막힘)
// ③ 그 손잡이로 크기·지문·서명을 다시 확인하고, ④ 손잡이를 쥔 채 실행하고, ⑤ 실행한 프로그램이 끝날 때까지 놓지 않는다.
// 런처 업데이트(src-tauri/src/update)에도 같은 방식으로 쓸 수 있도록 이 파일은 설치 프로그램의 다른 코드에 기대지 않는다
// (sha2·hex·windows-sys만 씀). 그대로 복사해서 쓰면 된다.
use sha2::Digest;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// 다른 프로그램이 이 파일을 "읽기"로만 열 수 있다 (쓰기·지우기·이름 바꾸기는 막힘)
const FILE_SHARE_READ: u32 = 1;
const ERROR_SHARING_VIOLATION: i32 = 32;

/// 운영체제의 안전한 난수 (BCryptGenRandom)
fn random_bytes(buf: &mut [u8]) -> Result<(), String> {
    use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    let rc = unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if rc == 0 {
        Ok(())
    } else {
        Err("임시 폴더 이름을 만들지 못했어요.".into())
    }
}

/// 임시 폴더 안에 새 폴더를 만든다. 이름에 난수 128비트가 들어가 미리 맞힐 수 없고,
/// create_dir은 이미 있는 이름이면 실패하므로(폴더·바로가기·연결 모두) 남이 만들어 둔 곳을 쓰는 일이 없다.
pub fn fresh_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    for _ in 0..8 {
        let mut r = [0u8; 16];
        random_bytes(&mut r)?;
        let dir = parent.join(format!("{prefix}-{}", hex::encode(r)));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("임시 폴더를 만들지 못했어요. ({e})")),
        }
    }
    Err("임시 폴더를 만들지 못했어요.".into())
}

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
                std::thread::sleep(std::time::Duration::from_millis(100));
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn scratch() -> PathBuf {
        fresh_dir(&std::env::temp_dir(), "MyLauncher-Setup-test").unwrap()
    }

    /// 윈도우에 들어 있는 해롭지 않은 프로그램을 시험 폴더로 복사한다
    fn copy_harmless(dir: &Path, name: &str) -> PathBuf {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let to = dir.join(name);
        std::fs::copy(root.join("System32").join(name), &to).unwrap();
        to
    }

    #[test]
    fn fresh_dirs_are_new_and_different() {
        let a = scratch();
        let b = scratch();
        assert_ne!(a, b);
        assert!(a.is_dir() && b.is_dir());
        // 이미 있는 이름은 쓰지 않는다 (create_dir이 실패해야 함)
        assert!(std::fs::create_dir(&a).is_err());
        let name = a.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name.len(), "MyLauncher-Setup-test-".len() + 32);
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn hash_through_handle() {
        let dir = scratch();
        let p = dir.join("x.bin");
        std::fs::write(&p, b"abc").unwrap();
        let mut f = open_locked(&p).unwrap();
        let (n, h) = size_and_sha512(&mut f).unwrap();
        assert_eq!(n, 3);
        assert_eq!(h, hex::encode(sha2::Sha512::digest(b"abc")));
        // 두 번 읽어도 같다 (처음으로 되감음)
        assert_eq!(size_and_sha512(&mut f).unwrap().1, h);
        drop(f);
        // 폴더는 파일로 열 수 없다
        assert!(open_locked(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 실제 시험: 손잡이를 쥔 채로 실행되고, 그동안 다른 길로는 바꿀 수 없고, 놓으면 다시 바꿀 수 있다.
    #[test]
    fn held_handle_allows_run_but_blocks_changes() {
        let dir = scratch();
        let exe = copy_harmless(&dir, "ping.exe");
        let held = open_locked(&exe).unwrap();

        // 손잡이를 쥔 채 실행할 수 있다 (2초쯤 도는 프로그램을 띄워 두고 그동안 시험)
        let mut child = Command::new(&exe).args(["-n", "3", "127.0.0.1"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("손잡이를 쥔 채 실행되어야 함");

        // 쓰기·덮어쓰기·이름 바꾸기·지우기·지우기 권한으로 열기는 모두 막힌다
        assert!(OpenOptions::new().write(true).open(&exe).is_err(), "쓰기로 열림");
        assert!(OpenOptions::new().append(true).open(&exe).is_err(), "덧붙이기로 열림");
        assert!(std::fs::write(&exe, b"evil").is_err(), "덮어써짐");
        assert!(std::fs::rename(&exe, dir.join("moved.exe")).is_err(), "이름이 바뀜");
        assert!(std::fs::remove_file(&exe).is_err(), "지워짐");
        assert!(OpenOptions::new().access_mode(0x0001_0000 /* DELETE */).share_mode(7).open(&exe).is_err(), "지우기 권한으로 열림");
        // 폴더째 옮기기·지우기도 막힌다
        assert!(std::fs::rename(&dir, dir.with_file_name("moved-dir")).is_err(), "폴더가 옮겨짐");
        assert!(std::fs::remove_dir_all(&dir).is_err() || exe.exists(), "폴더째 지워짐");
        assert!(exe.exists());
        // 읽기는 된다 (바이러스 검사 등)
        assert!(OpenOptions::new().read(true).share_mode(7).open(&exe).is_ok());

        let status = child.wait().unwrap();
        println!("복사본 ping 종료 코드: {:?}", status.code());
        // 프로그램이 끝나도 손잡이를 쥔 동안은 계속 막힌다
        assert!(std::fs::remove_file(&exe).is_err());

        drop(held);
        // 놓으면 정리할 수 있다
        std::fs::remove_file(&exe).expect("손잡이를 놓은 뒤에는 지워져야 함");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 이미 누가 쓰려고 열어 둔 파일은 잡히지 않는다 (확인 전에 바꿔치기 중이었다는 뜻)
    #[test]
    fn open_fails_if_someone_has_it_for_writing() {
        let dir = scratch();
        let p = dir.join("y.bin");
        let writer = OpenOptions::new().write(true).create(true).share_mode(7).open(&p).unwrap();
        let t = std::time::Instant::now();
        assert!(open_locked(&p).is_err());
        println!("쓰는 중인 파일 거부까지 {:?}", t.elapsed());
        drop(writer);
        assert!(open_locked(&p).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 진짜 NSIS 설치 파일도 손잡이를 쥔 채 실행되는지 본다 (NSIS는 시작할 때 자기 자신을 열어 CRC를 확인한다).
    // 아무것도 설치하지 않는 시험용 NSIS 파일 경로를 ML_NSIS_TEST_EXE에 주고 실행:
    //   cargo test live_nsis -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_nsis_runs_while_held() {
        let Some(src) = std::env::var_os("ML_NSIS_TEST_EXE") else { panic!("ML_NSIS_TEST_EXE가 필요해요") };
        let dir = scratch();
        let exe = dir.join("MyLauncher-Web-Tauri-Setup.exe");
        std::fs::copy(src, &exe).unwrap();
        let held = open_locked(&exe).unwrap();
        let status = Command::new(&exe).arg("/S").status().expect("NSIS 설치 파일이 손잡이를 쥔 채 실행되어야 함");
        println!("NSIS 종료 코드: {:?}", status.code());
        assert!(status.success());
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
