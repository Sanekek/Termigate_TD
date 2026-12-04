mod breach;
use crate::data::{EnemyKind, TILE};
use crate::sprites::VILLAGERS;
use crate::world::{Rng, World};
use breach::Intruder;

type Tile = (i32, i32);

struct Walk {
    from: Tile,
    to: Tile,
    progress: f32,
}

pub(super) struct Villager {
    id: usize,
    attackers: usize,
    pub recoil: f32,
    dead: bool,
    pub sprite: &'static str,
    pub flip: bool,
    walk: Option<Walk>,
    pause: f32,
    speed: f32,
}

impl Villager {
    /// World-space foot position used both for drawing and depth sorting.
    pub fn feet(&self) -> Option<(i32, i32)> {
        let walk = self.walk.as_ref()?;
        let axis = |a, b| a * TILE + ((b - a) as f32 * TILE as f32 * walk.progress).round() as i32;
        Some((
            axis(walk.from.0, walk.to.0) + TILE / 2,
            axis(walk.from.1, walk.to.1) + TILE - 2,
        ))
    }
}

pub(super) struct CourtyardDeath {
    pub kind: Option<EnemyKind>,
    pub x: f32,
    pub feet_y: f32,
}

pub(super) struct Villagers {
    pub people: Vec<Villager>,
    sites: Vec<Tile>,
    pub intruders: Vec<Intruder>,
    damage_remainder: i32,
    rng: Rng,
}

impl Villagers {
    pub fn new(world: &World, lives: i32, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut sites: Vec<_> = world.courtyard.iter().copied().collect();
        sites.sort_unstable();
        rng.shuffle(&mut sites);
        let mut villagers = Self {
            people: Vec::new(),
            sites,
            intruders: Vec::new(),
            damage_remainder: 0,
            rng,
        };
        let mut appearances = Vec::new();
        if !villagers.sites.is_empty() {
            for id in 0..(lives.max(0) / 5) as usize {
                if appearances.is_empty() {
                    appearances.extend(0..VILLAGERS.len());
                    villagers.rng.shuffle(&mut appearances);
                }
                villagers.people.push(Villager {
                    id,
                    attackers: 0,
                    recoil: 0.0,
                    dead: false,
                    sprite: VILLAGERS[appearances.pop().unwrap()].0,
                    flip: false,
                    walk: None,
                    pause: villagers.rng.next_f32() * 1.6,
                    speed: 0.45 + villagers.rng.next_f32() * 0.3,
                });
            }
        }
        villagers.refresh_sites(world);
        villagers
    }

    pub fn breach(&mut self, world: &World, enemy: &super::Enemy, damage: i32, broke_gate: bool) {
        let total = self.damage_remainder + damage;
        self.damage_remainder = total % 5;
        let kills = (total / 5) as usize;
        let direction = world
            .routes
            .get(enemy.route)
            .and_then(|r| r.segs.last())
            .map_or((0, 1), |seg| {
                let (dx, dy) = (seg.x1 - seg.x0, seg.y1 - seg.y0);
                if dx.abs() > dy.abs() {
                    (dx.signum() as i32, 0)
                } else {
                    (0, dy.signum() as i32)
                }
            });
        self.intruders.push(Intruder::new(
            enemy,
            direction,
            kills,
            damage > 0 && self.damage_remainder != 0,
            broke_gate,
        ));
    }

    pub fn refresh_sites(&mut self, world: &World) {
        for intruder in &mut self.intruders {
            intruder.reroute(&mut self.people);
        }
        for index in 0..self.people.len() {
            if self.people[index].walk.as_ref().is_some_and(|w| {
                !world.towers.contains_key(&w.from) && !world.towers.contains_key(&w.to)
            }) {
                continue;
            }
            let mut free = self
                .sites
                .iter()
                .copied()
                .filter(|p| !world.towers.contains_key(p));
            let site = free
                .clone()
                .find(|p| {
                    !self
                        .people
                        .iter()
                        .any(|v| v.walk.as_ref().is_some_and(|w| w.from == *p || w.to == *p))
                })
                .or_else(|| free.next());
            self.people[index].walk = site.map(|tile| Walk {
                from: tile,
                to: tile,
                progress: 0.0,
            });
        }
    }

