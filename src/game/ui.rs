//! HUD and navigation.

use std::borrow::Cow;
use std::ops::Range;

use crate::data::*;
use crate::gfx::*;
use crate::levels::LEVELS;

use super::{CellRect, Game, LevelState};

pub(super) const HUD_TITLE: &str = " TERMIGATE_TD ";
const MENU_ICON: &str = "[menu]";
const MENU_CAP: &str = " Esc ";
const MENU_LABEL: &str = "Menu";
const SHORTCUT_BG: u32 = 0x34323a;
const TOWER_DESCRIPTION_FG: u32 = 0xa59b94;
/// Seconds for a HUD detail line to replace itself completely.
pub(super) const LINE_WIPE_SECONDS: f32 = 0.06;
const VIEW_TABS: [&str; 2] = ["[battle]", "[bestiary]"];
const HUB_BESTIARY_TABS: [&str; 2] = ["[hub]", "[bestiary]"];
const HUB_TABS: [&str; 2] = ["[war map]", "[bestiary]"];

fn draw_keycap(fb: &mut Screen, row: usize, col: usize, cap: &str) {
    fb.text_bold(row, col, cap, UI_DIM, SHORTCUT_BG);
}

pub(super) fn fit_panel_text(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut fitted: String = text.chars().take(width - 1).collect();
    fitted.push('…');
    fitted
}

fn shortcut_width(shortcuts: &[(&str, &str)], gap: usize) -> usize {
    shortcuts
        .iter()
        .map(|(cap, label)| {
            cap.chars().count() + label.chars().count() + usize::from(!label.is_empty())
        })
        .sum::<usize>()
        + gap * shortcuts.len().saturating_sub(1)
}

pub(super) fn draw_panel_shortcuts(
    fb: &mut Screen,
    row: usize,
    cols: Range<usize>,
    shortcuts: &[(&str, &str)],
    separator: &str,
) -> usize {
    let gap = separator.chars().count();
    let padded = shortcut_width(shortcuts, gap) <= cols.len();
    let mut end = cols.start;
    for (index, &(cap, label)) in shortcuts.iter().enumerate() {
        let col = end + gap * usize::from(index > 0);
        let cap = if padded { cap } else { cap.trim() };
        let cap_end = col + cap.chars().count();
        if cap_end > cols.end {
            break;
        }
        if index > 0 {
            fb.text(row, end, separator, UI_DIM, UI_PANEL);
        }
        draw_keycap(fb, row, col, cap);
        end = cap_end;
        if !label.is_empty() && end < cols.end {
            let label_x = end + 1;
            let label = fit_panel_text(label, cols.end - label_x);
            fb.text(row, label_x, &label, UI_DIM, UI_PANEL);
            end = label_x + label.chars().count();
        }
    }
    end
}

