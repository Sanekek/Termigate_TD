//! Scripted rendering workloads. The player's game stays parked on the selection page.
use super::{Enemy, Game};
use crate::data::{EnemyKind, TowerKind, UI_FG, UI_GOLD, UI_PANEL};
use crate::gfx::{mix_colors, Screen, TextCell};
use crate::sprites::SpriteMap;
use crate::world::{h2, smooth_noise, Rng};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

const DURATION: Duration = Duration::from_secs(40);
const SEED: u64 = 0x5444_4245;
const TICKS_PER_SECOND: u32 = 30;
const STEP: f32 = 1.0 / TICKS_PER_SECOND as f32;
const TRAVEL_TICKS: u32 = 8 * TICKS_PER_SECOND;
const DEPLOY_TICKS: u32 = 2 * TICKS_PER_SECOND;
const TOWERS: [((i32, i32), TowerKind); 8] = [
    ((6, 3), TowerKind::Archer),
    ((11, 6), TowerKind::Catapult),
    ((8, 10), TowerKind::Chapel),
    ((16, 8), TowerKind::Archer),
    ((20, 5), TowerKind::Catapult),
    ((27, 7), TowerKind::Chapel),
    ((29, 11), TowerKind::Archer),
    ((35, 14), TowerKind::Catapult),
];
const PHASES: [&str; 3] = ["Normal", "Heavy", "Peak"];
const KINDS: [EnemyKind; 5] = [
    EnemyKind::Rat,
    EnemyKind::Wolf,
    EnemyKind::Boar,
    EnemyKind::Troll,
    EnemyKind::Harpy,
];

// Runeweave palette. Every glyph is covered by the bundled DejaVu Sans Mono, so
// the browser and terminal show the same shapes without fallback boxes.
const RUNE_SHADES: [char; 6] = ['·', ':', '░', '▒', '▓', '█'];
const RUNE_SPARK: char = '◆';
const RUNE_SPARK_COLOR: u32 = 0xffe6a3;
const DUSK: u32 = 0x070b16;
const AURORA: [u32; 5] = [0x2b5876, 0x4e4376, 0x8e44ad, 0xd76aa5, 0xf2c14e];
/// Rune-field time multiplier. Faster motion makes frame drops obvious.
const RUNEWEAVE_SPEED: f32 = 1.6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Workload {
    Battle,
    Runeweave,
}

pub(super) struct Preset {
    pub(super) name: &'static str,
    workload: Workload,
    counts: [usize; 3],
}

pub(super) const PRESETS: [Preset; 2] = [
    Preset {
        name: "Battle",
        workload: Workload::Battle,
        counts: [32, 56, 88],
    },
    Preset {
        name: "Runeweave",
        workload: Workload::Runeweave,
        counts: [0, 0, 0],
    },
];

fn aurora_color(t: f32) -> u32 {
    let t = t.rem_euclid(1.0) * (AURORA.len() - 1) as f32;
    let index = t as usize;
    mix_colors(AURORA[index], AURORA[index + 1], t - index as f32)
}

/// Shift one channel away from its current value so the glyph colour always
/// differs from the previous frame. The change is at most 1/255: invisible to
/// the eye, but it defeats every style-level diff in browsers and terminals.
fn shimmer(color: u32, bits: u32) -> u32 {
    let shift = (bits % 3) * 8;
    let channel = (color >> shift) & 0xff;
    let changed = if channel < 128 {
        channel + 1
    } else {
        channel - 1
    };
    (color & !(0xff << shift)) | (changed << shift)
}

pub(crate) struct Run {
    battle: Game,
    preset: &'static Preset,
    started: Instant,
    rng: Rng,
    next_tick: u32,
    spawn_ticks: Vec<u32>,
    frame: u32,
}

impl Run {
    pub(super) fn new(preset: &'static Preset, cols: usize, rows: usize) -> Self {
        // Game::new preloads the first campaign battlefield without touching storage.
        let mut battle = Game::new(cols, rows);
        match preset.workload {
            Workload::Battle => {
                for (tile, kind) in TOWERS {
                    debug_assert!(battle.buildable(tile, kind));
                    let tower = battle.new_tower_for_tile(kind, tile);
                    battle.world.towers.insert(tile, tower);
                }
            }
            Workload::Runeweave => {
                // The rune bloom plays over the peaceful courtyard, like the intro.
                battle.open_kingdom();
                battle.frame_startup_fountain(cols, rows);
            }
        }
        Self {
            battle,
            preset,
            started: Instant::now(),
            rng: Rng::new(SEED),
            next_tick: 0,
            spawn_ticks: Vec::new(),
            frame: 0,
        }
    }

