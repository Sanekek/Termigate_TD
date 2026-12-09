use crate::{game::SaveAction, Session, ENTER_SCREEN};
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub enum BrowserSaveAction {
    None,
    Download,
    PickFile,
}

#[wasm_bindgen]
pub enum BrowserBenchmarkState {
    Idle,
    Running,
    Completed,
}

/// Display version for the browser quit screen.
#[wasm_bindgen]
pub fn version() -> String {
    crate::VERSION_LABEL.to_string()
}

#[wasm_bindgen]
pub struct BrowserGame {
    session: Session,
    frame: Vec<u32>,
}

#[wasm_bindgen]
impl BrowserGame {
    #[wasm_bindgen(constructor)]
    pub fn new(cols: usize, rows: usize, benchmark: bool) -> Self {
        Self {
            session: Session::new_with_benchmark(cols, rows, None, None, benchmark),
            frame: Vec::new(),
        }
    }

    pub fn enter_screen(&self) -> Vec<u8> {
        ENTER_SCREEN.to_vec()
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.session.resize(cols, rows);
    }

    pub fn input(&mut self, bytes: &[u8]) -> bool {
        self.session.push_input(bytes);
        // xterm delivers complete key/mouse reports, including a standalone Esc.
        self.session.dispatch_input(true)
    }

    pub fn fps_limit(&self) -> f64 {
        self.session.fps_limit()
    }

    /// True while browser storage is rejecting writes. The web frontend keeps
    /// a warning visible instead of letting progress disappear silently.
    pub fn save_failed(&self) -> bool {
        crate::save::save_failed()
    }

    /// Return the byte offset of a borrowed WASM buffer. It contains the
    /// logical RGBA pixels followed by [cell index, glyph + bold flag, RGB]
    /// triples. Read it before calling any other game methods that allocate.
    pub fn frame(&mut self, elapsed_ms: f64) -> *const u32 {
        let screen = self
            .session
            .browser_frame(Duration::from_secs_f64(elapsed_ms / 1000.0));
        self.frame.clear();
        self.frame.reserve(screen.cur.len() + screen.tx.len() * 3);
        self.frame.extend(screen.cur.iter().map(|&rgb| rgba(rgb)));
        for (&(row, col), cell) in &screen.tx {
            if !cell.scene_bg {
                let top = row * 2 * screen.cols + col;
                let bg = rgba(cell.bg);
                self.frame[top] = bg;
                self.frame[top + screen.cols] = bg;
            }
            if cell.ch != ' ' {
                self.frame.extend([
                    (row * screen.cols + col) as u32,
                    cell.ch as u32 | if cell.bold { 1 << 21 } else { 0 },
                    cell.fg,
                ]);
            }
        }
        self.frame.as_ptr()
    }

    pub fn frame_words(&self) -> usize {
        self.frame.len()
    }

    pub fn benchmark_frame_submitted(&mut self) -> BrowserBenchmarkState {
        if self.session.benchmark_frame_submitted() {
            BrowserBenchmarkState::Running
        } else if self.session.benchmark_report().is_some() {
            BrowserBenchmarkState::Completed
        } else {
            BrowserBenchmarkState::Idle
        }
    }

    pub fn set_benchmark_warnings(&mut self, warnings: &str) {
        self.session.set_benchmark_warnings(warnings);
    }

    pub fn benchmark_started_unix_ms(&self) -> Option<f64> {
        self.session.benchmark_started_unix_ms()
    }

    pub fn benchmark_filename(&self) -> Option<String> {
        self.session
            .benchmark_report()
            .map(|report| report.filename())
    }

    pub fn benchmark_report(&self, environment: &str, warnings: &str) -> Option<String> {
        self.session
            .benchmark_report()
            .map(|report| report.text(environment, warnings))
    }

    /// True when the player pressed `D` on the in-terminal report. The frontend
    /// downloads the report text and calls `mark_benchmark_downloaded`.
    pub fn take_benchmark_download_request(&mut self) -> bool {
        self.session.take_benchmark_download_request()
    }

    pub fn mark_benchmark_downloaded(&mut self) {
        self.session.mark_benchmark_downloaded();
    }

    /// Mirror the rendered frame into terminal text for the browser smoke
    /// test's text oracle. This is a test hook, not an accessibility feature.
    pub fn mirror_frame(&mut self) -> Vec<u8> {
        let mut output = Vec::new();
        self.session
            .present_mirror(&mut output)
            .expect("writing to memory");
        output
    }

    pub fn finish(&mut self) {
        self.session.finish();
    }

    pub fn export_save(&mut self) -> String {
        self.session.set_save_message("Download started");
        self.session.export_save()
    }

    pub fn take_save_action(&mut self) -> BrowserSaveAction {
        match self.session.take_save_action() {
            Some(SaveAction::Download) => BrowserSaveAction::Download,
            Some(SaveAction::PickFile) => BrowserSaveAction::PickFile,
            _ => BrowserSaveAction::None,
        }
    }

    pub fn prepare_import(&mut self, text: &str) {
        self.session.prepare_import(text);
    }

    pub fn import_read_failed(&mut self) {
        self.session
            .set_save_message("Could not read the save file");
    }
}

fn rgba(rgb: u32) -> u32 {
    (rgb << 8 | 0xff).to_be()
}
