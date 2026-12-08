use crate::game::{Game, Scene};

/// World-pixel camera movement per wheel notch or touchpad scroll event.
/// `TILE / 2` is half a tile: 4 terminal columns or 2 rows at the usual scale.
const WHEEL_PAN_STEP: i32 = crate::data::TILE / 2;

#[derive(Debug)]
pub enum Event {
    Key(String),
    Mouse {
        btn: u32,
        col: u32,
        row: u32,
        press: bool,
    },
}

/// Parse raw bytes into events. Returns (events, leftover_bytes).
///
/// A lone ESC is kept in the leftover so an escape sequence that arrives in
/// pieces can still be assembled. Call [`parse_input_flush`] once the caller's
/// escape timeout has elapsed to turn that lone ESC into the Esc key.
pub fn parse_input(buf: &[u8]) -> (Vec<Event>, Vec<u8>) {
    parse_input_mode(buf, false)
}

/// Like [`parse_input`], but emits a lone trailing ESC as the Esc key.
pub fn parse_input_flush(buf: &[u8]) -> (Vec<Event>, Vec<u8>) {
    parse_input_mode(buf, true)
}

fn parse_input_mode(buf: &[u8], flush_lone_esc: bool) -> (Vec<Event>, Vec<u8>) {
    let mut events = Vec::new();
    let mut i = 0;
    while i < buf.len() {
        let ch = buf[i];
        if ch == b'\x1b' {
            if buf.get(i + 1) == Some(&b'[') {
                if buf.get(i + 2) == Some(&b'<') {
                    match try_mouse(buf, i) {
                        MouseParse::Complete(ev, end) => {
                            events.push(ev);
                            i = end;
                            continue;
                        }
                        MouseParse::Incomplete => return (events, buf[i..].to_vec()),
                        MouseParse::Invalid => {}
                    }
                }
                if let Some(&code) = buf.get(i + 2) {
                    let name = match code {
                        b'A' => Some("up"),
                        b'B' => Some("down"),
                        b'C' => Some("right"),
                        b'D' => Some("left"),
                        b'H' => Some("home"),
                        b'F' => Some("end"),
                        b'Z' => Some("backtab"),
                        _ => None,
                    };
                    if let Some(n) = name {
                        events.push(Event::Key(n.into()));
                        i += 3;
                        continue;
                    }
                    let mut j = i + 2;
                    while j < buf.len() && !(0x40..=0x7e).contains(&buf[j]) {
                        j += 1;
                    }
                    if j == buf.len() {
                        return (events, buf[i..].to_vec());
                    }
                    if buf[j] == b'~' {
                        let page = match &buf[i + 2..j] {
                            b"5" => Some("pageup"),
                            b"6" => Some("pagedown"),
                            b"1" => Some("home"),
                            b"3" => Some("delete"),
                            b"4" => Some("end"),
                            _ => None,
                        };
                        if let Some(page) = page {
                            events.push(Event::Key(page.into()));
                        }
                        i = j + 1;
                        continue;
                    }
                    let direction = match buf[j] {
                        b'A' => Some("up"),
                        b'B' => Some("down"),
                        b'C' => Some("right"),
                        b'D' => Some("left"),
                        _ => None,
                    };
                    let params = &buf[i + 2..j];
                    let has_shift = params
                        .split(|&byte| byte == b';')
                        .last()
                        .and_then(|value| std::str::from_utf8(value).ok())
                        .and_then(|value| value.parse::<u32>().ok())
                        .is_some_and(|modifier| modifier > 1 && (modifier - 1) & 1 != 0);
                    if has_shift {
                        if let Some(direction) = direction {
                            events.push(Event::Key(format!("shift+{direction}")));
                        }
                    }
                    i = j + 1;
                    continue;
                }
                // incomplete CSI – keep in leftover
                return (events, buf[i..].to_vec());
            }
            // lone ESC or incomplete
            if i + 1 >= buf.len() {
                if flush_lone_esc {
                    events.push(Event::Key("esc".into()));
                    i += 1;
                    continue;
                }
                return (events, buf[i..].to_vec());
            }
            events.push(Event::Key("esc".into()));
            i += 1;
        } else if !ch.is_ascii() {
            // Keep a split UTF-8 character for the next terminal read.
            let width = match ch {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => 1,
            };
            let bytes = &buf[i..(i + width).min(buf.len())];
            match std::str::from_utf8(bytes) {
                Ok(key) => {
                    events.push(Event::Key(key.into()));
                    i += width;
                }
                Err(error) => match error.error_len() {
                    Some(len) => i += len,
                    None => return (events, buf[i..].to_vec()),
                },
            }
        } else {
            let name = match ch {
                b'\x03' => "ctrl+c",
                b'\t' => "tab",
                b'\r' | b'\n' => "enter",
                b' ' => "space",
                0x7f | 0x08 => "backspace",
                _ => {
                    events.push(Event::Key((ch as char).to_string()));
                    i += 1;
                    continue;
                }
            };
            events.push(Event::Key(name.into()));
            i += 1;
        }
    }
    (events, Vec::new())
}

enum MouseParse {
    Complete(Event, usize),
    Incomplete,
    Invalid,
}

fn try_mouse(buf: &[u8], start: usize) -> MouseParse {
    let mut i = start + 3;
    let mut parts = [0u32; 3];
    for p in 0..3 {
        let mut n = 0u32;
        let digits_start = i;
        while i < buf.len() {
            match buf[i] {
                b'0'..=b'9' => {
                    let Some(value) = n
                        .checked_mul(10)
                        .and_then(|value| value.checked_add((buf[i] - b'0') as u32))
                    else {
                        return MouseParse::Invalid;
                    };
                    n = value;
                    i += 1;
                }
                b';' if p < 2 && i > digits_start => {
                    parts[p] = n;
                    i += 1;
                    break;
                }
                b'M' | b'm' => {
                    if p == 2 && i > digits_start {
                        parts[p] = n;
                        let press = buf[i] == b'M';
                        return MouseParse::Complete(
                            Event::Mouse {
                                btn: parts[0],
                                col: parts[1],
                                row: parts[2],
                                press,
                            },
                            i + 1,
                        );
                    }
                    return MouseParse::Invalid;
                }
                _ => return MouseParse::Invalid,
            }
        }
        if i == buf.len() {
            return MouseParse::Incomplete;
        }
    }
    MouseParse::Invalid
}

/// Dispatch one event. Returns false to quit.
pub fn handle_event(game: &mut Game, ev: &Event) -> bool {
    if game.benchmark_report.is_some()
        && matches!(ev, Event::Key(key) if key.eq_ignore_ascii_case("r"))
    {
        if let Some(report) = game.benchmark_report.take() {
            game.benchmark = Some(Box::new(
                report.restart(game.viewport_cols, game.viewport_rows),
            ));
        }
        return true;
    }
    if let Some(report) = &mut game.benchmark_report {
        match ev {
            Event::Key(key) if key == "ctrl+c" => return false,
            #[cfg(not(target_arch = "wasm32"))]
            Event::Key(key) if key.eq_ignore_ascii_case("d") => report.save_file(),
            #[cfg(target_arch = "wasm32")]
            Event::Key(key) if key.eq_ignore_ascii_case("d") => report.request_download(),
            Event::Key(key) if key.eq_ignore_ascii_case("q") => {
                game.benchmark_report = None;
                game.open_quit_confirmation();
            }
            Event::Key(key) if key == "esc" || key == "enter" => game.benchmark_report = None,
            Event::Mouse {
                btn: 2,
                press: true,
                ..
            } => game.benchmark_report = None,
            _ => {}
        }
        return true;
    }
    if game.benchmark.is_some() {
        match ev {
            Event::Key(key) if key == "ctrl+c" => return false,
            Event::Key(key) if key.eq_ignore_ascii_case("q") => {
                game.benchmark = None;
                game.open_quit_confirmation();
            }
            Event::Key(key) if key == "esc" => game.benchmark = None,
            Event::Mouse {
                btn: 2,
                press: true,
                ..
            } => game.benchmark = None,
            _ => {}
        }
        return true;
    }
    match ev {
        Event::Key(key) => handle_key(game, key),
        Event::Mouse {
            btn,
            col,
            row,
            press,
        } => handle_mouse(game, *btn, *col, *row, *press),
    }
}

fn handle_key(game: &mut Game, key: &str) -> bool {
    use crate::data::TILE;

    // File paths take literal text, including game shortcuts such as Q and WASD.
    #[cfg(not(target_arch = "wasm32"))]
    if game.menu_page() == crate::game::MenuPage::SavePath {
        return game.handle_save_path_key(key);
    }

    // Match the literal sequence before WASD is translated to arrows.
    if game.scene == Scene::Bestiary && !game.menu_open() && !game.tutorial_active() {
        if let Some(preview) = &mut game.asset_preview {
            match key {
                "esc" => game.asset_preview = None,
                "up" | "w" => preview.scroll(-1),
                "down" | "s" => preview.scroll(1),
                "ctrl+c" => return false,
                "q" | "Q" => game.open_quit_confirmation(),
                _ => {}
            }
            return true;
        }
        game.dev_key_prefix = match (game.dev_key_prefix, key) {
            (_, "d") => 1,
            (1, "e") => 2,
            (2, "v") => {
                game.bestiary_drag_row = None;
                game.asset_preview = Some(Default::default());
                0
            }
            _ => 0,
        };
    }
    // The terminal sends shifted letters as uppercase in its default key mode.
    let key = match key {
        "w" => "up",
        "a" => "left",
        "s" => "down",
        "d" => "right",
        "W" => "shift+up",
        "A" => "shift+left",
        "S" => "shift+down",
        "D" => "shift+right",
        _ => key,
    };

    if key == "ctrl+c" {
        return false;
    }
    if key == "q" || key == "Q" {
        game.open_quit_confirmation();
        return true;
    }
    if game.tutorial_active() {
        game.tutorial_key(key);
        return true;
    }
    if game.menu_open() {
        return game.handle_menu_key(key);
    }
    if game.war_table_open() {
        return game.handle_war_table_key(key);
    }
    if game.scene == Scene::Battle && game.level_state != crate::game::LevelState::Playing {
        use crate::game::ResultAction;
        match key {
            "up" | "backtab" => game.move_result_focus(-1),
            "down" | "tab" => game.move_result_focus(1),
            "enter" | "space" => game.result_action(game.result_actions()[game.result_focus].0),
            "m" | "M" => game.result_action(ResultAction::WarMap),
            "n" | "N" if game.level_state == crate::game::LevelState::Victory => {
                game.result_action(ResultAction::WarMap)
            }
            "r" | "R" => game.result_action(ResultAction::Replay),
            _ => {}
        }
        return true;
    }
    if game.tower_menu_open() {
        match key {
            "up" | "left" | "down" | "right" | "enter" | "space" | "esc" | "y" | "Y" | "n"
            | "N" => {
                return game.handle_tower_menu_key(key);
            }
            // Gameplay shortcuts close the popup before taking effect.
            "tab" | "backtab" | "p" | "shift+left" | "shift+right" | "shift+up" | "shift+down"
            | "1" | "2" | "3" | "4" | "e" | "E" => game.close_tower_menu(),
            _ => return true,
        }
    }
    if game.hub_upgrade_menu_open() {
        return game.handle_hub_upgrade_menu_key(key);
    }
    if key == "esc" {
        if game.scene == Scene::Bestiary {
            game.go_to_scene(Scene::Battle);
        } else {
            game.open_menu();
        }
        return true;
    }
    if game.scene == Scene::Hub {
        match key {
            "left" => game.navigate_hub(-1, 0),
            "right" => game.navigate_hub(1, 0),
            "up" => game.navigate_hub(0, -1),
            "down" => game.navigate_hub(0, 1),
            "shift+left" if !game.too_small => game.pan_camera(-TILE, 0),
            "shift+right" if !game.too_small => game.pan_camera(TILE, 0),
            "shift+up" if !game.too_small => game.pan_camera(0, -TILE),
            "shift+down" if !game.too_small => game.pan_camera(0, TILE),
            "1" => game.focus_hub_building(0),
            "2" => game.focus_hub_building(1),
            "3" => game.focus_hub_building(2),
            "4" => game.focus_hub_building(3),
            "0" => game.focus_hub_gate(),
            "m" | "M" => game.open_war_table(),
            "n" => game.night = !game.night,
            "enter" | "space" => game.activate_hub_focus(),
            _ => {}
        }
        return true;
    }

    match key {
        "tab" | "backtab" => game.go_to_scene(game.scene.other_tab()),
        "n" => game.night = !game.night,
        "p" => game.paused = !game.paused,
        "enter" | "space" if game.level_state != crate::game::LevelState::Playing => {
            game.open_kingdom();
        }
        "m" | "M" if game.level_state != crate::game::LevelState::Playing => {
            game.open_war_table();
        }
        "r" | "R" if game.level_state != crate::game::LevelState::Playing => {
            game.restart_level();
        }
        "up" if game.scene == Scene::Bestiary => {
            game.bestiary_scroll = (game.bestiary_scroll - 1).max(0);
        }
        "down" if game.scene == Scene::Bestiary => {
            game.bestiary_scroll = game.bestiary_scroll.saturating_add(1);
        }
        "shift+left" if game.scene == Scene::Battle && !game.too_small => game.pan_camera(-TILE, 0),
        "shift+right" if game.scene == Scene::Battle && !game.too_small => game.pan_camera(TILE, 0),
        "shift+up" if game.scene == Scene::Battle && !game.too_small => game.pan_camera(0, -TILE),
        "shift+down" if game.scene == Scene::Battle && !game.too_small => game.pan_camera(0, TILE),
        _ if game.scene == Scene::Battle && !game.too_small => {
            let (mut cx, mut cy) = game.cursor;
            match key {
                "left" => cx -= 1,
                "right" => cx += 1,
                "up" => cy -= 1,
                "down" => cy += 1,
                "1" => game.select_tower(0),
                "2" => game.select_tower(1),
                "3" => game.select_tower(2),
                "4" => game.select_tower(3),
                "space" => game.try_build(game.cursor),
                "enter" => {
                    if game.observing {
                        game.observe_tower(game.cursor);
                    } else {
                        game.try_build(game.cursor);
                    }
                }
                "e" | "E" => game.start_next_wave(),
                _ => {}
            }
            if (cx, cy) != game.cursor {
                game.pointer_cell = None;
            }
            game.cursor = (cx, cy);
            game.clamp_cursor_to_viewport();
        }
        _ => {}
    }
    true
}

