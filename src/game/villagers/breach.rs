//! Courtyard enemies have no combat entity, health bar, bounty, or wave membership.
use super::{Tile, Villager};
use crate::data::{EnemyKind, TILE};
use crate::world::World;
use std::collections::{HashMap, VecDeque};

const STRIKE_TIME: f32 = 0.60;

enum Action {
    Seek,
    Pursue {
        target: usize,
        path: Vec<Tile>,
        flank: Option<Tile>,
    },
    Strike {
        target: usize,
        elapsed: f32,
    },
    Standing,
    Dead,
}

pub(in crate::game) struct Intruder {
    pub kind: EnemyKind,
    pub x: f32,
    pub y: f32,
    pub flip: bool,
    pub animation: f32,
    kills: usize,
    final_strike: bool,
    broke_gate: bool,
    action: Action,
}

fn anchor((x, y): Tile) -> (f32, f32) {
    ((x * TILE + TILE / 2) as f32, (y * TILE + TILE - 2) as f32)
}

fn tile_at(x: f32, y: f32) -> Tile {
    (
        (x / TILE as f32).floor() as i32,
        ((y - (TILE / 2 - 2) as f32) / TILE as f32).floor() as i32,
    )
}

impl Intruder {
    pub(super) fn new(
        kind: EnemyKind,
        entry: Tile,
        kills: usize,
        final_strike: bool,
        broke_gate: bool,
    ) -> Self {
        let (x, y) = anchor(entry);
        Self {
            kind,
            x,
            y,
            flip: false,
            animation: 0.0,
            kills,
            final_strike,
            broke_gate,
            action: Action::Seek,
        }
    }

    fn finish_encounter(&mut self) {
        self.action = if self.broke_gate {
            Action::Standing
        } else {
            Action::Dead
        };
    }

    pub fn lunge(&self) -> f32 {
        match self.action {
            Action::Strike { elapsed, .. } => {
                (elapsed / STRIKE_TIME * std::f32::consts::PI).sin()
                    * if self.flip { -3.0 } else { 3.0 }
            }
            _ => 0.0,
        }
    }

    pub(super) fn finished(&self) -> bool {
        matches!(self.action, Action::Dead)
    }

    pub(super) fn reroute(&mut self, people: &mut [Villager]) {
        if let Action::Pursue { target, .. } | Action::Strike { target, .. } = self.action {
            if let Some(v) = people.iter_mut().find(|v| v.id == target) {
                v.attackers -= 1;
                v.recoil = 0.0;
            }
            self.action = Action::Seek;
        }
    }

    fn seek(&mut self, world: &World, people: &mut [Villager]) {
        let origin = tile_at(self.x, self.y);
        let mut routes = HashMap::new();
        let mut queue = VecDeque::new();
        if world.courtyard.contains(&origin) && !world.towers.contains_key(&origin) {
            routes.insert(origin, (origin, 0));
            queue.push_back(origin);
        }
        while let Some(tile @ (x, y)) = queue.pop_front() {
            let depth = routes[&tile].1;
            for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if world.courtyard.contains(&next)
                    && !world.towers.contains_key(&next)
                    && !routes.contains_key(&next)
                {
                    routes.insert(next, (tile, depth + 1));
                    queue.push_back(next);
                }
            }
        }
        let closest = people
            .iter()
            .filter(|v| !v.dead)
            .filter_map(|v| {
                let (x, y) = v.feet()?;
                let tile = tile_at(x as f32, y as f32);
                let depth = routes.get(&tile)?.1;
                let distance = (self.x - x as f32).hypot(self.y - y as f32);
                Some((
                    v.attackers > 0,
                    depth,
                    distance as i32,
                    v.attackers,
                    v.id,
                    tile,
                ))
            })
            .min();
        if let Some((_, _, _, attackers, target, mut tile)) = closest {
            let mut path = Vec::new();
            while tile != origin {
                path.push(tile);
                tile = routes[&tile].0;
            }
            people
                .iter_mut()
                .find(|v| v.id == target)
                .unwrap()
                .attackers += 1;
            // Shared attackers finish on different sides so their sprites stay readable.
            let flanks = [(5, -3), (-5, 3), (-5, -3), (5, 3)];
            let flank = attackers.checked_sub(1).map(|i| flanks[i % flanks.len()]);
            self.action = Action::Pursue {
                target,
                path,
                flank,
            };
            return;
        }
        for v in people.iter_mut().filter(|v| !v.dead).take(self.kills) {
            v.dead = true;
        }
        self.finish_encounter();
    }

    pub(super) fn advance(&mut self, world: &World, people: &mut [Villager], dt: f32) {
        match &mut self.action {
            Action::Seek => self.seek(world, people),
            Action::Standing | Action::Dead => {}
            Action::Pursue {
                target,
                path,
                flank,
            } => {
                let Some(v) = people.iter().find(|v| v.id == *target && !v.dead) else {
                    self.seek(world, people);
                    return;
                };
                let (vx, vy) = v.feet().unwrap();
                let mut waypoint = path.last().copied();
                let mut goal = (vx as f32, vy as f32);
                if let Some((fx, fy)) = *flank {
                    let tile = tile_at(goal.0, goal.1);
                    let (cx, cy) = anchor(tile);
                    goal = (
                        (goal.0 + fx as f32).clamp(cx - 7.0, cx + 7.0),
                        (goal.1 + fy as f32).clamp(cy - 7.0, cy + 7.0),
                    );
                    if waypoint == Some(tile) {
                        waypoint = None;
                    }
                }
                let (gx, gy) = waypoint.map(anchor).unwrap_or(goal);
                let (dx, dy) = (gx - self.x, gy - self.y);
                let distance = dx.hypot(dy);
                let reach = if waypoint.is_some() || flank.is_some() {
                    0.0
                } else {
                    8.0
                };
                let step =
                    (self.kind.data().spd.clamp(18.0, 45.0) * dt).min((distance - reach).max(0.0));
                if dx.abs() > 0.1 {
                    self.flip = dx < 0.0;
                }
                if distance > 0.0 {
                    self.x += dx / distance * step;
                    self.y += dy / distance * step;
                }
                self.animation += dt * 8.0;
                // Stop beside the villager even when they occupy the final waypoint.
                let contact = if flank.is_some() {
                    waypoint.is_none() && distance <= step + 0.01
                } else {
                    path.len() <= 1 && (self.x - vx as f32).hypot(self.y - vy as f32) <= 8.1
                };
                if contact {
                    self.flip = self.x > vx as f32;
                    self.action = Action::Strike {
                        target: *target,
                        elapsed: 0.0,
                    };
                } else if distance <= step + reach + 0.01 {
                    path.pop();
                }
            }
            Action::Strike { target, elapsed } => {
                let Some(v) = people.iter_mut().find(|v| v.id == *target && !v.dead) else {
                    self.seek(world, people);
                    return;
                };
                *elapsed += dt;
                v.recoil = ((*elapsed / STRIKE_TIME).min(1.0) * std::f32::consts::PI).sin()
                    * if self.flip { -2.0 } else { 2.0 };
                if *elapsed < STRIKE_TIME {
                    return;
                }
                v.attackers -= 1;
                v.recoil = 0.0;
                if self.kills > 0 {
                    self.kills -= 1;
                    v.dead = true;
                    if self.kills > 0 || self.final_strike {
                        self.action = Action::Seek;
                        return;
                    }
                }
                self.finish_encounter();
            }
        }
    }
}
