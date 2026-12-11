//! Tower context menu: upgrade, target priority, and sell confirmation.
//!
//! The menu is anchored next to the selected tower and is drawn over the
//! battlefield without pausing the simulation. It is fully usable with the
//! mouse and with the keyboard.

use crate::data::*;
use crate::gfx::*;

use super::entities::TargetMode;
use super::fx::Fx;
use super::{CellRect, Game, PURCHASE_FLASH_DURATION, TOWER_MENU_OPEN_SECONDS};

const UPGRADE_UNAFFORDABLE_BG: u32 = 0x505050;
const UPGRADE_AFFORDABLE_BG: u32 = 0x243b2b;
const UPGRADE_AFFORDABLE_SELECTED_BG: u32 = 0x3a6044;

#[derive(Clone, Copy, Debug)]
enum UpgradeFlash {
    Purchased,
    Unaffordable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TowerMenuPage {
    Actions,
    Target,
    ConfirmSell,
}

#[derive(Clone, Copy, Debug)]
pub struct TowerMenuState {
    pub tile: (i32, i32),
    pub page: TowerMenuPage,
    pub sel: usize,
    /// Game time when the opening wipe started.
    opened_at: f32,
    upgrade_flash: Option<(UpgradeFlash, f32)>,
}

impl TowerMenuState {
    fn new(tile: (i32, i32), opened_at: f32) -> Self {
        Self {
            tile,
            page: TowerMenuPage::Actions,
            sel: 0,
            opened_at,
            upgrade_flash: None,
        }
    }
}

impl Game {
    // State

    pub fn tower_menu_open(&self) -> bool {
        self.tower_menu.is_some()
    }

    pub fn open_tower_menu(&mut self, tile: (i32, i32)) {
        if self.world.towers.contains_key(&tile) {
            self.observed_tower = Some(tile);
            self.tower_menu = Some(TowerMenuState::new(tile, self.t));
        }
    }

    pub fn close_tower_menu(&mut self) {
        self.tower_menu = None;
    }

    pub fn tower_menu_page(&self) -> TowerMenuPage {
        self.tower_menu
            .map_or(TowerMenuPage::Actions, |menu| menu.page)
    }

    pub fn tower_menu_selected(&self) -> usize {
        self.tower_menu.map_or(0, |menu| menu.sel)
    }

    fn is_barracks(&self, tile: (i32, i32)) -> bool {
        self.world
            .towers
            .get(&tile)
            .is_some_and(|tower| tower.kind == TowerKind::Barracks)
    }

    pub fn tower_menu_item_count(&self) -> usize {
        let Some(menu) = self.tower_menu else {
            return 0;
        };
        match menu.page {
            TowerMenuPage::Actions => {
                if self.is_barracks(menu.tile) {
                    2
                } else {
                    3
                }
            }
            TowerMenuPage::Target => TargetMode::ALL.len(),
            TowerMenuPage::ConfirmSell => 2,
        }
    }

    pub(super) fn tower_menu_row(&self, index: usize) -> (&'static str, String) {
        let Some(menu) = self.tower_menu else {
            return ("", String::new());
        };
        let tower = &self.world.towers[&menu.tile];
        match (menu.page, index) {
            (TowerMenuPage::Actions, 0) => (
                "Upgrade",
                if tower.is_max_level() {
                    "Max level".to_string()
                } else {
                    format!("{}g", tower.upgrade_cost())
                },
            ),
            (TowerMenuPage::Actions, 1) if tower.kind != TowerKind::Barracks => {
                ("Target priority", tower.target_mode.label().to_string())
            }
            (TowerMenuPage::Actions, _) => ("Sell tower…", String::new()),
            (TowerMenuPage::Target, i) => (TargetMode::ALL[i].label(), String::new()),
            (TowerMenuPage::ConfirmSell, 0) => ("Sell tower", format!("+{}g", tower.sell_refund())),
            (TowerMenuPage::ConfirmSell, _) => ("Keep tower", String::new()),
        }
    }

    fn tower_menu_height(&self) -> usize {
        match self.tower_menu_page() {
            TowerMenuPage::Actions => self.tower_menu_item_count() + 2,
            TowerMenuPage::Target => 1 + TargetMode::ALL.len(),
            TowerMenuPage::ConfirmSell => 4,
        }
    }

    // Geometry

