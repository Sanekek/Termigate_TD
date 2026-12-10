use super::{
    blit_sprite_pixels, blit_sprite_pixels_blended, blood_palette, enemy_damage_tint,
    enemy_health_tint, gore_pixel_visible, in_tower_range, placement_color, shade_enemy_shadow,
    tower_ghost_tint, CellRect, Game, HubTarget, LevelState, OrganKind, Scene, TargetMode,
    BARRACKS_BASE_GARRISON, BARRACKS_RECHARGE, BEAR_SLEEP_DAMAGE_MULT, BEAR_SLEEP_DURATION,
    BEAR_SLEEP_INTERVAL, BLOOD_NECROTIC_COLS, DEFENDER_ATTACK_CD, DEFENDER_DAMAGE, DEFENDER_HP,
    DEFENDER_REGEN_DELAY, DEFENDER_REGEN_RATE, ERYMANTHIAN_BOAR_ENRAGE_HP_FRACTION,
    ERYMANTHIAN_BOAR_ENRAGE_SPEED_MULT, GHOST_OPACITY, PURCHASE_FLASH_DURATION,
};
use crate::campaign::{upgrade_tree, CampaignBuilding, UpgradeTreeKind};
use crate::data::{
    EnemyKind, TowerKind, GROUND_VERTICAL_RATIO, MAX_TOWER_LEVEL, ORDER, TILE, TORDER, UI_BG,
    UI_CYAN, UI_DIM, UI_FG, UI_GATE, UI_GOLD, UI_GREEN, UI_LOCKED, UI_RED, UI_SELECT, UI_SPAWN,
};
use crate::gfx::{mix_colors, shade_color, Clip, Screen};
use crate::sprites::{load_all, Px};

use super::ui::LINE_WIPE_SECONDS;

fn game_with_origin_camera(cols: usize, rows: usize) -> Game {
    let mut game = Game::new(cols, rows);
    game.camera = (0, 0);
    game.layout(cols, rows);
    game
}

/// Build a barracks on the first free tile so tests that need a defender
/// do not depend on demo towers.
fn game_with_barracks(cols: usize, rows: usize) -> Game {
    let mut game = Game::new(cols, rows);
    game.auto = false;
    game.gold = 10_000;
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| {
            !game.world.blocked.contains(tile)
                && !game.world.towers.contains_key(tile)
                && game.world.closest_path_tile(*tile).is_some()
        })
        .expect("a buildable barracks tile");
    game.try_build(tile);
    assert!(!game.defenders.is_empty());
    game
}

/// Find two buildable tiles that deploy defenders to the same path tile.
fn shared_spawn_tiles(game: &Game) -> Option<((i32, i32), (i32, i32), (i32, i32))> {
    use std::collections::HashMap;
    let mut by_spawn: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for tile in (0..game.world.tw).flat_map(|x| (0..game.world.th).map(move |y| (x, y))) {
        if game.world.blocked.contains(&tile) || game.world.towers.contains_key(&tile) {
            continue;
        }
        if let Some(spawn) = game.world.closest_path_tile(tile) {
            by_spawn.entry(spawn).or_default().push(tile);
        }
    }
    by_spawn
        .into_iter()
        .find_map(|(spawn, tiles)| (tiles.len() >= 2).then(|| (spawn, tiles[0], tiles[1])))
}

#[test]
fn the_level_starts_with_no_demo_towers_and_two_hundred_gold() {
    let game = Game::new(128, 43);

    assert!(game.world.towers.is_empty());
    assert!(game.defenders.is_empty());
    assert_eq!(game.gold, 200);
    assert_eq!(game.wave, 1);
    assert_eq!(game.level_state, LevelState::Playing);
    assert!(!game.wave_active);
}

#[test]
fn spawn_points_are_recorded_for_battlefields_but_not_the_hub() {
    let game = Game::new(128, 43);
    assert_eq!(game.world.spawn_points.len(), 1);
    assert_eq!(game.world.spawn_points[0].0, 1);

    let route_spawns: std::collections::HashSet<_> = game
        .world
        .routes
        .iter()
        .map(|route| (route.spawn_id, route.spawn))
        .collect();
    for point in &game.world.spawn_points {
        assert!(route_spawns.contains(point));
    }

    let hub = crate::world::World::kingdom();
    assert!(hub.spawn_points.is_empty());
}

#[test]
fn spawn_tiles_stay_road_but_gain_char_bones_and_blood() {
    use crate::data::TILE;
    use crate::world::{SpawnRemains, SPAWN_BLOOD_COLS, SPAWN_BONE_COLS};
    let mut game = Game::new(128, 43);
    game.world =
        crate::world::World::from_source(super::endless::MAPS[3].1, "Quarry Roads").unwrap();
    game.terrain.clear();
    game.layout(128, 43);
    let mut silhouettes = std::collections::HashSet::new();
    for route in game
        .world
        .routes
        .iter()
        .filter(|route| route.path_index == 1)
    {
        let center = (
            route.spawn.0 * TILE + TILE / 2,
            route.spawn.1 * TILE + TILE / 2,
        );
        let remains = SpawnRemains::new(center, &route.segs[0]);
        let mut bones = Vec::new();
        let mut blood = 0;
        let mut road = 0;
        let mut soot = 0;
        for dy in -20i32..=20 {
            for dx in -20i32..=20 {
                let (x, y) = (center.0 + dx, center.1 + dy);
                let ground = crate::world::path_px(x, y);
                let pixel = remains.pixel(x, y, ground);
                let color = game.terrain[(y * game.world.pw + x) as usize];
                if dx.abs().max(dy.abs()) > 16 {
                    assert!(pixel.is_none());
                }
                if SPAWN_BONE_COLS.contains(&color) {
                    bones.push((dx, dy));
                } else if SPAWN_BLOOD_COLS.contains(&color) {
                    blood += 1;
                } else if dx.abs().max(dy.abs()) <= 6 {
                    if color == ground {
                        road += 1;
                    } else if pixel == Some(color) {
                        soot += 1;
                    }
                }
            }
        }
        assert!(bones.iter().any(|&(x, y)| x.abs().max(y.abs()) > TILE / 2));
        assert!(
            blood > 0,
            "dried blood should be visible around the remains"
        );
        assert!(
            road > 20,
            "ordinary road should show through near the center"
        );
        assert!(
            soot > 0,
            "some road pixels should carry blended scorch marks"
        );
        silhouettes.insert(bones);
    }
    assert_eq!(silhouettes.len(), 3);
    let first = std::mem::take(&mut game.terrain);
    game.layout(128, 43);
    assert_eq!(game.terrain, first);
}

#[test]
fn idle_spawn_blood_pulses_in_daylight_and_at_night() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let mut frame = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();
    let samples: Vec<_> = game
        .spawn_blood
        .iter()
        .filter_map(|&(wx, wy, _)| {
            let (x, y) = (wx + game.ox, wy + game.oy);
            (game.clip.contains(x, y) && x % 2 == 0 && y % 2 == 0)
                .then(|| y as usize / 2 * frame.pw + x as usize / 2)
        })
        .collect();
    for night in [false, true] {
        game.night = night;
        game.t = 0.0;
        game.draw_battle(&mut frame, &mut sprites);
        let initial = frame.cur.clone();
        let mut changed = false;
        for time in [1.0, 2.0, 3.0] {
            game.t = time;
            game.draw_battle(&mut frame, &mut sprites);
            changed |= samples.iter().any(|&i| initial[i] != frame.cur[i]);
        }
        assert!(changed, "wet blood should pulse even at an idle entrance");
    }
}

#[test]
fn scenery_draws_over_spawn_dressing() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let &(_, (sx, sy)) = game.world.spawn_points.first().unwrap();
    let tile = (
        sx * crate::data::TILE,
        sy * crate::data::TILE,
        (sx + 1) * crate::data::TILE,
        (sy + 1) * crate::data::TILE,
    );

    // Stand a pine on the spawn tile. Its trunk and canopy must be painted
    // after the charred ground, so the scenery wins wherever the two overlap.
    game.world.decor.push(crate::world::Decor {
        name: "pine",
        xcenter: tile.0 + crate::data::TILE / 2,
        ybase: tile.1 + 13,
    });

    let mut sprites = load_all();
    let mut scene = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut scene, &mut sprites);

    let pine = sprites.get_mut("pine").unwrap();
    let (spw, sph) = (pine.w, pine.h);
    let pixels = pine.get(0, false, game.night, false).to_vec();
    let world_x0 = tile.0 + crate::data::TILE / 2 - spw;
    let world_y0 = tile.1 + 13 - sph * 2 + 1;
    let world_w = game.world.pw as usize;
    let (mut covered, mut dressing_under) = (0, 0);
    for p in pixels {
        let wx = world_x0 + p.x as i32 * 2;
        let wy = world_y0 + p.y as i32 * 2;
        if wx < tile.0 || wx >= tile.2 || wy < tile.1 || wy >= tile.3 {
            continue;
        }
        let terrain = game.terrain[wy as usize * world_w + wx as usize];
        if crate::world::SPAWN_BONE_COLS.contains(&terrain)
            || crate::world::SPAWN_BLOOD_COLS.contains(&terrain)
        {
            dressing_under += 1;
        }
        let fx = ((game.ox + world_x0).div_euclid(2) + p.x as i32) as usize;
        let fy = ((game.oy + world_y0).div_euclid(2) + p.y as i32) as usize;
        assert_eq!(
            scene.cur[fy * scene.pw + fx],
            p.c,
            "scenery must paint over the spawn dressing at world {wx},{wy}"
        );
        covered += 1;
    }
    assert!(
        dressing_under > 0,
        "the test must actually place scenery over dressed pixels"
    );
    assert!(covered > 0, "the pine should cover part of the spawn tile");
}

#[test]
fn wave_spawns_emerge_but_keep_moving_at_full_speed() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    game.spawn_enemy_on(EnemyKind::Rat, 0, 1.0);

    assert_eq!(game.enemies[0].emerge, 0.0);
    let start = game.enemies[0].s;
    game.update(0.1);
    let enemy = &game.enemies[0];
    assert!(enemy.emerge > 0.0 && enemy.emerge < 1.0);
    assert!(
        enemy.s > start,
        "emergence is presentation only and must not freeze movement"
    );

    game.update(0.2);
    assert_eq!(game.enemies[0].emerge, 1.0);
}

#[test]
fn only_boss_tier_spawns_open_the_ritual_ring() {
    let mut game = Game::new(128, 43);
    game.enemies.clear();
    game.parts.clear();
    game.fx.clear();

    game.spawn_enemy_on(EnemyKind::Rat, 0, 1.0);
    assert!(game.fx.is_empty(), "ordinary spawns stay quiet");
    assert!(!game.parts.is_empty(), "ordinary spawns still puff dust");

    game.enemies.clear();
    game.parts.clear();
    game.fx.clear();
    game.spawn_enemy_on(EnemyKind::Minotaur, 0, 1.0);
    assert!(game
        .fx
        .iter()
        .any(|fx| matches!(fx, super::Fx::Ring { .. })));
    assert_eq!(game.enemies[0].emerge, 0.0);
    assert!(EnemyKind::Drake.has_ritual_spawn());
    assert!(!EnemyKind::Boar.has_ritual_spawn());
}

#[test]
fn kingdom_hub_has_four_buildings_and_preserves_campaign_progress_on_restart() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 100;
    game.open_kingdom();
    assert_eq!(game.scene, Scene::Hub);
    assert_eq!(game.world.tw, 64);
    assert_eq!(game.world.th, 40);
    assert!(!game.world.pathset.is_empty());
    assert!(game.world.segs.is_empty());
    // The authored courtyard avenue, gate approach, and gate survive as road
    // tiles even though the hub has no enemy route. The far wilds stay
    // road-free.
    assert!(game.world.pathset.contains(&(26, 18)));
    assert!(!game.world.pathset.contains(&(25, 18)));
    assert!(game.world.pathset.contains(&(26, 23)));
    let castle = game.world.castle;
    assert_eq!(castle.0, 32);
    assert!(game.world.pathset.contains(&castle));
    assert!(!game.world.walls.contains(&castle));
    assert!(game.world.pathset.contains(&(32, 31)));
    assert!(!game.world.pathset.contains(&(50, 10)));
    assert!(game.world.walls.contains(&(22, 14)));
    assert!(game.world.plaza.contains(&(30, 18)));
    assert!(!game.world.plaza.contains(&(31, 31)));
    assert!(
        game.world
            .ponds
            .iter()
            .flat_map(|pond| &pond.tiles)
            .any(|&(x, y)| !(22..=42).contains(&x) || !(14..=26).contains(&y)),
        "the wilds should hold hidden lakes"
    );
    let sample = |tx: i32, ty: i32| {
        game.terrain[((ty * crate::data::TILE + 8) as usize) * game.world.pw as usize
            + (tx * crate::data::TILE + 8) as usize]
    };
    let road = sample(26, 18);
    let plaza = sample(30, 18);
    let grass = sample(10, 2);
    assert_ne!(road, grass, "the avenue should render as a road");
    assert_ne!(plaza, grass, "the courtyard should render as stone");
    assert_ne!(plaza, road, "stone paving should differ from the road");
    assert_eq!(game.kingdom_building_rects().len(), 4);
    assert_eq!(
        game.world.kingdom_buildings,
        vec![
            (CampaignBuilding::Workshop, (25, 15)),
            (CampaignBuilding::Chapel, (36, 15)),
            (CampaignBuilding::TrainingCamp, (25, 20)),
            (CampaignBuilding::ArcheryRange, (35, 21)),
        ]
    );
    game.select_campaign_building(CampaignBuilding::Chapel);
    game.purchase_campaign_upgrade();
    assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 1);
    game.restart_level();
    assert_eq!(game.campaign.level(CampaignBuilding::Chapel), 1);
    assert_eq!(game.campaign.currency, 93);
}

#[test]
fn chapel_bonus_applies_once_per_run_and_the_hub_abandons_the_run() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 100;
    game.campaign.levels[CampaignBuilding::Chapel.index()] = 1;
    game.campaign
        .purchase_node_in(
            CampaignBuilding::Chapel,
            crate::campaign::UpgradeTreeKind::Kingdom,
            0,
        )
        .unwrap();

    // A fresh run applies the campaign bonus exactly once.
    game.restart_level();
    assert_eq!(game.lives, 25);

    // Leaving for the hub ends the run rather than preserving its gate.
    game.lives = 5;
    game.open_kingdom();
    assert!(!game.has_live_run());
    assert_eq!(game.scene, Scene::Hub);

    // Visiting the Bestiary from the hub leaves the campaign between runs.
    game.go_to_scene(Scene::Bestiary);
    assert!(!game.has_live_run());
    game.go_to_scene(Scene::Battle);
    assert_eq!(game.scene, Scene::Hub);
    assert!(!game.has_live_run());

    // A fresh run applies the campaign bonus again.
    game.restart_level();
    assert_eq!(game.lives, 25);
}

#[test]
fn abandoning_a_run_keeps_campaign_progress_but_not_the_battle() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 77;
    game.begin_run(0);
    game.lives = 7;
    game.gold = 123;

    game.open_kingdom();
    assert!(!game.has_live_run());
    assert_eq!(game.scene, Scene::Hub);
    assert_eq!(game.campaign.currency, 77);

    // The next battle is a fresh preparation phase, not the old board.
    game.open_battle();
    assert_eq!(game.scene, Scene::Battle);
    assert!(game.is_preparing());
    assert_eq!(game.gold, 200);
    assert_eq!(game.lives, 20);
}

#[test]
fn hub_building_hitboxes_cover_the_visible_footprints_and_clip_when_offscreen() {
    // Use a tall enough terminal so all four footprints are unclipped and the
    // test can verify their authored size exactly.
    let (cols, rows) = (180, 60);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();

    let buildings = game.kingdom_building_rects();
    assert_eq!(buildings.len(), 4);
    for (building, rect) in &buildings {
        let width = match building {
            CampaignBuilding::Chapel | CampaignBuilding::ArcheryRange => 40,
            CampaignBuilding::Workshop | CampaignBuilding::TrainingCamp => 32,
        };
        assert_eq!(rect.x1 - rect.x0, width);
        let height = if *building == CampaignBuilding::Chapel {
            16
        } else {
            12
        };
        assert_eq!(rect.y1 - rect.y0, height);
    }

    // Opening the hub frames the courtyard, so the gate is visible without
    // panning.
    assert!(
        game.kingdom_gate_rect().is_some(),
        "gate should be framed on entry"
    );

    // A narrow viewport panned past the right edge of the hub map must not
    // turn off-screen items into phantom click targets at column 0.
    let (narrow_cols, narrow_rows) = (64, 43);
    let mut narrow = Game::new(narrow_cols, narrow_rows);
    narrow.open_kingdom();
    let bottom = (narrow.world.ph - (narrow_rows as i32 * 4 - 12)).max(0);
    narrow.camera = ((narrow.world.pw - narrow_cols as i32 * 2).max(0), bottom);
    narrow.layout(narrow_cols, narrow_rows);
    assert!(narrow.kingdom_building_rects().is_empty());
    assert!(narrow.kingdom_gate_rect().is_none());
}

#[test]
fn hub_renders_and_frames_the_courtyard_at_common_terminal_sizes() {
    for (cols, rows) in [(160, 50), (128, 43), (80, 24), (80, 38), (80, 41)] {
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        game.fps = 119.6;
        assert!(
            !game.kingdom_building_rects().is_empty(),
            "the courtyard should be visible at {cols}x{rows}"
        );
        if rows >= 43 {
            assert_eq!(
                game.kingdom_building_rects().len(),
                4,
                "all plots should be framed at {cols}x{rows}"
            );
        }
        assert!(
            game.kingdom_gate_rect().is_some(),
            "the gate should be framed at {cols}x{rows}"
        );

        let mut sprites = load_all();
        let mut screen = Screen::new(cols, rows);
        let mut scene_screen = Screen::new_scaled(cols, rows, 2);
        game.draw(&mut screen, &mut scene_screen, &mut sprites);
        assert!(
            screen_contains_text(&screen, "TERMIGATE_TD"),
            "hub HUD should be visible at {cols}x{rows}"
        );
        assert!(screen_contains_text(&screen, "Peasants"));
        assert!(screen_contains_text(&screen, "120 fps"));
        assert!(screen_contains_text(&screen, "WAR MAP"));
    }
}

#[test]
fn hub_frames_the_walled_courtyard_one_tile_lower_on_a_large_terminal() {
    // The expanded 21x13 courtyard needs a 180x60 terminal to fit with the
    // walls, fountain, plots, and gate all inside the visible area. The view
    // deliberately sits one tile lower, so the top wall may tuck under the
    // HUD while the bottom stays framed.
    for (cols, rows) in [(200, 60), (180, 60)] {
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        let (bx0, by0, bx1, by1) = game
            .hub_courtyard_bounds()
            .expect("the hub should have a walled courtyard");
        let clip = game.clip;
        assert!(
            bx0 + game.ox >= clip.x0 && bx1 + game.ox <= clip.x1,
            "courtyard width must fit at {cols}x{rows}: \
             bounds {bx0}..{bx1}, ox {}, clip {}..{}",
            game.ox,
            clip.x0,
            clip.x1
        );
        assert!(
            by0 + game.oy >= clip.y0 - crate::data::TILE,
            "courtyard top may only sit one tile lower at {cols}x{rows}: \
             bounds {by0}..{by1}, oy {}, clip {}..{}",
            game.oy,
            clip.y0,
            clip.y1
        );
        assert!(
            by1 + game.oy <= clip.y1,
            "courtyard bottom must stay framed at {cols}x{rows}: \
             bounds {by0}..{by1}, oy {}, clip {}..{}",
            game.oy,
            clip.y0,
            clip.y1
        );
    }
}

#[test]
fn wall_moss_appears_on_horizontal_walls_and_skips_vertical_walls() {
    let (cols, rows) = (180, 60);
    let mut game = Game::new(cols, rows);
    let mut frame = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();

    for (scene, horizontal, vertical) in [
        (Scene::Hub, (24, 25), (22, 22)),
        (Scene::Battle, (37, 15), (31, 17)),
    ] {
        match scene {
            Scene::Hub => game.open_kingdom(),
            _ => game.begin_run(0),
        }
        let (tx, ty) = horizontal;
        game.camera = (tx * TILE - cols as i32 + 1, ty * TILE - rows as i32 * 2 + 1);
        game.layout(cols, rows);
        game.cloud.clear();
        game.fireflies.clear();
        for night in [false, true] {
            game.night = night;
            game.draw_battle(&mut frame, &mut sprites);
            let moss_colors = [0x8ca866, 0x5e7e4e, 0x476542].map(|color| game.night_c(color));
            for ((tx, ty), has_moss) in [(horizontal, true), (vertical, false)] {
                let x = (game.ox + tx * TILE).div_euclid(2) as usize;
                let y = (game.oy + ty * TILE).div_euclid(2) as usize;
                let moss_pixels = frame
                    .cur
                    .chunks_exact(frame.pw)
                    .skip(y + 5)
                    .take(4)
                    .flat_map(|row| &row[x..x + 8])
                    .filter(|color| moss_colors.contains(color))
                    .count();
                if has_moss {
                    assert!(
                        moss_pixels >= 7,
                        "expected a visible patch at ({tx}, {ty}) in {scene:?}, night={night}, got {moss_pixels} pixels"
                    );
                } else {
                    assert_eq!(
                        moss_pixels, 0,
                        "expected bare masonry at ({tx}, {ty}) in {scene:?}, night={night}"
                    );
                }
            }
        }
    }
}

#[test]
fn hub_hides_battle_blood_and_effects() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.camera = (0, 0);
    game.layout(cols, rows);
    game.open_kingdom();
    game.blood_splats.push(super::BloodSplat {
        x: 16,
        y: 16,
        size: 4,
        color: 0xdeadbe,
        age: 0.0,
        max_age: 5.0,
    });

    let mut sprites = load_all();
    let mut screen = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut screen, &mut sprites);
    assert!(
        !screen.cur.contains(&0xdeadbe),
        "battle blood must not leak into the hub"
    );
}

#[test]
fn hub_feedback_toast_decays_and_nav_has_no_bestiary_arrows() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.say("Kingdom upgraded");
    game.update(0.5);
    assert!(game.toast.1 > 0.0 && game.toast.1 < 2.5);

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(!screen_contains_text(&screen, "▲"));
}

#[test]
fn hub_on_a_too_small_terminal_shows_the_size_message() {
    let (cols, rows) = (39, 9);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(screen_contains_text(&screen, "Terminal too small"));
}

#[test]
fn hub_navigation_walks_between_every_plot_and_the_gate() {
    let mut game = Game::new(128, 43);
    game.open_kingdom();
    assert!(game.hub_gate_focused());

    // From the gate, up reaches the nearest lower plot, then the plot above it.
    game.navigate_hub(0, -1);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::ArcheryRange));

    game.navigate_hub(0, -1);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::Chapel));

    // Across the top row, then down the other side, covers every plot.
    game.navigate_hub(-1, 0);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::Workshop));
    game.navigate_hub(0, 1);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::TrainingCamp));
    game.navigate_hub(0, 1);
    assert!(game.hub_gate_focused());
}

#[test]
fn hub_navigation_pans_offscreen_plots_into_view_on_short_terminals() {
    let mut game = Game::new(80, 24);
    game.open_kingdom();
    assert!(game.hub_gate_focused());
    assert!(game.kingdom_gate_rect().is_some());

    // The upper plots start above the viewport on a 24-row terminal. Moving
    // focus upward must pan them into view instead of selecting blind.
    game.navigate_hub(0, -1);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::ArcheryRange));
    game.navigate_hub(0, -1);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::Chapel));
    assert!(
        game.kingdom_building_rects()
            .iter()
            .any(|(building, _)| *building == CampaignBuilding::Chapel),
        "focused upper plot should be panned into view"
    );

    game.navigate_hub(-1, 0);
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::Workshop));
    assert!(
        game.kingdom_building_rects()
            .iter()
            .any(|(building, _)| *building == CampaignBuilding::Workshop),
        "focused left plot should be panned into view"
    );

    // Returning to the gate pans back down to the courtyard exit.
    game.navigate_hub(0, 1);
    game.navigate_hub(0, 1);
    assert!(game.hub_gate_focused());
    assert!(
        game.kingdom_gate_rect().is_some(),
        "the gate should be back on-screen"
    );
}

#[test]
fn hub_building_texture_keeps_its_shape_at_odd_camera_offsets() {
    let mut game = Game::new(80, 30);
    game.open_kingdom();
    game.night = false;
    let clip = Clip::full(160, 120);
    let mut aligned = Screen::new_scaled(80, 30, 2);
    let mut unaligned = Screen::new_scaled(80, 30, 2);

    game.ox = -2;
    game.oy = 0;
    game.draw_building_pixels(&mut aligned, CampaignBuilding::Chapel, 0, 2, clip);
    game.ox = -1;
    game.oy = 1;
    game.draw_building_pixels(&mut unaligned, CampaignBuilding::Chapel, 0, 2, clip);

    assert!(aligned.cur.iter().any(|&pixel| pixel != 0));
    assert!(
        aligned.cur == unaligned.cur,
        "odd offsets changed the facade pixels"
    );
}

#[test]
fn hub_building_textures_render_before_and_after_purchase() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    let mut sprites = load_all();

    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut scene_screen, &mut sprites);
    let before = scene_screen.cur.clone();

    game.campaign.levels[CampaignBuilding::Chapel.index()] = 1;
    game.draw_battle(&mut scene_screen, &mut sprites);
    assert_eq!(
        before, scene_screen.cur,
        "purchasing a building should not replace its authored hub texture"
    );
}

#[test]
fn workshop_smoke_is_visible_when_focused_at_any_upgrade_level() {
    let (cols, rows) = (80, 24);
    let workshop = CampaignBuilding::Workshop;
    let mut sprites = load_all();
    let mut frame = Screen::new_scaled(cols, rows, 2);

    for night in [false, true] {
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        game.night = night;
        game.t = 0.0;
        game.focus_hub_building(1);
        assert_eq!(game.campaign.selected, Some(workshop));

        let &(_, (tx, ty)) = game
            .world
            .kingdom_buildings
            .iter()
            .find(|(building, _)| *building == workshop)
            .unwrap();
        let (x, y) = (game.ox + tx * TILE + 48, game.oy + ty * TILE - 2);
        assert!(game.clip.contains(x, y) && y >= 12);
        let sample = (y / 2) as usize * frame.pw + (x / 2) as usize;

        game.draw_battle(&mut frame, &mut sprites);
        let before = frame.cur[sample];
        game.campaign.levels[workshop.index()] = 1;
        game.draw_battle(&mut frame, &mut sprites);
        assert_eq!(before, frame.cur[sample]);

        game.world
            .kingdom_buildings
            .retain(|(building, _)| *building != workshop);
        game.draw_battle(&mut frame, &mut sprites);
        assert_ne!(before, frame.cur[sample], "missing smoke at night={night}");
    }
}

#[test]
fn hub_nameplates_identify_every_building_and_its_state() {
    let (cols, rows) = (160, 50);
    let mut game = Game::new(cols, rows);
    game.campaign.currency = 100;
    game.open_kingdom();
    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert!(screen_contains_text(&screen, "CHURCH"));
    assert!(screen_contains_text(&screen, "ARCHERY RANGE"));
    assert!(screen_contains_text(&screen, "TRAINING CAMP"));
    assert!(screen_contains_text(&screen, "WORKSHOP"));

    game.campaign.levels[CampaignBuilding::Chapel.index()] = 1;
    game.campaign.levels[CampaignBuilding::Workshop.index()] = 1;
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(screen_contains_text(&screen, "CHURCH"));
    assert!(screen_contains_text(&screen, "WORKSHOP"));
}

#[test]
fn hub_nameplates_clip_at_the_viewport_edge_during_camera_pans() {
    let (cols, rows) = (100, 50);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    let workshop = CampaignBuilding::Workshop;
    game.campaign.selected = Some(workshop);
    let &(_, (tx, ty)) = game
        .world
        .kingdom_buildings
        .iter()
        .find(|&&(building, _)| building == workshop)
        .unwrap();
    game.pan_camera(tx * TILE - game.camera.0, ty * TILE - game.camera.1);

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let (row, col) = text_position(&screen, "WORKSHOP").unwrap();

    game.pan_camera((col as i32 + 4) * 2, 0);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert_eq!(text_position_on_row(&screen, row, "SHOP ◆"), Some(0));
}

#[test]
fn hub_selection_and_hover_use_diamonds_instead_of_frames() {
    let (cols, rows) = (200, 60);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.campaign.selected = Some(CampaignBuilding::Chapel);
    game.hub_hover = Some(HubTarget::Building(CampaignBuilding::Workshop));
    game.t = 1.3;

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert!(screen_contains_text(&screen, "◆ CHURCH ◆"));
    assert!(screen_contains_text(&screen, "◇ WORKSHOP ◇"));
    assert!(screen_contains_text(&screen, "◇ Workshop — "));
    assert!(!screen_contains_text(&screen, "[ CHURCH ]"));
}

#[test]
fn hub_hover_adds_a_ground_light_without_moving_the_selected_building() {
    let (cols, rows) = (200, 60);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.campaign.selected = Some(CampaignBuilding::Chapel);
    game.t = 0.9;

    let mut sprites = load_all();
    let mut baseline = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut baseline, &mut sprites);
    let baseline_pixels = baseline.cur.clone();

    game.hub_hover = Some(HubTarget::Building(CampaignBuilding::Workshop));
    let mut hovered = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut hovered, &mut sprites);

    let changed = hovered
        .cur
        .iter()
        .zip(&baseline_pixels)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 20,
        "hovering a plot should add a visible ground light"
    );
    assert_eq!(game.campaign.selected, Some(CampaignBuilding::Chapel));
}

#[test]
fn hub_selected_building_emits_four_single_pixel_motes_per_layer() {
    let (cols, rows) = (200, 60);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.campaign.selected = Some(CampaignBuilding::Chapel);
    game.t = 1.7;

    let mut fb = Screen::new_scaled(cols, rows, 2);
    fb.cur.fill(0x101010);
    for (layer, expected_pixels) in [
        (super::hub::MoteLayer::Behind, 4),
        (super::hub::MoteLayer::Front, 8),
    ] {
        game.draw_hub_selection_motes(&mut fb, game.clip, layer);
        assert_eq!(
            fb.cur.iter().filter(|&&pixel| pixel != 0x101010).count(),
            expected_pixels
        );
    }
}

#[test]
fn hub_upgrade_tree_renders_building_specific_nodes() {
    let (cols, rows) = (160, 50);
    let mut game = Game::new(cols, rows);
    game.campaign.currency = 200;
    game.open_kingdom();
    game.open_hub_upgrade_menu(CampaignBuilding::ArcheryRange);

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert!(game.hub_upgrade_menu_open());
    assert!(screen_contains_text(&screen, "ARCHERY RANGE"));
    assert!(screen_contains_text(&screen, "Sharpshooter's Craft"));
    assert!(screen_contains_text(&screen, "SHARPSHOOTER"));
    assert!(screen_contains_text(&screen, "MARKSMANSHIP"));
    assert!(screen_contains_text(&screen, "Fletching Yard"));
    assert!(screen_contains_text(&screen, "Broadheads"));
    assert!(screen_contains_text(&screen, "Killing Shot"));
    assert!(!screen_contains_text(&screen, "Judgement"));
}

