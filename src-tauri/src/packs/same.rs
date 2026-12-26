// 같은 모드 알아보기: 모드팩은 파일을 이름으로만 기억하는데, 사용자가 모드를 끄거나(X.jar.disabled) 따로 새 버전으로 바꾸면 이름이 달라진다.
// 새 파일을 넣은 뒤 넣기 전의 mods 폴더(scan)와 견줘서 정리한다(Settle). 같은 모드인지는 파일 이름이나 jar 자신의 첫 modId로 본다 (conflicts::own_info).
//  - 꺼 둔 모드팩 모드는 새 파일도 꺼 둔다. 옛 파일은 휴지통으로.
//  - 모드팩 파일은 없고 사용자가 넣은 같은 모드만 있으면 하나만 남긴다: 사용자 것이 더 새 버전이고 이 인스턴스에 맞으면 사용자 것, 아니면 모드팩 것(사용자 것은 휴지통).
//  - 고정한 모드는 언제나 사용자 것을 남긴다.
//  - 확실하지 않으면(modId를 못 읽음, 한쪽에만 있는 모드가 들어 있음, 모드팩 파일과 사용자 파일이 전부터 같이 있음) 아무것도 치우지 않는다.
// 모드팩 파일 목록에는 껐거나 넣지 않은 것도 그대로 적는다 (끄기 표시 없는 이름): 다음 업데이트가 이어서 알아본다. 사용자 파일은 적지 않는다.
use super::unfinished::{remove_retry, rename_retry, trash_retry};
use super::*;
use crate::mods::conflicts::{self, Own};
use crate::mods::list::local_mod_name;

// 바꾸기 전 mods 폴더의 모드 하나
pub(crate) struct Have {
    file: String, // 폴더에 있는 이름
    base: String, // ".disabled"를 뗀 이름
    off: bool,
    ours: bool, // 모드팩이 넣은 파일
    own: Option<Own>,
}

impl Have {
    fn rel(&self) -> String {
        format!("mods/{}", self.base)
    }
}

// ours·skip은 끄기 표시를 뗀 경로("mods/이름.jar")를 받는다. skip: 받다 만 파일처럼 "있던 것"으로 보지 않을 켜진 파일
pub(crate) fn scan(mods: &Path, mc: &str, loader: &str, ours: &(dyn Fn(&str) -> bool + Sync), skip: &(dyn Fn(&str) -> bool + Sync)) -> Vec<Have> {
    let mut files: Vec<String> =
        std::fs::read_dir(mods).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.file_name().to_string_lossy().to_string()).collect();
    files.sort();
    let read = |file: &String| {
        let (base, off) = local_mod_name(file)?;
        let mut have = Have { file: file.clone(), base: base.to_string(), off, ours: false, own: None };
        if !off && skip(&have.rel()) {
            return None;
        }
        have.ours = ours(&have.rel());
        have.own = conflicts::own_info(&mods.join(file), mc, loader);
        Some(have)
    };
    system::par_map(&files, read).into_iter().flatten().collect()
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn same_mod(a: &Option<Own>, b: &Option<Own>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.main == b.main)
}

// a가 b의 모드를 모두 담고 있는가 (b를 치워도 없어지는 모드가 없다)
fn covers(a: &Option<Own>, b: &Option<Own>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if b.ids.iter().all(|i| a.ids.contains(i)))
}

fn newer(a: &Option<Own>, b: &Option<Own>) -> bool {
    let version = |o: &Option<Own>| o.as_ref().and_then(|o| o.version.clone());
    matches!((version(a), version(b)), (Some(a), Some(b)) if crate::core::version::compare_versions(&a, &b).is_gt())
}

// mods 폴더 바로 아래의 jar면 그 이름
fn mod_name(rel: &str) -> Option<String> {
    let rel = rel.replace('\\', "/");
    let (folder, name) = rel.split_once('/')?;
    (folder.eq_ignore_ascii_case("mods") && !name.contains('/') && name.to_lowercase().ends_with(".jar")).then(|| name.to_string())
}

pub(crate) struct Settle<'a> {
    pub(crate) dir: &'a Path,
    pub(crate) mc: &'a str,
    pub(crate) loader: &'a str,
    pub(crate) before: &'a [Have],
    pub(crate) pinned: &'a dyn Fn(&str) -> bool,
    // 지난 버전이 넣은 파일을 아는가. 모르면(옛 기록·깨진 기록) 켜 둔 같은 모드는 여기서 고르지 않고 old_same_mods가 치운다
    pub(crate) known: &'a dyn Fn(&str) -> bool,
    pub(crate) new_mc: bool, // 마인크래프트 버전이 바뀌는 업데이트: 옛 버전용 사용자 모드를 남기지 않게 버전 조건을 엄격하게 본다
    pub(crate) trash: Trash,
}