    fn phase_at(tick: u32) -> (usize, u32) {
        match tick / TICKS_PER_SECOND {
            0..15 => (0, 0),
            15..30 => (1, 15 * TICKS_PER_SECOND),
            _ => (2, 30 * TICKS_PER_SECOND),
        }
    }

    // Fixed ticks keep volleys and impacts reproducible when presentations are skipped.
    fn sample(&mut self, elapsed: Duration) -> Option<usize> {
        if elapsed >= DURATION {
            return None;
        }
        let tick = (elapsed.as_nanos() * u128::from(TICKS_PER_SECOND) / 1_000_000_000) as u32;
        while self.next_tick <= tick {
            self.advance_tick(self.next_tick);
            self.next_tick += 1;
        }
        Some(Self::phase_at(tick).0)
    }

    fn advance_tick(&mut self, tick: u32) {
        let battle = &mut self.battle;
        battle.t = tick as f32 * STEP;
        let (phase, phase_start) = Self::phase_at(tick);
        let existing = if phase == 0 {
            0
        } else {
            self.preset.counts[phase - 1]
        };
        let new = self.preset.counts[phase] - existing;
        let deployed =
            1 + (new - 1) * (tick - phase_start).min(DEPLOY_TICKS) as usize / DEPLOY_TICKS as usize;
        while battle.enemies.len() < existing + deployed {
            let kind = KINDS[self.rng.next_range(0, KINDS.len() as i32) as usize];
            // Keep the march going under fire. Impacts still use the game's damage effects.
            let mut enemy = Enemy::with_hp_mul(kind, 1000.0, self.rng.next_u32().into());
            enemy.path_lateral = self.rng.next_f32() * 14.0 - 7.0;
            battle.enemies.push(enemy);
            self.spawn_ticks.push(tick);
        }
        let total = battle.world.route_total(0);
        let speed = total * TICKS_PER_SECOND as f32 / TRAVEL_TICKS as f32;
        for (index, (enemy, spawn)) in battle.enemies.iter_mut().zip(&self.spawn_ticks).enumerate()
        {
            let age = tick - spawn;
            let lap_tick = age % (TRAVEL_TICKS + 1);
            if lap_tick == 0 {
                enemy.hp = enemy.maxhp;
                enemy.flash = 0.0;
                // Arrows from the previous lap must finish near the gate.
                let lap = age / (TRAVEL_TICKS + 1);
                enemy.id = 1 + index as u64 + u64::from(lap) * self.preset.counts[2] as u64;
            }
            let data = enemy.kind.data();
            enemy.s = total * (lap_tick as f32 / TRAVEL_TICKS as f32);
            let (x, y, direction) =
                battle
                    .world
                    .pos_at_offset_route(0, enemy.s, enemy.path_lateral);
            enemy.x = x;
            enemy.y = y;
            if direction != 0 {
                enemy.flip = direction < 0;
            }
            let animation_rate = if data.step > 0.0 {
                speed / data.step
            } else {
                8.0
            };
            enemy.anim = enemy.phase + battle.t * animation_rate;
            enemy.flash = (enemy.flash - STEP).max(0.0);
            if data.fly > 0.0 {
                enemy.lift = data.fly + 1.6 * (battle.t * 4.0 + enemy.phase).sin();
            }
        }

        // Use a fixed tower order even when the world's hash map order changes.
        for (tile, _) in TOWERS {
            let tower = battle.world.towers.get_mut(&tile).unwrap();
            tower.cd -= STEP;
            tower.recoil = (tower.recoil - STEP).max(0.0);
            if tower.cd <= 0.0 {
                if let Some(target) = battle.tower_target(tile) {
                    let tower = battle.world.towers.get_mut(&tile).unwrap();
                    tower.cd = tower.fire_cd();
                    tower.recoil = 0.25;
                    battle.fire_at(tile, target);
                }
            }
        }
        battle.update_projectiles(STEP);
        battle.parts.retain_mut(|particle| particle.advance(STEP));
        battle.floats.retain_mut(|float| {
            float.life -= STEP;
            float.y -= 14.0 * STEP;
            float.life > 0.0
        });
        battle.fx.retain_mut(|effect| {
            *effect.age_mut() += STEP;
            *effect.age_mut() < effect.life()
        });
    }

