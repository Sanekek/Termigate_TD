//! Spawning, building, selling, gore, and the frame tick.

use std::collections::HashSet;
use std::f32::consts::TAU;

use crate::data::*;
use crate::levels::LEVELS;
use crate::world::Rng;

use super::bonuses::CampaignBonuses;
use super::entities::*;
use super::fx::*;
use super::{
    Game, LevelResult, LevelState, Scene, WaveSpawn, BEAR_SLEEP_DURATION, BEAR_SLEEP_INTERVAL,
    COURTYARD_TOWER_LIMIT, DEATH_HORIZONTAL_SPREAD, DEFENDER_DEPLOY_SPEED, DEFENDER_HP,
    FIRST_CLEAR_REWARD, GORE_LIFETIME, HYDRA_REGEN_DELAY, HYDRA_REGEN_RATE, LICH_SUMMON_INTERVAL,
    MAX_ENEMIES,
};

const BEAR_ZZZ_COLOR: u32 = 0xb8e5ee;
const BEAR_ZZZ_OFFSETS: [(f32, f32, f32); 3] =
    [(-2.0, -12.0, 1.3), (4.0, -18.0, 1.15), (10.0, -24.0, 1.0)];
const MIN_GORE_DRIP_LIFE: f32 = 1.0;
const RESULT_BATTLE_SPEED: f32 = 0.1;

/// Most enemies condense out of the ground in a quarter second.
const QUIET_EMERGE_SECS: f32 = 0.24;
/// Boss-tier arrivals get enough time for the portal flare to read.
const RITUAL_EMERGE_SECS: f32 = 0.85;
const DRAKE_BREATH_PAUSE: f64 = 0.9;
const DRAKE_BREATH_HZ: f64 = 120.0;
const DRAKE_BREATH_BATCHES: i32 = 60;
const DRAKE_BREATH_PERIOD: f64 = DRAKE_BREATH_PAUSE + DRAKE_BREATH_BATCHES as f64 / DRAKE_BREATH_HZ;
const DRAKE_BREATH_COLORS: &[u32] = &[0xfde6a0, 0xffaf5b, 0xdc644a, 0x543b35];
const RIFT_ASH_COLS: &[u32] = &[0x322721, 0x4a303a, 0x67448d];
const RIFT_MOTE_COLS: &[u32] = &[0x67448d, 0xaf4c7d, 0xdfa7ef];
const RIFT_RITUAL_COLS: &[u32] = &[0x2d2430, 0x3c2b43, 0x67448d, 0xaf4c7d, 0xdfa7ef];

fn sleep_z(x: f32, y: f32, life: f32) -> FloatLabel {
    FloatLabel {
        x,
        y,
        text: "z".into(),
        color: BEAR_ZZZ_COLOR,
        life,
        maxlife: life,
    }
}

fn emit_drake_breath(enemy: &mut Enemy, dt: f32, rng: &mut Rng, particles: &mut Vec<Particle>) {
    let start = enemy.breath_elapsed;
    let end = start + f64::from(dt);
    enemy.breath_elapsed = if end >= DRAKE_BREATH_PERIOD {
        end % DRAKE_BREATH_PERIOD
    } else {
        end
    };

    // Emit scheduled batches in (start, end], including a batch at the start
    // of the burst. A frame that wraps the period ends in the next pause.
    let batches_at = |time: f64| {
        (((time - DRAKE_BREATH_PAUSE) * DRAKE_BREATH_HZ).floor() as i32 + 1)
            .clamp(0, DRAKE_BREATH_BATCHES)
    };
    let first = batches_at(start);
    let last = batches_at(end);
    if first == last {
        return;
    }

    let dir = if enemy.flip { -1.0 } else { 1.0 };
    // The outer pixel on row five of every flap frame is the mouth.
    let x = enemy.x.trunc() + dir * 11.5;
    let y = enemy.y.trunc() - enemy.lift.round() - 1.5;
    for batch in first..last {
        let age = (end - (DRAKE_BREATH_PAUSE + f64::from(batch) / DRAKE_BREATH_HZ)) as f32;
        for _ in 0..3 {
            let mut particle = Particle {
                x,
                y,
                vx: dir * (rng.next_f32() * 25.0 + 30.0),
                vy: rng.next_f32() * 22.0 - 6.0,
                life: 0.5,
                maxlife: 0.5,
                cols: DRAKE_BREATH_COLORS,
                grav: -10.0,
                size: 2,
                emis: true,
                vertical_bounds: None,
                ground_y: enemy.y.trunc() + 7.0,
                in_front_at_equal_depth: true,
            };
            if particle.advance(age.max(0.0)) {
                particles.push(particle);
            }
        }
    }
}

impl Game {
    pub(in crate::game) fn puff(
        &mut self,
        x: f32,
        y: f32,
        n: usize,
        cols: &'static [u32],
        speed: f32,
        life: f32,
        grav: f32,
        emis: bool,
        size: i32,
        up: f32,
    ) {
        let mut rng = Rng::new(
            (x as u64)
                .wrapping_mul(13)
                .wrapping_add(y as u64)
                .wrapping_mul(7)
                .wrapping_add(self.parts.len() as u64),
        );
        for _ in 0..n {
            let a = rng.next_f32() * TAU;
            let v = speed * (0.3 + rng.next_f32() * 0.7);
            let lf = life * (0.6 + rng.next_f32() * 0.6);
            self.parts.push(Particle {
                x,
                y,
                vx: a.cos() * v,
                vy: a.sin() * v - up,
                life: lf,
                maxlife: lf,
                cols,
                grav,
                size,
                emis,
                vertical_bounds: None,
                ground_y: y + 7.0,
                in_front_at_equal_depth: false,
            });
        }
    }

