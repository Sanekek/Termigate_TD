//! Upgrade-menu rendering. Reads menu state and the cached layout; owns no
//! state of its own.

use crate::campaign::{upgrade_tree_kind, NodeStatus, PurchaseError, UpgradeTree, UpgradeTreeKind};
use crate::data::{UI_BG, UI_DIM, UI_FG, UI_GOLD, UI_GREEN, UI_PANEL, UI_RED};
use crate::game::{CellRect, Game};
use crate::gfx::*;

use super::menu_layout::{
    node_slot, slot_kind, slot_node, unlock_label, HubMenuMode, HubTreeRow, HubUpgradeLayout,
};
use super::menu_state::HubUpgradeMenuState;
use super::{
    HUB_LOCKED, HUB_ROW_FAILURE_FLASH_BG, HUB_ROW_OWNED_BG, HUB_ROW_OWNED_SELECTED_BG,
    HUB_ROW_PURCHASE_FLASH_BG, HUB_ROW_READY_BG, HUB_ROW_READY_SELECTED_BG, HUB_ROW_SELECTED_BG,
    HUB_TREE_BG,
};

/// Everything a node row needs besides the row itself.
struct RowCtx<'a> {
    layout: &'a HubUpgradeLayout,
    menu: &'a HubUpgradeMenuState,
    content_x: usize,
    content_width: usize,
    cost_x: usize,
    cost_end: usize,
    cost_width: usize,
}

impl Game {
    pub(super) fn fit_hub_text(text: &str, width: usize) -> String {
        if width == 0 {
            return String::new();
        }
        if text.chars().count() <= width {
            return text.to_string();
        }
        if width == 1 {
            return "…".to_string();
        }
        let mut fitted: String = text.chars().take(width - 1).collect();
        fitted.push('…');
        fitted
    }

    fn put_hub_text_right(fb: &mut Screen, row: usize, right: usize, text: &str, fg: u32, bg: u32) {
        let width = text.chars().count();
        if right >= width {
            fb.text(row, right - width, text, fg, bg);
        }
    }

    fn draw_hub_rule(fb: &mut Screen, row: usize, panel: CellRect, color: u32) {
        let width = panel.x1.saturating_sub(panel.x0);
        if width < 2 {
            return;
        }
        let rule = format!("├{}┤", "─".repeat(width.saturating_sub(2)));
        fb.text(row, panel.x0, &rule, color, UI_PANEL);
    }

    fn draw_hub_panel_border(fb: &mut Screen, panel: CellRect, accent: u32) {
        let width = panel.x1.saturating_sub(panel.x0);
        let height = panel.y1.saturating_sub(panel.y0);
        if width < 2 || height < 2 {
            return;
        }
        let top = format!("┌{}┐", "─".repeat(width - 2));
        let bottom = format!("└{}┘", "─".repeat(width - 2));
        fb.text(panel.y0, panel.x0, &top, accent, UI_PANEL);
        fb.text(panel.y1 - 1, panel.x0, &bottom, accent, UI_PANEL);
        for row in panel.y0 + 1..panel.y1 - 1 {
            fb.text(row, panel.x0, "│", accent, UI_PANEL);
            fb.text(row, panel.x1 - 1, "│", accent, UI_PANEL);
        }
    }

    fn hub_status_glyph(status: NodeStatus) -> (char, u32) {
        match status {
            NodeStatus::Owned => ('✓', UI_GOLD),
            NodeStatus::Ready => ('◆', UI_GREEN),
            NodeStatus::Unaffordable { .. } => ('◇', UI_RED),
            NodeStatus::Locked { .. } => ('·', HUB_LOCKED),
        }
    }

    fn hub_status_word(status: NodeStatus) -> (&'static str, u32) {
        match status {
            NodeStatus::Owned => ("owned", UI_GOLD),
            NodeStatus::Ready => ("ready", UI_GREEN),
            NodeStatus::Unaffordable { .. } => ("need peasants", UI_RED),
            NodeStatus::Locked { .. } => ("locked", HUB_LOCKED),
        }
    }

    /// Dim the courtyard and clear every HUD/nameplate cell underneath the
    /// modal. The menu is a screen, not an overlay on top of the castle.
    fn draw_hub_menu_backdrop(fb: &mut Screen) {
        for pixel in &mut fb.cur {
            *pixel = shade_color(*pixel, 0.35);
        }
        fb.tx.clear();
    }

