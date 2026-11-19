// 아이콘은 런처와 같은 것을 쓴다 (복사하지 않고 런처 폴더의 파일을 가리킨다).
fn main() {
    let windows = tauri_build::WindowsAttributes::new().window_icon_path("../../src-tauri/icons/icon.ico");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri-build 실패");
}