    pub(in crate::game) fn spawn_gore(
        &mut self,
        kind: Option<EnemyKind>,
        x: f32,
        y: f32,
        ground_y: f32,
        scale: f32,
    ) {
        let seed = x.to_bits() as u64
            ^ (y.to_bits() as u64).rotate_left(17)
            ^ (self.kills as u64).rotate_left(31);
        let mut rng = Rng::new(seed);
        let data = kind.map(EnemyKind::data);
        let amount = data.map_or(1.0, |d| d.gore_amount);
        let species_spread = data.map_or(1.0, |d| d.gore_spread);
        let spread = species_spread * scale;
        let count = |n: usize| ((n as f32 * amount).round() * scale).round() as usize;
        let blood_cols = match kind {
            Some(EnemyKind::Draugr) => BLOOD_NECROTIC_COLS,
            Some(EnemyKind::Banshee) => BLOOD_BANSHEE_COLS,
            Some(EnemyKind::Drake) => BLOOD_DRAKE_COLS,
            _ => BLOOD_BURST_COLS,
        };
        let large = matches!(kind, Some(EnemyKind::Drake | EnemyKind::Troll));
        let first_gore_particle = self.parts.len();
        self.puff(
            x,
            y,
            count(if large { 26 } else { 14 }),
            data.map_or(blood_cols, |d| &d.poof),
            34.0 * spread,
            0.7,
            20.0 * scale,
            kind.is_some_and(EnemyKind::emissive),
            if large { 2 } else { 1 },
            8.0 * spread,
        );
        self.puff(
            x,
            y,
            count(if large { 34 } else { 22 }),
            blood_cols,
            (if large { 58.0 } else { 42.0 }) * spread,
            0.9,
            88.0 * scale,
            false,
            if large { 2 } else { 1 },
            18.0 * spread,
        );
        self.puff(
            x,
            y,
            count(if large { 12 } else { 8 }),
            BLOOD_DEEP_COLS,
            28.0 * spread,
            1.1,
            100.0 * scale,
            false,
            1,
            7.0 * spread,
        );
        for particle in &mut self.parts[first_gore_particle..] {
            particle.ground_y = ground_y + 7.0;
            particle.vertical_bounds = Some((y - 8.0 * scale, y + 8.0 * scale));
            particle.vx *= DEATH_HORIZONTAL_SPREAD * species_spread;
        }

        let splat_count = count(if large { 28 } else { 18 });
        let blood_colors = blood_palette(kind);
        for _ in 0..splat_count {
            let angle = rng.next_f32() * TAU;
            let distance = (2.0 + rng.next_f32() * if large { 24.0 } else { 16.0 }) * spread;
            let color = blood_colors[rng.next_range(0, blood_colors.len() as i32) as usize];
            self.blood_splats.push(BloodSplat {
                x: (x + angle.cos() * distance * DEATH_HORIZONTAL_SPREAD).round() as i32,
                y: (ground_y + angle.sin() * distance * 0.4).round() as i32,
                size: rng.next_range(1, if large { 4 } else { 3 }),
                color,
                age: 0.0,
                max_age: GORE_LIFETIME,
            });
        }

        let organ_kinds = [
            OrganKind::Heart,
            OrganKind::Eyeball,
            OrganKind::RibBone,
            OrganKind::Intestines,
            OrganKind::MeatChunk,
            OrganKind::VisceraBlob,
            OrganKind::SpineShard,
        ];
        let organ_count = count(if large { 7 } else { 5 });
        for _ in 0..organ_count {
            let angle = rng.next_f32() * TAU;
            let speed = (26.0 + rng.next_f32() * if large { 44.0 } else { 32.0 }) * spread;
            let life = GORE_LIFETIME;
            self.organs.push(Organ {
                kind: organ_kinds[rng.next_range(0, organ_kinds.len() as i32) as usize],
                enemy_kind: kind,
                spread_scale: scale,
                x,
                y,
                vx: angle.cos() * speed * DEATH_HORIZONTAL_SPREAD,
                vy: (-24.0 - rng.next_f32() * 42.0) * spread,
                grav: 100.0 * scale,
                ground_y,
                bounces_left: 1 + (rng.next_u32() % 2) as u8,
                landed: false,
                drip_timer: 0.35 + rng.next_f32() * 0.35,
                life,
                maxlife: life,
                flip_x: rng.next_u32() & 1 != 0,
            });
        }

        if self.blood_splats.len() > 512 {
            let drain_to = self.blood_splats.len() - 512;
            self.blood_splats.drain(0..drain_to);
        }
    }

    pub(in crate::game) fn update_gore(&mut self, dt: f32) {
        self.blood_splats.retain_mut(|splat| {
            splat.age += dt;
            splat.age + 0.001 < splat.max_age
        });

        let mut drips = Vec::new();
        self.organs.retain_mut(|organ| {
            organ.life -= dt;
            if organ.life <= 0.001 {
                return false;
            }

            if !organ.landed {
                organ.vy += organ.grav * dt;
                organ.x += organ.vx * dt;
                organ.y += organ.vy * dt;
                organ.y = organ.y.max(organ.ground_y - 10.0 * organ.spread_scale);
                if organ.y >= organ.ground_y {
                    organ.y = organ.ground_y;
                    if organ.bounces_left > 0 && organ.vy > 16.0 * organ.spread_scale {
                        organ.vy = -organ.vy * 0.32;
                        organ.vx *= 0.58;
                        organ.bounces_left -= 1;
                    } else {
                        organ.landed = true;
                        organ.vx = 0.0;
                        organ.vy = 0.0;
                    }
                }
            } else if organ.life > MIN_GORE_DRIP_LIFE {
                organ.drip_timer -= dt;
                if organ.drip_timer <= 0.0 {
                    let colors = match organ.enemy_kind {
                        Some(EnemyKind::Draugr) => BLOOD_NECROTIC_COLS,
                        Some(EnemyKind::Banshee) => BLOOD_BANSHEE_COLS,
                        Some(EnemyKind::Drake) => BLOOD_DRAKE_COLS,
                        _ => BLOOD_CLOT_COLS,
                    };
                    let seed = organ.x.to_bits() as u64
                        ^ (organ.y.to_bits() as u64).rotate_left(13)
                        ^ organ.life.to_bits() as u64;
                    let mut rng = Rng::new(seed);
                    drips.push(BloodSplat {
                        x: (organ.x + rng.next_range(-2, 3) as f32 * organ.spread_scale).round()
                            as i32,
                        y: (organ.ground_y + rng.next_range(-1, 2) as f32 * organ.spread_scale)
                            .round() as i32,
                        size: rng.next_range(1, 3),
                        color: colors[rng.next_range(0, colors.len() as i32) as usize],
                        age: 0.0,
                        max_age: organ.life,
                    });
                    organ.drip_timer = 0.45 + rng.next_f32() * 0.4;
                }
            }
            true
        });
        self.blood_splats.extend(drips);
        if self.blood_splats.len() > 512 {
            let drain_to = self.blood_splats.len() - 512;
            self.blood_splats.drain(0..drain_to);
        }
    }

