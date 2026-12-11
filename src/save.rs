//! Campaign progress and player preferences, shared by disk and browser storage.
//!
//! The format is deliberately tiny and dependency-free: one `key=value` pair
//! per line. Ties and upgrades are bitmasks, exactly like `CampaignState`.
//! Native writes are atomic (temporary file + rename) so a crash mid-save cannot
//! destroy a good file.

#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::io;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

use crate::campaign::CampaignState;
use crate::data::EnemyKind;
use crate::levels::LEVELS;

const SAVE_VERSION: u32 = 2;
#[cfg(not(target_arch = "wasm32"))]
const FILE_NAME: &str = "progress.txt";

#[derive(Clone, Debug)]
pub struct SavedProgress {
    pub saved_at: Option<u64>,
    pub discoveries: Vec<EnemyKind>,
    pub tutorial_seen: bool,
    pub campaign: CampaignState,
    pub show_enemy_hp: bool,
    pub auto: bool,
    pub invert_scroll: bool,
    pub fps_limit: u16,
}

impl Default for SavedProgress {
    fn default() -> Self {
        Self {
            saved_at: None,
            discoveries: Vec::new(),
            tutorial_seen: false,
            campaign: CampaignState::default(),
            show_enemy_hp: true,
            auto: false,
            invert_scroll: false,
            fps_limit: crate::game::DEFAULT_FPS_LIMIT,
        }
    }
}

/// Allow tests and portable installs to choose a save file. Otherwise use XDG.
#[cfg(not(target_arch = "wasm32"))]
fn save_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("TERMIGATE_TD_SAVE") {
        let path = PathBuf::from(path);
        return (!path.as_os_str().is_empty()).then_some(path);
    }
    let base = if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
        PathBuf::from(dir)
    } else {
        let home = std::env::var_os("HOME")?;
        PathBuf::from(home).join(".local").join("share")
    };
    Some(base.join("termigate-td").join(FILE_NAME))
}

