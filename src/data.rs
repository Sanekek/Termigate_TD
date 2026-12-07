pub struct EnemyData {
    pub name: &'static str,
    pub hp: f32,
    /// Fraction of incoming damage absorbed, from 0.0 to 1.0.
    pub armor: f32,
    pub spd: f32,
    pub step: f32, // 0 = flyer (no walk cycle)
    pub bounty: i32,
    /// Lives lost if this enemy reaches the gate.
    pub gate_damage: i32,
    pub attack: i32,
    pub attack_cd: f32,
    pub fly: f32, // hover height; 0 = ground
    pub poof: [u32; 3],
    pub gore_amount: f32, // multiplier for gore particles, splats, and organs
    pub gore_spread: f32, // multiplier for gore velocity and dispersal
    pub lore: &'static str,
}

pub struct TowerData {
    pub name: &'static str,
    pub cost: i32,
    pub rng: f32,
    pub cd: f32,
    pub dmg: i32,
    /// Fraction of enemy armor ignored by this tower's damage, 0.0 to 1.0.
    pub armor_pen: f32,
    pub kind: ProjectileKind,
    pub air: bool,
    pub lore: &'static str,
}

impl TowerData {
    /// Attacks per second, or `None` for towers that don't fire (Barracks).
    pub fn fire_rate(&self) -> Option<f32> {
        (self.dmg > 0 && self.cd > 0.0).then_some(1.0 / self.cd)
    }
}

/// One upgrade tier for a tower kind. Fields that stay unchanged use `None`
/// or neutral values so the tower helper methods can layer them on the base
/// stats in one place.
pub struct TowerUpgrade {
    pub cost: i32,
    pub range_bonus: f32,
    pub damage_bonus: i32,
    /// Replaces the base armor penetration when present.
    pub armor_pen: Option<f32>,
    /// Replaces the base fire rate (attacks per second) when present.
    pub fire_rate: Option<f32>,
    pub defender_hp_bonus: f32,
    /// Replaces the base reinforcement timer when present.
    pub reinforce_time: Option<f32>,
    pub attack_speed_mult: f32,
    /// Extra splash radius as a fraction of the base radius.
    pub splash_pct: f32,
}

pub const MAX_TOWER_LEVEL: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectileKind {
    Arrow,
    Boulder,
    Holy,
    Melee,
}

// Enemies

