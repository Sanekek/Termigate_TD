//! Scripted rendering workload. The player's game stays parked on the selection page.
use super::{Enemy, Game};
use crate::data::{EnemyKind, TowerKind, UI_FG, UI_GOLD, UI_PANEL};
use crate::gfx::Screen;
use crate::sprites::SpriteMap;
use crate::world::Rng;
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

pub(super) struct Preset {
    pub(super) name: &'static str,
    counts: [usize; 3],
}

pub(super) const PRESETS: [Preset; 4] = [
    Preset {
        name: "Light",
        counts: [6, 12, 24],
    },
    Preset {
        name: "Medium",
        counts: [32, 56, 88],
    },
    Preset {
        name: "Heavy",
        counts: [112, 176, 256],
    },
    Preset {
        name: "Extreme",
        counts: [320, 480, 720],
    },
];

pub(crate) struct Run {
    battle: Game,
    preset: &'static Preset,
    started: Instant,
    rng: Rng,
    next_tick: u32,
    spawn_ticks: Vec<u32>,
}

impl Run {
    pub(super) fn new(preset: &'static Preset, cols: usize, rows: usize) -> Self {
        // Game::new preloads the first campaign battlefield without touching storage.
        let mut battle = Game::new(cols, rows);
        for (tile, kind) in TOWERS {
            debug_assert!(battle.buildable(tile, kind));
            let tower = battle.new_tower_for_tile(kind, tile);
            battle.world.towers.insert(tile, tower);
        }
        Self {
            battle,
            preset,
            rng: Rng::new(SEED),
            started: Instant::now(),
            next_tick: 0,
            spawn_ticks: Vec::new(),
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
        let elapsed = self.started.elapsed();
        let Some(phase) = self.sample(elapsed) else {
            return false;
        };
        let battle = &mut self.battle;
        let lead = &battle.enemies[0];
        let (x, y, _) = battle.world.pos_at_offset_route(0, lead.s, 0.0);
        battle.camera = (x as i32 - fb.cols as i32, y as i32 - fb.rows as i32 * 2);
        battle.layout_camera(fb.cols, fb.rows);
        battle.draw_battle(scene, sprites);
        std::mem::swap(&mut fb.cur, &mut scene.cur);

        let secs = elapsed.as_secs();
        let filled = (elapsed.as_millis() * 16 / DURATION.as_millis()) as usize;
        fb.text(
            0,
            0,
            &format!("Benchmark: {} | Phase: {}", self.preset.name, PHASES[phase]),
            UI_GOLD,
            UI_PANEL,
        );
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
        true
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
        for preset in &PRESETS {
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
        let preset = &PRESETS[3];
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
}
