//! Hub building art: authored textures, palettes and the baked draw lists.
//!
//! The pixel art lives in `art/*.txt`, with one character per 2x2 block of
//! logical pixels. Each texture is parsed once into horizontal runs of one
//! colour for the renderer.
//!
//! The shared palette characters are listed in [`Facade::px`].
//! A character that is not in the palette is reported by `validate_all`
//! (run by the unit tests) instead of crashing the renderer.

use std::sync::OnceLock;

use crate::campaign::CampaignBuilding;
use crate::data::UI_GOLD;
use crate::sprites::night_tint;

pub(super) fn texture_width(building: CampaignBuilding) -> usize {
    (super::building_tiles_w(building) * crate::data::TILE / TEX_SCALE) as usize
}
pub(super) const TEX_H: usize = 24;
pub(super) fn texture_height(building: CampaignBuilding) -> usize {
    match building {
        CampaignBuilding::Chapel => 32,
        _ => TEX_H,
    }
}

pub(super) fn facade_rise(building: CampaignBuilding) -> i32 {
    (texture_height(building) - TEX_H) as i32 * TEX_SCALE
}

/// One texture character covers 2x2 logical pixels.
pub(super) const TEX_SCALE: i32 = 2;

static CHAPEL_TXT: &str = include_str!("art/chapel.txt");
static ARCHERY_RANGE_TXT: &str = include_str!("art/archery_range.txt");
static TRAINING_CAMP_TXT: &str = include_str!("art/training_camp.txt");
static WORKSHOP_TXT: &str = include_str!("art/workshop.txt");

/// What one texture character means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Px {
    Clear,
    Color(u32),
    Unknown,
}

/// A horizontal span of `len` texture pixels of one colour, starting at
/// texture coordinate (`x`, `y`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Run {
    pub x: i32,
    pub y: i32,
    pub len: i32,
    pub color: u32,
}

/// Palette of the hub buildings.
struct Facade {
    txt: &'static str,
    roof: u32,
    roof_light: u32,
    roof_dark: u32,
    wall_light: u32,
    wall: u32,
    wall_dark: u32,
}

impl Facade {
    fn px(&self, ch: u8, night: bool) -> Px {
        let color = match ch {
            b'.' => return Px::Clear,
            b'#' => 0x2a2431,
            b'W' => self.wall_light,
            b'w' => self.wall,
            b'v' => self.wall_dark,
            b'S' => 0xb5b1a6,
            b's' => 0x8c887e,
            b'x' => 0x615e56,
            b'D' => 0x4a3122,
            b'd' => 0x7a5234,
            b'l' => 0xa8794a,
            b'G' => UI_GOLD,
            b'g' => 0xa8842f,
            b'L' if night => return Px::Color(0xf2c66a),
            b'L' => 0x86c7c4,
            b'Y' => 0xd7b35a,
            b'y' => 0xa8842f,
            b'B' => 0xa93434,
            b'b' => 0x772323,
            b'F' => return Px::Color(0xf08c2c),
            b'O' => return Px::Color(0xffd36a),
            b'e' => 0x4c6938,
            b'n' => 0x2f4a26,
            b'u' => 0x3c2f2c,
            b'r' => self.roof,
            b'h' => self.roof_light,
            b'k' => self.roof_dark,
            _ => return Px::Unknown,
        };
        Px::Color(if night { night_tint(color) } else { color })
    }
}

static CHAPEL: Facade = Facade {
    txt: CHAPEL_TXT,
    roof: 0x365e92,
    roof_light: 0x648bb7,
    roof_dark: 0x233c60,
    wall_light: 0xd8ccb0,
    wall: 0xbcaa88,
    wall_dark: 0x8f7d5f,
};

static ARCHERY_RANGE: Facade = Facade {
    txt: ARCHERY_RANGE_TXT,
    roof: 0x6c6335,
    roof_light: 0x8c8146,
    roof_dark: 0x4c4524,
    wall_light: 0xd3c39a,
    wall: 0xb09a6f,
    wall_dark: 0x856e49,
};

static TRAINING_CAMP: Facade = Facade {
    txt: TRAINING_CAMP_TXT,
    roof: 0x773f37,
    roof_light: 0x975a4c,
    roof_dark: 0x512822,
    wall_light: 0xcdbb9a,
    wall: 0xab926c,
    wall_dark: 0x7d6647,
};

static WORKSHOP: Facade = Facade {
    txt: WORKSHOP_TXT,
    roof: 0x445768,
    roof_light: 0x687f89,
    roof_dark: 0x303b4c,
    wall_light: 0xc7bda6,
    wall: 0xae9f83,
    wall_dark: 0x84735e,
};

/// The baked draw list for one building, for day and night.
pub(super) struct BakedFacade {
    day: Vec<Run>,
    night: Vec<Run>,
}

impl BakedFacade {
    fn runs(&self, night: bool) -> &[Run] {
        if night {
            &self.night
        } else {
            &self.day
        }
    }
}

