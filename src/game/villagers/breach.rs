//! Courtyard enemies have no combat entity, health bar, bounty, or wave membership.
use super::{Tile, Villager};
use crate::data::{EnemyKind, TILE};
use crate::game::Enemy;
use crate::world::World;
use std::collections::{HashMap, VecDeque};

const STRIKE_TIME: f32 = 0.60;

enum Action {
    Cross {
        direction: Tile,
        at_lip: bool,
    },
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
    pub lift: f32,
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
        enemy: &Enemy,
        direction: Tile,
        kills: usize,
        final_strike: bool,
        broke_gate: bool,
    ) -> Self {
        Self {
            kind: enemy.kind,
            x: enemy.x,
            // Convert the road sprite baseline to the courtyard foot anchor.
            y: enemy.y
                + if enemy.kind.data().fly > 0.0 {
                    4.0
                } else {
                    1.0
                },
            flip: enemy.flip,
            animation: enemy.anim,
            lift: enemy.lift,
            kills,
            final_strike,
            broke_gate,
            action: Action::Cross {
                direction,
                at_lip: false,
            },
        }
    }

    /// Follow the inside edge of the wall if a Gate Ward tower covers the
    /// landing. Stop scanning at a gap in the authored courtyard.
    fn crossing_goal(
        world: &World,
        dir: Tile,
        at_lip: bool,
        pos: (f32, f32),
    ) -> ((f32, f32), bool) {
        let (gx, gy) = world.castle;
        let (dx, dy) = dir;
        let first = (gx + dx, gy + dy);
        let (cx, cy) = anchor(world.castle);
        let lip = (cx + (dx * TILE / 2) as f32, cy + (dy * TILE / 2) as f32);
        if !at_lip {
            return (lip, false);
        }
        let mut landing = None;
        for side in [-1, 1] {
            let mut tile = first;
            let mut distance = 0;
            while world.courtyard.contains(&tile) {
                if !world.towers.contains_key(&tile) {
                    if landing.is_none_or(|(best, _)| distance < best) {
                        landing = Some((distance, tile));
                    }
                    break;
                }
                tile = (tile.0 + side * dy, tile.1 - side * dx);
                distance += 1;
            }
        }
        let Some((_, tile)) = landing else {
            return (lip, true);
        };
        let center = anchor(tile);
        let corner = if dx == 0 {
            (center.0, lip.1)
        } else {
            (lip.0, center.1)
        };
        let sideways = if dx == 0 {
            (pos.0 - corner.0).abs()
        } else {
            (pos.1 - corner.1).abs()
        };
        if sideways > 0.001 {
            (corner, false)
        } else {
            (center, true)
        }
    }

    #[cfg(test)]
    pub(super) fn crossing(&self) -> bool {
        matches!(self.action, Action::Cross { .. })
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
        self.lift = (self.lift - dt * 16.0).max(0.0);
        match &mut self.action {
            Action::Cross { direction, at_lip } => {
                let (goal, last) =
                    Self::crossing_goal(world, *direction, *at_lip, (self.x, self.y));
                let dx = goal.0 - self.x;
                let dy = goal.1 - self.y;
                let distance = dx.hypot(dy);
                let data = self.kind.data();
                let step = (data.spd * dt).min(distance);
                if distance > 0.0 {
                    self.x += dx * (step / distance);
                    self.y += dy * (step / distance);
                    if dx.abs() > 0.1 {
                        self.flip = dx < 0.0;
                    }
                }
                self.animation += if data.step > 0.0 {
                    step / data.step
                } else if self.kind == EnemyKind::Drake {
                    4.5 * dt
                } else {
                    8.0 * dt
                };
                if step >= distance {
                    if last && self.kills == 0 && !self.final_strike {
                        self.finish_encounter();
                    } else if last {
                        self.action = Action::Seek;
                    } else {
                        *at_lip = true;
                    }
                }
            }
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