    /// Screen cell at the centre of a tower, matching the renderer.
    fn tower_screen_cell(&self, tile: (i32, i32)) -> (usize, usize) {
        let col = (self.ox + tile.0 * TILE + TILE / 2).div_euclid(2);
        let row = (self.oy + tile.1 * TILE + TILE / 2).div_euclid(4);
        (col.max(0) as usize, row.max(0) as usize)
    }

    pub fn tower_menu_panel_rect(&self) -> CellRect {
        let Some(menu) = self.tower_menu else {
            return CellRect {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            };
        };

        let cols = self.viewport_cols;
        let rows = self.viewport_rows;
        let width = 36.min(cols.saturating_sub(2)).max(16);
        let height = (self.tower_menu_height() + 1).min(rows.saturating_sub(4));
        let (tower_col, tower_row) = self.tower_screen_cell(menu.tile);

        // Prefer the right side of the tower; flip left when there is no room.
        let mut x0 = tower_col + 5;
        if x0 + width > cols.saturating_sub(1) {
            x0 = tower_col.saturating_sub(width + 1);
        }
        x0 = x0.clamp(1, cols.saturating_sub(width + 1).max(1));

        // Stay clear of the top HUD and the bottom tower-card / nav rows.
        let top = 2usize;
        let bottom = rows.saturating_sub(2);
        let max_y0 = bottom.saturating_sub(height).max(top);
        let y0 = tower_row.saturating_sub(1).clamp(top, max_y0);

        CellRect {
            x0,
            y0,
            x1: (x0 + width).min(cols),
            y1: (y0 + height).min(rows),
        }
    }

    /// Physical pixel rows of the popup uncovered by its opening wipe.
    fn tower_menu_revealed_px(&self, menu: TowerMenuState, panel: CellRect) -> usize {
        let height_px = (panel.y1 - panel.y0) * 2;
        if self.t >= menu.opened_at + TOWER_MENU_OPEN_SECONDS {
            return height_px;
        }
        let progress = (self.t - menu.opened_at) / TOWER_MENU_OPEN_SECONDS;
        ((progress.clamp(0.0, 1.0) * height_px as f32) as usize).min(height_px)
    }

    pub fn tower_menu_item_rect(&self, index: usize) -> CellRect {
        let panel = self.tower_menu_panel_rect();
        let y = panel.y0 + 1 + index;
        CellRect {
            x0: panel.x0.saturating_add(2),
            y0: y,
            x1: panel.x1.saturating_sub(2),
            y1: (y + 1).min(panel.y1),
        }
    }

    pub fn tower_menu_item_at(&self, col: usize, row: usize) -> Option<usize> {
        (0..self.tower_menu_item_count())
            .find(|&index| self.tower_menu_item_rect(index).contains(col, row))
    }

    /// Leave the current page: back to Actions from a subpage, or close the
    /// popup from Actions. Shared by the left arrow key and Esc.
    pub fn tower_menu_back(&mut self) {
        if self.tower_menu_page() == TowerMenuPage::Actions {
            self.close_tower_menu();
        } else {
            self.tower_menu_go_actions();
        }
    }

    /// Activate the highlighted row. Shared by the right arrow key and Enter.
    pub fn tower_menu_confirm(&mut self) {
        let selected = self.tower_menu_selected();
        self.activate_tower_menu_item(selected);
    }

    pub fn tower_menu_panel_contains(&self, col: usize, row: usize) -> bool {
        self.tower_menu_open() && self.tower_menu_panel_rect().contains(col, row)
    }

    // Navigation

    pub fn tower_menu_move(&mut self, delta: i32) {
        let count = self.tower_menu_item_count() as i32;
        if count == 0 {
            return;
        }
        if let Some(menu) = &mut self.tower_menu {
            menu.sel = (menu.sel as i32 + delta).rem_euclid(count) as usize;
        }
    }

    pub fn tower_menu_set_selected(&mut self, index: usize) {
        if let Some(menu) = &mut self.tower_menu {
            menu.sel = index;
        }
    }

    fn tower_menu_go_actions(&mut self) {
        if let Some(menu) = &mut self.tower_menu {
            menu.page = TowerMenuPage::Actions;
            menu.sel = 0;
        }
    }

