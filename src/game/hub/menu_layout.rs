//! Upgrade-menu layout: the static tree structure (cached once per building)
//! and the viewport-dependent panel geometry. Nothing here draws or mutates
//! menu state, so it is cheap to call on every mouse move.

use std::ops::Range;
use std::sync::OnceLock;

use crate::campaign::{
    upgrade_tree_kind, CampaignBuilding, NodeStatus, UpgradeTree, UpgradeTreeKind,
};
use crate::game::{CellRect, Game};

use super::building_index;

/// One rendered line in the combined outline. Section headers separate the
/// tower tree from the kingdom tree; branch headers group nodes without being
/// purchasable themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HubTreeRow {
    Section(UpgradeTreeKind),
    Node(UpgradeTreeKind, usize),
    Branch(UpgradeTreeKind, usize),
}

/// Selection is a flat slot: tower nodes keep their historical index and
/// kingdom nodes live in the second 32-slot block. Trees have fewer than 32
/// nodes each, so this can never collide.
pub(super) const SLOT_STRIDE: usize = 32;

pub(super) fn node_slot(kind: UpgradeTreeKind, node: usize) -> usize {
    kind.index() * SLOT_STRIDE + node
}

pub(super) fn slot_kind(slot: usize) -> UpgradeTreeKind {
    if slot >= SLOT_STRIDE {
        UpgradeTreeKind::Kingdom
    } else {
        UpgradeTreeKind::Tower
    }
}

pub(super) fn slot_node(slot: usize) -> usize {
    slot % SLOT_STRIDE
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HubMenuMode {
    Full,
    Compact,
    Minimal,
    Tiny,
}

impl HubMenuMode {
    pub(super) fn header_rows(self) -> usize {
        match self {
            Self::Full | Self::Compact => 2,
            Self::Minimal | Self::Tiny => 1,
        }
    }

    pub(super) fn detail_lines(self) -> usize {
        match self {
            Self::Full => 3,
            Self::Compact => 2,
            Self::Minimal => 1,
            Self::Tiny => 0,
        }
    }

    pub(super) fn has_legend(self) -> bool {
        self == Self::Full
    }

    pub(super) fn has_header_rule(self) -> bool {
        self != Self::Tiny
    }

    pub(super) fn has_detail_rule(self) -> bool {
        self.detail_lines() > 0
    }

    /// Total height needed on top of the tree rows.
    pub(super) fn chrome_rows(self) -> usize {
        2 // panel borders
            + self.header_rows()
            + usize::from(self.has_header_rule())
            + self.detail_lines()
            + usize::from(self.has_detail_rule())
            + usize::from(self.has_legend())
            + 1 // controls
    }
}

/// The static shape of a building's combined tower and kingdom trees, computed
/// once. Everything the menu used to rebuild per frame or per mouse move (row
/// list, render order, connector prefixes, first child) lives here.
#[derive(Debug)]
pub(super) struct HubTreeCache {
    /// Rendered lines: tower section, then kingdom section.
    pub rows: Vec<HubTreeRow>,
    /// Slots in the order the player sees and navigates them.
    pub order: Vec<usize>,
    /// Row index of each slot.
    pub row_of_slot: Vec<Option<usize>>,
    /// Position of each slot within `order`.
    pub order_pos: Vec<Option<usize>>,
    /// First child (in render order) of each slot.
    pub first_child: Vec<Option<usize>>,
    /// Connector glyphs and their char count, indexed by slot.
    prefix: Vec<(String, usize)>,
}

impl HubTreeCache {
    fn build(building: CampaignBuilding) -> Self {
        let mut rows = Vec::new();
        let mut order = Vec::new();
        let mut row_of_slot = vec![None; UpgradeTreeKind::ALL.len() * SLOT_STRIDE];
        let mut order_pos = vec![None; UpgradeTreeKind::ALL.len() * SLOT_STRIDE];
        let mut first_child = vec![None; UpgradeTreeKind::ALL.len() * SLOT_STRIDE];
        let mut prefix = vec![(String::new(), 0); UpgradeTreeKind::ALL.len() * SLOT_STRIDE];

        for kind in UpgradeTreeKind::ALL {
            let tree = upgrade_tree_kind(building, kind);
            rows.push(HubTreeRow::Section(kind));
            for entry in tree_rows(tree, kind) {
                match entry {
                    HubTreeRow::Node(_, node) => {
                        let slot = node_slot(kind, node);
                        row_of_slot[slot] = Some(rows.len());
                        order_pos[slot] = Some(order.len());
                        order.push(slot);
                        rows.push(HubTreeRow::Node(kind, node));
                    }
                    HubTreeRow::Branch(_, branch) => {
                        rows.push(HubTreeRow::Branch(kind, branch));
                    }
                    HubTreeRow::Section(_) => {}
                }
            }

            for node in 0..tree.nodes.len() {
                let slot = node_slot(kind, node);
                let parent = tree.node(node).and_then(|data| data.parent);
                if let Some(parent) = parent {
                    let parent_slot = node_slot(kind, parent);
                    if first_child[parent_slot].is_none() {
                        first_child[parent_slot] = Some(slot);
                    }
                }
                let text = node_prefix(tree, node);
                let width = text.chars().count();
                prefix[slot] = (text, width);
            }
        }

        Self {
            rows,
            order,
            row_of_slot,
            order_pos,
            first_child,
            prefix,
        }
    }

    /// Connector glyphs for a node row and their width in cells.
    pub(super) fn prefix(&self, slot: usize) -> (&str, usize) {
        self.prefix
            .get(slot)
            .map(|(text, width)| (text.as_str(), *width))
            .unwrap_or(("", 0))
    }
}

/// The combined cached structure for a building.
pub(super) fn tree_cache(building: CampaignBuilding) -> &'static HubTreeCache {
    static CACHES: OnceLock<Vec<HubTreeCache>> = OnceLock::new();
    let caches = CACHES.get_or_init(|| {
        CampaignBuilding::ALL
            .iter()
            .map(|&building| HubTreeCache::build(building))
            .collect()
    });
    &caches[building_index(building)]
}

