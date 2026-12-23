// 월드 옮기기 검사 (AD): 월드를 다른 인스턴스로 복사하거나 월드 zip을 넣을 때, 그 월드를 만든 모드가 대상에 없으면 먼저 알린다.
// level.dat(gzip NBT)을 직접 읽는다 (새 crate 없음). 이 PC의 실제 월드로 확인한 칸 (docs/next-plan.md AD-2b):
// - Forge 1.20.1: 맨 위 fml.LoadingModList [{ModId, ModVersion}] = 켤 때 있던 모드 전부,
//   fml.Registries.<레지스트리>.ids [{K:"modid:이름"}] = 블록·아이템 등을 실제로 넣은 모드 (K의 앞부분).
// - Fabric: 모드 목록 없음 (Data.ServerBrands = ["fabric"]뿐). NeoForge·최신 Forge는 확인 못 함 (fml이 있으면 같은 방식으로 읽는다).
// - 버전: Data.Version.Name("1.20.1", "26.3")·Data.DataVersion.
// 복사는 항상 복사(원본 그대로)이고, 검사는 막지 않는다 (화면이 [그래도 복사]를 묻는다).
use crate::game::instance;
use crate::game::instance_files::{copy_dir, world_path};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

const MAX_LEVEL_BYTES: u64 = 64 * 1024 * 1024; // 풀었을 때 크기 (모드 많은 월드도 몇 MB)
const MAX_DEPTH: usize = 64;
// 한 번 읽을 때 만들 수 있는 태그(목록 원소·묶음 칸 포함)의 총 수. 모드 많은 월드의 fml.Registries는 항목 하나가 태그 3개(묶음·K·V)라
// 10만 항목이면 30만 개다. 200만이면 항목 60만 개까지라 실제 월드에는 넉넉하고, 태그 하나가 약 60바이트라 최악이어도 100MB대다.
const MAX_TAGS: u32 = 2_000_000;
const MAX_COPY_BYTES: u64 = 32 * crate::core::system::GB;
// 모드가 아닌 이름 (게임·로더 자신)
const NOT_MODS: [&str; 6] = ["minecraft", "forge", "neoforge", "fml", "mcp", "javafml"];

// ---- NBT 읽기 (필요한 만큼만) ----

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    Num(f64),
    Str(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    Other, // 배열 등 (읽고 버린다)
}

impl Tag {
    pub fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(v) => v.iter().find(|(k, _)| k == key).map(|(_, t)| t),
            _ => None,
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            Tag::Str(s) => Some(s),
            _ => None,
        }
    }
    fn num(&self) -> Option<f64> {
        match self {
            Tag::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn list(&self) -> &[Tag] {
        match self {
            Tag::List(v) => v,
            _ => &[],
        }
    }
    fn entries(&self) -> &[(String, Tag)] {
        match self {
            Tag::Compound(v) => v,
            _ => &[],
        }
    }
}

// NBT의 글자는 Java의 변형 UTF-8이다: 이모지 같은 글자가 반쪽 둘(3바이트씩)로 적혀 있다. 보통 UTF-8로 읽히면 그대로 쓴다.
fn mutf8(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) {
        return s.to_string();
    }
    let mut units: Vec<u16> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let next = |n: usize| b.get(i + n).filter(|x| **x & 0xC0 == 0x80).map(|x| (*x & 0x3F) as u16);
        let (unit, len) = match (b[i], next(1), next(2)) {
            (a, _, _) if a < 0x80 => (a as u16, 1),
            (a, Some(x), _) if a & 0xE0 == 0xC0 => ((a as u16 & 0x1F) << 6 | x, 2),
            (a, Some(x), Some(y)) if a & 0xF0 == 0xE0 => ((a as u16 & 0x0F) << 12 | x << 6 | y, 3),
            _ => (0xFFFD, 1),
        };
        units.push(unit);
        i += len;
    }
    String::from_utf16_lossy(&units)
}