// 한 일 (파일 이름들)
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Settled {
    pub(crate) off: Vec<String>,    // 꺼 둔 채로 넣은 새 파일
    pub(crate) kept: Vec<String>,   // 모드팩 것 대신 남긴 사용자 파일
    pub(crate) unused: Vec<String>, // 그래서 넣지 않은 모드팩 파일
    pub(crate) moved: Vec<String>,  // 모드팩 것으로 바꾸고 휴지통으로 보낸 사용자 파일
    pub(crate) stuck: Vec<String>,  // 다른 프로그램이 쓰고 있어서 치우지 못한 사용자 파일
}

impl Settle<'_> {
    // new: 방금 넣은 모드팩 파일들의 경로. 오류면 부른 쪽이 되돌린다.
    pub(crate) fn run(&self, new: &[String]) -> Result<Settled, String> {
        let mods = self.dir.join("mods");
        let new: Vec<String> = new.iter().filter_map(|r| mod_name(r)).filter(|n| mods.join(n).is_file()).collect();
        let own = system::par_map(&new, |n| conflicts::own_info(&mods.join(n), self.mc, self.loader));
        let is_new = |h: &Have| new.iter().any(|n| same_name(n, &h.base));
        let mut done = Settled::default();
        for (name, own) in new.iter().zip(&own) {
            let same: Vec<&Have> = self.before.iter().filter(|h| same_name(&h.base, name) || same_mod(&h.own, own)).collect();
            let (ours, users): (Vec<&Have>, Vec<&Have>) = same.into_iter().partition(|h| h.ours || same_name(&h.base, name));
            let had = ours.iter().any(|h| same_name(&h.base, name));
            let others = || ours.iter().chain(&users).filter(|h| !is_new(h));
            let mut keep = if had { None } else { others().find(|h| (self.pinned)(&h.rel()) && covers(&h.own, own)) };
            if keep.is_none() && ours.is_empty() {
                if users.is_empty() || (users.iter().any(|h| !h.off) && !(self.known)(&format!("mods/{name}"))) {
                    continue;
                }
                keep = others().find(|h| newer(&h.own, own) && covers(&h.own, own) && self.fits(h));
            }
            if let Some(h) = keep {
                remove_retry(&mods.join(name)).map_err(|e| format!("{name}: {e}"))?;
                done.kept.push(h.file.clone());
                done.unused.push(name.clone());
                continue;
            }
            // 꺼 둔 것만 있었으면 새 파일도 끈다. 모드팩 파일이 있었으면 그 파일의 상태만 따른다 (사용자가 대신 켜 둔 다른 파일은 그대로)
            let off = if ours.is_empty() { users.iter().all(|h| h.off) } else { ours.iter().all(|h| h.off) };
            for h in others().filter(|h| if h.ours { off } else { ours.is_empty() && covers(own, &h.own) && !(self.pinned)(&h.rel()) }) {
                match trash_retry(self.trash, &mods.join(&h.file)) {
                    Ok(()) if !h.ours => done.moved.push(h.file.clone()),
                    Ok(()) => {}
                    Err(_) => done.stuck.push(h.file.clone()),
                }
            }
            if off {
                self.switch_off(&mods, name)?;
                done.off.push(name.clone());
            }
        }
        Ok(done)
    }

    fn fits(&self, h: &Have) -> bool {
        let jar = self.dir.join("mods").join(&h.file);
        if self.new_mc {
            return crate::mods::compat::check_jar_with(&jar, self.mc, self.loader, false).is_none();
        }
        conflicts::read_jar(&jar, self.mc, self.loader).compat.is_none()
    }

    fn switch_off(&self, mods: &Path, name: &str) -> Result<(), String> {
        let (on, off) = (mods.join(name), mods.join(format!("{name}.disabled")));
        let fail = |e: std::io::Error| format!("꺼 둔 모드 {name}을(를) 새 버전으로 바꾸지 못했어요. ({e})");
        if off.exists() {
            let sha1 = |f: &Path| download::sha1_file(f);
            let same = sha1(&off).is_some_and(|a| sha1(&on) == Some(a));
            // 같은 파일이거나, 옛 파일이 잠겨 있으면 꺼 둔 것을 그대로 둔다 (켜진 채로 남기지 않는다)
            if same || trash_retry(self.trash, &off).is_err() {
                return remove_retry(&on).map_err(fail);
            }
        }
        rename_retry(&on, &off).map_err(fail)
    }
}

// 방금 받은 의존 모드(added) 가운데 전부터 있던 모드와 같은 것을 지운다 (다른 사이트에서 받아 파일이 달라도 modId로 안다). 돌려주는 것: 지운 이름
pub(crate) fn drop_added(mods: &Path, before: &[Have], added: &[String], mc: &str, loader: &str) -> Vec<String> {
    let twice = |n: &&String| {
        let own = conflicts::own_info(&mods.join(n), mc, loader);
        before.iter().any(|h| same_mod(&h.own, &own) && covers(&h.own, &own)) && remove_retry(&mods.join(n)).is_ok()
    };
    added.iter().filter(twice).cloned().collect()
}
