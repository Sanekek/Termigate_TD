//! Persistent progression shared by the kingdom hub and battle scene.
//!
//! Every hub building owns two independent upgrade trees:
//!
//! * a **tower** tree, specific to that building's tower type;
//! * a **kingdom** tree, whose upgrades affect the whole run. Each building's
//!   kingdom tree is unique, so the four plots offer different run-wide plans.
//!
//! The trees are data-driven: nodes may have any depth and breadth, and
//! branches give each building a distinct identity. The hub renders both trees
//! in one outline, with the kingdom upgrades below the tower upgrades, so the
//! visual parent of a node is always its prerequisite.

use crate::data::TowerKind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CampaignBuilding {
    Chapel,
    ArcheryRange,
    TrainingCamp,
    Workshop,
}

impl CampaignBuilding {
    pub const ALL: [Self; 4] = [
        Self::Chapel,
        Self::ArcheryRange,
        Self::TrainingCamp,
        Self::Workshop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Chapel => "Church",
            Self::ArcheryRange => "Archery Range",
            Self::TrainingCamp => "Training Camp",
            Self::Workshop => "Workshop",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Chapel => "Blesses the faithful and the gate towers.",
            Self::ArcheryRange => "Improves ranged defenders.",
            Self::TrainingCamp => "Trains tougher defenders.",
            Self::Workshop => "Builds sturdier battlefield engines.",
        }
    }

    pub fn tower_kind(self) -> TowerKind {
        match self {
            Self::Chapel => TowerKind::Chapel,
            Self::ArcheryRange => TowerKind::Archer,
            Self::TrainingCamp => TowerKind::Barracks,
            Self::Workshop => TowerKind::Catapult,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&b| b == self).unwrap()
    }
}

/// Which of a building's two independent trees is being shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpgradeTreeKind {
    Tower,
    Kingdom,
}

impl UpgradeTreeKind {
    pub const ALL: [Self; 2] = [Self::Tower, Self::Kingdom];

    pub fn index(self) -> usize {
        match self {
            Self::Tower => 0,
            Self::Kingdom => 1,
        }
    }

    #[cfg(test)]
    /// Flat menu slot used to keep the combined selection unambiguous.
    pub fn slot(self, node: usize) -> usize {
        self.index() * 32 + node
    }
}

/// The concrete gameplay effect of a purchased node. The `effect` string on a
/// node is presentation; gameplay always reads this enum through
/// [`crate::game::bonuses::CampaignBonuses`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UpgradeEffect {
    ArcherDamagePct(i32),
    ArcherArmorPenPct(i32),
    ArcherRangePct(i32),
    ArcherBleed {
        dps: f32,
        secs: f32,
    },
    ArcherFireRatePct(i32),
    ArcherExecute {
        hp_pct: i32,
        boss_hp_pct: i32,
    },
    ArcherPierce {
        count: u8,
        damage_pct: i32,
    },

    CatapultDamagePct(i32),
    CatapultSplashPct(i32),
    CatapultRangePct(i32),
    CatapultInnerSplashDamagePct(i32),
    CatapultFireRatePct(i32),
    CatapultSplashAirPct(i32),

    BarracksHpFlat(i32),
    BarracksHpPct(i32),
    BarracksArmorPct(i32),
    BarracksAttackSpeedPct(i32),
    BarracksDamagePct(i32),
    BarracksFieldMedicPct(i32),
    BarracksGarrisonBonus(u8),

    ChapelMaxLives(i32),
    ChapelRangePct(i32),
    ChapelFireRatePct(i32),
    ChapelAuraArmorPct(i32),
    ChapelAuraHeal(f32),
    ChapelDamagePct(i32),
    /// Bonus damage as a fraction of the target's armor. `50` means
    /// `damage * (1 + 0.50 * armor)`.
    ChapelArmorDamagePct(i32),
    /// Extra damage on a defender's first hit against each new enemy, as a
    /// percentage of the normal hit.
    DefenderFirstStrikePct(i32),
    /// Slow applied by chapel hits: normal enemies, bosses, and duration.
    ChapelSlow {
        pct: i32,
        boss_pct: i32,
        secs: f32,
    },
    /// Extra damage and range for towers on courtyard tiles, as a percentage.
    /// Gate Ward grants 60 (x1.6) and Blessed Walls adds 40 (x2.0 total).
    CourtyardTowerBonusPct(i32),

    AllTowerDamagePct(i32),
    AllTowerFireRatePct(i32),
    AllTowerRangePct(i32),
    AllTowerArmorPenPct(i32),
    KillGoldPct(i32),
    StartingGoldFlat(i32),
    TowerUpgradeDiscountPct(i32),
    WaveSkipGoldPct(i32),
}

/// A named group of nodes inside a building's tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpgradeBranch {
    pub name: &'static str,
    pub tagline: &'static str,
    pub accent: u32,
}

/// One purchasable upgrade. `parent` is the prerequisite, while `branch`
/// identifies the group used for branch headers and per-branch progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpgradeNode {
    pub name: &'static str,
    pub effect: &'static str,
    pub detail: &'static str,
    pub cost: i32,
    pub parent: Option<usize>,
    pub branch: Option<usize>,
    pub mechanics: UpgradeEffect,
}

/// A complete upgrade tree for one building.
#[derive(Clone, Copy, Debug)]
pub struct UpgradeTree {
    pub title: &'static str,
    pub accent: u32,
    pub branches: &'static [UpgradeBranch],
    pub nodes: &'static [UpgradeNode],
}

