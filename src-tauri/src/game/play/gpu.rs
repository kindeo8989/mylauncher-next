// 노트북 외장 그래픽 고르기 (V): Windows "그래픽 설정"과 같은 곳에 "이 Java는 고성능 그래픽으로"를 적는다.
//   HKCU\Software\Microsoft\DirectX\UserGpuPreferences, 값 이름 = 실행 파일 전체 경로, 값 = "GpuPreference=2;"
// 우리가 적은 값만 기억해 두고(gpu-prefs.json) 끌 때는 그것만 지운다. 다른 프로그램 값은 읽지도 고치지도 않는다.
// 사용자가 Windows 설정에서 그 값을 바꿨으면(우리가 적은 글자와 다르면) 지우지 않는다.
use crate::core::{jsonfile, paths};
use serde_json::{json, Value};
use std::path::Path;

pub const HIGH_PERF: &str = "GpuPreference=2;";
const PREFS_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const STATE_FILE: &str = "gpu-prefs.json";
const MAX_REMEMBERED: usize = 20;

// 레지스트리를 바꿔 끼울 수 있게 (시험은 가짜를 쓴다)
pub trait Prefs {
    fn get(&self, name: &str) -> Option<String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

// 런처가 적은 경로 목록
fn load_written() -> Vec<String> {
    jsonfile::read_json_value(&paths::user_data().join(STATE_FILE)).and_then(|v| v["written"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())).unwrap_or_default()
}

fn save_written(list: &[String]) {
    let _ = jsonfile::write_json(&paths::user_data().join(STATE_FILE), &json!({ "written": list }), false);
}

// 켜기: 이 Java에 고성능을 적는다. 이미 다른 값(사용자가 Windows 설정에서 정한 것)이 있으면 건드리지 않는다.
// 돌려주는 값: 새로 적었으면 true
pub fn apply_on(reg: &dyn Prefs, written: &mut Vec<String>, exe: &str) -> Result<bool, String> {
    match reg.get(exe) {
        Some(v) if v == HIGH_PERF => {
            Ok(false) // 이미 고성능 (우리 것이든 사용자 것이든)
        }
        Some(_) if !written.iter().any(|w| w.eq_ignore_ascii_case(exe)) => Ok(false), // 사용자가 정한 다른 값은 그대로
        _ => {
            reg.set(exe, HIGH_PERF)?;
            if !written.iter().any(|w| w.eq_ignore_ascii_case(exe)) {
                written.push(exe.to_string());
                if written.len() > MAX_REMEMBERED {
                    written.remove(0);
                }
            }
            Ok(true)
        }
    }
}

// 끄기: 우리가 적은 것 중 지금도 우리가 적은 글자 그대로인 것만 지운다. 지운 수를 돌려준다.
pub fn apply_off(reg: &dyn Prefs, written: &mut Vec<String>) -> usize {
    let mut removed = 0;
    written.retain(|exe| {
        match reg.get(exe) {
            Some(v) if v == HIGH_PERF => {
                if reg.delete(exe).is_ok() {
                    removed += 1;
                    false
                } else {
                    true // 못 지웠으면 다음에 다시
                }
            }
            _ => false, // 이미 없거나 사용자가 바꿨다: 기억에서만 뺀다
        }
    });
    removed
}

// 게임을 켜기 직전: 설정이 켜져 있으면 이 Java를 고성능으로, 꺼져 있으면 예전에 적은 것을 지운다. 기록에 남길 말을 돌려준다.
pub fn before_launch(java: &Path, on: bool) -> Option<String> {
    let exe = java.to_string_lossy().to_string();
    if exe.is_empty() || !java.is_absolute() {
        return None;
    }
    let reg = WinPrefs;
    let mut written = load_written();
    let before = written.clone();
    let msg = if on {
        match apply_on(&reg, &mut written, &exe) {
            Ok(true) => Some("이 Java를 고성능 그래픽으로 켜도록 Windows 그래픽 설정에 적었어요.".to_string()),
            Ok(false) => None,
            Err(e) => Some(format!("알림: 고성능 그래픽 설정을 적지 못했어요 ({e}). 게임은 그대로 켜요.")),
        }
    } else {
        let n = apply_off(&reg, &mut written);
        (n > 0).then(|| format!("고성능 그래픽 설정을 지웠어요 ({n}개)."))
    };
    if written != before {
        save_written(&written);
    }
    msg
}

// ---- 그래픽 카드 목록 ----

// 그래픽 카드 이름 중 실제 화면 카드가 아닌 것 (원격·기본 드라이버·가상)
pub fn is_real_adapter(desc: &str) -> bool {
    let d = desc.to_lowercase();
    !d.is_empty()
        && !["microsoft basic", "microsoft remote", "remote display", "virtual", "parsec", "idd", "citrix", "vmware", "virtualbox", "hyper-v", "displaylink", "spacedesk"]
            .iter()
            .any(|bad| d.contains(bad))
}

// 장치 관리자의 디스플레이 어댑터 목록 (HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-…}\0000…의 DriverDesc)
pub fn adapters() -> Vec<String> {
    let mut out = vec![];
    for i in 0..16 {
        let key = format!(r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{i:04}");
        if let Some(desc) = read_hklm_string(&key, "DriverDesc") {
            if is_real_adapter(&desc) && !out.contains(&desc) {
                out.push(desc);
            }
        }
    }
    out
}

#[tauri::command]
pub async fn gpu_info() -> Value {
    let list = tauri::async_runtime::spawn_blocking(adapters).await.unwrap_or_default();
    json!({ "ok": true, "adapters": list })
}

// ---- Windows 레지스트리 ----

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_string(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let (k, n) = (wide(key), wide(name));
    let mut buf = [0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(root, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes) };
    if r != 0 {
        return None;
    }
    let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn read_hklm_string(key: &str, name: &str) -> Option<String> {
    read_string(windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE, key, name)
}

struct WinPrefs;

impl Prefs for WinPrefs {
    fn get(&self, name: &str) -> Option<String> {
        read_string(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER, PREFS_KEY, name)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
        let (k, n, v) = (wide(PREFS_KEY), wide(name), wide(value));
        // RegSetKeyValueW는 키가 없으면 만든다
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32) };
        if r == 0 {
            Ok(())
        } else {
            Err(format!("오류 {r}"))
        }
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, HKEY_CURRENT_USER};
        let (k, n) = (wide(PREFS_KEY), wide(name));
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) };
        if r == 0 || r == 2 {
            Ok(()) // 2: 이미 없음
        } else {
            Err(format!("오류 {r}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(RefCell<HashMap<String, String>>);
    impl Prefs for Fake {
        fn get(&self, name: &str) -> Option<String> {
            self.0.borrow().get(name).cloned()
        }
        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            self.0.borrow_mut().insert(name.into(), value.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<(), String> {
            self.0.borrow_mut().remove(name);
            Ok(())
        }
    }

    #[test]
    fn on_and_off_touch_only_ours() {
        let reg = Fake::default();
        reg.set(r"C:\Games\other.exe", HIGH_PERF).unwrap(); // 다른 프로그램 값
        reg.set(r"C:\Java\mine.exe", "GpuPreference=1;").unwrap(); // 사용자가 Windows에서 절전으로 정한 Java
        let mut written = vec![];
        let java = r"C:\ML\runtime\java-21\bin\java.exe";
        assert_eq!(apply_on(&reg, &mut written, java), Ok(true));
        assert_eq!(reg.get(java).as_deref(), Some(HIGH_PERF));
        assert_eq!(apply_on(&reg, &mut written, java), Ok(false)); // 두 번째는 할 일 없음
        assert_eq!(apply_on(&reg, &mut written, r"C:\Java\mine.exe"), Ok(false)); // 사용자 값은 그대로
        assert_eq!(reg.get(r"C:\Java\mine.exe").as_deref(), Some("GpuPreference=1;"));
        assert_eq!(written, vec![java.to_string()]);
        // 끄면 우리 것만 지워진다
        assert_eq!(apply_off(&reg, &mut written), 1);
        assert!(reg.get(java).is_none() && written.is_empty());
        assert_eq!(reg.get(r"C:\Games\other.exe").as_deref(), Some(HIGH_PERF));
    }

    #[test]
    fn user_changed_value_is_kept_on_off() {
        let reg = Fake::default();
        let mut written = vec![];
        let java = r"C:\ML\java.exe";
        apply_on(&reg, &mut written, java).unwrap();
        reg.set(java, "GpuPreference=1;").unwrap(); // 그 뒤 사용자가 Windows 설정에서 바꿨다
        assert_eq!(apply_off(&reg, &mut written), 0);
        assert_eq!(reg.get(java).as_deref(), Some("GpuPreference=1;"));
        assert!(written.is_empty());
    }

    #[test]
    fn adapter_filter() {
        assert!(is_real_adapter("NVIDIA GeForce RTX 4060 Laptop GPU") && is_real_adapter("Intel(R) UHD Graphics") && is_real_adapter("AMD Radeon(TM) Graphics"));
        assert!(
            !is_real_adapter("Microsoft Basic Display Adapter") && !is_real_adapter("Microsoft Remote Display Adapter") && !is_real_adapter("Parsec Virtual Display Adapter") && !is_real_adapter("")
        );
    }
}

#[cfg(test)]
mod live {
    // 이 PC의 그래픽 카드 목록 보기: cargo test live_gpu -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_gpu() {
        println!("{:?}", super::adapters());
    }
}
