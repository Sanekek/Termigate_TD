//! Towers, barracks defenders, enemies, and projectiles.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::data::*;
use crate::world::Rng;

use super::bonuses::{ExecuteThresholds, TowerBonuses};
use super::{
    BARRACKS_BASE_GARRISON, BARRACKS_MAX_GARRISON, BARRACKS_RECHARGE, BEAR_SLEEP_INTERVAL,
    CATAPULT_SPLASH_RADIUS, DEFENDER_ATTACK_CD, DEFENDER_DAMAGE, DEFENDER_HP,
    ERYMANTHIAN_BOAR_ENRAGE_HP_FRACTION, ERYMANTHIAN_BOAR_ENRAGE_SPEED_MULT,
    MINOTAUR_ENRAGE_HP_FRACTION, MINOTAUR_ENRAGE_SPEED_MULT,
};

// Target priority

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetMode {
    First,
    Last,
    Strongest,
    Weakest,
    Closest,
}

impl TargetMode {
    pub const ALL: [TargetMode; 5] = [
        TargetMode::First,
        TargetMode::Last,
        TargetMode::Strongest,
        TargetMode::Weakest,
        TargetMode::Closest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::First => "First",
            Self::Last => "Last",
            Self::Strongest => "Strongest",
            Self::Weakest => "Weakest",
            Self::Closest => "Closest",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::First => 0,
            Self::Last => 1,
            Self::Strongest => 2,
            Self::Weakest => 3,
            Self::Closest => 4,
        }
    }

    pub fn default_for(kind: TowerKind) -> Self {
        // Firing towers preserve the original "furthest along the path"
        // behaviour. Barracks never exposes a target menu; its defenders keep
        // their nearest-enemy behaviour in combat.
        let _ = kind;
        Self::First
    }
}

// Tower

pub struct Tower {
    pub kind: TowerKind,
    pub tx: i32,
    pub ty: i32,
    pub cd: f32, // cooldown remaining
    pub recoil: f32,
    pub reinforce_cds: [f32; BARRACKS_MAX_GARRISON],
    pub cx: i32, // pixel centre x
    pub cy: i32, // pixel centre y
    /// 1 = base tower, 2 = level-two upgrade, 3 = level-three upgrade.
    pub level: u8,
    pub target_mode: TargetMode,
    /// Snapshot of the persistent hub upgrades for this tower type.
    pub campaign: TowerBonuses,
    /// Damage and range multiplier from standing on a courtyard tile with the
    /// Gate Ward upgrade. Normal towers use 1.0.
    pub courtyard_mult: f32,
    /// Total barracks slots, including the defender on the field and reserves.
    pub garrison_size: usize,
}

impl Tower {
    #[cfg(test)]
    pub fn new(kind: TowerKind, (tx, ty): (i32, i32)) -> Self {
        Self::with_campaign(kind, (tx, ty), TowerBonuses::default())
    }

    pub fn with_campaign(kind: TowerKind, (tx, ty): (i32, i32), campaign: TowerBonuses) -> Self {
        let mut rng = Rng::new(tx as u64 * 123 + ty as u64 * 456);
        let garrison_size =
            (BARRACKS_BASE_GARRISON + campaign.garrison_bonus as usize).min(BARRACKS_MAX_GARRISON);
        Tower {
            kind,
            tx,
            ty,
            cd: rng.next_f32(),
            recoil: 0.0,
            reinforce_cds: [0.0; BARRACKS_MAX_GARRISON],
            cx: tx * TILE + 8,
            cy: ty * TILE + 8,
            level: 1,
            target_mode: TargetMode::default_for(kind),
            campaign,
            courtyard_mult: 1.0,
            garrison_size,
        }
    }

    pub fn is_max_level(&self) -> bool {
        self.level >= MAX_TOWER_LEVEL
    }

