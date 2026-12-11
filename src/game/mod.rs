//! Termigate TD state and gameplay systems.

mod asset_preview;
mod benchmark;
mod bestiary;
mod bonuses;
mod combat;
mod darkness;
mod draw;
mod endless;
mod entities;
mod entrance;
mod fireflies;
mod fx;
mod hub;
mod menu;
mod pond;
mod save_menu;
mod sim;
mod tower_menu;
mod tutorial;
mod ui;
mod villagers;
mod war_table;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use crate::campaign::CampaignState;
use crate::data::*;
use crate::gfx::*;
use crate::levels::{self, LEVELS};
use crate::sprites::night_tint;
use crate::waves::WaveSet;
use crate::world::{grass_px, h2, path_px, rasterize_roads, Rng, SpawnRemains, World, SPAWN_REACH};

use bonuses::CampaignBonuses;

#[cfg(target_arch = "wasm32")]
pub(crate) use benchmark::Report as BenchmarkReport;
#[cfg(test)]
pub use entities::TargetMode;
pub use entities::{Defender, Enemy, Projectile, Tower};
#[cfg(test)]
use fx::{blood_palette, OrganKind, BLOOD_NECROTIC_COLS};
use fx::{BloodSplat, FloatLabel, Fx, GlowCache, Light, Organ, Particle};
pub(crate) use hub::HubTarget;
pub(crate) use menu::MenuPage;
pub(crate) use save_menu::SaveAction;
#[cfg(test)]
pub use tower_menu::TowerMenuPage;
pub use ui::ResultAction;

#[cfg(test)]
use draw::{
    blit_sprite_pixels, blit_sprite_pixels_blended, draw_spawn_marker, enemy_damage_tint,
    enemy_health_tint, placement_color, shade_enemy_shadow, tower_ghost_tint, GHOST_OPACITY,
};
#[cfg(test)]
use fx::gore_pixel_visible;

pub const DEFAULT_FPS_LIMIT: u16 = 120;
pub const FPS_LIMITS: [u16; 10] = [30, 60, 75, 90, 120, 144, 165, 180, 240, 0];
pub const BASE_LIVES: i32 = 20;
/// Peasants paid the first time a level is cleared.
pub const FIRST_CLEAR_REWARD: i32 = 30;

/// How long a denied purchase (upgrade, hub node, or tower placement) flashes.
const PURCHASE_FLASH_DURATION: f32 = 0.2;
/// Seconds the tower popup takes to wipe open from its top edge.
pub(crate) const TOWER_MENU_OPEN_SECONDS: f32 = 0.05;

/// A barracks starts with one defender and can be expanded by the Training
/// Camp's Banner Guard upgrade.
pub(in crate::game) const BARRACKS_BASE_GARRISON: usize = 1;
pub(in crate::game) const BARRACKS_MAX_GARRISON: usize = 4;
pub(in crate::game) const BARRACKS_RECHARGE: f32 = 15.0;
pub(in crate::game) const BEAR_SLEEP_INTERVAL: f32 = 15.0;
pub(in crate::game) const BEAR_SLEEP_DURATION: f32 = 5.0;
pub(in crate::game) const BEAR_SLEEP_DAMAGE_MULT: f32 = 0.5;
pub(in crate::game) const ERYMANTHIAN_BOAR_ENRAGE_HP_FRACTION: f32 = 0.33;
pub(in crate::game) const ERYMANTHIAN_BOAR_ENRAGE_SPEED_MULT: f32 = 1.5;
pub(in crate::game) const MINOTAUR_ENRAGE_HP_FRACTION: f32 = 0.4;
pub(in crate::game) const MINOTAUR_ENRAGE_SPEED_MULT: f32 = 1.6;
pub(in crate::game) const HYDRA_REGEN_DELAY: f32 = 3.0;
pub(in crate::game) const HYDRA_REGEN_RATE: f32 = 0.035;
pub(in crate::game) const LICH_SUMMON_INTERVAL: f32 = 9.0;
pub(in crate::game) const DEFENDER_HP: f32 = 75.0;
pub(in crate::game) const DEFENDER_REGEN_DELAY: f32 = 5.0;
pub(in crate::game) const DEFENDER_REGEN_RATE: f32 = 2.0;
pub(in crate::game) const DEFENDER_DAMAGE: i32 = 22;
pub(in crate::game) const DEFENDER_DEPLOY_SPEED: f32 = 20.0;
pub(in crate::game) const DEFENDER_ATTACK_CD: f32 = 0.9;
pub(in crate::game) const DEFENDER_RANGE: f32 = 12.0;
/// How many towers the Gate Ward upgrade may place on courtyard tiles.
pub(in crate::game) const COURTYARD_TOWER_LIMIT: usize = 2;
pub(in crate::game) const MAX_ENEMIES: usize = 32;
pub(in crate::game) const GORE_LIFETIME: f32 = 5.0;
pub(in crate::game) const DEATH_HORIZONTAL_SPREAD: f32 = 0.6;
pub(in crate::game) const CATAPULT_SPLASH_RADIUS: f32 = 33.0;
/// The impact shockwave is drawn slightly inside the true splash radius.
/// Enemies are only hit once their centre crosses the radius, while the ring
/// visually grazes the sprite's edge a moment earlier, so a small inset keeps
/// the effect from looking wider than the area that actually deals damage.
pub(in crate::game) const CATAPULT_SPLASH_VISUAL_SCALE: f32 = 0.8;
pub(in crate::game) const RANGE_FADE_DELAY: f32 = 0.1;
pub(in crate::game) const RANGE_FADE_DURATION: f32 = 0.2;
const MAP_WIDTH: i32 = 40;
const MAP_HEIGHT: i32 = 20;

pub(in crate::game) fn in_tower_range(dx: f32, dy: f32, range: f32) -> bool {
    dx * dx + (dy / GROUND_VERTICAL_RATIO).powi(2) <= range * range
}

/// Distance from a splash centre, normalised so the ellipse's rim is exactly
/// `splash_radius`. The vertical axis is compressed by `GROUND_VERTICAL_RATIO`.
pub(in crate::game) fn splash_distance(dx: f32, dy: f32) -> f32 {
    (dx * dx + (dy / GROUND_VERTICAL_RATIO).powi(2)).sqrt()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LevelState {
    Playing,
    Victory,
    Defeat,
}

/// What the last finished run earned and unlocked. The victory panel and the
/// hub banner both read this, so the summary can never disagree with the save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelResult {
    pub level: usize,
    pub first_clear: bool,
    pub reward: i32,
    pub unlocked: Option<usize>,
    pub lives: i32,
    pub campaign_complete: bool,
}

/// Pick the result statistic at run start so only one counter needs tracking.
#[derive(Clone, Copy)]
pub(crate) enum RunStat {
    TowersPlaced(u32),
    UpgradesBought(u32),
    ButtonsPressed(u32),
    WavesSkipped(u32),
}

