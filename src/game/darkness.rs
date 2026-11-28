//! Gradual darkening of the wilds beyond the lit parts of a map.

use crate::data::TILE;
use crate::game::Game;
use crate::gfx::{Clip, Screen};

use super::pond::POND_PIXEL;

const FALLOFF_DISTANCE: i32 = 8 * TILE;
const SHADE_DENOMINATOR: u32 = 2 * FALLOFF_DISTANCE as u32;
const POND_SHADE_STEP: i32 = FALLOFF_DISTANCE / 8;

impl Game {
    /// Darken everything outside the hub courtyard rectangle.
    pub(in crate::game) fn draw_hub_darkness(
        &self,
        fb: &mut Screen,
        clip: Clip,
        bounds: (i32, i32, i32, i32),
    ) {
        self.paint_wild_darkness(fb, clip, |wx, wy| rect_distance(bounds, wx, wy));
    }

    /// Darken a battle level's wilds. The castle courtyard and every road tile
    /// stay lit, and the shadow grows with distance from the nearest of them.
    pub(in crate::game) fn draw_battle_darkness(&self, fb: &mut Screen, clip: Clip) {
        let bounds = self.hub_courtyard_bounds();
        let field = &self.world.path_distance;
        let (pw, ph) = (self.world.pw, self.world.ph);
        let has_field = !field.is_empty() && pw > 0 && ph > 0;
        self.paint_wild_darkness(fb, clip, |wx, wy| {
            let castle = bounds.map_or(FALLOFF_DISTANCE, |bounds| rect_distance(bounds, wx, wy));
            if !has_field {
                return castle;
            }
            let x = wx.clamp(0, pw - 1) as usize;
            let y = wy.clamp(0, ph - 1) as usize;
            castle.min(field[y * pw as usize + x] as i32)
        });
    }

    fn paint_wild_darkness(
        &self,
        fb: &mut Screen,
        clip: Clip,
        distance_at: impl Fn(i32, i32) -> i32,
    ) {
        let scale = fb.coord_scale.max(1);
        let pixel = |coord: i32| (coord.max(0) as usize).div_ceil(scale as usize);
        let x_start = pixel(clip.x0);
        let x_end = pixel(clip.x1).min(fb.pw);
        let y_start = pixel(clip.y0);
        let y_end = pixel(clip.y1).min(fb.ph);

        for y in y_start..y_end {
            let wy = y as i32 * scale - self.oy;
            for x in x_start..x_end {
                let wx = x as i32 * scale - self.ox;
                let mut distance = distance_at(wx, wy).clamp(0, FALLOFF_DISTANCE);
                let pixel = &mut fb.cur[y * fb.pw + x];
                if *pixel & POND_PIXEL != 0 {
                    *pixel &= !POND_PIXEL;
                    distance = (distance + POND_SHADE_STEP / 2) / POND_SHADE_STEP * POND_SHADE_STEP;
                }
                if distance == 0 {
                    continue;
                }
                // Half opacity at the maximum distance. The power-of-two
                // denominator gives exactly the original truncated RGB values.
                let light = SHADE_DENOMINATOR - distance as u32;
                let channel = |shift: u32| ((*pixel >> shift) & 255) * light / SHADE_DENOMINATOR;
                *pixel = channel(16) << 16 | channel(8) << 8 | channel(0);
            }
        }
    }
}

fn rect_distance(bounds: (i32, i32, i32, i32), wx: i32, wy: i32) -> i32 {
    let (left, top, right, bottom) = bounds;
    let dx = (left - wx).max(wx - right).clamp(0, FALLOFF_DISTANCE);
    let dy = (top - wy).max(wy - bottom).clamp(0, FALLOFF_DISTANCE);
    if dx == 0 || dy == 0 {
        dx + dy
    } else {
        ((dx * dx + dy * dy) as f32).sqrt() as i32
    }
}
