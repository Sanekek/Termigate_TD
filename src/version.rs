//! The application version, read from `Cargo.toml` at compile time.

/// Release version without a leading `v`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Display form used in the HUD, reports, and command-line output.
pub const VERSION_LABEL: &str = concat!("v", env!("CARGO_PKG_VERSION"));
