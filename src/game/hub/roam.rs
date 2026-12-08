//! Shared tile-walking for the hub's wild creatures.

use std::collections::{HashSet, VecDeque};

use crate::data::TILE;
use crate::world::Rng;

pub(in crate::game) type Tile = (i32, i32);

const MAX_SIM_STEP: f32 = 0.25;
const SUBTILE_JITTER: f32 = 4.0;

pub(in crate::game) struct Wanderer {
    pub x: f32,
    pub y: f32,
    pub flip: bool,
    pub tile: Tile,
    target_tile: Tile,
    target_x: f32,
    target_y: f32,
    walking: bool,
    pause: f32,
    speed: f32,
    anim: f32,
}

impl Wanderer {
    pub(in crate::game) fn new(
        tile: Tile,
        others: impl Iterator<Item = (f32, f32)> + Clone,
        speed: f32,
        rng: &mut Rng,
    ) -> Self {
        let (x, y) = pick_spaced_point(others, tile, rng);
        Self {
            x,
            y,
            flip: rng.next_u32().is_multiple_of(2),
            tile,
            target_tile: tile,
            target_x: x,
            target_y: y,
            walking: false,
            pause: 0.4 + rng.next_f32() * 1.8,
            speed,
            anim: rng.next_f32() * 2.0,
        }
    }

    pub(in crate::game) fn feet_y(&self) -> i32 {
        self.y.round() as i32 + 5
    }

    pub(in crate::game) fn frame(&self, frames: usize) -> usize {
        if self.walking {
            (self.anim as usize) % frames
        } else {
            0
        }
    }
}

/// Advance every wanderer along its own random walk inside `region`.
pub(in crate::game) fn advance_group(
    wanderers: &mut [Wanderer],
    region: &HashSet<Tile>,
    rng: &mut Rng,
    mut dt: f32,
) {
    if dt <= 0.0 || wanderers.is_empty() {
        return;
    }
    while dt > 0.0 {
        let step = dt.min(MAX_SIM_STEP);
        step_group(wanderers, region, rng, step);
        dt -= step;
    }
}

fn step_group(wanderers: &mut [Wanderer], region: &HashSet<Tile>, rng: &mut Rng, dt: f32) {
    let occupied: Vec<Tile> = wanderers.iter().map(|w| w.target_tile).collect();
    let positions: Vec<(f32, f32)> = wanderers.iter().map(|w| (w.target_x, w.target_y)).collect();

    for (index, wanderer) in wanderers.iter_mut().enumerate() {
        let walking = wanderer.walking;
        wanderer.anim += dt * if walking { 7.0 } else { 1.8 };

        if walking {
            let dx = wanderer.target_x - wanderer.x;
            let dy = wanderer.target_y - wanderer.y;
            let distance = dx.hypot(dy);
            let step = wanderer.speed * dt;
            if distance <= step || distance <= 0.01 {
                wanderer.x = wanderer.target_x;
                wanderer.y = wanderer.target_y;
                wanderer.tile = wanderer.target_tile;
                wanderer.walking = false;
                wanderer.pause = 0.8 + rng.next_f32() * 2.6;
                if rng.next_f32() < 0.35 {
                    wanderer.flip = !wanderer.flip;
                }
            } else {
                wanderer.x += dx / distance * step;
                wanderer.y += dy / distance * step;
            }
            continue;
        }

        wanderer.pause -= dt;
        if wanderer.pause > 0.0 {
            continue;
        }

        if rng.next_f32() < 0.28 {
            if rng.next_f32() < 0.5 {
                wanderer.flip = !wanderer.flip;
            }
            wanderer.pause = 0.6 + rng.next_f32() * 2.0;
            continue;
        }

        let current_tile = wanderer.tile;
        let current_x = wanderer.x;
        let Some(next_tile) = pick_next_tile(region, index, current_tile, &occupied, rng) else {
            wanderer.pause = 0.8 + rng.next_f32() * 1.4;
            continue;
        };

        let (tx, ty) = pick_spaced_point(
            positions
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != index)
                .map(|(_, &pos)| pos),
            next_tile,
            rng,
        );
        if (tx - current_x).abs() >= 0.5 {
            wanderer.flip = tx < current_x;
        }
        wanderer.target_tile = next_tile;
        wanderer.target_x = tx;
        wanderer.target_y = ty;
        wanderer.walking = true;
    }
}