    pub fn advance(&mut self, world: &World, dt: f32) -> Vec<CourtyardDeath> {
        let mut deaths = Vec::new();
        for intruder in &mut self.intruders {
            intruder.advance(world, &mut self.people, dt);
        }
        self.intruders.retain(|e| {
            if e.finished() {
                deaths.push(CourtyardDeath {
                    kind: Some(e.kind),
                    x: e.x,
                    feet_y: e.y,
                });
            }
            !e.finished()
        });
        for person in &mut self.people {
            if person.dead {
                if let Some((x, y)) = person.feet() {
                    deaths.push(CourtyardDeath {
                        kind: None,
                        x: x as f32,
                        feet_y: y as f32,
                    });
                }
                continue;
            }
            if person.attackers > 0 {
                continue;
            }
            let Some(walk) = &mut person.walk else {
                continue;
            };
            if person.pause > 0.0 {
                person.pause -= dt;
                continue;
            }
            if walk.from == walk.to {
                let (x, y) = walk.from;
                let mut neighbors = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
                let mut count = 0;
                for i in 0..neighbors.len() {
                    if world.courtyard.contains(&neighbors[i])
                        && !world.towers.contains_key(&neighbors[i])
                    {
                        neighbors.swap(count, i);
                        count += 1;
                    }
                }
                if count == 0 {
                    person.pause = 1.0;
                    continue;
                }
                walk.to = neighbors[self.rng.next_range(0, count as i32) as usize];
                if walk.to.0 != x {
                    person.flip = walk.to.0 < x;
                }
            }
            walk.progress += dt * person.speed;
            if walk.progress >= 1.0 {
                walk.from = walk.to;
                walk.progress = 0.0;
                person.pause = 0.35 + self.rng.next_f32() * 1.4;
            }
        }
        self.people.retain(|v| !v.dead);
        deaths
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::TowerKind;
    use crate::game::{load_level_data, Game, Tower};
    use std::collections::HashSet;

    #[test]
    fn wandering_stays_on_cardinal_courtyard_steps_and_handles_blocked_tiles() {
        let (mut world, _) = load_level_data(0);
        world.courtyard = [(2, 2), (2, 3), (3, 3)].into();
        let mut villagers = Villagers::new(&world, 5, 0);
        let mut visited = HashSet::new();
        for _ in 0..1200 {
            villagers.advance(&world, 0.1);
            let w = villagers.people[0].walk.as_ref().unwrap();
            assert!(world.courtyard.contains(&w.from) && world.courtyard.contains(&w.to));
            assert!(w.from.0.abs_diff(w.to.0) + w.from.1.abs_diff(w.to.1) <= 1);
            visited.insert(w.from);
        }
        assert_eq!(visited, world.courtyard);
        while villagers.people[0].walk.as_ref().unwrap().progress == 0.0 {
            villagers.advance(&world, 0.1);
        }
        let dest = villagers.people[0].walk.as_ref().unwrap().to;
        world
            .towers
            .insert(dest, Tower::new(TowerKind::Archer, dest));
        villagers.refresh_sites(&world);
        assert_ne!(villagers.people[0].walk.as_ref().unwrap().to, dest);
        for &tile in &world.courtyard {
            world
                .towers
                .insert(tile, Tower::new(TowerKind::Archer, tile));
        }
        villagers.refresh_sites(&world);
        assert_eq!(villagers.people[0].feet(), None);
        world.towers.remove(&dest);
        villagers.refresh_sites(&world);
        for _ in 0..100 {
            villagers.advance(&world, 0.1);
            assert_eq!(villagers.people[0].walk.as_ref().unwrap().to, dest);
        }
        world.courtyard.clear();
        assert!(Villagers::new(&world, 20, 0).people.is_empty());
    }

    #[test]
    fn restart_repopulates_the_courtyard() {
        let mut game = Game::new(80, 30);
        game.lives = 4;
        game.spawn(Some(EnemyKind::Rat));
        game.villagers
            .breach(&game.world, &game.enemies[0], 1, false);
        game.restart_level();
        assert!(game.villagers.intruders.is_empty());
        assert_eq!(game.villagers.people.len(), (game.max_lives / 5) as usize);
    }
}

#[cfg(test)]
mod breach_tests {
    use super::*;
    use crate::data::TowerKind;
    use crate::game::{load_level_data, Game, LevelState, Tower};

