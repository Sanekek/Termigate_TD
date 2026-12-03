//! Defender engagements, tower targeting, damage, and projectiles.

use std::collections::HashSet;
use std::f32::consts::TAU;

use crate::data::*;
use crate::world::Rng;

use super::bonuses::ExecuteThresholds;
use super::entities::*;
use super::fx::*;
use super::{
    in_tower_range, Game, BARRACKS_RECHARGE, BEAR_SLEEP_DAMAGE_MULT, CATAPULT_SPLASH_VISUAL_SCALE,
    DEATH_HORIZONTAL_SPREAD, DEFENDER_ATTACK_CD, DEFENDER_DAMAGE, DEFENDER_DEPLOY_SPEED,
    DEFENDER_RANGE, DEFENDER_REGEN_DELAY, DEFENDER_REGEN_RATE, SPLASH_HEIGHT_RATIO,
};

struct Candidate {
    index: usize,
    dist_sq: f32,
    progress: f32,
    hp: f32,
    /// Chapel flyer priority; always false for other towers.
    flying: bool,
}

impl Candidate {
    /// `Greater` means `self` is the better target under `mode`.
    fn compare(&self, other: &Self, mode: TargetMode) -> std::cmp::Ordering {
        self.flying
            .cmp(&other.flying)
            .then_with(|| match mode {
                // `progress` stores distance remaining to the gate, so a
                // smaller value means the enemy is further along its route.
                TargetMode::First => other.progress.total_cmp(&self.progress),
                TargetMode::Last => self.progress.total_cmp(&other.progress),
                TargetMode::Strongest => self.hp.total_cmp(&other.hp),
                TargetMode::Weakest => other.hp.total_cmp(&self.hp),
                TargetMode::Closest => other.dist_sq.total_cmp(&self.dist_sq),
            })
            // Deterministic tie-breaker: the lower enemy index wins.
            .then_with(|| other.index.cmp(&self.index))
    }
}

impl Game {
    pub(in crate::game) fn hit_enemy(&mut self, idx: usize, dmg: i32, armor_pen: f32) {
        let (kind, x, y, killed) = {
            let enemy = &mut self.enemies[idx];
            if !enemy.alive {
                return;
            }
            let armor = enemy.kind.data().armor;
            let effective_armor = (armor * (1.0 - armor_pen.clamp(0.0, 1.0))).clamp(0.0, 1.0);
            let mut damage = dmg as f32 * (1.0 - effective_armor);
            if enemy.sleeping && enemy.kind == EnemyKind::BrownBear {
                damage *= BEAR_SLEEP_DAMAGE_MULT;
            }
            enemy.hp -= damage;
            enemy.since_damage = 0.0;
            enemy.flash = 0.09;
            (enemy.kind, enemy.x, enemy.y, enemy.hp <= 0.0)
        };
        let first_hit_particle = self.parts.len();
        self.puff(x, y, 3, blood_palette(kind), 8.0, 0.25, 12.0, false, 1, 1.0);
        for particle in &mut self.parts[first_hit_particle..] {
            particle.ground_y = y + 7.0;
        }
        if killed {
            self.kill_enemy(idx);
        }
    }

    fn hit_with_arrow(
        &mut self,
        idx: usize,
        dmg: i32,
        armor_pen: f32,
        execute: ExecuteThresholds,
        bleed_dps: f32,
        bleed_secs: f32,
    ) {
        let enemy = &mut self.enemies[idx];
        let threshold = if enemy.kind.is_boss() {
            execute.boss
        } else {
            execute.normal
        };
        if threshold > 0.0 && enemy.hp < enemy.maxhp * threshold {
            enemy.hp = 0.0;
            self.kill_enemy(idx);
            return;
        }

        self.hit_enemy(idx, dmg, armor_pen);
        let enemy = &mut self.enemies[idx];
        if enemy.alive && bleed_dps > 0.0 {
            enemy.bleed_dps = enemy.bleed_dps.max(bleed_dps);
            enemy.bleed_timer = enemy.bleed_timer.max(bleed_secs);
        }
    }