pub const RAT: EnemyData = EnemyData {
    name: "Rat",
    hp: 10.0,
    armor: 0.0,
    spd: 46.0,
    step: 6.0,
    bounty: 1,
    gate_damage: 1,
    attack: 1,
    attack_cd: 1.5,
    fly: 0.0,
    poof: [0xd2c6ac, 0x9b8c75, 0x5c5446],
    gore_amount: 0.6,
    gore_spread: 0.6,
    lore: "One rat fits under my cap. The whole grain sack moved.",
};
pub const KIKIMORA: EnemyData = EnemyData {
    name: "Kikimora",
    hp: 18.0,
    armor: 0.0,
    spd: 40.0,
    step: 6.0,
    bounty: 2,
    gate_damage: 2,
    attack: 3,
    attack_cd: 1.2,
    fly: 0.0,
    poof: [0x59713f, 0x3d462e, 0x2d283c],
    gore_amount: 0.8,
    gore_spread: 0.7,
    lore: "It came out of the rushes with pondweed in its teeth. Mind the gate latch.",
};
pub const WOLF: EnemyData = EnemyData {
    name: "Grey Wolf",
    hp: 30.0,
    armor: 0.15,
    spd: 60.0,
    step: 6.25,
    bounty: 8,
    gate_damage: 1,
    attack: 6,
    attack_cd: 0.8,
    fly: 0.0,
    poof: [0xd2c6ac, 0x9b8c75, 0x5c5446],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "Only the ears showed above the rye. By the time I saw the tail it was past me.",
};
pub const BOAR: EnemyData = EnemyData {
    name: "Boar",
    hp: 40.0,
    armor: 0.30,
    spd: 22.0,
    step: 4.0,
    bounty: 6,
    gate_damage: 2,
    attack: 6,
    attack_cd: 1.1,
    fly: 0.0,
    poof: [0xd2c6ac, 0x9b8c75, 0x5c5446],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "Found tusk marks in the lower rail. I'd been watching the upper one.",
};
pub const ERYMANTHIAN_BOAR: EnemyData = EnemyData {
    name: "Erymanthian Boar",
    hp: 200.0,
    armor: 0.55,
    spd: 20.0,
    step: 3.0,
    bounty: 12,
    gate_damage: 6,
    attack: 10,
    attack_cd: 1.0,
    fly: 0.0,
    poof: [0xd2c6ac, 0x9e8262, 0x5a4639],
    gore_amount: 2.0,
    gore_spread: 1.2,
    lore: "Once down to a third of its strength it runs half as fast again. Lost a good fence that way.",
};
pub const BROWN_BEAR: EnemyData = EnemyData {
    name: "Brown Bear",
    hp: 140.0,
    armor: 0.40,
    spd: 13.0,
    step: 3.0,
    bounty: 20,
    gate_damage: 4,
    attack: 16,
    attack_cd: 1.2,
    fly: 0.0,
    poof: [0xd2c6ac, 0x9e8262, 0x5a4639],
    gore_amount: 1.5,
    gore_spread: 1.2,
    lore: "Awake fifteen counts, asleep five. Our arrows barely bite while it sleeps.",
};
pub const WEREWOLF: EnemyData = EnemyData {
    name: "Werewolf",
    hp: 100.0,
    armor: 0.30,
    spd: 31.0,
    step: 4.5,
    bounty: 18,
    gate_damage: 3,
    attack: 13,
    attack_cd: 0.9,
    fly: 0.0,
    poof: [0xdac3a1, 0x8d7058, 0x4d4034],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "A man's tracks went up to the stile. A wolf's came down the other side.",
};
pub const DRAUGR: EnemyData = EnemyData {
    name: "Draugr",
    hp: 130.0,
    armor: 0.50,
    spd: 19.0,
    step: 4.0,
    bounty: 22,
    gate_damage: 4,
    attack: 11,
    attack_cd: 1.1,
    fly: 0.0,
    poof: [0xbff4ed, 0x86d8dc, 0x397789],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "I knew the buckle we buried old Olav in. I have spared his wife the drawing.",
};
pub const TROLL: EnemyData = EnemyData {
    name: "Mountain Troll",
    hp: 300.0,
    armor: 0.60,
    spd: 14.0,
    step: 4.0,
    bounty: 40,
    gate_damage: 6,
    attack: 22,
    attack_cd: 1.4,
    fly: 0.0,
    poof: [0xd7e4b6, 0x90a45c, 0x657841],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "I took the grey hump for a milestone till it scratched behind its ear.",
};
pub const HARPY: EnemyData = EnemyData {
    name: "Harpy",
    hp: 70.0,
    armor: 0.15,
    spd: 36.0,
    step: 0.0,
    bounty: 20,
    gate_damage: 2,
    attack: 8,
    attack_cd: 0.9,
    fly: 7.0,
    poof: [0xe7d9c6, 0xbd8b57, 0x77573e],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "I drew her from under the hay cart. Our stones went clean beneath her wings.",
};
pub const BANSHEE: EnemyData = EnemyData {
    name: "Banshee",
    hp: 105.0,
    armor: 0.35,
    spd: 24.0,
    step: 0.0,
    bounty: 28,
    gate_damage: 3,
    attack: 10,
    attack_cd: 1.0,
    fly: 4.0,
    poof: [0xfff5de, 0xead5f3, 0x86d8dc],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "The cup shook on its peg before we heard her. She left no tracks in the mud.",
};
pub const DRAKE: EnemyData = EnemyData {
    name: "Fell Wyvern",
    hp: 300.0,
    armor: 0.40,
    spd: 20.0,
    step: 0.0,
    bounty: 80,
    gate_damage: 8,
    attack: 28,
    attack_cd: 1.3,
    fly: 9.0,
    poof: [0xfde6a0, 0xeb9b58, 0xdc644a],
    gore_amount: 1.0,
    gore_spread: 1.0,
    lore: "Its shadow crossed the yard and every hen went under the steps.",
};
pub const MINOTAUR: EnemyData = EnemyData {
    name: "Minotaur",
    hp: 900.0,
    armor: 0.55,
    spd: 18.0,
    step: 2.0,
    bounty: 180,
    gate_damage: 12,
    attack: 85,
    attack_cd: 1.2,
    fly: 0.0,
    poof: [0xe1cda7, 0x956948, 0x5c3b2a],
    gore_amount: 1.6,
    gore_spread: 1.3,
    lore: "One horn chipped like our milk jug. Wound him and he runs the harder.",
};
pub const HYDRA: EnemyData = EnemyData {
    name: "Lernaean Hydra",
    hp: 1500.0,
    armor: 0.45,
    spd: 12.0,
    step: 1.8,
    bounty: 260,
    gate_damage: 14,
    attack: 75,
    attack_cd: 1.3,
    fly: 0.0,
    poof: [0xd5e7a2, 0x7e9e52, 0x42633b],
    gore_amount: 2.0,
    gore_spread: 1.5,
    lore: "Watched a cut close on the middle neck while our archers found fresh arrows.",
};
pub const LICH: EnemyData = EnemyData {
    name: "Lich King",
    hp: 2000.0,
    armor: 0.40,
    spd: 15.0,
    step: 2.0,
    bounty: 400,
    gate_damage: 20,
    attack: 110,
    attack_cd: 1.0,
    fly: 0.0,
    poof: [0xead5f3, 0x9f70cc, 0x4a346b],
    gore_amount: 1.8,
    gore_spread: 1.4,
    lore: "A crown sits queerly on bare bone. Rats clawed up through his footprints.",
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum EnemyKind {
    Rat,
    Kikimora,
    Wolf,
    Boar,
    ErymanthianBoar,
    BrownBear,
    Werewolf,
    Draugr,
    Troll,
    Harpy,
    Banshee,
    Drake,
    Minotaur,
    Hydra,
    Lich,
}

impl EnemyKind {
    pub fn data(self) -> &'static EnemyData {
        match self {
            Self::Rat => &RAT,
            Self::Kikimora => &KIKIMORA,
            Self::Wolf => &WOLF,
            Self::Boar => &BOAR,
            Self::ErymanthianBoar => &ERYMANTHIAN_BOAR,
            Self::BrownBear => &BROWN_BEAR,
            Self::Werewolf => &WEREWOLF,
            Self::Draugr => &DRAUGR,
            Self::Troll => &TROLL,
            Self::Harpy => &HARPY,
            Self::Banshee => &BANSHEE,
            Self::Drake => &DRAKE,
            Self::Minotaur => &MINOTAUR,
            Self::Hydra => &HYDRA,
            Self::Lich => &LICH,
        }
    }
    pub fn sprite_name(self) -> &'static str {
        match self {
            Self::Rat => "rat",
            Self::Kikimora => "kikimora",
            Self::Wolf => "wolf",
            Self::Boar => "boar",
            Self::ErymanthianBoar => "erymanthian_boar",
            Self::BrownBear => "brown_bear",
            Self::Werewolf => "werewolf",
            Self::Draugr => "draugr",
            Self::Troll => "troll",
            Self::Harpy => "harpy",
            Self::Banshee => "banshee",
            Self::Drake => "drake",
            Self::Minotaur => "minotaur",
            Self::Hydra => "hydra",
            Self::Lich => "lich",
        }
    }

    /// Enemy id used by hand-editable wave files.
    pub fn from_id(id: &str) -> Option<Self> {
        ORDER.iter().copied().find(|kind| kind.sprite_name() == id)
    }
    /// Bosses get a spawn toast and a dedicated health bar.
    pub fn is_boss(self) -> bool {
        matches!(self, Self::Minotaur | Self::Hydra | Self::Lich)
    }
    /// Boss-tier arrivals get the full rift ritual. Drakes are not flagged as
    /// bosses for the HUD, but they are level-one set pieces and share the
    /// grand entrance so they never simply pop into view.
    pub fn has_ritual_spawn(self) -> bool {
        self.is_boss() || self == Self::Drake
    }
    /// Is this an emissive-particle enemy (stays bright at night)?
    pub fn emissive(self) -> bool {
        matches!(
            self,
            Self::Draugr | Self::Banshee | Self::Drake | Self::Lich
        )
    }
}