    fn tower_menu_open_target(&mut self) {
        let Some(menu) = self.tower_menu else {
            return;
        };
        let current = self
            .world
            .towers
            .get(&menu.tile)
            .map_or(0, |tower| tower.target_mode.index());
        if let Some(menu) = &mut self.tower_menu {
            menu.page = TowerMenuPage::Target;
            menu.sel = current;
        }
    }

    fn tower_menu_confirm_sell(&mut self) {
        if let Some(menu) = &mut self.tower_menu {
            menu.page = TowerMenuPage::ConfirmSell;
            menu.sel = 0;
        }
    }

    /// Keyboard handling while the tower menu is open. Returns false only when
    /// the game should quit, which the tower menu never does.
    pub fn handle_tower_menu_key(&mut self, key: &str) -> bool {
        match key {
            "up" => self.tower_menu_move(-1),
            "down" => self.tower_menu_move(1),
            "left" => self.tower_menu_back(),
            "right" => self.tower_menu_confirm(),
            "enter" | "space" => self.tower_menu_confirm(),
            "esc" => self.tower_menu_back(),
            "y" | "Y" if self.tower_menu_page() == TowerMenuPage::ConfirmSell => {
                self.activate_tower_menu_item(0);
            }
            "n" | "N" if self.tower_menu_page() == TowerMenuPage::ConfirmSell => {
                self.activate_tower_menu_item(1);
            }
            _ => {}
        }
        true
    }

    pub fn activate_tower_menu_item(&mut self, index: usize) -> bool {
        let Some(menu) = self.tower_menu else {
            return true;
        };
        match menu.page {
            TowerMenuPage::Actions => {
                if index == 0 {
                    self.upgrade_tower(menu.tile);
                } else if self.is_barracks(menu.tile) {
                    if index == 1 {
                        self.tower_menu_confirm_sell();
                    }
                } else if index == 1 {
                    self.tower_menu_open_target();
                } else if index == 2 {
                    self.tower_menu_confirm_sell();
                }
            }
            TowerMenuPage::Target => {
                if let Some(&mode) = TargetMode::ALL.get(index) {
                    self.set_tower_target_mode(menu.tile, mode);
                    self.tower_menu_go_actions();
                }
            }
            TowerMenuPage::ConfirmSell => {
                if index == 0 {
                    self.sell(menu.tile);
                } else {
                    self.tower_menu_go_actions();
                }
            }
        }
        true
    }

    // Actions

    pub fn upgrade_tower(&mut self, tile: (i32, i32)) {
        let Some(tower) = self.world.towers.get(&tile) else {
            return;
        };
        if tower.is_max_level() {
            self.say("Already upgraded");
            return;
        }
        let cost = tower.upgrade_cost();
        let unaffordable = self.gold < cost;
        if let Some(menu) = self.tower_menu.as_mut().filter(|menu| menu.tile == tile) {
            let flash = if unaffordable {
                UpgradeFlash::Unaffordable
            } else {
                UpgradeFlash::Purchased
            };
            menu.upgrade_flash = Some((flash, self.t + PURCHASE_FLASH_DURATION));
        }
        if unaffordable {
            let short = cost - self.gold;
            self.say(&format!("Not enough gold! Need {short} more."));
            return;
        }
        let kind = tower.kind;
        let cx = tower.cx;
        let cy = tower.cy;

        self.gold -= cost;
        if let Some(tower) = self.world.towers.get_mut(&tile) {
            tower.level += 1;
            if let super::RunStat::UpgradesBought(n) = &mut self.run_stat {
                *n += 1;
            }
            let reinforce = tower.reinforce_time();
            for cd in &mut tower.reinforce_cds {
                *cd = (*cd).min(reinforce);
            }
        }

        if kind == TowerKind::Barracks {
            let new_max = self.world.towers[&tile].defender_hp();
            for defender in &mut self.defenders {
                if defender.barracks == tile {
                    let delta = new_max - defender.max_hp;
                    defender.max_hp = new_max;
                    defender.hp = (defender.hp + delta.max(0.0)).min(new_max);
                }
            }
        }

        self.puff(
            cx as f32,
            cy as f32 + 4.0,
            18,
            &[0xfff5de, 0xefc576, 0x91d7ce],
            26.0,
            0.7,
            0.0,
            false,
            2,
            6.0,
        );
        self.fx.push(Fx::Ring {
            x: cx as f32,
            y: cy as f32,
            r0: 5.0,
            r1: 26.0,
            ry_scale: 1.0,
            cols: vec![0xfff5de, 0xefc576],
            life: 0.5,
            age: 0.0,
        });
        self.floater(
            cx as f32 - 10.0,
            cy as f32 - 10.0,
            "UPGRADED".into(),
            0xe8bf63,
            0.5,
        );
        self.say("Tower upgraded");
    }

