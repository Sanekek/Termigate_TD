//! HUD and the bestiary / armory.

use crate::data::*;
use crate::gfx::*;
use crate::levels::LEVELS;
use crate::sprites::SpriteMap;
use crate::world::{dirt_px, grass_px};

use super::draw::blit_scaled_sprite_pixels;
use super::{CellRect, Game};

const MENU_ICON: &str = "[menu]";
const MENU_CAP: &str = " Esc ";
const MENU_LABEL: &str = "Menu";
const SHORTCUT_BG: u32 = 0x34323a;
const TOWER_DESCRIPTION_FG: u32 = 0xa59b94;
const VIEW_TABS: [&str; 3] = ["[battle]", "[bestiary]", "[armory]"];
const HUB_GALLERY_TABS: [&str; 3] = ["[hub]", "[bestiary]", "[armory]"];
const HUB_TABS: [&str; 3] = ["[war map]", "[bestiary]", "[armory]"];

fn draw_shortcut(fb: &mut Screen, row: usize, col: usize, cap: &str, label: &str) {
    fb.text_bold(row, col, cap, UI_DIM, SHORTCUT_BG);
    fb.text(row, col + cap.chars().count() + 1, label, UI_FG, UI_BG);
}

/// A clickable choice on the victory/defeat panel. The panel is the only way
/// out of a finished run, so every outcome is an explicit button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResultAction {
    Keep,
    Next,
    WarMap,
    Replay,
}

impl Game {
    // Mouse hit areas

    pub fn menu_icon_rect(&self) -> CellRect {
        let row = self.viewport_rows.saturating_sub(1);
        let width = if self.scene.is_gallery() {
            MENU_ICON.len()
        } else {
            MENU_CAP.len() + 1 + MENU_LABEL.len()
        };
        CellRect {
            x0: 0,
            y0: row,
            x1: width,
            y1: self.viewport_rows,
        }
    }

    pub(super) fn draw_menu_icon(&self, fb: &mut Screen) {
        let row = self.menu_icon_rect().y0;
        if self.scene.is_gallery() {
            let (fg, bg) = if self.menu_open() {
                (UI_BG, UI_GOLD)
            } else {
                (UI_GOLD, UI_PANEL)
            };
            fb.text(row, 0, MENU_ICON, fg, bg);
        } else {
            draw_shortcut(fb, row, 0, MENU_CAP, MENU_LABEL);
        }
    }

    pub fn view_tab_rects(&self) -> Vec<(usize, CellRect)> {
        Self::tab_rects(
            self.view_tab_labels(),
            self.viewport_cols,
            self.viewport_rows,
        )
    }

    fn view_tab_labels(&self) -> &[&str; 3] {
        if self.in_hub_gallery() {
            &HUB_GALLERY_TABS
        } else {
            &VIEW_TABS
        }
    }

    /// Hub navigation strip. War Map replaces the battle tab, because the gate
    /// is the only launch point in the keep.
    pub fn hub_tab_rects(&self) -> Vec<(usize, CellRect)> {
        Self::tab_rects(&HUB_TABS, self.viewport_cols, self.viewport_rows)
    }

    fn tab_rects(labels: &[&str], cols: usize, rows: usize) -> Vec<(usize, CellRect)> {
        let row = rows.saturating_sub(1);
        let total =
            labels.iter().map(|label| label.len()).sum::<usize>() + labels.len().saturating_sub(1);
        let mut x = cols.saturating_sub(total);
        let mut rects = Vec::with_capacity(labels.len());
        for (index, label) in labels.iter().enumerate() {
            rects.push((
                index,
                CellRect {
                    x0: x,
                    y0: row,
                    x1: x + label.len(),
                    y1: row + 1,
                },
            ));
            x += label.len() + 1;
        }
        rects
    }

    pub fn gallery_scroll_rects(&self) -> [CellRect; 2] {
        let row = self.viewport_rows.saturating_sub(1);
        [
            CellRect {
                x0: 7,
                y0: row,
                x1: 8,
                y1: row + 1,
            },
            CellRect {
                x0: 9,
                y0: row,
                x1: 10,
                y1: row + 1,
            },
        ]
    }