    fn upgrade(&self) -> Option<&'static TowerUpgrade> {
        self.kind.upgrade_for_level(self.level)
    }

    pub fn range_px(&self) -> f32 {
        let base = self.kind.data().rng + self.upgrade().map_or(0.0, |u| u.range_bonus);
        base * (1.0 + self.campaign.range_pct) * self.courtyard_mult
    }

    pub fn damage(&self) -> i32 {
        let base = self.kind.data().dmg + self.upgrade().map_or(0, |u| u.damage_bonus);
        ((base as f32) * (1.0 + self.campaign.damage_pct) * self.courtyard_mult)
            .round()
            .max(1.0) as i32
    }

    pub fn armor_pen(&self) -> f32 {
        let base = self
            .upgrade()
            .and_then(|u| u.armor_pen)
            .unwrap_or(self.kind.data().armor_pen);
        (base + self.campaign.armor_pen).clamp(0.0, 1.0)
    }

    pub fn fire_rate(&self) -> Option<f32> {
        let base = self
            .upgrade()
            .and_then(|u| u.fire_rate)
            .or_else(|| self.kind.data().fire_rate())?;
        Some(base * (1.0 + self.campaign.fire_rate_pct))
    }

    /// Cooldown between shots for firing towers.
    pub fn fire_cd(&self) -> f32 {
        self.fire_rate()
            .map_or(self.kind.data().cd, |rate| 1.0 / rate)
    }

    pub fn defender_hp(&self) -> f32 {
        let base = DEFENDER_HP
            + self.upgrade().map_or(0.0, |u| u.defender_hp_bonus)
            + self.campaign.defender_hp_flat;
        base * (1.0 + self.campaign.defender_hp_pct)
    }

    pub fn defender_damage(&self) -> i32 {
        let base = DEFENDER_DAMAGE + self.upgrade().map_or(0, |u| u.damage_bonus);
        ((base as f32) * (1.0 + self.campaign.defender_damage_pct))
            .round()
            .max(1.0) as i32
    }

    pub fn reinforce_time(&self) -> f32 {
        self.upgrade()
            .and_then(|u| u.reinforce_time)
            .unwrap_or(BARRACKS_RECHARGE)
    }

    pub fn defender_attack_cd(&self) -> f32 {
        DEFENDER_ATTACK_CD
            / self.upgrade().map_or(1.0, |u| u.attack_speed_mult)
            / (1.0 + self.campaign.defender_attack_speed_pct)
    }

    /// Extra catapult splash radius as a fraction of the base radius.
    pub fn splash_pct(&self) -> f32 {
        self.upgrade().map_or(0.0, |upgrade| upgrade.splash_pct)
    }

    /// Radius of the area a catapult boulder damages on impact. Every
    /// catapult damage calculation and its visual splash preview use this, so
    /// the drawn area can never drift away from the real one.
    pub fn splash_radius(&self) -> f32 {
        if self.kind != TowerKind::Catapult {
            return 0.0;
        }
        CATAPULT_SPLASH_RADIUS * (1.0 + self.campaign.splash_pct + self.splash_pct())
    }

    /// Cost of the next upgrade, or 0 when already at max level.
    pub fn upgrade_cost(&self) -> i32 {
        if self.is_max_level() {
            0
        } else {
            self.upgrade_cost_at_level(self.level + 1)
        }
    }

    fn upgrade_cost_at_level(&self, level: u8) -> i32 {
        self.kind.upgrade_for_level(level).map_or(0, |upgrade| {
            // Round the discounted price to the nearest gold piece.
            (upgrade.cost * (100 - self.campaign.upgrade_discount_pct) + 50) / 100
        })
    }

    /// Every gold piece spent on this tower so far.
    pub fn total_invested(&self) -> i32 {
        self.kind.data().cost
            + (2..=self.level.min(MAX_TOWER_LEVEL))
                .map(|level| self.upgrade_cost_at_level(level))
                .sum::<i32>()
    }

    /// 50% of everything invested, rounded down.
    pub fn sell_refund(&self) -> i32 {
        self.total_invested() / 2
    }
}

pub struct Defender {
    pub barracks: (i32, i32),
    pub slot: usize,
    pub x: f32,
    pub y: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub cd: f32,
    pub anim: f32,
    pub flip: bool,
    pub spawn_time: f32,
    pub attack_timer: f32,
    pub block_timer: f32,
    pub cheer_timer: f32,
    pub rest_timer: f32,
    pub was_engaged: bool,
    /// Id of the last enemy this defender struck. A change means the next hit
    /// is an Opening Strike against a new foe.
    pub last_target: Option<u64>,
}

// Enemy

