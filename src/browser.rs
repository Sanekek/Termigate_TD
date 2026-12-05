use crate::{Session, ENTER_SCREEN};
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct BrowserGame {
    session: Session,
    frame: Vec<u32>,
}

#[wasm_bindgen]
impl BrowserGame {
    #[wasm_bindgen(constructor)]
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            session: Session::new(cols, rows, None, None),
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
            let top = row * 2 * screen.cols + col;
            let bg = rgba(cell.bg);
            self.frame[top] = bg;
            self.frame[top + screen.cols] = bg;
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

    pub fn accessibility_frame(&mut self) -> Vec<u8> {
        let mut output = Vec::new();
        self.session
            .present_terminal(&mut output)
            .expect("writing to memory");
        output
    }

    pub fn finish(&mut self) {
        self.session.finish();
    }

    pub fn export_save(&self) -> String {
        self.session.export_save()
    }
}

fn rgba(rgb: u32) -> u32 {
    (rgb << 8 | 0xff).to_be()
}