/// Read progress from the default path, ignoring a missing or unreadable file.
#[cfg(not(target_arch = "wasm32"))]
pub fn load() -> Option<SavedProgress> {
    let path = save_path()?;
    match load_from(&path) {
        Ok(mut progress) => {
            // Older native saves predate the embedded timestamp.
            if progress.saved_at.is_none() {
                progress.saved_at = fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
            }
            Some(progress)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => {
            // Keep the damaged file for inspection, then start clean.
            let bad = path.with_extension("bad");
            let _ = fs::rename(&path, bad);
            None
        }
    }
}

pub(crate) fn now_seconds() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    use std::time::SystemTime;
    #[cfg(target_arch = "wasm32")]
    use web_time::SystemTime;
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) fn persist(progress: &mut SavedProgress) -> io::Result<()> {
    progress.saved_at = Some(now_seconds());
    write_progress(progress)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_progress(progress: &SavedProgress) -> io::Result<()> {
    let path = save_path().ok_or_else(|| io::Error::other("save storage is unavailable"))?;
    save_to(&path, progress)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_to(path: &Path, progress: &SavedProgress) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let (tmp, mut file) = loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_file_name(format!(".termigate-{}-{id}.tmp", std::process::id()));
        match create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = file.write_all(encode(progress).as_bytes());
    drop(file);
    let result = written.and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(not(target_arch = "wasm32"))]
fn create_new(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn export_to(path: &Path, progress: &SavedProgress) -> io::Result<()> {
    let mut file = create_new(path)?;
    let result = file.write_all(encode(progress).as_bytes());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "termigate-td.progress";

#[cfg(target_arch = "wasm32")]
const STORAGE_PROBE_KEY: &str = "termigate-td.storage-probe";

/// True while the latest browser-storage write (or the startup probe) failed.
/// `save_failed()` is polled by the web frontend so it can warn a player whose
/// progress is not being saved, for example in private browsing or when site
/// data is blocked.
#[cfg(target_arch = "wasm32")]
static SAVE_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(target_arch = "wasm32")]
pub fn load() -> Option<SavedProgress> {
    let text = storage()?.get_item(STORAGE_KEY).ok()??;
    parse(&text).ok()
}

/// Check that browser storage can actually be written before the game starts.
/// Merely opening `localStorage` is not enough: private modes can expose the
/// object while rejecting every write. The probe uses its own key so a real
/// save is never touched.
#[cfg(target_arch = "wasm32")]
pub(crate) fn check_storage() -> bool {
    let writable = match storage() {
        Some(store) => {
            let wrote = store.set_item(STORAGE_PROBE_KEY, "1").is_ok();
            if wrote {
                let _ = store.remove_item(STORAGE_PROBE_KEY);
            }
            wrote
        }
        None => false,
    };
    SAVE_FAILED.store(!writable, std::sync::atomic::Ordering::Relaxed);
    writable
}

#[cfg(target_arch = "wasm32")]
pub fn save_failed() -> bool {
    SAVE_FAILED.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_arch = "wasm32")]
fn write_progress(progress: &SavedProgress) -> io::Result<()> {
    let unavailable = || io::Error::other("could not write to browser storage");
    let result = storage().ok_or_else(unavailable).and_then(|store| {
        store
            .set_item(STORAGE_KEY, &encode(progress))
            .map_err(|_| unavailable())
    });
    SAVE_FAILED.store(result.is_err(), std::sync::atomic::Ordering::Relaxed);
    result
}

pub(crate) fn decode_import(text: &str) -> io::Result<SavedProgress> {
    let fields = text.lines().filter_map(|line| line.split_once('='));
    let mut currency = None;
    let mut cleared = None;
    for (key, value) in fields {
        match key.trim() {
            "currency" => currency = value.trim().parse::<i32>().ok(),
            "cleared" => cleared = value.trim().parse::<u32>().ok(),
            _ => {}
        }
    }
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid Termigate TD save file");
    if currency.is_none() || cleared.is_none() {
        return Err(invalid());
    }
    parse(text).map_err(|_| invalid())
}

pub(crate) fn encode(progress: &SavedProgress) -> String {
    let mut text = String::new();
    text.push_str(&format!("version={SAVE_VERSION}\n"));
    if let Some(saved_at) = progress.saved_at {
        text.push_str(&format!("saved_at={saved_at}\n"));
    }
    let discoveries = progress
        .discoveries
        .iter()
        .map(|kind| kind.sprite_name())
        .collect::<Vec<_>>()
        .join(",");
    text.push_str(&format!("bestiary={discoveries}\n"));
    text.push_str(&format!("currency={}\n", progress.campaign.currency));
    text.push_str(&format!("next_level={}\n", progress.campaign.next_level));
    text.push_str(&format!("cleared={}\n", progress.campaign.cleared));
    text.push_str(&format!(
        "upgrade_masks={}\n",
        progress
            .campaign
            .upgrade_masks
            .iter()
            .map(|mask| mask.to_string())
            .collect::<Vec<_>>()
            .join(",")
    ));
    text.push_str(&format!(
        "kingdom_masks={}\n",
        progress
            .campaign
            .kingdom_masks
            .iter()
            .map(|mask| mask.to_string())
            .collect::<Vec<_>>()
            .join(",")
    ));
    text.push_str(&format!(
        "best_lives={}\n",
        progress
            .campaign
            .best_lives
            .iter()
            .map(|lives| lives.to_string())
            .collect::<Vec<_>>()
            .join(",")
    ));
    text.push_str(&format!(
        "best_endless={}\n",
        progress
            .campaign
            .best_endless
            .iter()
            .map(|w| w.to_string())
            .collect::<Vec<_>>()
            .join(",")
    ));
    text.push_str(&format!(
        "show_enemy_hp={}\n",
        u8::from(progress.show_enemy_hp)
    ));
    text.push_str(&format!(
        "tutorial_seen={}\n",
        u8::from(progress.tutorial_seen)
    ));
    text.push_str(&format!("auto={}\n", u8::from(progress.auto)));
    text.push_str(&format!(
        "invert_scroll={}\n",
        u8::from(progress.invert_scroll)
    ));

    text.push_str(&format!("fps_limit={}\n", progress.fps_limit));

    text
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_from(path: &Path) -> io::Result<SavedProgress> {
    let text = fs::read_to_string(path)?;
    parse(&text)
}

fn parse(text: &str) -> io::Result<SavedProgress> {
    // Saves edited in Windows editors may start with a UTF-8 byte-order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Saves predating the tutorial belong to returning players.
    let mut progress = SavedProgress {
        tutorial_seen: true,
        ..Default::default()
    };
    let mut version = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "version" => version = value.parse::<u32>().ok(),
            "saved_at" => progress.saved_at = value.parse().ok(),
            "bestiary" => {
                for kind in value.split(',').filter_map(EnemyKind::from_id) {
                    if !progress.discoveries.contains(&kind) {
                        progress.discoveries.push(kind);
                    }
                }
            }
            "currency" => progress.campaign.currency = value.parse().unwrap_or(0),
            "next_level" => progress.campaign.next_level = value.parse().unwrap_or(0),
            "cleared" => progress.campaign.cleared = value.parse().unwrap_or(0),
            "upgrade_masks" => {
                for (slot, part) in progress
                    .campaign
                    .upgrade_masks
                    .iter_mut()
                    .zip(value.split(','))
                {
                    *slot = part.trim().parse().unwrap_or(0);
                }
            }
            "kingdom_masks" => {
                for (slot, part) in progress
                    .campaign
                    .kingdom_masks
                    .iter_mut()
                    .zip(value.split(','))
                {
                    *slot = part.trim().parse().unwrap_or(0);
                }
            }
            "best_lives" => {
                for (slot, part) in progress
                    .campaign
                    .best_lives
                    .iter_mut()
                    .zip(value.split(','))
                {
                    *slot = part.trim().parse().unwrap_or(0);
                }
            }
            "best_endless" => {
                for (slot, part) in progress
                    .campaign
                    .best_endless
                    .iter_mut()
                    .zip(value.split(','))
                {
                    *slot = part.trim().parse().unwrap_or(0);
                }
            }
            "show_enemy_hp" => progress.show_enemy_hp = value != "0",
            "tutorial_seen" => progress.tutorial_seen = value != "0",
            "auto" => progress.auto = value != "0",
            "invert_scroll" => progress.invert_scroll = value != "0",
            "fps_limit" => {
                if let Ok(limit) = value.parse::<u16>() {
                    if crate::game::FPS_LIMITS.contains(&limit) {
                        progress.fps_limit = limit;
                    }
                }
            }
            _ => {}
        }
    }

    match version {
        // Version 2 divided the peasant economy by five. Rewrite the saved
        // wallet at the same scale so existing progress keeps its value.
        Some(1) => {
            progress.campaign.currency = (progress.campaign.currency as f32 / 5.0).round() as i32;
        }
        Some(SAVE_VERSION) => {}
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported progress version",
            ));
        }
    }

    // Never trust a hand-edited objective index. Recompute it from the cleared
    // mask so a corrupt line cannot lock or unlock the campaign incorrectly.
    progress.campaign.next_level = (0..LEVELS.len())
        .find(|&index| progress.campaign.cleared & (1 << index) == 0)
        .unwrap_or(LEVELS.len());
    progress.campaign.selected = None;
    Ok(progress)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::campaign::CampaignBuilding;

    fn temp_path(name: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "termigate_td_save_test_{}_{}",
            std::process::id(),
            name
        ));
        path
    }

    #[test]
    fn tutorial_defaults_for_new_and_existing_players() {
        assert!(!SavedProgress::default().tutorial_seen);
        assert!(parse("version=2").unwrap().tutorial_seen);
        assert!(!parse("version=2\ntutorial_seen=0").unwrap().tutorial_seen);
        assert!(parse("version=2\ntutorial_seen=1").unwrap().tutorial_seen);
    }

    #[test]
    fn auto_wave_defaults_off() {
        assert!(!SavedProgress::default().auto);
        assert!(!parse("version=2").unwrap().auto);
        assert!(parse("version=2\nauto=1").unwrap().auto);
    }

    #[test]
    fn import_requires_campaign_fields_and_migrates_old_backups() {
        for bad in [
            "version=2",
            "version=2\ncurrency=10",
            "version=2\ncurrency=no\ncleared=1",
            "version=3\ncurrency=10\ncleared=1",
        ] {
            assert!(decode_import(bad).is_err());
        }

        let progress = decode_import("version=1\ncurrency=245\ncleared=1\n").unwrap();
        assert_eq!(progress.campaign.currency, 49);
        assert_eq!(progress.campaign.next_level, 1);
        let roundtrip = decode_import(&encode(&progress)).unwrap();
        assert_eq!(roundtrip.campaign.currency, 49);
        assert_eq!(roundtrip.campaign.cleared, 1);
    }

    #[test]
    fn byte_order_mark_is_ignored() {
        let text = "\u{feff}version=2\ncurrency=10\ncleared=1\n";
        let progress = parse(text).unwrap();
        assert_eq!(progress.campaign.currency, 10);
        assert_eq!(progress.campaign.cleared, 1);
        assert!(decode_import(text).is_ok());
    }

    #[test]
    fn old_saves_start_with_an_empty_book_and_unknown_ids_are_skipped() {
        assert!(parse("version=2\ncurrency=10")
            .unwrap()
            .discoveries
            .is_empty());
        assert_eq!(
            parse("version=2\nbestiary=wolf,unknown,rat,wolf")
                .unwrap()
                .discoveries,
            [EnemyKind::Wolf, EnemyKind::Rat]
        );
    }

    #[test]
    fn progress_round_trips_through_disk() {
        let mut progress = SavedProgress {
            show_enemy_hp: false,
            auto: false,
            invert_scroll: true,
            fps_limit: 144,
            saved_at: Some(1700000000),
            ..Default::default()
        };
        progress.discoveries = vec![EnemyKind::Wolf, EnemyKind::Rat];
        progress.campaign.currency = 240;
        progress.campaign.cleared = 0b11;
        progress.campaign.next_level = 2;
        progress.campaign.upgrade_masks[CampaignBuilding::Chapel.index()] = 0b101;
        progress.campaign.kingdom_masks[CampaignBuilding::Workshop.index()] = 0b110;
        progress.campaign.best_lives[0] = 17;
        progress.campaign.best_endless[2] = 14;

        let path = temp_path("roundtrip");
        save_to(&path, &progress).unwrap();
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded.discoveries, progress.discoveries);
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.campaign.currency, 240);
        assert_eq!(loaded.campaign.cleared, 0b11);
        assert_eq!(loaded.campaign.next_level, 2);
        assert_eq!(
            loaded.campaign.upgrade_masks[CampaignBuilding::Chapel.index()],
            0b101
        );
        assert_eq!(
            loaded.campaign.kingdom_masks[CampaignBuilding::Workshop.index()],
            0b110
        );
        assert_eq!(loaded.campaign.best_lives[0], 17);
        assert_eq!(loaded.campaign.best_endless[2], 14);
        assert!(!loaded.show_enemy_hp);
        assert!(!loaded.auto);
        assert!(loaded.invert_scroll);
        assert_eq!(loaded.fps_limit, 144);
        assert_eq!(loaded.saved_at, progress.saved_at);
    }

    #[test]
    fn an_existing_adamant_parts_purchase_unlocks_heavy_impact() {
        let progress = parse("version=2\ncurrency=100\nupgrade_masks=0,0,0,15\n").unwrap();
        let workshop = CampaignBuilding::Workshop;
        let tree = crate::campaign::upgrade_tree(workshop);
        assert_eq!(tree.node(3).unwrap().name, "Heavy Impact");
        assert!(progress.campaign.node_purchased(workshop, 3));
        assert_eq!(progress.campaign.currency, 100);
    }

    #[test]
    fn a_tampered_objective_is_recomputed_from_the_cleared_mask() {
        let path = temp_path("tampered");
        fs::write(
            &path,
            "version=1\ncurrency=5\nnext_level=5\ncleared=3\nupgrade_masks=0,0,0,0\nbest_lives=\n",
        )
        .unwrap();
        let loaded = load_from(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(loaded.campaign.next_level, 2);
    }

    #[test]
    fn version_one_currency_is_rescaled_to_the_new_economy() {
        let path = temp_path("migrate");
        fs::write(
            &path,
            "version=1\ncurrency=247\nnext_level=0\ncleared=0\nupgrade_masks=0,0,0,0\nbest_lives=\n",
        )
        .unwrap();
        let loaded = load_from(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(loaded.campaign.currency, 49);
    }

    #[test]
    fn an_unknown_version_is_rejected() {
        let path = temp_path("version");
        fs::write(&path, "version=99\n").unwrap();
        let result = load_from(&path);
        let _ = fs::remove_file(&path);
        assert!(result.is_err());
    }
}
