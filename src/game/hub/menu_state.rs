//! Upgrade-menu state machine: selection, scrolling, clicking, purchasing.
//! No drawing and no layout math lives here (see `menu_layout` / `menu_draw`).

use crate::campaign::{
    upgrade_tree_kind, CampaignBuilding, NodeStatus, PurchaseError, UpgradeTreeKind,
};
use crate::game::{Game, UPGRADE_FLASH_DURATION};

use super::menu_layout::{
    nearest_visible_node, node_slot, slot_kind, slot_node, tree_cache, HubTreeRow,
};

#[derive(Clone, Debug)]
pub(crate) struct HubUpgradeMenuState {
    pub building: CampaignBuilding,
    /// Flat selection slot: `Tower` nodes are their own index, `Kingdom` nodes
    /// start at 32. See `menu_layout::{node_slot, slot_kind, slot_node}`.
    pub selected: usize,
    pub scroll: usize,
    pub feedback: Option<String>,
    pub feedback_ok: bool,
    pub flash_node: Option<usize>,
    pub flash_until: f32,
    pub failure_flash: Option<(usize, f32, PurchaseError)>,
    /// Node armed by a first click. Hovering must not arm a purchase, so the
    /// first deliberate click on a new node only selects it.
    pub armed: Option<usize>,
}

impl Game {
    pub fn hub_upgrade_menu_open(&self) -> bool {
        self.hub_upgrade_menu.is_some()
    }

    pub fn open_hub_upgrade_menu(&mut self, building: CampaignBuilding) {
        self.clear_hub_hover();
        self.campaign.selected = Some(building);
        let cache = tree_cache(building);
        let selected = cache
            .order
            .iter()
            .copied()
            .find(|&slot| {
                let kind = slot_kind(slot);
                let node = slot_node(slot);
                self.campaign.node_status_in(building, kind, node) == Some(NodeStatus::Ready)
            })
            .or_else(|| {
                cache.order.iter().copied().find(|&slot| {
                    let kind = slot_kind(slot);
                    let node = slot_node(slot);
                    self.campaign.node_available_in(building, kind, node)
                })
            })
            .unwrap_or_else(|| node_slot(UpgradeTreeKind::Tower, 0));
        self.hub_upgrade_menu = Some(HubUpgradeMenuState {
            building,
            selected,
            scroll: 0,
            feedback: None,
            feedback_ok: true,
            flash_node: None,
            flash_until: 0.0,
            failure_flash: None,
            armed: None,
        });
        self.hub_upgrade_menu_ensure_visible();
    }

    pub fn close_hub_upgrade_menu(&mut self) {
        self.hub_upgrade_menu = None;
    }

    pub(super) fn hub_upgrade_menu_ensure_visible(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let (building, selected, mut scroll) = (menu.building, menu.selected, menu.scroll);
        let layout = self.hub_upgrade_layout_for(building, scroll);
        if layout.content_height == 0 {
            return;
        }
        let Some(row) = layout.cache.row_of_slot.get(selected).copied().flatten() else {
            return;
        };
        if row < scroll {
            scroll = row;
        } else if row >= scroll + layout.content_height {
            scroll = row + 1 - layout.content_height;
        }
        let max_scroll = layout
            .cache
            .rows
            .len()
            .saturating_sub(layout.content_height);
        scroll = scroll.min(max_scroll);
        if let Some(menu) = self.hub_upgrade_menu.as_mut() {
            menu.scroll = scroll;
        }
    }

    // Selection

    fn hub_menu_has_node(&self, slot: usize) -> bool {
        self.hub_upgrade_menu.as_ref().is_some_and(|menu| {
            let kind = slot_kind(slot);
            let node = slot_node(slot);
            node < upgrade_tree_kind(menu.building, kind).nodes.len()
        })
    }