    pub fn draw_hub_upgrade_menu(&self, fb: &mut Screen) {
        let Some(menu) = self.hub_upgrade_menu.as_ref() else {
            return;
        };
        let layout = self.hub_upgrade_layout_for(menu.building, menu.scroll);
        let panel = layout.panel;
        if panel.x1 <= panel.x0 + 2 || panel.y1 <= panel.y0 + 2 {
            return;
        }
        let selected_kind = slot_kind(menu.selected);
        let selected_tree = upgrade_tree_kind(menu.building, selected_kind);
        let tower_tree = upgrade_tree_kind(menu.building, UpgradeTreeKind::Tower);

        Self::draw_hub_menu_backdrop(fb);

        let clip = Clip::full(fb.pw, fb.ph);
        rect_fill(
            fb,
            panel.x0 as i32,
            (panel.y0 * 2) as i32,
            panel.x1 as i32,
            (panel.y1 * 2) as i32,
            UI_PANEL,
            clip,
        );
        rect_fill(
            fb,
            panel.x0 as i32 + 1,
            (layout.tree_top * 2) as i32,
            panel.x1 as i32 - 1,
            (layout.controls_row * 2) as i32,
            HUB_TREE_BG,
            clip,
        );
        Self::draw_hub_panel_border(fb, panel, selected_tree.accent);

        let inner_left = panel.x0 + 2;
        let inner_right = panel.x1 - 1;
        let tower_progress = self
            .campaign
            .tree_progress_in(menu.building, UpgradeTreeKind::Tower);
        let kingdom_progress = self
            .campaign
            .tree_progress_in(menu.building, UpgradeTreeKind::Kingdom);
        let owned = tower_progress.0 + kingdom_progress.0;
        let total = tower_progress.1 + kingdom_progress.1;
        let status = self
            .campaign
            .node_status_in(menu.building, selected_kind, slot_node(menu.selected))
            .unwrap_or(NodeStatus::Locked { parent: "" });
        let unaffordable = matches!(status, NodeStatus::Unaffordable { .. });
        let currency_color = if unaffordable { UI_RED } else { UI_GOLD };

        // Header: building badge, combined progress, peasants.
        let header_row = panel.y0 + 1;
        let badge = format!(" {} ", menu.building.name().to_uppercase());
        fb.text(header_row, inner_left, &badge, UI_BG, tower_tree.accent);
        let badge_end = inner_left + badge.chars().count();
        let peasants = format!("Peasants {}", self.campaign.currency);
        Self::put_hub_text_right(
            fb,
            header_row,
            inner_right,
            &peasants,
            currency_color,
            UI_PANEL,
        );

        if layout.mode.header_rows() >= 2 {
            let progress_row = header_row + 1;
            let bar_width = 10.min(inner_right.saturating_sub(inner_left) / 3);
            let bar = if bar_width >= 4 {
                let filled = owned * bar_width / total.max(1);
                format!(
                    "{}{} {owned}/{total}",
                    "▰".repeat(filled),
                    "▱".repeat(bar_width - filled)
                )
            } else {
                format!("{owned}/{total}")
            };
            Self::put_hub_text_right(fb, progress_row, inner_right, &bar, UI_DIM, UI_PANEL);
            let title_room = inner_right
                .saturating_sub(bar.chars().count())
                .saturating_sub(inner_left + 1);
            if title_room >= 8 {
                let title = Self::fit_hub_text(selected_tree.title, title_room);
                fb.text(progress_row, inner_left, &title, 0xc7b7cd, UI_PANEL);
            }
            // A faint vertical hint that both trees live in this one list.
            let room_after_badge = inner_right
                .saturating_sub(peasants.chars().count())
                .saturating_sub(badge_end + 2);
            if room_after_badge >= 16 {
                let hint = "tower + kingdom";
                let col = inner_right
                    .saturating_sub(peasants.chars().count())
                    .saturating_sub(hint.chars().count() + 3);
                fb.text(header_row, col.max(badge_end + 1), hint, UI_DIM, UI_PANEL);
            }
        } else {
            let progress = format!("{owned}/{total}");
            let room = inner_right
                .saturating_sub(peasants.chars().count())
                .saturating_sub(badge_end + 1);
            if room >= progress.chars().count() + 2 {
                let col = inner_right
                    .saturating_sub(peasants.chars().count())
                    .saturating_sub(progress.chars().count() + 2);
                fb.text(header_row, col, &progress, UI_DIM, UI_PANEL);
            }
        }

        if layout.mode.has_header_rule() {
            Self::draw_hub_rule(fb, header_row + layout.mode.header_rows(), panel, UI_DIM);
        }

        // Tree rows.
        let content_x = panel.x0 + 1;
        let inner_width = inner_right.saturating_sub(content_x);
        let content_width = inner_width.saturating_sub(2);
        let cost_width = 5.min(content_width);
        let cost_end = content_x + content_width;
        let cost_x = cost_end.saturating_sub(cost_width);

        let row_ctx = RowCtx {
            layout: &layout,
            menu,
            content_x,
            content_width,
            cost_x,
            cost_end,
            cost_width,
        };
        for (row_index, tree_row) in layout
            .cache
            .rows
            .iter()
            .enumerate()
            .skip(layout.scroll)
            .take(layout.content_height)
        {
            let y = layout.tree_top + row_index - layout.scroll;
            match *tree_row {
                HubTreeRow::Section(kind) => {
                    let accent = upgrade_tree_kind(menu.building, kind).accent;
                    let (owned, total) = self.campaign.tree_progress_in(menu.building, kind);
                    let bg = if total > 0 && owned == total {
                        HUB_ROW_OWNED_BG
                    } else {
                        HUB_TREE_BG
                    };
                    fb.text(y, content_x, &" ".repeat(content_width + 2), UI_FG, bg);
                    let label = match kind {
                        UpgradeTreeKind::Tower => "TOWER UPGRADES",
                        UpgradeTreeKind::Kingdom => "KINGDOM UPGRADES",
                    };
                    let text = format!("══ {label} ══");
                    let text = Self::fit_hub_text(&text, content_width);
                    fb.text(y, content_x + 1, &text, accent, bg);
                }
                HubTreeRow::Branch(kind, branch) => {
                    let tree = upgrade_tree_kind(menu.building, kind);
                    if let Some(data) = tree.branches.get(branch) {
                        let last = branch + 1 == tree.branches.len();
                        let connector = if last { "└─" } else { "├─" };
                        let name = format!("{} {}", connector, data.name.to_uppercase());
                        let name_end = content_x + 4 + name.chars().count();
                        let (branch_owned, branch_total) =
                            self.campaign
                                .branch_progress_in(menu.building, kind, branch);
                        let bg = if branch_total > 0 && branch_owned == branch_total {
                            HUB_ROW_OWNED_BG
                        } else {
                            HUB_TREE_BG
                        };
                        fb.text(y, content_x, &" ".repeat(content_width + 2), UI_FG, bg);
                        fb.text(y, content_x + 4, &name, data.accent, bg);
                        let progress = format!("{branch_owned}/{branch_total}");
                        Self::put_hub_text_right(fb, y, cost_end, &progress, UI_DIM, bg);
                        let tagline_room = cost_end
                            .saturating_sub(progress.chars().count())
                            .saturating_sub(name_end + 2);
                        if layout.mode != HubMenuMode::Tiny && tagline_room >= 8 {
                            let tagline = Self::fit_hub_text(data.tagline, tagline_room);
                            fb.text(y, name_end + 2, &tagline, UI_DIM, bg);
                        }
                    }
                }
                HubTreeRow::Node(kind, node_index) => {
                    self.draw_hub_node_row(fb, &row_ctx, kind, node_index, y);
                }
            }
        }

        if layout.scroll > 0 {
            fb.text(layout.tree_top, panel.x1 - 2, "▲", UI_DIM, HUB_TREE_BG);
        }
        if layout.scroll + layout.content_height < layout.cache.rows.len()
            && layout.content_height > 0
        {
            fb.text(
                layout.tree_bottom - 1,
                panel.x1 - 2,
                "▼",
                UI_DIM,
                HUB_TREE_BG,
            );
        }

        if let Some(row) = layout.detail_rule_row {
            Self::draw_hub_rule(fb, row, panel, UI_DIM);
        }
        self.draw_hub_upgrade_detail(fb, &layout, menu, selected_kind, status);
        if let Some(row) = layout.legend_row {
            fb.text(
                row,
                inner_left,
                "✓ owned  ◆ ready  ◇ need peasants  · locked",
                UI_DIM,
                UI_PANEL,
            );
        }
        let controls = if layout.mode == HubMenuMode::Tiny {
            "↑↓ Enter Tab Esc"
        } else {
            "↑↓ move  ← parent  → child  Tab next ready  Enter buy  Esc close"
        };
        fb.text(
            layout.controls_row,
            inner_left,
            &Self::fit_hub_text(controls, inner_right.saturating_sub(inner_left)),
            UI_DIM,
            UI_PANEL,
        );
        if layout.mode == HubMenuMode::Tiny {
            let used = controls.chars().count();
            let room = inner_right.saturating_sub(inner_left + used + 2);
            if room >= 4 {
                if let Some(node) = selected_tree.node(slot_node(menu.selected)) {
                    let hint = menu
                        .feedback
                        .clone()
                        .unwrap_or_else(|| node.effect.to_string());
                    let color = if menu.feedback.is_some() {
                        if menu.feedback_ok {
                            UI_GOLD
                        } else {
                            UI_RED
                        }
                    } else {
                        Self::hub_status_word(status).1
                    };
                    fb.text(
                        layout.controls_row,
                        inner_left + used + 2,
                        &Self::fit_hub_text(&hint, room),
                        color,
                        UI_PANEL,
                    );
                }
            }
        }
    }