#[test]
fn hub_upgrade_footer_draws_keycaps_at_normal_and_small_terminal_sizes() {
    let mut sprites = load_all();
    for (cols, rows, padded, tiny) in [
        (128, 50, true, false),
        (64, 50, false, false),
        (40, 10, false, true),
    ] {
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        game.open_hub_upgrade_menu(CampaignBuilding::ArcheryRange);
        let panel = game.hub_upgrade_panel_rect().unwrap();
        let row = panel.y1 - 2;
        let mut screen = Screen::new(cols, rows);
        let mut scene_screen = Screen::new_scaled(cols, rows, 2);
        game.draw(&mut screen, &mut scene_screen, &mut sprites);

        for key in ["↑↓", "Tab", "Enter", "Esc"] {
            let col = text_position_on_row(&screen, row, key).unwrap();
            let padding = usize::from(padded);
            for x in col - padding..col + key.chars().count() + padding {
                let cap = &screen.tx[&(row, x)];
                assert_eq!(cap.bg, 0x34323a);
                assert!(cap.bold);
            }
        }
        if !tiny {
            for label in ["move", "parent", "next ready", "buy", "close"] {
                let col = text_position_on_row(&screen, row, label).unwrap();
                let cell = &screen.tx[&(row, col)];
                assert_eq!(cell.bg, crate::data::UI_PANEL);
                assert!(!cell.bold);
            }
        }
        assert!(text_position_on_row(&screen, row, "→").is_none());
        assert!(text_position_on_row(&screen, row, "child").is_none());
        assert_eq!(screen.tx[&(row, panel.x1 - 1)].ch, '│');
    }
}

#[test]
fn hub_upgrade_menu_shows_tower_and_kingdom_sections_in_one_list() {
    let (cols, rows) = (160, 50);
    let mut game = Game::new(cols, rows);
    game.campaign.currency = 200;
    game.open_kingdom();
    game.open_hub_upgrade_menu(CampaignBuilding::Chapel);

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    // Both trees share one list, each behind its own section header.
    assert!(screen_contains_text(&screen, "TOWER UPGRADES"));
    assert!(screen_contains_text(&screen, "KINGDOM UPGRADES"));
    // The old tab strip is gone, so no tab labels can appear.
    assert!(!screen_contains_text(&screen, "[ TOWER ]"));
    assert!(!screen_contains_text(&screen, "[ KINGDOM ]"));
    // A kingdom-only node proves the sections are not just decorative.
    assert!(screen_contains_text(&screen, "King's Blessing"));
}

#[test]
fn hub_upgrade_detail_shows_unlock_button_requirements_and_hides_the_hud() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.campaign.currency = 500;
    game.open_kingdom();
    game.open_hub_upgrade_menu(CampaignBuilding::Chapel);
    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    let unlock_cell = text_position(&screen, "[ Unlock — 7 ⚒ ]").unwrap();
    assert_eq!(screen.tx[&unlock_cell].bg, UI_GREEN);
    let root_row = game.hub_upgrade_menu_node_rect(0).y0;
    assert!(screen
        .tx
        .iter()
        .any(|(&(row, _), cell)| row == root_row && cell.ch == '◆' && cell.fg == UI_GREEN));
    assert!(!screen_contains_text(&screen, "TERMIGATE_TD"));
    assert!(!screen_contains_text(
        &screen,
        "click or press Enter to open upgrades"
    ));

    // A locked node explains its prerequisite instead of offering a button.
    game.hub_upgrade_menu_set_selected(2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(screen_contains_text(&screen, "Requires Morning Prayer."));
    assert!(!screen_contains_text(&screen, "[ Unlock — 12 ⚒ ]"));

    game.hub_upgrade_menu_set_selected(0);
    game.hub_upgrade_menu_confirm();
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(screen
        .tx
        .iter()
        .any(|(&(row, _), cell)| row == root_row && cell.ch == '✓' && cell.fg == UI_GOLD));
    let feedback_cell = text_position(&screen, "✓ Unlocked").unwrap();
    assert_eq!(screen.tx[&feedback_cell].fg, UI_GOLD);
}

#[test]
fn hub_upgrade_tree_fits_and_keeps_rows_clear_of_the_detail_pane_at_every_size() {
    for (cols, rows) in [(160, 50), (128, 43), (80, 24), (60, 20), (40, 10)] {
        for building in CampaignBuilding::ALL {
            let mut game = Game::new(cols, rows);
            game.campaign.currency = 500;
            game.open_kingdom();
            game.open_hub_upgrade_menu(building);

            let mut visible = Vec::new();
            for node in 0..upgrade_tree(building).nodes.len() {
                let rect = game.hub_upgrade_menu_node_rect(node);
                if rect.x1 <= rect.x0 || rect.y1 <= rect.y0 {
                    continue;
                }
                assert!(
                    rect.x1 <= cols && rect.y1 <= rows,
                    "{} node {node} leaves {cols}x{rows}",
                    building.name()
                );
                for other in &visible {
                    let other: &crate::game::CellRect = other;
                    assert!(
                        rect.x1 <= other.x0
                            || other.x1 <= rect.x0
                            || rect.y1 <= other.y0
                            || other.y1 <= rect.y0,
                        "{} node {node} overlaps another row at {cols}x{rows}",
                        building.name()
                    );
                }
                visible.push(rect);
            }
            assert!(
                !visible.is_empty(),
                "{} should show at least one node at {cols}x{rows}",
                building.name()
            );

            if let Some(detail) = game.hub_upgrade_menu_detail_rect() {
                for rect in &visible {
                    assert!(
                        rect.y1 <= detail.y0 || detail.y1 <= rect.y0,
                        "{} tree row overlaps the detail pane at {cols}x{rows}",
                        building.name()
                    );
                }
            }
        }
    }
}

#[test]
fn hub_upgrade_tree_keeps_the_selected_node_visible_while_scrolling() {
    let (cols, rows) = (40, 10);
    let mut game = Game::new(cols, rows);
    game.campaign.currency = 500;
    game.open_kingdom();
    game.open_hub_upgrade_menu(CampaignBuilding::TrainingCamp);

    let nodes = upgrade_tree(CampaignBuilding::TrainingCamp).nodes.len();
    let last = nodes - 1;
    game.hub_upgrade_menu_set_selected(last);
    let rect = game.hub_upgrade_menu_node_rect(last);
    assert!(rect.x1 > rect.x0, "last node should scroll into view");
    assert!(rect.y1 <= rows);

    game.hub_upgrade_menu_first();
    let first = game.hub_upgrade_menu_node_rect(0);
    assert!(
        first.x1 > first.x0,
        "first node should scroll back into view"
    );
}

#[test]
fn hub_gatehouse_is_a_visible_landmark() {
    let (cols, rows) = (160, 50);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    let rect = game
        .kingdom_gate_rect()
        .expect("the gatehouse should be framed");
    assert!(
        rect.x1 - rect.x0 >= 16,
        "the gatehouse should remain wider than the old 8-cell gate sprite"
    );
    assert!(
        rect.y1 - rect.y0 >= 4,
        "the gatehouse should remain tall enough to read as a fortified exit"
    );
}

#[test]
fn hub_darkness_reaches_half_opacity_eight_tiles_from_the_walls() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.ox = 0;
    game.oy = 0;

    let tile = crate::data::TILE;
    let mut screen = Screen::new_scaled(cols, rows, 2);
    screen.cur.fill(0xc08040);
    let clip = Clip {
        x0: 0,
        y0: 0,
        x1: screen.pw as i32 * screen.coord_scale,
        y1: screen.ph as i32 * screen.coord_scale,
    };
    game.draw_hub_darkness(&mut screen, clip, (10 * tile, 0, 12 * tile, 2 * tile));

    let sample = |tx: i32| {
        let x = (tx * tile / screen.coord_scale) as usize;
        screen.cur[x]
    };
    assert_eq!(sample(11), 0xc08040);
    assert_eq!(sample(10), 0xc08040);
    assert_eq!(sample(6), 0x906030);
    assert_eq!(sample(2), 0x604020);
    assert_eq!(sample(1), 0x604020);
}

#[test]
fn pond_darkness_steps_between_fixed_shades() {
    use super::pond::POND_PIXEL;

    let game = game_with_origin_camera(128, 43);
    let mut screen = Screen::new(48, 2);
    let clip = Clip::full(screen.pw, screen.ph);
    let blue = 0x4080c0;
    screen.cur.fill(blue);
    screen.cur[..screen.pw].fill(blue | POND_PIXEL);
    crate::gfx::ellipse_shade(&mut screen, 24, 0, 24, 1, 1.0, clip);
    game.draw_hub_darkness(&mut screen, clip, (32, 0, 48, 3));

    assert_eq!(screen.cur[32], blue);
    assert_eq!(screen.cur[27], blue);
    assert_eq!(screen.cur[22], mix_colors(blue, 0, 0.0625));
    assert_eq!(screen.cur[12], screen.cur[22]);
    assert_ne!(screen.cur[screen.pw + 22], screen.cur[screen.pw + 12]);
}

#[test]
fn battle_darkness_keeps_roads_lit_and_darkens_the_far_wilds() {
    // Large enough that the whole 40x20-tile map fits on screen at scale 2.
    let (cols, rows) = (320, 100);
    let mut game = game_with_origin_camera(cols, rows);
    game.ox = 0;
    game.oy = 0;

    let tile = crate::data::TILE;
    let scale = 2;
    let mut screen = Screen::new_scaled(cols, rows, scale);
    screen.cur.fill(0xc08040);
    let clip = Clip {
        x0: 0,
        y0: 0,
        x1: screen.pw as i32 * screen.coord_scale,
        y1: screen.ph as i32 * screen.coord_scale,
    };
    game.draw_battle_darkness(&mut screen, clip);

    let sample = |wx: i32, wy: i32| {
        let x = (wx / scale) as usize;
        let y = (wy / scale) as usize;
        screen.cur[y * screen.pw + x]
    };

    // Every road tile stays at full brightness.
    let &(_, (rx, ry)) = game.world.spawn_points.first().unwrap();
    assert_eq!(sample(rx * tile + tile / 2, ry * tile + tile / 2), 0xc08040);

    // The walled courtyard behind the gate stays lit as well.
    let (cx, cy) = game.world.castle;
    assert_eq!(
        sample(cx * tile + tile / 2, (cy + 2) * tile + tile / 2),
        0xc08040
    );

    // Find the pixel furthest from every road. The castle sits on the road,
    // so this point is also beyond the courtyard's falloff.
    let (pw, ph) = (game.world.pw, game.world.ph);
    let mut far = (0, 0);
    let mut far_distance = 0;
    for y in 0..ph {
        for x in 0..pw {
            let distance = game.world.path_distance[(y * pw + x) as usize];
            if distance > far_distance {
                far_distance = distance;
                far = (x, y);
            }
        }
    }
    assert!(
        far_distance >= 8 * tile as u16,
        "the map should have wilds beyond the falloff"
    );
    let far = (far.0 & !1, far.1 & !1);
    assert_eq!(sample(far.0, far.1), 0x604020);
}

#[test]
fn hub_hud_counts_purchased_tower_and_kingdom_upgrades() {
    let (cols, rows) = (72, 24);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.campaign = Default::default();
    game.campaign.currency = 100;
    let mut screen = Screen::new(cols, rows);

    game.draw_kingdom_ui(&mut screen);
    assert!(text_position_on_row(&screen, 0, "Upgrades 0/58").is_some());
    let available_col = text_position_on_row(&screen, 1, "Available upgrades").unwrap();
    assert_eq!(screen.tx[&(1, available_col)].fg, UI_FG);

    let building = CampaignBuilding::TrainingCamp;
    game.campaign.purchase_node(building, 0).unwrap();
    game.campaign.purchase_node(building, 1).unwrap();
    game.campaign
        .purchase_node_in(building, UpgradeTreeKind::Kingdom, 0)
        .unwrap();

    screen.tx.clear();
    game.draw_kingdom_ui(&mut screen);
    assert!(text_position_on_row(&screen, 0, "Upgrades 3/58").is_some());
}

#[test]
fn hub_and_battle_hud_titles_are_bold() {
    for cols in [80, 128] {
        let mut game = Game::new(cols, 30);
        let mut hud = Screen::new(cols, 30);
        for hub in [false, true] {
            hud.tx.clear();
            if hub {
                game.open_kingdom();
                game.draw_kingdom_ui(&mut hud);
            } else {
                game.draw_hud(&mut hud);
            }
            for (offset, ch) in "TERMIGATE_TD".chars().enumerate() {
                let cell = &hud.tx[&(0, 2 + offset)];
                assert_eq!(cell.ch, ch);
                assert!(cell.bold);
            }
        }
    }
}

#[test]
fn benchmark_preset_names_have_distinct_colors() {
    let mut game = Game::new(80, 24);
    game.open_benchmark();
    game.menu_select(2);
    let mut screen = Screen::new(80, 24);
    game.draw_menu(&mut screen);

    let colors = [UI_GREEN, UI_CYAN];
    let names = ["BattleBench", "SymbolWaveBench"];
    for (index, name) in names.iter().enumerate() {
        let rect = game.menu_item_rect(index, 80, 24);
        let name_col = rect.x0 + 2;
        let cell = &screen.tx[&(rect.y0, name_col)];
        assert_eq!(cell.ch, name.chars().next().unwrap());
        if index == 1 {
            assert_eq!(cell.fg, colors[index]);
            assert_eq!(cell.bg, crate::data::UI_SELECT);
            assert!(cell.bold);
            for row in rect.y0..=rect.y0 + 2 {
                for col in rect.x0..rect.x1 {
                    assert_eq!(
                        screen.tx[&(row, col)].bg,
                        crate::data::UI_SELECT,
                        "selected workload background missing at {row},{col}"
                    );
                }
            }
        } else {
            assert_eq!(cell.fg, colors[index]);
            assert_eq!(cell.bg, crate::data::UI_PANEL);
            assert!(cell.bold);
        }
    }

    let start = game.menu_item_rect(3, 80, 24);
    assert_eq!(
        screen.tx[&(start.y0, start.x0 + 2)].fg,
        colors[1],
        "Start Benchmark should use the selected workload's accent color"
    );
}

#[test]
fn keyboard_focused_benchmark_highlights_its_full_description() {
    let mut game = Game::new(80, 24);
    game.open_benchmark();
    game.menu_select(0);
    let rect = game.menu_item_rect(0, 80, 24);
    let mut screen = Screen::new(80, 24);
    game.draw_menu(&mut screen);

    for row in rect.y0..rect.y1 {
        for col in rect.x0..rect.x1 {
            assert_eq!(
                screen.tx[&(row, col)].bg,
                crate::data::UI_BG,
                "focused workload background missing at {row},{col}"
            );
        }
    }
}

#[test]
fn benchmark_menu_explains_each_workload_and_stays_inside_the_panel() {
    let mut game = Game::new(80, 24);
    game.open_benchmark();
    let mut screen = Screen::new(80, 24);
    game.draw_menu(&mut screen);

    let mut text = String::new();
    let mut page = vec![vec![' '; 80]; 24];
    for (&(row, col), cell) in &screen.tx {
        page[row][col] = cell.ch;
    }
    for row in page {
        text.push_str(&row.into_iter().collect::<String>());
        text.push('\n');
    }
    for needle in [
        "RENDERING BENCHMARK",
        "Compare rendering performance across systems",
        "BattleBench",
        "GPU fill rate",
        "SymbolWaveBench",
        "rendering throughput",
        "Duration",
        "20 s",
        "40 s",
        "60 s",
        "Start Benchmark",
        "Back",
        "navigate",
        "select",
        "close",
    ] {
        assert!(text.contains(needle), "missing {needle:?}\n{text}");
    }

    let panel = game.menu_panel_rect(80, 24);
    for &(row, col) in screen.tx.keys() {
        if !(panel.y0..panel.y1).contains(&row) {
            // The bottom-left Esc button lives outside the dialog.
            continue;
        }
        assert!(
            (panel.x0 + 1..panel.x1 - 1).contains(&col),
            "{row},{col} outside {panel:?}"
        );
    }
}

#[test]
fn compact_benchmark_menu_stays_inside_its_panel() {
    let mut game = Game::new(40, 10);
    game.open_benchmark();
    let mut screen = Screen::new(40, 10);
    game.draw_menu(&mut screen);
    let panel = game.menu_panel_rect(40, 10);
    for &(row, col) in screen.tx.keys() {
        if !(panel.y0..panel.y1).contains(&row) {
            // The bottom-left Esc button lives outside the dialog.
            continue;
        }
        assert!(
            (panel.x0 + 1..panel.x1 - 1).contains(&col),
            "{row},{col} outside {panel:?}"
        );
    }
}

#[test]
fn benchmark_menu_defaults_to_twenty_seconds_and_cycles_durations() {
    let mut game = Game::new(80, 24);
    game.open_benchmark();
    let labels = game.menu_item_labels();
    let duration = labels
        .iter()
        .position(|label| label.starts_with("Duration:"))
        .expect("the benchmark menu exposes a duration choice");
    assert_eq!(labels[duration], "Duration: 20 s");

    game.menu_select(duration);
    game.activate_menu_item(duration);
    assert_eq!(game.menu_item_labels()[duration], "Duration: 40 s");
    game.activate_menu_item(duration);
    assert_eq!(game.menu_item_labels()[duration], "Duration: 60 s");
    game.activate_menu_item(duration);
    assert_eq!(game.menu_item_labels()[duration], "Duration: 20 s");

    game.handle_menu_key("right");
    assert_eq!(game.menu_item_labels()[duration], "Duration: 40 s");
    game.handle_menu_key("left");
    assert_eq!(game.menu_item_labels()[duration], "Duration: 20 s");
    game.handle_menu_key("left");
    assert_eq!(game.menu_item_labels()[duration], "Duration: 60 s");
}

#[test]
fn unselected_benchmark_durations_have_a_dark_background() {
    let mut game = Game::new(80, 24);
    game.open_benchmark();
    let duration = game
        .menu_item_labels()
        .iter()
        .position(|label| label.starts_with("Duration:"))
        .unwrap();
    let mut screen = Screen::new(80, 24);
    game.draw_menu(&mut screen);

    let rect = game.menu_item_rect(duration, 80, 24);
    let twenty_col = rect.x0 + 14;
    let forty_col = twenty_col + 6 + 2;
    let sixty_col = forty_col + 6 + 2;
    assert_eq!(screen.tx[&(rect.y0, twenty_col)].bg, UI_GOLD);
    assert_eq!(screen.tx[&(rect.y0, forty_col)].bg, UI_BG);
    assert_eq!(screen.tx[&(rect.y0, sixty_col)].bg, UI_BG);
}

#[test]
fn hub_gate_focus_is_described_in_the_hud() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    assert!(game.hub_gate_focused());

    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(screen_contains_text(&screen, "◆ WAR MAP —"));

    let gate = game.kingdom_gate_rect().expect("the gatehouse is visible");
    let label_row = gate.y0 - 1;
    let label_col = (gate.x0 + gate.x1) / 2 - 5;
    let label: String = (label_col..label_col + 11)
        .map(|col| screen.tx.get(&(label_row, col)).map_or(' ', |cell| cell.ch))
        .collect();
    assert_eq!(label, "◆ WAR MAP ◆");
}

#[test]
fn training_camp_upgrade_increases_new_defender_health() {
    let mut game = Game::new(128, 43);
    game.gold = 10_000;
    game.campaign.levels[CampaignBuilding::TrainingCamp.index()] = 1;
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| {
            !game.world.blocked.contains(tile) && game.world.closest_path_tile(*tile).is_some()
        })
        .expect("a buildable barracks tile");
    game.try_build(tile);
    assert_eq!(game.defenders[0].max_hp, DEFENDER_HP + 15.0);
}

#[test]
fn next_wave_countdown_starts_after_the_last_spawn() {
    let mut game = Game::new(128, 43);
    game.waves = crate::waves::WaveSet::parse(
        "wave \"First\"\nrat count=2 interval=4\nwave \"Second\"\nwolf",
    )
    .unwrap();
    game.auto = false;
    game.start_next_wave();
    let gold = game.gold;

    game.update_waves(2.0);
    assert_eq!(game.enemies.len(), 1);
    assert!(game.wave_active);
    assert!(!game.wave_spawned_all);
    assert_eq!(game.wave_timer, 0.0);

    game.update_waves(2.0);
    assert_eq!(game.enemies.len(), 2);
    assert!(game.wave_spawned_all);
    assert!(!game.wave_active);
    assert_eq!(game.wave, 1);
    assert_eq!(game.wave_timer, game.waves.intermission);

    // The next wave arrives on the timer even while enemies remain alive.
    game.update_waves(game.waves.intermission - 1.0);
    assert_eq!(game.wave, 1);
    assert_eq!(game.wave_timer, 1.0);
    game.update_waves(1.0);
    assert_eq!(game.wave, 2);
    assert!(game.wave_active);
    assert!(!game.enemies.is_empty());
    assert_eq!(game.gold, gold);
}

#[test]
fn auto_wave_skips_the_full_intermission_and_pays_the_upgraded_bonus_once() {
    let mut game = Game::new(128, 43);
    game.auto = true;
    game.campaign_bonuses.kingdom.wave_skip_gold_pct = 0.30;
    let gold = game.gold;
    game.start_next_wave();
    let last_spawn = game.wave_queue.last().unwrap().at;
    game.update_waves(last_spawn - 0.25);
    assert_eq!(game.wave, 1);
    assert_eq!(game.gold, gold);

    game.update_waves(0.25);
    assert_eq!(game.wave, 2);
    assert!(game.wave_active);
    assert!(!game.enemies.is_empty());
    assert_eq!(game.wave_timer, 0.0);
    assert_eq!(game.gold, gold + 26);
    assert!(game.toast.0.contains("+26 gold"));

    game.start_next_wave();
    game.update_waves(0.0);
    assert_eq!(game.wave, 2);
    assert_eq!(game.gold, gold + 26);
}

#[test]
fn keyboard_and_wave_bar_skips_pay_one_gold_per_spare_second() {
    use crate::input::{handle_event, Event};

    for event in [
        Event::Key("e".into()),
        Event::Mouse {
            btn: 0,
            col: 2,
            row: 2,
            press: true,
        },
    ] {
        let mut game = Game::new(128, 43);
        game.begin_run(0);
        game.auto = false;
        game.start_next_wave();
        game.update_waves(game.wave_queue.last().unwrap().at);
        assert!(game.wave_spawned_all);

        game.update_waves(7.5);
        assert!((game.wave_timer - 12.5).abs() < 1e-3);
        let gold = game.gold;

        let mut screen = Screen::new(128, 43);
        let button = game.wave_button_rect();
        game.draw_wave_bar(&mut screen);
        let idle = screen.tx[&(1, 2)].clone();
        assert_eq!(idle.ch, 'E');
        assert!(idle.bold);
        game.pointer_cell = Some((button.x1 - 1, 1));
        game.draw_wave_bar(&mut screen);
        assert_ne!(screen.tx[&(1, 2)].bg, idle.bg);
        assert_eq!(screen.tx[&(1, button.x1 - 1)].fg, UI_GOLD);
        handle_event(&mut game, &event);
        assert_eq!(game.wave, 2);
        assert!(game.wave_active);
        assert_eq!(game.gold, gold + 13);
        game.draw_wave_bar(&mut screen);
        assert_eq!(screen.tx[&(1, 2)].ch, '✓');
        let reward_col = 4 + " Wave 2 started  ".len();
        for (offset, ch) in "+13 gold".chars().enumerate() {
            let cell = &screen.tx[&(1, reward_col + offset)];
            assert_eq!((cell.ch, cell.fg), (ch, UI_GOLD));
        }
        assert!(!game.wave_button_rect().contains(1, 1));
        game.t += 1.0;
        game.draw_wave_bar(&mut screen);
        assert_eq!(screen.tx[&(1, 1)].ch, 'W');
    }
}

#[test]
fn reliquary_increases_the_displayed_and_paid_wave_skip_reward() {
    let tower = UpgradeTreeKind::Tower;
    let kingdom = UpgradeTreeKind::Kingdom;
    let building = CampaignBuilding::Chapel;
    for (trees, expected_reward) in [
        (&[tower][..], 17),
        (&[kingdom][..], 17),
        (&[tower, kingdom][..], 21),
    ] {
        let mut game = Game::new(128, 43);
        game.campaign.currency = 10_000;
        for &kind in trees {
            let tree = crate::campaign::upgrade_tree_kind(building, kind);
            for node in 0..tree.nodes.len() {
                game.campaign
                    .purchase_node_in(building, kind, node)
                    .unwrap();
            }
        }
        game.start_level(0);
        game.auto = false;
        let gold = game.gold;
        game.start_next_wave();
        assert_eq!(game.gold, gold);
        game.update_waves(game.wave_queue.last().unwrap().at);
        game.update_waves(7.5);

        let mut screen = Screen::new(128, 43);
        game.draw_wave_bar(&mut screen);
        let rect = game.wave_button_rect();
        let status: String = (rect.x0..rect.x1).map(|x| screen.tx[&(1, x)].ch).collect();
        assert!(status.contains("Send wave 2 early · 13s"), "{status}");
        let reward = format!("+{expected_reward} gold");
        assert!(status.ends_with(&reward), "{status}");
        for x in rect.x1 - reward.len()..rect.x1 {
            assert_eq!(screen.tx[&(1, x)].fg, UI_GOLD);
        }

        game.start_next_wave();
        assert_eq!(game.wave, 2);
        assert_eq!(game.gold, gold + expected_reward);
    }
}

#[test]
fn clearing_a_campaign_wave_leaves_gold_unchanged() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.start_next_wave();
    game.update_waves(game.wave_queue.last().unwrap().at);
    assert!(game.wave_spawned_all);

    game.enemies.clear();
    let gold = game.gold;
    game.update_waves(0.1);

    assert_eq!(game.gold, gold);
    assert_eq!(game.wave, 1);
    game.update_waves(game.waves.intermission);
    assert_eq!(game.wave, 2);
    assert_eq!(game.gold, gold);
}

#[test]
fn workshop_supply_contracts_discount_both_tower_upgrades_and_their_refunds() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 10_000;
    for node in [0, 2, 3] {
        game.campaign
            .purchase_node_in(CampaignBuilding::Workshop, UpgradeTreeKind::Kingdom, node)
            .unwrap();
    }
    let kind = TowerKind::Archer;
    game.sel = TORDER.iter().position(|&tower| tower == kind).unwrap();
    let build_cost = kind.data().cost;

    for (second_contract, discount_pct) in [(false, 5), (true, 10)] {
        if second_contract {
            game.campaign
                .purchase_node_in(CampaignBuilding::Workshop, UpgradeTreeKind::Kingdom, 4)
                .unwrap();
        }
        game.start_level(0);
        assert_eq!(game.gold, 250); // Royal Commission adds 50 starting gold.
        let discounted = |cost: i32| (cost * (100 - discount_pct) + 50) / 100;
        let level_two_cost = discounted(kind.upgrade().cost);
        let level_three_cost = discounted(kind.upgrade_3().cost);
        game.gold = build_cost + level_two_cost + level_three_cost;
        let tile = (0..game.world.tw)
            .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
            .find(|&tile| game.buildable(tile, kind))
            .expect("a buildable tile");

        game.try_build(tile);
        assert_eq!(game.gold, level_two_cost + level_three_cost);
        game.open_tower_menu(tile);
        assert_eq!(
            game.tower_menu_labels()[0],
            format!("Upgrade  {level_two_cost}g")
        );
        game.upgrade_tower(tile);
        assert_eq!(game.gold, level_three_cost);
        assert_eq!(
            game.tower_menu_labels()[0],
            format!("Upgrade  {level_three_cost}g")
        );
        game.upgrade_tower(tile);
        assert_eq!(game.world.towers[&tile].level, 3);
        assert_eq!(game.gold, 0);
        game.sell(tile);
        assert_eq!(
            game.gold,
            (build_cost + level_two_cost + level_three_cost) / 2
        );
    }
}

#[test]
fn every_wave_can_be_scheduled_and_the_final_wave_ends_in_victory() {
    let mut game = Game::new(128, 43);
    game.auto = false;

    for expected_wave in 1..=game.waves.waves.len() {
        // The previous wave waits for the countdown; skipping launches it now.
        if !game.wave_active {
            game.start_next_wave();
        }
        assert_eq!(game.wave as usize, expected_wave);
        assert!(game.wave_active);
        assert!(!game.wave_queue.is_empty());

        game.update_waves(game.wave_queue.last().unwrap().at);
        assert_eq!(game.wave_queue_idx, game.wave_queue.len());
        assert!(!game.enemies.is_empty());
        assert!(!game.wave_active);
        assert!(game.wave_spawned_all);

        game.enemies.clear();
        game.update_waves(0.0);
    }

    assert_eq!(game.level_state, LevelState::Victory);
    assert_eq!(
        game.last_result.as_ref().unwrap().reward,
        super::FIRST_CLEAR_REWARD
    );
    assert!(!game.wave_active);
    assert!(!game.wave_spawned_all);
}

#[test]
fn replay_victory_updates_best_lives_without_paying_peasants() {
    let mut game = Game::new(80, 24);
    game.campaign.clear_level(0, crate::levels::LEVELS.len());
    game.campaign.record_best_lives(0, 1);
    game.campaign.currency = 15;
    game.begin_run(0);
    game.run_stat = super::RunStat::ButtonsPressed(0);
    use crate::input::{handle_event, Event};
    handle_event(&mut game, &Event::Key("right".into()));
    for (btn, press) in [(35, true), (64, true), (0, false), (0, true)] {
        handle_event(
            &mut game,
            &Event::Mouse {
                btn,
                press,
                col: 1,
                row: 1,
            },
        );
    }
    game.wave = game.waves.waves.len() as i32;
    game.start_next_wave();
    game.update_waves(120.0);
    game.enemies.clear();
    game.update_waves(0.0);
    assert_eq!(game.level_state, LevelState::Victory);
    assert_eq!(game.campaign.currency, 15);
    assert_eq!(i32::from(game.campaign.best_lives(0)), game.lives);
    assert_eq!(game.last_result.as_ref().unwrap().reward, 0);
    let mut screen = Screen::new(80, 24);
    game.draw_level_banner(&mut screen);
    assert!(screen_contains_text(&screen, "Buttons pressed: 2"));
    assert!(!screen_contains_text(&screen, "+0 peasants"));

    handle_event(&mut game, &Event::Key("enter".into()));
    assert_eq!(game.scene, Scene::Hub);
    let mut hub = Screen::new(80, 24);
    game.draw_kingdom_ui(&mut hub);
    assert!(screen_contains_text(
        &hub,
        "Last battle: Level 1 cleared  ·  Buttons pressed: 2"
    ));
    assert!(!screen_contains_text(&hub, "+0 peasants"));
}

