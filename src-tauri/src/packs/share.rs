// 모드팩 공유 코드: Modrinth·CurseForge·FTB에서 설치한 모드팩 인스턴스를 친구에게 짧은 글자 하나로 알려 준다.
// 코드 모양: "ML1-" + base32(제공처 한 글자 | 모드팩 번호 | 버전 번호 + 확인 한 바이트)를 5글자씩 끊어 붙인 것. 서버가 필요 없고 런처 밖으로 보내는 것도 없다.
// 받는 쪽은 코드를 검사(글자·길이·제공처·번호 모양)한 뒤 모드팩 이름·버전을 API로 확인해서 보여 주고, 그다음에 기존 설치(packs_install)를 쓴다.
use super::{curseforge, ftb, modrinth, safe_api_id};
use crate::game::instance;
use serde_json::{json, Value};

const PREFIX: &str = "ML1";
const MAX_CODE_CHARS: usize = 200;
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn letter(provider: &str) -> Option<char> {
    match provider {
        "modrinth" => Some('M'),
        "curseforge" => Some('C'),
        "ftb" => Some('F'),
        _ => None,
    }
}

fn provider_of(letter: &str) -> Option<&'static str> {
    match letter {
        "M" => Some("modrinth"),
        "C" => Some("curseforge"),
        "F" => Some("ftb"),
        _ => None,
    }
}

