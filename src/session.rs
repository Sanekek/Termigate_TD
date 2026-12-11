use crate::game::{Game, SaveAction};
use crate::gfx::Screen;
use crate::input::{self, handle_event, parse_input, parse_input_flush};
use crate::{save, sprites, startup};
use std::io::{self, Write};
use std::time::Duration;

pub const ENTER_SCREEN: &[u8] =
    b"\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?1000h\x1b[?1003h\x1b[?1006h\x1b[?1007l\x1b[2J";

const MAX_STEP_SECS: f32 = 0.1;

pub struct Session {
    game: Game,
    screen: Screen,
    scene: Screen,
    sprites: sprites::SpriteMap,
    input: Vec<u8>,
    intro_elapsed: Option<Duration>,
    intro_speed: f64,
    reveal_cache: startup::RevealCache,
    frames: u32,
    fps_elapsed: Duration,
}

impl Session {
    pub fn new(cols: usize, rows: usize, level: Option<usize>, fps_override: Option<f64>) -> Self {
        Self::new_with_benchmark(cols, rows, level, fps_override, false)
    }

    pub(crate) fn new_with_benchmark(
        cols: usize,
        rows: usize,
        level: Option<usize>,
        fps_override: Option<f64>,
        benchmark: bool,
    ) -> Self {
        let play_intro = level.is_none() && !benchmark;
        // Probe browser storage up front: loading and saving share it, and the
        // web frontend warns immediately when writes are rejected.
        #[cfg(target_arch = "wasm32")]
        save::check_storage();
        let mut game = Game::new(cols, rows);
        game.load_progress();
        match level {
            Some(index) => game.begin_run(index),
            None => {
                game.open_kingdom();
                if play_intro {
                    game.frame_startup_fountain(cols, rows);
                }
            }
        }
        if benchmark {
            game.open_benchmark();
        }
        game.fps_override = fps_override;
        Self {
            game,
            screen: Screen::new(cols, rows),
            scene: Screen::new_scaled(cols, rows, 2),
            sprites: sprites::load_all(),
            input: Vec::new(),
            intro_elapsed: play_intro.then_some(Duration::ZERO),
            intro_speed: 1.0,
            reveal_cache: if play_intro {
                startup::RevealCache::randomized()
            } else {
                startup::RevealCache::default()
            },
            frames: 0,
            fps_elapsed: Duration::ZERO,
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) -> bool {
        if (cols, rows) == (self.screen.cols, self.screen.rows) {
            return false;
        }
        self.screen.resize(cols, rows);
        self.scene.resize(cols, rows);
        if self.intro_elapsed.is_some() {
            self.game.frame_startup_fountain(cols, rows);
        } else {
            self.game.layout(cols, rows);
        }
        true
    }

    pub fn fps_limit(&self) -> f64 {
        self.game.effective_fps_limit()
    }

    pub fn push_input(&mut self, bytes: &[u8]) {
        self.input.extend_from_slice(bytes);
    }

    pub fn dispatch_input(&mut self, flush_esc: bool) -> bool {
        let (events, leftover) = if flush_esc {
            parse_input_flush(&self.input)
        } else {
            parse_input(&self.input)
        };
        self.input = leftover;
        for ev in &events {
            if self.intro_elapsed.is_some() && !self.game.menu_open() {
                match ev {
                    input::Event::Key(key) if key.eq_ignore_ascii_case("q") || key == "ctrl+c" => {}
                    input::Event::Key(_) => {
                        self.intro_speed = 2.5;
                        continue;
                    }
                    input::Event::Mouse { .. } => continue,
                }
            }
            if !handle_event(&mut self.game, ev) {
                return false;
            }
            if matches!(self.game.save_menu.action, Some(SaveAction::CommitImport)) {
                self.game.save_menu.action = None;
                self.commit_import();
                break;
            }
            #[cfg(not(target_arch = "wasm32"))]
            self.handle_native_save_action();
            #[cfg(target_arch = "wasm32")]
            if self.game.save_menu.action.is_some() {
                break;
            }
        }
        true
    }

    pub fn frame(&mut self, elapsed: Duration, out: &mut impl Write) -> io::Result<()> {
        self.advance_intro(elapsed);
        self.game.update(elapsed.as_secs_f32().min(MAX_STEP_SECS));
        self.draw();
        self.screen.present(out)?;
        if let Some(run) = &mut self.game.benchmark {
            run.frame_submitted();
        }
        self.record_frame(elapsed);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn browser_frame(&mut self, elapsed: Duration) -> &Screen {
        // Allow catch-up during slow rendering, but bound the work after a
        // long main-thread stall or system suspend.
        let elapsed_sim = elapsed.min(Duration::from_secs(1));
        self.advance_intro(elapsed_sim);
        let seconds = elapsed_sim.as_secs_f32();
        let steps = (seconds / MAX_STEP_SECS).ceil().max(1.0) as u32;
        for _ in 0..steps {
            self.game.update(seconds / steps as f32);
        }
        if elapsed.is_zero() {
            self.frames = 0;
            self.fps_elapsed = Duration::ZERO;
        } else {
            self.record_frame(elapsed);
        }
        self.screen.tx.clear();
        self.draw();
        &self.screen
    }

    /// Render the visible frame into terminal bytes for the browser test
    /// mirror. This is a test hook, not an accessibility feature.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn present_mirror(&mut self, out: &mut impl Write) -> io::Result<()> {
        self.screen.present(out)
    }

    fn advance_intro(&mut self, elapsed: Duration) {
        let intro_was_playing = self.intro_elapsed.is_some();
        self.intro_elapsed = self
            .intro_elapsed
            .map(|time| time + elapsed.mul_f64(self.intro_speed))
            .filter(|time| *time < startup::DURATION);
        if intro_was_playing && self.intro_elapsed.is_none() {
            self.reveal_cache.clear();
            self.game.first_run_tutorial();
        }
    }

    fn draw(&mut self) {
        if let Some(time) = self.intro_elapsed.filter(|_| !self.game.too_small) {
            self.game.draw_startup(
                &mut self.screen,
                &mut self.scene,
                &mut self.sprites,
                time.as_secs_f32(),
                &mut self.reveal_cache,
            );
            self.game.draw_menu(&mut self.screen);
        } else {
            self.game
                .draw(&mut self.screen, &mut self.scene, &mut self.sprites);
        }
    }

    fn record_frame(&mut self, elapsed: Duration) {
        self.frames += 1;
        self.fps_elapsed += elapsed;
        if self.fps_elapsed >= Duration::from_millis(500) {
            self.game.fps = self.frames as f32 / self.fps_elapsed.as_secs_f32();
            self.frames = 0;
            self.fps_elapsed = Duration::ZERO;
        }
    }

    pub fn finish(&mut self) {
        self.game.finish_endless();
        self.game.save_progress();
    }

    pub(crate) fn prepare_import(&mut self, text: &str) {
        match save::decode_import(text) {
            Ok(progress) => self.game.show_import_confirmation(progress),
            Err(_) => self.set_save_message("Invalid Termigate TD save file"),
        }
    }

    pub(crate) fn set_save_message(&mut self, message: &'static str) {
        self.game.save_menu.message = message;
    }

    fn commit_import(&mut self) {
        let Some(mut progress) = self.game.save_menu.candidate.take() else {
            return;
        };
        if save::persist(&mut progress).is_err() {
            self.game.dismiss_menu();
            self.set_save_message("Could not replace the current save");
            return;
        }

        // Build a clean hub without finalizing the old run or loading disk again.
        let mut game = Game::new(self.screen.cols, self.screen.rows);
        game.fps_override = self.game.fps_override;
        game.apply_progress(progress);
        game.open_kingdom();
        game.say("Save imported");
        self.game = game;
        self.intro_elapsed = None;
        self.reveal_cache.clear();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn handle_native_save_action(&mut self) {
        match self.game.save_menu.action.take() {
            Some(SaveAction::ExportFile(path)) => {
                let result = save::export_to(&path, &self.game.saved_progress());
                self.set_save_message(match result {
                    Ok(()) => "Save exported",
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        "File exists. Choose another path"
                    }
                    Err(_) => "Could not write the save file",
                });
            }
            Some(SaveAction::ReadFile(path)) => match std::fs::read_to_string(path) {
                Ok(text) => self.prepare_import(&text),
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    self.set_save_message("Invalid Termigate TD save file");
                }
                Err(_) => self.set_save_message("Could not read the save file"),
            },
            _ => {}
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn take_save_action(&mut self) -> Option<SaveAction> {
        self.game.save_menu.action.take()
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn export_save(&self) -> String {
        crate::save::encode(&self.game.saved_progress())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn benchmark_frame_submitted(&mut self) -> bool {
        if let Some(run) = &mut self.game.benchmark {
            run.frame_submitted();
            return true;
        }
        false
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn benchmark_report(&self) -> Option<&crate::game::BenchmarkReport> {
        self.game.benchmark_report.as_ref()
    }

    /// The browser report is drawn on the terminal, so the frontend only needs
    /// the run start time for the environment section of a download.
    /// Store conditions the browser detected so the in-terminal report shows
    /// the same warnings as the downloaded file.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn set_benchmark_warnings(&mut self, warnings: &str) {
        if let Some(report) = &mut self.game.benchmark_report {
            report.set_browser_warnings(warnings);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn benchmark_started_unix_ms(&self) -> Option<f64> {
        self.game
            .benchmark_report
            .as_ref()
            .map(|report| report.started_unix_ms())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn take_benchmark_download_request(&mut self) -> bool {
        self.game
            .benchmark_report
            .as_mut()
            .is_some_and(|report| report.take_download_request())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn mark_benchmark_downloaded(&mut self) {
        if let Some(report) = &mut self.game.benchmark_report {
            report.mark_downloaded();
        }
    }
}