impl RunStat {
    fn pick(endless: bool) -> Self {
        match Rng::from_clock().next_range(0, if endless { 3 } else { 4 }) {
            0 => Self::TowersPlaced(0),
            1 => Self::UpgradesBought(0),
            2 => Self::ButtonsPressed(0),
            _ => Self::WavesSkipped(0),
        }
    }
}

impl std::fmt::Display for RunStat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (label, count) = match self {
            Self::TowersPlaced(n) => ("Towers placed", n),
            Self::UpgradesBought(n) => ("Upgrades bought", n),
            Self::ButtonsPressed(n) => ("Buttons pressed", n),
            Self::WavesSkipped(n) => ("Waves skipped", n),
        };
        write!(f, "{label}: {count}")
    }
}

/// One scheduled enemy spawn, resolved to a concrete route when the wave
/// launches so route choice is fixed for the whole group.
#[derive(Clone, Copy, Debug)]
pub struct WaveSpawn {
    pub at: f32,
    pub kind: EnemyKind,
    pub route: usize,
    pub hp_mul: f32,
}

/// Parse the map and wave file for a campaign level.
pub(in crate::game) fn load_level_data(index: usize) -> (World, WaveSet) {
    let def = levels::level(index)
        .unwrap_or_else(|| panic!("campaign level {} is not registered", index + 1));
    let world = World::from_source(def.map_src, def.name)
        .unwrap_or_else(|error| panic!("level {} map: {error}", index + 1));
    let waves = WaveSet::parse(def.waves_src)
        .unwrap_or_else(|error| panic!("levels/level{}.waves: {error}", index + 1));
    waves
        .validate_spawns(world.spawn_count())
        .unwrap_or_else(|error| panic!("levels/level{}.waves: {error}", index + 1));
    (world, waves)
}

/// The top-level view the game is showing. All transitions between views go
/// through `Game::go_to_scene` so the active world and cached backgrounds stay
/// in sync.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Battle,
    Bestiary,
    Hub,
}

impl Scene {
    pub fn tab_index(self) -> Option<usize> {
        match self {
            Self::Battle => Some(0),
            Self::Bestiary => Some(1),
            Self::Hub => None,
        }
    }

    pub fn from_tab(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Battle),
            1 => Some(Self::Bestiary),
            _ => None,
        }
    }

    pub fn other_tab(self) -> Self {
        match self {
            Self::Battle | Self::Hub => Self::Bestiary,
            Self::Bestiary => Self::Battle,
        }
    }
}

pub struct DragState {
    /// Previous (col, row) during drag motion.
    pub prev: (u32, u32),
    /// Whether any actual pan has happened (used for click-vs-drag on release).
    pub panned: bool,
}

pub use crate::gfx::CellRect;

pub struct Game {
    pub t: f32,
    pub night: bool,
    /// Benchmark-only fountain treatment: luminous blue night water.
    pub(crate) benchmark_fountain_glow: bool,
    pub paused: bool,
    pub scene: Scene,
    pub campaign: CampaignState,
    /// Campaign bonuses snapshotted when a run starts. Towers copy their own
    /// slice when built, so a hub purchase can never change a live tower.
    pub campaign_bonuses: CampaignBonuses,
    /// Gate lives available at the start of the run, after campaign bonuses.
    pub max_lives: i32,
    pub sel: usize,      // selected tower index
    pub observing: bool, // observation mode: inspect towers instead of building
    pub observed_tower: Option<(i32, i32)>,
    pub discoveries: Vec<EnemyKind>,
    pub bestiary_scroll: i32, // first visible row of the Bestiary
    pub bestiary_drag_row: Option<i32>,
    pub dev_key_prefix: u8,
    pub asset_preview: Option<asset_preview::AssetPreview>,
    bestiary_from_hub: bool,
    pub gold: i32,
    pub lives: i32,
    pub kills: i32,
    pub(crate) run_stat: RunStat,
    pub wave: i32,
    pub level_index: usize,
    pub waves: WaveSet,
    pub level_state: LevelState,
    /// True once a level has been loaded for play. A fresh process opens the
    /// hub with the initial battlefield preloaded but not started.
    pub run_started: bool,
    /// False until the player summons wave 1. The first wave never arrives
    /// while this is false, so a new run always has time to prepare.
    pub first_wave_ready: bool,
    endless: Option<endless::EndlessRun>,
    pub result_focus: usize,
    endless_result: Option<(i32, i32)>,
    /// Campaign rewards and unlocks shown on the result panel and in the hub.
    pub last_result: Option<LevelResult>,
    pub wave_active: bool,
    /// Every enemy in the current wave has been released. The next wave now
    /// arrives on a countdown instead of waiting for the field to be cleared.
    pub wave_spawned_all: bool,
    entrance_assembly_start: f32,
    entrance_debris: Vec<entrance::Breakup>,
    pub wave_elapsed: f32,
    pub wave_timer: f32,
    wave_confirmation_until: f32,
    wave_confirmation_gold: i32,
    pub wave_queue: Vec<WaveSpawn>,
    pub wave_queue_idx: usize,
    pub toast: (String, f32),
    pub fps: f32,
    pub(crate) pointer_cell: Option<(usize, usize)>,
    pub cursor: (i32, i32),
    range_tile: (i32, i32),
    range_sel: usize,
    range_hold: f32,
    /// Time until which an unaffordable placement attempt keeps flashing.
    placement_flash_until: f32,
    /// Wipes the bottom-left tower detail line when its contents change.
    detail_wipe: ui::LineWipe,
    /// The same wipe for the hub's bottom-left help line.
    hub_detail_wipe: ui::LineWipe,
    pub auto: bool,
    pub show_enemy_hp: bool,
    /// Invert wheel/touchpad camera panning for users with natural scrolling.
    pub invert_scroll: bool,
    pub fps_limit: u16,
    pub fps_override: Option<f64>,
    pub(crate) tutorial: Option<tutorial::Tutorial>,
    tutorial_seen: bool,
    pub(crate) benchmark: Option<Box<benchmark::Run>>,
    pub(crate) benchmark_report: Option<benchmark::Report>,
    pub(crate) menu: Option<menu::MenuState>,
    menu_before_quit: Option<menu::MenuState>,
    last_saved_at: Option<u64>,
    pub(crate) save_menu: save_menu::SaveMenu,
    pub(crate) tower_menu: Option<tower_menu::TowerMenuState>,
    pub(crate) hub_upgrade_menu: Option<hub::HubUpgradeMenuState>,
    pub(crate) endless_map: usize,
    pub(crate) war_table: Option<war_table::WarTableState>,
    hub_selection_fade: Option<hub::SelectionFade>,
    hub_hover_fade: Option<hub::SelectionFade>,
    /// Building or gate currently under the mouse, used only for the hover
    /// preview. Selection remains `campaign.selected`.
    pub(crate) hub_hover: Option<HubTarget>,

