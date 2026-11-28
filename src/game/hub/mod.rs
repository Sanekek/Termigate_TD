//! Campaign hub overlay rendered on the same pixel world as battle levels.

mod art;
mod focus;
mod fountain;
mod geometry;
mod hud;
mod menu_draw;
mod menu_layout;
mod menu_state;
mod scene;
mod selection;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

pub(crate) use menu_state::HubUpgradeMenuState;
pub(crate) use selection::HubTarget;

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

const NAMEPLATE_BG: u32 = 0x1a1622;
const NAMEPLATE_HOVER_BG: u32 = 0x262030;
const NAMEPLATE_SELECTED_BG: u32 = 0x3a2f24;
const HUB_TREE_BG: u32 = 0x171321;
const HUB_ROW_OWNED_BG: u32 = 0x19271f;
const HUB_ROW_OWNED_SELECTED_BG: u32 = 0x294233;
const HUB_ROW_READY_BG: u32 = 0x28251c;
const HUB_ROW_READY_SELECTED_BG: u32 = 0x403b29;
const HUB_ROW_SELECTED_BG: u32 = 0x2f2740;
const HUB_ROW_FLASH_BG: u32 = 0x3d5135;
const HUB_LOCKED: u32 = 0x6f687e;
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