    pub(super) fn draw(
        &mut self,
        fb: &mut Screen,
        scene: &mut Screen,
        sprites: &mut SpriteMap,
        fps: f32,
    ) -> bool {
        self.draw_at(self.started.elapsed(), fb, scene, sprites, fps)
    }

    /// Shared by the live loop and tests, which need to step time explicitly.
    fn draw_at(
        &mut self,
        elapsed: Duration,
        fb: &mut Screen,
        scene: &mut Screen,
        sprites: &mut SpriteMap,
        fps: f32,
    ) -> bool {
        if elapsed >= DURATION {
            return false;
        }
        self.frame = self.frame.wrapping_add(1);
        let phase = match self.preset.workload {
            Workload::Battle => Some(self.draw_battle_frame(elapsed, fb, scene, sprites)),
            Workload::Runeweave => {
                self.draw_runeweave_frame(elapsed, fb, scene, sprites);
                None
            }
        };
        self.draw_hud(fb, elapsed, phase, fps);
        true
    }

    fn draw_battle_frame(
        &mut self,
        elapsed: Duration,
        fb: &mut Screen,
        scene: &mut Screen,
        sprites: &mut SpriteMap,
    ) -> usize {
        let phase = self
            .sample(elapsed)
            .expect("duration is checked before drawing");
        let battle = &mut self.battle;
        let lead = &battle.enemies[0];
        let (x, y, _) = battle.world.pos_at_offset_route(0, lead.s, 0.0);
        battle.camera = (x as i32 - fb.cols as i32, y as i32 - fb.rows as i32 * 2);
        battle.layout_camera(fb.cols, fb.rows);
        battle.draw_battle(scene, sprites);
        std::mem::swap(&mut fb.cur, &mut scene.cur);
        phase
    }

    fn draw_runeweave_frame(
        &mut self,
        elapsed: Duration,
        fb: &mut Screen,
        scene: &mut Screen,
        sprites: &mut SpriteMap,
    ) {
        let seconds = elapsed.as_secs_f32();
        // Run the rune fields faster than real time so dropped frames read as
        // a visible stutter rather than blending into the motion.
        let time = seconds * RUNEWEAVE_SPEED;
        let battle = &mut self.battle;
        battle.t = seconds;
        battle.draw_battle(scene, sprites);
        std::mem::swap(&mut fb.cur, &mut scene.cur);
        // Dusk-blue the courtyard so the rune light reads clearly over it.
        for pixel in &mut fb.cur {
            *pixel = mix_colors(*pixel, DUSK, 0.55);
        }

        let (fx, fy) = battle.fountain_position();
        let (cx, cy) = (fx as f32 / 2.0, fy as f32 / 4.0);
        let cols = fb.cols;
        let rows = fb.rows;
        fb.tx.clear();
        // Keep the HUD strip legible over the runes.
        for row in 0..3.min(rows) {
            for col in 0..cols {
                fb.tx.insert(
                    (row, col),
                    TextCell {
                        ch: ' ',
                        fg: UI_FG,
                        bg: UI_PANEL,
                        bold: false,
                        scene_bg: false,
                        hud_corner: None,
                    },
                );
            }
        }
        for row in 0..rows {
            for col in 0..cols {
                let dx = col as f32 - cx;
                let dy = (row as f32 - cy) * 2.0;
                let distance = (dx * dx + dy * dy).sqrt();
                // Two sine fields at different speeds interfere into a woven
                // ring pattern, so the bloom never looks like a plain ripple.
                let ring = (distance * 0.27 - time * 2.0).sin() * 0.5 + 0.5;
                let counter = (distance * 0.11 + time * 0.9 + 2.4).sin() * 0.5 + 0.5;
                let weave = (ring * 0.68 + counter * 0.32).powf(1.45);
                let noise = smooth_noise(
                    col as f32 * 0.12 + time * 0.5,
                    row as f32 * 0.18 - time * 0.35,
                );
                let falloff = 0.30 + 0.70 * (-distance * 0.009).exp();
                let energy = (weave * (0.74 + 0.26 * noise.abs()) * falloff).clamp(0.0, 1.0);
                let hue = (distance * 0.013 - time * 0.05 + counter * 0.20 + noise * 0.08)
                    .rem_euclid(1.0);
                let base = aurora_color(hue);
                let grain = (h2(col as i32, row as i32) as f32 / 65535.0 - 0.5) * 0.55;
                let shade = (energy * 5.0 + grain).round().clamp(0.0, 5.0) as usize;
                let mut fg = mix_colors(0x0b1a2b, base, 0.30 + 0.70 * energy);
                // The fountain itself burns gold through the weave.
                let core = (-distance * 0.14).exp() * (0.55 + 0.45 * ring);
                fg = mix_colors(fg, AURORA[4], (core * 0.65).clamp(0.0, 1.0));
                let sparkle = h2(col as i32, row as i32 * 71 + (self.frame / 2) as i32) % 173 == 0
                    && energy > 0.42;
                let (ch, bold) = if sparkle {
                    fg = RUNE_SPARK_COLOR;
                    (RUNE_SPARK, true)
                } else {
                    (RUNE_SHADES[shade], false)
                };
                // Nudge one channel per cell each frame. The change is invisible,
                // but it forces a full glyph repaint in browsers and a full cell
                // diff in terminals: exactly the reveal-animation workload.
                fg = shimmer(fg, h2(col as i32, row as i32) ^ self.frame);
                fb.tx.insert(
                    (row, col),
                    TextCell {
                        ch,
                        fg,
                        bg: DUSK,
                        bold,
                        scene_bg: true,
                        hud_corner: None,
                    },
                );
            }
        }
    }

