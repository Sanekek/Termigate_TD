//! Hub sheep flock that roams the open pasture outside the courtyard walls.

use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::TAU;

use crate::data::TILE;
use crate::game::fx::Particle;
use crate::game::{Game, Scene};
use crate::world::{Rng, World};

const MIN_FLOCK_SIZE: i32 = 3;
const MAX_FLOCK_SIZE: i32 = 5;
const PASTURE_WALL_LIMIT: i32 = 5;
const HERD_RADIUS: i32 = 2;
const SUBTILE_JITTER: f32 = 4.0;
const WALK_SPEED_MIN: f32 = 11.0;
const WALK_SPEED_RANGE: f32 = 4.0;
const MAX_SIM_STEP: f32 = 0.25;
const MAX_WOOL_PARTICLES: usize = 200;
const WOOL_PARTICLE_SPEED: f32 = 2.0;
const WOOL_COLS: &[u32] = &[0xf9ecd1, 0xd5c8ae, 0xc2b49a];

type Tile = (i32, i32);
type WallBounds = (i32, i32, i32, i32);

pub(in crate::game) struct Sheep {
    pub x: f32,
    pub y: f32,
    pub flip: bool,
    tile: Tile,
    target_tile: Tile,
    target_x: f32,
    target_y: f32,
    walking: bool,
    grazing: bool,
    pause: f32,
    speed: f32,
    anim: f32,
}

impl Sheep {
    pub(in crate::game) fn feet_y(&self) -> i32 {
        self.y.round() as i32 + 5
    }

    pub(in crate::game) fn sprite_and_frame(&self) -> (&'static str, usize) {
        if self.walking {
            ("sheep", (self.anim as usize) % 4)
        } else if self.grazing {
            ("sheep_graze", (self.anim as usize) % 2)
        } else {
            ("sheep", 0)
        }
    }
}

pub(in crate::game) struct SheepFlock {
    pub sheep: Vec<Sheep>,
    pub particles: Vec<Particle>,
    pasture: HashSet<Tile>,
    wall_bounds: Option<WallBounds>,
    herd_tile: Tile,
    prev_herd_tile: Tile,
    herd_distances: HashMap<Tile, i32>,
    herd_pause: f32,
    herd_steps_left: u8,
    rng: Rng,
}

impl SheepFlock {
    pub(in crate::game) fn new(world: &World, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let wall_bounds = wall_tile_bounds(&world.walls);
        let Some(bounds) = wall_bounds else {
            return Self::empty(rng);
        };

        let pasture = select_pasture(world, bounds);
        if pasture.is_empty() {
            return Self::empty(rng);
        }

        let desired_anchor = (world.castle.0 + 6, bounds.3 + 2);
        let herd_tile = pasture
            .iter()
            .copied()
            .min_by_key(|&tile| {
                let south_penalty = i32::from(tile.1 <= bounds.3) * 1000;
                let dist_sq =
                    (tile.0 - desired_anchor.0).pow(2) + (tile.1 - desired_anchor.1).pow(2);
                (south_penalty + dist_sq, tile.1, tile.0)
            })
            .expect("pasture is non-empty");
        let herd_distances = bfs_distances(&pasture, herd_tile);

        let mut nearby: Vec<Tile> = herd_distances
            .iter()
            .filter(|(_, &dist)| dist <= HERD_RADIUS)
            .map(|(&tile, _)| tile)
            .collect();
        nearby.sort_unstable();
        rng.shuffle(&mut nearby);

        let count = rng.next_range(MIN_FLOCK_SIZE, MAX_FLOCK_SIZE + 1) as usize;
        let mut sheep: Vec<Sheep> = Vec::with_capacity(count);
        for index in 0..count {
            let tile = nearby[index % nearby.len()];
            let (x, y) = pick_spaced_point(sheep.iter().map(|s| (s.x, s.y)), tile, &mut rng);
            let flip = rng.next_u32().is_multiple_of(2);
            let grazing = rng.next_f32() < 0.65;
            sheep.push(Sheep {
                x,
                y,
                flip,
                tile,
                target_tile: tile,
                target_x: x,
                target_y: y,
                walking: false,
                grazing,
                pause: 0.5 + rng.next_f32() * 2.5,
                speed: WALK_SPEED_MIN + rng.next_f32() * WALK_SPEED_RANGE,
                anim: rng.next_f32() * 4.0,
            });
        }

        Self {
            sheep,
            particles: Vec::new(),
            pasture,
            wall_bounds: Some(bounds),
            herd_tile,
            prev_herd_tile: herd_tile,
            herd_distances,
            herd_pause: 4.5 + rng.next_f32() * 3.0,
            herd_steps_left: 0,
            rng,
        }
    }