    pub world: World,
    kingdom_world: World,
    /// True while `world` holds the hub map and `kingdom_world` holds the
    /// battle map. Galleries never leave this flag set, so returning to the
    /// battle cannot accidentally render the kingdom map.
    hub_world_active: bool,
    pub enemies: Vec<Enemy>,
    pub defenders: Vec<Defender>,
    pub projs: Vec<Projectile>,
    pub parts: Vec<Particle>,
    pending_parts: Vec<Particle>,
    escaped_enemies: Vec<usize>,
    tower_keys: Vec<(i32, i32)>,
    pub floats: Vec<FloatLabel>,
    pub fx: Vec<Fx>,
    villagers: villagers::Villagers,
    hub_sheep: hub::SheepFlock,
    hub_kikimora: hub::KikimoraRoamers,
    hub_wild: hub::WildRoamers,
    hub_villagers: hub::HubVillagers,
    fireflies: fireflies::Fireflies,
    pub cloud: Vec<(f32, f32, f32)>,
    pub organs: Vec<Organ>,
    pub blood_splats: Vec<BloodSplat>,

    // Rendering
    pub ox: i32,
    pub oy: i32,
    /// Visible world bounds in logical pixels, including terrain behind the HUD.
    pub clip: Clip,
    hud_panels: Vec<CellRect>,
    background_dirty: bool,
    pub bg_day: Vec<u32>,
    pub bg_night: Vec<u32>,
    terrain: Vec<u32>,
    spawn_blood: Vec<(i32, i32, f32)>,
    /// Pixel-resolved "paved" mask: roads, plaza stone and their blend rims.
    /// Pond shorelines must never paint over these, or a lake eats the path
    /// beside it and the fountain spills grass onto its plaza.
    hard_ground: Vec<bool>,
    pond_art: Vec<pond::PondArt>,
    pub too_small: bool,
    pub tw: i32,
    pub th: i32,
    pub camera: (i32, i32),
    /// Right-button drag state: origin (col,row), previous (col,row), accumulated pixel residual.
    pub drag: Option<DragState>,
    pub(crate) viewport_cols: usize,
    pub(crate) viewport_rows: usize,

    pub glow_cache: GlowCache,
    pub spawn_idx: usize,
    draw_items: Vec<(i32, u32, u8, usize)>,
    draw_lights: Vec<Light>,
}

impl Game {
    pub fn new(cols: usize, rows: usize) -> Self {
        let (world, waves) = load_level_data(0);
        let prep = waves.prep;
        let (width, height) = (world.pw as f32, world.ph as f32);
        let villagers = villagers::Villagers::new(&world, BASE_LIVES, 731);
        let kingdom_world = World::kingdom();
        let hub_sheep = hub::SheepFlock::new(&kingdom_world, 0x54ee_9001);
        let hub_kikimora = hub::KikimoraRoamers::new(&kingdom_world, 0x4b1c_1a01);
        let hub_wild = hub::WildRoamers::new(&kingdom_world, 0xb04a_5701);
        let hub_villagers = hub::HubVillagers::new(&kingdom_world, 0x71a1_1a60);
        let mut g = Game {
            villagers,
            hub_sheep,
            hub_kikimora,
            hub_wild,
            hub_villagers,
            t: 0.0,
            night: false,
            benchmark_fountain_glow: false,
            paused: false,
            scene: Scene::Battle,
            campaign: CampaignState::default(),
            campaign_bonuses: CampaignBonuses::default(),
            max_lives: BASE_LIVES,
            sel: 0,
            observing: false,
            observed_tower: None,
            discoveries: Vec::new(),
            bestiary_scroll: 0,
            bestiary_drag_row: None,
            dev_key_prefix: 0,
            asset_preview: None,
            bestiary_from_hub: false,
            gold: 200,
            lives: BASE_LIVES,
            kills: 0,
            run_stat: RunStat::TowersPlaced(0),
            wave: 1,
            level_index: 0,
            waves,
            level_state: LevelState::Playing,
            run_started: false,
            first_wave_ready: false,
            endless: None,
            result_focus: 0,
            endless_result: None,
            last_result: None,
            wave_active: false,
            wave_spawned_all: false,
            entrance_assembly_start: 0.0,
            entrance_debris: Vec::new(),
            wave_elapsed: 0.0,
            wave_timer: prep,
            wave_confirmation_until: 0.0,
            wave_confirmation_gold: 0,
            wave_queue: Vec::new(),
            wave_queue_idx: 0,
            toast: (String::new(), 0.0),
            fps: 0.0,
            pointer_cell: None,
            cursor: (0, 0),
            range_tile: (0, 0),
            range_sel: 0,
            range_hold: 0.0,
            placement_flash_until: 0.0,
            detail_wipe: ui::LineWipe::default(),
            hub_detail_wipe: ui::LineWipe::default(),
            auto: false,
            show_enemy_hp: true,
            invert_scroll: false,
            fps_limit: DEFAULT_FPS_LIMIT,
            fps_override: None,
            tutorial: None,
            tutorial_seen: false,
            benchmark: None,
            benchmark_report: None,
            menu: None,
            menu_before_quit: None,
            last_saved_at: None,
            save_menu: Default::default(),
            tower_menu: None,
            hub_upgrade_menu: None,
            endless_map: 0,
            war_table: None,
            hub_selection_fade: None,
            hub_hover_fade: None,
            hub_hover: None,
            world,
            kingdom_world,
            hub_world_active: false,
            enemies: Vec::with_capacity(MAX_ENEMIES),
            defenders: Vec::with_capacity(8),
            projs: Vec::with_capacity(32),
            parts: Vec::with_capacity(256),
            pending_parts: Vec::with_capacity(32),
            escaped_enemies: Vec::with_capacity(MAX_ENEMIES),
            tower_keys: Vec::new(),
            floats: Vec::with_capacity(32),
            fx: Vec::with_capacity(8),
            fireflies: fireflies::Fireflies::new(),
            cloud: vec![
                (-30.0, height * 0.3, 1.0),
                (width * 0.2, height * 0.68, 0.75),
                (width * 0.4, height * 0.23, 0.85),
                (width * 0.55, height * 0.75, 0.7),
                (width * 0.78, height * 0.42, 0.9),
                (width, height * 0.58, 0.75),
            ],
            organs: Vec::with_capacity(64),
            blood_splats: Vec::with_capacity(512),
            ox: 0,
            oy: 0,
            hud_panels: Vec::new(),
            clip: Clip {
                x0: 0,
                y0: 0,
                x1: 1,
                y1: 1,
            },
            background_dirty: false,
            bg_day: Vec::new(),
            bg_night: Vec::new(),
            terrain: Vec::new(),
            spawn_blood: Vec::new(),
            hard_ground: Vec::new(),
            pond_art: Vec::new(),
            too_small: false,
            tw: MAP_WIDTH,
            th: MAP_HEIGHT,
            camera: (
                (MAP_WIDTH * TILE - cols.saturating_mul(2) as i32).max(0) / 2,
                (MAP_HEIGHT * TILE - rows.saturating_mul(4).saturating_sub(12) as i32).max(0) / 2,
            ),
            drag: None,
            viewport_cols: cols,
            viewport_rows: rows,
            glow_cache: HashMap::new(),
            spawn_idx: 0,
            draw_items: Vec::with_capacity(256),
            draw_lights: Vec::with_capacity(32),
        };
        g.layout(cols, rows);
        g.cursor = g.visible_center_tile();
        g.range_tile = g.cursor;
        g
    }

