//! Tests for the hub modules that need no `Game` instance: art validity,
//! baked-art equivalence, tree cache structure, scroll selection and the
//! geometry cache.

use std::collections::HashSet;

use crate::campaign::{upgrade_tree_kind, CampaignBuilding, UpgradeTreeKind};
use crate::game::Game;
use crate::gfx::Screen;
use crate::sprites::night_tint;

use super::art::{
    castle_runs, facade_runs, reference_pixel, texture_height, texture_width, validate_all, Run,
};
use super::geometry::{fingerprint, HubGeometry};
use super::menu_layout::{
    nearest_visible_node, node_slot, slot_kind, slot_node, tree_cache, HubTreeRow,
};

#[test]
fn hub_hover_fades_and_hands_off_to_clicked_selection() {
    let mut game = Game::new(200, 60);
    game.open_kingdom();
    let building = CampaignBuilding::Chapel;
    let target = super::HubTarget::Building(building);

    game.set_hub_hover(Some(target));
    assert_eq!(game.hub_hover_opacity(target), 0.0);
    game.update(0.04);
    assert_eq!(game.hub_hover_opacity(target), 0.5);
    game.clear_hub_hover();
    assert_eq!(game.hub_hover_opacity(target), 0.5);
    game.update(0.08);
    assert_eq!(game.hub_hover_opacity(target), 0.0);

    game.set_hub_hover(Some(target));
    game.update(0.08);
    game.open_hub_upgrade_menu(building);
    assert_eq!(game.hub_hover_opacity(target), 1.0);
    assert_eq!(game.hub_selection_opacity(target), 0.0);
    game.update(0.04);
    assert_eq!(game.hub_hover_opacity(target), 0.5);
    assert_eq!(game.hub_selection_opacity(target), 0.5);
}

#[test]
fn hub_selection_crossfade_continues_from_visible_opacities() {
    use super::HubTarget::{Building, Gate};

    let mut game = Game::new(200, 60);
    game.open_kingdom();
    let chapel = CampaignBuilding::Chapel;
    let workshop = CampaignBuilding::Workshop;
    game.select_hub_target(Some(chapel));
    game.update(0.04);
    assert_eq!(game.hub_selection_opacity(Gate), 0.5);
    assert_eq!(game.hub_selection_opacity(Building(chapel)), 0.5);

    game.select_hub_target(Some(workshop));
    game.update(0.04);
    assert_eq!(game.hub_selection_opacity(Gate), 0.25);
    assert_eq!(game.hub_selection_opacity(Building(chapel)), 0.25);
    assert_eq!(game.hub_selection_opacity(Building(workshop)), 0.5);

    game.select_hub_target(Some(workshop));
    game.update(0.04);
    assert_eq!(game.hub_selection_opacity(Gate), 0.0);
    assert_eq!(game.hub_selection_opacity(Building(chapel)), 0.0);
    assert_eq!(game.hub_selection_opacity(Building(workshop)), 1.0);
}

#[test]
fn art_is_well_formed() {
    let problems = validate_all();
    assert!(problems.is_empty(), "hub art problems: {problems:#?}");
}

#[test]
fn baked_runs_match_the_per_pixel_reference() {
    for building in CampaignBuilding::ALL {
        let width = texture_width(building);
        for night in [false, true] {
            let mut painted = vec![None; width * texture_height(building)];
            for run in facade_runs(building, night) {
                assert!(run.len >= 1);
                for dx in 0..run.len {
                    let slot = &mut painted[run.y as usize * width + (run.x + dx) as usize];
                    assert!(slot.is_none(), "{building:?} pixel painted twice");
                    *slot = Some(run.color);
                }
            }
            for y in 0..texture_height(building) {
                for x in 0..width {
                    assert_eq!(
                        painted[y * width + x],
                        reference_pixel(building, x, y, night),
                        "{building:?} night={night} at ({x}, {y})"
                    );
                }
            }
        }
    }
}

#[test]
fn hub_facades_are_tinted_at_night_while_windows_and_fire_glow() {
    use CampaignBuilding::{ArcheryRange, Chapel, TrainingCamp, Workshop};

    let color_at = |runs: &[Run], x, y| {
        runs.iter()
            .find(|run| run.y == y && (run.x..run.x + run.len).contains(&x))
            .expect("sample should be inside the facade")
            .color
    };

    // Sample the walls of each building and the keep's roof.
    for (building, x, y) in [
        (Chapel, 5, 10),
        (ArcheryRange, 5, 9),
        (TrainingCamp, 13, 9),
        (Workshop, 20, 16),
    ] {
        let day = color_at(facade_runs(building, false), x, y);
        assert_eq!(
            color_at(facade_runs(building, true), x, y),
            night_tint(day),
            "{building:?}"
        );
    }
    assert_eq!(
        color_at(castle_runs(true), 21, 11),
        night_tint(color_at(castle_runs(false), 21, 11))
    );

    assert_eq!(color_at(facade_runs(Chapel, true), 8, 17), 0xf3c371);
    assert_eq!(color_at(castle_runs(true), 22, 12), 0xf3c371);
    assert_eq!(color_at(facade_runs(Workshop, true), 24, 19), 0xf2a04d);
    assert_eq!(color_at(facade_runs(Workshop, true), 24, 20), 0xf4c66e);
}

