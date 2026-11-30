//! Particles, blood, organs, floating labels, and light sources.

use std::collections::HashMap;

use crate::data::EnemyKind;
use crate::gfx::GlowMask;

// Particle

pub const BLOOD_BURST_COLS: &[u32] = &[0xff2a36, 0xd0101c, 0x900812, 0x54030a, 0x240104];
pub const BLOOD_DEEP_COLS: &[u32] = &[0xd0101c, 0x900812, 0x54030a, 0x240104];
pub const BLOOD_CLOT_COLS: &[u32] = &[0x900812, 0x60050c, 0x380306, 0x180102];
pub const BLOOD_NECROTIC_COLS: &[u32] =
    &[0x6e2030, 0x747b52, 0x596642, 0x46512f, 0x303a27, 0x180208];
pub const BLOOD_BANSHEE_COLS: &[u32] = &[0x9c3268, 0x682048, 0x3c102c, 0x62d8e8, 0x180208];
pub const BLOOD_DRAKE_COLS: &[u32] = &[0xff7020, 0xff2010, 0xd0101c, 0x780806, 0x240104];

pub fn blood_palette(kind: EnemyKind) -> &'static [u32] {
    match kind {
        EnemyKind::Draugr => &[
            0x240610, 0x3e0e1e, 0x747b52, 0x596642, 0x46512f, 0x62683c, 0x180208,
        ],
        EnemyKind::Banshee => &[0x3c102c, 0x682048, 0x9c3268, 0x501838, 0x200518],
        EnemyKind::Drake => &[0xff3010, 0xd21c0e, 0x980c06, 0x5a0402, 0xff7020],
        _ => &[0xff2430, 0xd0101c, 0x960a14, 0x62050c, 0x3c0206],
    }
}

pub(in crate::game) fn gore_pixel_visible(x: i32, y: i32, color: u32, dissolve: f32) -> bool {
    let mut hash =
        (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b) ^ color;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb352d);
    hash ^= hash >> 15;
    let threshold = (hash % 1000 + 1) as f32 / 1000.0;
    dissolve < threshold
}

pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub maxlife: f32,
    pub cols: &'static [u32],
    pub grav: f32,
    pub size: i32,
    pub emis: bool,
    pub vertical_bounds: Option<(f32, f32)>,
    pub ground_y: f32,
    pub in_front_at_equal_depth: bool,
}

impl Particle {
    /// Advance the particle and report whether it is still alive.
    pub(super) fn advance(&mut self, dt: f32) -> bool {
        self.life -= dt;
        if self.life <= 0.0 {
            return false;
        }
        self.vy += self.grav * dt;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        if let Some((min_y, max_y)) = self.vertical_bounds {
            if self.y < min_y || self.y > max_y {
                self.y = self.y.clamp(min_y, max_y);
                self.vy = 0.0;
                self.grav = 0.0;
            }
        }
        true
    }
}

// Gore & Viscera

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrganKind {
    Heart,
    Eyeball,
    RibBone,
    Intestines,
    MeatChunk,
    VisceraBlob,
    SpineShard,
}