pub struct Enemy {
    pub id: u64,
    pub(super) wave: i32,
    pub kind: EnemyKind,
    pub hp: f32,
    pub maxhp: f32,
    pub s: f32, // distance along its route
    /// Index into `World.routes`. Fixed when the wave group launches.
    pub route: usize,
    pub(in crate::game) path_lateral: f32,
    pub(in crate::game) speed_scale: f32,
    pub x: f32,
    pub y: f32,
    pub flip: bool,
    pub anim: f32,
    pub flash: f32,
    /// Presentation-only materialization progress, 0.0 (just stepped out of
    /// the rift) to 1.0 (fully solid). It never gates movement or targeting.
    pub emerge: f32,
    pub alive: bool,
    pub phase: f32,
    pub(super) breath_elapsed: f64,
    pub lift: f32,
    pub attack_cd: f32,
    pub sleeping: bool,
    pub sleep_timer: f32,
    pub zzz_timer: f32,
    /// Seconds since this enemy last took damage (Hydra regeneration).
    pub since_damage: f32,
    /// Bleed damage per second and remaining duration.
    pub bleed_dps: f32,
    pub bleed_timer: f32,
    /// Chapel slow: movement multiplier while `slow_timer` is positive.
    pub slow_pct: f32,
    pub slow_timer: f32,
    /// Boss ability countdown (Lich summons).
    pub ability_timer: f32,
}

impl Enemy {
    #[cfg(test)]
    pub fn new(kind: EnemyKind, hp_mul: f32, seed: u64) -> Self {
        Self::with_hp_mul(kind, hp_mul, seed)
    }

    pub fn with_hp_mul(kind: EnemyKind, hp_mul: f32, seed: u64) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let mut rng = Rng::new(seed);
        let d = kind.data();
        let hp = d.hp * hp_mul;
        Enemy {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            wave: 0,
            kind,
            hp,
            maxhp: hp,
            s: 0.0,
            route: 0,
            path_lateral: 0.0,
            speed_scale: 1.0,
            x: 0.0,
            y: 0.0,
            flip: false,
            anim: rng.next_f32() * 2.0,
            flash: 0.0,
            emerge: 1.0,
            alive: true,
            phase: rng.next_f32() * TAU,
            breath_elapsed: 0.0,
            lift: d.fly,
            attack_cd: 0.0,
            sleeping: false,
            sleep_timer: if kind == EnemyKind::BrownBear {
                BEAR_SLEEP_INTERVAL
            } else {
                0.0
            },
            zzz_timer: 0.0,
            since_damage: 0.0,
            bleed_dps: 0.0,
            bleed_timer: 0.0,
            slow_pct: 0.0,
            slow_timer: 0.0,
            ability_timer: 8.0,
        }
    }

    /// Boss/elite speed multiplier. The Erymanthian Boar and Minotaur both
    /// enrage at low health.
    pub fn speed_multiplier(&self) -> f32 {
        if self.kind == EnemyKind::ErymanthianBoar
            && self.hp < self.maxhp * ERYMANTHIAN_BOAR_ENRAGE_HP_FRACTION
        {
            ERYMANTHIAN_BOAR_ENRAGE_SPEED_MULT
        } else if self.kind == EnemyKind::Minotaur
            && self.hp < self.maxhp * MINOTAUR_ENRAGE_HP_FRACTION
        {
            MINOTAUR_ENRAGE_SPEED_MULT
        } else {
            1.0
        }
    }

    /// Aim point (what projectiles target)
    pub fn aim(&self) -> (f32, f32) {
        (self.x, self.y - 2.0 - self.lift * 0.6)
    }
}

// Projectile

pub enum Projectile {
    Arrow {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        tgt_id: u64,
        dmg: i32,
        armor_pen: f32,
        tx: f32,
        ty: f32,
        execute: ExecuteThresholds,
        /// Campaign piercing: extra enemies hit and the damage fraction.
        pierce: u8,
        pierce_damage_pct: f32,
        bleed_dps: f32,
        bleed_secs: f32,
    },
    Boulder {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        x: f32,
        y: f32,
        h: f32,
        t: f32,
        cap_t: f32,
        dmg: i32,
        armor_pen: f32,
        splash_radius: f32,
        splash_air_pct: f32,
        inner_splash_damage_pct: f32,
    },
}
