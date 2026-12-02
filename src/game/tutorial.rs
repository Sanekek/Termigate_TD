//! A frozen playthrough of The Green Road, drawn by the gameplay renderer.

use super::menu::MenuPage;
use super::{CellRect, Game, FIRST_CLEAR_REWARD};
use crate::data::{TILE, UI_BG, UI_DIM, UI_FG, UI_GOLD, UI_PANEL};
use crate::gfx::Screen;
use crate::levels::LEVELS;
use crate::sprites::SpriteMap;

struct Shot {
    title: &'static str,
    instruction: &'static str,
    short: &'static str,
}

const SHOTS: [Shot; 10] = [
    Shot {
        title: "The courtyard gate",
        instruction: "Click the gate or press M to open the War Map.",
        short: "Click the gate or press M.",
    },
    Shot {
        title: "The War Map",
        instruction: "Choose The Green Road, then click Defend or press Enter.",
        short: "Choose The Green Road, then Defend.",
    },
    Shot {
        title: "Defend the gate",
        instruction: "Keep one gate life through the final wave. Enemies reach the gate by road.",
        short: "Keep at least one gate life to win.",
    },
    Shot {
        title: "Aim your first tower",
        instruction: "Select Archer if unlit (1). Click the marked grass or use arrows and Enter.",
        short: "Archer lit: click grass or aim + Enter.",
    },
    Shot {
        title: "Ready your defenses",
        instruction: "Your archer guards the bend. Click the wave bar or press E to start.",
        short: "Click the wave bar or press E to start.",
    },
    Shot {
        title: "Watch the road",
        instruction: "Your archer fires automatically. Right-click or press 1 again to inspect.",
        short: "Archer fires. Right-click to inspect.",
    },
    Shot {
        title: "Upgrade the archer",
        instruction: "Click the tower or press Enter on it. Choose Upgrade in this menu.",
        short: "Click the tower, then choose Upgrade.",
    },
    Shot {
        title: "The upgraded tower",
        instruction: "The archer is now level 2. The upgrade cost came from your battle gold.",
        short: "Level 2 costs 55 battle gold.",
    },
    Shot {
        title: "Return to the courtyard",
        instruction: "First victory earns 30 peasants. Click the Archery Range or use 1 and Enter.",
        short: "Open the Archery Range after victory.",
    },
    Shot {
        title: "A permanent upgrade",
        instruction: "Select Fletching Yard and press Enter to buy permanent archer damage.",
        short: "Press Enter to unlock Fletching Yard.",
    },
];

#[derive(Default)]
pub(crate) struct Tutorial {
    page: usize,
    hidden: bool,
    nav_row: usize,
    playthrough: Option<Box<Playthrough>>,
}

// Keep visited frames for instant Back/Next. Only the private game advances.
struct Playthrough {
    demo: Game,
    frames: Vec<(Screen, Vec<CellRect>)>,
}

impl Playthrough {
    fn frame(&mut self, page: usize, sprites: &mut SpriteMap) -> &(Screen, Vec<CellRect>) {
        let (cols, rows) = (self.demo.viewport_cols, self.demo.viewport_rows);
        while self.frames.len() <= page {
            stage(&mut self.demo, self.frames.len());
            let mut output = Screen::new(cols, rows);
            let mut terrain = Screen::new_scaled(cols, rows, 2);
            self.demo.draw(&mut output, &mut terrain, sprites);
            let page = self.frames.len();
            let regions = shot_regions(&self.demo, page);
            // Gameplay HUD text is a separate layer over the original world pixels.
            match page {
                1 | 6 | 9 => output.tx.retain(|&(y, x), _| regions[0].contains(x, y)),
                3 | 4 => output.tx.retain(|&(y, x), _| regions[1].contains(x, y)),
                _ => {
                    output.tx.clear();
                    match page {
                        0 => self.demo.draw_hub_gate_label(&mut output),
                        7 => self.demo.draw_float_labels(&mut output),
                        8 => self
                            .demo
                            .draw_hub_nameplates(&mut output, self.demo.campaign.selected),
                        _ => {}
                    }
                }
            }
            self.frames.push((output, regions));
        }
        &self.frames[page]
    }
}

