//! Campaign hub overlay rendered on the same pixel world as battle levels.

mod art;
mod focus;
mod fountain;
mod geometry;
mod hud;
mod kikimora;
mod menu_draw;
mod menu_layout;
mod menu_state;
mod roam;
mod scene;
mod selection;
mod sheep;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod villagers;
mod wild;

pub(super) use fountain::fountain_sort_y;
pub(in crate::game) use kikimora::KikimoraRoamers;
pub(crate) use menu_state::HubUpgradeMenuState;
pub(in crate::game) use roam::Wanderer;
pub(super) use scene::keep_sort_y;
pub(crate) use selection::HubTarget;
pub(super) use selection::{MoteLayer, SelectionFade};
pub(in crate::game) use sheep::SheepFlock;
pub(in crate::game) use villagers::HubVillagers;
pub(in crate::game) use wild::WildRoamers;

use crate::campaign::CampaignBuilding;

fn building_tiles_w(building: CampaignBuilding) -> i32 {
    match building {
        CampaignBuilding::Chapel | CampaignBuilding::ArcheryRange => 5,
        _ => 4,
    }
}

const BUILDING_TILES_H: i32 = 3;
/// The hub gatehouse sprite is centred on the gate.
pub(in crate::game) const GATEHOUSE_W: i32 = 32;
pub(in crate::game) const GATEHOUSE_H: i32 = 28;

const NAMEPLATE_BG: u32 = 0x18141f;
const NAMEPLATE_HOVER_BG: u32 = 0x2b2034;
const NAMEPLATE_SELECTED_BG: u32 = 0x423025;
const HUB_TREE_BG: u32 = 0x130f1c;
const HUB_ROW_OWNED_BG: u32 = 0x352821;
const HUB_ROW_OWNED_SELECTED_BG: u32 = 0x4e3925;
const HUB_ROW_READY_BG: u32 = 0x203329;
const HUB_ROW_READY_SELECTED_BG: u32 = 0x2d4837;
const HUB_ROW_SELECTED_BG: u32 = 0x2f223e;
const HUB_ROW_PURCHASE_FLASH_BG: u32 = 0x5c3d17;
const HUB_ROW_FAILURE_FLASH_BG: u32 = 0x842b3b;
const HUB_LOCKED: u32 = 0x93879b;
const HUB_CURRENCY_GLYPH: &str = "⚒";

const BUILDING_HOTKEY_ORDER: [CampaignBuilding; 4] = [
    CampaignBuilding::ArcheryRange,
    CampaignBuilding::Workshop,
    CampaignBuilding::TrainingCamp,
    CampaignBuilding::Chapel,
];

/// Position of a building in `CampaignBuilding::ALL`, used to index the
/// per-building caches (tree layout, nameplate labels).
fn building_index(building: CampaignBuilding) -> usize {
    CampaignBuilding::ALL
        .iter()
        .position(|known| *known == building)
        .expect("every CampaignBuilding is listed in CampaignBuilding::ALL")
}
