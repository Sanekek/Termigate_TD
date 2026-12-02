//! A frozen playthrough of The Green Road, drawn by the gameplay renderer.

use super::menu::MenuPage;
use super::{Game, FIRST_CLEAR_REWARD};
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
    playthrough: Option<Box<Playthrough>>,
}

// Keep visited frames for instant Back/Next. Only the private game advances.
struct Playthrough {
    demo: Game,
    frames: Vec<Screen>,
}

impl Playthrough {
    fn frame(&mut self, page: usize, sprites: &mut SpriteMap) -> &Screen {
        let (cols, rows) = (self.demo.viewport_cols, self.demo.viewport_rows);
        while self.frames.len() <= page {
            stage(&mut self.demo, self.frames.len());
            let mut output = Screen::new(cols, rows);
            let mut terrain = Screen::new_scaled(cols, rows, 2);
            self.demo.draw(&mut output, &mut terrain, sprites);
            self.frames.push(output);
        }
        &self.frames[page]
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
            "esc" | "right" | "down" | "enter" | "space" => {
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
        } else if row + 1 == self.viewport_rows {
            for (start, end, _, key) in controls(self.viewport_cols, guide.page, small) {
                if (start..end).contains(&col) {
                    self.tutorial_key(key);
                    break;
                }
            }
        }
    }

    pub(super) fn draw_tutorial(&mut self, fb: &mut Screen, sprites: &mut SpriteMap) {
        let guide = self.tutorial.as_mut().unwrap();
        let small = compact(fb.rows);
        let rows = if small { fb.rows } else { fb.rows - 3 };
        if guide
            .playthrough
            .as_ref()
            .is_none_or(|run| (run.demo.viewport_cols, run.demo.viewport_rows) != (fb.cols, rows))
        {
            guide.playthrough = Some(Box::new(Playthrough {
                demo: {
                    let mut demo = Game::new(fb.cols, rows);
                    demo.fps = self.fps;
                    demo
                },
                frames: Vec::new(),
            }));
        }
        let frame = guide
            .playthrough
            .as_mut()
            .unwrap()
            .frame(guide.page, sprites);
        fb.cur[..frame.cur.len()].copy_from_slice(&frame.cur);
        fb.cur[frame.cur.len()..].fill(UI_PANEL);
        fb.tx.clone_from(&frame.tx);
        if small && guide.hidden {
            return;
        }

        let shot = &SHOTS[guide.page];
        let progress = format!("{}/{}", guide.page + 1, SHOTS.len());
        let caption = if shot.instruction.len() + 2 <= fb.cols {
            shot.instruction
        } else {
            shot.short
        };
        let caption_row = if small && matches!(guide.page, 1 | 3 | 9) {
            0
        } else {
            fb.rows - 2
        };
        if small {
            fb.text(caption_row, 0, &" ".repeat(fb.cols), UI_FG, UI_PANEL);
        } else {
            fb.text(
                rows,
                1,
                &format!("Tutorial   {}   {}", progress, shot.title),
                UI_GOLD,
                UI_PANEL,
            );
        }
        fb.text(caption_row, 1, caption, UI_FG, UI_PANEL);
        let nav = fb.rows - 1;
        fb.text(nav, 0, &" ".repeat(fb.cols), UI_FG, UI_PANEL);
        if small {
            fb.text(nav, 0, &progress, UI_DIM, UI_PANEL);
        }
        for (start, end, label, key) in controls(fb.cols, guide.page, small) {
            let x = start + (end - start - label.chars().count()) / 2;
            let (fg, bg) = match key {
                "enter" => (UI_BG, UI_GOLD),
                "left" if guide.page == 0 => (UI_DIM, UI_PANEL),
                _ => (UI_FG, UI_PANEL),
            };
            fb.text(nav, x, label, fg, bg);
        }
    }
}

fn compact(rows: usize) -> bool {
    rows < 13
}

// The full segment around each label is clickable.
fn controls(
    cols: usize,
    page: usize,
    small: bool,
) -> Vec<(usize, usize, &'static str, &'static str)> {
    let next = if page + 1 == SHOTS.len() {
        "Done ↵"
    } else {
        "Next →"
    };
    let mut labels = vec![("← Back", "left"), (next, "enter"), ("Esc Skip", "esc")];
    if small {
        labels.push(("Tab Hide", "tab"));
    }
    let left = if small { 5 } else { 0 };
    let width = cols - left;
    labels
        .iter()
        .enumerate()
        .map(|(i, &(label, key))| {
            (
                left + width * i / labels.len(),
                left + width * (i + 1) / labels.len(),
                label,
                key,
            )
        })
        .collect()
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
            for page in 0..SHOTS.len() {
                game.draw_tutorial(&mut fb, &mut sprites);
                let small = compact(rows);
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
                let height = demo.viewport_rows;
                let mut reference = Screen::new(cols, height);
                let mut scene = Screen::new_scaled(cols, height, 2);
                demo.draw(&mut reference, &mut scene, &mut sprites);
                assert_eq!(&fb.cur[..reference.cur.len()], &reference.cur);
                let mut text = fb.tx.clone();
                text.retain(|(row, _), _| *row < height);
                assert!(text == reference.tx, "text differs on shot {}", page + 1);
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
                let (start, _, _, _) = controls(cols, page, small)[1];
                handle_event(
                    &mut game,
                    &Event::Mouse {
                        btn: 0,
                        col: start as u32 + 1,
                        row: rows as u32,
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