    fn empty(rng: Rng) -> Self {
        Self {
            sheep: Vec::new(),
            particles: Vec::new(),
            pasture: HashSet::new(),
            wall_bounds: None,
            herd_tile: (0, 0),
            prev_herd_tile: (0, 0),
            herd_distances: HashMap::new(),
            herd_pause: 0.0,
            herd_steps_left: 0,
            rng,
        }
    }

    pub(in crate::game) fn advance(&mut self, mut dt: f32) {
        if dt <= 0.0 {
            return;
        }
        if self.sheep.is_empty() && self.particles.is_empty() {
            return;
        }
        while dt > 0.0 {
            let step = dt.min(MAX_SIM_STEP);
            self.particles
                .retain_mut(|p| p.advance(step * WOOL_PARTICLE_SPEED));
            if !self.sheep.is_empty() {
                self.step(step);
            }
            dt -= step;
        }
    }

    /// Spawn a small puff of wool particles if the given world-space rect hits a sheep.
    pub(in crate::game) fn poke_at_world_rect(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
    ) -> bool {
        let hit = self
            .sheep
            .iter()
            .enumerate()
            .filter(|(_, sheep)| {
                let sx0 = sheep.x.round() as i32 - 8;
                let sx1 = sx0 + 16;
                let sy1 = sheep.feet_y() + 1;
                let sy0 = sy1 - 14;
                x0 < sx1 && x1 > sx0 && y0 < sy1 && y1 > sy0
            })
            .max_by_key(|(_, sheep)| sheep.feet_y())
            .map(|(index, _)| index);

        let Some(index) = hit else {
            return false;
        };

        let (sx, sy, feet_y) = {
            let sheep = &mut self.sheep[index];
            sheep.grazing = false;
            sheep.pause = sheep.pause.min(0.6);
            (sheep.x, sheep.y - 2.0, sheep.feet_y() as f32)
        };

        for _ in 0..10 {
            let angle = self.rng.next_f32() * TAU;
            let speed = 10.0 + self.rng.next_f32() * 14.0;
            let life = 0.45 + self.rng.next_f32() * 0.35;
            self.particles.push(Particle {
                x: sx + (self.rng.next_f32() * 6.0 - 3.0),
                y: sy + (self.rng.next_f32() * 4.0 - 2.0),
                vx: angle.cos() * speed,
                vy: angle.sin() * speed * 0.5 - 16.0,
                life,
                maxlife: life,
                cols: WOOL_COLS,
                grav: 42.0,
                size: 1,
                emis: false,
                vertical_bounds: Some((sy - 20.0, feet_y)),
                ground_y: feet_y,
                in_front_at_equal_depth: true,
            });
        }
        if self.particles.len() > MAX_WOOL_PARTICLES {
            let drain = self.particles.len() - MAX_WOOL_PARTICLES;
            self.particles.drain(0..drain);
        }
        true
    }