#[test]
fn alternate_routes_carry_enemies_all_the_way_to_the_gate() {
    let mut game = Game::new(128, 43);
    game.start_level(1);
    game.auto = false;
    game.enemies.clear();
    game.world.towers.clear();
    game.defenders.clear();

    let route = game
        .world
        .route_index(1, 2)
        .expect("level 2 spawn 1 should offer a second route");
    assert_ne!(route, 0, "the chosen route should not be the first spawn's");

    game.spawn_enemy_on(EnemyKind::Rat, route, 1.0);
    let total = game.world.route_total(route);
    game.enemies[0].s = total - 0.5;
    let lives = game.lives;

    game.update(0.1);

    assert_eq!(
        game.lives,
        lives - EnemyKind::Rat.data().gate_damage,
        "an enemy on an alternate route should damage the gate"
    );
    assert!(game.discoveries.is_empty());
    assert!(game.enemies.is_empty());
}

#[test]
fn every_campaign_level_builds_valid_routes_and_waves() {
    assert_eq!(crate::levels::LEVELS.len(), 6);
    for (index, def) in crate::levels::LEVELS.iter().enumerate() {
        let world = crate::world::World::from_source(def.map_src, def.name)
            .unwrap_or_else(|error| panic!("level {} map: {error}", index + 1));
        let spawns = world.spawn_count();
        assert!(spawns >= 1, "level {} has no spawn points", index + 1);
        for spawn in 1..=spawns as u8 {
            assert!(
                world.route_count(spawn) >= 1,
                "level {} spawn {spawn} cannot reach the gate",
                index + 1
            );
        }

        let waves = crate::waves::WaveSet::parse(def.waves_src)
            .unwrap_or_else(|error| panic!("levels/level{}.waves: {error}", index + 1));
        assert!(!waves.waves.is_empty(), "level {} has no waves", index + 1);
        waves
            .validate_spawns(spawns)
            .unwrap_or_else(|error| panic!("levels/level{}.waves: {error}", index + 1));
        for (wave_index, wave) in waves.waves.iter().enumerate() {
            for group in &wave.groups {
                assert!(
                    world.route_index(group.spawn, group.path).is_some(),
                    "level {} wave {} '{}' asks for spawn={} path={}, but spawn {} has {} route(s)",
                    index + 1,
                    wave_index + 1,
                    wave.name,
                    group.spawn,
                    group.path,
                    group.spawn,
                    world.route_count(group.spawn)
                );
            }
        }
    }
}

#[test]
fn later_levels_have_multiple_spawns_and_bosses_finish_their_level() {
    for (index, def) in crate::levels::LEVELS.iter().enumerate().skip(1) {
        let world = crate::world::World::from_source(def.map_src, def.name).unwrap();
        assert!(
            world.spawn_count() >= 2,
            "level {} should use more than one spawn point",
            index + 1
        );
    }

    for (index, boss) in [
        (2, EnemyKind::Minotaur),
        (4, EnemyKind::Hydra),
        (5, EnemyKind::Lich),
    ] {
        let waves = crate::waves::WaveSet::parse(crate::levels::LEVELS[index].waves_src).unwrap();
        let final_wave = waves.waves.last().expect("a final wave");
        assert!(
            final_wave.groups.iter().any(|group| group.kind == boss),
            "level {} final wave '{}' should contain {:?}",
            index + 1,
            final_wave.name,
            boss
        );
        assert!(boss.is_boss());
    }
}

#[test]
fn campaign_victory_unlocks_the_next_level_and_waits_for_a_choice() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    // Pretend the opening level is already cleared, so the objective after
    // this victory is level 3 rather than the first uncleared level.
    game.campaign.clear_level(0, crate::levels::LEVELS.len());
    game.start_level(1);
    assert_eq!(game.level_index, 1);

    let currency = game.campaign.currency;
    for expected_wave in 1..=game.waves.waves.len() {
        if !game.wave_active {
            game.start_next_wave();
        }
        assert_eq!(game.wave as usize, expected_wave);
        game.update_waves(120.0);
        assert_eq!(game.wave_queue_idx, game.wave_queue.len());
        game.enemies.clear();
        game.update_waves(0.0);
    }

    assert_eq!(game.level_state, LevelState::Victory);
    assert_eq!(game.campaign.next_level, 2);
    assert!(game.campaign.level_cleared(1));
    assert_eq!(
        game.campaign.currency,
        currency + crate::game::FIRST_CLEAR_REWARD
    );
    assert_eq!(game.scene, Scene::Battle);
    assert!(game.last_result.is_some());

    // Victory no longer returns on a timer: the result panel waits for a choice.
    game.update(3.0);
    assert_eq!(game.scene, Scene::Battle);
    game.result_action(crate::game::ResultAction::Keep);
    assert_eq!(game.scene, Scene::Hub);
    assert_eq!(game.next_level_index(), Some(2));
}

#[test]
fn result_battles_advance_at_one_tenth_speed_and_keep_the_outcome() {
    for result in [LevelState::Victory, LevelState::Defeat] {
        let mut game = Game::new(80, 30);
        game.spawn(Some(EnemyKind::Rat));
        game.level_state = result;
        let lives = game.lives;
        let start = game.enemies[0].s;
        let t = game.t;
        game.update(0.1);
        assert!((game.t - t - 0.01).abs() < 0.00001);
        let slow_step = game.enemies[0].s - start;
        assert!(slow_step > 0.0);
        game.level_state = LevelState::Playing;
        let start = game.enemies[0].s;
        game.update(0.01);
        assert!((game.enemies[0].s - start - slow_step).abs() < 0.0001);
        game.level_state = result;
        game.enemies[0].s = game.world.total;
        game.update(0.1);
        assert_eq!((game.level_state, game.lives), (result, lives));
        assert!(game.enemies.is_empty());
    }
}

#[test]
fn the_gate_opens_the_war_map_and_never_launches_a_run_by_itself() {
    let mut game = Game::new(128, 43);
    game.open_kingdom();
    assert!(game.hub_gate_focused());

    game.activate_hub_focus();
    assert!(game.war_table_open());
    assert_eq!(game.scene, Scene::Hub);
    assert!(!game.has_live_run());

    // A locked row is selectable for its briefing, but the disabled primary
    // starts nothing and leaves the overlay open.
    game.war_table_set_selected(2);
    game.war_table_activate();
    assert!(!game.has_live_run());
    assert_eq!(game.scene, Scene::Hub);
    assert!(game.war_table.is_some());

    // The opening level is selectable, but only an explicit Begin starts it.
    game.war_table_set_selected(0);
    assert_eq!(game.scene, Scene::Hub);
    game.war_table_activate();
    assert_eq!(game.scene, Scene::Battle);
    assert_eq!(game.level_index, 0);
    assert!(game.is_preparing());
    assert!(!game.first_wave_ready);
}

#[test]
fn opening_the_war_map_from_a_battle_ends_the_live_run() {
    let mut game = Game::new(128, 43);
    game.campaign.clear_level(0, crate::levels::LEVELS.len());
    game.begin_run(0);
    assert!(game.has_live_run());

    game.open_war_table();
    assert_eq!(game.scene, Scene::Hub);
    assert!(!game.has_live_run());
    assert!(game.war_table_open());

    // The next available level is selected by default.
    assert_eq!(game.war_table.as_ref().map(|table| table.selected), Some(1));

    game.war_table_activate();
    assert_eq!(game.scene, Scene::Battle);
    assert_eq!(game.level_index, 1);
    assert!(game.is_preparing());
}

#[test]
fn prepare_phase_never_advances_the_first_wave_on_its_own() {
    let mut game = Game::new(128, 43);
    game.auto = true;
    game.begin_run(0);
    assert!(game.is_preparing());
    assert_eq!(game.wave, 1);

    // Even with auto-wave on, the first wave waits for the player.
    game.update(30.0);
    assert!(game.is_preparing());
    assert!(!game.wave_active);
    assert_eq!(game.wave, 1);

    game.start_next_wave();
    assert!(game.first_wave_ready);
    assert!(game.wave_active);
    assert!(!game.is_preparing());
}

#[test]
fn result_panel_actions_route_to_the_right_screen() {
    // Victory -> Next starts the next objective in Prepare.
    let mut game = Game::new(128, 43);
    game.campaign.clear_level(0, crate::levels::LEVELS.len());
    game.begin_run(0);
    game.level_state = LevelState::Victory;
    game.result_action(crate::game::ResultAction::Next);
    assert_eq!(game.scene, Scene::Battle);
    assert_eq!(game.level_index, 1);
    assert!(game.is_preparing());

    // Victory -> War Map leaves the finished run and opens the overlay.
    game.level_state = LevelState::Victory;
    game.result_action(crate::game::ResultAction::WarMap);
    assert_eq!(game.scene, Scene::Hub);
    assert!(game.war_table_open());

    // Defeat -> Try again reloads the same level in Prepare.
    game.close_war_table();
    game.begin_run(1);
    game.level_state = LevelState::Defeat;
    game.result_action(crate::game::ResultAction::Replay);
    assert_eq!(game.scene, Scene::Battle);
    assert_eq!(game.level_index, 1);
    assert!(game.is_preparing());
}

#[test]
fn completing_every_level_marks_the_campaign_done_and_reset_wipes_it() {
    let levels = crate::levels::LEVELS.len();
    let mut game = Game::new(128, 43);
    for index in 0..levels {
        game.campaign.clear_level(index, levels);
    }
    assert!(game.campaign.campaign_complete(levels));
    assert_eq!(game.next_level_index(), None);

    // Best lives only improve, never regress on a worse replay.
    game.campaign.record_best_lives(0, 14);
    game.campaign.record_best_lives(0, 9);
    assert_eq!(game.campaign.best_lives(0), 14);

    // Settings survive a reset; campaign state and the live run do not.
    game.campaign.currency = 321;
    game.show_enemy_hp = false;
    game.begin_run(2);
    game.reset_progress();
    assert!(game.campaign.currency == 0);
    assert!(!game.campaign.campaign_complete(levels));
    assert_eq!(game.next_level_index(), Some(0));
    assert_eq!(game.campaign.best_lives(0), 0);
    assert!(!game.show_enemy_hp);
    assert!(!game.has_live_run());
    assert_eq!(game.scene, Scene::Hub);
}

#[test]
fn restart_keeps_the_campaign_and_reloads_the_same_level() {
    let mut game = Game::new(128, 43);
    game.start_level(3);
    game.campaign.currency = 77;
    game.campaign.next_level = 3;

    game.restart_level();

    assert_eq!(game.level_index, 3);
    assert_eq!(game.campaign.currency, 77);
    assert_eq!(game.campaign.next_level, 3);
    assert!(game.waves.waves.len() > 1);
}

#[test]
fn spawned_enemies_always_use_base_hp_from_data() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();

    for &kind in ORDER {
        game.spawn(Some(kind));
    }

    assert!(game
        .enemies
        .iter()
        .all(|enemy| { enemy.hp == enemy.kind.data().hp && enemy.maxhp == enemy.kind.data().hp }));
}

#[test]
fn regular_boar_is_weaker_than_the_erymanthian_boar() {
    let regular = EnemyKind::Boar.data();
    let legendary = EnemyKind::ErymanthianBoar.data();
    assert!(regular.hp < legendary.hp);
    assert!(regular.attack < legendary.attack);
    assert!(regular.bounty < legendary.bounty);
}

#[test]
fn erymanthian_boar_charges_fifty_percent_faster_below_a_third_health() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.world.towers.clear();
    game.defenders.clear();
    game.enemies.clear();
    game.spawn(Some(EnemyKind::ErymanthianBoar));
    let maxhp = game.enemies[0].maxhp;

    assert_eq!(game.enemies[0].speed_multiplier(), 1.0);
    game.enemies[0].hp = maxhp * ERYMANTHIAN_BOAR_ENRAGE_HP_FRACTION;
    assert_eq!(game.enemies[0].speed_multiplier(), 1.0);
    game.enemies[0].hp = maxhp * ERYMANTHIAN_BOAR_ENRAGE_HP_FRACTION - 0.1;
    assert_eq!(
        game.enemies[0].speed_multiplier(),
        ERYMANTHIAN_BOAR_ENRAGE_SPEED_MULT
    );

    game.enemies[0].s = 0.0;
    game.enemies[0].hp = maxhp;
    let healthy_start = game.enemies[0].s;
    game.update(0.1);
    let healthy_step = game.enemies[0].s - healthy_start;

    game.enemies[0].s = 0.0;
    game.enemies[0].hp = maxhp * 0.2;
    let wounded_start = game.enemies[0].s;
    game.update(0.1);
    let wounded_step = game.enemies[0].s - wounded_start;

    assert!(
        (wounded_step - healthy_step * ERYMANTHIAN_BOAR_ENRAGE_SPEED_MULT).abs() < 1e-3,
        "wounded step {wounded_step} should be 1.5x healthy step {healthy_step}"
    );
}

#[test]
fn brown_bear_is_a_tough_ground_enemy() {
    let bear = EnemyKind::BrownBear.data();
    assert!(bear.hp > EnemyKind::Boar.data().hp);
    assert!(bear.hp < EnemyKind::ErymanthianBoar.data().hp);
    assert_eq!(bear.fly, 0.0);
}

fn bear_test_game() -> Game {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.world.towers.clear();
    game.defenders.clear();
    game.enemies.clear();
    game.spawn(Some(EnemyKind::BrownBear));
    game
}

#[test]
fn brown_bear_sleeps_for_five_seconds_every_fifteen() {
    let mut game = bear_test_game();
    let bear = &game.enemies[0];
    assert!(!bear.sleeping);
    assert_eq!(bear.sleep_timer, BEAR_SLEEP_INTERVAL);

    game.enemies[0].sleep_timer = 0.01;
    game.update(0.02);
    assert!(game.enemies[0].sleeping);
    assert_eq!(game.enemies[0].sleep_timer, BEAR_SLEEP_DURATION);

    let slept_at = game.enemies[0].s;
    game.update(4.9);
    assert!(game.enemies[0].sleeping);
    assert_eq!(game.enemies[0].s, slept_at);

    game.update(0.2);
    assert!(!game.enemies[0].sleeping);
    assert_eq!(game.enemies[0].sleep_timer, BEAR_SLEEP_INTERVAL);
    assert!(game.enemies[0].s > slept_at);
}

#[test]
fn sleeping_brown_bear_takes_half_damage() {
    let mut game = bear_test_game();
    game.enemies[0].sleeping = true;
    game.enemies[0].sleep_timer = BEAR_SLEEP_DURATION;
    let before = game.enemies[0].hp;
    let armor = EnemyKind::BrownBear.data().armor;

    game.hit_enemy(0, 20, 0.0);

    assert_eq!(
        game.enemies[0].hp,
        before - 20.0 * (1.0 - armor) * BEAR_SLEEP_DAMAGE_MULT
    );

    game.enemies[0].sleeping = false;
    let before_awake = game.enemies[0].hp;
    game.hit_enemy(0, 20, 0.0);
    assert_eq!(game.enemies[0].hp, before_awake - 20.0 * (1.0 - armor));
}

#[test]
fn sleeping_brown_bear_emits_z_labels_and_stops_attacking() {
    let mut game = bear_test_game();
    game.enemies[0].sleep_timer = 0.01;
    game.update(0.02);

    assert_eq!(
        game.floats.iter().filter(|label| label.text == "z").count(),
        3
    );

    game.camera = (0, 0);
    game.layout(128, 43);
    let mut screen = Screen::new(128, 43);
    let mut scene_screen = Screen::new_scaled(128, 43, 2);
    let mut sprites = load_all();
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(screen.tx.values().any(|cell| cell.ch == 'z'));

    let (bear_x, bear_y) = (game.enemies[0].x, game.enemies[0].y);
    game.defenders.push(super::Defender {
        barracks: (0, 0),
        slot: 0,
        x: bear_x,
        y: bear_y,
        hp: DEFENDER_HP,
        max_hp: DEFENDER_HP,
        cd: 0.0,
        anim: 0.0,
        flip: false,
        spawn_time: 0.0,
        attack_timer: 0.0,
        block_timer: 0.0,
        cheer_timer: 0.0,
        rest_timer: 0.0,
        was_engaged: false,
        last_target: None,
    });
    game.enemies[0].attack_cd = 0.0;
    let defender_hp = game.defenders[0].hp;

    game.update_defender_combat(0.1);

    assert_eq!(game.defenders[0].hp, defender_hp);
}

#[test]
fn opening_strike_doubles_the_first_hit_against_each_new_enemy() {
    let mut game = Game::new(128, 43);
    let training_camp = CampaignBuilding::TrainingCamp;
    let tree = upgrade_tree(training_camp);
    let opening_strike = tree
        .nodes
        .iter()
        .position(|node| node.name == "Opening Strike")
        .unwrap();
    game.campaign.currency = 100;
    for node in [
        0,
        tree.nodes[opening_strike].parent.unwrap(),
        opening_strike,
    ] {
        game.campaign.purchase_node(training_camp, node).unwrap();
    }
    game.start_level(0);
    game.defenders.push(super::Defender {
        barracks: (0, 0),
        slot: 0,
        x: 80.0,
        y: 78.0,
        hp: DEFENDER_HP,
        max_hp: DEFENDER_HP,
        cd: 0.0,
        anim: 0.0,
        flip: false,
        spawn_time: 0.0,
        attack_timer: 0.0,
        block_timer: 0.0,
        cheer_timer: 0.0,
        rest_timer: 0.0,
        was_engaged: false,
        last_target: None,
    });

    let spawn = |game: &mut Game, seed: u64| {
        game.enemies.clear();
        let mut enemy = super::Enemy::new(EnemyKind::Troll, 20.0, seed);
        enemy.x = 80.0;
        enemy.y = 80.0;
        game.enemies.push(enemy);
    };
    let armor = EnemyKind::Troll.data().armor;
    let expected_first = (super::DEFENDER_DAMAGE as f32 * 2.0) * (1.0 - armor);
    let expected_second = super::DEFENDER_DAMAGE as f32 * (1.0 - armor);

    spawn(&mut game, 1);
    let before = game.enemies[0].hp;
    game.update_defender_combat(0.05);
    let first = before - game.enemies[0].hp;
    assert!(
        (first - expected_first).abs() < 1e-3,
        "first hit {first}, expected {expected_first}"
    );

    // The same foe does not trigger the opening strike twice.
    game.defenders[0].cd = 0.0;
    let before = game.enemies[0].hp;
    game.update_defender_combat(0.05);
    let second = before - game.enemies[0].hp;
    assert!(
        (second - expected_second).abs() < 1e-3,
        "second hit {second}, expected {expected_second}"
    );

    // A fresh foe is a new opening.
    spawn(&mut game, 2);
    game.defenders[0].cd = 0.0;
    let before = game.enemies[0].hp;
    game.update_defender_combat(0.05);
    let fresh = before - game.enemies[0].hp;
    assert!(
        (fresh - expected_first).abs() < 1e-3,
        "fresh foe hit {fresh}, expected {expected_first}"
    );
}

#[test]
fn tower_shadow_is_steady_and_clears_after_removal() {
    let mut game = game_with_origin_camera(128, 43);
    let tile = (6, 6);
    game.cloud.clear();
    game.world.decor.clear();
    game.world.ponds.clear();
    let mut screen = Screen::new_scaled(128, 43, 2);
    let mut sprites = load_all();
    let x = (game.ox + tile.0 * crate::data::TILE + 10) / 2;
    let y = (game.oy + (tile.1 + 1) * crate::data::TILE) / 2;
    let index = y as usize * screen.pw + x as usize;
    game.draw_battle(&mut screen, &mut sprites);
    let ground = screen.cur[index];
    game.world
        .towers
        .insert(tile, super::Tower::new(TowerKind::Archer, tile));
    game.draw_battle(&mut screen, &mut sprites);
    let shadow = screen.cur[index];
    assert!(shadow < ground);
    game.t += 1.0;
    game.draw_battle(&mut screen, &mut sprites);
    assert_eq!(screen.cur[index], shadow);
    game.world.towers.remove(&tile);
    game.draw_battle(&mut screen, &mut sprites);
    assert_eq!(screen.cur[index], ground);
}

#[test]
fn cloud_shadows_are_distributed_across_the_map() {
    let game = Game::new(128, 43);

    assert_eq!(game.cloud.len(), 6);
    assert!(game.cloud.iter().any(|&(x, _, _)| x < 0.0));
    assert!(game
        .cloud
        .iter()
        .any(|&(x, _, _)| x > game.world.pw as f32 * 0.7));
}

#[test]
fn cloud_shadows_drift_and_wrap_in_the_hub() {
    let mut game = Game::new(128, 43);
    game.open_kingdom();
    game.cloud = vec![(20.0, 30.0, 0.5), (game.world.pw as f32 + 40.0, 60.0, 1.0)];

    game.update(1.0);

    assert_eq!(game.cloud, [(21.75, 30.0, 0.5), (-40.0, 60.0, 1.0)]);
}

#[test]
fn hub_cloud_shadows_pass_behind_the_keep() {
    let (cols, rows) = (180, 60);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    let x = 29 * TILE + 56;
    let base = 17 * TILE;
    game.camera = (x - cols as i32, base - rows as i32 * 2);
    game.layout(cols, rows);
    game.night = false;
    game.cloud.clear();
    let mut sprites = load_all();
    let mut frame = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut frame, &mut sprites);
    let clear = frame.cur.clone();

    game.cloud.push((x as f32, (base - 8) as f32, 2.0));
    game.draw_battle(&mut frame, &mut sprites);
    let index = |y| ((game.oy + y) / 2) as usize * frame.pw + ((game.ox + x) / 2) as usize;
    let doorway = index(base - 20);
    let ground = index(base + 4);
    assert_eq!(frame.cur[doorway], clear[doorway]);
    assert_ne!(frame.cur[ground], clear[ground]);
}

#[test]
fn cloud_shadows_darken_towers_and_scenery() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let tile = (6, 6);
    game.world.towers.clear();
    game.world
        .towers
        .insert(tile, super::Tower::new(TowerKind::Archer, tile));
    let (tx, ty, kind) = (tile.0, tile.1, TowerKind::Archer);
    let sprites = load_all();
    let sprite = &sprites[kind.sprite_name()];
    let (spw, sph) = (sprite.w, sprite.h);
    let scale = 2i32;
    let x0 = game.ox + tx * crate::data::TILE + (crate::data::TILE - spw * scale) / 2;
    let y0 = game.oy + ty * crate::data::TILE + 15 - sph * scale + 1;
    let draw_x = x0 / scale;
    let draw_y = y0 / scale;

    // Centre a cloud on the tower's visual centre.
    let cloud_x = x0 + spw - game.ox;
    let cloud_y = y0 + sph - game.oy;
    game.cloud = vec![(cloud_x as f32, cloud_y as f32, 1.5)];

    let mut sprites = load_all();
    let mut shaded = Screen::new_scaled(cols, rows, scale);
    game.draw_battle(&mut shaded, &mut sprites);

    game.cloud.clear();
    let mut plain = Screen::new_scaled(cols, rows, scale);
    game.draw_battle(&mut plain, &mut sprites);

    let mut changed = 0;
    for y in draw_y..draw_y + sph {
        for x in draw_x..draw_x + spw {
            let index = y as usize * shaded.pw + x as usize;
            if shaded.cur[index] != plain.cur[index] {
                changed += 1;
            }
        }
    }

    assert!(
        changed > 0,
        "cloud shadows must shade towers after the world layer is drawn"
    );
}

#[test]
fn killing_enemy_spawns_and_cleans_up_blood_and_viscera() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.spawn(Some(EnemyKind::Wolf));
    game.kill_enemy(0);

    assert!(!game.enemies[0].alive);
    assert!(!game.blood_splats.is_empty());
    assert!(!game.organs.is_empty());
    assert!(game.parts.len() >= 22);

    let initial_splats = game.blood_splats.len();
    for _ in 0..30 {
        game.update_gore(0.1);
    }
    assert!(game.organs.iter().any(|organ| organ.landed));
    assert!(game.blood_splats.len() > initial_splats);

    game.update_gore(1.9);
    assert!(!game.blood_splats.is_empty());
    assert!(!game.organs.is_empty());

    game.update_gore(0.1);

    assert!(game.blood_splats.is_empty());
    assert!(game.organs.is_empty());
}

#[test]
fn courtyard_death_halves_blood_particles_and_spread() {
    let mut game = Game::new(80, 30);
    let kind = Some(EnemyKind::Wolf);
    game.spawn_gore(kind, 40.0, 80.0, 82.0, 1.0);
    let full_count = game.parts.len();
    let (vx, vy) = (game.parts[0].vx, game.parts[0].vy);
    let splats = game.blood_splats.len();
    game.parts.clear();
    game.organs.clear();
    game.blood_splats.clear();
    game.spawn_gore(kind, 40.0, 80.0, 82.0, 0.5);
    assert_eq!(game.parts.len() * 2, full_count);
    assert_eq!(game.blood_splats.len() * 2, splats);
    assert_eq!((game.parts[0].vx, game.parts[0].vy), (vx * 0.5, vy * 0.5));
    assert!(game
        .parts
        .iter()
        .all(|p| p.vertical_bounds == Some((76.0, 84.0))));
}

#[test]
fn gore_drips_stop_during_the_final_second() {
    let mut game = Game::new(128, 43);
    game.spawn(Some(EnemyKind::Wolf));
    game.kill_enemy(0);
    game.blood_splats.clear();
    game.organs.truncate(1);

    let organ = &mut game.organs[0];
    organ.landed = true;
    organ.life = 1.25;
    organ.drip_timer = 0.125;

    game.update_gore(0.125);
    assert_eq!(game.blood_splats.len(), 1, "drip with 1.125 seconds left");

    game.organs[0].drip_timer = 0.125;
    game.update_gore(0.125);
    assert_eq!(game.blood_splats.len(), 1, "no drip with one second left");

    game.organs[0].drip_timer = 0.125;
    game.update_gore(0.125);
    assert_eq!(game.blood_splats.len(), 1, "no drip below one second");
}

#[test]
fn erymanthian_boar_drops_twice_the_regular_boars_gore() {
    let regular = EnemyKind::Boar.data();
    let erymanthian = EnemyKind::ErymanthianBoar.data();
    assert_eq!(erymanthian.gore_amount, regular.gore_amount * 2.0);

    let mut regular_game = Game::new(128, 43);
    regular_game.auto = false;
    regular_game.spawn(Some(EnemyKind::Boar));
    regular_game.kill_enemy(0);

    let mut erymanthian_game = Game::new(128, 43);
    erymanthian_game.auto = false;
    erymanthian_game.spawn(Some(EnemyKind::ErymanthianBoar));
    erymanthian_game.kill_enemy(0);

    assert_eq!(erymanthian_game.parts.len(), regular_game.parts.len() * 2);
    assert_eq!(
        erymanthian_game.blood_splats.len(),
        regular_game.blood_splats.len() * 2
    );
    assert_eq!(erymanthian_game.organs.len(), regular_game.organs.len() * 2);
}

#[test]
fn draugr_gore_includes_skin_toned_greens() {
    let green_gore = [0x4e603d, 0x6f7845, 0x64764b, 0x818b55, 0x9da675];
    let draugr_blood = blood_palette(EnemyKind::Draugr);
    assert!(green_gore.iter().any(|color| draugr_blood.contains(color)));
    assert!(green_gore
        .iter()
        .any(|color| BLOOD_NECROTIC_COLS.contains(color)));

    for organ in [
        OrganKind::Heart,
        OrganKind::Eyeball,
        OrganKind::RibBone,
        OrganKind::Intestines,
        OrganKind::MeatChunk,
        OrganKind::VisceraBlob,
        OrganKind::SpineShard,
    ] {
        assert!(organ
            .pixels(EnemyKind::Draugr)
            .iter()
            .any(|(_, _, color)| green_gore.contains(color)));
    }
}

#[test]
fn taking_damage_emits_a_small_close_blood_puff() {
    let mut game = Game::new(128, 43);
    game.spawn(Some(EnemyKind::Wolf));
    let initial_hp = game.enemies[0].hp;

    // Full armor penetration keeps the wolf's armour out of this puff test.
    game.hit_enemy(0, 1, 1.0);

    assert_eq!(game.enemies[0].hp, initial_hp - 1.0);
    assert_eq!(game.parts.len(), 3);
    assert!(game.parts.iter().all(|particle| {
        particle.vx.abs() <= 8.0
            && particle.vy.abs() <= 9.0
            && particle.life <= 0.4
            && particle.size == 1
            && particle.cols == blood_palette(EnemyKind::Wolf)
    }));
}

#[test]
fn death_particles_and_organs_stay_within_eight_pixels_of_death_height() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.spawn(Some(EnemyKind::Wolf));
    game.enemies[0].x = 40.0;
    game.enemies[0].y = 120.0;
    let death_y = game.enemies[0].aim().1;
    game.kill_enemy(0);

    assert!(game
        .parts
        .iter()
        .filter(|particle| particle.vertical_bounds.is_some())
        .all(|particle| particle.vx.abs() <= 42.0 * 0.6));
    assert!(game.organs.iter().all(|organ| organ.vx.abs() <= 58.0 * 0.6));
    assert!(game
        .blood_splats
        .iter()
        .all(|splat| (splat.x - 40).abs() <= 11));

    for _ in 0..20 {
        game.update(0.1);
        assert!(game
            .parts
            .iter()
            .all(|particle| match particle.vertical_bounds {
                Some((min_y, max_y)) => {
                    min_y == death_y - 8.0
                        && max_y == death_y + 8.0
                        && (min_y..=max_y).contains(&particle.y)
                }
                None => true,
            }));
        assert!(game
            .organs
            .iter()
            .all(|organ| (death_y - 8.0..=death_y + 8.0).contains(&organ.y)));
    }
}

#[test]
fn gore_dissolves_in_stable_pixel_steps() {
    assert!(gore_pixel_visible(3, 5, 0x900812, 0.0));
    assert!(!gore_pixel_visible(3, 5, 0x900812, 1.0));
    assert_eq!(
        gore_pixel_visible(3, 5, 0x900812, 0.5),
        gore_pixel_visible(3, 5, 0x900812, 0.5)
    );
    let visible = (0..100)
        .filter(|&x| gore_pixel_visible(x, 0, 0x900812, 0.5))
        .count();
    assert!((1..99).contains(&visible));
}

#[test]
fn armor_absorbs_damage_and_penetration_ignores_half_of_it() {
    let mut game = Game::new(128, 43);
    game.enemies.clear();
    game.spawn(Some(EnemyKind::Troll));
    let armor = EnemyKind::Troll.data().armor;
    assert!(armor > 0.0);

    let full_hp = game.enemies[0].maxhp;
    game.enemies[0].hp = full_hp;
    game.hit_enemy(0, 40, 0.0);
    assert_eq!(game.enemies[0].hp, full_hp - 40.0 * (1.0 - armor));

    game.enemies[0].hp = full_hp;
    game.hit_enemy(0, 40, 0.5);
    assert_eq!(game.enemies[0].hp, full_hp - 40.0 * (1.0 - armor * 0.5));

    game.enemies[0].hp = full_hp;
    game.hit_enemy(0, 40, 1.0);
    assert_eq!(game.enemies[0].hp, full_hp - 40.0);
}

#[test]
fn only_catapult_and_chapel_ignore_half_of_enemy_armor() {
    assert_eq!(TowerKind::Catapult.data().armor_pen, 0.5);
    assert_eq!(TowerKind::Chapel.data().armor_pen, 0.5);
    assert_eq!(TowerKind::Archer.data().armor_pen, 0.0);
    assert_eq!(TowerKind::Barracks.data().armor_pen, 0.0);
}