    pub(in crate::game) fn floater(&mut self, x: f32, y: f32, text: String, color: u32) {
        self.floats.push(FloatLabel {
            x,
            y,
            text,
            color,
            life: 0.9,
            maxlife: 0.9,
        });
    }

    // Game rules

    #[cfg(test)]
    pub fn spawn(&mut self, kind_opt: Option<EnemyKind>) {
        match kind_opt {
            Some(kind) => self.spawn_enemy(kind),
            None => self.start_next_wave(),
        }
    }

    #[cfg(test)]
    pub(in crate::game) fn spawn_enemy(&mut self, kind: EnemyKind) {
        // Debug/test summons appear fully formed; only the wave scheduler and
        // in-world summon abilities play the emergence animation.
        self.spawn_enemy_at_with_arrival(kind, 0, 1.0, 0.0, false);
    }

    /// Spawn one enemy on a predetermined route. `route` indexes
    /// `world.routes`, already resolved from the wave file's `spawn`/`path`.
    pub(in crate::game) fn spawn_enemy_on(&mut self, kind: EnemyKind, route: usize, hp_mul: f32) {
        self.spawn_enemy_at_with_arrival(kind, route, hp_mul, 0.0, true);
    }

    /// Spawn an enemy partway along a route, used by the Lich's summons.
    pub(in crate::game) fn spawn_enemy_at(
        &mut self,
        kind: EnemyKind,
        route: usize,
        hp_mul: f32,
        s: f32,
    ) {
        self.spawn_enemy_at_with_arrival(kind, route, hp_mul, s, true);
    }

    fn spawn_enemy_at_with_arrival(
        &mut self,
        kind: EnemyKind,
        route: usize,
        hp_mul: f32,
        s: f32,
        arrive: bool,
    ) {
        let mut rng = Rng::new(self.spawn_idx as u64 * 1234567 + self.wave as u64);
        // Rats and kikimoras pour out as a loose pack: they fan out across the road and
        // drift at slightly different speeds so the group breathes instead of
        // marching in a single-file line.
        let (path_lateral, speed_scale) = if matches!(kind, EnemyKind::Rat | EnemyKind::Kikimora) {
            (
                (rng.next_f32() * 2.0 - 1.0) * 6.0,
                0.84 + rng.next_f32() * 0.32,
            )
        } else {
            (rng.next_f32() * 3.0 - 1.0, 1.0)
        };
        self.spawn_idx += 1;

        let seed = self.t.to_bits() as u64
            ^ self.enemies.len() as u64
            ^ (self.spawn_idx as u64).rotate_left(23);
        let mut e = Enemy::with_hp_mul(kind, hp_mul, seed);
        let route = if route < self.world.routes.len() {
            route
        } else {
            self.world.first_route_for(1).unwrap_or(0)
        };
        let (px, py, _) = self.world.pos_at_offset_route(route, s, path_lateral);
        e.route = route;
        e.wave = self.wave;
        e.s = s;
        e.path_lateral = path_lateral;
        e.speed_scale = speed_scale;
        e.emerge = if arrive { 0.0 } else { 1.0 };
        e.x = px;
        e.y = py;
        self.enemies.push(e);
        if arrive {
            self.spawn_arrival_fx(kind, px, py, s);
        }
        if kind.is_boss() {
            self.say(&format!("BOSS: {}", kind.data().name));
        }
    }

    /// Keep ordinary wave spawns quiet and save the full portal ritual for
    /// bosses. Summons already on the road get a small arcane puff instead of
    /// reopening a rift beneath themselves.
    fn spawn_arrival_fx(&mut self, kind: EnemyKind, x: f32, y: f32, s: f32) {
        if s > 0.0 {
            self.puff(
                x,
                y + 2.0,
                4,
                RIFT_MOTE_COLS,
                10.0,
                0.35,
                -3.0,
                true,
                1,
                3.0,
            );
            return;
        }

        if kind.has_ritual_spawn() {
            self.puff(
                x,
                y + 2.0,
                18,
                RIFT_RITUAL_COLS,
                30.0,
                0.9,
                8.0,
                false,
                2,
                12.0,
            );
            self.puff(x, y, 10, RIFT_MOTE_COLS, 36.0, 0.8, -18.0, true, 1, 10.0);
            self.fx.push(Fx::Ring {
                x,
                y,
                r0: 2.0,
                r1: 18.0,
                ry_scale: 1.0,
                cols: vec![0xdfa7ef, 0xaf4c7d, 0x3c2b43],
                life: 0.7,
                age: 0.0,
            });
        } else {
            self.puff(
                x,
                y + 3.0,
                5,
                RIFT_ASH_COLS,
                12.0,
                0.35,
                38.0,
                false,
                1,
                4.0,
            );
            self.puff(x, y + 1.0, 2, RIFT_MOTE_COLS, 8.0, 0.3, -3.0, true, 1, 2.0);
        }
    }

    // Wave schedule

    fn wave_skip_reward(&self) -> i32 {
        let base = self.wave_timer.ceil().max(0.0);
        (base * (1.0 + self.campaign_bonuses.kingdom.wave_skip_gold_pct)).round() as i32
    }

