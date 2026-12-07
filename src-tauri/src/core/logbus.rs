// 화면의 로그 창으로 한 줄씩 보내고, 최근 2000줄을 따로 기억한다 (기존 problem-report.js의 createLogMemory).
// 화면에서 로그를 지워도 "문제 보고" 파일에는 들어가게 Rust 쪽이 따로 기억한다.
use std::collections::VecDeque;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

const MAX_LINES: usize = 2000;

#[derive(Default)]
pub struct LogMemory(Mutex<VecDeque<String>>);

impl LogMemory {
    pub fn add(&self, line: &str) {
        let mut q = self.0.lock().unwrap();
        for l in line.split('\n') {
            q.push_back(l.to_string());
        }
        while q.len() > MAX_LINES {
            q.pop_front();
        }
    }
    pub fn lines(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().cloned().collect()
    }
}

// 로그 한 줄: 화면으로 보내고(game:log), 기억하고, 개발 중에는 터미널에도 찍는다.
pub fn log(app: &AppHandle, text: impl AsRef<str>) {
    let text = text.as_ref();
    #[cfg(debug_assertions)]
    println!("{text}");
    app.state::<LogMemory>().add(text);
    let _ = app.emit("game:log", text);
}

// 여러 줄을 한 번에 (게임이 내보내는 로그). 화면은 game:log-lines를 받아 한 줄씩 game:log처럼 처리한다.
pub fn log_many(app: &AppHandle, lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    #[cfg(debug_assertions)]
    for l in &lines {
        println!("{l}");
    }
    let mem = app.state::<LogMemory>();
    for l in &lines {
        mem.add(l);
    }
    let _ = app.emit("game:log-lines", lines);
}
