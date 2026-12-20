// Java가 튕길 때 인스턴스 폴더에 만드는 hs_err_pid*.log에는 실행 명령 전체가 적혀서 로그인 토큰(--accessToken)이 남을 수 있다.
// 폴더째 남에게 보내거나 파일을 열어 보여 주기 전에 토큰을 *** 로 가린다.
//   - 게임이 끝난 직후 (watch.rs): 이번에 켠 뒤 생긴 파일을 지금 토큰과 모양(JWT·--accessToken·--session)으로 가린다.
//   - 런처를 닫고 게임만 남긴 경우(떨어진 프로세스)는 끝을 지켜볼 수 없어서, 런처가 켜질 때 최근 파일을 훑어 모양으로 가린다.
// 글자 코드는 그대로 둔다(바이트로 읽고 쓴다). 링크는 따라가지 않고, 같은 폴더의 hs_err_pid<숫자>.log만 건드린다.
// 고친 파일은 임시 파일에 쓴 뒤 바꿔 끼우고, 수정한 시각은 그대로 둔다(가장 최근 파일을 시각으로 고르는 코드가 있어서).
use regex::bytes::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

const MAX_BYTES: u64 = 32 * 1024 * 1024; // 이보다 큰 파일은 읽지 않는다
const SWEEP_DAYS: u64 = 14;
const MASK: &[u8] = b"***";

// 토큰 모양: Microsoft 로그인 토큰은 JWT(eyJ….….…)이고, 실행 인자 --accessToken·--session 뒤에 온다
static SHAPES: LazyLock<Vec<(Regex, &'static [u8])>> = LazyLock::new(|| {
    vec![
        (Regex::new(r"(?-u)eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").unwrap(), MASK),
        (Regex::new(r"(?i-u)(--(?:accessToken|session)[ \t=]+)[\x21-\x7E]+").unwrap(), b"${1}***".as_slice()),
    ]
});

fn is_hs_err(name: &str) -> bool {
    crate::re!(r"(?i)^hs_err_pid\d+\.log$").is_match(name)
}

fn is_reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0 // 심볼릭 링크·정션
}

// 가린 내용. 바뀐 게 없으면 None. token은 8글자 이상일 때만 그대로 찾아 가린다(너무 짧은 값은 평범한 글자까지 지운다).
pub fn mask_bytes(data: &[u8], token: Option<&str>) -> Option<Vec<u8>> {
    let mut out = data.to_vec();
    if let Some(t) = token.map(str::as_bytes).filter(|t| t.len() >= 8) {
        let mut res = Vec::with_capacity(out.len());
        let mut i = 0;
        while i < out.len() {
            if out[i..].starts_with(t) {
                res.extend_from_slice(MASK);
                i += t.len();
            } else {
                res.push(out[i]);
                i += 1;
            }
        }
        out = res;
    }
    for (re, rep) in SHAPES.iter() {
        if re.is_match(&out) {
            out = re.replace_all(&out, *rep).into_owned();
        }
    }
    (out != data).then_some(out)
}

