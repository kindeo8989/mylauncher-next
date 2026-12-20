// 게임 실행 명령을 만들고 게임 프로세스를 띄운다.
// 게임 본체·라이브러리·에셋은 공용 폴더(meta)에서 읽고, 게임 폴더(game)는 인스턴스 폴더다.
// 새 버전(1.13+)은 버전 정보의 arguments를, 옛 버전은 minecraftArguments 한 줄을 쓴다.
use crate::core::relpath;
use crate::core::system::HiddenWindow;
use crate::game::install::{self, rules_allow};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const UTF8_JVM_ARGS: [&str; 3] = ["-Dfile.encoding=UTF-8", "-Dsun.stdout.encoding=UTF-8", "-Dsun.stderr.encoding=UTF-8"];

pub struct LaunchInput<'a> {
    pub meta: &'a Path,
    pub game: &'a Path,
    pub version_id: &'a str,
    pub name: &'a str,
    pub uuid: &'a str,
    pub access_token: &'a str,
    pub xuid: &'a str,
    pub min_mem: i64,
    pub max_mem: i64,
    pub extra_jvm: Vec<String>,
    pub width: i64,
    pub height: i64,
    pub fullscreen: bool,
    pub quick_play_multiplayer: Option<String>,
    pub quick_play_singleplayer: Option<String>, // 켜면 바로 들어갈 월드 폴더 이름 (마인크래프트 1.20+)
}

// 라이브러리 이름에서 버전을 뺀 열쇠 (같은 라이브러리가 로더와 본체에 둘 다 있으면 로더 것을 쓴다)
fn lib_key(name: &str) -> String {
    let p: Vec<&str> = name.split(':').collect();
    match p.len() {
        0..=2 => name.to_string(),
        3 => format!("{}:{}", p[0], p[1]),
        _ => format!("{}:{}:{}", p[0], p[1], p[3]),
    }
}