/// What the player can do with a node right now. The hub renders this instead
/// of re-deriving the rules from booleans, so text, colours, and purchase
/// results always agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStatus {
    Owned,
    Ready,
    Unaffordable { short: i32 },
    Locked { parent: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseError {
    AlreadyOwned,
    RequiresParent(&'static str),
    NotEnoughPeasants { short: i32 },
}

impl PurchaseError {
    pub fn message(self) -> String {
        match self {
            Self::AlreadyOwned => "Already unlocked".to_string(),
            Self::RequiresParent(parent) => format!("Requires {parent}"),
            Self::NotEnoughPeasants { short } => format!("Need {short} more peasants"),
        }
    }
}

// Tower trees

const CHAPEL_BRANCHES: [UpgradeBranch; 2] = [
    UpgradeBranch {
        name: "Sanctuary",
        tagline: "Endurance of the faithful",
        accent: 0xabcbee,
    },
    UpgradeBranch {
        name: "Radiance",
        tagline: "Light that turns the tide",
        accent: 0xf5cf85,
    },
];

const CHAPEL_NODES: [UpgradeNode; 8] = [
    UpgradeNode {
        name: "Judgement",
        effect: "Up to +30% vs armor",
        detail: "Holy bolts hit harder against heavier armor.",
        cost: 7,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::ChapelArmorDamagePct(50),
    },
    UpgradeNode {
        name: "Morning Prayer",
        effect: "+10% chapel range",
        detail: "Dawn prayers carry holy light farther.",
        cost: 12,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::ChapelRangePct(10),
    },
    UpgradeNode {
        name: "Blessed Armor",
        effect: "+20% armor aura",
        detail: "Defenders gain armor while within range of a chapel.",
        cost: 11,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::ChapelAuraArmorPct(20),
    },
    UpgradeNode {
        name: "Radiant Choir",
        effect: "2 HP/s heal aura",
        detail: "Nearby defenders heal even in combat.",
        cost: 14,
        parent: Some(2),
        branch: Some(0),
        mechanics: UpgradeEffect::ChapelAuraHeal(2.0),
    },
    UpgradeNode {
        name: "Sacred Bells",
        effect: "+20% chapel damage",
        detail: "Every toll strengthens the chapel's holy bolts.",
        cost: 9,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::ChapelDamagePct(20),
    },
    UpgradeNode {
        name: "Pilgrim's Road",
        effect: "+15% fire rate",
        detail: "Pilgrims tend the relics so the choir sings faster.",
        cost: 13,
        parent: Some(4),
        branch: Some(1),
        mechanics: UpgradeEffect::ChapelFireRatePct(15),
    },
    UpgradeNode {
        name: "Dazzling Radiance",
        effect: "20%/5% slow (5s)",
        detail: "Hits slow foes for 5s (20%, or 5% for bosses).",
        cost: 16,
        parent: Some(5),
        branch: Some(1),
        mechanics: UpgradeEffect::ChapelSlow {
            pct: 20,
            boss_pct: 5,
            secs: 5.0,
        },
    },
    UpgradeNode {
        name: "Reliquary",
        effect: "+30% skip gold",
        detail: "Earn more gold for skipping the wave countdown.",
        cost: 20,
        parent: Some(6),
        branch: Some(1),
        mechanics: UpgradeEffect::WaveSkipGoldPct(30),
    },
];

const ARCHERY_BRANCHES: [UpgradeBranch; 2] = [
    UpgradeBranch {
        name: "Sharpshooter",
        tagline: "Single-target precision",
        accent: 0x91d7ce,
    },
    UpgradeBranch {
        name: "Marksmanship",
        tagline: "Quick, decisive shots",
        accent: 0xefc576,
    },
];

const ARCHERY_NODES: [UpgradeNode; 7] = [
    UpgradeNode {
        name: "Fletching Yard",
        effect: "+10% archer damage",
        detail: "Seasoned fletchers make straighter arrows.",
        cost: 7,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::ArcherDamagePct(10),
    },
    UpgradeNode {
        name: "Broadheads",
        effect: "+10% armor pen",
        detail: "Heavier heads bite deeper into armoured creatures.",
        cost: 10,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::ArcherArmorPenPct(10),
    },
    UpgradeNode {
        name: "Eagle Eyes",
        effect: "+15% archer range",
        detail: "Spotters help archers shoot farther.",
        cost: 15,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::ArcherRangePct(15),
    },
    UpgradeNode {
        name: "Barbed Shafts",
        effect: "3s bleed on hit",
        detail: "Barbed tips leave wounds that keep bleeding.",
        cost: 15,
        parent: Some(2),
        branch: Some(0),
        mechanics: UpgradeEffect::ArcherBleed {
            dps: 1.5,
            secs: 3.0,
        },
    },
    UpgradeNode {
        name: "Swift Feathers",
        effect: "+12% fire rate",
        detail: "Lighter fletching lets archers loose arrows faster.",
        cost: 9,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::ArcherFireRatePct(12),
    },
    UpgradeNode {
        name: "Killing Shot",
        effect: "Kill <15%, boss <5%",
        detail: "Arrows kill below 15% max HP (5% for bosses).",
        cost: 20,
        parent: Some(4),
        branch: Some(1),
        mechanics: UpgradeEffect::ArcherExecute {
            hp_pct: 15,
            boss_hp_pct: 5,
        },
    },
    UpgradeNode {
        name: "Piercing Tips",
        effect: "Pierce 1 at 35%",
        detail: "Arrows hit one extra foe for 35% damage.",
        cost: 18,
        parent: Some(5),
        branch: Some(1),
        mechanics: UpgradeEffect::ArcherPierce {
            count: 1,
            damage_pct: 35,
        },
    },
];

const TRAINING_BRANCHES: [UpgradeBranch; 3] = [
    UpgradeBranch {
        name: "Bulwark",
        tagline: "Hold the line",
        accent: 0xb8d292,
    },
    UpgradeBranch {
        name: "Vanguard",
        tagline: "Strike first",
        accent: 0xf5876d,
    },
    UpgradeBranch {
        name: "Banner",
        tagline: "Inspire the garrison",
        accent: 0xefc576,
    },
];

const TRAINING_NODES: [UpgradeNode; 8] = [
    UpgradeNode {
        name: "Veteran Yard",
        effect: "+15 defender HP",
        detail: "The yard trains recruits to take a hit.",
        cost: 7,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::BarracksHpFlat(15),
    },
    UpgradeNode {
        name: "Iron Rations",
        effect: "+25% defender HP",
        detail: "Better rations keep the garrison on its feet.",
        cost: 9,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::BarracksHpPct(25),
    },
    UpgradeNode {
        name: "Shield Wall",
        effect: "+15% defender armor",
        detail: "Locked shields soften incoming blows.",
        cost: 11,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::BarracksArmorPct(15),
    },
    UpgradeNode {
        name: "War Drills",
        effect: "+15% attack speed",
        detail: "Relentless drills quicken every defender's response.",
        cost: 9,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::BarracksAttackSpeedPct(15),
    },
    UpgradeNode {
        name: "Heavy Arms",
        effect: "+25% defender dmg",
        detail: "Weighted practice weapons build striking power.",
        cost: 13,
        parent: Some(3),
        branch: Some(1),
        mechanics: UpgradeEffect::BarracksDamagePct(25),
    },
    UpgradeNode {
        name: "Field Medic",
        effect: "Heal 30% HP/wave",
        detail: "Medics patch up defenders before the next wave.",
        cost: 11,
        parent: Some(0),
        branch: Some(2),
        mechanics: UpgradeEffect::BarracksFieldMedicPct(30),
    },
    UpgradeNode {
        name: "Banner Guard",
        effect: "+1 reserve defender",
        detail: "A reserve deploys when the field defender falls.",
        cost: 19,
        parent: Some(5),
        branch: Some(2),
        mechanics: UpgradeEffect::BarracksGarrisonBonus(1),
    },
    UpgradeNode {
        name: "Opening Strike",
        effect: "New target: x2 dmg",
        detail: "First hit on a new target deals double damage.",
        cost: 11,
        parent: Some(3),
        branch: Some(1),
        mechanics: UpgradeEffect::DefenderFirstStrikePct(100),
    },
];

const WORKSHOP_BRANCHES: [UpgradeBranch; 2] = [
    UpgradeBranch {
        name: "Siege",
        tagline: "Bigger impacts",
        accent: 0xe19b6a,
    },
    UpgradeBranch {
        name: "Machinery",
        tagline: "Faster reloads",
        accent: 0x91d7ce,
    },
];

const WORKSHOP_NODES: [UpgradeNode; 7] = [
    UpgradeNode {
        name: "Siege Foundry",
        effect: "+10% catapult dmg",
        detail: "Sturdier frames let catapults hurl heavier stones.",
        cost: 7,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::CatapultDamagePct(10),
    },
    UpgradeNode {
        name: "Counterweights",
        effect: "+25% blast radius",
        detail: "Balanced arms spread each impact farther.",
        cost: 9,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::CatapultSplashPct(25),
    },
    UpgradeNode {
        name: "Blast Powder",
        effect: "+10% catapult range",
        detail: "Stronger charges send boulders farther.",
        cost: 14,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::CatapultRangePct(10),
    },
    UpgradeNode {
        name: "Heavy Impact",
        effect: "+25% blast core",
        detail: "+25% damage in the inner third of the blast radius.",
        cost: 15,
        parent: Some(2),
        branch: Some(0),
        mechanics: UpgradeEffect::CatapultInnerSplashDamagePct(25),
    },
    UpgradeNode {
        name: "Polished Gears",
        effect: "+12% fire rate",
        detail: "Fitted gears shave time off every reload cycle.",
        cost: 9,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::CatapultFireRatePct(12),
    },
    UpgradeNode {
        name: "Rapid Winch",
        effect: "+15% fire rate",
        detail: "A faster winch speeds up the reload.",
        cost: 13,
        parent: Some(4),
        branch: Some(1),
        mechanics: UpgradeEffect::CatapultFireRatePct(15),
    },
    UpgradeNode {
        name: "Dragonfire Pitch",
        effect: "50% splash vs air",
        detail: "Splash damage hits flying foes at half strength.",
        cost: 18,
        parent: Some(5),
        branch: Some(1),
        mechanics: UpgradeEffect::CatapultSplashAirPct(50),
    },
];

// Kingdom trees
//
// Each building owns a distinct run-wide tree. Players can invest in a few
// strong themes per plot instead of one shared list, and every node still has
// a concrete gameplay effect aggregated by `game::bonuses`.

const CHAPEL_KINGDOM_BRANCHES: [UpgradeBranch; 3] = [
    UpgradeBranch {
        name: "Grace",
        tagline: "More lives for the gate",
        accent: 0xd1b2e6,
    },
    UpgradeBranch {
        name: "Battlements",
        tagline: "Towers behind the gate",
        accent: 0x9bc5d6,
    },
    UpgradeBranch {
        name: "Treasury",
        tagline: "Offerings for the long war",
        accent: 0xefc576,
    },
];

const CHAPEL_KINGDOM_NODES: [UpgradeNode; 7] = [
    UpgradeNode {
        name: "King's Blessing",
        effect: "+5 max gate lives",
        detail: "The crown's blessing fortifies the gate.",
        cost: 5,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::ChapelMaxLives(5),
    },
    UpgradeNode {
        name: "Sanctuary I",
        effect: "+5 max gate lives",
        detail: "A sacred refuge helps the gate hold longer.",
        cost: 6,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::ChapelMaxLives(5),
    },
    UpgradeNode {
        name: "Sanctuary II",
        effect: "+5 max gate lives",
        detail: "Anointed stones strengthen the gate further.",
        cost: 10,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::ChapelMaxLives(5),
    },
    UpgradeNode {
        name: "Gate Ward",
        effect: "Gate x1.6 dmg/range",
        detail: "Build 2 towers behind the gate, excluding barracks.",
        cost: 9,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::CourtyardTowerBonusPct(60),
    },
    UpgradeNode {
        name: "Blessed Walls",
        effect: "Gate x2 dmg/range",
        detail: "Doubles damage and range for towers behind the gate.",
        cost: 10,
        parent: Some(3),
        branch: Some(1),
        mechanics: UpgradeEffect::CourtyardTowerBonusPct(40),
    },
    UpgradeNode {
        name: "Royal Purse",
        effect: "+50 starting gold",
        detail: "The crown pays out before each battle.",
        cost: 7,
        parent: Some(0),
        branch: Some(2),
        mechanics: UpgradeEffect::StartingGoldFlat(50),
    },
    UpgradeNode {
        name: "Reliquary",
        effect: "+30% skip gold",
        detail: "Earn more gold for skipping the wave countdown.",
        cost: 9,
        parent: Some(5),
        branch: Some(2),
        mechanics: UpgradeEffect::WaveSkipGoldPct(30),
    },
];

const ARCHERY_KINGDOM_BRANCHES: [UpgradeBranch; 3] = [
    UpgradeBranch {
        name: "Arsenal",
        tagline: "Heavier heads and harder shafts",
        accent: 0xb8d292,
    },
    UpgradeBranch {
        name: "Ranging",
        tagline: "Reach farther and punch through",
        accent: 0x91d7ce,
    },
    UpgradeBranch {
        name: "Spoils",
        tagline: "Every kill enriches the hunt",
        accent: 0xefc576,
    },
];

const ARCHERY_KINGDOM_NODES: [UpgradeNode; 7] = [
    UpgradeNode {
        name: "Fletching Levy",
        effect: "+3% all tower dmg",
        detail: "The crown's fletchers supply the whole defense.",
        cost: 7,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::AllTowerDamagePct(3),
    },
    UpgradeNode {
        name: "Bodkin Stock I",
        effect: "+5% tower armor pen",
        detail: "Narrow bodkin heads slip through mail.",
        cost: 10,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::AllTowerArmorPenPct(5),
    },
    UpgradeNode {
        name: "Bodkin Stock II",
        effect: "+5% tower armor pen",
        detail: "Hardened points pierce tougher hides.",
        cost: 15,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::AllTowerArmorPenPct(5),
    },
    UpgradeNode {
        name: "Royal Ranging I",
        effect: "+5% all tower range",
        detail: "Range markers help every crew aim farther.",
        cost: 11,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::AllTowerRangePct(5),
    },
    UpgradeNode {
        name: "Royal Ranging II",
        effect: "+5% all tower range",
        detail: "Royal surveyors open longer fields of fire.",
        cost: 16,
        parent: Some(3),
        branch: Some(1),
        mechanics: UpgradeEffect::AllTowerRangePct(5),
    },
    UpgradeNode {
        name: "Hunters' Tithe I",
        effect: "+10% gold per kill",
        detail: "Hunters pay the crown a share of each bounty.",
        cost: 8,
        parent: Some(0),
        branch: Some(2),
        mechanics: UpgradeEffect::KillGoldPct(10),
    },
    UpgradeNode {
        name: "Hunters' Tithe II",
        effect: "+10% gold per kill",
        detail: "The hunt's ledgers grow as the kills pile up.",
        cost: 16,
        parent: Some(5),
        branch: Some(2),
        mechanics: UpgradeEffect::KillGoldPct(10),
    },
];

const TRAINING_KINGDOM_BRANCHES: [UpgradeBranch; 3] = [
    UpgradeBranch {
        name: "Levy",
        tagline: "Fill the war chest",
        accent: 0xefc576,
    },
    UpgradeBranch {
        name: "Drill",
        tagline: "Every crew moves faster",
        accent: 0x91d7ce,
    },
    UpgradeBranch {
        name: "Standard",
        tagline: "Every blow strikes harder",
        accent: 0xe8a570,
    },
];

const TRAINING_KINGDOM_NODES: [UpgradeNode; 7] = [
    UpgradeNode {
        name: "Muster Roll",
        effect: "+50 starting gold",
        detail: "A full muster pays out before the first wave.",
        cost: 5,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::StartingGoldFlat(50),
    },
    UpgradeNode {
        name: "War Chest I",
        effect: "+10% gold per kill",
        detail: "Stewards collect a fair share from every fallen foe.",
        cost: 8,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::KillGoldPct(10),
    },
    UpgradeNode {
        name: "War Chest II",
        effect: "+10% gold per kill",
        detail: "Quartermasters recover more coin from the fallen.",
        cost: 16,
        parent: Some(1),
        branch: Some(0),
        mechanics: UpgradeEffect::KillGoldPct(10),
    },
    UpgradeNode {
        name: "Drill Sergeant I",
        effect: "+5% tower fire rate",
        detail: "Sergeants drill every crew in faster reloads.",
        cost: 10,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::AllTowerFireRatePct(5),
    },
    UpgradeNode {
        name: "Drill Sergeant II",
        effect: "+5% tower fire rate",
        detail: "Constant drill makes fast reloads second nature.",
        cost: 14,
        parent: Some(3),
        branch: Some(1),
        mechanics: UpgradeEffect::AllTowerFireRatePct(5),
    },
    UpgradeNode {
        name: "King's Standard",
        effect: "+3% all tower dmg",
        detail: "The royal standard rallies every crew.",
        cost: 7,
        parent: Some(0),
        branch: Some(2),
        mechanics: UpgradeEffect::AllTowerDamagePct(3),
    },
    UpgradeNode {
        name: "Royal Muster",
        effect: "+5% all tower dmg",
        detail: "A royal muster puts weight behind every strike.",
        cost: 10,
        parent: Some(5),
        branch: Some(2),
        mechanics: UpgradeEffect::AllTowerDamagePct(5),
    },
];

const WORKSHOP_KINGDOM_BRANCHES: [UpgradeBranch; 3] = [
    UpgradeBranch {
        name: "Forge",
        tagline: "Better steel for every tower",
        accent: 0xe19b6a,
    },
    UpgradeBranch {
        name: "Commerce",
        tagline: "A fuller treasury",
        accent: 0xefc576,
    },
    UpgradeBranch {
        name: "Survey",
        tagline: "Longer reach and faster gearing",
        accent: 0x91d7ce,
    },
];

const WORKSHOP_KINGDOM_NODES: [UpgradeNode; 7] = [
    UpgradeNode {
        name: "Foundry Levy",
        effect: "+3% all tower dmg",
        detail: "The foundry hardens every tower's weapons.",
        cost: 7,
        parent: None,
        branch: None,
        mechanics: UpgradeEffect::AllTowerDamagePct(3),
    },
    UpgradeNode {
        name: "Master Forgings",
        effect: "+5% all tower dmg",
        detail: "Master smiths fold and temper steel for every crew.",
        cost: 10,
        parent: Some(0),
        branch: Some(0),
        mechanics: UpgradeEffect::AllTowerDamagePct(5),
    },
    UpgradeNode {
        name: "Royal Commission",
        effect: "+50 starting gold",
        detail: "A royal commission funds the battle from day one.",
        cost: 6,
        parent: Some(0),
        branch: Some(1),
        mechanics: UpgradeEffect::StartingGoldFlat(50),
    },
    UpgradeNode {
        name: "Supply Pact I",
        effect: "-5% upgrade cost",
        detail: "Workshop contracts make tower upgrades cheaper.",
        cost: 10,
        parent: Some(2),
        branch: Some(1),
        mechanics: UpgradeEffect::TowerUpgradeDiscountPct(5),
    },
    UpgradeNode {
        name: "Supply Pact II",
        effect: "-5% upgrade cost",
        detail: "Bulk orders save another 5% of the base price.",
        cost: 20,
        parent: Some(3),
        branch: Some(1),
        mechanics: UpgradeEffect::TowerUpgradeDiscountPct(5),
    },
    UpgradeNode {
        name: "Long Sight",
        effect: "+5% all tower range",
        detail: "Surveyors mark longer fields of fire.",
        cost: 13,
        parent: Some(0),
        branch: Some(2),
        mechanics: UpgradeEffect::AllTowerRangePct(5),
    },
    UpgradeNode {
        name: "Clockwork Gears",
        effect: "+4% tower fire rate",
        detail: "Precision gears speed up reloads across the realm.",
        cost: 12,
        parent: Some(5),
        branch: Some(2),
        mechanics: UpgradeEffect::AllTowerFireRatePct(4),
    },
];

const CHAPEL_TREE: UpgradeTree = UpgradeTree {
    title: "Faith & Sanctuary",
    accent: 0xd1b2e6,
    branches: &CHAPEL_BRANCHES,
    nodes: &CHAPEL_NODES,
};

const ARCHERY_TREE: UpgradeTree = UpgradeTree {
    title: "Sharpshooter's Craft",
    accent: 0xb8d292,
    branches: &ARCHERY_BRANCHES,
    nodes: &ARCHERY_NODES,
};

const TRAINING_TREE: UpgradeTree = UpgradeTree {
    title: "Iron & Discipline",
    accent: 0xe8a570,
    branches: &TRAINING_BRANCHES,
    nodes: &TRAINING_NODES,
};

const WORKSHOP_TREE: UpgradeTree = UpgradeTree {
    title: "Siege & Steam",
    accent: 0x9bc5d6,
    branches: &WORKSHOP_BRANCHES,
    nodes: &WORKSHOP_NODES,
};

const CHAPEL_KINGDOM_TREE: UpgradeTree = UpgradeTree {
    title: "Blessings of the Realm",
    accent: 0xd1b2e6,
    branches: &CHAPEL_KINGDOM_BRANCHES,
    nodes: &CHAPEL_KINGDOM_NODES,
};

const ARCHERY_KINGDOM_TREE: UpgradeTree = UpgradeTree {
    title: "The Royal Hunt",
    accent: 0xb8d292,
    branches: &ARCHERY_KINGDOM_BRANCHES,
    nodes: &ARCHERY_KINGDOM_NODES,
};

const TRAINING_KINGDOM_TREE: UpgradeTree = UpgradeTree {
    title: "Muster of the Realm",
    accent: 0xe8a570,
    branches: &TRAINING_KINGDOM_BRANCHES,
    nodes: &TRAINING_KINGDOM_NODES,
};

const WORKSHOP_KINGDOM_TREE: UpgradeTree = UpgradeTree {
    title: "The Royal Foundry",
    accent: 0x9bc5d6,
    branches: &WORKSHOP_KINGDOM_BRANCHES,
    nodes: &WORKSHOP_KINGDOM_NODES,
};

/// The building's tower-specific tree (the historical one-tree API).
pub fn upgrade_tree(building: CampaignBuilding) -> &'static UpgradeTree {
    upgrade_tree_kind(building, UpgradeTreeKind::Tower)
}

/// One of a building's two independent trees. Every building has its own
/// kingdom tree, stored in `CampaignState::kingdom_masks`.
pub fn upgrade_tree_kind(
    building: CampaignBuilding,
    kind: UpgradeTreeKind,
) -> &'static UpgradeTree {
    match kind {
        UpgradeTreeKind::Tower => match building {
            CampaignBuilding::Chapel => &CHAPEL_TREE,
            CampaignBuilding::ArcheryRange => &ARCHERY_TREE,
            CampaignBuilding::TrainingCamp => &TRAINING_TREE,
            CampaignBuilding::Workshop => &WORKSHOP_TREE,
        },
        UpgradeTreeKind::Kingdom => match building {
            CampaignBuilding::Chapel => &CHAPEL_KINGDOM_TREE,
            CampaignBuilding::ArcheryRange => &ARCHERY_KINGDOM_TREE,
            CampaignBuilding::TrainingCamp => &TRAINING_KINGDOM_TREE,
            CampaignBuilding::Workshop => &WORKSHOP_KINGDOM_TREE,
        },
    }
}

