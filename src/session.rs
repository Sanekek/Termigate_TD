use crate::game::Game;
use crate::gfx::Screen;
use crate::input::{self, handle_event, parse_input, parse_input_flush};
use crate::{sprites, startup};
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
        let mut game = Game::new(cols, rows);
        game.load_progress();
        match level {
            Some(index) => game.begin_run(index),
            None => {
                game.open_kingdom();
                game.frame_startup_fountain(cols, rows);
            }
        }
        game.fps_override = fps_override;
        Self {
            game,
            screen: Screen::new(cols, rows),
            scene: Screen::new_scaled(cols, rows, 2),
            sprites: sprites::load_all(),
            input: Vec::new(),
            intro_elapsed: level.is_none().then_some(Duration::ZERO),
            intro_speed: 1.0,
            reveal_cache: if level.is_none() {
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
        self.game
            .fps_override
            .unwrap_or(f64::from(self.game.fps_limit))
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
        }
        true
    }

    pub fn frame(&mut self, elapsed: Duration, out: &mut impl Write) -> io::Result<()> {
        self.advance_intro(elapsed);
        self.game.update(elapsed.as_secs_f32().min(MAX_STEP_SECS));
        self.draw();
        self.screen.present(out)?;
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

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn present_terminal(&mut self, out: &mut impl Write) -> io::Result<()> {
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

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn export_save(&self) -> String {
        crate::save::encode(&self.game.saved_progress())
    }
}