impl OrganKind {
    pub fn pixels(&self, kind: EnemyKind) -> &'static [(i16, i16, u32)] {
        match kind {
            EnemyKind::Draugr => match self {
                OrganKind::Heart => &[
                    (0, -1, 0x62683c),
                    (1, -1, 0x4a1220),
                    (-1, 0, 0x3e0e1e),
                    (0, 0, 0x4a1220),
                    (1, 0, 0x240610),
                    (0, 1, 0x303a27),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xc8cdb6),
                    (0, 0, 0x62d8e8),
                    (1, 0, 0x596642),
                    (-1, 1, 0x8e9674),
                    (0, 1, 0x46512f),
                    (1, 1, 0x303a27),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0x46512f),
                    (1, 0, 0xb2b49a),
                    (2, 0, 0x8e9674),
                    (3, 0, 0x747b52),
                    (1, 1, 0x596642),
                    (2, 1, 0x303a27),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0x62683c),
                    (1, 0, 0x4a1220),
                    (2, 0, 0x46512f),
                    (3, 0, 0x3e0e1e),
                    (0, 1, 0x240610),
                    (1, 1, 0x303a27),
                    (2, 1, 0x180208),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0x46512f),
                    (1, 0, 0x360c18),
                    (2, 0, 0x303a27),
                    (0, 1, 0x240610),
                    (1, 1, 0x180208),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0x62683c),
                    (1, 0, 0x46512f),
                    (2, 0, 0x3e0e1e),
                    (0, 1, 0x180208),
                    (1, 1, 0x303a27),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0xb2b49a),
                    (1, 0, 0x596642),
                    (0, 1, 0x8e9674),
                    (1, 1, 0x747b52),
                    (0, 2, 0x303a27),
                ],
            },
            EnemyKind::Banshee => match self {
                OrganKind::Heart => &[
                    (0, -1, 0x9c3268),
                    (1, -1, 0x682048),
                    (-1, 0, 0x62d8e8),
                    (0, 0, 0x9c3268),
                    (1, 0, 0x3c102c),
                    (0, 1, 0x501838),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xe0d4ff),
                    (0, 0, 0x2e8fae),
                    (1, 0, 0x9c3268),
                    (-1, 1, 0x9080b0),
                    (0, 1, 0x682048),
                    (1, 1, 0x3c102c),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0x682048),
                    (1, 0, 0xe0d4ff),
                    (2, 0, 0x62d8e8),
                    (3, 0, 0x2e8fae),
                    (1, 1, 0x9080b0),
                    (2, 1, 0x3c102c),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0x9c3268),
                    (1, 0, 0x682048),
                    (2, 0, 0x62d8e8),
                    (3, 0, 0x3c102c),
                    (0, 1, 0x501838),
                    (1, 1, 0x9c3268),
                    (2, 1, 0x200518),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0x9c3268),
                    (1, 0, 0x682048),
                    (2, 0, 0x62d8e8),
                    (0, 1, 0x3c102c),
                    (1, 1, 0x200518),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0x62d8e8),
                    (1, 0, 0x9c3268),
                    (2, 0, 0x682048),
                    (0, 1, 0x3c102c),
                    (1, 1, 0x501838),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0xe0d4ff),
                    (1, 0, 0x682048),
                    (0, 1, 0x62d8e8),
                    (1, 1, 0x9080b0),
                    (0, 2, 0x3c102c),
                ],
            },
            EnemyKind::Drake => match self {
                OrganKind::Heart => &[
                    (0, -1, 0xff5020),
                    (1, -1, 0xd23b2e),
                    (-1, 0, 0xffa030),
                    (0, 0, 0xff5020),
                    (1, 0, 0xac3232),
                    (0, 1, 0x8a2222),
                    (1, 1, 0x522d27),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xffe080),
                    (0, 0, 0x07060a),
                    (1, 0, 0xd23b2e),
                    (-1, 1, 0xf08c2c),
                    (0, 1, 0xd23b2e),
                    (1, 1, 0x8a2222),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0x8a2222),
                    (1, 0, 0x444e48),
                    (2, 0, 0x3c4542),
                    (3, 0, 0xff8020),
                    (1, 1, 0x15111c),
                    (2, 1, 0xd23b2e),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0xf08c2c),
                    (1, 0, 0xd23b2e),
                    (2, 0, 0xff8020),
                    (3, 0, 0xac3232),
                    (0, 1, 0x8a2222),
                    (1, 1, 0xff5020),
                    (2, 1, 0x522d27),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0xd23b2e),
                    (1, 0, 0xff8020),
                    (2, 0, 0xac3232),
                    (0, 1, 0x8a2222),
                    (1, 1, 0x522d27),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0xffa030),
                    (1, 0, 0xd23b2e),
                    (2, 0, 0x8a2222),
                    (0, 1, 0xff5020),
                    (1, 1, 0x522d27),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0x444e48),
                    (1, 0, 0xff8020),
                    (0, 1, 0x293434),
                    (1, 1, 0x3c4542),
                    (0, 2, 0x8a2222),
                ],
            },
            _ => match self {
                OrganKind::Heart => &[
                    (0, -1, 0xd23b2e),
                    (1, -1, 0xac3232),
                    (-1, 0, 0x8a2222),
                    (0, 0, 0xd23b2e),
                    (1, 0, 0xac3232),
                    (0, 1, 0x8a2222),
                    (1, 1, 0x522d27),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xf4f1e8),
                    (0, 0, 0x222034),
                    (1, 0, 0xac3232),
                    (-1, 1, 0xcfd2da),
                    (0, 1, 0xac3232),
                    (1, 1, 0x8a2222),
                    (2, 1, 0x522d27),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0xac3232),
                    (1, 0, 0xf4f1e8),
                    (2, 0, 0xf4f1e8),
                    (3, 0, 0xcfd2da),
                    (1, 1, 0xcfd2da),
                    (2, 1, 0x8a2222),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0xe673a8),
                    (1, 0, 0xac3232),
                    (2, 0, 0xe673a8),
                    (3, 0, 0xd23b2e),
                    (0, 1, 0x8a2222),
                    (1, 1, 0xe673a8),
                    (2, 1, 0xac3232),
                    (3, 1, 0x522d27),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0xd23b2e),
                    (1, 0, 0xac3232),
                    (2, 0, 0x794840),
                    (0, 1, 0x8a2222),
                    (1, 1, 0x522d27),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0xe673a8),
                    (1, 0, 0xd23b2e),
                    (2, 0, 0xac3232),
                    (0, 1, 0xac3232),
                    (1, 1, 0x8a2222),
                    (2, 1, 0x522d27),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0xf4f1e8),
                    (1, 0, 0xac3232),
                    (0, 1, 0xcfd2da),
                    (1, 1, 0xf4f1e8),
                    (0, 2, 0x8a2222),
                    (1, 2, 0x522d27),
                ],
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Organ {
    pub kind: OrganKind,
    pub enemy_kind: EnemyKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub grav: f32,
    pub ground_y: f32,
    pub bounces_left: u8,
    pub landed: bool,
    pub drip_timer: f32,
    pub life: f32,
    pub maxlife: f32,
    pub flip_x: bool,
}

