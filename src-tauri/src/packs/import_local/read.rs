// 다른 런처의 정보 파일 읽기: 런처마다 파일 모양이 다르다 (CurseForge 앱·프리즘 런처·Modrinth 앱)
use super::*;

// ---- 읽기: 런처마다 정보 파일이 다르다 ----

// "forge-47.2.0", "fabric-0.15.7-1.20.1", "neoforge-1.20.1-47.1.106" → (로더, 로더 버전). 모드팩의 manifest.json도 이것으로 읽는다.
pub fn split_cf_loader(name: &str, mc: &str) -> (String, String) {
    let Some((l, rest)) = name.split_once('-') else { return ("vanilla".into(), String::new()) };
    let l = l.to_lowercase();
    // 옛 Forge(1.7.10 등)는 "10.13.4.1614-1.7.10"처럼 뒤의 마인크래프트 버전까지가 진짜 버전이라 떼지 않는다
    let v = rest.strip_suffix(&format!("-{mc}")).filter(|_| l != "forge").unwrap_or(rest);
    let v = v.strip_prefix(&format!("{mc}-")).unwrap_or(v);
    if instance::LOADERS.contains(&l.as_str()) && l != "vanilla" {
        (l, v.to_string())
    } else {
        ("vanilla".into(), String::new())
    }
}

// 마인크래프트 버전·로더가 이 런처에서 쓸 수 있는 모양인지 보고, 안 되면 이유를 돌려준다.
pub(super) fn check(c: &Candidate) -> String {
    if !instance::safe_version(&c.mc) {
        return "마인크래프트 버전을 알 수 없어요.".into();
    }
    if !instance::LOADERS.contains(&c.loader.as_str()) {
        return "이 모드 로더는 아직 지원하지 않아요.".into();
    }
    if c.loader != "vanilla" && !instance::safe_version(&c.loader_version) {
        return "모드 로더 버전을 알 수 없어요.".into();
    }
    if !c.game_dir.is_dir() {
        return "게임 파일이 든 폴더를 찾지 못했어요.".into();
    }
    String::new()
}

pub(super) fn finish(mut c: Candidate) -> Candidate {
    c.key = key_of(Path::new(&c.origin));
    c.why = check(&c);
    c.name = instance::clean_name(&c.name).unwrap_or_else(|| "가져온 인스턴스".into());
    c
}

pub(super) fn num(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

pub fn read_curseforge(dir: &Path) -> Result<Candidate, String> {
    let o = read_json_limited(&dir.join("minecraftinstance.json")).ok_or("minecraftinstance.json을 읽지 못했어요.")?;
    let mc = o["gameVersion"].as_str().unwrap_or("").to_string();
    let (loader, lv) = o["baseModLoader"]["name"].as_str().map(|n| split_cf_loader(n, &mc)).unwrap_or(("vanilla".into(), String::new()));
    let fallback = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let name = o["name"].as_str().filter(|n| !n.trim().is_empty()).map(String::from).unwrap_or(fallback);
    // 모드팩에서 만든 인스턴스: 모드팩 번호(projectID)와 설치한 파일 번호(fileID)
    let (project, file) = (num(&o["projectID"]).unwrap_or(0), num(&o["fileID"]).unwrap_or(0));
    let is_pack = project > 0 && file > 0 && o["installedModpack"].is_object();
    let pack = is_pack.then(|| PackSource {
        provider: "curseforge".into(),
        project_id: project.to_string(),
        version_id: file.to_string(),
        version_name: o["manifest"]["version"].as_str().unwrap_or("").chars().take(60).collect(),
        title: o["installedModpack"]["name"].as_str().or(o["manifest"]["name"].as_str()).unwrap_or(&name).chars().take(60).collect(),
    });
    Ok(finish(Candidate {
        source: "curseforge",
        name,
        mc,
        loader,
        loader_version: lv,
        game_dir: dir.to_path_buf(),
        origin: dir.to_string_lossy().to_string(),
        tracked: if is_pack { cf_tracked(&o) } else { None },
        pack,
        max_ram: (o["isMemoryOverride"] == true).then(|| o["allocatedMemory"].as_i64()).flatten().filter(|m| *m > 0),
        ..Default::default()
    }))
}

// 모드팩이 넣은 파일 목록: 모드팩 목록(manifest.files)에 있는 모드만 (직접 넣은 것은 뺀다)
pub(super) fn cf_tracked(o: &Value) -> Option<Vec<String>> {
    let wanted: std::collections::HashSet<u64> = o["manifest"]["files"].as_array()?.iter().filter_map(|f| num(&f["projectID"])).collect();
    if wanted.is_empty() {
        return None;
    }
    let mut out = vec![];
    for a in o["installedAddons"].as_array()? {
        let (Some(id), Some(file)) = (num(&a["addonID"]), a["fileNameOnDisk"].as_str()) else { continue };
        let folder = a["modFolderPath"].as_str().and_then(|p| p.replace('\\', "/").rsplit('/').next().map(String::from)).unwrap_or_else(|| "mods".into());
        let rel = format!("{folder}/{file}");
        if wanted.contains(&id) && crate::packs::safe_rel(&rel).is_some() {
            out.push(rel);
        }
    }
    Some(out)
}

pub(super) fn cfg_get<'a>(cfg: &'a str, key: &str) -> Option<&'a str> {
    cfg.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')).map(str::trim))
}