    fn step(&mut self, dt: f32) {
        self.advance_herd_anchor(dt);

        let occupied: Vec<Tile> = self.sheep.iter().map(|s| s.target_tile).collect();
        let positions: Vec<(f32, f32)> = self
            .sheep
            .iter()
            .map(|s| (s.target_x, s.target_y))
            .collect();

        for index in 0..self.sheep.len() {
            let walking = self.sheep[index].walking;
            self.sheep[index].anim += dt * if walking { 7.5 } else { 2.2 };

            if walking {
                let (arrived, arrived_tile) = {
                    let sheep = &mut self.sheep[index];
                    let dx = sheep.target_x - sheep.x;
                    let dy = sheep.target_y - sheep.y;
                    let distance = dx.hypot(dy);
                    let step = sheep.speed * dt;
                    if distance <= step || distance <= 0.01 {
                        sheep.x = sheep.target_x;
                        sheep.y = sheep.target_y;
                        sheep.tile = sheep.target_tile;
                        sheep.walking = false;
                        (true, sheep.tile)
                    } else {
                        sheep.x += dx / distance * step;
                        sheep.y += dy / distance * step;
                        (false, sheep.tile)
                    }
                };
                if arrived {
                    let herd_dist = self
                        .herd_distances
                        .get(&arrived_tile)
                        .copied()
                        .unwrap_or(i32::MAX);
                    let grazing = self.rng.next_f32() < 0.72;
                    let pause = if herd_dist > HERD_RADIUS {
                        0.15 + self.rng.next_f32() * 0.35
                    } else {
                        1.2 + self.rng.next_f32() * 3.0
                    };
                    let sheep = &mut self.sheep[index];
                    sheep.grazing = grazing;
                    sheep.pause = pause;
                }
                continue;
            }

            let current_tile = self.sheep[index].tile;
            let current_x = self.sheep[index].x;
            let herd_dist = self
                .herd_distances
                .get(&current_tile)
                .copied()
                .unwrap_or(i32::MAX);
            if herd_dist > HERD_RADIUS + 1 {
                self.sheep[index].pause = self.sheep[index].pause.min(0.45);
            }
            self.sheep[index].pause -= dt;
            if self.sheep[index].pause > 0.0 {
                continue;
            }

            let must_regroup = herd_dist > HERD_RADIUS;
            if !must_regroup && self.rng.next_f32() < 0.35 {
                let flip_now = self.rng.next_f32() < 0.4;
                let grazing = self.rng.next_f32() < 0.75;
                let pause = 1.1 + self.rng.next_f32() * 2.4;
                let sheep = &mut self.sheep[index];
                if flip_now {
                    sheep.flip = !sheep.flip;
                }
                sheep.grazing = grazing;
                sheep.pause = pause;
                continue;
            }

            let Some(next_tile) = self.pick_next_tile(current_tile, must_regroup, &occupied) else {
                let pause = 1.0 + self.rng.next_f32() * 1.5;
                let sheep = &mut self.sheep[index];
                sheep.grazing = true;
                sheep.pause = pause;
                continue;
            };

            let (tx, ty) = pick_spaced_point(
                positions
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != index)
                    .map(|(_, &pos)| pos),
                next_tile,
                &mut self.rng,
            );
            let sheep = &mut self.sheep[index];
            if (tx - current_x).abs() >= 0.5 {
                sheep.flip = tx < current_x;
            }
            sheep.target_tile = next_tile;
            sheep.target_x = tx;
            sheep.target_y = ty;
            sheep.walking = true;
            sheep.grazing = false;
        }
    }

    fn advance_herd_anchor(&mut self, dt: f32) {
        let Some(bounds) = self.wall_bounds else {
            return;
        };
        self.herd_pause -= dt;
        if self.herd_pause > 0.0 {
            return;
        }
        if self.herd_steps_left == 0 {
            self.herd_steps_left = self.rng.next_range(3, 7) as u8;
        }

        let mut candidates = Vec::new();
        for neighbor in cardinal_neighbors(self.herd_tile) {
            if !self.pasture.contains(&neighbor) {
                continue;
            }
            let wall_dist = wall_chebyshev_distance(bounds, neighbor);
            let mut weight = if (1..=4).contains(&wall_dist) { 4 } else { 1 };
            if neighbor != self.prev_herd_tile {
                weight *= 3;
            }
            candidates.push((neighbor, weight));
        }

        if let Some(next) = weighted_pick(&candidates, &mut self.rng) {
            self.prev_herd_tile = self.herd_tile;
            self.herd_tile = next;
            self.herd_distances = bfs_distances(&self.pasture, self.herd_tile);
        }

        self.herd_steps_left = self.herd_steps_left.saturating_sub(1);
        self.herd_pause = if self.herd_steps_left == 0 {
            5.0 + self.rng.next_f32() * 4.0
        } else {
            1.8 + self.rng.next_f32() * 0.9
        };
    }

    fn pick_next_tile(
        &mut self,
        current: Tile,
        must_regroup: bool,
        occupied: &[Tile],
    ) -> Option<Tile> {
        let current_dist = self
            .herd_distances
            .get(&current)
            .copied()
            .unwrap_or(i32::MAX);
        let mut best = Vec::new();
        for neighbor in cardinal_neighbors(current) {
            if !self.pasture.contains(&neighbor) {
                continue;
            }
            let dist = self
                .herd_distances
                .get(&neighbor)
                .copied()
                .unwrap_or(i32::MAX);
            if must_regroup {
                if dist < current_dist {
                    best.push(neighbor);
                }
            } else if dist <= HERD_RADIUS {
                best.push(neighbor);
            }
        }
        if best.is_empty() && !must_regroup {
            return None;
        }
        if best.is_empty() {
            for neighbor in cardinal_neighbors(current) {
                if self.pasture.contains(&neighbor) {
                    best.push(neighbor);
                }
            }
        }
        if best.is_empty() {
            return None;
        }
        let min_crowd = best
            .iter()
            .map(|tile| occupied.iter().filter(|&&used| used == *tile).count())
            .min()
            .unwrap_or(0);
        let uncrowded: Vec<Tile> = best
            .into_iter()
            .filter(|tile| occupied.iter().filter(|&&used| used == *tile).count() == min_crowd)
            .collect();
        let choice = self.rng.next_range(0, uncrowded.len() as i32) as usize;
        Some(uncrowded[choice])
    }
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