#[derive(Clone, Debug)]
pub struct BloodSplat {
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub color: u32,
    pub age: f32,
    pub max_age: f32,
}

// Float label

pub struct FloatLabel {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: u32,
    pub life: f32,
    pub maxlife: f32,
}

// FX

pub enum Fx {
    Ring {
        x: f32,
        y: f32,
        r0: f32,
        r1: f32,
        /// Vertical squash of the ring. `1.0` draws a circle; catapult
        /// splashes use the same ratio as vertical enemy movement.
        ry_scale: f32,
        cols: Vec<u32>,
        life: f32,
        age: f32,
    },
    Pillar {
        x: f32,
        y: f32,
        cols: Vec<u32>,
        life: f32,
        age: f32,
    },
}

impl Fx {
    pub(in crate::game) fn age_mut(&mut self) -> &mut f32 {
        match self {
            Fx::Ring { age, .. } | Fx::Pillar { age, .. } => age,
        }
    }
    pub(in crate::game) fn life(&self) -> f32 {
        match self {
            Fx::Ring { life, .. } | Fx::Pillar { life, .. } => *life,
        }
    }
}

// Glow mask cache

pub type GlowCache = HashMap<(i32, u32), GlowMask>;

// Light source

pub struct Light {
    pub x: i32,
    pub y: i32,
    pub r: i32,
    pub gid: usize,
    pub it: u32,
}