fn draw_shortcut(fb: &mut Screen, row: usize, col: usize, cap: &str, label: &str) {
    draw_keycap(fb, row, col, cap);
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
        let width = if self.scene == super::Scene::Bestiary {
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
        if self.scene == super::Scene::Bestiary {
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

    fn view_tab_labels(&self) -> &[&str; 2] {
        if self.in_hub_bestiary() {
            &HUB_BESTIARY_TABS
        } else {
            &VIEW_TABS
        }
    }

    /// Hub navigation strip. War Map replaces the battle tab, because the gate
    /// is the only launch point in the keep.
    pub fn hub_tab_rects(&self) -> Vec<(usize, CellRect)> {
        Self::tab_rects(&HUB_TABS, self.viewport_cols, self.viewport_rows)
    }

    fn tab_start(labels: &[&str], cols: usize) -> usize {
        let total =
            labels.iter().map(|label| label.len()).sum::<usize>() + labels.len().saturating_sub(1);
        cols.saturating_sub(total)
    }

    fn tab_rects(labels: &[&str], cols: usize, rows: usize) -> Vec<(usize, CellRect)> {
        let row = rows.saturating_sub(1);
        let mut x = Self::tab_start(labels, cols);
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

    pub fn bestiary_scroll_rects(&self) -> [CellRect; 2] {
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

    fn wave_prompt(&self) -> Option<(String, String)> {
        if self.level_state != LevelState::Playing || self.wave_active {
            return None;
        }
        let count = self.waves.waves.len();
        if self.endless.is_some() {
            return self
                .is_preparing()
                .then(|| ("Start Endless".into(), String::new()));
        }
        if self.wave_spawned_all {
            if self.wave as usize >= count {
                return None;
            }
            let seconds = self.wave_timer.ceil() as i32;
            return Some((
                format!("Send wave {} early · {seconds}s", self.wave + 1),
                format!("  +{} gold", self.wave_skip_reward()),
            ));
        }
        Some((format!("Start wave {}/{count}", self.wave), String::new()))
    }

    fn wave_prompt_rect(&self, label: &str, reward: &str) -> CellRect {
        CellRect {
            x0: 1,
            y0: 1,
            x1: (5 + label.chars().count() + reward.len()).min(self.viewport_cols),
            y1: 2,
        }
    }

    pub fn wave_button_rect(&self) -> CellRect {
        self.wave_prompt().map_or(
            CellRect {
                x0: 1,
                y0: 1,
                x1: 1,
                y1: 2,
            },
            |(label, reward)| self.wave_prompt_rect(&label, &reward),
        )
    }

    pub(super) fn draw_wave_bar(&self, fb: &mut Screen) {
        if let Some((label, reward)) = self.wave_prompt() {
            let rect = self.wave_prompt_rect(&label, &reward);
            let hovered = self.pointer_cell.is_some_and(|(x, y)| rect.contains(x, y))
                && !self.menu_open()
                && !self.tutorial_active();
            let bg = if hovered { UI_SELECT } else { UI_BG };
            if hovered {
                fb.text_bold(1, 1, " E ", UI_BG, UI_CYAN);
            } else {
                draw_keycap(fb, 1, 1, " E ");
            }
            fb.text(1, 4, " ", UI_FG, bg);
            fb.text(1, 5, &label, UI_FG, bg);
            fb.text_bold(1, 5 + label.chars().count(), &reward, UI_GOLD, bg);
            return;
        }
        if self.level_state == LevelState::Playing && self.t < self.wave_confirmation_until {
            fb.text_bold(1, 1, " ✓ ", UI_BG, UI_GREEN);
            let label = format!(" Wave {} started", self.wave);
            fb.text(1, 4, &label, UI_GREEN, UI_PANEL);
            if self.wave_confirmation_gold > 0 {
                let reward = format!("  +{} gold", self.wave_confirmation_gold);
                fb.text_bold(1, 4 + label.len(), &reward, UI_GOLD, UI_PANEL);
            }
            return;
        }
        fb.text(1, 1, &self.wave_status_text(), UI_CYAN, UI_BG);
    }

    pub(super) fn wave_status_text(&self) -> String {
        if let Some(run) = &self.endless {
            if self.level_state == LevelState::Defeat {
                return self.endless_result_text().unwrap_or_default();
            }
            let theme = self
                .waves
                .waves
                .first()
                .map_or("Endless", |wave| wave.name.as_str());
            return if self.wave_spawned_all {
                let seconds = self.wave_timer.ceil() as i32;
                format!("{theme} · Next in {seconds}s · {} cleared", run.cleared)
            } else {
                format!("Wave {} · {theme} · {} cleared", self.wave, run.cleared)
            };
        }
        let count = self.waves.waves.len();
        let enemies = self.enemies.len();
        match self.level_state {
            LevelState::Victory => {
                "Victory - choose Return to keep, Next briefing, or Replay".into()
            }
            LevelState::Defeat => "Defeat · Choose an action".into(),
            LevelState::Playing if self.wave_active => {
                let remaining = self.wave_queue.len().saturating_sub(self.wave_queue_idx);
                format!(
                    "Wave {}/{count} · {remaining} left to arrive · {enemies} on the field",
                    self.wave
                )
            }
            LevelState::Playing => format!(
                "Wave {}/{count} · Kill the remaining enemies ({enemies} left)",
                self.wave
            ),
        }
    }

    /// Bottom navigation strip: menu icon, optional help, Bestiary scrolling and view tabs.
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
        if self.scene == super::Scene::Bestiary {
            let [up, down] = self.bestiary_scroll_rects();
            fb.text(
                row,
                up.x0,
                "▲",
                if self.bestiary_scroll > 0 {
                    UI_FG
                } else {
                    UI_DIM
                },
                UI_BG,
            );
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

        fb.hud_group(fb.hud_corner.map(|_| HudCorner::BottomRight), |fb| {
            for (index, rect) in tabs {
                let active = if hub {
                    index == 0 && self.war_table_open()
                } else {
                    self.scene.tab_index() == Some(index)
                };
                let (fg, bg) = if active {
                    (UI_BG, UI_GOLD)
                } else if self.scene == super::Scene::Bestiary || self.too_small {
                    (UI_FG, UI_PANEL)
                } else {
                    (UI_FG, UI_BG)
                };
                fb.text(row, rect.x0, labels[index], fg, bg);
            }
        });
    }

    pub(in crate::game) fn fps_label(&self) -> String {
        format!("{:.0} fps", self.fps)
    }

    fn draw_battle_stats(&self, fb: &mut Screen) {
        let cols = fb.cols;
        let label = format!(" {} ", self.level_title());
        let label_x = 1 + HUD_TITLE.len() + 1;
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
            if label_x + summary.len() < rc {
                fb.text_bold(0, x, HUD_TITLE, UI_BG, UI_GOLD);
                x = label_x;
            }
            if x + label.chars().count() + summary.len() + 3 < rc {
                fb.text(0, x, &label, UI_FG, UI_BG);
                x += label.chars().count() + 1;
            }
            fb.text(0, x, &summary, UI_GOLD, UI_BG);
            if x + summary.len() < rc {
                fb.hud_group(Some(HudCorner::TopRight), |fb| {
                    fb.text(0, rc, &right, UI_FG, UI_BG)
                });
            } else if self.paused {
                let pause_col = cols.saturating_sub(7);
                fb.hud_group(Some(HudCorner::TopRight), |fb| {
                    fb.text(0, pause_col, "PAUSED", UI_GOLD, UI_BG)
                });
            }
            return;
        }
        fb.text_bold(0, 1, HUD_TITLE, UI_BG, UI_GOLD);
        fb.text(0, label_x, &label, UI_DIM, UI_BG);
        for (text, color) in stats {
            fb.text(0, stats_x, text, color, UI_BG);
            stats_x += text.len();
        }
        fb.hud_group(Some(HudCorner::TopRight), |fb| {
            fb.text(0, rc, &right, UI_FG, UI_BG)
        });
    }

    pub(super) fn draw_hud(&self, fb: &mut Screen) {
        let r_bot = fb.rows - 2;
        fb.hud_group(Some(HudCorner::TopLeft), |fb| {
            self.draw_battle_stats(fb);
            self.draw_wave_bar(fb);
            let boss = self.enemies.iter().find(|e| e.alive && e.kind.is_boss());
            if let Some(boss) = boss {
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
        });
        fb.hud_group(Some(HudCorner::BottomLeft), |fb| {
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
            let detail = self.tower_detail();
            let (row, col) = if self.toast.1 > 0.0 || detail_col + detail.stats_width <= fb.cols {
                (r_bot, detail_col)
            } else {
                (r_bot.saturating_sub(1), 1)
            };
            let frame = self.detail_wipe.frame();
            let cells = if self.detail_wipe.target() == detail.cells.as_slice() {
                frame.as_ref()
            } else {
                // Nothing advanced the wipe yet (drawing without a frame, as
                // tests do), so show the settled line rather than a stale one.
                detail.cells.as_slice()
            };
            draw_styled_line(fb, row, col, cells);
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
        });
    }

    /// The bottom-left line about the selected tower, or a toast that replaces
    /// it. Built once so the wipe target and the renderer always agree.
    fn tower_detail(&self) -> TowerDetail {
        let mut cells = Vec::new();
        if self.toast.1 > 0.0 {
            if let Some(short) = self
                .toast
                .0
                .strip_prefix("Not enough gold! Need ")
                .and_then(|text| text.strip_suffix(" more."))
            {
                push_styled(&mut cells, "Not enough gold! Need ", UI_RED);
                push_styled_bold(&mut cells, short, UI_GOLD);
                push_styled(&mut cells, " more.", UI_RED);
            } else if let Some((wave, reward)) =
                self.toast.0.split_once(" (+").filter(|(wave, reward)| {
                    wave.starts_with("Wave ") && reward.ends_with(" gold)")
                })
            {
                push_styled(&mut cells, wave, UI_FG);
                push_styled_bold(&mut cells, &format!(" (+{reward}"), UI_GOLD);
            } else {
                push_styled(&mut cells, &self.toast.0, UI_RED);
            }
            return TowerDetail {
                stats_width: 0,
                cells,
            };
        }

        let sel = TORDER[self.sel].data();
        let cost = format!("{}g", sel.cost);
        let mut stats_width = 0;
        if let Some(rate) = sel.fire_rate() {
            let range = (sel.rng as i32 / TILE).to_string();
            let damage = sel.dmg.to_string();
            let rate = format!("{rate:.2}/s");
            stats_width += push_stat(&mut cells, "cost ", &cost, "", UI_GOLD);
            stats_width += push_stat(&mut cells, "  range ", &range, "", UI_CYAN);
            stats_width += push_stat(&mut cells, "  dmg ", &damage, "", UI_RED);
            stats_width += push_stat(&mut cells, "  rate ", &rate, "", UI_GREEN);
        } else {
            let defenders = super::BARRACKS_BASE_GARRISON.to_string();
            let respawn = format!("{}s", super::BARRACKS_RECHARGE);
            stats_width += push_stat(&mut cells, "cost ", &cost, "", UI_GOLD);
            stats_width += push_stat(&mut cells, "  defender ", &defenders, "", UI_CYAN);
            stats_width += push_stat(&mut cells, "  respawn ", &respawn, "", UI_GREEN);
        }
        push_styled(&mut cells, "  ", TOWER_DESCRIPTION_FG);
        push_styled(&mut cells, sel.lore, TOWER_DESCRIPTION_FG);
        TowerDetail { stats_width, cells }
    }

    /// Advance the detail-line wipe. Called once per simulation step so drawing
    /// stays a pure read of the state.
    pub(super) fn update_detail_wipe(&mut self, dt: f32) {
        if self.scene == super::Scene::Hub {
            let (text, color) = self.hub_detail();
            self.hub_detail_wipe
                .set_target(styled_line(&text, color), dt);
        } else {
            self.detail_wipe.set_target(self.tower_detail().cells, dt);
        }
    }

    /// The scratch text layer contains UI emitted this frame. World labels and
    /// startup noise in the destination cannot contribute to panel geometry.
    pub(super) fn draw_hud_background(
        &mut self,
        fb: &mut Screen,
        layer: &mut Screen,
        panels: bool,
    ) {
        self.hud_panels.clear();
        let visible = panels
            && !self.menu_open()
            && !self.war_table_open()
            && !self.hub_upgrade_menu_open()
            && (self.scene != super::Scene::Battle
                || self.level_state == super::LevelState::Playing);
        if !visible {
            layer.hud_bounds.clear();
            return;
        }
        for (left, right) in [
            (HudCorner::TopLeft, HudCorner::TopRight),
            (HudCorner::BottomLeft, HudCorner::BottomRight),
        ] {
            let left = layer.hud_bounds.rows(left);
            let right = layer.hud_bounds.rows(right);
            let left_width = left
                .iter()
                .map(|r| r.x1 + 1)
                .max()
                .unwrap_or(0)
                .min(fb.cols);
            let right_start = right
                .iter()
                .map(|r| r.x0.saturating_sub(1))
                .min()
                .unwrap_or(fb.cols);
            for row in left {
                let limit = if right.iter().any(|r| r.y0 == row.y0) {
                    right_start.saturating_sub(1).max(row.x1)
                } else {
                    fb.cols
                };
                self.hud_panels.push(CellRect {
                    x0: 0,
                    x1: left_width.min(limit),
                    ..*row
                });
            }
            for row in right {
                let left_end = left.iter().find(|r| r.y0 == row.y0).map_or(0, |r| r.x1);
                self.hud_panels.push(CellRect {
                    x0: right_start.max(left_end),
                    x1: fb.cols,
                    ..*row
                });
            }
        }
        layer.hud_bounds.clear();
        for rect in &self.hud_panels {
            for y in rect.y0 * 2..rect.y1 * 2 {
                for pixel in &mut fb.cur[y * fb.pw + rect.x0..y * fb.pw + rect.x1] {
                    *pixel = shade_color(*pixel, 0.5);
                }
            }
        }
    }

    pub(super) fn overlay_hud_text(&self, fb: &mut Screen, layer: &mut Screen) {
        let shaded = !self.hud_panels.is_empty();
        fb.tx.extend(layer.tx.drain().map(|(pos, mut cell)| {
            cell.scene_bg = cell.hud_corner.take().is_some() && shaded && cell.bg == UI_BG;
            (pos, cell)
        }));
    }

    pub(crate) fn hud_contains(&self, col: usize, row: usize) -> bool {
        self.hud_panels.iter().any(|r| r.contains(col, row))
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

    fn result_has_stat(&self) -> bool {
        match self.level_state {
            LevelState::Victory => self.last_result.as_ref().is_some_and(|r| !r.first_clear),
            LevelState::Defeat => self.endless_result.is_some(),
            LevelState::Playing => false,
        }
    }

    fn result_summary_rows(&self) -> usize {
        // A replay normally fits its stat on the spare milestone row.
        let has_milestone = self
            .last_result
            .as_ref()
            .is_some_and(|r| r.campaign_complete);
        4 + usize::from(self.result_has_stat() && (self.endless.is_some() || has_milestone))
    }

    fn result_header_rows(&self) -> usize {
        let spacer = self.level_state == LevelState::Victory && self.viewport_rows >= 15;
        self.result_summary_rows() + usize::from(spacer)
    }

    fn result_panel_rect(&self) -> CellRect {
        let width = self.viewport_cols.saturating_sub(4).clamp(20, 48);
        let actions = self.result_actions().len();
        let height = (self.result_header_rows() + 3 + actions)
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
                let y = panel.y0 + self.result_header_rows() + index;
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
        let capacity = panel
            .y1
            .saturating_sub(2)
            .saturating_sub(panel.y0 + self.result_header_rows());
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

        let defeat = self.level_state == LevelState::Defeat;
        let edge = mix_colors(UI_PANEL, color, 0.35);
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
            edge,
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
        let heading = Self::fit_result(&format!(" {title} "), inner);
        fb.text_bold(panel.y0, centered(&heading), &heading, color, UI_PANEL);

        let name = LEVELS
            .get(self.level_index)
            .map_or("Unknown", |def| def.name);
        let subtitle = match self.level_state {
            super::LevelState::Victory => {
                format!("Level {} · {name}", self.level_index + 1)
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
                    "Campaign complete".to_string()
                } else if let Some(next) = result.unlocked {
                    format!("Unlocked · {}", LEVELS[next].name)
                } else {
                    String::new()
                };
                let milestone = Self::fit_result(&milestone, inner);
                fb.text(
                    panel.y0 + 3,
                    centered(&milestone),
                    &milestone,
                    UI_GOLD,
                    UI_PANEL,
                );

                let lives = format!("{} lives remaining", result.lives);
                let reward = if result.first_clear {
                    format!("  +{} peasants", result.reward)
                } else {
                    String::new()
                };
                let start = left + inner.saturating_sub(lives.len() + reward.len()) / 2;
                fb.text(panel.y0 + 2, start, &lives, UI_GREEN, UI_PANEL);
                fb.text_bold(
                    panel.y0 + 2,
                    start + lives.len(),
                    &reward,
                    UI_GOLD,
                    UI_PANEL,
                );
                String::new()
            }
            (super::LevelState::Defeat, _) => match (self.endless.as_ref(), self.endless_result) {
                (Some(_), Some((waves, payout))) => {
                    let payout = format!(
                        "+{payout} {}",
                        if payout == 1 { "peasant" } else { "peasants" }
                    );
                    let slain = format!("Enemies slain  {}", self.kills);
                    let slain = if payout.len() + 1 + slain.len() > inner {
                        format!("Slain {}", self.kills)
                    } else {
                        slain
                    };
                    let payout = Self::fit_result(&payout, inner.saturating_sub(slain.len() + 1));
                    fb.text(panel.y0 + 3, left, &payout, UI_CYAN, UI_PANEL);
                    fb.text_bold(
                        panel.y0 + 3,
                        left + inner.saturating_sub(slain.len()),
                        &slain,
                        UI_FG,
                        UI_PANEL,
                    );
                    match waves {
                        0 => format!("Expedition ended on wave {}", self.wave),
                        1 => "1 wave cleared".to_string(),
                        _ => format!("{waves} waves cleared"),
                    }
                }
                _ => {
                    let wave = format!("Wave {}/{}", self.wave, self.waves.waves.len());
                    let slain = format!("Enemies slain  {}", self.kills);
                    let slain = if wave.len() + 3 + slain.len() > inner {
                        format!("Slain {}", self.kills)
                    } else {
                        slain
                    };
                    let start = left + inner.saturating_sub(wave.len() + 3 + slain.len()) / 2;
                    let row = panel.y0 + 2;
                    fb.text_bold(row, start, &wave, UI_CYAN, UI_PANEL);
                    fb.text(row, start + wave.len() + 1, "│", edge, UI_PANEL);
                    fb.text_bold(row, start + wave.len() + 3, &slain, UI_FG, UI_PANEL);
                    String::new()
                }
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
        if self.result_has_stat() {
            let stat = Self::fit_result(&self.run_stat.to_string(), inner);
            fb.text(
                panel.y0 + self.result_summary_rows() - 1,
                if defeat { left } else { centered(&stat) },
                &stat,
                UI_FG,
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
            let label = Self::fit_result(&label, width);
            let text = format!("  {label:<width$}");
            if focused {
                let bg = mix_colors(UI_PANEL, color, 0.18);
                fb.text_bold(row, left, &text, UI_FG, bg);
                fb.text_bold(row, left, "▌", color, bg);
            } else {
                fb.text(row, left, &text, UI_DIM, UI_PANEL);
            }
        }

        let row = panel.y1.saturating_sub(2);
        if row <= panel.y0 {
            return;
        }
        if self.result_visible_actions().len() < self.result_actions().len() {
            let hint = Self::fit_result("‹ Previous      Next ›", inner);
            fb.text(row, centered(&hint), &hint, UI_DIM, UI_PANEL);
        } else {
            let shortcuts = [(" ↑/↓ ", "Navigate"), (" Enter ", "Select")];
            let width = shortcut_width(&shortcuts, 2);
            let start = left + inner.saturating_sub(width) / 2;
            draw_panel_shortcuts(fb, row, start..left + inner, &shortcuts, "  ");
        }
    }
}

fn tower_card_label(index: usize, kind: TowerKind) -> String {
    format!(" [{}] {} ", index + 1, kind.data().name)
}

/// One character of a HUD line and the colour it is drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct StyledChar {
    ch: char,
    fg: u32,
    bold: bool,
}

/// Build a one-colour HUD line.
pub(super) fn styled_line(text: &str, fg: u32) -> Vec<StyledChar> {
    text.chars()
        .map(|ch| StyledChar {
            ch,
            fg,
            bold: false,
        })
        .collect()
}

fn push_styled(cells: &mut Vec<StyledChar>, text: &str, fg: u32) {
    cells.extend(text.chars().map(|ch| StyledChar {
        ch,
        fg,
        bold: false,
    }));
}

fn push_styled_bold(cells: &mut Vec<StyledChar>, text: &str, fg: u32) {
    cells.extend(text.chars().map(|ch| StyledChar { ch, fg, bold: true }));
}

/// Append one stat span and return its width in terminal cells.
fn push_stat(
    cells: &mut Vec<StyledChar>,
    label: &str,
    value: &str,
    suffix: &str,
    color: u32,
) -> usize {
    push_styled(cells, label, UI_DIM);
    push_styled(cells, value, color);
    push_styled(cells, suffix, UI_DIM);
    label.len() + value.len() + suffix.len()
}

/// The bottom-left line about the selected tower.
struct TowerDetail {
    /// Width of the stats that precede the description, used to place the line.
    stats_width: usize,
    cells: Vec<StyledChar>,
}

/// Draw a coloured line, grouping equal colours into a few text runs.
pub(super) fn draw_styled_line(fb: &mut Screen, row: usize, col: usize, cells: &[StyledChar]) {
    let mut start = 0;
    while start < cells.len() {
        let fg = cells[start].fg;
        let bold = cells[start].bold;
        let mut end = start + 1;
        while end < cells.len() && cells[end].fg == fg && cells[end].bold == bold {
            end += 1;
        }
        let run: String = cells[start..end].iter().map(|cell| cell.ch).collect();
        if bold {
            fb.text_bold(row, col + start, &run, fg, UI_BG);
        } else {
            fb.text(row, col + start, &run, fg, UI_BG);
        }
        start = end;
    }
}

/// A HUD line that wipes in when its contents change. New characters replace
/// the old ones from the left while the width moves toward the new length at a
/// constant rate, so growth and shrinkage feel equally paced and the
/// translucent panel behind the line grows or shrinks one character at a time.
#[derive(Default)]
pub(super) struct LineWipe {
    from: Vec<StyledChar>,
    to: Vec<StyledChar>,
    elapsed: f32,
}

impl LineWipe {
    /// Aim at `line`. A change restarts the wipe from the frame that is on
    /// screen, so switching again mid-wipe never jumps.
    pub(super) fn set_target(&mut self, line: Vec<StyledChar>, dt: f32) {
        if line != self.to {
            self.from = self.frame().into_owned();
            self.to = line;
            self.elapsed = 0.0;
        }
        self.elapsed = (self.elapsed + dt).min(LINE_WIPE_SECONDS);
    }

    pub(super) fn target(&self) -> &[StyledChar] {
        &self.to
    }

    /// The line as it should appear this frame. Borrows the target once the
    /// wipe has settled, so a finished line costs nothing to draw.
    pub(super) fn frame(&self) -> Cow<'_, [StyledChar]> {
        let progress = (self.elapsed / LINE_WIPE_SECONDS).clamp(0.0, 1.0);
        if progress >= 1.0 {
            return Cow::Borrowed(&self.to);
        }

        let from_len = self.from.len();
        let to_len = self.to.len();
        // Move the width toward the new length at a constant rate in both
        // directions. Scaling this by the new length instead would keep a
        // longer line at its old width until the sweep passed the old end,
        // squeezing all growth into the last fraction of the animation.
        let width = if to_len >= from_len {
            from_len + (progress * (to_len - from_len) as f32).ceil() as usize
        } else {
            from_len - (progress * (from_len - to_len) as f32).ceil() as usize
        };
        // Rewrite the overlapping characters from the left across the wipe.
        let rewritten = (progress * from_len.min(to_len) as f32).ceil() as usize;

        let mut cells = Vec::with_capacity(width);
        for index in 0..width {
            let cell = if index < rewritten {
                self.to[index]
            } else if index < from_len {
                self.from[index]
            } else {
                // Growth beyond the old line: the extra characters are new.
                self.to[index]
            };
            cells.push(cell);
        }
        Cow::Owned(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(text: &str) -> Vec<StyledChar> {
        text.chars()
            .map(|ch| StyledChar {
                ch,
                fg: UI_FG,
                bold: false,
            })
            .collect()
    }

    fn shown(wipe: &LineWipe) -> String {
        wipe.frame().iter().map(|cell| cell.ch).collect()
    }

    /// Put `text` on screen and let the wipe settle.
    fn settle(wipe: &mut LineWipe, text: &str) {
        wipe.set_target(styled(text), LINE_WIPE_SECONDS);
    }

    #[test]
    fn wipe_replaces_characters_from_the_left() {
        let mut wipe = LineWipe::default();
        settle(&mut wipe, "abcdef");

        wipe.set_target(styled("ABCDEF"), 0.0);
        assert_eq!(shown(&wipe), "abcdef", "the change must not jump");

        wipe.set_target(styled("ABCDEF"), LINE_WIPE_SECONDS * 0.5);
        assert_eq!(shown(&wipe), "ABCdef");

        wipe.set_target(styled("ABCDEF"), LINE_WIPE_SECONDS);
        assert_eq!(shown(&wipe), "ABCDEF");
    }

    #[test]
    fn wipe_extends_past_a_shorter_old_line() {
        let mut wipe = LineWipe::default();
        settle(&mut wipe, "abc");

        wipe.set_target(styled("abcdef"), 0.0);
        assert_eq!(shown(&wipe), "abc");

        // Growth is spread across the whole wipe: the overlap is rewritten
        // while the extra characters appear at the end.
        wipe.set_target(styled("abcdef"), LINE_WIPE_SECONDS * 0.5);
        assert_eq!(shown(&wipe), "abcde");

        wipe.set_target(styled("abcdef"), LINE_WIPE_SECONDS);
        assert_eq!(shown(&wipe), "abcdef");
    }

    #[test]
    fn growing_and_shrinking_move_at_the_same_rate() {
        let mut grow = LineWipe::default();
        settle(&mut grow, "abc");
        let mut shrink = LineWipe::default();
        settle(&mut shrink, "abcdef");

        let step = LINE_WIPE_SECONDS * 0.5;
        grow.set_target(styled("abcdef"), step);
        shrink.set_target(styled("abc"), step);

        let grown = grow.frame().len() - "abc".len();
        let shrunk = "abcdef".len() - shrink.frame().len();
        assert_eq!(grown, shrunk);
        assert_eq!(grown, 2);
    }

    #[test]
    fn wipe_retracts_a_shorter_line_from_its_end() {
        let mut wipe = LineWipe::default();
        settle(&mut wipe, "abcdef");

        wipe.set_target(styled("xy"), 0.0);
        assert_eq!(shown(&wipe), "abcdef");

        wipe.set_target(styled("xy"), LINE_WIPE_SECONDS * 0.5);
        assert_eq!(shown(&wipe), "xbcd");

        wipe.set_target(styled("xy"), LINE_WIPE_SECONDS);
        assert_eq!(shown(&wipe), "xy");
    }

    #[test]
    fn wipe_restarts_from_the_frame_on_screen() {
        let mut wipe = LineWipe::default();
        settle(&mut wipe, "abcdef");

        wipe.set_target(styled("ABCDEF"), LINE_WIPE_SECONDS * 0.5);
        assert_eq!(shown(&wipe), "ABCdef");

        wipe.set_target(styled("123456"), 0.0);
        assert_eq!(shown(&wipe), "ABCdef", "a second switch keeps the mix");

        wipe.set_target(styled("123456"), LINE_WIPE_SECONDS);
        assert_eq!(shown(&wipe), "123456");
    }
}
