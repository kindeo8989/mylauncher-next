// 마인크래프트 스킨(캐릭터 그림)을 가져온다 (기존 account/skin.js). 읽기 전용이고 로그인 정보는 쓰지 않는다.
// 순서: UUID → Mojang 세션 서버에서 프로필 → 스킨 사진 주소 → textures.minecraft.net에서 PNG 받기.
// 인터넷에서 온 값은 믿지 않는다: 주소 모양, 크기, PNG 여부를 검사하고, 화면에는 검사한 PNG(data URL)만 보낸다.
use crate::core::{http, jsonfile};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_SKIN_BYTES: usize = 200 * 1024;
const MAX_PROFILE_CHARS: usize = 100_000;
const TIMEOUT: Duration = Duration::from_secs(8);
const MEMORY: Duration = Duration::from_secs(10 * 60); // 성공한 결과는 10분 동안 기억한다
const PNG_PREFIX: &str = "data:image/png;base64,";

type SkinMemo = HashMap<String, (Instant, String, bool)>;
static MEMO: Mutex<Option<SkinMemo>> = Mutex::new(None);

// 스킨을 바꾼 뒤: 기억해 둔 결과를 잊어 홈의 얼굴이 바로 바뀌게 한다
pub fn forget(uuid: &str) {
    if let Some(id) = clean_uuid(uuid) {
        MEMO.lock().unwrap().get_or_insert_with(HashMap::new).remove(&id);
    }
}

// UUID는 하이픈이 있든 없든 16진수 32자일 때만 쓴다. 소문자 32자로 바꿔 돌려준다.
pub fn clean_uuid(v: &str) -> Option<String> {
    let hex: String = v.replace('-', "").to_lowercase();
    (hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
}

// 스킨 사진은 textures.minecraft.net의 /texture/<16진수> 주소만 인정한다. https로 받는다.
pub fn to_skin_url(v: &str) -> Option<String> {
    if v.len() > 200 {
        return None;
    }
    let v = v.trim();
    let rest = v.strip_prefix("http://textures.minecraft.net/texture/").or_else(|| v.strip_prefix("https://textures.minecraft.net/texture/"))?;
    let ok = (16..=64).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| format!("https://textures.minecraft.net/texture/{}", rest.to_lowercase()))
}

