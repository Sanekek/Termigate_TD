//! World-space pond art shared by all camera positions and both lighting modes.
use crate::data::TILE;
use crate::gfx::mix_colors;
use crate::world::{grass_px, h2, smooth_noise, Pond, World};

// Framebuffer tag consumed by the final terrain darkness pass.
pub(super) const POND_PIXEL: u32 = 1 << 24;
pub(super) const WATER_COLORS: [u32; 7] = [
    0x214b57, 0x285b66, 0x306d77, 0x367e86, 0x3e8790, 0x49949d, 0x60a9ad,
];
pub(super) const SAND_COLORS: [u32; 3] = [0x69563e, 0x8d7452, 0xa99065];
// Swatches 1–3 shade the leaf, 4–5 shade the petals, and 6 is pollen.
pub(super) const PAD_COLORS: [u32; 6] =
    [0x304f40, 0x4a7053, 0x708961, 0x915e76, 0xb998a4, 0xb89a60];
pub(super) const LILY_PADS: [[&[u8; 9]; 4]; 4] = [
    [b"..33222..", b"232222221", b"22221....", b".112221.."],
    [b"..33222..", b"....23221", b".22222221", b"...1111.."],
    [b".332..22.", b"3222.2221", b"222212221", b"..11111.."],
    [b"..5.5....", b".2456422.", b"322442221", b".111..11."],
];

const FIRST_SAND: u8 = WATER_COLORS.len() as u8;
pub(super) const SURFACE_COLORS: [u32; WATER_COLORS.len() + SAND_COLORS.len()] = {
    let mut colors = [0; WATER_COLORS.len() + SAND_COLORS.len()];
    let (water, sand) = colors.split_at_mut(WATER_COLORS.len());
    water.copy_from_slice(&WATER_COLORS);
    sand.copy_from_slice(&SAND_COLORS);
    colors
};

pub(super) fn color_value(rgb: u32) -> u32 {
    ((rgb >> 16) & 255) + 2 * ((rgb >> 8) & 255) + (rgb & 255)
}

fn palette_index(color: u32, palette: &[u32]) -> u8 {
    let channels = |rgb: u32| {
        [
            (rgb >> 16) as i32,
            ((rgb >> 8) & 255) as i32,
            (rgb & 255) as i32,
        ]
    };
    let [r, g, b] = channels(color);
    palette
        .iter()
        .enumerate()
        .min_by_key(|&(_, &swatch)| {
            let [sr, sg, sb] = channels(swatch);
            (r - sr).pow(2) + 2 * (g - sg).pow(2) + (b - sb).pow(2)
        })
        .unwrap()
        .0 as u8
}

pub(super) struct Span {
    pub x: i32,
    // Indices into SURFACE_COLORS, with water shades first.
    pub pixels: Vec<u8>,
}

pub(super) const WATER_HZ: f32 = 8.0;
// Allow for the dry bank and the noise that shifts the shoreline.
pub(super) const POND_PADDING: i32 = TILE / 2 + 11;
pub(super) const RIPPLE_PERIOD: u32 = 144;
pub(super) const RIPPLE_TICKS: u32 = 15;
const LAP_TICKS: u32 = 38;
const LAP_PEAK: f32 = 14.0;
const LAP_PERIODS: [u8; 5] = [53, 59, 67, 71, 79];

pub(super) struct LapFrame([u8; LAP_PERIODS.len()]);

impl LapFrame {
    pub fn new(tick: u32) -> Self {
        Self(LAP_PERIODS.map(|period| (tick % u32::from(period)) as u8))
    }
}

pub(super) struct Ripple {
    pub x: i32,
    pub y: i32,
    pub phase: u32,
    pub radius: f32,
}

pub(super) struct BreezeRipples {
    pub x: i32,
    pub y: i32,
    pub phase: usize,
    // Each sample packs a four-bit crest phase and a four-bit edge taper.
    pub samples: Vec<u8>,
}

