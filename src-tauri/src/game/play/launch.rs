// 게임 실행 명령을 만들고 게임 프로세스를 띄운다.
// 게임 본체·라이브러리·에셋은 공용 폴더(meta)에서 읽고, 게임 폴더(game)는 인스턴스 폴더다.
// 새 버전(1.13+)은 버전 정보의 arguments를, 옛 버전은 minecraftArguments 한 줄을 쓴다.
use crate::game::install::{self, rules_allow};
use crate::core::system::HiddenWindow;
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

// natives(윈도우용 dll이 든 jar)를 풀어 둔다. 폴더 위치: versions/<id>/<id>-natives
fn extract_natives(jars: &[PathBuf], dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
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
            if file.exists() {
                continue;
            }
            let mut out = std::fs::File::create(&file).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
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
        if let Some(path) = install::legacy_native(lib).and_then(|n| n["path"].as_str()).filter(|p| !p.contains("..")) {
            natives.push(i.meta.join("libraries").join(path));
        }
        if lib["natives"].is_object() && lib["downloads"]["artifact"].is_null() {
            continue; // 네이티브만 있는 옛 라이브러리
        }
        let Some(file) = install::library_file(i.meta, lib) else { continue };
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
    let natives_dir = i.meta.join("versions").join(i.version_id).join(format!("{}-natives", i.version_id));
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
    let logging = &get("logging")["client"];
    if let (Some(arg), Some(id)) = (logging["argument"].as_str(), logging["file"]["id"].as_str()) {
        let cfg = i.meta.join("assets").join("log_configs").join(id);
        if cfg.exists() {
            args.push(arg.replace("${path}", &cfg.to_string_lossy()));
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
}
