// GitHub 릴리스: CurseForge에서 받기가 막힌 파일을 만든 사람의 GitHub 릴리스에서 대신 찾는다.
// GitHub는 파일 지문(sha1)을 알려 주지 않아서, 후보 파일을 미리 받아 보고(저장하지 않고 지문만 계산) 모드팩이 알려 준 지문과 같을 때만 쓴다.
//  - 저장소는 CurseForge 모드 페이지의 소스 주소(github.com/<주인>/<저장소>)에서만 가져온다.
//  - 후보는 파일 이름과 크기가 같고, 받는 주소가 그 저장소의 releases/download 아래인 것만.
//  - 한 번에 후보 몇 개·파일 크기까지만 확인한다. 못 찾거나 인터넷 오류면 조용히 포기한다 (직접 받을 파일로 남는다).
use super::{https_host_in, is_sha1, MAX_API_BYTES};
use crate::core::http;
use futures_util::StreamExt;
use serde_json::Value;
use sha1::Digest;
use std::time::Duration;

const MAX_CANDIDATES: usize = 3;
const MAX_VERIFY_BYTES: u64 = 128 * 1024 * 1024;

// 소스 주소 → (주인, 저장소). https://github.com/owner/repo(/…)만.
pub fn repo_of(url: &str) -> Option<(String, String)> {
    if !https_host_in(url, &["github.com"]) {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    let mut seg = u.path_segments()?.filter(|s| !s.is_empty());
    let (owner, repo) = (seg.next()?, seg.next()?.trim_end_matches(".git"));
    let ok = |s: &str| !s.is_empty() && s.len() <= 100 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (ok(owner) && ok(repo)).then(|| (owner.to_string(), repo.to_string()))
}

// 릴리스 목록에서 이름·크기가 같고 그 저장소의 릴리스 파일인 받는 주소들
pub fn candidates(releases: &Value, owner: &str, repo: &str, name: &str, size: Option<u64>) -> Vec<String> {
    let prefix = format!("/{owner}/{repo}/releases/download/").to_lowercase();
    releases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true)
        .flat_map(|r| r["assets"].as_array().into_iter().flatten())
        .filter(|a| a["name"].as_str() == Some(name) && size.is_none_or(|s| a["size"].as_u64() == Some(s)))
        .filter_map(|a| a["browser_download_url"].as_str())
        .filter(|u| https_host_in(u, &["github.com"]) && url::Url::parse(u).is_ok_and(|p| p.path().to_lowercase().starts_with(&prefix)))
        .take(MAX_CANDIDATES)
        .map(String::from)
        .collect()
}

// 주소의 파일을 받아 지문만 계산한다 (저장하지 않는다). 너무 크거나 오래 걸리면 None.
async fn sha1_of_url(url: &str) -> Option<String> {
    let fut = async {
        let res = http::client().get(url).send().await.ok()?;
        if !res.status().is_success() || res.content_length().is_some_and(|n| n > MAX_VERIFY_BYTES) {
            return None;
        }
        let (mut hasher, mut total, mut stream) = (sha1::Sha1::new(), 0u64, res.bytes_stream());
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.ok()?;
            total += chunk.len() as u64;
            if total > MAX_VERIFY_BYTES {
                return None;
            }
            hasher.update(&chunk);
        }
        Some(hex::encode(hasher.finalize()))
    };
    tokio::time::timeout(Duration::from_secs(120), fut).await.ok().flatten()
}

// 소스 주소의 저장소 릴리스에서 지문이 똑같은 파일을 찾아 받는 주소를 돌려준다.
pub async fn find(source_url: &str, name: &str, sha1: &str, size: Option<u64>) -> Option<String> {
    if !is_sha1(sha1) {
        return None;
    }
    let (owner, repo) = repo_of(source_url)?;
    let api = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=30");
    let releases = http::get_json_limited(&http::client(), &api, MAX_API_BYTES, Duration::from_secs(20)).await.ok()?;
    for url in candidates(&releases, &owner, &repo, name, size) {
        if sha1_of_url(&url).await.is_some_and(|got| got.eq_ignore_ascii_case(sha1)) {
            return Some(url);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn repo_from_source_url() {
        assert_eq!(repo_of("https://github.com/Owner/my-mod"), Some(("Owner".into(), "my-mod".into())));
        assert_eq!(repo_of("https://github.com/Owner/my-mod.git/tree/main"), Some(("Owner".into(), "my-mod".into())));
        assert_eq!(repo_of("https://github.com/Owner"), None);
        assert_eq!(repo_of("https://gitlab.com/Owner/mod"), None);
        assert_eq!(repo_of("http://github.com/Owner/mod"), None);
        assert_eq!(repo_of("https://github.com.evil.example/Owner/mod"), None);
        assert_eq!(repo_of("https://github.com/../mod"), None);
    }

    #[test]
    fn only_matching_release_files() {
        let rel = json!([
            { "draft": true, "assets": [{ "name": "a.jar", "size": 10, "browser_download_url": "https://github.com/o/r/releases/download/d/a.jar" }] },
            { "assets": [
                { "name": "a.jar", "size": 10, "browser_download_url": "https://github.com/o/r/releases/download/v1/a.jar" },
                { "name": "a.jar", "size": 11, "browser_download_url": "https://github.com/o/r/releases/download/v0/a.jar" },
                { "name": "a.jar", "size": 10, "browser_download_url": "https://github.com/other/repo/releases/download/v1/a.jar" },
                { "name": "a.jar", "size": 10, "browser_download_url": "https://evil.example/o/r/releases/download/v1/a.jar" },
                { "name": "b.jar", "size": 10, "browser_download_url": "https://github.com/o/r/releases/download/v1/b.jar" }
            ] }
        ]);
        assert_eq!(candidates(&rel, "o", "r", "a.jar", Some(10)), vec!["https://github.com/o/r/releases/download/v1/a.jar"]);
        assert_eq!(candidates(&rel, "O", "R", "a.jar", Some(11)).len(), 1); // 저장소 이름 대소문자는 구별하지 않는다
        assert!(candidates(&rel, "o", "r", "c.jar", None).is_empty());
    }
}
