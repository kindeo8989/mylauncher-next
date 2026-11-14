// 설정·기록 파일을 읽고 쓰는 공통 도구 (기존 core/json-file.js).
// 읽기: 맨 앞 BOM(메모장이 붙이는 보이지 않는 표시)을 뗀다. 쓰기: 임시 파일에 먼저 쓰고 이름을 바꿔 끼운다(쓰는 도중 꺼져도 원래 파일이 안 깨짐).
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

pub fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn read_json<T: DeserializeOwned>(file: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    serde_json::from_str(strip_bom(&text)).map_err(|e| e.to_string())
}

pub fn read_json_value(file: &Path) -> Option<serde_json::Value> {
    read_json(file).ok()
}

pub fn write_atomic(file: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut temp = file.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = std::path::PathBuf::from(temp);
    std::fs::write(&temp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, file).map_err(|e| e.to_string())
}

pub fn write_json<T: Serialize>(file: &Path, value: &T, pretty: bool) -> Result<(), String> {
    let text = if pretty { serde_json::to_string_pretty(value) } else { serde_json::to_string(value) }.map_err(|e| e.to_string())?;
    write_atomic(file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_and_atomic_write() {
        let dir = std::env::temp_dir().join(format!("mlw-json-{}", std::process::id()));
        let f = dir.join("a").join("x.json");
        write_json(&f, &serde_json::json!({"k": 1}), true).unwrap();
        std::fs::write(&f, "\u{feff}{\"k\":2}").unwrap();
        let v: serde_json::Value = read_json(&f).unwrap();
        assert_eq!(v["k"], 2);
        let _ = std::fs::remove_dir_all(dir);
    }
}