// 파일 하나. 고쳤으면 true. 읽거나 쓰지 못하면 아무것도 바꾸지 않고 false.
fn mask_file(path: &Path, token: Option<&str>) -> bool {
    let Ok(m) = std::fs::symlink_metadata(path) else { return false };
    if !m.is_file() || is_reparse(&m) || m.len() > MAX_BYTES {
        return false;
    }
    let Ok(data) = std::fs::read(path) else { return false };
    let Some(new) = mask_bytes(&data, token) else { return false };
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".mask.tmp");
    let tmp: PathBuf = path.with_file_name(tmp_name);
    let done = (|| -> std::io::Result<()> {
        std::fs::write(&tmp, &new)?;
        if let Ok(t) = m.modified() {
            std::fs::OpenOptions::new().write(true).open(&tmp)?.set_modified(t)?;
        }
        std::fs::rename(&tmp, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.is_ok()
}

// 폴더 안에서 since(시계 오차 2초) 이후에 고쳐진 hs_err_pid*.log를 가린다. 고친 파일 수를 돌려준다.
pub fn mask_dir(dir: &Path, since: SystemTime, token: Option<&str>) -> usize {
    let since = since.checked_sub(Duration::from_secs(2)).unwrap_or(since);
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .filter(|e| is_hs_err(&e.file_name().to_string_lossy()))
        .filter(|e| std::fs::symlink_metadata(e.path()).ok().and_then(|m| m.modified().ok()).is_some_and(|t| t >= since))
        .filter(|e| mask_file(&e.path(), token))
        .count()
}

// 런처가 켜질 때: 모든 인스턴스의 최근(14일) hs_err 파일을 모양으로 가린다 (뒤에서 한 번, 이미 가려진 파일은 그대로 둔다)
pub fn sweep_recent() {
    let since = SystemTime::now().checked_sub(Duration::from_secs(SWEEP_DAYS * 86_400)).unwrap_or(SystemTime::UNIX_EPOCH);
    for inst in crate::game::instance::list() {
        mask_dir(&crate::game::instance::dir_of(&inst.id), since, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 시험용 가짜 토큰 (진짜 토큰이 아니다)
    const FAKE_JWT: &str = "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJmYWtlIn0.ZmFrZS1zaWduYXR1cmU";
    const FAKE_PLAIN: &str = "fakeplaintoken1234567890";

    #[test]
    fn masks_by_value_and_by_shape() {
        let text = format!("java_command: net.Main --username Steve --accessToken {FAKE_JWT} --uuid abc\nsession --session {FAKE_PLAIN} end\nagain {FAKE_PLAIN}\nx --ACCESSTOKEN=zzz9 y");
        let out = String::from_utf8(mask_bytes(text.as_bytes(), Some(FAKE_PLAIN)).unwrap()).unwrap();
        assert!(!out.contains(FAKE_JWT) && !out.contains(FAKE_PLAIN) && !out.contains("eyJ") && !out.contains("zzz9"), "{out}");
        assert!(out.contains("--accessToken ***") && out.contains("--session ***") && out.contains("--uuid abc") && out.contains("again ***"));
        // 토큰을 모를 때(런처가 켜질 때 훑기)도 모양으로 가린다
        let out = String::from_utf8(mask_bytes(text.as_bytes(), None).unwrap()).unwrap();
        assert!(!out.contains(FAKE_JWT) && out.contains(format!("again {FAKE_PLAIN}").as_str()), "{out}"); // 값을 모르면 모양이 없는 곳은 못 가린다
        assert!(!out.contains("--accessToken eyJ") && out.contains("--session ***"));
        // 가릴 것이 없으면 None, 짧은 값은 값으로는 가리지 않는다
        assert!(mask_bytes(b"nothing here --uuid 1", None).is_none());
        assert!(mask_bytes(b"0 0 0", Some("0")).is_none());
    }

    #[test]
    fn keeps_other_encodings_byte_for_byte() {
        // CP949(한글 2바이트)와 깨진 바이트가 섞여도 나머지는 그대로
        let mut data: Vec<u8> = vec![0xC7, 0xD1, 0xB1, 0xDB, 0xFF, 0xFE, 0x80];
        data.extend_from_slice(format!(" --accessToken {FAKE_JWT} ").as_bytes());
        data.extend_from_slice(&[0xB0, 0xA1, 0x00, 0x0D, 0x0A]);
        let out = mask_bytes(&data, Some(FAKE_PLAIN)).unwrap();
        assert_eq!(&out[..7], &data[..7]);
        assert_eq!(&out[out.len() - 5..], &data[data.len() - 5..]);
        assert_eq!(&out[7..out.len() - 5], b" --accessToken *** ");
    }

    #[test]
    fn masks_only_new_hs_err_files_and_keeps_mtime() {
        let d = std::env::temp_dir().join(format!("mln-hserr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("hs_err_pid5.log")).unwrap(); // 이름만 같은 폴더는 건드리지 않는다
        let body = format!("cmd --accessToken {FAKE_JWT}\n");
        let set_time = |p: &Path, t: SystemTime| std::fs::OpenOptions::new().write(true).open(p).unwrap().set_modified(t).unwrap();
        let started = SystemTime::now() - Duration::from_secs(60);
        let (fresh, old, other, nomatch) = (d.join("hs_err_pid1.log"), d.join("hs_err_pid2.log"), d.join("notes.txt"), d.join("hs_err_pid3.log"));
        for p in [&fresh, &old, &other] {
            std::fs::write(p, &body).unwrap();
        }
        std::fs::write(&nomatch, "no secrets").unwrap();
        let fresh_time = SystemTime::now() - Duration::from_secs(10);
        set_time(&fresh, fresh_time);
        set_time(&old, started - Duration::from_secs(3600)); // 켜기 전부터 있던 파일
        assert_eq!(mask_dir(&d, started, Some(FAKE_PLAIN)), 1);
        assert!(!std::fs::read_to_string(&fresh).unwrap().contains("eyJ"));
        assert!(std::fs::read_to_string(&old).unwrap().contains(FAKE_JWT));
        assert!(std::fs::read_to_string(&other).unwrap().contains(FAKE_JWT));
        assert_eq!(std::fs::read_to_string(&nomatch).unwrap(), "no secrets");
        // 수정한 시각은 그대로, 임시 파일은 남지 않는다
        let got = std::fs::metadata(&fresh).unwrap().modified().unwrap();
        assert!(got.duration_since(fresh_time).unwrap_or_else(|e| e.duration()) < Duration::from_millis(50));
        assert!(!std::fs::read_dir(&d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));
        // 두 번째에는 바꿀 것이 없다
        assert_eq!(mask_dir(&d, started, Some(FAKE_PLAIN)), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn skips_big_files_and_links() {
        let d = std::env::temp_dir().join(format!("mln-hserr2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let big = d.join("hs_err_pid1.log");
        let mut data = format!("--accessToken {FAKE_JWT}\n").into_bytes();
        data.resize(MAX_BYTES as usize + 1, b'x');
        std::fs::write(&big, &data).unwrap();
        let recent = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(mask_dir(&d, recent, None), 0); // 너무 큰 파일은 읽지 않는다
        assert!(std::fs::read(&big).unwrap().starts_with(b"--accessToken eyJ"));
        // 링크로 된 hs_err 이름은 따라가지 않는다 (링크를 만들 권한이 없는 PC에서는 이 부분을 건너뛴다)
        let target = d.join("outside.txt");
        std::fs::write(&target, format!("--accessToken {FAKE_JWT}")).unwrap();
        if std::os::windows::fs::symlink_file(&target, d.join("hs_err_pid2.log")).is_ok() {
            assert_eq!(mask_dir(&d, recent, None), 0);
            assert!(std::fs::read_to_string(&target).unwrap().contains(FAKE_JWT));
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