    /// Frame cap in effect right now. Benchmarks always run uncapped so their
    /// report measures rendering cost instead of the player's setting.
    pub(crate) fn effective_fps_limit(&self) -> f64 {
        if self.benchmark.is_some() {
            0.0
        } else {
            self.fps_override.unwrap_or(f64::from(self.fps_limit))
        }
    }

    pub fn restart_level(&mut self) {
        if self.endless.is_some() {
            self.begin_endless();
            return;
        }
        // Settings are player preferences, so they survive a level restart.
        let last_saved_at = self.last_saved_at;
        let tutorial_seen = self.tutorial_seen;
        let night = self.night;
        let show_enemy_hp = self.show_enemy_hp;
        let auto = self.auto;
        let invert_scroll = self.invert_scroll;
        let fps_limit = self.fps_limit;
        let fps_override = self.fps_override;
        let campaign = self.campaign.clone();
        let level_index = self.level_index;
        let cols = self.viewport_cols;
        let rows = self.viewport_rows;
        let discoveries = std::mem::take(&mut self.discoveries);
        *self = Game::new(cols, rows);
        self.last_saved_at = last_saved_at;
        self.discoveries = discoveries;
        self.tutorial_seen = tutorial_seen;
        self.night = night;
        self.show_enemy_hp = show_enemy_hp;
        self.auto = auto;
        self.invert_scroll = invert_scroll;
        self.fps_limit = fps_limit;
        self.fps_override = fps_override;
        self.campaign = campaign;
        self.campaign.selected = None;
        self.start_level(level_index);
    }

    /// Human-readable title for the loaded level.
    pub fn level_title(&self) -> String {
        if let Some(run) = &self.endless {
            return format!("Endless · {}", endless::MAPS[run.map].0);
        }
        let name = LEVELS
            .get(self.level_index)
            .map_or("Unknown", |def| def.name);
        format!("Level {}: {}", self.level_index + 1, name)
    }

    /// The first uncleared level, or `None` once the campaign is complete.
    pub fn next_level_index(&self) -> Option<usize> {
        (self.campaign.next_level < LEVELS.len()).then_some(self.campaign.next_level)
    }

    /// True while a run is loaded and still being played. A finished run is no
    /// longer live, even though its battlefield is still on screen.
    pub fn has_live_run(&self) -> bool {
        self.run_started && self.level_state == LevelState::Playing
    }

    /// Wave 1 is waiting for the player to press Ready.
    pub fn is_preparing(&self) -> bool {
        self.run_started
            && self.level_state == LevelState::Playing
            && !self.first_wave_ready
            && !self.wave_active
            && !self.wave_spawned_all
    }

    /// Load a campaign level and reset the run. The hub world is left alone;
    /// the new battlefield replaces the inactive battle side of the swap.
    pub fn start_level(&mut self, index: usize) {
        if index >= LEVELS.len() {
            return;
        }
        self.finish_endless();
        self.endless = None;
        let (world, waves) = load_level_data(index);
        self.level_index = index;
        self.reset_battle(world, waves);
    }

    fn reset_battle(&mut self, world: World, waves: WaveSet) {
        self.endless_result = None;
        if let Some(run) = &mut self.endless {
            run.upcoming = Some(run.generate(1, world.spawn_count()));
        }
        if self.hub_world_active {
            self.kingdom_world = world;
        } else {
            self.world = world;
        }
        self.waves = waves;
        self.gold = 200;
        self.kills = 0;
        self.run_stat = RunStat::pick(self.endless.is_some());
        self.wave = 1;
        self.result_focus = 0;
        self.level_state = LevelState::Playing;
        self.run_started = true;
        self.first_wave_ready = false;
        self.last_result = None;
        self.wave_active = false;
        self.wave_spawned_all = false;
        self.entrance_assembly_start = self.t;
        self.entrance_debris.clear();
        self.wave_elapsed = 0.0;
        self.wave_timer = self.waves.prep;
        self.wave_confirmation_until = 0.0;
        self.wave_confirmation_gold = 0;
        self.wave_queue.clear();
        self.wave_queue_idx = 0;
        self.enemies.clear();
        self.defenders.clear();
        self.projs.clear();
        self.parts.clear();
        self.pending_parts.clear();
        self.escaped_enemies.clear();
        self.floats.clear();
        self.fx.clear();
        self.organs.clear();
        self.blood_splats.clear();
        self.observed_tower = None;
        self.close_tower_menu();
        self.apply_start_bonuses();
        let battle = if self.hub_world_active {
            &self.kingdom_world
        } else {
            &self.world
        };
        self.villagers =
            villagers::Villagers::new(battle, self.lives, 731 + self.level_index as u64);
        if !self.hub_world_active {
            self.center_camera();
            self.reload_scene_assets();
        }
    }

    /// Switch views, returning from the Bestiary to its originating scene.
    pub fn go_to_scene(&mut self, scene: Scene) {
        self.close_menu();
        match scene {
            Scene::Battle if self.in_hub_bestiary() => self.open_kingdom(),
            // Returning to the battlefield with no live run starts the next
            // objective instead of showing an abandoned board.
            Scene::Battle => self.open_battle(),
            Scene::Hub => self.open_kingdom(),
            Scene::Bestiary => self.open_bestiary(),
        }
    }

    /// Show the battle scene with its current run state intact. Unlike
    /// `open_battle`, this never starts or restarts a run.
    pub fn show_battle(&mut self) {
        self.enter_battle_world();
        self.close_tower_menu();
        self.close_hub_upgrade_menu();
        self.close_war_table();
        self.campaign.selected = None;
        self.clear_hub_hover();
        self.hud_panels.clear();
        self.scene = Scene::Battle;
    }

    pub fn open_bestiary(&mut self) {
        if self.scene != Scene::Bestiary {
            self.bestiary_from_hub = self.scene == Scene::Hub;
        }
        self.enter_battle_world();
        self.close_tower_menu();
        self.close_hub_upgrade_menu();
        self.close_war_table();
        self.close_menu();
        self.campaign.selected = None;
        self.clear_hub_hover();
        self.dev_key_prefix = 0;
        self.asset_preview = None;
        self.hud_panels.clear();
        self.scene = Scene::Bestiary;
        self.bestiary_scroll = 0;
        self.bestiary_drag_row = None;
    }

    fn in_hub_bestiary(&self) -> bool {
        self.scene == Scene::Bestiary && self.bestiary_from_hub
    }

    pub fn open_kingdom(&mut self) {
        // Leaving a battle for the hub ends the run. Only campaign progress and
        // the result of the last finished run survive.
        self.abandon_run();
        self.enter_hub_world();
        self.close_tower_menu();
        self.close_hub_upgrade_menu();
        self.close_war_table();
        self.campaign.selected = None;
        self.hub_selection_fade = None;
        self.hub_hover = None;
        self.hub_hover_fade = None;
        self.drag = None;
        self.hud_panels.clear();
        self.scene = Scene::Hub;
    }

