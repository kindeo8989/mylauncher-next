// 고를 수 있는 버전 목록: 마인크래프트(Mojang), Forge, NeoForge, Fabric, Quilt. 모두 각 프로젝트의 공식 목록 서버에서 받는다.
// 목록은 10분 동안 기억해 둔다 (화면을 열 때마다 다시 받지 않게).
use crate::core::http;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FORGE_LIST: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json";
const FORGE_PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEOFORGE_LIST: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const NEOFORGE_LEGACY_LIST: &str = "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge";
const KEEP: Duration = Duration::from_secs(600);
const MAX_BYTES: usize = 16 * 1024 * 1024;

static CACHE: Mutex<Option<HashMap<String, (Instant, Value)>>> = Mutex::new(None);

async fn cached(url: &str) -> Result<Value, String> {
    if let Some((at, v)) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(url) {
        if at.elapsed() < KEEP {
            return Ok(v.clone());
        }
    }
    let v = http::get_json_limited(&http::client(), url, MAX_BYTES, Duration::from_secs(15)).await.map_err(|e| format!("버전 목록을 받지 못했어요. ({e})"))?;
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(url.to_string(), (Instant::now(), v.clone()));
    Ok(v)
}

// 버전 글자를 숫자 묶음으로 바꿔 최신 순으로 정렬할 때 쓴다 ("47.4.26" → [47,4,26]).
fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(0)).collect()
}

// NeoForge 버전에서 마인크래프트 버전을 알아낸다: "21.1.200" → "1.21.1", "20.2.88" → "1.20.2", "21.0.167" → "1.21".
// 연도식 버전(예: "26.1.0.5")은 앞 두 칸이 마인크래프트 버전이다 → "26.1".
pub fn neoforge_mc(v: &str) -> Option<String> {
    let p: Vec<&str> = v.split(['.', '-']).collect();
    let (a, b): (u32, u32) = (p.first()?.parse().ok()?, p.get(1)?.parse().ok()?);
    Some(if a >= 25 {
        format!("{a}.{b}")
    } else if b == 0 {
        format!("1.{a}")
    } else {
        format!("1.{a}.{b}")
    })
}

// Forge 목록 한 줄("1.20.1-47.4.26")에서 로더 버전 부분만 뗀다.
pub fn forge_part<'a>(full: &'a str, mc: &str) -> Option<&'a str> {
    full.strip_prefix(mc)?.strip_prefix('-').filter(|s| !s.is_empty())
}

// 목록에서 이 Forge 버전의 진짜 이름을 찾는다. 1.7.10·1.8.9 등은 "10.13.4.1614-1.7.10"처럼 뒤에 글자가 더 붙은 빌드가 있다.
// 붙는 빌드와 글자가 들쭉날쭉해서("-1.7.10", "-1710ls", "-mc172", "-1.9.0") 규칙으로 만들지 않고 목록을 본다.
fn full_forge(list: &Value, mc: &str, lv: &str) -> Option<String> {
    let all = || list[mc].as_array().into_iter().flatten().filter_map(|v| forge_part(v.as_str()?, mc));
    let same = all().find(|v| *v == lv);
    same.or_else(|| all().find(|v| v.strip_prefix(lv).is_some_and(|rest| rest.starts_with('-')))).map(String::from)
}

// 모드팩과 다른 런처는 뒤에 붙는 글자를 빼고 적는다(forge-10.13.4.1614). 설치 파일 주소를 만들기 전에 진짜 버전으로 바꾼다.
// 1.13부터는 붙지 않으므로 목록을 받지 않는다. 목록을 받지 못했거나 목록에 없으면 그대로 둔다.
pub async fn installer_version(loader: &str, mc: &str, lv: &str) -> String {
    if !crate::mods::compat::is_legacy_forge(loader, mc) {
        return lv.to_string();
    }
    let list = cached(FORGE_LIST).await.unwrap_or(Value::Null);
    full_forge(&list, mc, lv).filter(|v| crate::game::instance::safe_version(v)).unwrap_or_else(|| lv.to_string())
}

