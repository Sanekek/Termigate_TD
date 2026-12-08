//! Ten villagers strolling the courtyard inside the kingdom walls.

use std::collections::HashSet;

use crate::sprites::VILLAGERS;
use crate::world::{Rng, World};

use super::roam::{advance_group, largest_component, pick_spawn_tile, Tile, Wanderer};

/// Villagers must never come within a tile of the walls or the gate, so the
/// walkable set starts two tiles in from every barrier.
const WALL_CLEARANCE_TILES: i32 = 1;
const SPAWN_SPACING: i32 = 3;
const WALK_SPEED_MIN: f32 = 6.0;
const WALK_SPEED_RANGE: f32 = 3.0;

/// One stroller per villager sprite, so every face appears in the courtyard.
pub(in crate::game) struct HubVillagers {
    pub people: Vec<Wanderer>,
    sprites: Vec<&'static str>,
    region: HashSet<Tile>,
    rng: Rng,
}

impl HubVillagers {
    pub(in crate::game) fn new(world: &World, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let region = courtyard_region(world);
        if region.is_empty() {
            return Self {
                people: Vec::new(),
                sprites: Vec::new(),
                region,
                rng,
            };
        }

        let mut looks: Vec<&'static str> = VILLAGERS.iter().map(|&(name, _)| name).collect();
        rng.shuffle(&mut looks);

        let mut people: Vec<Wanderer> = Vec::with_capacity(looks.len());
        let mut sprites = Vec::with_capacity(looks.len());
        let mut chosen = Vec::with_capacity(looks.len());
        for sprite in looks {
            let Some(tile) = pick_spawn_tile(&region, &chosen, SPAWN_SPACING, &mut rng) else {
                break;
            };
            chosen.push(tile);
            sprites.push(sprite);
            let speed = WALK_SPEED_MIN + rng.next_f32() * WALK_SPEED_RANGE;
            people.push(Wanderer::new(
                tile,
                people.iter().map(|person| (person.x, person.y)),
                speed,
                &mut rng,
            ));
        }

        Self {
            people,
            sprites,
            region,
            rng,
        }
    }

    pub(in crate::game) fn sprite(&self, index: usize) -> &'static str {
        self.sprites[index]
    }

    pub(in crate::game) fn advance(&mut self, dt: f32) {
        advance_group(&mut self.people, &self.region, &mut self.rng, dt);
    }
}

/// The courtyard floor the villagers may use: open ground or paving inside the
/// wall ring, clear of the keep facade and the fountain, and at least two tiles
/// from every wall and from the gate.
fn courtyard_region(world: &World) -> HashSet<Tile> {
    let Some((min_x, min_y, max_x, max_y)) = wall_bounds(&world.walls) else {
        return HashSet::new();
    };
    let mut barriers = world.walls.clone();
    barriers.push(world.castle);

    let interior: HashSet<Tile> = (min_x + 1..max_x)
        .flat_map(|x| (min_y + 1..max_y).map(move |y| (x, y)))
        .filter(|&tile| is_open_ground(world, tile))
        .filter(|&tile| chebyshev_to_any(&barriers, tile) > WALL_CLEARANCE_TILES)
        .filter(|&tile| !super::scene::keep_covers(tile))
        .filter(|&tile| !super::fountain::fountain_covers(tile))
        .collect();
    largest_component(&interior)
}

/// Scenery and buildings are `blocked`, but so are the paved paths and plaza;
/// villagers can stroll over the paving, just not through solid things.
fn is_open_ground(world: &World, tile: Tile) -> bool {
    !world.blocked.contains(&tile) || world.pathset.contains(&tile) || world.plaza.contains(&tile)
}