struct Reader<'a> {
    b: &'a [u8],
    o: usize,
    left: u32, // 앞으로 더 만들 수 있는 태그 수
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.o.checked_add(n).filter(|e| *e <= self.b.len()).ok_or("level.dat이 중간에 끊겼어요")?;
        let s = &self.b[self.o..end];
        self.o = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn len(&mut self) -> Result<usize, String> {
        usize::try_from(self.i32()?).map_err(|_| "level.dat 길이가 이상해요".to_string())
    }
    fn string(&mut self) -> Result<String, String> {
        let n = u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as usize;
        Ok(mutf8(self.take(n)?))
    }
    fn rest(&self) -> usize {
        self.b.len() - self.o
    }
    fn payload(&mut self, t: u8, depth: usize) -> Result<Tag, String> {
        if depth > MAX_DEPTH {
            return Err("level.dat이 너무 깊어요".into());
        }
        // 모든 태그(목록 원소 포함)를 센다: 작은 파일로 메모리를 부풀리지 못하게
        self.left = self.left.checked_sub(1).ok_or("level.dat 항목이 너무 많아요")?;
        Ok(match t {
            1 => Tag::Num(self.take(1)?[0] as i8 as f64),
            2 => Tag::Num(i16::from_be_bytes(self.take(2)?.try_into().unwrap()) as f64),
            3 => Tag::Num(self.i32()? as f64),
            4 => Tag::Num(i64::from_be_bytes(self.take(8)?.try_into().unwrap()) as f64),
            5 => Tag::Num(f32::from_be_bytes(self.take(4)?.try_into().unwrap()) as f64),
            6 => Tag::Num(f64::from_be_bytes(self.take(8)?.try_into().unwrap())),
            7 => {
                let n = self.len()?;
                self.take(n)?;
                Tag::Other
            }
            8 => Tag::Str(self.string()?),
            9 => {
                let et = self.u8()?;
                let n = self.len()?;
                if n == 0 {
                    return Ok(Tag::List(vec![]));
                }
                // 원소 종류 0(끝)인데 개수가 있는 목록은 거짓. 원소 하나의 최소 크기보다 남은 바이트가 적어도 거짓.
                let min = min_size(et).ok_or("level.dat 목록 종류가 이상해요")?;
                if min == 0 || n.checked_mul(min).is_none_or(|need| need > self.rest()) {
                    return Err("level.dat 목록 길이가 이상해요".into());
                }
                // 숫자·배열 목록은 아무도 읽지 않는다: 저장하지 않고 건너뛴다 (메모리 32배 부풀림 방지)
                if let Some(fixed) = fixed_size(et) {
                    self.take(n * fixed)?;
                    return Ok(Tag::Other);
                }
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(self.payload(et, depth + 1)?);
                }
                Tag::List(v)
            }
            10 => {
                let mut v = vec![];
                loop {
                    let ct = self.u8()?;
                    if ct == 0 {
                        break;
                    }
                    let k = self.string()?;
                    v.push((k, self.payload(ct, depth + 1)?));
                }
                Tag::Compound(v)
            }
            11 => {
                let n = self.len()?;
                self.take(n.checked_mul(4).ok_or("길이가 이상해요")?)?;
                Tag::Other
            }
            12 => {
                let n = self.len()?;
                self.take(n.checked_mul(8).ok_or("길이가 이상해요")?)?;
                Tag::Other
            }
            _ => return Err(format!("level.dat 형식이 이상해요 (태그 {t})")),
        })
    }
}

// 목록 원소 하나의 최소 크기 (남은 바이트로 개수가 말이 되는지 보는 데 쓴다). 모르는 종류·0(끝)은 None.
fn min_size(t: u8) -> Option<usize> {
    Some(match t {
        1 => 1,
        2 => 2,
        3 | 5 | 7 | 11 | 12 => 4, // 배열은 길이 칸 4바이트
        4 | 6 => 8,
        8 => 2,
        9 => 5,
        10 => 1,
        _ => return None,
    })
}

// 크기가 정해진 숫자 종류의 원소 크기 (이 목록은 읽지 않고 건너뛴다)
fn fixed_size(t: u8) -> Option<usize> {
    match t {
        1 => Some(1),
        2 => Some(2),
        3 | 5 => Some(4),
        4 | 6 => Some(8),
        _ => None,
    }
}

pub fn parse_nbt(raw: &[u8]) -> Result<Tag, String> {
    let mut r = Reader { b: raw, o: 0, left: MAX_TAGS };
    let t = r.u8()?;
    if t != 10 {
        return Err("level.dat 형식이 이상해요".into());
    }
    r.string()?;
    r.payload(10, 0)
}

