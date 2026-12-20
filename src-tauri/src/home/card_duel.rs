// card-duel: 홈 선반 맨 앞 칸에서 여는 브라우저 카드 게임 (https://github.com/a01035261742-collab/card-duel).
// 게임은 GitHub Pages에 있는 그대로 새 창으로 연다 (게임을 고쳐도 런처 업데이트가 필요 없다).
// - 이 창은 capabilities/ 어디에도 없어서 런처 명령을 하나도 부를 수 없다.
// - 게임 페이지 밖으로는 이동하지 않고(on_navigation), 새 창도 열지 못한다 (on_new_window 거부).
// - 브라우저 저장소(게임 기록)는 런처와 따로 둔다 (data_directory).
// - 이미 열려 있으면 새로 띄우지 않고 그 창을 앞으로 가져온다.
use crate::core::paths;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "card-duel";
const URL: &str = "https://a01035261742-collab.github.io/card-duel/";
const HOST: &str = "a01035261742-collab.github.io";
const PATH: &str = "/card-duel/";

fn is_game_url(url: &url::Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some(HOST) && url.port().is_none() && url.path().starts_with(PATH)
}

// 창 생성은 async 명령에서 해야 윈도우에서 멈추지 않는다
#[tauri::command]
pub async fn card_duel_open(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }
    let url: url::Url = URL.parse().map_err(|e| format!("{e}"))?;
    WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::External(url))
        .title("card-duel")
        .inner_size(1280.0, 800.0)
        .min_inner_size(800.0, 560.0)
        .center()
        .data_directory(paths::user_data().join("card-duel-webview"))
        .on_navigation(|u| is_game_url(u))
        // 새 창(window.open·target=_blank)은 모두 거부: 게임 안에서 다른 창이 뜨지 않게
        .on_new_window(|_url, _features| tauri::webview::NewWindowResponse::Deny)
        .build()
        .map_err(|e| format!("게임 창을 열지 못했어요: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> bool {
        is_game_url(&s.parse().unwrap())
    }

    #[test]
    fn only_game_pages() {
        assert!(ok(URL));
        assert!(ok("https://a01035261742-collab.github.io/card-duel/index.html?room=abc#x"));
        assert!(!ok("http://a01035261742-collab.github.io/card-duel/"));
        assert!(!ok("https://a01035261742-collab.github.io/other/"));
        assert!(!ok("https://a01035261742-collab.github.io/card-duel-evil/"));
        assert!(!ok("https://a01035261742-collab.github.io:444/card-duel/"));
        assert!(!ok("https://evil.github.io/card-duel/"));
        assert!(!ok("https://a01035261742-collab.github.io.evil.com/card-duel/"));
        assert!(!ok("file:///C:/card-duel/"));
    }
}