fn wall_bounds(walls: &[Tile]) -> Option<(i32, i32, i32, i32)> {
    let (&(first_x, first_y), rest) = walls.split_first()?;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (first_x, first_y, first_x, first_y);
    for &(x, y) in rest {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    Some((min_x, min_y, max_x, max_y))
}

fn chebyshev_to_any(barriers: &[Tile], (tx, ty): Tile) -> i32 {
    barriers
        .iter()
        .map(|&(bx, by)| (tx - bx).abs().max((ty - by).abs()))
        .min()
        .unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::TILE;
    use crate::game::Game;
    use crate::gfx::Screen;
    use crate::sprites::load_all;

    #[test]
    fn all_ten_villagers_stroll_inside_the_walls_clear_of_them() {
        let world = World::kingdom();
        let (min_x, min_y, max_x, max_y) = wall_bounds(&world.walls).expect("kingdom has walls");
        let mut barriers = world.walls.clone();
        barriers.push(world.castle);
        let mut villagers = HubVillagers::new(&world, 0x71a1_1a60);

        assert_eq!(villagers.people.len(), VILLAGERS.len());
        for person in &villagers.people {
            let (x, y) = person.tile;
            assert!(
                x > min_x && x < max_x && y > min_y && y < max_y,
                "villager spawned outside the walls at {:?}",
                person.tile
            );
            let distance = chebyshev_to_any(&barriers, person.tile);
            assert!(
                distance > WALL_CLEARANCE_TILES,
                "villager spawned {distance} tiles from the walls at {:?}",
                person.tile
            );
        }

        let initial: Vec<(i32, i32)> = villagers
            .people
            .iter()
            .map(|person| (person.x.round() as i32, person.y.round() as i32))
            .collect();
        let mut visited: HashSet<Tile> = villagers.people.iter().map(|p| p.tile).collect();

        for _ in 0..1500 {
            villagers.advance(0.1);
            for person in &villagers.people {
                let tile = (
                    (person.x.floor() as i32).div_euclid(TILE),
                    (person.y.floor() as i32).div_euclid(TILE),
                );
                let distance = chebyshev_to_any(&barriers, tile);
                assert!(
                    distance > WALL_CLEARANCE_TILES,
                    "villager came within {distance} tiles of the walls at {tile:?}"
                );
                assert!(
                    is_open_ground(&world, tile),
                    "villager stepped into solid scenery at {tile:?}"
                );
                visited.insert(tile);
            }
        }

        let final_positions: Vec<(i32, i32)> = villagers
            .people
            .iter()
            .map(|person| (person.x.round() as i32, person.y.round() as i32))
            .collect();
        assert_ne!(initial, final_positions, "villagers should wander");
        assert!(
            visited.len() >= 20,
            "villagers should roam the courtyard, visited {visited:?}"
        );
    }

    #[test]
    fn villagers_are_depth_sorted_around_the_fountain() {
        let (cols, rows) = (180, 80);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();

        let person = game
            .hub_villagers
            .people
            .first_mut()
            .expect("the courtyard has villagers");
        // Stand one tile south of the fountain's bottom edge.
        person.x = 32.0 * TILE as f32;
        person.y = 20.0 * TILE as f32 + TILE as f32 / 2.0;
        person.tile = (32, 20);
        person.flip = false;
        let feet = person.feet_y();

        let mut sprites = load_all();
        let mut screen = Screen::new_scaled(cols, rows, 2);
        game.draw_battle(&mut screen, &mut sprites);

        let fountain_y = game
            .draw_items
            .iter()
            .find(|item| item.2 == 17)
            .map(|item| item.0)
            .expect("the fountain is drawn");
        assert!(
            game.draw_items
                .iter()
                .any(|item| item.2 == 16 && item.0 == feet),
            "the villager south of the fountain is drawn"
        );
        assert!(
            feet > fountain_y,
            "a villager in front of the fountain must draw after it ({feet} > {fountain_y})"
        );
    }

    #[test]
    fn hub_villagers_render_in_the_hub_but_not_in_battle() {
        let (cols, rows) = (180, 80);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();

        let mut sprites = load_all();
        let mut screen = Screen::new_scaled(cols, rows, 2);
        game.draw_battle(&mut screen, &mut sprites);
        let with_villagers = screen.cur.clone();

        let saved = std::mem::take(&mut game.hub_villagers.people);
        game.draw_battle(&mut screen, &mut sprites);
        assert_ne!(
            with_villagers, screen.cur,
            "villagers should be visible in the hub courtyard"
        );
        game.hub_villagers.people = saved;

        game.open_battle();
        game.draw_battle(&mut screen, &mut sprites);
        let battle_with_villagers = screen.cur.clone();
        game.hub_villagers.people.clear();
        game.draw_battle(&mut screen, &mut sprites);
        assert_eq!(battle_with_villagers, screen.cur);
    }
}
