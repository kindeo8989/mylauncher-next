// 트레이(작업 표시줄 오른쪽 아이콘) 도우미. 기존 런처 core/tray.js와 같은 규칙.
// 두 가지 때문에 아이콘이 필요하다.
//  1) 게임을 하는 동안 런처를 숨긴다 (설정 "게임 중에는 런처를 트레이로 숨기기"): game_started() ~ game_ended()
//  2) 창의 X 버튼을 눌러도 런처가 꺼지지 않고 트레이에 남는다 (설정 "창을 닫아도 트레이에서 계속 실행"): set_persistent(true)
// 둘 중 하나라도 필요하면 아이콘이 있고, 둘 다 필요 없어지면 사라진다. 아이콘을 누르면 창이 나타났다 숨었다 한다 (디스코드처럼).
use std::sync::Mutex;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WebviewWindow,
};

#[derive(Default)]
struct State {
    tray: Option<TrayIcon>,
    hidden: Vec<String>, // 숨겨 둔 창의 이름(label)
    persistent: bool,
    game_active: bool,
    tip_shown: bool,
}

#[derive(Default)]
pub struct TrayHider(Mutex<State>);

// 열린 창 전부. 메인 창은 늘 맨 뒤: 차례로 앞으로 꺼낼 때 마지막 것이 맨 앞에 남는다 (card-duel 창에 런처가 가려지지 않게)
fn windows(app: &AppHandle) -> Vec<WebviewWindow> {
    let mut list: Vec<_> = app.webview_windows().into_values().collect();
    list.sort_by_key(|w| w.label() == "main");
    list
}
fn minimized(w: &WebviewWindow) -> bool {
    w.is_minimized().unwrap_or(false)
}
fn visible(w: &WebviewWindow) -> bool {
    w.is_visible().unwrap_or(false)
}

impl TrayHider {
    // 숨겨 둔 창을 다시 보인다. 아이콘은 그대로 둔다. 보인 것이 있으면 true.
    pub fn show(&self, app: &AppHandle) -> bool {
        let labels = std::mem::take(&mut self.0.lock().unwrap().hidden);
        let mut shown = false;
        for label in labels {
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.show();
                let _ = w.set_focus();
                shown = true;
            }
        }
        shown
    }

    // 숨긴 창은 없는데 아이콘을 눌렀을 때 (예: 창이 최소화됨): 창을 꺼내 보인다.
    pub fn reveal(&self, app: &AppHandle) {
        for w in windows(app) {
            if minimized(&w) {
                let _ = w.unminimize();
            }
            let _ = w.show();
            let _ = w.set_focus();
        }
    }

    fn ensure_tray(&self, app: &AppHandle) {
        if self.0.lock().unwrap().tray.is_some() {
            return;
        }
        match build_tray(app) {
            Ok(tray) => self.0.lock().unwrap().tray = Some(tray),
            Err(e) => crate::crash_log::write(app, "tray", &e.to_string()),
        }
    }

    // 지금 보이는 창을 숨긴다 (아이콘이 없으면 만든다). 숨긴 것이 있으면 true.
    pub fn hide(&self, app: &AppHandle) -> bool {
        self.ensure_tray(app);
        let targets: Vec<_> = windows(app).into_iter().filter(|w| visible(w) && !minimized(w)).collect();
        let mut st = self.0.lock().unwrap();
        for w in &targets {
            let _ = w.hide();
            st.hidden.push(w.label().to_string());
        }
        !targets.is_empty()
    }

    pub fn toggle(&self, app: &AppHandle) -> bool {
        let has_hidden = {
            let st = self.0.lock().unwrap();
            st.hidden.iter().any(|l| app.get_webview_window(l).is_some())
        };
        if has_hidden {
            return self.show(app);
        }
        if windows(app).iter().any(|w| visible(w) && !minimized(w)) {
            return self.hide(app);
        }
        self.reveal(app);
        true
    }

    // 아이콘이 더는 필요 없으면 숨긴 창을 보이고 아이콘을 없앤다.
    fn remove_if_unneeded(&self, app: &AppHandle) -> bool {
        {
            let st = self.0.lock().unwrap();
            if st.tray.is_none() || st.persistent || st.game_active {
                return false;
            }
        }
        self.show(app);
        if let Some(tray) = self.0.lock().unwrap().tray.take() {
            let _ = app.remove_tray_by_id(tray.id());
        }
        true
    }

    // 게임이 켜졌다: 창을 숨기고 아이콘을 띄운다.
    pub fn game_started(&self, app: &AppHandle) -> bool {
        self.0.lock().unwrap().game_active = true;
        self.hide(app)
    }

    // 게임이 끝났다: 창을 다시 띄운다 (창을 닫아도 계속 실행이 꺼져 있으면 아이콘도 없앤다).
    pub fn game_ended(&self, app: &AppHandle) -> bool {
        let was = std::mem::replace(&mut self.0.lock().unwrap().game_active, false);
        self.show(app);
        self.remove_if_unneeded(app);
        was
    }

    // 창을 닫아도 트레이에 남기는 설정이 켜지면 아이콘을 만들고, 꺼지면(게임 중이 아니면) 없앤다.
    pub fn set_persistent(&self, app: &AppHandle, on: bool) {
        self.0.lock().unwrap().persistent = on;
        if on {
            self.ensure_tray(app);
        } else {
            self.remove_if_unneeded(app);
        }
    }

    // 창을 닫아서 트레이로 들어갔다: 숨기고, 처음 한 번은 알림으로 "계속 실행 중"이라고 알린다.
    // (기존 런처의 풍선 알림 대신 윈도우 알림을 쓴다. Tauri 트레이에는 풍선 기능이 없다.)
    pub fn hide_from_close(&self, app: &AppHandle) -> bool {
        let hid = self.hide(app);
        let first = {
            let mut st = self.0.lock().unwrap();
            let first = hid && !st.tip_shown && st.tray.is_some();
            if first {
                st.tip_shown = true;
            }
            first
        };
        if first {
            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().builder().title("MyLauncher").body("런처가 트레이에서 계속 실행 중이에요. 아이콘을 누르면 다시 열려요.").show();
        }
        hid
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let open = MenuItem::with_id(app, "tray-open", "런처 열기", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "tray-hide", "런처 숨기기", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "tray-quit", "런처 종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &hide, &sep, &quit])?;
    let icon = Image::from_bytes(include_bytes!("../../icons/tray-icon.png"))?;
    TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .tooltip("MyLauncher · 누르면 런처를 열거나 숨겨요")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let hider = app.state::<TrayHider>();
            match event.id().as_ref() {
                "tray-open" => {
                    if !hider.show(app) {
                        hider.reveal(app);
                    }
                }
                "tray-hide" => {
                    hider.hide(app);
                }
                "tray-quit" => crate::request_quit(app),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                app.state::<TrayHider>().toggle(app);
            }
        })
        .build(app)
}
