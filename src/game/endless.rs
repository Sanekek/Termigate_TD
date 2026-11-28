use super::Game;
use crate::data::EnemyKind::{self, *};
use crate::waves::{Wave, WaveGroup, WaveSet};
use crate::world::{Rng, World};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const MAPS: [(&str, &str); 5] = [
    ("Twin Bridges", include_str!("../../levels/endless1.txt")),
    ("Pine Pass", include_str!("../../levels/endless2.txt")),
    ("Delta Watch", include_str!("../../levels/endless3.txt")),
    ("Quarry Roads", include_str!("../../levels/endless4.txt")),
    ("Old Ramparts", include_str!("../../levels/endless5.txt")),
];

pub(super) const INTERMISSION: f32 = 10.0;

pub(super) struct EndlessRun {
    pub map: usize,
    pub cleared: i32,
    pub pending_waves: Vec<i32>,
    pub reward: Option<i32>,
    pub(super) upcoming: Option<Wave>,
    rng: Rng,
    themes: WaveThemes,
}

pub(super) fn reward(cleared: i32) -> i32 {
    let n = i64::from(cleared);
    ((n * (n + 5) + 5) / 10).min(i64::from(i32::MAX)) as i32
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WaveTheme {
    Woodland,
    RatSwarm,
    KikimoraHorde,
    WolfPack,
    BoarCharge,
    BarrowGuard,
    HarpyRaid,
    MountainTrolls,
    FellWyverns,
}

#[derive(Default)]
struct WaveThemes {
    remaining: Vec<WaveTheme>,
    last: Option<WaveTheme>,
}

impl WaveThemes {
    fn next(&mut self, number: i32, rng: &mut Rng) -> WaveTheme {
        use WaveTheme::*;

        const OPENING: [WaveTheme; 8] = [
            Woodland,
            RatSwarm,
            WolfPack,
            BoarCharge,
            HarpyRaid,
            KikimoraHorde,
            WolfPack,
            BarrowGuard,
        ];
        if let Some(&theme) = OPENING.get((number - 1) as usize) {
            self.last = Some(theme);
            return theme;
        }

        if self.remaining.is_empty() {
            self.remaining.extend([
                KikimoraHorde,
                WolfPack,
                BoarCharge,
                BarrowGuard,
                HarpyRaid,
                MountainTrolls,
                FellWyverns,
            ]);
            rng.shuffle(&mut self.remaining);
            let next = self.remaining.len() - 1;
            if Some(self.remaining[next]) == self.last {
                self.remaining.swap(0, next);
            }
        }
        let theme = self.remaining.pop().expect("wave theme deck refilled");
        self.last = Some(theme);
        theme
    }
}

impl EndlessRun {
    pub(super) fn generate(&mut self, number: i32, spawns: usize) -> Wave {
        let theme = self.themes.next(number, &mut self.rng);
        generate(number, spawns, theme, &mut self.rng)
    }
}

fn generate(number: i32, spawns: usize, theme: WaveTheme, rng: &mut Rng) -> Wave {
    let steps = (number - 1) as f32;
    let (name, pattern, count, spacing): (&str, &[EnemyKind], usize, f32) = match theme {
        WaveTheme::Woodland => ("Woodland scouts", &[Rat, Kikimora, Boar], 3, 0.5),
        WaveTheme::RatSwarm => ("Rat swarm", &[Rat], 6, 0.25),
        WaveTheme::KikimoraHorde => ("Kikimora horde", &[Kikimora], 8 + number as usize / 2, 0.22),
        WaveTheme::WolfPack => (
            "Wolf pack",
            &[Wolf, Wolf, Werewolf],
            (3 + number as usize / 8).min(5) + rng.next_range(0, 3) as usize,
            0.32,
        ),
        WaveTheme::BoarCharge => ("Boar charge", &[Boar, Boar, ErymanthianBoar], 4, 0.55),
        WaveTheme::BarrowGuard => ("Barrow guard", &[Draugr, Draugr, Banshee], 4, 0.65),
        WaveTheme::HarpyRaid => (
            "Harpy raid",
            &[Harpy, Harpy, Banshee],
            3 + rng.next_range(0, 2) as usize,
            0.5,
        ),
        WaveTheme::MountainTrolls => ("Mountain trolls", &[Troll], 1, 0.0),
        WaveTheme::FellWyverns => ("Fell wyverns", &[Drake], 1, 0.0),
    };
    let roster: Vec<_> = (0..count.min(30 / spawns))
        .map(|slot| {
            let delay = if slot == 0 {
                0.0
            } else {
                (slot as f32 + rng.next_f32() * 0.6) * spacing
            };
            (pattern[slot % pattern.len()], delay)
        })
        .collect();
    let base: f32 = roster
        .iter()
        .map(|(kind, _)| {
            let data = kind.data();
            data.hp / (1.0 - data.armor)
        })
        .sum();
    // Keep wave 30 near its previous health budget while applying more
    // pressure early. Increase the growth rate through wave 23, then
    // compound at that rate. Cap the exponent to keep HP finite.
    let ramp = steps.min(22.0);
    let growth = 0.08 * steps + 0.0035 * ramp * (2.0 * steps - ramp);
    let target = 190.0 * growth.min(70.0).exp();
    let hp_mul = target / (base * spawns as f32);
    let groups = (1..=spawns)
        .flat_map(|spawn| {
            roster.iter().map(move |&(kind, delay)| WaveGroup {
                kind,
                count: 1,
                interval: 0.0,
                delay,
                spawn: spawn as u8,
                path: 1,
                hp_mul,
            })
        })
        .collect();
    Wave {
        name: name.into(),
        groups,
    }
}

impl Game {
    pub fn begin_endless(&mut self) {
        self.finish_endless();
        let previous_result = self.endless_result_text();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |time| time.as_nanos() as u64);
        let rng = Rng::new(seed);
        let map = self.endless_map;
        let (name, source) = MAPS[map];
        let world = World::from_source(source, name).expect("valid Endless map");
        self.endless = Some(EndlessRun {
            map,
            cleared: 0,
            pending_waves: Vec::new(),
            reward: None,
            rng,
            upcoming: None,
            themes: WaveThemes::default(),
        });
        self.reset_battle(
            world,
            WaveSet {
                intermission: INTERMISSION,
                ..WaveSet::default()
            },
        );
        self.paused = false;
        self.enter_prepared_battle();
        if let Some(summary) = previous_result {
            self.say(&summary);
        }
    }

    pub fn finish_endless(&mut self) {
        let Some(run) = self.endless.as_mut() else {
            return;
        };
        if run.reward.is_some() {
            return;
        }
        let payout = reward(run.cleared).min(i32::MAX - self.campaign.currency.max(0));
        run.reward = Some(payout);
        self.endless_result = Some((run.cleared, payout));
        self.campaign.record_best_endless(run.map, run.cleared);
        self.campaign.currency += payout;
        self.save_progress();
    }

    pub(super) fn endless_result_text(&self) -> Option<String> {
        self.endless_result.map(|(waves, peasants)| {
            format!("Endless · {waves} waves cleared · +{peasants} peasants")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_have_comparable_routes_and_generated_waves_have_lane_parity() {
        for ((name, source), spawns) in MAPS.into_iter().zip([2, 2, 3, 3, 3]) {
            let world = World::from_source(source, name).unwrap();
            assert_eq!(world.spawn_count(), spawns);
            let lengths: Vec<_> = (1..=spawns)
                .map(|spawn| world.route_total(world.route_index(spawn as u8, 1).unwrap()))
                .collect();
            let shortest = lengths.iter().copied().reduce(f32::min).unwrap();
            let longest = lengths.iter().copied().reduce(f32::max).unwrap();
            assert!(longest / shortest < 1.45, "{name}: {lengths:?}");
            for seed in 0..8 {
                let mut rng = Rng::new(seed);
                let mut themes = WaveThemes::default();
                let mut previous = 0.0;
                let mut previous_growth = 1.0;
                for number in 1..=60 {
                    let theme = themes.next(number, &mut rng);
                    let wave = generate(number, spawns, theme, &mut rng);
                    assert!(wave.groups.len() <= 30);
                    let per_lane = wave.groups.len() / spawns;
                    let mut strength = 0.0;
                    for lane in wave.groups.chunks_exact(per_lane) {
                        for (group, first) in lane.iter().zip(&wave.groups) {
                            assert_eq!(group.kind, first.kind);
                            assert_eq!(group.hp_mul, first.hp_mul);
                            assert_eq!(group.delay, first.delay);
                            assert!(world.route_index(group.spawn, group.path).is_some());
                            let data = group.kind.data();
                            strength += data.hp * group.hp_mul / (1.0 - data.armor);
                        }
                    }
                    assert!(strength > previous);
                    if number == 1 {
                        assert_eq!(per_lane, 3);
                        assert_eq!(wave.groups[0].delay, 0.0);
                        assert!(strength > 180.0);
                    }
                    if number == 30 {
                        assert!((30_000.0..33_000.0).contains(&strength));
                    }
                    if (2..=23).contains(&number) {
                        let growth = strength / previous;
                        assert!(growth > previous_growth);
                        previous_growth = growth;
                    }
                    previous = strength;
                }
            }
        }
    }

    #[test]
    fn mature_waves_cycle_through_distinct_threats() {
        let mut rng = Rng::new(17);
        let mut themes = WaveThemes::default();
        let mut previous = None;
        for cycle_start in (9..=37).step_by(7) {
            let mut seen = Vec::new();
            for number in cycle_start..cycle_start + 7 {
                let theme = themes.next(number, &mut rng);
                assert!(Some(theme) != previous);
                assert!(!seen.contains(&theme));
                previous = Some(theme);
                seen.push(theme);
                let wave = generate(number, 3, theme, &mut rng);
                let kinds: Vec<_> = wave.groups.iter().map(|group| group.kind).collect();
                match theme {
                    WaveTheme::KikimoraHorde => {
                        assert!(kinds.len() >= 24 && kinds.iter().all(|kind| *kind == Kikimora));
                    }
                    WaveTheme::WolfPack => {
                        assert!(kinds.contains(&Wolf) && kinds.contains(&Werewolf));
                    }
                    WaveTheme::MountainTrolls => assert_eq!(kinds, [Troll; 3]),
                    WaveTheme::FellWyverns => assert_eq!(kinds, [Drake; 3]),
                    WaveTheme::HarpyRaid => assert!(kinds.iter().all(|kind| kind.data().fly > 0.0)),
                    WaveTheme::BarrowGuard => {
                        assert!(kinds.contains(&Draugr) && kinds.contains(&Banshee));
                    }
                    WaveTheme::BoarCharge => {
                        assert!(kinds.contains(&Boar) && kinds.contains(&ErymanthianBoar));
                    }
                    _ => panic!("opening theme in the late-wave rotation"),
                }
            }
        }
    }

    #[test]
    fn rewards_use_cleared_wave_total_and_round_at_run_end() {
        for (waves, peasants) in [
            (0, 0),
            (1, 1),
            (2, 1),
            (3, 2),
            (4, 4),
            (5, 5),
            (6, 7),
            (10, 15),
            (i32::MAX, i32::MAX),
        ] {
            assert_eq!(reward(waves), peasants);
        }
    }

    #[test]
    fn war_map_endless_pays_once_and_retry_keeps_the_selected_map() {
        let mut game = Game::new(40, 10);
        game.open_war_table();
        game.handle_war_table_key("backtab");
        game.handle_war_table_key("enter");
        game.handle_war_table_key("end");
        assert!(!game.has_live_run());
        game.handle_war_table_key("enter");
        assert!(game.is_preparing());
        assert_eq!(game.endless.as_ref().unwrap().map, MAPS.len() - 1);
        let currency = game.campaign.currency;

        game.start_next_wave();
        game.update_waves(60.0);
        game.enemies.clear();
        game.update_waves(0.0);
        assert_eq!(game.endless.as_ref().unwrap().cleared, 1);

        game.open_kingdom();
        assert_eq!(game.campaign.currency, currency + 1);
        assert_eq!(game.endless_result, Some((1, 1)));
        assert_eq!(game.campaign.cleared, 0);
        game.finish_endless();
        assert_eq!(game.campaign.currency, currency + 1);

        game.begin_endless();
        game.result_action(crate::game::ResultAction::Replay);
        assert!(game.is_preparing());
        assert_eq!(game.endless.as_ref().unwrap().map, MAPS.len() - 1);
        assert_eq!(game.endless.as_ref().unwrap().cleared, 0);
        assert_eq!(game.campaign.currency, currency + 1);
    }
    #[test]
    fn endless_launches_each_selected_battlefield() {
        let mut game = Game::new(40, 10);
        for (index, (name, source)) in MAPS.iter().enumerate() {
            game.open_war_table();
            game.handle_war_table_key("right");
            game.war_table_set_selected(index);
            game.handle_war_table_key("enter");
            assert_eq!(game.level_title(), format!("Endless · {name}"));
            let expected = World::from_source(source, name).unwrap();
            assert_eq!(game.world.pathset, expected.pathset);
        }
    }

    #[test]
    fn endless_launches_the_previewed_groups() {
        let mut game = Game::new(80, 24);
        game.begin_endless();
        let run = game.endless.as_mut().unwrap();
        run.rng = Rng::new(42);
        for number in 1..=2 {
            let (shown, wave) = game.upcoming_wave().unwrap();
            assert_eq!(shown, number);
            let preview = wave.clone();
            if number == 1 {
                game.start_next_wave();
            } else {
                game.update_waves(INTERMISSION);
            }
            assert_eq!(game.waves.waves[0], preview);
            assert!(game.upcoming_wave().is_none());
            for group in &preview.groups {
                let expected: u32 = preview
                    .groups
                    .iter()
                    .filter(|g| g.kind == group.kind && g.spawn == group.spawn)
                    .map(|g| g.count)
                    .sum();
                let actual = game
                    .wave_queue
                    .iter()
                    .filter(|s| {
                        s.kind == group.kind
                            && game.world.routes[s.route].spawn
                                == game
                                    .world
                                    .spawn_points
                                    .iter()
                                    .find(|(id, _)| *id == group.spawn)
                                    .unwrap()
                                    .1
                    })
                    .count();
                assert_eq!(actual, expected as usize);
            }
            game.update_waves(60.0);
        }
    }

    #[test]
    fn endless_waves_overlap_on_a_fixed_timer_and_clear_independently() {
        let mut game = Game::new(80, 24);
        game.begin_endless();
        game.auto = false;
        game.update_waves(60.0);
        assert!(game.is_preparing());
        assert!(game.wave_button_rect().contains(1, 1));

        game.start_next_wave();
        game.update_waves(0.0);
        assert!(game.wave_active);
        assert_eq!(game.wave_timer, 0.0);

        game.update_waves(60.0);
        assert!(!game.enemies.is_empty());
        assert_eq!(game.wave_timer, 10.0);
        assert!(!game.wave_button_rect().contains(1, 1));
        assert!(game.wave_status_text().contains("Next in 10s"));
        let gold = game.gold;

        game.update_waves(9.75);
        game.start_next_wave();
        assert_eq!(game.wave, 1);
        assert_eq!(game.gold, gold);
        let campaign_limit = crate::game::MAX_ENEMIES;
        while game.enemies.len() < campaign_limit {
            game.spawn_enemy_on(Rat, 0, 1.0);
        }
        game.update_waves(0.25);
        assert_eq!(game.wave, 2);
        assert_eq!(game.endless.as_ref().unwrap().cleared, 0);

        game.update_waves(60.0);
        assert!(game.enemies.len() > campaign_limit);
        assert_eq!(game.wave_timer, 10.0);
        game.enemies.retain(|enemy| enemy.wave == 1);
        game.update_waves(0.0);
        assert_eq!(game.endless.as_ref().unwrap().cleared, 1);
        assert_eq!(game.gold, gold);
        game.start_next_wave();
        assert_eq!(game.wave, 2);
        assert_eq!(game.gold, gold);

        game.update_waves(10.0);
        assert_eq!(game.wave, 3);
        game.enemies.clear();
        game.update(0.0);
        game.update(0.0);
        assert_eq!(game.endless.as_ref().unwrap().cleared, 2);
        assert_eq!(game.gold, gold);
    }

    #[test]
    fn auto_wave_balance_smoke_test() {
        use crate::data::{TowerKind, TORDER};
        use crate::game::LevelState;

        let mut game = Game::new(80, 24);
        game.auto = true;
        for (map, upgraded) in (0..MAPS.len()).map(|map| (map, false)).chain([(0, true)]) {
            let (name, source) = MAPS[map];
            if upgraded {
                game.campaign.upgrade_masks = [u32::MAX; 4];
                game.campaign.kingdom_masks = [u32::MAX; 4];
            }
            let world = World::from_source(source, name).unwrap();
            let archer = TowerKind::Archer.data();
            let mut sites = Vec::new();
            for y in 0..world.th {
                for x in 0..world.tw {
                    if world.blocked.contains(&(x, y)) {
                        continue;
                    }
                    let mut score = 0;
                    for spawn in 1..=world.spawn_count() {
                        let route = world.first_route_for(spawn as u8).unwrap();
                        let length = world.route_total(route);
                        for sample in 0..50 {
                            let (px, py, _) = world.pos_at_offset_route(
                                route,
                                length * sample as f32 / 50.0,
                                0.0,
                            );
                            let dx = px - (x as f32 + 0.5) * crate::data::TILE as f32;
                            let dy = (py - (y as f32 + 0.5) * crate::data::TILE as f32) / 0.75;
                            if dx * dx + dy * dy < archer.rng * archer.rng {
                                score += 1;
                            }
                        }
                    }
                    sites.push((score, (x, y)));
                }
            }
            sites.sort_unstable();
            game.endless = Some(EndlessRun {
                map,
                cleared: 0,
                pending_waves: Vec::new(),
                reward: None,
                rng: Rng::new(17),
                upcoming: None,
                themes: WaveThemes::default(),
            });
            game.reset_battle(
                world,
                WaveSet {
                    intermission: INTERMISSION,
                    ..WaveSet::default()
                },
            );
            game.enter_prepared_battle();
            game.sel = TORDER
                .iter()
                .position(|kind| *kind == TowerKind::Archer)
                .unwrap();
            let mut elapsed = 0;
            while elapsed < 30 * 60 * 10 && game.level_state == LevelState::Playing {
                while game.gold >= archer.cost {
                    let Some((_, tile)) = sites.pop() else { break };
                    game.try_build(tile);
                }
                if elapsed == 0 {
                    game.start_next_wave();
                }
                game.update(0.1);
                elapsed += 1;
            }
            eprintln!(
                "{name} (upgraded={upgraded}): {} seconds, wave {}",
                elapsed / 10,
                game.wave
            );
            assert_eq!(game.level_state, LevelState::Defeat, "{name}");
            let run = game.endless.as_ref().unwrap();
            assert!((0..game.wave).contains(&run.cleared));
            assert_eq!(run.reward, Some(reward(run.cleared)));
        }
    }
}
