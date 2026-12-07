//! Particles, blood, organs, floating labels, and light sources.

use std::collections::HashMap;

use crate::data::EnemyKind;
use crate::gfx::GlowMask;

// Particle

pub const BLOOD_BURST_COLS: &[u32] = &[0xed6c5b, 0xbb4b42, 0x8b3a3b, 0x5c2b30, 0x302225];
pub const BLOOD_DEEP_COLS: &[u32] = &[0xbb4b42, 0x8b3a3b, 0x5c2b30, 0x302225];
pub const BLOOD_CLOT_COLS: &[u32] = &[0x8b3a3b, 0x663832, 0x482b29, 0x272022];
pub const BLOOD_NECROTIC_COLS: &[u32] =
    &[0x733d43, 0x818b55, 0x64764b, 0x4e603d, 0x374234, 0x282229];
pub const BLOOD_BANSHEE_COLS: &[u32] = &[0xaf4c7d, 0x753e63, 0x482d42, 0x86d8dc, 0x282229];
pub const BLOOD_DRAKE_COLS: &[u32] = &[0xec8b47, 0xed6540, 0xbb4b42, 0x813e34, 0x302225];

pub fn blood_palette(kind: impl Into<Option<EnemyKind>>) -> &'static [u32] {
    match kind.into() {
        Some(EnemyKind::Draugr) => &[
            0x342730, 0x49323b, 0x818b55, 0x64764b, 0x4e603d, 0x6f7845, 0x282229,
        ],
        Some(EnemyKind::Banshee) => &[0x482d42, 0x753e63, 0xaf4c7d, 0x55384c, 0x302432],
        Some(EnemyKind::Drake) => &[0xec6c44, 0xca5744, 0x8b4738, 0x59332d, 0xec8b47],
        _ => &[0xf06e60, 0xbb4b42, 0x8e4641, 0x643935, 0x472d2c],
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
    pub fn pixels(&self, kind: impl Into<Option<EnemyKind>>) -> &'static [(i16, i16, u32)] {
        match kind.into() {
            Some(EnemyKind::Draugr) => match self {
                OrganKind::Heart => &[
                    (0, -1, 0x6f7845),
                    (1, -1, 0x563842),
                    (-1, 0, 0x49323b),
                    (0, 0, 0x563842),
                    (1, 0, 0x342730),
                    (0, 1, 0x374234),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xc3c7ad),
                    (0, 0, 0x86d8dc),
                    (1, 0, 0x64764b),
                    (-1, 1, 0x9da675),
                    (0, 1, 0x4e603d),
                    (1, 1, 0x374234),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0x4e603d),
                    (1, 0, 0xaeb296),
                    (2, 0, 0x9da675),
                    (3, 0, 0x818b55),
                    (1, 1, 0x64764b),
                    (2, 1, 0x374234),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0x6f7845),
                    (1, 0, 0x563842),
                    (2, 0, 0x4e603d),
                    (3, 0, 0x49323b),
                    (0, 1, 0x342730),
                    (1, 1, 0x374234),
                    (2, 1, 0x282229),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0x4e603d),
                    (1, 0, 0x413037),
                    (2, 0, 0x374234),
                    (0, 1, 0x342730),
                    (1, 1, 0x282229),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0x6f7845),
                    (1, 0, 0x4e603d),
                    (2, 0, 0x49323b),
                    (0, 1, 0x282229),
                    (1, 1, 0x374234),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0xaeb296),
                    (1, 0, 0x64764b),
                    (0, 1, 0x9da675),
                    (1, 1, 0x818b55),
                    (0, 2, 0x374234),
                ],
            },
            Some(EnemyKind::Banshee) => match self {
                OrganKind::Heart => &[
                    (0, -1, 0xaf4c7d),
                    (1, -1, 0x753e63),
                    (-1, 0, 0x86d8dc),
                    (0, 0, 0xaf4c7d),
                    (1, 0, 0x482d42),
                    (0, 1, 0x55384c),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xead5f3),
                    (0, 0, 0x3a8a9e),
                    (1, 0, 0xaf4c7d),
                    (-1, 1, 0xa081b3),
                    (0, 1, 0x753e63),
                    (1, 1, 0x482d42),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0x753e63),
                    (1, 0, 0xead5f3),
                    (2, 0, 0x86d8dc),
                    (3, 0, 0x3a8a9e),
                    (1, 1, 0xa081b3),
                    (2, 1, 0x482d42),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0xaf4c7d),
                    (1, 0, 0x753e63),
                    (2, 0, 0x86d8dc),
                    (3, 0, 0x482d42),
                    (0, 1, 0x55384c),
                    (1, 1, 0xaf4c7d),
                    (2, 1, 0x302432),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0xaf4c7d),
                    (1, 0, 0x753e63),
                    (2, 0, 0x86d8dc),
                    (0, 1, 0x482d42),
                    (1, 1, 0x302432),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0x86d8dc),
                    (1, 0, 0xaf4c7d),
                    (2, 0, 0x753e63),
                    (0, 1, 0x482d42),
                    (1, 1, 0x55384c),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0xead5f3),
                    (1, 0, 0x753e63),
                    (0, 1, 0x86d8dc),
                    (1, 1, 0xa081b3),
                    (0, 2, 0x482d42),
                ],
            },
            Some(EnemyKind::Drake) => match self {
                OrganKind::Heart => &[
                    (0, -1, 0xea773f),
                    (1, -1, 0xdc644a),
                    (-1, 0, 0xffaf5b),
                    (0, 0, 0xea773f),
                    (1, 0, 0xb34339),
                    (0, 1, 0x81352e),
                    (1, 1, 0x543328),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xfcd487),
                    (0, 0, 0x101314),
                    (1, 0, 0xdc644a),
                    (-1, 1, 0xf2a04d),
                    (0, 1, 0xdc644a),
                    (1, 1, 0x81352e),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0x81352e),
                    (1, 0, 0x567065),
                    (2, 0, 0x42594f),
                    (3, 0, 0xf38f43),
                    (1, 1, 0x1b241f),
                    (2, 1, 0xdc644a),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0xf2a04d),
                    (1, 0, 0xdc644a),
                    (2, 0, 0xf38f43),
                    (3, 0, 0xb34339),
                    (0, 1, 0x81352e),
                    (1, 1, 0xea773f),
                    (2, 1, 0x543328),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0xdc644a),
                    (1, 0, 0xf38f43),
                    (2, 0, 0xb34339),
                    (0, 1, 0x81352e),
                    (1, 1, 0x543328),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0xffaf5b),
                    (1, 0, 0xdc644a),
                    (2, 0, 0x81352e),
                    (0, 1, 0xea773f),
                    (1, 1, 0x543328),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0x567065),
                    (1, 0, 0xf38f43),
                    (0, 1, 0x2c3b38),
                    (1, 1, 0x42594f),
                    (0, 2, 0x81352e),
                ],
            },
            _ => match self {
                OrganKind::Heart => &[
                    (0, -1, 0xdc644a),
                    (1, -1, 0xb34339),
                    (-1, 0, 0x81352e),
                    (0, 0, 0xdc644a),
                    (1, 0, 0xb34339),
                    (0, 1, 0x81352e),
                    (1, 1, 0x543328),
                ],
                OrganKind::Eyeball => &[
                    (-1, 0, 0xf9ecd1),
                    (0, 0, 0x2d283c),
                    (1, 0, 0xb34339),
                    (-1, 1, 0xd5c8ae),
                    (0, 1, 0xb34339),
                    (1, 1, 0x81352e),
                    (2, 1, 0x543328),
                ],
                OrganKind::RibBone => &[
                    (0, 0, 0xb34339),
                    (1, 0, 0xf9ecd1),
                    (2, 0, 0xf9ecd1),
                    (3, 0, 0xd5c8ae),
                    (1, 1, 0xd5c8ae),
                    (2, 1, 0x81352e),
                ],
                OrganKind::Intestines => &[
                    (0, 0, 0xd888a7),
                    (1, 0, 0xb34339),
                    (2, 0, 0xd888a7),
                    (3, 0, 0xdc644a),
                    (0, 1, 0x81352e),
                    (1, 1, 0xd888a7),
                    (2, 1, 0xb34339),
                    (3, 1, 0x543328),
                ],
                OrganKind::MeatChunk => &[
                    (0, 0, 0xdc644a),
                    (1, 0, 0xb34339),
                    (2, 0, 0x845043),
                    (0, 1, 0x81352e),
                    (1, 1, 0x543328),
                ],
                OrganKind::VisceraBlob => &[
                    (0, 0, 0xd888a7),
                    (1, 0, 0xdc644a),
                    (2, 0, 0xb34339),
                    (0, 1, 0xb34339),
                    (1, 1, 0x81352e),
                    (2, 1, 0x543328),
                ],
                OrganKind::SpineShard => &[
                    (0, 0, 0xf9ecd1),
                    (1, 0, 0xb34339),
                    (0, 1, 0xd5c8ae),
                    (1, 1, 0xf9ecd1),
                    (0, 2, 0x81352e),
                    (1, 2, 0x543328),
                ],
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Organ {
    pub kind: OrganKind,
    pub enemy_kind: Option<EnemyKind>,
    pub spread_scale: f32,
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
    pub background_opacity: f32,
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