// Store the framing alongside the still, while the camera and menus match it.
fn shot_regions(game: &Game, page: usize) -> Vec<CellRect> {
    let (cols, rows) = (game.viewport_cols, game.viewport_rows);
    let subject = |(x, y): (i32, i32), width: usize, height: usize| {
        let width = width.min(cols);
        let height = height.min(rows - 4);
        let cx = (game.ox + x * TILE + TILE / 2) / 2;
        let cy = (game.oy + y * TILE + TILE / 2) / 4;
        let x0 = (cx - width as i32 / 2).clamp(0, (cols - width) as i32) as usize;
        let y0 = (cy - height as i32 / 2).clamp(2, (rows - 2 - height) as i32) as usize;
        CellRect {
            x0,
            y0,
            x1: x0 + width,
            y1: y0 + height,
        }
    };
    let tower = (9, 5);
    match page {
        0 | 2 => vec![subject(game.world.castle, 40, 13)],
        1 => vec![game.war_panel_rect(cols, rows)],
        3 => vec![subject(tower, 32, 10), game.tower_card_rects()[0]],
        4 => vec![subject(tower, 36, 10), game.wave_button_rect()],
        5 => vec![subject(tower, 46, 14)],
        6 => vec![game.tower_menu_panel_rect()],
        7 => vec![subject(tower, 30, 10)],
        8 => {
            let (_, (x, y)) = game
                .world
                .kingdom_buildings
                .iter()
                .find(|(plot, _)| Some(*plot) == game.campaign.selected)
                .unwrap();
            vec![subject((x + 2, y + 1), 44, 14)]
        }
        9 => vec![game.hub_upgrade_panel_rect().unwrap()],
        _ => unreachable!(),
    }
}

fn blit_crop(dst: &mut Screen, src: &Screen, rect: CellRect, row: usize) {
    let width = rect.x1 - rect.x0;
    let col = (dst.cols - width) / 2;
    for y in 0..(rect.y1 - rect.y0) * 2 {
        let from = (rect.y0 * 2 + y) * src.cols + rect.x0;
        let to = (row * 2 + y) * dst.cols + col;
        dst.cur[to..to + width].copy_from_slice(&src.cur[from..from + width]);
    }
    for (&(y, x), cell) in &src.tx {
        if rect.contains(x, y) {
            dst.tx
                .insert((row + y - rect.y0, col + x - rect.x0), cell.clone());
        }
    }
}

fn center_on(game: &mut Game, tile: (i32, i32), col: usize, y_offset: i32) {
    game.camera = (
        tile.0 * TILE + TILE / 2 - col as i32 * 2,
        tile.1 * TILE + y_offset - (game.viewport_rows as i32 * 2 - 6),
    );
    game.layout_camera(game.viewport_cols, game.viewport_rows);
}

fn stage(game: &mut Game, page: usize) {
    let tower = (9, 5);
    let cols = game.viewport_cols;
    match page {
        0 => {
            game.open_kingdom();
            center_on(game, game.world.castle, cols / 2, 0);
            game.focus_hub_gate();
        }
        1 => game.activate_hub_focus(),
        2 => {
            game.war_table_activate();
            center_on(game, game.world.castle, cols / 2, 0);
            game.enter_observation();
            game.cursor = game.world.castle;
        }
        3 => {
            // Leave room for the real tower menu on the same camera later.
            let col = if cols < 65 { cols - 5 } else { cols / 3 };
            let y_offset = if compact(game.viewport_rows) { -4 } else { 0 };
            center_on(game, tower, col, y_offset);
            game.select_tower(0);
            game.cursor = tower;
            game.update(1.0 / 30.0);
        }
        4 => {
            game.try_build(tower);
            for _ in 0..18 {
                game.update(1.0 / 30.0);
            }
        }
        5 => {
            game.start_next_wave();
            for _ in 0..300 {
                game.update(1.0 / 30.0);
                if !game.projs.is_empty()
                    && game.enemies.iter().any(|enemy| {
                        enemy.alive && (enemy.x - (tower.0 * TILE) as f32).abs() < 25.0
                    })
                {
                    break;
                }
            }
        }
        6 => {
            game.enter_observation();
            game.observe_tower(tower);
        }
        7 => {
            game.tower_menu_confirm();
            game.close_tower_menu();
            for _ in 0..18 {
                game.update(1.0 / 30.0);
            }
        }
        8 => {
            game.campaign.clear_level(0, LEVELS.len());
            game.campaign.currency = FIRST_CLEAR_REWARD;
            game.open_kingdom();
            game.toast.1 = 0.0;
            game.focus_hub_building(0);
            if let Some(&(_, (x, y))) = game
                .world
                .kingdom_buildings
                .iter()
                .find(|(plot, _)| Some(*plot) == game.campaign.selected)
            {
                // Frame the range and its sign even when the plot is taller than the view.
                let focus_y = if game.viewport_rows < 13 {
                    y + 2
                } else {
                    y + 1
                };
                center_on(game, (x + 2, focus_y), cols / 2, TILE / 2);
            }
        }
        9 => {
            game.activate_hub_focus();
        }
        _ => unreachable!(),
    }
}

