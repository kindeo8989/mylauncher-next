// 두 모드 목록 비교 (AF 두 인스턴스 비교 · M 바뀐 점 정리 · L 타임머신이 같이 쓴다).
// 기준은 파일 이름이 아니라 modId. modId를 못 읽은 jar는 파일 이름(끝의 .disabled를 뗀 것)으로 비교한다.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    pub file: String,
    pub mod_id: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Updated {
    pub key: String,
    pub name: String,
    pub before: ModEntry,
    pub after: ModEntry,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub added: Vec<ModEntry>,   // 뒤(after)에만 있음
    pub removed: Vec<ModEntry>, // 앞(before)에만 있음
    pub updated: Vec<Updated>,  // 둘 다 있는데 파일·버전이 다름
    pub same: usize,            // 같은 것 수
}

fn base_file(file: &str) -> &str {
    file.strip_suffix(".disabled").unwrap_or(file)
}

// 버전 글자: Forge의 ${file.jarVersion}처럼 채워지지 않은 자리는 모르는 것으로
fn known_version(v: Option<&str>) -> Option<String> {
    v.map(str::trim).filter(|v| !v.is_empty() && !v.contains("${") && !v.starts_with('@')).map(String::from)
}

// jar 정보(meta.rs)와 파일 이름으로 한 줄을 만든다
pub fn entry(file: &str, meta: &Value) -> ModEntry {
    let base = base_file(file);
    let name = meta["name"].as_str().filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| base.trim_end_matches(".jar").to_string());
    ModEntry {
        file: file.to_string(),
        mod_id: meta["modId"].as_str().filter(|id| crate::mods::meta::safe_mod_id(id)).map(|id| id.to_lowercase()),
        name,
        version: known_version(meta["version"].as_str()),
        enabled: !file.ends_with(".disabled"),
    }
}

pub fn key_of(e: &ModEntry) -> String {
    match &e.mod_id {
        Some(id) => format!("id:{id}"),
        None => format!("file:{}", base_file(&e.file).to_lowercase()),
    }
}

// 같은 modId가 한 쪽에 여러 개면(같은 모드 두 개) 첫 것만 쓴다. 그 문제는 H(모드 충돌 경고)가 따로 알린다.
fn by_key(list: &[ModEntry]) -> BTreeMap<String, &ModEntry> {
    let mut m = BTreeMap::new();
    for e in list {
        m.entry(key_of(e)).or_insert(e);
    }
    m
}

// jar 정보를 못 읽어 modId가 빈 모드(켜고 끄는 순간에 기록하면 생긴다)는 다른 쪽의 같은 파일에서 modId와 이름을 빌려 온다.
// 안 그러면 한쪽은 파일 이름, 다른 쪽은 modId로 짝지어 같은 모드가 "생김"과 "빠짐"에 둘 다 나온다.
fn fill(list: &[ModEntry], other: &[ModEntry]) -> Vec<ModEntry> {
    let known: BTreeMap<String, &ModEntry> = other.iter().filter(|e| e.mod_id.is_some()).map(|e| (base_file(&e.file).to_lowercase(), e)).collect();
    let mut out = list.to_vec();
    for e in out.iter_mut().filter(|e| e.mod_id.is_none()) {
        // 이 쪽에 같은 modId의 다른 파일이 있으면 그대로 둔다 (하나가 가려진다)
        if let Some(k) = known.get(&base_file(&e.file).to_lowercase()).filter(|k| !list.iter().any(|x| x.mod_id == k.mod_id)) {
            (e.mod_id, e.name) = (k.mod_id.clone(), k.name.clone());
        }
    }
    out
}

fn differs(a: &ModEntry, b: &ModEntry) -> bool {
    match (&a.version, &b.version) {
        (Some(x), Some(y)) => x != y,
        // 버전을 모르면 파일 이름으로 (켜고 끈 것은 같은 것으로 본다)
        _ => !base_file(&a.file).eq_ignore_ascii_case(base_file(&b.file)),
    }
}

pub fn diff(before: &[ModEntry], after: &[ModEntry]) -> Changes {
    let (before, after) = (fill(before, after), fill(after, before));
    let (a, b) = (by_key(&before), by_key(&after));
    let mut out = Changes::default();
    for (k, x) in &a {
        match b.get(k) {
            None => out.removed.push((*x).clone()),
            Some(y) if differs(x, y) => out.updated.push(Updated { key: k.clone(), name: y.name.clone(), before: (*x).clone(), after: (*y).clone() }),
            Some(_) => out.same += 1,
        }
    }
    out.added = b.iter().filter(|(k, _)| !a.contains_key(*k)).map(|(_, y)| (*y).clone()).collect();
    let by_name = |x: &ModEntry, y: &ModEntry| x.name.to_lowercase().cmp(&y.name.to_lowercase());
    out.added.sort_by(by_name);
    out.removed.sort_by(by_name);
    out.updated.sort_by(|x, y| x.name.to_lowercase().cmp(&y.name.to_lowercase()));
    out
}

