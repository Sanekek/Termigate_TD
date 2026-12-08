//! Scripted rendering workloads. The player's game stays parked on the selection page.
use super::sim::emit_drake_breath;
use super::{Enemy, Game, LevelState};
use crate::data::{EnemyKind, TowerKind, UI_FG, UI_GOLD, UI_PANEL, UI_RED};
use crate::gfx::{mix_colors, Screen, TextCell};
use crate::sprites::SpriteMap;
use crate::world::{h2, smooth_noise, Rng};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Instant, SystemTime};
#[cfg(target_arch = "wasm32")]
use web_time::{Instant, SystemTime};

mod report;
use report::Recorder;
pub(crate) use report::Report;

pub(super) const PROJECT_VERSION: &str = env!("CARGO_PKG_VERSION");
// Bump when a workload or measurement change affects comparisons with older runs.
pub(super) const BENCHMARK_REVISION: u32 = 6;

/// Lengths a player can pick for a benchmark. The first entry is the default.
pub(super) const BENCHMARK_DURATIONS: [u64; 3] = [20, 40, 60];
pub(super) const DEFAULT_BENCHMARK_DURATION: usize = 0;
const SEED: u64 = 0x5444_4245;
const TICKS_PER_SECOND: u32 = 30;
const STEP: f32 = 1.0 / TICKS_PER_SECOND as f32;
const DEPLOY_TICKS: u32 = 2 * TICKS_PER_SECOND;
/// Critically-damped-ish spring that gives the camera its weight. Enemies can
/// appear and die suddenly, so following their centre with a plain lerp still
/// reads as a snap; the spring absorbs those jumps.
const CAMERA_STIFFNESS: f32 = 4.5;
const CAMERA_DAMPING: f32 = 4.5;
/// Long frames must not throw the camera across the map in one step.
const CAMERA_MAX_STEP: f32 = 0.1;
/// Handheld drift keeps the camera alive even while the horde is bunched in
/// one corner. Frequencies differ so the motion never feels like a loop.
const CAMERA_DRIFT_X: f32 = 8.0;
const CAMERA_DRIFT_Y: f32 = 5.0;
const CAMERA_DRIFT_SPEED_X: f32 = 0.70;
const CAMERA_DRIFT_SPEED_Y: f32 = 0.53;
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
/// Fireflies get their own glyphs so they read as warm moving lights instead
/// of another rune shade.
const FIREFLY_BRIGHT: char = '✦';
const FIREFLY_DIM: char = '•';
const FIREFLY_WARM: u32 = 0xffd98a;
const FIREFLY_COOL: u32 = 0xddef9b;
const FIREFLY_COUNT: usize = 24;
const DUSK: u32 = 0x070b16;
const AURORA: [u32; 5] = [0x5ddaca, 0x689aeb, 0xa78ae2, 0xe491b8, 0xffcd78];
/// Rune-field time multiplier. Faster motion makes frame drops obvious.
const RUNEWEAVE_SPEED: f32 = 1.6;
/// How long the resize warning stays on the benchmark HUD.
const RESIZE_NOTICE: Duration = Duration::from_secs(4);
const RESIZE_NOTICE_TEXT: &str = "Benchmark restarted: window size changed";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Workload {
    Battle,
    Runeweave,
}

pub(super) struct Preset {
    pub(super) name: &'static str,
    /// One-line explanation of what this workload is the right tool for.
    pub(super) best_for: &'static str,
    workload: Workload,
    counts: [usize; 3],
}

pub(super) const PRESETS: [Preset; 2] = [
    Preset {
        name: "BattleBench",
        best_for: "Dragons swarm the towers. Measures GPU fill rate and sustained combat FPS.",
        workload: Workload::Battle,
        counts: [32, 56, 88],
    },
    Preset {
        name: "SymbolWaveBench",
        best_for: "Glyphs and fireflies light the courtyard. Measures text rendering throughput.",
        workload: Workload::Runeweave,
        counts: [0, 0, 0],
    },
];

/// Battle phases keep their authored 15 s and 30 s boundaries at the classic
/// 40-second length and scale with the selected duration otherwise.
fn battle_phase_starts(duration: Duration) -> [u64; PHASES.len()] {
    let seconds = duration.as_secs();
    [0, seconds * 15 / 40, seconds * 30 / 40]
}

