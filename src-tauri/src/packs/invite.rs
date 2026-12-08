// 모드팩 초대 링크 (AK 1차): mylauncher://pack/<공유 코드>[?server=<주소:포트>]
// Windows는 링크를 누르면 런처를 "링크를 인자로 붙여" 실행한다 (설치 프로그램이 HKCU\Software\Classes\mylauncher에 등록한다,
// tauri.conf.json plugins.deep-link.desktop.schemes → nsis/installer.nsi의 deep_link_protocols).
// 런처가 이미 켜져 있으면 단일 실행 플러그인이 새 인자를 켜져 있는 런처에 넘겨 준다.
// 링크로는 아무것도 바로 하지 않는다: 화면이 "친구가 보낸 링크예요" 확인 창을 띄우고, 사용자가 [설치]를 눌러야 설치한다.
// 훅·JVM 인자·설정은 링크로 채우지 않는다. 모르는 경로·인자는 무시한다.
use super::share;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

pub const SCHEME: &str = "mylauncher";
const MAX_LINK_CHARS: usize = 400;

static PENDING: Mutex<Option<Value>> = Mutex::new(None);

// 링크 하나 → { code, server }. 모양이 다르면 None.
pub fn parse_link(link: &str) -> Option<Value> {
    let link = link.trim();
    if link.chars().count() > MAX_LINK_CHARS {
        return None;
    }
    let u = url::Url::parse(link).ok()?;
    if !u.scheme().eq_ignore_ascii_case(SCHEME) || u.host_str() != Some("pack") || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let raw = u.path().trim_matches('/');
    let raw = percent_decode(raw)?;
    let (provider, project, version) = share::decode(&raw).ok()?;
    let code = share::encode(&provider, &project, &version)?; // 깨끗한 모양으로 다시 만든다
    let server = u.query_pairs().find(|(k, _)| k == "server").and_then(|(_, v)| crate::game::instance::clean_server_address(&v));
    Some(json!({ "code": code, "server": server }))
}

fn percent_decode(s: &str) -> Option<String> {
    let mut out = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

// 실행 인자 중 초대 링크를 찾는다 (처음 것만)
pub fn find_in_args<I: IntoIterator<Item = String>>(args: I) -> Option<Value> {
    args.into_iter().filter(|a| a.len() > SCHEME.len() && a[..SCHEME.len()].eq_ignore_ascii_case(SCHEME)).find_map(|a| parse_link(&a))
}

// 켤 때·다른 실행이 넘겨 줄 때: 링크가 있으면 기억해 두고 화면에 알린다
pub fn receive<I: IntoIterator<Item = String>>(app: Option<&AppHandle>, args: I) {
    let Some(inv) = find_in_args(args) else { return };
    *PENDING.lock().unwrap() = Some(inv.clone());
    if let Some(app) = app {
        let _ = app.emit("mylauncher:invite", inv);
    }
}

// 화면이 준비되면 한 번 가져간다 (켜면서 받은 링크)
#[tauri::command]
pub fn invite_take() -> Value {
    PENDING.lock().unwrap().take().unwrap_or(Value::Null)
}

// 인스턴스 ⋯ 메뉴의 "초대 링크 복사"
#[tauri::command]
pub fn packs_invite_link(id: String) -> Value {
    let v = share::packs_share_code(id);
    match v["code"].as_str() {
        Some(code) => json!({ "ok": true, "link": format!("{SCHEME}://pack/{code}") }),
        None => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code() -> String {
        share::encode("modrinth", "AANobbMI", "4F2Kq1Zx").unwrap()
    }

    #[test]
    fn good_links() {
        let c = code();
        let v = parse_link(&format!("mylauncher://pack/{c}")).unwrap();
        assert_eq!((v["code"].as_str(), v["server"].is_null()), (Some(c.as_str()), true));
        // 끝의 /, 대문자 스킴, 소문자 코드, 서버 주소
        let v = parse_link(&format!("MyLauncher://pack/{}/?server=play.example.com:25565", c.to_lowercase())).unwrap();
        assert_eq!((v["code"].as_str(), v["server"].as_str()), (Some(c.as_str()), Some("play.example.com:25565")));
        // 이상한 서버 주소는 버리고 코드만
        let v = parse_link(&format!("mylauncher://pack/{c}?server=bad%20host!&run=calc")).unwrap();
        assert!(v["server"].is_null());
    }

    #[test]
    fn bad_links_are_ignored() {
        let c = code();
        for bad in [
            format!("mylauncher://run/{c}"),
            format!("https://pack/{c}"),
            "mylauncher://pack/ML1-AAAAA-BBBBB".to_string(),
            "mylauncher://pack/".to_string(),
            format!("mylauncher://user@pack/{c}"),
            format!("mylauncher://pack:99/{c}"),
            format!("mylauncher://pack/{c}{}", "A".repeat(500)),
        ] {
            assert!(parse_link(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn from_args() {
        let c = code();
        let args = vec![r"C:\ML\mylauncher-tauri.exe".to_string(), "--flag".into(), format!("mylauncher://pack/{c}")];
        assert_eq!(find_in_args(args).unwrap()["code"].as_str(), Some(c.as_str()));
        assert!(find_in_args(vec!["x.exe".to_string(), "mylauncher://evil".into()]).is_none());
    }
}
