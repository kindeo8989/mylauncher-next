// 싱글 월드 친구에게 열기 (AE): e4mc 모드를 사용자가 누를 때만 넣고/끈다. 게임에서 "LAN에 열기"를 하면
// e4mc가 로그에 "Domain assigned: xxx.e4mc.link"를 남기고, 런처가 그 주소를 찾아 화면에 [복사]로 알린다.
// e4mc는 다른 회사의 중계 서버를 거치므로 처음 한 번 동의(설정 e4mcAgreed)를 받은 뒤에만 넣는다.
// 친구 쪽은 e4mc가 없어도 된다 (같은 마인크래프트 버전·모드만 있으면 그 주소로 접속).
use super::list::local_mod_name;
use super::modrinth_find::{self as mr, fail, Kind};
use crate::core::paths;
use crate::core::version::compare_versions;
use crate::game::download;
use crate::game::instance;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const PROJECT: &str = "qANg5Jrr"; // Modrinth의 e4mc
const MOD_ID: &str = "e4mc";
const OLD_MOD_ID: &str = "e4mc_minecraft"; // 옛 e4mc (1.20.1용 4.x 등)
const DOMAIN_MARK: &str = "Domain assigned: ";

fn mods_dir(id: &str) -> Result<PathBuf, String> {
    let inst = instance::read(id).ok_or("인스턴스를 찾지 못했어요.")?;
    if mr::loaders_of(&inst.loader).is_none() || crate::game::server::paper::is_plugin_loader(&inst.loader) {
        return Err("모드 로더가 있는 인스턴스에서만 쓸 수 있어요.".into());
    }
    Ok(crate::game::server::content::mods_dir(&inst.id))
}

// mods 폴더의 e4mc 파일들 (켜 둔 것·꺼 둔 것). 모드 정보(modId)로 보고, 아직 안 읽은 파일은 이름으로 본다.
fn e4mc_files(id: &str, dir: &Path) -> Vec<String> {
    let cache = paths::user_data().join("mod-meta").join(format!("{id}.json"));
    let (meta, _) = crate::mods::meta::cached_mod_meta(dir, &cache);
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| local_mod_name(n).is_some())
        .filter(|n| meta[n.as_str()]["modId"].as_str().map_or_else(|| is_e4mc_name(n), |m| m == MOD_ID || m == OLD_MOD_ID))
        .collect();
    out.sort();
    out
}

// 모두 꺼져 있을 때 켤 하나: 새 modId가 옛 것보다 새것이고, 같은 modId면 버전이 높은 것. 여러 개일 때만 jar를 열어 본다.
fn newest<'a>(dir: &Path, files: &'a [String]) -> Option<&'a String> {
    if files.len() < 2 {
        return files.first();
    }
    let mut keyed: Vec<(bool, String, &String)> = files
        .iter()
        .map(|f| {
            let m = crate::mods::meta::read_jar_meta(&dir.join(f)).unwrap_or_default();
            (m["modId"] == MOD_ID, m["version"].as_str().unwrap_or_default().to_string(), f)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| compare_versions(&a.1, &b.1)));
    keyed.pop().map(|k| k.2)
}

fn is_e4mc_name(file: &str) -> bool {
    let f = file.to_lowercase();
    f.starts_with("e4mc_minecraft-") || f.starts_with("e4mc-")
}

// 돌려주는 값: { ok, installed, enabled }
#[tauri::command]
pub async fn inst_e4mc_status(id: String) -> Value {
    let dir = match mods_dir(&id) {
        Ok(d) => d,
        Err(_) => return json!({ "ok": true, "supported": false, "installed": false, "enabled": false }),
    };
    let files = tauri::async_runtime::spawn_blocking(move || e4mc_files(&id, &dir)).await.unwrap_or_default();
    let enabled = files.iter().any(|f| !f.ends_with(".disabled"));
    json!({ "ok": true, "supported": true, "installed": !files.is_empty(), "enabled": enabled })
}

