// 모드팩 받기: Modrinth·CurseForge에서 찾아 설치하거나, 받아 둔 파일(.mrpack, CurseForge zip)을 불러온다.
// 모드팩 하나가 인스턴스 하나가 된다. 어디서 받았는지(source)를 인스턴스에 적어 두고, 나중에 모드팩 업데이트를 따로 확인한다.
// 모드는 내 컴퓨터에서 실행되는 프로그램이라 검사를 한다:
//  - 받는 주소는 https의 정해진 서버만 (Modrinth 규격의 허용 목록, CurseForge CDN)
//  - 파일 경로는 인스턴스 폴더 밖으로 나갈 수 없다 (.., 절대 경로, 드라이브 글자 거부)
//  - 지문(sha1)이 있으면 받은 뒤 확인한다
// CurseForge는 API 열쇠가 필요하다. 만든 사람이 외부 받기를 막아 둔 파일은 blocked.rs의 방법으로 받고, 안 되면 "직접 받을 파일"로 알려 준다.
pub mod blocked;
pub mod checker;
pub mod curseforge;
pub mod detail;
mod ftb;
mod github;
pub mod import_local;
pub mod invite;
#[cfg(test)]
mod live_download;
pub mod manual;
pub mod modrinth;
mod owned;
mod received;
mod retry;
pub(crate) mod same;
pub mod share;
mod together;
pub mod unfinished;

use crate::core::{jsonfile, logbus, paths, system};
use crate::game::control::{self, RunControl};
use crate::game::download::{self, DlFile};
use crate::game::instance::{self, PackSource};
use futures_util::{future::BoxFuture, stream, StreamExt};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

