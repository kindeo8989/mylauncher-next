// 윈도우 암호화(DPAPI)로 글자를 잠그고 푼다. 이 PC의 이 윈도우 사용자만 풀 수 있다.
// 기존 Electron 런처의 safeStorage도 결국 DPAPI로 잠근 열쇠를 쓴다. 그 파일(account.bin)을 읽는 함수도 여기에 둔다.
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    LocalFree(out.pbData as _);
    v
}

pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    let input = blob(data);
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe { CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
    if ok == 0 {
        return Err("윈도우 암호화에 실패했어요.".into());
    }
    Ok(unsafe { take(out) })
}

pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    let input = blob(data);
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe { CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
    if ok == 0 {
        return Err("윈도우 암호화를 풀지 못했어요.".into());
    }
    Ok(unsafe { take(out) })
}

// 기존 Electron 런처(safeStorage)가 잠근 파일을 푼다. 열쇠는 그 앱 폴더의 "Local State"에 DPAPI로 잠겨 있고,
// 내용은 "v10" + 12바이트 nonce + AES-256-GCM 암호문이다 (Chromium OSCrypt 형식). 못 풀면 None.
pub fn decrypt_electron_safe_storage(user_data: &std::path::Path, data: &[u8]) -> Option<String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use base64::Engine;
    let local_state = std::fs::read_to_string(user_data.join("Local State")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&local_state).ok()?;
    let enc_key = base64::engine::general_purpose::STANDARD.decode(json["os_crypt"]["encrypted_key"].as_str()?).ok()?;
    let enc_key = enc_key.strip_prefix(b"DPAPI")?;
    let key = unprotect(enc_key).ok()?;
    if key.len() != 32 || data.len() < 3 + 12 + 16 || !(data.starts_with(b"v10") || data.starts_with(b"v11")) {
        return None;
    }
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).ok()?;
    let nonce = aes_gcm::Nonce::try_from(&data[3..15]).ok()?;
    let plain = cipher.decrypt(&nonce, &data[15..]).ok()?;
    String::from_utf8(plain).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        let enc = super::protect(b"hello").unwrap();
        assert_ne!(enc, b"hello");
        assert_eq!(super::unprotect(&enc).unwrap(), b"hello");
    }
}
