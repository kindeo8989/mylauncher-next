use super::*;

#[tauri::command]
pub fn packs_providers() -> Value {
    json!({ "modrinth": true, "curseforge": curseforge::key().is_some(), "curseforgeKeyFile": paths::user_data().join(curseforge::KEY_FILE).to_string_lossy() })
}

// 모드팩 찾기 필터: 정렬(relevance·downloads·follows·newest·updated, 빈 값이면 자동), 마인크래프트 버전, 모드 로더, 분류. 비어 있으면 그 조건은 쓰지 않는다.
// FTB는 정렬·필터를 지원하지 않아 무시한다.
#[derive(Default)]
pub struct Filters {
    pub sort: String,
    pub mc: String,
    pub loader: String,
    pub categories: Vec<String>,
}

// 분류는 영문 소문자·숫자·-·+만 (주소 조건에 넣기 전에 검사)
pub(super) fn safe_filter_word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '+')
}

// 버전 목록의 한 쪽 크기 (찾기 화면의 버전 칸)
pub(crate) const VERSION_PAGE: usize = 50;
// page쪽의 첫 줄 번호 (너무 큰 쪽은 막는다)
pub(crate) fn page_index(page: u32) -> usize {
    page.min(10_000) as usize * VERSION_PAGE
}

// 한 번에 다 받는 목록(Modrinth·FTB)을 마인크래프트 버전·로더로 거르고 page쪽만. 빈 값은 거르지 않는다
pub(super) fn page_rows(list: Vec<Value>, mc: &str, loader: &str, page: u32) -> (Vec<Value>, u64) {
    let has = |v: &Value, key: &str, want: &str| want.is_empty() || v[key].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(want))));
    let kept: Vec<Value> = list.into_iter().filter(|v| has(v, "mc", mc) && has(v, "loaders", loader)).collect();
    let total = kept.len() as u64;
    (kept.into_iter().skip(page_index(page)).take(VERSION_PAGE).collect(), total)
}

pub(crate) fn clean_filters(sort: &str, mc: &str, loader: &str, categories: &[String]) -> Result<Filters, String> {
    if !sort.is_empty() && !["relevance", "downloads", "follows", "newest", "updated", "popularity", "category", "gameversion", "name", "author"].contains(&sort) {
        return Err("정렬 방법이 올바르지 않아요.".into());
    }
    if !mc.is_empty() && !instance::safe_version(mc) {
        return Err("마인크래프트 버전이 올바르지 않아요.".into());
    }
    if !loader.is_empty() && !["forge", "neoforge", "fabric", "quilt", "paper", "purpur", "folia", "spigot", "craftbukkit"].contains(&loader) {
        return Err("모드 로더가 올바르지 않아요.".into());
    }
    if categories.len() > 8 || !categories.iter().all(|c| safe_filter_word(c)) {
        return Err("분류 이름이 올바르지 않아요.".into());
    }
    Ok(Filters { sort: sort.into(), mc: mc.into(), loader: loader.into(), categories: categories.to_vec() })
}

// 고를 수 있는 분류 목록: { categories: [{ id, name }] } (FTB는 빈 목록)
#[tauri::command]
pub async fn packs_categories(provider: String) -> Value {
    let r = match provider.as_str() {
        "modrinth" => modrinth::categories().await,
        "curseforge" => curseforge::categories().await,
        "ftb" => Ok(vec![]),
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(list) => json!({ "ok": true, "categories": list }),
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub async fn packs_search(provider: String, query: String, offset: u32, sort: Option<String>, mc: Option<String>, loader: Option<String>, categories: Option<Vec<String>>) -> Value {
    let q: String = query.chars().filter(|c| !c.is_control()).take(100).collect();
    let filters = match clean_filters(sort.as_deref().unwrap_or(""), mc.as_deref().unwrap_or(""), loader.as_deref().unwrap_or(""), &categories.unwrap_or_default()) {
        Ok(f) => f,
        Err(e) => return fail(e),
    };
    let r = match provider.as_str() {
        "modrinth" => modrinth::search(&q, offset.min(10_000), &filters).await,
        "curseforge" => curseforge::search(&q, offset.min(10_000), &filters).await,
        "ftb" => ftb::search(&q, offset.min(10_000)).await,
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(mut v) => {
            v["ok"] = true.into();
            v
        }
        Err(e) => fail(e),
    }
}

// 제작자 이름(Modrinth)·숫자 id(CurseForge)로 안전한지 본다. 주소에 넣기 전에 검사
pub(super) fn safe_author(provider: &str, who: &str) -> bool {
    match provider {
        "curseforge" => !who.is_empty() && who.len() <= 12 && who.chars().all(|c| c.is_ascii_digit()),
        "modrinth" => !who.is_empty() && who.len() <= 40 && who.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        _ => false,
    }
}

// 제작자 페이지: 그 제작자의 모든 종류(모드팩·모드·…, 각 줄의 kind) 전부(최대 100). { ok, hits, total, profile: { icon, created } }. who는 Modrinth는 이름, CurseForge는 숫자 id. org가 true면 who는 Modrinth 단체의 id. FTB는 없다.
#[tauri::command]
pub async fn packs_by_author(provider: String, who: String, org: Option<bool>) -> Value {
    let org = org == Some(true);
    if !safe_author(&provider, &who) || (org && provider != "modrinth") {
        return fail("제작자를 다시 골라 주세요.");
    }
    let r = match provider.as_str() {
        "modrinth" if org => modrinth::by_org(&who).await,
        "modrinth" => modrinth::by_author(&who).await,
        _ => curseforge::by_author(&who).await,
    };
    match r {
        Ok(mut v) => {
            v["ok"] = true.into();
            v
        }
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub async fn packs_versions(provider: String, project_id: String, mc: Option<String>, loader: Option<String>, page: Option<u32>) -> Value {
    if !safe_api_id(&project_id) {
        return fail("모드팩을 다시 골라 주세요.");
    }
    // 쪽을 주면(상세의 버전 칸) 거른 뒤 그 쪽 50개와 전체 수. 안 주면 예전처럼 받은 목록 그대로 (빠른 설치·업데이트가 쓴다)
    if let Some(page) = page {
        let f = match clean_filters("", mc.as_deref().unwrap_or(""), loader.as_deref().unwrap_or(""), &[]) {
            Ok(f) => f,
            Err(e) => return fail(e),
        };
        let r = match provider.as_str() {
            "curseforge" => curseforge::versions_page(&project_id, &f.mc, &f.loader, page).await,
            "modrinth" => modrinth::versions(&project_id).await.map(|l| page_rows(l, &f.mc, &f.loader, page)),
            "ftb" => ftb::versions(&project_id).await.map(|l| page_rows(l, &f.mc, &f.loader, page)),
            _ => Err("모르는 곳이에요.".into()),
        };
        return match r {
            Ok((v, total)) => json!({ "ok": true, "versions": v, "total": total }),
            Err(e) => fail(e),
        };
    }
    let r = match provider.as_str() {
        "modrinth" => modrinth::versions(&project_id).await,
        "curseforge" => curseforge::versions(&project_id).await,
        "ftb" => ftb::versions(&project_id).await,
        _ => Err("모르는 곳이에요.".into()),
    };
    match r {
        Ok(v) => json!({ "ok": true, "versions": v }),
        Err(e) => fail(e),
    }
}
