// 런처 데이터 폴더(설정·로그인·기록)의 위치. 기존 Electron 런처와 같은 폴더를 쓴다: %APPDATA%\MyLauncher-Web
// 시험할 때는 환경 변수 MYLAUNCHER_USER_DATA 또는 명령줄 --user-data-dir=폴더 로 다른 폴더를 쓰게 해서 실제 데이터를 건드리지 않는다.
use std::path::PathBuf;
use std::sync::OnceLock;

pub const APP_NAME: &str = "MyLauncher-Web";

static USER_DATA: OnceLock<PathBuf> = OnceLock::new();

fn from_args() -> Option<PathBuf> {
    std::env::args().find_map(|a| a.strip_prefix("--user-data-dir=").map(PathBuf::from))
}

pub fn user_data() -> PathBuf {
    USER_DATA
        .get_or_init(|| {
            let dir = from_args().or_else(|| std::env::var_os("MYLAUNCHER_USER_DATA").map(PathBuf::from)).unwrap_or_else(|| {
                // 시험(cargo test)은 폴더를 정해 주지 않으면 임시 폴더를 쓴다: live_ 시험이 실제 데이터(고른 인스턴스 등)를 바꾼 일이 있었다
                if cfg!(test) {
                    return std::env::temp_dir().join(format!("mylauncher-test-data-{}", std::process::id()));
                }
                let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
                appdata.join(APP_NAME)
            });
            let _ = std::fs::create_dir_all(&dir);
            dir
        })
        .clone()
}

// 시험용으로 다른 데이터 폴더를 쓰는 중인지 (레지스트리 기록처럼 실제 PC에 흔적을 남기는 일은 건너뛴다)
pub fn is_custom_user_data() -> bool {
    from_args().is_some() || std::env::var_os("MYLAUNCHER_USER_DATA").is_some()
}

pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn user_agent() -> String {
    format!("MyLauncher-Web/{}", app_version())
}