    /// Drop an active run without touching campaign progress. The next battle
    /// starts fresh from the War Map or the next campaign objective.
    fn abandon_run(&mut self) {
        self.finish_endless();
        self.endless = None;
        self.run_started = false;
        self.wave_active = false;
        self.wave_spawned_all = false;
        self.wave_queue.clear();
        self.wave_queue_idx = 0;
        self.enemies.clear();
        self.defenders.clear();
        self.projs.clear();
    }

    /// Load a level and drop straight into its Prepare phase. This is the only
    /// path that starts a new run from the UI.
    pub fn begin_run(&mut self, index: usize) {
        if index >= LEVELS.len() {
            return;
        }
        self.start_level(index);
        self.enter_prepared_battle();
    }

    fn enter_prepared_battle(&mut self) {
        self.enter_battle_world();
        // Starting from the hub leaves the camera framed on the courtyard, so
        // centre the new battlefield once it is the active world.
        self.center_camera();
        self.layout(self.viewport_cols, self.viewport_rows);
        self.close_menu();
        self.close_tower_menu();
        self.close_hub_upgrade_menu();
        self.close_war_table();
        self.campaign.selected = None;
        self.clear_hub_hover();
        self.hud_panels.clear();
        self.scene = Scene::Battle;
    }

    /// Battle entry point kept for tests and the `--level` CLI shortcut: keep a
    /// live run, otherwise begin the campaign objective (or the final level
    /// once the campaign is complete).
    pub fn open_battle(&mut self) {
        if self.has_live_run() {
            self.show_battle();
            return;
        }
        let index = self
            .next_level_index()
            .unwrap_or(LEVELS.len().saturating_sub(1));
        self.begin_run(index);
    }

    fn apply_start_bonuses(&mut self) {
        self.campaign_bonuses = CampaignBonuses::from_state(&self.campaign);
        self.max_lives = BASE_LIVES + self.campaign_bonuses.kingdom.max_lives_bonus;
        self.lives = self.max_lives;
        self.gold += self.campaign_bonuses.kingdom.starting_gold;
    }

    /// Persist campaign progress and player preferences. Failures never stop
    /// the game; the browser build records them so the web frontend can warn
    /// that progress is only held in memory.
    pub fn save_progress(&mut self) {
        // Unit tests exercise `save` directly and must never touch the real
        // player save. Set TERMIGATE_TD_SAVE to opt a test into persistence.
        #[cfg(all(test, not(target_arch = "wasm32")))]
        {
            if std::env::var_os("TERMIGATE_TD_SAVE").is_none() {
                return;
            }
        }
        let mut progress = self.saved_progress();
        if crate::save::persist(&mut progress).is_ok() {
            self.last_saved_at = progress.saved_at;
        }
    }

    pub(crate) fn saved_progress(&self) -> crate::save::SavedProgress {
        crate::save::SavedProgress {
            saved_at: self.last_saved_at,
            tutorial_seen: self.tutorial_seen,
            discoveries: self.discoveries.clone(),
            campaign: self.campaign.clone(),
            show_enemy_hp: self.show_enemy_hp,
            auto: self.auto,
            invert_scroll: self.invert_scroll,
            fps_limit: self.fps_limit,
        }
    }

    /// Restore progress saved by an earlier session. Returns true when a save
    /// was found and applied.
    pub fn load_progress(&mut self) -> bool {
        let Some(progress) = crate::save::load() else {
            return false;
        };
        self.apply_progress(progress);
        true
    }

    pub(crate) fn apply_progress(&mut self, progress: crate::save::SavedProgress) {
        self.last_saved_at = progress.saved_at;
        self.tutorial_seen = progress.tutorial_seen;
        self.discoveries = progress.discoveries;
        self.campaign = progress.campaign;
        self.show_enemy_hp = progress.show_enemy_hp;
        self.auto = progress.auto;
        self.invert_scroll = progress.invert_scroll;
        self.fps_limit = progress.fps_limit;
    }

    /// Wipe campaign progress and return to a fresh keep. Preferences survive
    /// a reset; the player asked to erase progress, not their settings.
    pub fn reset_progress(&mut self) {
        self.endless = None;
        self.tutorial_seen = false;
        self.campaign.reset();
        self.start_level(0);
        // A reset leaves the hub in a clean, non-running state.
        self.run_started = false;
        self.first_wave_ready = false;
        self.last_result = None;
        self.close_menu();
        self.open_kingdom();
        self.say("Campaign progress reset");
        self.save_progress();
    }

    fn enter_battle_world(&mut self) {
        if self.hub_world_active {
            std::mem::swap(&mut self.world, &mut self.kingdom_world);
            self.hub_world_active = false;
            self.reload_scene_assets();
        }
    }

    fn enter_hub_world(&mut self) {
        if !self.hub_world_active {
            std::mem::swap(&mut self.world, &mut self.kingdom_world);
            self.hub_world_active = true;
            self.reload_scene_assets();
            self.focus_kingdom();
        }
    }

    fn reload_scene_assets(&mut self) {
        self.bg_day.clear();
        self.bg_night.clear();
        self.terrain.clear();
        self.hard_ground.clear();
        self.layout(self.viewport_cols, self.viewport_rows);
    }

    #[cfg(test)]
    pub fn select_campaign_building(&mut self, building: crate::campaign::CampaignBuilding) {
        self.campaign.selected = Some(building);
    }

    #[cfg(test)]
    pub fn purchase_campaign_upgrade(&mut self) {
        if let Some(building) = self.campaign.selected {
            if self.campaign.upgrade(building) {
                self.say("Kingdom upgraded");
            } else {
                self.say("Upgrade unavailable");
            }
        }
    }

    /// Select a tower kind. Re-selecting the current kind toggles observation
    /// mode, where the battlefield is inspected instead of built on.
    pub fn select_tower(&mut self, index: usize) {
        if index >= TORDER.len() {
            return;
        }
        self.close_tower_menu();
        if index == self.sel {
            self.observing = !self.observing;
            self.observed_tower = None;
        } else {
            self.sel = index;
            self.observing = false;
            self.observed_tower = None;
        }
    }

    /// Leave build mode and inspect the battlefield instead. The selected
    /// tower card stops being highlighted, and any inspected tower is cleared.
    pub fn enter_observation(&mut self) {
        self.observing = true;
        self.observed_tower = None;
        self.close_tower_menu();
    }

    /// Choose a built tower to inspect while in observation mode. Selecting a
    /// tower opens its context menu immediately; selecting empty ground clears
    /// the inspection and closes the menu.
    pub fn observe_tower(&mut self, tile: (i32, i32)) {
        self.observed_tower = self.world.towers.contains_key(&tile).then_some(tile);
        if let Some(tower) = self.observed_tower {
            self.open_tower_menu(tower);
        } else {
            self.close_tower_menu();
        }
    }