/// Sample earlier orbital positions so each tail follows its head through the turns.
fn draw_orbiting_comets(fb: &mut Screen, cx: f32, cy: f32, seconds: f32, frame: u32) {
    let radius = (fb.cols as f32 * 0.36).min(fb.rows as f32 * 1.05);
    // Stagger the radii and reverse alternating orbits to separate the trails.
    const ORBITS: [(f32, f32, u32); 7] = [
        (1.00, 0.85, 0x73efe6),
        (0.67, -0.67, 0xffbc82),
        (0.84, 0.72, 0xb09aff),
        (0.48, -0.94, 0xff95b4),
        (1.08, 0.58, 0x82bcff),
        (0.76, -0.81, 0xb7e998),
        (0.57, 0.99, 0xf9d782),
    ];
    let mut heads = [None; ORBITS.len()];
    for (index, (scale, speed, color)) in ORBITS.into_iter().enumerate() {
        let offset = index as f32 * std::f32::consts::TAU / heads.len() as f32;
        let radius = radius * scale;
        let samples = (radius * 3.0).ceil().max(1.0) as usize;
        for step in (0..=samples).rev() {
            let age = step as f32 / samples as f32;
            let t = seconds - age * 1.4;
            let angle = t * speed + offset;
            let reach = radius * (0.82 + 0.18 * (angle * 2.0 + offset).sin());
            let x = cx + reach * angle.cos();
            let y = (cy + reach * (angle + 0.38 * (t * 0.3).sin()).sin() * 0.34) * 2.0;
            if x < 0.0 || y < 6.0 {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let Some(cell) = fb.tx.get_mut(&(y / 2, x)) else {
                continue;
            };
            if step == 0 {
                heads[index] = Some((x, y, color));
                continue;
            }
            cell.ch = if age > 0.76 {
                '·'
            } else if y % 2 == 0 {
                '▀'
            } else {
                '▄'
            };
            let light = 1.0 - age;
            let trail = mix_colors(0x293450, color, light * light);
            cell.fg = shimmer(
                mix_colors(trail, 0xfff2d9, (1.0 - age * 8.0).max(0.0)),
                frame,
            );
            cell.bold = age < 0.12;
        }
    }
    for (x, y, color) in heads.into_iter().flatten() {
        // Tint the scene behind the glyphs on its half-cell pixel grid.
        for py in y.saturating_sub(3).max(6)..=(y + 3).min(fb.ph - 1) {
            for px in x.saturating_sub(3)..=(x + 3).min(fb.pw - 1) {
                let dx = px.abs_diff(x);
                let dy = py.abs_diff(y);
                let falloff = (1.0 - (dx * dx + dy * dy) as f32 / 10.0).max(0.0);
                let pixel = &mut fb.cur[py * fb.pw + px];
                *pixel = mix_colors(*pixel, color, 0.42 * falloff * falloff);
            }
        }
        if let Some(cell) = fb.tx.get_mut(&(y / 2, x)) {
            cell.ch = '✦';
            cell.fg = shimmer(mix_colors(color, 0xfff2d9, 0.85), frame);
            cell.bold = true;
        }
    }
}

fn aurora_color(t: f32) -> u32 {
    let t = t * AURORA.len() as f32;
    let index = t as usize;
    mix_colors(
        AURORA[index % AURORA.len()],
        AURORA[(index + 1) % AURORA.len()],
        t - index as f32,
    )
}

#[derive(Clone, Copy)]
struct Firefly {
    x: f32,
    y: f32,
    opacity: f32,
    color: u32,
}

/// A loose swarm spread across the rune field. Positions and pulses are pure
/// functions of time, so skipped frames land on the same night sky.
fn firefly_swarm(time: f32, cols: usize, rows: usize) -> [Firefly; FIREFLY_COUNT] {
    const COLUMNS: usize = 6;
    const GRID_ROWS: usize = FIREFLY_COUNT.div_ceil(COLUMNS);
    let width = cols.max(1) as f32;
    let top = 3.0;
    let bottom = (rows.saturating_sub(1)) as f32;
    let height = (bottom - top).max(1.0);
    std::array::from_fn(|index| {
        let seed_a = h2(index as i32 * 3 + 1, 0x51f1) as f32 / 65535.0;
        let seed_b = h2(index as i32 * 5 + 7, 0x9e37) as f32 / 65535.0;
        let seed_c = h2(index as i32 * 7 + 11, 0x7f4a) as f32 / 65535.0;
        let column = index % COLUMNS;
        let grid_row = index / COLUMNS % GRID_ROWS;
        let anchor_x = (column as f32 + 0.25 + 0.5 * seed_a) / COLUMNS as f32 * width;
        let anchor_y = top + (grid_row as f32 + 0.25 + 0.5 * seed_b) / GRID_ROWS as f32 * height;
        let phase = seed_a * std::f32::consts::TAU;
        // Fast enough to read as restless insects even on a slow terminal.
        let drift = time * (1.3 + 0.8 * seed_c);
        let pulse = (0.5 + 0.5 * (time * (2.0 + 1.6 * seed_b) + phase * 2.0).sin()).powi(2);
        Firefly {
            x: (anchor_x + (drift + phase).sin() * (1.6 + 2.0 * seed_b)).clamp(0.0, width - 1.0),
            y: (anchor_y + (drift * 1.23 + phase * 1.7).cos() * (1.2 + 1.4 * seed_c))
                .clamp(top, bottom),
            // The squared pulse leaves a long, deep trough between flashes.
            opacity: 0.08 + 0.92 * pulse,
            color: if seed_c > 0.45 {
                FIREFLY_WARM
            } else {
                FIREFLY_COOL
            },
        }
    })
}

/// Light the pixel scene under each firefly so the swarm reads as bright
/// moving lamps instead of isolated glyphs. Benchmark-only: the hub keeps its
/// subtler fireflies.
fn paint_firefly_glow(fb: &mut Screen, fireflies: &[Firefly]) {
    if fb.cols == 0 || fb.ph == 0 {
        return;
    }
    let width = fb.cols as f32;
    let height = fb.ph as f32;
    for fly in fireflies {
        let reach = 3.6;
        let color = mix_colors(fly.color, 0xffffff, 0.35);
        let center_y = fly.y * 2.0;
        let x0 = (fly.x - reach).floor().max(0.0) as usize;
        let x1 = (fly.x + reach).ceil().min(width - 1.0) as usize;
        let y0 = (center_y - reach * 2.0).floor().max(0.0) as usize;
        let y1 = (center_y + reach * 2.0).ceil().min(height - 1.0) as usize;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 - fly.x;
                let dy = (py as f32 - center_y) * 0.5;
                let distance = (dx * dx + dy * dy).sqrt();
                if distance >= reach {
                    continue;
                }
                // Squared falloff keeps the core concentrated and the rim soft.
                let falloff = 1.0 - distance / reach;
                let amount = (falloff * falloff * fly.opacity * 0.8).clamp(0.0, 0.92);
                let pixel = &mut fb.cur[py * fb.pw + px];
                *pixel = mix_colors(*pixel, color, amount);
            }
        }
    }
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

/// Add a slow sway to `base` while keeping the result inside `min..=max`.
/// A camera pinned to an edge sways inward instead of sticking to the border,
/// so the battlefield never freezes in a corner.
fn drift_within(base: f32, min: f32, max: f32, phase: f32, amplitude: f32) -> f32 {
    if max <= min {
        return min;
    }
    let sway = phase.sin() * amplitude;
    let target = if base <= min + 0.001 {
        min + sway.abs()
    } else if base >= max - 0.001 {
        max - sway.abs()
    } else {
        base + sway
    };
    target.clamp(min, max)
}

pub(crate) struct Run {
    battle: Game,
    preset: &'static Preset,
    duration: Duration,
    measurement: Option<Recorder>,
    rng: Rng,
    next_tick: u32,
    frame: u32,
    /// Sub-pixel camera followed by `battle.camera`. Kept fractional so the
    /// spring eases instead of quantising to the character grid.
    camera: (f32, f32),
    camera_velocity: (f32, f32),
    camera_goal: (f32, f32),
    last_camera_frame: Option<Duration>,
    last_ambient_frame: Option<Duration>,
    /// How many times a live resize restarted the run before this measurement.
    restarts: usize,
    /// Elapsed time until which the HUD shows the red resize notice.
    notice_until: Option<Duration>,
}