fn handle_mouse(game: &mut Game, btn: u32, col: u32, row: u32, press: bool) -> bool {
    use crate::data::TILE;

    let cell_col = col.saturating_sub(1) as usize;
    let cell_row = row.saturating_sub(1) as usize;
    let is_right = (btn & 64) == 0 && (btn & 3) == 2;
    let is_motion = (btn & 32) != 0;
    let is_wheel = (btn & 64) != 0;
    let is_left = !is_wheel && (btn & 3) == 0;
    let left_click = press && !is_motion && is_left;

    if game.tutorial_active() {
        if left_click {
            game.tutorial_click(cell_col, cell_row);
        }
        return true;
    }

    game.pointer_cell = Some((cell_col, cell_row));
    if (is_left && !press) || (is_motion && !is_left) {
        game.bestiary_drag_row = None;
    }

    // The menu is modal: it owns all mouse input while it is open.
    if game.menu_open() {
        if is_motion {
            if let Some(index) = game.menu_item_at(cell_col, cell_row) {
                game.menu_select(index);
            }
            return true;
        }
        if is_right && press {
            game.dismiss_menu();
            return true;
        }
        if is_wheel {
            if press {
                game.menu_move(if (btn & 3) == 0 { -1 } else { 1 });
            }
            return true;
        }
        if left_click {
            let panel = game.menu_panel_rect(game.viewport_cols, game.viewport_rows);
            if !panel.contains(cell_col, cell_row)
                || game.menu_icon_rect().contains(cell_col, cell_row)
            {
                game.dismiss_menu();
                return true;
            }
            if let Some(duration) = game.benchmark_duration_at(cell_col, cell_row) {
                game.select_benchmark_duration(duration);
                return true;
            }
            if let Some(index) = game.menu_item_at(cell_col, cell_row) {
                return game.activate_menu_item(index);
            }
        }
        return true;
    }

    if game.scene == Scene::Bestiary {
        if let Some(preview) = &mut game.asset_preview {
            if press && is_wheel {
                match btn & 3 {
                    0 => preview.scroll(-1),
                    1 => preview.scroll(1),
                    _ => {}
                }
            }
            return true;
        }
    }

    if game.war_table_open() {
        if is_motion {
            game.war_table_hover(cell_col, cell_row);
        } else if is_right && press {
            game.close_war_table();
        } else if is_wheel && press {
            match btn & 3 {
                0 => game.war_table_scroll(cell_col, cell_row, -1),
                1 => game.war_table_scroll(cell_col, cell_row, 1),
                _ => {}
            }
        } else if left_click {
            game.war_table_click(cell_col, cell_row);
        }
        return true;
    }

    if game.scene == Scene::Battle && game.level_state != crate::game::LevelState::Playing {
        if is_wheel && press {
            game.move_result_focus(if btn & 3 == 0 { -1 } else { 1 });
        } else if is_motion || left_click {
            if let Some(step) = game.result_scroll_at(cell_col, cell_row) {
                if left_click {
                    game.move_result_focus(step);
                }
            } else if let Some(action) = game.result_action_at(cell_col, cell_row) {
                game.result_focus = game
                    .result_actions()
                    .iter()
                    .position(|item| item.0 == action)
                    .unwrap();
                if left_click {
                    game.result_action(action);
                }
            }
        }
        return true;
    }
    if game.hub_upgrade_menu_open() {
        if is_motion {
            if let Some(node) = game.hub_upgrade_menu_node_at(cell_col, cell_row) {
                game.hub_upgrade_menu_hover(node);
            }
            return true;
        }
        if is_right {
            if press {
                game.hub_upgrade_menu_back();
            }
            return true;
        }
        if is_wheel {
            if press {
                game.hub_upgrade_menu_scroll(if (btn & 3) == 0 { -1 } else { 1 });
            }
            return true;
        }
        if left_click {
            if game
                .hub_upgrade_menu_buy_rect()
                .is_some_and(|rect| rect.contains(cell_col, cell_row))
            {
                game.hub_upgrade_menu_confirm();
            } else if let Some(node) = game.hub_upgrade_menu_node_at(cell_col, cell_row) {
                game.hub_upgrade_menu_click(node);
            } else if !game.hub_upgrade_menu_contains(cell_col, cell_row) {
                game.hub_upgrade_menu_back();
            }
        }
        return true;
    }

    // Tower context menu popup. Hover highlights a row; a left click outside
    // the popup closes it and still reaches the battlefield.
    if game.tower_menu_open() {
        if is_motion {
            if !(is_right && game.drag.is_some()) {
                if let Some(index) = game.tower_menu_item_at(cell_col, cell_row) {
                    game.tower_menu_set_selected(index);
                }
                return true;
            }
        } else if left_click {
            if game.tower_menu_back_rect().contains(cell_col, cell_row) {
                game.tower_menu_back();
                return true;
            }
            if game.tower_menu_confirm_rect().contains(cell_col, cell_row) {
                game.tower_menu_confirm();
                return true;
            }
            if let Some(index) = game.tower_menu_item_at(cell_col, cell_row) {
                return game.activate_tower_menu_item(index);
            }
            if game.tower_menu_panel_contains(cell_col, cell_row) {
                return true;
            }
            game.close_tower_menu();
        }
    }

    // The navigation strip is available in every view, even when the terminal is small.
    if left_click {
        if game.menu_icon_rect().contains(cell_col, cell_row) {
            game.close_tower_menu();
            game.open_menu();
            return true;
        }
        if game.scene == Scene::Hub {
            if let Some((tab, _)) = game
                .hub_tab_rects()
                .into_iter()
                .find(|(_, rect)| rect.contains(cell_col, cell_row))
            {
                game.close_tower_menu();
                match tab {
                    0 => game.open_war_table(),
                    1 => game.go_to_scene(Scene::Bestiary),
                    _ => {}
                }
                return true;
            }
        } else if let Some((tab, _)) = game
            .view_tab_rects()
            .into_iter()
            .find(|(_, rect)| rect.contains(cell_col, cell_row))
        {
            if let Some(scene) = Scene::from_tab(tab) {
                game.close_tower_menu();
                game.go_to_scene(scene);
            }
            return true;
        }
    }

    if game.scene == Scene::Hub && is_right && press && !is_motion {
        // The camera is about to move; the old hover rectangle would be stale.
        game.clear_hub_hover();
    }

    if game.scene == Scene::Hub && !is_wheel && !is_right {
        if game.hud_contains(cell_col, cell_row) {
            game.clear_hub_hover();
            return true;
        }
        if is_motion || left_click {
            game.set_hub_hover_at(cell_col, cell_row);
        }
        if left_click {
            if game
                .kingdom_gate_rect()
                .is_some_and(|rect| rect.contains(cell_col, cell_row))
            {
                game.open_war_table();
                return true;
            }
            if let Some((building, _rect)) = game
                .kingdom_building_rects()
                .into_iter()
                .find(|(_, rect)| rect.contains(cell_col, cell_row))
            {
                game.open_hub_upgrade_menu(building);
                return true;
            }
            if game.click_hub_sheep_at(cell_col, cell_row) {
                return true;
            }
        }
        return true;
    }

    if game.scene == Scene::Bestiary {
        let drag_row = cell_row.min(game.viewport_rows.saturating_sub(1)) as i32;
        if is_right && !is_motion && !press {
            game.go_to_scene(Scene::Battle);
        } else if is_wheel && press {
            let step = if (btn & 3) == 0 { -1 } else { 1 };
            game.bestiary_scroll = game.bestiary_scroll.saturating_add(step).max(0);
        } else if left_click {
            let [up, down] = game.bestiary_scroll_rects();
            if up.contains(cell_col, cell_row) {
                game.bestiary_scroll = (game.bestiary_scroll - 1).max(0);
            } else if down.contains(cell_col, cell_row) {
                game.bestiary_scroll = game.bestiary_scroll.saturating_add(1);
            } else if cell_row < game.viewport_rows.saturating_sub(1) {
                game.bestiary_drag_row = Some(drag_row);
            }
        } else if press && is_left && is_motion {
            if let Some(previous_row) = &mut game.bestiary_drag_row {
                let delta = *previous_row - drag_row;
                game.bestiary_scroll = game.bestiary_scroll.saturating_add(delta).max(0);
                *previous_row = drag_row;
            }
        }
        return true;
    }

    // The wheel pans the battlefield or courtyard camera.
    // Alongside a real wheel, this is how a touchpad's two-finger scroll arrives.
    // Vertical wheel = vertical pan. Horizontal wheel (tilt/side swipe) = horizontal
    // pan. Alt turns the vertical wheel into horizontal panning, which covers
    // terminals that never send horizontal wheel buttons.
    if is_wheel {
        if press && !game.too_small {
            // Alt alone pans horizontally. Shift has no camera meaning: where a
            // terminal forwards it, Shift+wheel behaves like a plain wheel.
            let step = WHEEL_PAN_STEP;
            let sign = if game.invert_scroll { -1 } else { 1 };
            let horizontally = (btn & 8) != 0;
            let (dx, dy) = match btn & 3 {
                0 if horizontally => (-step * sign, 0), // Alt+wheel up
                0 => (0, -step * sign),                 // wheel up
                1 if horizontally => (step * sign, 0),  // Alt+wheel down
                1 => (0, step * sign),                  // wheel down
                2 => (-step * sign, 0),                 // wheel left
                3 => (step * sign, 0),                  // wheel right
                _ => (0, 0),
            };
            game.pan_camera(dx, dy);
        }
        return true;
    }

    if game.too_small {
        return true;
    }

    // HUD controls: pick a tower or summon the next wave.
    if left_click && game.scene == Scene::Battle {
        for (index, rect) in game.tower_card_rects().iter().enumerate() {
            if rect.contains(cell_col, cell_row) {
                game.close_tower_menu();
                game.select_tower(index);
                return true;
            }
        }
        if game.wave_button_rect().contains(cell_col, cell_row) {
            game.close_tower_menu();
            if game.level_state == crate::game::LevelState::Playing {
                game.start_next_wave();
            } else if game.level_state == crate::game::LevelState::Victory {
                game.open_kingdom();
            } else {
                game.restart_level();
            }
            return true;
        }
    }

    let in_hud = game.hud_contains(cell_col, cell_row);
    if in_hud && !(is_right && is_motion && game.drag.is_some()) {
        if left_click {
            game.close_tower_menu();
        }
        if is_right && !is_motion && !press {
            game.drag = None;
        }
        return true;
    }

    let screen_x = (col as i32 - 1) * 2;
    let screen_y = (row as i32 - 1) * 4;
    let px = screen_x - game.ox;
    let py = screen_y - game.oy;
    let tile = (px / TILE, py / TILE);
    let inside = game.clip.contains(screen_x, screen_y)
        && px >= 0
        && py >= 0
        && px < game.world.pw
        && py < game.world.ph;

    if is_right {
        if press && !is_motion {
            // Right button pressed — start a potential drag.
            game.drag = Some(crate::game::DragState {
                prev: (col, row),
                panned: false,
            });
        } else if is_motion {
            // Motion while right button is held — accumulate drag.
            if let Some(ref mut drag) = game.drag {
                let dcol = col as i32 - drag.prev.0 as i32;
                let drow = row as i32 - drag.prev.1 as i32;
                drag.prev = (col, row);

                // Convert terminal units to world-pixel delta.
                // Dragging right should move the camera left (map moves right),
                // so negate.
                let dx_px = -dcol * 2;
                let dy_px = -drow * 4;
                if dx_px != 0 || dy_px != 0 {
                    drag.panned = true;
                    game.pan_camera(dx_px, dy_px);
                }
            }
        } else {
            // Right button released.
            let was_drag = game.drag.as_ref().map_or(false, |d| d.panned);
            game.drag = None;
            // A right-click in build mode cancels the selected tower and enters
            // observation mode. In observation mode it closes the tower menu.
            if !was_drag {
                if game.tower_menu_open() {
                    game.close_tower_menu();
                } else if inside && !game.observing {
                    game.enter_observation();
                }
            }
        }
    } else {
        if inside {
            game.cursor = tile;
        }
        if left_click && inside {
            if game.observing {
                game.observe_tower(tile);
            } else {
                game.try_build(tile);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{handle_event, parse_input, parse_input_flush, Event, WHEEL_PAN_STEP};
    use crate::campaign::{upgrade_tree, upgrade_tree_kind, CampaignBuilding, UpgradeTreeKind};
    use crate::game::{Game, MenuPage, Scene, TargetMode, TowerMenuPage};

    fn wheel_event(game: &mut Game, btn: u32) {
        handle_event(
            game,
            &Event::Mouse {
                btn,
                col: 10,
                row: 10,
                press: true,
            },
        );
    }

    #[test]
    fn parses_keys_and_mouse_events() {
        let (events, leftover) =
            parse_input(b"\x1b[A\x1b[Z\t \x1b[<0;12;7M\x1b[<35;13;8M\x1b[<2;14;9m");
        assert!(leftover.is_empty());
        assert!(matches!(&events[..], [
            Event::Key(up),
            Event::Key(backtab),
            Event::Key(tab),
            Event::Key(space),
            Event::Mouse { btn: 0, col: 12, row: 7, press: true },
            Event::Mouse { btn: 35, col: 13, row: 8, press: true },
            Event::Mouse { btn: 2, col: 14, row: 9, press: false },
        ] if up == "up" && backtab == "backtab" && tab == "tab" && space == "space"));
    }

    #[test]
    fn parses_shift_modified_arrow_keys() {
        let (events, leftover) = parse_input(b"\x1b[1;2A\x1b[1;2B\x1b[1;2C\x1b[1;2D");
        assert!(leftover.is_empty());
        assert!(matches!(
            events.as_slice(),
            [
                Event::Key(up),
                Event::Key(down),
                Event::Key(right),
                Event::Key(left)
            ] if up == "shift+up"
                && down == "shift+down"
                && right == "shift+right"
                && left == "shift+left"
        ));
    }

    #[test]
    fn retains_incomplete_mouse_and_escape_sequences() {
        let (events, leftover) = parse_input(b"\x1b[<0;12;");
        assert!(events.is_empty());
        assert_eq!(leftover, b"\x1b[<0;12;");

        let (events, leftover) = parse_input(&[&leftover[..], b"7M"].concat());
        assert!(leftover.is_empty());
        assert!(matches!(
            events.as_slice(),
            [Event::Mouse {
                btn: 0,
                col: 12,
                row: 7,
                press: true
            }]
        ));

        let (events, leftover) = parse_input(b"\x1b[");
        assert!(events.is_empty());
        assert_eq!(leftover, b"\x1b[");
    }

    #[test]
    fn flushes_a_lone_escape_after_the_timeout() {
        let (events, leftover) = parse_input_flush(b"\x1b");
        assert!(leftover.is_empty());
        assert!(matches!(events.as_slice(), [Event::Key(key)] if key == "esc"));

        // Incomplete escape sequences must still wait for the rest of their bytes.
        let (events, leftover) = parse_input_flush(b"\x1b[");
        assert!(events.is_empty());
        assert_eq!(leftover, b"\x1b[");
    }

    #[test]
    fn dispatches_keyboard_and_mouse_controls() {
        let mut game = Game::new(160, 50);
        game.camera = (0, 0);
        game.layout(160, 50);
        game.cursor = (10, 5);
        let available_tile = (0..game.world.tw)
            .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
            .find(|tile| {
                !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile)
            })
            .unwrap();

        let cursor_x = game.cursor.0;
        assert!(handle_event(&mut game, &Event::Key("right".into())));
        assert_eq!(game.cursor.0, cursor_x + 1);
        for key in ["1", "2", "3", "4"] {
            assert!(handle_event(&mut game, &Event::Key(key.into())));
        }
        assert_eq!(game.sel, 3);

        let auto = game.auto;
        assert!(handle_event(&mut game, &Event::Key("a".into())));
        assert_eq!(game.cursor, (cursor_x, 5));
        assert_eq!(game.auto, auto);
        assert!(handle_event(&mut game, &Event::Key("d".into())));
        assert_eq!(game.cursor, (cursor_x + 1, 5));
        assert!(handle_event(&mut game, &Event::Key("w".into())));
        assert_eq!(game.cursor, (cursor_x + 1, 4));
        assert!(handle_event(&mut game, &Event::Key("s".into())));
        assert_eq!(game.cursor, (cursor_x + 1, 5));
        handle_event(&mut game, &Event::Key("n".into()));
        assert!(game.night);
        handle_event(&mut game, &Event::Key("p".into()));
        assert!(game.paused);
        let cursor = game.cursor;
        for key in ["H", "h", "j", "k", "l"] {
            assert!(handle_event(&mut game, &Event::Key(key.into())));
            assert_eq!(game.scene, Scene::Battle);
            assert_eq!(game.cursor, cursor);
            assert!(game.show_enemy_hp);
        }

        handle_event(&mut game, &Event::Key("tab".into()));
        assert_eq!(game.scene, Scene::Bestiary);
        handle_event(&mut game, &Event::Key("backtab".into()));
        assert_eq!(game.scene, Scene::Battle);
        // With no live run this starts a fresh level, which centres the camera.
        // Restore the origin that the mouse coordinate arithmetic below assumes.
        game.camera = (0, 0);
        game.layout(160, 50);

        let (tx, ty) = available_tile;
        let col = ((game.ox + tx * crate::data::TILE + 8) / 2 + 1) as u32;
        let row = ((game.oy + ty * crate::data::TILE + 8) / 4 + 1) as u32;
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 35,
                col,
                row,
                press: true,
            },
        );
        assert_eq!(game.cursor, available_tile);

        game.gold = 10_000;
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 0,
                col,
                row,
                press: true,
            },
        );
        assert!(game.world.towers.contains_key(&available_tile));
        // Right-click in build mode cancels the selection and observes instead
        // of selling: press then release at the same position (no drag).
        let gold_before = game.gold;
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 2,
                col,
                row,
                press: true,
            },
        );
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 2,
                col,
                row,
                press: false,
            },
        );
        assert!(game.observing);
        assert!(game.world.towers.contains_key(&available_tile));
        assert_eq!(game.gold, gold_before);

        // Right-clicking again while observing must not sell either.
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 2,
                col,
                row,
                press: true,
            },
        );
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 2,
                col,
                row,
                press: false,
            },
        );
        assert!(game.world.towers.contains_key(&available_tile));
        assert_eq!(game.gold, gold_before);

        // The sell helper is still available, but no input binding uses it.
        game.sell(available_tile);
        assert!(!game.world.towers.contains_key(&available_tile));
        game.select_tower(0);
        handle_event(&mut game, &Event::Key("space".into()));
        assert!(game.world.towers.contains_key(&available_tile));
        handle_event(&mut game, &Event::Key("x".into()));
        assert!(game.world.towers.contains_key(&available_tile));

        assert!(!game.wave_active);
        handle_event(&mut game, &Event::Key("e".into()));
        assert!(game.wave_active);
        assert_eq!(game.wave, 1);
        assert!(!game.wave_queue.is_empty());
        assert!(handle_event(&mut game, &Event::Key("q".into())));
        assert_eq!(game.menu_page(), MenuPage::ConfirmQuit);
        assert!(!handle_event(&mut game, &Event::Key("y".into())));
    }

    #[test]
    fn shift_arrows_and_wasd_pan_camera_and_stop_at_map_edges() {
        let mut game = Game::new(80, 24);
        let initial_camera = game.camera;

        for event in parse_input(b"DS").0 {
            handle_event(&mut game, &event);
        }
        assert_eq!(
            game.camera,
            (
                initial_camera.0 + crate::data::TILE,
                initial_camera.1 + crate::data::TILE
            )
        );

        for _ in 0..100 {
            handle_event(&mut game, &Event::Key("shift+right".into()));
            handle_event(&mut game, &Event::Key("shift+down".into()));
        }
        // Camera clamped to max pixel offset
        assert_eq!(game.camera.0, (game.world.pw - 160).max(0));
        assert_eq!(game.oy + game.world.ph, 24 * 4);

        // Verify a tile at the camera origin can be selected by mouse
        let tile = (
            game.camera.0 / crate::data::TILE,
            game.camera.1 / crate::data::TILE,
        );
        let col = ((game.ox + tile.0 * crate::data::TILE + 8) / 2 + 1) as u32;
        let row = ((game.oy + tile.1 * crate::data::TILE + 8) / 4 + 1) as u32;
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 35,
                col,
                row,
                press: true,
            },
        );
        assert_eq!(game.cursor, tile);

        let far_edge = game.camera;
        for event in parse_input(b"AW").0 {
            handle_event(&mut game, &event);
        }
        assert_eq!(
            game.camera,
            (
                far_edge.0 - crate::data::TILE,
                far_edge.1 - crate::data::TILE
            )
        );
    }

    #[test]
    fn wheel_and_alt_pan_the_camera() {
        let mut game = Game::new(160, 50);
        game.camera = (100, 100);
        game.layout(160, 50);

        wheel_event(&mut game, 65); // wheel down
        assert_eq!(game.camera, (100, 100 + WHEEL_PAN_STEP));
        wheel_event(&mut game, 64); // wheel up
        assert_eq!(game.camera, (100, 100));

        // Shift has no camera meaning and behaves like a plain wheel.
        wheel_event(&mut game, 69); // Shift+wheel down
        assert_eq!(game.camera, (100, 100 + WHEEL_PAN_STEP));
        wheel_event(&mut game, 68); // Shift+wheel up
        assert_eq!(game.camera, (100, 100));

        // Alt is the horizontal modifier; it is also the fallback for terminals
        // (notably foot) that reserve Shift for text selection.
        wheel_event(&mut game, 73); // Alt+wheel down pans right
        assert_eq!(game.camera, (100 + WHEEL_PAN_STEP, 100));
        wheel_event(&mut game, 72); // Alt+wheel up pans left
        assert_eq!(game.camera, (100, 100));

        // Horizontal wheel comes from a sideways two-finger swipe or wheel tilt.
        wheel_event(&mut game, 66); // wheel left
        assert_eq!(game.camera, (100 - WHEEL_PAN_STEP, 100));
        wheel_event(&mut game, 67); // wheel right
        assert_eq!(game.camera, (100, 100));
    }

    #[test]
    fn wheel_pan_stops_at_the_map_edges() {
        let mut game = Game::new(80, 24);
        game.camera = (0, 0);
        game.layout(80, 24);

        for _ in 0..200 {
            wheel_event(&mut game, 64); // wheel up
        }
        assert_eq!((game.ox, game.oy), (0, 0));

        for _ in 0..200 {
            wheel_event(&mut game, 65); // wheel down
        }
        assert_eq!(game.camera.0, 0);
        assert_eq!(game.oy + game.world.ph, 24 * 4);

        for _ in 0..200 {
            wheel_event(&mut game, 73); // Alt+wheel down
        }
        assert_eq!(game.camera.0, (game.world.pw - 160).max(0));
        assert_eq!(game.oy + game.world.ph, 24 * 4);

        for _ in 0..200 {
            wheel_event(&mut game, 66); // horizontal wheel left
        }
        assert_eq!(game.camera.0, 0);
        assert_eq!(game.oy + game.world.ph, 24 * 4);
    }

    #[test]
    fn invert_scroll_flips_wheel_panning_and_survives_restart() {
        let mut game = Game::new(160, 50);
        game.camera = (100, 100);
        game.layout(160, 50);
        game.invert_scroll = true;

        wheel_event(&mut game, 65);
        assert_eq!(game.camera, (100, 100 - WHEEL_PAN_STEP));
        wheel_event(&mut game, 73);
        assert_eq!(game.camera, (100 - WHEEL_PAN_STEP, 100 - WHEEL_PAN_STEP));

        game.restart_level();
        assert!(game.invert_scroll);
    }

    #[test]
    fn wheel_does_not_pan_when_the_terminal_is_too_small() {
        let mut game = Game::new(30, 8);
        let camera = game.camera;

        wheel_event(&mut game, 65);
        assert_eq!(game.camera, camera);
    }

    #[test]
    fn battle_menu_opens_the_bestiary_with_keyboard_or_mouse() {
        let mut game = Game::new(80, 24);
        game.begin_run(0);
        game.lives = 7;
        for use_mouse in [false, true] {
            handle_event(&mut game, &Event::Key("esc".into()));
            let index = game
                .menu_item_labels()
                .iter()
                .position(|label| label == "Bestiary")
                .unwrap();
            if use_mouse {
                let rect = game.menu_item_rect(index, game.viewport_cols, game.viewport_rows);
                assert!(click_rect(&mut game, rect));
            } else {
                for _ in 0..index {
                    handle_event(&mut game, &Event::Key("down".into()));
                }
                handle_event(&mut game, &Event::Key("enter".into()));
            }
            assert_eq!(game.scene, Scene::Bestiary);
            assert!(!game.menu_open());
            handle_event(&mut game, &Event::Key("esc".into()));
            assert_eq!(game.scene, Scene::Battle);
            assert_eq!(game.lives, 7);
        }
    }

    #[test]
    fn benchmark_description_area_is_clickable_to_select_workload() {
        let mut game = Game::new(80, 24);
        game.open_benchmark();

        let rect = game.menu_item_rect(0, game.viewport_cols, game.viewport_rows);
        assert_eq!(rect.y1, rect.y0 + 3);
        assert!(click(&mut game, rect.x1 - 1, rect.y0 + 2));
        assert!(matches!(
            game.menu_page(),
            MenuPage::Benchmark { preset: 0, .. }
        ));
    }

    #[test]
    fn benchmark_mouse_hover_highlights_the_full_description() {
        let mut game = Game::new(80, 24);
        game.open_benchmark();
        let rect = game.menu_item_rect(0, game.viewport_cols, game.viewport_rows);

        assert!(hover(&mut game, rect.x1 - 1, rect.y0 + 2));

        let mut screen = crate::gfx::Screen::new(80, 24);
        game.draw_menu(&mut screen);
        for row in rect.y0..rect.y1 {
            for col in rect.x0..rect.x1 {
                assert_eq!(
                    screen.tx[&(row, col)].bg,
                    crate::data::UI_BG,
                    "hovered workload background missing at {row},{col}"
                );
            }
        }
    }

    #[test]
    fn benchmark_duration_mouse_click_selects_the_clicked_value() {
        let mut game = Game::new(80, 24);
        game.open_benchmark();
        let duration = game
            .menu_item_labels()
            .iter()
            .position(|label| label.starts_with("Duration:"))
            .unwrap();
        let rect = game.menu_item_rect(duration, game.viewport_cols, game.viewport_rows);
        let forty_seconds_col = rect.x0 + 14 + 6 + 2 + 2;

        assert!(click(&mut game, forty_seconds_col, rect.y0));
        assert_eq!(game.menu_item_labels()[duration], "Duration: 40 s");
        assert_eq!(game.menu_selected(), duration);
    }

    #[test]
    fn benchmark_duration_mouse_hover_highlights_that_value() {
        let mut game = Game::new(80, 24);
        game.open_benchmark();
        let duration = game
            .menu_item_labels()
            .iter()
            .position(|label| label.starts_with("Duration:"))
            .unwrap();
        let rect = game.menu_item_rect(duration, game.viewport_cols, game.viewport_rows);
        let forty_seconds_col = rect.x0 + 14 + 6 + 2 + 2;

        assert!(hover(&mut game, forty_seconds_col, rect.y0));

        let mut screen = crate::gfx::Screen::new(80, 24);
        game.draw_menu(&mut screen);
        assert_eq!(
            screen.tx[&(rect.y0, forty_seconds_col)].bg,
            crate::data::UI_SELECT
        );
        assert_eq!(game.menu_item_labels()[duration], "Duration: 20 s");
    }

    #[test]
    fn escape_returns_from_the_bestiary_without_opening_the_menu() {
        let mut game = Game::new(128, 43);
        game.begin_run(0);
        game.lives = 7;
        game.open_bestiary();
        handle_event(&mut game, &Event::Key("esc".into()));
        assert_eq!(game.scene, Scene::Battle);
        assert_eq!(game.lives, 7);
        assert!(!game.menu_open());

        game.open_kingdom();
        game.open_bestiary();
        handle_event(&mut game, &Event::Key("esc".into()));
        assert_eq!(game.scene, Scene::Hub);
        assert!(!game.menu_open());
    }

    #[test]
    fn bestiary_scroll_keys_move_and_reset_when_changing_views() {
        let mut game = Game::new(128, 43);

        handle_event(&mut game, &Event::Key("tab".into()));
        assert_eq!(game.scene, Scene::Bestiary);
        for _ in 0..5 {
            handle_event(&mut game, &Event::Key("s".into()));
        }
        assert_eq!(game.bestiary_scroll, 5);
        handle_event(&mut game, &Event::Key("w".into()));
        assert_eq!(game.bestiary_scroll, 4);
        handle_event(&mut game, &Event::Key("k".into()));
        assert_eq!(game.bestiary_scroll, 4);

        handle_event(&mut game, &Event::Key("tab".into()));
        assert_eq!(game.scene, Scene::Battle);
        handle_event(&mut game, &Event::Key("backtab".into()));
        assert_eq!(game.scene, Scene::Bestiary);
        assert_eq!(game.bestiary_scroll, 0);
    }

    #[test]
    fn placement_cursor_stops_at_the_last_visible_tile() {
        let mut game = Game::new(80, 24);

        for _ in 0..100 {
            handle_event(&mut game, &Event::Key("right".into()));
            handle_event(&mut game, &Event::Key("down".into()));
        }

        assert_eq!(game.cursor, (24, 13));
        handle_event(&mut game, &Event::Key("right".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        assert_eq!(game.cursor, (24, 13));

        handle_event(&mut game, &Event::Key("shift+left".into()));
        handle_event(&mut game, &Event::Key("shift+up".into()));
        let last_visible_tile = (
            (game.clip.x1 - 1 - game.ox).div_euclid(crate::data::TILE),
            (game.clip.y1 - 1 - game.oy).div_euclid(crate::data::TILE),
        );
        assert_eq!(game.cursor, last_visible_tile);
    }

    fn click(game: &mut Game, col: usize, row: usize) -> bool {
        handle_event(
            game,
            &Event::Mouse {
                btn: 0,
                col: col as u32 + 1,
                row: row as u32 + 1,
                press: true,
            },
        )
    }

    fn click_rect(game: &mut Game, rect: crate::game::CellRect) -> bool {
        click(game, rect.x0 + (rect.x1 - rect.x0) / 2, rect.y0)
    }

    fn hover(game: &mut Game, col: usize, row: usize) -> bool {
        handle_event(
            game,
            &Event::Mouse {
                btn: 32,
                col: col as u32 + 1,
                row: row as u32 + 1,
                press: true,
            },
        )
    }

    #[test]
    fn war_map_mouse_can_browse_both_modes_and_launch_battles() {
        for (cols, rows) in [(40, 10), (80, 24), (128, 43)] {
            let mut game = Game::new(cols, rows);
            game.open_kingdom();
            let gate = game
                .kingdom_gate_rect()
                .expect("the gate should be visible");
            assert!(click_rect(&mut game, gate));
            assert!(game.war_table_open());
            assert!(!game.has_live_run());

            for index in 0..crate::levels::LEVELS.len() {
                let target = game
                    .war_table_row_rects()
                    .into_iter()
                    .find(|(level, _)| *level == index)
                    .map(|(_, rect)| rect)
                    .or_else(|| game.war_table_step_rect(true))
                    .expect("every level must be reachable by click");
                assert!(click_rect(&mut game, target));
                assert_eq!(game.war_table.as_ref().unwrap().selected, index);
            }

            let defend = game.war_table_primary_rect();
            assert!(click_rect(&mut game, defend));
            assert!(!game.has_live_run());
            let panel = game.war_panel_rect(cols, rows);
            assert!(click(&mut game, panel.x0, panel.y0));
            assert!(game.war_table_open());

            let endless = game.war_table_tab_rect(true);
            assert!(handle_event(&mut game, &Event::Key("d".into())));
            let quarry = game.war_table_row_rects()[3].1;
            assert!(click_rect(&mut game, quarry));
            assert!(!game.has_live_run());
            assert!(handle_event(&mut game, &Event::Key("a".into())));
            assert_eq!(
                game.war_table.as_ref().unwrap().selected,
                crate::levels::LEVELS.len() - 1
            );

            let back = game.war_table_back_rect();
            assert!(click_rect(&mut game, back));
            assert!(!game.war_table_open());
            assert!(click_rect(&mut game, gate));
            let defend = game.war_table_primary_rect();
            assert!(click_rect(&mut game, defend));
            assert!(game.is_preparing());
            assert_eq!(game.level_index, 0);

            game.open_kingdom();
            assert!(click_rect(&mut game, gate));
            assert!(click_rect(&mut game, endless));
            let start = game.war_table_primary_rect();
            assert!(click_rect(&mut game, start));
            assert!(game.is_preparing());
            assert_eq!(game.level_title(), "Endless · Quarry Roads");
        }
    }

    #[test]
    fn war_map_mouse_dismisses_on_the_backdrop_or_with_right_click() {
        let mut game = Game::new(80, 24);
        game.open_war_table();
        let panel = game.war_panel_rect(80, 24);
        let menu_icon = game.menu_icon_rect();
        assert!(!panel.contains(menu_icon.x0, menu_icon.y0));
        assert!(click(&mut game, menu_icon.x0, menu_icon.y0));
        assert!(!game.war_table_open());
        assert!(!game.menu_open());

        for (col, row) in [(panel.x0, panel.y0), (panel.x1, panel.y0)] {
            game.open_war_table();
            assert!(handle_event(
                &mut game,
                &Event::Mouse {
                    btn: 2,
                    col: col as u32 + 1,
                    row: row as u32 + 1,
                    press: true,
                },
            ));
            assert!(!game.war_table_open());
        }
    }

    #[test]
    fn war_map_wheel_is_scoped_to_list_and_resize_keeps_selection_visible() {
        fn wheel(game: &mut Game, rect: crate::game::CellRect, down: bool) {
            assert!(handle_event(
                game,
                &Event::Mouse {
                    btn: if down { 65 } else { 64 },
                    col: rect.x0 as u32 + 1,
                    row: rect.y0 as u32 + 1,
                    press: true,
                }
            ));
        }

        let mut game = Game::new(80, 24);
        game.open_war_table();
        let first = game.war_table_row_rects()[0].1;
        wheel(&mut game, first, false);
        assert_eq!(game.war_table.as_ref().unwrap().selected, 0);
        let defend = game.war_table_primary_rect();
        wheel(&mut game, defend, true);
        assert_eq!(game.war_table.as_ref().unwrap().selected, 0);
        for _ in 0..crate::levels::LEVELS.len() {
            wheel(&mut game, first, true);
        }
        let last = crate::levels::LEVELS.len() - 1;
        assert_eq!(game.war_table.as_ref().unwrap().selected, last);

        game.layout(40, 10);
        assert_eq!(game.war_table_row_rects().last().unwrap().0, last);
        let next = game.war_table_step_rect(true).unwrap();
        assert!(click_rect(&mut game, next));
        assert_eq!(game.war_table.as_ref().unwrap().selected, last);
        let previous = game.war_table_step_rect(false).unwrap();
        assert!(click_rect(&mut game, previous));
        assert_eq!(game.war_table.as_ref().unwrap().selected, last - 1);
        let endless = game.war_table_tab_rect(true);
        assert!(click_rect(&mut game, endless));
        let start = game.war_table_primary_rect();
        wheel(&mut game, start, false);
        assert_eq!(game.war_table.as_ref().unwrap().selected, last - 1);
        let first_map = game.war_table_row_rects()[0].1;
        wheel(&mut game, first_map, true);
        assert_eq!(game.endless_map, 1);
    }

    #[test]
    fn menu_keyboard_opens_navigates_and_toggles_settings() {
        let mut game = Game::new(128, 43);

        assert!(!game.menu_open());
        // T no longer opens the menu; Esc does.
        assert!(handle_event(&mut game, &Event::Key("t".into())));
        assert!(!game.menu_open());
        assert!(handle_event(&mut game, &Event::Key("esc".into())));
        assert!(game.menu_open());
        assert_eq!(game.menu_page(), MenuPage::Main);
        assert_eq!(game.menu_selected(), 0);

        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        assert_eq!(game.menu_selected(), 4);
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.menu_page(), MenuPage::Settings);
        assert_eq!(game.menu_selected(), 0);
        assert!(game.menu_item_labels()[0].contains("On"));

        let hp = game.show_enemy_hp;
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.show_enemy_hp, !hp);

        // Esc closes the menu from any page, including Settings.
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.menu_open());

        // Esc reopens and closes the menu.
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(game.menu_open());
        assert_eq!(game.menu_page(), MenuPage::Main);
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.menu_open());

        // Quit from the main menu opens the prompt and defaults to Cancel.
        handle_event(&mut game, &Event::Key("esc".into()));
        handle_event(&mut game, &Event::Key("up".into()));
        assert_eq!(game.menu_item_labels()[game.menu_selected()], "Quit (Q)");
        assert!(handle_event(&mut game, &Event::Key("enter".into())));
        assert_eq!(game.menu_page(), MenuPage::ConfirmQuit);
        assert_eq!(game.menu_selected(), 0);
        assert!(handle_event(&mut game, &Event::Key("enter".into())));
        assert_eq!(game.menu_page(), MenuPage::Main);
        assert_eq!(game.menu_item_labels()[game.menu_selected()], "Quit (Q)");
        assert!(handle_event(&mut game, &Event::Key("enter".into())));
        assert!(handle_event(&mut game, &Event::Key("down".into())));
        assert!(!handle_event(&mut game, &Event::Key("enter".into())));
    }

    #[test]
    fn quit_shortcuts_work_over_other_popups() {
        let (mut game, _) = game_with_open_tower_menu(crate::data::TowerKind::Archer);
        let t = game.t;

        for key in ["h", "j", "k", "l", "H"] {
            assert!(handle_event(&mut game, &Event::Key(key.into())));
            assert!(game.tower_menu_open());
            assert_eq!(game.tower_menu_selected(), 0);
        }
        for key in ["q", "Q"] {
            assert!(handle_event(&mut game, &Event::Key(key.into())));
            assert_eq!(game.menu_page(), MenuPage::ConfirmQuit);
        }
        game.update(0.1);
        assert_eq!(game.t, t);
        assert!(handle_event(&mut game, &Event::Key("esc".into())));
        assert!(!game.menu_open());
        assert!(game.tower_menu_open());

        assert!(handle_event(&mut game, &Event::Key("q".into())));
        let (events, leftover) = parse_input(b"\x03");
        assert!(leftover.is_empty());
        assert!(matches!(events.as_slice(), [Event::Key(key)] if key == "ctrl+c"));
        assert!(!handle_event(&mut game, &events[0]));
    }

    #[test]
    fn mouse_menu_icon_items_and_settings_work() {
        let mut game = Game::new(128, 43);
        game.gold = 7;

        let icon = game.menu_icon_rect();
        assert!(click_rect(&mut game, icon));
        assert!(game.menu_open());

        let settings = game.menu_item_rect(4, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, settings));
        assert_eq!(game.menu_page(), MenuPage::Settings);

        let hp = game.show_enemy_hp;
        let hp_item = game.menu_item_rect(0, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, hp_item));
        assert_eq!(game.show_enemy_hp, !hp);

        let invert = game.menu_item_rect(4, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, invert));
        assert!(game.invert_scroll);

        let fps = game.menu_item_rect(6, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, fps));
        assert_eq!(game.fps_limit, 144);

        let back = game.menu_item_rect(7, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, back));
        assert_eq!(game.menu_page(), MenuPage::Main);

        let restart = game.menu_item_rect(1, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, restart));
        assert!(!game.menu_open());
        assert_eq!(game.gold, 200);
        assert_eq!(game.fps_limit, 144);
        assert_eq!(game.show_enemy_hp, !hp);
        assert!(game.invert_scroll);

        let icon = game.menu_icon_rect();
        assert!(click_rect(&mut game, icon));
        let quit = game
            .menu_item_labels()
            .iter()
            .position(|label| label == "Quit (Q)")
            .unwrap();
        let quit = game.menu_item_rect(quit, game.viewport_cols, game.viewport_rows);
        assert!(click_rect(&mut game, quit));
        assert_eq!(game.menu_page(), MenuPage::ConfirmQuit);
        let confirm = game.menu_item_rect(1, game.viewport_cols, game.viewport_rows);
        assert!(!click_rect(&mut game, confirm));
    }

    #[test]
    fn saves_is_reachable_on_a_short_terminal() {
        let (cols, rows) = (40, 10);
        for scene in [Scene::Battle, Scene::Hub] {
            let mut game = Game::new(cols, rows);
            if scene == Scene::Hub {
                game.open_kingdom();
            }
            game.open_menu();
            for key in ["w", "left"] {
                handle_event(&mut game, &Event::Key(key.into()));
            }
            let saves = game.menu_selected();
            assert_eq!(game.menu_item_labels()[saves], "Saves");
            let rect = game.menu_item_rect(saves, cols, rows);
            assert_eq!(game.menu_item_at(rect.x0, rect.y0), Some(saves));
            assert!(click_rect(&mut game, rect));
            assert_eq!(game.menu_page(), MenuPage::Saves);
            handle_event(&mut game, &Event::Key("esc".into()));
            assert_eq!(game.menu_selected(), saves);
            let rect = game.menu_item_rect(saves, cols, rows);
            assert_eq!(game.menu_item_at(rect.x0, rect.y0), Some(saves));
        }
    }

    #[test]
    fn mouse_dismisses_the_esc_menu_in_battle_and_the_hub() {
        for scene in [Scene::Battle, Scene::Hub] {
            let (cols, rows) = (80, 24);
            let mut game = Game::new(cols, rows);
            if scene == Scene::Hub {
                game.open_kingdom();
            }
            let esc = Event::Key("esc".into());
            assert!(handle_event(&mut game, &esc));
            assert!(game.menu_open());
            let panel = game.menu_panel_rect(cols, rows);
            assert!(click(&mut game, panel.x0, panel.y0));
            assert!(game.menu_open());
            assert!(click(&mut game, panel.x1, panel.y0));
            assert!(!game.menu_open());

            assert!(handle_event(&mut game, &esc));
            assert!(handle_event(
                &mut game,
                &Event::Mouse {
                    btn: 2,
                    col: panel.x0 as u32 + 1,
                    row: panel.y0 as u32 + 1,
                    press: true,
                },
            ));
            assert!(!game.menu_open());
            assert_eq!(game.scene, scene);
        }
    }

    #[test]
    fn map_interaction_uses_the_visible_hud_footprint() {
        let (cols, rows) = (240, 43);
        let mut game = Game::new(cols, rows);
        let mut sprites = crate::sprites::load_all();
        let mut screen = crate::gfx::Screen::new(cols, rows);
        let mut scene = crate::gfx::Screen::new_scaled(cols, rows, 2);
        game.enter_observation();
        game.draw(&mut screen, &mut scene, &mut sprites);
        let mouse = |game: &mut Game, btn, col: usize, row: usize, press| {
            handle_event(
                game,
                &Event::Mouse {
                    btn,
                    col: col as u32 + 1,
                    row: row as u32 + 1,
                    press,
                },
            )
        };
        for row in [0, rows - 1] {
            let col = 205;
            assert!(!game.hud_contains(col, row));
            let tile = (
                (col as i32 * 2 - game.ox) / crate::data::TILE,
                (row as i32 * 4 - game.oy) / crate::data::TILE,
            );
            game.cursor = (0, 0);
            mouse(&mut game, 35, col, row, true);
            assert_eq!(game.cursor, tile);
            game.cursor = (0, 0);
            click(&mut game, col, row);
            assert_eq!(game.cursor, tile);
            mouse(&mut game, 35, 1, row, true);
            assert_eq!(game.cursor, tile);
        }
        mouse(&mut game, 2, 205, 0, true);
        mouse(&mut game, 34, 10, 0, true);
        assert!(game.drag.as_ref().unwrap().panned);
        mouse(&mut game, 2, 10, 0, false);
        assert!(game.drag.is_none());

        game.open_kingdom();
        let (building, (_, ty)) = game.world.kingdom_buildings[0];
        game.pan_camera(0, game.oy + ty * crate::data::TILE);
        game.draw(&mut screen, &mut scene, &mut sprites);
        let rect = game
            .kingdom_building_rects()
            .into_iter()
            .find(|(kind, _)| *kind == building)
            .unwrap()
            .1;
        let col = (rect.x0..rect.x1)
            .find(|&x| !game.hud_contains(x, 0))
            .unwrap();
        assert!(rect.contains(col, 0));
        mouse(&mut game, 35, col, 0, true);
        assert_eq!(game.hub_hovered_building(), Some(building));
        click(&mut game, col, 0);
        assert!(game.hub_upgrade_menu_open());
    }

    #[test]
    fn mouse_hud_selects_tower_and_summons_wave() {
        let mut game = Game::new(128, 43);
        game.auto = false;

        let cards = game.tower_card_rects();
        assert_eq!(cards.len(), 4);
        assert!(click_rect(&mut game, cards[2]));
        assert_eq!(game.sel, 2);
        assert!(game.world.towers.is_empty());

        assert!(!game.wave_active);
        let summon = game.wave_button_rect();
        assert!(click_rect(&mut game, summon));
        assert!(game.wave_active);
        assert_eq!(game.wave, 1);
    }

    #[test]
    fn observation_mode_from_hud_and_clicking_a_tower() {
        let mut game = Game::new(128, 43);
        game.gold = 10_000;

        let cards = game.tower_card_rects();
        assert!(click_rect(&mut game, cards[0]));
        assert!(game.observing);
        assert_eq!(game.sel, 0);

        game.world.towers.clear();
        let tile = game.cursor;
        game.world.towers.insert(
            tile,
            crate::game::Tower::new(crate::data::TowerKind::Archer, tile),
        );
        let col = ((game.ox + tile.0 * crate::data::TILE + 8) / 2 + 1) as u32;
        let row = ((game.oy + tile.1 * crate::data::TILE + 8) / 4 + 1) as u32;
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 0,
                col,
                row,
                press: true,
            },
        );
        assert_eq!(game.observed_tower, Some(tile));
        assert!(game.tower_menu_open());

        // Clicking empty ground outside the popup closes the menu and clears
        // the inspected tower without building anything.
        let towers_before = game.world.towers.len();
        let empty = (tile.0.saturating_sub(8), tile.1);
        let col = ((game.ox + empty.0 * crate::data::TILE + 8) / 2 + 1) as u32;
        let row = ((game.oy + empty.1 * crate::data::TILE + 8) / 4 + 1) as u32;
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 0,
                col,
                row,
                press: true,
            },
        );
        assert_eq!(game.observed_tower, None);
        assert!(!game.tower_menu_open());
        assert_eq!(game.world.towers.len(), towers_before);
    }

    #[test]
    fn enter_in_observation_mode_inspects_the_tower_under_the_cursor() {
        let mut game = Game::new(128, 43);
        game.select_tower(0);
        assert!(game.observing);

        let tile = game.cursor;
        game.world.towers.clear();
        game.world.towers.insert(
            tile,
            crate::game::Tower::new(crate::data::TowerKind::Archer, tile),
        );

        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.observed_tower, Some(tile));
        assert!(game.tower_menu_open());

        // Close the popup first; Enter on empty ground then behaves like a
        // left-click there: it clears the inspected tower and builds nothing.
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.tower_menu_open());
        let empty = (tile.0 + 1, tile.1);
        game.cursor = empty;
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.observed_tower, None);
        assert!(!game.world.towers.contains_key(&empty));
    }

    #[test]
    fn preview_requires_literal_dev_in_one_bestiary_visit() {
        let mut game = Game::new(80, 24);
        game.open_bestiary();
        let key = |game: &mut Game, k: &str| handle_event(game, &Event::Key(k.into()));
        for k in ["right", "e", "v", "d", "tab", "backtab", "e", "v"] {
            key(&mut game, k);
        }
        assert!(game.asset_preview.is_none());
        game.bestiary_scroll = 2;
        for k in ["d", "e", "v"] {
            key(&mut game, k);
        }
        assert!(game.asset_preview.is_some());
        let battle_time = game.t;
        game.update(0.5);
        assert_eq!(game.t, battle_time);
        wheel_event(&mut game, 65);
        key(&mut game, "esc");
        assert!(game.asset_preview.is_none());
        assert_eq!(game.scene, Scene::Bestiary);
        assert_eq!(game.bestiary_scroll, 2);
    }

    #[test]
    fn bestiary_wheel_and_arrows_scroll_the_same_catalog() {
        let mut game = Game::new(80, 24);
        game.discoveries = crate::data::ORDER.to_vec();
        game.open_bestiary();
        wheel_event(&mut game, 65);
        assert_eq!(game.bestiary_scroll, 1);
        handle_event(&mut game, &Event::Key("down".into()));
        assert_eq!(game.bestiary_scroll, 2);
        wheel_event(&mut game, 64);
        handle_event(&mut game, &Event::Key("up".into()));
        assert_eq!(game.bestiary_scroll, 0);
    }

    #[test]
    fn dragging_the_bestiary_scrolls_like_grabbing_the_page() {
        let mut game = Game::new(80, 24);
        game.open_bestiary();
        let mouse = |game: &mut Game, btn, row, press| {
            handle_event(
                game,
                &Event::Mouse {
                    btn,
                    col: 10,
                    row,
                    press,
                },
            );
        };

        mouse(&mut game, 0, 15, true);
        mouse(&mut game, 32, 10, true);
        assert_eq!(game.bestiary_scroll, 5);
        mouse(&mut game, 32, 13, true);
        assert_eq!(game.bestiary_scroll, 2);
        mouse(&mut game, 0, 13, false);
        mouse(&mut game, 35, 9, true);
        mouse(&mut game, 32, 8, true);
        assert_eq!(game.bestiary_scroll, 2);
    }

    #[test]
    fn right_click_returns_from_the_bestiary_to_its_origin() {
        for origin in [Scene::Battle, Scene::Hub] {
            let mut game = Game::new(80, 24);
            game.begin_run(0);
            if origin == Scene::Hub {
                game.open_kingdom();
            }
            game.open_bestiary();
            for press in [true, false] {
                handle_event(
                    &mut game,
                    &Event::Mouse {
                        btn: 2,
                        col: 10,
                        row: 10,
                        press,
                    },
                );
            }
            assert_eq!(game.scene, origin);
            assert!(!game.menu_open());
        }
    }

    #[test]
    fn mouse_tabs_switch_views_and_scroll_the_bestiary() {
        let mut game = Game::new(128, 43);

        let tabs = game.view_tab_rects();
        assert_eq!(tabs.len(), 2);
        assert!(click_rect(&mut game, tabs[1].1));
        assert_eq!(game.scene, Scene::Bestiary);

        let [up, down] = game.bestiary_scroll_rects();
        assert!(click_rect(&mut game, down));
        assert_eq!(game.bestiary_scroll, 1);
        assert!(click_rect(&mut game, up));
        assert_eq!(game.bestiary_scroll, 0);

        // Mouse wheel scrolls the Bestiary as well.
        handle_event(
            &mut game,
            &Event::Mouse {
                btn: 65,
                col: 2,
                row: 2,
                press: true,
            },
        );
        assert_eq!(game.bestiary_scroll, 1);

        assert!(click_rect(&mut game, tabs[0].1));
        assert_eq!(game.scene, Scene::Battle);
    }

    #[test]
    fn victory_war_map_shortcut_takes_precedence_over_lighting() {
        use crate::game::LevelState;

        let mut game = Game::new(128, 43);
        for key in ["n", "N"] {
            game.begin_run(0);
            let previous_lighting = game.night;
            handle_event(&mut game, &Event::Key("n".into()));
            assert_ne!(game.night, previous_lighting);
            assert!(!game.war_table_open());

            game.level_state = LevelState::Victory;
            let victory_lighting = game.night;
            handle_event(&mut game, &Event::Key(key.into()));
            assert!(game.war_table_open(), "victory shortcut {key}");
            assert_eq!(game.night, victory_lighting);
        }
    }

    #[test]
    fn result_keyboard_and_mouse_share_focus() {
        use super::{handle_key, handle_mouse};
        let mut game = Game::new(40, 10);
        game.begin_run(0);
        game.level_state = crate::game::LevelState::Defeat;
        handle_key(&mut game, "w");
        assert_eq!(
            game.result_actions()[game.result_focus].0,
            crate::game::ResultAction::Keep
        );
        handle_key(&mut game, "s");
        let rect = game.result_action_rects()[1].1;
        handle_mouse(&mut game, 35, rect.x1 as u32, rect.y0 as u32 + 1, false);
        assert_eq!(
            game.result_actions()[game.result_focus].0,
            crate::game::ResultAction::WarMap
        );
        handle_key(&mut game, "enter");
        assert!(game.war_table_open());
    }

    #[test]
    fn victory_war_map_shortcut_dismisses_an_open_tower_menu() {
        let (mut game, _) = game_with_open_tower_menu(crate::data::TowerKind::Archer);
        game.level_state = crate::game::LevelState::Victory;

        handle_event(&mut game, &Event::Key("n".into()));

        assert!(game.war_table_open());
        assert!(!game.tower_menu_open());
    }

    #[test]
    fn hub_tabs_open_the_war_map_and_galleries_without_corrupting_worlds() {
        let mut game = Game::new(128, 43);
        let battle_castle = game.world.castle;
        let battle_segments = game.world.segs.len();
        assert!(battle_segments > 0);

        game.open_kingdom();
        let hub_castle = game.world.castle;
        assert_eq!(hub_castle.0, 32);
        assert_ne!(hub_castle, battle_castle);
        assert!(game.world.segs.is_empty());

        // The hub strip replaces the battle tab with the War Map.
        let tabs = game.hub_tab_rects();
        assert!(click_rect(&mut game, tabs[0].1));
        assert!(game.war_table_open());
        assert_eq!(game.scene, Scene::Hub);
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.war_table_open());

        assert!(click_rect(&mut game, tabs[1].1));
        assert_eq!(game.scene, Scene::Bestiary);
        assert_eq!(game.world.castle, battle_castle);
        assert_eq!(game.world.segs.len(), battle_segments);

        // The first Bestiary tab returns to the courtyard.
        let view_tabs = game.view_tab_rects();
        assert!(click_rect(&mut game, view_tabs[0].1));
        assert_eq!(game.scene, Scene::Hub);
        assert!(!game.run_started);
        assert_eq!(game.world.castle, hub_castle);
        assert!(game.world.segs.is_empty());

        // M is the keyboard equivalent of the War Map tab.
        handle_event(&mut game, &Event::Key("m".into()));
        assert!(game.war_table_open());
        assert_eq!(game.scene, Scene::Hub);
    }

    #[test]
    fn keyboard_tabs_return_from_the_bestiary_to_the_courtyard() {
        for key in ["tab", "backtab"] {
            let mut game = Game::new(128, 43);
            game.open_kingdom();
            let hub_castle = game.world.castle;
            handle_event(&mut game, &Event::Key("esc".into()));
            handle_event(&mut game, &Event::Key("down".into()));
            handle_event(&mut game, &Event::Key("enter".into()));
            assert_eq!(game.scene, Scene::Bestiary);

            handle_event(&mut game, &Event::Key(key.into()));
            assert_eq!(game.scene, Scene::Hub);
            assert_eq!(game.world.castle, hub_castle);
            assert!(!game.run_started);
        }
    }

    #[test]
    fn hub_buildings_are_clickable_across_their_full_width() {
        let mut game = Game::new(128, 43);
        game.open_kingdom();

        let (building, rect) = game.kingdom_building_rects()[0];
        // The old hitbox stopped halfway through the facade.
        assert!(click(&mut game, rect.x1 - 1, rect.y0 + 2));
        assert_eq!(game.campaign.selected, Some(building));
    }

    #[test]
    fn hub_mouse_hover_previews_without_changing_selection() {
        let mut game = Game::new(128, 43);
        game.open_kingdom();
        game.select_campaign_building(CampaignBuilding::Chapel);

        let (building, rect) = game
            .kingdom_building_rects()
            .into_iter()
            .find(|(building, _)| *building == CampaignBuilding::Workshop)
            .expect("the workshop should be visible");
        assert_ne!(game.campaign.selected, Some(building));

        assert!(hover(&mut game, rect.x0 + 1, rect.y0 + 1));
        assert_eq!(game.hub_hovered_building(), Some(building));
        assert!(!game.hub_gate_hovered());
        assert_eq!(
            game.campaign.selected,
            Some(CampaignBuilding::Chapel),
            "hover must not replace the keyboard/click selection"
        );

        let gate = game
            .kingdom_gate_rect()
            .expect("the gate should be visible");
        assert!(hover(&mut game, gate.x0 + 1, gate.y0 + 1));
        assert!(game.hub_gate_hovered());
        assert_eq!(game.hub_hovered_building(), None);

        // Empty ground clears the preview instead of leaving a stale cue.
        assert!(hover(&mut game, 0, 2));
        assert_eq!(game.hub_hovered_building(), None);
        assert!(!game.hub_gate_hovered());

        // Keyboard focus must take over cleanly, not leave a hover highlight
        // on the plot the mouse happened to be resting on.
        assert!(hover(&mut game, rect.x0 + 1, rect.y0 + 1));
        handle_event(&mut game, &Event::Key("left".into()));
        assert_eq!(game.hub_hovered_building(), None);
    }

    #[test]
    fn hub_number_keys_focus_the_assigned_buildings() {
        let mut game = Game::new(128, 43);
        game.open_kingdom();

        for (key, building) in [
            ("1", CampaignBuilding::ArcheryRange),
            ("2", CampaignBuilding::Workshop),
            ("3", CampaignBuilding::TrainingCamp),
            ("4", CampaignBuilding::Chapel),
        ] {
            handle_event(&mut game, &Event::Key(key.into()));
            assert_eq!(game.campaign.selected, Some(building), "key {key}");
        }
    }

    #[test]
    fn hub_arrows_focus_plots_and_enter_opens_their_screens() {
        let mut game = Game::new(128, 43);
        game.open_kingdom();
        assert!(game.hub_gate_focused());

        // Enter on the gate opens the War Map, not a battle.
        handle_event(&mut game, &Event::Key("enter".into()));
        assert!(game.war_table_open());
        assert_eq!(game.scene, Scene::Hub);
        handle_event(&mut game, &Event::Key("esc".into()));

        game.campaign.currency = 100;
        game.select_campaign_building(CampaignBuilding::TrainingCamp);
        assert_eq!(game.campaign.selected, Some(CampaignBuilding::TrainingCamp));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert!(game.hub_upgrade_menu_open());
        assert_eq!(game.campaign.currency, 100);
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.campaign.level(CampaignBuilding::TrainingCamp), 1);
        assert_eq!(game.campaign.currency, 93);
        assert_eq!(game.scene, Scene::Hub);
    }

    #[test]
    fn hub_building_click_opens_upgrade_tree_and_node_click_purchases() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 100;
        game.open_kingdom();
        let (_, building_rect) = game
            .kingdom_building_rects()
            .into_iter()
            .find(|(building, _)| *building == CampaignBuilding::Chapel)
            .expect("chapel should be visible");
        assert!(click_rect(&mut game, building_rect));
        assert!(game.hub_upgrade_menu_open());
        assert_eq!(game.campaign.currency, 100);

        let root = game.hub_upgrade_menu_node_rect(0);
        assert!(click_rect(&mut game, root));
        assert_eq!(game.campaign.currency, 100);
        assert!(click_rect(&mut game, root));
        assert_eq!(game.campaign.currency, 93);
        assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 1);

        let child = game.hub_upgrade_menu_node_rect(1);
        assert!(click_rect(&mut game, child));
        assert_eq!(game.campaign.currency, 93);
        assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 1);

        assert!(click(&mut game, 1, 1));
        assert!(!game.hub_upgrade_menu_open());
    }

    #[test]
    fn hub_upgrade_tree_first_click_selects_and_second_click_buys() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 200;
        game.open_kingdom();
        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);

        // Clicking a different node only selects it.
        let child = game.hub_upgrade_menu_node_rect(1);
        assert!(click_rect(&mut game, child));
        assert_eq!(game.campaign.currency, 200);
        assert_eq!(game.hub_upgrade_menu_selected(), Some(1));

        // Buying requires a deliberate second click, and locked nodes still
        // refuse the purchase.
        assert!(click_rect(&mut game, child));
        assert_eq!(game.campaign.currency, 200);
        assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 0);

        let root = game.hub_upgrade_menu_node_rect(0);
        assert!(click_rect(&mut game, root));
        assert_eq!(game.campaign.currency, 200);
        assert!(click_rect(&mut game, root));
        assert_eq!(game.campaign.currency, 193);
        assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 1);
    }

    #[test]
    fn hub_upgrade_tree_flashes_dark_red_for_failed_purchase_attempts() {
        use crate::data::UI_FG;
        use crate::gfx::Screen;

        let failure_colors = (UI_FG, 0x842b3b);
        let mut game = Game::new(128, 43);
        game.campaign.currency = 0;
        game.open_kingdom();
        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);

        let mut screen = Screen::new(128, 43);
        let mut row_colors = |game: &Game, node| {
            let rect = game.hub_upgrade_menu_node_rect(node);
            game.draw_hub_upgrade_menu(&mut screen);
            let cell = &screen.tx[&(rect.y0, rect.x0)];
            (cell.fg, cell.bg)
        };
        let root = game.hub_upgrade_menu_node_rect(0);
        assert!(click_rect(&mut game, root));
        let normal_colors = row_colors(&game, 0);
        assert_ne!(normal_colors, failure_colors);

        assert!(click_rect(&mut game, root));
        assert_eq!(row_colors(&game, 0), failure_colors);
        assert_eq!(game.campaign.currency, 0);
        assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 0);
        game.update(0.19);
        assert_eq!(row_colors(&game, 0), failure_colors);
        game.update(0.02);
        assert_eq!(row_colors(&game, 0), normal_colors);

        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(row_colors(&game, 0), failure_colors);
        let child = game.hub_upgrade_menu_node_rect(1);
        assert!(click_rect(&mut game, child));
        let locked_colors = row_colors(&game, 1);
        assert!(click_rect(&mut game, child));
        assert_eq!(row_colors(&game, 1), failure_colors);
        game.update(0.19);
        assert_eq!(row_colors(&game, 1), failure_colors);
        game.update(0.02);
        assert_eq!(row_colors(&game, 1), locked_colors);
    }

    #[test]
    fn hub_upgrade_tree_hover_previews_but_does_not_arm_a_purchase() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 200;
        game.open_kingdom();
        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);

        let root = game.hub_upgrade_menu_node_rect(0);
        let col = root.x0 + (root.x1 - root.x0) / 2;
        let row = root.y0;
        assert!(hover(&mut game, col, row));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(0));

        // The first click after hovering still only selects the node.
        assert!(click(&mut game, col, row));
        assert_eq!(game.campaign.currency, 200);
        assert!(click(&mut game, col, row));
        assert_eq!(game.campaign.currency, 193);
    }

    #[test]
    fn hub_upgrade_tree_navigation_follows_the_rendered_tree() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 500;
        game.open_kingdom();
        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);
        assert_eq!(game.hub_upgrade_menu_selected(), Some(0));

        handle_event(&mut game, &Event::Key("down".into()));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(1));
        assert!(handle_event(&mut game, &Event::Key("right".into())));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(1));
        handle_event(&mut game, &Event::Key("down".into()));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(2));
        handle_event(&mut game, &Event::Key("left".into()));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(1));
        handle_event(&mut game, &Event::Key("up".into()));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(0));
        handle_event(&mut game, &Event::Key("left".into()));
        assert_eq!(
            game.hub_upgrade_menu_selected(),
            Some(0),
            "the root has no parent"
        );

        let last = upgrade_tree_kind(CampaignBuilding::Chapel, UpgradeTreeKind::Kingdom)
            .nodes
            .len()
            - 1;
        handle_event(&mut game, &Event::Key("end".into()));
        assert_eq!(
            game.hub_upgrade_menu_selected(),
            Some(UpgradeTreeKind::Kingdom.slot(last))
        );
        handle_event(&mut game, &Event::Key("home".into()));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(0));

        // Arrows never spend peasants, and only Esc/Backspace close the tree.
        assert_eq!(game.campaign.currency, 500);
        handle_event(&mut game, &Event::Key("x".into()));
        assert!(game.hub_upgrade_menu_open());
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.hub_upgrade_menu_open());

        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);
        handle_event(&mut game, &Event::Key("backspace".into()));
        assert!(!game.hub_upgrade_menu_open());
    }

    #[test]
    fn hub_upgrade_tree_tab_and_u_jump_to_the_next_ready_node() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 500;
        game.open_kingdom();
        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);
        assert_eq!(game.hub_upgrade_menu_selected(), Some(0));

        // Tab and U both move to the next ready node instead of switching trees.
        assert!(game
            .campaign
            .purchase_node(CampaignBuilding::Chapel, 0)
            .is_ok());
        handle_event(&mut game, &Event::Key("tab".into()));
        assert_eq!(game.hub_upgrade_menu_selected(), Some(1));
        handle_event(&mut game, &Event::Key("u".into()));
        assert_eq!(
            game.hub_upgrade_menu_selected(),
            Some(4),
            "the next ready node in render order"
        );
    }

    #[test]
    fn kingdom_upgrades_sit_below_the_tower_tree_and_are_bought_in_place() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 2_000;
        game.open_kingdom();
        // Own the whole tower tree so the first ready node is the kingdom root.
        let tower = upgrade_tree(CampaignBuilding::Chapel);
        for node in 0..tower.nodes.len() {
            game.campaign
                .purchase_node(CampaignBuilding::Chapel, node)
                .unwrap();
        }
        game.open_hub_upgrade_menu(CampaignBuilding::Chapel);
        assert_eq!(
            game.hub_upgrade_menu_selected(),
            Some(UpgradeTreeKind::Kingdom.slot(0)),
            "the kingdom tree follows the tower tree in one combined list"
        );
        assert!(!game
            .campaign
            .kingdom_node_purchased(CampaignBuilding::Chapel, 0));
        let before = game.campaign.currency;
        handle_event(&mut game, &Event::Key("enter".into()));
        assert!(game
            .campaign
            .kingdom_node_purchased(CampaignBuilding::Chapel, 0));
        assert_eq!(
            game.campaign.currency,
            before
                - upgrade_tree_kind(CampaignBuilding::Chapel, UpgradeTreeKind::Kingdom)
                    .node(0)
                    .unwrap()
                    .cost
        );
        assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 1);
    }

    #[test]
    fn hub_night_key_toggles_the_courtyard_lighting() {
        let mut game = Game::new(128, 43);
        game.open_kingdom();
        let before = game.night;
        handle_event(&mut game, &Event::Key("n".into()));
        assert_ne!(game.night, before);
        handle_event(&mut game, &Event::Key("n".into()));
        assert_eq!(game.night, before);
    }

    #[test]
    fn hub_menu_is_contextual_and_opens_the_war_map() {
        let mut game = Game::new(128, 43);
        game.open_kingdom();

        handle_event(&mut game, &Event::Key("esc".into()));
        assert_eq!(game.menu_page(), MenuPage::Hub);
        assert!(game.menu_item_labels()[0].contains("War Map"));

        // War Map is first and opens the overlay without starting a run.
        handle_event(&mut game, &Event::Key("enter".into()));
        assert!(!game.menu_open());
        assert!(game.war_table_open());
        assert_eq!(game.scene, Scene::Hub);
        handle_event(&mut game, &Event::Key("esc".into()));

        // Bestiary is the second hub menu entry.
        game.open_kingdom();
        handle_event(&mut game, &Event::Key("esc".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert!(!game.menu_open());
        assert_eq!(game.scene, Scene::Bestiary);

        // Settings is the third entry; Back is the eighth settings row.
        game.open_kingdom();
        handle_event(&mut game, &Event::Key("esc".into()));
        for _ in 0..2 {
            handle_event(&mut game, &Event::Key("down".into()));
        }
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.menu_page(), MenuPage::Settings);

        // Settings returns to the hub menu, not the battle menu.
        for _ in 0..7 {
            handle_event(&mut game, &Event::Key("down".into()));
        }
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.menu_page(), MenuPage::Hub);
        assert_eq!(game.menu_selected(), 2);
    }

    #[test]
    fn battle_menu_has_a_safe_route_back_to_the_kingdom() {
        let mut game = Game::new(128, 43);
        game.begin_run(0);
        assert_eq!(game.scene, Scene::Battle);

        handle_event(&mut game, &Event::Key("esc".into()));
        assert_eq!(game.menu_page(), MenuPage::Main);
        assert!(game.menu_item_labels()[2].contains("Kingdom Hub"));

        // Down twice: Continue, Restart, Kingdom Hub.
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert!(!game.menu_open());
        assert_eq!(game.scene, Scene::Hub);
        assert!(
            !game.has_live_run(),
            "leaving the battle for the kingdom ends the run"
        );
        assert!(!game.is_preparing());
    }

    #[test]
    fn settings_reset_needs_confirmation_and_keeps_player_preferences() {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 500;
        game.campaign.cleared = 0b111;
        game.campaign.next_level = 3;
        game.show_enemy_hp = false;
        game.invert_scroll = true;
        game.open_kingdom();
        game.open_menu();
        assert!(game.activate_menu_item(2));
        assert_eq!(game.menu_page(), MenuPage::Settings);

        // First activation arms the reset but changes nothing.
        assert!(game.activate_menu_item(5));
        assert!(game.menu.as_ref().is_some_and(|menu| menu.confirm_reset));
        assert_eq!(game.campaign.currency, 500);
        assert_eq!(game.campaign.cleared, 0b111);

        // Moving away disarms it, so a stray keypress cannot wipe progress.
        game.menu_move(1);
        game.menu_move(-1);
        assert!(!game.menu.as_ref().is_some_and(|menu| menu.confirm_reset));

        // A deliberate second activation resets campaign state but not settings.
        assert!(game.activate_menu_item(5));
        assert!(game.activate_menu_item(5));
        assert_eq!(game.campaign.currency, 0);
        assert_eq!(game.campaign.cleared, 0);
        assert_eq!(game.campaign.next_level, 0);
        assert!(!game.show_enemy_hp);
        assert!(game.invert_scroll);
        assert!(!game.menu_open());
        assert_eq!(game.scene, Scene::Hub);
    }

    #[test]
    fn menu_freezes_the_simulation() {
        let mut game = Game::new(128, 43);
        game.auto = false;
        game.start_next_wave();
        game.update(0.05);
        let t = game.t;
        let elapsed = game.wave_elapsed;

        handle_event(&mut game, &Event::Key("esc".into()));
        game.update(1.0);
        assert_eq!(game.t, t);
        assert_eq!(game.wave_elapsed, elapsed);
    }

    // Tower context menu

    /// Place one tower and open its context menu without going through the
    /// build flow, so tests can target a known tile.
    fn game_with_open_tower_menu(kind: crate::data::TowerKind) -> (Game, (i32, i32)) {
        let mut game = Game::new(128, 43);
        game.auto = false;
        game.gold = 1_000;
        game.observing = true;
        game.world.towers.clear();
        let tile = game.cursor;
        game.world
            .towers
            .insert(tile, crate::game::Tower::new(kind, tile));
        game.open_tower_menu(tile);
        (game, tile)
    }

    fn click_menu_item(game: &mut Game, index: usize) -> bool {
        let rect = game.tower_menu_item_rect(index);
        click_rect(game, rect)
    }

    #[test]
    fn tower_menu_upgrade_shows_affordability_and_purchase_feedback() {
        use crate::data::{TowerKind, UI_GREEN, UI_RED};
        use crate::gfx::Screen;

        let (mut game, tile) = game_with_open_tower_menu(TowerKind::Archer);
        // Let the opening wipe finish so every popup row is drawn.
        game.update(crate::game::TOWER_MENU_OPEN_SECONDS);
        let cost = game.world.towers[&tile].upgrade_cost();
        game.gold = cost - 1;
        let mut screen = Screen::new(128, 43);
        let row_background = |game: &Game, screen: &mut Screen| {
            game.draw_tower_menu(screen);
            let rect = game.tower_menu_item_rect(0);
            screen.tx[&(rect.y0, rect.x0)].bg
        };

        assert_eq!(row_background(&game, &mut screen), 0x505050);
        game.tower_menu_set_selected(1);
        assert_eq!(row_background(&game, &mut screen), 0x505050);

        assert!(click_menu_item(&mut game, 0));
        assert_eq!(row_background(&game, &mut screen), UI_RED);
        assert_eq!(game.world.towers[&tile].level, 1);
        assert_eq!(game.gold, cost - 1);
        assert_eq!(game.toast.0, "Not enough gold! Need 1 more.");

        game.update(0.19);
        assert_eq!(row_background(&game, &mut screen), UI_RED);
        game.update(0.02);
        assert_eq!(row_background(&game, &mut screen), 0x505050);

        assert!(click_menu_item(&mut game, 0));
        assert_eq!(row_background(&game, &mut screen), UI_RED);
        game.gold = cost;
        assert_eq!(row_background(&game, &mut screen), 0x243b2b);
        game.tower_menu_set_selected(0);
        assert_eq!(row_background(&game, &mut screen), 0x3a6044);
        assert!(click_menu_item(&mut game, 0));
        assert_eq!(game.world.towers[&tile].level, 2);
        assert_eq!(game.gold, 0);
        assert_eq!(row_background(&game, &mut screen), UI_GREEN);
        game.update(0.19);
        assert_eq!(row_background(&game, &mut screen), UI_GREEN);
        game.update(0.02);
        assert_eq!(row_background(&game, &mut screen), 0x505050);
    }

    #[test]
    fn tower_menu_wipes_open_from_the_top_down() {
        use crate::data::{TowerKind, UI_PANEL};
        use crate::gfx::Screen;

        let (mut game, _) = game_with_open_tower_menu(TowerKind::Archer);
        let panel = game.tower_menu_panel_rect();
        let top_px = panel.y0 * 2;
        let height_px = (panel.y1 - panel.y0) * 2;
        let last_item = game.tower_menu_item_rect(game.tower_menu_item_count() - 1);
        let draw = |game: &Game| {
            let mut screen = Screen::new(game.viewport_cols, game.viewport_rows);
            game.draw_tower_menu(&mut screen);
            screen
        };

        // Nothing is visible at the moment the popup opens.
        let screen = draw(&game);
        assert!(screen.tx.is_empty());
        assert_ne!(screen.cur[top_px * screen.pw + panel.x0 + 1], UI_PANEL);

        // Halfway through, the top half is drawn and only fully uncovered
        // text rows have appeared.
        game.t += crate::game::TOWER_MENU_OPEN_SECONDS / 2.0;
        let screen = draw(&game);
        let half = top_px + height_px / 2;
        assert_eq!(screen.cur[(half - 1) * screen.pw + panel.x0 + 1], UI_PANEL);
        assert_ne!(screen.cur[half * screen.pw + panel.x0 + 1], UI_PANEL);
        assert!(screen.tx.contains_key(&(panel.y0, panel.x0 + 1)));
        assert!(!screen.tx.contains_key(&(last_item.y0, last_item.x0)));

        // When the wipe finishes the whole popup and its last row are drawn.
        game.t += crate::game::TOWER_MENU_OPEN_SECONDS / 2.0;
        let screen = draw(&game);
        assert_eq!(
            screen.cur[(panel.y1 * 2 - 2) * screen.pw + panel.x0 + 1],
            UI_PANEL
        );
        assert!(screen.tx.contains_key(&(last_item.y0, last_item.x0)));
    }

    #[test]
    fn tower_menu_mouse_upgrades_changes_target_and_sells() {
        let kind = crate::data::TowerKind::Archer;
        let (mut game, tile) = game_with_open_tower_menu(kind);
        let gold = game.gold;
        let upgrade_cost = kind.upgrade().cost;

        // Upgrade row.
        assert!(click_menu_item(&mut game, 0));
        assert_eq!(game.world.towers[&tile].level, 2);
        assert_eq!(game.gold, gold - upgrade_cost);
        assert!(game.tower_menu_open());

        // Target row -> target page; pick Strongest.
        assert!(click_menu_item(&mut game, 1));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Target);
        let strongest = TargetMode::ALL
            .iter()
            .position(|&mode| mode == TargetMode::Strongest)
            .unwrap();
        assert!(click_menu_item(&mut game, strongest));
        assert_eq!(game.world.towers[&tile].target_mode, TargetMode::Strongest);
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Actions);

        // Sell row -> confirmation; the refund is half of the invested total.
        assert!(click_menu_item(&mut game, 2));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::ConfirmSell);
        let refund = game.world.towers[&tile].sell_refund();
        assert_eq!(refund, (kind.data().cost + upgrade_cost) / 2);

        assert!(click_menu_item(&mut game, 0));
        assert!(!game.world.towers.contains_key(&tile));
        assert!(!game.tower_menu_open());
        assert_eq!(game.gold, gold - upgrade_cost + refund);
    }

    #[test]
    fn tower_menu_keyboard_navigates_and_confirms_sell() {
        let (mut game, tile) = game_with_open_tower_menu(crate::data::TowerKind::Archer);

        // Actions -> Target page, then choose Strongest with the keyboard.
        handle_event(&mut game, &Event::Key("s".into()));
        assert_eq!(game.tower_menu_selected(), 1);
        handle_event(&mut game, &Event::Key("d".into()));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Target);
        let strongest = TargetMode::ALL
            .iter()
            .position(|&mode| mode == TargetMode::Strongest)
            .unwrap();
        for _ in 0..strongest {
            handle_event(&mut game, &Event::Key("down".into()));
        }
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.world.towers[&tile].target_mode, TargetMode::Strongest);
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Actions);

        // Sell with the Y shortcut after opening the confirmation page.
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::ConfirmSell);
        handle_event(&mut game, &Event::Key("y".into()));
        assert!(!game.world.towers.contains_key(&tile));
        assert!(!game.tower_menu_open());
    }

    #[test]
    fn tower_menu_esc_closes_popup_instead_of_opening_game_menu() {
        let (mut game, _) = game_with_open_tower_menu(crate::data::TowerKind::Archer);

        // Esc on the Actions page closes only the popup.
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.tower_menu_open());
        assert!(!game.menu_open());

        // Esc on a subpage returns to Actions, then closes.
        game.open_tower_menu(game.cursor);
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Target);
        handle_event(&mut game, &Event::Key("esc".into()));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Actions);
        assert!(game.tower_menu_open());
        handle_event(&mut game, &Event::Key("esc".into()));
        assert!(!game.tower_menu_open());
    }

    #[test]
    fn hud_click_closes_the_tower_menu() {
        let (mut game, _) = game_with_open_tower_menu(crate::data::TowerKind::Archer);

        // A plain HUD row (not a button) still closes the popup first.
        assert!(click(&mut game, 1, 0));
        assert!(!game.tower_menu_open());
    }

    #[test]
    fn tower_menu_arrow_buttons_back_and_confirm() {
        let kind = crate::data::TowerKind::Archer;
        let (mut game, tile) = game_with_open_tower_menu(kind);
        let gold = game.gold;

        // The right arrow behaves like Enter: it activates the highlighted row.
        let confirm = game.tower_menu_confirm_rect();
        assert!(click_rect(&mut game, confirm));
        assert_eq!(game.world.towers[&tile].level, 2);
        assert_eq!(game.gold, gold - kind.upgrade().cost);
        assert!(game.tower_menu_open());

        // Open the Target page, then the left arrow backs out to Actions.
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Target);
        let back = game.tower_menu_back_rect();
        assert!(click_rect(&mut game, back));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Actions);
        assert!(game.tower_menu_open());

        // On Actions, the left arrow closes the popup without touching the
        // inspected tower.
        let back = game.tower_menu_back_rect();
        assert!(click_rect(&mut game, back));
        assert!(!game.tower_menu_open());
        assert_eq!(game.observed_tower, Some(tile));
        assert!(game.world.towers.contains_key(&tile));
    }

    #[test]
    fn tower_menu_does_not_pause_the_simulation() {
        let (mut game, tile) = game_with_open_tower_menu(crate::data::TowerKind::Archer);
        let t = game.t;

        game.update(0.5);

        assert!(game.t > t);
        assert!(game.tower_menu_open());
        assert!(game.world.towers.contains_key(&tile));
    }

    #[test]
    fn tower_menu_tab_closes_popup_and_switches_view() {
        let (mut game, _) = game_with_open_tower_menu(crate::data::TowerKind::Archer);
        handle_event(&mut game, &Event::Key("tab".into()));
        assert!(!game.tower_menu_open());
        assert_eq!(game.scene, Scene::Bestiary);
    }

    #[test]
    fn barracks_menu_has_no_target_priority_page() {
        let (mut game, tile) = game_with_open_tower_menu(crate::data::TowerKind::Barracks);
        assert_eq!(game.tower_menu_item_count(), 2);
        let labels = game.tower_menu_labels();
        assert_eq!(labels.len(), 2);
        assert!(
            labels.iter().all(|label| !label.starts_with("Target")),
            "barracks must not offer target priority: {labels:?}"
        );

        // The second row is Sell, not Target.
        handle_event(&mut game, &Event::Key("down".into()));
        handle_event(&mut game, &Event::Key("enter".into()));
        assert_eq!(game.tower_menu_page(), TowerMenuPage::ConfirmSell);
        assert!(game.world.towers.contains_key(&tile));
    }

    #[test]
    fn tower_menu_fits_a_small_viewport() {
        let mut game = Game::new(40, 10);
        game.auto = false;
        game.gold = 1_000;
        let tile = (1, 1);
        game.world.towers.insert(
            tile,
            crate::game::Tower::new(crate::data::TowerKind::Archer, tile),
        );
        game.open_tower_menu(tile);

        // Target is the tallest page (five rows plus a title).
        game.tower_menu_set_selected(1);
        game.activate_tower_menu_item(1);
        assert_eq!(game.tower_menu_page(), TowerMenuPage::Target);

        let panel = game.tower_menu_panel_rect();
        assert!(panel.x0 >= 1 && panel.x1 <= game.viewport_cols);
        assert!(panel.y0 >= 2 && panel.y1 <= game.viewport_rows - 2);
        for rect in [game.tower_menu_back_rect(), game.tower_menu_confirm_rect()] {
            assert!(rect.x0 >= panel.x0 && rect.x1 <= panel.x1);
            assert!(rect.y0 >= panel.y0 && rect.y1 <= panel.y1);
            assert!(rect.x1 > rect.x0);
        }
        for index in 0..game.tower_menu_item_count() {
            let rect = game.tower_menu_item_rect(index);
            assert!(rect.y0 >= panel.y0 && rect.y1 <= panel.y1);
            assert!(rect.x0 >= panel.x0 && rect.x1 <= panel.x1);
        }
    }

    #[test]
    fn clicking_outside_the_tower_menu_closes_it_and_reaches_the_field() {
        let (mut game, tile) = game_with_open_tower_menu(crate::data::TowerKind::Archer);
        let panel = game.tower_menu_panel_rect();
        // Find a battlefield cell well clear of the popup, the HUD rows, and
        // the inspected tower itself.
        let tile_for = |col: usize, row: usize| {
            let sx = col as i32 * 2;
            let sy = row as i32 * 4;
            (
                (sx - game.ox) / crate::data::TILE,
                (sy - game.oy) / crate::data::TILE,
            )
        };
        let outside = (2..game.viewport_rows.saturating_sub(2))
            .flat_map(|row| (1..game.viewport_cols.saturating_sub(1)).map(move |col| (col, row)))
            .find(|&(col, row)| !panel.contains(col, row) && tile_for(col, row) != tile)
            .expect("a battlefield cell outside the popup");
        let (col, row) = outside;

        assert!(click(&mut game, col, row));
        assert!(!game.tower_menu_open());
        // The click also reached the battlefield and cleared the inspection.
        assert_eq!(game.observed_tower, None);
        assert!(game.world.towers.contains_key(&tile));
    }

    #[test]
    fn clicking_a_hub_sheep_scatters_wool_without_opening_menus() {
        let mut game = Game::new(180, 60);
        game.open_kingdom();
        let (col, row) = {
            let mut probe = Game::new(180, 60);
            probe.open_kingdom();
            (0..60)
                .flat_map(|r| (0..180).map(move |c| (c, r)))
                .find(|&(c, r)| probe.click_hub_sheep_at(c, r))
                .expect("a sheep should be clickable in the hub")
        };

        assert!(click(&mut game, col, row));
        assert!(!game.hub_upgrade_menu_open());
        assert!(!game.war_table_open());
        assert!(!game.click_hub_sheep_at(0, 0));
    }
}