#[tauri::command]
pub async fn versions_minecraft() -> Value {
    match cached(crate::game::install::VERSION_MANIFEST).await {
        Ok(m) => {
            let list: Vec<Value> = m["versions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|v| v["id"].as_str().is_some_and(crate::game::instance::safe_version))
                .map(|v| json!({ "id": v["id"], "type": v["type"], "releaseTime": v["releaseTime"] }))
                .collect();
            json!({ "ok": true, "latest": m["latest"], "versions": list })
        }
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

async fn loader_versions(loader: &str, mc: &str) -> Result<Vec<Value>, String> {
    let item = |v: &str, mark: bool| json!({ "version": v, "recommended": mark });
    match loader {
        "forge" => {
            let list = cached(FORGE_LIST).await?;
            let promos = cached(FORGE_PROMOS).await.unwrap_or(Value::Null);
            let rec = promos["promos"][format!("{mc}-recommended")].as_str().map(String::from);
            let mut out: Vec<&str> = list[mc].as_array().into_iter().flatten().filter_map(|v| forge_part(v.as_str()?, mc)).filter(|v| crate::game::instance::safe_version(v)).collect();
            out.sort_by_key(|a| std::cmp::Reverse(version_key(a)));
            Ok(out.into_iter().map(|v| item(v, rec.as_deref() == Some(v))).collect())
        }
        "neoforge" => {
            let mut out: Vec<String> = if mc == "1.20.1" {
                let list = cached(NEOFORGE_LEGACY_LIST).await?;
                list["versions"].as_array().into_iter().flatten().filter_map(|v| forge_part(v.as_str()?, mc)).map(String::from).collect()
            } else {
                let list = cached(NEOFORGE_LIST).await?;
                list["versions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|v| neoforge_mc(v).as_deref() == Some(mc)).map(String::from).collect()
            };
            out.retain(|v| crate::game::instance::safe_version(v));
            out.sort_by_key(|a| std::cmp::Reverse(version_key(a)));
            // 시험판(-beta)이 아닌 가장 최신 버전에 '추천' 표시
            let rec = out.iter().find(|v| !v.contains("beta") && !v.contains("alpha")).cloned();
            Ok(out.iter().map(|v| item(v, rec.as_ref() == Some(v))).collect())
        }
        "fabric" | "quilt" => {
            let url = if loader == "fabric" { format!("https://meta.fabricmc.net/v2/versions/loader/{mc}") } else { format!("https://meta.quiltmc.org/v3/versions/loader/{mc}") };
            let list = cached(&url).await?;
            let mut all: Vec<(String, bool)> = list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| Some((e["loader"]["version"].as_str()?.to_string(), e["loader"]["stable"] == true)))
                .filter(|(v, _)| crate::game::instance::safe_version(v))
                .collect();
            if loader == "quilt" {
                all.sort_by_key(|a| std::cmp::Reverse(version_key(&a.0))); // Quilt 목록은 순서가 뒤섞여 온다
            }
            // Fabric은 안정판 표시가 있고, Quilt는 없어서 시험판(-beta)이 아닌 첫 버전을 추천한다 (목록은 최신 순으로 온다)
            let rec = all.iter().find(|(v, stable)| *stable || (loader == "quilt" && !v.contains('-'))).map(|(v, _)| v.clone());
            Ok(all.iter().map(|(v, _)| item(v, rec.as_ref() == Some(v))).collect())
        }
        // 플러그인 서버(내 서버 만들기): 빌드 번호 목록. 그 마인크래프트 버전이 없으면 빈 목록.
        "paper" | "purpur" | "folia" | "spigot" | "craftbukkit" => crate::game::server::paper::builds(loader, mc).await,
        _ => Err("모르는 모드 로더예요.".into()),
    }
}

#[tauri::command]
pub async fn versions_loader(loader: String, mc_version: String) -> Value {
    if !crate::game::instance::safe_version(&mc_version) {
        return json!({ "ok": false, "error": "마인크래프트 버전을 다시 골라 주세요." });
    }
    match loader_versions(&loader, &mc_version).await {
        Ok(v) => json!({ "ok": true, "versions": v }),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_mapping() {
        assert_eq!(neoforge_mc("21.1.200").unwrap(), "1.21.1");
        assert_eq!(neoforge_mc("20.2.88").unwrap(), "1.20.2");
        assert_eq!(neoforge_mc("21.0.167").unwrap(), "1.21");
        assert_eq!(neoforge_mc("26.1.0.5-beta").unwrap(), "26.1");
        assert!(neoforge_mc("x").is_none());
        assert_eq!(forge_part("1.20.1-47.4.26", "1.20.1"), Some("47.4.26"));
        assert_eq!(forge_part("1.20.10-1.0", "1.20.1"), None);
        assert_eq!(forge_part("1.7.10-10.13.4.1614-1.7.10", "1.7.10"), Some("10.13.4.1614-1.7.10"));
        assert!(version_key("47.4.26") > version_key("47.4.9"));
    }

    #[test]
    fn finds_full_forge_version() {
        let list = json!({
            "1.7.10": ["1.7.10-10.13.2.1291", "1.7.10-10.13.3.1401-1710ls", "1.7.10-10.13.4.1614-1.7.10"],
            "1.9": ["1.9-12.16.1.1934", "1.9-12.16.1.1938-1.9.0"],
            "1.12.2": ["1.12.2-14.23.5.2860", "1.12.2-14.23.5.2859"],
        });
        for (mc, lv, want) in [
            ("1.7.10", "10.13.4.1614", Some("10.13.4.1614-1.7.10")),
            ("1.7.10", "10.13.4.1614-1.7.10", Some("10.13.4.1614-1.7.10")), // 런처 목록에서 고른 것은 이미 진짜 이름
            ("1.7.10", "10.13.2.1291", Some("10.13.2.1291")),
            ("1.7.10", "10.13.3.1401", Some("10.13.3.1401-1710ls")),
            ("1.9", "12.16.1.1938", Some("12.16.1.1938-1.9.0")),
            ("1.12.2", "14.23.5.2860", Some("14.23.5.2860")),
            ("1.7.10", "10.13.4.161", None), // 앞부분만 같은 다른 빌드
            ("1.8.9", "11.15.1.2318", None),
        ] {
            assert_eq!(full_forge(&list, mc, lv).as_deref(), want, "{mc} {lv}");
        }
        assert_eq!(full_forge(&Value::Null, "1.7.10", "10.13.4.1614"), None);
    }

    // 실제 서버 확인 (평소엔 건너뜀): cargo test live_versions -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_versions() {
        let mc = versions_minecraft().await;
        assert_eq!(mc["ok"], true);
        println!("minecraft: {} versions, latest {}", mc["versions"].as_array().unwrap().len(), mc["latest"]);
        for (loader, v) in [("forge", "1.20.1"), ("neoforge", "1.21.1"), ("neoforge", "1.20.1"), ("fabric", "1.20.1"), ("quilt", "1.20.1"), ("forge", "1.12.2")] {
            let r = loader_versions(loader, v).await.unwrap();
            assert!(!r.is_empty(), "{loader} {v}");
            println!("{loader} {v}: {} versions, first {}, recommended {:?}", r.len(), r[0]["version"], r.iter().find(|x| x["recommended"] == true).map(|x| x["version"].clone()));
        }
    }
}