impl Run {
    pub(super) fn new(
        preset: &'static Preset,
        duration: Duration,
        cols: usize,
        rows: usize,
    ) -> Self {
        // Game::new preloads the first campaign battlefield without touching storage.
        let mut battle = Game::new(cols, rows);
        match preset.workload {
            Workload::Battle => {
                for (tile, kind) in TOWERS {
                    debug_assert!(battle.buildable(tile, kind));
                    let tower = battle.new_tower_for_tile(kind, tile);
                    battle.world.towers.insert(tile, tower);
                }
                // A benchmark must not change the player's campaign progress.
                // Victory keeps kills and gore but skips bounty, discoveries
                // and the save write that a normal battlefield death triggers.
                battle.level_state = LevelState::Victory;
            }
            Workload::Runeweave => {
                // The rune bloom plays over the peaceful courtyard at night,
                // when the fountain light and fireflies carry the scene.
                battle.open_kingdom();
                battle.night = true;
                battle.benchmark_fountain_glow = true;
                battle.frame_startup_fountain(cols, rows);
            }
        }
        let camera = (battle.camera.0 as f32, battle.camera.1 as f32);
        Self {
            battle,
            preset,
            duration,
            measurement: None,
            rng: Rng::new(SEED),
            next_tick: 0,
            frame: 0,
            camera,
            camera_velocity: (0.0, 0.0),
            camera_goal: camera,
            last_camera_frame: None,
            last_ambient_frame: None,
            restarts: 0,
            notice_until: None,
        }
    }

    fn phase_at(tick: u32, duration: Duration) -> (usize, u32) {
        let second = u64::from(tick / TICKS_PER_SECOND);
        let starts = battle_phase_starts(duration);
        let phase = starts.partition_point(|&start| start <= second) - 1;
        (phase, starts[phase] as u32 * TICKS_PER_SECOND)
    }

    // Fixed ticks keep volleys and impacts reproducible when presentations are skipped.
    fn sample(&mut self, elapsed: Duration) -> Option<usize> {
        if elapsed >= self.duration {
            return None;
        }
        let tick = (elapsed.as_nanos() * u128::from(TICKS_PER_SECOND) / 1_000_000_000) as u32;
        while self.next_tick <= tick {
            self.advance_tick(self.next_tick);
            self.next_tick += 1;
        }
        Some(Self::phase_at(tick, self.duration).0)
    }

    fn advance_tick(&mut self, tick: u32) {
        let battle = &mut self.battle;
        battle.t = tick as f32 * STEP;
        let (phase, phase_start) = Self::phase_at(tick, self.duration);
        // Cloud shadows drift here too; the benchmark used to freeze them.
        battle.update_ambient_motion(STEP);
        battle.pending_parts.clear();

        // Enemies march at their authored speed. Fast wolves outpace trolls
        // instead of every kind completing the road on the same fixed timer.
        let total = battle.world.route_total(0);
        {
            let world = &battle.world;
            let t = battle.t;
            for enemy in &mut battle.enemies {
                if !enemy.alive {
                    continue;
                }
                if enemy.slow_timer > 0.0 {
                    enemy.slow_timer = (enemy.slow_timer - STEP).max(0.0);
                    if enemy.slow_timer <= 0.0 {
                        enemy.slow_pct = 0.0;
                    }
                }
                let slow_mult = if enemy.slow_timer > 0.0 {
                    (1.0 - enemy.slow_pct).clamp(0.1, 1.0)
                } else {
                    1.0
                };
                let data = enemy.kind.data();
                let speed = data.spd
                    * enemy.speed_multiplier()
                    * enemy.speed_scale
                    * slow_mult
                    * world.speed_scale_at_route(enemy.route, enemy.s);
                enemy.s += speed * STEP;
                if enemy.s >= total {
                    // Recycle at the gate like an endless wave. A fresh id
                    // keeps in-flight arrows from chasing the recycled body.
                    let kind = enemy.kind;
                    let wave = enemy.wave;
                    let lateral = enemy.path_lateral;
                    let mut fresh = Enemy::with_hp_mul(kind, 1.0, u64::from(self.rng.next_u32()));
                    fresh.wave = wave;
                    fresh.path_lateral = lateral;
                    *enemy = fresh;
                }
                let (x, y, direction) =
                    world.pos_at_offset_route(enemy.route, enemy.s, enemy.path_lateral);
                enemy.x = x;
                enemy.y = y;
                if direction != 0 {
                    enemy.flip = direction < 0;
                }
                if !enemy.sleeping {
                    if data.step > 0.0 {
                        enemy.anim += speed * STEP / data.step;
                    } else {
                        enemy.anim += STEP
                            * if enemy.kind == EnemyKind::Drake {
                                4.5
                            } else {
                                8.0
                            };
                    }
                }
                if data.fly > 0.0 {
                    let freq = if enemy.kind == EnemyKind::Drake {
                        2.5
                    } else {
                        5.0
                    };
                    enemy.lift = data.fly + 1.6 * (t * freq + enemy.phase).sin();
                }
                enemy.flash = (enemy.flash - STEP).max(0.0);
                enemy.since_damage += STEP;
            }
        }

        // Every dragon breathes fire on its own cadence, just like the real
        // battlefield. The pending buffer is appended after the particle
        // update below so these emissions start at the end of the frame.
        let mut breath_rng = Rng::new(
            (tick as u64)
                .wrapping_mul(0x9e37_79b9)
                .wrapping_add(battle.parts.len() as u64),
        );
        for enemy in &mut battle.enemies {
            if enemy.alive && enemy.kind == EnemyKind::Drake {
                emit_drake_breath(enemy, STEP, &mut breath_rng, &mut battle.pending_parts);
            }
        }

        // Towers deal real damage. Use a fixed tower order even when the
        // world's hash map order changes.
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
        battle.update_gore(STEP);
        battle.parts.retain_mut(|particle| particle.advance(STEP));
        battle.parts.append(&mut battle.pending_parts);
        if battle.parts.len() > 900 {
            let drain_to = battle.parts.len() - 900;
            battle.parts.drain(0..drain_to);
        }
        battle.floats.retain_mut(|float| {
            float.life -= STEP;
            float.y -= 14.0 * STEP;
            float.life > 0.0
        });
        battle.fx.retain_mut(|effect| {
            *effect.age_mut() += STEP;
            *effect.age_mut() < effect.life()
        });
        battle.enemies.retain(|enemy| enemy.alive);

        Self::maintain_wave(battle, &mut self.rng, self.preset, phase, phase_start, tick);
    }

