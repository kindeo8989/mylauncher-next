// 게임이 튕겼을 때 흔한 원인 찾기(기존 crash-hints.js)와 "문제 보고" 텍스트 파일 만들기(기존 problem-report.js).
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const GAME_LOG_BYTES: u64 = 300 * 1024;
pub const CRASH_REPORT_BYTES: u64 = 300 * 1024;
pub const LAUNCHER_ERROR_BYTES: u64 = 64 * 1024;
const KEEP_REPORTS: usize = 5;
const MAX_HINTS: usize = 3;
const MAX_MODS_SHOWN: usize = 4;

// "Mod ID: 'xxx'" 줄의 모드 이름들 (minecraft는 뺀다)
pub fn missing_mod_ids(text: &str) -> Vec<String> {
    let mut ids: Vec<String> = vec![];
    for c in crate::re!(r"Mod ID: '([A-Za-z0-9_.-]{1,64})'").captures_iter(text) {
        let id = c[1].to_string();
        if id != "minecraft" && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

// Forge 오류 보고서의 "Suspected Mods:" 아래 의심 모드 이름들
pub fn suspected_mods(text: &str) -> Vec<String> {
    let Some(m) = crate::re!(r"(?i)Suspected Mods:").find(text) else { return vec![] };
    let start = m.start();
    let line_start = text[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let head_indent = text[line_start..start].chars().count();
    let rest = &text[start..];
    let mut lines = rest.lines();
    let first = lines.next().unwrap_or("");
    let mut names = vec![];
    let same = crate::re!(r"(?i)^Suspected Mods:\s*").replace(first, "").trim().to_string();
    if !same.is_empty() {
        names.push(same);
    }
    for line in lines.take(7) {
        let indent = line.chars().count() - line.trim_start().chars().count();
        if line.trim().is_empty() || indent <= head_indent {
            break;
        }
        names.push(line.trim().to_string());
    }
    let paren = crate::re!(r"\s*\(.*$");
    names
        .into_iter()
        .filter(|n| !n.eq_ignore_ascii_case("none"))
        .map(|n| {
            let t = paren.replace(&n, "").trim().to_string();
            if t.is_empty() {
                n
            } else {
                t
            }
        })
        .collect()
}

fn list_names(names: &[String]) -> String {
    let shown = names.iter().take(MAX_MODS_SHOWN).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > MAX_MODS_SHOWN {
        format!("{shown} 외 {}개", names.len() - MAX_MODS_SHOWN)
    } else {
        shown
    }
}

pub struct CrashInfo<'a> {
    pub crash_report: Option<&'a str>,
    pub jvm_crash: Option<&'a str>,
    pub game_log: Option<&'a str>,
    pub max_ram: i64,
    pub total_ram: i64,
}

pub fn diagnose(info: &CrashInfo) -> Vec<Value> {
    let crash = info.crash_report.unwrap_or("");
    let jvm = info.jvm_crash.unwrap_or("");
    let game = info.game_log.unwrap_or("");
    let all = format!("{crash}\n{jvm}\n{game}");
    let mut hints: Vec<Value> = vec![];
    let mut add = |id: &str, title: String, advice: String| hints.push(json!({ "id": id, "title": title, "advice": advice }));

    if crate::re!(r"(?i)OutOfMemoryError|GC overhead limit|Java heap space|There is insufficient memory for the Java Runtime|Native memory allocation .* failed").is_match(&all) {
        let (total, max) = (info.total_ram, info.max_ram);
        let can_raise = total > 0 && max > 0 && max + 1024 <= total - 4096;
        add(
            "memory",
            "메모리가 부족해서 꺼진 것 같아요.".into(),
            if can_raise {
                format!("인스턴스 설정 › 메모리에서 최대 메모리를 올려 보세요. (지금 {max}MB, 이 PC는 {total}MB) 브라우저 같은 다른 프로그램을 끄는 것도 도움이 돼요.")
            } else {
                "다른 프로그램(브라우저 등)을 끄고 다시 해 보세요. 이 PC에서는 최대 메모리를 더 올리기 어려울 수 있어요.".into()
            },
        );
    }
    if crate::re!(r"(?i)DuplicateModsFoundException|Duplicate mod|duplicate mods? (found|detected)").is_match(&all) {
        add("duplicate", "같은 모드가 두 개 들어 있는 것 같아요.".into(), "인스턴스의 모드 탭에서 같은 모드 두 개 중 하나를 끄거나 지워 주세요. 보통 버전이 낮은 쪽을 빼면 돼요.".into());
    }
    if crate::re!(r"(?i)MissingModsException|Missing or unsupported mandatory dependencies|Missing mods?:").is_match(&all) {
        let missing = missing_mod_ids(&all);
        add(
            "missing-mod",
            if missing.is_empty() {
                "필요한 모드가 없거나 버전이 맞지 않아요.".into()
            } else {
                format!("필요한 모드가 없거나 버전이 맞지 않아요: {}", list_names(&missing))
            },
            "인스턴스의 모드 탭에서 빠진 모드를 받아 주세요. 모드 파일이 깨진 것 같으면 플레이 버튼 옆 ⌃ › 게임 파일 고치기를 눌러 보세요.".into(),
        );
    }
    if crate::re!(r"(?i)UnsupportedClassVersionError|compiled by a more recent version of the Java Runtime|Unsupported (class file )?major\.minor").is_match(&all) {
        add(
            "java-version",
            "Java 버전이 모드와 맞지 않는 것 같아요.".into(),
            "인스턴스 설정 › 고급 설정의 Java 버전을 \"자동\"으로 되돌려 보세요. 런처가 이 마인크래프트 버전에 맞는 Java를 골라요.".into(),
        );
    }
    let graphics_wide = crate::re!(
        r"(?i)EXCEPTION_ACCESS_VIOLATION|Problematic frame:\s*C\s+\[(ig\d|nvoglv|atio6axx|atioglxx|aticfx)|GLFW error|Pixel format not accelerated|Failed to create (the )?window|Could not create context|OpenGL (error|driver)"
    );
    if graphics_wide.is_match(&format!("{crash}\n{jvm}")) || crate::re!(r"(?i)Pixel format not accelerated|Failed to create (the )?window|Could not create context").is_match(game) {
        add("graphics", "그래픽 드라이버 문제로 꺼진 것 같아요.".into(), "그래픽 카드 드라이버를 최신으로 업데이트해 보세요. 셰이더를 쓰고 있었다면 셰이더를 끄고 다시 해 보세요.".into());
    }
    if crate::re!(r"(?i)No space left on device|not enough space on the disk|디스크 공간이 부족").is_match(&all) {
        add("disk", "디스크 공간이 부족한 것 같아요.".into(), "게임 폴더가 있는 드라이브의 남은 공간을 확보한 뒤 다시 해 보세요.".into());
    }
    if hints.is_empty() {
        let s = suspected_mods(crash);
        if !s.is_empty() {
            hints.push(json!({
                "id": "suspect-mod",
                "title": format!("이 모드가 원인일 수 있어요: {}", list_names(&s)),
                "advice": "인스턴스의 모드 탭에서 이 모드를 업데이트하거나 꺼 보세요. 계속 튕기면 이 이름과 문제 보고 파일을 모드팩 관리자에게 보내 주세요."
            }));
        }
    }
    hints.truncate(MAX_HINTS);
    hints
}

#[derive(Default, Clone)]
pub struct CrashFiles {
    pub crash_report: Option<PathBuf>,
    pub jvm_crash: Option<PathBuf>,
    pub since: Option<SystemTime>, // 이 게임을 켠 때 (없으면 게임 로그를 시각으로 거르지 않는다)
}

impl CrashFiles {
    // 이 게임이 남긴 로그인지. 로그를 쓰기 전에 꺼지면 latest.log는 지난번 게임의 것이라 원인으로 보면 안 된다.
    pub fn owns_log(&self, log: &Path) -> bool {
        let Some(started) = self.since else { return true };
        std::fs::metadata(log).and_then(|m| m.modified()).is_ok_and(|t| t >= started - CLOCK_SLACK)
    }

    pub fn read_log(&self, log: &Path) -> Option<String> {
        self.owns_log(log).then(|| read_tail(log, GAME_LOG_BYTES)).flatten()
    }
}

// 파일 시각은 2초 단위로만 적히는 디스크도 있다
const CLOCK_SLACK: std::time::Duration = std::time::Duration::from_secs(2);

// 게임을 켠 뒤(started 이후, 시계 오차 2초)에 새로 생긴 오류 파일을 찾는다.
pub fn find_crash_files(game: &Path, started: SystemTime) -> CrashFiles {
    let newest = |dir: &Path, pat: &Regex| -> Option<PathBuf> {
        let since = started - CLOCK_SLACK;
        std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter(|e| pat.is_match(&e.file_name().to_string_lossy()))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let t = m.modified().ok()?;
                (m.is_file() && t >= since).then_some((t, e.path()))
            })
            .max_by_key(|(t, _)| *t)
            .map(|(_, p)| p)
    };
    CrashFiles { crash_report: newest(&game.join("crash-reports"), crate::re!(r"(?i)^crash-.+\.txt$")), jvm_crash: newest(game, crate::re!(r"(?i)^hs_err_pid\d+\.log$")), since: Some(started) }
}