    pub(in crate::game) fn kill_enemy(&mut self, idx: usize) {
        let e = &mut self.enemies[idx];
        e.alive = false;
        self.kills += 1;
        let bounty = ((e.kind.data().bounty as f32)
            * (1.0 + self.campaign_bonuses.kingdom.kill_gold_pct))
            .round() as i32;
        self.gold += bounty;
        let (ax, ay) = e.aim();
        let kind = e.kind;
        let ground_y = e.y + 2.0;
        if !self.discoveries.contains(&kind) {
            self.discoveries.push(kind);
            self.save_progress();
        }
        let data = kind.data();
        let poof: &'static [u32] = &data.poof;
        let n = if matches!(kind, EnemyKind::Drake | EnemyKind::Troll) {
            26
        } else {
            14
        };
        let gore_count = (n as f32 * data.gore_amount).round() as usize;
        let emis = kind.emissive();
        let sz = if matches!(kind, EnemyKind::Drake | EnemyKind::Troll) {
            2
        } else {
            1
        };
        let first_death_particle = self.parts.len();
        self.puff(
            ax,
            ay,
            gore_count,
            poof,
            34.0 * data.gore_spread,
            0.7,
            20.0,
            emis,
            sz,
            8.0 * data.gore_spread,
        );
        for particle in &mut self.parts[first_death_particle..] {
            particle.ground_y = ground_y + 7.0;
            particle.vertical_bounds = Some((ay - 8.0, ay + 8.0));
            particle.vx *= DEATH_HORIZONTAL_SPREAD * data.gore_spread;
        }
        self.spawn_gore(kind, ax, ay, ground_y);
        self.floater(ax - 5.0, ay - 16.0, format!("+{}", bounty), 0xe8bf63);
        if kind == EnemyKind::Drake {
            self.fx.push(Fx::Ring {
                x: ax,
                y: ay,
                r0: 3.0,
                r1: 30.0,
                ry_scale: 1.0,
                cols: vec![0xfff5de, 0xffaf5b, 0xdc644a],
                life: 0.6,
                age: 0.0,
            });
        }
    }

    pub(in crate::game) fn defender_engagements(&self) -> Vec<Option<usize>> {
        let mut engaged = HashSet::new();
        self.defenders
            .iter()
            .map(|defender| {
                if defender.spawn_time > 0.0 {
                    return None;
                }
                let target = self
                    .enemies
                    .iter()
                    .enumerate()
                    .filter(|(index, enemy)| {
                        enemy.alive && enemy.kind.data().fly == 0.0 && !engaged.contains(index)
                    })
                    .filter_map(|(index, enemy)| {
                        let distance_sq =
                            (enemy.x - defender.x).powi(2) + (enemy.y - defender.y).powi(2);
                        (distance_sq <= DEFENDER_RANGE.powi(2)).then(|| {
                            (
                                index,
                                distance_sq,
                                self.world.route_total(enemy.route) - enemy.s,
                            )
                        })
                    })
                    .min_by(|a, b| {
                        a.1.total_cmp(&b.1)
                            .then_with(|| a.2.total_cmp(&b.2))
                            .then_with(|| a.0.cmp(&b.0))
                    })
                    .map(|(index, _, _)| index);
                if let Some(index) = target {
                    engaged.insert(index);
                }
                target
            })
            .collect()
    }

    pub(in crate::game) fn update_barracks(&mut self, dt: f32) {
        let mut respawns = Vec::new();
        for (&key, tower) in &mut self.world.towers {
            if tower.kind != TowerKind::Barracks {
                continue;
            }
            let cooldowns = &mut tower.reinforce_cds[..tower.garrison_size];
            for cd in cooldowns.iter_mut() {
                *cd = (*cd - dt).max(0.0);
            }
            // Ready reserves wait inside while this barracks has a defender out.
            if self
                .defenders
                .iter()
                .any(|defender| defender.barracks == key)
            {
                continue;
            }
            if let Some(slot) = cooldowns.iter().position(|&cd| cd == 0.0) {
                respawns.push((key, slot));
            }
        }
        for (key, slot) in respawns {
            if !self.spawn_defender(key, slot) {
                // A blocked or missing spawn tile must not make the barracks
                // retry every frame. Recharge and try again later.
                if let Some(tower) = self.world.towers.get_mut(&key) {
                    tower.reinforce_cds[slot] = tower.reinforce_time();
                }
            }
        }
    }