impl Game {
    pub fn first_run_tutorial(&mut self) {
        if !self.tutorial_seen {
            self.open_tutorial();
        }
    }

    pub(super) fn open_tutorial(&mut self) {
        self.drag = None;
        self.tutorial = Some(Tutorial::default());
    }

    pub fn tutorial_active(&self) -> bool {
        self.tutorial.is_some() && self.menu_page() != MenuPage::ConfirmQuit
    }

    pub fn tutorial_key(&mut self, key: &str) {
        let Some(guide) = &mut self.tutorial else {
            return;
        };
        match key {
            "tab" if compact(self.viewport_rows) => guide.hidden = !guide.hidden,
            "left" | "up" => guide.page = guide.page.saturating_sub(1),
            "right" | "down" | "enter" | "space" if guide.page + 1 < SHOTS.len() => guide.page += 1,
            "esc" | "enter" | "space" => {
                self.tutorial = None;
                if !self.tutorial_seen {
                    self.tutorial_seen = true;
                    self.save_progress();
                }
            }
            _ => {}
        }
    }

    pub fn tutorial_click(&mut self, col: usize, row: usize) {
        let Some(guide) = &self.tutorial else { return };
        if self.too_small {
            return;
        }
        let small = compact(self.viewport_rows);
        if small && guide.hidden {
            self.tutorial_key("tab");
        } else if row == guide.nav_row {
            for control in controls(self.viewport_cols, guide.page, small) {
                if (control.start..control.end()).contains(&col) {
                    self.tutorial_key(control.key);
                    break;
                }
            }
        }
    }

    pub(super) fn draw_tutorial(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        let guide = self.tutorial.as_mut().unwrap();
        let small = compact(fb.rows);
        // Each terminal column holds one framebuffer pixel and each row holds two.
        const EXTRA_PIXELS_PER_EDGE: usize = 16;
        let base_cols = fb.cols.clamp(40, 84);
        let base_rows = fb.rows.saturating_sub(5).clamp(10, 24);
        let base_width = Self::hub_upgrade_panel_width(base_cols).max(46.min(base_cols));
        let cols = (base_cols + 2 * EXTRA_PIXELS_PER_EDGE).min(fb.cols);
        let footer_rows = if small { 4 } else { 7 };
        let visible_rows = fb.rows - footer_rows;
        let rows = (base_rows + EXTRA_PIXELS_PER_EDGE).min(visible_rows.max(10));
        let width = (base_width + 2 * EXTRA_PIXELS_PER_EDGE).min(cols);
        if guide
            .playthrough
            .as_ref()
            .is_none_or(|run| (run.demo.viewport_cols, run.demo.viewport_rows) != (cols, rows))
        {
            guide.playthrough = Some(Box::new(Playthrough {
                demo: {
                    let mut demo = Game::new(cols, rows);
                    demo.fps = self.fps;
                    demo
                },
                frames: Vec::new(),
            }));
        }
        let (frame, regions) = guide
            .playthrough
            .as_mut()
            .unwrap()
            .frame(guide.page, sprites);
        fb.cur.fill(UI_BG);
        fb.tx.clear();
        let hidden = small && guide.hidden;
        let footer = if hidden { 0 } else { footer_rows };
        // Reserve the same image area on every slide so Next stays under the pointer.
        let space = (fb.rows - footer).min(rows);
        let top = (fb.rows - space - footer) / 2;
        let focus = regions
            .iter()
            .copied()
            .reduce(|a, b| CellRect {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            })
            .unwrap();
        let x0 = (focus.x0 + focus.x1).saturating_sub(width) / 2;
        let x0 = x0.min(cols - width);
        let y0 = if focus.y1 - focus.y0 > space {
            // Keep the action rows when a compact terminal clips a menu.
            focus.y1 - space
        } else {
            ((focus.y0 + focus.y1).saturating_sub(space) / 2).min(rows - space)
        };
        let mut crop = CellRect {
            x0,
            y0,
            x1: x0 + width,
            y1: y0 + space,
        };
        if matches!(guide.page, 1 | 9) {
            // The modal backdrop includes dark strips where the world HUD normally sits.
            // Composite only the actual panel into the shared tutorial image area.
            crop.x0 = crop.x0.max(focus.x0);
            crop.x1 = crop.x1.min(focus.x1);
            crop.y0 = crop.y0.max(focus.y0);
            crop.y1 = crop.y1.min(focus.y1);
        }
        let image_row = top + (space - (crop.y1 - crop.y0)) / 2;
        blit_crop(fb, frame, crop, image_row);
        if hidden {
            return;
        }
        let mut row = top + space;
        let shot = &SHOTS[guide.page];
        let progress = format!("{}/{}", guide.page + 1, SHOTS.len());
        if !small {
            row += 1;
            let title = format!("{}   {}", progress, shot.title);
            fb.text(row, (fb.cols - title.len()) / 2, &title, UI_GOLD, UI_BG);
            row += 2;
        }
        let caption = if shot.instruction.len() + 2 <= fb.cols {
            shot.instruction
        } else {
            shot.short
        };
        fb.text(
            row,
            (fb.cols - caption.chars().count()) / 2,
            caption,
            UI_FG,
            UI_BG,
        );
        let nav = row + 3;
        guide.nav_row = nav;
        if small {
            fb.text(nav, 0, &progress, UI_DIM, UI_BG);
        }
        for control in controls(fb.cols, guide.page, small) {
            let (cap_bg, label_fg) = if control.key == "left" && guide.page == 0 {
                (UI_PANEL, UI_DIM)
            } else {
                (UI_GOLD, UI_FG)
            };
            fb.text(nav, control.start, &control.cap, UI_BG, cap_bg);
            fb.text(nav, control.label_col(), control.label, label_fg, UI_BG);
        }
    }
}