    /// Summon the next wave. During the countdown after a wave has finished
    /// spawning, this skips the wait and pays gold for the spare seconds.
    pub fn start_next_wave(&mut self) {
        if self.level_state != LevelState::Playing {
            return;
        }
        if self.endless.is_some() && self.first_wave_ready {
            return;
        }
        if self.wave_active {
            self.say("Wave already in progress");
            return;
        }
        if self.wave_spawned_all {
            if self.wave as usize >= self.waves.waves.len() {
                self.say("Final wave - clear the field to win");
                return;
            }
            let reward = self.wave_skip_reward();
            if reward > 0 {
                self.gold += reward;
                self.say(&format!("Wave skipped!  +{} gold", reward));
            }
            let skipped = if self.waves.intermission > 0.0 {
                (self.wave_timer / self.waves.intermission).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.launch_next_wave(skipped);
            return;
        }

        // First wave (or a fresh level): summon it immediately, no reward.
        // This is also the Prepare phase's Ready action.
        self.first_wave_ready = true;
        self.launch_wave(0.0);
    }

    pub(super) fn upcoming_wave(&self) -> Option<(i32, &crate::waves::Wave)> {
        if !self.has_live_run() || self.wave_active {
            return None;
        }
        let number = self.wave + i32::from(self.wave_spawned_all);
        let wave = match &self.endless {
            Some(run) => run.upcoming.as_ref(),
            None => self.waves.waves.get((number - 1) as usize),
        }?;
        Some((number, wave))
    }

    fn launch_wave(&mut self, skipped: f32) {
        let wave_index = if let Some(run) = &mut self.endless {
            self.waves.waves = vec![run.upcoming.take().expect("prepared Endless wave")];
            0
        } else {
            (self.wave - 1) as usize
        };
        if self.waves.waves.get(wave_index).is_none() {
            return;
        }

        // Field Medics patch up the garrison at the start of each wave.
        for defender in &mut self.defenders {
            let Some(tower) = self.world.towers.get(&defender.barracks) else {
                continue;
            };
            let fraction = tower.campaign.field_medic_pct;
            if fraction > 0.0 && defender.hp < defender.max_hp {
                defender.hp = (defender.hp + defender.max_hp * fraction).min(defender.max_hp);
            }
        }

        let wave = &self.waves.waves[wave_index];

        let first_entrance = self.entrance_debris.len();
        for &(id, tile) in &self.world.spawn_points {
            if let Some(boss) = wave.entrance_boss(id) {
                self.entrance_debris.push(super::entrance::Breakup::new(
                    tile,
                    self.t,
                    self.entrance_assembly_start,
                    boss,
                    skipped,
                ));
            }
        }

        let mut queue: Vec<WaveSpawn> = Vec::new();
        for group in &wave.groups {
            let route = self
                .world
                .route_index(group.spawn, group.path)
                .or_else(|| self.world.first_route_for(group.spawn))
                .unwrap_or(0);
            for i in 0..group.count {
                queue.push(WaveSpawn {
                    at: group.delay + group.interval * i as f32,
                    kind: group.kind,
                    route,
                    hp_mul: group.hp_mul,
                });
            }
        }
        queue.sort_by(|a, b| a.at.total_cmp(&b.at));

        self.wave_queue = queue;
        self.wave_queue_idx = 0;
        self.wave_elapsed = 0.0;
        self.wave_timer = 0.0;
        self.wave_active = true;
        self.wave_spawned_all = false;
        self.say(&format!("Wave {}: {}", self.wave, wave.name));
        self.emit_skip_particles(first_entrance, skipped);
    }

    fn launch_next_wave(&mut self, skipped: f32) {
        if self.endless.is_none() && self.wave as usize >= self.waves.waves.len() {
            return;
        }
        self.wave += 1;
        self.launch_wave(skipped);
    }

    pub(in crate::game) fn update_waves(&mut self, dt: f32) {
        if self.level_state != LevelState::Playing {
            return;
        }

        if self.wave_active {
            self.wave_elapsed += dt;
            while let Some(&spawn) = self.wave_queue.get(self.wave_queue_idx) {
                let field_full = self.endless.is_none() && self.enemies.len() >= MAX_ENEMIES;
                if spawn.at > self.wave_elapsed || field_full {
                    break;
                }
                self.wave_queue_idx += 1;
                self.spawn_enemy_on(spawn.kind, spawn.route, spawn.hp_mul);
            }

            if self.wave_queue_idx < self.wave_queue.len() {
                return;
            }

            // The last enemy of this wave is out. Start the countdown to the
            // next wave instead of waiting for the player to clear the field.
            self.wave_active = false;
            self.wave_spawned_all = true;
            self.entrance_assembly_start = self.t;
            if let Some(run) = &mut self.endless {
                // A wave can finish spawning before an earlier wave is cleared.
                run.pending_waves.push(self.wave);
                run.upcoming = Some(run.generate(self.wave + 1, self.world.spawn_count()));
            }
            self.wave_timer =
                if self.endless.is_none() && self.wave as usize >= self.waves.waves.len() {
                    0.0
                } else {
                    self.waves.intermission
                };
            // The countdown starts on the next tick, so it always gets its
            // full intermission after the final spawn.
            return;
        }

        if self.wave_spawned_all {
            if self.endless.is_none() && self.wave as usize >= self.waves.waves.len() {
                if self.enemies.is_empty() {
                    self.complete_level();
                }
                return;
            }

            self.record_endless_wave_clears();

            self.wave_timer = (self.wave_timer - dt).max(0.0);
            if self.wave_timer <= 0.0 && (self.endless.is_some() || self.auto) {
                self.launch_next_wave(0.0);
            }
            return;
        }

        // Before the first wave the run sits in the Prepare phase. Time does
        // not advance and no wave can arrive until the player presses Ready
        // (`start_next_wave`), so a new run always has time to prepare.
        if !self.first_wave_ready {
            return;
        }
        if self.auto {
            self.wave_timer = (self.wave_timer - dt).max(0.0);
            if self.wave_timer <= 0.0 {
                self.launch_wave(0.0);
            }
        }
    }

    fn record_endless_wave_clears(&mut self) {
        if self.level_state != LevelState::Playing {
            return;
        }
        let Some(run) = &mut self.endless else {
            return;
        };
        let pending = run.pending_waves.len();
        run.pending_waves.retain(|&wave| {
            self.enemies
                .iter()
                .any(|enemy| enemy.alive && enemy.wave == wave)
        });
        run.cleared += (pending - run.pending_waves.len()) as i32;
    }

    fn complete_level(&mut self) {
        self.wave_active = false;
        self.wave_spawned_all = false;
        self.wave_queue.clear();
        self.level_state = LevelState::Victory;
        let first_clear = self.campaign.clear_level(self.level_index, LEVELS.len());
        let reward = if first_clear { FIRST_CLEAR_REWARD } else { 0 };
        self.campaign.currency = self.campaign.currency.saturating_add(reward);
        self.campaign
            .record_best_lives(self.level_index, self.lives);
        let unlocked = self
            .campaign
            .next_uncleared(LEVELS.len())
            .filter(|_| first_clear && self.level_index + 1 < LEVELS.len());
        let complete = self.campaign.campaign_complete(LEVELS.len());
        self.last_result = Some(LevelResult {
            level: self.level_index,
            first_clear,
            reward,
            unlocked,
            lives: self.lives,
            campaign_complete: complete,
        });
        if complete && first_clear {
            self.say("Victory! The kingdom is safe.");
        } else if first_clear && self.level_index + 1 < LEVELS.len() {
            self.say("Victory! The road onward is open.");
        } else {
            self.say("Victory! The kingdom is safe.");
        }
        self.save_progress();
    }

    pub fn wave_status_text(&self) -> String {
        if let Some(run) = &self.endless {
            return if self.level_state == LevelState::Defeat {
                self.endless_result_text().unwrap_or_default()
            } else if self.is_preparing() {
                "PREPARE - build your defense · E to start Endless".into()
            } else {
                let theme = self
                    .waves
                    .waves
                    .first()
                    .map_or("Endless", |wave| wave.name.as_str());
                if self.wave_spawned_all {
                    let seconds = self.wave_timer.ceil() as i32;
                    format!("{theme} · Next in {seconds}s · {} cleared", run.cleared)
                } else {
                    format!("Wave {} · {theme} · {} cleared", self.wave, run.cleared)
                }
            };
        }
        let wave_count = self.waves.waves.len();
        match self.level_state {
            LevelState::Victory => "Victory - choose Return to keep, Next briefing, or Replay".into(),
            LevelState::Defeat => "Defeat - click here or press r to try again".into(),
            LevelState::Playing if self.is_preparing() => format!(
                "PREPARE - build your defense. Click here or press e when ready (wave 1/{wave_count})"
            ),
            LevelState::Playing if self.wave_active => {
                let remaining = self.wave_queue.len().saturating_sub(self.wave_queue_idx);
                format!(
                    "Wave {}/{} - {} left to arrive, {} on the field",
                    self.wave,
                    wave_count,
                    remaining,
                    self.enemies.len()
                )
            }
            LevelState::Playing if self.wave_spawned_all => {
                if self.wave as usize >= wave_count {
                    return format!(
                        "Wave {}/{} - clear the field to win ({} left)",
                        self.wave,
                        wave_count,
                        self.enemies.len()
                    );
                }
                let reward = self.wave_skip_reward();
                if self.auto {
                    let seconds = self.wave_timer.ceil() as i32;
                    format!(
                        "Wave {}/{} - next wave in {}s - click here or press e to skip (+{} gold)",
                        self.wave,
                        wave_count,
                        seconds.max(0),
                        reward
                    )
                } else {
                    format!(
                        "Wave {}/{} - click here or press e to summon (+{} gold)",
                        self.wave,
                        wave_count,
                        reward
                    )
                }
            }
            LevelState::Playing => {
                let seconds = self.wave_timer.ceil() as i32;
                if self.auto {
                    format!(
                        "Wave {}/{} in {}s - click here or press e to summon early",
                        self.wave,
                        wave_count,
                        seconds.max(0)
                    )
                } else {
                    format!(
                        "Wave {}/{} ready - click here or press e to summon",
                        self.wave, wave_count
                    )
                }
            }
        }
    }

    pub(in crate::game) fn spawn_defender(&mut self, barracks: (i32, i32), slot: usize) -> bool {
        let Some((tx, ty)) = self.world.closest_path_tile(barracks) else {
            return false;
        };
        if self.defenders.iter().any(|defender| {
            defender.barracks != barracks
                && self.world.closest_path_tile(defender.barracks) == Some((tx, ty))
        }) {
            return false;
        }
        let target_x = (tx * TILE + TILE / 2) as f32;
        let target_y = (ty * TILE + TILE / 2) as f32;
        let bx = (barracks.0 * TILE + 8) as f32;
        let by = (barracks.1 * TILE + 12) as f32;
        let travel_time =
            ((target_x - bx).powi(2) + (target_y - by).powi(2)).sqrt() / DEFENDER_DEPLOY_SPEED;
        let initial_flip = target_x < bx;
        let hp = self
            .world
            .towers
            .get(&barracks)
            .map_or(DEFENDER_HP, |tower| tower.defender_hp());
        self.defenders.push(Defender {
            barracks,
            slot,
            x: bx,
            y: by,
            hp,
            max_hp: hp,
            cd: 0.0,
            anim: 0.0,
            flip: initial_flip,
            spawn_time: travel_time,
            attack_timer: 0.0,
            block_timer: 0.0,
            cheer_timer: 0.0,
            rest_timer: 0.0,
            was_engaged: false,
            last_target: None,
        });
        true
    }

    pub(in crate::game) fn barracks_spawn_tile_occupied(&self, spawn_tile: (i32, i32)) -> bool {
        self.world.towers.iter().any(|(&barracks, tower)| {
            tower.kind == TowerKind::Barracks
                && self.world.closest_path_tile(barracks) == Some(spawn_tile)
        })
    }

    /// Number of towers currently standing on Gate Ward courtyard tiles.
    fn courtyard_towers(&self) -> usize {
        self.world
            .towers
            .keys()
            .filter(|tile| self.world.courtyard.contains(tile))
            .count()
    }

    /// Can `kind` be built on `tile` right now? Normal terrain uses `blocked`;
    /// courtyard tiles are blocked ground that Gate Ward opens for two towers.
    pub(in crate::game) fn buildable(&self, tile: (i32, i32), kind: TowerKind) -> bool {
        let (x, y) = tile;
        if x < 0 || y < 0 || x >= self.world.tw || y >= self.world.th {
            return false;
        }
        if self.world.towers.contains_key(&tile) {
            return false;
        }
        if !self.world.blocked.contains(&tile) {
            return true;
        }
        if !self.world.courtyard.contains(&tile) || kind == TowerKind::Barracks {
            return false;
        }
        self.campaign_bonuses.kingdom.courtyard_tower_pct > 0.0
            && self.courtyard_towers() < COURTYARD_TOWER_LIMIT
    }

    pub(in crate::game) fn new_tower_for_tile(&self, kind: TowerKind, tile: (i32, i32)) -> Tower {
        let bonuses = CampaignBonuses::from_state(&self.campaign).for_tower(kind);
        let mut tower = Tower::with_campaign(kind, tile, bonuses);
        if self.world.courtyard.contains(&tile) {
            tower.courtyard_mult = 1.0 + self.campaign_bonuses.kingdom.courtyard_tower_pct;
        }
        tower
    }

    pub fn try_build(&mut self, tile: (i32, i32)) {
        if self.observing {
            self.say("Observation mode - choose another tower to build");
            return;
        }
        let (x, y) = tile;
        if x < 0 || y < 0 || x >= self.world.tw || y >= self.world.th {
            return;
        }
        let k = TORDER[self.sel];
        if self.world.towers.contains_key(&tile) {
            self.say("Can't build there");
            return;
        }
        if self.world.blocked.contains(&tile) {
            if !self.world.courtyard.contains(&tile) {
                self.say("Can't build there");
                return;
            }
            if k == TowerKind::Barracks {
                self.say("No Barracks behind the gate");
                return;
            }
            if self.campaign_bonuses.kingdom.courtyard_tower_pct <= 0.0 {
                self.say("Gate Ward required");
                return;
            }
            if self.courtyard_towers() >= COURTYARD_TOWER_LIMIT {
                self.say("Gate towers are full");
                return;
            }
        } else if !self.buildable(tile, k) {
            self.say("Can't build there");
            return;
        }
        let d = k.data();
        if k == TowerKind::Barracks {
            let Some(spawn_tile) = self.world.closest_path_tile(tile) else {
                self.say("No path tile for Barracks");
                return;
            };
            if self.barracks_spawn_tile_occupied(spawn_tile) {
                self.say("Spawn tile already occupied");
                return;
            }
        }
        if self.gold < d.cost {
            self.say("Not enough gold!");
            return;
        }
        self.gold -= d.cost;
        let tower = self.new_tower_for_tile(k, tile);
        self.world.towers.insert(tile, tower);
        if self.world.courtyard.contains(&tile) {
            self.villagers.refresh_sites(&self.world);
        }
        if k == TowerKind::Barracks && !self.spawn_defender(tile, 0) {
            if let Some(tower) = self.world.towers.get_mut(&tile) {
                tower.reinforce_cds[0] = tower.reinforce_time();
            }
        }
        let cx = x * TILE + 8;
        let cy = y * TILE + 12;
        self.puff(
            cx as f32,
            cy as f32,
            16,
            &[0xe2d5b7, 0xaa987c, 0x6e6352],
            24.0,
            0.6,
            0.0,
            false,
            2,
            6.0,
        );
        self.fx.push(Fx::Ring {
            x: cx as f32,
            y: cy as f32,
            r0: 4.0,
            r1: 22.0,
            ry_scale: 1.0,
            cols: vec![0xfff5de, 0xefc576],
            life: 0.45,
            age: 0.0,
        });
    }

    /// Refund a tower and remove it from the battlefield.
    pub fn sell(&mut self, tile: (i32, i32)) {
        if let Some(t) = self.world.towers.remove(&tile) {
            if self.world.courtyard.contains(&tile) {
                self.villagers.refresh_sites(&self.world);
            }
            if self.observed_tower == Some(tile) {
                self.observed_tower = None;
            }
            self.close_tower_menu();
            self.defenders.retain(|defender| defender.barracks != tile);
            let refund = t.sell_refund();
            self.gold += refund;
            self.puff(
                t.cx as f32,
                t.cy as f32 + 4.0,
                12,
                &[0xe2d5b7, 0xaa987c],
                20.0,
                0.5,
                0.0,
                false,
                2,
                0.0,
            );
            self.floater(
                t.cx as f32 - 6.0,
                t.cy as f32 - 8.0,
                format!("+{}", refund),
                0xe8bf63,
            );
        }
    }

    // Update

    fn update_ambient_motion(&mut self, dt: f32) {
        for c in &mut self.cloud {
            c.0 += 3.5 * dt * c.2;
            if c.0 > self.world.pw as f32 + 40.0 {
                c.0 = -40.0;
            }
        }

        self.fireflies.advance(dt);
    }

    pub fn update(&mut self, dt: f32) {
        if self.tutorial.is_some() || self.too_small {
            return;
        }
        if self.scene == Scene::Bestiary {
            if let Some(preview) = &mut self.asset_preview {
                preview.elapsed += dt;
                return;
            }
        }
        if self.scene == Scene::Hub {
            self.advance_hub_selection_fade(dt);
            self.update_ambient_motion(dt);
            self.t += dt;
            self.toast.1 = (self.toast.1 - dt).max(0.0);
            return;
        }
        self.update_range_fade(dt);
        let tower_gone = self
            .tower_menu
            .as_ref()
            .is_some_and(|menu| !self.world.towers.contains_key(&menu.tile));
        if tower_gone {
            self.tower_menu = None;
        }
        if self.menu.is_some() {
            return;
        }
        let dt = if self.level_state == LevelState::Playing {
            dt
        } else {
            dt * RESULT_BATTLE_SPEED
        };
        self.t += dt;
        self.entrance_debris.retain(|effect| effect.visible(self.t));
        if self.paused {
            return;
        }
        if self.scene == Scene::Battle {
            for death in self.villagers.advance(&self.world, dt) {
                self.spawn_gore(death.kind, death.x, death.feet_y - 4.0, death.feet_y, 0.5);
            }
        }
        let t = self.t;
        self.toast.1 -= dt;

        if self.level_state == LevelState::Playing {
            self.update_waves(dt);
            if self.level_state != LevelState::Playing {
                return;
            }
        }
        self.update_barracks(dt);

        // Enemies
        let held_enemies: HashSet<_> = self.defender_engagements().into_iter().flatten().collect();
        let mut rng = Rng::new((t.to_bits() as u64).wrapping_add(self.parts.len() as u64));
        self.pending_parts.clear();
        self.escaped_enemies.clear();
        let mut summons: Vec<(usize, f32)> = Vec::new();
        let mut bleed_kills: Vec<usize> = Vec::new();

        for (i, e) in self.enemies.iter_mut().enumerate() {
            if !e.alive {
                continue;
            }
            let d = e.kind.data();
            if e.emerge < 1.0 {
                let duration = if e.kind.has_ritual_spawn() {
                    RITUAL_EMERGE_SECS
                } else {
                    QUIET_EMERGE_SECS
                };
                e.emerge = (e.emerge + dt / duration).min(1.0);
            }
            if e.slow_timer > 0.0 {
                e.slow_timer = (e.slow_timer - dt).max(0.0);
                if e.slow_timer <= 0.0 {
                    e.slow_pct = 0.0;
                }
            }
            let slow_mult = if e.slow_timer > 0.0 {
                (1.0 - e.slow_pct).clamp(0.1, 1.0)
            } else {
                1.0
            };
            if e.bleed_timer > 0.0 {
                e.hp -= e.bleed_dps * dt;
                e.bleed_timer = (e.bleed_timer - dt).max(0.0);
                e.flash = e.flash.max(0.04);
                if e.hp <= 0.0 {
                    bleed_kills.push(i);
                }
            }
            if e.kind == EnemyKind::BrownBear {
                if e.sleeping {
                    e.sleep_timer -= dt;
                    if e.sleep_timer <= 0.0 {
                        e.sleeping = false;
                        e.sleep_timer = BEAR_SLEEP_INTERVAL;
                        e.zzz_timer = 0.0;
                    } else {
                        e.zzz_timer -= dt;
                        if e.zzz_timer <= 0.0 {
                            e.zzz_timer = 0.9;
                            let x = e.x + 4.0 + (e.sleep_timer * 2.5).sin() * 3.0;
                            let y = e.y - 16.0 - (e.sleep_timer * 1.7).cos() * 2.0;
                            self.floats.push(sleep_z(x, y, 1.2));
                        }
                    }
                } else {
                    e.sleep_timer -= dt;
                    if e.sleep_timer <= 0.0 {
                        e.sleeping = true;
                        e.sleep_timer = BEAR_SLEEP_DURATION;
                        e.zzz_timer = 0.9;
                        e.anim = 0.0;
                        for (dx, dy, life) in BEAR_ZZZ_OFFSETS {
                            self.floats.push(sleep_z(e.x + dx, e.y + dy, life));
                        }
                    }
                }
            }
            let is_held = held_enemies.contains(&i);
            let boss_fighting = is_held && e.kind.is_boss();
            if (!is_held || boss_fighting) && !e.sleeping {
                let boss_hold_mult = if boss_fighting { 0.5 } else { 1.0 };
                let speed = d.spd
                    * e.speed_multiplier()
                    * e.speed_scale
                    * slow_mult
                    * boss_hold_mult
                    * self.world.speed_scale_at_route(e.route, e.s);
                e.s += speed * dt;
                let (ex, ey, dx) = self.world.pos_at_offset_route(e.route, e.s, e.path_lateral);
                e.x = ex;
                e.y = ey;
                if dx != 0 {
                    e.flip = dx < 0;
                }
            }
            e.flash = (e.flash - dt).max(0.0);
            e.since_damage += dt;

            // Hydra: close its wounds when nothing has hit it for a while.
            if e.kind == EnemyKind::Hydra && e.since_damage > HYDRA_REGEN_DELAY && e.hp < e.maxhp {
                e.hp = (e.hp + e.maxhp * HYDRA_REGEN_RATE * dt).min(e.maxhp);
            }
            // Lich: raise rats from the road ahead of it.
            if e.kind == EnemyKind::Lich {
                e.ability_timer -= dt;
                if e.ability_timer <= 0.0 {
                    e.ability_timer = LICH_SUMMON_INTERVAL;
                    summons.push((e.route, e.s));
                }
            }

            if !e.sleeping {
                let walk_speed = d.spd * e.speed_multiplier() * e.speed_scale * slow_mult;
                if d.step > 0.0 {
                    e.anim += walk_speed * dt / d.step;
                } else {
                    e.anim += dt * if e.kind == EnemyKind::Drake { 4.5 } else { 8.0 };
                }
            }

            if d.fly > 0.0 {
                let freq = if e.kind == EnemyKind::Drake { 2.5 } else { 5.0 };
                e.lift = d.fly + 1.6 * (t * freq + e.phase).sin();
            }

            if e.kind == EnemyKind::Banshee && rng.next_f32() < dt * 5.0 {
                let mut particle = Particle {
                    x: e.x + rng.next_f32() * 8.0 - 4.0,
                    y: e.y - e.lift,
                    vx: 0.0,
                    vy: 10.0,
                    life: 0.7,
                    maxlife: 0.7,
                    cols: &[0xd2e9e8, 0x86d8dc, 0x397789],
                    grav: 0.0,
                    size: 1,
                    emis: true,
                    vertical_bounds: None,
                    ground_y: e.y + 7.0,
                    in_front_at_equal_depth: false,
                };
                if particle.advance(dt) {
                    self.pending_parts.push(particle);
                }
            }
            if e.kind == EnemyKind::Drake {
                emit_drake_breath(e, dt, &mut rng, &mut self.pending_parts);
            }
            if e.s >= self.world.route_total(e.route) - 1.0 && e.hp > 0.0 {
                self.escaped_enemies.push(i);
            }
        }

        for idx in bleed_kills {
            if self.enemies.get(idx).is_some_and(|enemy| enemy.alive) {
                self.kill_enemy(idx);
            }
        }

        for (route, s) in summons {
            for _ in 0..2 {
                if self.enemies.len() >= MAX_ENEMIES {
                    break;
                }
                self.spawn_enemy_at(EnemyKind::Rat, route, 0.8, (s - 6.0).max(0.0));
            }
        }

        for i in 0..self.escaped_enemies.len() {
            let idx = self.escaped_enemies[i];
            let (ex, ey, kind) = {
                let e = &mut self.enemies[idx];
                e.alive = false;
                (e.x, e.y, e.kind)
            };
            if self.level_state != LevelState::Playing {
                continue;
            }
            self.puff(
                ex,
                ey - 4.0,
                10,
                &[0xf99276, 0xdc644a],
                26.0,
                0.5,
                0.0,
                false,
                1,
                0.0,
            );
            let gate_damage = kind.data().gate_damage;
            self.villagers.breach(
                &self.world,
                kind,
                gate_damage.min(self.lives),
                gate_damage >= self.lives,
            );
            self.lives -= gate_damage;
            self.floater(ex - 3.0, ey - 14.0, format!("-{gate_damage}"), 0xf87559);
            if self.lives <= 0 {
                self.lives = 0;
                self.level_state = LevelState::Defeat;
                self.wave_active = false;
                self.wave_spawned_all = false;
                self.wave_queue.clear();
                self.say("Defeat! The gate has fallen.");
                self.finish_endless();
            } else {
                self.record_endless_wave_clears();
            }
        }
        self.enemies.retain(|e| e.alive);
        self.update_defender_combat(dt);

        // Towers
        let mut tower_keys = std::mem::take(&mut self.tower_keys);
        tower_keys.clear();
        tower_keys.extend(self.world.towers.keys().copied());
        for &key in &tower_keys {
            let tw = self.world.towers.get_mut(&key).unwrap();
            tw.cd -= dt;
            tw.recoil = (tw.recoil - dt).max(0.0);
            if tw.kind == TowerKind::Barracks {
                continue;
            }

            if tw.kind == TowerKind::Chapel && {
                let mut r2 = Rng::new((tw.cx as u64).wrapping_add(t.to_bits() as u64));
                r2.next_f32() < dt * 1.5
            } {
                self.parts.push(Particle {
                    x: tw.cx as f32 + {
                        let mut r = Rng::new(key.0 as u64);
                        r.next_f32() * 12.0 - 6.0
                    },
                    y: tw.cy as f32 + 4.0,
                    vx: 0.0,
                    vy: -7.0,
                    life: 1.4,
                    maxlife: 1.4,
                    cols: &[0xfff5de, 0xfde6a0, 0xefc576],
                    grav: 0.0,
                    size: 1,
                    emis: true,
                    vertical_bounds: None,
                    ground_y: tw.cy as f32 + 7.0,
                    in_front_at_equal_depth: false,
                });
            }

            if tw.cd > 0.0 {
                continue;
            }

            // Find the best target according to the tower's priority.
            if let Some(bi) = self.tower_target(key) {
                let tw2 = self.world.towers.get_mut(&key).unwrap();
                tw2.cd = tw2.fire_cd();
                tw2.recoil = 0.25;
                // fire
                self.fire_at(key, bi);
            }
        }

        self.tower_keys = tower_keys;

        // Projectiles
        self.update_projectiles(dt);

        // Gore
        self.update_gore(dt);

        self.record_endless_wave_clears();

        // Particles
        self.parts.retain_mut(|particle| particle.advance(dt));
        // Enemy emitters already advanced their new particles to the end of the frame.
        self.parts.append(&mut self.pending_parts);
        if self.parts.len() > 900 {
            let drain_to = self.parts.len() - 900;
            self.parts.drain(0..drain_to);
        }

        self.floats.retain_mut(|f| {
            f.life -= dt;
            f.y -= 14.0 * dt;
            f.life > 0.0
        });

        self.fx.retain_mut(|f| {
            *f.age_mut() += dt;
            *f.age_mut() < f.life()
        });

        // Torch embers
        let (cx, cy) = self.world.castle;
        let mut rng3 = Rng::new(t.to_bits() as u64 ^ 0xbeef);
        for ox in [3i32, 12] {
            if rng3.next_f32() < dt * 9.0 {
                self.parts.push(Particle {
                    x: cx as f32 * TILE as f32 + ox as f32,
                    y: cy as f32 * TILE as f32 + 3.0,
                    vx: rng3.next_f32() * 6.0 - 3.0,
                    vy: -(rng3.next_f32() * 8.0 + 8.0),
                    life: 0.8,
                    maxlife: 0.8,
                    cols: &[0xfcd487, 0xffaf5b, 0x744736],
                    grav: 0.0,
                    size: 1,
                    emis: true,
                    vertical_bounds: None,
                    ground_y: cy as f32 * TILE as f32 + 15.0,
                    in_front_at_equal_depth: false,
                });
            }
        }

        self.update_ambient_motion(dt);
    }
}