/// Rendered order: the root, then each branch header followed by that
/// branch's nodes. This is the order the player sees and navigates.
fn tree_rows(tree: &UpgradeTree, kind: UpgradeTreeKind) -> Vec<HubTreeRow> {
    let mut rows = Vec::new();
    for (index, node) in tree.nodes.iter().enumerate() {
        if node.parent.is_none() {
            rows.push(HubTreeRow::Node(kind, index));
        }
    }
    for branch in 0..tree.branches.len() {
        rows.push(HubTreeRow::Branch(kind, branch));
        for (index, _) in tree.branch_nodes(branch) {
            rows.push(HubTreeRow::Node(kind, index));
        }
    }
    rows
}

fn node_depth(tree: &UpgradeTree, mut node: usize) -> usize {
    let mut depth = 0;
    for _ in 0..64 {
        match tree.node(node).and_then(|node| node.parent) {
            Some(parent) => {
                depth += 1;
                node = parent;
            }
            None => break,
        }
    }
    depth
}

fn node_is_last_sibling(tree: &UpgradeTree, node: usize) -> bool {
    let Some(data) = tree.node(node) else {
        return true;
    };
    let Some(parent) = data.parent else {
        return true;
    };
    tree.nodes
        .iter()
        .enumerate()
        .rev()
        .find(|(_, candidate)| candidate.parent == Some(parent) && candidate.branch == data.branch)
        .is_none_or(|(last, _)| last == node)
}