fn base32(bytes: &[u8]) -> String {
    let (mut out, mut buf, mut bits) = (String::new(), 0u32, 0u32);
    for b in bytes {
        buf = (buf << 8) | *b as u32;
        bits += 8;
        while bits >= 5 {
            out.push(ALPHABET[((buf >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn unbase32(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut buf, mut bits) = (vec![], 0u32, 0u32);
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|a| *a == c)? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push(((buf >> (bits - 8)) & 0xff) as u8);
            bits -= 8;
        }
    }
    // 남는 비트는 0이어야 한다 (잘못 적은 글자를 걸러낸다)
    (buf & ((1 << bits) - 1) == 0).then_some(out)
}

fn check_byte(payload: &[u8]) -> u8 {
    payload.iter().fold(0x5au8, |acc, b| acc.wrapping_mul(31).wrapping_add(*b))
}

// 제공처·모드팩 번호·버전 번호 → 코드. 번호 모양이 이상하면 None.
pub fn encode(provider: &str, project_id: &str, version_id: &str) -> Option<String> {
    if !safe_api_id(project_id) || !safe_api_id(version_id) {
        return None;
    }
    let mut bytes = format!("{}|{project_id}|{version_id}", letter(provider)?).into_bytes();
    bytes.push(check_byte(&bytes));
    let body = base32(&bytes);
    let groups: Vec<&str> = body.as_bytes().chunks(5).map(|c| std::str::from_utf8(c).unwrap()).collect();
    Some(format!("{PREFIX}-{}", groups.join("-")))
}

// 코드 → (제공처, 모드팩 번호, 버전 번호). 앞뒤 빈칸·줄바꿈·하이픈 위치·대소문자는 가리지 않는다.
pub fn decode(code: &str) -> Result<(String, String, String), String> {
    let bad = || "공유 코드가 올바르지 않아요. 복사한 코드 전체를 붙여 넣었는지 확인해 주세요.".to_string();
    if code.chars().count() > MAX_CODE_CHARS {
        return Err(bad());
    }
    let compact: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    let body = compact.strip_prefix(PREFIX).ok_or_else(bad)?;
    let mut bytes = unbase32(body).ok_or_else(bad)?;
    let check = bytes.pop().ok_or_else(bad)?;
    if check_byte(&bytes) != check {
        return Err(bad());
    }
    let text = String::from_utf8(bytes).map_err(|_| bad())?;
    let parts: Vec<&str> = text.split('|').collect();
    let [p, project, version] = parts.as_slice() else { return Err(bad()) };
    let provider = provider_of(p).ok_or_else(bad)?;
    if !safe_api_id(project) || !safe_api_id(version) {
        return Err(bad());
    }
    Ok((provider.into(), project.to_string(), version.to_string()))
}

fn fail(e: impl Into<String>) -> Value {
    json!({ "ok": false, "error": e.into() })
}

// 인스턴스 ⋯ 메뉴의 "공유 코드 복사"
#[tauri::command]
pub fn packs_share_code(id: String) -> Value {
    let Some(inst) = instance::read(&id) else { return fail("인스턴스를 찾지 못했어요.") };
    let code = inst.source.as_ref().and_then(|s| encode(&s.provider, &s.project_id, &s.version_id));
    match code {
        Some(code) => json!({ "ok": true, "code": code }),
        None => fail("공유 코드는 Modrinth·CurseForge·FTB에서 설치한 모드팩만 만들 수 있어요. 직접 만든 인스턴스는 내보내기(.mrpack 등)를 써 주세요."),
    }
}

async fn title_of(provider: &str, project_id: &str) -> Result<String, String> {
    let name = match provider {
        "modrinth" => modrinth::get(&format!("{}/project/{project_id}", modrinth::API)).await?["title"].as_str().map(String::from),
        "curseforge" => curseforge::request(&format!("{}/mods/{project_id}", curseforge::API), None).await?["data"]["name"].as_str().map(String::from),
        "ftb" => ftb::get(&format!("{}/{project_id}", ftb::API)).await?["name"].as_str().map(String::from),
        _ => None,
    };
    name.map(|n| n.chars().take(80).collect()).ok_or_else(|| "모드팩 이름을 확인하지 못했어요.".into())
}

// 새 인스턴스 창의 "공유 코드로 설치": 코드를 검사하고, 모드팩 이름과 버전을 API로 확인해 보여 준다. 설치는 화면이 packs_install로 이어서 한다.
#[tauri::command]
pub async fn packs_decode_share(code: String) -> Value {
    let (provider, project_id, version_id) = match decode(&code) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let (title, versions) = tokio::join!(title_of(&provider, &project_id), async {
        match provider.as_str() {
            "modrinth" => modrinth::versions(&project_id).await,
            "curseforge" => curseforge::versions(&project_id).await,
            _ => ftb::versions(&project_id).await,
        }
    });
    let title = match title {
        Ok(t) => t,
        Err(e) => return fail(format!("이 코드의 모드팩을 찾지 못했어요. ({e})")),
    };
    let versions = match versions {
        Ok(v) => v,
        Err(e) => return fail(format!("모드팩 버전을 확인하지 못했어요. ({e})")),
    };
    let Some(v) = versions.iter().find(|v| v["id"].as_str() == Some(version_id.as_str())) else {
        return fail("이 코드의 모드팩 버전을 찾지 못했어요. 만든 사람이 지웠을 수 있어요.");
    };
    json!({
        "ok": true, "provider": provider, "projectId": project_id, "versionId": version_id, "title": title,
        "versionName": v["number"].as_str().filter(|n| !n.is_empty()).or(v["name"].as_str()).unwrap_or(""),
        "mc": v["mc"], "loaders": v["loaders"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // 관리 페이지 admin/news-admin.html도 같은 규칙으로 코드를 만든다 (tests/adminPackCode.test.mts의 VECTORS와 같은 값)
    #[test]
    fn admin_page_code_vectors() {
        assert_eq!(encode("modrinth", "1KVo5zza", "TZx5yt37").unwrap(), "ML1-JV6DC-S2WN4-2XU6T-BPRKF-U6BVP-F2DGN-7W");
        assert_eq!(encode("curseforge", "1229700", "9272906").unwrap(), "ML1-IN6DC-MRSHE-3TAMD-4HEZD-OMRZG-A3EW");
    }

    #[test]
    fn roundtrip_all_providers() {
        for (p, a, b) in [("modrinth", "AANobbMI", "4F2KabcD"), ("curseforge", "1229700", "9272906"), ("ftb", "105", "12345")] {
            let code = encode(p, a, b).unwrap();
            assert!(code.starts_with("ML1-"), "{code}");
            assert!(code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'));
            assert_eq!(decode(&code).unwrap(), (p.to_string(), a.to_string(), b.to_string()), "{code}");
        }
    }

    #[test]
    fn decode_is_forgiving_about_layout() {
        let code = encode("modrinth", "AANobbMI", "4F2KabcD").unwrap();
        let want = decode(&code).unwrap();
        assert_eq!(decode(&format!("  {}\n", code.to_lowercase())).unwrap(), want);
        assert_eq!(decode(&code.replace('-', "")).unwrap(), want);
        assert_eq!(decode(&code.replace('-', " ")).unwrap(), want);
    }

    #[test]
    fn broken_codes_are_rejected() {
        let code = encode("curseforge", "1229700", "9272906").unwrap();
        // 글자 하나를 바꾸면 거의 항상 걸러진다
        let (mut rejected, mut tested) = (0, 0);
        let body: Vec<char> = code.chars().collect();
        for i in 4..body.len() {
            if body[i] == '-' {
                continue;
            }
            tested += 1;
            let mut c = body.clone();
            c[i] = if c[i] == 'A' { 'B' } else { 'A' };
            if decode(&c.iter().collect::<String>()).map(|v| v != ("curseforge".into(), "1229700".into(), "9272906".into())).unwrap_or(true) {
                rejected += 1;
            }
        }
        assert!(rejected + 1 >= tested, "너무 많이 통과해요: {rejected}/{tested}");
        assert!(decode("").is_err());
        assert!(decode("ML1-").is_err());
        assert!(decode("XX1-ABCDE").is_err());
        assert!(decode("ML1-0189!!").is_err()); // 코드에 없는 글자
        assert!(decode(&code[..code.len() - 3]).is_err()); // 잘림
        assert!(decode(&"ML1-".repeat(100)).is_err()); // 너무 김
        assert!(decode("https://evil.example/x").is_err());
    }

    #[test]
    fn unsafe_ids_and_providers_are_refused() {
        assert!(encode("modrinth", "../x", "abc").is_none());
        assert!(encode("modrinth", "abc", "a/b").is_none());
        assert!(encode("file", "abc", "def").is_none());
        assert!(encode("modrinth", "", "def").is_none());
        // 올바른 확인 바이트가 붙어 있어도 번호 모양이 이상하거나 제공처를 모르면 거부
        let forge = |text: &str| {
            let mut b = text.as_bytes().to_vec();
            b.push(check_byte(&b));
            format!("ML1-{}", base32(&b))
        };
        assert!(decode(&forge("M|../etc|abc")).is_err());
        assert!(decode(&forge("X|abc|def")).is_err());
        assert!(decode(&forge("M|abc")).is_err());
        assert!(decode(&forge("M|abc|def|ghi")).is_err());
        assert_eq!(decode(&forge("M|abc|def")).unwrap().0, "modrinth");
    }
}
