//! Spawn warnings are assembled and broken along the same six seams.
use super::Game;
use crate::data::TILE;
use crate::gfx::{put_blended, Screen};
use std::f32::consts::TAU;

const SKULL: [&[u8; 7]; 6] = [
    b"  ooo  ", b" oooos ", b"o##o##s", b"os#o#ss", b" oo#os ", b"  o s  ",
];

// Each piece has a horizontal spread, a vertical offset to the ground,
// and a slightly different flight time. Coordinates are logical pixels.
const PIECES: [(f32, f32, f32); 6] = [
    (-8., 14., 0.37),
    (7., 14., 0.43),
    (-6., 9., 0.30),
    (9., 8., 0.34),
    (-4., 5., 0.27),
    (5., 6., 0.32),
];
const DURATION: f32 = 0.7;

fn assembly(age: f32) -> f32 {
    let t = (age / 0.4).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn pulse(time: f32) -> f32 {
    0.8 + 0.2 * (time * TAU / 2.).cos()
}

pub(super) struct Breakup {
    tile: (i32, i32),
    start: f32,
    assembled: f32,
    boss: bool,
    skipped: f32,
}

impl Breakup {
    pub(super) fn new(
        tile: (i32, i32),
        start: f32,
        assembly_start: f32,
        boss: bool,
        skipped: f32,
    ) -> Self {
        Self {
            tile,
            start,
            boss,
            skipped,
            assembled: assembly(start - assembly_start),
        }
    }

    pub(super) fn visible(&self, now: f32) -> bool {
        now - self.start < DURATION
    }
}

impl Game {
    pub(super) fn draw_upcoming_entrances(&self, scene: &mut Screen) {
        for effect in self.entrance_debris.iter().filter(|e| e.visible(self.t)) {
            let age = self.t - effect.start;
            let fade = ((DURATION - age) / 0.15).clamp(0., 1.);
            self.draw_skull_pieces(
                scene,
                effect.tile,
                effect.boss,
                pulse(effect.start) * fade,
                |spread, ground, flight| {
                    let t = (age / flight).min(1.);
                    let bounce = ((age - flight) / 0.14).clamp(0., 1.);
                    let remaining = 1. - effect.assembled;
                    let x = spread * (remaining + t * (1. + effect.skipped));
                    let y = ground * (remaining + effect.assembled * t)
                        - 28. * (1. + effect.skipped) * t * (1. - t)
                        - 10. * bounce * (1. - bounce);
                    (x, y)
                },
            );
        }
        let Some((_, wave)) = self.upcoming_wave() else {
            return;
        };
        let remaining = 1. - assembly(self.t - self.entrance_assembly_start);
        for &(id, tile) in &self.world.spawn_points {
            if let Some(boss) = wave.entrance_boss(id) {
                self.draw_skull_pieces(scene, tile, boss, pulse(self.t), |spread, ground, _| {
                    (spread * remaining, ground * remaining)
                });
            }
        }
    }

    pub(super) fn emit_skip_particles(&mut self, first_entrance: usize, skipped: f32) {
        if skipped <= 0.0 {
            return;
        }
        let count = 4 + (32.0 * skipped).round() as usize;
        for index in first_entrance..self.entrance_debris.len() {
            let effect = &self.entrance_debris[index];
            let colors: &'static [u32] = if effect.boss {
                &[0xfda58d, 0xe16d60, 0x944045]
            } else {
                &[0xf9e5c5, 0xe5bf99, 0xb1886d]
            };
            let (tx, ty) = effect.tile;
            self.puff(
                (tx * TILE + TILE / 2) as f32,
                (ty * TILE + TILE / 2) as f32,
                count,
                colors,
                22.0 + 30.0 * skipped,
                0.52,
                90.0,
                false,
                1,
                14.0,
            );
        }
    }

    fn draw_skull_pieces(
        &self,
        scene: &mut Screen,
        (tx, ty): (i32, i32),
        boss: bool,
        opacity: f32,
        offset: impl Fn(f32, f32, f32) -> (f32, f32),
    ) {
        let offsets = PIECES.map(|(spread, ground, flight)| offset(spread, ground, flight));
        let x = self.ox + tx * TILE + (TILE - SKULL[0].len() as i32 * 2) / 2;
        let y = self.oy + ty * TILE + (TILE - SKULL.len() as i32 * 2) / 2;
        for (row, pixels) in SKULL.iter().enumerate() {
            for (col, pixel) in pixels.iter().enumerate() {
                let color = match pixel {
                    b'o' if boss => 0xf37963,
                    b's' if boss => 0xb34d51,
                    b'#' if boss => 0x51252d,
                    b'o' => 0xf9e5c5,
                    b's' => 0xd1b48f,
                    b'#' => 0x3c2d3b,
                    _ => continue,
                };
                let (dx, dy) = offsets[(row / 2) * 2 + usize::from(col >= 4)];
                put_blended(
                    scene,
                    x + col as i32 * 2 + dx.round() as i32,
                    y + row as i32 * 2 + dy.round() as i32,
                    color,
                    opacity,
                    self.clip,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::EnemyKind;

    #[test]
    fn manual_skip_scales_breakup_and_boss_color_is_lane_specific() {
        let mut game = Game::new(80, 24);
        for fraction in [0.0, 0.25, 0.75, 1.0] {
            game.begin_run(2);
            game.start_next_wave();
            assert!(game.entrance_debris.iter().all(|e| e.skipped == 0.0));
            game.update_waves(60.0);
            let wave = &mut game.waves.waves[1];
            wave.groups.iter_mut().find(|g| g.spawn == 2).unwrap().kind = EnemyKind::Hydra;
            assert_eq!(wave.entrance_boss(1), Some(false));
            assert_eq!(wave.entrance_boss(2), Some(true));
            assert_eq!(wave.entrance_boss(3), None);
            game.wave_timer = game.waves.intermission * fraction;
            let before = game.parts.len();
            if fraction == 0.0 {
                game.auto = true;
                game.update_waves(0.0);
            } else {
                game.start_next_wave();
            }
            let per_lane = if fraction == 0.0 {
                0
            } else {
                4 + (32.0 * fraction).round() as usize
            };
            assert_eq!(game.parts.len() - before, per_lane * 2);
            for &(id, tile) in &game.world.spawn_points {
                let effect = game
                    .entrance_debris
                    .iter()
                    .rev()
                    .find(|e| e.tile == tile)
                    .unwrap();
                assert_eq!(effect.skipped, fraction);
                assert_eq!(effect.boss, id == 2);
            }
        }
    }
}