/// Parse one texture into runs. Never fails: shape problems and unknown
/// characters are recorded in `problems` (the unit tests require it to be
/// empty) and the offending pixels are skipped.
fn bake_texture(
    name: &str,
    txt: &str,
    width: usize,
    height: usize,
    px_at: &dyn Fn(usize, usize, u8) -> Px,
    problems: &mut Vec<String>,
) -> Vec<Run> {
    let rows: Vec<&str> = txt.lines().collect();
    if rows.len() != height {
        problems.push(format!("{name}: {} rows, expected {height}", rows.len()));
    }
    let mut runs: Vec<Run> = Vec::new();
    for (y, row) in rows.iter().take(height).enumerate() {
        if row.len() != width || !row.is_ascii() {
            problems.push(format!("{name}: row {y} is not {width} ASCII characters"));
        }
        let mut open: Option<Run> = None;
        for (x, ch) in row.bytes().take(width).enumerate() {
            let color = match px_at(x, y, ch) {
                Px::Color(color) => Some(color),
                Px::Clear => None,
                Px::Unknown => {
                    problems.push(format!(
                        "{name}: unknown palette character {:?} at ({x}, {y})",
                        ch as char
                    ));
                    None
                }
            };
            match (open, color) {
                (Some(run), Some(color)) if run.color == color => {
                    open = Some(Run {
                        len: run.len + 1,
                        ..run
                    });
                }
                (prev, color) => {
                    runs.extend(prev);
                    open = color.map(|color| Run {
                        x: x as i32,
                        y: y as i32,
                        len: 1,
                        color,
                    });
                }
            }
        }
        runs.extend(open);
    }
    runs
}

fn bake_facade(
    building: CampaignBuilding,
    facade: &Facade,
    problems: &mut Vec<String>,
) -> BakedFacade {
    bake_sized(
        building.name(),
        facade,
        texture_width(building),
        texture_height(building),
        problems,
    )
}

fn bake_sized(
    name: &str,
    facade: &Facade,
    width: usize,
    height: usize,
    problems: &mut Vec<String>,
) -> BakedFacade {
    BakedFacade {
        day: bake_texture(
            name,
            facade.txt,
            width,
            height,
            &|_, _, ch| facade.px(ch, false),
            problems,
        ),
        // The day pass already reports unknown characters.
        night: bake_texture(
            name,
            facade.txt,
            width,
            height,
            &|_, _, ch| facade.px(ch, true),
            &mut Vec::new(),
        ),
    }
}

fn bake_castle(problems: &mut Vec<String>) -> BakedFacade {
    let castle = Facade {
        txt: include_str!("art/castle.txt"),
        ..CHAPEL
    };
    bake_sized("Castle", &castle, 56, 46, problems)
}

pub(super) fn castle_runs(night: bool) -> &'static [Run] {
    static CASTLE: OnceLock<BakedFacade> = OnceLock::new();
    CASTLE
        .get_or_init(|| bake_castle(&mut Vec::new()))
        .runs(night)
}

/// Bake every building. Order matches [`slot`].
fn bake_all(problems: &mut Vec<String>) -> [BakedFacade; 4] {
    [
        bake_facade(CampaignBuilding::Chapel, &CHAPEL, problems),
        bake_facade(CampaignBuilding::ArcheryRange, &ARCHERY_RANGE, problems),
        bake_facade(CampaignBuilding::TrainingCamp, &TRAINING_CAMP, problems),
        bake_facade(CampaignBuilding::Workshop, &WORKSHOP, problems),
    ]
}

fn slot(building: CampaignBuilding) -> usize {
    match building {
        CampaignBuilding::Chapel => 0,
        CampaignBuilding::ArcheryRange => 1,
        CampaignBuilding::TrainingCamp => 2,
        CampaignBuilding::Workshop => 3,
    }
}

/// The baked runs for a building; parsed on first use.
pub(super) fn facade_runs(building: CampaignBuilding, night: bool) -> &'static [Run] {
    static BAKED: OnceLock<[BakedFacade; 4]> = OnceLock::new();
    let baked = BAKED.get_or_init(|| {
        let mut problems = Vec::new();
        let baked = bake_all(&mut problems);
        debug_assert!(problems.is_empty(), "hub art problems: {problems:?}");
        baked
    });
    baked[slot(building)].runs(night)
}

/// Every problem found in the hub art; empty when the art is valid.
#[cfg(test)]
pub(super) fn validate_all() -> Vec<String> {
    let mut problems = Vec::new();
    let _ = bake_all(&mut problems);
    let _ = bake_castle(&mut problems);
    problems
}

/// Reference per-pixel colour of a building texture, used by tests to check
/// the baked runs against the original draw loop.
#[cfg(test)]
pub(super) fn reference_pixel(
    building: CampaignBuilding,
    x: usize,
    y: usize,
    night: bool,
) -> Option<u32> {
    let facade = match building {
        CampaignBuilding::Chapel => &CHAPEL,
        CampaignBuilding::ArcheryRange => &ARCHERY_RANGE,
        CampaignBuilding::TrainingCamp => &TRAINING_CAMP,
        CampaignBuilding::Workshop => &WORKSHOP,
    };
    let ch = facade.txt.lines().nth(y)?.as_bytes().get(x).copied()?;
    match facade.px(ch, night) {
        Px::Color(color) => Some(color),
        _ => None,
    }
}
