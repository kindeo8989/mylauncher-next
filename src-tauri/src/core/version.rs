// 버전 글자 규칙 (기존 renderer/version.js를 Rust로 옮김. 화면 쪽 src/lib/version.ts와 같은 규칙).
use std::cmp::Ordering;

// "v0.23.1" / "0.1.0-beta.3" 같은 글자를 "v"를 뗀 글자로 정리한다. 버전 모양이 아니면 None.
pub fn parse_version_text(text: &str) -> Option<String> {
    let re = crate::re!(r"(?i)^v?(\d{1,6}(?:\.\d{1,6}){1,3}(?:-[a-z]{1,10}(?:\.\d{1,6})?)?)$");
    re.captures(text.trim()).map(|c| c[1].to_string())
}

// 점 사이 한 칸을 (숫자, 글자) 짝으로 쪼갠다: "3a" → (3,"a"), "beta10" → (0,"beta")(10,""). 숫자 없이 시작하면 0으로 본다.
fn part_key(part: &str) -> Vec<(u64, String)> {
    let mut out = vec![];
    let mut rest = part;
    loop {
        let (num, tail) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
        let (text, next) = tail.split_at(tail.find(|c: char| c.is_ascii_digit()).unwrap_or(tail.len()));
        out.push((if num.is_empty() { 0 } else { num.parse().unwrap_or(u64::MAX) }, text.to_string()));
        if next.is_empty() {
            return out;
        }
        rest = next;
    }
}

// 숫자 부분은 숫자로, 같은 숫자면 정식 버전이 시험판보다 새 버전이다. 시험판끼리는 "." 단위로 견준다.
// 모드 버전도 견준다: 글자가 섞인 칸은 part_key로(0.5.1.f > 0.5.1.b), "+" 뒤("0.5.3+1.20.1"의 마인크래프트 버전 등)는 보지 않는다.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let split = |v: &str| {
        let t = v.trim().trim_start_matches(['v', 'V']).to_lowercase();
        let t = t.split('+').next().unwrap_or("");
        let (core, pre) = t.split_once('-').map_or((t, None), |(c, p)| (c, Some(p)));
        (core.split('.').map(part_key).collect::<Vec<_>>(), pre.map(|p| p.split('.').map(String::from).collect::<Vec<_>>()))
    };
    let (x, y) = (split(a), split(b));
    for i in 0..x.0.len().max(y.0.len()) {
        let part = |v: &[Vec<(u64, String)>]| v.get(i).cloned().unwrap_or_else(|| part_key("0"));
        let o = part(&x.0).cmp(&part(&y.0));
        if o != Ordering::Equal {
            return o;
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
        if pn != qn {
            return if pn { Ordering::Less } else { Ordering::Greater };
        }
        let o = part_key(p).cmp(&part_key(q));
        if o != Ordering::Equal {
            return o;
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

    // 모드 버전 모양들을 옛 것부터 적은 줄. 모든 짝이 이 순서대로여야 한다 (화면 쪽 시험과 같은 줄)
    #[test]
    fn mod_versions_have_one_order() {
        let list = [
            "0.5.1",
            "0.5.1.b",
            "0.5.1.f",
            "0.5.3-beta9+mc1.20.1",
            "0.5.3-beta10+mc1.20.1",
            "0.5.3+1.20.1",
            "0.5.3a",
            "0.5.10+1.20.1",
            "0.6.0+mc1.20.1-forge",
            "1.20.1-0.5.3",
            "1.20.1-0.5.10",
            "1.20.1-99-FORGE",
            "1.20.1-446-FORGE",
        ];
        let mut wrong = vec![];
        for (i, a) in list.iter().enumerate() {
            for (j, b) in list.iter().enumerate() {
                if compare_versions(a, b) != i.cmp(&j) {
                    wrong.push(format!("{a} ~ {b} = {:?}", compare_versions(a, b)));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        // "+" 뒤(어느 마인크래프트용인지·빌드 번호)만 다르면 어느 쪽이 새것인지 모른다
        assert_eq!(compare_versions("0.5.3+1.20.4", "0.5.3+1.20.1"), Ordering::Equal);
        assert_eq!(compare_versions("0.5.3+mc1.20.1-forge", "0.5.3"), Ordering::Equal);
    }
}
