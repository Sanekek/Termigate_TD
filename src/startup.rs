//! A terminal prompt dissolves into the live courtyard around the fountain.
use crate::data::UI_BG;
use crate::gfx::{mix_colors, HudCorner, Screen, TextCell};
use crate::world::{h2, smooth_noise};

pub const DURATION: std::time::Duration = std::time::Duration::from_secs(2);
pub const HUD_START: f32 = 1.10;
const MAP_READY: f32 = 1.65;

const GRAIN: &[char] = &['·', '·', ':', '.', '░', '╱', '┆', '┘', '─', '▒'];

struct RevealCell {
    seed: u32,
    arrival: f32,
    settle: f32,
}

#[derive(Default)]
pub struct RevealCache {
    seed: u32,
    geometry: Option<(usize, usize, i32, i32)>,
    cells: Vec<RevealCell>,
}

impl RevealCache {
    pub fn randomized() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let seed = {
            use std::hash::{BuildHasher, RandomState};
            RandomState::new().hash_one(()) as u32
        };
        #[cfg(target_arch = "wasm32")]
        let seed = (js_sys::Math::random() * (f64::from(u32::MAX) + 1.0)) as u32;

        Self {
            seed,
            ..Self::default()
        }
    }

    pub fn clear(&mut self) {
        self.geometry = None;
        self.cells = Vec::new();
    }

    fn prepare(&mut self, fb: &Screen, cx: i32, cy: i32) {
        let geometry = (fb.cols, fb.rows, cx, cy);
        if self.geometry == Some(geometry) {
            return;
        }
        self.geometry = Some(geometry);
        self.cells.clear();
        self.cells.reserve(fb.cols * fb.rows);
        let far_x = cx.max(fb.pw as i32 - cx) as f32;
        let far_y = cy.max(fb.ph as i32 - cy) as f32;
        let far = far_x.hypot(far_y).max(1.0);
        // Shift the noise fields while keeping the reveal centered on the fountain.
        let noise_x = (self.seed & 0xffff) as i32;
        let noise_y = (self.seed >> 16) as i32;
        for row in 0..fb.rows {
            let dy = (2 * row) as i32 - cy;
            for col in 0..fb.cols {
                let dx = col as i32 - cx;
                let seed = h2(dx + noise_x, dy + noise_y);
                let grain = seed as f32 / 65535.0;
                // Broad patches share an arrival time, with enough cell jitter
                // to leave pinholes where neighboring pieces have already settled.
                let patch = smooth_noise(
                    dx as f32 / 9.0 + noise_x as f32,
                    dy as f32 / 5.0 + noise_y as f32,
                );
                let radius = (dx as f32).hypot(dy as f32);
                let distance = radius / far;
                let settle = (0.56 + 1.10 * distance + 0.30 * patch + 0.25 * (grain - 0.5))
                    .clamp(0.44, MAP_READY);
                // Start with a few glyphs at the fountain. Let the leading edge
                // vary in speed while giving even early-settling cells a visible lead.
                let arrival = ((radius - 3.0).max(0.0) / far
                    * (1.32 + 0.13 * patch + 0.08 * (grain - 0.5)))
                    .min(settle - 0.20);
                self.cells.push(RevealCell {
                    seed,
                    arrival,
                    settle,
                });
            }
        }
    }
}