    /// Centre the viewport on the active world. Used when a level starts so a
    /// new battlefield opens on the middle of its map, not on the hub framing
    /// it replaced.
    fn center_camera(&mut self) {
        let render_cols = self.viewport_cols.saturating_mul(2) as i32;
        let avail_h = self.viewport_rows.saturating_mul(4).saturating_sub(12) as i32;
        self.camera = (
            (self.world.pw - render_cols).max(0) / 2,
            (self.world.ph - avail_h).max(0) / 2,
        );
    }

    pub fn layout(&mut self, cols: usize, rows: usize) {
        self.layout_camera(cols, rows);
        self.build_backgrounds(cols, rows);
        self.background_dirty = false;
    }

    // Input hit-testing needs the new transform immediately. Repaint terrain
    // once, when the resulting camera position is actually drawn.
    fn layout_camera(&mut self, cols: usize, rows: usize) {
        let previous = (self.ox, self.oy, self.viewport_cols, self.viewport_rows);
        let render_cols = cols.saturating_mul(2) as i32;
        let render_height = rows.saturating_mul(4) as i32;
        if (self.viewport_cols, self.viewport_rows) != (cols, rows) {
            self.hud_panels.clear();
        }
        self.viewport_cols = cols;
        self.viewport_rows = rows;
        self.too_small = cols < 40 || rows < 10;
        self.tw = MAP_WIDTH;
        self.th = MAP_HEIGHT;

        let w = &self.world;
        let max_camera_x = (w.pw - render_cols).max(0);
        // Each output pixel samples a 2×2 world block. Keep its sampled corner
        // fixed even when centering the map or clamping a pan at an edge.
        self.camera.0 = self.camera.0.clamp(0, max_camera_x) & !1;
        self.ox = if render_cols >= w.pw {
            ((render_cols - w.pw) / 2) & !1
        } else {
            -self.camera.0
        };
        // Camera framing uses a four-unit vertical offset. The visible map
        // extends to both screen edges regardless of the HUD layout.
        let top_inset = 4;
        self.oy = if render_height >= w.ph {
            self.camera.1 = 0;
            ((render_height - w.ph) / 2) & !1
        } else {
            let max_camera_y = top_inset + w.ph - render_height;
            self.camera.1 = self.camera.1.clamp(top_inset, max_camera_y) & !1;
            top_inset - self.camera.1
        };
        self.clip = Clip {
            x0: self.ox.max(0),
            y0: self.oy.max(0),
            x1: (self.ox + w.pw).min(render_cols),
            y1: (self.oy + w.ph).min(render_height),
        };
        self.background_dirty |= previous != (self.ox, self.oy, cols, rows);
        self.clamp_cursor_to_viewport();
    }

    fn visible_center_tile(&self) -> (i32, i32) {
        let view_w = (self.viewport_cols.saturating_mul(2) as i32 / TILE).max(1);
        let view_h = (self.viewport_rows.saturating_mul(4).saturating_sub(12) as i32 / TILE).max(1);
        (
            (self.camera.0 / TILE + view_w / 2).clamp(0, self.world.tw - 1),
            (self.camera.1 / TILE + view_h / 2).clamp(0, self.world.th - 1),
        )
    }

    pub fn clamp_cursor_to_viewport(&mut self) {
        if self.clip.x0 >= self.clip.x1 || self.clip.y0 >= self.clip.y1 {
            return;
        }

        let min_x = ((self.clip.x0 - self.ox).div_euclid(TILE)).clamp(0, self.world.tw - 1);
        let max_x = ((self.clip.x1 - 1 - self.ox).div_euclid(TILE)).clamp(0, self.world.tw - 1);
        let min_y = ((self.clip.y0 - self.oy).div_euclid(TILE)).clamp(0, self.world.th - 1);
        let max_y = ((self.clip.y1 - 1 - self.oy).div_euclid(TILE)).clamp(0, self.world.th - 1);
        if min_x > max_x || min_y > max_y {
            return;
        }

        self.cursor.0 = self.cursor.0.clamp(min_x, max_x);
        self.cursor.1 = self.cursor.1.clamp(min_y, max_y);
    }

    pub fn pan_camera(&mut self, dx: i32, dy: i32) {
        self.clear_hub_hover();
        self.camera.0 += dx;
        self.camera.1 += dy;
        self.layout_camera(self.viewport_cols, self.viewport_rows);
    }