    // Courtyard combat tests begin just after the arriving enemy clears the arch.
    fn enter(villagers: &mut Villagers, world: &World, kind: EnemyKind, damage: i32) {
        let mut enemy = crate::game::Enemy::new(kind, 1.0, 0);
        enemy.x = (world.castle.0 * TILE + TILE / 2) as f32;
        enemy.y = (world.castle.1 * TILE + TILE / 2) as f32;
        villagers.breach(world, &enemy, damage, false);
        let intruder = villagers.intruders.last_mut().unwrap();
        for _ in 0..500 {
            if !intruder.crossing() {
                return;
            }
            intruder.advance(world, &mut villagers.people, 0.025);
        }
        panic!("enemy failed to clear arch");
    }

    fn finish(villagers: &mut Villagers, world: &World) {
        for _ in 0..1200 {
            villagers.advance(world, 0.025);
            if villagers.intruders.is_empty() && villagers.people.iter().all(|v| !v.dead) {
                return;
            }
        }
        panic!("courtyard encounter failed to finish");
    }

    fn cross(game: &mut Game, kind: EnemyKind) {
        game.spawn(Some(kind));
        game.enemies.last_mut().unwrap().s = game.world.total;
        game.update(0.01);
    }

    #[test]
    fn horizontal_and_vertical_crossings_keep_the_road_pose_and_taken_damage() {
        for (level, kind) in [(0, EnemyKind::Rat), (1, EnemyKind::Drake)] {
            let mut game = Game::new(110, 45);
            game.start_level(level);
            game.spawn(Some(kind));
            let e = game.enemies.last_mut().unwrap();
            e.path_lateral = 3.0;
            e.s = game.world.route_total(e.route);
            e.anim = 3.25;
            e.emerge = 1.0;
            let (x, y, dx) = game.world.pos_at_offset_route(e.route, e.s, e.path_lateral);
            e.flip = true;
            let hp = game.lives;
            game.update(0.0);
            assert!(game.enemies.is_empty());
            assert_eq!(game.lives, hp - kind.data().gate_damage);
            let e = &game.villagers.intruders[0];
            assert_eq!(e.x, x);
            assert_eq!(e.y, y + if kind.data().fly > 0.0 { 4.0 } else { 1.0 });
            assert_eq!(e.flip, dx <= 0);
            assert_eq!(e.animation, 3.25);
            if kind.data().fly > 0.0 {
                assert!(e.lift > 0.0);
            }
            for _ in 0..150 {
                let e = &game.villagers.intruders[0];
                if !e.crossing() {
                    break;
                }
                let (x, y) = (e.x, e.y);
                game.update(0.025);
                let e = &game.villagers.intruders[0];
                assert!((e.x - x).hypot(e.y - y) <= kind.data().spd * 0.025 + 0.001);
            }
            let e = &game.villagers.intruders[0];
            let (gx, gy) = game.world.castle;
            let landing = if level == 0 {
                (gx, gy + 1)
            } else {
                (gx + 1, gy)
            };
            assert!(!e.crossing());
            assert_eq!(
                (e.x, e.y),
                (
                    (landing.0 * TILE + 8) as f32,
                    (landing.1 * TILE + 14) as f32
                )
            );
            assert_eq!(game.lives, hp - kind.data().gate_damage);
        }
    }

    #[test]
    fn gate_breaking_crossing_obeys_result_speed_and_pause() {
        let mut game = Game::new(100, 40);
        game.lives = 1;
        cross(&mut game, EnemyKind::Rat);
        assert_eq!(game.level_state, LevelState::Defeat);
        let pos = |game: &Game| {
            let e = &game.villagers.intruders[0];
            (e.x, e.y)
        };
        let (x, y) = pos(&game);
        game.paused = true;
        game.update(0.1);
        assert_eq!(pos(&game), (x, y));
        game.paused = false;
        game.update(0.1);
        let (nx, ny) = pos(&game);
        assert!(((nx - x).hypot(ny - y) - EnemyKind::Rat.data().spd * 0.01).abs() < 0.001);
        assert_eq!(game.lives, 0);
    }