#[test]
fn enemy_damage_flash_is_seventy_five_percent_dark_bloody_red() {
    let original = 0xffffff;
    let expected = mix_colors(original, 0x68222a, 0.75);
    assert_eq!(enemy_damage_tint(original), expected);
    assert!(expected < original);
    assert!(expected >> 16 > (expected >> 8 & 0xff));
}

#[test]
fn enemy_health_tint_scales_from_zero_to_twenty_percent() {
    let original = 0xffffff;
    assert_eq!(enemy_health_tint(original, 1.0), original);
    assert_eq!(
        enemy_health_tint(original, 0.5),
        mix_colors(original, 0x68222a, 0.2)
    );
    assert_eq!(
        enemy_health_tint(original, 0.0),
        mix_colors(original, 0x68222a, 0.4)
    );
}

#[test]
fn tower_range_is_elliptical_with_a_squashed_vertical_radius() {
    assert!(in_tower_range(100.0, 0.0, 100.0));
    assert!(in_tower_range(0.0, 100.0 * GROUND_VERTICAL_RATIO, 100.0));
    assert!(!in_tower_range(
        0.0,
        100.0 * GROUND_VERTICAL_RATIO + 1.0,
        100.0
    ));
    assert!(!in_tower_range(80.0, 60.0, 100.0));
    assert_eq!(GROUND_VERTICAL_RATIO, 0.8);
}

#[test]
fn chapel_prioritizes_in_range_flying_enemies() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    let chapel = (0, 0);
    game.world
        .towers
        .insert(chapel, super::Tower::new(TowerKind::Chapel, chapel));
    let (target_x, target_y, _) = game.world.pos_at(40.0);
    let tower = game.world.towers.get_mut(&chapel).unwrap();
    tower.cx = target_x as i32;
    tower.cy = target_y as i32;
    tower.cd = 0.0;

    let mut ground = super::Enemy::new(EnemyKind::Wolf, 1.0, 1);
    ground.s = 40.0;
    let mut flying = super::Enemy::new(EnemyKind::Harpy, 1.0, 2);
    flying.s = 40.0;
    game.enemies.extend([ground, flying]);

    game.update(0.0);

    let harpy_damage = (TowerKind::Chapel.data().dmg as f32 * 1.33).round()
        * (1.0 - EnemyKind::Harpy.data().armor * 0.5);

    assert_eq!(game.enemies[0].hp, game.enemies[0].maxhp);
    assert_eq!(game.enemies[1].hp, game.enemies[1].maxhp - harpy_damage);
}

#[test]
fn chapel_deals_thirty_three_percent_more_damage_to_flyers() {
    let mut game = Game::new(128, 43);
    let chapel = (0, 0);
    game.world
        .towers
        .insert(chapel, super::Tower::new(TowerKind::Chapel, chapel));
    for kind in [EnemyKind::Wolf, EnemyKind::Harpy, EnemyKind::Banshee] {
        let mut enemy = super::Enemy::new(kind, 10.0, 1);
        enemy.x = 80.0;
        enemy.y = 80.0;
        let initial_hp = enemy.hp;
        game.enemies.clear();
        game.enemies.push(enemy);

        game.fire_at(chapel, 0);

        let base = TowerKind::Chapel.data().dmg as f32;
        let (raw_damage, armor) = match kind {
            EnemyKind::Wolf => (base, EnemyKind::Wolf.data().armor),
            EnemyKind::Harpy => ((base * 1.33).round(), EnemyKind::Harpy.data().armor),
            EnemyKind::Banshee => ((base * 1.33).round(), EnemyKind::Banshee.data().armor),
            _ => unreachable!(),
        };
        // The chapel ignores half of the target's armor.
        let expected_damage = raw_damage * (1.0 - armor * 0.5);
        let dealt = initial_hp - game.enemies[0].hp;
        assert!(
            (dealt - expected_damage).abs() < 1e-3,
            "{kind:?}: dealt {dealt}, expected {expected_damage}"
        );
    }
}

#[test]
fn chapel_judgement_scales_damage_with_target_armor() {
    let mut game = Game::new(128, 43);
    let chapel = (0, 0);
    let mut tower = super::Tower::new(TowerKind::Chapel, chapel);
    tower.campaign.armor_damage_pct = 0.5;
    game.world.towers.insert(chapel, tower);

    let mut dealt = Vec::new();
    for kind in [EnemyKind::Wolf, EnemyKind::Troll] {
        let mut enemy = super::Enemy::new(kind, 20.0, 1);
        enemy.x = 80.0;
        enemy.y = 80.0;
        let initial_hp = enemy.hp;
        game.enemies.clear();
        game.enemies.push(enemy);

        game.fire_at(chapel, 0);

        let base = TowerKind::Chapel.data().dmg as f32;
        let armor = kind.data().armor;
        let raw = (base * (1.0 + 0.5 * armor)).round();
        let expected = raw * (1.0 - armor * 0.5);
        let applied = initial_hp - game.enemies[0].hp;
        assert!(
            (applied - expected).abs() < 1e-3,
            "{kind:?}: dealt {applied}, expected {expected}"
        );
        dealt.push(applied);
    }

    // The bonus softens armor, but thick hide still turns aside more than
    // light fur: high-armor enemies stay tougher against the chapel.
    assert!(
        dealt[1] < dealt[0],
        "troll {dealt:?} should still beat wolf"
    );
}

#[test]
fn chapel_slow_uses_five_percent_for_bosses() {
    let mut game = Game::new(128, 43);
    let chapel = (0, 0);
    let mut tower = super::Tower::new(TowerKind::Chapel, chapel);
    tower.campaign.slow_pct = 0.20;
    tower.campaign.slow_boss_pct = 0.05;
    tower.campaign.slow_secs = 5.0;
    game.world.towers.insert(chapel, tower);

    for (kind, expected) in [(EnemyKind::Wolf, 0.20), (EnemyKind::Minotaur, 0.05)] {
        let mut enemy = super::Enemy::new(kind, 20.0, 1);
        enemy.x = 80.0;
        enemy.y = 80.0;
        game.enemies.clear();
        game.enemies.push(enemy);

        game.fire_at(chapel, 0);

        assert!(
            (game.enemies[0].slow_pct - expected).abs() < 1e-4,
            "{kind:?}"
        );
        assert!((game.enemies[0].slow_timer - 5.0).abs() < 1e-4, "{kind:?}");
    }
}

#[test]
fn chapel_slow_expires_and_restores_speed() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    let mut enemy = super::Enemy::new(EnemyKind::Wolf, 1.0, 1);
    enemy.slow_pct = 0.20;
    enemy.slow_timer = 0.1;
    game.enemies.push(enemy);
    let before = game.enemies[0].s;

    game.update(0.2);

    assert_eq!(game.enemies[0].slow_pct, 0.0);
    assert_eq!(game.enemies[0].slow_timer, 0.0);
    assert!(game.enemies[0].s > before);
}

#[test]
fn gate_ward_opens_two_courtyard_tower_slots() {
    let mut game = Game::new(128, 43);
    game.gold = 10_000;
    let tiles: Vec<_> = game.world.courtyard.iter().copied().collect();
    assert!(tiles.len() >= 4, "level 1 needs courtyard tiles");
    let archer = TORDER.iter().position(|k| *k == TowerKind::Archer).unwrap();
    let barracks = TORDER
        .iter()
        .position(|k| *k == TowerKind::Barracks)
        .unwrap();
    game.sel = archer;

    // Courtyard ground stays closed until Gate Ward is owned.
    game.try_build(tiles[0]);
    assert!(game.world.towers.is_empty());

    game.campaign_bonuses.kingdom.courtyard_tower_pct = 0.60;
    game.try_build(tiles[0]);
    let tower = game.world.towers.get(&tiles[0]).expect("first gate tower");
    assert!((tower.courtyard_mult - 1.6).abs() < 1e-4);
    assert_eq!(tower.damage(), 10); // 6 base * 1.6 = 9.6 -> 10
    assert!((tower.range_px() - 68.0 * 1.6).abs() < 1e-3);

    game.try_build(tiles[1]);
    assert_eq!(game.world.towers.len(), 2);

    // The two slots are a hard cap.
    game.try_build(tiles[2]);
    assert_eq!(game.world.towers.len(), 2);

    // Barracks are never allowed behind the gate.
    game.sel = barracks;
    game.try_build(tiles[3]);
    assert!(!game.world.towers.contains_key(&tiles[3]));

    // Blessed Walls stacks with Gate Ward for x2.0.
    let mut blessed = Game::new(128, 43);
    blessed.gold = 10_000;
    blessed.sel = archer;
    blessed.campaign_bonuses.kingdom.courtyard_tower_pct = 1.0;
    let tile = *blessed.world.courtyard.iter().next().unwrap();
    blessed.try_build(tile);
    let tower = blessed.world.towers.get(&tile).expect("blessed gate tower");
    assert!((tower.courtyard_mult - 2.0).abs() < 1e-4);
    assert_eq!(tower.damage(), 12);
    assert!((tower.range_px() - 68.0 * 2.0).abs() < 1e-3);
}

#[test]
fn spawned_enemies_are_offset_perpendicular_to_the_road() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    for _ in 0..8 {
        game.spawn(Some(EnemyKind::Wolf));
    }

    assert!(game
        .enemies
        .iter()
        .all(|enemy| (-1.0..2.0).contains(&enemy.path_lateral)));
    assert!(game
        .enemies
        .iter()
        .any(|enemy| (enemy.path_lateral - game.enemies[0].path_lateral).abs() > f32::EPSILON));

    game.update(0.1);

    assert!(game.enemies.iter().all(|enemy| {
        let (x, y, _) = game.world.pos_at_offset(enemy.s, enemy.path_lateral);
        (enemy.x - x).abs() < f32::EPSILON && (enemy.y - y).abs() < f32::EPSILON
    }));
}

#[test]
fn rat_hoards_fan_out_across_the_road_and_drift_at_different_speeds() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    for _ in 0..40 {
        game.spawn(Some(EnemyKind::Rat));
    }

    let laterals: Vec<_> = game
        .enemies
        .iter()
        .map(|enemy| enemy.path_lateral)
        .collect();
    let min_lateral = laterals.iter().copied().fold(f32::MAX, f32::min);
    let max_lateral = laterals.iter().copied().fold(f32::MIN, f32::max);
    assert!(min_lateral >= -6.0 && max_lateral <= 6.0);
    assert!(
        max_lateral - min_lateral > 8.0,
        "rats should fill the width of the road"
    );

    let mut speeds: Vec<_> = game.enemies.iter().map(|enemy| enemy.speed_scale).collect();
    speeds.sort_by(f32::total_cmp);
    speeds.dedup_by(|a, b| (*a - *b).abs() < f32::EPSILON);
    assert!(speeds.len() > 4, "rats should drift at different speeds");

    game.update(0.1);

    assert!(game.enemies.iter().all(|enemy| {
        let (x, y, _) = game.world.pos_at_offset(enemy.s, enemy.path_lateral);
        (enemy.x - x).abs() < f32::EPSILON && (enemy.y - y).abs() < f32::EPSILON
    }));
}

#[test]
fn cached_sprite_blit_matches_tuple_blit() {
    let pixels = [
        Px {
            x: 0,
            y: 0,
            c: 0x123456,
        },
        Px {
            x: 2,
            y: 1,
            c: 0xabcdef,
        },
        Px {
            x: 4,
            y: 3,
            c: 0x654321,
        },
    ];
    let tuples: Vec<_> = pixels
        .iter()
        .map(|pixel| (pixel.x, pixel.y, pixel.c))
        .collect();
    let clip = Clip {
        x0: 2,
        y0: 2,
        x1: 14,
        y1: 12,
    };

    for dither in [false, true] {
        let mut cached = Screen::new_scaled(10, 8, 2);
        let mut reference = Screen::new_scaled(10, 8, 2);
        blit_sprite_pixels(&mut cached, &pixels, 2, 2, clip, dither, |color| color);
        crate::gfx::blit(&mut reference, &tuples, 2, 2, clip, dither);
        assert_eq!(cached.cur, reference.cur);
    }
}

#[test]
fn sprite_blits_floor_negative_odd_anchors_at_the_viewport_edge() {
    let clip = Clip {
        x0: 0,
        y0: 0,
        x1: 8,
        y1: 8,
    };
    let pixels = [Px {
        x: 1,
        y: 1,
        c: 0xffffff,
    }];

    // Anchor (-1, -1) puts the pixel at logical (1, 1), which is output cell
    // (0, 0). Truncating division would shift it to (1, 1) instead.
    let mut screen = Screen::new_scaled(4, 4, 2);
    blit_sprite_pixels(&mut screen, &pixels, -1, -1, clip, false, |color| color);
    assert_eq!(screen.cur[0], 0xffffff);
    assert_eq!(screen.cur[1], 0);

    let mut blended = Screen::new_scaled(4, 4, 2);
    blit_sprite_pixels_blended(&mut blended, &pixels, -1, -1, clip, 1.0, |color| color);
    assert_eq!(blended.cur[0], 0xffffff);
    assert_eq!(blended.cur[1], 0);

    let mut reference = Screen::new_scaled(4, 4, 2);
    crate::gfx::blit(&mut reference, &[(1, 1, 0xffffff)], -1, -1, clip, false);
    assert_eq!(reference.cur[0], 0xffffff);
    assert_eq!(reference.cur[1], 0);
}

#[test]
fn placement_ghost_blends_sprite_at_half_opacity() {
    let mut screen = Screen::new_scaled(4, 4, 2);
    screen.cur.fill(0x102030);
    let clip = Clip::full(8, 8);
    let pixels = [Px {
        x: 1,
        y: 1,
        c: 0xffffff,
    }];

    blit_sprite_pixels_blended(&mut screen, &pixels, 0, 0, clip, GHOST_OPACITY, |color| {
        color
    });

    let expected = mix_colors(0x102030, 0xffffff, GHOST_OPACITY);
    assert_eq!(screen.cur[screen.pw + 1], expected);
}

#[test]
fn tower_and_placement_preview_align_at_odd_camera_offsets() {
    let mut game = game_with_origin_camera(128, 43);
    let kind = TowerKind::Archer;
    game.sel = TORDER
        .iter()
        .position(|&candidate| candidate == kind)
        .unwrap();
    let tile = (2..10)
        .flat_map(|x| (2..8).map(move |y| (x, y)))
        .find(|&tile| game.buildable(tile, kind))
        .expect("visible buildable tile");
    game.cursor = tile;
    game.range_hold = 0.0;
    let mut sprites = load_all();
    let mut aligned = Screen::new_scaled(128, 43, 2);
    let mut unaligned = Screen::new_scaled(128, 43, 2);

    // The terrain and cursor frame start in the same output column at
    // offsets 0 and -1, so the tower sprite should occupy the same cells.
    game.ox = 0;
    game.draw_cursor(&mut aligned, &mut sprites);
    game.ox = -1;
    game.draw_cursor(&mut unaligned, &mut sprites);
    assert!(aligned.cur.iter().any(|&pixel| pixel != 0));
    assert!(aligned.cur == unaligned.cur, "preview shifted off its tile");

    game.world
        .towers
        .insert(tile, super::Tower::new(kind, tile));
    aligned.cur.fill(0);
    unaligned.cur.fill(0);
    game.ox = 0;
    game.draw_tower(
        &mut aligned,
        &mut sprites,
        tile,
        &mut Vec::new(),
        &mut Default::default(),
    );
    game.ox = -1;
    game.draw_tower(
        &mut unaligned,
        &mut sprites,
        tile,
        &mut Vec::new(),
        &mut Default::default(),
    );
    assert!(aligned.cur.iter().any(|&pixel| pixel != 0));
    assert!(
        aligned.cur == unaligned.cur,
        "placed tower shifted off its tile"
    );
}

#[test]
fn placement_color_turns_grey_when_unaffordable() {
    let affordable = placement_color(true, true);
    let unaffordable = placement_color(true, false);
    let blocked = placement_color(false, true);

    assert_eq!(affordable, 0xfde6a0);
    assert_eq!(unaffordable, 0xb3b3b3);
    assert_eq!(blocked, 0xf5876d);
    let (r, g, b) = (
        (unaffordable >> 16) & 0xff,
        (unaffordable >> 8) & 0xff,
        unaffordable & 0xff,
    );
    assert_eq!(r, g);
    assert_eq!(g, b);
}

#[test]
fn unaffordable_placement_flashes_ghost_and_range_red() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Archer)
        .unwrap();
    game.gold = 0;
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|&tile| game.buildable(tile, TowerKind::Archer))
        .expect("a buildable tile");
    game.cursor = tile;
    game.range_hold = 1.0;
    game.t = 5.0;
    game.try_build(tile);

    assert!(!game.world.towers.contains_key(&tile));
    assert_eq!(
        game.toast.0,
        format!(
            "Not enough gold! Need {} more.",
            TowerKind::Archer.data().cost
        )
    );
    assert!(game.placement_flash_active());

    let mut screen = Screen::new_scaled(cols, rows, 2);
    screen.cur.fill(0);
    let mut sprites = load_all();
    game.draw_cursor(&mut screen, &mut sprites);

    // The ghost truncates each channel and the range ellipse rounds, so the
    // same UI_RED at half opacity lands one value apart.
    let ghost = mix_colors(0, UI_RED, GHOST_OPACITY);
    let range = 0x7b4437;
    let painted: Vec<u32> = screen.cur.iter().copied().filter(|&p| p != 0).collect();
    assert!(
        !painted.is_empty(),
        "the denied placement should be visible"
    );
    assert!(
        painted
            .iter()
            .all(|&pixel| pixel == ghost || pixel == range),
        "expected only the red ghost and range, got {painted:x?}"
    );

    game.t += PURCHASE_FLASH_DURATION;
    assert!(!game.placement_flash_active());
}

#[test]
fn hovering_a_built_tower_draws_a_blue_range() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Archer)
        .unwrap();
    game.gold = 10_000;
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile))
        .expect("a buildable tile");
    game.try_build(tile);
    assert!(game.world.towers.contains_key(&tile));

    game.cursor = tile;
    game.paused = true;
    game.update(0.0);
    game.update(0.4);
    assert_eq!(game.range_opacity(), 1.0);

    let mut screen = Screen::new_scaled(cols, rows, 2);
    screen.cur.fill(0);
    let mut sprites = load_all();
    game.draw_cursor(&mut screen, &mut sprites);

    // Ellipse blending rounds each channel, so 0x7acbe7 at 50% on black is
    // 0x3d6674 rather than the truncating mix_colors result.
    let expected = 0x3d6674;
    let painted: Vec<u32> = screen.cur.iter().copied().filter(|&p| p != 0).collect();
    assert!(!painted.is_empty(), "the range ring should be visible");
    assert!(
        painted.iter().all(|&pixel| pixel == expected),
        "the hovered tower range should be blue"
    );
}

#[test]
fn tower_ghost_tint_is_grey_unaffordable_and_warm_affordable() {
    let source = 0x4a8fd0;
    let grey = tower_ghost_tint(source, false);
    let (r, g, b) = ((grey >> 16) & 0xff, (grey >> 8) & 0xff, grey & 0xff);
    assert_eq!(r, g);
    assert_eq!(g, b);

    let warm = tower_ghost_tint(source, true);
    let (wr, wg, wb) = ((warm >> 16) & 0xff, (warm >> 8) & 0xff, warm & 0xff);
    assert_eq!(wr, r);
    assert!(wg < wr);
    assert!(wb < wg);
}

#[test]
fn building_barracks_moves_defender_to_nearest_path_tile_at_fixed_speed() {
    let mut game = Game::new(128, 43);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile))
        .unwrap();
    let start = game.defenders.len();
    let expected_path_tile = game.world.closest_path_tile(tile).unwrap();

    game.try_build(tile);

    let created = &game.defenders[start..];
    assert_eq!(created.len(), BARRACKS_BASE_GARRISON);
    let defender = &created[0];
    let barracks_x = (tile.0 * crate::data::TILE + 8) as f32;
    let barracks_y = (tile.1 * crate::data::TILE + 12) as f32;
    let target_x = (expected_path_tile.0 * crate::data::TILE + 8) as f32;
    let target_y = (expected_path_tile.1 * crate::data::TILE + 8) as f32;
    assert_eq!(defender.barracks, tile);
    assert_eq!((defender.x, defender.y), (barracks_x, barracks_y));
    assert!(defender.spawn_time > 0.0);

    let dt = (defender.spawn_time / 2.0).min(0.1);
    game.update_defender_combat(dt);
    let defender = &game.defenders[start];
    let distance_moved =
        ((defender.x - barracks_x).powi(2) + (defender.y - barracks_y).powi(2)).sqrt();
    assert!((distance_moved - super::DEFENDER_DEPLOY_SPEED * dt).abs() < 0.01);
    assert!(defender.spawn_time > 0.0);

    for _ in 0..100 {
        if game.defenders[start].spawn_time <= 0.0 {
            break;
        }
        game.update_defender_combat(0.1);
    }
    let defender = &game.defenders[start];
    assert_eq!((defender.x, defender.y), (target_x, target_y));
    assert_eq!(defender.spawn_time, 0.0);
}

#[test]
fn barracks_cannot_share_a_unit_spawn_tile() {
    let mut game = Game::new(128, 43);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    game.world.towers.clear();
    game.defenders.clear();
    game.gold = 1_000;

    let (existing_spawn_tile, first, second) =
        shared_spawn_tiles(&game).expect("two buildable tiles should share a path tile");
    game.try_build(first);
    assert!(game.world.towers.contains_key(&first));
    assert_eq!(
        game.world.closest_path_tile(first),
        Some(existing_spawn_tile)
    );
    let initial_gold = game.gold;
    let initial_defenders = game.defenders.len();
    let initial_towers = game.world.towers.len();

    game.try_build(second);

    assert!(!game.world.towers.contains_key(&second));
    assert_eq!(game.world.towers.len(), initial_towers);
    assert_eq!(game.gold, initial_gold);
    assert_eq!(game.defenders.len(), initial_defenders);
}

#[test]
fn barracks_spawn_marker_turns_red_when_its_tile_is_already_occupied() {
    // Use a viewport that covers the whole map, then build a barracks on
    // one of two tiles that share a deployment tile.
    let mut game = game_with_origin_camera(320, 84);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    game.world.towers.clear();
    game.defenders.clear();
    game.gold = 1_000;
    let (spawn_tile, first, cursor) =
        shared_spawn_tiles(&game).expect("two buildable tiles should share a path tile");
    game.try_build(first);
    assert!(game.world.towers.contains_key(&first));
    game.cursor = cursor;
    assert!(game.barracks_spawn_tile_occupied(spawn_tile));

    let mut screen = Screen::new_scaled(320, 84, 2);
    screen.cur.fill(0);
    let mut sprites = load_all();
    game.draw_cursor(&mut screen, &mut sprites);

    let marker_x = (game.ox + spawn_tile.0 * crate::data::TILE + crate::data::TILE / 2) / 2;
    let marker_y = (game.oy + spawn_tile.1 * crate::data::TILE + crate::data::TILE / 2) / 2;
    assert_eq!(
        screen.cur[marker_y as usize * screen.pw + marker_x as usize],
        0xf5876d
    );
}

#[test]
fn blood_splat_renders_at_its_world_position() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    game.world.decor.clear();
    game.world.ponds.clear();
    game.world.towers.clear();
    // Keep the splat on a road tile so the wild darkness leaves it at full
    // brightness; this test is about world-to-screen mapping, not shading.
    game.blood_splats.push(super::BloodSplat {
        x: 100,
        y: 72,
        size: 1,
        color: 0xabcdef,
        age: 0.0,
        max_age: 5.0,
    });
    let mut screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();

    game.draw_battle(&mut screen, &mut sprites);

    let screen_x = (game.ox + 100) / screen.coord_scale;
    let screen_y = (game.oy + 72) / screen.coord_scale;
    assert_eq!(
        screen.cur[screen_y as usize * screen.pw + screen_x as usize],
        0xabcdef
    );
}

#[test]
fn pond_renders_reflections_for_northern_decor() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.ox = 0;
    game.oy = 0;
    let mut screen_without = Screen::new_scaled(cols, rows, 2);
    let mut screen_with = Screen::new_scaled(cols, rows, 2);
    let clip = Clip {
        x0: 0,
        y0: 0,
        x1: 256,
        y1: 172,
    };
    let pond = crate::world::Pond::new(&[(2, 2), (3, 2), (2, 3), (3, 3)]);

    game.draw_pond(
        &mut screen_without,
        &pond,
        &super::pond::PondArt::new(&pond, &game.world, &game.hard_ground),
        0.0,
        clip,
        None,
        false,
    );

    // Place a pine tree on the north shore of the lake:
    // Lake tile (2, 2) starts at x = 32, y = 32.
    // Base at xcenter = 40, ybase = 31 (1 pixel above water).
    game.world.decor.push(crate::world::Decor {
        xcenter: 40,
        ybase: 31,
        name: "pine",
    });

    let mut sprites = crate::sprites::load_all();
    game.draw_pond(
        &mut screen_with,
        &pond,
        &super::pond::PondArt::new(&pond, &game.world, &game.hard_ground),
        0.0,
        clip,
        Some(&mut sprites),
        false,
    );

    // The water beneath the pine tree (e.g. around y = 33..38, x = 38..42)
    // should have reflected foliage, differing from screen_without.
    let mut reflected_pixels_found = false;
    for y in 32..42 {
        for x in 36..44 {
            let idx = (y / screen_with.coord_scale) as usize * screen_with.pw
                + (x / screen_with.coord_scale) as usize;
            if screen_with.cur[idx] != screen_without.cur[idx] {
                reflected_pixels_found = true;
                break;
            }
        }
    }
    assert!(
        reflected_pixels_found,
        "pond water must reflect northern decor tree foliage"
    );
    // Isolate the reflection from the moving crests and compare opposite wind phases.
    let mut art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    art.ripples.clear();
    for row in &mut art.rows {
        row.laps.clear();
    }
    art.breeze.clear();
    art.walls.clear();
    for (frame, time) in [(&mut screen_without, 0.0), (&mut screen_with, 32.0 / 12.0)] {
        frame.cur.fill(0);
        game.draw_pond(frame, &pond, &art, time, clip, Some(&mut sprites), false);
    }
    assert_ne!(screen_without.cur, screen_with.cur);
}

#[test]
fn large_pond_water_is_organic_and_non_uniform() {
    let (cols, rows) = (160, 90);
    let mut game = Game::new(cols, rows);
    game.ox = 0;
    game.oy = 0;
    let mut screen = Screen::new_scaled(cols, rows, 2);
    let clip = Clip {
        x0: 0,
        y0: 0,
        x1: 320,
        y1: 180,
    };
    // 6x6 tiles lake = 96x96 logical pixels
    let lake: Vec<(i32, i32)> = (2..8).flat_map(|x| (2..8).map(move |y| (x, y))).collect();
    let pond = crate::world::Pond::new(&lake);
    let mut art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    art.ripples.clear();
    for row in &mut art.rows {
        row.laps.clear();
    }
    art.breeze.clear();
    art.pads.clear();
    art.walls.clear();
    game.draw_pond(&mut screen, &pond, &art, 0.0, clip, None, false);

    let pixel = |x: usize, y: usize| screen.cur[(y / 2) * screen.pw + x / 2];
    let deep_colors: std::collections::HashSet<_> = (54..102)
        .step_by(2)
        .flat_map(|y| (54..102).step_by(2).map(move |x| pixel(x, y)))
        .collect();
    assert!(
        (2..=3).contains(&deep_colors.len()),
        "deep water should have only a few distinct shades: {deep_colors:?}"
    );
    let mean_green = |coordinates: Vec<(usize, usize)>| {
        let total: u32 = coordinates
            .iter()
            .map(|&(x, y)| (pixel(x, y) >> 8) & 255)
            .sum();
        total / coordinates.len() as u32
    };
    let shallow = (48..112).step_by(2).map(|x| (x, 124)).collect();
    let deep = (48..112).step_by(2).map(|x| (x, 80)).collect();
    assert!(mean_green(shallow) > mean_green(deep) + 14);
}

#[test]
fn pond_animation_stays_within_the_palette() {
    use std::collections::HashSet;

    use super::pond::{PAD_COLORS, RIPPLE_PERIOD, SAND_COLORS, WATER_COLORS, WATER_HZ};

    let mut game = Game::new(116, 32);
    let pond_index = game
        .world
        .ponds
        .iter()
        .enumerate()
        .max_by_key(|(_, pond)| pond.tiles.len())
        .unwrap()
        .0;
    let (left, top, _, _) = game.world.ponds[pond_index].bounds;
    game.ox = 19 - left;
    game.oy = 19 - top;
    let mut screen = Screen::new_scaled(116, 32, 2);
    let clip = Clip::full(232, 128);
    let mut sprites = crate::sprites::load_all();

    for night in [false, true] {
        game.night = night;
        let allowed: HashSet<_> = WATER_COLORS
            .into_iter()
            .chain(SAND_COLORS)
            .chain(PAD_COLORS)
            .map(|color| game.night_c(color))
            .collect();
        for tick in 0..RIPPLE_PERIOD {
            screen.cur.fill(0);
            game.draw_pond(
                &mut screen,
                &game.world.ponds[pond_index],
                &game.pond_art[pond_index],
                tick as f32 / WATER_HZ,
                clip,
                Some(&mut sprites),
                false,
            );
            assert!(screen
                .cur
                .iter()
                .all(|color| *color == 0 || allowed.contains(color)));
        }
    }
}

#[test]
fn pond_shore_never_paints_over_path_tiles() {
    let mut game = Game::new(128, 43);
    game.open_kingdom();
    game.ox = 0;
    game.oy = 0;
    let mut screen = Screen::new(game.world.pw as usize, (game.world.ph / 2) as usize);
    let clip = Clip::full(screen.pw, screen.ph);

    // Find a road tile next to open ground to exercise the paved-surface guard.
    let mut pair = None;
    'search: for x in 0..game.world.tw {
        for y in 0..game.world.th {
            let road = (x, y);
            if !game.world.pathset.contains(&road) {
                continue;
            }
            for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if nx < 0 || ny < 0 || nx >= game.world.tw || ny >= game.world.th {
                    continue;
                }
                let lake = (nx, ny);
                if game.world.pathset.contains(&lake)
                    || game.world.plaza.contains(&lake)
                    || game.world.blocked.contains(&lake)
                {
                    continue;
                }
                pair = Some((road, lake));
                break 'search;
            }
        }
    }
    let (road, lake) = pair.expect("a road tile next to open ground");

    const SENTINEL: u32 = 0x123456;
    screen.cur.fill(SENTINEL);
    let pond = crate::world::Pond::new(&[lake]);
    let art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    assert!(art.rows.iter().enumerate().all(|(i, row)| row
        .laps
        .iter()
        .all(|lap| (lap.x / TILE, (art.top + i as i32) / TILE) != road)));
    game.draw_pond(&mut screen, &pond, &art, 0.0, clip, None, false);

    for ty in 0..crate::data::TILE {
        for tx in 0..crate::data::TILE {
            let x = (road.0 * crate::data::TILE + tx) as usize;
            let y = (road.1 * crate::data::TILE + ty) as usize;
            assert_eq!(
                screen.cur[y * screen.pw + x],
                SENTINEL,
                "pond shore painted over the road at world pixel ({x}, {y})"
            );
        }
    }
    let center_x = (lake.0 * crate::data::TILE + crate::data::TILE / 2) as usize;
    let center_y = (lake.1 * crate::data::TILE + crate::data::TILE / 2) as usize;
    assert_ne!(
        screen.cur[center_y * screen.pw + center_x],
        SENTINEL,
        "the pond itself must still render"
    );
}