    /// Point the selection at `slot`, dropping stale feedback. `armed` is the
    /// node a following click may purchase, if any.
    fn hub_menu_select(&mut self, slot: usize, armed: Option<usize>) {
        if let Some(menu) = self.hub_upgrade_menu.as_mut() {
            menu.selected = slot;
            menu.feedback = None;
            menu.armed = armed;
        }
    }

    pub fn hub_upgrade_menu_set_selected(&mut self, slot: usize) {
        if !self.hub_menu_has_node(slot) {
            return;
        }
        self.hub_menu_select(slot, None);
        self.hub_upgrade_menu_ensure_visible();
    }

    /// Hovering previews a node in the detail pane without arming a purchase.
    pub fn hub_upgrade_menu_hover(&mut self, slot: usize) {
        let already_selected = self
            .hub_upgrade_menu
            .as_ref()
            .is_none_or(|menu| menu.selected == slot);
        if already_selected || !self.hub_menu_has_node(slot) {
            return;
        }
        self.hub_menu_select(slot, None);
        self.hub_upgrade_menu_ensure_visible();
    }

    /// One mouse click. The first click on a node selects it; clicking the
    /// already-armed node performs the purchase.
    pub fn hub_upgrade_menu_click(&mut self, slot: usize) {
        if !self.hub_menu_has_node(slot) {
            return;
        }
        let armed = self.hub_upgrade_menu.as_ref().and_then(|menu| menu.armed);
        if armed == Some(slot) {
            self.hub_upgrade_menu_confirm();
        } else {
            self.hub_menu_select(slot, Some(slot));
            self.hub_upgrade_menu_ensure_visible();
        }
    }

    // Navigation

