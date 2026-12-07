//! Lone boars and wolves roaming the deep wilds beyond the kingdom walls.

use std::collections::HashSet;

use crate::world::{Rng, World};

use super::roam::{advance_group, components, Tile, Wanderer};

const WALL_CLEARANCE_TILES: i32 = 8;
const MIN_COMPONENT_TILES: usize = 20;
const SPAWN_SPACING: i32 = 5;
const KINDS: [WildKind; 7] = [
    WildKind::Boar,
    WildKind::Wolf,
    WildKind::Boar,
    WildKind::Wolf,
    WildKind::Boar,
    WildKind::Wolf,
    WildKind::Boar,
];

type WallBounds = (i32, i32, i32, i32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::game) enum WildKind {
    Boar,
    Wolf,
}

impl WildKind {
    pub(in crate::game) fn sprite_name(self) -> &'static str {
        match self {
            Self::Boar => "boar",
            Self::Wolf => "wolf",
        }
    }

    pub(in crate::game) fn frames(self) -> usize {
        match self {
            Self::Boar => 3,
            Self::Wolf => 4,
        }
    }

    fn speed(self, rng: &mut Rng) -> f32 {
        match self {
            Self::Boar => 9.0 + rng.next_f32() * 4.0,
            Self::Wolf => 14.0 + rng.next_f32() * 5.0,
        }
    }
}

/// Four boars and three wolves, each wandering alone through the main wilds at
/// least eight tiles clear of the kingdom walls. The river's left shore is
/// reserved for the kikimoras, so no beast spawns or roams there.
pub(in crate::game) struct WildRoamers {
    pub beasts: Vec<Wanderer>,
    kinds: Vec<WildKind>,
    region: HashSet<Tile>,
    rng: Rng,
}

impl WildRoamers {
    pub(in crate::game) fn new(world: &World, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let shore = super::kikimora::river_west_bank(world);
        let mut regions = deep_wild_components(world, &shore);
        let region: HashSet<Tile> = regions.iter().flatten().copied().collect();
        if regions.is_empty() {
            return Self {
                beasts: Vec::new(),
                kinds: Vec::new(),
                region,
                rng,
            };
        }

        // Alternate between regions so the animals spread around the map.
        rng.shuffle(&mut regions);
        let mut beasts: Vec<Wanderer> = Vec::with_capacity(KINDS.len());
        let mut kinds = Vec::with_capacity(KINDS.len());
        let mut chosen = Vec::with_capacity(KINDS.len());
        for (index, &kind) in KINDS.iter().enumerate() {
            let Some(tile) = pick_spawn_tile(&regions[index % regions.len()], &chosen, &mut rng)
            else {
                continue;
            };
            chosen.push(tile);
            kinds.push(kind);
            beasts.push(Wanderer::new(
                tile,
                beasts.iter().map(|b| (b.x, b.y)),
                kind.speed(&mut rng),
                &mut rng,
            ));
        }

        Self {
            beasts,
            kinds,
            region,
            rng,
        }
    }

    pub(in crate::game) fn kind(&self, index: usize) -> WildKind {
        self.kinds[index]
    }

    pub(in crate::game) fn advance(&mut self, dt: f32) {
        advance_group(&mut self.beasts, &self.region, &mut self.rng, dt);
    }
}

fn pick_spawn_tile(region: &HashSet<Tile>, chosen: &[Tile], rng: &mut Rng) -> Option<Tile> {
    let mut tiles: Vec<Tile> = region.iter().copied().collect();
    tiles.sort_unstable();
    rng.shuffle(&mut tiles);
    tiles
        .iter()
        .copied()
        .find(|&tile| {
            chosen.iter().all(|&other| {
                (tile.0 - other.0).abs().max((tile.1 - other.1).abs()) >= SPAWN_SPACING
            })
        })
        .or_else(|| tiles.first().copied())
}

