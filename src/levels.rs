//! Campaign level registry.
//!
//! Each level pairs a hand-editable tile map with a hand-editable wave file.
//! Both are embedded at build time, so editing either file requires a rebuild.

use std::sync::OnceLock;

use crate::data::EnemyKind;
use crate::waves::WaveSet;

pub struct LevelDef {
    pub name: &'static str,
    /// One-line flavour shown on the War Map.
    pub blurb: &'static str,
    /// 1-5, hand-authored pacing hint for the War Map.
    pub difficulty: u8,
    pub map_src: &'static str,
    pub waves_src: &'static str,
}

pub const LEVELS: &[LevelDef] = &[
    LevelDef {
        name: "The Green Road",
        blurb: "A gentle road through the woods. Learn the wall here.",
        difficulty: 1,
        map_src: include_str!("../levels/level1.txt"),
        waves_src: include_str!("../levels/level1.waves"),
    },
    LevelDef {
        name: "Twin Fords",
        blurb: "Two fords split the horde. Watch both crossings.",
        difficulty: 2,
        map_src: include_str!("../levels/level2.txt"),
        waves_src: include_str!("../levels/level2.waves"),
    },
    LevelDef {
        name: "Broken Crossroads",
        blurb: "Three roads meet beneath the Minotaur's labyrinth.",
        difficulty: 3,
        map_src: include_str!("../levels/level3.txt"),
        waves_src: include_str!("../levels/level3.waves"),
    },
    LevelDef {
        name: "Barrow Road",
        blurb: "Old barrows stir. The dead walk in loose ranks.",
        difficulty: 3,
        map_src: include_str!("../levels/level4.txt"),
        waves_src: include_str!("../levels/level4.waves"),
    },
    LevelDef {
        name: "The Drowned Causeway",
        blurb: "A sinking causeway under a hydra's many heads.",
        difficulty: 4,
        map_src: include_str!("../levels/level5.txt"),
        waves_src: include_str!("../levels/level5.waves"),
    },
    LevelDef {
        name: "Throne of the Lich",
        blurb: "Every road ends at the drowned throne.",
        difficulty: 5,
        map_src: include_str!("../levels/level6.txt"),
        waves_src: include_str!("../levels/level6.waves"),
    },
];

pub fn level(index: usize) -> Option<&'static LevelDef> {
    LEVELS.get(index)
}

/// Facts about a level that can be derived from its wave file. Built once and
/// shared by the War Map, so opening it never re-parses six files.
#[derive(Clone, Debug)]
pub struct LevelSummary {
    pub waves: usize,
    pub enemy_count: u32,
    pub boss: Option<EnemyKind>,
    pub prep: f32,
    /// Distinct enemy kinds, in first-appearance order.
    pub roster: Vec<EnemyKind>,
}

fn build_summary(def: &LevelDef) -> LevelSummary {
    let waves = WaveSet::parse(def.waves_src)
        .unwrap_or_else(|error| panic!("levels/{}.waves: {error}", def.name));
    let mut enemy_count = 0;
    let mut boss = None;
    let mut roster: Vec<EnemyKind> = Vec::new();
    for wave in &waves.waves {
        for group in &wave.groups {
            enemy_count += group.count;
            if group.kind.is_boss() {
                boss = Some(group.kind);
            }
            if !roster.contains(&group.kind) {
                roster.push(group.kind);
            }
        }
    }
    LevelSummary {
        waves: waves.waves.len(),
        enemy_count,
        boss,
        prep: waves.prep,
        roster,
    }
}

fn summaries() -> &'static [LevelSummary] {
    static SUMMARIES: OnceLock<Vec<LevelSummary>> = OnceLock::new();
    SUMMARIES.get_or_init(|| LEVELS.iter().map(build_summary).collect())
}

pub fn summary(index: usize) -> Option<&'static LevelSummary> {
    summaries().get(index)
}