    pub fn hub_upgrade_menu_move(&mut self, delta: i32) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let selected = menu.selected;
        let cache = tree_cache(menu.building);
        if cache.order.is_empty() {
            return;
        }
        let position = cache
            .order_pos
            .get(selected)
            .copied()
            .flatten()
            .unwrap_or(0) as i32;
        let next = (position + delta).clamp(0, cache.order.len() as i32 - 1) as usize;
        self.hub_upgrade_menu_set_selected(cache.order[next]);
    }

    /// Mouse-wheel scroll. When the selection scrolls out of view it is moved
    /// to the nearest visible node (the edge it left through).
    pub fn hub_upgrade_menu_scroll(&mut self, delta: i32) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let (building, selected, current) = (menu.building, menu.selected, menu.scroll);
        let layout = self.hub_upgrade_layout_for(building, current);
        if layout.content_height == 0 {
            return;
        }
        let rows = &layout.cache.rows;
        let max_scroll = rows.len().saturating_sub(layout.content_height);
        let scroll = (current as i32 + delta).clamp(0, max_scroll as i32) as usize;
        if let Some(menu) = self.hub_upgrade_menu.as_mut() {
            menu.scroll = scroll;
        }

        let visible = scroll..scroll + layout.content_height;
        let selected_row = layout.cache.row_of_slot.get(selected).copied().flatten();
        if selected_row.is_some_and(|row| visible.contains(&row)) {
            return;
        }
        if let Some(slot) = nearest_visible_node(rows, visible, delta > 0) {
            self.hub_menu_select(slot, None);
        }
    }

    /// Page up/down: move by as many nodes as one screenful shows. Branch and
    /// section headers take a row but cannot be selected, so rows != nodes.
    pub fn hub_upgrade_menu_page(&mut self, delta: i32) {
        let Some(layout) = self.hub_upgrade_layout() else {
            return;
        };
        let rows = &layout.cache.rows;
        let end = (layout.scroll + layout.content_height).min(rows.len());
        let start = layout.scroll.min(end);
        let nodes_per_page = rows[start..end]
            .iter()
            .filter(|row| matches!(row, HubTreeRow::Node(..)))
            .count()
            .max(1) as i32;
        self.hub_upgrade_menu_move(delta * nodes_per_page);
    }

    pub fn hub_upgrade_menu_first(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        if let Some(&slot) = tree_cache(menu.building).order.first() {
            self.hub_upgrade_menu_set_selected(slot);
        }
    }

    pub fn hub_upgrade_menu_last(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        if let Some(&slot) = tree_cache(menu.building).order.last() {
            self.hub_upgrade_menu_set_selected(slot);
        }
    }

    pub fn hub_upgrade_menu_parent(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let kind = slot_kind(menu.selected);
        let node = slot_node(menu.selected);
        if let Some(parent) = upgrade_tree_kind(menu.building, kind)
            .node(node)
            .and_then(|node| node.parent)
        {
            self.hub_upgrade_menu_set_selected(node_slot(kind, parent));
        }
    }

    pub fn hub_upgrade_menu_child(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let child = tree_cache(menu.building)
            .first_child
            .get(menu.selected)
            .copied()
            .flatten();
        if let Some(child) = child {
            self.hub_upgrade_menu_set_selected(child);
        }
    }

    /// Jump to the next node that is ready to buy across both trees.
    pub fn hub_upgrade_menu_next_ready(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let (building, selected) = (menu.building, menu.selected);
        let cache = tree_cache(building);
        let start = cache
            .order_pos
            .get(selected)
            .copied()
            .flatten()
            .unwrap_or(0);
        for step in 1..=cache.order.len() {
            let slot = cache.order[(start + step) % cache.order.len()];
            let kind = slot_kind(slot);
            let node = slot_node(slot);
            if self.campaign.node_status_in(building, kind, node) == Some(NodeStatus::Ready) {
                self.hub_upgrade_menu_set_selected(slot);
                return;
            }
        }
    }

    pub fn hub_upgrade_menu_back(&mut self) {
        self.close_hub_upgrade_menu();
    }

    pub fn hub_upgrade_menu_confirm(&mut self) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let building = menu.building;
        let kind = slot_kind(menu.selected);
        let node_index = slot_node(menu.selected);
        let Some(node) = upgrade_tree_kind(building, kind).node(node_index) else {
            return;
        };
        let name = node.name;
        match self.campaign.purchase_node_in(building, kind, node_index) {
            Ok(()) => {
                let message = format!("✓ Unlocked — {name}");
                let flash_until = self.t + 0.9;
                if let Some(menu) = self.hub_upgrade_menu.as_mut() {
                    menu.feedback = Some(message.clone());
                    menu.feedback_ok = true;
                    menu.flash_node = Some(menu.selected);
                    menu.flash_until = flash_until;
                    menu.armed = None;
                }
                self.say(&message);
                self.hub_upgrade_menu_ensure_visible();
                self.save_progress();
            }
            Err(error) => {
                let message = error.message();
                if let Some(menu) = self.hub_upgrade_menu.as_mut() {
                    if matches!(
                        error,
                        PurchaseError::NotEnoughPeasants { .. } | PurchaseError::RequiresParent(_)
                    ) {
                        menu.failure_flash =
                            Some((menu.selected, self.t + UPGRADE_FLASH_DURATION, error));
                    }
                    menu.feedback = Some(message.clone());
                    menu.feedback_ok = false;
                    menu.armed = None;
                }
                self.say(&message);
            }
        }
    }

    pub fn handle_hub_upgrade_menu_key(&mut self, key: &str) -> bool {
        match key {
            "up" => self.hub_upgrade_menu_move(-1),
            "down" => self.hub_upgrade_menu_move(1),
            "left" => self.hub_upgrade_menu_parent(),
            "right" => self.hub_upgrade_menu_child(),
            "home" => self.hub_upgrade_menu_first(),
            "end" => self.hub_upgrade_menu_last(),
            "tab" | "backtab" | "u" => self.hub_upgrade_menu_next_ready(),
            "pageup" => self.hub_upgrade_menu_page(-1),
            "pagedown" => self.hub_upgrade_menu_page(1),
            "enter" | "space" => self.hub_upgrade_menu_confirm(),
            "esc" | "backspace" => self.hub_upgrade_menu_back(),
            _ => {}
        }
        true
    }
}