impl UpgradeTree {
    pub fn root(&self) -> &'static UpgradeNode {
        &self.nodes[0]
    }

    pub fn root_cost(&self) -> i32 {
        self.root().cost
    }

    pub fn node(&self, index: usize) -> Option<&'static UpgradeNode> {
        self.nodes.get(index)
    }

    /// Nodes belonging to a branch, in storage order (parents before children).
    pub fn branch_nodes(
        &self,
        branch: usize,
    ) -> impl Iterator<Item = (usize, &'static UpgradeNode)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(_, node)| node.branch == Some(branch))
    }
}

#[derive(Clone, Debug)]
pub struct CampaignState {
    pub currency: i32,
    /// Compatibility view used by the hub: `1` once the building's tower-tree
    /// root node is owned, otherwise `0`.
    pub levels: [u8; 4],
    /// Purchased nodes in each building's tower tree.
    pub upgrade_masks: [u32; 4],
    /// Purchased nodes in each building's unique kingdom tree.
    pub kingdom_masks: [u32; 4],
    pub selected: Option<CampaignBuilding>,
    /// First uncleared campaign level. Once every level is cleared this equals
    /// the level count, which means "campaign complete".
    pub next_level: usize,
    /// Bitmask of cleared campaign levels.
    pub cleared: u32,
    /// Best lives remaining on each cleared level, for replay goals.
    pub best_lives: [u8; 32],
    /// Highest wave cleared on each Endless map.
    pub best_endless: [i32; 8],
}