/// Apply the reveal to the live courtyard pixels already in the output buffer.
pub fn reveal(fb: &mut Screen, cx: i32, cy: i32, elapsed: f32, cache: &mut RevealCache) {
    if elapsed >= MAP_READY {
        cache.clear();
        return;
    }
    cache.prepare(fb, cx, cy);
    for row in 0..fb.rows {
        for col in 0..fb.cols {
            let RevealCell {
                seed,
                arrival,
                settle,
            } = cache.cells[row * fb.cols + col];
            let remaining = settle - elapsed;
            if remaining <= 0.0 {
                continue;
            }

            let i = 2 * row * fb.cols + col;
            if elapsed < arrival {
                fb.cur[i] = UI_BG;
                fb.cur[i + fb.cols] = UI_BG;
                continue;
            }

            let local = mix_colors(fb.cur[i], fb.cur[i + fb.cols], 0.5);
            let grain = seed as f32 / 65535.0;
            let tick = (elapsed * 10.0 + grain) as i32;
            let noise = h2(seed as i32, tick);
            let mut ch = GRAIN[noise as usize % GRAIN.len()];
            let brightness = 0.85 + 0.025 * (noise % 5) as f32;
            let fg = mix_colors(0, local, brightness);
            let mut bg = UI_BG;
            let shading_time = (0.5 * (settle - arrival)).min(0.34);
            if remaining < shading_time {
                let step = ((1.0 - remaining / shading_time) * 4.0) as usize;
                ch = ['░', '▒', '▓', '▓'][step.min(3)];
                bg = mix_colors(UI_BG, local, 0.12 * step as f32);
            }
            fb.tx.insert(
                (row, col),
                TextCell {
                    ch,
                    fg,
                    bg,
                    bold: false,
                    scene_bg: false,
                    hud_corner: None,
                },
            );
        }
    }

    if elapsed < 0.40 {
        let landing = (cy / 2).max(0);
        let height = landing.min(4);
        let fall = ((elapsed - 0.21) / 0.16).clamp(0.0, 1.0);
        let row = (landing - height + (height as f32 * fall).round() as i32) as usize;
        let col = cx.max(0) as usize;
        if elapsed < 0.21 {
            fb.text(row, col.saturating_sub(2), "$ ", 0xd5cebb, UI_BG);
        }
        let cursor = if (0.09..0.15).contains(&elapsed) {
            " "
        } else {
            "█"
        };
        let ink = if elapsed < 0.21 { 0xd5cebb } else { 0x92d5cd };
        fb.text(row, col, cursor, ink, UI_BG);
    }
}