    pub fn tower_card_rects(&self) -> Vec<CellRect> {
        let row = self.viewport_rows.saturating_sub(2);
        let mut x = 1;
        let mut rects = Vec::with_capacity(TORDER.len());
        for (index, &kind) in TORDER.iter().enumerate() {
            let label = tower_card_label(index, kind);
            rects.push(CellRect {
                x0: x,
                y0: row,
                x1: x + label.len(),
                y1: row + 1,
            });
            x += label.len() + 1;
        }
        rects
    }

    fn wave_bar_text(&self) -> String {
        let status = self.wave_status_text();
        if self.is_preparing() && status.chars().count() + 1 > self.viewport_cols {
            "PREPARE · Click or press E to start".into()
        } else {
            status
        }
    }

    pub fn wave_button_rect(&self) -> CellRect {
        let clickable = self.endless.is_none()
            || self.level_state != super::LevelState::Playing
            || self.is_preparing();
        let x1 = if clickable {
            (1 + self.wave_bar_text().chars().count()).min(self.viewport_cols)
        } else {
            1
        };
        CellRect {
            x0: 1,
            y0: 1,
            x1,
            y1: 2,
        }
    }

    /// Bottom navigation strip: menu icon, optional help, gallery scrolling and view tabs.
    pub(in crate::game) fn draw_nav_bar(&self, fb: &mut Screen, help: Option<&str>) {
        self.draw_nav_bar_with_help(fb, |fb, row, col, room| {
            if let Some(help) = help.filter(|_| room >= 8) {
                let text: String = help.chars().take(room).collect();
                fb.text(row, col, &text, UI_DIM, UI_BG);
            }
        });
    }

    pub(in crate::game) fn draw_nav_bar_with_shortcuts(
        &self,
        fb: &mut Screen,
        padded: &[(&str, &str)],
        compact: &[(&str, &str)],
    ) {
        const PADDED_GAP: usize = 3;
        const COMPACT_GAP: usize = 2;
        let padded_width = padded
            .iter()
            .map(|(cap, label)| cap.chars().count() + 1 + label.chars().count())
            .sum::<usize>()
            + PADDED_GAP * padded.len().saturating_sub(1);
        self.draw_nav_bar_with_help(fb, |fb, row, mut col, room| {
            let end = col + room;
            let (shortcuts, gap) = if room >= padded_width {
                (padded, PADDED_GAP)
            } else {
                (compact, COMPACT_GAP)
            };
            for &(cap, label) in shortcuts {
                let width = cap.chars().count() + 1 + label.chars().count();
                if col + width > end {
                    break;
                }
                draw_shortcut(fb, row, col, cap, label);
                col += width + gap;
            }
        });
    }

    fn draw_nav_bar_with_help(
        &self,
        fb: &mut Screen,
        draw_help: impl FnOnce(&mut Screen, usize, usize, usize),
    ) {
        let row = self.viewport_rows.saturating_sub(1);
        if row >= fb.rows {
            return;
        }

        self.draw_menu_icon(fb);

        let mut content_x = self.menu_icon_rect().x1 + 1;
        if self.scene.is_gallery() {
            let [up, down] = self.gallery_scroll_rects();
            let up_fg = if self.gallery_scroll > 0 {
                UI_FG
            } else {
                UI_DIM
            };
            fb.text(row, up.x0, "▲", up_fg, UI_BG);
            fb.text(row, down.x0, "▼", UI_FG, UI_BG);
            content_x = down.x1 + 1;
        }

        let hub = self.scene == super::Scene::Hub;
        let (labels, tabs) = if hub {
            (&HUB_TABS[..], self.hub_tab_rects())
        } else {
            (&self.view_tab_labels()[..], self.view_tab_rects())
        };
        let tabs_start = tabs.first().map_or(self.viewport_cols, |(_, rect)| rect.x0);
        let room = tabs_start.saturating_sub(1).saturating_sub(content_x);
        draw_help(fb, row, content_x, room);

        for (index, rect) in tabs {
            let active = if hub {
                if index == 0 {
                    self.war_table_open()
                } else {
                    self.scene.tab_index() == Some(index)
                }
            } else {
                self.scene.tab_index() == Some(index)
            };
            let (fg, bg) = if active {
                (UI_BG, UI_GOLD)
            } else {
                (UI_FG, UI_PANEL)
            };
            fb.text(row, rect.x0, labels[index], fg, bg);
        }
    }

