// 버전 글자 규칙 (기존 renderer/version.js를 Rust로 옮김. 화면 쪽 public/legacy/version.js와 같은 규칙).
use std::cmp::Ordering;

// "v0.23.1" / "0.1.0-beta.3" 같은 글자를 "v"를 뗀 글자로 정리한다. 버전 모양이 아니면 None.
pub fn parse_version_text(text: &str) -> Option<String> {
    let re = crate::re!(r"(?i)^v?(\d{1,6}(?:\.\d{1,6}){1,3}(?:-[a-z]{1,10}(?:\.\d{1,6})?)?)$");
    re.captures(text.trim()).map(|c| c[1].to_string())
}

// 숫자 부분은 숫자로, 같은 숫자면 정식 버전이 시험판보다 새 버전이다. 시험판끼리는 "." 단위로 견준다.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let split = |v: &str| {
        let t = v.trim().trim_start_matches(['v', 'V']).to_string();
        let (core, pre) = match t.find('-') {
            Some(d) => (t[..d].to_string(), Some(t[d + 1..].to_lowercase())),
            None => (t.clone(), None),
        };
        let core: Vec<f64> = core.split('.').map(|n| n.parse::<f64>().unwrap_or(f64::NAN)).collect();
        (core, pre.map(|p| p.split('.').map(String::from).collect::<Vec<_>>()))
    };
    let (x, y) = (split(a), split(b));
    for i in 0..x.0.len().max(y.0.len()) {
        let (p, q) = (x.0.get(i).copied().unwrap_or(0.0), y.0.get(i).copied().unwrap_or(0.0));
        if p < q {
            return Ordering::Less;
        }
        if p > q {
            return Ordering::Greater;
        }
    }
    match (&x.1, &y.1) {
        (None, None) => return Ordering::Equal,
        (None, _) => return Ordering::Greater,
        (_, None) => return Ordering::Less,
        _ => {}
    }
    let (xp, yp) = (x.1.unwrap(), y.1.unwrap());
    for i in 0..xp.len().max(yp.len()) {
        let (Some(p), Some(q)) = (xp.get(i), yp.get(i)) else { return if xp.get(i).is_none() { Ordering::Less } else { Ordering::Greater } };
        let (pn, qn) = (p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty(), q.chars().all(|c| c.is_ascii_digit()) && !q.is_empty());
        if pn && qn {
            let (a, b) = (p.parse::<u64>().unwrap_or(0), q.parse::<u64>().unwrap_or(0));
            if a != b {
                return a.cmp(&b);
            }
        } else if pn != qn {
            return if pn { Ordering::Less } else { Ordering::Greater };
        } else if p != q {
            return p.cmp(q);
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_rules() {
        assert_eq!(parse_version_text("v0.1.0-beta.3").unwrap(), "0.1.0-beta.3");
        assert!(parse_version_text("latest").is_none());
        assert_eq!(compare_versions("0.23.1", "0.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("1.0", "1.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "0.1.0-beta.3"), Ordering::Greater);
        assert_eq!(compare_versions("0.1.0-beta.10", "0.1.0-beta.9"), Ordering::Greater);
    }
}