fn substitute(arg: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = arg.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

// 버전 정보의 arguments(jvm/game)를 rules에 맞춰 펼친다.
fn expand_args(list: &Value, features: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = vec![];
    for a in list.as_array().into_iter().flatten() {
        if let Some(s) = a.as_str() {
            out.push(s.to_string());
        } else if rules_allow(&a["rules"], features) {
            match &a["value"] {
                Value::String(s) => out.push(s.clone()),
                Value::Array(v) => out.extend(v.iter().filter_map(|x| x.as_str().map(String::from))),
                _ => {}
            }
        }
    }
    out
}

// natives 폴더 위치: versions/<id>/<id>-natives (같은 버전을 켜는 모든 인스턴스가 나눠 쓴다)
fn natives_dir(meta: &Path, version_id: &str) -> PathBuf {
    meta.join("versions").join(version_id).join(format!("{version_id}-natives"))
}

// natives(윈도우용 dll이 든 jar)를 풀어 둔다. 임시 이름에 푼 뒤 이름을 바꿔 끼워서, 풀다 멈춰도 반쯤 쓰인 dll이 제자리에 남지 않는다.
// 이미 있는 파일도 크기가 jar 안의 것과 다르면 다시 푼다. 다른 게임이 쓰는 중이라 바꿔 끼우지 못하면 있던 것을 그대로 둔다(깨뜨리지 않는다).
fn extract_natives(jars: &[PathBuf], dir: &Path) -> Result<(), String> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // 64비트·32비트·ARM용 jar에 이름이 같은 dll이 들어 있다. 목록에서 먼저 나온 것(64비트)만 쓰고 뒤의 것이 덮지 않게 한다.
    let mut taken = HashSet::new();
    for jar in jars {
        let Ok(f) = std::fs::File::open(jar) else { continue };
        let Ok(mut zip) = zip::ZipArchive::new(f) else { continue };
        for i in 0..zip.len() {
            let Ok(mut entry) = zip.by_index(i) else { continue };
            let name = entry.name().to_string();
            if entry.is_dir() || name.starts_with("META-INF") || name.contains("..") || !name.to_lowercase().ends_with(".dll") {
                continue;
            }
            let file = dir.join(Path::new(&name).file_name().unwrap_or_default());
            if !taken.insert(file.to_string_lossy().to_lowercase()) {
                continue;
            }
            if std::fs::metadata(&file).is_ok_and(|m| m.len() == entry.size()) {
                continue;
            }
            let mut tmp_name = file.file_name().unwrap_or_default().to_os_string();
            tmp_name.push(format!(".{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            let tmp = dir.join(tmp_name);
            let written = std::fs::File::create(&tmp).and_then(|mut out| std::io::copy(&mut entry, &mut out).and_then(|_| out.sync_all()));
            if let Err(e) = written {
                let _ = std::fs::remove_file(&tmp);
                return Err(e.to_string());
            }
            if let Err(e) = std::fs::rename(&tmp, &file) {
                let _ = std::fs::remove_file(&tmp);
                if !file.exists() {
                    return Err(e.to_string());
                }
                // 있던 파일이 다른 게임에 쓰이는 중이라 못 바꿈: 그대로 둔다
            }
        }
    }
    Ok(())
}

// 게임 파일 고치기(verify): 풀어 둔 dll을 지워 다음 실행 때 다시 풀게 한다. 다른 게임이 쓰는 중인 dll은 지워지지 않아 그대로 남는다.
pub fn reset_natives(meta: &Path, version_id: &str) {
    let Ok(rd) = std::fs::read_dir(natives_dir(meta, version_id)) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.ends_with(".dll") || n.ends_with(".tmp") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

// 실행 명령 인자를 만든다.
pub fn build_args(i: &LaunchInput) -> Result<Vec<String>, String> {
    let (child, parent) = install::resolved_version(i.meta, i.version_id)?;
    let get = |k: &str| if child[k].is_null() { parent[k].clone() } else { child[k].clone() };
    let main_class = get("mainClass").as_str().ok_or("실행할 클래스 정보가 없어요.")?.to_string();
    let asset_index = get("assetIndex")["id"].as_str().or(get("assets").as_str()).unwrap_or("legacy").to_string();

    // 라이브러리: 로더 것을 먼저, 같은 라이브러리면 로더 것만
    let mut seen = HashSet::new();
    let mut classpath = vec![];
    let mut natives = vec![];
    for lib in child["libraries"].as_array().into_iter().flatten().chain(parent["libraries"].as_array().into_iter().flatten()) {
        let Some(name) = lib["name"].as_str() else { continue };
        if !rules_allow(&lib["rules"], &|_| false) || !seen.insert(lib_key(name)) {
            continue;
        }
        // 옛 버전의 네이티브 파일(classifiers): 풀어 두기만 하고 실행 목록에는 넣지 않는다
        if let Some(path) = install::legacy_native(lib).and_then(|n| n["path"].as_str()) {
            if !relpath::is_safe_rel(path) {
                return Err(install::bad_path_error(path));
            }
            natives.push(i.meta.join("libraries").join(path));
        }
        if lib["natives"].is_object() && lib["downloads"]["artifact"].is_null() {
            continue; // 네이티브만 있는 옛 라이브러리
        }
        let file = install::library_file(i.meta, lib)?;
        if name.contains(":natives-windows") {
            natives.push(file.clone());
        }
        if file.exists() {
            classpath.push(file.to_string_lossy().to_string());
        }
    }
    // 게임 본체 jar. 로더 버전은 본체를 물려받는데, Forge는 실행 목록에서 "버전이름.jar"를 건너뛰도록 되어 있다(-DignoreList).
    // 그래서 공식 런처처럼 본체 jar를 로더 버전 폴더에 "<로더 버전 이름>.jar"로 복사해 쓴다.
    let own_jar = i.meta.join("versions").join(i.version_id).join(format!("{}.jar", i.version_id));
    if let Some(parent_id) = child["inheritsFrom"].as_str() {
        let parent_jar = i.meta.join("versions").join(parent_id).join(format!("{parent_id}.jar"));
        let same = std::fs::metadata(&own_jar).ok().map(|m| m.len()) == std::fs::metadata(&parent_jar).ok().map(|m| m.len());
        if !same {
            std::fs::copy(&parent_jar, &own_jar).map_err(|e| format!("게임 파일을 준비하지 못했어요. ({e})"))?;
        }
    }
    classpath.push(own_jar.to_string_lossy().to_string());
    let natives_dir = natives_dir(i.meta, i.version_id);
    extract_natives(&natives, &natives_dir)?;

    let quick_mp = i.quick_play_multiplayer.is_some();
    let quick_sp = i.quick_play_singleplayer.is_some();
    let features = move |f: &str| match f {
        "has_custom_resolution" => true,
        "is_quick_play_multiplayer" => quick_mp,
        "is_quick_play_singleplayer" => quick_sp,
        _ => false,
    };
    let mut vars: HashMap<&str, String> = HashMap::new();
    let lib_dir = i.meta.join("libraries").to_string_lossy().to_string();
    let assets = i.meta.join("assets").to_string_lossy().to_string();
    vars.insert("auth_player_name", i.name.into());
    vars.insert("version_name", i.version_id.into());
    vars.insert("game_directory", i.game.to_string_lossy().into());
    vars.insert("assets_root", assets.clone());
    vars.insert("game_assets", assets);
    vars.insert("assets_index_name", asset_index);
    vars.insert("auth_uuid", i.uuid.into());
    vars.insert("auth_access_token", i.access_token.into());
    vars.insert("auth_session", i.access_token.into());
    vars.insert("auth_xuid", i.xuid.into());
    vars.insert("clientid", String::new());
    vars.insert("user_type", "msa".into());
    vars.insert("version_type", get("type").as_str().unwrap_or("release").into());
    vars.insert("user_properties", "{}".into());
    vars.insert("resolution_width", i.width.to_string());
    vars.insert("resolution_height", i.height.to_string());
    vars.insert("quickPlaySingleplayer", i.quick_play_singleplayer.clone().unwrap_or_default());
    vars.insert("quickPlayMultiplayer", i.quick_play_multiplayer.clone().unwrap_or_default());
    vars.insert("natives_directory", natives_dir.to_string_lossy().into());
    vars.insert("launcher_name", "MyLauncher".into());
    vars.insert("launcher_version", crate::core::paths::app_version().into());
    vars.insert("library_directory", lib_dir);
    vars.insert("classpath_separator", ";".into());
    vars.insert("classpath", classpath.join(";"));

    let mut args = vec![format!("-Xms{}M", i.min_mem), format!("-Xmx{}M", i.max_mem)];
    args.extend(UTF8_JVM_ARGS.iter().map(|s| s.to_string()));
    args.extend(i.extra_jvm.iter().cloned());
    let modern = parent["arguments"].is_object() || child["arguments"].is_object();
    let jvm: Vec<String> = expand_args(&parent["arguments"]["jvm"], &features).into_iter().chain(expand_args(&child["arguments"]["jvm"], &features)).collect();
    if jvm.is_empty() {
        // 옛 버전에는 JVM 인자 목록이 없어서 기본값을 쓴다
        args.push(format!("-Djava.library.path={}", vars["natives_directory"]));
        args.push("-cp".into());
        args.push(vars["classpath"].clone());
    } else {
        args.extend(jvm.iter().map(|a| substitute(a, &vars)));
    }
    // 게임 로그 설정 (log4j)
    // 로더 버전 정보는 logging을 비우거나 `{}`로 두므로 쓸 수 있는 쪽(로더 → 본체)을 고른다. 파일이 없거나 지문이 틀린데
    // log4j가 뚫린 버전이면 말없이 빼지 않고 오류로 멈춘다 (켜기 전에 session이 먼저 다시 받지만, 여기가 마지막 방어선이다).
    if let Some(c) = install::log_config(i.meta, &child, &parent)? {
        if install::log_config_ok(&c) {
            args.push(c.arg.replace("${path}", &c.path.to_string_lossy()));
        } else if install::log4j_vulnerable(&child, &parent) {
            return Err("게임 로그 안전 설정 파일이 없거나 망가졌어요. 이 버전은 그 파일이 없으면 위험해서 게임을 켜지 않았어요.".into());
        }
    }
    args.push(main_class);
    if modern {
        for a in expand_args(&parent["arguments"]["game"], &features).into_iter().chain(expand_args(&child["arguments"]["game"], &features)) {
            args.push(substitute(&a, &vars));
        }
    } else {
        // 옛 버전: 한 줄짜리 인자 (로더가 있으면 로더 것이 본체 것을 통째로 대신한다)
        let line = get("minecraftArguments").as_str().unwrap_or("").to_string();
        args.extend(line.split_whitespace().map(|a| substitute(a, &vars)));
        args.extend(["--width".to_string(), i.width.to_string(), "--height".to_string(), i.height.to_string()]);
    }
    if i.fullscreen {
        args.push("--fullscreen".into());
    }
    Ok(args)
}

// 게임 프로세스를 띄운다. detached면 런처가 닫혀도 게임이 살아 있게 떨어진 프로세스로 시작한다.
// wrapper: Java 앞에 붙일 명령 (비어 있으면 Java를 바로 실행), env: 게임에 더 줄 환경 변수
pub fn spawn(java: &Path, game: &Path, args: &[String], detached: bool, wrapper: &[String], env: &[(String, String)]) -> Result<tokio::process::Child, String> {
    let mut cmd = match wrapper.split_first() {
        Some((prog, rest)) => {
            let mut c = tokio::process::Command::new(prog);
            c.args(rest).arg(java);
            c
        }
        None => tokio::process::Command::new(java),
    };
    cmd.args(args).current_dir(game).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).stdin(std::process::Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    if detached {
        cmd.creation_flags(0x0800_0000 | 0x0000_0200); // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    } else {
        cmd.creation_flags_hidden();
    }
    cmd.spawn().map_err(|e| format!("게임을 실행하지 못했어요. ({e})"))
}

// 로그에 토큰이 섞여 나와도 *** 로 가린다.
pub fn hide_token(line: &str, token: &str) -> String {
    if token.len() < 8 {
        // 진짜 토큰은 수백 글자다. 너무 짧은 값까지 가리면 로그의 평범한 글자(예: 0)가 지워진다.
        line.to_string()
    } else {
        line.replace(token, "***")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_and_substitution() {
        assert_eq!(lib_key("org.ow2.asm:asm:9.5"), "org.ow2.asm:asm");
        assert_eq!(lib_key("org.lwjgl:lwjgl:3.3.1:natives-windows"), "org.lwjgl:lwjgl:natives-windows");
        let mut v = HashMap::new();
        v.insert("version_name", "x".to_string());
        assert_eq!(substitute("--version ${version_name}", &v), "--version x");
        let long = "eyJ".to_string() + &"a".repeat(40);
        assert_eq!(hide_token(&format!("token={long}"), &long), "token=***");
        assert_eq!(hide_token("version 1.20.1", "0"), "version 1.20.1"); // 짧은 값은 가리지 않는다
    }

    #[test]
    fn expands_rule_args() {
        let list = json!(["--a", {"rules":[{"action":"allow","features":{"has_custom_resolution":true}}],"value":["--width","${resolution_width}"]}, {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}]);
        let out = expand_args(&list, &|f| f == "has_custom_resolution");
        assert_eq!(out, vec!["--a", "--width", "${resolution_width}"]);
    }

    fn input<'a>(meta: &'a Path, game: &'a Path, id: &'a str) -> LaunchInput<'a> {
        LaunchInput {
            meta,
            game,
            version_id: id,
            name: "Steve",
            uuid: "u",
            access_token: "tokentokentoken",
            xuid: "x",
            min_mem: 512,
            max_mem: 2048,
            extra_jvm: vec![],
            width: 854,
            height: 480,
            fullscreen: false,
            quick_play_multiplayer: None,
            quick_play_singleplayer: None,
        }
    }

    // 월드로 바로 들어가기: 월드를 골랐을 때만 그 인자가 붙고, 서버 접속과 섞이지 않는다
    #[test]
    fn quick_play_world_args() {
        let d = std::env::temp_dir().join(format!("mln-quick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (meta, game) = (d.join("meta"), d.join("inst"));
        let v = meta.join("versions").join("1.21.4");
        std::fs::create_dir_all(&v).unwrap();
        std::fs::write(v.join("1.21.4.jar"), b"x").unwrap();
        let rule = |f: &str, flag: &str, var: &str| json!({"rules":[{"action":"allow","features":{f:true}}],"value":[flag, var]});
        let args = json!([
            "--a",
            rule("is_quick_play_singleplayer", "--quickPlaySingleplayer", "${quickPlaySingleplayer}"),
            rule("is_quick_play_multiplayer", "--quickPlayMultiplayer", "${quickPlayMultiplayer}")
        ]);
        let info = json!({ "id": "1.21.4", "mainClass": "M", "arguments": { "game": args, "jvm": ["-cp", "${classpath}"] }, "libraries": [] });
        std::fs::write(v.join("1.21.4.json"), info.to_string()).unwrap();
        let mut i = input(&meta, &game, "1.21.4");
        assert!(!build_args(&i).unwrap().iter().any(|a| a.starts_with("--quickPlay")));
        i.quick_play_singleplayer = Some("우리 마을".into());
        let out = build_args(&i).unwrap();
        let at = out.iter().position(|a| a == "--quickPlaySingleplayer").unwrap();
        assert_eq!(out[at + 1], "우리 마을");
        assert!(!out.contains(&"--quickPlayMultiplayer".to_string()));
        let _ = std::fs::remove_dir_all(&d);
    }

    // 옛 버전(minecraftArguments)과 로더 버전(inheritsFrom) 인자 만들기
    #[test]
    fn builds_legacy_and_inherited_args() {
        let d = std::env::temp_dir().join(format!("mln-launch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (meta, game) = (d.join("meta"), d.join("inst"));
        let v = |id: &str| meta.join("versions").join(id);
        std::fs::create_dir_all(v("1.12.2")).unwrap();
        std::fs::create_dir_all(v("fabric-x")).unwrap();
        std::fs::write(v("1.12.2").join("1.12.2.jar"), b"jar").unwrap();
        crate::core::jsonfile::write_json(
            &v("1.12.2").join("1.12.2.json"),
            &json!({"id":"1.12.2","mainClass":"net.minecraft.client.main.Main","assets":"1.12","type":"release",
                "minecraftArguments":"--username ${auth_player_name} --gameDir ${game_directory} --assetIndex ${assets_index_name}",
                "libraries":[{"name":"a:b:1"},{"name":"org.lwjgl:platform:2","natives":{"windows":"natives-windows"},"downloads":{"classifiers":{"natives-windows":{"path":"org/lwjgl/platform/2/platform-2-natives-windows.jar"}}}}]}),
            false,
        )
        .unwrap();
        let args = build_args(&input(&meta, &game, "1.12.2")).unwrap();
        let line = args.join(" ");
        assert!(line.contains("-Djava.library.path=") && line.contains(" -cp ") && line.contains("--username Steve") && line.contains("--assetIndex 1.12") && line.contains("--width 854"));
        assert!(line.contains(&format!("--gameDir {}", game.display())));
        assert!(!line.contains("natives-windows.jar")); // 네이티브만 있는 라이브러리는 실행 목록에 없다

        crate::core::jsonfile::write_json(
            &v("fabric-x").join("fabric-x.json"),
            &json!({"id":"fabric-x","inheritsFrom":"1.12.2","mainClass":"net.fabricmc.Knot","arguments":{"jvm":["-DfabricX=1","-cp","${classpath}"],"game":["--fab"]},"libraries":[{"name":"a:b:2","url":"https://maven.fabricmc.net/"}]}),
            false,
        )
        .unwrap();
        let args = build_args(&input(&meta, &game, "fabric-x")).unwrap();
        assert!(args.contains(&"net.fabricmc.Knot".to_string()) && args.contains(&"-DfabricX=1".to_string()) && args.contains(&"--fab".to_string()));
        assert!(v("fabric-x").join("fabric-x.jar").exists()); // 본체 jar를 복사해 둔다
        let _ = std::fs::remove_dir_all(d);
    }

    fn sha1_hex(b: &[u8]) -> String {
        use sha1::Digest;
        hex::encode(sha1::Sha1::digest(b))
    }

    // 게임용 log4j 설정 파일: 뚫린 log4j(2.14.1)는 파일이 없거나 지문이 틀리면 오류, 안 뚫린 버전(2.17.1)은 빼고 계속, 로더가 logging을 비워 두면 본체 것을 쓴다
    #[test]
    fn log_config_rules() {
        let d = std::env::temp_dir().join(format!("mln-logcfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (meta, game) = (d.join("meta"), d.join("inst"));
        let cfgdir = meta.join("assets").join("log_configs");
        let body = b"<Configuration/>";
        let logging = |id: &str| json!({"client":{"argument":"-Dlog4j.configurationFile=${path}","file":{"id":id,"sha1":sha1_hex(body),"size":body.len(),"url":"https://127.0.0.1:9/x.xml"}}});
        let write_ver = |id: &str, log4j: &str, lg: serde_json::Value, inherits: Option<&str>| {
            let v = meta.join("versions").join(id);
            std::fs::create_dir_all(&v).unwrap();
            let mut j = json!({"id":id,"mainClass":"M","minecraftArguments":"--x","libraries":[{"name":format!("org.apache.logging.log4j:log4j-core:{log4j}")}]});
            j["logging"] = lg;
            if let Some(p) = inherits {
                j["inheritsFrom"] = p.into();
            } else {
                std::fs::write(v.join(format!("{id}.jar")), b"j").unwrap();
            }
            std::fs::write(v.join(format!("{id}.json")), j.to_string()).unwrap();
        };
        let has_arg = |args: &[String]| args.iter().any(|a| a.starts_with("-Dlog4j.configurationFile="));
        write_ver("vuln", "2.14.1", logging("client-1.12.xml"), None);
        write_ver("safe", "2.17.1", logging("client-1.12.xml"), None);
        // 파일 없음: 뚫린 버전은 오류, 안 뚫린 버전은 인자 없이 계속
        assert!(build_args(&input(&meta, &game, "vuln")).unwrap_err().contains("로그 안전 설정"));
        assert!(!has_arg(&build_args(&input(&meta, &game, "safe")).unwrap()));
        // 지문이 틀린 파일도 같다
        std::fs::create_dir_all(&cfgdir).unwrap();
        std::fs::write(cfgdir.join("client-1.12.xml"), b"evil").unwrap();
        assert!(build_args(&input(&meta, &game, "vuln")).is_err());
        assert!(!has_arg(&build_args(&input(&meta, &game, "safe")).unwrap()));
        // 맞는 파일이면 인자가 붙는다 (인터넷 없이)
        std::fs::write(cfgdir.join("client-1.12.xml"), body).unwrap();
        let a = build_args(&input(&meta, &game, "vuln")).unwrap();
        assert!(a.iter().any(|x| x.starts_with("-Dlog4j.configurationFile=") && x.ends_with("client-1.12.xml")));
        // 로더(logging 없음·`{}`)는 본체 것을 물려받는다
        write_ver("loader-a", "2.14.1", json!({}), Some("vuln"));
        write_ver("loader-b", "2.14.1", serde_json::Value::Null, Some("vuln"));
        for l in ["loader-a", "loader-b"] {
            assert!(has_arg(&build_args(&input(&meta, &game, l)).unwrap()), "{l}");
        }
        std::fs::remove_file(cfgdir.join("client-1.12.xml")).unwrap();
        assert!(build_args(&input(&meta, &game, "loader-a")).is_err()); // 물려받은 것도 같은 규칙
                                                                        // 이상한 id는 경로에 붙이기 전에 거부
        for bad in ["..\\..\\x", "../x", "C:evil.xml", "a/b.xml", ".."] {
            write_ver("badid", "2.14.1", logging(bad), None);
            assert!(build_args(&input(&meta, &game, "badid")).unwrap_err().contains("파일 경로"), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    // 켜기 전 다시 받기: 맞는 파일이면 인터넷 없이 통과, 못 받으면 뚫린 버전만 멈춘다
    #[test]
    fn ensure_log_config_offline() {
        let d = std::env::temp_dir().join(format!("mln-logcfg2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let meta = d.join("meta");
        let body = b"<Configuration/>";
        let mk = |id: &str, log4j: &str| {
            let v = meta.join("versions").join(id);
            std::fs::create_dir_all(&v).unwrap();
            let j = json!({"id":id,"libraries":[{"name":format!("org.apache.logging.log4j:log4j-core:{log4j}")}],
                "logging":{"client":{"argument":"-Dx=${path}","file":{"id":"c.xml","sha1":sha1_hex(body),"size":body.len(),"url":"https://127.0.0.1:9/c.xml"}}}});
            std::fs::write(v.join(format!("{id}.json")), j.to_string()).unwrap();
        };
        mk("v", "2.14.1");
        mk("s", "2.17.1");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let cancel = tokio_util::sync::CancellationToken::new();
        let logs = std::sync::Mutex::new(vec![]);
        let log = |m: &str| logs.lock().unwrap().push(m.to_string());
        assert!(rt.block_on(install::ensure_log_config(&meta, "v", &cancel, &log)).unwrap_err().contains("게임을 켜지 않았어요"));
        rt.block_on(install::ensure_log_config(&meta, "s", &cancel, &log)).unwrap();
        assert!(logs.lock().unwrap().iter().any(|l| l.contains("알림")));
        std::fs::create_dir_all(meta.join("assets").join("log_configs")).unwrap();
        std::fs::write(meta.join("assets").join("log_configs").join("c.xml"), body).unwrap();
        rt.block_on(install::ensure_log_config(&meta, "v", &cancel, &log)).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    // 네이티브 dll 풀기: 반쯤 쓰인(크기가 다른) 파일은 다시 풀고, 임시 파일은 남지 않고, 쓰이는 중이라 못 바꾸면 그대로 둔다, 고치기(reset)는 dll을 지운다
    #[test]
    fn natives_extract_is_atomic_and_repairs() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("mln-natives-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let jar = d.join("n.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        z.start_file("lwjgl.dll", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"FULL-DLL-CONTENT").unwrap();
        z.finish().unwrap();
        let dir = d.join("meta").join("versions").join("v").join("v-natives");
        let tmps = || std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        extract_natives(&[jar.clone()], &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("lwjgl.dll")).unwrap(), b"FULL-DLL-CONTENT");
        // 반쯤 쓰인 파일(크기가 다름)은 다시 푼다
        std::fs::write(dir.join("lwjgl.dll"), b"FULL").unwrap();
        extract_natives(&[jar.clone()], &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("lwjgl.dll")).unwrap(), b"FULL-DLL-CONTENT");
        assert_eq!(tmps(), 0);
        // 다른 게임이 쓰는 중(공유 없이 열림)이면 깨뜨리지 않고 그대로 두고, 임시 파일도 남기지 않는다
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::write(dir.join("lwjgl.dll"), b"FULL").unwrap();
            let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("lwjgl.dll")).unwrap(); // 읽기 공유만: 지우기·바꾸기는 막힘
            extract_natives(&[jar.clone()], &dir).unwrap(); // 못 바꿔도 오류 없이 그대로 둔다
            assert_eq!(std::fs::read(dir.join("lwjgl.dll")).unwrap(), b"FULL");
            assert_eq!(tmps(), 0);
            drop(held);
            extract_natives(&[jar.clone()], &dir).unwrap(); // 풀리면 다시 고친다
            assert_eq!(std::fs::read(dir.join("lwjgl.dll")).unwrap(), b"FULL-DLL-CONTENT");
        }
        // 다른 기종용 jar에 같은 이름의 dll이 있어도 먼저 나온 것을 지킨다 (처음 풀 때도, 다시 켤 때도)
        let arm = d.join("arm.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&arm).unwrap());
        z.start_file("windows/arm64/lwjgl.dll", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"ARM").unwrap();
        z.finish().unwrap();
        for _ in 0..2 {
            extract_natives(&[jar.clone(), arm.clone()], &dir).unwrap();
            assert_eq!(std::fs::read(dir.join("lwjgl.dll")).unwrap(), b"FULL-DLL-CONTENT");
        }
        // 고치기: dll을 지워 다음에 다시 풀게 한다
        reset_natives(&d.join("meta"), "v");
        assert!(!dir.join("lwjgl.dll").exists());
        extract_natives(&[jar], &dir).unwrap();
        assert!(dir.join("lwjgl.dll").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