mod types;
pub use types::*;
mod run;
use run::*;
mod browse;
#[cfg(test)]
mod run_tests;
pub use browse::*;
mod commands;
pub use commands::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // A8: 받기 전에 "새로 받을 파일"만 적어 둔다 (이미 있던 사용자 파일은 적지 않고, 기록이 없던 설치에는 새로 만들지 않는다)
    #[test]
    fn pending_marks_only_files_we_will_create() {
        let d = std::env::temp_dir().join(format!("mlw-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::write(d.join("mods").join("mine.jar"), b"user").unwrap(); // 사용자가 직접 넣어 둔 파일 (이름이 새 버전과 같다)
        let v2: Vec<String> = ["mods/a-2.jar", "mods/mine.jar", "mods/../bad.jar"].iter().map(|s| s.to_string()).collect();
        // 기록 파일이 없으면 만들지 않는다
        assert!(mark_pending(&d, &v2).unwrap().is_empty());
        assert!(!d.join(TRACK_FILE).exists());
        jsonfile::write_json(&d.join(TRACK_FILE), &json!({ "files": ["mods/a-1.jar"], "checker": ["mods/c.jar"] }), false).unwrap();
        let p = mark_pending(&d, &v2).unwrap();
        assert_eq!(p, vec!["mods/a-2.jar"]);
        assert_eq!(read_tracked(&d), vec!["mods/a-1.jar"]); // 설치된 버전 목록은 그대로
        assert_eq!(read_tracked_checker(&d), vec!["mods/c.jar"]);
        // 받다가 실패해서 a-2.jar가 생긴 뒤 v3로 가도 앞의 적어 둔 것이 남고, 새 것이 더해진다
        std::fs::write(d.join("mods").join("a-2.jar"), b"partial").unwrap();
        let p = mark_pending(&d, &["mods/a-3.jar".to_string(), "mods/a-2.jar".to_string()]).unwrap();
        assert_eq!(p, vec!["mods/a-2.jar", "mods/a-3.jar"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    // 업데이트가 중간에 멈추면 직전 상태(모드·설정·모드팩 파일 목록)로 돌아간다. 되돌리기가 실패하면 되돌리기 화면을 안내한다.
    #[test]
    fn failed_update_rolls_back_to_snapshot() {
        use crate::game::timemachine::{self, Taken};
        let root = std::env::temp_dir().join(format!("mlw-packroll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("instances").join("a");
        let w = |rel: &str, s: &str| {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), s).unwrap();
        };
        w("mods/a-1.jar", "old-a");
        w("mods/mine.jar", "mine");
        w("config/a.toml", "x=1");
        let track = serde_json::to_vec(&json!({ "files": ["mods/a-1.jar"], "checker": [] })).unwrap();
        std::fs::write(dir.join(TRACK_FILE), &track).unwrap();
        let time = match timemachine::take(&root, "a", &dir, "모드팩 업데이트 전", false, vec![]).unwrap() {
            Taken::Made(r) => r.time,
            Taken::Skipped(w) => panic!("{w}"),
        };
        // 업데이트 중간: 새 모드 일부 받음, 옛 모드 지움, 설정 덮어씀, 파일 목록 새로 씀
        mark_pending(&dir, &["mods/a-2.jar".to_string()]).unwrap();
        w("mods/a-2.jar", "partial");
        std::fs::remove_file(dir.join("mods/a-1.jar")).unwrap();
        w("config/a.toml", "x=22");
        jsonfile::write_json(&dir.join(TRACK_FILE), &json!({ "files": ["mods/a-2.jar"] }), false).unwrap();
        assert!(rollback_update(&root, &dir, time, Some(&track)).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(dir.join("mods/a-1.jar")).unwrap(), "old-a");
        assert_eq!(std::fs::read_to_string(dir.join("mods/mine.jar")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(dir.join("config/a.toml")).unwrap(), "x=1");
        assert!(!dir.join("mods/a-2.jar").exists());
        assert_eq!(read_tracked(&dir), vec!["mods/a-1.jar"]);
        assert!(read_tracked_pending(&dir).is_empty());
        // 원래 파일 목록이 없던 인스턴스: 새로 쓴 목록을 지운다
        std::fs::write(dir.join(TRACK_FILE), b"{}").unwrap();
        rollback_update(&root, &dir, time, None).unwrap();
        assert!(!dir.join(TRACK_FILE).exists());
        // 기록이 없으면 실패하고, 글이 "되돌리지 못했어요"와 되돌리기를 안내한다 (파일 목록은 건드리지 않는다)
        std::fs::write(dir.join(TRACK_FILE), b"{}").unwrap();
        let e = rollback_update(&root, &dir, time + 1, Some(&track)).unwrap_err();
        assert!(e.contains(ROLLBACK_FAILED) && e.contains("'예전 상태로'"), "{e}");
        assert_eq!(std::fs::read(dir.join(TRACK_FILE)).unwrap(), b"{}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn web_links_are_checked() {
        assert_eq!(web_link_trust("https://github.com/a/b/issues"), Some(true));
        assert_eq!(web_link_trust("https://www.youtube.com/watch?v=abcdefghijk"), Some(true));
        assert_eq!(web_link_trust("https://discord.gg/abc"), Some(false));
        for bad in [
            "http://discord.gg/abc",
            "https://user@discord.gg/",
            "https://discord.gg:8443/",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://a.localhost/",
            "https://[::1]/",
            "file:///C:/x",
            "javascript:alert(1)",
            "https://router.lan/",
            "https://nas.local/",
            "https://x.internal/",
            "https://github.com./",
            "https://0x7f.1/",
            "https://2130706433/",
            "https://192.168.0.1/",
            "https://10.0.0.1/admin",
            "https://printer.home.arpa/",
        ] {
            assert_eq!(web_link_trust(bad), None, "{bad}");
        }
        // 한글·유니코드 이름은 막지 않고 한 번 묻는다 (사이트 이름은 xn-- 모양으로 보여 속이기 어렵다)
        assert_eq!(web_link_trust("https://gıthub.com/a"), Some(false));
        assert_eq!(web_link_trust("https://한글.kr/a"), Some(false));
    }

    #[test]
    fn link_gate_asks_before_unknown_sites() {
        assert!(link_gate("https://github.com/a/b", false).is_none());
        let ask = link_gate("https://wiki.example.org/x", false).unwrap();
        assert_eq!(ask["needConfirm"], true);
        assert_eq!(ask["host"], "wiki.example.org");
        assert!(link_gate("https://wiki.example.org/x", true).is_none());
        // 확인했어도 내부 주소는 못 연다
        assert_eq!(link_gate("https://192.168.0.1/", true).unwrap()["ok"], false);
        assert_eq!(link_gate("https://router.lan/", true).unwrap()["ok"], false);
    }

    #[test]
    fn author_names_are_checked() {
        assert!(browse::safe_author("curseforge", "102312345"));
        assert!(browse::safe_author("modrinth", "hihihih-565_x"));
        for (p, who) in [("curseforge", "12a"), ("curseforge", ""), ("curseforge", "1234567890123"), ("modrinth", "a/b"), ("modrinth", "a?b=c"), ("modrinth", ".."), ("modrinth", ""), ("ftb", "1")] {
            assert!(!browse::safe_author(p, who), "{p} {who}");
        }
    }

    #[test]
    fn version_pages_filter_then_slice() {
        let list: Vec<Value> = (0..120).map(|i| json!({ "id": i.to_string(), "mc": [if i % 2 == 0 { "1.20.1" } else { "26.3" }], "loaders": ["Fabric"] })).collect();
        let (p0, total) = page_rows(list.clone(), "", "", 0);
        assert_eq!((p0.len(), total), (50, 120));
        let (p2, _) = page_rows(list.clone(), "", "", 2);
        assert_eq!((p2.len(), p2[0]["id"].as_str()), (20, Some("100")));
        let (p, total) = page_rows(list.clone(), "26.3", "fabric", 1); // 로더는 대소문자를 보지 않는다
        assert_eq!((p.len(), total, p[0]["id"].as_str()), (10, 60, Some("101")));
        assert!(page_rows(list, "", "forge", 0).0.is_empty());
        assert_eq!(page_index(u32::MAX), 10_000 * VERSION_PAGE);
    }

    #[test]
    fn search_filters_are_checked() {
        assert!(clean_filters("", "", "", &[]).is_ok());
        assert!(clean_filters("newest", "1.20.1", "fabric", &["lightweight".into(), "16x".into()]).is_ok());
        assert!(clean_filters("bogus", "", "", &[]).is_err());
        assert!(clean_filters("", "../x", "", &[]).is_err());
        assert!(clean_filters("", "", "vanilla", &[]).is_err());
        assert!(clean_filters("", "", "", &["A b".into()]).is_err());
    }

    #[test]
    fn dropped_pack_files_are_checked() {
        let dir = std::env::temp_dir().join(format!("mlw-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, ok) in [("a.zip", true), ("b.MRPACK", true), ("c.jar", false), ("d", false)] {
            let f = dir.join(name);
            std::fs::write(&f, b"x").unwrap();
            assert_eq!(is_pack_file(&f), ok, "{name}");
        }
        assert!(!is_pack_file(&dir.join("missing.zip")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_paths() {
        assert_eq!(safe_rel("mods/a.jar").unwrap(), PathBuf::from("mods").join("a.jar"));
        assert!(safe_rel("config\\x\\y.toml").is_some());
        for bad in
            ["../a", "mods/../../a", "/abs", "\\abs", "C:/x", "mods//a", "mods/.", "", "instance.json", ".mylauncher-pack.json", "mods/a?.jar", "mods/CON", "mods/nul.txt", "mods/a.", "mods/com1.jar"]
        {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        assert!(safe_rel("mods/console.jar").is_some() && safe_rel("mods/company.jar").is_some());
        // 짧은 이름(8.3)·서버 정보 파일·저장본도 막는다
        for bad in ["INSTAN~1.JSO", "mods/PROGRA~1/a.jar", "SERVER~2.JSO", "server.json", "instance.json.bak", "Instance.JSON.broken"] {
            assert!(safe_rel(bad).is_none(), "{bad}");
        }
        for ok in ["mods/name~v1.jar", "mods/Mod~1.0.2.jar", "config/a~b.toml", "mods/~1"] {
            assert!(safe_rel(ok).is_some(), "{ok}");
        }
        assert!(https_host_in("https://cdn.modrinth.com/data/a.jar", &["cdn.modrinth.com"]));
        assert!(!https_host_in("http://cdn.modrinth.com/a", &["cdn.modrinth.com"]) && !https_host_in("https://cdn.modrinth.com.evil.io/a", &["cdn.modrinth.com"]));
        assert!(!https_host_in("https://user@cdn.modrinth.com/a", &["cdn.modrinth.com"]) && !https_host_in("https://cdn.modrinth.com:444/a", &["cdn.modrinth.com"]));
    }

    #[test]
    fn update_is_as_stable_as_current() {
        let v = |id: &str, t: &str| json!({ "id": id, "type": t, "mc": ["1.20.1"], "loaders": ["fabric"] });
        let list = [v("a2", "alpha"), v("b2", "beta"), v("r2", "release"), v("a1", "alpha"), v("b1", "beta"), v("r1", "release")];
        let pick = |cur: &str| pick_update(&list, "1.20.1", "fabric", cur).map(|x| x["id"].as_str().unwrap().to_string());
        assert_eq!(pick("r1").as_deref(), Some("r2")); // 정식 → 정식만
        assert_eq!(pick("r2"), None); // 더 새 알파·베타는 알리지 않는다
        assert_eq!(pick("b1").as_deref(), Some("b2")); // 베타 → 정식·베타
        assert_eq!(pick("b2"), None);
        assert_eq!(pick("a1").as_deref(), Some("a2"));
        assert_eq!(pick("gone").as_deref(), Some("r2")); // 목록에서 사라진 버전은 정식으로 본다
                                                         // 날짜는 새것이지만 번호가 더 낮은 정식은 베타를 쓰는 사람에게 권하지 않는다. 같은 번호의 정식은 권한다
        let n = |id: &str, t: &str, num: &str| json!({ "id": id, "type": t, "number": num, "mc": ["1.20.1"], "loaders": ["fabric"] });
        let up = |num: &str| pick_update(&[n("r", "release", num), n("b", "beta", "15.0.0-beta.6")], "1.20.1", "fabric", "b").is_some();
        assert_eq!((up("14.2.0"), up("15.0.0"), up("15.0"), up("v15.1"), up("final")), (false, true, true, true, true));
    }

    #[test]
    fn update_stays_on_same_minecraft_version() {
        let list = vec![
            json!({ "id": "c", "number": "15.0", "mc": ["26.3"], "loaders": ["fabric"] }),
            json!({ "id": "b", "number": "5.5", "mc": ["1.20.1"], "loaders": ["fabric"] }),
            json!({ "id": "a", "number": "5.4", "mc": ["1.20.1"], "loaders": ["fabric"] }),
            json!({ "id": "f", "number": "5.5-forge", "mc": ["1.20.1"], "loaders": ["forge"] }),
        ];
        assert_eq!(pick_update(&list, "1.20.1", "fabric", "a").unwrap()["id"], "b"); // 26.3용은 건너뛴다
        assert!(pick_update(&list, "1.20.1", "fabric", "b").is_none()); // 이미 그 버전에서 가장 새것
        assert_eq!(pick_update(&list, "1.20.1", "forge", "x").unwrap()["id"], "f");
        assert!(pick_update(&list, "1.19.2", "fabric", "a").is_none()); // 맞는 버전이 없다
                                                                        // 로더 정보가 없는 목록(FTB 등)은 마인크래프트 버전만 본다
        assert_eq!(pick_update(&[json!({ "id": "n", "mc": ["1.20.1"], "loaders": [""] })], "1.20.1", "neoforge", "o").unwrap()["id"], "n");
    }

    #[test]
    fn prism_export() {
        let pack = json!({ "components": [{ "uid": "org.lwjgl3", "version": "3.3.1" }, { "uid": "net.minecraft", "version": "1.20.1" }, { "uid": "net.minecraftforge", "version": "47.4.20" }], "formatVersion": 1 });
        let p = parse_mmc(&pack, "Soulrend/", Some("InstanceType=OneSix\nname=Soulrend RPG\niconKey=x")).unwrap();
        assert_eq!((p.name.as_str(), p.mc.as_str(), p.loader.as_str(), p.loader_version.as_str()), ("Soulrend RPG", "1.20.1", "forge", "47.4.20"));
        assert_eq!(p.overrides, vec!["Soulrend/.minecraft/", "Soulrend/minecraft/"]);
        let v = parse_mmc(&json!({ "components": [{ "uid": "net.minecraft", "version": "1.21.1" }] }), "", None).unwrap();
        assert_eq!((v.loader.as_str(), v.name.as_str(), v.overrides[0].as_str()), ("vanilla", "불러온 인스턴스", ".minecraft/"));
        assert!(parse_mmc(&json!({ "components": [] }), "", None).is_err());
    }

    #[test]
    fn overrides_stay_inside_instance() {
        let d = std::env::temp_dir().join(format!("mln-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let zip_path = d.join("p.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, body) in [
            ("overrides/config/a.toml", "a"),
            ("overrides/../evil.txt", "x"),
            ("client-overrides/config/a.toml", "b"),
            ("overrides/instance.json", "{}"),
            ("other/skip.txt", "s"),
            ("modrinth.index.json", "{\"k\":1}"),
        ] {
            w.start_file(name, opt).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        let dest = d.join("inst");
        let n = extract_overrides(&zip_path, &["overrides/".into(), "client-overrides/".into()], &dest).unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(dest.join("config").join("a.toml")).unwrap(), "b"); // 뒤 폴더가 덮어쓴다
        assert!(!d.join("evil.txt").exists() && !dest.join("instance.json").exists() && !dest.join("skip.txt").exists());
        assert_eq!(read_zip_json(&zip_path, "modrinth.index.json").unwrap().unwrap()["k"], 1);
        assert!(read_zip_json(&zip_path, "manifest.json").unwrap().is_none());
        let _ = std::fs::remove_dir_all(d);
    }
}