impl Default for CampaignState {
    fn default() -> Self {
        Self {
            currency: 0,
            levels: [0; 4],
            upgrade_masks: [0; 4],
            kingdom_masks: [0; 4],
            selected: None,
            next_level: 0,
            cleared: 0,
            best_lives: [0; 32],
            best_endless: [0; 8],
        }
    }
}

impl CampaignState {
    /// Wipe all campaign progress. Player preferences live outside this state.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A level is playable when it is the current objective or was cleared.
    pub fn level_unlocked(&self, index: usize) -> bool {
        index == 0 || index <= self.next_level || self.level_cleared(index)
    }

    pub fn level_cleared(&self, index: usize) -> bool {
        index < 32 && self.cleared & (1 << index) != 0
    }

    pub fn campaign_complete(&self, level_count: usize) -> bool {
        level_count > 0 && (0..level_count).all(|index| self.level_cleared(index))
    }

    /// First level that has not been cleared, if any.
    pub fn next_uncleared(&self, level_count: usize) -> Option<usize> {
        (0..level_count).find(|&index| !self.level_cleared(index))
    }

    /// Record a victory. Returns true when this cleared a new level.
    pub fn clear_level(&mut self, index: usize, level_count: usize) -> bool {
        if index >= 32 {
            return false;
        }
        let was_cleared = self.level_cleared(index);
        self.cleared |= 1 << index;
        // The objective is always the first uncleared level, even when the
        // player replays an old battlefield before advancing.
        self.next_level = self
            .next_uncleared(level_count)
            .unwrap_or(level_count)
            .min(32);
        !was_cleared
    }