    fn build_backgrounds(&mut self, cols: usize, rows: usize) {
        let world = &self.world;
        let w = world.pw as usize;
        let h = world.ph as usize;
        let ox = self.ox;
        let oy = self.oy;
        let clip = self.clip;
        let pw = cols;
        let ph = rows * 2;

        if self.terrain.is_empty() {
            // Battle roads follow the same rounded centerline enemies walk.
            // The hub has no route, so its authored road tiles form the mask.
            let hub_roads = world.segs.is_empty();
            let mut mask = vec![false; w * h];
            let mut plaza_mask = vec![false; w * h];
            // Tile membership is constant across every pixel in a tile.
            let paint_tiles = |pixels: &mut [bool], tiles: &HashSet<(i32, i32)>| {
                for &(tx, ty) in tiles {
                    if tx < 0 || ty < 0 {
                        continue;
                    }
                    let x = (tx * TILE) as usize;
                    let y = (ty * TILE) as usize;
                    if x >= w || y >= h {
                        continue;
                    }
                    for row in y..(y + TILE as usize).min(h) {
                        pixels[row * w + x..row * w + (x + TILE as usize).min(w)].fill(true);
                    }
                }
            };
            paint_tiles(&mut plaza_mask, &world.plaza);
            if hub_roads {
                paint_tiles(&mut mask, &world.pathset);
            } else {
                rasterize_roads(&mut mask, w, h, &world.segs);
            }

            if hub_roads {
                let paved = |t| world.pathset.contains(&t) || world.plaza.contains(&t);
                let protected = |t| world.blocked.contains(&t) && !paved(t);
                let mut surface: Vec<_> = mask
                    .iter()
                    .zip(&plaza_mask)
                    .map(|(d, p)| *d || *p)
                    .collect();
                round_hub_corners(&mut surface, w, h, paved, protected);
                round_hub_corners(
                    &mut plaza_mask,
                    w,
                    h,
                    |t| world.plaza.contains(&t),
                    protected,
                );
                roughen_surface_mask(&mut surface, w, h, 0x51ee);
                vary_hub_path_edges(&mut surface, &plaza_mask, w, h);
                for i in 0..surface.len() {
                    plaza_mask[i] &= surface[i];
                    mask[i] = surface[i] && !plaza_mask[i];
                }
            }

            let sample = |mask: &[bool], x: i32, y: i32, outside: bool| -> bool {
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    mask[y as usize * w + x as usize]
                } else {
                    outside
                }
            };
            let m = |x: i32, y: i32| sample(&mask, x, y, true);
            let p = |x: i32, y: i32| sample(&plaza_mask, x, y, false);

            // Keep the courtyard flowers and grass tufts within the walls.
            let courtyard = if hub_roads && !world.walls.is_empty() {
                let mut walls = world.walls.iter();
                let &(fx, fy) = walls.next().unwrap();
                let (mut x0, mut y0, mut x1, mut y1) = (fx, fy, fx, fy);
                for &(wx, wy) in walls {
                    x0 = x0.min(wx);
                    y0 = y0.min(wy);
                    x1 = x1.max(wx);
                    y1 = y1.max(wy);
                }
                Some((x0 * TILE, y0 * TILE, (x1 + 1) * TILE, (y1 + 1) * TILE))
            } else {
                None
            };
            let inside_walls = |x: i32, y: i32| {
                courtyard.map_or(true, |(x0, y0, x1, y1)| {
                    x >= x0 && x < x1 && y >= y0 && y < y1
                })
            };

            // Terrain colours
            let mut terr = std::mem::take(&mut self.terrain);
            terr.resize(w * h, 0);
            let mut hard = vec![false; w * h];
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let on = m(x, y);
                    let plaza = p(x, y);
                    if plaza || on {
                        hard[y as usize * w + x as usize] = true;
                    }
                    let c = if plaza {
                        if !p(x - 1, y) || !p(x + 1, y) || !p(x, y - 1) || !p(x, y + 1) {
                            // Weathered rim: the ragged outline keeps the
                            // stone from reading as a clean UI block.
                            if h2(x, y) % 3 == 0 {
                                0x82725d
                            } else {
                                0x6e5e4e
                            }
                        } else {
                            let slab = h2(x.div_euclid(5) ^ 0x2c5, y.div_euclid(4));
                            let base = match slab % 5 {
                                0 => 0xb6a284,
                                1 => 0xac987c,
                                2 => 0xbba889,
                                3 => 0xa79276,
                                _ => 0xc1ad8f,
                            };
                            let grain = h2(x, y);
                            if grain % 173 == 0 {
                                0x6e5e4e
                            } else if grain % 257 == 0 {
                                0x7b8856
                            } else if !p(x - 2, y) || !p(x + 2, y) || !p(x, y - 2) || !p(x, y + 2) {
                                mix_colors(base, 0xebd8ae, 0.25)
                            } else {
                                base
                            }
                        }
                    } else if on {
                        if !m(x - 1, y) || !m(x + 1, y) || !m(x, y - 1) || !m(x, y + 1) {
                            0x51452f
                        } else if !m(x - 2, y) || !m(x + 2, y) || !m(x, y - 2) || !m(x, y + 2) {
                            0x69563a
                        } else {
                            let grain = h2(x, y);
                            if grain % 211 == 0 {
                                0x786645
                            } else if grain % 241 == 0 {
                                0x496c3e
                            } else {
                                path_px(x, y)
                            }
                        }
                    } else {
                        if m(x - 1, y) || m(x + 1, y) || m(x, y - 1) || m(x, y + 1) {
                            0x2f5f30
                        } else if m(x - 2, y) || m(x + 2, y) || m(x, y - 2) || m(x, y + 2) {
                            0x366d37
                        } else {
                            grass_px(x, y)
                        }
                    };
                    terr[y as usize * w + x as usize] = c;
                }
            }

            self.spawn_blood.clear();
            // Stamp one shoulder per entrance before scenery and pond shores.
            for route in world.routes.iter().filter(|route| route.path_index == 1) {
                let Some(first) = route.segs.first() else {
                    continue;
                };
                let (sx, sy) = route.spawn;
                let center = (sx * TILE + TILE / 2, sy * TILE + TILE / 2);
                let remains = SpawnRemains::new(center, first);
                for y in
                    (center.1 - SPAWN_REACH).max(0)..=(center.1 + SPAWN_REACH).min(h as i32 - 1)
                {
                    for x in
                        (center.0 - SPAWN_REACH).max(0)..=(center.0 + SPAWN_REACH).min(w as i32 - 1)
                    {
                        let index = y as usize * w + x as usize;
                        if let Some(color) = remains.pixel(x, y, terr[index]) {
                            if crate::world::SPAWN_BLOOD_COLS.contains(&color) {
                                let phase = (h2(sx, sy) % 64) as f32 * 0.1
                                    + ((x - center.0).abs() + (y - center.1).abs()) as f32 * 0.25;
                                self.spawn_blood.push((x, y, phase));
                            }
                            terr[index] = color;
                            hard[index] = true;
                        }
                    }
                }
            }

            // Sprinkle decorations on terrain (tufts/flowers/pebbles)
            let mut rng = Rng::new(5);
            let n_tufts = w * h / 110;
            for _ in 0..n_tufts {
                let x = rng.next_range(2, w as i32 - 2) as usize;
                let y = rng.next_range(2, h as i32 - 2) as usize;
                if mask[y * w + x] || plaza_mask[y * w + x] {
                    continue;
                }
                if !inside_walls(x as i32, y as i32) {
                    continue;
                }
                terr[y * w + x] = 0x306331;
                if y > 0 {
                    if x > 0 {
                        terr[(y - 1) * w + x - 1] = 0x5ba455;
                    }
                    if x + 1 < w {
                        terr[(y - 1) * w + x + 1] = 0x5ba455;
                    }
                }
            }
            for _ in 0..w * h / 900 {
                let x = rng.next_range(2, w as i32 - 2) as usize;
                let y = rng.next_range(2, h as i32 - 3) as usize;
                if mask[y * w + x] || plaza_mask[y * w + x] {
                    continue;
                }
                if !inside_walls(x as i32, y as i32) {
                    continue;
                }
                let flower = [0xded28eu32, 0xe8bf63, 0xd888a7, 0xbb6551, 0xb194c4]
                    [rng.next_u32() as usize % 5];
                terr[y * w + x] = flower;
                if y + 1 < h {
                    terr[(y + 1) * w + x] = 0x306331;
                }
            }
            for _ in 0..w * h / 500 {
                let x = rng.next_range(2, w as i32 - 3) as usize;
                let y = rng.next_range(2, h as i32 - 2) as usize;
                if x + 3 < w
                    && mask[y * w + x]
                    && mask[y * w + x + 1]
                    && (x >= 2 && mask[y * w + x - 2])
                    && mask[y * w + x + 3]
                {
                    terr[y * w + x] = 0xa7917a;
                    terr[y * w + x + 1] = 0xb39b83;
                    if y + 1 < h {
                        terr[(y + 1) * w + x] = 0x706051;
                    }
                }
            }

            self.spawn_blood.retain(|&(x, y, _)| {
                crate::world::SPAWN_BLOOD_COLS.contains(&terr[y as usize * w + x as usize])
            });
            self.terrain = terr;
            // Keep the authored rim shading intact: the shore may stop two
            // pixels short of a road or plaza, but it must never paint over
            // the blend pixels that curve that surface into the grass.
            self.hard_ground = dilate_mask(&hard, w, h, 2);
            self.pond_art = world
                .ponds
                .iter()
                .map(|pond| pond::PondArt::new(pond, world, &self.hard_ground))
                .collect();
        }

        let len = pw * ph;
        self.bg_day.resize(len, UI_BG);
        self.bg_night.resize(len, UI_BG);

        // Layout aligns the clip and world origin to output pixels.
        let left = clip.x0 as usize / 2;
        let right = clip.x1 as usize / 2;
        let top = (clip.y0 as usize / 2).min(ph);
        let bottom = (clip.y1 as usize / 2).min(ph);
        for bg in [&mut self.bg_day, &mut self.bg_night] {
            bg[..top * pw].fill(UI_BG);
            bg[bottom * pw..].fill(UI_BG);
        }
        for y in top..bottom {
            let row = y * pw;
            let day = &mut self.bg_day[row..row + pw];
            let night = &mut self.bg_night[row..row + pw];
            for bg in [&mut *day, &mut *night] {
                bg[..left].fill(UI_BG);
                bg[right..].fill(UI_BG);
            }

            let world_y = (2 * y as i32 - oy) as usize;
            let world_x = (clip.x0 - ox) as usize;
            let start = world_y * w + world_x;
            let samples = &self.terrain[start..start + 2 * (right - left)];
            for ((day, night), &color) in day[left..right]
                .iter_mut()
                .zip(&mut night[left..right])
                .zip(samples.iter().step_by(2))
            {
                *day = color;
                *night = night_tint(color);
            }
        }
    }

    // Helpers

    /// Track how long the cursor has stayed on the same tile (and tower choice),
    /// so the range overlay can fade in instead of flashing while the mouse moves.
    pub(in crate::game) fn update_range_fade(&mut self, dt: f32) {
        if self.cursor != self.range_tile || self.sel != self.range_sel {
            self.range_tile = self.cursor;
            self.range_sel = self.sel;
            self.range_hold = 0.0;
        } else {
            self.range_hold = (self.range_hold + dt).min(RANGE_FADE_DELAY + RANGE_FADE_DURATION);
        }
    }

    /// True briefly after an unaffordable build attempt, so the placement
    /// preview can flash red.
    pub(in crate::game) fn placement_flash_active(&self) -> bool {
        self.t < self.placement_flash_until
    }

    /// 0 until the cursor rests for `RANGE_FADE_DELAY`, then fades to 1 over
    /// `RANGE_FADE_DURATION`.
    pub(in crate::game) fn range_opacity(&self) -> f32 {
        ((self.range_hold - RANGE_FADE_DELAY) / RANGE_FADE_DURATION).clamp(0.0, 1.0)
    }

    pub fn night_c(&self, c: u32) -> u32 {
        if self.night {
            night_tint(c)
        } else {
            c
        }
    }

    pub fn say(&mut self, msg: &str) {
        self.toast = (msg.to_string(), 2.5);
    }
}