// 프로필 JSON에서 스킨 주소와 팔 모양(slim)을 꺼낸다. 스킨이 없으면 None.
pub fn parse_profile(v: &Value) -> Option<(String, bool)> {
    let prop = v["properties"].as_array()?.iter().find(|p| p["name"] == "textures")?;
    let value = prop["value"].as_str()?;
    if value.len() > MAX_PROFILE_CHARS {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(value).ok()?;
    let textures: Value = serde_json::from_slice(&decoded).ok()?;
    let skin = &textures["textures"]["SKIN"];
    let url = to_skin_url(skin["url"].as_str()?)?;
    Some((url, skin["metadata"]["model"] == "slim"))
}

// 스킨 PNG는 64x64 또는 64x32 크기만 인정한다 (PNG 머리말에서 크기를 읽는다).
pub fn is_valid_skin_png(b: &[u8]) -> bool {
    if b.len() < 33 || b[..8] != [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a] || &b[12..16] != b"IHDR" {
        return false;
    }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
    w == 64 && (h == 64 || h == 32)
}

fn data_url(png: &[u8]) -> String {
    format!("{PNG_PREFIX}{}", base64::engine::general_purpose::STANDARD.encode(png))
}

fn read_cache(file: &Path) -> Option<(String, bool)> {
    let v = jsonfile::read_json_value(file)?;
    let png = base64::engine::general_purpose::STANDARD.decode(v["dataUrl"].as_str()?.strip_prefix(PNG_PREFIX)?).ok()?;
    is_valid_skin_png(&png).then(|| (data_url(&png), v["slim"] == true))
}

// { ok: true, dataUrl, slim, fromCache } 또는 { ok: false, error }. 오류를 던지지 않는다.
pub async fn load_skin(uuid: &str, cache_dir: PathBuf) -> Value {
    let Some(id) = clean_uuid(uuid) else { return json!({ "ok": false, "error": "계정 번호(UUID)가 올바르지 않아요." }) };
    if let Some((at, url, slim)) = MEMO.lock().unwrap().get_or_insert_with(HashMap::new).get(&id).cloned() {
        if at.elapsed() < MEMORY {
            return json!({ "ok": true, "dataUrl": url, "slim": slim, "fromCache": true });
        }
    }
    let cache_file = cache_dir.join(format!("{id}.json"));
    let client = http::client_no_redirect();
    let result: Result<Option<(String, bool)>, String> = async {
        let bytes = http::get_limited(&client, &format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}"), MAX_PROFILE_CHARS, TIMEOUT, &[]).await.map_err(|e| e.to_string())?;
        // 프로필이 없으면 Mojang은 빈 응답(204)을 준다.
        let found = if bytes.is_empty() { None } else { serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| parse_profile(&v)) };
        let Some((url, slim)) = found else { return Ok(None) };
        let png = http::get_limited(&client, &url, MAX_SKIN_BYTES, TIMEOUT, &[]).await.map_err(|e| e.to_string())?;
        if !is_valid_skin_png(&png) {
            return Err("스킨 사진 모양이 올바르지 않아요.".into());
        }
        Ok(Some((data_url(&png), slim)))
    }
    .await;
    match result {
        Ok(None) => json!({ "ok": false, "error": "이 계정은 스킨이 없어서 기본 캐릭터를 써요.", "noSkin": true }),
        Ok(Some((url, slim))) => {
            MEMO.lock().unwrap().get_or_insert_with(HashMap::new).insert(id, (Instant::now(), url.clone(), slim));
            let _ = jsonfile::write_json(&cache_file, &json!({ "dataUrl": url, "slim": slim }), false);
            json!({ "ok": true, "dataUrl": url, "slim": slim, "fromCache": false })
        }
        // 인터넷 문제나 Mojang 서버가 바쁠 때: 마지막으로 저장해 둔 스킨이 있으면 그걸 보여 준다.
        Err(e) => match read_cache(&cache_file) {
            Some((url, slim)) => json!({ "ok": true, "dataUrl": url, "slim": slim, "fromCache": true }),
            None => json!({ "ok": false, "error": format!("스킨을 가져오지 못했어요. ({e})") }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_and_url_checks() {
        assert_eq!(clean_uuid("069A79F4-44E9-4726-A5BE-FCA90E38AAF5").unwrap(), "069a79f444e94726a5befca90e38aaf5");
        assert!(clean_uuid("../etc").is_none());
        assert!(to_skin_url("http://textures.minecraft.net/texture/abcdef0123456789").unwrap().starts_with("https://"));
        assert!(to_skin_url("https://evil.net/texture/abcdef0123456789").is_none());
        assert!(to_skin_url("https://textures.minecraft.net/texture/zz").is_none());
    }

    #[test]
    fn png_size_check() {
        let mut png = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&64u32.to_be_bytes());
        png.extend_from_slice(&64u32.to_be_bytes());
        png.extend_from_slice(&[0; 9]);
        assert!(is_valid_skin_png(&png));
        png[23] = 100;
        assert!(!is_valid_skin_png(&png));
    }

    #[test]
    fn profile_parsing() {
        let tex = base64::engine::general_purpose::STANDARD.encode(r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/0123456789abcdef","metadata":{"model":"slim"}}}}"#);
        let v = json!({ "properties": [{ "name": "textures", "value": tex }] });
        let (url, slim) = parse_profile(&v).unwrap();
        assert!(url.starts_with("https://textures.minecraft.net/texture/"));
        assert!(slim);
    }
}