pub fn read_prism(dir: &Path) -> Result<Candidate, String> {
    let cfg = std::fs::read_to_string(dir.join("instance.cfg")).map_err(|_| "instance.cfg를 읽지 못했어요.")?;
    let pack: Value = read_json_limited(&dir.join("mmc-pack.json")).ok_or("mmc-pack.json을 읽지 못했어요.")?;
    let plan = crate::packs::parse_mmc(&pack, "", Some(&cfg))?;
    let game_dir = [".minecraft", "minecraft"].iter().map(|n| dir.join(n)).find(|p| p.is_dir()).unwrap_or_else(|| dir.join(".minecraft"));
    // 프리즘이 Modrinth·CurseForge 모드팩에서 만든 인스턴스면 어느 모드팩인지 적혀 있다
    let managed = cfg_get(&cfg, "ManagedPack") == Some("true");
    let provider = match cfg_get(&cfg, "ManagedPackType") {
        Some("modrinth") => "modrinth",
        Some("flame") => "curseforge",
        _ => "",
    };
    let (pid, vid) = (cfg_get(&cfg, "ManagedPackID").unwrap_or(""), cfg_get(&cfg, "ManagedPackVersionID").unwrap_or(""));
    let pack_src = (managed && !provider.is_empty() && crate::packs::safe_api_id(pid) && crate::packs::safe_api_id(vid)).then(|| PackSource {
        provider: provider.into(),
        project_id: pid.into(),
        version_id: vid.into(),
        version_name: cfg_get(&cfg, "ManagedPackVersionName").unwrap_or("").chars().take(60).collect(),
        title: cfg_get(&cfg, "ManagedPackName").unwrap_or(&plan.name).chars().take(60).collect(),
    });
    Ok(finish(Candidate {
        source: "prism",
        name: plan.name,
        mc: plan.mc,
        loader: plan.loader,
        loader_version: plan.loader_version,
        game_dir,
        origin: dir.to_string_lossy().to_string(),
        pack: pack_src,
        max_ram: (cfg_get(&cfg, "OverrideMemory") == Some("true")).then(|| cfg_get(&cfg, "MaxMemAlloc").and_then(|m| m.parse().ok())).flatten().filter(|m: &i64| *m > 0),
        ..Default::default()
    }))
}

// Modrinth 앱이 만드는 폴더 이름(app.db가 있는 곳). 새 이름과 옛 이름.
pub(in crate::packs) fn modrinth_roots(appdata: &Path) -> Vec<PathBuf> {
    ["ModrinthApp", "com.modrinth.theseus"].iter().map(|n| appdata.join(n)).filter(|p| p.is_dir()).collect()
}

