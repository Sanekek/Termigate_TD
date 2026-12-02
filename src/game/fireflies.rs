use std::f32::consts::TAU;

use crate::game::{Game, Scene};
use crate::gfx::{apply_light_with_opacity, put_blended, Clip, GlowMask, Screen};
use crate::world::Rng;

const COLUMNS: usize = 7;
const BATTLE_ROWS: usize = 2;
const HUB_ROWS: usize = 4;
const FADE_SECS: f32 = 2.0;
const PULSE_SECS: f32 = 3.0;
const PULSE_MIN_OPACITY: f32 = 0.50;
const FADE_OUT_START: f32 = FADE_SECS + 15.0;
const DARK_START: f32 = FADE_OUT_START + FADE_SECS;
const CYCLE_SECS: f32 = DARK_START + 5.0;
const CORE_COLOR: u32 = 0xddef9b;

pub(super) struct Fireflies {
    elapsed: f32,
    battle: Vec<Firefly>,
    hub: Vec<Firefly>,
}

struct Firefly {
    // Coordinates and travel amplitudes are fractions of the map dimensions.
    anchor: [f32; 2],
    amplitude: [f32; 2],
    angular_speed: [f32; 2],
    phase: [f32; 2],
    cycle_offset: f32,
}

impl Fireflies {
    pub(super) fn new() -> Self {
        Self {
            elapsed: 0.0,
            battle: Self::make_swarm(BATTLE_ROWS),
            hub: Self::make_swarm(HUB_ROWS),
        }
    }

    fn make_swarm(rows: usize) -> Vec<Firefly> {
        let mut rng = Rng::new(31338);
        let count = COLUMNS * rows;
        let mut slots: Vec<_> = (0..count).collect();
        rng.shuffle(&mut slots);
        slots
            .into_iter()
            .enumerate()
            .map(|(index, slot)| Firefly {
                anchor: [
                    ((index % COLUMNS) as f32 + 0.25 + 0.5 * rng.next_f32()) / COLUMNS as f32,
                    ((index / COLUMNS) as f32 + 0.25 + 0.5 * rng.next_f32()) / rows as f32,
                ],
                amplitude: [
                    (0.14 + 0.08 * rng.next_f32()) / COLUMNS as f32,
                    (0.08 + 0.09 * rng.next_f32()) / rows as f32,
                ],
                angular_speed: [0.28 + 0.22 * rng.next_f32(), 0.19 + 0.21 * rng.next_f32()],
                phase: [TAU * rng.next_f32(), TAU * rng.next_f32()],
                cycle_offset: (slot as f32 + rng.next_f32()) * CYCLE_SECS / count as f32,
            })
            .collect()
    }

    fn swarm_mut(&mut self, scene: Scene) -> &mut Vec<Firefly> {
        if scene == Scene::Hub {
            &mut self.hub
        } else {
            &mut self.battle
        }
    }

    pub(super) fn advance(&mut self, dt: f32) {
        self.elapsed += dt;
    }

    #[cfg(test)]
    pub(super) fn clear(&mut self) {
        self.battle.clear();
        self.hub.clear();
    }
}

impl Firefly {
    fn position(&self, elapsed: f32) -> [f32; 2] {
        std::array::from_fn(|axis| {
            self.anchor[axis]
                + self.amplitude[axis]
                    * (self.phase[axis] + self.angular_speed[axis] * elapsed).sin()
        })
    }

    fn opacity(&self, elapsed: f32) -> f32 {
        let cycle = (elapsed + self.cycle_offset).rem_euclid(CYCLE_SECS);
        if cycle < FADE_SECS {
            smooth_fade(cycle / FADE_SECS)
        } else if cycle < FADE_OUT_START {
            let phase = (cycle - FADE_SECS) * TAU / PULSE_SECS;
            let pulse = 0.5 + 0.5 * phase.cos();
            PULSE_MIN_OPACITY + (1.0 - PULSE_MIN_OPACITY) * pulse
        } else if cycle < DARK_START {
            smooth_fade((DARK_START - cycle) / FADE_SECS)
        } else {
            0.0
        }
    }
}