#[test]
fn each_defender_holds_at_most_one_ground_enemy() {
    let mut game = game_with_barracks(128, 43);
    game.defenders.truncate(1);
    let spawn_tile = game
        .world
        .closest_path_tile(game.defenders[0].barracks)
        .unwrap();
    game.defenders[0].x = (spawn_tile.0 * crate::data::TILE + 8) as f32;
    game.defenders[0].y = (spawn_tile.1 * crate::data::TILE + 8) as f32;
    game.defenders[0].spawn_time = 0.0;
    game.enemies.clear();
    for kind in [EnemyKind::Wolf, EnemyKind::Wolf, EnemyKind::Harpy] {
        let mut enemy = super::Enemy::new(kind, 1.0, 1);
        enemy.x = game.defenders[0].x;
        enemy.y = game.defenders[0].y;
        game.enemies.push(enemy);
    }

    let engagements = game.defender_engagements();

    assert_eq!(engagements.iter().flatten().count(), 1);
    assert_eq!(
        game.enemies[*engagements[0].as_ref().unwrap()].kind,
        EnemyKind::Wolf
    );
}

#[test]
fn blessed_armor_protects_nearby_defenders_and_combines_with_shield_wall() {
    let mut game = game_with_barracks(128, 43);
    game.campaign.currency = 100;
    for building in [CampaignBuilding::Chapel, CampaignBuilding::TrainingCamp] {
        for node in 0..=2 {
            game.campaign.purchase_node(building, node).unwrap();
        }
    }
    let bonuses = super::bonuses::CampaignBonuses::from_state(&game.campaign);
    game.defenders.truncate(1);
    let defender = &mut game.defenders[0];
    defender.spawn_time = 0.0;
    defender.cd = 10.0;
    let barracks = defender.barracks;
    game.world.towers.get_mut(&barracks).unwrap().campaign = bonuses.for_tower(TowerKind::Barracks);

    let chapel = bonuses.for_tower(TowerKind::Chapel);
    for tile in [(4, 4), (5, 4)] {
        game.world.towers.insert(
            tile,
            super::Tower::with_campaign(TowerKind::Chapel, tile, chapel),
        );
    }
    let kind = EnemyKind::Troll;
    game.enemies = vec![super::Enemy::new(kind, 1.0, 1)];

    // Overlapping Church auras grant the same bonus as one Church.
    for (x, armor) in [(80.0, 0.35), (300.0, 0.15)] {
        let defender = &mut game.defenders[0];
        defender.x = x;
        defender.y = 72.0;
        defender.hp = defender.max_hp;
        let before = defender.hp;
        game.enemies[0].x = defender.x;
        game.enemies[0].y = defender.y;
        game.enemies[0].attack_cd = 0.0;

        game.update_defender_combat(0.05);

        let expected = before - kind.data().attack as f32 * (1.0 - armor);
        assert!((game.defenders[0].hp - expected).abs() < 0.001);
    }
}

#[test]
fn held_enemy_stops_and_dead_defender_recharges_for_fifteen_seconds() {
    let mut game = game_with_barracks(128, 43);
    game.defenders.truncate(1);
    let barracks = game.defenders[0].barracks;
    game.world.towers.retain(|&key, _| key == barracks);
    let spawn_tile = game.world.closest_path_tile(barracks).unwrap();
    game.defenders[0].x = (spawn_tile.0 * crate::data::TILE + 8) as f32;
    game.defenders[0].y = (spawn_tile.1 * crate::data::TILE + 8) as f32;
    game.defenders[0].spawn_time = 0.0;
    let held_position = (game.defenders[0].x, game.defenders[0].y);
    game.defenders[0].hp = 1.0;
    let mut enemy = super::Enemy::new(EnemyKind::Wolf, 1.0, 2);
    enemy.x = held_position.0;
    enemy.y = held_position.1;
    let initial_path_position = enemy.s;
    game.enemies.push(enemy);

    game.update(0.1);

    assert_eq!(game.enemies[0].s, initial_path_position);
    assert_eq!(game.defenders.len(), 0);
    let recharge = game.world.towers[&barracks].reinforce_cds[0];
    assert_eq!(recharge, BARRACKS_RECHARGE);

    game.update_barracks(BARRACKS_RECHARGE - 0.1);
    assert_eq!(game.defenders.len(), 0);
    game.update_barracks(0.2);
    assert_eq!(game.defenders.len(), 1);
    assert!(game.defenders.iter().any(|defender| defender.slot == 0));
}

#[test]
fn defender_faces_approaching_ground_enemy_when_ready() {
    let mut game = game_with_barracks(128, 43);
    game.defenders.truncate(1);
    game.enemies.clear();
    let def_x = game.defenders[0].x;
    let def_y = game.defenders[0].y;
    game.defenders[0].spawn_time = 0.0;

    // 1. Ground enemy approaching from the left
    let mut wolf_left = super::Enemy::new(EnemyKind::Wolf, 1.0, 1);
    wolf_left.x = def_x - 25.0;
    wolf_left.y = def_y;
    game.enemies.push(wolf_left);

    game.update_defender_combat(0.01);
    assert!(
        game.defenders[0].flip,
        "Defender should face left towards approaching ground enemy"
    );

    // 2. Ground enemy approaching from the right
    game.enemies[0].x = def_x + 25.0;
    game.update_defender_combat(0.01);
    assert!(
        !game.defenders[0].flip,
        "Defender should face right towards approaching ground enemy"
    );

    // 3. Flying enemy on the left, ground enemy on the right
    let mut harpy_left = super::Enemy::new(EnemyKind::Harpy, 1.0, 2);
    harpy_left.x = def_x - 15.0;
    harpy_left.y = def_y;
    game.enemies.push(harpy_left);

    game.update_defender_combat(0.01);
    assert!(
        !game.defenders[0].flip,
        "Defender should ignore flying enemy and face the ground enemy on the right"
    );
}

#[test]
fn barracks_defender_heals_only_after_resting_out_of_combat() {
    let mut game = game_with_barracks(128, 43);
    game.defenders.truncate(1);
    game.enemies.clear();
    game.defenders[0].spawn_time = 0.0;
    game.defenders[0].hp = 30.0;

    game.update_defender_combat(DEFENDER_REGEN_DELAY - 0.5);
    assert_eq!(
        game.defenders[0].hp, 30.0,
        "a guard should not heal before the rest delay has passed"
    );

    game.update_defender_combat(1.0);
    assert!(
        (game.defenders[0].hp - (30.0 + DEFENDER_REGEN_RATE)).abs() < 0.001,
        "a rested guard should recover health slowly"
    );

    game.defenders[0].hp = DEFENDER_HP - 0.5;
    game.defenders[0].rest_timer = DEFENDER_REGEN_DELAY;
    game.update_defender_combat(1.0);
    assert_eq!(game.defenders[0].hp, DEFENDER_HP);
}

#[test]
fn barracks_defender_stops_healing_while_fighting_and_restarts_the_delay() {
    let mut game = game_with_barracks(128, 43);
    game.defenders.truncate(1);
    game.enemies.clear();
    game.defenders[0].spawn_time = 0.0;
    game.defenders[0].hp = 30.0;
    game.defenders[0].rest_timer = DEFENDER_REGEN_DELAY - 0.1;

    let def_x = game.defenders[0].x;
    let def_y = game.defenders[0].y;
    let mut wolf = super::Enemy::new(EnemyKind::Wolf, 1.0, 2);
    wolf.x = def_x;
    wolf.y = def_y;
    wolf.hp = 1_000.0;
    wolf.attack_cd = 1_000.0;
    game.enemies.push(wolf);

    game.update_defender_combat(0.05);
    assert_eq!(game.defenders[0].rest_timer, 0.0);
    assert_eq!(game.defenders[0].hp, 30.0);

    game.enemies.clear();
    game.update_defender_combat(DEFENDER_REGEN_DELAY - 0.5);
    assert_eq!(
        game.defenders[0].hp, 30.0,
        "the rest delay should restart after combat"
    );

    game.update_defender_combat(1.0);
    assert!(game.defenders[0].hp > 30.0);
}

#[test]
fn enemy_shadow_is_a_soft_rounded_ellipse() {
    let mut screen = Screen::new_scaled(20, 20, 2);
    screen.cur.fill(0xffffff);
    shade_enemy_shadow(
        &mut screen,
        4,
        5,
        8,
        0.5,
        Clip {
            x0: 0,
            y0: 0,
            x1: 40,
            y1: 40,
        },
    );

    let row_pixels = |row: usize| -> Vec<usize> {
        let base = row * screen.pw;
        (0..screen.pw)
            .filter(|&x| screen.cur[base + x] != 0xffffff)
            .collect()
    };
    assert_eq!(row_pixels(5), (5..11).collect::<Vec<_>>());
    assert_eq!(row_pixels(6), (4..12).collect::<Vec<_>>());
    assert_eq!(row_pixels(7), (5..11).collect::<Vec<_>>());
    assert!(row_pixels(4).is_empty());
    assert!(row_pixels(8).is_empty());

    let top_center = screen.cur[5 * screen.pw + 8];
    let core_center = screen.cur[6 * screen.pw + 8];
    let core_edge = screen.cur[6 * screen.pw + 4];
    assert!(
        core_center < core_edge,
        "shadow core should be darker than its feathered edge"
    );
    assert!(
        top_center > core_center,
        "leading edge should be softer than the core"
    );
}

#[test]
fn consecutive_pans_update_hit_testing_before_the_background_is_drawn() {
    let (cols, rows) = (80, 30);
    let mut game = game_with_origin_camera(cols, rows);
    let original = game.bg_day.clone();
    game.pan_camera(TILE, 0);
    game.pan_camera(TILE, TILE);
    assert_eq!((game.ox, game.oy), (-2 * TILE, -TILE));
    assert_eq!(game.bg_day, original);

    let mut frame = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut frame, &mut load_all());
    let rendered = game.bg_day.clone();
    assert_ne!(rendered, original);
    game.layout(cols, rows);
    assert_eq!(rendered, game.bg_day);
}

#[test]
fn terrain_samples_stay_world_aligned_through_pans_and_resizes() {
    let mut game = Game::new(127, 43);
    game.begin_run(0);
    for (cols, rows) in [(127, 43), (128, 42), (325, 89), (127, 43), (0, 0)] {
        game.layout(cols, rows);
        let buffers = (game.bg_day.as_ptr(), game.bg_night.as_ptr());
        let steps = (game.world.pw.max(game.world.ph) / 8) as usize;
        for direction in [-8, 8, -8] {
            for _ in 0..steps {
                assert_eq!((game.ox % 2, game.oy % 2), (0, 0));
                assert_eq!((game.bg_day.as_ptr(), game.bg_night.as_ptr()), buffers);
                for (i, (&day, &night)) in game.bg_day.iter().zip(&game.bg_night).enumerate() {
                    let x = (i % cols * 2) as i32;
                    let y = (i / cols * 2) as i32;
                    let (wx, wy) = (x - game.ox, y - game.oy);
                    let expected =
                        if (0..game.world.pw).contains(&wx) && (0..game.world.ph).contains(&wy) {
                            let c = game.terrain[(wy * game.world.pw + wx) as usize];
                            (c, crate::sprites::night_tint(c))
                        } else {
                            (UI_BG, UI_BG)
                        };
                    assert_eq!((day, night), expected);
                }
                let before = game.camera;
                game.pan_camera(direction, direction);
                if before == game.camera {
                    break;
                }
                game.layout(cols, rows);
            }
        }
    }
}

#[test]
fn spawn_glints_and_pond_shore_translate_with_the_camera() {
    let (cols, rows) = (127, 75);
    let mut game = Game::new(cols, rows);
    game.begin_run(0);
    game.t = 1.0;
    // Approach the left edge from the centered, odd-width viewport.
    game.pan_camera(-188, -200);
    let mut frame = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();
    game.draw_battle(&mut frame, &mut sprites);
    let before = frame.cur.clone();
    let old_x = game.ox;
    game.pan_camera(-8, 0);
    game.draw_battle(&mut frame, &mut sprites);
    let shift = (game.ox - old_x) as usize / 2;
    assert!(shift > 0);
    let check = |wx: i32, wy: i32| {
        let x = ((old_x + wx) / 2) as usize;
        let y = ((game.oy + wy) / 2) as usize;
        assert_eq!(before[y * cols + x], frame.cur[y * cols + x + shift]);
    };
    let mut glints = 0;
    for &(x, y, _) in &game.spawn_blood {
        if x % 2 == 0 && y % 2 == 0 {
            check(x, y);
            glints += 1;
        }
    }
    assert!(glints > 0);
    // The western lake meets grass near the right edge of its tile group.
    let &(left, top, right, bottom) = &game.world.ponds[0].bounds;
    for y in (top..=bottom).step_by(2) {
        for x in (left.max(8)..=right + 4).step_by(2) {
            check(x, y);
        }
    }
}

#[test]
fn battlefield_background_keeps_terrain_at_the_left_edge() {
    let (cols, rows) = (128, 43);
    let game = game_with_origin_camera(cols, rows);
    let y = game.clip.y0 as usize / 2;
    let left_edge = game.terrain[0];

    assert_eq!(game.bg_day[y * cols], left_edge);
    assert_eq!(
        game.bg_night[y * cols],
        crate::sprites::night_tint(left_edge)
    );
}

#[test]
fn vertical_camera_stops_with_terrain_at_both_screen_edges() {
    let (cols, rows) = (128, 43);
    let mut sprites = load_all();
    for hub in [false, true] {
        let mut game = Game::new(cols, rows);
        if hub {
            game.open_kingdom();
        }
        let mut frame = Screen::new_scaled(cols, rows, 2);
        for direction in [-1, 1] {
            game.pan_camera(0, direction * game.world.ph);
            let offset = if direction < 0 {
                0
            } else {
                game.world.ph - rows as i32 * 4
            };
            assert_eq!(game.oy, -offset);
            assert_eq!((game.clip.y0, game.clip.y1), (0, rows as i32 * 4));

            game.draw_battle(&mut frame, &mut sprites);
            let world_width = game.world.pw as usize;
            let world_x = (cols as i32 - game.ox) as usize;
            for y in [0, frame.ph - 1] {
                let world_y = y * 2 + offset as usize;
                assert_eq!(
                    game.bg_day[y * cols + cols / 2],
                    game.terrain[world_y * world_width + world_x]
                );
            }
        }

        let fitting_rows = game.world.ph as usize / 4;
        for (rows, expected_y) in [(fitting_rows, 0), (fitting_rows + 4, 8)] {
            game.layout(cols, rows);
            for direction in [-1, 1] {
                game.pan_camera(0, direction * game.world.ph);
                assert_eq!(game.oy, expected_y);
            }
        }
    }
}

#[test]
fn tower_and_enemy_at_each_screen_edge_match_the_visible_sprite_crop() {
    let (cols, rows) = (80, 24);
    let tile = (14, 9);
    let mut game = Game::new(cols, rows);
    game.world
        .towers
        .insert(tile, super::Tower::new(TowerKind::Archer, tile));
    let (wx, wy) = (tile.0 * TILE + TILE / 2, tile.1 * TILE + TILE / 2);
    push_enemy(
        &mut game,
        EnemyKind::Wolf,
        0.0,
        5.0,
        wx as f32,
        wy as f32,
        1,
    );
    game.enemies[0].emerge = 1.0;
    let mut sprites = load_all();
    let mut render = |game: &mut Game, enemy: bool, x: i32, y: i32| {
        game.camera = (wx - x, 4 + wy - y);
        game.layout_camera(cols, rows);
        assert_eq!((wx + game.ox, wy + game.oy), (x, y));
        let mut frame = Screen::new_scaled(cols, rows, 2);
        if enemy {
            game.draw_enemy_at(&mut frame, &mut sprites, 0, &mut Vec::new());
        } else {
            game.draw_tower(
                &mut frame,
                &mut sprites,
                tile,
                &mut Vec::new(),
                &mut Default::default(),
            );
        }
        frame
    };
    for enemy in [false, true] {
        let reference = render(&mut game, enemy, 80, 48);
        for (x, y) in [(0, 48), (160, 48), (80, 0), (80, 98)] {
            let frame = render(&mut game, enemy, x, y);
            assert!(frame.cur.iter().any(|&px| px != 0));
            for py in 0..frame.ph as i32 {
                for px in 0..frame.pw as i32 {
                    let rx = px + (80 - x) / 2;
                    let ry = py + (48 - y) / 2;
                    let expected = if (0..cols as i32).contains(&rx)
                        && (0..reference.ph as i32).contains(&ry)
                    {
                        reference.cur[ry as usize * cols + rx as usize]
                    } else {
                        0
                    };
                    assert_eq!(
                        frame.cur[py as usize * cols + px as usize],
                        expected,
                        "edge {x},{y} at {px},{py}"
                    );
                }
            }
        }
    }
}

#[test]
fn combat_text_in_edge_gaps_cannot_expand_panels_or_pin_hp_to_the_header() {
    let (cols, rows) = (240, 43);
    let mut game = Game::new(cols, rows);
    let mut sprites = load_all();
    let mut output = Screen::new(cols, rows);
    let mut scene = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut output, &mut scene, &mut sprites);
    let panels = game.hud_panels.clone();
    let col = 180;
    let gap = output.cur[col];
    assert!(!game.hud_contains(col, 0));
    let x = (2 * col as i32 - game.ox) as f32;
    let y = -game.oy as f32;
    game.floater(x, y, "6".into(), UI_RED, 0.5);
    game.draw(&mut output, &mut scene, &mut sprites);
    assert_eq!(game.hud_panels, panels);
    assert_eq!(output.cur[col], gap);
    let damage = &output.tx[&(0, col)];
    assert_eq!(damage.ch, '6');
    assert!(!damage.scene_bg);

    game.show_enemy_hp = true;
    game.enemies.clear();
    push_enemy(&mut game, EnemyKind::Wolf, 0.0, 15.0, x, y, 2);
    game.enemies[0].hp = 12.0;
    output.tx.clear();
    game.draw_health_bars(&mut output, &mut sprites);
    assert!(output.tx.is_empty(), "off-screen HP should be clipped");
    game.enemies[0].y += 4.0 + (sprites["wolf"].h * 2 - 8) as f32;
    game.draw_health_bars(&mut output, &mut sprites);
    assert_eq!(output.tx[&(0, col - 1)].ch, '1');
    output.tx.clear();
    game.draw(&mut output, &mut scene, &mut sprites);
    assert_eq!(game.hud_panels, panels);
    assert!(!output.tx[&(0, col - 1)].scene_bg);
}

#[test]
fn compact_boss_and_wrapped_tower_details_share_the_drawn_hit_areas() {
    let (cols, rows) = (56, 16);
    let mut game = Game::new(cols, rows);
    push_enemy(&mut game, EnemyKind::Hydra, 0.0, 500.0, 80.0, 80.0, 1);
    let mut sprites = load_all();
    let mut frame = Screen::new(cols, rows);
    let mut scene = Screen::new_scaled(cols, rows, 2);
    let mut plain = Screen::new(cols, rows);
    game.draw_scene(&mut plain, &mut scene, &mut sprites, false);
    game.draw(&mut frame, &mut scene, &mut sprites);
    for row in [2, rows - 3] {
        assert!(game.hud_contains(1, row));
        assert!(frame.tx[&(row, 1)].scene_bg);
    }
    for y in 0..frame.ph {
        for x in 0..cols {
            let pixel = plain.cur[y * cols + x];
            let expected = if game.hud_contains(x, y / 2) {
                shade_color(pixel, 0.5)
            } else {
                pixel
            };
            assert_eq!(frame.cur[y * cols + x], expected);
        }
    }
}

#[test]
fn world_is_visible_behind_and_between_four_hud_panels_with_opaque_text() {
    let (cols, rows) = (240, 43);
    let mut sprites = load_all();
    for hub in [false, true] {
        let mut game = Game::new(cols, rows);
        if hub {
            game.open_kingdom();
        }
        let mut world = Screen::new_scaled(cols, rows, 2);
        let mut hud = Screen::new(cols, rows);
        game.draw_battle(&mut world, &mut sprites);
        if hub {
            game.draw_kingdom_ui(&mut hud);
        } else {
            game.draw_upcoming_entrances(&mut world);
            game.draw_hud(&mut hud);
        }

        let mut screen = Screen::new(cols, rows);
        let mut scene = Screen::new_scaled(cols, rows, 2);
        game.draw(&mut screen, &mut scene, &mut sprites);

        assert_eq!((game.clip.y0, game.clip.y1), (0, rows as i32 * 4));
        for (row, col) in [(0, 0), (0, cols - 1), (rows - 1, 0), (rows - 1, cols - 1)] {
            for y in row * 2..row * 2 + 2 {
                let index = y * cols + col;
                assert_ne!(world.cur[index], UI_BG);
                assert_eq!(screen.cur[index], shade_color(world.cur[index], 0.5));
            }
        }
        for row in [0, 1, 2, rows - 2, rows - 1] {
            let index = row * 2 * cols + 3 * cols / 4;
            assert_eq!(screen.cur[index], world.cur[index], "gap on row {row}");
        }
        for row in [0, 1, rows - 2, rows - 1] {
            let (&pos, original) = hud
                .tx
                .iter()
                .find(|&(&(r, _), cell)| r == row && cell.bg == UI_BG && cell.ch != ' ')
                .unwrap();
            let rendered = &screen.tx[&pos];
            assert_eq!((rendered.ch, rendered.fg), (original.ch, original.fg));
            assert!(rendered.scene_bg);
            let index = pos.0 * 2 * cols + pos.1;
            assert_eq!(screen.cur[index], shade_color(world.cur[index], 0.5));
        }
        assert!(!screen.tx[&(rows - 1, 0)].scene_bg, "keycap keeps its fill");
    }
}

#[test]
fn startup_static_does_not_extend_the_hud_panels() {
    let (cols, rows) = (240, 50);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.frame_startup_fountain(cols, rows);
    let mut sprites = load_all();
    let mut world = Screen::new_scaled(cols, rows, 2);
    let mut scene = Screen::new_scaled(cols, rows, 2);
    let mut screen = Screen::new(cols, rows);
    game.draw_battle(&mut world, &mut sprites);

    let elapsed = 1.30;
    let (x, y) = game.fountain_position();
    crate::startup::reveal(&mut world, x / 2, y / 2, elapsed, &mut Default::default());
    game.draw_startup(
        &mut screen,
        &mut scene,
        &mut sprites,
        elapsed,
        &mut Default::default(),
    );

    for band in [0..2, rows - 2..rows] {
        let mut static_cells = 0;
        for row in band {
            for col in cols / 3..cols - 30 {
                let index = row * 2 * cols + col;
                assert_eq!(screen.cur[index], world.cur[index], "cell {row},{col}");
                assert_eq!(screen.cur[index + cols], world.cur[index + cols]);
                if let Some(grain) = world.tx.get(&(row, col)) {
                    assert!(screen.tx.get(&(row, col)) == Some(grain));
                    static_cells += 1;
                }
            }
        }
        assert!(static_cells > 0);
    }
    assert_eq!(screen.cur[1], shade_color(world.cur[1], 0.5));
}

#[test]
fn modal_screens_hide_the_hud_panel_shading() {
    let (cols, rows) = (240, 43);
    let mut sprites = load_all();
    for hub in [false, true] {
        let mut game = Game::new(cols, rows);
        if hub {
            game.open_kingdom();
        }
        let mut world = Screen::new_scaled(cols, rows, 2);
        game.draw_battle(&mut world, &mut sprites);
        let mut screen = Screen::new(cols, rows);
        let mut scene = Screen::new_scaled(cols, rows, 2);
        let bottom = (screen.ph - 1) * cols;
        let corners = [0, cols - 1, bottom, bottom + cols - 1];

        game.open_menu();
        game.draw(&mut screen, &mut scene, &mut sprites);
        for index in corners {
            assert_eq!(screen.cur[index], shade_color(world.cur[index], 0.35));
        }

        screen.tx.clear();
        game.close_menu();
        game.draw(&mut screen, &mut scene, &mut sprites);
        for index in corners {
            assert_eq!(screen.cur[index], shade_color(world.cur[index], 0.5));
        }

        screen.tx.clear();
        let dim = if hub {
            game.open_war_table();
            0.30
        } else {
            game.level_state = LevelState::Victory;
            0.5
        };
        game.draw(&mut screen, &mut scene, &mut sprites);
        for index in corners {
            assert_eq!(screen.cur[index], shade_color(world.cur[index], dim));
        }
    }
}

#[test]
fn battlefield_renders_without_framebuffer_downsampling() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();

    assert_eq!((game.world.tw, game.world.th), (40, 20));
    game.defenders.clear();
    let mut reference = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut reference, &mut sprites);
    game.draw_upcoming_entrances(&mut reference);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    let tile_x0 = (game.ox + game.cursor.0 * crate::data::TILE + 1) / 2;
    let tile_y0 = (game.oy + game.cursor.1 * crate::data::TILE + 1) / 2;
    let marker_pixels = [
        (tile_x0, tile_y0),
        (tile_x0 + 1, tile_y0),
        (tile_x0, tile_y0 + 1),
        (tile_x0 + crate::data::TILE / 2 - 1, tile_y0),
        (tile_x0 + crate::data::TILE / 2 - 2, tile_y0),
        (tile_x0 + crate::data::TILE / 2 - 1, tile_y0 + 1),
        (tile_x0, tile_y0 + crate::data::TILE / 2 - 1),
        (tile_x0 + 1, tile_y0 + crate::data::TILE / 2 - 1),
        (tile_x0, tile_y0 + crate::data::TILE / 2 - 2),
        (
            tile_x0 + crate::data::TILE / 2 - 1,
            tile_y0 + crate::data::TILE / 2 - 1,
        ),
        (
            tile_x0 + crate::data::TILE / 2 - 2,
            tile_y0 + crate::data::TILE / 2 - 1,
        ),
        (
            tile_x0 + crate::data::TILE / 2 - 1,
            tile_y0 + crate::data::TILE / 2 - 2,
        ),
    ];
    // The surrounding HUD panels are checked separately.
    for y in 6..screen.ph - 4 {
        for x in 0..screen.pw {
            if !marker_pixels.contains(&(x as i32, y as i32)) {
                assert_eq!(
                    screen.cur[y * screen.pw + x],
                    reference.cur[y * screen.pw + x]
                );
            }
        }
    }
}

#[test]
fn terminal_resize_keeps_the_fixed_map_and_game_state() {
    let mut game = Game::new(128, 43);
    game.spawn(Some(crate::data::EnemyKind::Wolf));
    game.gold = 123;
    game.camera = (4 * crate::data::TILE, 3 * crate::data::TILE);
    let towers = game.world.towers.len();

    game.layout(80, 24);

    assert_eq!((game.world.tw, game.world.th), (40, 20));
    assert_eq!(game.camera, (4 * crate::data::TILE, 3 * crate::data::TILE));
    assert_eq!(game.gold, 123);
    assert_eq!(game.enemies.len(), 1);
    assert_eq!(game.world.towers.len(), towers);
}

#[test]
fn drake_sprite_is_drawn_into_the_final_size_framebuffer() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();

    game.spawn(Some(crate::data::EnemyKind::Drake));
    let drake = &mut game.enemies[0];
    drake.x = 80.0;
    drake.y = 80.0;
    drake.lift = 9.0;
    drake.anim = 0.0;

    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert!(screen.cur.contains(&0x81352e));
}

#[test]
fn drake_breath_emits_two_full_bursts_at_different_frame_rates() {
    for steps in [
        &[1.0 / 30.0][..],
        &[1.0 / 60.0],
        &[1.0 / 120.0],
        &[1.0 / 1000.0],
        &[0.007, 0.096, 0.019],
    ] {
        let mut game = game_with_origin_camera(128, 43);
        game.wave = 4;
        game.start_next_wave();
        let mut elapsed = 0.0;
        let mut bursts = [0, 0];
        for &dt in steps.iter().cycle() {
            game.update(dt);
            elapsed += f64::from(dt);
            game.parts.retain(|particle| {
                if !particle.in_front_at_equal_depth {
                    return true;
                }
                let age = particle.maxlife - particle.life;
                assert!((0.0..=dt + f32::EPSILON).contains(&age));
                if (0.9..1.5).contains(&elapsed) {
                    bursts[0] += 1;
                } else if (2.299..2.9).contains(&elapsed) {
                    bursts[1] += 1;
                } else {
                    panic!("unexpected fire at {elapsed:.4} seconds with steps {steps:?}");
                }
                false
            });
            if elapsed >= 3.0 {
                break;
            }
        }
        assert_eq!(bursts, [180, 180], "steps {steps:?}");
    }
}

#[test]
fn drake_breath_covers_the_mouth_in_both_directions_and_respects_scenery_depth() {
    const FLAME: u32 = 0xfde6a0;
    let (cols, rows) = (128, 43);
    let mut sprites = load_all();
    for flip in [false, true] {
        let mut game = game_with_origin_camera(cols, rows);
        game.world.decor.clear();
        game.world.ponds.clear();
        game.world.towers.clear();
        game.world.path_distance.fill(0);
        game.spawn(Some(EnemyKind::Drake));
        let drake = &mut game.enemies[0];
        // Hold the wyvern on the first vertical segment so it retains its facing.
        drake.s = 108.0;
        drake.path_lateral = 0.0;
        drake.speed_scale = 0.0;
        drake.flip = flip;
        drake.phase = -std::f32::consts::FRAC_PI_2;
        drake.breath_elapsed = 0.896;
        game.update(0.01);
        let drake = &game.enemies[0];
        assert_eq!(drake.flip, flip);
        let mouth_x = drake.x as i32 + if flip { -12 } else { 10 };
        let mouth_y = drake.y as i32 - drake.lift.round() as i32 - 2;

        let mut frame = Screen::new_scaled(cols, rows, 2);
        let x = (game.ox + mouth_x).div_euclid(frame.coord_scale) as usize;
        let y = (game.oy + mouth_y).div_euclid(frame.coord_scale) as usize;
        let index = y * frame.pw + x;
        game.draw_battle(&mut frame, &mut sprites);
        assert_eq!(frame.cur[index], FLAME, "mouth glow with flip={flip}");

        // Position the pine's top pixel over the flame with its base closer
        // to the viewer than the wyvern.
        game.world.decor.push(crate::world::Decor {
            name: "pine",
            xcenter: mouth_x,
            ybase: mouth_y + 19,
        });
        let pine_tip = sprites.get_mut("pine").unwrap().get(0, false, false, false)[0].c;
        game.draw_battle(&mut frame, &mut sprites);
        assert_eq!(frame.cur[index], pine_tip, "occlusion with flip={flip}");
    }
}

