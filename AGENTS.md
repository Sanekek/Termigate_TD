# Repository Guidelines

## Project Structure & Module Organization

Termigate TD is a Rust 2021 terminal tower defense game for Linux, macOS, and the browser.

- `src/native.rs` owns native terminal setup and pacing. `src/session.rs` drives the shared game session. `web/` hosts the WASM build in xterm.js. `src/input.rs` handles input, `src/gfx.rs` handles rendering primitives, and `src/save.rs` handles progress persistence.
- `src/game/` contains battle simulation, combat, and UI. `src/game/hub/` contains the campaign courtyard and upgrade menus. Hub textures live in `src/game/hub/art/`, and sprites are defined in `src/sprites.rs`.
- `levels/` holds campaign, Endless, and hub maps. Each campaign `levelN.txt` pairs with `levelN.waves` in `src/levels.rs`. Rebuild after editing embedded level files.
- `docs/` holds the player guide and screenshots. `packaging/` contains release scripts and the terminal smoke test used by `.github/workflows/package.yml`.

## Build, Test, and Development Commands

- `cargo run --profile play` builds with release-like speed and incremental recompilation. Use it for iterative playtesting; `cargo run --profile play -- --level 3` starts directly in that campaign level.
- `cargo run --release` builds the shipping profile and opens the hub. Use it only when you need to validate the real release binary.
- `cargo build --release --locked` builds `target/release/termigate-td` using the checked-in lockfile.
- `cargo fmt --all -- --check` verifies formatting. `cargo test --all-targets --locked` runs the Rust test suite.
- After a release build, run `python3 packaging/smoke.py "$PWD/target/release/termigate-td"` to check startup and exit in a pseudo-terminal. The script launches the game from a temporary directory.

## Versioning

`Cargo.toml` is the only source of the application version. Rust reads it through `src/version.rs` (`VERSION` and `VERSION_LABEL`), and `scripts/version.sh` derives Cargo metadata and AUR files from it. Never add a literal version string elsewhere; use `crate::VERSION` / `crate::VERSION_LABEL`.

## GitHub Releases

Use `scripts/release.sh vMAJOR.MINOR[.PATCH]` to bump the version, tag, push, verify the CI-built assets, and sync AUR metadata. CI runs the tests and package builds by default; add `--verify-local` to run them locally first. Publishing the draft deploys its web asset to GitHub Pages. See [RELEASE.md](RELEASE.md) for setup, local preview, publication, and retries.

## Coding Style & Naming Conventions

Use rustfmt defaults with four-space indentation. Use `snake_case` for modules and functions, `UpperCamelCase` for types, and `UPPER_SNAKE_CASE` for constants. Preserve the character grid and palette conventions when editing sprites or hub textures.

## Testing Guidelines

Use Rust’s built-in `#[test]` framework. Keep focused tests in the module’s `#[cfg(test)]` block and broader gameplay or hub tests in `src/game/tests.rs` or `src/game/hub/tests.rs`. Name tests for the behavior they verify, such as `art_is_well_formed`. Run `cargo test art_is_well_formed` after changing hub textures. Set `TERMIGATE_TD_SAVE` to a temporary file path when playtesting save or progression changes.

## Commit & Pull Request Guidelines

Recent commits generally use imperative summaries, such as “Update tower description for clarity.” In pull requests, summarize the gameplay or technical change, list the checks you ran, and link any related issue. Include a terminal screenshot for visible changes.