fn smooth_fade(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

impl Game {
    pub(super) fn draw_fireflies(&mut self, fb: &mut Screen, clip: Clip) {
        let mask = self
            .glow_cache
            .entry((4, 6))
            .or_insert_with(|| GlowMask::new(4, 6));
        let elapsed = self.fireflies.elapsed;
        let scale = fb.coord_scale;
        for fly in self.fireflies.swarm_mut(self.scene).iter() {
            let opacity = fly.opacity(elapsed);
            if opacity == 0.0 {
                continue;
            }
            let [u, v] = fly.position(elapsed);
            let x = self.ox + (u * self.world.pw as f32) as i32;
            let y = self.oy + (v * self.world.ph as f32) as i32;
            // Keep the halo and core centered on the same framebuffer sample.
            let x = x.div_euclid(scale) * scale;
            let y = y.div_euclid(scale) * scale;
            apply_light_with_opacity(fb, clip, x, y, mask, 4, opacity);
            put_blended(fb, x, y, CORE_COLOR, opacity, clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprites::load_all;

    fn test_fly() -> Firefly {
        Firefly {
            anchor: [0.5, 0.66],
            amplitude: [0.04, 0.02],
            angular_speed: [0.4, 0.3],
            phase: [0.0, 0.0],
            cycle_offset: 0.0,
        }
    }

    #[test]
    fn firefly_fades_pulses_and_keeps_flying_in_the_dark() {
        let fly = test_fly();
        for (elapsed, expected) in [
            (0.0, 0.0),
            (0.5, 0.15625),
            (1.0, 0.5),
            (1.5, 0.84375),
            (2.0, 1.0),
            (3.5, 0.50),
            (5.0, 1.0),
            (15.5, 0.50),
            (17.0, 1.0),
            (17.5, 0.84375),
            (18.0, 0.5),
            (18.5, 0.15625),
            (19.0, 0.0),
            (23.5, 0.0),
            (24.0, 0.0),
            (25.0, 0.5),
        ] {
            assert!((fly.opacity(elapsed) - expected).abs() < 1e-6, "{elapsed}s");
        }
        assert_ne!(fly.position(19.0), fly.position(24.0));
    }

    #[test]
    fn swarm_stays_scattered_with_staggered_visibility() {
        let fireflies = Fireflies::new();
        assert_eq!(fireflies.battle.len(), 14);
        assert_eq!(fireflies.hub.len(), 28);
        assert_swarm_distribution(&fireflies.battle, BATTLE_ROWS);
        assert_swarm_distribution(&fireflies.hub, HUB_ROWS);
    }

    fn assert_swarm_distribution(swarm: &[Firefly], rows: usize) {
        for tick in 0..480 {
            let elapsed = tick as f32 * 0.25;
            let mut visible = 0;
            for (index, fly) in swarm.iter().enumerate() {
                let [x, y] = fly.position(elapsed);
                assert!((0.0..1.0).contains(&x));
                assert!((0.0..1.0).contains(&y));
                assert_eq!((x * COLUMNS as f32) as usize, index % COLUMNS);
                assert_eq!((y * rows as f32) as usize, index / COLUMNS);
                if fly.opacity(elapsed) > 0.0 {
                    visible += 1;
                }
            }
            assert!((1..swarm.len()).contains(&visible));
        }
    }

    #[test]
    fn hub_renders_moving_fireflies_with_faded_cores_and_halos_only_at_night() {
        let mut game = Game::new(180, 60);
        game.open_kingdom();
        // Sample inside the walls, where the wilds shading is zero.
        let fly = Firefly {
            anchor: [0.5, 0.55],
            amplitude: [0.012, 0.008],
            ..test_fly()
        };
        assert_firefly_rendering(game, fly);
    }

    #[test]
    fn hub_renders_fireflies_in_the_wilds_across_the_map() {
        let (cols, rows) = (512, 163);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        game.night = true;
        let (left, top, right, bottom) = game.hub_geometry().bounds.unwrap();
        let mut frame = Screen::new_scaled(cols, rows, 2);
        let mut sprites = load_all();
        game.draw_battle(&mut frame, &mut sprites);
        let lit = frame.cur.clone();
        game.fireflies.clear();
        game.draw_battle(&mut frame, &mut sprites);

        let mut corners = [[false; 2]; 2];
        for (index, (&lit, &background)) in lit.iter().zip(&frame.cur).enumerate() {
            if lit == background {
                continue;
            }
            let x = (index % frame.pw) as i32 * frame.coord_scale - game.ox;
            let y = (index / frame.pw) as i32 * frame.coord_scale - game.oy;
            if (x < left || x >= right) && (y < top || y >= bottom) {
                corners[usize::from(y >= bottom)][usize::from(x >= right)] = true;
            }
        }
        assert_eq!(corners, [[true; 2]; 2]);
    }

    #[test]
    fn campaign_map_renders_the_same_firefly_cycle() {
        let mut game = Game::new(330, 86);
        game.begin_run(0);
        // Keep the sample behind the gate, where the wilds shading is zero.
        let fly = Firefly {
            anchor: [0.89, 0.88],
            amplitude: [0.02, 0.02],
            ..test_fly()
        };
        assert_firefly_rendering(game, fly);
    }

    fn assert_firefly_rendering(mut game: Game, fly: Firefly) {
        let mut frame = Screen::new_scaled(game.viewport_cols, game.viewport_rows, 2);
        let mut sprites = load_all();
        let scene = game.scene;
        *game.fireflies.swarm_mut(scene) = vec![fly];
        let mut peak_positions = Vec::new();

        for (elapsed, night, opacity) in [
            (1.0, true, 0.5),
            (2.0, true, 1.0),
            (17.0, true, 1.0),
            (18.0, true, 0.5),
            (19.0, true, 0.0),
            (23.0, true, 0.0),
            (26.0, false, 0.0),
        ] {
            game.update(elapsed - game.fireflies.elapsed);
            game.night = night;
            let swarm = std::mem::take(game.fireflies.swarm_mut(scene));
            game.draw_battle(&mut frame, &mut sprites);
            let background = frame.cur.clone();
            let [u, v] = swarm[0].position(elapsed);
            let x = game.ox + (u * game.world.pw as f32) as i32;
            let y = game.oy + (v * game.world.ph as f32) as i32;
            assert!(game.clip.contains(x + 2, y));
            let center = (y / 2) as usize * frame.pw + (x / 2) as usize;
            *game.fireflies.swarm_mut(scene) = swarm;
            game.draw_battle(&mut frame, &mut sprites);

            if opacity == 0.0 {
                assert_eq!(frame.cur, background, "{elapsed}s, night={night}");
                continue;
            }
            let green = |color: u32| (color >> 8) & 255;
            let halo = center + 1;
            let halo_gain = green(frame.cur[halo]) - green(background[halo]);
            if opacity == 1.0 {
                assert_eq!(frame.cur[center], CORE_COLOR);
                assert_eq!(halo_gain, 29);
                peak_positions.push(center);
            } else {
                assert!(green(frame.cur[center]) > green(background[center]));
                assert!(green(frame.cur[center]) < green(CORE_COLOR));
                assert_eq!(halo_gain, 14);
            }
        }
        assert_ne!(peak_positions[0], peak_positions[1]);
    }
}
