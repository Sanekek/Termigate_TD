//! The War Map: level select, briefing, and the only place a new run begins.
//!
//! Campaign and Endless each have a briefing and an explicit launch action.

use super::endless::MAPS;
use crate::data::{
    UI_BG, UI_DIM, UI_FG, UI_GATE, UI_GOLD, UI_GREEN, UI_LOCKED, UI_PANEL, UI_RED, UI_SELECT,
    UI_SPAWN,
};
use crate::game::{CellRect, Game, Scene};
use crate::gfx::*;
use crate::levels::{self, LEVELS};

const LIST_WIDTH: usize = 26;
const PREVIEW_COLS: usize = 40;
const PREVIEW_ROWS: usize = 20;
const PREVIEW_CELL_ROWS: usize = PREVIEW_ROWS / 2;
const PREVIEW_LIFT_ROWS: usize = 4; // 8 framebuffer pixels above the button row
const DETAIL_MIN_ROWS: usize = 11;
const LABEL_WIDTH: usize = 11;
const ROAD_COLOR: u32 = 0xb9905e;
const GROUND_COLOR: u32 = 0x2f3a30;
const ENDLESS_ACCENT: u32 = 0xdbabff;
const WAR_HOVER: u32 = 0x514437;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WarView {
    Campaign,
    Endless,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WarButton {
    Tab(WarView),
    Primary,
    Back,
    Previous,
    Next,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WarRowStatus {
    Cleared,
    Available,
    Locked,
}

impl WarRowStatus {
    fn icon(self) -> char {
        match self {
            Self::Cleared => '★',
            Self::Available => '▶',
            Self::Locked => '×',
        }
    }

    fn color(self) -> u32 {
        match self {
            Self::Cleared => UI_GREEN,
            Self::Available => UI_GOLD,
            Self::Locked => UI_LOCKED,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WarTableState {
    pub selected: usize,
    view: WarView,
    focus: WarButton,
    pointer: Option<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WarMode {
    Preview,
    Columns,
    Single,
}

struct WarLayout {
    panel: CellRect,
    header_row: usize,
    tabs: CellRect,
    content: CellRect,
    list: CellRect,
    divider_x: Option<usize>,
    detail: Option<CellRect>,
    preview_cells: Option<CellRect>,
    button_row: CellRect,
    footer: CellRect,
    summary_row: Option<usize>,
    first_visible: usize,
    visible_rows: usize,
    row_height: usize,
    list_controls: Option<CellRect>,
}

#[derive(Clone, Debug)]
struct WarButtonSpec {
    button: WarButton,
    rect: CellRect,
    label: &'static str,
    enabled: bool,
}

impl Game {
    pub fn war_table_open(&self) -> bool {
        self.war_table.is_some()
    }

    /// Open the War Map over the hub. This never starts a run. Opening it from
    /// a battle first leaves the battlefield, which ends that run.
    pub fn open_war_table(&mut self) {
        self.close_menu();
        self.close_tower_menu();
        self.close_hub_upgrade_menu();
        if self.scene != Scene::Hub {
            self.open_kingdom();
        }
        self.war_table = Some(WarTableState {
            selected: self.war_default_selected(),
            view: WarView::Campaign,
            focus: WarButton::Primary,
            pointer: None,
        });
    }

    pub fn close_war_table(&mut self) {
        self.war_table = None;
    }

    fn war_default_selected(&self) -> usize {
        self.next_level_index()
            .unwrap_or_else(|| LEVELS.len().saturating_sub(1))
    }

    fn war_selected(&self) -> usize {
        match self.war_view() {
            WarView::Campaign => self.war_table.as_ref().map_or(0, |table| table.selected),
            WarView::Endless => self.endless_map,
        }
    }

    fn war_map_count(&self) -> usize {
        match self.war_view() {
            WarView::Campaign => LEVELS.len(),
            WarView::Endless => MAPS.len(),
        }
    }

    fn war_view(&self) -> WarView {
        self.war_table
            .as_ref()
            .map_or(WarView::Campaign, |table| table.view)
    }

    fn war_focus(&self) -> WarButton {
        self.war_table
            .as_ref()
            .map_or(WarButton::Primary, |table| table.focus)
    }

    fn war_set_focus(&mut self, focus: WarButton) {
        if let Some(table) = self.war_table.as_mut() {
            table.focus = focus;
        }
    }

    pub(crate) fn war_row_status(&self, index: usize) -> WarRowStatus {
        if self.campaign.level_cleared(index) {
            WarRowStatus::Cleared
        } else if self.campaign.level_unlocked(index) {
            WarRowStatus::Available
        } else {
            WarRowStatus::Locked
        }
    }

    /// What a locked row needs. This always names the previous battlefield,
    /// never the current objective.
    fn war_lock_hint(&self, index: usize) -> Option<String> {
        if self.campaign.level_unlocked(index) {
            return None;
        }
        let previous = index
            .checked_sub(1)
            .and_then(|previous| LEVELS.get(previous))
            .map(|def| def.name);
        Some(match previous {
            Some(name) => format!("Clear {name} to unlock"),
            None => "This battlefield is locked".to_string(),
        })
    }

    fn war_primary_enabled(&self) -> bool {
        self.war_view() == WarView::Endless || self.campaign.level_unlocked(self.war_selected())
    }

    /// Move the row selection. Locked rows stay selectable so their details and
    /// unlock requirement remain readable.
    fn war_table_move(&mut self, delta: i32) {
        let selected =
            (self.war_selected() as i32 + delta).clamp(0, self.war_map_count() as i32 - 1);
        self.war_table_set_selected(selected as usize);
    }

    pub(super) fn war_table_set_selected(&mut self, index: usize) {
        if index >= self.war_map_count() {
            return;
        }
        if let Some(table) = self.war_table.as_mut() {
            match table.view {
                WarView::Campaign => table.selected = index,
                WarView::Endless => self.endless_map = index,
            }
            table.focus = WarButton::Primary;
        }
    }

    /// Enter or Space activates the keyboard-focused control.
    pub fn war_table_activate(&mut self) {
        if self.war_table_open() {
            self.war_activate_button(self.war_focus());
        }
    }

    fn war_activate_button(&mut self, button: WarButton) {
        match button {
            WarButton::Tab(view) => {
                if let Some(table) = &mut self.war_table {
                    table.view = view;
                    table.focus = WarButton::Primary;
                }
            }
            WarButton::Primary => self.war_start_selected(),
            WarButton::Back => self.close_war_table(),
            WarButton::Previous => self.war_table_move(-1),
            WarButton::Next => self.war_table_move(1),
        }
    }

    fn war_start_selected(&mut self) {
        let index = self.war_selected();
        if self.war_view() == WarView::Endless {
            self.begin_endless();
        } else if self.campaign.level_unlocked(index) {
            self.begin_run(index);
        }
    }

    fn war_cycle_focus(&mut self, delta: isize) {
        let buttons = [
            WarButton::Tab(WarView::Campaign),
            WarButton::Tab(WarView::Endless),
            WarButton::Primary,
            WarButton::Back,
        ];
        let index = buttons
            .iter()
            .position(|button| *button == self.war_focus())
            .unwrap_or(0);
        let next = (1..=buttons.len())
            .map(|step| {
                buttons[(index as isize + step as isize * delta).rem_euclid(buttons.len() as isize)
                    as usize]
            })
            .find(|button| *button != WarButton::Primary || self.war_primary_enabled());
        if let Some(button) = next {
            self.war_set_focus(button);
        }
    }

    pub fn handle_war_table_key(&mut self, key: &str) -> bool {
        match key {
            "up" | "k" | "w" | "h" | "a" => self.war_table_move(-1),
            "down" | "j" | "s" | "l" | "d" => self.war_table_move(1),
            "left" => self.war_activate_button(WarButton::Tab(WarView::Campaign)),
            "right" => self.war_activate_button(WarButton::Tab(WarView::Endless)),
            "home" => self.war_table_set_selected(0),
            "end" => self.war_table_set_selected(self.war_map_count() - 1),
            "tab" => self.war_cycle_focus(1),
            "backtab" => self.war_cycle_focus(-1),
            "enter" | "space" => self.war_table_activate(),
            "esc" | "backspace" => self.close_war_table(),
            _ => {}
        }
        true
    }

    // Geometry (shared by drawing and hit testing)

    pub(crate) fn war_panel_rect(&self, cols: usize, rows: usize) -> CellRect {
        let width = cols.saturating_sub(4).min(104).max(20);
        let height = if rows <= 24 { rows } else { (rows - 2).min(38) };
        let x0 = cols.saturating_sub(width) / 2;
        let y0 = rows.saturating_sub(height) / 2;
        CellRect {
            x0,
            y0,
            x1: (x0 + width).min(cols),
            y1: (y0 + height).min(rows),
        }
    }

    fn war_layout(&self, cols: usize, rows: usize) -> WarLayout {
        let panel = self.war_panel_rect(cols, rows);
        let inner_left = (panel.x0 + 2).min(panel.x1);
        let inner_right = panel.x1.saturating_sub(2).max(inner_left);
        let inner_width = inner_right - inner_left;
        let header_row = panel.y0 + 1;
        let tabs = CellRect {
            x0: inner_left,
            y0: (header_row + 1).min(panel.y1),
            x1: inner_right,
            y1: (header_row + 2).min(panel.y1),
        };
        let button_y = panel.y1.saturating_sub(3).max(tabs.y1);
        let content = CellRect {
            y0: tabs.y1,
            y1: button_y,
            ..tabs
        };
        let footer_row = panel.y1.saturating_sub(2);
        let mut layout = WarLayout {
            panel,
            header_row,
            tabs,
            content,
            list: CellRect {
                y1: content.y0,
                ..content
            },
            divider_x: None,
            detail: None,
            preview_cells: None,
            button_row: CellRect {
                y0: button_y,
                y1: (button_y + 1).min(panel.y1),
                ..content
            },
            footer: CellRect {
                y0: footer_row,
                y1: (footer_row + 1).min(panel.y1),
                ..content
            },
            summary_row: None,
            first_visible: 0,
            visible_rows: 0,
            row_height: 1,
            list_controls: None,
        };
        let count = self.war_map_count();

        let content_height = content.y1 - content.y0;
        let mode = if self.war_view() == WarView::Endless && inner_width >= 28 {
            WarMode::Columns
        } else if cols >= 80
            && rows >= 24
            && inner_width >= LIST_WIDTH + PREVIEW_COLS + 3
            && content_height >= PREVIEW_CELL_ROWS + DETAIL_MIN_ROWS + PREVIEW_LIFT_ROWS
        {
            WarMode::Preview
        } else if inner_width >= LIST_WIDTH + 24 && content_height >= 9 {
            WarMode::Columns
        } else {
            WarMode::Single
        };
        let list_width = match mode {
            WarMode::Preview | WarMode::Columns => LIST_WIDTH.min(inner_width.saturating_sub(14)),
            WarMode::Single => inner_width,
        };
        let list_x1 = inner_left + list_width;
        let list_space = match mode {
            WarMode::Single => content_height.saturating_sub(1),
            WarMode::Preview | WarMode::Columns => content_height,
        };
        let row_height = if list_space >= 2 * count { 2 } else { 1 };
        let visible_rows = (list_space / row_height).min(count);
        let list_height = visible_rows * row_height;
        let list_top = if self.war_view() == WarView::Endless {
            content.y0 + (list_space - list_height) / 2
        } else {
            content.y0
        };
        let list_y1 = list_top + list_height;
        let needs_controls = visible_rows > 0 && visible_rows < count && list_width >= 8;
        let controls_width = if visible_rows == 1 { 8 } else { 4 };
        let list = CellRect {
            x1: if needs_controls {
                list_x1 - controls_width
            } else {
                list_x1
            },
            y0: list_top,
            y1: list_y1,
            ..content
        };

        if mode == WarMode::Single {
            if content_height > 0 {
                layout.summary_row = Some(content.y1 - 1);
            }
        } else {
            let divider = list_x1 + 1;
            layout.divider_x = Some(divider);
            let detail_x0 = divider + if inner_width < 40 { 1 } else { 2 };
            let mut detail = CellRect {
                x0: detail_x0,
                ..content
            };
            if mode == WarMode::Preview {
                let preview_x0 = detail_x0
                    + inner_right
                        .saturating_sub(detail_x0)
                        .saturating_sub(PREVIEW_COLS)
                        / 2;
                let preview_y1 = content.y1.saturating_sub(PREVIEW_LIFT_ROWS);
                let preview_y0 = preview_y1.saturating_sub(PREVIEW_CELL_ROWS);
                layout.preview_cells = Some(CellRect {
                    x0: preview_x0,
                    y0: preview_y0,
                    x1: preview_x0 + PREVIEW_COLS,
                    y1: preview_y1,
                    ..content
                });
                detail.y1 = preview_y0;
            }
            layout.detail = Some(detail);
        }

        layout.list = list;
        layout.list_controls = needs_controls.then_some(CellRect {
            x0: list.x1 + 1,
            x1: list_x1,
            ..list
        });
        layout.row_height = row_height;
        layout.visible_rows = visible_rows;
        layout.first_visible = self
            .war_selected()
            .saturating_add(1)
            .saturating_sub(visible_rows);
        layout
    }

    fn war_row_rects(layout: &WarLayout) -> impl Iterator<Item = (usize, CellRect)> + '_ {
        (0..layout.visible_rows).map(|offset| {
            let y0 = layout.list.y0 + offset * layout.row_height;
            (
                layout.first_visible + offset,
                CellRect {
                    y0,
                    y1: y0 + layout.row_height,
                    ..layout.list
                },
            )
        })
    }

    #[cfg(test)]
    pub fn war_table_row_rects(&self) -> Vec<(usize, CellRect)> {
        Self::war_row_rects(&self.war_viewport_layout()).collect()
    }

    fn war_button_specs(&self, layout: &WarLayout) -> Vec<WarButtonSpec> {
        let primary_label = "[ Defend ]";
        let selected = self.war_selected();
        let mut specs = Vec::with_capacity(6);
        let mut push = |button, label: &'static str, area: CellRect, x, y, enabled| {
            let rect = CellRect {
                x0: x,
                y0: y,
                x1: (x + label.chars().count()).min(area.x1),
                y1: (y + 1).min(area.y1),
            };
            if rect.x0 < rect.x1 && rect.y0 < rect.y1 {
                specs.push(WarButtonSpec {
                    button,
                    rect,
                    label,
                    enabled,
                });
            }
        };
        let tabs = layout.tabs;
        let campaign_label = "[ Campaign ]";
        push(
            WarButton::Tab(WarView::Campaign),
            campaign_label,
            tabs,
            tabs.x0,
            tabs.y0,
            true,
        );
        push(
            WarButton::Tab(WarView::Endless),
            "[ Endless ]",
            tabs,
            tabs.x0 + campaign_label.len() + 1,
            tabs.y0,
            true,
        );

        let actions = layout.button_row;
        let back_label = "[ Back ]";
        let primary_x = actions
            .x1
            .saturating_sub(primary_label.chars().count())
            .max(actions.x0 + back_label.chars().count() + 1);
        push(
            WarButton::Primary,
            primary_label,
            actions,
            primary_x,
            actions.y0,
            self.war_primary_enabled(),
        );
        push(
            WarButton::Back,
            back_label,
            actions,
            actions.x0,
            actions.y0,
            true,
        );

        if let Some(controls) = layout.list_controls {
            push(
                WarButton::Previous,
                "[↑]",
                controls,
                controls.x0,
                controls.y0,
                selected > 0,
            );
            push(
                WarButton::Next,
                "[↓]",
                controls,
                if layout.visible_rows == 1 {
                    controls.x1 - 3
                } else {
                    controls.x0
                },
                controls.y1 - 1,
                selected + 1 < self.war_map_count(),
            );
        }
        specs
    }

    fn war_viewport_layout(&self) -> WarLayout {
        self.war_layout(self.viewport_cols, self.viewport_rows)
    }

    #[cfg(test)]
    fn war_test_button_rect(&self, button: WarButton) -> Option<CellRect> {
        self.war_button_specs(&self.war_viewport_layout())
            .into_iter()
            .find(|spec| spec.button == button)
            .map(|spec| spec.rect)
    }

    #[cfg(test)]
    pub fn war_table_primary_rect(&self) -> CellRect {
        self.war_test_button_rect(WarButton::Primary).unwrap()
    }

    #[cfg(test)]
    pub fn war_table_back_rect(&self) -> CellRect {
        self.war_test_button_rect(WarButton::Back).unwrap()
    }

    #[cfg(test)]
    pub fn war_table_tab_rect(&self, endless: bool) -> CellRect {
        let view = if endless {
            WarView::Endless
        } else {
            WarView::Campaign
        };
        self.war_test_button_rect(WarButton::Tab(view)).unwrap()
    }

    #[cfg(test)]
    pub fn war_table_step_rect(&self, forward: bool) -> Option<CellRect> {
        let button = if forward {
            WarButton::Next
        } else {
            WarButton::Previous
        };
        self.war_test_button_rect(button)
    }

    #[cfg(test)]
    pub fn war_table_preview_rect(&self) -> Option<CellRect> {
        self.war_viewport_layout().preview_cells
    }

    pub fn war_table_hover(&mut self, col: usize, row: usize) {
        if let Some(table) = &mut self.war_table {
            table.pointer = Some((col, row));
        }
    }

    pub fn war_table_scroll(&mut self, col: usize, row: usize, delta: i32) {
        self.war_table_hover(col, row);
        if self.war_viewport_layout().list.contains(col, row) {
            self.war_table_move(delta);
        }
    }

    pub fn war_table_click(&mut self, col: usize, row: usize) {
        self.war_table_hover(col, row);
        let layout = self.war_viewport_layout();
        if let Some(spec) = self
            .war_button_specs(&layout)
            .into_iter()
            .find(|spec| spec.rect.contains(col, row))
        {
            if spec.enabled {
                self.war_activate_button(spec.button);
            }
        } else if let Some((index, _)) =
            Self::war_row_rects(&layout).find(|(_, rect)| rect.contains(col, row))
        {
            self.war_table_set_selected(index);
        }
    }

    // Drawing

    fn fit_war(text: &str, width: usize) -> String {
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

    fn war_text_right(fb: &mut Screen, row: usize, right: usize, text: &str, fg: u32, bg: u32) {
        let width = text.chars().count();
        if right >= width {
            fb.text(row, right - width, text, fg, bg);
        }
    }

    fn war_wrap(text: &str, width: usize) -> Vec<String> {
        if width == 0 {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let mut current = String::new();
        for word in text.split_whitespace() {
            let word_len = word.chars().count();
            if word_len > width {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                let chars: Vec<char> = word.chars().collect();
                for chunk in chars.chunks(width) {
                    lines.push(chunk.iter().collect());
                }
                continue;
            }
            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + word_len <= width {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    fn war_draw_wrapped(
        fb: &mut Screen,
        x: usize,
        width: usize,
        row: &mut usize,
        bottom: usize,
        text: &str,
        fg: u32,
        max_lines: usize,
    ) {
        if width == 0 || max_lines == 0 {
            return;
        }
        let lines = Self::war_wrap(text, width);
        let take = lines.len().min(max_lines);
        for (index, line) in lines.iter().take(take).enumerate() {
            if *row >= bottom {
                break;
            }
            let mut line = line.clone();
            if index + 1 == take && lines.len() > take {
                if line.chars().count() >= width {
                    line = line.chars().take(width.saturating_sub(1)).collect();
                }
                line.push('…');
            }
            fb.text(*row, x, &Self::fit_war(&line, width), fg, UI_PANEL);
            *row += 1;
        }
    }

    fn war_draw_line(fb: &mut Screen, area: CellRect, row: &mut usize, text: &str, fg: u32) {
        if *row >= area.y1 {
            return;
        }
        let width = area.x1.saturating_sub(area.x0);
        fb.text(*row, area.x0, &Self::fit_war(text, width), fg, UI_PANEL);
        *row += 1;
    }

    fn war_labeled(
        fb: &mut Screen,
        area: CellRect,
        row: &mut usize,
        label: &str,
        value: &str,
        value_fg: u32,
        max_lines: usize,
    ) {
        if *row >= area.y1 {
            return;
        }
        fb.text(
            *row,
            area.x0,
            &Self::fit_war(label, LABEL_WIDTH),
            UI_DIM,
            UI_PANEL,
        );
        let value_x = area.x0.saturating_add(LABEL_WIDTH);
        let value_width = area.x1.saturating_sub(value_x);
        if value_width == 0 || value.is_empty() {
            *row += 1;
            return;
        }
        Self::war_draw_wrapped(
            fb,
            value_x,
            value_width,
            row,
            area.y1,
            value,
            value_fg,
            max_lines.max(1),
        );
    }

    fn war_foes_value(names: &[&str], width: usize, max_lines: usize) -> String {
        if names.is_empty() {
            return "None".to_string();
        }
        let full = names.join(", ");
        if Self::war_wrap(&full, width).len() <= max_lines {
            return full;
        }
        for keep in (0..names.len()).rev() {
            let remaining = names.len() - keep;
            let text = if keep == 0 {
                format!("+{remaining}")
            } else {
                format!("{}, +{remaining}", names[..keep].join(", "))
            };
            if Self::war_wrap(&text, width).len() <= max_lines {
                return text;
            }
        }
        format!("+{}", names.len())
    }

    fn war_title(index: usize) -> String {
        let name = LEVELS.get(index).map_or("Unknown", |def| def.name);
        format!("Level {} — {name}", index + 1)
    }

    fn war_compact_name(name: &str) -> &str {
        name.strip_prefix("The ").unwrap_or(name)
    }

    fn war_compact_title(index: usize) -> String {
        let name = LEVELS.get(index).map_or("Unknown", |def| def.name);
        format!("L{} {}", index + 1, Self::war_compact_name(name))
    }

    fn war_stars(difficulty: u8) -> String {
        let filled = difficulty.min(5) as usize;
        let mut out = "★".repeat(filled);
        out.push_str(&"☆".repeat(5 - filled));
        out
    }

    fn war_reward_label(&self, index: usize, full: bool) -> String {
        if self.campaign.level_cleared(index) {
            "0 (replay)".into()
        } else if full {
            format!("+{} (first clear)", crate::game::FIRST_CLEAR_REWARD)
        } else {
            format!("+{} first", crate::game::FIRST_CLEAR_REWARD)
        }
    }

    fn war_next_summary_candidates(&self) -> Vec<String> {
        if let Some(index) = self.next_level_index() {
            let name = LEVELS.get(index).map_or("Unknown", |def| def.name);
            vec![
                format!("Next: Level {} — {name}", index + 1),
                format!("Next: Level {}", index + 1),
                format!("Next: L{}", index + 1),
            ]
        } else {
            vec!["Campaign complete".to_string(), "Complete".to_string()]
        }
    }

    pub fn draw_war_table(&self, fb: &mut Screen) {
        if self.war_table.is_none() {
            return;
        }
        for pixel in &mut fb.cur {
            *pixel = shade_color(*pixel, 0.30);
        }
        fb.tx.clear();

        let layout = self.war_layout(fb.cols, fb.rows);
        let panel = layout.panel;
        if panel.x1 <= panel.x0 + 2 || panel.y1 <= panel.y0 + 2 {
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

        self.draw_war_header(fb, &layout);
        if let Some(divider_x) = layout.divider_x {
            for row in layout.content.y0..layout.content.y1 {
                fb.text(row, divider_x, "│", UI_DIM, UI_PANEL);
            }
        }
        match self.war_view() {
            WarView::Campaign => self.draw_war_campaign(fb, &layout),
            WarView::Endless => self.draw_war_endless(fb, &layout),
        }

        self.draw_war_buttons(fb, &layout);
        if layout.footer.y0 > panel.y0 && layout.footer.y0 < fb.rows {
            let width = layout.footer.x1.saturating_sub(layout.footer.x0);
            let hint = match self.war_view() {
                WarView::Campaign => "↑↓ Levels · Tab focus · Esc back",
                WarView::Endless => "↑↓ Maps · Tab focus · Esc back",
            };
            fb.text(
                layout.footer.y0,
                layout.footer.x0,
                &Self::fit_war(hint, width),
                UI_DIM,
                UI_PANEL,
            );
        }
    }

    fn draw_war_campaign(&self, fb: &mut Screen, layout: &WarLayout) {
        self.draw_war_rows(fb, layout);
        if let Some(detail) = layout.detail {
            self.draw_war_detail(fb, detail);
        }
        if let Some(row) = layout.summary_row {
            self.draw_war_summary(fb, layout, row);
        }
        if let Some(cells) = layout.preview_cells {
            self.draw_war_preview(fb, cells, LEVELS[self.war_selected()].map_src);
        }
    }

    fn draw_war_endless(&self, fb: &mut Screen, layout: &WarLayout) {
        self.draw_war_rows(fb, layout);
        let Some(area) = layout.detail else { return };
        let width = area.x1 - area.x0;
        let height = area.y1 - area.y0;
        if height < 3 || width < 5 {
            return;
        }

        let best = self.campaign.best_endless(self.endless_map);
        let radius_x = (width.min(45) - 1) / 2;
        let radius_y = ((height.saturating_sub(5)) / 2).clamp(1, 4);
        let center_x = area.x0 + (width - 1) / 2;
        let top = area.y0 + height.saturating_sub(2 * radius_y + 7 + usize::from(best > 0)) / 2;
        let center_y = top + radius_y;
        // Sample a figure-eight (lemniscate) in traversal order so the bright
        // head passes over its own path at the crossing point.
        let steps = 160;
        let head = (self.t * 36.0) as usize % steps;
        for age in (0..steps).rev() {
            let angle =
                ((head + steps - age) % steps) as f32 * std::f32::consts::TAU / steps as f32;
            let x = center_x as isize + (radius_x as f32 * angle.sin()).round() as isize;
            let y = center_y as isize + (radius_y as f32 * (2.0 * angle).sin()).round() as isize;
            let dx = radius_x as f32 * angle.cos();
            let dy = 2.0 * radius_y as f32 * (2.0 * angle).cos();
            // Bold directional glyphs using widely-supported box and block
            // drawing characters for a thicker, more stylised trail.
            let glyph = if dy.abs() < dx.abs() * 0.25 {
                "═" // horizontal: double-line box drawing
            } else if dx.abs() < dy.abs() * 0.5 {
                "║" // vertical: double-line box drawing
            } else if dx * dy > 0.0 {
                "╲" // box-drawing diagonal
            } else {
                "╱" // box-drawing diagonal
            };
            let (glyph, color) = match age {
                0 => ("◆", 0xffe6ff), // bold diamond head
                1..=3 => ("●", ENDLESS_ACCENT),
                4..=8 => (glyph, ENDLESS_ACCENT),
                9..=20 => (glyph, 0xaf82d4),
                21..=40 => (glyph, 0x855ba4),
                _ => (glyph, 0x6b4590),
            };
            fb.text(y as usize, x as usize, glyph, color, UI_PANEL);
        }

        let mut row = center_y + radius_y + 1;
        if height >= 8 {
            row += 1;
        }
        let title = Self::fit_war(MAPS[self.endless_map].0, width);
        if row < area.y1 {
            fb.text(
                row,
                area.x0 + (width - title.chars().count()) / 2,
                &title,
                ENDLESS_ACCENT,
                UI_PANEL,
            );
        }
        row += 1;
        if best > 0 {
            if row < area.y1 {
                let label = Self::fit_war(&format!("Best: wave {best}"), width);
                fb.text(
                    row,
                    area.x0 + (width - label.chars().count()) / 2,
                    &label,
                    UI_GOLD,
                    UI_PANEL,
                );
            }
            row += 1;
        }
        if area.y1.saturating_sub(row) >= 2 {
            row += 1;
        }
        let lines = Self::war_wrap(
            "Hold the gate as waves grow stronger. Each wave cleared increases your final reward.",
            width.min(38),
        );
        let lines = if lines.len() <= area.y1.saturating_sub(row) {
            lines
        } else {
            Self::war_wrap("Hold the gate.", width)
        };
        if lines.len() > area.y1.saturating_sub(row) {
            return;
        }
        for line in lines {
            fb.text(
                row,
                area.x0 + (width - line.chars().count()) / 2,
                &line,
                UI_FG,
                UI_PANEL,
            );
            row += 1;
        }
    }

    fn draw_war_header(&self, fb: &mut Screen, layout: &WarLayout) {
        let row = layout.header_row;
        let left = layout.panel.x0.saturating_add(2);
        let right = layout.panel.x1.saturating_sub(2);
        let peasants = format!("Peasants {}", self.campaign.currency);
        let peasants_width = peasants.chars().count();
        Self::war_text_right(fb, row, right, &peasants, UI_GOLD, UI_PANEL);

        fb.text(row, left, "WAR MAP", UI_BG, UI_GOLD);
        let after_title = left.saturating_add(7);
        let available = right
            .saturating_sub(after_title.saturating_add(3))
            .saturating_sub(peasants_width.saturating_add(2));
        match self.war_view() {
            WarView::Campaign => {
                if let Some(summary) = self
                    .war_next_summary_candidates()
                    .into_iter()
                    .find(|candidate| candidate.chars().count() <= available)
                {
                    fb.text(
                        row,
                        after_title.saturating_add(1),
                        &format!("· {summary}"),
                        UI_DIM,
                        UI_PANEL,
                    );
                }
            }
            WarView::Endless => {
                let subtitle = "ENDLESS SUFFERING";
                let max_width = right
                    .saturating_sub(after_title.saturating_add(1))
                    .saturating_sub(peasants_width.saturating_add(2));
                if max_width > 0 {
                    fb.text(
                        row,
                        after_title.saturating_add(1),
                        &Self::fit_war(subtitle, max_width),
                        UI_DIM,
                        UI_PANEL,
                    );
                }
            }
        }
    }

    fn draw_war_rows(&self, fb: &mut Screen, layout: &WarLayout) {
        let selected = self.war_selected();
        for (index, rect) in Self::war_row_rects(layout) {
            let width = rect.x1 - rect.x0;
            if width == 0 {
                continue;
            }
            let endless = self.war_view() == WarView::Endless;
            let status = if endless {
                WarRowStatus::Available
            } else {
                self.war_row_status(index)
            };
            let icon = if endless && index != selected {
                '·'
            } else {
                status.icon()
            };
            let selected_row = index == selected;
            let bg = if selected_row {
                UI_SELECT
            } else if self.war_pointer_over(rect) {
                WAR_HOVER
            } else {
                UI_PANEL
            };
            let fg = if selected_row {
                UI_FG
            } else {
                match status {
                    WarRowStatus::Cleared => UI_DIM,
                    WarRowStatus::Available => UI_FG,
                    WarRowStatus::Locked => UI_LOCKED,
                }
            };
            let prefix = if endless {
                format!("{icon} ")
            } else {
                format!("{} {:>2}. ", icon, index + 1)
            };
            let name_width = width.saturating_sub(prefix.chars().count());
            let name = if endless {
                MAPS[index].0
            } else {
                Self::war_compact_name(LEVELS[index].name)
            };
            let mut text = format!("{prefix}{}", Self::fit_war(name, name_width));
            while text.chars().count() < width {
                text.push(' ');
            }
            fb.text(rect.y0, rect.x0, &Self::fit_war(&text, width), fg, bg);
            fb.text(
                rect.y0,
                rect.x0,
                &icon.to_string(),
                if endless {
                    ENDLESS_ACCENT
                } else {
                    status.color()
                },
                bg,
            );
            if rect.y1 > rect.y0 + 1 && bg != UI_PANEL {
                fb.text(rect.y0 + 1, rect.x0, &" ".repeat(width), fg, bg);
            }
        }
    }

    fn draw_war_detail(&self, fb: &mut Screen, area: CellRect) {
        if area.x1 <= area.x0 + 6 || area.y1 <= area.y0 {
            return;
        }
        let index = self.war_selected();
        let def = &LEVELS[index];
        let width = area.x1.saturating_sub(area.x0);
        let mut row = area.y0;
        let locked = !self.campaign.level_unlocked(index);

        if locked {
            Self::war_draw_line(fb, area, &mut row, &Self::war_title(index), UI_FG);
            Self::war_draw_line(fb, area, &mut row, "× Locked", UI_LOCKED);
            if let Some(hint) = self.war_lock_hint(index) {
                Self::war_draw_wrapped(
                    fb,
                    area.x0,
                    width,
                    &mut row,
                    area.y1,
                    &hint,
                    UI_FG,
                    usize::MAX,
                );
            }
            return;
        }

        let Some(summary) = levels::summary(index) else {
            return;
        };
        let full = width >= 28;
        if full {
            Self::war_draw_line(fb, area, &mut row, &Self::war_title(index), UI_FG);
            Self::war_draw_wrapped(fb, area.x0, width, &mut row, area.y1, def.blurb, UI_DIM, 2);

            if row < area.y1 {
                fb.text(row, area.x0, "Difficulty:", UI_DIM, UI_PANEL);
                fb.text(
                    row,
                    area.x0.saturating_add(LABEL_WIDTH).saturating_add(1),
                    &Self::war_stars(def.difficulty),
                    UI_FG,
                    UI_PANEL,
                );
                row += 1;
            }
            Self::war_labeled(
                fb,
                area,
                &mut row,
                "Waves:",
                &summary.waves.to_string(),
                UI_FG,
                1,
            );
            Self::war_labeled(
                fb,
                area,
                &mut row,
                "Enemies:",
                &summary.enemy_count.to_string(),
                UI_FG,
                1,
            );
            Self::war_labeled(
                fb,
                area,
                &mut row,
                "Prep:",
                &format!("{}s", summary.prep as i32),
                UI_FG,
                1,
            );
            let (boss, boss_fg) = match summary.boss {
                Some(boss) => (boss.data().name, UI_RED),
                None => ("None", UI_DIM),
            };
            Self::war_labeled(fb, area, &mut row, "Boss:", boss, boss_fg, 1);
            let foes: Vec<&str> = summary
                .roster
                .iter()
                .filter(|kind| Some(**kind) != summary.boss)
                .map(|kind| kind.data().name)
                .collect();
            let foe_lines = area.y1.saturating_sub(row).saturating_sub(1).max(1);
            let foe_width = area.x1.saturating_sub(area.x0.saturating_add(LABEL_WIDTH));
            let foes_text = Self::war_foes_value(&foes, foe_width, foe_lines);
            Self::war_labeled(fb, area, &mut row, "Foes:", &foes_text, UI_DIM, foe_lines);
            Self::war_labeled(
                fb,
                area,
                &mut row,
                "Reward:",
                &self.war_reward_label(index, true),
                UI_GOLD,
                1,
            );
        } else {
            Self::war_draw_line(fb, area, &mut row, &Self::war_compact_title(index), UI_FG);
            let flavor_lines = area.y1.saturating_sub(row).saturating_sub(5).clamp(1, 3);
            Self::war_draw_wrapped(
                fb,
                area.x0,
                width,
                &mut row,
                area.y1,
                def.blurb,
                UI_DIM,
                flavor_lines,
            );
            if row < area.y1 {
                let text = format!(
                    "{} · {}s prep",
                    Self::war_stars(def.difficulty),
                    summary.prep as i32
                );
                Self::war_draw_line(fb, area, &mut row, &text, UI_FG);
            }
            Self::war_draw_line(
                fb,
                area,
                &mut row,
                &format!("Waves {} · Enemies {}", summary.waves, summary.enemy_count),
                UI_FG,
            );
            let (boss, boss_fg) = match summary.boss {
                Some(boss) => (boss.data().name, UI_RED),
                None => ("None", UI_DIM),
            };
            Self::war_labeled(fb, area, &mut row, "Boss:", boss, boss_fg, 1);
            let foes: Vec<&str> = summary
                .roster
                .iter()
                .filter(|kind| Some(**kind) != summary.boss)
                .map(|kind| kind.data().name)
                .collect();
            let foe_width = area.x1.saturating_sub(area.x0.saturating_add(LABEL_WIDTH));
            let foes_text = Self::war_foes_value(&foes, foe_width, 1);
            Self::war_labeled(fb, area, &mut row, "Foes:", &foes_text, UI_DIM, 1);
            Self::war_labeled(
                fb,
                area,
                &mut row,
                "Reward:",
                &self.war_reward_label(index, false),
                UI_GOLD,
                1,
            );
        }
    }

    /// Single-column terminals only have room for the list and one summary.
    fn draw_war_summary(&self, fb: &mut Screen, layout: &WarLayout, row: usize) {
        if row >= layout.content.y1 {
            return;
        }
        let index = self.war_selected();
        let def = &LEVELS[index];
        let text = if !self.campaign.level_unlocked(index) {
            format!("L{} × Locked · clear L{}", index + 1, index)
        } else if let Some(summary) = levels::summary(index) {
            format!(
                "L{} {} · {} waves · {} foes",
                index + 1,
                Self::war_stars(def.difficulty),
                summary.waves,
                summary.enemy_count
            )
        } else {
            format!("L{} {}", index + 1, Self::war_compact_name(def.name))
        };
        let width = layout.content.x1.saturating_sub(layout.content.x0);
        let fg = if self.campaign.level_unlocked(index) {
            UI_FG
        } else {
            UI_DIM
        };
        fb.text(
            row,
            layout.content.x0,
            &Self::fit_war(&text, width),
            fg,
            UI_PANEL,
        );
    }

    /// A 40x20 pixel thumbnail: one map tile per framebuffer pixel. Roads,
    /// spawns and the gate win over the muted ground so the layout reads at a
    /// glance.
    fn draw_war_preview(&self, fb: &mut Screen, cells: CellRect, map_src: &str) {
        if cells.x1 <= cells.x0 || cells.y1 <= cells.y0 {
            return;
        }
        let clip = Clip {
            x0: cells.x0 as i32,
            y0: (cells.y0 * 2) as i32,
            x1: cells.x1 as i32,
            y1: (cells.y1 * 2) as i32,
        };
        let rows: Vec<&str> = map_src
            .lines()
            .filter(|line| {
                let trimmed = line.trim();
                !trimmed.is_empty() && !trimmed.starts_with('#')
            })
            .collect();
        for (y, line) in rows.iter().take(PREVIEW_ROWS).enumerate() {
            for (x, ch) in line.chars().take(PREVIEW_COLS).enumerate() {
                let color = match ch {
                    '=' => ROAD_COLOR,
                    '1'..='6' => UI_SPAWN,
                    'G' => UI_GATE,
                    _ => GROUND_COLOR,
                };
                put(
                    fb,
                    (cells.x0 + x) as i32,
                    (cells.y0 * 2 + y) as i32,
                    color,
                    clip,
                );
            }
        }
    }

    fn war_pointer_over(&self, rect: CellRect) -> bool {
        self.war_table
            .as_ref()
            .and_then(|table| table.pointer)
            .is_some_and(|(col, row)| rect.contains(col, row))
    }

    fn draw_war_buttons(&self, fb: &mut Screen, layout: &WarLayout) {
        let focus = self.war_focus();
        let view = self.war_view();
        for spec in self.war_button_specs(layout) {
            let active = spec.button == WarButton::Tab(view);
            let accent = if spec.button == WarButton::Tab(WarView::Endless)
                || (spec.button == WarButton::Primary && view == WarView::Endless)
            {
                ENDLESS_ACCENT
            } else {
                UI_GOLD
            };
            let (fg, bg) = if !spec.enabled {
                (UI_LOCKED, UI_PANEL)
            } else if spec.button == focus {
                (UI_BG, accent)
            } else if self.war_pointer_over(spec.rect) {
                (accent, WAR_HOVER)
            } else if active {
                (accent, UI_SELECT)
            } else if spec.button == WarButton::Back {
                (UI_DIM, UI_PANEL)
            } else {
                (UI_FG, UI_PANEL)
            };
            let width = spec.rect.x1 - spec.rect.x0;
            fb.text(
                spec.rect.y0,
                spec.rect.x0,
                &Self::fit_war(spec.label, width),
                fg,
                bg,
            );
        }
    }
}