    pub fn set_tower_target_mode(&mut self, tile: (i32, i32), mode: TargetMode) {
        if let Some(tower) = self.world.towers.get_mut(&tile) {
            if tower.kind != TowerKind::Barracks {
                tower.target_mode = mode;
            }
        }
    }

    // Drawing

    pub fn draw_tower_menu(&self, fb: &mut Screen) {
        if self.level_state != super::LevelState::Playing {
            return;
        }
        let Some(menu) = self.tower_menu else {
            return;
        };
        let Some(tower) = self.world.towers.get(&menu.tile) else {
            return;
        };
        let panel = self.tower_menu_panel_rect();
        if panel.x1 <= panel.x0 || panel.y1 <= panel.y0 {
            return;
        }

        let revealed = self.tower_menu_revealed_px(menu, panel);
        if revealed == 0 {
            return;
        }
        let top_px = (panel.y0 * 2) as i32;
        let clip = Clip {
            x0: 0,
            y0: top_px,
            x1: fb.pw as i32,
            y1: top_px + revealed as i32,
        };

        rect_fill(
            fb,
            panel.x0 as i32,
            top_px,
            panel.x1 as i32,
            (panel.y1 * 2) as i32,
            UI_PANEL,
            clip,
        );
        rect_outline(
            fb,
            panel.x0 as i32,
            top_px,
            panel.x1 as i32,
            (panel.y1 * 2) as i32,
            mix_colors(UI_PANEL, UI_GOLD, 0.45),
            clip,
        );

        // Hide HUD text underneath the revealed part of the popup, including
        // its first partly visible row so no glyph pokes past the wipe edge.
        let covered = CellRect {
            x0: panel.x0,
            y0: panel.y0,
            x1: panel.x1,
            y1: (panel.y0 + revealed.div_ceil(2)).min(panel.y1),
        };
        fb.tx.retain(|&(row, col), _| !covered.contains(col, row));

        // Text only appears on rows the wipe has fully uncovered.
        let text_rows = panel.y0 + revealed / 2;
        let inner = panel.x1.saturating_sub(panel.x0 + 4);
        if panel.y0 < text_rows {
            let title = match menu.page {
                TowerMenuPage::Actions => tower.kind.data().name,
                TowerMenuPage::Target => "Target priority",
                TowerMenuPage::ConfirmSell => "Sell this tower?",
            };
            let level = format!(" Lv {} ", tower.level);
            let title = fit(&format!(" {title} "), inner.saturating_sub(level.len()));
            fb.text_bold(panel.y0, panel.x0 + 1, &title, UI_GOLD, UI_PANEL);
            if inner >= level.len() {
                fb.text(
                    panel.y0,
                    panel.x1 - level.len() - 1,
                    &level,
                    UI_FG,
                    UI_PANEL,
                );
            }
        }
        let selected = menu.sel;
        for index in 0..self.tower_menu_item_count() {
            let rect = self.tower_menu_item_rect(index);
            if rect.y0 >= text_rows || rect.y1 <= rect.y0 || rect.x1 <= rect.x0 {
                continue;
            }
            let is_current_target = menu.page == TowerMenuPage::Target
                && TargetMode::ALL.get(index) == Some(&tower.target_mode);
            let is_upgrade = menu.page == TowerMenuPage::Actions && index == 0;
            let item_selected = index == selected;
            let can_upgrade = is_upgrade && !tower.is_max_level();
            let unaffordable = can_upgrade && self.gold < tower.upgrade_cost();
            let flash = menu
                .upgrade_flash
                .filter(|&(_, until)| is_upgrade && self.t < until);
            let (fg, bg) = match flash {
                Some((UpgradeFlash::Purchased, _)) => (UI_BG, UI_GREEN),
                Some((UpgradeFlash::Unaffordable, _)) if unaffordable => (UI_BG, UI_RED),
                _ if unaffordable => (UI_FG, UPGRADE_UNAFFORDABLE_BG),
                _ if can_upgrade && index == selected => (UI_FG, UPGRADE_AFFORDABLE_SELECTED_BG),
                _ if can_upgrade => (UI_FG, UPGRADE_AFFORDABLE_BG),
                _ if is_upgrade => (UI_DIM, UI_SELECT),
                _ if is_current_target => (UI_GOLD, UI_SELECT),
                _ => (UI_FG, UI_SELECT),
            };
            let bg = if item_selected && !can_upgrade {
                mix_colors(bg, UI_FG, 0.08)
            } else if !item_selected && bg != UI_RED && bg != UI_GREEN {
                mix_colors(bg, UI_PANEL, 0.12)
            } else {
                bg
            };
            let marker = if item_selected {
                '▶'
            } else if is_current_target {
                '•'
            } else {
                ' '
            };
            let width = rect.x1.saturating_sub(rect.x0);
            let (label, value) = self.tower_menu_row(index);
            let value = fit(&value, width.saturating_sub(3));
            let label_width =
                width.saturating_sub(2 + value.chars().count() + usize::from(!value.is_empty()));
            let text = format!(
                "{marker} {:<pad$}",
                fit(label, label_width),
                pad = width.saturating_sub(2)
            );
            fb.text(rect.y0, rect.x0, &text, fg, bg);
            if item_selected && !can_upgrade {
                let sells_tower = match menu.page {
                    TowerMenuPage::Actions => index + 1 == self.tower_menu_item_count(),
                    TowerMenuPage::ConfirmSell => index == 0,
                    TowerMenuPage::Target => false,
                };
                let color = if sells_tower { UI_RED } else { UI_GOLD };
                fb.text(rect.y0, rect.x0, "▶", color, bg);
            }
            if !value.is_empty() {
                let value_fg = if (can_upgrade || menu.page == TowerMenuPage::ConfirmSell)
                    && flash.is_none()
                {
                    UI_GOLD
                } else {
                    fg
                };
                fb.text_bold(
                    rect.y0,
                    rect.x1 - 1 - value.chars().count(),
                    &value,
                    value_fg,
                    bg,
                );
            }
        }

        if menu.page != TowerMenuPage::Target {
            let detail = self.tower_menu_detail(selected);
            let row = panel.y0 + 1 + self.tower_menu_item_count();
            if row < text_rows {
                fb.text(row, panel.x0 + 2, &fit(&detail, inner), UI_DIM, UI_PANEL);
            }
        }
    }