    #[test]
    fn crossing_skirts_a_blocked_landing_and_stops_at_an_empty_courtyard() {
        let (mut world, _) = load_level_data(0);
        let (gx, gy) = world.castle;
        let first = (gx, gy + 1);
        world.courtyard = [first, (gx + 1, gy + 1)].into();
        world
            .towers
            .insert(first, Tower::new(TowerKind::Archer, first));
        let mut villagers = Villagers::new(&world, 5, 0);
        enter(&mut villagers, &world, EnemyKind::Rat, 1);
        let e = &villagers.intruders[0];
        assert_eq!(
            (e.x, e.y),
            (((gx + 1) * TILE + 8) as f32, ((gy + 1) * TILE + 14) as f32)
        );
        world.courtyard.clear();
        let mut villagers = Villagers::new(&world, 5, 0);
        enter(&mut villagers, &world, EnemyKind::Rat, 1);
        let e = &villagers.intruders[0];
        assert_eq!(
            (e.x, e.y),
            ((gx * TILE + 8) as f32, (gy * TILE + 14 + 8) as f32)
        );
    }

    #[test]
    fn rat_then_boar_damage_is_immediate_and_casualties_play_at_contact() {
        let mut game = Game::new(100, 40);
        game.auto = false;
        let gold = game.gold;
        cross(&mut game, EnemyKind::Rat);
        assert_eq!(game.lives, 19);
        assert!(game.enemies.is_empty());
        let animation = game.villagers.intruders[0].animation;
        game.paused = true;
        for _ in 0..50 {
            game.update(0.1);
        }
        assert_eq!(game.villagers.intruders[0].animation, animation);
        game.paused = false;
        finish(&mut game.villagers, &game.world);
        assert_eq!(game.villagers.people.len(), 4);
        cross(&mut game, EnemyKind::ErymanthianBoar);
        assert_eq!(game.lives, 13);
        assert_eq!(game.villagers.people.len(), 4);
        let mut targets = Vec::new();
        for _ in 0..1000 {
            game.update(0.025);
            if let Some(v) = game.villagers.people.iter().find(|v| v.recoil != 0.0) {
                if targets.last() != Some(&v.id) {
                    targets.push(v.id);
                }
            }
            if game.villagers.intruders.is_empty() {
                break;
            }
        }
        assert!(game.organs.iter().any(|o| o.enemy_kind.is_none()));
        assert!(game
            .organs
            .iter()
            .any(|o| o.enemy_kind == Some(EnemyKind::ErymanthianBoar)));
        assert_eq!(targets.len(), 2);
        assert_eq!(game.villagers.people.len(), 3);
        assert!(!game.villagers.people.iter().any(|v| v.id == targets[0]));
        assert_eq!((game.kills, game.gold), (0, gold));
        assert!(game.villagers.intruders.is_empty());
    }

    #[test]
    fn rats_join_an_attack_when_the_only_reachable_villager_is_busy() {
        let (mut world, _) = load_level_data(1);
        world.castle = (-1, 0);
        world.courtyard = [(0, 0), (1, 0), (2, 0), (4, 0)].into();
        let mut villagers = Villagers::new(&world, 10, 0);
        for (person, tile) in villagers.people.iter_mut().zip([(2, 0), (4, 0)]) {
            person.walk = Some(Walk {
                from: tile,
                to: tile,
                progress: 0.0,
            });
        }
        villagers.damage_remainder = 4;
        for _ in 0..3 {
            enter(&mut villagers, &world, EnemyKind::Rat, 1);
        }
        villagers.advance(&world, 0.025);
        assert_eq!(villagers.people[0].attackers, 3);
        assert_eq!(villagers.people[1].attackers, 0);
        let mut struck_together = false;
        for _ in 0..100 {
            villagers.advance(&world, 0.025);
            if villagers.intruders.len() == 3
                && villagers.intruders.iter().all(|e| e.lunge() != 0.0)
            {
                struck_together = true;
                assert_ne!(villagers.intruders[1].x, villagers.intruders[2].x);
                break;
            }
        }
        assert!(struck_together);
        finish(&mut villagers, &world);
        assert_eq!(villagers.people.len(), 1);
        assert_eq!(villagers.people[0].id, 1);
        assert_eq!(villagers.people[0].attackers, 0);
    }

    #[test]
    fn simultaneous_breaches_share_thresholds_and_release_their_targets() {
        let (world, _) = load_level_data(0);
        let mut villagers = Villagers::new(&world, 20, 44);
        for _ in 0..5 {
            enter(&mut villagers, &world, EnemyKind::Rat, 1);
        }
        finish(&mut villagers, &world);
        assert_eq!(villagers.people.len(), 3);
        assert_eq!(villagers.damage_remainder, 0);
        enter(&mut villagers, &world, EnemyKind::ErymanthianBoar, 12);
        finish(&mut villagers, &world);
        assert_eq!(villagers.people.len(), 1);
        assert!(villagers.people.iter().all(|v| v.attackers == 0));
    }