pub const ORDER: &[EnemyKind] = &[
    EnemyKind::Rat,
    EnemyKind::Kikimora,
    EnemyKind::Wolf,
    EnemyKind::Boar,
    EnemyKind::ErymanthianBoar,
    EnemyKind::BrownBear,
    EnemyKind::Werewolf,
    EnemyKind::Draugr,
    EnemyKind::Troll,
    EnemyKind::Harpy,
    EnemyKind::Banshee,
    EnemyKind::Drake,
    EnemyKind::Minotaur,
    EnemyKind::Hydra,
    EnemyKind::Lich,
];

// Towers

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TowerKind {
    Archer,
    Catapult,
    Barracks,
    Chapel,
}

pub const ARCHER_D: TowerData = TowerData {
    name: "Archer Tower",
    cost: 70,
    rng: 68.0,
    cd: 0.75,
    dmg: 6,
    armor_pen: 0.0,
    kind: ProjectileKind::Arrow,
    air: true,
    lore: "Fast shots hit ground and air. Weak against armor.",
};
pub const CATAPULT_D: TowerData = TowerData {
    name: "Catapult",
    cost: 85,
    rng: 56.0,
    cd: 2.8,
    dmg: 34,
    armor_pen: 0.5,
    kind: ProjectileKind::Boulder,
    air: false,
    lore: "Splash damage ignores 50% of armor. Slow fire, ground only.",
};
pub const BARRACKS_D: TowerData = TowerData {
    name: "Barracks",
    cost: 105,
    rng: 0.0,
    cd: 15.0,
    dmg: 0,
    armor_pen: 0.0,
    kind: ProjectileKind::Melee,
    air: false,
    lore: "Defender blocks ground enemies and heals at rest. Flyers bypass it.",
};
pub const CHAPEL_D: TowerData = TowerData {
    name: "Holy Chapel",
    cost: 125,
    rng: 64.0,
    cd: 3.2,
    dmg: 70,
    armor_pen: 0.5,
    kind: ProjectileKind::Holy,
    air: true,
    lore: "Prioritizes flyers and deals 33% more damage to them. Ignores 50% of armor. Slow fire.",
};

