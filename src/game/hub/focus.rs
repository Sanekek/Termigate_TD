//! Hub focus: which plot (or the gate) is selected, arrow-key navigation
//! between plots, camera framing and activation.

use crate::campaign::CampaignBuilding;
use crate::data::TILE;
use crate::game::Game;

use super::art::facade_rise;
use super::{building_tiles_w, BUILDING_HOTKEY_ORDER, BUILDING_TILES_H, GATEHOUSE_H, GATEHOUSE_W};

impl Game {
    /// Frame the walled courtyard when the hub opens. When the whole ring fits
    /// it is centered with a little space beyond the walls. Otherwise, the view puts the
    /// gate at the bottom edge so the exit and the nearest plots stay visible.
    pub fn focus_kingdom(&mut self) {
        let render_cols = self.viewport_cols.saturating_mul(2) as i32;
        let avail_h = self.viewport_rows.saturating_mul(4).saturating_sub(12) as i32;
        let (target_x, target_y) = if let Some((x0, y0, x1, y1)) = self.hub_courtyard_bounds() {
            let width = x1 - x0;
            let height = y1 - y0;
            let x = x0 + width / 2 - render_cols / 2;
            let y = if height <= avail_h {
                y0 + height / 2 - avail_h / 2
            } else {
                // Short terminal: keep the gate and the lower plots in view.
                y1 - avail_h
            };
            (x, y)
        } else {
            let (cx, cy) = self.world.castle;
            (
                cx * TILE + TILE / 2 - render_cols / 2,
                (cy + 1) * TILE - avail_h,
            )
        };
        // Drop the framing one tile lower so the gate sits comfortably above
        // the bottom of the view instead of hugging the edge.
        self.camera = (target_x.max(0), (target_y + TILE).max(0));
        self.layout_camera(self.viewport_cols, self.viewport_rows);
    }

    /// The five places the player can focus in the hub: the gate (`None`) and
    /// the four building plots, with their centers in tile units.
    fn hub_focus_points(&self) -> Vec<(Option<CampaignBuilding>, (f32, f32))> {
        let mut points = vec![(
            None,
            (
                self.world.castle.0 as f32 + 0.5,
                self.world.castle.1 as f32 + 0.5,
            ),
        )];
        for &(building, (tx, ty)) in &self.world.kingdom_buildings {
            points.push((
                Some(building),
                (
                    tx as f32 + building_tiles_w(building) as f32 / 2.0,
                    ty as f32 + BUILDING_TILES_H as f32 / 2.0,
                ),
            ));
        }
        points
    }

    /// True when the gate, rather than a building, is the focused hub target.
    pub fn hub_gate_focused(&self) -> bool {
        self.campaign.selected.is_none()
    }

    /// Move focus to the nearest plot in the requested direction. With the
    /// gate focused this walks into the courtyard; from a building it walks
    /// between neighbours or back toward the gate.
    pub fn navigate_hub(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        self.clear_hub_hover();
        let points = self.hub_focus_points();
        let Some((cx, cy)) = points
            .iter()
            .find(|(building, _)| *building == self.campaign.selected)
            .map(|(_, point)| *point)
        else {
            return;
        };

        let mut best = None;
        let mut best_score = f32::MAX;
        for (building, (x, y)) in points {
            if building == self.campaign.selected {
                continue;
            }
            let vx = x - cx;
            let vy = y - cy;
            let along = vx * dx as f32 + vy * dy as f32;
            if along <= 0.5 {
                continue;
            }
            // Penalise sideways drift so "left" prefers the plot directly to
            // the left over a closer one diagonally across the courtyard.
            let perpendicular = vx * dy as f32 - vy * dx as f32;
            let score = perpendicular * perpendicular * 4.0 + along * along;
            if score < best_score {
                best_score = score;
                best = Some(building);
            }
        }
        if let Some(building) = best {
            self.campaign.selected = building;
            self.reveal_hub_focus();
        }
    }