/// At a grid vertex with one odd quadrant, round the corner in that quadrant.
fn round_hub_corners(
    mask: &mut [bool],
    w: usize,
    h: usize,
    filled: impl Fn((i32, i32)) -> bool,
    protected: impl Fn((i32, i32)) -> bool,
) {
    const RADIUS: i32 = 6;
    for y in 1..h as i32 / TILE {
        for x in 1..w as i32 / TILE {
            let tiles = [(x - 1, y - 1), (x, y - 1), (x - 1, y), (x, y)];
            let corners = tiles.map(&filled);
            let count = corners.iter().filter(|&&v| v).count();
            if count != 1 && count != 3 {
                continue;
            }
            let index = corners.iter().position(|&v| v == (count == 1)).unwrap();
            if protected(tiles[index])
                || (count == 1 && (protected(tiles[index ^ 1]) || protected(tiles[index ^ 2])))
            {
                continue;
            }
            for dy in 0..RADIUS {
                for dx in 0..RADIUS {
                    // Measure pixel centres in half-pixel units.
                    let u = 2 * (RADIUS - dx) - 1;
                    let v = 2 * (RADIUS - dy) - 1;
                    if u * u + v * v <= (2 * RADIUS).pow(2) {
                        continue;
                    }
                    let px = x * TILE + if index % 2 == 0 { -dx - 1 } else { dx };
                    let py = y * TILE + if index < 2 { -dy - 1 } else { dy };
                    mask[py as usize * w + px as usize] = count == 3;
                }
            }
        }
    }
}

/// Break up tile-aligned surfaces by nudging a few edge pixels in or out. The
/// authored hub paths stay connected, but their borders gain the same irregular
/// silhouette a battle road gets from its rounded centreline.
fn roughen_surface_mask(mask: &mut [bool], w: usize, h: usize, seed: u32) {
    let base = mask.to_vec();
    let at = |x: i32, y: i32| -> bool {
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            base[y as usize * w + x as usize]
        } else {
            false
        }
    };
    for y in 1..h as i32 - 1 {
        for x in 1..w as i32 - 1 {
            let index = y as usize * w + x as usize;
            let center = base[index];
            let edge = at(x - 1, y) != center
                || at(x + 1, y) != center
                || at(x, y - 1) != center
                || at(x, y + 1) != center;
            let n = h2(x ^ seed as i32, y);
            if center {
                if edge && n % 9 < 2 {
                    mask[index] = false;
                }
            } else if n % 6 == 0 && (at(x - 1, y) || at(x + 1, y) || at(x, y - 1) || at(x, y + 1)) {
                mask[index] = true;
            }
        }
    }
}

/// Let grass encroach on the dirt in small clusters using the battle road's
/// width variation. Sample the original outline so each adjustment stays local.
fn vary_hub_path_edges(surface: &mut [bool], plaza: &[bool], w: usize, h: usize) {
    let base = surface.to_vec();
    for y in 2..h.saturating_sub(2) {
        for x in 2..w.saturating_sub(2) {
            let i = y * w + x;
            let dirt = base[i];
            if plaza[i] {
                continue;
            }
            for distance in 1..=2 {
                let row = distance * w;
                let touches_edge = [i - distance, i + distance, i - row, i + row]
                    .iter()
                    .any(|&j| base[j] != dirt && !plaza[j]);
                if touches_edge {
                    let variation = crate::world::road_edge_variation(x as i32, y as i32);
                    if (variation > 0.0) != dirt && variation.abs().round() as usize >= distance {
                        surface[i] = !dirt;
                    }
                    break;
                }
            }
        }
    }
}

/// Grow a pixel mask outwards by `radius` pixels. The baked terrain blends a
/// road or plaza into the grass over the two pixels outside its surface, so a
/// pond shoreline must stop at least that far out to keep the seam readable.
fn dilate_mask(mask: &[bool], w: usize, h: usize, radius: i32) -> Vec<bool> {
    let mut out = vec![false; mask.len()];
    if radius <= 0 {
        out.copy_from_slice(mask);
        return out;
    }
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if !mask[y as usize * w + x as usize] {
                continue;
            }
            for dy in -radius..=radius {
                let ny = y + dy;
                if ny < 0 || ny >= h as i32 {
                    continue;
                }
                for dx in -radius..=radius {
                    let nx = x + dx;
                    if nx < 0 || nx >= w as i32 {
                        continue;
                    }
                    out[ny as usize * w + nx as usize] = true;
                }
            }
        }
    }
    out
}