// ---- 월드 정보 ----

#[derive(Debug, Default, PartialEq)]
pub struct WorldInfo {
    pub version_name: Option<String>,
    pub data_version: Option<i64>,
    pub brands: Vec<String>,
    pub has_fml: bool,
    pub mods: BTreeSet<String>,    // LoadingModList (게임·로더 제외)
    pub content: BTreeSet<String>, // Registries의 namespace (블록·아이템 등을 넣은 모드)
}

pub fn world_info(root: &Tag) -> WorldInfo {
    let data = root.get("Data");
    let mut w = WorldInfo {
        version_name: data.and_then(|d| d.get("Version")).and_then(|v| v.get("Name")).and_then(Tag::str).map(String::from),
        data_version: data.and_then(|d| d.get("DataVersion")).and_then(Tag::num).map(|n| n as i64),
        brands: data.and_then(|d| d.get("ServerBrands")).map(|b| b.list().iter().filter_map(Tag::str).map(|s| s.to_lowercase()).collect()).unwrap_or_default(),
        ..Default::default()
    };
    if let Some(fml) = root.get("fml") {
        w.has_fml = true;
        for m in fml.get("LoadingModList").map(Tag::list).unwrap_or_default() {
            if let Some(id) = m.get("ModId").and_then(Tag::str) {
                w.mods.insert(id.to_lowercase());
            }
        }
        for (_, reg) in fml.get("Registries").map(Tag::entries).unwrap_or_default() {
            for e in reg.get("ids").map(Tag::list).unwrap_or_default() {
                if let Some((ns, _)) = e.get("K").and_then(Tag::str).and_then(|k| k.split_once(':')) {
                    w.content.insert(ns.to_lowercase());
                }
            }
        }
    }
    for set in [&mut w.mods, &mut w.content] {
        set.retain(|m| !NOT_MODS.contains(&m.as_str()));
    }
    w
}

// level.dat을 풀어서 읽는다. max: 풀었을 때 크기의 상한
fn read_nbt(path: &Path, max: u64) -> Result<Tag, String> {
    let f = std::fs::File::open(path).map_err(|_| "level.dat을 열지 못했어요.".to_string())?;
    let mut raw = vec![];
    // 한도보다 1바이트 더 읽어 보고, 넘으면 잘라서 읽지 않고 거부한다 (잘린 채로 읽으면 엉뚱한 결과가 나온다)
    flate2::read::GzDecoder::new(f).take(max + 1).read_to_end(&mut raw).map_err(|_| "level.dat을 읽지 못했어요.".to_string())?;
    if raw.len() as u64 > max {
        return Err("level.dat이 너무 커서 읽지 않았어요.".into());
    }
    parse_nbt(&raw)
}

pub fn read_level(path: &Path) -> Result<WorldInfo, String> {
    Ok(world_info(&read_nbt(path, MAX_LEVEL_BYTES)?))
}

// ---- 게임 속 월드 이름 (목록·백업에 보여 주기만 한다. 명령은 늘 폴더 이름으로) ----

const MAX_NAME_BYTES: u64 = 32 * 1024 * 1024; // 이름만 볼 때의 상한 (풀었을 때). 넘으면 폴더 이름을 쓴다
const MAX_NAME_CHARS: usize = 100;

// 색 코드(§x)·제어 글자·글자 방향을 바꾸는 안 보이는 글자를 뺀다. 남는 것이 없으면 None.
fn clean_level_name(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut it = raw.chars();
    while let Some(c) = it.next() {
        if c == '§' {
            it.next();
        } else if !(c.is_control() || matches!(c, '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')) {
            out.push(c);
        }
    }
    let out: String = out.trim().chars().take(MAX_NAME_CHARS).collect();
    let out = out.trim_end();
    (!out.is_empty()).then(|| out.to_string())
}

fn read_level_name(path: &Path, max: u64) -> Option<String> {
    let root = read_nbt(path, max).ok()?;
    root.get("Data")?.get("LevelName").and_then(Tag::str).and_then(clean_level_name)
}

