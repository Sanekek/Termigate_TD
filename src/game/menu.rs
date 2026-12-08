//! In-game menu, settings overlay, and the mouse/keyboard bindings that drive it.

use super::benchmark::{Run, BENCHMARK_DURATIONS, DEFAULT_BENCHMARK_DURATION, PRESETS};
use crate::data::*;
use crate::gfx::*;

use super::{ui::draw_panel_shortcuts, CellRect, Game, SaveAction, Scene};

pub const MAIN_MENU_ITEMS: [&str; 9] = [
    "Continue",
    "Restart",
    "Kingdom Hub",
    "Bestiary",
    "Settings",
    "Tutorial",
    "Benchmark",
    "Saves",
    "Quit (Q)",
];
pub const HUB_MENU_ITEMS: [&str; 7] = [
    "War Map",
    "Bestiary",
    "Settings",
    "Tutorial",
    "Benchmark",
    "Saves",
    "Quit (Q)",
];
const MAIN_BENCHMARK: usize = 6;
const HUB_BENCHMARK: usize = 4;
const MAIN_SAVES: usize = 7;
const HUB_SAVES: usize = 5;

const DEFAULT_BENCHMARK_PRESET: usize = 1;
const BENCHMARK_DURATION_ITEM: usize = PRESETS.len();
const BENCHMARK_START: usize = PRESETS.len() + 1;
const BENCHMARK_BACK: usize = PRESETS.len() + 2;
const BENCHMARK_ITEM_COUNT: usize = PRESETS.len() + 3;
const BENCHMARK_PANEL_WIDTH: usize = 78;
const BENCHMARK_PANEL_HEIGHT: usize = 18;
const BENCHMARK_MIN_COLS: usize = 64;
const BENCHMARK_MIN_ROWS: usize = 20;
const SAVE_ITEMS: [&str; 3] = ["Download save", "Import save", "Back"];
const IMPORT_ITEMS: [&str; 2] = ["Cancel", "Replace save"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuPage {
    Main,
    Hub,
    Settings,
    Benchmark {
        preset: usize,
        duration: usize,
    },
    Saves,
    ConfirmImport,
    #[cfg(not(target_arch = "wasm32"))]
    SavePath,
    ConfirmQuit,
}

#[derive(Clone, Copy, Debug)]
pub struct MenuState {
    pub page: MenuPage,
    pub sel: usize,
    scroll: usize,
    /// Settings only: the reset item asks for a second Enter before wiping a
    /// save, so a stray keypress cannot destroy progress.
    pub confirm_reset: bool,
}

impl MenuState {
    pub fn new() -> Self {
        Self {
            page: MenuPage::Main,
            sel: 0,
            scroll: 0,
            confirm_reset: false,
        }
    }
}

impl Game {
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub fn open_menu(&mut self) {
        self.close_tower_menu();
        let page = if self.scene == Scene::Hub {
            MenuPage::Hub
        } else {
            MenuPage::Main
        };
        let mut menu = MenuState::new();
        menu.page = page;
        self.menu = Some(menu);
    }

    pub(crate) fn open_benchmark(&mut self) {
        self.set_menu_page(
            MenuPage::Benchmark {
                preset: DEFAULT_BENCHMARK_PRESET,
                duration: DEFAULT_BENCHMARK_DURATION,
            },
            DEFAULT_BENCHMARK_PRESET,
        );
    }

    pub fn close_menu(&mut self) {
        self.menu = None;
        self.menu_before_quit = None;
        self.save_menu = Default::default();
    }

    pub fn open_quit_confirmation(&mut self) {
        if self.menu_page() != MenuPage::ConfirmQuit {
            self.menu_before_quit = self.menu.replace(MenuState {
                page: MenuPage::ConfirmQuit,
                ..MenuState::new()
            });
        }
    }

    pub fn dismiss_menu(&mut self) {
        match self.menu_page() {
            MenuPage::ConfirmQuit => self.menu = self.menu_before_quit.take(),
            MenuPage::Benchmark { .. } => {
                if self.scene == Scene::Hub {
                    self.set_menu_page(MenuPage::Hub, HUB_BENCHMARK);
                } else {
                    self.set_menu_page(MenuPage::Main, MAIN_BENCHMARK);
                }
            }
            MenuPage::Saves => {
                self.save_menu = Default::default();
                if self.scene == Scene::Hub {
                    self.set_menu_page(MenuPage::Hub, HUB_SAVES);
                } else {
                    self.set_menu_page(MenuPage::Main, MAIN_SAVES);
                }
            }
            MenuPage::ConfirmImport => {
                self.save_menu.candidate = None;
                self.set_menu_page(MenuPage::Saves, 1);
            }
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath => {
                self.set_menu_page(
                    MenuPage::Saves,
                    usize::from(!self.save_menu.path_is_export()),
                );
            }
            _ => self.close_menu(),
        }
    }

    pub(super) fn set_menu_page(&mut self, page: MenuPage, sel: usize) {
        self.menu = Some(MenuState {
            page,
            sel,
            ..MenuState::new()
        });
    }

    pub fn menu_page(&self) -> MenuPage {
        self.menu.map_or(MenuPage::Main, |menu| menu.page)
    }

    pub fn menu_selected(&self) -> usize {
        self.menu.map_or(0, |menu| menu.sel)
    }

    /// Labels for the current menu page. Settings labels include their state.
    pub fn menu_item_labels(&self) -> Vec<String> {
        match self.menu_page() {
            MenuPage::Main => MAIN_MENU_ITEMS
                .iter()
                .map(|label| label.to_string())
                .collect(),
            MenuPage::Hub => HUB_MENU_ITEMS
                .iter()
                .map(|label| label.to_string())
                .collect(),
            MenuPage::Benchmark { preset, duration } => {
                let mut labels: Vec<String> = PRESETS
                    .iter()
                    .enumerate()
                    .map(|(index, workload)| {
                        let marker = if index == preset { '●' } else { '○' };
                        format!("{marker} {}", workload.name)
                    })
                    .collect();
                labels.push(format!("Duration: {} s", BENCHMARK_DURATIONS[duration]));
                labels.push("Start Benchmark".to_string());
                labels.push("Back".to_string());
                labels
            }
            MenuPage::ConfirmQuit => vec!["Cancel".to_string(), "Quit game".to_string()],
            MenuPage::Saves => SAVE_ITEMS.map(str::to_string).to_vec(),
            MenuPage::ConfirmImport => IMPORT_ITEMS.map(str::to_string).to_vec(),
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath => Vec::new(),
            MenuPage::Settings => vec![
                format!("Unit HP text: {}", on_off(self.show_enemy_hp)),
                format!("Day / night: {}", if self.night { "Night" } else { "Day" }),
                format!("Auto-wave: {}", on_off(self.auto)),
                format!("Pause game: {}", on_off(self.paused)),
                format!(
                    "Camera scroll: {}",
                    if self.invert_scroll {
                        "Inverted"
                    } else {
                        "Normal"
                    }
                ),
                if self.menu.is_some_and(|menu| menu.confirm_reset) {
                    "Confirm: erase all progress".to_string()
                } else {
                    "Reset all progress…".to_string()
                },
                format!(
                    "FPS limit: {}",
                    match self.fps_override.unwrap_or(f64::from(self.fps_limit)) {
                        0.0 => "Unlimited".to_string(),
                        fps => format!("{fps} FPS"),
                    }
                ),
                "Back".to_string(),
            ],
        }
    }

    pub fn menu_item_count(&self) -> usize {
        match self.menu_page() {
            MenuPage::Main => MAIN_MENU_ITEMS.len(),
            MenuPage::Hub => HUB_MENU_ITEMS.len(),
            MenuPage::Settings => 8,
            MenuPage::Benchmark { .. } => BENCHMARK_ITEM_COUNT,
            MenuPage::ConfirmQuit => 2,
            MenuPage::Saves => SAVE_ITEMS.len(),
            MenuPage::ConfirmImport => IMPORT_ITEMS.len(),
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath => 0,
        }
    }

    /// Panel geometry in terminal cells.
    pub fn menu_panel_rect(&self, cols: usize, rows: usize) -> CellRect {
        if let Some(layout) = benchmark_layout(self.menu_page(), cols, rows) {
            return layout.panel;
        }
        let width = cols.saturating_sub(4).min(46).max(20);
        let height = (self.menu_item_count().max(1) + 6)
            .min(rows.saturating_sub(2))
            .max(3);
        let x0 = cols.saturating_sub(width) / 2;
        let y0 = rows.saturating_sub(height) / 2;
        CellRect {
            x0,
            y0,
            x1: (x0 + width).min(cols),
            y1: (y0 + height).min(rows),
        }
    }

    pub fn menu_item_rect(&self, index: usize, cols: usize, rows: usize) -> CellRect {
        if let Some(layout) = benchmark_layout(self.menu_page(), cols, rows) {
            if let Some(&y) = layout.item_rows.get(index) {
                let height = if index < PRESETS.len() { 3 } else { 1 };
                return CellRect {
                    x0: layout.inner_x,
                    y0: y,
                    x1: layout.inner_right,
                    y1: y + height,
                };
            }
        }
        let panel = self.menu_panel_rect(cols, rows);
        let visible = self.menu_visible_items(panel);
        let first = self.menu_first_item(visible);
        let y = panel.y0 + 3 + index.saturating_sub(first);
        let shown = (first..first + visible).contains(&index);
        CellRect {
            x0: panel.x0.saturating_add(2),
            y0: y,
            x1: panel.x1.saturating_sub(2),
            y1: y + usize::from(shown),
        }
    }

    fn menu_visible_items(&self, panel: CellRect) -> usize {
        (panel.y1 - panel.y0)
            .saturating_sub(5)
            .min(self.menu_item_count())
    }

    fn menu_first_item(&self, visible: usize) -> usize {
        self.menu.map_or(0, |menu| {
            menu.scroll
                .min(menu.sel)
                .min(self.menu_item_count().saturating_sub(visible))
                .max((menu.sel + 1).saturating_sub(visible.max(1)))
        })
    }

    /// Which menu row is under a terminal cell, if any.
    pub fn menu_item_at(&self, col: usize, row: usize) -> Option<usize> {
        (0..self.menu_item_count()).find(|&index| {
            self.menu_item_rect(index, self.viewport_cols, self.viewport_rows)
                .contains(col, row)
        })
    }

    pub(crate) fn benchmark_duration_at(&self, col: usize, row: usize) -> Option<usize> {
        if !matches!(self.menu_page(), MenuPage::Benchmark { .. }) {
            return None;
        }
        let layout = benchmark_layout(self.menu_page(), self.viewport_cols, self.viewport_rows)?;
        if row != layout.item_rows[BENCHMARK_DURATION_ITEM] {
            return None;
        }

        let mut segment_col = layout.inner_x + 14;
        for (index, seconds) in BENCHMARK_DURATIONS.iter().enumerate() {
            let width = format!(" {seconds} s ").chars().count();
            if (segment_col..segment_col + width).contains(&col) {
                return Some(index);
            }
            segment_col += width + 2;
        }
        None
    }

    pub fn menu_move(&mut self, delta: i32) {
        let count = self.menu_item_count() as i32;
        if count == 0 {
            return;
        }
        self.menu_select((self.menu_selected() as i32 + delta).rem_euclid(count) as usize);
    }

    pub(crate) fn select_benchmark_duration(&mut self, duration: usize) {
        if duration >= BENCHMARK_DURATIONS.len() {
            return;
        }
        if let Some(menu) = &mut self.menu {
            if let MenuPage::Benchmark { preset, .. } = menu.page {
                menu.page = MenuPage::Benchmark { preset, duration };
                self.menu_select(BENCHMARK_DURATION_ITEM);
            }
        }
    }

    pub(crate) fn menu_select(&mut self, index: usize) {
        let panel = self.menu_panel_rect(self.viewport_cols, self.viewport_rows);
        let visible = self.menu_visible_items(panel);
        let first = self.menu_first_item(visible);
        if let Some(menu) = &mut self.menu {
            if index != menu.sel {
                menu.confirm_reset = false;
            }
            menu.sel = index;
            menu.scroll = first
                .min(index)
                .max((index + 1).saturating_sub(visible.max(1)));
        }
    }

    /// Activate the item at `index`. Returns false when the game should quit.
    pub fn activate_menu_item(&mut self, index: usize) -> bool {
        match self.menu_page() {
            MenuPage::Main => match index {
                0 => {
                    self.close_menu();
                    true
                }
                1 => {
                    self.restart_level();
                    self.close_menu();
                    true
                }
                2 => {
                    self.close_menu();
                    self.open_kingdom();
                    true
                }
                3 => {
                    self.open_bestiary();
                    true
                }
                4 => {
                    self.set_menu_page(MenuPage::Settings, 0);
                    true
                }
                5 => {
                    self.open_tutorial();
                    true
                }
                MAIN_BENCHMARK => {
                    self.open_benchmark();
                    true
                }
                MAIN_SAVES => {
                    self.set_menu_page(MenuPage::Saves, 0);
                    true
                }
                8 => {
                    self.open_quit_confirmation();
                    true
                }
                _ => true,
            },
            MenuPage::Hub => match index {
                0 => {
                    self.close_menu();
                    self.open_war_table();
                    true
                }
                1 => {
                    self.open_bestiary();
                    true
                }
                2 => {
                    self.set_menu_page(MenuPage::Settings, 0);
                    true
                }
                3 => {
                    self.open_tutorial();
                    true
                }
                HUB_BENCHMARK => {
                    self.open_benchmark();
                    true
                }
                HUB_SAVES => {
                    self.set_menu_page(MenuPage::Saves, 0);
                    true
                }
                6 => {
                    self.open_quit_confirmation();
                    true
                }
                _ => true,
            },
            MenuPage::Benchmark { preset, duration } => {
                if index == BENCHMARK_START {
                    self.benchmark = Some(Box::new(Run::new(
                        &PRESETS[preset],
                        std::time::Duration::from_secs(BENCHMARK_DURATIONS[duration]),
                        self.viewport_cols,
                        self.viewport_rows,
                    )));
                } else if index == BENCHMARK_BACK {
                    self.dismiss_menu();
                } else if index == BENCHMARK_DURATION_ITEM {
                    self.adjust_benchmark_duration(1);
                    self.menu_select(index);
                } else if index < PRESETS.len() {
                    if let Some(menu) = &mut self.menu {
                        menu.page = MenuPage::Benchmark {
                            preset: index,
                            duration,
                        };
                    }
                    self.menu_select(index);
                }
                true
            }
            MenuPage::ConfirmQuit => match index {
                0 => {
                    self.dismiss_menu();
                    true
                }
                1 => false,
                _ => true,
            },
            MenuPage::Saves => {
                self.activate_save_item(index);
                true
            }
            MenuPage::ConfirmImport => {
                match index {
                    0 => self.dismiss_menu(),
                    1 => self.save_menu.action = Some(SaveAction::CommitImport),
                    _ => {}
                }
                true
            }
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath => true,
            MenuPage::Settings => match index {
                0 => {
                    self.show_enemy_hp = !self.show_enemy_hp;
                    self.save_progress();
                    true
                }
                1 => {
                    self.night = !self.night;
                    true
                }
                2 => {
                    self.auto = !self.auto;
                    self.save_progress();
                    true
                }
                3 => {
                    self.paused = !self.paused;
                    true
                }
                4 => {
                    self.invert_scroll = !self.invert_scroll;
                    self.save_progress();
                    true
                }
                5 => {
                    let confirming = self.menu.is_some_and(|menu| menu.confirm_reset);
                    if !confirming {
                        if let Some(menu) = &mut self.menu {
                            menu.confirm_reset = true;
                        }
                        self.say("Press Enter again to erase all campaign progress");
                    } else {
                        self.reset_progress();
                    }
                    true
                }
                6 => {
                    let current = self
                        .fps_override
                        .take()
                        .unwrap_or(f64::from(self.fps_limit));
                    let next = super::FPS_LIMITS
                        .iter()
                        .position(|&limit| f64::from(limit) == current)
                        .map_or(0, |index| (index + 1) % super::FPS_LIMITS.len());
                    self.fps_limit = super::FPS_LIMITS[next];
                    self.save_progress();
                    true
                }
                7 => {
                    let page = if self.scene == Scene::Hub {
                        MenuPage::Hub
                    } else {
                        MenuPage::Main
                    };
                    self.set_menu_page(page, if page == MenuPage::Hub { 2 } else { 4 });
                    true
                }
                _ => true,
            },
        }
    }

    /// Keyboard handling while the menu is open. Returns false to quit.
    pub fn handle_menu_key(&mut self, key: &str) -> bool {
        match key {
            "up" | "shift+up" => {
                self.menu_move(-1);
                true
            }
            "down" | "shift+down" => {
                self.menu_move(1);
                true
            }
            "left" | "shift+left" => {
                if self.benchmark_duration_focused() {
                    self.adjust_benchmark_duration(-1);
                } else {
                    self.menu_move(-1);
                }
                true
            }
            "right" | "shift+right" => {
                if self.benchmark_duration_focused() {
                    self.adjust_benchmark_duration(1);
                } else {
                    self.menu_move(1);
                }
                true
            }
            "enter" | "space" => self.activate_menu_item(self.menu_selected()),
            "y" | "Y" if self.menu_page() == MenuPage::ConfirmQuit => false,
            "n" | "N" if self.menu_page() == MenuPage::ConfirmQuit => {
                self.dismiss_menu();
                true
            }
            "esc" => {
                self.dismiss_menu();
                true
            }
            _ => true,
        }
    }

    fn benchmark_duration_focused(&self) -> bool {
        matches!(self.menu_page(), MenuPage::Benchmark { .. })
            && self.menu_selected() == BENCHMARK_DURATION_ITEM
    }

    fn adjust_benchmark_duration(&mut self, delta: i32) {
        if let Some(menu) = &mut self.menu {
            if let MenuPage::Benchmark { preset, duration } = menu.page {
                let count = BENCHMARK_DURATIONS.len() as i32;
                let next = (duration as i32 + delta).rem_euclid(count) as usize;
                menu.page = MenuPage::Benchmark {
                    preset,
                    duration: next,
                };
            }
        }
    }

    /// Draw the modal menu over whatever is currently on screen.
    pub fn draw_menu(&self, fb: &mut Screen) {
        if self.menu.is_none() {
            return;
        }

        if matches!(self.menu_page(), MenuPage::Benchmark { .. }) {
            fb.cur.fill(UI_BG);
        } else {
            // Dim the world behind the menu.
            for pixel in &mut fb.cur {
                *pixel = shade_color(*pixel, 0.35);
            }
        }

        let panel = self.menu_panel_rect(fb.cols, fb.rows);
        if panel.x1 <= panel.x0 || panel.y1 <= panel.y0 {
            return;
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
            UI_GOLD,
            clip,
        );

        // The menu is modal, so hide the underlying screen text.
        fb.tx.clear();

        // Keep the bottom-left menu button visible so a mouse can close the menu.
        let nav_row = fb.rows.saturating_sub(1);
        if nav_row < panel.y0 || nav_row >= panel.y1 || panel.x0 > 0 {
            self.draw_menu_icon(fb);
        }

        if matches!(self.menu_page(), MenuPage::Benchmark { .. }) && self.draw_benchmark_menu(fb) {
            return;
        }

        let title = match self.menu_page() {
            MenuPage::Main => "GAME MENU",
            MenuPage::Hub => "KINGDOM MENU",
            MenuPage::Settings => "SETTINGS",
            MenuPage::Benchmark { .. } => "Rendering Benchmark",
            MenuPage::Saves => "SAVES",
            MenuPage::ConfirmImport => "Import this save?",
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath if self.save_menu.path_is_export() => "DOWNLOAD SAVE",
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath => "IMPORT SAVE",
            MenuPage::ConfirmQuit => "Quit the game?",
        };
        let subtitles: &[&str] = match self.menu_page() {
            MenuPage::Main => &["the battle is paused"],
            MenuPage::Hub => &["the kingdom awaits"],
            MenuPage::Benchmark { preset, .. } => &[PRESETS[preset].best_for],
            MenuPage::Settings => &["changes apply immediately"],
            MenuPage::Saves => &[self.save_menu.message],
            MenuPage::ConfirmImport => &["Replaces save and ends active run"],
            #[cfg(not(target_arch = "wasm32"))]
            MenuPage::SavePath => &["Enter a file path"],
            MenuPage::ConfirmQuit => &["Y quit  •  N cancel"],
        };
        let centered = |text: &str| {
            panel.x0
                + panel
                    .x1
                    .saturating_sub(panel.x0)
                    .saturating_sub(text.chars().count())
                    / 2
        };
        fb.text(panel.y0 + 1, centered(title), title, UI_GOLD, UI_PANEL);
        for (index, subtitle) in subtitles.iter().enumerate() {
            let subtitle = fit(subtitle, (panel.x1 - panel.x0).saturating_sub(2));
            fb.text(
                panel.y0 + 2 + index,
                centered(&subtitle),
                &subtitle,
                UI_DIM,
                UI_PANEL,
            );
        }

        #[cfg(not(target_arch = "wasm32"))]
        if self.menu_page() == MenuPage::SavePath {
            let col = panel.x0 + 2;
            let width = (panel.x1 - panel.x0).saturating_sub(4);
            let (text, cursor) = self.save_menu.path_display(width);
            fb.text(panel.y0 + 3, col, &format!("{text:<width$}"), UI_FG, UI_BG);
            let caret = text.chars().nth(cursor).unwrap_or(' ').to_string();
            fb.text(panel.y0 + 3, col + cursor, &caret, UI_BG, UI_GOLD);
        }

        let labels = self.menu_item_labels();
        let selected = self.menu_selected();
        for (index, label) in labels.iter().enumerate() {
            let rect = self.menu_item_rect(index, fb.cols, fb.rows);
            if rect.y1 <= rect.y0 || rect.x1 <= rect.x0 {
                continue;
            }
            let inner = rect.x1 - rect.x0;
            let (fg, bg) = if index == selected {
                (UI_BG, UI_GOLD)
            } else if matches!(self.menu_page(), MenuPage::Benchmark { .. })
                && index < PRESETS.len()
            {
                let fg = match index {
                    0 => UI_GREEN,
                    1 => UI_CYAN,
                    _ => UI_FG,
                };
                (fg, UI_PANEL)
            } else {
                (UI_FG, UI_PANEL)
            };
            let marker = if index == selected { '▶' } else { ' ' };
            let text = format!(
                "{} {:<width$}",
                marker,
                fit(label, inner.saturating_sub(2)),
                width = inner.saturating_sub(2)
            );
            fb.text(rect.y0, rect.x0, &text, fg, bg);
        }

        let hint_row = panel.y1.saturating_sub(2);
        if hint_row >= panel.y0 + 3 + self.menu_visible_items(panel) {
            let (enter_label, esc_label) = match self.menu_page() {
                MenuPage::Main | MenuPage::Hub => ("select", "close"),
                MenuPage::Settings => ("change", "close"),
                MenuPage::Saves | MenuPage::Benchmark { .. } => ("select", "back"),
                MenuPage::ConfirmQuit | MenuPage::ConfirmImport => ("select", "cancel"),
                #[cfg(not(target_arch = "wasm32"))]
                MenuPage::SavePath => ("submit", "cancel"),
            };
            let shortcuts = [
                (" ↑/↓ ", "navigate"),
                (" Enter ", enter_label),
                (" Esc ", esc_label),
            ];
            #[cfg(not(target_arch = "wasm32"))]
            let shortcuts = if self.menu_page() == MenuPage::SavePath {
                &shortcuts[1..]
            } else {
                &shortcuts[..]
            };
            #[cfg(target_arch = "wasm32")]
            let shortcuts = &shortcuts;
            draw_panel_shortcuts(
                fb,
                hint_row,
                panel.x0 + 1..panel.x1.saturating_sub(1),
                shortcuts,
                "  ",
            );
        }
    }

    /// Roomy benchmark chooser used on normal terminals. It explains what each
    /// workload is good for instead of only listing its name.
    fn draw_benchmark_menu(&self, fb: &mut Screen) -> bool {
        let MenuPage::Benchmark { preset, duration } = self.menu_page() else {
            return false;
        };
        let Some(layout) = benchmark_layout(self.menu_page(), fb.cols, fb.rows) else {
            return false;
        };
        let selected = self.menu_selected();

        let title = "RENDERING BENCHMARK";
        fb.text_bold(
            layout.title_row,
            center_in(title, layout.inner_x, layout.inner_right),
            title,
            UI_GOLD,
            UI_PANEL,
        );
        let subtitle = "compare machines on identical workloads";
        fb.text(
            layout.subtitle_row,
            center_in(subtitle, layout.inner_x, layout.inner_right),
            subtitle,
            UI_DIM,
            UI_PANEL,
        );
        fb.text(
            layout.rule_row,
            layout.inner_x,
            &"─".repeat(layout.inner_w),
            UI_LOCKED,
            UI_PANEL,
        );

        for (index, workload) in PRESETS.iter().enumerate() {
            let row = layout.item_rows[index];
            let focused = selected == index;
            let preset_selected = preset == index;
            let color = preset_color(index);
            let (fg, bg) = if preset_selected {
                (color, UI_SELECT)
            } else if focused {
                (UI_BG, UI_GOLD)
            } else {
                (color, UI_PANEL)
            };
            let marker = if focused { '▶' } else { ' ' };
            let label = format!(
                "{} {:<width$}",
                marker,
                workload.name,
                width = layout.inner_w.saturating_sub(2)
            );
            fb.text(row, layout.inner_x, &label, fg, bg);
            if preset_selected {
                fb.text_bold(row, layout.inner_x + 2, workload.name, fg, bg);
            }

            let description = if focused && !preset_selected {
                UI_BG
            } else if focused {
                UI_FG
            } else {
                UI_DIM
            };
            let description_bg = bg;
            for (line, text) in wrap_lines(workload.best_for, layout.inner_w.saturating_sub(4))
                .into_iter()
                .take(2)
                .enumerate()
            {
                if description_bg != UI_PANEL {
                    fb.text(
                        row + 1 + line,
                        layout.inner_x,
                        &" ".repeat(layout.inner_w),
                        description,
                        description_bg,
                    );
                }
                fb.text(
                    row + 1 + line,
                    layout.inner_x + 2,
                    &text,
                    description,
                    description_bg,
                );
            }
        }

        let duration_row = layout.item_rows[BENCHMARK_DURATION_ITEM];
        let duration_focused = selected == BENCHMARK_DURATION_ITEM;
        let label = if duration_focused {
            "▶ Duration"
        } else {
            "  Duration"
        };
        fb.text(
            duration_row,
            layout.inner_x,
            label,
            if duration_focused { UI_GOLD } else { UI_FG },
            UI_PANEL,
        );
        let mut col = layout.inner_x + 14;
        for (index, seconds) in BENCHMARK_DURATIONS.iter().enumerate() {
            let segment = format!(" {seconds} s ");
            let hovered = self
                .pointer_cell
                .map_or(false, |(pointer_col, pointer_row)| {
                    pointer_row == duration_row
                        && (col..col + segment.chars().count()).contains(&pointer_col)
                });
            let (fg, bg) = if index == duration {
                (UI_BG, UI_GOLD)
            } else if hovered {
                (UI_FG, UI_SELECT)
            } else {
                (UI_DIM, UI_BG)
            };
            fb.text(duration_row, col, &segment, fg, bg);
            col += segment.chars().count() + 2;
        }

        for (index, action, color) in [
            (BENCHMARK_START, "Start Benchmark", preset_color(preset)),
            (BENCHMARK_BACK, "Back", UI_DIM),
        ] {
            let focused = selected == index;
            let marker = if focused { '▶' } else { ' ' };
            let label = format!(
                "{} {:<width$}",
                marker,
                action,
                width = layout.inner_w.saturating_sub(2)
            );
            let (fg, bg) = if focused {
                (UI_BG, UI_GOLD)
            } else {
                (color, UI_PANEL)
            };
            fb.text(layout.item_rows[index], layout.inner_x, &label, fg, bg);
        }

        draw_panel_shortcuts(
            fb,
            layout.hint_row,
            layout.inner_x..layout.inner_right,
            &[
                (" ↑/↓ ", "navigate"),
                (" Enter ", "select"),
                (" Esc ", "close"),
            ],
            " ",
        );
        true
    }
}

fn preset_color(index: usize) -> u32 {
    match index {
        0 => UI_GREEN,
        1 => UI_CYAN,
        _ => UI_FG,
    }
}

fn center_in(text: &str, x0: usize, x1: usize) -> usize {
    x0 + x1.saturating_sub(x0).saturating_sub(text.chars().count()) / 2
}

/// Word-wrap text to `width` characters. Benchmark descriptions are plain
/// ASCII, so a greedy split on spaces is enough.
fn wrap_lines(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let extra = usize::from(!line.is_empty());
        if !line.is_empty() && line.chars().count() + extra + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[derive(Clone, Copy)]
struct BenchmarkLayout {
    panel: CellRect,
    inner_x: usize,
    inner_w: usize,
    inner_right: usize,
    title_row: usize,
    subtitle_row: usize,
    rule_row: usize,
    item_rows: [usize; BENCHMARK_ITEM_COUNT],
    hint_row: usize,
}

/// Build the roomy benchmark panel, or `None` when the terminal is too small
/// for it and the regular list should be used instead.
fn benchmark_layout(page: MenuPage, cols: usize, rows: usize) -> Option<BenchmarkLayout> {
    if !matches!(page, MenuPage::Benchmark { .. })
        || cols < BENCHMARK_MIN_COLS
        || rows < BENCHMARK_MIN_ROWS
    {
        return None;
    }
    let width = cols.saturating_sub(4).min(BENCHMARK_PANEL_WIDTH);
    let height = BENCHMARK_PANEL_HEIGHT;
    let x0 = (cols - width) / 2;
    let y0 = (rows - height) / 2;
    let panel = CellRect {
        x0,
        y0,
        x1: x0 + width,
        y1: y0 + height,
    };
    let inner_x = x0 + 2;
    let inner_w = width.saturating_sub(4);
    let inner_right = panel.x1.saturating_sub(2);
    let item_rows = [y0 + 4, y0 + 7, y0 + 11, y0 + 13, y0 + 14];
    Some(BenchmarkLayout {
        panel,
        inner_x,
        inner_w,
        inner_right,
        title_row: y0 + 1,
        subtitle_row: y0 + 2,
        rule_row: y0 + 3,
        item_rows,
        hint_row: y0 + 16,
    })
}

fn on_off(value: bool) -> &'static str {
    if value {
        "On"
    } else {
        "Off"
    }
}

fn fit(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}