    pub(in crate::game) fn fps_label(&self) -> String {
        format!("{:.0} fps", self.fps)
    }

    fn draw_battle_stats(&self, fb: &mut Screen) {
        let cols = fb.cols;
        let title = " Termigate TD ";
        let label = format!(" {} ", self.level_title());
        let label_x = 1 + title.len() + 1;
        let gold = self.gold.to_string();
        let lives = self.lives.to_string();
        let wave = if self.endless.is_some() {
            self.wave.to_string()
        } else {
            format!("{}/{}", self.wave, self.waves.waves.len())
        };
        let kills = self.kills.to_string();
        let mut stats_x = 44.max(label_x + label.chars().count());
        let right = format!(
            "{}| {} {}",
            if self.night { "NIGHT " } else { "DAY " },
            self.fps_label(),
            if self.paused { "| PAUSED" } else { "" }
        );
        let rc = cols.saturating_sub(right.len() + 2);
        let stats = [
            ("Gold ", UI_DIM),
            (gold.as_str(), UI_GOLD),
            ("   Lives ", UI_DIM),
            (lives.as_str(), UI_RED),
            ("   Wave ", UI_DIM),
            (wave.as_str(), UI_CYAN),
            ("   Slain ", UI_DIM),
            (kills.as_str(), UI_FG),
        ];
        let stats_width: usize = stats.iter().map(|(text, _)| text.len()).sum();
        if stats_x + stats_width >= rc {
            let summary = format!("Gold {gold}  Lives {lives}  Wave {wave}");
            let mut x = 1;
            if label.chars().count() + summary.len() + 4 < rc {
                fb.text(0, x, &label, UI_FG, UI_BG);
                x += label.chars().count() + 1;
            }
            fb.text(0, x, &summary, UI_GOLD, UI_BG);
            if x + summary.len() < rc {
                fb.text(0, rc, &right, UI_FG, UI_BG);
            } else if self.paused {
                fb.text(0, cols.saturating_sub(7), "PAUSED", UI_GOLD, UI_BG);
            }
            return;
        }
        fb.text(0, 1, title, UI_BG, UI_GOLD);
        fb.text(0, label_x, &label, UI_DIM, UI_BG);
        fb.text(0, rc, &right, UI_FG, UI_BG);
        for (text, color) in stats {
            fb.text(0, stats_x, text, color, UI_BG);
            stats_x += text.len();
        }
    }

    pub(in crate::game) fn draw_hud(&self, fb: &mut Screen) {
        let r_bot = fb.rows - 2;
        self.draw_battle_stats(fb);
        fb.text(1, 1, &self.wave_bar_text(), UI_CYAN, UI_BG);
        if let Some(boss) = self.enemies.iter().find(|e| e.alive && e.kind.is_boss()) {
            let filled = ((boss.hp.max(0.0) / boss.maxhp.max(1.0)) * 20.0).round() as usize;
            let bar = format!(
                "☠ {}  [{}{}]  {}/{}",
                boss.kind.data().name,
                "█".repeat(filled.min(20)),
                "░".repeat(20 - filled.min(20)),
                boss.hp.max(0.0) as i32,
                boss.maxhp as i32
            );
            fb.text(2, 1, &bar, 0xff9e85, UI_BG);
        }

        let cards = self.tower_card_rects();
        for (i, &k) in TORDER.iter().enumerate() {
            let d = k.data();
            let label = tower_card_label(i, k);
            let (fg, bg) = if i == self.sel && !self.observing {
                (UI_BG, UI_GOLD)
            } else {
                (if self.gold >= d.cost { UI_FG } else { 0xd09987 }, 0x281e30)
            };
            let rect = cards[i];
            fb.text(rect.y0, rect.x0, &label, fg, bg);
        }
        let detail_col = cards.last().map_or(3, |rect| rect.x1 + 3);
        let (msg, tm) = &self.toast;
        if *tm > 0.0 {
            fb.text(r_bot, detail_col, msg, UI_RED, UI_BG);
        } else {
            let sel = TORDER[self.sel].data();
            let cost = format!("{}g", sel.cost);
            if let Some(rate) = sel.fire_rate() {
                let range = (sel.rng as i32 / TILE).to_string();
                let damage = sel.dmg.to_string();
                let rate = format!("{rate:.2}/s");
                let stats = [
                    ("cost ", cost.as_str(), "", UI_GOLD),
                    ("  range ", &range, "", UI_CYAN),
                    ("  dmg ", &damage, "", UI_RED),
                    ("  rate ", &rate, "", UI_GREEN),
                ];
                draw_tower_details(fb, r_bot, detail_col, &stats, sel.lore);
            } else {
                let defenders = super::BARRACKS_BASE_GARRISON.to_string();
                let respawn = format!("{}s", super::BARRACKS_RECHARGE);
                let stats = [
                    ("cost ", cost.as_str(), "", UI_GOLD),
                    ("  ", &defenders, " defender", UI_CYAN),
                    ("  respawn ", &respawn, "", UI_GREEN),
                ];
                draw_tower_details(fb, r_bot, detail_col, &stats, sel.lore);
            }
        }
        if self.tower_menu_open() {
            self.draw_nav_bar(fb, Some("Esc back  •  Up/Down select  •  Enter confirm"));
        } else {
            let enter = if self.observing { "Inspect" } else { "Build" };
            self.draw_nav_bar_with_shortcuts(
                fb,
                &[
                    (" Enter ", enter),
                    (" 1–4 ", "Select tower"),
                    (" Shift+arrows ", "Pan"),
                ],
                &[("Enter", enter), ("1–4", "Tower"), ("Shift+↑↓←→", "Pan")],
            );
        }
    }