// Modrinth 앱의 로더 버전 글자는 "1.20.1-47.2.0"처럼 마인크래프트 버전이 앞에 붙기도 한다
pub(super) fn modrinth_loader_version(mc: &str, lv: &str) -> String {
    lv.strip_prefix(&format!("{mc}-")).unwrap_or(lv).to_string()
}

#[allow(clippy::too_many_arguments)] // 프로필 한 개의 항목을 그대로 받는다
pub(super) fn modrinth_candidate(profiles: &Path, path: &str, name: &str, mc: &str, loader: &str, lv: &str, project: Option<String>, version: Option<String>, ram: Option<i64>) -> Candidate {
    let dir = profiles.join(path);
    let pack = match (project, version) {
        (Some(p), Some(v)) if crate::packs::safe_api_id(&p) && crate::packs::safe_api_id(&v) => {
            Some(PackSource { provider: "modrinth".into(), project_id: p, version_id: v, version_name: String::new(), title: name.chars().take(60).collect() })
        }
        _ => None,
    };
    finish(Candidate {
        source: "modrinth",
        name: name.to_string(),
        mc: mc.to_string(),
        loader: loader.to_lowercase(),
        loader_version: modrinth_loader_version(mc, lv),
        game_dir: dir.clone(),
        origin: dir.to_string_lossy().to_string(),
        pack,
        max_ram: ram.filter(|m| *m > 0),
        ..Default::default()
    })
}

// app.db(SQLite)의 profiles 표를 읽는다. 앱이 켜져 있으면 잠겨 있을 수 있어서 임시 폴더로 복사한 뒤 연다 (원본은 건드리지 않는다).
pub(super) fn read_modrinth_db(root: &Path) -> Result<Vec<Candidate>, String> {
    let db = root.join("app.db");
    if !db.is_file() {
        return Ok(vec![]);
    }
    let tmp = std::env::temp_dir().join(format!("mylauncher-import-db-{}-{}", std::process::id(), key_of(root)));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = (|| -> Result<Vec<Candidate>, String> {
        for ext in ["", "-wal", "-shm"] {
            let src = root.join(format!("app.db{ext}"));
            if src.is_file() {
                std::fs::copy(&src, tmp.join(format!("app.db{ext}"))).map_err(|e| format!("app.db를 복사하지 못했어요. ({e})"))?;
            }
        }
        use rusqlite::{Connection, OpenFlags};
        let copy = tmp.join("app.db");
        let conn = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY).or_else(|_| Connection::open(&copy)).map_err(|e| format!("app.db를 열지 못했어요. ({e})"))?;
        let profiles = root.join("profiles");
        let mut stmt = conn
            .prepare("SELECT path, name, game_version, mod_loader, mod_loader_version, linked_project_id, linked_version_id, override_mc_memory_max FROM profiles")
            .map_err(|e| format!("Modrinth 앱의 정보 모양이 달라요. ({e})"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = vec![];
        for row in rows.flatten() {
            let (path, name, mc, loader, lv, project, version, ram) = row;
            if crate::packs::safe_rel(&path).is_none() || path.contains(['/', '\\']) {
                continue; // 폴더 이름 하나만 받는다
            }
            out.push(modrinth_candidate(&profiles, &path, &name, &mc, &loader, lv.as_deref().unwrap_or(""), project, version, ram));
        }
        Ok(out)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

// 옛 Modrinth 앱: 폴더마다 profile.json
pub(super) fn read_modrinth_legacy(dir: &Path) -> Option<Candidate> {
    let v = read_json_limited(&dir.join("profile.json"))?;
    let m = &v["metadata"];
    let (mc, loader) = (m["game_version"].as_str()?, m["loader"].as_str().unwrap_or("vanilla"));
    let lv = m["loader_version"]["id"].as_str().unwrap_or("");
    let name = m["name"].as_str().unwrap_or_else(|| dir.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let linked = &m["linked_data"];
    let (p, ver) = (linked["project_id"].as_str().map(String::from), linked["version_id"].as_str().map(String::from));
    let profiles = dir.parent()?;
    Some(modrinth_candidate(profiles, &dir.file_name()?.to_string_lossy(), name, mc, loader, lv, p, ver, v["memory"]["maximum"].as_i64()))
}