impl BreezeRipples {
    pub const WIDTH: i32 = 25;
    pub const HEIGHT: i32 = 15;

    fn new(art: &PondArt, x: i32, y: i32, seed: u32) -> Self {
        let x = x - Self::WIDTH / 2;
        let y = y - Self::HEIGHT / 2;
        let skew = (seed % 9) as f32 * 0.15 - 0.6;
        let mut samples = Vec::with_capacity((Self::WIDTH * Self::HEIGHT) as usize);
        for dy in 0..Self::HEIGHT {
            for dx in 0..Self::WIDTH {
                let u = (dx - Self::WIDTH / 2) as f32;
                let v = (dy - Self::HEIGHT / 2) as f32;
                let taper = 1.0 - (u / 12.0).powi(2) - (v / 7.0).powi(2);
                let strength = (taper * 4.0).round() as u8;
                if strength == 0 || !art.is_water(x + dx, y + dy) {
                    samples.push(0);
                    continue;
                }
                // Curved, slightly uneven wavelets pass across the patch.
                let phase = (v * (2.65 + 0.03 * u) + skew * u + u * u * 0.028).round() as i32;
                samples.push(strength << 4 | (phase & 15) as u8);
            }
        }
        Self {
            x,
            y,
            phase: seed as usize % 48,
            samples,
        }
    }
}

fn leads_patch(pond: &Pond, tx: i32, ty: i32, seed: u32, size: i32) -> bool {
    let bx = tx.div_euclid(size) * size;
    let by = ty.div_euclid(size) * size;
    (by..by + size)
        .flat_map(|y| (bx..bx + size).map(move |x| (x, y)))
        .filter(|tile| pond.tiles.contains(tile))
        .all(|(x, y)| (h2(x, y), x, y) >= (seed, tx, ty))
}

struct WashCenter {
    x: f32,
    y: f32,
    radius: f32,
    phase: u8,
    period_index: u8,
}

impl WashCenter {
    fn along(pond: &Pond) -> Vec<Self> {
        let small = pond.tiles.len() <= 2;
        let spacing: f32 = if small { 12.0 } else { 20.0 };
        let mut candidates: Vec<_> = pond
            .shore_edges
            .iter()
            .map(|&(x, y, dx, dy)| {
                let x = x + dx * 0.5;
                let y = y + dy * 0.5;
                (h2((x * 2.0) as i32, (y * 2.0) as i32), x, y)
            })
            .collect();
        candidates.sort_unstable_by_key(|&(seed, x, y)| (seed, (x * 2.0) as i32, (y * 2.0) as i32));
        let mut centers: Vec<Self> = Vec::new();
        for (seed, x, y) in candidates {
            if centers
                .iter()
                .any(|c| (c.x - x).powi(2) + (c.y - y).powi(2) < spacing.powi(2))
            {
                continue;
            }
            let period_index = (seed as usize) % LAP_PERIODS.len();
            let period = LAP_PERIODS[period_index];
            centers.push(Self {
                x,
                y,
                radius: if small { 10.0 } else { 24.0 } + (seed / 7 % 5) as f32,
                period_index: period_index as u8,
                phase: (seed / 31 % period as u32) as u8,
            });
        }
        centers
    }
}

pub(super) struct LapInfluence {
    water: u64,
    interior: u64,
    foam: u64,
    phase: u8,
    period_index: u8,
}

pub(super) struct ShoreLap {
    pub x: i32,
    start: u32,
    end: u32,
    pub water: u8,
    pub foam: u8,
}

