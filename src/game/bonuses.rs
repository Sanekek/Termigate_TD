//! Aggregated campaign (peasant) bonuses used by the current run.
//!
//! The hub stores purchases as bitmasks. This module is the single place that
//! turns those purchases into concrete tower and kingdom stats, so a node can
//! never be "owned" without affecting the game.

use crate::campaign::{
    upgrade_tree_kind, CampaignBuilding, CampaignState, UpgradeEffect, UpgradeTreeKind,
};
use crate::data::TowerKind;

#[derive(Clone, Copy, Debug, Default)]
pub struct ExecuteThresholds {
    pub normal: f32,
    pub boss: f32,
}

/// Campaign bonuses for one tower type. Tower snapshots this when built.
#[derive(Clone, Copy, Debug, Default)]
pub struct TowerBonuses {
    pub damage_pct: f32,
    pub range_pct: f32,
    pub fire_rate_pct: f32,
    pub armor_pen: f32,
    pub upgrade_discount_pct: i32,

    pub execute: ExecuteThresholds,
    pub pierce: u8,
    pub pierce_damage_pct: f32,
    pub bleed_dps: f32,
    pub bleed_secs: f32,

    pub splash_pct: f32,
    pub splash_air_pct: f32,
    pub inner_splash_damage_pct: f32,

    pub defender_hp_flat: f32,
    pub defender_hp_pct: f32,
    pub defender_armor: f32,
    pub defender_attack_speed_pct: f32,
    pub defender_damage_pct: f32,
    pub field_medic_pct: f32,
    pub garrison_bonus: u8,
    pub aura_armor: f32,
    pub aura_heal: f32,
    /// Bonus holy damage as a fraction of the target's armor.
    pub armor_damage_pct: f32,
    pub slow_pct: f32,
    pub slow_boss_pct: f32,
    pub slow_secs: f32,
}

/// Run-wide bonuses from the Chapel tree, the kingdom trees, and any future
/// global campaign effects.
#[derive(Clone, Copy, Debug, Default)]
pub struct KingdomBonuses {
    pub max_lives_bonus: i32,
    pub defender_first_strike_pct: f32,
    /// Extra damage and range for towers on courtyard tiles.
    pub courtyard_tower_pct: f32,
    pub kill_gold_pct: f32,
    pub starting_gold: i32,
    pub wave_skip_gold_pct: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CampaignBonuses {
    pub towers: [TowerBonuses; 4],
    pub kingdom: KingdomBonuses,
}

impl CampaignBonuses {
    pub fn from_state(state: &CampaignState) -> Self {
        let mut bonuses = Self::default();

        for building in CampaignBuilding::ALL {
            let kind = building.tower_kind();
            let tree = upgrade_tree_kind(building, UpgradeTreeKind::Tower);
            let tower = &mut bonuses.towers[kind.index()];
            for (index, node) in tree.nodes.iter().enumerate() {
                if state.node_purchased_in(building, UpgradeTreeKind::Tower, index) {
                    apply_tower_effect(tower, node.mechanics);
                    apply_kingdom_effect(&mut bonuses.kingdom, node.mechanics);
                }
            }
        }

        // Every building owns a distinct kingdom tree. Its global tower effects
        // apply to all tower types and its run-wide effects accumulate once.
        for building in CampaignBuilding::ALL {
            let tree = upgrade_tree_kind(building, UpgradeTreeKind::Kingdom);
            for (index, node) in tree.nodes.iter().enumerate() {
                if state.node_purchased_in(building, UpgradeTreeKind::Kingdom, index) {
                    for tower in &mut bonuses.towers {
                        apply_global_tower_effect(tower, node.mechanics);
                    }
                    apply_kingdom_effect(&mut bonuses.kingdom, node.mechanics);
                }
            }
        }

        bonuses
    }