// Level-2 upgrades
//
// Upgrade cost is 80% of the base cost rounded to the nearest 5 gold, so
// building + upgrading is slightly cheaper than placing the same tower twice.

pub const ARCHER_UPGRADE: TowerUpgrade = TowerUpgrade {
    cost: 55,
    range_bonus: 16.0,
    damage_bonus: 4,
    armor_pen: Some(0.20),
    fire_rate: None,
    defender_hp_bonus: 0.0,
    reinforce_time: None,
    attack_speed_mult: 1.0,
    splash_pct: 0.0,
};
pub const CATAPULT_UPGRADE: TowerUpgrade = TowerUpgrade {
    cost: 70,
    range_bonus: 8.0,
    damage_bonus: 0,
    armor_pen: None,
    fire_rate: Some(0.5),
    defender_hp_bonus: 0.0,
    reinforce_time: None,
    attack_speed_mult: 1.0,
    splash_pct: 0.0,
};
pub const BARRACKS_UPGRADE: TowerUpgrade = TowerUpgrade {
    cost: 85,
    range_bonus: 0.0,
    damage_bonus: 6,
    armor_pen: None,
    fire_rate: None,
    defender_hp_bonus: 35.0,
    reinforce_time: Some(12.0),
    attack_speed_mult: 1.2,
    splash_pct: 0.0,
};
pub const CHAPEL_UPGRADE: TowerUpgrade = TowerUpgrade {
    cost: 100,
    range_bonus: 8.0,
    damage_bonus: 40,
    armor_pen: Some(0.75),
    fire_rate: None,
    defender_hp_bonus: 0.0,
    reinforce_time: None,
    attack_speed_mult: 1.0,
    splash_pct: 0.0,
};

// Level-3 upgrades
//
// Level 3 is a build-tall choice: it costs around twice the base tower, so the
// finished tower should land near the same value per gold as placing several
// more base towers. Each entry replaces the level-2 entry rather than stacking
// on it, so the values below are final tier totals.

pub const ARCHER_UPGRADE_3: TowerUpgrade = TowerUpgrade {
    cost: 180,
    range_bonus: 24.0,
    damage_bonus: 17,
    armor_pen: Some(0.30),
    // Level-2 rate plus 10%.
    fire_rate: Some(1.0 / 0.75 * 1.10),
    defender_hp_bonus: 0.0,
    reinforce_time: None,
    attack_speed_mult: 1.0,
    splash_pct: 0.0,
};
pub const CATAPULT_UPGRADE_3: TowerUpgrade = TowerUpgrade {
    cost: 200,
    range_bonus: 16.0,
    damage_bonus: 41,
    armor_pen: None,
    fire_rate: Some(0.6),
    defender_hp_bonus: 0.0,
    reinforce_time: None,
    attack_speed_mult: 1.0,
    splash_pct: 0.30,
};
pub const BARRACKS_UPGRADE_3: TowerUpgrade = TowerUpgrade {
    cost: 210,
    range_bonus: 0.0,
    damage_bonus: 16,
    armor_pen: None,
    fire_rate: None,
    // One veteran instead of a second body, so the HP jump is deliberately
    // larger than the pure per-gold HP value to offset the lost blocker.
    defender_hp_bonus: 150.0,
    reinforce_time: Some(12.0),
    attack_speed_mult: 1.8,
    splash_pct: 0.0,
};
pub const CHAPEL_UPGRADE_3: TowerUpgrade = TowerUpgrade {
    cost: 250,
    range_bonus: 16.0,
    damage_bonus: 150,
    armor_pen: Some(0.85),
    fire_rate: Some(1.0 / 2.6),
    defender_hp_bonus: 0.0,
    reinforce_time: None,
    attack_speed_mult: 1.0,
    splash_pct: 0.0,
};