impl ShoreLap {
    fn new(
        x: i32,
        y: i32,
        base: u32,
        shore: f32,
        centers: &[WashCenter],
        influences: &mut Vec<LapInfluence>,
    ) -> Option<Self> {
        let (fx, fy) = (x as f32, y as f32);
        let exposure = smooth_noise(fx / 32.0 + 21.0, fy / 32.0);
        let reach = 7.0 + exposure * 1.4;
        let foam_patch = smooth_noise(fx / 13.0 - 12.0, fy / 13.0 + 8.0);
        let start = influences.len() as u32;
        for center in centers {
            let distance_sq = (center.x - fx).powi(2) + (center.y - fy).powi(2);
            if distance_sq >= center.radius.powi(2) {
                continue;
            }
            let taper = ((1.0 - distance_sq.sqrt() / center.radius) / 0.55).min(1.0);
            let reach = reach * taper * taper * (3.0 - 2.0 * taper);
            let mut influence = LapInfluence {
                water: 0,
                interior: 0,
                foam: 0,
                phase: center.phase,
                period_index: center.period_index,
            };
            for tick in 1..LAP_TICKS {
                let age = tick as f32;
                let ebb = (LAP_TICKS as f32 - age) / (LAP_TICKS as f32 - LAP_PEAK);
                let swell = (age / LAP_PEAK).min(ebb);
                let advance = reach * swell * swell * (3.0 - 2.0 * swell);
                let depth = shore + advance - 0.8;
                if depth <= 0.0 {
                    continue;
                }
                let frame = 1 << tick;
                influence.water |= frame;
                if depth >= 1.7 {
                    influence.interior |= frame;
                } else if advance >= 1.9 && (age < 18.0 || foam_patch > (age - 25.0) * 0.06) {
                    // Foam breaks into pockets along the retreating front.
                    influence.foam |= frame;
                }
            }
            if influence.water != 0 {
                influences.push(influence);
            }
        }
        let end = influences.len() as u32;
        if start == end {
            return None;
        }
        let water = palette_index(mix_colors(base, 0x408590, 0.74), &WATER_COLORS[..5]);
        let foam = palette_index(
            mix_colors(WATER_COLORS[water as usize], 0xb3ded4, 0.2),
            &WATER_COLORS,
        );
        Some(Self {
            x,
            start,
            end,
            water,
            foam,
        })
    }

    pub fn index(&self, frame: &LapFrame, influences: &[LapInfluence]) -> Option<u8> {
        let mut wet = false;
        let mut foam = false;
        for influence in &influences[self.start as usize..self.end as usize] {
            let period_index = influence.period_index as usize;
            let period = LAP_PERIODS[period_index];
            let phase = frame.0[period_index] + influence.phase;
            let age = if phase >= period {
                phase - period
            } else {
                phase
            };
            if u32::from(age) >= LAP_TICKS {
                continue;
            }
            let frame = 1 << age;
            if influence.interior & frame != 0 {
                // The other front is submerged under this wash.
                return Some(self.water);
            }
            wet |= influence.water & frame != 0;
            foam |= influence.foam & frame != 0;
        }
        wet.then_some(if foam { self.foam } else { self.water })
    }
}

pub(super) struct PondRow {
    pub spans: Vec<Span>,
    pub laps: Vec<ShoreLap>,
}

pub(super) struct PondArt {
    pub top: i32,
    left: i32,
    mask_stride: usize,
    // One bit per world pixel for ripple and reflection clipping.
    pub water_mask: Vec<u64>,
    pub rows: Vec<PondRow>,
    pub pads: Vec<(i32, i32, u32)>,
    pub lap_influences: Vec<LapInfluence>,
    pub ripples: Vec<Ripple>,
    pub breeze: Vec<BreezeRipples>,
    pub walls: Vec<(i32, i32)>,
    pub decor: Vec<usize>,
}