    /// Keep the wave at its target population. New arrivals ramp in over a
    /// couple of seconds; after that, losses to tower fire are replaced so the
    /// rendering load stays comparable between runs.
    fn maintain_wave(
        battle: &mut Game,
        rng: &mut Rng,
        preset: &Preset,
        phase: usize,
        phase_start: u32,
        tick: u32,
    ) {
        // Exactly one dragon opens each wave.
        if tick == phase_start {
            Self::push_enemy(battle, rng, EnemyKind::Drake, 0.0, phase);
        }
        let target = preset.counts[phase];
        let previous = if phase == 0 {
            0
        } else {
            preset.counts[phase - 1]
        };
        let new = target.saturating_sub(previous);
        let ramp = (tick - phase_start).min(DEPLOY_TICKS) as usize;
        let deployed = if new == 0 {
            target
        } else {
            (previous + 1 + (new - 1) * ramp / DEPLOY_TICKS as usize).min(target)
        };
        while battle.enemies.len() < deployed {
            let kind = Self::random_kind(rng);
            let lateral = rng.next_f32() * 14.0 - 7.0;
            Self::push_enemy(battle, rng, kind, lateral, phase);
        }
    }

    /// Mixed column for the benchmark. Trolls are durable enough to pile up
    /// and dominate the road, so two thirds of them arrive as quick
    /// kikimoras, and half of the harpy flights answer as banshees.
    fn random_kind(rng: &mut Rng) -> EnemyKind {
        match KINDS[rng.next_range(0, KINDS.len() as i32) as usize] {
            EnemyKind::Troll if rng.next_range(0, 3) < 2 => EnemyKind::Kikimora,
            EnemyKind::Harpy if rng.next_range(0, 2) == 0 => EnemyKind::Banshee,
            kind => kind,
        }
    }

    fn push_enemy(battle: &mut Game, rng: &mut Rng, kind: EnemyKind, lateral: f32, wave: usize) {
        let mut enemy = Enemy::with_hp_mul(kind, 1.0, u64::from(rng.next_u32()));
        enemy.wave = wave as i32;
        enemy.path_lateral = lateral;
        let (x, y, direction) = battle.world.pos_at_offset_route(0, 0.0, lateral);
        enemy.x = x;
        enemy.y = y;
        if direction != 0 {
            enemy.flip = direction < 0;
        }
        battle.enemies.push(enemy);
    }

    pub(super) fn draw(
        &mut self,
        fb: &mut Screen,
        scene: &mut Screen,
        sprites: &mut SpriteMap,
        fps: f32,
        fps_limit: f64,
    ) -> bool {
        let grid = (fb.cols, fb.rows);
        // A terminal resize invalidates the cached battlefield and the timing
        // of the run. Start a clean benchmark at the new size instead of
        // comparing frames drawn at two different grids.
        if (self.battle.viewport_cols, self.battle.viewport_rows) != grid {
            self.restart(grid.0, grid.1);
        }
        let restarts = self.restarts;
        let measurement = self
            .measurement
            .get_or_insert_with(|| Recorder::new(grid, fps_limit, self.duration, restarts));
        let elapsed = measurement.begin_frame();
        self.draw_at(elapsed, fb, scene, sprites, fps)
    }

    /// Reset the workload and its measurements so a resized window produces a
    /// fresh, comparable run.
    fn restart(&mut self, cols: usize, rows: usize) {
        let preset = self.preset;
        let duration = self.duration;
        let restarts = self.restarts + 1;
        *self = Run::new(preset, duration, cols, rows);
        self.restarts = restarts;
        self.notice_until = Some(RESIZE_NOTICE);
    }

    pub(crate) fn frame_submitted(&mut self) {
        if let Some(measurement) = &mut self.measurement {
            measurement.frame_submitted();
        }
    }

