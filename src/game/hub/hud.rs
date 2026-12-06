//! The hub HUD: title bar, building nameplates, gate label, the bottom help
//! line, and the screen-space hit rectangles for buildings and the gate.

use std::sync::OnceLock;

use crate::campaign::{upgrade_tree, CampaignBuilding, UpgradeTreeKind};
use crate::data::{TILE, UI_BG, UI_CYAN, UI_DIM, UI_FG, UI_GOLD};
use crate::game::{CellRect, Game};
use crate::gfx::*;
use crate::levels::LEVELS;

use super::art::facade_rise;
use super::{
    building_index, building_tiles_w, HubTarget, BUILDING_TILES_H, NAMEPLATE_BG,
    NAMEPLATE_HOVER_BG, NAMEPLATE_SELECTED_BG,
};

/// Nameplate texts are built once instead of allocating per building per
/// frame.
struct Plate {
    plain: String,
    hovered: String,
    selected: String,
}

fn nameplate_text(building: CampaignBuilding, selected: bool, hovered: bool) -> &'static str {
    static PLATES: OnceLock<Vec<Plate>> = OnceLock::new();
    let plates = PLATES.get_or_init(|| {
        CampaignBuilding::ALL
            .iter()
            .map(|building| {
                let label = building.name().to_uppercase();
                Plate {
                    plain: format!("  {label}  "),
                    hovered: format!("◇ {label} ◇"),
                    selected: format!("◆ {label} ◆"),
                }
            })
            .collect()
    });
    let plate = &plates[building_index(building)];
    if selected {
        &plate.selected
    } else if hovered {
        &plate.hovered
    } else {
        &plate.plain
    }
}

impl Game {
    /// Translate a logical world rectangle into terminal cells, intersecting it
    /// with the viewport. Off-screen items return `None` instead of collapsing
    /// to a phantom click target at the screen edge.
    fn cell_rect_for_world_rect(&self, x: i32, y: i32, w: i32, h: i32) -> Option<CellRect> {
        let cols = self.viewport_cols as i32;
        let rows = self.viewport_rows as i32;
        let x0 = x.div_euclid(2).clamp(0, cols);
        let y0 = y.div_euclid(4).clamp(0, rows);
        let x1 = (x + w).div_euclid(2).clamp(0, cols);
        let y1 = (y + h).div_euclid(4).clamp(0, rows);
        (x0 < x1 && y0 < y1).then_some(CellRect {
            x0: x0 as usize,
            y0: y0 as usize,
            x1: x1 as usize,
            y1: y1 as usize,
        })
    }

    pub fn kingdom_building_rects(&self) -> Vec<(CampaignBuilding, CellRect)> {
        self.world
            .kingdom_buildings
            .iter()
            .filter_map(|&(building, (tx, ty))| {
                self.cell_rect_for_world_rect(
                    self.ox + tx * TILE,
                    self.oy + ty * TILE - facade_rise(building),
                    building_tiles_w(building) * TILE,
                    BUILDING_TILES_H * TILE + facade_rise(building),
                )
                .map(|rect| (building, rect))
            })
            .collect()
    }

    pub fn kingdom_gate_rect(&self) -> Option<CellRect> {
        let (x, y, w, h) = self.hub_gatehouse_px();
        self.cell_rect_for_world_rect(x, y, w, h)
    }