// 켜기: 꺼 둔 e4mc가 있으면 다시 켜고, 없으면 Modrinth에서 이 버전·로더에 맞는 것을 받는다 (sha1 확인).
// 동의 전이면 { ok: false, needConsent: true }. 맞는 버전이 없으면 { ok: false, unsupported: true, error }.
#[tauri::command]
pub async fn inst_e4mc_enable(id: String) -> Value {
    if crate::game::settings::load()["e4mcAgreed"] != true {
        return json!({ "ok": false, "needConsent": true });
    }
    let dir = match mods_dir(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    // 받기가 끝날 때까지 이 인스턴스를 잡는다 (그 사이 [플레이]가 눌리지 않게)
    let Ok(_lock) = crate::game::lock_instance(&id) else { return fail("이 인스턴스의 게임이 켜져 있거나 받는 중이에요. 게임을 끈 뒤 해 주세요.") };
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let (id2, dir2) = (id.clone(), dir.clone());
    let files = tauri::async_runtime::spawn_blocking(move || e4mc_files(&id2, &dir2)).await.unwrap_or_default();
    if let Some(on) = files.iter().find(|f| !f.ends_with(".disabled")) {
        return json!({ "ok": true, "file": on });
    }
    // 꺼 둔 것이 있으면 이름만 되돌린다 (두 벌이면 새것 하나만, 나머지는 그대로 둔다)
    let dir2 = dir.clone();
    let off = tauri::async_runtime::spawn_blocking(move || newest(&dir2, &files).cloned()).await.unwrap_or_default();
    if let Some(off) = off {
        let on = off.trim_end_matches(".disabled").to_string();
        if dir.join(&on).exists() {
            return fail("같은 이름의 파일이 이미 있어요.");
        }
        return match std::fs::rename(dir.join(&off), dir.join(&on)) {
            Ok(()) => json!({ "ok": true, "file": on }),
            Err(e) => fail(format!("켜지 못했어요. ({e})")),
        };
    }
    let loaders = mr::loaders_of(&inst.loader).unwrap_or_default();
    let list = match mr::versions_for(PROJECT, &inst.mc_version, &loaders).await {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    // 정식판을 먼저, 없으면 가장 새 것
    let Some(v) = list.iter().find(|v| v["version_type"] == "release").or(list.first()) else {
        return json!({ "ok": false, "unsupported": true, "error": format!("마인크래프트 {} · {}에 맞는 e4mc가 없어요.", inst.mc_version, inst.loader) });
    };
    let (name, file) = match mr::pick_file(v, &dir, Kind::Mod) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if dir.join(&name).exists() {
        return fail("같은 이름의 파일이 이미 있어요.");
    }
    let _ = std::fs::create_dir_all(&dir);
    match download::download_soon(vec![file], "e4mc 받는 중", tokio_util::sync::CancellationToken::new(), &|_| {}).await {
        Ok(()) => json!({ "ok": true, "file": name }),
        Err(e) => fail(e),
    }
}

// 끄기: e4mc 파일을 지우지 않고 .disabled로 꺼 둔다
#[tauri::command]
pub async fn inst_e4mc_disable(id: String) -> Value {
    let dir = match mods_dir(&id) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    if crate::game::is_busy(&id) {
        return fail("이 인스턴스의 게임이 켜져 있거나 받는 중이에요. 게임을 끈 뒤 해 주세요.");
    }
    let id2 = id.clone();
    let dir2 = dir.clone();
    let files = tauri::async_runtime::spawn_blocking(move || e4mc_files(&id2, &dir2)).await.unwrap_or_default();
    for f in files.iter().filter(|f| !f.ends_with(".disabled")) {
        let off = format!("{f}.disabled");
        if dir.join(&off).exists() {
            let _ = crate::core::system::move_to_trash(&dir.join(&off)); // 예전에 꺼 둔 같은 파일은 휴지통으로
        }
        if let Err(e) = std::fs::rename(dir.join(f), dir.join(&off)) {
            return fail(format!("끄지 못했어요. ({e})"));
        }
    }
    json!({ "ok": true })
}

// 게임 로그 한 줄에서 e4mc 주소를 찾는다. *.e4mc.link만 믿고 다른 주소는 무시한다.
// 로그 글이 바로 DOMAIN_MARK로 시작할 때만: 채팅("[CHAT] <이름> …", 월드를 연 사람의 로그에는 "<이름> …")에 누가 같은 말을 써도 속지 않는다.
// 앞에 올 수 있는 것: Forge의 "[시각] [스레드/INFO] [e4mc/]: "(색 글자가 붙기도 한다), "(e4mc) ", 마인크래프트 기본 설정의 XML(<log4j:Message><![CDATA[)
pub fn domain_in(line: &str) -> Option<String> {
    let head = crate::re!(r"^(?:\x1b\[[0-9;]*m)*(?:\s*<log4j:Message><!\[CDATA\[|(?:\[[^\]]*\] ?)+(?::|\([^)]*\)) ?)Domain assigned: ").find(line)?;
    let rest = &line[head.end()..];
    let d: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-').collect::<String>().to_lowercase();
    let host = d.strip_suffix(".e4mc.link")?;
    let ok = !host.is_empty() && d.len() <= 253 && host.split('.').all(|p| !p.is_empty() && p.len() <= 63 && !p.starts_with('-') && !p.ends_with('-'));
    ok.then_some(d)
}

// 게임 로그를 읽는 곳(game/watch.rs)이 줄마다 부른다. 찾으면 화면에 알린다.
pub fn watch_line(app: &AppHandle, id: &str, name: &str, line: &str) {
    if !line.contains(DOMAIN_MARK) {
        return;
    }
    if let Some(domain) = domain_in(line) {
        let _ = app.emit("game:e4mc-domain", json!({ "id": id, "instance": name, "domain": domain }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_domain_only_from_e4mc() {
        assert_eq!(domain_in("[12:00:01] [e4mc-quiclime/INFO] (e4mc) Domain assigned: brave-cat.au.e4mc.link").as_deref(), Some("brave-cat.au.e4mc.link"));
        assert_eq!(domain_in("[12:00:01] [Netty/INFO] [e4mc/]: Domain assigned: ABC-1.e4mc.link, more").as_deref(), Some("abc-1.e4mc.link"));
        // 다른 도메인·흉내 낸 주소는 무시
        assert_eq!(domain_in("Domain assigned: evil.example.com"), None);
        assert_eq!(domain_in("Domain assigned: e4mc.link.evil.com"), None);
        assert_eq!(domain_in("Domain assigned: .e4mc.link"), None);
        assert_eq!(domain_in("Domain assigned: -x.e4mc.link"), None);
        assert_eq!(domain_in("hello world"), None);
        // 로더마다 다른 로그 모양
        for ok in [
            "[12:00:01] [Render thread/INFO]: Domain assigned: a.e4mc.link",
            "\x1b[32m[12:00:01] [Netty/INFO] [e4mc/]: Domain assigned: a.e4mc.link\x1b[m",
            "  <log4j:Message><![CDATA[Domain assigned: a.e4mc.link]]></log4j:Message>",
        ] {
            assert_eq!(domain_in(ok).as_deref(), Some("a.e4mc.link"), "{ok}");
        }
        // 채팅에 쓴 것은 무시
        for chat in [
            "[12:00:01] [Render thread/INFO]: [CHAT] <b> Domain assigned: a.e4mc.link",
            "[12:00:01] [Render thread/INFO]: [System] [CHAT] Domain assigned: a.e4mc.link",
            "[12:00:01] [Server thread/INFO] [minecraft/MinecraftServer]: <b> Domain assigned: a.e4mc.link",
            "[12:00:01] [Server thread/INFO]: [Not Secure] <b> ]: Domain assigned: a.e4mc.link",
            "[12:00:01] [Server thread/INFO] (Minecraft) <b> (e4mc) Domain assigned: a.e4mc.link",
            "  <log4j:Message><![CDATA[[CHAT] <b> Domain assigned: a.e4mc.link]]></log4j:Message>",
            "  <log4j:Message><![CDATA[<b> <log4j:Message><![CDATA[Domain assigned: a.e4mc.link]]></log4j:Message>",
            "Domain assigned: a.e4mc.link",
        ] {
            assert_eq!(domain_in(chat), None, "{chat}");
        }
    }

    // 실제 Modrinth: cargo test live_e4mc -- --ignored --nocapture (임시 폴더에만 받는다)
    #[tokio::test]
    #[ignore]
    async fn live_e4mc_versions() {
        for (mc, loader, want) in [("1.20.1", "forge", true), ("1.21.1", "forge", false), ("1.21.1", "neoforge", true), ("1.21.1", "fabric", true)] {
            let list = mr::versions_for(PROJECT, mc, &mr::loaders_of(loader).unwrap()).await.unwrap();
            let v = list.iter().find(|v| v["version_type"] == "release").or(list.first());
            println!("{mc} {loader}: {}", v.map(|v| v["version_number"].to_string()).unwrap_or("없음".into()));
            assert_eq!(v.is_some(), want, "{mc} {loader}");
        }
        let dir = std::env::temp_dir().join(format!("mlw-e4mc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let list = mr::versions_for(PROJECT, "1.20.1", &["forge"]).await.unwrap();
        let (name, f) = mr::pick_file(&list[0], &dir, Kind::Mod).unwrap();
        download::download_all(vec![f], "e4mc", true, tokio_util::sync::CancellationToken::new(), &|_| {}).await.unwrap();
        println!("받은 파일: {name}");
        assert!(is_e4mc_name(&name));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 작은 가짜 모드 jar. forge면 mods.toml, 아니면 fabric.mod.json
    fn jar(dir: &Path, name: &str, forge: bool, id: &str, version: &str) {
        use std::io::Write;
        let (entry, text) =
            if forge { ("META-INF/mods.toml", format!("[[mods]]\nmodId=\"{id}\"\nversion=\"{version}\"\n")) } else { ("fabric.mod.json", json!({ "id": id, "version": version }).to_string()) };
        let mut z = zip::ZipWriter::new(std::fs::File::create(dir.join(name)).unwrap());
        z.start_file(entry, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    fn temp_mods(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mlw-e4mc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn old_and_new_mod_id_are_both_e4mc() {
        for forge in [false, true] {
            let key = format!("e4mc-test-{}-{forge}", std::process::id());
            let dir = temp_mods(&format!("files-{forge}"));
            jar(&dir, "old.jar", forge, "e4mc_minecraft", "4.0.1");
            jar(&dir, "new.jar.disabled", forge, "e4mc", "6.2.3");
            jar(&dir, "e4mc-addon.jar", forge, "other", "1.0"); // 이름만 비슷한 다른 모드
            let cache = paths::user_data().join("mod-meta").join(format!("{key}.json"));
            crate::mods::meta::load_mod_meta(&dir, &cache);
            std::fs::write(dir.join("e4mc-unread.jar"), "x").unwrap(); // 아직 안 읽은 파일은 이름으로
            assert_eq!(e4mc_files(&key, &dir), ["e4mc-unread.jar", "new.jar.disabled", "old.jar"], "forge={forge}");
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_file(&cache);
        }
    }

    #[test]
    fn turns_on_the_newest_one() {
        for forge in [false, true] {
            let dir = temp_mods(&format!("pick-{forge}"));
            // 이름순 첫 번째가 옛 것
            jar(&dir, "a.jar.disabled", forge, "e4mc_minecraft", "4.0.1");
            jar(&dir, "b.jar.disabled", forge, "e4mc", "6.2.3");
            jar(&dir, "c.jar.disabled", forge, "e4mc", "6.10.0");
            jar(&dir, "d.jar.disabled", forge, "e4mc", "6.9.0");
            // Forge jar는 버전 칸이 자리표시(${file.jarVersion})인 일이 있다: 그래도 새 modId가 이긴다
            jar(&dir, "e.jar.disabled", forge, "e4mc_minecraft", "9.0");
            jar(&dir, "f.jar.disabled", forge, "e4mc", "${file.jarVersion}");
            let pick = |names: &[&str]| newest(&dir, &names.iter().map(|n| n.to_string()).collect::<Vec<_>>()).cloned();
            assert_eq!(pick(&["a.jar.disabled", "b.jar.disabled"]).as_deref(), Some("b.jar.disabled"), "forge={forge}");
            assert_eq!(pick(&["b.jar.disabled", "c.jar.disabled", "d.jar.disabled"]).as_deref(), Some("c.jar.disabled"), "forge={forge}");
            assert_eq!(pick(&["e.jar.disabled", "f.jar.disabled"]).as_deref(), Some("f.jar.disabled"), "forge={forge}");
            assert_eq!(pick(&["a.jar.disabled"]).as_deref(), Some("a.jar.disabled"));
            assert_eq!(pick(&[]), None);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn e4mc_names() {
        assert!(is_e4mc_name("e4mc_minecraft-fabric-6.2.3.jar"));
        assert!(is_e4mc_name("E4MC-5.0.jar.disabled"));
        assert!(!is_e4mc_name("jei-1.jar"));
    }
}
