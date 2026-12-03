//! The hub scene: building facades, night glow, workshop smoke, the
//! gatehouse, ground shadows and the animated wall details.

use crate::campaign::CampaignBuilding;
use crate::data::TILE;
use crate::game::Game;
use crate::gfx::*;
use crate::sprites::SpriteMap;

use super::art::{facade_rise, facade_runs, TEX_SCALE};

pub(super) const WORKSHOP_SMOKE_RISE: i32 = 24;

impl Game {
    pub(in crate::game) fn draw_building_pixels(
        &self,
        fb: &mut Screen,
        building: CampaignBuilding,
        tx: i32,
        ty: i32,
        clip: Clip,
    ) {
        let x = self.ox + tx * TILE;
        let y = self.oy + ty * TILE - facade_rise(building);
        let selected = self.campaign.selected == Some(building);
        let hovered = self.hub_hovered_building() == Some(building);
        // A warm wash reads as lantern light on the whole facade. The selected
        // plot gets the stronger wash; a hovered plot only warms slightly.
        let highlight = if selected {
            0.16
        } else if hovered {
            0.08
        } else {
            0.0
        };

        Self::draw_facade(fb, facade_runs(building, self.night), x, y, highlight, clip);
        self.draw_building_glow(fb, building, x, y, clip);
        if building == CampaignBuilding::Workshop {
            self.draw_workshop_smoke(fb, x, y, clip);
        }
    }

    /// Blit a building's baked texture. Each texture character covers a 2x2
    /// block of logical pixels. Runs are pre-merged horizontally.
    fn draw_facade(
        fb: &mut Screen,
        runs: &[super::art::Run],
        x: i32,
        y: i32,
        highlight: f32,
        clip: Clip,
    ) {
        let step = fb.coord_scale as usize;
        for run in runs {
            let px = x + run.x * TEX_SCALE;
            let py = y + run.y * TEX_SCALE;
            let color = if highlight > 0.0 {
                mix_colors(run.color, 0xf5ca86, highlight)
            } else {
                run.color
            };
            // Step from the run's origin so an odd camera offset cannot make
            // a texture pixel spill into the next output column or row.
            for y in (py..py + TEX_SCALE).step_by(step) {
                for x in (px..px + run.len * TEX_SCALE).step_by(step) {
                    put(fb, x, y, color, clip);
                }
            }
        }
    }

    /// Flickering Chapel candles and the Workshop's nighttime forge glow.
    fn draw_building_glow(
        &self,
        fb: &mut Screen,
        building: CampaignBuilding,
        x: i32,
        y: i32,
        clip: Clip,
    ) {
        let windows: &[(i32, i32)] = match building {
            CampaignBuilding::Chapel => &[(8, 17), (14, 22), (21, 22), (28, 22)],
            CampaignBuilding::Workshop if self.night => &[(24, 20)],
            _ => return,
        };
        for &(wx, wy) in windows {
            let strength = if building == CampaignBuilding::Chapel {
                let phase = wx as f32;
                let flicker = 1.0
                    + 0.30 * (self.t * 4.1 + phase).sin()
                    + 0.16 * (self.t * 9.3 + phase * 1.7).sin();
                flicker * if self.night { 1.05 } else { 1.35 }
            } else {
                1.0
            };
            let cx = x + wx * 2;
            let cy = y + wy * 2;
            for dy in (-6..=6).step_by(2) {
                for dx in (-6..=6).step_by(2) {
                    let d = dx * dx + dy * dy;
                    if d <= 36 {
                        let alpha = strength * (0.10 + 0.12 * (1.0 - d as f32 / 36.0));
                        put_blended(fb, cx + dx, cy + dy, 0xf1ba74, alpha, clip);
                    }
                }
            }
        }
    }

    /// The workshop chimney puffs a slow column of smoke above the roof.
    fn draw_workshop_smoke(&self, fb: &mut Screen, x: i32, y: i32, clip: Clip) {
        let smoke = if self.night { 0x828c9a } else { 0xd0c0a8 };
        for i in 0..4 {
            let phase = (self.t * 0.24 + i as f32 * 0.25).fract();
            let drift = (phase * 5.0 + i as f32 * 1.7).sin() * 5.0;
            let sx = x + 49 + (phase * drift).round() as i32;
            let sy = y + 10 - (phase * WORKSHOP_SMOKE_RISE as f32) as i32;
            let radius = (2.5 + phase * 5.0).round() as i32;
            let alpha = 0.60 * (1.0 - phase * 0.8);
            for dy in (-radius..=radius).step_by(2) {
                for dx in (-radius..=radius).step_by(2) {
                    if dx * dx + dy * dy <= radius * radius {
                        put_blended(fb, sx + dx, sy + dy, smoke, alpha, clip);
                    }
                }
            }
        }
    }

    /// Draw the raised gatehouse around the courtyard exit.
    pub(in crate::game) fn draw_hub_gatehouse(
        &self,
        fb: &mut Screen,
        sprites: &mut SpriteMap,
        clip: Clip,
    ) {
        let (x0, y0, _, _) = self.hub_gatehouse_px();
        let sprite = sprites.get_mut("gatehouse").unwrap();
        let px = sprite.get(0, false, self.night, false);
        let highlight = if self.hub_gate_focused() {
            0.16
        } else if self.hub_gate_hovered() {
            0.08
        } else {
            0.0
        };
        crate::game::draw::blit_sprite_pixels(fb, px, x0, y0, clip, false, |color| {
            if highlight > 0.0 {
                mix_colors(color, 0xf5ca86, highlight)
            } else {
                color
            }
        });
        let pennant = sprites.get_mut("gate_pennant").unwrap();
        for (offset, phase) in [(2, 0), (22, 1)] {
            let frame = (self.t * 4.0) as usize + phase;
            let pixels = pennant.get(frame % pennant.nframes, false, self.night, false);
            crate::game::draw::blit_sprite_pixels(
                fb,
                pixels,
                x0 + offset,
                y0 + 8,
                clip,
                false,
                |c| c,
            );
        }
    }

    /// Soft shadows under the hub buildings. They are drawn before the
    /// y-sorted sprite pass so the facades sit on the ground.
    pub(in crate::game) fn draw_hub_building_shadows(&self, fb: &mut Screen, clip: Clip) {
        for &(building, (tx, ty)) in &self.world.kingdom_buildings {
            let x = self.ox + tx * TILE;
            let y = self.oy + ty * TILE;
            let half_width = super::building_tiles_w(building) * TILE / 2;
            ellipse_shade(fb, x + half_width, y + 43, half_width + 1, 8, 0.86, clip);
        }
    }

    /// Draw the keep and courtyard fountain.
    pub(in crate::game) fn draw_hub_ambient_details(&self, fb: &mut Screen, clip: Clip) {
        // The keep faces the northern edge of the fountain plaza.
        let x = self.ox + 29 * TILE;
        let base = self.oy + 17 * TILE;
        ellipse_shade(fb, x + 56, base - 3, 55, 4, 0.86, clip);
        Self::draw_facade(
            fb,
            super::art::castle_runs(self.night),
            x,
            base - 41 * TEX_SCALE,
            0.0,
            clip,
        );
        self.draw_hub_fountain(fb, clip);
    }
}