    /// Remember the best lives result for a cleared level.
    pub fn record_best_lives(&mut self, index: usize, lives: i32) {
        if index >= 32 {
            return;
        }
        let lives = lives.clamp(0, u8::MAX as i32) as u8;
        self.best_lives[index] = self.best_lives[index].max(lives);
    }

    #[cfg(test)]
    pub fn best_lives(&self, index: usize) -> u8 {
        self.best_lives.get(index).copied().unwrap_or(0)
    }

    /// Record the best wave cleared on an Endless map.
    pub fn record_best_endless(&mut self, map: usize, cleared: i32) {
        if let Some(slot) = self.best_endless.get_mut(map) {
            *slot = (*slot).max(cleared);
        }
    }

    pub fn best_endless(&self, map: usize) -> i32 {
        self.best_endless.get(map).copied().unwrap_or(0)
    }

    pub fn level(&self, building: CampaignBuilding) -> u8 {
        self.levels[building.index()]
    }

    #[cfg(test)]
    pub fn is_built(&self, building: CampaignBuilding) -> bool {
        self.level(building) > 0
    }

    #[cfg(test)]
    /// Legacy helper: buy a building's tower-tree root node.
    pub fn upgrade(&mut self, building: CampaignBuilding) -> bool {
        self.purchase_node(building, 0).is_ok()
    }