    #[test]
    fn blocked_pursuits_and_empty_courtyards_settle() {
        let (mut world, _) = load_level_data(1);
        world.courtyard = [(0, 0), (1, 0), (2, 0)].into();
        world.castle = (-1, 0);
        let mut villagers = Villagers::new(&world, 5, 2);
        let v = &mut villagers.people[0];
        v.walk = Some(Walk {
            from: (2, 0),
            to: (2, 0),
            progress: 0.0,
        });
        enter(&mut villagers, &world, EnemyKind::ErymanthianBoar, 5);
        villagers.advance(&world, 0.1);
        assert!(villagers.people[0].attackers > 0);
        world
            .towers
            .insert((1, 0), Tower::new(TowerKind::Archer, (1, 0)));
        villagers.refresh_sites(&world);
        finish(&mut villagers, &world);
        assert!(villagers.people.is_empty());
        world.courtyard.clear();
        let mut empty = Villagers::new(&world, 20, 0);
        enter(&mut empty, &world, EnemyKind::Rat, 1);
        finish(&mut empty, &world);
        assert!(empty.intruders.is_empty());
    }

    #[test]
    fn final_wave_completes_while_the_rat_is_still_inside() {
        let mut game = Game::new(100, 40);
        game.wave = game.waves.waves.len() as i32;
        game.wave_spawned_all = true;
        cross(&mut game, EnemyKind::Rat);
        game.update(0.01);
        assert_eq!(game.level_state, LevelState::Victory);
        assert_eq!(game.villagers.intruders.len(), 1);
    }

    #[test]
    fn exact_threshold_attacker_dies_with_its_closest_reachable_target() {
        let (mut world, _) = load_level_data(1);
        world.castle = (-1, 0);
        world.courtyard = [(0, 0), (1, 0), (2, 0), (0, 2)].into();
        let mut villagers = Villagers::new(&world, 15, 0);
        for (v, tile) in villagers.people.iter_mut().zip([(2, 0), (0, 2), (1, 0)]) {
            v.walk = Some(Walk {
                from: tile,
                to: tile,
                progress: 0.0,
            });
            v.pause = 30.0;
        }
        villagers.damage_remainder = 4;
        enter(&mut villagers, &world, EnemyKind::Rat, 1);
        villagers.advance(&world, 0.01);
        assert!(villagers.people[2].attackers > 0);
        for _ in 0..300 {
            let deaths = villagers.advance(&world, 0.025);
            if !deaths.is_empty() {
                assert_eq!(deaths.len(), 2);
                assert!(deaths.iter().any(|d| d.kind == Some(EnemyKind::Rat)));
                assert!(deaths.iter().any(|d| d.kind.is_none()));
                assert!(villagers.intruders.is_empty());
                finish(&mut villagers, &world);
                assert_eq!(villagers.people.len(), 2);
                return;
            }
        }
        panic!("rat never struck the nearest villager");
    }

    #[test]
    fn only_the_gate_breaking_enemy_survives_the_final_villager() {
        let mut game = Game::new(100, 40);
        game.lives = 5;
        game.villagers = Villagers::new(&game.world, game.lives, 0);
        // Four rats and a boar breach together. The boar takes the final HP.
        for kind in [
            EnemyKind::Rat,
            EnemyKind::Rat,
            EnemyKind::Rat,
            EnemyKind::Rat,
            EnemyKind::ErymanthianBoar,
        ] {
            game.spawn(Some(kind));
            game.enemies.last_mut().unwrap().s = game.world.total;
        }
        game.update(0.01);
        assert_eq!(game.level_state, LevelState::Defeat);
        assert_eq!(game.villagers.intruders.len(), 5);
        let mut villager_died = false;
        for _ in 0..2500 {
            game.update(0.1);
            villager_died |= game.organs.iter().any(|o| o.enemy_kind.is_none());
            assert!(!game
                .organs
                .iter()
                .any(|o| o.enemy_kind == Some(EnemyKind::ErymanthianBoar)));
        }
        assert!(villager_died && game.villagers.people.is_empty());
        assert_eq!(game.villagers.intruders.len(), 1);
        assert_eq!(game.villagers.intruders[0].kind, EnemyKind::ErymanthianBoar);
        game.restart_level();
        assert!(game.villagers.intruders.is_empty());
    }
}
