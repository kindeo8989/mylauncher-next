// 남이 쓴 목록(버전 정보·Java 목록 등)에 적힌 "상대 파일 경로"가 안전한지 보는 한 곳.
// 통과한 글자는 base.join(글자)로 이어 붙여도 base 밖으로 나가지 못한다.
// 거부: 빈 글자, 절대 경로(/로 시작), 드라이브·UNC·역슬래시(:·\), `.`·`..`·빈 칸 조각, 제어 문자와 <>"|?*,
//       Windows 예약 이름(CON·NUL·COM1 …, 확장자가 붙어도 같다), 끝이 점이나 빈 칸인 이름.
// 폴더 구분은 / 만 쓴다. (packs::safe_rel은 모드팩용이라 \도 구분으로 받아 주고 런처 파일 이름을 따로 막는다 — 이것과 목적이 다르다)

const MAX_LEN: usize = 300;

fn bad_char(c: char) -> bool {
    c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | ':' | '\\')
}

fn reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit())
}

// 이름 한 조각 (폴더 이름이나 파일 이름)
fn part_ok(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && !part.chars().any(bad_char) && !reserved(part) && !part.ends_with('.') && !part.ends_with(' ')
}

// "a/b/c.jar" 모양의 상대 경로
pub fn is_safe_rel(p: &str) -> bool {
    !p.is_empty() && p.len() <= MAX_LEN && p.split('/').all(part_ok)
}

// 폴더 없이 파일 이름 하나만
pub fn is_safe_file_name(n: &str) -> bool {
    n.len() <= MAX_LEN && !n.contains('/') && part_ok(n)
}

// maven 좌표의 "@확장자" ("jar", "zip", "tar.gz" …)
pub fn is_safe_ext(e: &str) -> bool {
    crate::re!(r"^[A-Za-z0-9]{1,10}([._-][A-Za-z0-9]{1,10})*$").is_match(e)
}

// maven 좌표 한 칸(그룹·이름·버전·classifier): 글자·숫자와 . _ + - 만
pub fn is_safe_coord(c: &str) -> bool {
    !c.is_empty() && c.len() <= 120 && c.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '+' | '-')) && !c.contains("..") && !c.ends_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_paths() {
        for ok in ["a.jar", "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1.jar", "lib/security/default.policy", "legal/java.base/ADDITIONAL_LICENSE_INFO", "a b/c+d_e-f.jar", "내 파일/한글.txt"] {
            assert!(is_safe_rel(ok), "{ok}");
        }
        let long = "a/".repeat(200);
        for bad in [
            "",
            "/abs/x",
            "\\x",
            "C:/x",
            "C:x",
            "a:b",
            "a\\b",
            "a/../b",
            "..",
            ".",
            "a//b",
            "a/",
            "./a",
            "a/./b",
            "//host/share/x",
            "con",
            "a/NUL.txt",
            "a/com1.jar",
            "LPT9",
            "a/x.",
            "a/x ",
            "a/b ",
            "a\u{0}b",
            "a/b?c",
            "a/b*c",
            "a|b",
            "a<b",
            "CONIN$",
            "x/aux .jar",
            &long,
        ] {
            assert!(!is_safe_rel(bad), "{bad:?}");
        }
        assert!(is_safe_rel("com10.jar") && is_safe_rel("console/x") && is_safe_rel("a/communication.jar"));
    }

    #[test]
    fn names_ext_coords() {
        assert!(is_safe_file_name("client-1.12.xml") && is_safe_file_name("client-1.7.xml"));
        for bad in ["", "..", "a/b", "a\\b", "C:x", "x.", "nul", "x:y"] {
            assert!(!is_safe_file_name(bad), "{bad:?}");
        }
        for ok in ["jar", "zip", "txt", "tar.gz", "lzma", "pom"] {
            assert!(is_safe_ext(ok), "{ok}");
        }
        for bad in ["", "..", "jar/../x", "ja r", "a:b", "x\\y", "a..b", ".jar", "jar.", "aaaaaaaaaaa"] {
            assert!(!is_safe_ext(bad), "{bad:?}");
        }
        assert!(is_safe_coord("1.20.1-47.4.26") && is_safe_coord("natives-windows") && is_safe_coord("3.3.1+build.2"));
        for bad in ["", "..", "a/b", "a\\b", "a:b", "x.", "a b", "a..b"] {
            assert!(!is_safe_coord(bad), "{bad:?}");
        }
    }
}