    // Result panel

    /// Outcome choices, in display order. A finished run never leaves on a
    /// timer; the player always chooses what happens next.
    pub fn result_actions(&self) -> Vec<(ResultAction, String)> {
        match self.level_state {
            super::LevelState::Victory => {
                let mut actions = vec![(ResultAction::Keep, "Return to keep".to_string())];
                if let Some(next) = self.next_level_index() {
                    if next != self.level_index {
                        actions.push((ResultAction::Next, format!("Next: Level {}", next + 1)));
                    }
                }
                actions.push((ResultAction::WarMap, "Open War Map".to_string()));
                actions.push((ResultAction::Replay, "Replay this level".to_string()));
                actions
            }
            super::LevelState::Defeat => vec![
                (
                    ResultAction::Replay,
                    if self.endless.is_some() {
                        "Start another expedition"
                    } else {
                        "Try again"
                    }
                    .to_string(),
                ),
                (ResultAction::WarMap, "Open War Map".to_string()),
                (ResultAction::Keep, "Return to keep".to_string()),
            ],
            super::LevelState::Playing => Vec::new(),
        }
    }

    fn result_panel_rect(&self) -> CellRect {
        let width = self.viewport_cols.saturating_sub(4).min(62).max(20);
        let actions = self.result_actions().len();
        let height = (7 + actions)
            .min(self.viewport_rows.saturating_sub(2))
            .max(4);
        let x0 = self.viewport_cols.saturating_sub(width) / 2;
        let y0 = self.viewport_rows.saturating_sub(height) / 2;
        CellRect {
            x0,
            y0,
            x1: (x0 + width).min(self.viewport_cols),
            y1: (y0 + height).min(self.viewport_rows),
        }
    }

    pub fn move_result_focus(&mut self, step: isize) {
        let len = self.result_actions().len();
        if len > 0 {
            self.result_focus =
                (self.result_focus as isize + step).rem_euclid(len as isize) as usize;
        }
    }

    pub fn result_action_rects(&self) -> Vec<(ResultAction, CellRect)> {
        let panel = self.result_panel_rect();
        let left = panel.x0 + 2;
        let right = panel.x1.saturating_sub(2).max(left + 1);
        self.result_visible_actions()
            .into_iter()
            .enumerate()
            .map(|(index, (action, _))| {
                let y = panel.y0 + 4 + index;
                (
                    action,
                    CellRect {
                        x0: left,
                        y0: y,
                        x1: right,
                        y1: (y + 1).min(panel.y1),
                    },
                )
            })
            .collect()
    }

    /// Page containing the focused action between the summary and footer.
    fn result_visible_actions(&self) -> Vec<(ResultAction, String)> {
        let panel = self.result_panel_rect();
        let capacity = panel.y1.saturating_sub(2).saturating_sub(panel.y0 + 4);
        let actions = self.result_actions();
        let start = if capacity >= actions.len() {
            0
        } else {
            (self.result_focus / capacity.max(1)) * capacity
        };
        actions.into_iter().skip(start).take(capacity).collect()
    }