    pub fn node_purchased_in(
        &self,
        building: CampaignBuilding,
        kind: UpgradeTreeKind,
        node: usize,
    ) -> bool {
        if node >= 32 {
            return false;
        }
        match kind {
            UpgradeTreeKind::Tower => {
                self.upgrade_masks[building.index()] & (1 << node) != 0
                    || node == 0 && self.level(building) > 0
            }
            UpgradeTreeKind::Kingdom => self.kingdom_masks[building.index()] & (1 << node) != 0,
        }
    }

    #[cfg(test)]
    pub fn node_purchased(&self, building: CampaignBuilding, node: usize) -> bool {
        self.node_purchased_in(building, UpgradeTreeKind::Tower, node)
    }

    #[cfg(test)]
    /// True when this building's own kingdom node is owned.
    pub fn kingdom_node_purchased(&self, building: CampaignBuilding, node: usize) -> bool {
        self.node_purchased_in(building, UpgradeTreeKind::Kingdom, node)
    }

    /// True when the node itself is not owned and its prerequisite is satisfied,
    /// regardless of whether the player can currently afford it.
    pub fn node_available_in(
        &self,
        building: CampaignBuilding,
        kind: UpgradeTreeKind,
        node: usize,
    ) -> bool {
        let Some(data) = upgrade_tree_kind(building, kind).node(node) else {
            return false;
        };
        !self.node_purchased_in(building, kind, node)
            && data
                .parent
                .is_none_or(|parent| self.node_purchased_in(building, kind, parent))
    }

    pub fn node_status_in(
        &self,
        building: CampaignBuilding,
        kind: UpgradeTreeKind,
        node: usize,
    ) -> Option<NodeStatus> {
        let tree = upgrade_tree_kind(building, kind);
        let data = tree.node(node)?;
        if self.node_purchased_in(building, kind, node) {
            return Some(NodeStatus::Owned);
        }
        if let Some(parent) = data.parent {
            if !self.node_purchased_in(building, kind, parent) {
                return Some(NodeStatus::Locked {
                    parent: tree.node(parent)?.name,
                });
            }
        }
        if self.currency < data.cost {
            Some(NodeStatus::Unaffordable {
                short: data.cost - self.currency,
            })
        } else {
            Some(NodeStatus::Ready)
        }
    }

    #[cfg(test)]
    pub fn node_status(&self, building: CampaignBuilding, node: usize) -> Option<NodeStatus> {
        self.node_status_in(building, UpgradeTreeKind::Tower, node)
    }

