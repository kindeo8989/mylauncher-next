// 윈도우에서 알아보는 것들: 이미 설치된 런처(레지스트리), 바탕화면 폴더, 기본 설치 폴더.
// 레지스트리 위치는 런처 설치 파일(NSIS, currentUser)이 쓰는 곳과 같다:
//   HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\MyLauncher-Web
use std::path::PathBuf;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

const UNINST_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MyLauncher-Web";
/// 설치되는 실행 파일 이름 (tauri.conf의 mainBinaryName)
pub const MAIN_BINARY: &str = "mylauncher-tauri.exe";
/// 바로가기 이름 (installer.nsi의 SHORTCUTNAME)
pub const SHORTCUT_NAME: &str = "MyLauncher.lnk";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_reg(name: &str) -> Option<String> {
    let key = wide(UNINST_KEY);
    let value = wide(name);
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    if rc != 0 {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    let s = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    let s = s.trim_end_matches('\0').trim().trim_matches('"').to_string();
    (!s.is_empty()).then_some(s)
}

pub struct Installed {
    pub version: String,
    pub dir: PathBuf,
    pub exe: PathBuf,
}

/// 이미 설치된 런처. 레지스트리에 적혀 있고 실행 파일이 실제로 있을 때만.
pub fn installed() -> Option<Installed> {
    let version = read_reg("DisplayVersion")?;
    let dir = PathBuf::from(read_reg("InstallLocation")?);
    let exe_name = read_reg("MainBinaryName").filter(|n| n.ends_with(".exe") && !n.contains(['\\', '/'])).unwrap_or_else(|| MAIN_BINARY.into());
    let exe = dir.join(exe_name);
    (dir.is_absolute() && exe.is_file()).then_some(Installed { version, dir, exe })
}

/// 기본 설치 폴더: %LOCALAPPDATA%\MyLauncher-Web (Tauri NSIS currentUser 기본값과 같다)
pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("MyLauncher-Web")
}

/// 바탕화면 폴더 (OneDrive로 옮겨 둔 경우도 맞게 윈도우에 묻는다)
pub fn desktop_dir() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath};
    let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, 0, std::ptr::null_mut(), &mut p) };
    if hr != 0 || p.is_null() {
        return None;
    }
    let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
    let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) });
    unsafe { CoTaskMemFree(p.cast()) };
    Some(PathBuf::from(s))
}

const MAX_DIR_CHARS: usize = 200;

/// 설치 폴더로 써도 되는지: 전체 경로, 드라이브 맨 위가 아님, 쓸 수 있는 곳.
/// NSIS의 /D= 값으로 넘기므로 따옴표는 받지 않는다.
pub fn check_install_dir(dir: &std::path::Path) -> Result<(), String> {
    let s = dir.to_string_lossy();
    // 윈도우 경로 제한(260)은 UTF-16 글자 수로 센다. 200은 그 안에 깔릴 파일 이름 자리를 남긴 것이다.
    if !dir.is_absolute() || s.contains('"') || s.encode_utf16().count() > MAX_DIR_CHARS {
        return Err("설치 폴더 경로가 올바르지 않아요.".into());
    }
    if dir.parent().is_none() || dir.components().count() < 3 {
        return Err("드라이브 맨 위에는 설치할 수 없어요. 폴더를 하나 골라 주세요.".into());
    }
    std::fs::create_dir_all(dir).map_err(|_| "이 폴더에는 설치할 수 없어요. 다른 폴더를 골라 주세요.".to_string())?;
    let probe = dir.join(".mylauncher-setup-write-test");
    std::fs::write(&probe, b"ok").map_err(|_| "이 폴더에 쓸 권한이 없어요. 다른 폴더를 골라 주세요.".to_string())?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// 고른 폴더가 런처 폴더 이름으로 끝나지 않으면 그 안에 MyLauncher-Web 폴더를 만든다 (프리즘·CurseForge처럼)
pub fn with_app_folder(picked: PathBuf) -> PathBuf {
    let ends = picked.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("MyLauncher-Web"));
    if ends {
        picked
    } else {
        picked.join("MyLauncher-Web")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_folder_is_added_once() {
        assert_eq!(with_app_folder(PathBuf::from(r"D:\Games")), PathBuf::from(r"D:\Games\MyLauncher-Web"));
        assert_eq!(with_app_folder(PathBuf::from(r"D:\Games\mylauncher-web")), PathBuf::from(r"D:\Games\mylauncher-web"));
    }

    #[test]
    fn bad_dirs_are_rejected() {
        assert!(check_install_dir(std::path::Path::new(r"C:\")).is_err());
        assert!(check_install_dir(std::path::Path::new(r"relative\dir")).is_err());
        assert!(check_install_dir(std::path::Path::new("C:\\a\"b\\c")).is_err());
    }

    // 길이는 바이트가 아니라 글자 수로 센다 (한글 한 글자는 3바이트라 짧은 경로도 거부됐다)
    #[test]
    fn korean_path_is_counted_in_characters() {
        let base = std::env::temp_dir().join(format!("mlsetup-{}", std::process::id()));
        let left = MAX_DIR_CHARS - base.to_string_lossy().encode_utf16().count() - 1;
        let fits = base.join("가".repeat(left));
        assert!(fits.to_string_lossy().len() > MAX_DIR_CHARS);
        assert_eq!(check_install_dir(&fits), Ok(()));
        assert!(check_install_dir(&base.join("가".repeat(left + 1))).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