/// Connector glyphs for a node row. Branch headers use their own connector,
/// while branch nodes indent beneath the header.
fn node_prefix(tree: &UpgradeTree, node: usize) -> String {
    let Some(data) = tree.node(node) else {
        return String::new();
    };
    let Some(branch) = data.branch else {
        return String::new();
    };
    let last_branch = branch + 1 == tree.branches.len();
    let mut prefix = if last_branch { "   " } else { "│  " }.to_string();

    let mut ancestors = Vec::new();
    let mut cursor = node;
    while let Some(parent) = tree.node(cursor).and_then(|node| node.parent) {
        if tree.node(parent).and_then(|node| node.branch) != Some(branch) {
            break;
        }
        ancestors.push(parent);
        cursor = parent;
    }
    ancestors.reverse();
    for ancestor in ancestors.iter().skip(1) {
        prefix.push_str(if node_is_last_sibling(tree, *ancestor) {
            "   "
        } else {
            "│  "
        });
    }

    if node_depth(tree, node) > 1 {
        prefix.push_str(if node_is_last_sibling(tree, node) {
            "└─"
        } else {
            "├─"
        });
    }
    prefix
}

/// After the view scrolls, the node nearest to where the selection fell off.
/// Scrolling down pushes the selection off the top, so the first visible node
/// is nearest; scrolling up pushes it off the bottom, so the last is.
pub(super) fn nearest_visible_node(
    rows: &[HubTreeRow],
    visible: Range<usize>,
    scrolled_down: bool,
) -> Option<usize> {
    let mut nodes = visible.filter_map(|index| match rows.get(index) {
        Some(HubTreeRow::Node(kind, node)) => Some(node_slot(*kind, *node)),
        _ => None,
    });
    if scrolled_down {
        nodes.next()
    } else {
        nodes.next_back()
    }
}

/// The label of the unlock button. Shared by drawing and hit testing.
pub(super) fn unlock_label(cost: impl std::fmt::Display) -> String {
    format!("[ Unlock — {cost} {} ]", super::HUB_CURRENCY_GLYPH)
}

#[derive(Clone, Debug)]
pub(super) struct HubUpgradeLayout {
    pub panel: CellRect,
    pub mode: HubMenuMode,
    pub cache: &'static HubTreeCache,
    pub tree_top: usize,
    pub tree_bottom: usize,
    pub content_height: usize,
    pub scroll: usize,
    pub show_effects: bool,
    pub detail_top: usize,
    pub controls_row: usize,
    pub legend_row: Option<usize>,
    pub detail_rule_row: Option<usize>,
}

impl Game {
    // Layout

    pub(in crate::game) fn hub_upgrade_panel_width(cols: usize) -> usize {
        if cols >= 92 {
            88
        } else if cols >= 48 {
            cols.saturating_sub(2)
        } else {
            cols
        }
    }

    pub(super) fn hub_upgrade_layout_for(
        &self,
        building: CampaignBuilding,
        requested_scroll: usize,
    ) -> HubUpgradeLayout {
        let cols = self.viewport_cols;
        let rows = self.viewport_rows;
        let cache = tree_cache(building);
        let row_count = cache.rows.len();
        let max_height = if rows > 12 {
            rows.saturating_sub(2)
        } else {
            rows
        };

        let (mode, height) = if max_height >= HubMenuMode::Full.chrome_rows() + row_count {
            (
                HubMenuMode::Full,
                HubMenuMode::Full.chrome_rows() + row_count,
            )
        } else if max_height >= HubMenuMode::Compact.chrome_rows() + row_count {
            (
                HubMenuMode::Compact,
                HubMenuMode::Compact.chrome_rows() + row_count,
            )
        } else if max_height >= HubMenuMode::Minimal.chrome_rows() + row_count {
            (
                HubMenuMode::Minimal,
                HubMenuMode::Minimal.chrome_rows() + row_count,
            )
        } else {
            (HubMenuMode::Tiny, max_height)
        };

        let width = Self::hub_upgrade_panel_width(cols);
        let height = height.min(rows);
        let x0 = cols.saturating_sub(width) / 2;
        let y0 = rows.saturating_sub(height) / 2;
        let panel = CellRect {
            x0,
            y0,
            x1: x0 + width,
            y1: y0 + height,
        };

        let header_rows = mode.header_rows();
        let tree_top = panel
            .y0
            .saturating_add(1)
            .saturating_add(header_rows)
            .saturating_add(usize::from(mode.has_header_rule()));
        let controls_row = panel.y1.saturating_sub(2);
        let mut cursor = controls_row;
        let legend_row = if mode.has_legend() {
            cursor = cursor.saturating_sub(1);
            Some(cursor)
        } else {
            None
        };
        let detail_lines = mode.detail_lines();
        let (detail_top, detail_rule_row, tree_bottom) = if detail_lines > 0 {
            let detail_top = cursor.saturating_sub(detail_lines);
            let rule = detail_top.saturating_sub(1);
            (detail_top, Some(rule), rule)
        } else {
            (cursor, None, cursor)
        };

        let content_height = tree_bottom.saturating_sub(tree_top);
        let max_scroll = row_count.saturating_sub(content_height);
        let scroll = requested_scroll.min(max_scroll);

        HubUpgradeLayout {
            panel,
            mode,
            cache,
            tree_top,
            tree_bottom,
            content_height,
            scroll,
            show_effects: panel.x1.saturating_sub(panel.x0) >= 56,
            detail_top,
            controls_row,
            legend_row,
            detail_rule_row,
        }
    }