    /// Draw the hub HUD after the scaled scene has been copied to the output.
    pub fn draw_kingdom_ui(&self, fb: &mut Screen) {
        if self.hub_upgrade_menu_open() {
            self.draw_hub_upgrade_menu(fb);
            return;
        }

        fb.text(0, 1, " KINGDOM HUB ", UI_BG, UI_GOLD);
        let mut purchased = 0;
        let mut total = 0;
        for building in CampaignBuilding::ALL {
            for kind in UpgradeTreeKind::ALL {
                let (tree_purchased, tree_total) = self.campaign.tree_progress_in(building, kind);
                purchased += tree_purchased;
                total += tree_total;
            }
        }
        let stats = format!(
            "Peasants {}  Upgrades {purchased}/{total}",
            self.campaign.currency
        );
        fb.text(0, 16, &stats, UI_GOLD, UI_BG);
        let cleared = (0..LEVELS.len())
            .filter(|&index| self.campaign.level_cleared(index))
            .count();
        let progress = format!("Campaign {cleared}/{}", LEVELS.len());
        let fps = self.fps_label();
        let fps_col = fb.cols.saturating_sub(fps.len() + 2);
        let progress_col = fps_col.saturating_sub(progress.len() + 3);
        if progress_col > 16 + stats.len() {
            fb.text(0, progress_col, &progress, UI_CYAN, UI_BG);
        }
        if fps_col > 16 + stats.len() {
            fb.text(0, fps_col, &fps, UI_FG, UI_BG);
        }

        // Row 1 always answers "what do I do next?".
        let gate_line = if self.campaign.campaign_complete(LEVELS.len()) {
            "Campaign complete - open the War Map (M) to replay any battlefield".to_string()
        } else {
            format!(
                "Next march - {}  ·  open the War Map (M) or click the gate",
                self.next_level_title()
            )
        };
        self.hub_text(fb, 1, &gate_line, UI_FG);

        // Row 2: a reward banner or the next useful upgrade.
        let ready = self.hub_ready_upgrade_total();
        let banner = if let Some(text) = self.endless_result_text() {
            text
        } else if let Some(result) = self.last_result.as_ref() {
            if result.campaign_complete {
                format!(
                    "Victory! Campaign complete  ·  +{} peasants  ·  best {} lives",
                    result.reward, result.lives
                )
            } else {
                format!(
                    "Last march: Level {} cleared  ·  +{} peasants  ·  best {} lives{}",
                    result.level + 1,
                    result.reward,
                    result.lives,
                    if result.unlocked.is_some() {
                        "  ·  new battlefield unlocked"
                    } else {
                        ""
                    }
                )
            }
        } else if ready > 0 {
            format!("Affordable upgrades  {ready}")
        } else {
            "Clear a new battlefield or play Endless to earn peasants.".to_string()
        };
        let banner_color =
            if self.endless_result.is_some() || self.last_result.is_some() || ready > 0 {
                UI_GOLD
            } else {
                UI_DIM
            };
        self.hub_text(fb, 2, &banner, banner_color);

        self.draw_hub_nameplates(fb, None);
        self.draw_hub_gate_label(fb);

        let detail_row = self.viewport_rows.saturating_sub(2);
        if let Some(hover) = self.hub_hover_target() {
            let detail = match hover {
                HubTarget::Building(building) => format!(
                    "◇ {} — {} · click opens upgrades",
                    building.name(),
                    building.description()
                ),
                HubTarget::Gate => "◇ Gate — open the War Map and choose a battlefield".to_string(),
            };
            self.hub_text_at(fb, detail_row, 1, &detail, UI_FG);
        } else if let Some(building) = self.campaign.selected {
            let detail = format!(
                "◆ {} — {} · Enter opens the upgrade tree",
                building.name(),
                building.description()
            );
            self.hub_text_at(fb, detail_row, 1, &detail, UI_GOLD);
        } else {
            self.hub_text_at(
                fb,
                detail_row,
                1,
                "◆ WAR MAP — Enter or click the gate to choose a battlefield",
                UI_GOLD,
            );
        }

        if self.toast.1 > 0.0 {
            let toast_row = self.viewport_rows.saturating_sub(3);
            self.hub_text(fb, toast_row, &self.toast.0, UI_GOLD);
        }

        self.draw_nav_bar_with_shortcuts(
            fb,
            &[
                (" 1–4 ", "Building"),
                (" M ", "War Map"),
                (" Enter ", "Open"),
            ],
            &[("1–4", "Plot"), ("M", "War Map"), ("Enter", "Open")],
        );
    }

