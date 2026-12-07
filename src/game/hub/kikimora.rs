//! Hub kikimoras that skulk along the west bank of the river.

use std::collections::{HashMap, HashSet};

use crate::world::{Rng, World};

use super::roam::{advance_group, largest_component, Tile, Wanderer};

const KIKIMORA_COUNT: usize = 2;
const WALK_SPEED_MIN: f32 = 10.0;
const WALK_SPEED_RANGE: f32 = 5.0;

/// Two wild kikimoras pacing the river's western bank. They share the other
/// wild creatures' tile-walking rhythm, but keep to their own bank.
pub(in crate::game) struct KikimoraRoamers {
    pub kikimoras: Vec<Wanderer>,
    bank: HashSet<Tile>,
    rng: Rng,
}

impl KikimoraRoamers {
    pub(in crate::game) fn new(world: &World, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let bank = river_west_bank(world);
        if bank.len() < KIKIMORA_COUNT {
            return Self {
                kikimoras: Vec::new(),
                bank,
                rng,
            };
        }

        let mut tiles: Vec<Tile> = bank.iter().copied().collect();
        tiles.sort_unstable();
        rng.shuffle(&mut tiles);

        let first = tiles[0];
        let spaced: Vec<Tile> = tiles
            .iter()
            .copied()
            .filter(|&tile| (tile.0 - first.0).abs().max((tile.1 - first.1).abs()) >= 2)
            .collect();
        let second = if spaced.is_empty() {
            tiles[1]
        } else {
            spaced[rng.next_range(0, spaced.len() as i32) as usize]
        };

        let mut kikimoras: Vec<Wanderer> = Vec::with_capacity(KIKIMORA_COUNT);
        for tile in [first, second] {
            let speed = WALK_SPEED_MIN + rng.next_f32() * WALK_SPEED_RANGE;
            kikimoras.push(Wanderer::new(
                tile,
                kikimoras.iter().map(|k| (k.x, k.y)),
                speed,
                &mut rng,
            ));
        }

        Self {
            kikimoras,
            bank,
            rng,
        }
    }

    pub(in crate::game) fn advance(&mut self, dt: f32) {
        advance_group(&mut self.kikimoras, &self.bank, &mut self.rng, dt);
    }
}

/// The river is the pond that runs off the map's southern edge. Its west bank
/// is every open tile left of the river's westernmost water tile on that row.
pub(super) fn river_west_bank(world: &World) -> HashSet<Tile> {
    let Some(river) = world
        .ponds
        .iter()
        .filter(|pond| pond.tiles.iter().any(|&(_, y)| y == world.th - 1))
        .max_by_key(|pond| pond.tiles.len())
        .or_else(|| world.ponds.iter().max_by_key(|pond| pond.tiles.len()))
    else {
        return HashSet::new();
    };

    let mut west_edges: HashMap<i32, i32> = HashMap::new();
    for &(x, y) in &river.tiles {
        let edge = west_edges.entry(y).or_insert(x);
        *edge = (*edge).min(x);
    }

    let eligible: HashSet<Tile> = (0..world.th)
        .flat_map(|y| (0..world.tw).map(move |x| (x, y)))
        .filter(|tile| west_edges.get(&tile.1).is_some_and(|&edge| tile.0 < edge))
        .filter(|tile| !world.blocked.contains(tile))
        .collect();
    largest_component(&eligible)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::TILE;
    use crate::game::Game;
    use crate::gfx::Screen;
    use crate::sprites::load_all;

    #[test]
    fn two_kikimoras_wander_only_on_the_rivers_west_bank() {
        let world = World::kingdom();
        let bank = river_west_bank(&world);
        assert!(
            bank.len() >= 20,
            "the west bank should be roomy, got {} tiles",
            bank.len()
        );

        let mut roamers = KikimoraRoamers::new(&world, 0x4b1c_1a01);
        assert_eq!(roamers.kikimoras.len(), 2);
        for kikimora in &roamers.kikimoras {
            assert!(
                bank.contains(&kikimora.tile),
                "kikimora spawned off the west bank at {:?}",
                kikimora.tile
            );
        }

        let initial: Vec<(i32, i32)> = roamers
            .kikimoras
            .iter()
            .map(|k| (k.x.round() as i32, k.y.round() as i32))
            .collect();
        let mut visited: HashSet<Tile> = roamers.kikimoras.iter().map(|k| k.tile).collect();

        for _ in 0..1200 {
            roamers.advance(0.1);
            for kikimora in &roamers.kikimoras {
                let tile = (
                    (kikimora.x.floor() as i32).div_euclid(TILE),
                    (kikimora.y.floor() as i32).div_euclid(TILE),
                );
                assert!(
                    bank.contains(&tile),
                    "kikimora left the west bank at {tile:?}"
                );
                assert!(
                    !world.blocked.contains(&tile),
                    "kikimora stepped on blocked tile {tile:?}"
                );
                visited.insert(tile);
            }
        }

        let final_positions: Vec<(i32, i32)> = roamers
            .kikimoras
            .iter()
            .map(|k| (k.x.round() as i32, k.y.round() as i32))
            .collect();
        assert_ne!(initial, final_positions, "kikimoras should wander");
        assert!(
            visited.len() >= 6,
            "kikimoras should visit several tiles, visited {visited:?}"
        );
    }

    #[test]
    fn kikimoras_render_in_the_hub_but_not_in_battle() {
        let (cols, rows) = (180, 80);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        // Frame the bottom-left wilds where the west bank sits.
        game.camera = (0, (game.world.ph - rows as i32 * 4).max(0));
        game.layout(cols, rows);

        let mut sprites = load_all();
        let mut screen = Screen::new_scaled(cols, rows, 2);
        game.draw_battle(&mut screen, &mut sprites);
        let with_kikimoras = screen.cur.clone();

        let saved = std::mem::take(&mut game.hub_kikimora.kikimoras);
        game.draw_battle(&mut screen, &mut sprites);
        assert_ne!(
            with_kikimoras, screen.cur,
            "kikimoras should be visible in the hub"
        );
        game.hub_kikimora.kikimoras = saved;

        game.open_battle();
        game.draw_battle(&mut screen, &mut sprites);
        let battle_with_kikimoras = screen.cur.clone();
        game.hub_kikimora.kikimoras.clear();
        game.draw_battle(&mut screen, &mut sprites);
        assert_eq!(battle_with_kikimoras, screen.cur);
    }
}