#[test]
fn floating_labels_use_bold_text_over_darkened_terrain() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    game.floater(20.0, 20.0, "-1".into(), 0xf87559, 0.5);
    game.floater(60.0, 20.0, "UPGRADED".into(), 0xe8bf63, 0.5);
    game.floater(80.0, 20.0, "+28".into(), 0xe8bf63, 0.5);

    game.spawn(Some(EnemyKind::Rat));
    game.enemies[0].x = 45.0;
    game.enemies[0].y = 38.0;
    let starting_gold = game.gold;
    game.kill_enemy(0);
    let bounty = format!("+{}", game.gold - starting_gold);
    let labels = [
        (20, "-1", 0xf87559, 0.5),
        (40, bounty.as_str(), 0xe8bf63, 0.3),
        (60, "UPGRADED", 0xe8bf63, 0.5),
        (80, "+28", 0xe8bf63, 0.5),
    ];
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();

    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    let row = ((game.oy + 20) / 4) as usize;
    for (x, label, color, opacity) in labels {
        let start_col = ((game.ox + x) / 2) as usize;
        for (offset, expected) in label.chars().enumerate() {
            let col = start_col + offset;
            let cell = &screen.tx[&(row, col)];
            let top = screen.cur[row * 2 * cols + col];
            let bottom = screen.cur[(row * 2 + 1) * cols + col];
            assert_eq!(cell.ch, expected);
            assert_eq!(cell.fg, color);
            assert!(cell.bold);
            assert!(!cell.scene_bg);
            assert_eq!(
                cell.bg,
                mix_colors(mix_colors(top, bottom, 0.5), 0, opacity)
            );
        }
    }
}

#[test]
fn selecting_the_current_tower_toggles_observation_mode() {
    let mut game = Game::new(128, 43);
    assert!(!game.observing);

    game.select_tower(0);
    assert!(game.observing);
    game.select_tower(0);
    assert!(!game.observing);

    game.select_tower(2);
    assert_eq!(game.sel, 2);
    assert!(!game.observing);
    game.select_tower(2);
    assert!(game.observing);

    // Picking a different tower leaves observation mode.
    game.select_tower(1);
    assert_eq!(game.sel, 1);
    assert!(!game.observing);
}

#[test]
fn observation_mode_blocks_building() {
    let mut game = game_with_origin_camera(128, 43);
    game.gold = 10_000;
    game.observing = true;
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile))
        .expect("a buildable tile");

    game.try_build(tile);

    assert!(!game.world.towers.contains_key(&tile));
    assert_eq!(game.gold, 10_000);
}

#[test]
fn observation_mode_hides_the_placement_ghost() {
    let mut game = game_with_origin_camera(128, 43);
    game.observing = true;
    game.observed_tower = None;
    game.cursor = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile))
        .expect("a buildable tile");

    let mut screen = Screen::new_scaled(128, 43, 2);
    screen.cur.fill(0);
    let mut sprites = load_all();
    game.draw_cursor(&mut screen, &mut sprites);

    assert!(screen.cur.iter().all(|&pixel| pixel == 0));
}

#[test]
fn observation_marker_is_blue_and_three_quarters_opaque() {
    let mut game = game_with_origin_camera(128, 43);
    game.observing = true;
    game.observed_tower = None;
    game.cursor = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile))
        .expect("a buildable tile");

    let mut screen = Screen::new(128, 43);
    screen.cur.fill(0);
    game.draw_cursor_frame(&mut screen);

    let expected = mix_colors(0, 0x7acbe7, 0.75);
    let painted: Vec<u32> = screen.cur.iter().copied().filter(|&p| p != 0).collect();
    assert!(
        !painted.is_empty(),
        "the observation marker should be visible"
    );
    assert!(
        painted.iter().all(|&pixel| pixel == expected),
        "the observation marker should be translucent blue"
    );
}

#[test]
fn observed_tower_marks_its_target_enemy() {
    let mut game = game_with_origin_camera(128, 43);
    game.world.towers.clear();
    game.enemies.clear();
    let tile = game.cursor;
    game.world
        .towers
        .insert(tile, super::Tower::new(TowerKind::Archer, tile));
    let mut enemy = super::Enemy::new(EnemyKind::Wolf, 1.0, 1);
    enemy.x = (tile.0 * crate::data::TILE + 8) as f32;
    enemy.y = (tile.1 * crate::data::TILE + 8) as f32;
    game.enemies.push(enemy);

    game.observing = true;
    game.observed_tower = Some(tile);

    let mut screen = Screen::new_scaled(128, 43, 2);
    screen.cur.fill(0);
    let mut sprites = load_all();
    game.draw_cursor(&mut screen, &mut sprites);

    // draw_spawn_marker blends 0xfa6f5c at 0.9 over the black background.
    let expected = 0xe16453;
    assert!(
        screen.cur.iter().any(|&pixel| pixel == expected),
        "the observed tower's target should have a red marker"
    );
}

#[test]
fn tower_hud_shows_bracketed_keys_and_colored_stats_with_cost_first() {
    let labels = [
        "[1] Archer Tower",
        "[2] Catapult",
        "[3] Barracks",
        "[4] Holy Chapel",
    ];
    let stats: [&[(&str, usize, u32)]; 4] = [
        &[
            ("cost 70g", 5, UI_GOLD),
            ("range 4", 6, UI_CYAN),
            ("dmg 6", 4, UI_RED),
            ("rate 1.33/s", 5, UI_GREEN),
        ],
        &[
            ("cost 85g", 5, UI_GOLD),
            ("range 3", 6, UI_CYAN),
            ("dmg 34", 4, UI_RED),
            ("rate 0.36/s", 5, UI_GREEN),
        ],
        &[
            ("cost 105g", 5, UI_GOLD),
            ("defender 1", 9, UI_CYAN),
            ("respawn 15s", 8, UI_GREEN),
        ],
        &[
            ("cost 125g", 5, UI_GOLD),
            ("range 4", 6, UI_CYAN),
            ("dmg 70", 4, UI_RED),
            ("rate 0.31/s", 5, UI_GREEN),
        ],
    ];
    for (cols, rows) in [(128, 43), (80, 24), (40, 10)] {
        let mut game = Game::new(cols, rows);
        let cards = game.tower_card_rects();
        for (index, fields) in stats.into_iter().enumerate() {
            game.select_tower(index);
            let mut screen = Screen::new(cols, rows);
            game.draw_hud(&mut screen);
            let card = cards[index];
            if card.x1 <= cols {
                assert_eq!(
                    text_position_on_row(&screen, card.y0, labels[index]),
                    Some(card.x0 + 1)
                );
                assert_eq!(card.x1 - card.x0, labels[index].len() + 2);
            }
            let (y, mut x) = if cols < 128 {
                (rows - 3, 1)
            } else {
                (rows - 2, cards.last().unwrap().x1 + 3)
            };
            for &(field, value_start, color) in fields {
                assert_eq!(text_position_on_row(&screen, y, field), Some(x));
                let value_len = field[value_start..]
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .len();
                for (i, ch) in field.chars().enumerate() {
                    let fg = if (value_start..value_start + value_len).contains(&i) {
                        color
                    } else {
                        UI_DIM
                    };
                    assert_eq!(war_cell(&screen, x + i, y), Some((ch, fg, UI_BG)));
                }
                x += field.len() + 2;
            }
            if x < cols {
                let first = TORDER[index].data().lore.chars().next().unwrap();
                assert_eq!(war_cell(&screen, x, y), Some((first, 0xa59b94, UI_BG)));
            }
        }
    }
}

#[test]
fn switching_towers_wipes_the_detail_line_instead_of_jumping() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    // Let the line that types in at battle start settle.
    game.update(LINE_WIPE_SECONDS);
    let row = rows - 2;
    let mut screen = Screen::new(cols, rows);
    game.draw_hud(&mut screen);
    assert!(text_position_on_row(&screen, row, "cost 70g").is_some());

    game.select_tower(1);
    game.update(0.0);
    let mut screen = Screen::new(cols, rows);
    game.draw_hud(&mut screen);
    assert!(
        text_position_on_row(&screen, row, "cost 70g").is_some(),
        "the old line must stay visible while the new one wipes in"
    );
    assert!(text_position_on_row(&screen, row, "cost 85g").is_none());

    game.update(LINE_WIPE_SECONDS);
    let mut screen = Screen::new(cols, rows);
    game.draw_hud(&mut screen);
    assert!(text_position_on_row(&screen, row, "cost 85g").is_some());
    assert!(text_position_on_row(&screen, row, "cost 70g").is_none());
}

#[test]
fn detail_wipe_resizes_the_hud_panel_with_the_line() {
    let (cols, rows) = (240, 43);
    let mut game = Game::new(cols, rows);
    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let detail_width = |game: &Game| {
        game.hud_panels
            .iter()
            .filter(|rect| rect.y0 == rows - 2 && rect.x0 == 0)
            .map(|rect| rect.x1)
            .max()
            .unwrap()
    };

    // Let the line that types in at battle start settle.
    game.update(LINE_WIPE_SECONDS);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let archer = detail_width(&game);

    // Holy Chapel has the longest description, so the panel must grow with it.
    game.select_tower(3);
    game.update(0.0);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert_eq!(detail_width(&game), archer, "the panel must not jump first");

    game.update(LINE_WIPE_SECONDS * 0.5);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let mid = detail_width(&game);
    assert!(mid > archer, "the panel should grow with the revealed text");

    game.update(LINE_WIPE_SECONDS * 0.5);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let chapel = detail_width(&game);
    assert!(chapel > mid, "the panel keeps growing");

    // Returning to the shorter archer line retracts the panel from its end.
    game.select_tower(0);
    game.update(0.0);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert_eq!(detail_width(&game), chapel, "the panel must not jump first");

    game.update(LINE_WIPE_SECONDS * 0.5);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let mid = detail_width(&game);
    assert!(mid < chapel, "the panel should retract with the old text");

    game.update(LINE_WIPE_SECONDS * 0.5);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert_eq!(
        detail_width(&game),
        archer,
        "the wipe should settle on the old width"
    );
}

#[test]
fn switching_hub_selection_wipes_the_detail_line_instead_of_jumping() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    // Let the gate prompt that types in on entry settle.
    game.update(LINE_WIPE_SECONDS);
    let row = rows - 2;
    let mut screen = Screen::new(cols, rows);
    game.draw_kingdom_ui(&mut screen);
    assert!(text_position_on_row(&screen, row, "WAR MAP").is_some());

    game.campaign.selected = Some(CampaignBuilding::Chapel);
    game.update(0.0);
    let mut screen = Screen::new(cols, rows);
    game.draw_kingdom_ui(&mut screen);
    assert!(
        text_position_on_row(&screen, row, "WAR MAP").is_some(),
        "the old line must stay visible while the new one wipes in"
    );
    assert!(text_position_on_row(&screen, row, "Church").is_none());

    game.update(LINE_WIPE_SECONDS);
    let mut screen = Screen::new(cols, rows);
    game.draw_kingdom_ui(&mut screen);
    assert!(text_position_on_row(&screen, row, "Church").is_some());
    assert!(text_position_on_row(&screen, row, "WAR MAP").is_none());
}

#[test]
fn hub_detail_wipe_resizes_the_hud_panel_with_the_line() {
    let (cols, rows) = (240, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let detail_width = |game: &Game| {
        game.hud_panels
            .iter()
            .filter(|rect| rect.y0 == rows - 2 && rect.x0 == 0)
            .map(|rect| rect.x1)
            .max()
            .unwrap()
    };

    // Let the gate prompt that types in on entry settle.
    game.update(LINE_WIPE_SECONDS);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let gate = detail_width(&game);

    // The Church description is longer, so the panel must grow with it.
    game.campaign.selected = Some(CampaignBuilding::Chapel);
    game.update(0.0);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert_eq!(detail_width(&game), gate, "the panel must not jump first");

    game.update(LINE_WIPE_SECONDS * 0.5);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let mid = detail_width(&game);
    assert!(mid > gate, "the panel should grow with the revealed text");

    game.update(LINE_WIPE_SECONDS * 0.5);
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    assert!(
        detail_width(&game) > mid,
        "the panel keeps growing with the wipe"
    );
}

#[test]
fn observation_mode_removes_the_tower_card_highlight() {
    let mut game = Game::new(128, 43);
    let mut screen = Screen::new(128, 43);
    let mut scene_screen = Screen::new_scaled(128, 43, 2);
    let mut sprites = load_all();

    let rect = game.tower_card_rects()[game.sel];
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let cell = screen.tx.get(&(rect.y0, rect.x0)).unwrap();
    assert_eq!(cell.bg, crate::data::UI_GOLD);

    game.observing = true;
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    let cell = screen.tx.get(&(rect.y0, rect.x0)).unwrap();
    assert_ne!(cell.bg, crate::data::UI_GOLD);
    assert_eq!(cell.fg, crate::data::UI_FG);
}

#[test]
fn placement_marker_renders_on_odd_width_viewports() {
    let (cols, rows) = (129, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();
    game.cursor = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|&(x, y)| {
            x < (cols * 2 / crate::data::TILE as usize) as i32
                && y < ((rows * 4 - 12) / crate::data::TILE as usize) as i32
                && !game.world.blocked.contains(&(x, y))
                && !game.world.towers.contains_key(&(x, y))
        })
        .unwrap();

    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    let tile_x0 = (game.ox + game.cursor.0 * crate::data::TILE + 1) / 2;
    let tile_y0 = (game.oy + game.cursor.1 * crate::data::TILE + 1) / 2;
    for &(x, y) in &[
        (tile_x0, tile_y0),
        (tile_x0 + 1, tile_y0),
        (tile_x0, tile_y0 + 1),
    ] {
        assert_eq!(screen.cur[y as usize * screen.pw + x as usize], 0xfde6a0);
    }
}

#[test]
fn placement_marker_does_not_overdraw_the_map_edge() {
    let mut game = Game::new(80, 24);
    game.cursor = (24, 12);
    // Exercise a map boundary inside the output framebuffer.
    game.clip.y1 = 88;
    let mut screen = Screen::new(80, 24);
    screen.cur.fill(0x123456);

    game.draw_cursor_frame(&mut screen);

    assert!(screen.cur[..44 * screen.pw]
        .iter()
        .any(|&pixel| pixel != 0x123456));
    assert!(screen.cur[44 * screen.pw..]
        .iter()
        .all(|&pixel| pixel == 0x123456));
}

#[test]
fn barracks_spawn_marker_renders_as_a_deployment_reticle() {
    let mut screen = Screen::new_scaled(20, 20, 2);
    let clip = Clip::full(40, 40);

    super::draw_spawn_marker(&mut screen, 20, 20, 0xfde6a0, 0.5, clip);

    let blended_color = 0x7f7350;
    assert_eq!(screen.cur[10 * screen.pw + 10], blended_color);
    assert_eq!(screen.cur[8 * screen.pw + 7], blended_color);
    assert!(screen.cur.iter().any(|&pixel| pixel == blended_color));
    assert!(screen
        .cur
        .iter()
        .all(|&pixel| pixel == 0 || pixel == blended_color));
}

#[test]
fn health_bar_keeps_terminal_pixel_size_without_downsampling() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();

    game.spawn(Some(crate::data::EnemyKind::Wolf));
    let enemy = &mut game.enemies[0];
    enemy.x = 24.0;
    enemy.y = 122.0;
    enemy.hp = enemy.maxhp * 0.5;
    let center_x = (game.ox + enemy.x as i32) / 2;
    let sprite_top =
        (game.oy + enemy.y as i32 + 7 - sprites["wolf"].h * 2 + 1 - enemy.lift.round() as i32) / 2;
    let bar_x = center_x - 4;
    let bar_y = (sprite_top - 2).div_euclid(2) * 2;
    let bar_pixel_y = bar_y + 1;
    assert_ne!(sprite_top - 2, bar_y);

    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert_eq!(
        screen.cur[bar_pixel_y as usize * screen.pw + bar_x as usize],
        0xefc75f
    );
    assert_eq!(
        screen.cur[bar_pixel_y as usize * screen.pw + (bar_x + 3) as usize],
        0xefc75f
    );
    assert_eq!(
        screen.cur[bar_pixel_y as usize * screen.pw + (bar_x + 4) as usize],
        0x100d18
    );
    assert_eq!(
        screen
            .tx
            .get(&((bar_y / 2) as usize, (bar_x + 3) as usize))
            .map(|cell| cell.ch),
        Some('1')
    );
    assert_eq!(
        screen
            .tx
            .get(&((bar_y / 2) as usize, (bar_x + 4) as usize))
            .map(|cell| cell.ch),
        Some('5')
    );
    assert_eq!(
        screen
            .tx
            .get(&((bar_y / 2) as usize, (bar_x + 3) as usize))
            .map(|cell| cell.fg),
        Some(0xefc75f)
    );
}

#[test]
fn health_bar_hp_text_can_be_hidden_without_hiding_the_bar() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    let mut sprites = load_all();
    game.show_enemy_hp = false;
    game.spawn(Some(crate::data::EnemyKind::Wolf));
    let enemy = &mut game.enemies[0];
    enemy.x = 24.0;
    enemy.y = 120.0;
    enemy.hp = enemy.maxhp * 0.5;
    let center_x = (game.ox + enemy.x as i32) / 2;
    let sprite_top =
        (game.oy + enemy.y as i32 + 7 - sprites["wolf"].h * 2 + 1 - enemy.lift.round() as i32) / 2;
    let bar_x = center_x - 4;
    let bar_y = (sprite_top - 2).div_euclid(2) * 2;
    let bar_pixel_y = bar_y + 1;
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);

    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert_eq!(
        screen.cur[bar_pixel_y as usize * screen.pw + bar_x as usize],
        0xefc75f
    );
    assert!(screen
        .tx
        .get(&((bar_y / 2) as usize, (bar_x + 1) as usize))
        .is_none());
}

#[test]
fn defender_health_bar_stays_on_barracks_and_hp_text_uses_enemy_toggle() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| !game.world.blocked.contains(tile) && !game.world.towers.contains_key(tile))
        .unwrap();
    game.try_build(tile);
    let defender = game.defenders.last_mut().unwrap();
    defender.x += crate::data::TILE as f32 * 4.0;
    defender.y += crate::data::TILE as f32 * 4.0;
    let center_x = (game.ox + tile.0 * crate::data::TILE + crate::data::TILE / 2) / 2;
    let bar_x = center_x - 4;
    let bar_y =
        ((game.oy + tile.1 * crate::data::TILE + crate::data::TILE / 2) / 2).div_euclid(2) * 2;
    let bar_pixel_y = bar_y + 1;
    let mut sprites = load_all();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);

    game.draw(&mut screen, &mut scene_screen, &mut sprites);

    assert_eq!(
        screen.cur[bar_pixel_y as usize * screen.pw + (bar_x + 7) as usize],
        0x7cb8dc
    );
    assert!(screen
        .tx
        .values()
        .any(|cell| cell.ch == '7' && cell.fg == 0x7cb8dc));
    assert!(screen
        .tx
        .values()
        .any(|cell| cell.ch == '5' && cell.fg == 0x7cb8dc));

    game.show_enemy_hp = false;
    let mut hidden_screen = Screen::new(cols, rows);
    let mut hidden_scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw(&mut hidden_screen, &mut hidden_scene_screen, &mut sprites);

    assert_eq!(
        hidden_screen.cur[bar_pixel_y as usize * hidden_screen.pw + (bar_x + 7) as usize],
        0x7cb8dc
    );
    assert!(hidden_screen.tx.values().all(|cell| cell.fg != 0x7cb8dc));
}

#[test]
fn closer_decor_and_towers_render_on_top_of_gore_particles_and_organs() {
    let (cols, rows) = (128, 43);
    let mut game = game_with_origin_camera(cols, rows);
    game.world.decor.clear();
    game.world.ponds.clear();
    game.world.towers.clear();
    let mut sprites = load_all();

    // Place a rock at xcenter=100, ybase=86 (closer to viewer than gore at ground_y=76).
    // The scene sits on a road tile so the wild darkness does not tint the
    // particle colours this test compares.
    game.world.decor.push(crate::world::Decor {
        name: "rock",
        xcenter: 100,
        ybase: 86,
    });

    // Add a gore particle at (100, 82) with ground_y = 76.
    // Because ground_y=76 < rock.ybase=86, the closer rock must occlude the gore.
    const GORE_COLOR: u32 = 0xcc0011;
    game.parts.push(super::Particle {
        x: 100.0,
        y: 82.0,
        vx: 0.0,
        vy: 0.0,
        life: 1.0,
        maxlife: 1.0,
        cols: &[GORE_COLOR],
        grav: 0.0,
        size: 1,
        emis: false,
        vertical_bounds: None,
        ground_y: 76.0,
        in_front_at_equal_depth: false,
    });

    let mut screen = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut screen, &mut sprites);

    let screen_x = (game.ox + 100) / screen.coord_scale;
    let screen_y = (game.oy + 82) / screen.coord_scale;
    let pixel = screen.cur[screen_y as usize * screen.pw + screen_x as usize];
    assert_ne!(
        pixel, GORE_COLOR,
        "closer rock should occlude gore particle behind it"
    );

    // Conversely, when the rock is behind the gore (rock at ybase=66, gore at ground_y=76),
    // the gore particle in front should render on top of the rock.
    game.world.decor[0].ybase = 66;
    game.parts[0].y = 64.0;
    game.parts[0].ground_y = 76.0;
    let mut screen2 = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut screen2, &mut sprites);

    let screen_x2 = (game.ox + 100) / screen2.coord_scale;
    let screen_y2 = (game.oy + 64) / screen2.coord_scale;
    let pixel2 = screen2.cur[screen_y2 as usize * screen2.pw + screen_x2 as usize];
    assert_eq!(
        pixel2, GORE_COLOR,
        "gore particle in front should render on top of rock behind it"
    );
}

#[test]
fn gate_tile_renders_on_the_battlefield() {
    let (cols, rows) = (160, 50);
    let mut game = Game::new(cols, rows);
    let mut sprites = crate::sprites::load_all();

    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    game.draw_battle(&mut scene_screen, &mut sprites);

    let (cx, cy) = game.world.castle;
    let gate_screen_x =
        (game.ox + cx * crate::data::TILE + crate::data::TILE / 2) / scene_screen.coord_scale;
    let gate_screen_y =
        (game.oy + cy * crate::data::TILE + crate::data::TILE / 2) / scene_screen.coord_scale;
    let pixel = scene_screen.cur[gate_screen_y as usize * scene_screen.pw + gate_screen_x as usize];
    assert_ne!(
        pixel,
        crate::data::UI_BG,
        "Gate tile should render on battlefield"
    );

    // Verify defeat when the last life is lost.
    game.lives = 1;
    game.spawn(Some(EnemyKind::Wolf));
    let last_idx = game.enemies.len() - 1;
    game.enemies[last_idx].s = game.world.total;
    game.update(0.01);
    assert_eq!(game.lives, 0);
    assert_eq!(game.level_state, LevelState::Defeat);
}

#[test]
fn different_enemies_tear_different_holes_in_the_gate() {
    let rat = EnemyKind::Rat.data().gate_damage;
    let boar = EnemyKind::Boar.data().gate_damage;
    let drake = EnemyKind::Drake.data().gate_damage;
    assert!(rat < boar && boar < drake);

    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    game.spawn(Some(EnemyKind::Drake));
    let last_idx = game.enemies.len() - 1;
    game.enemies[last_idx].s = game.world.total;
    game.update(0.01);

    assert_eq!(game.lives, 20 - drake);
}

fn screen_contains_text(screen: &Screen, needle: &str) -> bool {
    (0..screen.rows).any(|row| {
        let line: String = (0..screen.cols)
            .map(|col| screen.tx.get(&(row, col)).map_or(' ', |cell| cell.ch))
            .collect();
        line.contains(needle)
    })
}

#[test]
fn bestiary_shows_recorded_kills_together_after_restart() {
    let mut game = Game::new(128, 43);
    let mut sprites = load_all();
    let mut screen = Screen::new(128, 43);
    game.open_bestiary();
    game.draw_bestiary(&mut screen, &mut sprites);
    assert!(!screen_contains_text(&screen, "Rat"));
    game.go_to_scene(Scene::Battle);
    for kind in [EnemyKind::Wolf, EnemyKind::Rat, EnemyKind::Wolf] {
        game.spawn(Some(kind));
        let idx = game.enemies.len() - 1;
        game.hit_enemy(idx, 9999, 1.0);
    }
    game.spawn(Some(EnemyKind::Boar));
    let boar = game.enemies.last_mut().unwrap();
    boar.bleed_timer = 2.0;
    boar.bleed_dps = 9999.0;
    game.update(0.1);
    assert_eq!(
        game.discoveries,
        [EnemyKind::Wolf, EnemyKind::Rat, EnemyKind::Boar]
    );
    game.restart_level();
    game.open_bestiary();
    let mut screen = Screen::new(128, 43);
    game.draw_bestiary(&mut screen, &mut sprites);
    for name in ["Grey Wolf", "Rat", "Boar"] {
        assert!(screen_contains_text(&screen, name));
    }
    assert!(!screen_contains_text(&screen, "Fell Wyvern"));
}

#[test]
fn bestiary_renders_small_viewports_without_panicking() {
    for (cols, rows) in [(128, 43), (80, 24), (60, 20), (45, 12), (40, 10)] {
        let mut game = Game::new(cols, rows);
        game.scene = Scene::Bestiary;
        let mut sprites = load_all();
        game.discoveries = crate::data::ORDER.to_vec();
        let mut screen = Screen::new(cols, rows);
        game.draw_bestiary(&mut screen, &mut sprites);
        assert!(screen_contains_text(&screen, "Rat"));
        game.bestiary_scroll = i32::MAX;
        let mut screen = Screen::new(cols, rows);
        game.draw_bestiary(&mut screen, &mut sprites);
        assert!(game.bestiary_scroll > 0);
        let last = game.discoveries.last().unwrap().data();
        assert!(screen_contains_text(
            &screen,
            &format!("Gate {}", last.gate_damage)
        ));
    }
}

#[test]
fn arrows_follow_stable_enemy_ids_after_earlier_enemies_are_removed() {
    let mut game = Game::new(128, 43);
    game.enemies.clear();
    game.projs.clear();
    for seed in 1..=3 {
        let mut enemy = super::Enemy::new(EnemyKind::Wolf, 1.0, seed);
        enemy.x = 80.0 + seed as f32 * 10.0;
        enemy.y = 80.0;
        game.enemies.push(enemy);
    }

    let target_id = game.enemies[2].id;
    let (tx, ty) = game.enemies[2].aim();
    game.projs.push(super::Projectile::Arrow {
        x: tx,
        y: ty,
        dx: 1.0,
        dy: 0.0,
        tgt_id: target_id,
        dmg: 7,
        armor_pen: 1.0,
        tx,
        ty,
        execute: Default::default(),
        pierce: 0,
        pierce_damage_pct: 0.0,
        bleed_dps: 0.0,
        bleed_secs: 0.0,
    });

    // Removing the first enemy shifts every later index; the arrow must
    // still hit the enemy it was fired at.
    game.enemies.remove(0);
    let intended_hp = game.enemies[1].hp;
    let other_hp = game.enemies[0].hp;
    game.update_projectiles(0.1);

    assert_eq!(game.enemies[1].hp, intended_hp - 7.0);
    assert_eq!(game.enemies[0].hp, other_hp);
    assert!(game.projs.is_empty());
}

#[test]
fn barracks_with_a_blocked_spawn_tile_recharges_instead_of_retrying_every_frame() {
    let mut game = Game::new(128, 43);
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    game.gold = 10_000;
    let (spawn_tile, barracks, blocked_barracks) =
        shared_spawn_tiles(&game).expect("two buildable tiles should share a path tile");
    game.try_build(barracks);
    assert_eq!(game.world.closest_path_tile(barracks), Some(spawn_tile));

    game.defenders.clear();
    assert!(game.spawn_defender(blocked_barracks, 0));
    game.world.towers.get_mut(&barracks).unwrap().reinforce_cds[0] = 0.0;

    game.update_barracks(0.0);

    assert_eq!(
        game.world.towers[&barracks].reinforce_cds[0],
        BARRACKS_RECHARGE
    );
    assert!(game
        .defenders
        .iter()
        .all(|defender| defender.barracks != barracks));
}

fn build_for_wave(game: &mut Game, kind: TowerKind, tile: (i32, i32)) -> (i32, i32) {
    game.sel = TORDER.iter().position(|&k| k == kind).unwrap();
    let gold = game.gold;
    // Decorative scenery changes between versions, so fall back to the
    // nearest open tile instead of hard-coding an exact build spot.
    let build_tile = if game.world.blocked.contains(&tile) || game.world.towers.contains_key(&tile)
    {
        (0..game.world.tw)
            .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
            .filter(|t| !game.world.blocked.contains(t) && !game.world.towers.contains_key(t))
            .min_by_key(|t| (t.0 - tile.0).abs() + (t.1 - tile.1).abs())
            .expect("a buildable tile")
    } else {
        tile
    };
    game.try_build(build_tile);
    assert!(
        game.world.towers.contains_key(&build_tile),
        "failed to build {kind:?} at {build_tile:?} with {gold} gold"
    );
    build_tile
}

fn play_wave(game: &mut Game) {
    if !game.wave_active {
        game.start_next_wave();
    }
    let wave = game.wave;
    let mut elapsed = 0.0;
    while game.level_state == LevelState::Playing
        && game.wave == wave
        && !(game.wave_spawned_all && game.enemies.is_empty())
    {
        game.update(1.0 / 30.0);
        elapsed += 1.0 / 30.0;
        assert!(elapsed < 240.0, "wave took too long");
    }
    // Resolve victory after the final enemy leaves the field.
    game.update_waves(0.0);
}

/// The economy and the tower unlocks are tuned so this build order can
/// clear all five waves without letting the gate fall.
#[test]
fn intended_build_order_can_beat_the_level() {
    let mut game = Game::new(128, 43);
    game.auto = false;

    // Start with an archer for the boars and a catapult for the rat swarm.
    build_for_wave(&mut game, TowerKind::Archer, (7, 6));
    build_for_wave(&mut game, TowerKind::Catapult, (9, 10));
    play_wave(&mut game);

    play_wave(&mut game);
    play_wave(&mut game);

    // Wave 4: place a chapel where the road doubles back to counter the drake.
    let chapel = build_for_wave(&mut game, TowerKind::Chapel, (27, 6));
    play_wave(&mut game);

    // Strengthen the chapel once the overlapping waves fund the upgrade.
    let cost = game.world.towers[&chapel].upgrade_cost();
    for _ in 0..(240 * 30) {
        if game.gold >= cost || game.level_state != LevelState::Playing {
            break;
        }
        game.update(1.0 / 30.0);
    }
    assert_eq!(game.level_state, LevelState::Playing);
    game.upgrade_tower(chapel);
    assert_eq!(game.world.towers[&chapel].level, 2);
    play_wave(&mut game);

    assert_eq!(game.level_state, LevelState::Victory);
    assert!(game.lives > 0);
}

