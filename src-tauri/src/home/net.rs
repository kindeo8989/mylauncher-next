// 연결 진단: 런처가 쓰는 곳에 실제로 접속해 보고, 닿는지와 안 닿는 이유를 쉬운 말로 알려 준다 (기존 game/net-check.js).
// 접속할 주소는 여기 고정한다. 응답 내용은 읽지 않고, 서버가 어떤 응답이든 했으면(404 포함) "닿았다"로 본다.
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(8);

const CHECKS: [(&str, &str, &str); 16] = [
    ("github", "GitHub (모드·런처 업데이트)", "https://github.com/"),
    ("mojang", "Mojang (게임 파일)", "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json"),
    ("mc-assets", "Minecraft 에셋·라이브러리", "https://resources.download.minecraft.net/"),
    ("forge", "Forge (모드 로더)", "https://maven.minecraftforge.net/"),
    ("neoforge", "NeoForge (모드 로더)", "https://maven.neoforged.net/"),
    ("fabric", "Fabric (모드 로더)", "https://meta.fabricmc.net/v2/versions/loader"),
    ("quilt", "Quilt (모드 로더)", "https://meta.quiltmc.org/v3/versions/loader"),
    ("modrinth", "Modrinth (모드·모드팩 검색)", "https://api.modrinth.com/v2/"),
    ("modrinth-cdn", "Modrinth (파일 받기)", "https://cdn.modrinth.com/"),
    ("curseforge", "CurseForge (모드·모드팩 검색)", "https://api.curseforge.com/v1/"),
    ("curseforge-cdn", "CurseForge (파일 받기)", "https://edge.forgecdn.net/"),
    ("ftb", "FTB (모드팩)", "https://api.feed-the-beast.com/v1/modpacks/public/modpack/popular/installs/1"),
    ("ms-login", "Microsoft 로그인", "https://login.live.com/"),
    ("xbox", "Xbox Live 인증", "https://user.auth.xboxlive.com/"),
    ("mc-services", "Minecraft 계정 서버", "https://api.minecraftservices.com/"),
    ("notices", "공지 서버", super::notices::SUPABASE_URL),
];

static LAST: Mutex<Option<Value>> = Mutex::new(None);

fn reason(e: &reqwest::Error) -> String {
    let text = format!("{e:?}").to_lowercase();
    if e.is_timeout() {
        "시간 안에 응답하지 않았어요".into()
    } else if text.contains("dns") || text.contains("failed to lookup") || text.contains("no such host") {
        "주소를 찾지 못했어요 (인터넷이나 DNS 문제)".into()
    } else if text.contains("refused") {
        "접속을 받지 않아요".into()
    } else if text.contains("reset") || text.contains("broken pipe") {
        "연결이 도중에 끊겼어요".into()
    } else if text.contains("certificate") || text.contains("tls") || text.contains("ssl") {
        "보안 인증서에 문제가 있어요 (PC 시계나 보안 프로그램을 확인해 보세요)".into()
    } else {
        "연결하지 못했어요".into()
    }
}

pub async fn run_checks() -> Value {
    let client = crate::core::http::with_proxy(reqwest::Client::builder()).redirect(reqwest::redirect::Policy::none()).timeout(TIMEOUT).user_agent("MyLauncher-Web").build().unwrap();
    let futs = CHECKS.iter().map(|(id, label, url)| {
        let client = client.clone();
        async move {
            let started = Instant::now();
            let r = client.get(*url).send().await;
            let ms = started.elapsed().as_millis() as u64;
            match r {
                Ok(res) if res.status().as_u16() >= 500 => json!({ "id": id, "label": label, "ok": false, "ms": ms, "reason": format!("서버에 문제가 있어요 (응답 {})", res.status().as_u16()) }),
                Ok(_) => json!({ "id": id, "label": label, "ok": true, "ms": ms }),
                Err(e) => json!({ "id": id, "label": label, "ok": false, "ms": ms, "reason": reason(&e) }),
            }
        }
    });
    let items: Vec<Value> = futures_util::future::join_all(futs).await;
    let failed = items.iter().filter(|i| i["ok"] != true).count();
    let down = failed == items.len();
    let checked_at = chrono::Utc::now().timestamp_millis();
    let result = json!({ "checkedAt": checked_at, "overall": if down { "bad" } else if failed > 0 { "warn" } else { "ok" }, "internetDown": down, "items": items });
    *LAST.lock().unwrap() = Some(result.clone());
    result
}

// 사람이 읽는 글 (로그·문제 보고 파일용)
pub fn format_report(r: &Value) -> Vec<String> {
    let mut lines: Vec<String> = r["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let label = i["label"].as_str().unwrap_or("");
            if i["ok"] == true {
                format!("정상  {label} ({}ms)", i["ms"])
            } else {
                format!("실패  {label} — {}", i["reason"].as_str().unwrap_or(""))
            }
        })
        .collect();
    if r["internetDown"] == true {
        lines.push("→ 모든 곳에 닿지 않아요. 인터넷 연결이나 방화벽을 먼저 확인해 보세요.".into());
    }
    lines
}

pub fn last_report_lines() -> Vec<String> {
    LAST.lock().unwrap().as_ref().map(format_report).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_lines() {
        let r = json!({ "internetDown": false, "items": [{ "label": "GitHub", "ok": true, "ms": 12 }, { "label": "Forge", "ok": false, "reason": "시간 안에 응답하지 않았어요" }] });
        assert_eq!(format_report(&r), vec!["정상  GitHub (12ms)", "실패  Forge — 시간 안에 응답하지 않았어요"]);
    }
}
