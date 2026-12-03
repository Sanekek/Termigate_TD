//! A scrollable contact sheet at the battlefield's native sprite scale.
use crate::data::{ORDER, TILE, TORDER};
use crate::gfx::{Clip, Screen};
use crate::sprites::SpriteMap;
use crate::world::grass_px;

use super::draw::blit_sprite_pixels;

// Battle samples one output pixel for every two world coordinates.
const SCALE: i32 = 2;
const GAP: i32 = TILE / SCALE;
const INK: u32 = 0xffedbd;
const DARK: u32 = 0x243421;

#[derive(Default)]
pub struct AssetPreview {
    pub(super) elapsed: f32,
    width: usize,
    grass: Vec<u32>,
    entries: Vec<(&'static str, i32, i32)>,
    headings: Vec<(&'static str, i32)>,
    offset: i32,
    max_offset: i32,
}

impl AssetPreview {
    pub fn scroll(&mut self, direction: i32) {
        self.offset = (self.offset + direction * GAP).clamp(0, self.max_offset);
    }

    fn layout(&mut self, width: usize, sprites: &SpriteMap) {
        self.width = width;
        self.entries.clear();
        self.headings.clear();
        let enemies = ORDER.iter().map(|k| k.sprite_name()).collect();
        let towers = TORDER
            .iter()
            .flat_map(|k| (1..=3).map(|tier| k.sprite_at_level(tier)))
            .collect();
        let defenders = vec!["defender_tier_1", "defender_tier_2", "defender_tier_3"];
        let mut decor: Vec<_> = sprites
            .keys()
            .copied()
            .filter(|name| {
                ![&enemies, &towers, &defenders]
                    .iter()
                    .any(|group| group.contains(name))
            })
            .collect();
        decor.sort_unstable();
        let mut y = 4;
        for (title, names) in [
            ("Enemies", enemies),
            ("Towers", towers),
            ("Barracks defenders", defenders),
            ("Map decor", decor),
        ] {
            self.headings.push((title, y));
            y += 6;
            let mut remaining = names.as_slice();
            while !remaining.is_empty() {
                let mut x = GAP;
                let mut height = 0;
                let mut count = 0;
                for name in remaining {
                    let sp = &sprites[name];
                    if count > 0 && x + sp.w > width as i32 - GAP {
                        break;
                    }
                    x += sp.w + GAP;
                    height = height.max(sp.h);
                    count += 1;
                }
                let (row, rest) = remaining.split_at(count);
                x = GAP;
                for &name in row {
                    let sp = &sprites[name];
                    self.entries.push((name, x, y + height - sp.h));
                    x += sp.w + GAP;
                }
                remaining = rest;
                y += height + GAP;
            }
            y += y % 2;
        }
        self.grass = (0..y)
            .flat_map(|row| (0..width).map(move |col| grass_px(col as i32 * SCALE, row * SCALE)))
            .collect();
    }

    pub(super) fn draw(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        if self.width != fb.pw {
            self.layout(fb.pw, sprites);
        }
        let visible = fb.ph - 2;
        let height = self.grass.len() / self.width;
        self.max_offset = height.saturating_sub(visible) as i32;
        self.offset = self.offset.min(self.max_offset);
        let start = self.offset as usize * self.width;
        for (i, color) in fb.cur.iter_mut().take(visible * self.width).enumerate() {
            *color = self.grass[(start + i) % self.grass.len()];
        }
        let clip = Clip::full(fb.pw, visible);
        for &(name, x, y) in &self.entries {
            let sp = sprites.get_mut(name).unwrap();
            let top = y - self.offset;
            if top < visible as i32 && top + sp.h > 0 {
                let frame = (self.elapsed * 4.0) as usize % sp.nframes;
                blit_sprite_pixels(
                    fb,
                    sp.get(frame, false, false, false),
                    x,
                    top,
                    clip,
                    false,
                    |c| c,
                );
            }
        }
        for &(title, y) in &self.headings {
            let row = y - self.offset;
            if (0..visible as i32).contains(&row) {
                fb.text_bold(row as usize / 2, GAP as usize, title, INK, DARK);
            }
        }
        fb.cur[visible * self.width..].fill(DARK);
        fb.text(
            fb.rows - 1,
            1,
            "Asset preview   ↑/↓ or wheel   Esc Bestiary",
            INK,
            DARK,
        );
    }
}