// 월드 폴더의 게임 속 이름. level.dat이 없거나 깨졌거나 너무 크면 None (부르는 쪽이 폴더 이름을 쓴다).
// 목록을 자주 읽으므로 크기·고친 시각이 그대로면 기억해 둔 이름을 쓴다.
pub fn level_name(world_dir: &Path) -> Option<String> {
    type Known = std::collections::HashMap<std::path::PathBuf, (u64, Option<std::time::SystemTime>, Option<String>)>;
    static KNOWN: std::sync::Mutex<Option<Known>> = std::sync::Mutex::new(None);
    let path = world_dir.join("level.dat");
    let m = std::fs::symlink_metadata(&path).ok().filter(|m| m.is_file() && m.len() <= MAX_NAME_BYTES)?;
    let (size, time) = (m.len(), m.modified().ok());
    if let Some((s, t, name)) = KNOWN.lock().unwrap_or_else(|p| p.into_inner()).as_ref().and_then(|k| k.get(&path)) {
        if (*s, *t) == (size, time) {
            return name.clone();
        }
    }
    let name = read_level_name(&path, MAX_NAME_BYTES);
    let mut known = KNOWN.lock().unwrap_or_else(|p| p.into_inner());
    let known = known.get_or_insert_default();
    if known.len() >= 2000 {
        known.clear();
    }
    known.insert(path, (size, time, name.clone()));
    name
}

// 마인크래프트 정식 버전끼리 비교 ("1.20.1" < "1.21" < "26.3"). 스냅숏 등 숫자가 아닌 것은 None.
pub fn mc_cmp(a: &str, b: &str) -> Option<Ordering> {
    let p = |s: &str| s.split('.').map(|x| x.parse::<u32>().ok()).collect::<Option<Vec<u32>>>();
    let (mut x, mut y) = (p(a)?, p(b)?);
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    Some(x.cmp(&y))
}

#[derive(Debug, PartialEq)]
pub struct Check {
    pub newer: bool,                // 대상보다 새 버전 월드
    pub older: bool,                // 대상이 더 새 버전 (열면 바뀌고 되돌릴 수 없음)
    pub loader: &'static str,       // 월드를 만든 쪽: forge(fml 있음) / fabric / vanilla / unknown
    pub missing: Vec<String>,       // 블록·아이템을 넣은 모드 중 대상에 없는 것 (블록이 사라진다)
    pub missing_other: Vec<String>, // 그 밖의 모드 중 대상에 없는 것 (가벼운 알림)
}

pub fn check(w: &WorldInfo, target_mc: &str, target_mods: &BTreeSet<String>) -> Check {
    let order = w.version_name.as_deref().and_then(|v| mc_cmp(v, target_mc));
    let loader = if w.has_fml {
        "forge"
    } else if w.brands.iter().any(|b| b == "fabric" || b == "quilt") {
        "fabric"
    } else if w.brands.iter().all(|b| b == "vanilla") && !w.brands.is_empty() {
        "vanilla"
    } else {
        "unknown"
    };
    let missing: Vec<String> = w.content.iter().filter(|m| !target_mods.contains(*m)).cloned().collect();
    let missing_other = w.mods.iter().filter(|m| !target_mods.contains(*m) && !w.content.contains(*m)).cloned().collect();
    Check { newer: order == Some(Ordering::Greater), older: order == Some(Ordering::Less), loader, missing, missing_other }
}

pub fn check_json(w: &WorldInfo, target_mc: &str, target_mods: &BTreeSet<String>) -> Value {
    let c = check(w, target_mc, target_mods);
    json!({
        "ok": true, "mcFrom": w.version_name, "mcTo": target_mc, "newer": c.newer, "older": c.older, "loader": c.loader,
        "missing": c.missing, "missingOther": c.missing_other,
    })
}

// 대상 인스턴스에서 켜져 있는 모드의 modId (jar 정보 기억 파일을 쓴다)
pub fn instance_mod_ids(id: &str) -> BTreeSet<String> {
    let mods = instance::dir_of(id).join("mods");
    crate::mods::compare::mod_entries(id, &mods).into_iter().filter(|m| m.enabled).filter_map(|m| m.mod_id).map(|m| m.to_lowercase()).collect()
}