impl PondArt {
    pub fn new(pond: &Pond, world: &World, hard: &[bool]) -> Self {
        let (left, top, right, bottom) = pond.bounds;
        let mut rows = Vec::new();
        let mut lap_influences = Vec::new();
        let centers = WashCenter::along(pond);
        let top_y = (top - POND_PADDING).max(0);
        let left_x = (left - POND_PADDING).max(0);
        let right_x = (right + POND_PADDING).min(world.pw - 1);
        let mut distances_sq = vec![0.0; (right_x - left_x + 1).max(0) as usize];
        let bottom_y = (bottom + POND_PADDING).min(world.ph - 1);
        let mask_stride = distances_sq.len().div_ceil(64);
        let mut water_mask = vec![0; mask_stride * (bottom_y - top_y + 1).max(0) as usize];
        for y in top_y..=bottom_y {
            let mut laps = Vec::new();
            let mut spans: Vec<Span> = Vec::new();
            shoreline_row(pond, left_x, y, &mut distances_sq);
            for x in left_x..=right_x {
                let inside = pond.tiles.contains(&(x / TILE, y / TILE));
                if !inside && hard[(y * world.pw + x) as usize] {
                    continue;
                }
                let distance = distances_sq[(x - left_x) as usize].sqrt();
                if !inside && distance > POND_PADDING as f32 {
                    continue;
                }
                let shore = distance * if inside { 1.0 } else { -1.0 }
                    + corner_rounding(pond, x, y)
                    + smooth_noise(x as f32 / 9.0, y as f32 / 9.0) * 3.6
                    + smooth_noise(x as f32 / 4.0, y as f32 / 4.0) * 0.5;
                let color = surface_pixel(pond, x, y, shore);
                if (-7.6..=0.8).contains(&shore) {
                    let base = color.map_or_else(|| grass_px(x, y), |i| SURFACE_COLORS[i as usize]);
                    laps.extend(ShoreLap::new(
                        x,
                        y,
                        base,
                        shore,
                        &centers,
                        &mut lap_influences,
                    ));
                }
                let Some(color) = color else {
                    continue;
                };
                if color < FIRST_SAND {
                    let col = (x - left_x) as usize;
                    water_mask[(y - top_y) as usize * mask_stride + col / 64] |= 1 << (col % 64);
                }
                if spans
                    .last()
                    .is_none_or(|s| s.x + s.pixels.len() as i32 != x)
                {
                    spans.push(Span {
                        x,
                        pixels: Vec::new(),
                    });
                }
                spans.last_mut().unwrap().pixels.push(color);
            }
            for span in &mut spans {
                span.pixels.shrink_to_fit();
            }
            laps.shrink_to_fit();
            rows.push(PondRow { spans, laps });
        }
        lap_influences.shrink_to_fit();
        let mut art = Self {
            top: top_y,
            left: left_x,
            mask_stride,
            water_mask,
            rows,
            pads: Vec::new(),
            lap_influences,
            ripples: Vec::new(),
            breeze: Vec::new(),
            walls: world
                .walls
                .iter()
                .copied()
                .filter(|&(x, y)| pond.tiles.contains(&(x, y + 1)))
                .collect(),
            decor: world
                .decor
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    (top - 16..=bottom + 4).contains(&d.ybase)
                        && (left - 16..=right + 16).contains(&d.xcenter)
                })
                .map(|(i, _)| i)
                .collect(),
        };
        for &(tx, ty) in &pond.tiles {
            let seed = h2(tx, ty);
            if pond.tiles.len() >= 9 && seed % 19 == 0 {
                art.pads.push((tx * TILE + 7, ty * TILE + 8, seed));
            }
            if leads_patch(pond, tx, ty, seed, 3) {
                art.breeze.push(BreezeRipples::new(
                    &art,
                    tx * TILE + 6 + (seed / 17 % 5) as i32,
                    ty * TILE + 6 + (seed / 23 % 5) as i32,
                    seed,
                ));
            }
            // One candidate per occupied patch keeps overlapping rings sparse.
            if !leads_patch(pond, tx, ty, seed, 4) {
                continue;
            }
            art.ripples.push(Ripple {
                x: tx * TILE + 6 + (seed % 5) as i32,
                y: ty * TILE + 6 + (seed / 7 % 5) as i32,
                phase: 0,
                radius: if pond.tiles.len() <= 2 {
                    9.0
                } else {
                    14.0 + (seed / 11 % 4) as f32
                },
            });
        }
        art.breeze.sort_by_key(|r| (r.y, r.x));
        art.ripples.sort_by_key(|r| (r.y, r.x));
        let count = art.ripples.len() as u32;
        for (i, ring) in art.ripples.iter_mut().enumerate() {
            // Stagger the rings so the different anchors take turns.
            ring.phase = (RIPPLE_PERIOD - 16 + i as u32 * RIPPLE_PERIOD / count) % RIPPLE_PERIOD;
        }
        art
    }

    pub fn is_water(&self, x: i32, y: i32) -> bool {
        let col = (x - self.left) as usize;
        let row = (y - self.top) as usize;
        row < self.rows.len()
            && col / 64 < self.mask_stride
            && self.water_mask[row * self.mask_stride + col / 64] & (1 << (col % 64)) != 0
    }
}