/// Decode the HUD layer independently of the map's static.
pub fn reveal_hud(hud: &mut Screen, elapsed: f32) {
    let cols = hud.cols;
    hud.hud_bounds.clear();
    hud.tx.retain(|&(row, col), cell| {
        let group_delay = match cell.hud_corner {
            Some(HudCorner::TopLeft | HudCorner::TopRight) => 0.025 * row as f32,
            Some(HudCorner::BottomLeft | HudCorner::BottomRight) => 0.41,
            None => 0.20,
        };
        let seed = h2(col as i32, row as i32);
        let sweep = 0.24 * col as f32 / cols.max(1) as f32;
        let jitter = 0.07 * seed as f32 / 65535.0;
        let age = elapsed - (HUD_START + group_delay + sweep + jitter);
        if age < 0.0 {
            return false;
        }
        if age < 0.13 {
            const SCRAMBLE: [char; 6] = ['▒', '╱', '┆', '░', '/', ':'];
            let tick = (age * 24.0) as usize;
            cell.ch = SCRAMBLE[(seed as usize + tick) % SCRAMBLE.len()];
            cell.fg = mix_colors(cell.fg, 0x7bbcaf, 0.45);
            cell.bg = mix_colors(UI_BG, cell.bg, 0.35 + tick as f32 * 0.18);
        }
        if let Some(corner) = cell.hud_corner {
            hud.hud_bounds.record(corner, row, col, col + 1);
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_changes_the_reveal_and_survives_resize() {
        let mut first = RevealCache {
            seed: 0x1234_5678,
            ..RevealCache::default()
        };
        let mut second = RevealCache {
            seed: 0x8765_4321,
            ..RevealCache::default()
        };
        let mut fb = Screen::new(40, 10);
        fb.cur.fill(0x408040);
        reveal(&mut fb, 20, 10, 0.8, &mut first);
        let original = fb.tx.clone();

        fb.tx.clear();
        fb.cur.fill(0x408040);
        reveal(&mut fb, 20, 10, 0.8, &mut second);
        assert!(fb.tx != original);

        first.prepare(&Screen::new(80, 24), 40, 24);
        fb.tx.clear();
        fb.cur.fill(0x408040);
        reveal(&mut fb, 20, 10, 0.8, &mut first);
        assert!(fb.tx == original);
    }

    #[test]
    fn hud_decodes_over_the_map_and_matches_the_playable_frame() {
        let mut sprites = crate::sprites::load_all();
        for (cols, rows) in [(40, 10), (160, 50)] {
            let mut game = crate::game::Game::new(cols, rows);
            game.open_kingdom();
            game.frame_startup_fountain(cols, rows);
            let mut normal = Screen::new(cols, rows);
            let mut fb = Screen::new(cols, rows);
            let mut cache = RevealCache::default();
            let mut scene = Screen::new_scaled(cols, rows, 2);
            game.draw(&mut normal, &mut scene, &mut sprites);

            game.draw_startup(&mut fb, &mut scene, &mut sprites, 1.37, &mut cache);
            let top = normal
                .tx
                .iter()
                .filter(|((row, _), cell)| *row < 2 && cell.ch.is_alphabetic());
            assert!(top.clone().any(|(pos, cell)| fb.tx.get(pos) == Some(cell)));
            assert!(top
                .clone()
                .any(|(pos, target)| fb.tx.get(pos).is_some_and(|cell| {
                    cell.fg == mix_colors(target.fg, 0x7bbcaf, 0.45) && !cell.ch.is_alphabetic()
                })));
            fb.present(&mut std::io::sink()).unwrap();

            game.draw_startup(&mut fb, &mut scene, &mut sprites, 1.95, &mut cache);
            assert_eq!(fb.cur, normal.cur);
            assert!(fb.tx == normal.tx);
        }
    }

    #[test]
    fn static_resolves_from_the_fountain_and_clears_before_the_hud_finishes() {
        for (cols, rows) in [(40, 10), (160, 50)] {
            let mut fb = Screen::new(cols, rows);
            let mut cache = RevealCache::default();
            let mut courtyard = vec![0; fb.cur.len()];
            for (y, scanline) in courtyard.chunks_mut(cols).enumerate() {
                scanline.fill(if y % 2 == 0 { 0x408040 } else { 0x2080c0 });
            }
            let (cx, cy) = (cols as i32 / 2, rows as i32);
            fb.cur.copy_from_slice(&courtyard);
            reveal(&mut fb, cx, cy, 0.0, &mut cache);
            assert!(GRAIN.contains(&fb.tx[&(rows / 2, cols / 2)].ch));
            assert!(fb.tx.len() < cols * rows / 10);
            for row in [0, rows - 1] {
                for col in [0, cols - 1] {
                    assert!(!fb.tx.contains_key(&(row, col)));
                    let top = 2 * row * cols + col;
                    assert_eq!((fb.cur[top], fb.cur[top + cols]), (UI_BG, UI_BG));
                }
            }

            // Track a far corner from its first glyph through to live terrain.
            let mut glyph_frames = 0;
            for frame in 1..=33 {
                fb.present(&mut std::io::sink()).unwrap();
                fb.cur.copy_from_slice(&courtyard);
                reveal(&mut fb, cx, cy, frame as f32 / 20.0, &mut cache);
                if let Some(cell) = fb.tx.get(&(0, 0)) {
                    let local = mix_colors(courtyard[0], courtyard[cols], 0.5);
                    assert!(
                        (0..5).any(|n| cell.fg == mix_colors(0, local, 0.85 + 0.025 * n as f32))
                    );
                    glyph_frames += 1;
                } else if fb.cur[0] == courtyard[0] {
                    assert!(glyph_frames >= 4);
                    break;
                }
            }
            assert!(glyph_frames >= 4);
            fb.present(&mut std::io::sink()).unwrap();
            fb.cur.copy_from_slice(&courtyard);
            reveal(&mut fb, cx, cy, MAP_READY, &mut cache);
            assert!(fb.tx.is_empty());
            assert_eq!(fb.cur, courtyard);
        }
    }
}