    pub(super) fn finish(&mut self) -> Report {
        self.measurement
            .take()
            .expect("benchmark measurement began before drawing")
            .finish(self.preset)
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
        if elapsed >= self.duration {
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

    /// Camera position that frames the centre of the living horde, clamped to
    /// the same bounds the game uses when it lays out the battlefield. A slow
    /// handheld drift is added inside those bounds so the camera keeps moving
    /// even while the horde is bunched in one corner.
    fn camera_target(&self, fb: &Screen, time: f32) -> (f32, f32) {
        let mut sum = (0.0f32, 0.0f32);
        let mut count = 0usize;
        for enemy in &self.battle.enemies {
            if enemy.alive {
                sum.0 += enemy.x;
                sum.1 += enemy.y;
                count += 1;
            }
        }
        if count == 0 {
            return self.camera_goal;
        }
        let (cx, cy) = (sum.0 / count as f32, sum.1 / count as f32);
        let world = &self.battle.world;
        let render_w = fb.cols as f32 * 2.0;
        let render_h = fb.rows as f32 * 4.0;
        let max_x = (world.pw as f32 - render_w).max(0.0);
        let (min_y, max_y) = if render_h >= world.ph as f32 {
            (0.0, 0.0)
        } else {
            (4.0, 4.0 + world.ph as f32 - render_h)
        };
        let x = (cx - render_w / 2.0).clamp(0.0, max_x);
        let y = (cy - render_h / 2.0).clamp(min_y, max_y);
        (
            drift_within(x, 0.0, max_x, time * CAMERA_DRIFT_SPEED_X, CAMERA_DRIFT_X),
            drift_within(
                y,
                min_y,
                max_y,
                time * CAMERA_DRIFT_SPEED_Y + 1.3,
                CAMERA_DRIFT_Y,
            ),
        )
    }

    /// Spring the camera toward `target`. Semi-implicit Euler with substeps
    /// keeps it stable on slow frames, and the damping gives it visible weight
    /// without ever overshooting into a jolt.
    fn step_camera(&mut self, target: (f32, f32), elapsed: Duration) {
        self.camera_goal = target;
        let Some(previous) = self.last_camera_frame.replace(elapsed) else {
            return;
        };
        let dt = elapsed
            .saturating_sub(previous)
            .as_secs_f32()
            .min(CAMERA_MAX_STEP);
        if dt <= 0.0 {
            return;
        }
        let steps = ((dt * 120.0).ceil() as usize).max(1);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let ax = (target.0 - self.camera.0) * CAMERA_STIFFNESS
                - self.camera_velocity.0 * CAMERA_DAMPING;
            let ay = (target.1 - self.camera.1) * CAMERA_STIFFNESS
                - self.camera_velocity.1 * CAMERA_DAMPING;
            self.camera_velocity.0 += ax * h;
            self.camera_velocity.1 += ay * h;
            self.camera.0 += self.camera_velocity.0 * h;
            self.camera.1 += self.camera_velocity.1 * h;
        }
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
        let target = self.camera_target(fb, elapsed.as_secs_f32());
        self.step_camera(target, elapsed);
        let camera = (self.camera.0.round() as i32, self.camera.1.round() as i32);
        let battle = &mut self.battle;
        battle.camera = camera;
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
        let ambient_dt = self
            .last_ambient_frame
            .replace(elapsed)
            .map_or(0.0, |previous| {
                elapsed.saturating_sub(previous).as_secs_f32().min(0.1)
            });
        let battle = &mut self.battle;
        // A live terminal resize changes the framebuffer dimensions under the
        // run. Re-frame the courtyard and rebuild its background before the
        // next draw, otherwise the cached background no longer matches the
        // scene buffer.
        if (battle.viewport_cols, battle.viewport_rows) != (fb.cols, fb.rows) {
            battle.frame_startup_fountain(fb.cols, fb.rows);
        }
        battle.t = seconds;
        // Keep the courtyard alive exactly as the hub does while the benchmark
        // draws it, so villagers and the other roamers keep walking.
        battle.hub_sheep.advance(ambient_dt);
        battle.hub_kikimora.advance(ambient_dt);
        battle.hub_wild.advance(ambient_dt);
        battle.hub_villagers.advance(ambient_dt);
        battle.update_ambient_motion(ambient_dt);
        battle.draw_battle(scene, sprites);
        std::mem::swap(&mut fb.cur, &mut scene.cur);
        let (fx, fy) = battle.fountain_position();
        let (cx, cy) = (fx as f32 / 2.0, fy as f32 / 4.0);
        // Pulse the fountain's light and its spill across the paving together.
        let glow_strength = 0.27 + 0.06 * (seconds * 1.8).sin();
        for (row, pixels) in fb.cur.chunks_mut(fb.pw).enumerate() {
            let dy = row as f32 - cy * 2.0;
            for (col, pixel) in pixels.iter_mut().enumerate() {
                let dx = col as f32 - cx;
                let distance = (dx / 24.0).powi(2) + (dy / 17.0).powi(2);
                let spill = (1.0 - distance * 0.52).max(0.0);
                *pixel = mix_colors(*pixel, DUSK, 0.28);
                if spill > 0.0 {
                    *pixel = mix_colors(*pixel, 0x91b8d1, glow_strength * spill * spill);
                }
            }
        }

        let fireflies = firefly_swarm(time, fb.cols, fb.rows);
        paint_firefly_glow(fb, &fireflies);
        let cols = fb.cols;
        let rows = fb.rows;
        fb.tx.clear();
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
                // Light catches the narrow crest while the trough stays translucent.
                let crest = ((ring - 0.82) / 0.18).clamp(0.0, 1.0) * falloff;
                let mut fg = mix_colors(0x102137, base, 0.20 + 0.80 * energy);
                fg = mix_colors(fg, 0xd7f5ee, crest * energy * 0.62);
                // The fountain itself burns gold through the weave.
                let core = (-distance * 0.14).exp() * (0.55 + 0.45 * ring);
                fg = mix_colors(fg, AURORA[4], (core * 0.65).clamp(0.0, 1.0));

                // Fireflies sit in front of the weave. Their warm halos tint
                // nearby runes, and the nearest fly gets a bright core glyph.
                let mut glow = 0.0;
                let mut nearest = f32::MAX;
                let mut nearest_opacity = 0.0;
                let mut nearest_color = FIREFLY_WARM;
                for fly in &fireflies {
                    let dx = col as f32 - fly.x;
                    let dy = (row as f32 - fly.y) * 2.0;
                    let distance = (dx * dx + dy * dy).sqrt();
                    if distance < nearest {
                        nearest = distance;
                        nearest_opacity = fly.opacity;
                        nearest_color = fly.color;
                    }
                    let reach = 4.0;
                    if distance < reach {
                        let falloff = 1.0 - distance / reach;
                        glow += falloff * falloff * fly.opacity;
                    }
                }
                if glow > 0.0 {
                    let halo = mix_colors(nearest_color, 0xffffff, 0.25);
                    fg = mix_colors(fg, halo, (glow * 1.15).clamp(0.0, 0.95));
                }

                // Use both scene samples over the fountain so the rim and
                // falling water keep the same detail as the courtyard view.
                let x = col as i32 * 2;
                let y = row as i32 * 4;
                let show_fountain = battle.fountain_overlaps_cell(x, y);
                let upper = (row * 2) * fb.pw + col;
                let mut bg = DUSK;
                let sparkle = h2(col as i32, row as i32 * 71 + (self.frame / 2) as i32) % 173 == 0
                    && energy > 0.42;
                let firefly = nearest < 1.1;
                let (ch, bold) = if firefly {
                    // Fade the core with the pulse too, so a dimmed fly sinks
                    // into the weave instead of staying a bright dot.
                    let core = mix_colors(nearest_color, 0xffffff, 0.25 + 0.6 * nearest_opacity);
                    fg = mix_colors(fg, core, 0.2 + 0.8 * nearest_opacity);
                    let bright = nearest_opacity > 0.5;
                    let glyph = if bright { FIREFLY_BRIGHT } else { FIREFLY_DIM };
                    (glyph, bright)
                } else if show_fountain {
                    fg = fb.cur[upper];
                    bg = fb.cur[upper + fb.pw];
                    ('▀', false)
                } else if sparkle {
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
                        bg,
                        bold,
                        scene_bg: !show_fountain || firefly,
                        hud_corner: None,
                    },
                );
            }
        }
        draw_orbiting_comets(fb, cx, cy, seconds, self.frame);
        // The HUD text writes its own UI_PANEL cells over the runes below, so
        // the weave keeps showing around the labels instead of a solid bar.
    }

    fn draw_hud(&self, fb: &mut Screen, elapsed: Duration, phase: Option<usize>, fps: f32) {
        let title = match phase {
            Some(phase) => format!("Benchmark: {} | Phase: {}", self.preset.name, PHASES[phase]),
            None => format!("Benchmark: {}", self.preset.name),
        };
        if self.notice_until.is_some_and(|until| elapsed < until) {
            // Top-left warning after an automatic restart on window resize.
            fb.text_bold(0, 0, RESIZE_NOTICE_TEXT, UI_RED, UI_PANEL);
        } else {
            fb.text(0, 0, &title, UI_GOLD, UI_PANEL);
        }

        let secs = elapsed.as_secs();
        let filled = (elapsed.as_millis() * 16 / self.duration.as_millis()) as usize;
        fb.text(
            1,
            0,
            &format!(
                "Elapsed {secs:02}s | Remaining {:02}s",
                self.duration.as_secs() - secs
            ),
            UI_FG,
            UI_PANEL,
        );
        let grid = format!("Grid: {}x{}", fb.cols, fb.rows);
        let grid_col = fb.cols.saturating_sub(grid.len() + 2);
        fb.text(1, grid_col, &grid, UI_FG, UI_PANEL);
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
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        let version_col = fb.cols.saturating_sub(version.len() + 2);
        if version_col >= 32 {
            fb.text(2, version_col, version, UI_FG, UI_PANEL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_DURATION: Duration = Duration::from_secs(40);

    #[test]
    fn pressing_r_restarts_the_same_benchmark_and_duration() {
        let mut game = Game::new(80, 24);
        game.benchmark_report =
            Some(Recorder::new((80, 24), 0.0, TEST_DURATION, 0).finish(&PRESETS[1]));

        crate::input::handle_event(&mut game, &crate::input::Event::Key("r".to_string()));

        assert!(game.benchmark_report.is_none());
        let run = game.benchmark.as_ref().unwrap();
        assert_eq!(run.preset.name, PRESETS[1].name);
        assert_eq!(run.duration, TEST_DURATION);
        assert!(run.measurement.is_none());
    }

    #[test]
    fn benchmark_fps_is_bold_in_the_top_right_corner() {
        let cols = 80;
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, cols, 24);
        let mut fb = Screen::new(cols, 24);
        let mut scene = Screen::new_scaled(cols, 24, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw(&mut fb, &mut scene, &mut sprites, 119.6, 120.0));

        let fps = "120 fps";
        let col = cols - fps.len() - 2;
        for (offset, ch) in fps.chars().enumerate() {
            let cell = &fb.tx[&(0, col + offset)];
            assert_eq!(cell.ch, ch);
            assert!(cell.bold);
        }
    }

    #[test]
    fn benchmark_grid_size_tracks_screen_resizes() {
        let cols = 80;
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, cols, 24);
        let mut fb = Screen::new(cols, 24);
        let mut scene = Screen::new_scaled(cols, 24, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw_at(Duration::ZERO, &mut fb, &mut scene, &mut sprites, 60.0));
        let grid = "Grid: 80x24";
        let col = cols - grid.len() - 2;
        for (offset, ch) in grid.chars().enumerate() {
            assert_eq!(fb.tx[&(1, col + offset)].ch, ch);
        }

        fb.resize(100, 30);
        scene.resize(100, 30);
        assert!(run.draw_at(
            Duration::from_secs(1),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0
        ));
        let grid = "Grid: 100x30";
        let col = fb.cols - grid.len() - 2;
        for (offset, ch) in grid.chars().enumerate() {
            assert_eq!(fb.tx[&(1, col + offset)].ch, ch);
        }

        // Shrinking rebuilds the smaller background as well.
        fb.resize(60, 18);
        scene.resize(60, 18);
        assert!(run.draw_at(
            Duration::from_secs(2),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0
        ));
        let grid = "Grid: 60x18";
        let col = fb.cols - grid.len() - 2;
        for (offset, ch) in grid.chars().enumerate() {
            assert_eq!(fb.tx[&(1, col + offset)].ch, ch);
        }
    }

    #[test]
    fn runeweave_benchmark_survives_screen_resizes() {
        let mut run = Run::new(&PRESETS[1], TEST_DURATION, 80, 24);
        let mut fb = Screen::new(80, 24);
        let mut scene = Screen::new_scaled(80, 24, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw_at(Duration::ZERO, &mut fb, &mut scene, &mut sprites, 60.0));

        fb.resize(100, 30);
        scene.resize(100, 30);
        assert!(run.draw_at(
            Duration::from_secs(1),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0
        ));
        let grid = "Grid: 100x30";
        let col = fb.cols - grid.len() - 2;
        for (offset, ch) in grid.chars().enumerate() {
            assert_eq!(fb.tx[&(1, col + offset)].ch, ch);
        }

        // Shrinking rebuilds the smaller background as well.
        fb.resize(60, 18);
        scene.resize(60, 18);
        assert!(run.draw_at(
            Duration::from_secs(2),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0
        ));
        let grid = "Grid: 60x18";
        let col = fb.cols - grid.len() - 2;
        for (offset, ch) in grid.chars().enumerate() {
            assert_eq!(fb.tx[&(1, col + offset)].ch, ch);
        }
    }

    #[test]
    fn resizing_the_terminal_restarts_the_benchmark_with_a_notice() {
        let mut run = Run::new(&PRESETS[1], TEST_DURATION, 80, 24);
        let mut fb = Screen::new(80, 24);
        let mut scene = Screen::new_scaled(80, 24, 2);
        let mut sprites = crate::sprites::load_all();

        assert!(run.draw(&mut fb, &mut scene, &mut sprites, 60.0, 0.0));
        run.next_tick = 500;
        run.frame = 42;

        fb.resize(100, 30);
        scene.resize(100, 30);
        assert!(run.draw(&mut fb, &mut scene, &mut sprites, 60.0, 0.0));

        // The workload, its clock and its frame counter all start over.
        assert!(
            run.next_tick < 5,
            "expected a fresh tick, got {}",
            run.next_tick
        );
        assert_eq!(run.frame, 1);
        assert_eq!(run.restarts, 1);
        assert_eq!(run.notice_until, Some(RESIZE_NOTICE));
        assert_eq!(
            (run.battle.viewport_cols, run.battle.viewport_rows),
            (100, 30)
        );

        // The warning is bold red at the top left.
        for (col, ch) in RESIZE_NOTICE_TEXT.chars().enumerate() {
            let cell = &fb.tx[&(0, col)];
            assert_eq!(cell.ch, ch);
            assert_eq!(cell.fg, UI_RED);
            assert!(cell.bold);
        }

        // It clears after a few seconds and the workload title returns.
        assert!(run.draw_at(
            Duration::from_secs(5),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0
        ));
        let title = format!("Benchmark: {}", PRESETS[1].name);
        for (col, ch) in title.chars().enumerate() {
            assert_eq!(fb.tx[&(0, col)].ch, ch);
        }
    }

    #[test]
    fn phase_counts_and_deadline_follow_elapsed_time() {
        let preset = &PRESETS[0];
        let mut run = Run::new(preset, TEST_DURATION, 80, 24);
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
        assert_eq!(run.sample(TEST_DURATION), None);
        assert_eq!(run.sample(Duration::from_secs(90)), None);
    }

    #[test]
    fn duration_choices_scale_the_battle_phases() {
        for seconds in BENCHMARK_DURATIONS {
            let duration = Duration::from_secs(seconds);
            let starts = battle_phase_starts(duration);
            assert_eq!(starts[0], 0);
            assert!(starts[0] < starts[1] && starts[1] < starts[2]);
            assert!(starts[2] < seconds);

            let mut run = Run::new(&PRESETS[0], duration, 80, 24);
            for (phase, until) in starts.iter().enumerate() {
                let at = Duration::from_secs(*until);
                assert_eq!(run.sample(at), Some(phase));
            }
            assert_eq!(
                run.sample(duration - Duration::from_millis(1)),
                Some(PHASES.len() - 1)
            );
            assert_eq!(run.sample(duration), None);
        }
    }

    #[test]
    fn benchmarks_ignore_the_configured_frame_limit() {
        let mut game = Game::new(80, 24);
        game.fps_limit = 60;
        assert_eq!(game.effective_fps_limit(), 60.0);
        game.fps_override = Some(30.0);
        assert_eq!(game.effective_fps_limit(), 30.0);

        game.benchmark = Some(Box::new(Run::new(&PRESETS[0], TEST_DURATION, 80, 24)));
        assert_eq!(
            game.effective_fps_limit(),
            0.0,
            "a benchmark must always run uncapped"
        );
    }

    #[test]
    fn each_wave_opens_with_one_dragon() {
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, 80, 24);
        for (second, wave) in [(0, 0), (15, 1), (30, 2)] {
            run.sample(Duration::from_secs(second));
            let drakes = run
                .battle
                .enemies
                .iter()
                .filter(|enemy| enemy.kind == EnemyKind::Drake && enemy.wave == wave)
                .count();
            assert_eq!(drakes, 1, "wave {wave} must introduce one dragon");
        }
    }

    #[test]
    fn towers_damage_and_kill_enemies_while_the_wave_stays_full() {
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, 80, 24);
        run.sample(Duration::ZERO);
        let mut saw_damage = false;
        let mut saw_arrow = false;
        let mut saw_boulder = false;
        let mut saw_holy_effect = false;
        for tick in 1..=TICKS_PER_SECOND * 8 {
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
            saw_damage |= run
                .battle
                .enemies
                .iter()
                .any(|enemy| enemy.hp < enemy.maxhp);
        }
        assert!(saw_arrow);
        assert!(saw_boulder);
        assert!(saw_holy_effect);
        assert!(saw_damage, "towers must damage enemies");
        // Gore only appears when an enemy is actually killed, never when one
        // is recycled at the gate, so this proves tower fire is lethal.
        assert!(
            !run.battle.blood_splats.is_empty(),
            "tower fire must be able to kill enemies"
        );
        // Losses are replaced, keeping the phase population stable.
        assert_eq!(run.battle.enemies.len(), PRESETS[0].counts[0]);
    }

    #[test]
    fn most_trolls_and_half_the_harpies_are_swapped() {
        let mut rng = Rng::new(SEED);
        let (mut trolls, mut kikimoras, mut harpies, mut banshees) = (0i32, 0i32, 0i32, 0i32);
        for _ in 0..30_000 {
            match Run::random_kind(&mut rng) {
                EnemyKind::Troll => trolls += 1,
                EnemyKind::Kikimora => kikimoras += 1,
                EnemyKind::Harpy => harpies += 1,
                EnemyKind::Banshee => banshees += 1,
                _ => {}
            }
        }
        // Two thirds of the trolls become kikimoras, so roughly twice as many.
        assert!(
            kikimoras >= trolls * 3 / 2 && kikimoras <= trolls * 5 / 2,
            "trolls {trolls}, kikimoras {kikimoras}"
        );
        // Harpies split evenly with banshees.
        assert!(
            (harpies - banshees).abs() < 600,
            "harpies {harpies}, banshees {banshees}"
        );
    }

    #[test]
    fn dragons_breathe_fire_particles() {
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, 80, 24);
        run.sample(Duration::ZERO);
        let mut saw_breath = false;
        for tick in 1..=TICKS_PER_SECOND * 2 {
            run.advance_tick(tick);
            saw_breath |= run
                .battle
                .parts
                .iter()
                .any(|particle| particle.emis && particle.size == 2);
        }
        assert!(saw_breath, "the dragon must breathe fire");
    }

    #[test]
    fn camera_target_drifts_even_with_the_horde_in_a_corner() {
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, 80, 24);
        run.sample(Duration::ZERO);
        for enemy in &mut run.battle.enemies {
            enemy.x = 0.0;
            enemy.y = 0.0;
        }
        let fb = Screen::new(80, 24);
        let first = run.camera_target(&fb, 0.0);
        let second = run.camera_target(&fb, 1.7);
        let third = run.camera_target(&fb, 3.9);
        assert_ne!(first, second);
        assert_ne!(second, third);
        assert!(second.0 > 0.0, "the camera must sway away from the edge");
    }

    #[test]
    fn camera_spring_eases_toward_its_target() {
        let mut run = Run::new(&PRESETS[0], TEST_DURATION, 80, 24);
        run.camera = (0.0, 0.0);
        run.camera_velocity = (0.0, 0.0);
        run.last_camera_frame = Some(Duration::ZERO);
        let target = (320.0, 160.0);

        run.step_camera(target, Duration::from_millis(16));
        let first = run.camera;
        // One frame must not snap the camera to the target.
        assert!(first.0 > 0.0 && first.0 < target.0 * 0.05, "{first:?}");

        for millis in (32..=8_000).step_by(16) {
            run.step_camera(target, Duration::from_millis(millis));
        }
        assert!((run.camera.0 - target.0).abs() < 1.0, "{:?}", run.camera);
        assert!((run.camera.1 - target.1).abs() < 1.0, "{:?}", run.camera);
    }

    #[test]
    fn skipping_frames_reproduces_the_same_peak_battlefield() {
        let preset = &PRESETS[0];
        let mut continuous = Run::new(preset, TEST_DURATION, 80, 24);
        let mut skipped = Run::new(preset, TEST_DURATION, 80, 24);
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
        let mut run = Run::new(&PRESETS[1], TEST_DURATION, cols, rows);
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
        // Every terminal cell is explicitly drawn, including the fountain.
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
    fn symbol_wave_runs_at_night_with_fireflies() {
        let (cols, rows) = (80, 24);
        let mut run = Run::new(&PRESETS[1], TEST_DURATION, cols, rows);
        assert!(run.battle.night, "SymbolWaveBench should render at night");
        assert!(
            run.battle.benchmark_fountain_glow,
            "SymbolWaveBench should light the fountain"
        );

        let mut fb = Screen::new(cols, rows);
        let mut scene = Screen::new_scaled(cols, rows, 2);
        let mut sprites = crate::sprites::load_all();
        assert!(run.draw_at(
            Duration::from_millis(1_200),
            &mut fb,
            &mut scene,
            &mut sprites,
            60.0,
        ));

        let (x, y) = run.battle.fountain_position();
        let (col, row) = ((x / 2) as usize, (y / 4) as usize);
        let cell = &fb.tx[&(row, col)];
        assert_eq!(cell.ch, '▀');
        assert!(!cell.scene_bg);
        assert_eq!(cell.bg, fb.cur[(row * 2 + 1) * fb.pw + col]);
        // The upper corner of the old rectangular footprint still draws waves.
        assert_ne!(fb.tx[&(row - 4, col - 12)].ch, '▀');

        let is_firefly =
            |cell: &&crate::gfx::TextCell| cell.ch == FIREFLY_BRIGHT || cell.ch == FIREFLY_DIM;
        let visible = fb.tx.values().filter(is_firefly).count();
        assert!(
            visible >= FIREFLY_COUNT / 2,
            "only {visible} fireflies were visible"
        );
        // The HUD strip stays free of firefly glyphs so its text remains clear.
        assert!(
            fb.tx
                .iter()
                .filter(|((row, _), cell)| *row < 3
                    && (cell.ch == FIREFLY_BRIGHT || cell.ch == FIREFLY_DIM))
                .count()
                == 0
        );
    }

    #[test]
    fn runeweave_benchmark_keeps_the_courtyard_villagers_walking() {
        let (cols, rows) = (80, 24);
        let mut run = Run::new(&PRESETS[1], TEST_DURATION, cols, rows);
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
        let before: Vec<_> = run
            .battle
            .hub_villagers
            .people
            .iter()
            .map(|person| (person.x, person.y))
            .collect();
        assert!(!before.is_empty(), "the courtyard must have villagers");

        // Walk the benchmark clock forward in frame-sized steps. The villagers
        // start with a short pause, so a single extra frame is not enough.
        for step in 1..=30 {
            assert!(run.draw_at(
                Duration::from_millis(1_000 + step * 100),
                &mut fb,
                &mut scene,
                &mut sprites,
                60.0,
            ));
        }
        let moved = run
            .battle
            .hub_villagers
            .people
            .iter()
            .zip(&before)
            .filter(|(person, &(x, y))| person.x != x || person.y != y)
            .count();
        assert!(moved > 0, "villagers must walk during SymbolWaveBench");
    }

    #[test]
    fn firefly_halo_lights_the_scene_beneath_it() {
        let mut fb = Screen::new(80, 24);
        fb.cur.fill(0x000000);
        let flies = [Firefly {
            x: 10.0,
            y: 12.0,
            opacity: 1.0,
            color: FIREFLY_WARM,
        }];
        paint_firefly_glow(&mut fb, &flies);
        assert_ne!(fb.cur[(12 * 2) * fb.pw + 10], 0);
        assert_eq!(fb.cur[0], 0, "the glow must stay inside its reach");
    }

    #[test]
    fn fireflies_drift_and_pulse_over_time() {
        let first = firefly_swarm(1.0, 80, 24);
        let second = firefly_swarm(3.0, 80, 24);
        assert!(first
            .iter()
            .zip(second.iter())
            .any(|(a, b)| (a.x - b.x).abs() > 0.2 || (a.y - b.y).abs() > 0.2));
        assert!(first
            .iter()
            .zip(second.iter())
            .any(|(a, b)| (a.opacity - b.opacity).abs() > 0.05));
    }

    #[test]
    fn runeweave_draws_far_more_glyphs_than_the_battle_workload() {
        fn glyphs(preset: &'static Preset) -> usize {
            let (cols, rows) = (100, 30);
            let mut run = Run::new(preset, TEST_DURATION, cols, rows);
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
        let mut run = Run::new(&PRESETS[1], TEST_DURATION, 80, 24);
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
        assert!(!run.draw_at(TEST_DURATION, &mut fb, &mut scene, &mut sprites, 60.0));
    }
}
