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

const CROSSFADE_SECONDS: f32 = 0.08;
const SELECT_GLOW: u32 = 0xf6b665;
const SELECT_CORE: u32 = 0xfae4b1;
const HOVER_GLOW: u32 = 0xf8dfa9;
const HOVER_CORE: u32 = 0xfff0d1;
const MOTE_CORE: u32 = 0xfde8b9;

#[derive(Clone, Copy)]
pub(in crate::game) enum MoteLayer {
    Behind,
    Front,
}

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

#[derive(Clone, Debug)]
pub(in crate::game) struct SelectionFade {
    from: [f32; CampaignBuilding::ALL.len() + 1],
    elapsed: f32,
}

impl SelectionFade {
    fn opacity(fade: Option<&Self>, target: HubTarget, active: Option<HubTarget>) -> f32 {
        let end = if active == Some(target) { 1.0 } else { 0.0 };
        let Some(fade) = fade else {
            return end;
        };
        let start = fade.from[target.index()];
        start + (end - start) * (fade.elapsed / CROSSFADE_SECONDS)
    }
}

impl HubTarget {
    fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::Gate).chain(CampaignBuilding::ALL.map(Self::Building))
    }

    fn index(self) -> usize {
        match self {
            Self::Gate => 0,
            Self::Building(building) => 1 + building.index(),
        }
    }
}

impl Game {
    pub(super) fn hub_selected_target(&self) -> HubTarget {
        HubTarget::from_selection(self.campaign.selected)
    }

    pub(super) fn select_hub_target(&mut self, building: Option<CampaignBuilding>) {
        if self.campaign.selected == building {
            return;
        }
        let mut from = [0.0; CampaignBuilding::ALL.len() + 1];
        for target in HubTarget::all() {
            from[target.index()] = self.hub_selection_opacity(target);
        }
        self.hub_selection_fade = Some(SelectionFade { from, elapsed: 0.0 });
        self.campaign.selected = building;
    }

    pub(in crate::game) fn advance_hub_selection_fade(&mut self, dt: f32) {
        for transition in [&mut self.hub_selection_fade, &mut self.hub_hover_fade] {
            if let Some(fade) = transition {
                fade.elapsed += dt;
                if fade.elapsed >= CROSSFADE_SECONDS {
                    *transition = None;
                }
            }
        }
    }

    pub(super) fn hub_selection_opacity(&self, target: HubTarget) -> f32 {
        SelectionFade::opacity(
            self.hub_selection_fade.as_ref(),
            target,
            Some(self.hub_selected_target()),
        )
    }

    pub(super) fn hub_hover_opacity(&self, target: HubTarget) -> f32 {
        SelectionFade::opacity(
            self.hub_hover_fade.as_ref(),
            target,
            self.hub_hover_target(),
        )
    }

    fn lit_hub_targets(&self) -> impl Iterator<Item = (HubTarget, f32)> + '_ {
        HubTarget::all().filter_map(|target| {
            let opacity = self.hub_selection_opacity(target);
            (opacity > 0.0).then_some((target, opacity))
        })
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
        self.set_hub_hover(target);
    }

    pub(super) fn set_hub_hover(&mut self, target: Option<HubTarget>) {
        if self.hub_hover == target {
            return;
        }
        let mut from = [0.0; CampaignBuilding::ALL.len() + 1];
        for target in HubTarget::all() {
            from[target.index()] = self.hub_hover_opacity(target);
        }
        self.hub_hover_fade = Some(SelectionFade { from, elapsed: 0.0 });
        self.hub_hover = target;
    }

    pub(crate) fn clear_hub_hover(&mut self) {
        self.set_hub_hover(None);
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
        for (target, opacity) in self.lit_hub_targets() {
            let Some(rect) = self.hub_target_rect(target) else {
                continue;
            };
            let breathe = 0.9 + 0.1 * (self.t * 1.6 + target.seed()).sin();
            draw_ground_pool(fb, rect, SELECT_GLOW, 0.30 * breathe * opacity, clip);
            draw_ground_pool(fb, rect, SELECT_CORE, 0.16 * breathe * opacity, clip);
        }
        for target in HubTarget::all() {
            let opacity = self.hub_hover_opacity(target);
            if opacity > 0.0 {
                if let Some(rect) = self.hub_target_rect(target) {
                    draw_ground_pool(fb, rect, HOVER_GLOW, 0.18 * opacity, clip);
                    draw_ground_pool(fb, rect, HOVER_CORE, 0.12 * opacity, clip);
                }
            }
        }
    }

    /// Slow gold motes drifting up around the selected target. Purely derived
    /// from `t` and the target seed, so there is no particle state to update.
    pub(in crate::game) fn draw_hub_selection_motes(
        &self,
        fb: &mut Screen,
        clip: Clip,
        layer: MoteLayer,
    ) {
        for (target, opacity) in self.lit_hub_targets() {
            let Some((x, y, w, h)) = self.hub_target_rect(target) else {
                continue;
            };
            let count = match target {
                HubTarget::Gate => 4,
                HubTarget::Building(_) => 8,
            };
            let seed = target.seed();
            let base_y = y + h - 4;
            let travel = h as f32 + 10.0;
            let spread = (w as f32 * 0.30).max(6.0);
            let first = match layer {
                MoteLayer::Behind => 0,
                MoteLayer::Front => 1,
            };

            for i in (first..count).step_by(2) {
                let phase = (self.t * 0.17 + i as f32 * 0.19 + seed).fract();
                let fade = (phase * std::f32::consts::PI).sin();
                if fade <= 0.02 {
                    continue;
                }
                let sway = (seed * 11.0 + i as f32 * 2.4 + phase * 7.0).sin();
                let px = x + w / 2 + (sway * spread).round() as i32;
                let py = base_y - (phase * travel).round() as i32;
                let alpha = 0.72 * fade * opacity;
                put_blended(fb, px, py, MOTE_CORE, alpha, clip);
            }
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