    pub fn result_scroll_at(&self, col: usize, row: usize) -> Option<isize> {
        let panel = self.result_panel_rect();
        if panel.contains(col, row)
            && row == panel.y1.saturating_sub(2)
            && self.result_visible_actions().len() < self.result_actions().len()
        {
            Some(if col < (panel.x0 + panel.x1) / 2 {
                -1
            } else {
                1
            })
        } else {
            None
        }
    }

    pub fn result_action_at(&self, col: usize, row: usize) -> Option<ResultAction> {
        self.result_action_rects()
            .into_iter()
            .find(|(_, rect)| rect.contains(col, row))
            .map(|(action, _)| action)
    }

    /// Apply one outcome choice from the result panel.
    pub fn result_action(&mut self, action: ResultAction) {
        match action {
            ResultAction::Keep => self.open_kingdom(),
            ResultAction::Next => {
                if let Some(next) = self.next_level_index() {
                    self.begin_run(next);
                }
            }
            ResultAction::WarMap => self.open_war_table(),
            ResultAction::Replay => {
                if self.endless.is_some() {
                    self.begin_endless();
                } else {
                    self.begin_run(self.level_index);
                }
            }
        }
    }

    fn fit_result(text: &str, width: usize) -> String {
        if width == 0 {
            return String::new();
        }
        if text.chars().count() <= width {
            text.to_string()
        } else if width == 1 {
            "…".to_string()
        } else {
            let mut out: String = text.chars().take(width - 1).collect();
            out.push('…');
            out
        }
    }

    pub(in crate::game) fn draw_level_banner(&self, fb: &mut Screen) {
        if self.level_state == super::LevelState::Playing {
            return;
        }
        let panel = self.result_panel_rect();
        if panel.x1 <= panel.x0 + 2 || panel.y1 <= panel.y0 + 2 {
            return;
        }
        let (title, color) = match self.level_state {
            super::LevelState::Victory => ("Battlefield secured", UI_GOLD),
            super::LevelState::Defeat if self.endless.is_some() => {
                ("Endless expedition complete", UI_CYAN)
            }
            super::LevelState::Defeat => ("Defenses breached", UI_RED),
            super::LevelState::Playing => return,
        };

        for pixel in &mut fb.cur {
            *pixel = (*pixel >> 1) & 0x7f7f7f;
        }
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
        rect_outline(
            fb,
            panel.x0 as i32,
            (panel.y0 * 2) as i32,
            panel.x1 as i32,
            (panel.y1 * 2) as i32,
            color,
            clip,
        );
        // The panel is modal: hide battlefield text underneath it.
        fb.tx.clear();

        let inner = panel.x1.saturating_sub(panel.x0 + 4);
        let left = panel.x0 + 2;
        let centered = |text: &str| {
            panel.x0
                + panel
                    .x1
                    .saturating_sub(panel.x0)
                    .saturating_sub(text.chars().count())
                    / 2
        };
        fb.text(
            panel.y0,
            centered(&Self::fit_result(title, inner)),
            &Self::fit_result(title, inner),
            color,
            UI_PANEL,
        );

        let name = LEVELS
            .get(self.level_index)
            .map_or("Unknown", |def| def.name);
        let subtitle = match self.level_state {
            super::LevelState::Victory => {
                format!("Level {} - {name} cleared", self.level_index + 1)
            }
            _ if self.endless.is_some() => super::endless::MAPS[self.endless.as_ref().unwrap().map]
                .0
                .to_string(),
            _ => format!("Level {} - {name}", self.level_index + 1),
        };

        fb.text(
            panel.y0 + 1,
            centered(&Self::fit_result(&subtitle, inner)),
            &Self::fit_result(&subtitle, inner),
            UI_FG,
            UI_PANEL,
        );

        let detail = match (self.level_state, self.last_result.as_ref()) {
            (super::LevelState::Victory, Some(result)) => {
                let milestone = if result.campaign_complete {
                    "Campaign complete"
                } else if result.unlocked.is_some() {
                    "New battlefield unlocked"
                } else {
                    ""
                };
                fb.text(
                    panel.y0 + 3,
                    left,
                    &Self::fit_result(milestone, inner),
                    UI_GOLD,
                    UI_PANEL,
                );
                format!(
                    "{} lives remaining · +{} peasants",
                    result.lives, result.reward
                )
            }
            (super::LevelState::Defeat, _) => match (self.endless.as_ref(), self.endless_result) {
                (Some(_), Some((waves, payout))) => {
                    fb.text(
                        panel.y0 + 3,
                        left,
                        &format!(
                            "+{payout} {}",
                            if payout == 1 { "peasant" } else { "peasants" }
                        ),
                        UI_CYAN,
                        UI_PANEL,
                    );
                    match waves {
                        0 => format!("Expedition ended on wave {}", self.wave),
                        1 => "1 wave cleared".to_string(),
                        _ => format!("{waves} waves cleared"),
                    }
                }
                _ => format!("Reached wave {}", self.wave),
            },
            _ => String::new(),
        };
        if !detail.is_empty() {
            fb.text(
                panel.y0 + 2,
                left,
                &Self::fit_result(&detail, inner),
                UI_CYAN,
                UI_PANEL,
            );
        }
        for ((action, rect), (_, label)) in self
            .result_action_rects()
            .into_iter()
            .zip(self.result_visible_actions())
        {
            let row = rect.y0;
            let width = inner.saturating_sub(2);
            let focused = self.result_actions()[self.result_focus].0 == action;
            let marker = if focused { "> " } else { "  " };
            let label = match action {
                ResultAction::Replay => format!("{label} [R]"),
                ResultAction::WarMap => format!("{label} [M]"),
                _ => label,
            };
            let text = format!("{marker}{:<width$}", Self::fit_result(&label, width));
            let (fg, bg) = if focused {
                (UI_BG, color)
            } else {
                (UI_FG, 0x281e30)
            };
            fb.text(row, left, &text, fg, bg);
        }

        let hint = if self.result_visible_actions().len() < self.result_actions().len() {
            "‹ Previous      Next ›"
        } else {
            "↑/↓ or Tab to select · Enter to choose"
        };
        let hint_row = panel.y1.saturating_sub(2);
        if hint_row > panel.y0 {
            fb.text(
                hint_row,
                centered(&Self::fit_result(hint, inner)),
                &Self::fit_result(hint, inner),
                UI_DIM,
                UI_PANEL,
            );
        }
    }