pub fn is_abnormal_exit(code: Option<i32>, crash: &CrashFiles) -> bool {
    code != Some(0) || crash.crash_report.is_some() || crash.jvm_crash.is_some()
}

// 파일 끝부분만 읽는다. 없으면 None.
pub fn read_tail(file: &Path, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(file).ok()?;
    let size = f.metadata().ok()?.len();
    let len = size.min(max);
    f.seek(SeekFrom::Start(size - len)).ok()?;
    let mut buf = vec![0; len as usize];
    f.read_exact(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).to_string();
    if size > max {
        let cut = text.find('\n').map(|i| i + 1).unwrap_or(0);
        Some(format!("... (앞부분 {}KB 생략)\n{}", ((size - max) as f64 / 1024.0).round(), &text[cut..]))
    } else {
        Some(text)
    }
}

// 보고서에 넣기 전에 비밀이 될 수 있는 글자(토큰, 사용자 폴더 경로)를 가린다.
pub fn clean_report_text(text: &str, home: Option<&str>) -> String {
    let mut out = crate::re!(r"eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").replace_all(text, "***").to_string();
    out = crate::re!(r"(?i)(--accessToken\s+)\S+").replace_all(&out, "${1}***").to_string();
    out = crate::re!(r"[A-Za-z0-9_\-+/=]{40,}").replace_all(&out, "***").to_string();
    if let Some(h) = home.filter(|h| !h.is_empty()) {
        for form in [h.to_string(), h.replace('\\', "/")] {
            out = Regex::new(&format!("(?i){}", regex::escape(&form))).unwrap().replace_all(&out, "%USERPROFILE%").to_string();
        }
    }
    out
}