// 월드 zip을 넣은 뒤(curseforge_find) 덧붙일 안내. 읽지 못하면 빈 목록.
pub fn warnings_for(world_dir: &Path, target_id: &str, target_mc: &str) -> Vec<String> {
    let Ok(w) = read_level(&world_dir.join("level.dat")) else { return vec![] };
    let c = check(&w, target_mc, &instance_mod_ids(target_id));
    let mut out = vec![];
    if !c.missing.is_empty() {
        out.push(format!("이 월드에는 이 인스턴스에 없는 모드의 블록·아이템이 있어요: {}. 그대로 열면 사라져요.", short_list(&c.missing)));
    } else if c.loader == "fabric" {
        out.push("Fabric 월드는 어떤 모드로 만들었는지 알 수 없어요. 같은 모드가 없으면 모드 블록이 사라져요.".into());
    }
    out
}

fn short_list(v: &[String]) -> String {
    let head: Vec<&str> = v.iter().take(5).map(String::as_str).collect();
    if v.len() > 5 {
        format!("{} 외 {}개", head.join(", "), v.len() - 5)
    } else {
        head.join(", ")
    }
}

// ---- 명령 ----

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 이 인스턴스의 월드(목록에 있는 이름만)를 다른 인스턴스로 옮겨도 되는지
#[tauri::command]
pub async fn world_check(id: String, name: String, to: String) -> Value {
    let (Some(from), Some(target)) = (instance::read(&id), instance::read(&to)) else { return fail("인스턴스를 찾지 못했어요.") };
    let world = match world_path(&instance::dir_of(&from.id).join("saves"), &name) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let r = tauri::async_runtime::spawn_blocking(move || {
        let w = read_level(&world.join("level.dat"))?;
        Ok::<Value, String>(check_json(&w, &target.mc_version, &instance_mod_ids(&target.id)))
    })
    .await;
    match r {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => fail(e),
        Err(_) => fail("월드를 읽지 못했어요."),
    }
}