#[test]
fn tower_range_fades_in_after_the_cursor_rests() {
    let mut game = Game::new(128, 43);
    game.paused = true;
    let tile = game.cursor;

    assert_eq!(game.range_opacity(), 0.0);
    game.update(0.05);
    assert_eq!(game.range_opacity(), 0.0);
    game.update(0.05);
    assert!(
        game.range_opacity() < 0.01,
        "range should still be hidden at 0.1s"
    );

    game.update(0.1);
    let mid = game.range_opacity();
    assert!(
        (mid - 0.5).abs() < 0.01,
        "range should be half faded at 0.2s"
    );

    game.update(0.1);
    assert_eq!(game.range_opacity(), 1.0);

    // Moving to another tile restarts the delay.
    game.cursor = (tile.0 + 1, tile.1);
    game.update(0.01);
    assert_eq!(game.range_opacity(), 0.0);
    game.update(0.1);
    assert!(game.range_opacity() < 0.01);
    game.update(0.05);
    assert!(game.range_opacity() > 0.0);

    // Changing tower selection restarts the fade too.
    game.update(0.3);
    assert_eq!(game.range_opacity(), 1.0);
    game.sel = (game.sel + 1) % 4;
    game.update(0.01);
    assert_eq!(game.range_opacity(), 0.0);
}

#[test]
fn war_map_and_result_panel_draw_at_common_terminal_sizes() {
    for (cols, rows) in [(128, 43), (80, 24), (40, 10)] {
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        game.open_war_table();
        assert!(!game.war_table_row_rects().is_empty());
        let mut sprites = load_all();
        let mut screen = Screen::new(cols, rows);
        let mut scene_screen = Screen::new_scaled(cols, rows, 2);
        game.draw(&mut screen, &mut scene_screen, &mut sprites);
        assert!(
            screen_contains_text(&screen, "WAR MAP"),
            "War Map header should draw at {cols}x{rows}"
        );

        game.close_war_table();
        game.begin_run(0);
        game.level_state = LevelState::Victory;
        game.draw(&mut screen, &mut scene_screen, &mut sprites);
        assert!(
            screen_contains_text(&screen, "Battlefield secured"),
            "victory panel should draw at {cols}x{rows}"
        );
        // Every clickable result row must stay inside the panel above its
        // footer hint.
        for (_, rect) in game.result_action_rects() {
            assert!(rect.y1 <= rows.saturating_sub(2).max(1));
        }
    }
}

#[test]
fn defeat_and_endless_reports_show_the_run_outcome() {
    for (cols, rows) in [(128, 43), (40, 10)] {
        let mut game = Game::new(cols, rows);
        let mut screen = Screen::new(cols, rows);
        game.begin_run(0);
        game.level_state = LevelState::Defeat;
        game.kills = 37;
        game.draw_level_banner(&mut screen);
        assert!(screen_contains_text(&screen, "Enemies slain  37"));
        assert!(screen_contains_text(&screen, "Defenses breached"));
        game.begin_endless();
        assert!(!matches!(game.run_stat, super::RunStat::WavesSkipped(_)));
        let stat = game.run_stat.to_string();
        game.level_state = LevelState::Defeat;
        for (waves, summary) in [
            (0, "Expedition ended on wave 1"),
            (1, "1 wave cleared"),
            (3, "3 waves cleared"),
        ] {
            game.endless_result = Some((waves, waves));
            game.draw_level_banner(&mut screen);
            assert!(screen_contains_text(&screen, "Endless expedition complete"));
            assert!(screen_contains_text(&screen, &stat));
            assert!(screen_contains_text(&screen, summary));
            assert!(screen_contains_text(&screen, "Enemies slain  0"));
        }
    }
}

#[test]
fn menu_draws_at_normal_and_small_terminal_sizes() {
    for (cols, rows) in [(128, 43), (80, 24), (40, 10)] {
        let mut game = Game::new(cols, rows);
        let mut screen = Screen::new(cols, rows);
        let mut scene_screen = Screen::new_scaled(cols, rows, 2);
        let mut sprites = load_all();
        game.draw_hud(&mut screen);
        assert_eq!(
            war_cell(&screen, 1, rows - 1),
            Some(('E', UI_DIM, 0x34323a))
        );
        assert_eq!(war_cell(&screen, 6, rows - 1), Some(('M', UI_FG, UI_BG)));
        assert!(screen.tx[&(rows - 1, 1)].bold);
        assert!(!screen.tx[&(rows - 1, 6)].bold);
        assert!(game.menu_icon_rect().contains(9, rows - 1));
        assert!(!screen_contains_text(&screen, "Esc menu"));
        assert!(text_position_on_row(&screen, rows - 1, "Arrows move").is_none());
        if cols >= 80 {
            for key in ["Enter", "1–4", "Shift+"] {
                let x = text_position_on_row(&screen, rows - 1, key).unwrap();
                let cap = &screen.tx[&(rows - 1, x)];
                assert_eq!(cap.bg, 0x34323a);
                assert!(cap.bold);
            }
            assert!(text_position_on_row(&screen, rows - 1, "Build").is_some());
            assert!(text_position_on_row(&screen, rows - 1, "Pan").is_some());
        }

        game.open_menu();
        game.draw(&mut screen, &mut scene_screen, &mut sprites);
        assert_eq!(
            war_cell(&screen, 1, rows - 1),
            Some(('E', UI_DIM, 0x34323a))
        );
        assert_eq!(war_cell(&screen, 6, rows - 1), Some(('M', UI_FG, UI_BG)));
        assert!(
            screen.tx.values().any(|cell| cell.ch == '▶'),
            "menu should draw a selected item at {cols}x{rows}"
        );
    }

    // The menu must also be drawable (without panicking) on a too-small screen.
    let (cols, rows) = (20, 6);
    let mut game = Game::new(cols, rows);
    game.open_menu();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
}

#[test]
fn menu_pages_draw_keycaps_in_the_footer() {
    for cols in [44, 80] {
        let rows = 24;
        let mut game = Game::new(cols, rows);
        let mut screen = Screen::new(cols, rows);
        let mut check_footer = |game: &Game, enter_label, esc_label| {
            let row = game.menu_panel_rect(cols, rows).y1 - 2;
            game.draw_menu(&mut screen);
            let padding = usize::from(cols == 80);
            for key in ["↑/↓", "Enter", "Esc"] {
                let col = text_position_on_row(&screen, row, key).unwrap();
                for x in col - padding..col + key.chars().count() + padding {
                    let cap = &screen.tx[&(row, x)];
                    assert_eq!(cap.bg, 0x34323a);
                    assert!(cap.bold);
                }
            }
            for label in ["navigate", enter_label, esc_label] {
                let col = text_position_on_row(&screen, row, label).unwrap();
                let cell = &screen.tx[&(row, col)];
                assert_eq!(cell.bg, crate::data::UI_PANEL);
                assert!(!cell.bold);
            }
        };
        game.open_menu();
        check_footer(&game, "select", "close");
        game.activate_menu_item(4);
        check_footer(&game, "change", "close");
        game.open_quit_confirmation();
        check_footer(&game, "select", "cancel");
        game.open_kingdom();
        game.open_menu();
        check_footer(&game, "select", "close");
    }
}

// Tower upgrades and targeting

#[test]
fn upgrading_a_barracks_strengthens_its_existing_defender() {
    let mut game = game_with_barracks(128, 43);
    let tile = *game
        .world
        .towers
        .iter()
        .find(|(_, tower)| tower.kind == TowerKind::Barracks)
        .map(|(tile, _)| tile)
        .expect("the test built a barracks");
    let upgrade = TowerKind::Barracks.upgrade();
    game.gold = upgrade.cost;
    let old_hp = game.defenders[0].hp;
    let old_max = game.defenders[0].max_hp;

    game.upgrade_tower(tile);

    assert_eq!(
        game.defenders[0].max_hp,
        old_max + upgrade.defender_hp_bonus
    );
    assert_eq!(game.defenders[0].hp, old_hp + upgrade.defender_hp_bonus);
}

#[test]
fn boss_moves_at_half_speed_when_engaged_with_defender() {
    let mut game = game_with_barracks(128, 43);
    game.auto = false;
    game.enemies.clear();
    game.level_state = LevelState::Playing;

    let barracks = game.defenders[0].barracks;
    let spawn_tile = game.world.closest_path_tile(barracks).unwrap();
    game.defenders[0].x = (spawn_tile.0 * crate::data::TILE + 8) as f32;
    game.defenders[0].y = (spawn_tile.1 * crate::data::TILE + 8) as f32;
    game.defenders[0].spawn_time = 0.0;
    game.defenders[0].hp = 1000.0;
    game.defenders[0].max_hp = 1000.0;

    let def_x = game.defenders[0].x;
    let def_y = game.defenders[0].y;

    let mut enemy = super::Enemy::new(EnemyKind::Minotaur, 1.0, 1);
    enemy.x = def_x;
    enemy.y = def_y;
    enemy.s = 10.0;
    game.enemies.push(enemy);

    assert_eq!(game.defender_engagements(), vec![Some(0)]);

    let initial_s = game.enemies[0].s;
    game.update(0.1);

    // If Minotaur was stopped like a normal enemy, s wouldn't change.
    // At 50% speed, s must advance:
    assert!(
        game.enemies[0].s > initial_s,
        "boss should continue advancing while engaged"
    );
}

#[test]
fn normal_enemy_stops_completely_when_engaged_with_defender() {
    let mut game = game_with_barracks(128, 43);
    game.auto = false;
    game.enemies.clear();
    game.level_state = LevelState::Playing;

    let barracks = game.defenders[0].barracks;
    let spawn_tile = game.world.closest_path_tile(barracks).unwrap();
    game.defenders[0].x = (spawn_tile.0 * crate::data::TILE + 8) as f32;
    game.defenders[0].y = (spawn_tile.1 * crate::data::TILE + 8) as f32;
    game.defenders[0].spawn_time = 0.0;
    game.defenders[0].hp = 1000.0;
    game.defenders[0].max_hp = 1000.0;

    let def_x = game.defenders[0].x;
    let def_y = game.defenders[0].y;

    let mut enemy = super::Enemy::new(EnemyKind::Wolf, 1.0, 1);
    enemy.x = def_x;
    enemy.y = def_y;
    enemy.s = 10.0;
    game.enemies.push(enemy);

    assert_eq!(game.defender_engagements(), vec![Some(0)]);

    let initial_s = game.enemies[0].s;
    game.update(0.1);

    assert_eq!(
        game.enemies[0].s, initial_s,
        "standard enemy must stop completely while engaged"
    );
}

#[test]
fn upgrades_charge_the_configured_cost_and_apply_stats_up_to_the_level_cap() {
    let mut game = Game::new(128, 43);
    let tile = (0, 0);

    for kind in TowerKind::ALL {
        game.world
            .towers
            .insert(tile, super::Tower::new(kind, tile));
        let base = kind.data();
        for level in 2..=MAX_TOWER_LEVEL {
            let upgrade = kind.upgrade_for_level(level).unwrap();

            game.gold = upgrade.cost - 1;
            game.upgrade_tower(tile);
            assert_eq!(game.world.towers[&tile].level, level - 1);
            assert_eq!(game.gold, upgrade.cost - 1);

            game.gold = upgrade.cost;
            game.upgrade_tower(tile);
            let tower = &game.world.towers[&tile];
            assert_eq!(tower.level, level);
            assert_eq!(game.gold, 0);
            assert_eq!(tower.range_px(), base.rng + upgrade.range_bonus);

            if kind == TowerKind::Barracks {
                assert_eq!(tower.defender_hp(), DEFENDER_HP + upgrade.defender_hp_bonus);
                assert_eq!(
                    tower.defender_damage(),
                    DEFENDER_DAMAGE + upgrade.damage_bonus
                );
                assert_eq!(
                    tower.reinforce_time(),
                    upgrade.reinforce_time.unwrap_or(BARRACKS_RECHARGE)
                );
                assert_eq!(
                    tower.defender_attack_cd(),
                    DEFENDER_ATTACK_CD / upgrade.attack_speed_mult
                );
            } else {
                assert_eq!(tower.damage(), base.dmg + upgrade.damage_bonus);
                assert_eq!(
                    tower.armor_pen(),
                    upgrade.armor_pen.unwrap_or(base.armor_pen)
                );
                let fire_rate = upgrade.fire_rate.or_else(|| base.fire_rate());
                assert_eq!(tower.fire_rate(), fire_rate);
                assert_eq!(
                    tower.fire_cd(),
                    fire_rate.map_or(base.cd, |rate| 1.0 / rate)
                );
            }
        }

        game.gold = 10_000;
        game.upgrade_tower(tile);
        assert_eq!(game.world.towers[&tile].level, MAX_TOWER_LEVEL);
        assert_eq!(game.gold, 10_000);
    }
}

#[test]
fn killing_shot_executes_below_the_health_threshold_at_impact() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 100;
    for node in [0, 4, 5] {
        game.campaign
            .purchase_node(CampaignBuilding::ArcheryRange, node)
            .unwrap();
    }
    game.start_level(0);
    let tile = (0, 0);
    let mut archer = archer_at(100, 100);
    archer.campaign = game.campaign_bonuses.for_tower(TowerKind::Archer);
    game.world.towers.insert(tile, archer);

    for (kind, hp_fraction, executed) in [
        (EnemyKind::Wolf, 0.149, true),
        (EnemyKind::Wolf, 0.15, false),
        (EnemyKind::Minotaur, 0.10, false),
        (EnemyKind::Minotaur, 0.05, false),
        (EnemyKind::Minotaur, 0.049, true),
    ] {
        game.enemies.clear();
        push_enemy(&mut game, kind, 10.0, 1000.0, 100.0, 100.0, 1);
        let kills_before = game.kills;
        game.fire_at(tile, 0);
        let hp_at_impact = game.enemies[0].maxhp * hp_fraction;
        game.enemies[0].hp = hp_at_impact;

        game.update_projectiles(1.0);

        let enemy = &game.enemies[0];
        assert_eq!(enemy.alive, !executed, "{kind:?} at {hp_fraction}");
        assert_eq!(game.kills, kills_before + i32::from(executed));
        if executed {
            assert_eq!(enemy.hp, 0.0);
        } else {
            assert!(enemy.hp < hp_at_impact);
        }
    }
}

#[test]
fn campaign_signature_perks_reach_arrows() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    let tile = (0, 0);
    let mut tower = archer_at(100, 100);
    tower.campaign.execute.normal = 0.15;
    tower.campaign.pierce = 1;
    tower.campaign.pierce_damage_pct = 0.35;
    tower.campaign.bleed_dps = 1.5;
    tower.campaign.bleed_secs = 3.0;
    game.world.towers.insert(tile, tower);
    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 100.0, 100.0, 100.0, 1);
    push_enemy(&mut game, EnemyKind::Wolf, 20.0, 1000.0, 112.0, 100.0, 2);
    game.enemies[1].hp = 100.0;

    game.fire_at(tile, 0);

    assert_eq!(game.projs.len(), 1);
    game.update_projectiles(1.0);
    assert!(game.enemies[0].alive);
    assert_eq!(game.enemies[0].bleed_dps, 1.5);
    assert_eq!(game.enemies[0].bleed_timer, 3.0);
    assert!(
        !game.enemies[1].alive,
        "the piercing hit executes its target"
    );
}

#[test]
fn heavy_impact_boosts_damage_only_in_the_inner_third_of_the_blast() {
    let mut game = Game::new(128, 43);
    for (inner_splash_damage_pct, splash_air_pct, expected_damage) in [
        (0.0, 0.0, [60.0, 50.0, 49.0, 0.0]),
        (0.25, 0.0, [75.0, 62.0, 49.0, 0.0]),
        (0.25, 0.5, [75.0, 62.0, 49.0, 38.0]),
    ] {
        game.enemies.clear();
        push_enemy(&mut game, EnemyKind::Wolf, 10.0, 100.0, 100.0, 100.0, 1);
        // Place one target exactly on the inner-third rim and one just beyond
        // it, letting the shared vertical ratio define the offsets.
        let splash_radius = 60.0;
        let inner_radius = splash_radius / 3.0;
        let inner_y = 100.0 + inner_radius * GROUND_VERTICAL_RATIO;
        let outer_y = 100.0 + (inner_radius + 1.0) * GROUND_VERTICAL_RATIO;
        push_enemy(&mut game, EnemyKind::Wolf, 10.0, 100.0, 100.0, inner_y, 2);
        push_enemy(&mut game, EnemyKind::Wolf, 10.0, 100.0, 100.0, outer_y, 3);
        push_enemy(&mut game, EnemyKind::Harpy, 20.0, 100.0, 100.0, 100.0, 4);
        game.projs.push(super::Projectile::Boulder {
            x0: 100.0,
            y0: 100.0,
            x1: 100.0,
            y1: 100.0,
            x: 100.0,
            y: 100.0,
            h: 0.0,
            t: 1.0,
            cap_t: 1.0,
            dmg: 60,
            armor_pen: 1.0,
            splash_radius: 60.0,
            splash_air_pct,
            inner_splash_damage_pct,
        });
        game.update_projectiles(0.0);
        for (enemy, damage) in game.enemies.iter().zip(expected_damage) {
            assert_eq!(enemy.hp, enemy.maxhp - damage);
        }
    }
}

#[test]
fn banner_guard_keeps_a_reserve_until_the_field_defender_falls() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 10_000;
    let tree = upgrade_tree(CampaignBuilding::TrainingCamp);
    for node in 0..tree.nodes.len() {
        game.campaign
            .purchase_node(CampaignBuilding::TrainingCamp, node)
            .expect("nodes are ordered parents-first");
    }
    game.start_level(0);
    game.gold = 10_000;
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Barracks)
        .unwrap();
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| {
            !game.world.blocked.contains(tile) && game.world.closest_path_tile(*tile).is_some()
        })
        .expect("a buildable barracks tile");
    game.try_build(tile);
    assert_eq!(game.defenders.len(), 1);
    game.update_barracks(BARRACKS_RECHARGE);
    assert_eq!(game.defenders.len(), 1);

    // Both guards fall in quick succession. Only the first loss has a reserve.
    for slot in 0..2 {
        assert_eq!(game.defenders[0].slot, slot);
        game.defenders[0].hp = 1.0;
        game.defenders[0].spawn_time = 0.0;
        let mut troll = super::Enemy::new(EnemyKind::Troll, 1.0, 2);
        troll.x = game.defenders[0].x;
        troll.y = game.defenders[0].y;
        game.enemies = vec![troll];
        game.update_defender_combat(0.1);
        assert!(game.defenders.is_empty());
        game.update_barracks(0.0);
        assert_eq!(game.defenders.len(), usize::from(slot == 0));
    }
    game.update_barracks(BARRACKS_RECHARGE - 0.1);
    assert!(game.defenders.is_empty());
    game.update_barracks(0.2);
    assert_eq!(game.defenders.len(), 1);
}

#[test]
fn archery_kingdom_tree_reaches_a_built_archer() {
    let (cols, rows) = (128, 43);
    let data = TowerKind::Archer.data();
    let upgraded_range = data.rng * 1.10;
    let mut game = Game::new(cols, rows);
    game.campaign.currency = 10_000;
    let kingdom = crate::campaign::upgrade_tree_kind(
        CampaignBuilding::ArcheryRange,
        UpgradeTreeKind::Kingdom,
    );
    for node in 0..kingdom.nodes.len() {
        game.campaign
            .purchase_node_in(
                CampaignBuilding::ArcheryRange,
                UpgradeTreeKind::Kingdom,
                node,
            )
            .expect("nodes are ordered parents-first");
    }
    game.start_level(0);
    game.camera = (0, 0);
    game.layout(cols, rows);
    game.gold = 10_000;
    game.sel = TORDER
        .iter()
        .position(|&kind| kind == TowerKind::Archer)
        .unwrap();
    let tile = (0..game.world.tw)
        .flat_map(|x| (0..game.world.th).map(move |y| (x, y)))
        .find(|tile| {
            let (x, y) = *tile;
            game.buildable(*tile, TowerKind::Archer)
                && !game.world.courtyard.contains(tile)
                && game.clip.contains(
                    game.ox + x * TILE + TILE / 2 + upgraded_range.ceil() as i32 + 2,
                    game.oy + y * TILE + TILE / 2,
                )
        })
        .expect("a buildable archer tile");
    game.cursor = tile;
    game.update_range_fade(0.0);
    game.update_range_fade(0.4);
    let mut preview = Screen::new_scaled(cols, rows, 2);
    game.draw_cursor(&mut preview, &mut load_all());
    game.try_build(tile);

    let archer = game.world.towers.get(&tile).expect("the archer was built");
    // The Royal Hunt: +3% damage, +10% range, +10% armour penetration.
    assert!((archer.range_px() - upgraded_range).abs() < 0.001);
    // The rightmost point of the preview ellipse uses the built archer's radius.
    let x = ((game.ox + archer.cx + 1) / 2) as f32 + archer.range_px() / 2.0;
    let y = (game.oy + archer.cy + 1) / 2;
    assert_ne!(
        preview.cur[y as usize * preview.pw + x.round() as usize],
        0,
        "the placement preview should reach the upgraded range"
    );
    assert!((archer.armor_pen() - (data.armor_pen + 0.10)).abs() < 0.001);
    assert_eq!(
        archer.damage(),
        ((data.dmg as f32) * 1.03).round().max(1.0) as i32
    );
}

#[test]
fn chapel_and_kingdom_trees_pay_off_at_run_start_and_on_kills() {
    let mut game = Game::new(128, 43);
    game.campaign.currency = 10_000;
    for node in 0..upgrade_tree(CampaignBuilding::Chapel).nodes.len() {
        game.campaign
            .purchase_node(CampaignBuilding::Chapel, node)
            .unwrap();
    }
    for node in 0..crate::campaign::upgrade_tree_kind(
        CampaignBuilding::Chapel,
        crate::campaign::UpgradeTreeKind::Kingdom,
    )
    .nodes
    .len()
    {
        game.campaign
            .purchase_node_in(
                CampaignBuilding::Chapel,
                crate::campaign::UpgradeTreeKind::Kingdom,
                node,
            )
            .unwrap();
    }
    for node in 0..crate::campaign::upgrade_tree_kind(
        CampaignBuilding::TrainingCamp,
        crate::campaign::UpgradeTreeKind::Kingdom,
    )
    .nodes
    .len()
    {
        game.campaign
            .purchase_node_in(
                CampaignBuilding::TrainingCamp,
                crate::campaign::UpgradeTreeKind::Kingdom,
                node,
            )
            .unwrap();
    }
    game.start_level(0);
    // The chapel tower tree no longer touches gate lives; its kingdom tree's
    // Grace branch adds 15.
    assert_eq!(game.max_lives, crate::game::BASE_LIVES + 15);
    assert_eq!(game.lives, game.max_lives);
    // Gate Ward and Blessed Walls empower courtyard towers.
    assert!((game.campaign_bonuses.kingdom.courtyard_tower_pct - 1.0).abs() < 0.001);
    let chapel = game.campaign_bonuses.for_tower(TowerKind::Chapel);
    assert!((chapel.armor_damage_pct - 0.50).abs() < 0.001);
    assert!((chapel.slow_pct - 0.20).abs() < 0.001);
    // Both kingdom trees fund the opening battle.
    assert_eq!(game.campaign_bonuses.kingdom.starting_gold, 100);
    assert_eq!(game.gold, 200 + 100);

    let base_bounty = EnemyKind::Rat.data().bounty as f32;
    let expected = (base_bounty * 1.2).round() as i32;
    game.enemies.clear();
    game.spawn_enemy(EnemyKind::Rat);
    let before = game.gold;
    game.kill_enemy(0);
    assert_eq!(game.gold - before, expected);
}

fn archer_at(cx: i32, cy: i32) -> super::Tower {
    let mut tower = super::Tower::new(TowerKind::Archer, (0, 0));
    tower.cx = cx;
    tower.cy = cy;
    tower
}

fn push_enemy(game: &mut Game, kind: EnemyKind, s: f32, hp: f32, x: f32, y: f32, seed: u64) {
    let mut enemy = super::Enemy::new(kind, 1.0, seed);
    enemy.s = s;
    enemy.hp = hp;
    enemy.maxhp = hp;
    enemy.x = x;
    enemy.y = y;
    enemy.alive = true;
    game.enemies.push(enemy);
}

#[test]
fn target_modes_choose_the_expected_enemy() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    let tile = (0, 0);
    game.world.towers.insert(tile, archer_at(100, 100));

    // e0 is closest and earliest; e1 is furthest and weakest; e2 is strongest.
    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 50.0, 100.0, 100.0, 1);
    push_enemy(&mut game, EnemyKind::Wolf, 30.0, 20.0, 110.0, 100.0, 2);
    push_enemy(&mut game, EnemyKind::Wolf, 20.0, 80.0, 140.0, 100.0, 3);

    let expected = [
        (TargetMode::First, 1),
        (TargetMode::Last, 0),
        (TargetMode::Strongest, 2),
        (TargetMode::Weakest, 1),
        (TargetMode::Closest, 0),
    ];
    for (mode, want) in expected {
        game.world.towers.get_mut(&tile).unwrap().target_mode = mode;
        assert_eq!(game.tower_target(tile), Some(want), "{mode:?}");
    }
}

#[test]
fn catapult_still_ignores_flyers_when_targeting() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    let tile = (0, 0);
    let mut tower = super::Tower::new(TowerKind::Catapult, tile);
    tower.cx = 100;
    tower.cy = 100;
    game.world.towers.insert(tile, tower);

    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 30.0, 100.0, 100.0, 1);
    push_enemy(&mut game, EnemyKind::Harpy, 40.0, 70.0, 100.0, 100.0, 2);

    assert_eq!(game.tower_target(tile), Some(0));
}

#[test]
fn catapult_impact_ring_sits_just_inside_the_damage_radius() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    game.fx.clear();
    let tile = (10, 8);
    let mut tower = super::Tower::new(TowerKind::Catapult, tile);
    tower.cx = tile.0 * crate::data::TILE + 8;
    tower.cy = tile.1 * crate::data::TILE + 8;
    let splash_radius = tower.splash_radius();
    game.world.towers.insert(tile, tower);
    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 1000.0, 200.0, 200.0, 1);

    game.fire_at(tile, 0);
    for _ in 0..200 {
        game.update_projectiles(0.05);
        if game.projs.is_empty() {
            break;
        }
    }

    let (ring, ry_scale) = game
        .fx
        .iter()
        .find_map(|fx| match fx {
            super::Fx::Ring { r1, ry_scale, .. } => Some((*r1, *ry_scale)),
            _ => None,
        })
        .expect("a boulder impact should spawn a shockwave ring");
    let expected = splash_radius * super::CATAPULT_SPLASH_VISUAL_SCALE;
    assert!(
        (ring - expected).abs() < 0.001,
        "impact ring radius {ring} should be {expected}"
    );
    assert!(
        ring < splash_radius,
        "the impact ring must stay inside the {splash_radius}-unit splash radius"
    );
    assert!(
        ring > splash_radius * 0.75,
        "the impact ring must stay close to the splash radius, got {ring}"
    );
    assert!(
        (ry_scale - GROUND_VERTICAL_RATIO).abs() < 0.001,
        "the impact ring must be squashed vertically like the splash"
    );
}

#[test]
fn boulder_splash_is_squashed_vertically_like_enemy_movement() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    let (lx, ly) = (200.0, 200.0);
    let radius = super::CATAPULT_SPLASH_RADIUS;
    let ratio = GROUND_VERTICAL_RATIO;

    // 20 units sideways: inside the horizontal radius.
    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 1000.0, lx + 20.0, ly, 1);
    // 30 units down: 30 / 0.8 = 37.5, outside the squashed splash.
    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 1000.0, lx, ly + 30.0, 2);
    // 20 units down: 20 / 0.8 = 25, inside the squashed splash.
    push_enemy(&mut game, EnemyKind::Wolf, 10.0, 1000.0, lx, ly + 20.0, 3);

    game.projs.push(super::Projectile::Boulder {
        x0: lx,
        y0: ly,
        x1: lx,
        y1: ly,
        x: lx,
        y: ly,
        h: 0.0,
        t: 1.0,
        cap_t: 1.0,
        dmg: 20,
        armor_pen: 1.0,
        splash_radius: radius,
        splash_air_pct: 0.0,
        inner_splash_damage_pct: 0.0,
    });
    game.update_projectiles(0.0);

    assert!(
        game.enemies[0].hp < 1000.0,
        "a target beside the impact should take horizontal splash"
    );
    assert_eq!(
        game.enemies[1].hp, 1000.0,
        "vertical splash must stop at {ratio} of the horizontal radius"
    );
    assert!(
        game.enemies[2].hp < 1000.0,
        "a target well inside the vertical radius should still be hit"
    );
}

#[test]
fn chapel_non_first_modes_follow_the_selected_criterion() {
    let mut game = Game::new(128, 43);
    game.auto = false;
    game.enemies.clear();
    let tile = (0, 0);
    let mut tower = super::Tower::new(TowerKind::Chapel, tile);
    tower.cx = 100;
    tower.cy = 100;
    game.world.towers.insert(tile, tower);

    // Flyers always outrank ground enemies, while the selected mode chooses
    // among the flyers.
    push_enemy(&mut game, EnemyKind::Harpy, 10.0, 70.0, 100.0, 100.0, 1);
    push_enemy(&mut game, EnemyKind::Harpy, 30.0, 120.0, 120.0, 100.0, 3);
    push_enemy(&mut game, EnemyKind::Wolf, 20.0, 300.0, 110.0, 100.0, 2);

    game.world.towers.get_mut(&tile).unwrap().target_mode = TargetMode::First;
    assert_eq!(game.tower_target(tile), Some(1));
    game.world.towers.get_mut(&tile).unwrap().target_mode = TargetMode::Last;
    assert_eq!(game.tower_target(tile), Some(0));
    game.world.towers.get_mut(&tile).unwrap().target_mode = TargetMode::Strongest;
    assert_eq!(game.tower_target(tile), Some(1));
    game.world.towers.get_mut(&tile).unwrap().target_mode = TargetMode::Weakest;
    assert_eq!(game.tower_target(tile), Some(0));
}

fn draw_war_screen(game: &mut Game, cols: usize, rows: usize) -> Screen {
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = load_all();
    game.draw(&mut screen, &mut scene_screen, &mut sprites);
    screen
}

fn war_cell(screen: &Screen, col: usize, row: usize) -> Option<(char, u32, u32)> {
    screen
        .tx
        .get(&(row, col))
        .map(|cell| (cell.ch, cell.fg, cell.bg))
}

fn text_position(screen: &Screen, needle: &str) -> Option<(usize, usize)> {
    (0..screen.rows).find_map(|row| {
        let line: String = (0..screen.cols)
            .map(|col| screen.tx.get(&(row, col)).map_or(' ', |cell| cell.ch))
            .collect();
        line.find(needle)
            .map(|byte| (row, line[..byte].chars().count()))
    })
}

fn text_position_on_row(screen: &Screen, row: usize, needle: &str) -> Option<usize> {
    let line: String = (0..screen.cols)
        .map(|col| screen.tx.get(&(row, col)).map_or(' ', |cell| cell.ch))
        .collect();
    line.find(needle).map(|byte| line[..byte].chars().count())
}

fn war_row_rect(game: &Game, index: usize) -> CellRect {
    game.war_table_row_rects()
        .into_iter()
        .find(|(row, _)| *row == index)
        .map(|(_, rect)| rect)
        .unwrap_or_else(|| panic!("row {index} is not visible"))
}

fn progress_game(cols: usize, rows: usize) -> Game {
    let mut game = Game::new(cols, rows);
    game.campaign.clear_level(0, crate::levels::LEVELS.len());
    game.campaign.clear_level(1, crate::levels::LEVELS.len());
    game.campaign.currency = 123;
    game.open_kingdom();
    game.open_war_table();
    game
}