// Beyond 32 pixels even the maximum shoreline displacement leaves fully deep
// water or plain grass. Each axis-aligned edge only affects this local strip.
fn shoreline_row(pond: &Pond, left: i32, y: i32, distances_sq: &mut [f32]) {
    const REACH: f32 = 32.0;
    distances_sq.fill(REACH * REACH);
    for &(x0, y0, dx, dy) in &pond.shore_edges {
        let x1 = x0 + dx;
        let y1 = y0 + dy;
        let vertical = y as f32 - (y as f32).clamp(y0, y1);
        if vertical.abs() >= REACH {
            continue;
        }
        let start = ((x0 - REACH).ceil() as i32 - left).max(0) as usize;
        let end = ((x1 + REACH).ceil() as i32 - left).max(0) as usize;
        let end = end.min(distances_sq.len());
        if start >= end {
            continue;
        }
        for (offset, nearest) in distances_sq[start..end].iter_mut().enumerate() {
            let x = (left + (start + offset) as i32) as f32;
            let horizontal = x - x.clamp(x0, x1);
            *nearest = nearest.min(horizontal * horizontal + vertical * vertical);
        }
    }
}

fn corner_rounding(pond: &Pond, x: i32, y: i32) -> f32 {
    const RADIUS: f32 = 6.0;
    let tx = (x + TILE / 2) / TILE;
    let ty = (y + TILE / 2) / TILE;
    let dx = (x - tx * TILE) as f32 + 0.5;
    let dy = (y - ty * TILE) as f32 + 0.5;
    if dx.abs() >= RADIUS || dy.abs() >= RADIUS {
        return 0.0;
    }

    let quadrants = [(tx - 1, ty - 1), (tx, ty - 1), (tx - 1, ty), (tx, ty)];
    let wet = quadrants.map(|tile| pond.tiles.contains(&tile));
    let wet_count = wet.iter().filter(|&&value| value).count();
    // Round both points and coves. Opposite wet quadrants are a diagonal
    // contact, so leave the existing shoreline there.
    let (quadrant, sign) = match wet_count {
        1 => (wet.iter().position(|&value| value).unwrap(), 1.0),
        3 => (wet.iter().position(|&value| !value).unwrap(), -1.0),
        _ => return 0.0,
    };
    let u = if quadrant % 2 == 0 { -dx } else { dx };
    let v = if quadrant < 2 { -dy } else { dy };
    let quadrant_distance = |u: f32, v: f32| u.min(v).max(0.0) - u.min(0.0).hypot(v.min(0.0));
    let sharp = quadrant_distance(u, v);
    let rounded = RADIUS + quadrant_distance(u - RADIUS, v - RADIUS);
    let taper = 1.0 - (dx.abs().max(dy.abs()) / RADIUS).powi(3);
    sign * (rounded - sharp) * taper
}

