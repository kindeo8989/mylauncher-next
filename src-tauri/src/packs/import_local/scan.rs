// 기본 위치·고른 폴더에서 다른 런처의 인스턴스 찾기
use super::*;

// ---- 찾기 ----

pub(super) fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v.truncate(MAX_PICK_CHILDREN);
    v
}

pub struct Scan {
    pub items: Vec<Candidate>,
    pub failed: Vec<(String, String)>, // (런처, 이유)
}

pub(super) fn scan_curseforge_dir(dir: &Path, out: &mut Scan) {
    for d in child_dirs(dir) {
        if !d.join("minecraftinstance.json").is_file() {
            continue;
        }
        match read_curseforge(&d) {
            Ok(c) => out.items.push(c),
            Err(e) => out.failed.push(("curseforge".into(), format!("{}: {e}", d.file_name().unwrap_or_default().to_string_lossy()))),
        }
    }
}

pub(super) fn scan_prism_dir(dir: &Path, out: &mut Scan) {
    for d in child_dirs(dir) {
        if !d.join("instance.cfg").is_file() {
            continue;
        }
        match read_prism(&d) {
            Ok(c) => out.items.push(c),
            Err(e) => out.failed.push(("prism".into(), format!("{}: {e}", d.file_name().unwrap_or_default().to_string_lossy()))),
        }
    }
}

pub(super) fn scan_modrinth_root(root: &Path, out: &mut Scan) {
    let mut seen = std::collections::HashSet::new();
    match read_modrinth_db(root) {
        Ok(list) => {
            for c in list {
                seen.insert(norm(Path::new(&c.origin)));
                out.items.push(c);
            }
        }
        Err(e) => out.failed.push(("modrinth".into(), e)),
    }
    for d in child_dirs(&root.join("profiles")) {
        if !seen.contains(&norm(&d)) {
            if let Some(c) = read_modrinth_legacy(&d) {
                out.items.push(c);
            }
        }
    }
}

// 프리즘이 인스턴스를 두는 폴더: 설정(prismlauncher.cfg)의 InstanceDir, 없으면 기본 위치
pub(in crate::packs) fn prism_instance_dirs(appdata: &Path) -> Vec<PathBuf> {
    let root = appdata.join("PrismLauncher");
    let mut v = vec![];
    if let Ok(cfg) = std::fs::read_to_string(root.join("prismlauncher.cfg")) {
        if let Some(d) = cfg_get(&cfg, "InstanceDir").filter(|d| !d.is_empty()) {
            let p = PathBuf::from(d);
            v.push(if p.is_absolute() { p } else { root.join(p) });
        }
    }
    v.push(root.join("instances"));
    v.retain(|p| p.is_dir());
    v.dedup_by_key(|p| norm(p));
    v
}

// 기본 위치에서 찾는다. home은 사용자 폴더(%USERPROFILE%), appdata는 %APPDATA%.
pub fn scan_defaults(home: &Path, appdata: &Path) -> Scan {
    let mut out = Scan { items: vec![], failed: vec![] };
    scan_curseforge_dir(&home.join("curseforge").join("minecraft").join("Instances"), &mut out);
    for root in modrinth_roots(appdata) {
        scan_modrinth_root(&root, &mut out);
    }
    for d in prism_instance_dirs(appdata) {
        scan_prism_dir(&d, &mut out);
    }
    out
}

// 사용자가 고른 폴더: 인스턴스 하나이거나, 인스턴스들이 든 폴더이거나, Modrinth 앱 폴더
pub fn scan_picked(dir: &Path) -> Scan {
    let mut out = Scan { items: vec![], failed: vec![] };
    let one = |d: &Path, out: &mut Scan| -> bool {
        let r = if d.join("minecraftinstance.json").is_file() {
            read_curseforge(d)
        } else if d.join("instance.cfg").is_file() && d.join("mmc-pack.json").is_file() {
            read_prism(d)
        } else if let Some(c) = read_modrinth_legacy(d) {
            Ok(c)
        } else {
            return false;
        };
        match r {
            Ok(c) => out.items.push(c),
            Err(e) => out.failed.push(("".into(), e)),
        }
        true
    };
    if one(dir, &mut out) {
        return out;
    }
    // Modrinth 앱 폴더(app.db가 있는 곳), 그 안의 profiles 폴더, 또는 profiles 안의 프로필 폴더 하나
    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if dir.join("app.db").is_file() {
        scan_modrinth_root(dir, &mut out);
        return out;
    }
    if name == "profiles" && dir.parent().is_some_and(|p| p.join("app.db").is_file()) {
        scan_modrinth_root(dir.parent().unwrap(), &mut out);
        return out;
    }
    if let Some(root) = dir.parent().and_then(|p| p.parent()).filter(|r| r.join("app.db").is_file() && dir.parent().is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("profiles"))))
    {
        let mut all = Scan { items: vec![], failed: vec![] };
        scan_modrinth_root(root, &mut all);
        out.items.extend(all.items.into_iter().filter(|c| norm(Path::new(&c.origin)) == norm(dir)));
        if !out.items.is_empty() {
            return out;
        }
    }
    for d in child_dirs(dir) {
        one(&d, &mut out);
    }
    out
}