fn pick_next_tile(
    region: &HashSet<Tile>,
    index: usize,
    current: Tile,
    occupied: &[Tile],
    rng: &mut Rng,
) -> Option<Tile> {
    let mut candidates: Vec<Tile> = cardinal_neighbors(current)
        .into_iter()
        .filter(|tile| region.contains(tile))
        .collect();
    if candidates.is_empty() {
        return None;
    }

    let crowd = |tile: Tile| {
        occupied
            .iter()
            .enumerate()
            .filter(|&(i, &used)| i != index && used == tile)
            .count()
    };
    let min_crowd = candidates.iter().map(|&tile| crowd(tile)).min()?;
    candidates.retain(|&tile| crowd(tile) == min_crowd);

    let choice = rng.next_range(0, candidates.len() as i32) as usize;
    Some(candidates[choice])
}

/// Every connected set of region tiles, largest first.
pub(in crate::game) fn components(region: &HashSet<Tile>) -> Vec<HashSet<Tile>> {
    let mut unvisited = region.clone();
    let mut found = Vec::new();
    let mut ordered: Vec<Tile> = region.iter().copied().collect();
    ordered.sort_unstable();

    for start in ordered {
        if !unvisited.remove(&start) {
            continue;
        }
        let mut component = HashSet::new();
        let mut queue = VecDeque::new();
        component.insert(start);
        queue.push_back(start);
        while let Some(tile) = queue.pop_front() {
            for next in cardinal_neighbors(tile) {
                if unvisited.remove(&next) {
                    component.insert(next);
                    queue.push_back(next);
                }
            }
        }
        found.push(component);
    }

    found.sort_by_key(|component| std::cmp::Reverse(component.len()));
    found
}

/// The largest connected set of region tiles.
pub(in crate::game) fn largest_component(region: &HashSet<Tile>) -> HashSet<Tile> {
    components(region).into_iter().next().unwrap_or_default()
}

pub(in crate::game) fn cardinal_neighbors((tx, ty): Tile) -> [Tile; 4] {
    [(tx - 1, ty), (tx + 1, ty), (tx, ty - 1), (tx, ty + 1)]
}

/// Pick a random spawn tile at least `spacing` tiles (Chebyshev) from every
/// tile already taken, falling back to any free tile.
pub(in crate::game) fn pick_spawn_tile(
    region: &HashSet<Tile>,
    chosen: &[Tile],
    spacing: i32,
    rng: &mut Rng,
) -> Option<Tile> {
    let mut tiles: Vec<Tile> = region.iter().copied().collect();
    tiles.sort_unstable();
    rng.shuffle(&mut tiles);
    tiles
        .iter()
        .copied()
        .find(|&tile| {
            chosen
                .iter()
                .all(|&other| (tile.0 - other.0).abs().max((tile.1 - other.1).abs()) >= spacing)
        })
        .or_else(|| tiles.first().copied())
}

fn tile_center_px((tx, ty): Tile) -> (f32, f32) {
    ((tx * TILE + TILE / 2) as f32, (ty * TILE + TILE / 2) as f32)
}

fn pick_spaced_point(
    others: impl Iterator<Item = (f32, f32)> + Clone,
    tile: Tile,
    rng: &mut Rng,
) -> (f32, f32) {
    let (cx, cy) = tile_center_px(tile);
    let mut best = (cx, cy);
    let mut best_min_dist = -1.0f32;
    for _ in 0..4 {
        let px = cx + (rng.next_f32() * 2.0 - 1.0) * SUBTILE_JITTER;
        let py = cy + (rng.next_f32() * 2.0 - 1.0) * SUBTILE_JITTER;
        let min_dist = others
            .clone()
            .map(|(ox, oy)| (ox - px).hypot(oy - py))
            .fold(f32::MAX, f32::min);
        if min_dist > best_min_dist {
            best_min_dist = min_dist;
            best = (px, py);
        }
    }
    best
}