pub struct ReportInfo {
    pub created_at: String,
    pub launcher_version: String,
    pub minecraft: String,
    pub forge: String,
    pub os: String,
    pub total_ram: i64,
    pub max_ram: i64,
    pub instance: String,
    pub modpack_version: Option<String>,
    pub last_exit: Option<(Option<i32>, String)>,
    pub causes: Vec<Value>,
    pub net_check: Vec<String>,
    pub mod_files: Vec<String>,
    pub launcher_lines: Vec<String>,
    pub crash_report: Option<String>,
    pub crash_report_name: Option<String>,
    pub jvm_crash: Option<String>,
    pub game_log: Option<String>,
    pub launcher_errors: Option<String>,
}

pub fn build_report(i: &ReportInfo, home: Option<&str>) -> String {
    let none = "(없음)";
    let section = |title: &str, body: Option<&str>| {
        let b = body.map(|b| b.trim_end()).filter(|b| !b.trim().is_empty()).unwrap_or(none);
        format!("\n===== {title} =====\n{b}")
    };
    let exit = match &i.last_exit {
        Some((code, at)) => format!("마지막 게임 종료: 코드 {} ({at})", code.map(|c| c.to_string()).unwrap_or("null".into())),
        None => "마지막 게임 종료: 이번 실행에서는 없음".into(),
    };
    let head = [
        "MyLauncher 문제 보고".to_string(),
        format!("만든 시각: {}", i.created_at),
        format!("런처 버전: {}", i.launcher_version),
        format!("인스턴스: {}", i.instance),
        format!("마인크래프트 {} · {}", i.minecraft, i.forge),
        format!("Windows: {}", i.os),
        format!("PC 메모리: {}MB · 게임 최대 메모리 설정: {}MB", i.total_ram, i.max_ram),
        format!("모드팩 버전: {}", i.modpack_version.as_deref().unwrap_or(none)),
        exit,
    ]
    .join("\n");
    let causes = i.causes.iter().enumerate().map(|(n, c)| format!("{}. {}\n   {}", n + 1, c["title"].as_str().unwrap_or(""), c["advice"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
    let mut parts = vec![head];
    if !causes.is_empty() {
        parts.push(section("추정 원인 (자동 분석, 틀릴 수 있어요)", Some(&causes)));
    }
    if !i.net_check.is_empty() {
        parts.push(section("연결 진단 (런처를 켠 뒤 마지막 확인)", Some(&i.net_check.join("\n"))));
    }
    parts.push(section(&format!("mods 폴더 ({}개)", i.mod_files.len()), Some(&i.mod_files.join("\n"))));
    parts.push(section("런처 로그 (최근)", Some(&i.launcher_lines.join("\n"))));
    let crash_title = match &i.crash_report_name {
        Some(n) => format!("오류 보고서 ({n})"),
        None => "오류 보고서".into(),
    };
    parts.push(section(&crash_title, i.crash_report.as_deref()));
    parts.push(section("Java 오류 기록 (hs_err)", i.jvm_crash.as_deref()));
    parts.push(section("게임 로그 (latest.log 끝부분)", i.game_log.as_deref()));
    parts.push(section("런처 오류 기록 (launcher.log 끝부분)", i.launcher_errors.as_deref()));
    clean_report_text(&parts.join("\n"), home)
}

// 보고서를 저장하고 경로를 돌려준다. 예전 보고서는 최근 5개만 남긴다. BOM: 메모장에서 한글이 깨지지 않게.
pub fn save_report(dir: &Path, text: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("problem-report-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    std::fs::write(&file, format!("\u{feff}{text}")).map_err(|e| e.to_string())?;
    let pat = crate::re!(r"^problem-report-\d{8}-\d{6}\.txt$");
    let mut names: Vec<String> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| pat.is_match(n)).collect();
    names.sort();
    names.reverse();
    for n in names.into_iter().skip(KEEP_REPORTS) {
        let _ = std::fs::remove_file(dir.join(n));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_common_causes() {
        let h = diagnose(&CrashInfo { crash_report: Some("java.lang.OutOfMemoryError: Java heap space"), jvm_crash: None, game_log: None, max_ram: 4096, total_ram: 16384 });
        assert_eq!(h[0]["id"], "memory");
        let h = diagnose(&CrashInfo {
            crash_report: Some("Missing or unsupported mandatory dependencies:\n Mod ID: 'jei', Requested by: 'x'\n Mod ID: 'minecraft'"),
            jvm_crash: None,
            game_log: None,
            max_ram: 0,
            total_ram: 0,
        });
        assert!(h[0]["title"].as_str().unwrap().contains("jei"));
        let h = diagnose(&CrashInfo { crash_report: Some("\tSuspected Mods: \n\t\tCreate (create)\n\tStacktrace:"), jvm_crash: None, game_log: None, max_ram: 0, total_ram: 0 });
        assert!(h[0]["title"].as_str().unwrap().contains("Create"), "{h:?}");
        assert!(diagnose(&CrashInfo { crash_report: None, jvm_crash: None, game_log: Some("GLFW error 65543"), max_ram: 0, total_ram: 0 }).is_empty());
    }

    #[test]
    fn cleans_secrets_and_home() {
        let t = clean_report_text("--accessToken abc.def C:\\Users\\Kim\\x eyJa.b.c", Some("C:\\Users\\Kim"));
        assert!(t.contains("--accessToken ***"));
        assert!(t.contains("%USERPROFILE%\\x"));
        assert!(!t.contains("eyJa"));
    }

    #[test]
    fn saves_and_keeps_five() {
        let d = std::env::temp_dir().join(format!("mlw-rep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..7 {
            std::fs::write(d.join(format!("problem-report-2020010{i}-000000.txt")), "x").unwrap();
        }
        let f = save_report(&d, "본문").unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().starts_with('\u{feff}'));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 5);
        let _ = std::fs::remove_dir_all(d);
    }
}