#[test]
fn tree_cache_is_consistent_with_the_tree() {
    for building in CampaignBuilding::ALL {
        let cache = tree_cache(building);
        let mut expected_order = Vec::new();
        for kind in UpgradeTreeKind::ALL {
            let tree = upgrade_tree_kind(building, kind);
            let mut nodes: Vec<_> = (0..tree.nodes.len()).collect();
            nodes.sort_by_key(|&node| tree.nodes[node].branch);
            expected_order.extend(nodes.into_iter().map(|node| node_slot(kind, node)));
            // Prefix widths are char counts.
            for node in 0..tree.nodes.len() {
                let slot = node_slot(kind, node);
                let (text, width) = cache.prefix(slot);
                assert_eq!(text.chars().count(), width);
            }
            // A first child really is a child of its parent.
            for node in 0..tree.nodes.len() {
                let slot = node_slot(kind, node);
                if let Some(child) = cache.first_child[slot] {
                    assert_eq!(slot_kind(child), kind);
                    assert_eq!(
                        tree.node(slot_node(child)).unwrap().parent,
                        Some(slot_node(slot))
                    );
                }
            }
        }
        assert_eq!(cache.order, expected_order);
        // Every node is listed exactly once.
        let mut seen = HashSet::new();
        for &slot in &cache.order {
            assert!(seen.insert(slot), "{building:?}: slot {slot} listed twice");
        }
        assert_eq!(seen.len(), cache.order.len());
        // Row and order lookups agree with the row list.
        for (row, entry) in cache.rows.iter().enumerate() {
            if let HubTreeRow::Node(kind, node) = *entry {
                let slot = node_slot(kind, node);
                assert_eq!(cache.row_of_slot[slot], Some(row));
                assert_eq!(cache.order[cache.order_pos[slot].unwrap()], slot);
            }
        }
    }
}

#[test]
fn upgrade_copy_fits_in_narrow_menus() {
    for (cols, rows) in [(58, 43), (40, 10)] {
        let mut game = Game::new(cols, rows);
        let mut screen = Screen::new(cols, rows);
        for building in CampaignBuilding::ALL {
            game.open_hub_upgrade_menu(building);
            for kind in UpgradeTreeKind::ALL {
                for (index, node) in upgrade_tree_kind(building, kind).nodes.iter().enumerate() {
                    let slot = node_slot(kind, index);
                    game.hub_upgrade_menu_set_selected(slot);
                    game.draw_hub_upgrade_menu(&mut screen);
                    let layout = game.hub_upgrade_layout().unwrap();
                    let node_row = game.hub_upgrade_menu_slot_rect(slot).y0;
                    let check_text = |row, text| {
                        let rendered: String = (0..cols)
                            .map(|col| screen.tx.get(&(row, col)).map_or(' ', |cell| cell.ch))
                            .collect();
                        assert!(
                            rendered.contains(text),
                            "{cols}x{rows} {}: missing {text:?} in {rendered:?}",
                            node.name
                        );
                    };
                    check_text(node_row, node.name);
                    if layout.show_effects {
                        check_text(node_row, node.effect);
                        check_text(layout.detail_top + 1, node.detail);
                    } else {
                        check_text(layout.controls_row, node.effect);
                    }
                }
            }
        }
    }
}

#[test]
fn scrolling_selects_the_edge_the_selection_left_through() {
    use HubTreeRow::{Branch, Node};
    let k = UpgradeTreeKind::Tower;
    let rows = [
        Node(k, 0),
        Branch(k, 0),
        Node(k, 1),
        Node(k, 2),
        Node(k, 3),
        Branch(k, 1),
        Node(k, 4),
    ];
    // Scrolled down: the old selection left through the top, so the first
    // visible node is the nearest one.
    assert_eq!(nearest_visible_node(&rows, 1..5, true), Some(1));
    // Scrolled up: it left through the bottom, so the last visible node is.
    assert_eq!(nearest_visible_node(&rows, 0..4, false), Some(2));
    // A window of only headers selects nothing.
    assert_eq!(nearest_visible_node(&rows, 5..6, true), None);
    // A window past the end is harmless.
    assert_eq!(nearest_visible_node(&rows, 6..40, false), Some(4));
}

#[test]
fn geometry_finds_wall_bounds() {
    let mut walls = Vec::new();
    for x in 2..=9 {
        walls.push((x, 3));
        walls.push((x, 9));
    }
    for y in 4..9 {
        walls.push((2, y));
        walls.push((9, y));
    }
    let geometry = HubGeometry::build(&walls);

    let tile = crate::data::TILE;
    assert_eq!(
        geometry.bounds,
        Some((2 * tile, 3 * tile, 10 * tile, 10 * tile))
    );
}

#[test]
fn geometry_handles_an_empty_world() {
    let geometry = HubGeometry::build(&[]);
    assert_eq!(geometry.bounds, None);
}

#[test]
fn fingerprint_changes_with_the_world() {
    let walls = [(1, 1), (2, 1)];
    let base = fingerprint(&walls);
    assert_eq!(base, fingerprint(&walls));
    assert_ne!(base, fingerprint(&[(1, 1), (3, 1)]));
    assert_ne!(base, fingerprint(&[(2, 1), (1, 1)]));
}