    pub fn purchase_node_in(
        &mut self,
        building: CampaignBuilding,
        kind: UpgradeTreeKind,
        node: usize,
    ) -> Result<(), PurchaseError> {
        let tree = upgrade_tree_kind(building, kind);
        let Some(data) = tree.node(node) else {
            return Err(PurchaseError::RequiresParent("an earlier upgrade"));
        };
        if self.node_purchased_in(building, kind, node) {
            return Err(PurchaseError::AlreadyOwned);
        }
        if let Some(parent) = data.parent {
            if !self.node_purchased_in(building, kind, parent) {
                return Err(PurchaseError::RequiresParent(
                    tree.node(parent)
                        .map_or("an earlier upgrade", |node| node.name),
                ));
            }
        }
        if self.currency < data.cost {
            return Err(PurchaseError::NotEnoughPeasants {
                short: data.cost - self.currency,
            });
        }

        self.currency -= data.cost;
        match kind {
            UpgradeTreeKind::Tower => {
                self.upgrade_masks[building.index()] |= 1 << node;
                if data.parent.is_none() {
                    self.levels[building.index()] = 1;
                }
            }
            UpgradeTreeKind::Kingdom => self.kingdom_masks[building.index()] |= 1 << node,
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn purchase_node(
        &mut self,
        building: CampaignBuilding,
        node: usize,
    ) -> Result<(), PurchaseError> {
        self.purchase_node_in(building, UpgradeTreeKind::Tower, node)
    }

    #[cfg(test)]
    /// Owned nodes and total nodes in a building's tower tree.
    pub fn tree_progress(&self, building: CampaignBuilding) -> (usize, usize) {
        self.tree_progress_in(building, UpgradeTreeKind::Tower)
    }

    pub fn tree_progress_in(
        &self,
        building: CampaignBuilding,
        kind: UpgradeTreeKind,
    ) -> (usize, usize) {
        let tree = upgrade_tree_kind(building, kind);
        let owned = tree
            .nodes
            .iter()
            .enumerate()
            .filter(|(index, _)| self.node_purchased_in(building, kind, *index))
            .count();
        (owned, tree.nodes.len())
    }

    /// Owned nodes and total nodes in one branch.
    pub fn branch_progress_in(
        &self,
        building: CampaignBuilding,
        kind: UpgradeTreeKind,
        branch: usize,
    ) -> (usize, usize) {
        let tree = upgrade_tree_kind(building, kind);
        let mut owned = 0;
        let mut total = 0;
        for (index, _) in tree.branch_nodes(branch) {
            total += 1;
            if self.node_purchased_in(building, kind, index) {
                owned += 1;
            }
        }
        (owned, total)
    }

    #[cfg(test)]
    pub fn branch_progress(&self, building: CampaignBuilding, branch: usize) -> (usize, usize) {
        self.branch_progress_in(building, UpgradeTreeKind::Tower, branch)
    }

    /// Nodes the player can buy right now in one tree.
    pub fn ready_node_count_in(&self, building: CampaignBuilding, kind: UpgradeTreeKind) -> usize {
        let tree = upgrade_tree_kind(building, kind);
        (0..tree.nodes.len())
            .filter(|&node| self.node_status_in(building, kind, node) == Some(NodeStatus::Ready))
            .count()
    }

    /// Ready nodes in both of a building's trees.
    pub fn ready_node_count_all(&self, building: CampaignBuilding) -> usize {
        self.ready_node_count_in(building, UpgradeTreeKind::Tower)
            + self.ready_node_count_in(building, UpgradeTreeKind::Kingdom)
    }

    /// Ready nodes across every tower tree and every building's kingdom tree.
    pub fn ready_upgrade_total(&self) -> usize {
        CampaignBuilding::ALL
            .iter()
            .map(|&building| self.ready_node_count_all(building))
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn has_valid_shape(tree: &UpgradeTree) -> bool {
        let roots: Vec<_> = tree
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.parent.is_none())
            .map(|(index, _)| index)
            .collect();
        if roots.len() != 1 {
            return false;
        }
        let mut reachable = HashSet::from([roots[0]]);
        for (index, node) in tree.nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                if parent >= index || !reachable.contains(&parent) {
                    return false;
                }
                reachable.insert(index);
            }
            if node.cost <= 0 {
                return false;
            }
            if node
                .branch
                .is_some_and(|branch| branch >= tree.branches.len())
            {
                return false;
            }
            if node.mechanics == UpgradeEffect::AllTowerDamagePct(0) {
                return false;
            }
        }
        reachable.len() == tree.nodes.len()
    }

    #[test]
    fn every_tree_is_a_connected_acyclic_outline_with_positive_costs() {
        for building in CampaignBuilding::ALL {
            for kind in UpgradeTreeKind::ALL {
                let tree = upgrade_tree_kind(building, kind);
                assert!(
                    has_valid_shape(tree),
                    "{} {:?} has an invalid tree",
                    building.name(),
                    kind
                );
                assert!(
                    tree.nodes.len() <= 32,
                    "{} {:?} exceeds the mask",
                    building.name(),
                    kind
                );
                assert!(!tree.branches.is_empty());
            }
        }
    }

    #[test]
    fn every_tree_has_unique_node_names() {
        for building in CampaignBuilding::ALL {
            for kind in UpgradeTreeKind::ALL {
                let tree = upgrade_tree_kind(building, kind);
                let names: HashSet<_> = tree.nodes.iter().map(|node| node.name).collect();
                assert_eq!(
                    names.len(),
                    tree.nodes.len(),
                    "{} {:?}",
                    building.name(),
                    kind
                );
            }
        }
    }

    #[test]
    fn tower_trees_differ_in_branches_shape_and_content() {
        let signatures: HashSet<_> = CampaignBuilding::ALL
            .iter()
            .map(|&building| {
                let tree = upgrade_tree(building);
                let branches: Vec<_> = tree.branches.iter().map(|branch| branch.name).collect();
                (branches, tree.nodes.len())
            })
            .collect();
        assert_eq!(signatures.len(), 4);

        let building_kinds: HashSet<_> = CampaignBuilding::ALL
            .iter()
            .map(|&building| building.tower_kind())
            .collect();
        assert_eq!(building_kinds.len(), 4);
    }

    #[test]
    fn kingdom_trees_are_unique_and_purchased_per_building() {
        let mut signatures = HashSet::new();
        for &building in &CampaignBuilding::ALL {
            let tree = upgrade_tree_kind(building, UpgradeTreeKind::Kingdom);
            assert_ne!(tree.nodes.len(), 1);
            signatures.insert((
                tree.title,
                tree.branches
                    .iter()
                    .map(|branch| branch.name)
                    .collect::<Vec<_>>(),
                tree.nodes.iter().map(|node| node.name).collect::<Vec<_>>(),
            ));
        }
        assert_eq!(
            signatures.len(),
            CampaignBuilding::ALL.len(),
            "every building needs its own kingdom tree"
        );

        let mut state = CampaignState {
            currency: 500,
            ..Default::default()
        };
        assert!(state
            .purchase_node_in(CampaignBuilding::Chapel, UpgradeTreeKind::Kingdom, 0)
            .is_ok());
        assert_eq!(state.kingdom_masks[CampaignBuilding::Chapel.index()] & 1, 1);
        assert!(state.kingdom_node_purchased(CampaignBuilding::Chapel, 0));
        assert!(!state.kingdom_node_purchased(CampaignBuilding::Workshop, 0));
        assert!(!state.node_purchased_in(CampaignBuilding::Chapel, UpgradeTreeKind::Tower, 0));
    }

