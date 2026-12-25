// 고정된 정규식을 쓰는 자리마다 한 번만 만들어 두고 다시 쓴다 (부를 때마다 새로 컴파일하지 않게). 결과는 &'static Regex.
#[macro_export]
macro_rules! re {
    ($p:expr) => {{
        static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($p).unwrap());
        &*RE
    }};
}

// 여러 기능이 같이 쓰는 기본 부품
pub mod crash_log;
pub mod dpapi;
pub mod first_run;
pub mod http;
pub mod img;
pub mod jsonfile;
pub mod logbus;
pub mod paths;
pub mod relpath;
pub mod second_start;
pub mod speed;
pub mod system;
pub mod translate;
pub mod tray;
pub mod trusted;
pub mod version;