fn surface_pixel(pond: &Pond, x: i32, y: i32, shore: f32) -> Option<u8> {
    let (fx, fy) = (x as f32, y as f32);
    let silt = smooth_noise(fx * 0.19 + 15.0, fy * 0.24 - 21.0);
    let sand = mix_colors(0x8e764f, 0xc2a575, (0.54 + silt * 0.45).clamp(0.0, 1.0));
    if shore <= 0.0 {
        let bank = smooth_noise(fx * 0.11 - 18.0, fy * 0.11 + 42.0);
        let distance = -shore;
        let width = (TILE / 2) as f32 + 1.9 + bank * 3.6 + silt * 0.65;
        if distance >= width {
            return None;
        }
        // Grass takes over in clumps as the bank rises out of the water.
        let patches = 0.7 * smooth_noise(fx * 0.24 + 31.0, fy * 0.24 - 16.0)
            + 0.3 * smooth_noise(fx * 0.51 - 7.0, fy * 0.51 + 24.0);
        let progress = distance / width;
        if progress * progress * 1.8 + patches >= 0.825 {
            return None;
        }
        let wet_earth = mix_colors(0x525b38, sand, (0.31 + bank * 1.45).clamp(0.12, 0.92));
        let dry_sand = mix_colors(wet_earth, sand, ((distance - 1.0) / 5.0).clamp(0.0, 0.75));
        return Some(FIRST_SAND + palette_index(dry_sand, &SAND_COLORS));
    }
    // The bed fades into opaque water, with a broad sky reflection stretching
    // across open water and fine horizontal mottling close to the bank.
    let depth = (shore / 18.0).clamp(0.0, 1.0);
    let mut color = mix_colors(0x67aeb0, 0x204955, depth);
    let bed_visibility = (1.0 - shore / 5.0).max(0.0);
    color = mix_colors(color, sand, bed_visibility * (0.57 + 0.19 * silt));
    let sky = smooth_noise(fx * 0.025 + fy * 0.018, fy * 0.043 + 29.0);
    let shimmer = smooth_noise(fx * 0.09, fy * 0.26 + 17.0);
    color = mix_colors(
        color,
        0x8cc5c7,
        (0.13 + sky * 0.17 + shimmer * 0.065).clamp(0.02, 0.29),
    );
    for &(a, b, north) in &pond.north_edges {
        let dy = y - north;
        if (0..=4).contains(&dy) && (a - 2..=b + 2).contains(&x) {
            color = mix_colors(color, 0x294333, (1.0 - dy as f32 / 5.0) * 0.32);
            break;
        }
    }
    Some(palette_index(color, &WATER_COLORS))
}

#[cfg(test)]
mod tests {
    use super::{corner_rounding, LapFrame, LapInfluence, Pond, ShoreLap, TILE};

    #[test]
    fn pond_rounds_points_and_coves_without_shifting_straight_banks() {
        let point = Pond::new(&[(1, 1)]);
        let cove = Pond::new(&[(1, 0), (0, 1), (1, 1)]);
        let straight = Pond::new(&[(0, 1), (1, 1)]);
        assert!(corner_rounding(&point, TILE, TILE) < -1.5);
        assert!(corner_rounding(&cove, TILE - 1, TILE - 1) > 1.5);
        assert_eq!(corner_rounding(&straight, TILE, TILE), 0.0);
        assert_eq!(corner_rounding(&point, TILE + TILE / 2, TILE), 0.0);
    }

    #[test]
    fn pond_wash_only_shows_foam_at_the_combined_edge() {
        let lap = ShoreLap {
            x: 0,
            start: 0,
            end: 2,
            water: 4,
            foam: 5,
        };
        let influences = [
            LapInfluence {
                water: (1 << 8) | (1 << 9),
                interior: 0,
                foam: (1 << 8) | (1 << 9),
                phase: 0,
                period_index: 0,
            },
            LapInfluence {
                water: 1 << 9,
                interior: 1 << 9,
                foam: 0,
                phase: 0,
                period_index: 1,
            },
        ];
        assert_eq!(lap.index(&LapFrame::new(8), &influences), Some(lap.foam));
        assert_eq!(lap.index(&LapFrame::new(9), &influences), Some(lap.water));
        assert_eq!(lap.index(&LapFrame::new(10), &influences), None);
    }
}