    #[test]
    fn purchases_follow_parents_and_spend_exactly_once() {
        let mut state = CampaignState {
            currency: 200,
            ..Default::default()
        };
        assert_eq!(
            state.purchase_node(CampaignBuilding::Workshop, 1),
            Err(PurchaseError::RequiresParent("Siege Foundry"))
        );
        assert!(state.purchase_node(CampaignBuilding::Workshop, 0).is_ok());
        assert_eq!(state.currency, 193);
        assert!(state.purchase_node(CampaignBuilding::Workshop, 1).is_ok());
        assert_eq!(state.currency, 184);
        assert_eq!(
            state.node_status(CampaignBuilding::Workshop, 1),
            Some(NodeStatus::Owned)
        );
        assert_eq!(
            state.purchase_node(CampaignBuilding::Workshop, 1),
            Err(PurchaseError::AlreadyOwned)
        );
        assert_eq!(state.currency, 184);
    }

    #[test]
    fn insufficient_currency_does_not_change_state() {
        let mut state = CampaignState {
            currency: 1,
            levels: [0; 4],
            ..Default::default()
        };
        assert_eq!(
            state.purchase_node(CampaignBuilding::Workshop, 0),
            Err(PurchaseError::NotEnoughPeasants { short: 6 })
        );
        assert_eq!(state.levels, [0; 4]);
        assert_eq!(state.upgrade_masks, [0; 4]);
        assert_eq!(state.currency, 1);
    }

    #[test]
    fn node_status_reports_locked_ready_and_unaffordable() {
        let mut state = CampaignState {
            currency: 100,
            ..Default::default()
        };
        assert_eq!(
            state.node_status(CampaignBuilding::Chapel, 2),
            Some(NodeStatus::Locked {
                parent: "Morning Prayer"
            })
        );
        assert_eq!(
            state.node_status(CampaignBuilding::Chapel, 1),
            Some(NodeStatus::Locked {
                parent: "Judgement"
            })
        );
        assert_eq!(
            state.node_status(CampaignBuilding::Chapel, 0),
            Some(NodeStatus::Ready)
        );
        assert!(state.purchase_node(CampaignBuilding::Chapel, 0).is_ok());
        assert_eq!(
            state.node_status(CampaignBuilding::Chapel, 4),
            Some(NodeStatus::Ready)
        );
    }

    #[test]
    fn progress_counts_track_owned_nodes_per_tree_and_branch() {
        let mut state = CampaignState {
            currency: 500,
            ..Default::default()
        };
        assert_eq!(state.tree_progress(CampaignBuilding::TrainingCamp), (0, 8));
        assert!(state
            .purchase_node(CampaignBuilding::TrainingCamp, 0)
            .is_ok());
        assert!(state
            .purchase_node(CampaignBuilding::TrainingCamp, 1)
            .is_ok());
        assert_eq!(state.tree_progress(CampaignBuilding::TrainingCamp), (2, 8));
        assert_eq!(
            state.branch_progress(CampaignBuilding::TrainingCamp, 0),
            (1, 2)
        );
        assert!(state
            .purchase_node(CampaignBuilding::TrainingCamp, 2)
            .is_ok());
        assert_eq!(
            state.branch_progress(CampaignBuilding::TrainingCamp, 0),
            (2, 2)
        );
        assert_eq!(
            state.branch_progress(CampaignBuilding::TrainingCamp, 1),
            (0, 3)
        );
    }

    #[test]
    fn legacy_root_upgrade_still_marks_the_building_built() {
        let mut state = CampaignState {
            currency: 100,
            ..Default::default()
        };
        assert!(state.upgrade(CampaignBuilding::Chapel));
        assert_eq!(state.currency, 93);
        assert_eq!(state.level(CampaignBuilding::Chapel), 1);
        assert!(state.is_built(CampaignBuilding::Chapel));
        assert!(!state.upgrade(CampaignBuilding::Chapel));
        assert_eq!(state.currency, 93);
    }

    #[test]
    fn ready_counts_include_every_kingdom_tree() {
        let mut state = CampaignState {
            currency: 100,
            ..Default::default()
        };
        // Four tower roots and four kingdom roots are affordable.
        assert_eq!(state.ready_upgrade_total(), 8);
        assert!(state
            .purchase_node_in(CampaignBuilding::Chapel, UpgradeTreeKind::Kingdom, 0)
            .is_ok());
        // The purchased root is replaced by its three affordable children.
        assert_eq!(state.ready_node_count_all(CampaignBuilding::Chapel), 4);
        assert_eq!(state.ready_upgrade_total(), 10);
    }

    #[test]
    fn economy_bonus_tiers_cost_twice_their_parent() {
        for building in CampaignBuilding::ALL {
            for kind in UpgradeTreeKind::ALL {
                let tree = upgrade_tree_kind(building, kind);
                for node in tree.nodes {
                    let Some(parent) = node.parent.map(|index| tree.nodes[index]) else {
                        continue;
                    };
                    let economy_pair = matches!(
                        (parent.mechanics, node.mechanics),
                        (UpgradeEffect::KillGoldPct(_), UpgradeEffect::KillGoldPct(_))
                            | (
                                UpgradeEffect::TowerUpgradeDiscountPct(_),
                                UpgradeEffect::TowerUpgradeDiscountPct(_)
                            )
                    );
                    if economy_pair {
                        assert_eq!(
                            node.cost,
                            parent.cost * 2,
                            "{} {:?}: {} must cost twice {}",
                            building.name(),
                            kind,
                            node.name,
                            parent.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn archer_piercing_hits_do_at_most_thirty_five_percent_damage() {
        let tree = upgrade_tree(CampaignBuilding::ArcheryRange);
        for node in tree.nodes {
            if let UpgradeEffect::ArcherPierce { damage_pct, .. } = node.mechanics {
                assert!(damage_pct <= 35, "{} hits too hard", node.name);
            }
        }
    }
}