    fn draw_hud(&self, fb: &mut Screen, elapsed: Duration, phase: Option<usize>, fps: f32) {
        let title = match phase {
            Some(phase) => format!("Benchmark: {} | Phase: {}", self.preset.name, PHASES[phase]),
            None => format!("Benchmark: {}", self.preset.name),
        };
        fb.text(0, 0, &title, UI_GOLD, UI_PANEL);

        let secs = elapsed.as_secs();
        let filled = (elapsed.as_millis() * 16 / DURATION.as_millis()) as usize;
        fb.text(
            1,
            0,
            &format!(
                "Elapsed {secs:02}s | Remaining {:02}s",
                DURATION.as_secs() - secs
            ),
            UI_FG,
            UI_PANEL,
        );
        fb.text(
            2,
            0,
            &format!(
                "[{}{}] Esc: cancel",
                "#".repeat(filled),
                "-".repeat(16 - filled)
            ),
            UI_FG,
            UI_PANEL,
        );
        let fps = format!("{fps:.0} fps");
        let fps_col = fb.cols.saturating_sub(fps.len() + 2);
        fb.text_bold(0, fps_col, &fps, UI_FG, UI_PANEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_fps_is_bold_in_the_top_right_corner() {
        let cols = 80;
        let mut run = Run::new(&PRESETS[0], cols, 24);
        let mut fb = Screen::new(cols, 24);
        let mut scene = Screen::new_scaled(cols, 24, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw(&mut fb, &mut scene, &mut sprites, 119.6));

        let fps = "120 fps";
        let col = cols - fps.len() - 2;
        for (offset, ch) in fps.chars().enumerate() {
            let cell = &fb.tx[&(0, col + offset)];
            assert_eq!(cell.ch, ch);
            assert!(cell.bold);
        }
    }

    #[test]
    fn phase_counts_and_deadline_follow_elapsed_time() {
        let preset = &PRESETS[0];
        let mut run = Run::new(preset, 80, 24);
        for (millis, phase) in [
            (0, 0),
            (14_999, 0),
            (15_000, 1),
            (29_999, 1),
            (30_000, 2),
            (39_999, 2),
        ] {
            assert_eq!(run.sample(Duration::from_millis(millis)), Some(phase));
            assert!(run.battle.enemies.len() <= preset.counts[phase]);
            if matches!(millis, 14_999 | 29_999 | 39_999) {
                assert_eq!(run.battle.enemies.len(), preset.counts[phase]);
            }
        }
        assert_eq!(run.sample(DURATION), None);
        assert_eq!(run.sample(Duration::from_secs(90)), None);
    }

    #[test]
    fn enemies_reach_the_gate_under_tower_fire() {
        let mut run = Run::new(&PRESETS[0], 80, 24);
        run.sample(Duration::ZERO);
        let id = run.battle.enemies[0].id;
        assert_eq!(run.battle.enemies[0].s, 0.0);
        let mut saw_arrow = false;
        let mut saw_boulder = false;
        let mut saw_holy_effect = false;
        let mut saw_hit = false;
        for tick in 1..=TRAVEL_TICKS {
            run.advance_tick(tick);
            saw_arrow |= run
                .battle
                .projs
                .iter()
                .any(|projectile| matches!(projectile, super::super::Projectile::Arrow { .. }));
            saw_boulder |=
                run.battle.projs.iter().any(|projectile| {
                    matches!(projectile, super::super::Projectile::Boulder { .. })
                });
            saw_holy_effect |= !run.battle.fx.is_empty();
            saw_hit |= run
                .battle
                .enemies
                .iter()
                .any(|enemy| enemy.hp < enemy.maxhp);
            assert!(run.battle.enemies[0].alive);
        }
        assert!(saw_arrow);
        assert!(saw_boulder);
        assert!(saw_holy_effect);
        assert!(saw_hit);
        assert_eq!(run.battle.enemies[0].s, run.battle.world.route_total(0));
        run.advance_tick(TRAVEL_TICKS + 1);
        assert_eq!(run.battle.enemies[0].s, 0.0);
        assert_ne!(run.battle.enemies[0].id, id);
    }

    #[test]
    fn skipping_frames_reproduces_the_same_peak_battlefield() {
        let preset = &PRESETS[0];
        let mut continuous = Run::new(preset, 80, 24);
        let mut skipped = Run::new(preset, 80, 24);
        for second in 0..32 {
            continuous.sample(Duration::from_secs(second));
        }
        let at = Duration::from_millis(32_417);
        let mut sprites = crate::sprites::load_all();
        let mut pixels = |run: &mut Run| {
            run.sample(at);
            let mut scene = Screen::new_scaled(80, 24, 2);
            run.battle.draw_battle(&mut scene, &mut sprites);
            scene.cur
        };
        assert!(pixels(&mut continuous) == pixels(&mut skipped));
    }

    #[test]
    fn runeweave_covers_every_cell_and_repaints_each_frame() {
        let cols = 80;
        let rows = 24;
        let mut run = Run::new(&PRESETS[1], cols, rows);
        let mut fb = Screen::new(cols, rows);
        let mut scene = Screen::new_scaled(cols, rows, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw_at(
            Duration::from_millis(1_000),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0,
        ));
        // Every terminal cell carries a rune, so the browser marks every row dirty.
        assert_eq!(fb.tx.len(), cols * rows);

        let first = fb.tx.clone();
        let mut output = Vec::new();
        fb.present(&mut output).unwrap();
        output.clear();

        assert!(run.draw_at(
            Duration::from_millis(1_050),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0,
        ));
        let body_rows = rows - 4;
        let mut changed_rows = vec![false; rows];
        let mut changed = 0;
        for row in 4..rows {
            for col in 0..cols {
                if fb.tx.get(&(row, col)) != first.get(&(row, col)) {
                    changed += 1;
                    changed_rows[row] = true;
                }
            }
        }
        // Every row must change so the browser cannot reuse any dirty row.
        assert!(changed_rows[4..].iter().all(|&row| row));
        assert!(changed >= body_rows * cols * 9 / 10, "{changed} cells");

        // A second frame must send nearly the whole screen, not a few sprites.
        fb.present(&mut output).unwrap();
        assert!(output.len() > cols * rows * 8, "{} bytes", output.len());
    }

    #[test]
    fn runeweave_draws_far_more_glyphs_than_the_battle_workload() {
        fn glyphs(preset: &'static Preset) -> usize {
            let (cols, rows) = (100, 30);
            let mut run = Run::new(preset, cols, rows);
            let mut fb = Screen::new(cols, rows);
            let mut scene = Screen::new_scaled(cols, rows, 2);
            let mut sprites = crate::sprites::load_all();
            assert!(run.draw_at(
                Duration::from_millis(1_000),
                &mut fb,
                &mut scene,
                &mut sprites,
                60.0,
            ));
            fb.tx.values().filter(|cell| cell.ch != ' ').count()
        }

        let battle = glyphs(&PRESETS[0]);
        let runeweave = glyphs(&PRESETS[1]);
        // The browser redraws every glyph in a dirty row, so coverage is the
        // cost that matters. Battle only overlays its HUD; Runeweave fills the
        // screen and is meant to remain an order of magnitude heavier.
        assert!(runeweave >= (30 - 3) * 100, "runeweave must fill the body");
        assert!(
            runeweave > battle * 10,
            "battle drew {battle} glyphs, runeweave drew {runeweave}"
        );
    }

    #[test]
    fn runeweave_finishes_at_the_shared_deadline() {
        let mut run = Run::new(&PRESETS[1], 80, 24);
        let mut fb = Screen::new(80, 24);
        let mut scene = Screen::new_scaled(80, 24, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw_at(
            Duration::from_millis(39_999),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0,
        ));
        assert!(!run.draw_at(DURATION, &mut fb, &mut scene, &mut sprites, 60.0));
    }
}