// 월드를 다른 인스턴스로 복사한다 (원본 그대로). 같은 이름이 있으면 "이름 (2)". 만든 이름을 돌려준다.
#[tauri::command]
pub async fn inst_world_copy(id: String, name: String, to: String) -> Value {
    let (Some(from), Some(target)) = (instance::read(&id), instance::read(&to)) else { return fail("인스턴스를 찾지 못했어요.") };
    // 보내는 쪽(쓰는 중인 월드는 반쯤 저장된 상태일 수 있다)과 받는 쪽 모두 게임이 꺼져 있어야 한다
    if crate::game::is_busy(&from.id) || crate::game::is_busy(&target.id) {
        return fail("두 인스턴스 중 하나의 게임이 켜져 있거나 받는 중이라 복사할 수 없어요.");
    }
    if from.id == target.id {
        return fail("같은 인스턴스로는 복사할 수 없어요.");
    }
    // 복사가 끝날 때까지 두 인스턴스를 모두 잡아 둔다: 그 사이 게임이 켜져 섞인 월드가 복사되거나 받는 쪽이 바뀌지 않게
    let (_lock_from, _lock_to) = match (crate::game::lock_instance(&from.id), crate::game::lock_instance(&target.id)) {
        (Ok(a), Ok(b)) => (a, b),
        _ => return fail("두 인스턴스 중 하나의 게임이 켜져 있거나 받는 중이라 복사할 수 없어요."),
    };
    let src = match world_path(&instance::dir_of(&from.id).join("saves"), &name) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let saves = instance::dir_of(&target.id).join("saves");
    let r = tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&saves).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        // 임시 폴더는 saves 밖(같은 인스턴스 폴더 안)에 둔다: 복사 중이나 멈춘 뒤에 월드 목록에 보이지 않게, 같은 드라이브라 이름 바꾸기로 옮긴다
        let tmp = saves.parent().unwrap_or(&saves).join(format!(".mltmp-world-{stamp}"));
        let mut budget = MAX_COPY_BYTES;
        let res = copy_dir(&src, &tmp, &mut budget).and_then(|_| {
            let dest = crate::mods::world_zip::free_name(&saves, &name);
            std::fs::rename(&tmp, saves.join(&dest)).map(|_| dest).map_err(|e| e.to_string())
        });
        if res.is_err() {
            let _ = std::fs::remove_dir_all(&tmp); // 만들다 만 복사본만 지운다 (원본은 그대로)
        }
        res
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(world) => json!({ "ok": true, "world": world, "to": target.name }),
        Err(e) => fail(format!("복사하지 못했어요. ({e})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    // 시험용 NBT 만들기
    fn s(b: &mut Vec<u8>, v: &str) {
        b.extend((v.len() as u16).to_be_bytes());
        b.extend(v.as_bytes());
    }
    fn named(b: &mut Vec<u8>, t: u8, name: &str) {
        b.push(t);
        s(b, name);
    }
    fn mod_entry(b: &mut Vec<u8>, id: &str) {
        named(b, 8, "ModId");
        s(b, id);
        named(b, 8, "ModVersion");
        s(b, "1.0");
        b.push(0);
    }

    fn level(version: &str, brand: &str, mods: &[&str], content: &[&str]) -> Vec<u8> {
        let mut b = vec![];
        named(&mut b, 10, "");
        if !mods.is_empty() {
            named(&mut b, 10, "fml");
            named(&mut b, 9, "LoadingModList");
            b.push(10);
            b.extend((mods.len() as i32).to_be_bytes());
            for m in mods {
                mod_entry(&mut b, m);
            }
            named(&mut b, 10, "Registries");
            named(&mut b, 10, "minecraft:block");
            named(&mut b, 9, "ids");
            b.push(10);
            b.extend((content.len() as i32).to_be_bytes());
            for c in content {
                named(&mut b, 8, "K");
                s(&mut b, &format!("{c}:thing"));
                named(&mut b, 3, "V");
                b.extend(7i32.to_be_bytes());
                b.push(0);
            }
            b.extend([0, 0, 0]); // minecraft:block, Registries, fml 끝
        }
        named(&mut b, 10, "Data");
        named(&mut b, 3, "DataVersion");
        b.extend(3465i32.to_be_bytes());
        named(&mut b, 11, "Seeds");
        b.extend(2i32.to_be_bytes());
        b.extend([0u8; 8]);
        named(&mut b, 10, "Version");
        named(&mut b, 8, "Name");
        s(&mut b, version);
        b.push(0);
        named(&mut b, 9, "ServerBrands");
        b.push(8);
        b.extend(1i32.to_be_bytes());
        s(&mut b, brand);
        named(&mut b, 9, "Empty");
        b.push(0);
        b.extend(0i32.to_be_bytes());
        b.extend([0, 0]); // Data, 맨 위 끝
        b
    }

    // 이름만 든 level.dat (gzip)
    fn named_level(name: &[u8], pad: usize) -> Vec<u8> {
        let mut b = vec![];
        named(&mut b, 10, "");
        named(&mut b, 10, "Data");
        named(&mut b, 7, "Pad");
        b.extend((pad as i32).to_be_bytes());
        b.extend(vec![0u8; pad]);
        named(&mut b, 8, "LevelName");
        b.extend((name.len() as u16).to_be_bytes());
        b.extend(name);
        b.extend([0, 0]);
        let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        z.write_all(&b).unwrap();
        z.finish().unwrap()
    }

    #[test]
    fn level_names() {
        let d = std::env::temp_dir().join(format!("mlw-levelname-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("level.dat");
        assert_eq!(level_name(&d), None); // 없음
        std::fs::write(&f, named_level("우리 마을".as_bytes(), 0)).unwrap();
        assert_eq!(level_name(&d).as_deref(), Some("우리 마을"));
        std::fs::write(&f, named_level("§a초록§r 집\n\u{202E}x ".as_bytes(), 0)).unwrap(); // 바뀐 파일은 다시 읽는다
        assert_eq!(level_name(&d).as_deref(), Some("초록 집x"));
        // 자바의 변형 UTF-8로 적힌 이모지 (반쪽 둘)
        std::fs::write(&f, named_level(&[b'A', 0xED, 0xA0, 0xBC, 0xED, 0xBC, 0xB3], 1)).unwrap();
        assert_eq!(level_name(&d).as_deref(), Some("A🌳"));
        std::fs::write(&f, named_level("§a§l ".as_bytes(), 2)).unwrap(); // 남는 글자가 없음
        assert_eq!(level_name(&d), None);
        // 풀면 상한보다 큰 파일
        std::fs::write(&f, named_level(b"big", 5000)).unwrap();
        assert_eq!(read_level_name(&f, 4000), None);
        assert_eq!(read_level_name(&f, 6000).as_deref(), Some("big"));
        // 깨진 파일: gzip이 아님 / 중간에 끊김
        std::fs::write(&f, b"not gzip").unwrap();
        assert_eq!(level_name(&d), None);
        let whole = named_level("끊긴 월드".as_bytes(), 100);
        std::fs::write(&f, &whole[..whole.len() / 2]).unwrap();
        assert_eq!(level_name(&d), None);
        assert_eq!(clean_level_name(&"가".repeat(500)).unwrap().chars().count(), MAX_NAME_CHARS);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn ids(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_forge_world_and_finds_missing_mods() {
        let w = world_info(&parse_nbt(&level("1.20.1", "forge", &["minecraft", "forge", "create", "jei", "geckolib"], &["minecraft", "create", "forge"])).unwrap());
        assert_eq!(w.version_name.as_deref(), Some("1.20.1"));
        assert_eq!(w.data_version, Some(3465));
        assert!(w.has_fml);
        assert_eq!(w.mods, ids(&["create", "geckolib", "jei"]));
        assert_eq!(w.content, ids(&["create"]));
        let c = check(&w, "1.20.1", &ids(&["jei"]));
        assert_eq!(c, Check { newer: false, older: false, loader: "forge", missing: vec!["create".into()], missing_other: vec!["geckolib".into()] });
        // 모드가 다 있으면 빠진 것 없음
        assert!(check(&w, "1.20.1", &ids(&["create", "jei", "geckolib"])).missing.is_empty());
    }

    #[test]
    fn fabric_vanilla_and_versions() {
        let fabric = world_info(&parse_nbt(&level("26.3", "fabric", &[], &[])).unwrap());
        let c = check(&fabric, "1.21.1", &BTreeSet::new());
        assert_eq!((c.loader, c.newer, c.older, c.missing.len()), ("fabric", true, false, 0));
        let vanilla = world_info(&parse_nbt(&level("1.20.1", "vanilla", &[], &[])).unwrap());
        let c = check(&vanilla, "26.3", &BTreeSet::new());
        assert_eq!((c.loader, c.newer, c.older), ("vanilla", false, true));
        assert_eq!(mc_cmp("1.20.1", "1.20"), Some(Ordering::Greater));
        assert_eq!(mc_cmp("1.21", "1.21.0"), Some(Ordering::Equal));
        assert_eq!(mc_cmp("26.1", "1.21.11"), Some(Ordering::Greater));
        assert_eq!(mc_cmp("24w14a", "1.21"), None);
    }

    // 실제 월드로 확인: MLW_LEVEL=<level.dat 경로> cargo test live_level -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_level() {
        let p = std::env::var("MLW_LEVEL").expect("MLW_LEVEL");
        let w = read_level(Path::new(&p)).unwrap();
        println!("{:?} {:?} {:?} fml={} mods={} content={}", w.version_name, w.data_version, w.brands, w.has_fml, w.mods.len(), w.content.len());
    }

    // 공격 모양: 시험 NBT 머리(맨 위 묶음 + 이름 "x"의 목록) 뒤에 본문을 붙인다
    fn attack(body: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut b = vec![];
        named(&mut b, 10, "");
        named(&mut b, 9, "x");
        body(&mut b);
        b
    }

    #[test]
    fn attack_shapes_fail_fast() {
        let big = 0x7fff_ffffi32.to_be_bytes();
        // 종류 0(끝) 목록에 큰 개수
        let b = attack(|b| {
            b.push(0);
            b.extend(big);
        });
        assert!(parse_nbt(&b).is_err());
        // 1바이트짜리 목록에 큰 개수 (남은 바이트보다 큼)
        let b = attack(|b| {
            b.push(1);
            b.extend(60_000_000i32.to_be_bytes());
            b.extend([0u8; 16]);
        });
        assert!(parse_nbt(&b).is_err());
        // 빈 묶음 목록·문자열 목록에 거짓 개수
        for et in [10u8, 8, 9, 7, 11] {
            let b = attack(|b| {
                b.push(et);
                b.extend(1_000_000i32.to_be_bytes());
                b.extend([0u8; 32]);
            });
            assert!(parse_nbt(&b).is_err(), "종류 {et}");
        }
        // 빈 묶음이 가득 든 목록: 항목 수 한도에서 멈춘다 (파일은 몇 MB)
        let n = 3_000_000i32;
        let b = attack(|b| {
            b.push(10);
            b.extend(n.to_be_bytes());
            b.extend(vec![0u8; n as usize]);
        });
        let t = std::time::Instant::now();
        assert!(parse_nbt(&b).unwrap_err().contains("너무 많아요"));
        assert!(t.elapsed().as_secs() < 5);
        // 빈 목록을 겹겹이 (목록의 목록...): 깊이 한도
        let b = attack(|b| {
            for _ in 0..100 {
                b.push(9);
                b.extend(1i32.to_be_bytes());
            }
            b.push(1);
            b.extend(0i32.to_be_bytes());
        });
        assert!(parse_nbt(&b).is_err());
        // 겹겹이 든 빈 묶음
        let b = attack(|b| {
            b.push(10);
            b.extend(1i32.to_be_bytes());
            for _ in 0..200 {
                named(b, 10, "a");
            }
        });
        assert!(parse_nbt(&b).is_err());
    }

    #[test]
    fn normal_lists_still_parse() {
        // 숫자 목록은 건너뛰고 Other, 개수 0인 종류 0 목록은 괜찮다, 문자열·묶음 목록은 읽는다
        let b = attack(|b| {
            b.push(3);
            b.extend(2i32.to_be_bytes());
            b.extend([0u8; 8]);
            named(b, 9, "empty");
            b.push(0);
            b.extend(0i32.to_be_bytes());
            named(b, 9, "strs");
            b.push(8);
            b.extend(2i32.to_be_bytes());
            s(b, "a");
            s(b, "b");
            b.push(0);
        });
        let t = parse_nbt(&b).unwrap();
        assert_eq!(t.get("x"), Some(&Tag::Other));
        assert_eq!(t.get("empty"), Some(&Tag::List(vec![])));
        assert_eq!(t.get("strs").unwrap().list().len(), 2);
    }

    #[test]
    fn many_registry_entries_fit_budget() {
        // 항목 50만 개(태그 150만 개)인 큰 모드팩 월드도 읽힌다
        let names: Vec<String> = (0..500_000).map(|i| format!("m{}", i % 400)).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let w = world_info(&parse_nbt(&level("1.20.1", "forge", &["create"], &refs)).unwrap());
        assert_eq!(w.content.len(), 400);
    }

    #[test]
    fn oversized_level_is_rejected_not_truncated() {
        let d = std::env::temp_dir().join(format!("mlw-wc-big-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(d.join("level.dat")).unwrap(), flate2::Compression::fast());
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..(MAX_LEVEL_BYTES / chunk.len() as u64 + 1) {
            gz.write_all(&chunk).unwrap();
        }
        gz.finish().unwrap();
        assert!(read_level(&d.join("level.dat")).unwrap_err().contains("너무 커서"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn broken_files_fail_without_panic() {
        let good = level("1.20.1", "forge", &["create"], &["create"]);
        for cut in [0, 1, 5, good.len() / 2, good.len() - 1] {
            assert!(parse_nbt(&good[..cut]).is_err(), "잘린 파일 {cut}");
        }
        assert!(parse_nbt(&[10, 0, 0, 9, 0, 1, b'x', 8, 0x7f, 0xff, 0xff, 0xff]).is_err()); // 거짓 목록 길이
        let d = std::env::temp_dir().join(format!("mlw-wc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("plain.dat"), b"not gzip").unwrap();
        assert!(read_level(&d.join("plain.dat")).is_err());
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(d.join("level.dat")).unwrap(), flate2::Compression::fast());
        gz.write_all(&good).unwrap();
        gz.finish().unwrap();
        assert_eq!(read_level(&d.join("level.dat")).unwrap().content, ids(&["create"]));
        let _ = std::fs::remove_dir_all(d);
    }
}