    /// Minimal camera pan that brings the focused gate or plot into view. On
    /// short terminals the top row of plots is off-screen when the gate is
    /// framed, so arrow-key navigation must follow the focus instead of
    /// silently selecting something the player cannot see.
    fn reveal_hub_focus(&mut self) {
        let Some((x, y, w, h)) = self.hub_focus_world_rect(self.campaign.selected) else {
            return;
        };
        let render_cols = self.viewport_cols.saturating_mul(2) as i32;
        let avail_h = self.viewport_rows.saturating_mul(4).saturating_sub(12) as i32;

        if x < self.camera.0 {
            self.camera.0 = x;
        } else if x + w > self.camera.0 + render_cols {
            self.camera.0 = x + w - render_cols;
        }
        if y < self.camera.1 {
            self.camera.1 = y;
        } else if y + h > self.camera.1 + avail_h {
            self.camera.1 = y + h - avail_h;
        }
        self.layout_camera(self.viewport_cols, self.viewport_rows);
    }

    fn hub_focus_world_rect(
        &self,
        building: Option<CampaignBuilding>,
    ) -> Option<(i32, i32, i32, i32)> {
        match building {
            Some(building) => self
                .world
                .kingdom_buildings
                .iter()
                .find(|(known, _)| *known == building)
                .map(|&(_, (tx, ty))| {
                    (
                        tx * TILE,
                        ty * TILE - facade_rise(building),
                        building_tiles_w(building) * TILE,
                        BUILDING_TILES_H * TILE + facade_rise(building),
                    )
                }),
            None => Some(self.gatehouse_local_rect()),
        }
    }

    /// The gatehouse in map space, without the camera applied.
    fn gatehouse_local_rect(&self) -> (i32, i32, i32, i32) {
        let (cx, cy) = self.world.castle;
        (
            cx * TILE + TILE / 2 - GATEHOUSE_W / 2,
            (cy + 1) * TILE - GATEHOUSE_H,
            GATEHOUSE_W,
            GATEHOUSE_H,
        )
    }

    /// The gatehouse in rendered screen pixels (`GATEHOUSE_W` x `GATEHOUSE_H`),
    /// centred on the gate tile so the exit reads as a landmark.
    pub(in crate::game) fn hub_gatehouse_px(&self) -> (i32, i32, i32, i32) {
        let (x, y, w, h) = self.gatehouse_local_rect();
        (self.ox + x, self.oy + y, w, h)
    }

    /// Enter the battle when the gate is focused, otherwise open the selected
    /// building's upgrade tree. The gate always opens the War Map; it never
    /// launches a run by itself.
    pub fn activate_hub_focus(&mut self) {
        match self.campaign.selected {
            Some(building) => self.open_hub_upgrade_menu(building),
            None => self.open_war_table(),
        }
    }

    /// Select a plot by hotkey (1-4) and bring it into view.
    pub fn focus_hub_building(&mut self, index: usize) {
        if let Some(&building) = BUILDING_HOTKEY_ORDER.get(index) {
            self.clear_hub_hover();
            self.campaign.selected = Some(building);
            self.reveal_hub_focus();
        }
    }

    /// Select the gate by hotkey (G / 0) and bring it into view.
    pub fn focus_hub_gate(&mut self) {
        self.clear_hub_hover();
        self.campaign.selected = None;
        self.reveal_hub_focus();
    }

    /// Jump to the next affordable upgrade across all plots. This is the
    /// one-key answer to "I have peasants, what can I improve?".
    pub fn hub_next_ready_upgrade(&mut self) {
        let start = self
            .campaign
            .selected
            .map(|building| building.index())
            .unwrap_or(3);
        for offset in 1..=CampaignBuilding::ALL.len() {
            let building = CampaignBuilding::ALL[(start + offset) % CampaignBuilding::ALL.len()];
            if self.campaign.ready_node_count_all(building) > 0 {
                self.clear_hub_hover();
                self.campaign.selected = Some(building);
                self.open_hub_upgrade_menu(building);
                return;
            }
        }
        self.say("No affordable upgrade - clear a level for peasants");
    }

    pub fn hub_ready_upgrade_total(&self) -> usize {
        self.campaign.ready_upgrade_total()
    }
}
