//! The selected / hovered hub target and the warm in-world cues that show it:
//! a soft ground light pool under the target and slow gold motes above the
//! selected building or gate.
//!
//! Hovering is preview-only. It never changes `campaign.selected`; the HUD
//! uses the hovered target for its bottom-line description while the stronger
//! selected cues stay on the keyboard/click focus.

use crate::campaign::CampaignBuilding;
use crate::data::TILE;
use crate::game::Game;
use crate::gfx::*;

use super::art::facade_rise;
use super::{building_tiles_w, BUILDING_TILES_H};

const SELECT_GLOW: u32 = 0xffbf5e;
const SELECT_CORE: u32 = 0xffe6ad;
const HOVER_GLOW: u32 = 0xffe9b8;
const HOVER_CORE: u32 = 0xfff7d9;
const MOTE: u32 = 0xffd36a;
const MOTE_CORE: u32 = 0xfff3c4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HubTarget {
    Gate,
    Building(CampaignBuilding),
}

impl HubTarget {
    fn from_selection(selected: Option<CampaignBuilding>) -> Self {
        match selected {
            Some(building) => Self::Building(building),
            None => Self::Gate,
        }
    }

    fn seed(self) -> f32 {
        match self {
            Self::Gate => 0.37,
            Self::Building(building) => 0.23 + building.index() as f32 * 1.7,
        }
    }
}

impl Game {
    pub(super) fn hub_selected_target(&self) -> HubTarget {
        HubTarget::from_selection(self.campaign.selected)
    }

    /// The hovered target when it differs from the selection. Hovering the
    /// selected building again should not draw a second, weaker light pool.
    pub(super) fn hub_hover_target(&self) -> Option<HubTarget> {
        self.hub_hover
            .filter(|hover| *hover != self.hub_selected_target())
    }

    pub(crate) fn set_hub_hover_at(&mut self, col: usize, row: usize) {
        let target = self
            .kingdom_building_rects()
            .into_iter()
            .find(|(_, rect)| rect.contains(col, row))
            .map(|(building, _)| HubTarget::Building(building))
            .or_else(|| {
                self.kingdom_gate_rect()
                    .filter(|rect| rect.contains(col, row))
                    .map(|_| HubTarget::Gate)
            });
        self.hub_hover = target;
    }

    pub(crate) fn clear_hub_hover(&mut self) {
        self.hub_hover = None;
    }

    pub(crate) fn hub_hovered_building(&self) -> Option<CampaignBuilding> {
        match self.hub_hover {
            Some(HubTarget::Building(building)) => Some(building),
            _ => None,
        }
    }

    pub(crate) fn hub_gate_hovered(&self) -> bool {
        self.hub_hover == Some(HubTarget::Gate)
    }

    /// The target's footprint in rendered scene pixels.
    fn hub_target_rect(&self, target: HubTarget) -> Option<(i32, i32, i32, i32)> {
        match target {
            HubTarget::Gate => Some(self.hub_gatehouse_px()),
            HubTarget::Building(building) => self
                .world
                .kingdom_buildings
                .iter()
                .find(|(known, _)| *known == building)
                .map(|&(_, (tx, ty))| {
                    (
                        self.ox + tx * TILE,
                        self.oy + ty * TILE - facade_rise(building),
                        building_tiles_w(building) * TILE,
                        BUILDING_TILES_H * TILE + facade_rise(building),
                    )
                }),
        }
    }

    /// A warm pool of light on the ground at the selected target's base, with
    /// a much fainter one under a different hovered target. Called before the
    /// facades are drawn so the light spills out around the building instead
    /// of washing over it.
    pub(in crate::game) fn draw_hub_ground_light(&self, fb: &mut Screen, clip: Clip) {
        if let Some(rect) = self.hub_target_rect(self.hub_selected_target()) {
            let breathe = 0.9 + 0.1 * (self.t * 1.6 + self.hub_selected_target().seed()).sin();
            draw_ground_pool(fb, rect, SELECT_GLOW, 0.30 * breathe, clip);
            draw_ground_pool(fb, rect, SELECT_CORE, 0.16 * breathe, clip);
        }
        if let Some(hover) = self.hub_hover_target() {
            if let Some(rect) = self.hub_target_rect(hover) {
                draw_ground_pool(fb, rect, HOVER_GLOW, 0.18, clip);
                draw_ground_pool(fb, rect, HOVER_CORE, 0.12, clip);
            }
        }
    }

    /// Slow gold motes drifting up around the selected target. Purely derived
    /// from `t` and the target seed, so there is no particle state to update.
    pub(in crate::game) fn draw_hub_selection_motes(&self, fb: &mut Screen, clip: Clip) {
        let target = self.hub_selected_target();
        let Some((x, y, w, h)) = self.hub_target_rect(target) else {
            return;
        };
        let count = match target {
            HubTarget::Gate => 4,
            HubTarget::Building(_) => 7,
        };
        let seed = target.seed();
        let base_y = y + h - 4;
        let travel = h as f32 + 10.0;
        let spread = (w as f32 * 0.30).max(6.0);
        let scale = fb.coord_scale;

        for i in 0..count {
            let phase = (self.t * 0.17 + i as f32 * 0.19 + seed).fract();
            let fade = (phase * std::f32::consts::PI).sin();
            if fade <= 0.02 {
                continue;
            }
            let sway = (seed * 11.0 + i as f32 * 2.4 + phase * 7.0).sin();
            let px = x + w / 2 + (sway * spread).round() as i32;
            let py = base_y - (phase * travel).round() as i32;
            let alpha = 0.72 * fade;
            // A bright 2x2 core with a faint one-pixel halo reads as a mote
            // rather than a single stray pixel.
            put_blended(fb, px, py, MOTE_CORE, alpha, clip);
            put_blended(fb, px + scale, py, MOTE_CORE, alpha * 0.9, clip);
            put_blended(fb, px, py + scale, MOTE_CORE, alpha * 0.75, clip);
            put_blended(fb, px + scale, py + scale, MOTE, alpha * 0.6, clip);
            put_blended(fb, px - scale, py, MOTE, alpha * 0.4, clip);
            put_blended(fb, px, py - scale, MOTE, alpha * 0.4, clip);
        }
    }
}

fn draw_ground_pool(
    fb: &mut Screen,
    rect: (i32, i32, i32, i32),
    color: u32,
    opacity: f32,
    clip: Clip,
) {
    let (x, y, w, h) = rect;
    let cx = x + w / 2;
    // Centre the pool on the base line so it spills onto the ground in front
    // of the building instead of being hidden behind the facade.
    let cy = y + h + 1;
    ellipse_glow(fb, cx, cy, (w / 2 + 6).max(12), 10, color, opacity, clip);
    ellipse_glow(
        fb,
        cx,
        cy - 1,
        (w / 2 - 3).max(7),
        6,
        color,
        opacity * 0.9,
        clip,
    );
}