fn outside_walls((min_x, min_y, max_x, max_y): WallBounds, (tx, ty): Tile) -> bool {
    tx < min_x || tx > max_x || ty < min_y || ty > max_y
}

fn wall_chebyshev_distance((min_x, min_y, max_x, max_y): WallBounds, (tx, ty): Tile) -> i32 {
    let dx = (min_x - tx).max(tx - max_x).max(0);
    let dy = (min_y - ty).max(ty - max_y).max(0);
    dx.max(dy)
}

fn cardinal_neighbors((tx, ty): Tile) -> [Tile; 4] {
    [(tx - 1, ty), (tx + 1, ty), (tx, ty - 1), (tx, ty + 1)]
}

fn select_pasture(world: &World, bounds: WallBounds) -> HashSet<Tile> {
    for limit in [PASTURE_WALL_LIMIT, 8, i32::MAX] {
        let mut eligible = HashSet::new();
        for ty in 0..world.th {
            for tx in 0..world.tw {
                let tile = (tx, ty);
                if !world.blocked.contains(&tile)
                    && outside_walls(bounds, tile)
                    && wall_chebyshev_distance(bounds, tile) <= limit
                {
                    eligible.insert(tile);
                }
            }
        }
        if let Some(component) = best_pasture_component(&eligible, bounds) {
            return component;
        }
    }
    HashSet::new()
}

fn best_pasture_component(eligible: &HashSet<Tile>, bounds: WallBounds) -> Option<HashSet<Tile>> {
    let mut unvisited = eligible.clone();
    let mut best: Option<(bool, usize, HashSet<Tile>)> = None;

    let mut ordered: Vec<Tile> = eligible.iter().copied().collect();
    ordered.sort_unstable();

    for start in ordered {
        if !unvisited.remove(&start) {
            continue;
        }
        let mut component = HashSet::new();
        let mut queue = VecDeque::new();
        component.insert(start);
        queue.push_back(start);
        let mut touches_south = start.1 > bounds.3;

        while let Some(tile) = queue.pop_front() {
            for next in cardinal_neighbors(tile) {
                if unvisited.remove(&next) {
                    touches_south |= next.1 > bounds.3;
                    component.insert(next);
                    queue.push_back(next);
                }
            }
        }

        let candidate_key = (touches_south, component.len());
        let replace = match &best {
            None => true,
            Some((best_south, best_len, _)) => candidate_key > (*best_south, *best_len),
        };
        if replace {
            best = Some((touches_south, component.len(), component));
        }
    }

    best.map(|(_, _, component)| component)
}