#[test]
fn war_map_layout_is_disjoint_and_keeps_the_footer_intact_at_every_size() {
    for (cols, rows) in [
        (80, 36),
        (80, 33),
        (80, 30),
        (80, 24),
        (79, 24),
        (70, 20),
        (60, 16),
        (58, 16),
        (57, 16),
        (50, 12),
        (40, 10),
    ] {
        let mut game = progress_game(cols, rows);
        let panel = game.war_panel_rect(cols, rows);
        assert!(panel.x1 <= cols && panel.y1 <= rows, "{cols}x{rows} panel");
        let screen = draw_war_screen(&mut game, cols, rows);

        let footer_row = panel.y1 - 2;
        let padded_footer = " ↑/↓  Levels ·  Tab  mode ·  Esc  close";
        let padded = padded_footer.chars().count() <= panel.x1 - panel.x0 - 3;
        let footer = if padded {
            padded_footer
        } else {
            "↑/↓ Levels · Tab mode · Esc close"
        };
        assert_eq!(
            text_position_on_row(&screen, footer_row, footer),
            Some(panel.x0 + 2),
            "{cols}x{rows} footer must not truncate"
        );
        for key in ["↑/↓", "Tab", "Esc"] {
            let col = text_position_on_row(&screen, footer_row, key).unwrap();
            let padding = usize::from(padded);
            for x in col - padding..col + key.chars().count() + padding {
                let cell = &screen.tx[&(footer_row, x)];
                assert_eq!(cell.bg, 0x34323a);
                assert!(cell.bold);
            }
        }

        let primary = game.war_table_primary_rect();
        let back = game.war_table_back_rect();
        assert!(back.x1 <= primary.x0, "{cols}x{rows} buttons overlap");
        assert_eq!(primary.y0, back.y0);
        assert!(primary.y1 <= rows && primary.x1 <= cols);
        let campaign = game.war_table_tab_rect(false);
        let endless = game.war_table_tab_rect(true);
        assert!(campaign.x1 <= endless.x0 && endless.x1 <= panel.x1);
        assert_eq!(campaign.y0, endless.y0);
        assert!(
            footer_row >= primary.y1,
            "{cols}x{rows} footer overlaps buttons"
        );

        let row_rects = game.war_table_row_rects();
        assert!(!row_rects.is_empty());
        for (_, rect) in &row_rects {
            assert!(rect.x0 >= panel.x0 && rect.x1 <= panel.x1);
            assert!(endless.y1 <= rect.y0, "{cols}x{rows} tabs overlap list");
            assert!(rect.y1 <= primary.y0, "{cols}x{rows} list overlaps buttons");
        }
        if let Some(preview) = game.war_table_preview_rect() {
            assert_eq!(preview.x1 - preview.x0, 40);
            assert_eq!(preview.y1 - preview.y0, 10);
            assert!(preview.x1 <= panel.x1);
            assert!(preview.y1 <= primary.y0);
            let list_right = row_rects
                .iter()
                .map(|(_, rect)| rect.x1)
                .max()
                .unwrap_or(panel.x0);
            assert!(
                preview.x0 > list_right,
                "{cols}x{rows} preview must sit in the right column"
            );
            for (_, rect) in &row_rects {
                assert!(rect.x1 <= preview.x0, "{cols}x{rows} list overlaps preview");
            }
        }
    }
}

#[test]
fn war_map_detail_follows_the_briefing_order_and_uses_one_accent_per_fact() {
    let mut game = progress_game(80, 24);
    let screen = draw_war_screen(&mut game, 80, 24);

    let title_row = text_position(&screen, "Level 3 — Broken Crossroads")
        .unwrap()
        .0;
    let mut last_row = title_row;
    for label in [
        "Difficulty:",
        "Waves:",
        "Enemies:",
        "Prep:",
        "Boss:",
        "Foes:",
        "Reward:",
    ] {
        let (row, _) =
            text_position(&screen, label).unwrap_or_else(|| panic!("missing detail label {label}"));
        assert!(row >= last_row, "{label} is out of order");
        last_row = row;
    }

    let (boss_row, _) = text_position(&screen, "Boss:").unwrap();
    let boss_col = text_position_on_row(&screen, boss_row, "Minotaur").unwrap();
    assert_eq!(war_cell(&screen, boss_col, boss_row).unwrap().1, UI_RED);

    let (reward_row, _) = text_position(&screen, "Reward:").unwrap();
    let reward_col = text_position_on_row(&screen, reward_row, "+30").unwrap();
    assert_eq!(
        war_cell(&screen, reward_col, reward_row).unwrap().1,
        UI_GOLD
    );
    assert!(screen_contains_text(&screen, "+30 (first clear)"));
}

#[test]
fn war_map_locked_detail_only_shows_the_unlock_requirement() {
    let mut game = progress_game(80, 24);
    game.war_table_set_selected(3);
    let screen = draw_war_screen(&mut game, 80, 24);

    assert!(screen_contains_text(&screen, "Level 4 — Barrow Road"));
    assert!(screen_contains_text(&screen, "× Locked"));
    assert!(screen_contains_text(&screen, "Clear Broken Crossroads to"));
    for hidden in ["Waves:", "Enemies:", "Boss:", "Foes:", "Reward:"] {
        assert!(
            !screen_contains_text(&screen, hidden),
            "locked detail must hide {hidden}"
        );
    }

    let primary = game.war_table_primary_rect();
    let (_, fg, _) = war_cell(&screen, primary.x0, primary.y0).unwrap();
    assert_eq!(fg, UI_LOCKED, "locked primary must be grey");

    game.war_table_activate();
    assert!(!game.has_live_run());
    assert!(game.war_table_open());
}

#[test]
fn war_map_preview_is_one_tile_per_pixel_and_ignores_comment_lines() {
    let mut game = progress_game(80, 36);
    let screen = draw_war_screen(&mut game, 80, 36);
    let preview = game
        .war_table_preview_rect()
        .expect("80x36 shows the preview");

    let def = &crate::levels::LEVELS[2];
    assert!(def.map_src.lines().any(|line| line.starts_with('#')));
    let rows: Vec<_> = def
        .map_src
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .collect();
    assert_eq!(rows.len(), (preview.y1 - preview.y0) * 2);
    for (y, row) in rows.iter().enumerate() {
        assert_eq!(row.len(), preview.x1 - preview.x0);
        for (x, tile) in row.bytes().enumerate() {
            let expected = match tile {
                b'=' => 0xa98d74,
                b'G' => UI_GATE,
                b'1'..=b'6' => UI_SPAWN,
                _ => 0x365f3d,
            };
            let index = (preview.y0 * 2 + y) * screen.pw + preview.x0 + x;
            assert_eq!(screen.cur[index], expected, "preview tile ({x}, {y})");
        }
    }
}

#[test]
fn war_map_hides_the_preview_when_the_panel_is_too_short() {
    for (cols, rows) in [(79, 24), (80, 24), (80, 30), (70, 20), (60, 16), (40, 10)] {
        let mut game = progress_game(cols, rows);
        assert!(
            game.war_table_preview_rect().is_none(),
            "{cols}x{rows} must not show the preview"
        );
        draw_war_screen(&mut game, cols, rows);
    }
    for (cols, rows) in [(80, 33), (80, 36), (120, 40)] {
        let game = progress_game(cols, rows);
        assert!(
            game.war_table_preview_rect().is_some(),
            "{cols}x{rows} should show the preview"
        );
    }
}

#[test]
fn war_map_opens_on_the_next_objective_not_the_last_level() {
    let mut game = Game::new(80, 24);
    game.open_kingdom();
    game.open_war_table();
    assert_eq!(game.war_table.as_ref().unwrap().selected, 0);

    let levels = crate::levels::LEVELS.len();
    for index in 0..3 {
        game.campaign.clear_level(index, levels);
    }
    game.close_war_table();
    game.open_war_table();
    assert_eq!(
        game.war_table.as_ref().unwrap().selected,
        3,
        "the default must be the next uncleared level"
    );

    for index in 3..levels {
        game.campaign.clear_level(index, levels);
    }
    game.close_war_table();
    game.open_war_table();
    assert_eq!(game.war_table.as_ref().unwrap().selected, levels - 1);
    let screen = draw_war_screen(&mut game, 80, 24);
    assert!(screen_contains_text(&screen, "Campaign complete"));
}

#[test]
fn war_map_rows_use_status_icons_and_a_full_width_selection_bar() {
    let mut game = progress_game(80, 24);
    let screen = draw_war_screen(&mut game, 80, 24);

    let cleared = war_row_rect(&game, 0);
    assert_eq!(war_cell(&screen, cleared.x0, cleared.y0).unwrap().0, '★');
    assert_eq!(
        war_cell(&screen, cleared.x0, cleared.y0).unwrap().1,
        UI_GREEN
    );

    let available = war_row_rect(&game, 2);
    assert_eq!(
        war_cell(&screen, available.x0, available.y0).unwrap().0,
        '▶'
    );
    assert_eq!(
        war_cell(&screen, available.x0, available.y0).unwrap().1,
        UI_GOLD
    );

    let locked = war_row_rect(&game, 3);
    assert_eq!(war_cell(&screen, locked.x0, locked.y0).unwrap().0, '×');
    assert_eq!(
        war_cell(&screen, locked.x0, locked.y0).unwrap().1,
        UI_LOCKED
    );

    assert_eq!(
        war_cell(&screen, available.x1 - 1, available.y0).unwrap().2,
        UI_SELECT,
        "the selected row needs a full-width background bar"
    );
    assert_eq!(
        war_cell(&screen, locked.x1 - 1, locked.y0).unwrap().2,
        crate::data::UI_PANEL
    );
}

#[test]
fn war_map_highlights_the_primary_action_in_both_modes() {
    let mut game = progress_game(80, 24);
    let primary = game.war_table_primary_rect();
    let back = game.war_table_back_rect();

    let screen = draw_war_screen(&mut game, 80, 24);
    let (_, primary_fg, primary_bg) = war_cell(&screen, primary.x0, primary.y0).unwrap();
    let (_, back_fg, back_bg) = war_cell(&screen, back.x0, back.y0).unwrap();
    assert_eq!((primary_fg, primary_bg), (UI_BG, UI_GOLD));
    assert_eq!((back_fg, back_bg), (UI_DIM, crate::data::UI_PANEL));

    game.handle_war_table_key("tab");
    let screen = draw_war_screen(&mut game, 80, 24);
    let (_, primary_fg, primary_bg) = war_cell(&screen, primary.x0, primary.y0).unwrap();
    let (_, back_fg, back_bg) = war_cell(&screen, back.x0, back.y0).unwrap();
    assert_eq!((primary_fg, primary_bg), (UI_BG, 0xd3adea));
    assert_eq!((back_fg, back_bg), (UI_DIM, crate::data::UI_PANEL));
}

#[test]
fn war_map_hover_highlights_without_changing_the_selected_level_or_enter_action() {
    let mut game = progress_game(80, 24);
    let locked = war_row_rect(&game, 3);
    let before = draw_war_screen(&mut game, 80, 24);
    let (col, row) = (locked.x1 - 1, locked.y1 - 1);
    game.war_table_hover(col, row);
    let after = draw_war_screen(&mut game, 80, 24);
    assert_ne!(war_cell(&before, col, row), war_cell(&after, col, row));
    assert!(screen_contains_text(&after, "Level 3 — Broken Crossroads"));
    assert_eq!(game.war_table.as_ref().unwrap().selected, 2);

    let back = game.war_table_back_rect();
    game.war_table_hover(back.x0, back.y0);
    game.war_table_activate();
    assert!(!game.war_table_open());
    assert_eq!(game.scene, Scene::Battle);
    assert_eq!(game.level_index, 2);
}

#[test]
fn war_map_arrow_keys_switch_modes_and_preserve_campaign_selection() {
    let mut game = progress_game(80, 24);
    game.war_table_set_selected(1);
    game.handle_war_table_key("right");
    assert!(!game.war_table_row_rects().is_empty());
    assert!(!game.has_live_run());
    game.handle_war_table_key("left");
    assert_eq!(game.war_table.as_ref().unwrap().selected, 1);
    assert!(!game.war_table_row_rects().is_empty());
    game.handle_war_table_key("down");
    assert_eq!(game.war_table.as_ref().unwrap().selected, 2);
}

#[test]
fn war_map_tab_switches_modes_and_preserves_each_selection() {
    let mut game = progress_game(80, 24);
    game.war_table_set_selected(1);

    game.handle_war_table_key("tab");
    game.handle_war_table_key("end");
    let endless_selection = super::endless::MAPS.len() - 1;
    assert_eq!(game.endless_map, endless_selection);

    game.handle_war_table_key("tab");
    assert!(screen_contains_text(
        &draw_war_screen(&mut game, 80, 24),
        "Level 2"
    ));
    assert_eq!(game.war_table.as_ref().unwrap().selected, 1);
    game.handle_war_table_key("backtab");
    assert!(!game.has_live_run());
    game.handle_war_table_key("enter");
    assert_eq!(game.endless.as_ref().unwrap().map, endless_selection);
}

#[test]
fn war_map_endless_draws_a_separate_briefing_at_every_size() {
    for (cols, rows) in [(40, 10), (80, 24), (128, 43)] {
        let mut game = progress_game(cols, rows);
        let endless = game.war_table_tab_rect(true);
        game.war_table_click(endless.x0, endless.y0);
        let screen = draw_war_screen(&mut game, cols, rows);
        let footer_row = game.war_panel_rect(cols, rows).y1 - 2;
        assert!(text_position_on_row(&screen, footer_row, "Levels").is_some());
        for text in [
            "[ Campaign ]",
            "[ Endless ]",
            "Twin Bridges",
            "Pine Pass",
            "[ Defend ]",
            "[ Back ]",
        ] {
            assert!(
                screen_contains_text(&screen, text),
                "{cols}x{rows} is missing {text}"
            );
        }
        if cols >= 80 {
            assert!(
                screen_contains_text(&screen, "ENDLESS SUFFERING"),
                "{cols}x{rows} is missing ENDLESS SUFFERING"
            );
        }
        let head = |screen: &Screen| {
            screen
                .tx
                .iter()
                .find_map(|(&pos, cell)| (cell.ch == '◆' && cell.fg == 0xf8e1f8).then_some(pos))
                .unwrap()
        };
        let initial = head(&screen);
        assert!(initial.1 >= game.war_table_row_rects()[0].1.x1);
        game.update(0.5);
        assert_ne!(initial, head(&draw_war_screen(&mut game, cols, rows)));
        assert!(!game.war_table_row_rects().is_empty());
        assert!(game.war_table_preview_rect().is_none());
    }
}

#[test]
fn war_map_endless_displays_best_wave_for_selected_map() {
    let mut game = progress_game(80, 24);
    game.endless_map = 0;
    game.begin_endless();
    game.endless.as_mut().unwrap().cleared = 7;
    game.finish_endless();
    assert_eq!(game.campaign.best_endless(0), 7);

    // A lower wave count must not overwrite the higher record.
    game.begin_endless();
    game.endless.as_mut().unwrap().cleared = 3;
    game.finish_endless();
    assert_eq!(game.campaign.best_endless(0), 7);

    for (cols, rows) in [(40, 10), (80, 24), (128, 43)] {
        let mut sized = progress_game(cols, rows);
        sized.campaign.record_best_endless(0, 7);
        let endless = sized.war_table_tab_rect(true);
        sized.war_table_click(endless.x0, endless.y0);
        sized.war_table_set_selected(0);
        let screen = draw_war_screen(&mut sized, cols, rows);
        if rows >= 24 {
            assert!(
                screen_contains_text(&screen, "Best: wave 7"),
                "{cols}x{rows} should show best wave for map 0"
            );
        }

        sized.war_table_set_selected(1);
        let screen = draw_war_screen(&mut sized, cols, rows);
        assert!(
            !screen_contains_text(&screen, "Best: wave"),
            "{cols}x{rows} should not show best wave for unplayed map 1"
        );
    }
}

#[test]
fn hub_starts_one_tile_lower_than_the_courtyard_centre() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();

    let render_cols = cols as i32 * 2;
    let avail_h = rows as i32 * 4 - 12;
    let (x0, y0, x1, y1) = game.hub_courtyard_bounds().expect("hub courtyard");
    let centred_y = if y1 - y0 <= avail_h {
        y0 + (y1 - y0) / 2 - avail_h / 2
    } else {
        y1 - avail_h
    };
    assert_eq!(
        game.camera,
        (
            (x0 + (x1 - x0) / 2 - render_cols / 2).max(0),
            (centred_y + crate::data::TILE).max(0),
        )
    );
}

#[test]
fn starting_a_level_from_the_hub_centres_the_camera() {
    let (cols, rows) = (128, 43);
    let mut game = Game::new(cols, rows);
    game.open_kingdom();
    game.begin_run(0);

    let render_cols = cols as i32 * 2;
    let avail_h = rows as i32 * 4 - 12;
    assert_eq!(
        game.camera,
        (
            (game.world.pw - render_cols).max(0) / 2,
            (game.world.ph - avail_h).max(0) / 2,
        )
    );
}

#[test]
fn hub_bend_rounds_both_edges_and_keeps_its_center_connected() {
    use crate::data::TILE;
    let width = 4 * TILE as usize;
    let paved = |tile| matches!(tile, (1, 1) | (2, 1) | (1, 2));
    let mut mask: Vec<_> = (0..width * width)
        .map(|i| paved(((i % width) as i32 / TILE, (i / width) as i32 / TILE)))
        .collect();
    super::round_hub_corners(&mut mask, width, width, paved, |_| false);
    let at = |x: i32, y: i32| mask[y as usize * width + x as usize];
    assert!(!at(TILE, TILE));
    assert!(at(2 * TILE, 2 * TILE));
    for p in TILE..3 * TILE {
        assert!(at(p, TILE + TILE / 2));
        assert!(at(TILE + TILE / 2, p));
    }
}

#[test]
fn entrance_tooltip_tracks_mouse_and_keyboard_navigation() {
    let mut game = Game::new(80, 24);
    game.begin_run(2);
    game.auto = false;
    game.camera = (TILE * 2, TILE * 2);
    game.layout(80, 24);
    game.world.spawn_points = vec![(1, (11, 5)), (2, (5, 5)), (3, (7, 5))];
    let mut extra = game.waves.waves[0].groups[0].clone();
    extra.count = 2;
    extra.path = 2;
    game.waves.waves[0].groups.push(extra);

    let draw_tooltip = |game: &Game| {
        let mut frame = Screen::new(80, 24);
        game.draw_entrance_tooltip(&mut frame);
        (2..22)
            .map(|row| {
                (0..80)
                    .filter_map(|col| frame.tx.get(&(row, col)).map(|cell| cell.ch))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let tooltip = |game: &mut Game, tile_x| {
        game.pointer_cell = Some((
            ((game.ox + tile_x * TILE + 8) / 2) as usize,
            ((game.oy + 5 * TILE + 8) / 4) as usize,
        ));
        draw_tooltip(game)
    };
    let marker = |game: &Game, tile_x| {
        let mut scene = Screen::new_scaled(80, 24, 2);
        game.draw_upcoming_entrances(&mut scene);
        let x = ((game.ox + tile_x * TILE) / 2) as usize;
        let y = ((game.oy + 5 * TILE) / 2) as usize;
        scene.cur[(y + 2) * scene.pw + x + 3]
    };
    game.t += 2.0; // Allow the entrance pieces to assemble.
    let initial = marker(&game, 11);
    assert_ne!(initial, 0);
    game.t += 1.0;
    let faded = marker(&game, 11);
    assert!(faded > 0 && faded < initial);
    game.t += 1.0;
    assert_eq!(marker(&game, 11), initial);
    assert_eq!(marker(&game, 7), 0);
    let first = tooltip(&mut game, 11);
    assert!(first.contains("Wave 1 · Entrance 1"));
    assert!(first.contains("Kikimora × 7"));
    assert!(!first.contains("Boar"));
    assert!(tooltip(&mut game, 5).contains("Grey Wolf × 3"));
    assert!(tooltip(&mut game, 7).trim().is_empty());
    game.cursor = (10, 5);
    crate::input::handle_event(&mut game, &crate::input::Event::Key("right".into()));
    assert!(draw_tooltip(&game).contains("Kikimora × 7"));
    crate::input::handle_event(&mut game, &crate::input::Event::Key("left".into()));
    assert!(draw_tooltip(&game).trim().is_empty());
    game.start_next_wave();
    assert!(tooltip(&mut game, 11).trim().is_empty());
    assert_eq!(marker(&game, 11), initial);
    game.t += 0.71;
    assert_eq!(marker(&game, 11), 0);
    game.update_waves(60.0);
    assert_eq!(game.wave_timer, game.waves.intermission);
    assert!(tooltip(&mut game, 11).contains("Wave 2 · Entrance 1"));
    game.wave = game.waves.waves.len() as i32;
    assert!(game.upcoming_wave().is_none());
}

#[test]
fn entrance_pieces_shatter_from_their_current_positions_and_settle() {
    let mut game = Game::new(80, 24);
    let frame = |game: &Game| {
        let mut scene = Screen::new_scaled(80, 24, 2);
        game.draw_upcoming_entrances(&mut scene);
        scene.cur
    };
    game.auto = false;
    for age in [0.0, 0.2, 0.4] {
        game.begin_run(0);
        game.camera = (0, 0);
        game.layout(80, 24);
        game.world.spawn_points = vec![(1, (4, 3))];
        let scattered = frame(&game);
        game.t += age;
        let before = frame(&game);
        assert!(before.iter().any(|&pixel| pixel != 0));
        if age > 0.0 {
            assert_ne!(scattered, before);
        }
        game.start_next_wave();
        assert_eq!(before, frame(&game));
        game.t += 0.2;
        let falling = frame(&game);
        assert_ne!(falling, before);
        game.t += 0.4;
        assert!(frame(&game).iter().any(|&pixel| pixel != 0));
        game.t += 0.11;
        assert!(frame(&game).iter().all(|&pixel| pixel == 0));
    }

    game.update_waves(60.0);
    game.start_next_wave();
    game.update_waves(60.0);
    assert!(game.upcoming_wave().is_some());
    game.t += 0.15;
    let overlap = frame(&game);
    game.entrance_debris.clear();
    assert_ne!(overlap, frame(&game));
    assert!(frame(&game).iter().any(|&pixel| pixel != 0));
}

#[test]
#[ignore = "release-mode pond rendering measurement"]
fn measure_pond_rendering() {
    use std::time::Instant;
    let mut game = Game::new(128, 43);
    game.ox = 1;
    game.oy = -3;
    let tiles: Vec<_> = (2..12).flat_map(|x| (2..9).map(move |y| (x, y))).collect();
    let pond = crate::world::Pond::new(&tiles);
    let mut fb = Screen::new_scaled(128, 43, 2);
    let clip = Clip::full(256, 172);
    let mut sprites = load_all();
    let start = Instant::now();
    let art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    let prep = start.elapsed();

    let bytes = art.water_mask.capacity() * std::mem::size_of::<u64>()
        + art.rows.capacity() * std::mem::size_of::<super::pond::PondRow>()
        + art
            .rows
            .iter()
            .map(|r| {
                r.laps.capacity() * std::mem::size_of::<super::pond::ShoreLap>()
                    + r.spans.capacity() * std::mem::size_of::<super::pond::Span>()
                    + r.spans.iter().map(|s| s.pixels.capacity()).sum::<usize>()
            })
            .sum::<usize>()
        + art.lap_influences.capacity() * std::mem::size_of::<super::pond::LapInfluence>()
        + art.ripples.capacity() * std::mem::size_of::<super::pond::Ripple>()
        + art.breeze.capacity() * std::mem::size_of::<super::pond::BreezeRipples>()
        + art
            .breeze
            .iter()
            .map(|p| p.samples.capacity())
            .sum::<usize>()
        + art.pads.capacity() * 12
        + art.walls.capacity() * 8
        + art.decor.capacity() * std::mem::size_of::<usize>();
    eprintln!("prep {prep:?}, heap {bytes} bytes");
    let mut previous = fb.cur.clone();
    let mut times = Vec::new();
    let mut changed = 0;
    for frame in 0..300 {
        fb.cur.fill(0);
        let start = Instant::now();
        game.draw_pond(
            &mut fb,
            &pond,
            &art,
            frame as f32 / 30.0,
            clip,
            Some(&mut sprites),
            false,
        );
        times.push(start.elapsed());
        if frame > 0 {
            for y in (0..fb.ph).step_by(2) {
                for x in 0..fb.pw {
                    let i = y * fb.pw + x;
                    if fb.cur[i] != previous[i] || fb.cur[i + fb.pw] != previous[i + fb.pw] {
                        changed += 1;
                    }
                }
            }
        }
        previous.copy_from_slice(&fb.cur);
    }
    times.sort();
    eprintln!(
        "median {:?}, p95 {:?}, changed cells {changed}",
        times[150], times[284]
    );
}

#[test]
fn pond_shore_laps_follow_an_odd_offset_camera() {
    let mut game = Game::new(100, 64);
    game.ox = -3;
    game.oy = 5;
    let tiles: Vec<_> = (2..8).flat_map(|x| (2..8).map(move |y| (x, y))).collect();
    let pond = crate::world::Pond::new(&tiles);
    let mut art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    art.ripples.clear();
    art.breeze.clear();
    art.pads.clear();
    art.walls.clear();
    for scale in [1, 2] {
        let width = 180 / scale as usize;
        let render = |game: &Game, time| {
            let mut fb = Screen::new_scaled(width, 80 / scale as usize, scale);
            game.draw_pond(
                &mut fb,
                &pond,
                &art,
                time,
                Clip::full(180, 160),
                None,
                false,
            );
            fb.cur
        };
        let frames: Vec<_> = (0..74)
            .map(|tick| render(&game, tick as f32 / super::pond::WATER_HZ))
            .collect();
        assert_eq!(frames[0], render(&game, 0.05));
        assert_ne!(
            frames[..32],
            frames[32..64],
            "shoreline repeats every four seconds"
        );
        let mut north = [0; 74];
        let mut south = [0; 74];
        let mut reaches_grass = false;
        for (row, line) in art.rows.iter().enumerate() {
            let world_y = art.top + row as i32;
            for lap in &line.laps {
                let (x, y) = (lap.x + game.ox, world_y + game.oy);
                if x % scale != 0 || y % scale != 0 {
                    continue;
                }
                let index = y as usize / scale as usize * width + x as usize / scale as usize;
                let mut dry_grass = false;
                let mut water = false;
                let mut foam = false;
                for (tick, frame) in frames.iter().enumerate() {
                    let phase = super::pond::LapFrame::new(tick as u32);
                    match lap.index(&phase, &art.lap_influences) {
                        Some(color) => {
                            assert_eq!(frame[index], super::pond::WATER_COLORS[color as usize]);
                            water |= color == lap.water;
                            foam |= color == lap.foam;
                            if world_y <= 32 {
                                north[tick] += 1;
                            }
                            if world_y >= 127 {
                                south[tick] += 1;
                            }
                        }
                        None => dry_grass |= frame[index] == 0,
                    }
                }
                reaches_grass |= dry_grass && water && foam;
            }
        }
        assert!(
            reaches_grass,
            "foam and water should pass over exposed ground"
        );
        assert!(
            north
                .windows(2)
                .zip(south.windows(2))
                .any(|(n, s)| { (n[0] < n[1] && s[0] > s[1]) || (n[0] > n[1] && s[0] < s[1]) }),
            "distant banks should be able to advance and retreat independently"
        );

        let later = &frames[8];
        let changed = later
            .iter()
            .zip(&frames[9])
            .filter(|(&a, &b)| a != b)
            .count();
        let painted = later.iter().filter(|&&color| color != 0).count();
        assert!(changed > 0 && changed < painted / 10);
        game.ox += scale;
        let panned = render(&game, 1.0);
        for (before, after) in later.chunks_exact(width).zip(panned.chunks_exact(width)) {
            assert_eq!(&before[..width - 1], &after[1..]);
        }
        game.ox -= scale;
    }
}

#[test]
fn one_tile_pond_ripple_expands_and_fades() {
    let mut game = game_with_origin_camera(100, 64);
    game.ox = -3;
    game.oy = 1;
    let pond = crate::world::Pond::new(&[(3, 3)]);
    let mut art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    for row in &mut art.rows {
        row.laps.clear();
    }
    art.breeze.clear();
    art.walls.clear();
    art.ripples[0].phase = 0;
    let ripple = &art.ripples[0];
    let render = |tick| {
        let mut fb = Screen::new_scaled(48, 24, 2);
        game.draw_pond(
            &mut fb,
            &pond,
            &art,
            tick as f32 / super::pond::WATER_HZ,
            Clip::full(96, 96),
            None,
            false,
        );
        fb.cur
    };
    let baseline = render(0);
    let mean_radius = |tick| {
        let pixels = render(tick);
        let mut count = 0;
        let mut total = 0.0;
        for (i, (&pixel, &base)) in pixels.iter().zip(&baseline).enumerate() {
            if pixel != base {
                let x = (i % 48) as i32 * 2 - game.ox;
                let y = (i / 48) as i32 * 2 - game.oy;
                assert!(art.is_water(x, y));
                let dx = (x - ripple.x) as f32;
                let dy = (y - ripple.y) as f32 * 2.0;
                total += (dx * dx + dy * dy).sqrt();
                count += 1;
            }
        }
        assert!(count > 0, "missing ripple on tick {tick}");
        total / count as f32
    };
    assert!(mean_radius(9) - mean_radius(3) > 1.0);
    for tick in super::pond::RIPPLE_TICKS..super::pond::RIPPLE_PERIOD {
        assert_eq!(render(tick), baseline, "unexpected ring on tick {tick}");
    }
    assert_ne!(render(super::pond::RIPPLE_PERIOD + 3), baseline);
}

#[test]
fn pond_breeze_ripples_move_between_ring_events() {
    let mut game = game_with_origin_camera(100, 64);
    game.ox = -3;
    game.oy = 1;
    let pond = crate::world::Pond::new(&[(3, 3)]);
    let mut art = super::pond::PondArt::new(&pond, &game.world, &game.hard_ground);
    for row in &mut art.rows {
        row.laps.clear();
    }
    art.ripples.clear();
    art.walls.clear();
    art.breeze[0].phase = 18;
    let render = |art: &super::pond::PondArt, tick| {
        let mut fb = Screen::new_scaled(48, 24, 2);
        game.draw_pond(
            &mut fb,
            &pond,
            art,
            tick as f32 / super::pond::WATER_HZ,
            Clip::full(96, 96),
            None,
            false,
        );
        fb.cur
    };
    let first = render(&art, 0);
    let later = render(&art, 4);
    assert_ne!(first, later);
    art.breeze.clear();
    let still = render(&art, 0);
    for frame in [first, later] {
        assert_ne!(frame, still);
        for (i, (&pixel, &base)) in frame.iter().zip(&still).enumerate() {
            if pixel != base {
                let x = (i % 48) as i32 * 2 - game.ox;
                let y = (i / 48) as i32 * 2 - game.oy;
                assert!(art.is_water(x, y), "ripple extends onto the bank");
            }
        }
    }
}