    /// A readable plate under every visible building. The name and purchase
    /// state are always shown, without requiring the player to click a plot.
    pub(in crate::game) fn draw_hub_nameplates(
        &self,
        fb: &mut Screen,
        only: Option<CampaignBuilding>,
    ) {
        let max_row = self.viewport_rows.saturating_sub(2);
        for &(building, (tx, ty)) in &self.world.kingdom_buildings {
            if only.is_some_and(|selected| selected != building) {
                continue;
            }
            let x = self.ox + tx * TILE;
            let y = self.oy + ty * TILE;
            if x + building_tiles_w(building) * TILE <= 0 || x >= self.viewport_cols as i32 * 2 {
                continue;
            }
            let row = (y + BUILDING_TILES_H * TILE).div_euclid(4);
            // Rows 0-2 hold the persistent HUD, so a plate must never paint
            // over the title or the objective lines when the camera shifts.
            if row < 3 || row as usize >= max_row {
                continue;
            }

            let built = self.campaign.level(building) > 0;
            let cost = upgrade_tree(building).root_cost();
            let ready = self.campaign.ready_node_count_all(building);
            let selected = self.campaign.selected == Some(building);
            let hovered = self.hub_hovered_building() == Some(building);
            let base = nameplate_text(building, selected, hovered);
            let badge = if ready > 0 {
                format!(" ★{ready}")
            } else {
                String::new()
            };
            let plate = format!("{base}{badge}");
            let footprint_cells = building_tiles_w(building) * TILE / 2;
            let width = plate.chars().count().min(footprint_cells as usize);
            let left_cell = x.div_euclid(2);
            let start = left_cell + (footprint_cells - width as i32) / 2;
            let (fg, bg) = if selected {
                (UI_GOLD, NAMEPLATE_SELECTED_BG)
            } else if hovered {
                (0xf4dfa9, NAMEPLATE_HOVER_BG)
            } else if ready > 0 {
                (UI_CYAN, NAMEPLATE_BG)
            } else if built {
                (0xb8d292, NAMEPLATE_BG)
            } else if self.campaign.currency >= cost {
                (UI_GOLD, NAMEPLATE_BG)
            } else {
                (UI_DIM, NAMEPLATE_BG)
            };
            let col = start.max(0) as usize;
            let available = self.viewport_cols.saturating_sub(col);
            let clipped: String = plate
                .chars()
                .skip(start.min(0).unsigned_abs() as usize)
                .take(available)
                .collect();
            if !clipped.trim().is_empty() {
                fb.text(row as usize, col, &clipped, fg, bg);
            }
        }
    }

    /// A signboard centered one terminal row above the gatehouse.
    pub(in crate::game) fn draw_hub_gate_label(&self, fb: &mut Screen) {
        let (x, y, w, _h) = self.hub_gatehouse_px();
        if x + w <= 0 || x >= self.viewport_cols as i32 * 2 {
            return;
        }
        let row = y.div_euclid(4) - 1;
        if row < 3 || row as usize >= self.viewport_rows.saturating_sub(2) {
            return;
        }
        let (label, fg, bg) = if self.hub_gate_focused() {
            ("◆ WAR MAP ◆", UI_GOLD, 0x733b31)
        } else if self.hub_gate_hovered() {
            ("◇ WAR MAP ◇", 0xfae4af, 0x60352d)
        } else {
            ("> WAR MAP <", 0xeed19a, 0x46272b)
        };
        let col = ((x + w / 2).div_euclid(2) - label.chars().count() as i32 / 2).max(0) as usize;
        let available = self.viewport_cols.saturating_sub(col);
        if available == 0 {
            return;
        }
        let text: String = label.chars().take(available).collect();
        fb.text(row as usize, col, &text, fg, bg);
    }

    fn hub_text(&self, fb: &mut Screen, row: usize, text: &str, color: u32) {
        self.hub_text_at(fb, row, 1, text, color);
    }

    fn hub_text_at(&self, fb: &mut Screen, row: usize, col: usize, text: &str, color: u32) {
        if col >= self.viewport_cols {
            return;
        }
        let width = self.viewport_cols.saturating_sub(col);
        let clipped: String = text.chars().take(width).collect();
        fb.text(row, col, &clipped, color, UI_BG);
    }
}