impl TowerKind {
    #[cfg(test)]
    pub const ALL: [Self; 4] = [Self::Archer, Self::Catapult, Self::Barracks, Self::Chapel];

    pub fn data(self) -> &'static TowerData {
        match self {
            Self::Archer => &ARCHER_D,
            Self::Catapult => &CATAPULT_D,
            Self::Barracks => &BARRACKS_D,
            Self::Chapel => &CHAPEL_D,
        }
    }
    pub fn sprite_name(self) -> &'static str {
        match self {
            Self::Archer => "archer",
            Self::Catapult => "catapult",
            Self::Barracks => "barracks",
            Self::Chapel => "chapel",
        }
    }
    pub fn sprite_at_level(self, level: u8) -> &'static str {
        match (self, level) {
            (TowerKind::Archer, 3..) => "archer_tier_3",
            (TowerKind::Archer, 2) => "archer_tier_2",
            (TowerKind::Catapult, 3..) => "catapult_tier_3",
            (TowerKind::Catapult, 2) => "catapult_tier_2",
            (TowerKind::Barracks, 3..) => "barracks_tier_3",
            (TowerKind::Barracks, 2) => "barracks_tier_2",
            (TowerKind::Chapel, 3..) => "chapel_tier_3",
            (TowerKind::Chapel, 2) => "chapel_tier_2",
            _ => self.sprite_name(),
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Archer => 0,
            Self::Catapult => 1,
            Self::Barracks => 2,
            Self::Chapel => 3,
        }
    }
    /// The level-2 upgrade.
    pub fn upgrade(self) -> &'static TowerUpgrade {
        match self {
            Self::Archer => &ARCHER_UPGRADE,
            Self::Catapult => &CATAPULT_UPGRADE,
            Self::Barracks => &BARRACKS_UPGRADE,
            Self::Chapel => &CHAPEL_UPGRADE,
        }
    }

    /// The level-3 upgrade.
    pub fn upgrade_3(self) -> &'static TowerUpgrade {
        match self {
            Self::Archer => &ARCHER_UPGRADE_3,
            Self::Catapult => &CATAPULT_UPGRADE_3,
            Self::Barracks => &BARRACKS_UPGRADE_3,
            Self::Chapel => &CHAPEL_UPGRADE_3,
        }
    }

    /// Upgrade data for a tower at `level`, or `None` at level 1 or max level.
    pub fn upgrade_for_level(self, level: u8) -> Option<&'static TowerUpgrade> {
        match level {
            2 => Some(self.upgrade()),
            3 => Some(self.upgrade_3()),
            _ => None,
        }
    }
}

pub const TORDER: &[TowerKind] = &[
    TowerKind::Archer,
    TowerKind::Catapult,
    TowerKind::Barracks,
    TowerKind::Chapel,
];

// UI colours
pub const UI_BG: u32 = 0x100d18;
pub const UI_PANEL: u32 = 0x191321;
pub const UI_FG: u32 = 0xf1e5c9;
pub const UI_DIM: u32 = 0xbdb2a9;
/// Dimmer than `UI_DIM`, used for locked/disabled content.
pub const UI_LOCKED: u32 = 0x93879b;
/// Background of the selected War Map row.
pub const UI_SELECT: u32 = 0x352644;
pub const UI_GOLD: u32 = 0xefc576;
pub const UI_RED: u32 = 0xf5876d;
/// Enemy spawn markers in the War Map preview.
pub const UI_SPAWN: u32 = 0xd05b52;
/// Gate marker in the War Map preview.
pub const UI_GATE: u32 = 0x83b4df;
pub const UI_GREEN: u32 = 0xacce82;
pub const UI_CYAN: u32 = 0x91d7ce;

pub const TILE: i32 = 16;

/// How much shorter the battlefield's vertical axis is than its horizontal
/// axis. Tower ranges, boulder splashes, and vertical travel all use this so
/// gameplay areas and the ellipses drawn for them stay proportional.
pub const GROUND_VERTICAL_RATIO: f32 = 0.8;