    pub fn for_tower(&self, kind: TowerKind) -> TowerBonuses {
        self.towers[kind.index()]
    }
}

fn apply_tower_effect(tower: &mut TowerBonuses, effect: UpgradeEffect) {
    match effect {
        UpgradeEffect::ArcherDamagePct(v) => tower.damage_pct += v as f32 / 100.0,
        UpgradeEffect::ArcherArmorPenPct(v) => tower.armor_pen += v as f32 / 100.0,
        UpgradeEffect::ArcherRangePct(v) => tower.range_pct += v as f32 / 100.0,
        UpgradeEffect::ArcherBleed { dps, secs } => {
            tower.bleed_dps = tower.bleed_dps.max(dps);
            tower.bleed_secs = tower.bleed_secs.max(secs);
        }
        UpgradeEffect::ArcherFireRatePct(v) => tower.fire_rate_pct += v as f32 / 100.0,
        UpgradeEffect::ArcherExecute {
            hp_pct,
            boss_hp_pct,
        } => {
            tower.execute.normal = tower.execute.normal.max(hp_pct as f32 / 100.0);
            tower.execute.boss = tower.execute.boss.max(boss_hp_pct as f32 / 100.0);
        }
        UpgradeEffect::ArcherPierce { count, damage_pct } => {
            tower.pierce = tower.pierce.saturating_add(count);
            tower.pierce_damage_pct = tower.pierce_damage_pct.max(damage_pct as f32 / 100.0);
        }
        UpgradeEffect::CatapultDamagePct(v) => tower.damage_pct += v as f32 / 100.0,
        UpgradeEffect::CatapultSplashPct(v) => tower.splash_pct += v as f32 / 100.0,
        UpgradeEffect::CatapultRangePct(v) => tower.range_pct += v as f32 / 100.0,
        UpgradeEffect::CatapultInnerSplashDamagePct(v) => {
            tower.inner_splash_damage_pct += v as f32 / 100.0;
        }
        UpgradeEffect::CatapultFireRatePct(v) => tower.fire_rate_pct += v as f32 / 100.0,
        UpgradeEffect::CatapultSplashAirPct(v) => {
            tower.splash_air_pct = tower.splash_air_pct.max(v as f32 / 100.0)
        }
        UpgradeEffect::BarracksHpFlat(v) => tower.defender_hp_flat += v as f32,
        UpgradeEffect::BarracksHpPct(v) => tower.defender_hp_pct += v as f32 / 100.0,
        UpgradeEffect::BarracksArmorPct(v) => tower.defender_armor += v as f32 / 100.0,
        UpgradeEffect::BarracksAttackSpeedPct(v) => {
            tower.defender_attack_speed_pct += v as f32 / 100.0
        }
        UpgradeEffect::BarracksDamagePct(v) => tower.defender_damage_pct += v as f32 / 100.0,
        UpgradeEffect::BarracksFieldMedicPct(v) => {
            tower.field_medic_pct = tower.field_medic_pct.max(v as f32 / 100.0)
        }
        UpgradeEffect::BarracksGarrisonBonus(v) => {
            tower.garrison_bonus = tower.garrison_bonus.saturating_add(v)
        }
        UpgradeEffect::ChapelRangePct(v) => tower.range_pct += v as f32 / 100.0,
        UpgradeEffect::ChapelFireRatePct(v) => tower.fire_rate_pct += v as f32 / 100.0,
        UpgradeEffect::ChapelAuraArmorPct(v) => tower.aura_armor += v as f32 / 100.0,
        UpgradeEffect::ChapelAuraHeal(v) => tower.aura_heal += v,
        UpgradeEffect::ChapelDamagePct(v) => tower.damage_pct += v as f32 / 100.0,
        UpgradeEffect::ChapelArmorDamagePct(v) => tower.armor_damage_pct += v as f32 / 100.0,
        UpgradeEffect::ChapelSlow {
            pct,
            boss_pct,
            secs,
        } => {
            tower.slow_pct = tower.slow_pct.max(pct as f32 / 100.0);
            tower.slow_boss_pct = tower.slow_boss_pct.max(boss_pct as f32 / 100.0);
            tower.slow_secs = tower.slow_secs.max(secs);
        }
        _ => {}
    }
}

fn apply_global_tower_effect(tower: &mut TowerBonuses, effect: UpgradeEffect) {
    match effect {
        UpgradeEffect::AllTowerDamagePct(v) => tower.damage_pct += v as f32 / 100.0,
        UpgradeEffect::AllTowerFireRatePct(v) => tower.fire_rate_pct += v as f32 / 100.0,
        UpgradeEffect::AllTowerRangePct(v) => tower.range_pct += v as f32 / 100.0,
        UpgradeEffect::AllTowerArmorPenPct(v) => tower.armor_pen += v as f32 / 100.0,
        UpgradeEffect::TowerUpgradeDiscountPct(v) => tower.upgrade_discount_pct += v,
        _ => {}
    }
}

fn apply_kingdom_effect(kingdom: &mut KingdomBonuses, effect: UpgradeEffect) {
    match effect {
        UpgradeEffect::ChapelMaxLives(v) => kingdom.max_lives_bonus += v,
        UpgradeEffect::DefenderFirstStrikePct(v) => {
            kingdom.defender_first_strike_pct += v as f32 / 100.0
        }
        UpgradeEffect::CourtyardTowerBonusPct(v) => kingdom.courtyard_tower_pct += v as f32 / 100.0,
        UpgradeEffect::KillGoldPct(v) => kingdom.kill_gold_pct += v as f32 / 100.0,
        UpgradeEffect::StartingGoldFlat(v) => kingdom.starting_gold += v,
        UpgradeEffect::WaveSkipGoldPct(v) => kingdom.wave_skip_gold_pct += v as f32 / 100.0,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::{upgrade_tree, upgrade_tree_kind};

    fn buy_all(state: &mut CampaignState, building: CampaignBuilding, kind: UpgradeTreeKind) {
        let tree = upgrade_tree_kind(building, kind);
        for index in 0..tree.nodes.len() {
            let cost = tree.node(index).unwrap().cost;
            state.currency += cost;
            state
                .purchase_node_in(building, kind, index)
                .expect("nodes are ordered parents-first");
        }
    }

    #[test]
    fn every_tower_node_contributes_a_concrete_bonus() {
        for building in CampaignBuilding::ALL {
            let mut state = CampaignState::default();
            buy_all(&mut state, building, UpgradeTreeKind::Tower);
            let bonuses = CampaignBonuses::from_state(&state);
            let tower = bonuses.for_tower(building.tower_kind());
            let tree = upgrade_tree(building);
            assert!(tree.nodes.len() > 1);
            assert!(
                tower.damage_pct > 0.0
                    || tower.range_pct > 0.0
                    || tower.fire_rate_pct > 0.0
                    || tower.armor_pen > 0.0
                    || tower.execute.normal > 0.0
                    || tower.pierce > 0
                    || tower.bleed_dps > 0.0
                    || tower.splash_pct > 0.0
                    || tower.inner_splash_damage_pct > 0.0
                    || tower.defender_hp_pct > 0.0
                    || tower.defender_hp_flat > 0.0
                    || tower.garrison_bonus > 0
                    || tower.aura_heal > 0.0
                    || tower.armor_damage_pct > 0.0
                    || tower.slow_pct > 0.0
                    || bonuses.kingdom.max_lives_bonus > 0
                    || bonuses.kingdom.wave_skip_gold_pct > 0.0
                    || bonuses.kingdom.defender_first_strike_pct > 0.0
                    || bonuses.kingdom.courtyard_tower_pct > 0.0,
                "{} produced no bonuses",
                building.name()
            );
        }
    }

    #[test]
    fn kingdom_trees_have_distinct_run_wide_effects() {
        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::Workshop,
            UpgradeTreeKind::Kingdom,
        );
        let bonuses = CampaignBonuses::from_state(&state);
        for kind in TowerKind::ALL {
            let tower = bonuses.for_tower(kind);
            assert!((tower.damage_pct - 0.08).abs() < 0.001);
            assert!((tower.fire_rate_pct - 0.04).abs() < 0.001);
            assert!((tower.range_pct - 0.05).abs() < 0.001);
            assert_eq!(tower.upgrade_discount_pct, 10);
        }
        assert_eq!(bonuses.kingdom.starting_gold, 50);
        assert_eq!(bonuses.kingdom.max_lives_bonus, 0);
        assert!((bonuses.kingdom.kill_gold_pct).abs() < 0.001);

        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::Chapel,
            UpgradeTreeKind::Kingdom,
        );
        let bonuses = CampaignBonuses::from_state(&state);
        assert_eq!(bonuses.kingdom.max_lives_bonus, 15);
        assert!((bonuses.kingdom.courtyard_tower_pct - 1.0).abs() < 0.001);
        assert!((bonuses.kingdom.wave_skip_gold_pct - 0.30).abs() < 0.001);
        assert_eq!(bonuses.kingdom.starting_gold, 50);
        for kind in TowerKind::ALL {
            assert!((bonuses.for_tower(kind).damage_pct).abs() < 0.001);
        }

        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::ArcheryRange,
            UpgradeTreeKind::Kingdom,
        );
        let bonuses = CampaignBonuses::from_state(&state);
        for kind in TowerKind::ALL {
            let tower = bonuses.for_tower(kind);
            assert!((tower.damage_pct - 0.03).abs() < 0.001);
            assert!((tower.range_pct - 0.10).abs() < 0.001);
            assert!((tower.armor_pen - 0.10).abs() < 0.001);
        }
        assert!((bonuses.kingdom.kill_gold_pct - 0.20).abs() < 0.001);
        assert_eq!(bonuses.kingdom.starting_gold, 0);
    }

    #[test]
    fn signature_perks_are_aggregated() {
        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::ArcheryRange,
            UpgradeTreeKind::Tower,
        );
        let archer = CampaignBonuses::from_state(&state).for_tower(TowerKind::Archer);
        assert_eq!(archer.pierce, 1);
        assert_eq!(archer.execute.normal, 0.15);
        assert_eq!(archer.execute.boss, 0.05);
        assert!(archer.bleed_dps > 0.0);

        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::TrainingCamp,
            UpgradeTreeKind::Tower,
        );
        let bonuses = CampaignBonuses::from_state(&state);
        let barracks = bonuses.for_tower(TowerKind::Barracks);
        assert_eq!(barracks.garrison_bonus, 1);
        assert!(barracks.field_medic_pct > 0.0);
        assert_eq!(barracks.defender_armor, 0.15);
        assert_eq!(bonuses.kingdom.defender_first_strike_pct, 1.0);

        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::Workshop,
            UpgradeTreeKind::Tower,
        );
        let catapult = CampaignBonuses::from_state(&state).for_tower(TowerKind::Catapult);
        assert!(catapult.splash_air_pct >= 0.49);
        assert_eq!(catapult.inner_splash_damage_pct, 0.25);

        let mut state = CampaignState::default();
        buy_all(&mut state, CampaignBuilding::Chapel, UpgradeTreeKind::Tower);
        let bonuses = CampaignBonuses::from_state(&state);
        let chapel = bonuses.for_tower(TowerKind::Chapel);
        assert!((chapel.armor_damage_pct - 0.50).abs() < 0.001);
        assert_eq!(chapel.aura_armor, 0.20);
        assert!((chapel.slow_pct - 0.20).abs() < 0.001);
        assert!((chapel.slow_boss_pct - 0.05).abs() < 0.001);
        assert!((chapel.slow_secs - 5.0).abs() < 0.001);
        assert_eq!(bonuses.kingdom.defender_first_strike_pct, 0.0);
    }

    #[test]
    fn archer_campaign_armor_pen_stays_below_the_chapel() {
        let mut state = CampaignState::default();
        buy_all(
            &mut state,
            CampaignBuilding::ArcheryRange,
            UpgradeTreeKind::Tower,
        );
        buy_all(
            &mut state,
            CampaignBuilding::ArcheryRange,
            UpgradeTreeKind::Kingdom,
        );
        let archer = CampaignBonuses::from_state(&state).for_tower(TowerKind::Archer);
        assert!((archer.armor_pen - 0.20).abs() < 0.001);
        assert!(archer.armor_pen < TowerKind::Chapel.data().armor_pen);
    }
}