fn bfs_distances(pasture: &HashSet<Tile>, origin: Tile) -> HashMap<Tile, i32> {
    let mut distances = HashMap::with_capacity(pasture.len());
    let mut queue = VecDeque::new();
    distances.insert(origin, 0);
    queue.push_back(origin);
    while let Some(tile) = queue.pop_front() {
        let next_dist = distances[&tile] + 1;
        for next in cardinal_neighbors(tile) {
            if pasture.contains(&next) && !distances.contains_key(&next) {
                distances.insert(next, next_dist);
                queue.push_back(next);
            }
        }
    }
    distances
}

fn weighted_pick(candidates: &[(Tile, i32)], rng: &mut Rng) -> Option<Tile> {
    let total: i32 = candidates.iter().map(|&(_, weight)| weight).sum();
    if total <= 0 {
        return None;
    }
    let mut roll = rng.next_range(0, total);
    for &(tile, weight) in candidates {
        if roll < weight {
            return Some(tile);
        }
        roll -= weight;
    }
    candidates.last().map(|&(tile, _)| tile)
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

impl Game {
    pub(crate) fn click_hub_sheep_at(&mut self, col: usize, row: usize) -> bool {
        if self.scene != Scene::Hub || col >= self.viewport_cols || row >= self.viewport_rows {
            return false;
        }
        let sx = col as i32 * 2;
        let sy = row as i32 * 4;
        if !self.clip.contains(sx, sy) {
            return false;
        }
        let wx0 = sx - self.ox;
        let wy0 = sy - self.oy;
        self.hub_sheep
            .poke_at_world_rect(wx0, wy0, wx0 + 2, wy0 + 4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::gfx::Screen;
    use crate::sprites::load_all;

    #[test]
    fn flock_has_three_to_five_sheep_outside_the_walls_and_roams_as_a_group() {
        let world = World::kingdom();
        let bounds = wall_tile_bounds(&world.walls).expect("kingdom has walls");
        let mut flock = SheepFlock::new(&world, 0x54ee_9001);

        assert!(
            (3..=5).contains(&flock.sheep.len()),
            "expected 3-5 sheep, got {}",
            flock.sheep.len()
        );

        let initial_positions: Vec<(i32, i32)> = flock
            .sheep
            .iter()
            .map(|s| (s.x.round() as i32, s.y.round() as i32))
            .collect();
        let mut visited_tiles: HashSet<Tile> = flock.sheep.iter().map(|s| s.tile).collect();

        for _ in 0..1200 {
            flock.advance(0.1);
            let centroid_x =
                flock.sheep.iter().map(|s| s.x).sum::<f32>() / flock.sheep.len() as f32;
            let centroid_y =
                flock.sheep.iter().map(|s| s.y).sum::<f32>() / flock.sheep.len() as f32;

            for sheep in &flock.sheep {
                let tile = (
                    (sheep.x.floor() as i32).div_euclid(TILE),
                    (sheep.y.floor() as i32).div_euclid(TILE),
                );
                assert!(
                    outside_walls(bounds, tile),
                    "sheep entered inside walls at {tile:?} (wall bounds {bounds:?})"
                );
                assert!(
                    !world.blocked.contains(&tile),
                    "sheep stepped on blocked tile {tile:?}"
                );
                let dist_from_group = (sheep.x - centroid_x).hypot(sheep.y - centroid_y);
                assert!(
                    dist_from_group <= 4.5 * TILE as f32,
                    "sheep strayed too far from group ({dist_from_group} px)"
                );
                visited_tiles.insert(tile);
            }
        }

        let final_positions: Vec<(i32, i32)> = flock
            .sheep
            .iter()
            .map(|s| (s.x.round() as i32, s.y.round() as i32))
            .collect();
        assert_ne!(initial_positions, final_positions);
        assert!(
            visited_tiles.len() >= 6,
            "flock should roam across multiple tiles, visited {visited_tiles:?}"
        );
    }

    #[test]
    fn sheep_render_in_the_hub_only_and_never_inside_the_walls() {
        let (cols, rows) = (180, 60);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        let mut sprites = load_all();
        let mut screen = Screen::new_scaled(cols, rows, 2);

        game.draw_battle(&mut screen, &mut sprites);
        let with_sheep = screen.cur.clone();

        let saved = std::mem::take(&mut game.hub_sheep.sheep);
        game.draw_battle(&mut screen, &mut sprites);
        let without_sheep = screen.cur.clone();
        assert_ne!(with_sheep, without_sheep, "sheep should be visible in hub");

        // Every pixel changed by sheep must lie outside the courtyard wall bounds.
        let (bx0, by0, bx1, by1) = game.hub_courtyard_bounds().unwrap();
        let mut changed_outside = 0usize;
        for (idx, (&a, &b)) in with_sheep.iter().zip(&without_sheep).enumerate() {
            if a == b {
                continue;
            }
            let wx = (idx % screen.pw) as i32 * screen.coord_scale - game.ox;
            let wy = (idx / screen.pw) as i32 * screen.coord_scale - game.oy;
            assert!(
                wx < bx0 || wx >= bx1 || wy < by0 || wy >= by1,
                "sheep rendered inside the walls at world ({wx}, {wy}), bounds ({bx0}..{bx1}, {by0}..{by1})"
            );
            changed_outside += 1;
        }
        assert!(changed_outside > 0);

        // Restoring sheep and switching to battle must not draw hub sheep.
        game.hub_sheep.sheep = saved;
        game.open_battle();
        game.draw_battle(&mut screen, &mut sprites);
        let battle_with_sheep = screen.cur.clone();
        game.hub_sheep.sheep.clear();
        game.draw_battle(&mut screen, &mut sprites);
        assert_eq!(battle_with_sheep, screen.cur);
    }

    #[test]
    fn clicking_a_sheep_makes_wool_particles_fly_and_fade_in_the_hub() {
        let (cols, rows) = (180, 60);
        let mut game = Game::new(cols, rows);
        game.open_kingdom();
        assert!(game.hub_sheep.particles.is_empty());

        let sheep = &game.hub_sheep.sheep[0];
        let col = ((game.ox + sheep.x.round() as i32) / 2) as usize;
        let row = ((game.oy + sheep.feet_y() - 4) / 4) as usize;
        assert!(game.click_hub_sheep_at(col, row));
        assert!(!game.hub_sheep.particles.is_empty());

        let initial_positions: Vec<(f32, f32)> = game
            .hub_sheep
            .particles
            .iter()
            .map(|p| (p.x, p.y))
            .collect();

        let mut sprites = load_all();
        let mut screen = Screen::new_scaled(cols, rows, 2);
        game.draw_battle(&mut screen, &mut sprites);
        let with_wool = screen.cur.clone();
        let saved_particles = std::mem::take(&mut game.hub_sheep.particles);
        game.draw_battle(&mut screen, &mut sprites);
        assert_ne!(with_wool, screen.cur, "wool particles should render in hub");
        game.hub_sheep.particles = saved_particles;

        game.update(0.1);
        let moved_positions: Vec<(f32, f32)> = game
            .hub_sheep
            .particles
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        assert_ne!(initial_positions, moved_positions);

        for _ in 0..3 {
            game.update(0.1);
        }
        assert!(
            game.hub_sheep.particles.is_empty(),
            "wool particles should expire cleanly"
        );
    }
}