    fn draw_hub_node_row(
        &self,
        fb: &mut Screen,
        ctx: &RowCtx,
        kind: UpgradeTreeKind,
        node_index: usize,
        y: usize,
    ) {
        let RowCtx {
            layout,
            menu,
            content_x,
            content_width,
            cost_x,
            cost_end,
            cost_width,
        } = *ctx;
        let tree = upgrade_tree_kind(menu.building, kind);
        let Some(node) = tree.node(node_index) else {
            return;
        };
        let slot = node_slot(kind, node_index);
        let status = self
            .campaign
            .node_status_in(menu.building, kind, node_index)
            .unwrap_or(NodeStatus::Locked { parent: "" });
        let selected = menu.selected == slot;
        let flashing = menu.flash_node == Some(slot) && self.t < menu.flash_until;
        let failure = menu
            .failure_flash
            .filter(|&(node, until, _)| node == slot && self.t < until)
            .map(|(_, _, error)| error);
        let flashing_failure = matches!(
            (failure, status),
            (
                Some(PurchaseError::NotEnoughPeasants { .. }),
                NodeStatus::Unaffordable { .. }
            ) | (
                Some(PurchaseError::RequiresParent(_)),
                NodeStatus::Locked { .. }
            )
        );
        let bg = if flashing_failure {
            HUB_ROW_FAILURE_FLASH_BG
        } else if flashing {
            HUB_ROW_PURCHASE_FLASH_BG
        } else if matches!(status, NodeStatus::Owned) {
            if selected {
                HUB_ROW_OWNED_SELECTED_BG
            } else {
                HUB_ROW_OWNED_BG
            }
        } else if matches!(status, NodeStatus::Ready) {
            if selected {
                HUB_ROW_READY_SELECTED_BG
            } else {
                HUB_ROW_READY_BG
            }
        } else if selected {
            HUB_ROW_SELECTED_BG
        } else {
            HUB_TREE_BG
        };
        if selected
            || flashing
            || flashing_failure
            || matches!(status, NodeStatus::Owned | NodeStatus::Ready)
        {
            fb.text(y, content_x, &" ".repeat(content_width + 2), UI_FG, bg);
        }

        let foreground = |color| if flashing_failure { UI_FG } else { color };
        if selected {
            fb.text(y, content_x, "▶", foreground(tree.accent), bg);
        }

        let (prefix, prefix_width) = layout.cache.prefix(slot);
        let prefix_x = content_x + 2;
        let marker_x = prefix_x + prefix_width;
        let name_x = marker_x + 2;
        let available = cost_x.saturating_sub(name_x);
        let show_effect = layout.show_effects && available >= 32;
        let effect_width = if show_effect {
            available.saturating_sub(18).min(30)
        } else {
            0
        };
        let name_width = available.saturating_sub(effect_width + usize::from(effect_width > 0));

        let (content_color, prefix_color, cost_color) = match status {
            NodeStatus::Owned => (UI_GOLD, UI_DIM, UI_DIM),
            NodeStatus::Ready => (UI_GREEN, tree.accent, UI_GREEN),
            NodeStatus::Unaffordable { .. } => {
                (if selected { UI_FG } else { 0xc7b7cd }, UI_DIM, UI_RED)
            }
            NodeStatus::Locked { .. } => (
                if selected { UI_FG } else { HUB_LOCKED },
                HUB_LOCKED,
                HUB_LOCKED,
            ),
        };

        let (marker, marker_color) = Self::hub_status_glyph(status);
        fb.text(y, prefix_x, prefix, foreground(prefix_color), bg);
        let mut marker_buf = [0u8; 4];
        fb.text(
            y,
            marker_x,
            marker.encode_utf8(&mut marker_buf),
            foreground(marker_color),
            bg,
        );
        let name = Self::fit_hub_text(node.name, name_width);
        fb.text(y, name_x, &name, foreground(content_color), bg);
        if effect_width > 0 {
            let effect = Self::fit_hub_text(node.effect, effect_width);
            let effect_color = if matches!(status, NodeStatus::Locked { .. }) {
                HUB_LOCKED
            } else {
                UI_DIM
            };
            fb.text(
                y,
                name_x + name_width + 1,
                &effect,
                foreground(effect_color),
                bg,
            );
        }

        let cost = format!("{} {}", node.cost, super::HUB_CURRENCY_GLYPH);
        let cost = Self::fit_hub_text(&cost, cost_width);
        let cost_col = cost_end.saturating_sub(cost.chars().count());
        fb.text(y, cost_col.max(cost_x), &cost, foreground(cost_color), bg);
    }