fn compact(rows: usize) -> bool {
    rows < 13
}

struct Control {
    start: usize,
    cap: String,
    label: &'static str,
    key: &'static str,
}

impl Control {
    fn label_col(&self) -> usize {
        self.start + self.cap.chars().count() + 1
    }

    fn end(&self) -> usize {
        self.label_col() + self.label.len()
    }
}

fn controls(cols: usize, page: usize, small: bool) -> Vec<Control> {
    let last = page + 1 == SHOTS.len();
    let next = if last { "Done" } else { "Next" };
    let next_cap = if last { "↵" } else { "→" };
    let mut labels = vec![
        ("←", "Back", "left"),
        (next_cap, next, "enter"),
        ("Esc", "Skip", "esc"),
    ];
    if small {
        labels.push(("Tab", "Hide", "tab"));
    }
    let gap = if small { 2 } else { 3 };
    let mut end = 0;
    let mut controls: Vec<_> = labels
        .into_iter()
        .map(|(cap, label, key)| {
            let cap = if small {
                cap.to_owned()
            } else {
                format!(" {cap} ")
            };
            let control = Control {
                start: end,
                cap,
                label,
                key,
            };
            end = control.end() + gap;
            control
        })
        .collect();
    let left = if small { 5 } else { 0 };
    let start = left + (cols - left - (end - gap)) / 2;
    for control in &mut controls {
        control.start += start;
    }
    controls
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{handle_event, Event};

    #[test]
    fn stills_match_live_gameplay_and_replay_leaves_battle_intact() {
        let mut sprites = crate::sprites::load_all();
        for (cols, rows) in [(40, 10), (80, 24), (132, 42)] {
            let mut game = Game::new(cols, rows);
            game.first_run_tutorial();
            game.tutorial_key("esc");
            game.first_run_tutorial();
            assert!(!game.tutorial_active());
            game.begin_run(0);
            game.paused = true;
            game.open_menu();
            game.activate_menu_item(4);
            let camera = game.camera;
            let mut fb = Screen::new(cols, rows);
            let mut previous_nav = None;
            for page in 0..SHOTS.len() {
                game.draw_tutorial(&mut fb, &mut sprites);
                let nav = game.tutorial.as_ref().unwrap().nav_row;
                assert_eq!(previous_nav.replace(nav).unwrap_or(nav), nav);
                assert!(fb.tx.keys().all(|&(row, _)| !(nav - 2..nav).contains(&row)));
                let small = compact(rows);
                if !small {
                    assert!(fb.tx.keys().all(|&(row, _)| row != nav - 4));
                }
                if small {
                    game.tutorial_key("tab");
                    game.draw_tutorial(&mut fb, &mut sprites);
                }
                let run = game
                    .tutorial
                    .as_mut()
                    .unwrap()
                    .playthrough
                    .as_mut()
                    .unwrap();
                let demo = &mut run.demo;
                match page {
                    1 => assert!(demo.war_table_open()),
                    2 => assert!(demo.is_preparing()),
                    3 => assert!(demo.buildable(demo.cursor, crate::data::TowerKind::Archer)),
                    4 => assert_eq!(demo.gold, 130),
                    5 => assert!(!demo.projs.is_empty() && !demo.enemies.is_empty()),
                    6 => assert_eq!(demo.tower_menu_labels()[0], "Upgrade  55g"),
                    7 => assert_eq!((demo.world.towers[&(9, 5)].level, demo.gold), (2, 75)),
                    8 => assert_eq!(demo.campaign.currency, FIRST_CLEAR_REWARD),
                    9 => assert!(demo.hub_upgrade_menu_open()),
                    _ => {}
                }
                let (image, regions) = &run.frames[page];
                let mut reference = Screen::new(image.cols, image.rows);
                let mut scene = Screen::new_scaled(image.cols, image.rows, 2);
                demo.draw(&mut reference, &mut scene, &mut sprites);
                if matches!(page, 1 | 3 | 4 | 6 | 9) {
                    let control = regions.last().unwrap();
                    reference.tx.retain(|&(y, x), _| control.contains(x, y));
                    assert!(!image.tx.is_empty() && image.tx == reference.tx);
                } else {
                    assert!(image
                        .tx
                        .keys()
                        .all(|&(row, _)| row > 1 && row < image.rows - 1));
                }
                assert_eq!(image.cur, reference.cur);
                assert!(regions
                    .iter()
                    .all(|r| r.x1 <= image.cols && r.y1 <= image.rows));
                if small {
                    game.tutorial_click(4, 4);
                    assert!(!game.tutorial.as_ref().unwrap().hidden);
                }
                if page == 6 {
                    game.tutorial_key("left");
                    game.tutorial_key("right");
                    assert_eq!(game.tutorial.as_ref().unwrap().page, page);
                }
                game.update(0.1);
                let start = controls(cols, page, small)[1].label_col();
                let nav = game.tutorial.as_ref().unwrap().nav_row;
                handle_event(
                    &mut game,
                    &Event::Mouse {
                        btn: 0,
                        col: start as u32 + 1,
                        row: nav as u32 + 1,
                        press: true,
                    },
                );
            }
            assert!(!game.tutorial_active());
            assert!(game.menu_open() && game.paused && !game.wave_active);
            assert!(game.world.towers.is_empty());
            assert_eq!(
                (game.gold, game.campaign.currency, game.camera),
                (200, 0, camera)
            );
        }
    }

    #[test]
    fn last_slide_stays_open_until_confirmed() {
        let mut game = Game::new(80, 24);
        for confirm in ["enter", "space"] {
            game.open_tutorial();
            for _ in 1..SHOTS.len() {
                game.tutorial_key("right");
            }
            for key in ["right", "down"] {
                game.tutorial_key(key);
                assert_eq!(game.tutorial.as_ref().unwrap().page, SHOTS.len() - 1);
            }
            game.tutorial_key(confirm);
            assert!(!game.tutorial_active());
        }
    }

    #[test]
    fn resizing_an_open_tower_menu_keeps_its_shot() {
        let mut sprites = crate::sprites::load_all();
        let mut game = Game::new(80, 24);
        game.first_run_tutorial();
        for _ in 0..6 {
            game.tutorial_key("right");
        }
        for (cols, rows) in [(80, 24), (40, 10)] {
            game.layout(cols, rows);
            let mut screen = Screen::new(cols, rows);
            game.draw_tutorial(&mut screen, &mut sprites);
            let guide = game.tutorial.as_ref().unwrap();
            assert_eq!(guide.page, 6);
            assert!(guide.playthrough.as_ref().unwrap().demo.tower_menu_open());
            assert!(screen.tx.values().any(|cell| cell.ch == '▶'));
        }
        game.tutorial_key("esc");
        assert!(game.tutorial_seen && !game.menu_open());
        game.restart_level();
        assert!(game.tutorial_seen);
        game.reset_progress();
        assert!(!game.tutorial_seen);
    }
}
