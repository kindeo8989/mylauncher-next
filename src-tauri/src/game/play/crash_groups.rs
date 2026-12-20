// 튕김 모아 보기 (O): 튕길 때마다 원인 줄 + 관련 modId로 지문을 만들어 같은 원인을 하나로 묶는다.
//  - 지문: 오류 보고서의 Description·첫 예외 줄·모드 쪽 첫 호출 줄(줄 번호·주소·람다 번호를 지운 것) + 의심 모드 → sha1 앞 16자
//  - 기록: <데이터 폴더>crash-groups.json (최근 50 묶음). 사용자 이름·경로는 담지 않는다 (원인 줄은 clean_report_text를 거친다).
//  - 지난번에 고친 방법: 튕긴 때의 모드 목록을 적어 두고, 같은 인스턴스가 다음에 1분 넘게 잘 돌고 꺼지면
//    그 사이 바뀐 모드(끄기·지우기·넣기·업데이트)를 그 묶음의 "고친 방법"으로 남긴다.
use crate::core::{jsonfile, paths};
use crate::mods::diff::ModEntry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::Digest;
use std::path::PathBuf;

const FILE: &str = "crash-groups.json";
const MAX_GROUPS: usize = 50;
const MAX_FIXES: usize = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Group {
    pub fp: String,
    pub title: String,     // 원인 줄 (짧게)
    pub mods: Vec<String>, // 관련 modId·모드 이름
    pub count: u32,
    pub first: String, // RFC3339
    pub last: String,
    pub instances: Vec<String>, // 인스턴스 이름 (최근 5개)
    pub fixes: Vec<String>,     // 지난번에 고친 방법 (최근 것 먼저)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pending {
    pub id: String, // 인스턴스
    pub fp: String,
    pub mods: Vec<ModEntry>, // 튕긴 때의 모드 목록
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Store {
    pub groups: Vec<Group>,
    pub pending: Vec<Pending>,
}

fn file() -> PathBuf {
    paths::user_data().join(FILE)
}

pub fn load() -> Store {
    jsonfile::read_json(&file()).unwrap_or_default()
}

fn save(s: &Store) {
    let _ = jsonfile::write_json(&file(), s, false);
}

// 줄 번호·주소·숫자 이름을 지워 같은 원인이 같은 글자가 되게 한다
pub fn normalize(line: &str) -> String {
    let mut s = line.trim().to_string();
    s = crate::re!(r"\.java:\d+\)").replace_all(&s, ".java)").to_string();
    s = crate::re!(r":\d+\)").replace_all(&s, ")").to_string();
    s = crate::re!(r"0x[0-9a-fA-F]+").replace_all(&s, "0x").to_string();
    s = crate::re!(r"@[0-9a-fA-F]{4,}").replace_all(&s, "@").to_string();
    s = crate::re!(r"\$\$Lambda\$?[0-9/]*").replace_all(&s, regex::NoExpand("$$Lambda")).to_string();
    s = crate::re!(r"\[[^\]]*\]").replace_all(&s, "").to_string(); // [Render thread/ERROR] 같은 머리
    s = crate::re!(r"\b\d{3,}\b").replace_all(&s, "#").to_string(); // pid·틱·좌표 같은 큰 숫자
    s = crate::re!(r"\s+").replace_all(&s, " ").trim().to_string();
    s.chars().take(300).collect()
}

fn is_frame(line: &str) -> bool {
    line.trim_start().starts_with("at ")
}

// 자바 기본·마인크래프트·로더 쪽 호출은 원인을 가리키지 않는다
fn boring_frame(line: &str) -> bool {
    let t = line.trim_start().trim_start_matches("at ").trim_start_matches("TRANSFORMER/").trim_start_matches("MC-BOOTSTRAP/");
    let t = t.split_once('/').filter(|(a, _)| !a.contains('.')).map(|(_, b)| b).unwrap_or(t); // "minecraft@1.20.1/net..." 앞 떼기
    [
        "java.",
        "javax.",
        "jdk.",
        "sun.",
        "net.minecraft.",
        "com.mojang.",
        "net.minecraftforge.",
        "net.neoforged.",
        "net.fabricmc.",
        "cpw.mods.",
        "org.spongepowered.",
        "com.google.",
        "org.apache.",
        "it.unimi.",
        "io.netty.",
        "org.lwjgl.",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}

#[derive(Debug, Default, PartialEq)]
pub struct Cause {
    pub fp: String,
    pub title: String,
    pub mods: Vec<String>,
}

// 원인 찾기: 오류 보고서 → JVM 오류 기록 → 게임 로그 끝 → 종료 코드
pub fn cause_of(crash_report: Option<&str>, jvm: Option<&str>, game_log: Option<&str>, code: Option<i32>) -> Cause {
    let mut parts: Vec<String> = vec![];
    let mut title = String::new();
    let mut mods: Vec<String> = vec![];
    if let Some(cr) = crash_report.filter(|t| !t.trim().is_empty()) {
        if let Some(d) = cr.lines().find_map(|l| l.trim().strip_prefix("Description:")) {
            parts.push(normalize(d));
            title = d.trim().to_string();
        }
        let lines: Vec<&str> = cr.lines().collect();
        if let Some(i) = lines.iter().position(|l| crate::re!(r"^[\w.$]+(Exception|Error)\b").is_match(l.trim())) {
            parts.push(normalize(lines[i]));
            if title.is_empty() || title.eq_ignore_ascii_case("Unexpected error") || title.contains("Exception in") {
                title = lines[i].trim().to_string();
            }
            if let Some(f) = lines[i + 1..].iter().take(40).take_while(|l| is_frame(l) || l.trim().starts_with("Caused by") || l.trim().starts_with("...")).find(|l| is_frame(l) && !boring_frame(l)) {
                parts.push(normalize(f));
            }
        }
        // Forge 모드 불러오기 실패: 보고서마다 "Failure message:" 줄이 진짜 원인이다 ("Mod a requires b 2.1 or above")
        let mut fails: Vec<&str> = lines.iter().filter_map(|l| l.trim().strip_prefix("Failure message:")).map(str::trim).collect();
        fails.sort_unstable();
        fails.dedup();
        for f in fails.iter().take(3) {
            parts.push(normalize(f));
            if let Some(c) = crate::re!(r"^Mod (\S+) requires (\S+)").captures(f) {
                mods.push(c[1].to_string());
                mods.push(c[2].to_string());
            }
        }
        if let Some(f) = fails.first().filter(|_| title.is_empty() || title.to_lowercase().contains("mod loading error")) {
            title = f.to_string();
        }
        mods.extend(lines.iter().filter_map(|l| crate::re!(r"-- Mod loading issue for: ([\w.-]+) --").captures(l)).map(|c| c[1].to_string()));
        mods.extend(crate::game::report::missing_mod_ids(cr));
        for s in crate::game::report::suspected_mods(cr) {
            mods.push(s);
        }
    } else if let Some(j) = jvm.filter(|t| !t.trim().is_empty()) {
        if let Some(i) = j.lines().position(|l| l.contains("Problematic frame:")) {
            if let Some(f) = j.lines().nth(i + 1) {
                parts.push(normalize(f.trim_start_matches('#')));
                title = format!("Java가 멈춤: {}", f.trim_start_matches('#').trim());
            }
        }
        if title.is_empty() {
            title = "Java가 멈췄어요 (hs_err)".into();
            parts.push("hs_err".into());
        }
    } else if let Some(g) = game_log {
        let tail: Vec<&str> = g.lines().rev().take(300).collect();
        if let Some(l) = tail.iter().find(|l| crate::re!(r"(?i)\b[\w.$]+(Exception|Error)\b:?").is_match(l) && !is_frame(l)) {
            parts.push(normalize(l));
            title = crate::re!(r"^\[[^\]]*\]\s*(\[[^\]]*\]\s*)*").replace(l.trim(), "").chars().take(200).collect();
        }
    }
    if parts.is_empty() {
        let c = code.map(|c| c.to_string()).unwrap_or_else(|| "없음".into());
        parts.push(format!("exit:{c}"));
        title = format!("종료 코드 {c} (원인 줄을 찾지 못함)");
    }
    mods.iter_mut().for_each(|m| *m = m.trim().to_lowercase());
    mods.sort();
    mods.dedup();
    mods.truncate(8);
    let mut h = sha1::Sha1::new();
    h.update(parts.join("\n").as_bytes());
    h.update(b"|");
    h.update(mods.join(",").as_bytes());
    let fp = hex::encode(h.finalize())[..16].to_string();
    let home = std::env::var("USERPROFILE").ok();
    let title = crate::game::report::clean_report_text(&title, home.as_deref()).chars().take(200).collect();
    Cause { fp, title, mods }
}

// 튕김 하나를 묶음에 더한다. 고친 방법이 있으면 같이 돌려준다.
pub fn record_in(s: &mut Store, c: &Cause, inst_id: &str, inst_name: &str, mods_now: Vec<ModEntry>, now: &str) -> Group {
    let g = match s.groups.iter().position(|g| g.fp == c.fp) {
        Some(i) => {
            let mut g = s.groups.remove(i);
            g.count += 1;
            g.last = now.into();
            g
        }
        None => Group { fp: c.fp.clone(), title: c.title.clone(), mods: c.mods.clone(), count: 1, first: now.into(), last: now.into(), ..Default::default() },
    };
    let mut g = g;
    g.instances.retain(|n| n != inst_name);
    g.instances.insert(0, inst_name.to_string());
    g.instances.truncate(5);
    s.groups.insert(0, g.clone());
    s.groups.truncate(MAX_GROUPS);
    s.pending.retain(|p| p.id != inst_id);
    s.pending.push(Pending { id: inst_id.into(), fp: c.fp.clone(), mods: mods_now });
    g
}

// 튕긴 때와 지금 모드를 비교해 "고친 방법" 글을 만든다
pub fn fix_text(before: &[ModEntry], after: &[ModEntry]) -> Option<String> {
    let key = crate::mods::diff::key_of;
    let mut acts: Vec<String> = vec![];
    for b in before.iter().filter(|b| b.enabled) {
        match after.iter().find(|a| key(a) == key(b)) {
            Some(a) if !a.enabled => acts.push(format!("{} 모드 끄기", b.name)),
            None => acts.push(format!("{} 모드 지우기", b.name)),
            _ => {}
        }
    }
    let c = crate::mods::diff::diff(before, after);
    acts.extend(c.updated.iter().map(|u| format!("{} 모드 업데이트", u.name)));
    acts.extend(c.added.iter().filter(|a| a.enabled).map(|a| format!("{} 모드 넣기", a.name)));
    if acts.is_empty() {
        return None;
    }
    let more = acts.len().saturating_sub(3);
    acts.truncate(3);
    Some(if more > 0 { format!("{} 외 {more}개", acts.join(", ")) } else { acts.join(", ") })
}

// 잘 돌고 꺼졌을 때: 이 인스턴스가 전에 튕겼으면 그 사이 바뀐 것을 고친 방법으로 남긴다
pub fn learn_in(s: &mut Store, inst_id: &str, mods_now: &[ModEntry]) -> bool {
    let Some(i) = s.pending.iter().position(|p| p.id == inst_id) else { return false };
    let p = s.pending.remove(i);
    let Some(text) = fix_text(&p.mods, mods_now) else { return true };
    if let Some(g) = s.groups.iter_mut().find(|g| g.fp == p.fp) {
        g.fixes.retain(|f| f != &text);
        g.fixes.insert(0, text);
        g.fixes.truncate(MAX_FIXES);
    }
    true
}

fn mods_of(id: &str) -> Vec<ModEntry> {
    crate::mods::compare::mod_entries(id, &crate::game::instance::dir_of(id).join("mods"))
}

// game/watch.rs on_exit가 부른다 (튕김)
pub fn on_crash(inst_id: &str, inst_name: &str, crash_report: Option<&str>, jvm: Option<&str>, game_log: Option<&str>, code: Option<i32>) -> Value {
    let c = cause_of(crash_report, jvm, game_log, code);
    let mut s = load();
    let g = record_in(&mut s, &c, inst_id, inst_name, mods_of(inst_id), &chrono::Utc::now().to_rfc3339());
    save(&s);
    // 이 인스턴스에 있는 관련 모드 (끄고 다시 시작 버튼용): modId나 이름이 맞는 켜진 jar
    let here: Vec<Value> = {
        let entries = mods_of(inst_id);
        g.mods
            .iter()
            .filter_map(|m| entries.iter().find(|e| e.enabled && (e.mod_id.as_deref() == Some(m.as_str()) || e.name.to_lowercase() == *m)))
            .take(2)
            .map(|e| json!({ "file": e.file, "name": e.name }))
            .collect()
    };
    json!({ "fp": g.fp, "title": g.title, "count": g.count, "fixes": g.fixes, "mods": here })
}

// 잘 끝났을 때 (1분 넘게 돌았다)
pub fn on_good_exit(inst_id: &str) {
    let mut s = load();
    if !s.pending.iter().any(|p| p.id == inst_id) {
        return;
    }
    if learn_in(&mut s, inst_id, &mods_of(inst_id)) {
        save(&s);
    }
}

#[tauri::command]
pub fn crash_groups_list() -> Value {
    json!({ "ok": true, "groups": load().groups })
}

#[tauri::command]
pub fn crash_groups_clear() -> Value {
    save(&Store::default());
    json!({ "ok": true })
}

// [이 모드 끄고 다시 시작]: 튕긴 인스턴스의 그 jar만 .disabled로 (목록에 있는 켜진 jar만)
#[tauri::command]
pub async fn crash_disable_mod(id: String, file: String) -> Value {
    if crate::game::is_busy(&id) {
        return json!({ "ok": false, "error": "게임이 켜져 있거나 받는 중이에요." });
    }
    if !mods_of(&id).iter().any(|e| e.enabled && e.file == file) {
        return json!({ "ok": false, "error": "그 모드를 찾지 못했어요." });
    }
    crate::mods::instance_mods::inst_mod_set_enabled(id, file, false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const CR1: &str = "---- Minecraft Crash Report ----\nDescription: Ticking entity\n\njava.lang.NullPointerException: Cannot invoke \"Object.toString()\" because \"x\" is null\n\tat net.minecraft.world.entity.Entity.tick(Entity.java:512)\n\tat com.example.coolmod.Thing.onTick(Thing.java:88)\n\tat java.lang.Thread.run(Thread.java:833)\n";

    fn e(id: &str, enabled: bool, v: &str) -> ModEntry {
        ModEntry { file: format!("{id}-{v}.jar{}", if enabled { "" } else { ".disabled" }), mod_id: Some(id.into()), name: id.into(), version: Some(v.into()), enabled }
    }

    #[test]
    fn same_cause_other_line_numbers() {
        let a = cause_of(Some(CR1), None, None, Some(1));
        let b = cause_of(Some(&CR1.replace("Entity.java:512", "Entity.java:530").replace("Thing.java:88", "Thing.java:91")), None, None, Some(-1));
        assert_eq!(a.fp, b.fp);
        assert_eq!(a.title, "Ticking entity");
        // 다른 원인 → 다른 지문
        let c = cause_of(Some(&CR1.replace("com.example.coolmod.Thing", "com.other.Mod")), None, None, Some(1));
        assert_ne!(a.fp, c.fp);
        let d = cause_of(None, None, None, Some(1));
        assert_ne!(a.fp, d.fp);
        assert_eq!(d.fp, cause_of(None, None, Some("just info"), Some(1)).fp);
        assert_ne!(d.fp, cause_of(None, None, None, Some(-805306369)).fp);
    }

    #[test]
    fn normalizes_noise() {
        assert_eq!(normalize("[12:00:01] [Render thread/ERROR]: at a.B.c(B.java:12) 0x7ffa12 Foo@1a2b3c"), ": at a.B.c(B.java) 0x Foo@");
        assert_eq!(normalize("x$$Lambda$1234/0x0000000801 y"), "x$$Lambdax y"); // 람다 번호·주소가 지워진다
    }

    #[test]
    fn hides_personal_paths() {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        if home.is_empty() {
            return;
        }
        let cr = format!("Description: Failed to load {home}\\AppData\\x.jar\n");
        assert!(!cause_of(Some(&cr), None, None, Some(1)).title.contains(&home));
    }

    #[test]
    fn groups_and_learns_fix() {
        let mut s = Store::default();
        let c = cause_of(Some(CR1), None, None, Some(1));
        let before = vec![e("coolmod", true, "1.0"), e("jei", true, "15"), e("old", true, "1")];
        record_in(&mut s, &c, "a", "인스턴스", before.clone(), "t1");
        let g = record_in(&mut s, &c, "a", "인스턴스", before.clone(), "t2");
        assert_eq!((g.count, s.groups.len(), s.pending.len()), (2, 1, 1));
        // 그다음 잘 돌았다: coolmod 끔, jei 업데이트, old 지움
        let after = vec![e("coolmod", false, "1.0"), e("jei", true, "16")];
        assert!(learn_in(&mut s, "a", &after));
        assert_eq!(s.groups[0].fixes, vec!["coolmod 모드 끄기, old 모드 지우기, jei 모드 업데이트".to_string()]);
        assert!(s.pending.is_empty());
        // 아무것도 안 바꾸고 잘 돌면 고친 방법은 없다
        record_in(&mut s, &c, "a", "인스턴스", after.clone(), "t3");
        assert!(learn_in(&mut s, "a", &after));
        assert_eq!(s.groups[0].fixes.len(), 1);
    }
}

// 이 PC 인스턴스들의 실제 오류 보고서를 읽기만 해서 묶어 본다 (아무것도 쓰지 않는다)
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_crash_groups() {
        let root = std::env::var("MLW_GAME_ROOT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("MyLauncher-Web"));
        crate::game::library::set_root_for_test(&root);
        let mut groups: std::collections::BTreeMap<String, (String, Vec<String>, u32)> = Default::default();
        let mut n = 0;
        // 인스턴스와 내 PC 서버(servers/*)의 crash-reports
        let mut dirs: Vec<PathBuf> = crate::game::instance::list().iter().map(|i| crate::game::instance::dir_of(&i.id).join("crash-reports")).collect();
        if let Ok(rd) = std::fs::read_dir(root.join("servers")) {
            dirs.extend(rd.flatten().map(|d| d.path().join("crash-reports")));
        }
        for d in dirs {
            let Ok(rd) = std::fs::read_dir(d) else { continue };
            for f in rd.flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".txt")) {
                let Some(text) = crate::game::report::read_tail(&f.path(), crate::game::report::CRASH_REPORT_BYTES) else { continue };
                let c = cause_of(Some(&text), None, None, Some(1));
                let g = groups.entry(c.fp.clone()).or_insert((c.title.clone(), c.mods.clone(), 0));
                g.2 += 1;
                n += 1;
            }
        }
        println!("오류 보고서 {n}개 → 묶음 {}개", groups.len());
        for (fp, (title, mods, count)) in &groups {
            println!("{count}번 · {fp} · {} · 모드 {:?}", title.chars().take(100).collect::<String>(), mods);
        }
    }
}