// 둘 다 있는 모드 중 켜짐·꺼짐만 다른 것 (타임머신 "다른 점"에 이름을 보이려고). diff는 이것을 같은 것으로 센다.
pub fn toggled(before: &[ModEntry], after: &[ModEntry]) -> Vec<Updated> {
    let (before, after) = (fill(before, after), fill(after, before));
    let (a, b) = (by_key(&before), by_key(&after));
    let mut out: Vec<Updated> =
        a.iter().filter_map(|(k, x)| b.get(k).filter(|y| y.enabled != x.enabled).map(|y| Updated { key: k.clone(), name: y.name.clone(), before: (*x).clone(), after: (*y).clone() })).collect();
    out.sort_by(|x, y| x.name.to_lowercase().cmp(&y.name.to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn e(file: &str, id: Option<&str>, ver: Option<&str>) -> ModEntry {
        entry(file, &json!({ "modId": id, "version": ver, "name": id.map(|i| i.to_uppercase()) }))
    }

    #[test]
    fn added_removed_updated() {
        let before = vec![e("jei-15.2.0.jar", Some("jei"), Some("15.2.0")), e("create-0.5.jar", Some("create"), Some("0.5")), e("old.jar", Some("old"), Some("1"))];
        let after = vec![e("jei-15.3.0.jar", Some("jei"), Some("15.3.0")), e("create-0.5.jar.disabled", Some("create"), Some("0.5")), e("new.jar", Some("new"), Some("2"))];
        let c = diff(&before, &after);
        assert_eq!(c.added.iter().map(|m| m.file.as_str()).collect::<Vec<_>>(), vec!["new.jar"]);
        assert_eq!(c.removed.iter().map(|m| m.file.as_str()).collect::<Vec<_>>(), vec!["old.jar"]);
        assert_eq!(c.updated.len(), 1);
        assert_eq!((c.updated[0].before.version.as_deref(), c.updated[0].after.version.as_deref()), (Some("15.2.0"), Some("15.3.0")));
        assert_eq!(c.same, 1); // 끈 것은 같은 모드
        assert!(!after[1].enabled);
    }

    // 켜고 끄는 순간에 기록해 modId를 못 읽은 모드: 같은 파일이면 같은 모드로 본다 (켜짐·꺼짐만 다름)
    #[test]
    fn unread_mod_is_paired_by_file() {
        let now = vec![e("jei-15.jar.disabled", Some("jei"), Some("15"))];
        let rec = vec![e("JEI-15.jar", None, None)];
        for (x, y) in [(&now, &rec), (&rec, &now)] {
            let c = diff(x, y);
            assert_eq!((c.same, c.added.len(), c.removed.len(), c.updated.len()), (1, 0, 0, 0));
            let t = toggled(x, y);
            assert_eq!((t.len(), t[0].after.name.as_str()), (1, "JEI"));
        }
        // 다른 파일이면 짝짓지 않는다. 같은 modId가 이미 있으면 빌려 오지 않는다
        assert_eq!(diff(&now, &[e("other.jar", None, None)]).added.len(), 1);
        let two = vec![e("jei-14.jar", Some("jei"), Some("14")), e("jei-15.jar", None, None)];
        assert_eq!(diff(&two, &now).removed.len(), 1);
    }

    #[test]
    fn renamed_jar_same_mod_id() {
        // 파일 이름만 바뀌고 버전이 같으면 같은 것
        let c = diff(&[e("JEI.jar", Some("jei"), Some("15"))], &[e("jei-forge-15.jar", Some("JEI"), Some("15"))]);
        assert_eq!((c.same, c.updated.len(), c.added.len()), (1, 0, 0));
    }

    #[test]
    fn unknown_mod_id_uses_file_name() {
        let c = diff(&[e("weird.jar", None, None), e("gone.jar", None, None)], &[e("weird.jar.disabled", None, None), e("other.jar", None, None)]);
        assert_eq!(c.same, 1);
        assert_eq!((c.added.len(), c.removed.len()), (1, 1));
        // ${file.jarVersion}는 모르는 버전 → 파일 이름으로 비교
        let c = diff(&[e("a-1.jar", Some("a"), Some("${file.jarVersion}"))], &[e("a-2.jar", Some("a"), Some("${file.jarVersion}"))]);
        assert_eq!(c.updated.len(), 1);
        let c = diff(&[e("a-1.jar", Some("a"), Some("${file.jarVersion}"))], &[e("a-1.jar", Some("a"), Some("${file.jarVersion}"))]);
        assert_eq!(c.same, 1);
    }

    #[test]
    fn toggled_lists_only_on_off_changes() {
        let now = vec![e("apple.jar.disabled", Some("appleskin"), Some("2.5")), e("jei.jar", Some("jei"), Some("15")), e("weird.jar", None, None)];
        let then = vec![e("apple.jar", Some("appleskin"), Some("2.5")), e("jei.jar", Some("jei"), Some("15")), e("weird.jar.disabled", None, None), e("new.jar", Some("new"), None)];
        let t = toggled(&now, &then);
        assert_eq!(t.iter().map(|u| (u.key.as_str(), u.after.enabled)).collect::<Vec<_>>(), vec![("id:appleskin", true), ("file:weird.jar", false)]);
    }
}