    pub(in crate::game) fn update_defender_combat(&mut self, dt: f32) {
        if self.defenders.is_empty() {
            return;
        }
        // Chapel auras are a per-chapel pulse: a defender inside any chapel's
        // range recovers health, even while fighting.
        let chapels: Vec<(f32, f32, f32, f32)> = self
            .world
            .towers
            .values()
            .filter(|tower| tower.kind == TowerKind::Chapel && tower.campaign.aura_heal > 0.0)
            .map(|tower| {
                (
                    tower.cx as f32,
                    tower.cy as f32,
                    tower.range_px(),
                    tower.campaign.aura_heal,
                )
            })
            .collect();

        for defender in &mut self.defenders {
            let mut aura = 0.0f32;
            for &(cx, cy, range, heal) in &chapels {
                let dx = defender.x - cx;
                let dy = defender.y - cy;
                if dx * dx + dy * dy <= range * range {
                    aura = aura.max(heal);
                }
            }
            if aura > 0.0 && defender.hp < defender.max_hp {
                defender.hp = (defender.hp + aura * dt).min(defender.max_hp);
            }
        }

        for defender in &mut self.defenders {
            if defender.spawn_time > 0.0 {
                let Some((tx, ty)) = self.world.closest_path_tile(defender.barracks) else {
                    defender.spawn_time = 0.0;
                    continue;
                };
                let target_x = (tx * TILE + TILE / 2) as f32;
                let target_y = (ty * TILE + TILE / 2) as f32;
                let dx = target_x - defender.x;
                let dy = target_y - defender.y;
                let distance = (dx * dx + dy * dy).sqrt();
                let step = DEFENDER_DEPLOY_SPEED * dt;
                if distance <= step {
                    defender.x = target_x;
                    defender.y = target_y;
                    defender.spawn_time = 0.0;
                } else {
                    defender.x += dx / distance * step;
                    defender.y += dy / distance * step;
                    defender.spawn_time = (distance - step) / DEFENDER_DEPLOY_SPEED;
                    defender.flip = dx < 0.0;
                    defender.anim += dt * 8.0;
                }
            }
            defender.attack_timer = (defender.attack_timer - dt).max(0.0);
            defender.block_timer = (defender.block_timer - dt).max(0.0);
            defender.cheer_timer = (defender.cheer_timer - dt).max(0.0);
        }

        let engagements = self.defender_engagements();
        let mut fallen = Vec::new();
        for (defender_idx, target) in engagements.into_iter().enumerate() {
            let Some(enemy_idx) = target else {
                let defender = &mut self.defenders[defender_idx];
                defender.anim += dt;
                if defender.was_engaged {
                    defender.was_engaged = false;
                    defender.cheer_timer = 0.5;
                }
                if defender.spawn_time <= 0.0 {
                    let def_x = defender.x;
                    let def_y = defender.y;
                    let nearest_enemy = self
                        .enemies
                        .iter()
                        .filter(|e| e.alive && e.kind.data().fly == 0.0)
                        .map(|e| {
                            let dist_sq = (e.x - def_x).powi(2) + (e.y - def_y).powi(2);
                            (e, dist_sq)
                        })
                        .filter(|(_, dist_sq)| *dist_sq <= 64.0 * 64.0)
                        .min_by(|a, b| a.1.total_cmp(&b.1));

                    if let Some((near_e, _)) = nearest_enemy {
                        defender.cheer_timer = 0.0;
                        if (near_e.x - def_x).abs() >= 1.0 {
                            defender.flip = near_e.x < def_x;
                        } else {
                            defender.flip = !near_e.flip;
                        }
                    }

                    // Out of combat for a while, the guard tends their wounds.
                    defender.rest_timer += dt;
                    if defender.rest_timer >= DEFENDER_REGEN_DELAY && defender.hp < defender.max_hp
                    {
                        defender.hp = (defender.hp + DEFENDER_REGEN_RATE * dt).min(defender.max_hp);
                    }
                }
                continue;
            };

            self.defenders[defender_idx].rest_timer = 0.0;
            self.defenders[defender_idx].was_engaged = true;
            self.defenders[defender_idx].cheer_timer = 0.0;
            let ex = self.enemies[enemy_idx].x;
            let def_x = self.defenders[defender_idx].x;
            if (ex - def_x).abs() >= 1.0 {
                self.defenders[defender_idx].flip = ex < def_x;
            } else {
                self.defenders[defender_idx].flip = !self.enemies[enemy_idx].flip;
            }
            self.defenders[defender_idx].anim += dt * 5.0;
            self.defenders[defender_idx].cd -= dt;
            self.enemies[enemy_idx].attack_cd -= dt;

            if self.defenders[defender_idx].cd <= 0.0 {
                let (attack_cd, defender_damage) = self
                    .world
                    .towers
                    .get(&self.defenders[defender_idx].barracks)
                    .map_or((DEFENDER_ATTACK_CD, DEFENDER_DAMAGE), |tower| {
                        (tower.defender_attack_cd(), tower.defender_damage())
                    });
                self.defenders[defender_idx].cd = attack_cd;
                self.defenders[defender_idx].attack_timer = 0.18;
                let ex = self.enemies[enemy_idx].x;
                let ey = self.enemies[enemy_idx].y;
                let target_id = self.enemies[enemy_idx].id;
                let first_strike = self.defenders[defender_idx].last_target != Some(target_id);
                let damage = if first_strike {
                    let bonus = self.campaign_bonuses.kingdom.defender_first_strike_pct;
                    ((defender_damage as f32) * (1.0 + bonus)).round().max(1.0) as i32
                } else {
                    defender_damage
                };
                self.defenders[defender_idx].last_target = Some(target_id);
                self.hit_enemy(enemy_idx, damage, 0.0);
                self.puff(
                    ex,
                    ey - 2.0,
                    4,
                    &[0xfff5de, 0xd5c8ae, 0xe8bf63],
                    20.0,
                    0.2,
                    0.0,
                    false,
                    1,
                    0.0,
                );
                if !self.enemies[enemy_idx].alive {
                    self.defenders[defender_idx].cheer_timer = 0.6;
                    self.defenders[defender_idx].was_engaged = false;
                }
            }

            if self.enemies[enemy_idx].alive
                && !self.enemies[enemy_idx].sleeping
                && self.enemies[enemy_idx].attack_cd <= 0.0
            {
                let enemy_data = self.enemies[enemy_idx].kind.data();
                let defender = &self.defenders[defender_idx];
                let barracks_armor = self
                    .world
                    .towers
                    .get(&defender.barracks)
                    .map_or(0.0, |tower| tower.campaign.defender_armor);
                let aura_armor = self
                    .world
                    .towers
                    .values()
                    .filter(|tower| {
                        tower.kind == TowerKind::Chapel && tower.campaign.aura_armor > 0.0
                    })
                    .filter(|tower| {
                        (defender.x - tower.cx as f32).powi(2)
                            + (defender.y - tower.cy as f32).powi(2)
                            <= tower.range_px().powi(2)
                    })
                    .map(|tower| tower.campaign.aura_armor)
                    .fold(0.0, f32::max);
                let armor = (barracks_armor + aura_armor).clamp(0.0, 0.75);
                let attack = enemy_data.attack as f32 * (1.0 - armor);
                self.enemies[enemy_idx].attack_cd = enemy_data.attack_cd;
                self.defenders[defender_idx].hp -= attack;
                self.defenders[defender_idx].block_timer = 0.16;
                let dx = self.defenders[defender_idx].x;
                let dy = self.defenders[defender_idx].y;
                self.puff(
                    dx,
                    dy - 1.0,
                    3,
                    &[0xbd8b57, 0x8c5b3b, 0xd5c8ae],
                    15.0,
                    0.2,
                    0.0,
                    false,
                    1,
                    0.0,
                );
                if self.defenders[defender_idx].hp <= 0.0 {
                    fallen.push(defender_idx);
                }
            }
        }

        for &idx in &fallen {
            let (barracks, slot, x, y) = {
                let defender = &self.defenders[idx];
                (defender.barracks, defender.slot, defender.x, defender.y)
            };
            let reinforce = self
                .world
                .towers
                .get(&barracks)
                .map_or(BARRACKS_RECHARGE, |tower| tower.reinforce_time());
            if let Some(tower) = self.world.towers.get_mut(&barracks) {
                tower.reinforce_cds[slot] = reinforce;
            }
            self.puff(
                x,
                y - 3.0,
                12,
                &[0xfff5de, 0xbd8b57, 0xa09884, 0x73746c],
                28.0,
                0.55,
                0.0,
                false,
                1,
                0.0,
            );
        }
        self.defenders.retain(|defender| defender.hp > 0.0);
    }