    // Gallery

    pub(in crate::game) fn draw_gallery(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        fb.cur.fill(UI_BG);
        let full = Clip::full(fb.pw, fb.ph);
        let cols = fb.cols;
        let rows = fb.rows;
        let scene = self.scene;
        let t = self.t;

        struct GalleryEntry {
            key: &'static str,
            title: String,
            lore: &'static str,
            stats: String,
            fly: f32,
            is_monster: bool,
        }

        let entries: Vec<GalleryEntry> = if scene == super::Scene::Bestiary {
            crate::data::ORDER
                .iter()
                .map(|&k| {
                    let d = k.data();
                    let stats = format!(
                        "HP {} SPD {} {}g ARM {:.0}% GATE {}{}",
                        d.hp as i32,
                        d.spd as i32,
                        d.bounty,
                        d.armor * 100.0,
                        d.gate_damage,
                        if d.fly > 0.0 { " FLY" } else { "" }
                    );
                    GalleryEntry {
                        key: k.sprite_name(),
                        title: d.name.to_string(),
                        lore: d.lore,
                        stats,
                        fly: d.fly,
                        is_monster: true,
                    }
                })
                .collect()
        } else {
            let mut v: Vec<GalleryEntry> = crate::data::TORDER
                .iter()
                .map(|&k| {
                    let d = k.data();
                    let stats = if k == TowerKind::Barracks {
                        format!(
                            "Cost {}g  HP {:.0}  Dmg {}  Reinforce 15s",
                            d.cost,
                            super::DEFENDER_HP,
                            super::DEFENDER_DAMAGE
                        )
                    } else {
                        format!(
                            "Cost {}g  Rng {:.1}  Dmg {}  Rate {:.2}/s",
                            d.cost,
                            d.rng / TILE as f32,
                            d.dmg,
                            d.fire_rate().unwrap_or(0.0)
                        )
                    };
                    GalleryEntry {
                        key: k.sprite_name(),
                        title: d.name.to_string(),
                        lore: d.lore,
                        stats,
                        fly: 0.0,
                        is_monster: false,
                    }
                })
                .collect();
            v.push(GalleryEntry {
                key: "gate", title: "The Gate".into(),
                lore: "Hold the gate. Leaks cost lives, and the greater the monster the harder the blow. Torches burn all night.",
                stats: "Lives 20".into(), fly: 0.0, is_monster: false,
            });
            v
        };

        let title = if scene == super::Scene::Bestiary {
            "BESTIARY  -  creatures of the old forests"
        } else {
            "ARMORY  -  the kingdom's defenders"
        };
        fb.text(0, 2, &format!(" {} ", title), UI_BG, UI_GOLD);
        let n = entries.len();
        let maxw = entries.iter().map(|e| sprites[e.key].w).max().unwrap_or(16);
        let maxh = entries.iter().map(|e| sprites[e.key].h).max().unwrap_or(16);

        let mut best = None;
        for s in [3i32, 2, 1] {
            let cw = (36i32).max(maxw * s + 6);
            let cpr = 1i32.max((5i32).min((cols as i32 - 2) / (cw + 1)));
            let pph = maxh * s + 10;
            let ch = (pph + 1) / 2 + 6;
            let rows_needed = ((n as i32 + cpr - 1) / cpr) * (ch + 1) + 3;
            if rows_needed <= rows as i32
                && (cw * cpr.min(n as i32) + (cpr.min(n as i32) - 1)) <= cols as i32 - 2
            {
                best = Some((s, cw, cpr, pph, ch));
                break;
            }
        }
        let (s, cw, cpr, pph, ch) = best.unwrap_or_else(|| {
            let s = 1;
            let cw = 34;
            let cpr = 1i32.max((cols as i32 - 2) / 35);
            let pph = maxh + 10;
            let ch = (pph + 1) / 2 + 6;
            (s, cw, cpr, pph, ch)
        });

        let ncols = cpr.min(n as i32);
        let gx = (cols as i32 - (cw * ncols + (ncols - 1))) / 2;

        // Card rows start at text row 2 and take `ch` rows. Keep the footer
        // row clear and let Up/Down scroll through the remaining cards.
        let total_rows = ((n as i32 + cpr - 1) / cpr).max(1);
        let footer_row = rows.saturating_sub(1) as i32;
        let visible_rows = (((footer_row - 2 - ch) / (ch + 1)) + 1).max(1);
        let max_scroll = (total_rows - visible_rows).max(0);
        self.gallery_scroll = self.gallery_scroll.clamp(0, max_scroll);
        let scroll = self.gallery_scroll;

        for (i, entry) in entries.iter().enumerate() {
            let col = i as i32 % cpr;
            let card_row = i as i32 / cpr;
            if card_row < scroll {
                continue;
            }
            if card_row >= scroll + visible_rows {
                break;
            }
            let row = card_row - scroll;
            let cx = gx + col * (cw + 1);
            let cy = 2 + row * (ch + 1);
            let px0 = cx;
            let py0 = cy * 2;
            // Clip every card to its own panel *and* to the framebuffer so
            // partially visible rows can never index outside the screen.
            let pcl = Clip {
                x0: px0.max(0),
                y0: py0.max(0),
                x1: (px0 + cw).min(fb.pw as i32),
                y1: (py0 + pph).min(fb.ph as i32),
            };

            // Diorama background
            for y in 0..pph {
                for x in 0..cw {
                    let (gx_, gy_) = (x + i as i32 * 37, y + i as i32 * 19);
                    let c = if entry.is_monster
                        && y >= pph - 13 + if (x / 5 + i as i32) % 3 == 0 { 1 } else { 0 }
                    {
                        let dc = dirt_px(gx_, gy_);
                        if y == pph - 13 || y == pph - 12 {
                            0x69563a
                        } else {
                            dc
                        }
                    } else {
                        grass_px(gx_, gy_)
                    };
                    let yy = py0 + y;
                    let xx = px0 + x;
                    if yy >= 0 && (yy as usize) < fb.ph && xx >= 0 && (xx as usize) < fb.pw {
                        fb.cur[yy as usize * fb.pw + xx as usize] = c;
                    }
                }
            }
            rect_outline(fb, px0, py0, px0 + cw, py0 + pph, 0x6f6086, full);

            let sp = sprites.get_mut(entry.key).unwrap();
            let spw = sp.w;
            let sph = sp.h;
            let feet = py0 + pph - 7;
            let cxm = px0 + cw / 2;

            let lift = if entry.fly > 0.0 {
                let lft = (entry.fly * s as f32 * 0.25
                    + (t * 3.0 + i as f32).sin() * s as f32 * 0.6
                    + s as f32 * 0.6) as i32;
                ellipse_shade(fb, cxm, feet, 6 * s, 1.max(s), 0.7, pcl);
                lft
            } else if entry.is_monster {
                ellipse_shade(
                    fb,
                    cxm,
                    feet - 1,
                    (spw * s) / 2 - s,
                    2.max(s * 2 - 1),
                    0.62,
                    pcl,
                );
                0
            } else {
                ellipse_fill(fb, cxm, feet - s, 8 * s, 3 * s / 2 + 1, 0x6b6051, pcl);
                ellipse_fill(
                    fb,
                    cxm,
                    feet - 2 * s + 1,
                    7 * s,
                    (3 * s / 2 - 1).max(1),
                    0x978972,
                    pcl,
                );
                0
            };

            let frame = if entry.key == "catapult" {
                if (t * 0.8) as i32 % 3 == 0 && (t * 0.8).fract() < 0.3 {
                    1
                } else {
                    0
                }
            } else {
                (t * 3.0 + i as f32) as usize % sp.nframes
            };

            let raw = sp.get(frame, false, false, false);
            blit_scaled_sprite_pixels(
                fb,
                raw,
                cxm - (spw * s) / 2,
                feet + 1 - sph * s - lift,
                s,
                pcl,
                |color| color,
            );

            let r = cy + (pph + 1) / 2;
            let title_line = format!(" {}", entry.title);
            let padded = format!("{:<width$}", title_line, width = cw as usize);
            fb.text(r as usize, cx as usize, &padded, UI_GOLD, UI_PANEL);

            let wrapped = word_wrap(entry.lore, (cw - 2) as usize);
            for j in 0..3 {
                let ln = wrapped.get(j).map(|s| s.as_str()).unwrap_or("");
                let line = format!("{:<width$}", format!(" {}", ln), width = cw as usize);
                fb.text(
                    (r + 1 + j as i32) as usize,
                    cx as usize,
                    &line,
                    UI_FG,
                    UI_PANEL,
                );
            }
            let stats_ln = format!(
                "{:<width$}",
                format!(" {}", entry.stats),
                width = cw as usize
            );
            fb.text((r + 4) as usize, cx as usize, &stats_ln, UI_CYAN, UI_PANEL);
        }
        self.draw_nav_bar(
            fb,
            Some("↑/↓ or wheel scroll  •  Tab next view  •  Esc menu"),
        );
    }
}

