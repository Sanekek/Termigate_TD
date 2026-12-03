# Repository Guidelines

## Project Structure & Module Organization

Termigate TD is a Rust 2021 terminal tower defense game for Linux and macOS.

- `src/main.rs` owns the terminal setup and game loop. `src/input.rs` handles input, `src/gfx.rs` handles rendering primitives, and `src/save.rs` handles progress persistence.
- `src/game/` contains battle simulation, combat, and UI. `src/game/hub/` contains the campaign courtyard and upgrade menus. Hub textures live in `src/game/hub/art/`, and sprites are defined in `src/sprites.rs`.
- `levels/` holds campaign, Endless, and hub maps. Each campaign `levelN.txt` pairs with `levelN.waves` in `src/levels.rs`. Rebuild after editing embedded level files.
- `docs/` holds the player guide and screenshots. `packaging/` contains release scripts and the terminal smoke test used by `.github/workflows/package.yml`.

## Build, Test, and Development Commands

- `cargo run --release` builds the optimized game and opens the hub in your terminal. Use `cargo run --release -- --level 3` to start directly in that campaign level.
- `cargo build --release --locked` builds `target/release/termigate-td` using the checked-in lockfile.
- `cargo fmt --all -- --check` verifies formatting. `cargo test --all-targets --locked` runs the Rust test suite.
- After a release build, run `python3 packaging/smoke.py "$PWD/target/release/termigate-td"` to check startup and exit in a pseudo-terminal. The script launches the game from a temporary directory.

## GitHub Releases

Tag the chosen release commit and push that tag. For example, to release the current commit as `v0.3`, run `git tag v0.3 HEAD && git push origin refs/tags/v0.3`. GitHub Actions builds and tests both Linux archives and the universal macOS zip, then attaches them to a draft with generated release notes.

Find the run with `gh run list --workflow package.yml --event push --commit "$(git rev-list -1 v0.3)"` and check it with `gh run watch RUN_ID --exit-status`. Review the assets and notes in GitHub Releases and click **Publish release** when ready. To retry after a failure, rerun the failed jobs on the original tag-push run. Manual workflow dispatch builds and tests the packages only.

## Coding Style & Naming Conventions

Use rustfmt defaults with four-space indentation. Use `snake_case` for modules and functions, `UpperCamelCase` for types, and `UPPER_SNAKE_CASE` for constants. Preserve the character grid and palette conventions when editing sprites or hub textures.

## Testing Guidelines

Use Rust’s built-in `#[test]` framework. Keep focused tests in the module’s `#[cfg(test)]` block and broader gameplay or hub tests in `src/game/tests.rs` or `src/game/hub/tests.rs`. Name tests for the behavior they verify, such as `art_is_well_formed`. Run `cargo test art_is_well_formed` after changing hub textures. Set `TERMIGATE_TD_SAVE` to a temporary file path when playtesting save or progression changes.

## Commit & Pull Request Guidelines

Recent commits generally use imperative summaries, such as “Update tower description for clarity.” In pull requests, summarize the gameplay or technical change, list the checks you ran, and link any related issue. Include a terminal screenshot for visible changes.