    /// The enemy a tower would currently fire at, if any. Shared by combat and
    /// the observation overlay so both agree on the target.
    pub(in crate::game) fn tower_target(&self, key: (i32, i32)) -> Option<usize> {
        let tw = self.world.towers.get(&key)?;
        let range = tw.range_px();
        if tw.kind == TowerKind::Barracks || range <= 0.0 {
            return None;
        }
        let tcx = tw.cx as f32;
        let tcy = tw.cy as f32;
        let can_air = tw.kind.data().air;
        let mode = tw.target_mode;
        let chapel = tw.kind == TowerKind::Chapel;

        self.enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.alive && (can_air || e.kind.data().fly == 0.0))
            .filter_map(|(index, e)| {
                let (ex, ey) = e.aim();
                let dx = ex - tcx;
                let dy = ey - tcy;
                in_tower_range(dx, dy, range).then_some(Candidate {
                    index,
                    dist_sq: dx * dx + dy * dy,
                    progress: self.world.route_total(e.route) - e.s,
                    hp: e.hp,
                    flying: chapel && e.kind.data().fly > 0.0,
                })
            })
            .max_by(|a, b| a.compare(b, mode))
            .map(|candidate| candidate.index)
    }

    pub(in crate::game) fn fire_at(&mut self, tower_key: (i32, i32), enemy_idx: usize) {
        let tw = &self.world.towers[&tower_key];
        let d = tw.kind.data();
        let dmg = tw.damage();
        let armor_pen = tw.armor_pen();
        let execute = tw.campaign.execute;
        let pierce = tw.campaign.pierce;
        let pierce_damage_pct = tw.campaign.pierce_damage_pct;
        let bleed_dps = tw.campaign.bleed_dps;
        let bleed_secs = tw.campaign.bleed_secs;
        let splash_radius = tw.splash_radius();
        let splash_air_pct = tw.campaign.splash_air_pct;
        let inner_splash_damage_pct = tw.campaign.inner_splash_damage_pct;
        let e = &self.enemies[enemy_idx];
        let (ex, ey) = e.aim();
        let sx = tw.cx as f32;
        let sy = (tw.ty * TILE - 1) as f32;

        match d.kind {
            ProjectileKind::Arrow => {
                self.projs.push(Projectile::Arrow {
                    x: sx,
                    y: sy + 2.0,
                    dx: 1.0,
                    dy: 0.0,
                    tgt_id: self.enemies[enemy_idx].id,
                    dmg,
                    armor_pen,
                    tx: ex,
                    ty: ey,
                    execute,
                    pierce,
                    pierce_damage_pct,
                    bleed_dps,
                    bleed_secs,
                });
            }
            ProjectileKind::Boulder => {
                let dist = ((e.x - sx).powi(2) + (e.y - sy).powi(2)).sqrt();
                let fl = (dist / 70.0).max(0.5);
                let speed = e.kind.data().spd
                    * e.speed_multiplier()
                    * e.speed_scale
                    * self.world.speed_scale_at_route(e.route, e.s);
                let (px, py, _) = self
                    .world
                    .pos_at_offset_route(e.route, e.s + speed * fl, 0.0);
                self.projs.push(Projectile::Boulder {
                    x0: sx,
                    y0: sy + 4.0,
                    x1: px,
                    y1: py,
                    x: sx,
                    y: sy + 4.0,
                    h: 0.0,
                    t: 0.0,
                    cap_t: fl,
                    dmg,
                    armor_pen,
                    splash_radius,
                    splash_air_pct,
                    inner_splash_damage_pct,
                });
                // launch puff
                let mut rng = Rng::new(sx as u64);
                for _ in 0..6 {
                    let a = rng.next_f32() * TAU;
                    let v = 14.0 * (0.3 + rng.next_f32() * 0.7);
                    self.parts.push(Particle {
                        x: sx,
                        y: sy + 2.0,
                        vx: a.cos() * v,
                        vy: a.sin() * v,
                        life: 0.4,
                        maxlife: 0.4,
                        cols: &[0xe2d5b7, 0xaa987c],
                        grav: 0.0,
                        size: 1,
                        emis: false,
                        vertical_bounds: None,
                        ground_y: sy + 7.0,
                        in_front_at_equal_depth: false,
                    });
                }
            }
            ProjectileKind::Holy => {
                let target_armor = e.kind.data().armor;
                let is_boss = e.kind.is_boss();
                let flying = e.kind.data().fly > 0.0;
                let mut holy_dmg = if flying {
                    (dmg as f32 * 1.33).round()
                } else {
                    dmg as f32
                };
                // Judgement: bonus damage scales with the target's armour.
                holy_dmg *= 1.0 + tw.campaign.armor_damage_pct * target_armor;
                let dmg = holy_dmg.round().max(1.0) as i32;
                let slow_pct = if is_boss {
                    tw.campaign.slow_boss_pct
                } else {
                    tw.campaign.slow_pct
                };
                let slow_secs = tw.campaign.slow_secs;
                self.fx.push(Fx::Pillar {
                    x: ex,
                    y: ey,
                    cols: vec![0xf8c976, 0xfde8ad, 0xfff5de],
                    life: 0.4,
                    age: 0.0,
                });
                let mut rng = Rng::new(ex as u64);
                for _ in 0..10 {
                    let a = rng.next_f32() * TAU;
                    let v = 30.0 * (0.3 + rng.next_f32() * 0.7);
                    self.parts.push(Particle {
                        x: ex,
                        y: ey,
                        vx: a.cos() * v,
                        vy: a.sin() * v - 0.0,
                        life: 0.6,
                        maxlife: 0.6,
                        cols: &[0xfff5de, 0xfde6a0, 0xefc576],
                        grav: 12.0,
                        size: 1,
                        emis: true,
                        vertical_bounds: None,
                        ground_y: ey + 7.0,
                        in_front_at_equal_depth: false,
                    });
                }
                if slow_pct > 0.0 && slow_secs > 0.0 {
                    let enemy = &mut self.enemies[enemy_idx];
                    enemy.slow_pct = enemy.slow_pct.max(slow_pct);
                    enemy.slow_timer = enemy.slow_timer.max(slow_secs);
                }
                self.hit_enemy(enemy_idx, dmg, armor_pen);
            }
            ProjectileKind::Melee => {}
        }
    }

    pub(in crate::game) fn update_projectiles(&mut self, dt: f32) {
        // We use a "decision" approach: first read/mutate the projectile to get
        // the action needed, then drop the projectile borrow before calling
        // methods that mutate `self.enemies` / `self.parts`.

        enum ProjAction {
            Keep,
            Remove,
            HitArrow {
                idx: usize,
                dmg: i32,
                armor_pen: f32,
                tx: f32,
                ty: f32,
                execute: ExecuteThresholds,
                pierce: u8,
                pierce_damage_pct: f32,
                bleed_dps: f32,
                bleed_secs: f32,
            },
            BoulderSplash {
                lx: f32,
                ly: f32,
                dmg: i32,
                armor_pen: f32,
                splash_radius: f32,
                splash_air_pct: f32,
                inner_splash_damage_pct: f32,
            },
        }

        let mut i = 0;
        while i < self.projs.len() {
            let action = match &mut self.projs[i] {
                Projectile::Arrow {
                    x,
                    y,
                    dx,
                    dy,
                    tgt_id,
                    dmg,
                    armor_pen,
                    tx,
                    ty,
                    execute,
                    pierce,
                    pierce_damage_pct,
                    bleed_dps,
                    bleed_secs,
                } => {
                    // Look the target up by its stable id. Enemy indices shift
                    // whenever an earlier enemy dies, so storing an index would
                    // make arrows retarget or lose their intended victim.
                    let target = self.enemies.iter().position(|e| e.id == *tgt_id && e.alive);
                    if let Some(idx) = target {
                        let (ax, ay) = self.enemies[idx].aim();
                        *tx = ax;
                        *ty = ay;
                    }
                    let (tdx, tdy) = (*tx - *x, *ty - *y);
                    let dist = (tdx * tdx + tdy * tdy).sqrt();
                    let step = 175.0 * dt;
                    if dist <= step + 2.0 {
                        let d = *dmg;
                        let pen = *armor_pen;
                        let htx = *tx;
                        let hty = *ty;
                        let pierce = *pierce;
                        let pierce_damage_pct = *pierce_damage_pct;
                        let bleed_dps = *bleed_dps;
                        let bleed_secs = *bleed_secs;
                        if let Some(idx) = target {
                            ProjAction::HitArrow {
                                idx,
                                dmg: d,
                                armor_pen: pen,
                                tx: htx,
                                ty: hty,
                                execute: *execute,
                                pierce,
                                pierce_damage_pct,
                                bleed_dps,
                                bleed_secs,
                            }
                        } else {
                            ProjAction::Remove
                        }
                    } else {
                        *dx = tdx / dist;
                        *dy = tdy / dist;
                        *x += *dx * step;
                        *y += *dy * step;
                        ProjAction::Keep
                    }
                }
                Projectile::Boulder {
                    x0,
                    y0,
                    x1,
                    y1,
                    x,
                    y,
                    h,
                    t,
                    cap_t,
                    dmg,
                    armor_pen,
                    splash_radius,
                    splash_air_pct,
                    inner_splash_damage_pct,
                } => {
                    *t += dt;
                    let u = *t / *cap_t;
                    if u >= 1.0 {
                        let lx = *x1;
                        let ly = *y1;
                        let d = *dmg;
                        let pen = *armor_pen;
                        let radius = *splash_radius;
                        let air = *splash_air_pct;
                        ProjAction::BoulderSplash {
                            lx,
                            ly,
                            dmg: d,
                            armor_pen: pen,
                            splash_radius: radius,
                            splash_air_pct: air,
                            inner_splash_damage_pct: *inner_splash_damage_pct,
                        }
                    } else {
                        *x = *x0 + (*x1 - *x0) * u;
                        *y = *y0 + (*y1 - *y0) * u;
                        *h = 4.0 * 26.0 * u * (1.0 - u);
                        ProjAction::Keep
                    }
                }
            };
            match action {
                ProjAction::Keep => {
                    i += 1;
                }
                ProjAction::Remove => {
                    self.projs.swap_remove(i);
                }
                ProjAction::HitArrow {
                    idx,
                    dmg,
                    armor_pen,
                    tx,
                    ty,
                    execute,
                    pierce,
                    pierce_damage_pct,
                    bleed_dps,
                    bleed_secs,
                } => {
                    self.hit_with_arrow(idx, dmg, armor_pen, execute, bleed_dps, bleed_secs);
                    if pierce > 0 && pierce_damage_pct > 0.0 {
                        let pierce_dmg = (dmg as f32 * pierce_damage_pct).round().max(1.0) as i32;
                        let mut nearby: Vec<(usize, f32)> = self
                            .enemies
                            .iter()
                            .enumerate()
                            .filter(|(index, enemy)| {
                                *index != idx
                                    && enemy.alive
                                    && enemy.kind.data().fly == 0.0
                                    && (enemy.x - tx).powi(2) + (enemy.y - ty).powi(2)
                                        <= 34.0 * 34.0
                            })
                            .map(|(index, enemy)| {
                                (index, (enemy.x - tx).powi(2) + (enemy.y - ty).powi(2))
                            })
                            .collect();
                        nearby.sort_by(|a, b| a.1.total_cmp(&b.1));
                        for (index, _) in nearby.into_iter().take(pierce as usize) {
                            self.hit_with_arrow(
                                index, pierce_dmg, armor_pen, execute, bleed_dps, bleed_secs,
                            );
                        }
                    }
                    let mut rng = Rng::new(tx.to_bits() as u64);
                    for _ in 0..4 {
                        let a = rng.next_f32() * TAU;
                        let v = 18.0 * (0.3 + rng.next_f32() * 0.7);
                        self.parts.push(Particle {
                            x: tx,
                            y: ty,
                            vx: a.cos() * v,
                            vy: a.sin() * v,
                            life: 0.3,
                            maxlife: 0.3,
                            cols: &[0xfff5de, 0xd5c8ae],
                            grav: 40.0,
                            size: 1,
                            emis: false,
                            vertical_bounds: None,
                            ground_y: ty + 7.0,
                            in_front_at_equal_depth: false,
                        });
                    }
                    self.projs.swap_remove(i);
                }
                ProjAction::BoulderSplash {
                    lx,
                    ly,
                    dmg,
                    armor_pen,
                    splash_radius,
                    splash_air_pct,
                    inner_splash_damage_pct,
                } => {
                    // splash damage
                    let n_enemies = self.enemies.len();
                    for ei in 0..n_enemies {
                        if !self.enemies[ei].alive {
                            continue;
                        }
                        let flying = self.enemies[ei].kind.data().fly > 0.0;
                        if flying && splash_air_pct <= 0.0 {
                            continue;
                        }
                        let dist = super::splash_distance(
                            self.enemies[ei].x - lx,
                            self.enemies[ei].y - ly,
                        );
                        if dist <= splash_radius {
                            let mut damage =
                                dmg as f32 * (1.0 - 0.5 * dist / splash_radius.max(1.0));
                            if dist <= splash_radius / 3.0 {
                                damage *= 1.0 + inner_splash_damage_pct;
                            }
                            let mut dmg2 = damage as i32;
                            if flying {
                                dmg2 = (dmg2 as f32 * splash_air_pct).round() as i32;
                            }
                            self.hit_enemy(ei, dmg2, armor_pen);
                        }
                    }
                    // impact effects
                    let mut rng = Rng::new(lx.to_bits() as u64);
                    // The debris cloud uses the same vertical squash as the
                    // splash so it cannot spill past the elliptical rim.
                    let vsquash = SPLASH_HEIGHT_RATIO;
                    for _ in 0..18 {
                        let a = rng.next_f32() * TAU;
                        let v = 34.0 * (0.3 + rng.next_f32() * 0.7);
                        self.parts.push(Particle {
                            x: lx,
                            y: ly,
                            vx: a.cos() * v,
                            vy: (a.sin() * v - 10.0) * vsquash,
                            life: 0.7,
                            maxlife: 0.7,
                            cols: &[0xe2d5b7, 0xaa987c, 0x6e6352],
                            grav: 14.0 * vsquash,
                            size: 2,
                            emis: false,
                            vertical_bounds: None,
                            ground_y: ly + 7.0,
                            in_front_at_equal_depth: false,
                        });
                    }
                    for _ in 0..8 {
                        let a = rng.next_f32() * TAU;
                        let v = 40.0 * (0.3 + rng.next_f32() * 0.7);
                        self.parts.push(Particle {
                            x: lx,
                            y: ly,
                            vx: a.cos() * v,
                            vy: a.sin() * v * vsquash,
                            life: 0.5,
                            maxlife: 0.5,
                            cols: &[0xfff5de, 0xd5c8ae, 0x867962],
                            grav: 90.0 * vsquash,
                            size: 1,
                            emis: false,
                            vertical_bounds: None,
                            ground_y: ly + 7.0,
                            in_front_at_equal_depth: false,
                        });
                    }
                    self.fx.push(Fx::Ring {
                        x: lx,
                        y: ly,
                        r0: 2.0,
                        // A touch smaller than the damage radius so the drawn
                        // edge never appears to reach farther than a boulder
                        // actually hits.
                        r1: splash_radius * CATAPULT_SPLASH_VISUAL_SCALE,
                        // Match the squashed splash so the ring covers exactly
                        // the area that deals damage.
                        ry_scale: SPLASH_HEIGHT_RATIO,
                        cols: vec![0xe2d5b7, 0x9b8c75],
                        life: 0.4,
                        age: 0.0,
                    });
                    self.projs.swap_remove(i);
                }
            }
        }
    }
}