fn deep_wild_components(world: &World, shore: &HashSet<Tile>) -> Vec<HashSet<Tile>> {
    let Some(bounds) = wall_tile_bounds(&world.walls) else {
        return Vec::new();
    };
    let eligible: HashSet<Tile> = (0..world.th)
        .flat_map(|y| (0..world.tw).map(move |x| (x, y)))
        .filter(|tile| !world.blocked.contains(tile))
        .filter(|&tile| wall_chebyshev_distance(bounds, tile) > WALL_CLEARANCE_TILES)
        .collect();
    components(&eligible)
        .into_iter()
        .filter(|component| component.len() >= MIN_COMPONENT_TILES)
        // Keep the boars and wolves on the main map; the left shore is the
        // kikimoras' corner.
        .filter(|component| component.is_disjoint(shore))
        .collect()
}

fn wall_tile_bounds(walls: &[Tile]) -> Option<WallBounds> {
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

fn wall_chebyshev_distance((min_x, min_y, max_x, max_y): WallBounds, (tx, ty): Tile) -> i32 {
    let dx = (min_x - tx).max(tx - max_x).max(0);
    let dy = (min_y - ty).max(ty - max_y).max(0);
    dx.max(dy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::TILE;
    use crate::game::Game;
    use crate::gfx::Screen;
    use crate::sprites::load_all;

    #[test]
    fn wild_beasts_keep_more_than_eight_tiles_from_the_walls() {
        let world = World::kingdom();
        let bounds = wall_tile_bounds(&world.walls).expect("kingdom has walls");
        let shore = super::super::kikimora::river_west_bank(&world);
        let mut roamers = WildRoamers::new(&world, 0xb04a_5701);

        let boars = (0..roamers.beasts.len())
            .filter(|&i| roamers.kind(i) == WildKind::Boar)
            .count();
        let wolves = (0..roamers.beasts.len())
            .filter(|&i| roamers.kind(i) == WildKind::Wolf)
            .count();
        assert_eq!((boars, wolves), (4, 3));
        for beast in &roamers.beasts {
            assert!(
                !shore.contains(&beast.tile),
                "boars and wolves should keep to the main map, not the left shore"
            );
        }

        let initial: Vec<(i32, i32)> = roamers
            .beasts
            .iter()
            .map(|b| (b.x.round() as i32, b.y.round() as i32))
            .collect();
        let mut visited: HashSet<Tile> = roamers.beasts.iter().map(|b| b.tile).collect();

        for _ in 0..1500 {
            roamers.advance(0.1);
            for beast in &roamers.beasts {
                let tile = (
                    (beast.x.floor() as i32).div_euclid(TILE),
                    (beast.y.floor() as i32).div_euclid(TILE),
                );
                let distance = wall_chebyshev_distance(bounds, tile);
                assert!(
                    distance > WALL_CLEARANCE_TILES,
                    "beast came within {distance} tiles of the walls at {tile:?}"
                );
                assert!(
                    !world.blocked.contains(&tile),
                    "beast stepped on blocked tile {tile:?}"
                );
                assert!(
                    !shore.contains(&tile),
                    "beast wandered onto the left shore at {tile:?}"
                );
                visited.insert(tile);
            }
        }

        let final_positions: Vec<(i32, i32)> = roamers
            .beasts
            .iter()
            .map(|b| (b.x.round() as i32, b.y.round() as i32))
            .collect();
        assert_ne!(initial, final_positions, "wild beasts should wander");
        assert!(
            visited.len() >= 20,
            "wild beasts should rove across the map, visited {visited:?}"
        );
    }

    #[test]
    fn wild_beasts_render_in_the_hub_but_not_in_battle() {
        // A screen large enough to show the whole 64x40-tile kingdom map.
        let (cols, rows) = (512, 160);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();

        let mut sprites = load_all();
        let mut screen = Screen::new_scaled(cols, rows, 2);
        game.draw_battle(&mut screen, &mut sprites);
        let with_beasts = screen.cur.clone();

        let saved = std::mem::take(&mut game.hub_wild.beasts);
        game.draw_battle(&mut screen, &mut sprites);
        assert_ne!(
            with_beasts, screen.cur,
            "boars and wolves should be visible in the hub"
        );
        game.hub_wild.beasts = saved;

        game.open_battle();
        game.draw_battle(&mut screen, &mut sprites);
        let battle_with_beasts = screen.cur.clone();
        game.hub_wild.beasts.clear();
        game.draw_battle(&mut screen, &mut sprites);
        assert_eq!(battle_with_beasts, screen.cur);
    }
}