fn tower_card_label(index: usize, kind: TowerKind) -> String {
    format!(" [{}] {} ", index + 1, kind.data().name)
}

fn draw_tower_details(
    fb: &mut Screen,
    card_row: usize,
    detail_col: usize,
    stats: &[(&str, &str, &str, u32)],
    description: &str,
) {
    let width: usize = stats
        .iter()
        .map(|(label, value, suffix, _)| label.len() + value.len() + suffix.len())
        .sum();
    let (row, mut col) = if detail_col + width <= fb.cols {
        (card_row, detail_col)
    } else {
        (card_row.saturating_sub(1), 1)
    };
    for &(label, value, suffix, color) in stats {
        fb.text(row, col, label, UI_DIM, UI_BG);
        col += label.len();
        fb.text(row, col, value, color, UI_BG);
        col += value.len();
        fb.text(row, col, suffix, UI_DIM, UI_BG);
        col += suffix.len();
    }
    if col + 2 < fb.cols {
        fb.text(row, col, "  ", TOWER_DESCRIPTION_FG, UI_BG);
        fb.text(row, col + 2, description, TOWER_DESCRIPTION_FG, UI_BG);
    }
}

fn word_wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        if cur.is_empty() {
            cur.push_str(word);
        } else if cur.len() + 1 + word.len() <= width {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur.clone());
            cur = word.to_string();
        }
        if lines.len() >= 3 {
            break;
        }
    }
    if !cur.is_empty() && lines.len() < 3 {
        lines.push(cur);
    }
    lines
}
