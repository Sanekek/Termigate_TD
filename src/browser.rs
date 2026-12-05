use crate::{Session, ENTER_SCREEN};
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct BrowserGame {
    session: Session,
}

#[wasm_bindgen]
impl BrowserGame {
    #[wasm_bindgen(constructor)]
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            session: Session::new(cols, rows, None, None),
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

    pub fn frame(&mut self, elapsed_ms: f64) -> Vec<u8> {
        let mut output = Vec::new();
        self.session
            .frame(Duration::from_secs_f64(elapsed_ms / 1000.0), &mut output)
            .expect("writing to memory");
        output
    }

    pub fn finish(&mut self) {
        self.session.finish();
    }
}
