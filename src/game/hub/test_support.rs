//! Test-only accessors for the upgrade menu. Kept out of the production
//! modules so they do not add noise when working on the real code.

use crate::campaign::UpgradeTreeKind;
use crate::game::{CellRect, Game};

use super::menu_layout::{node_slot, slot_kind, slot_node, HubTreeRow};

impl Game {
    pub fn hub_upgrade_menu_selected(&self) -> Option<usize> {
        self.hub_upgrade_menu.as_ref().map(|menu| menu.selected)
    }

    /// Rect of a tower-tree node. Kingdom nodes use `hub_upgrade_menu_slot_rect`
    /// with `node_slot(UpgradeTreeKind::Kingdom, node)`.
    pub fn hub_upgrade_menu_node_rect(&self, node: usize) -> CellRect {
        self.hub_upgrade_menu_slot_rect(node_slot(UpgradeTreeKind::Tower, node))
    }

    pub fn hub_upgrade_menu_slot_rect(&self, slot: usize) -> CellRect {
        let empty = CellRect {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        };
        let Some(layout) = self.hub_upgrade_layout() else {
            return empty;
        };
        let Some(row) = layout.cache.row_of_slot.get(slot).copied().flatten() else {
            return empty;
        };
        let kind = slot_kind(slot);
        let node = slot_node(slot);
        debug_assert_eq!(layout.cache.rows[row], HubTreeRow::Node(kind, node));
        if row < layout.scroll || row >= layout.scroll + layout.content_height {
            return empty;
        }
        let y = layout.tree_top + row - layout.scroll;
        CellRect {
            x0: layout.panel.x0 + 1,
            y0: y,
            x1: layout.panel.x1.saturating_sub(1),
            y1: y + 1,
        }
    }

    /// The rows reserved for the selected node's description. Tests use this
    /// to prove the tree rows and the detail pane never overlap.
    pub fn hub_upgrade_menu_detail_rect(&self) -> Option<CellRect> {
        let layout = self.hub_upgrade_layout()?;
        let lines = layout.mode.detail_lines();
        if lines == 0 {
            return None;
        }
        Some(CellRect {
            x0: layout.panel.x0 + 1,
            y0: layout.detail_top,
            x1: layout.panel.x1.saturating_sub(1),
            y1: layout.detail_top + lines,
        })
    }
}
