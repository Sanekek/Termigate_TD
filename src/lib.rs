mod campaign;
mod data;
mod game;
mod gfx;
mod input;
mod levels;
mod save;
mod sprites;
mod startup;
mod waves;
mod world;

mod session;
mod version;

pub use session::{Session, ENTER_SCREEN};
pub use version::{VERSION, VERSION_LABEL};
pub const LEVEL_COUNT: usize = levels::LEVELS.len();

#[cfg(target_arch = "wasm32")]
mod browser;