    fn tower_menu_detail(&self, selected: usize) -> String {
        let Some(menu) = self.tower_menu else {
            return String::new();
        };
        let Some(tower) = self.world.towers.get(&menu.tile) else {
            return String::new();
        };
        match menu.page {
            TowerMenuPage::Actions => {
                let sell_index = if tower.kind == TowerKind::Barracks {
                    1
                } else {
                    2
                };
                if selected == 0 {
                    if tower.is_max_level() {
                        "Max level".to_string()
                    } else if self.gold < tower.upgrade_cost() {
                        let short = tower.upgrade_cost() - self.gold;
                        format!("Not enough gold! Need {short} more.")
                    } else {
                        upgrade_summary(tower.kind, tower.level + 1).to_string()
                    }
                } else if tower.kind != TowerKind::Barracks && selected == 1 {
                    "Choose enemy priority".to_string()
                } else if selected == sell_index {
                    format!("Refund {} gold (50%)", tower.sell_refund())
                } else {
                    String::new()
                }
            }
            TowerMenuPage::ConfirmSell => "Esc to keep this tower".to_string(),
            TowerMenuPage::Target => String::new(),
        }
    }
}

fn upgrade_summary(kind: TowerKind, level: u8) -> &'static str {
    match (kind, level) {
        (TowerKind::Archer, 3) => "+13 dmg, 30% pen, +10% spd",
        (TowerKind::Archer, _) => "+1 range, +4 dmg, 20% pen",
        (TowerKind::Catapult, 3) => "75 dmg, 0.6/s, +30% splash",
        (TowerKind::Catapult, _) => "+0.5 range, 0.5 shots/s",
        (TowerKind::Barracks, 3) => "225 HP, +16 dmg, 0.5s atk",
        (TowerKind::Barracks, _) => "+35 HP, +6 dmg, +20% atk",
        (TowerKind::Chapel, 3) => "220 dmg, 2.6s, 85% pen",
        (TowerKind::Chapel, _) => "+0.5 rng, +40 dmg, 75% pen",
    }
}

fn fit(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}