    pub(super) fn hub_upgrade_layout(&self) -> Option<HubUpgradeLayout> {
        let menu = self.hub_upgrade_menu.as_ref()?;
        Some(self.hub_upgrade_layout_for(menu.building, menu.scroll))
    }

    pub fn hub_upgrade_menu_node_at(&self, col: usize, row: usize) -> Option<usize> {
        let layout = self.hub_upgrade_layout()?;
        if row < layout.tree_top || row >= layout.tree_top + layout.content_height {
            return None;
        }
        if col < layout.panel.x0 + 1 || col >= layout.panel.x1 - 1 {
            return None;
        }
        match layout.cache.rows.get(layout.scroll + row - layout.tree_top) {
            Some(HubTreeRow::Node(kind, node)) => Some(node_slot(*kind, *node)),
            _ => None,
        }
    }

    pub fn hub_upgrade_menu_contains(&self, col: usize, row: usize) -> bool {
        self.hub_upgrade_menu_open()
            && self
                .hub_upgrade_layout()
                .is_some_and(|layout| layout.panel.contains(col, row))
    }

    pub(in crate::game) fn hub_upgrade_panel_rect(&self) -> Option<CellRect> {
        let menu = self.hub_upgrade_menu.as_ref()?;
        Some(
            self.hub_upgrade_layout_for(menu.building, menu.scroll)
                .panel,
        )
    }

    /// The unlock button, when it is drawn: the selected node is ready, there
    /// is no feedback line replacing it, the detail pane has a button row and
    /// the whole label fits inside the panel.
    pub fn hub_upgrade_menu_buy_rect(&self) -> Option<CellRect> {
        let menu = self.hub_upgrade_menu.as_ref()?;
        if menu.feedback.is_some() {
            return None;
        }
        let layout = self.hub_upgrade_layout_for(menu.building, menu.scroll);
        let lines = layout.mode.detail_lines();
        if lines < 2 {
            return None;
        }
        let kind = slot_kind(menu.selected);
        let node_index = slot_node(menu.selected);
        if self
            .campaign
            .node_status_in(menu.building, kind, node_index)
            != Some(NodeStatus::Ready)
        {
            return None;
        }
        let node = upgrade_tree_kind(menu.building, kind).node(node_index)?;
        let label = unlock_label(node.cost);
        let x0 = layout.panel.x0 + 2;
        let x1 = x0 + label.chars().count();
        if x1 > layout.panel.x1.saturating_sub(2) {
            return None;
        }
        let row = layout.detail_top + lines - 1;
        Some(CellRect {
            x0,
            y0: row,
            x1,
            y1: row + 1,
        })
    }
}