    fn draw_hub_upgrade_detail(
        &self,
        fb: &mut Screen,
        layout: &HubUpgradeLayout,
        menu: &HubUpgradeMenuState,
        kind: UpgradeTreeKind,
        status: NodeStatus,
    ) {
        let lines = layout.mode.detail_lines();
        if lines == 0 {
            return;
        }
        let tree: &UpgradeTree = upgrade_tree_kind(menu.building, kind);
        let node_index = slot_node(menu.selected);
        let Some(node) = tree.node(node_index) else {
            return;
        };
        let x = layout.panel.x0 + 2;
        let width = layout
            .panel
            .x1
            .saturating_sub(x + 2)
            .min(layout.panel.x1 - layout.panel.x0);
        let (word, color) = Self::hub_status_word(status);
        let action = match status {
            NodeStatus::Owned => "Effect is already active.".to_string(),
            NodeStatus::Ready => unlock_label(node.cost),
            NodeStatus::Unaffordable { short } => {
                format!("Need {short} more peasants.")
            }
            NodeStatus::Locked { parent } => format!("Requires {parent}."),
        };

        if lines == 1 {
            let text = match &menu.feedback {
                Some(feedback) => feedback.clone(),
                None => format!("{} — {}", node.name, action),
            };
            let feedback_color = if menu.feedback_ok { UI_GOLD } else { UI_RED };
            let color = if menu.feedback.is_some() {
                feedback_color
            } else {
                color
            };
            fb.text(
                layout.detail_top,
                x,
                &Self::fit_hub_text(&text, width),
                color,
                HUB_TREE_BG,
            );
            return;
        }

        let heading = format!("{} — {}", node.name, word);
        fb.text(
            layout.detail_top,
            x,
            &Self::fit_hub_text(&heading, width),
            color,
            HUB_TREE_BG,
        );
        if lines >= 3 {
            fb.text(
                layout.detail_top + 1,
                x,
                &Self::fit_hub_text(node.detail, width),
                UI_DIM,
                HUB_TREE_BG,
            );
        }

        let row = layout.detail_top + lines - 1;
        if let Some(feedback) = &menu.feedback {
            let color = if menu.feedback_ok { UI_GOLD } else { UI_RED };
            fb.text(
                row,
                x,
                &Self::fit_hub_text(feedback, width),
                color,
                HUB_TREE_BG,
            );
        } else if matches!(status, NodeStatus::Ready) {
            // The button is drawn exactly where `hub_upgrade_menu_buy_rect`
            // says it is clickable. When it does not fit, show plain text.
            match self.hub_upgrade_menu_buy_rect() {
                Some(rect) => {
                    fb.text(row, rect.x0, &unlock_label(node.cost), UI_BG, UI_GREEN);
                    let hint = "  Enter";
                    if rect.x1 + hint.len() < layout.panel.x1.saturating_sub(1) {
                        fb.text(row, rect.x1, hint, UI_DIM, HUB_TREE_BG);
                    }
                }
                None => {
                    let text = format!(
                        "Enter: unlock for {} {}",
                        node.cost,
                        super::HUB_CURRENCY_GLYPH
                    );
                    fb.text(
                        row,
                        x,
                        &Self::fit_hub_text(&text, width),
                        UI_GREEN,
                        HUB_TREE_BG,
                    );
                }
            }
        } else {
            fb.text(
                row,
                x,
                &Self::fit_hub_text(&action, width),
                color,
                HUB_TREE_BG,
            );
        }
    }
}
