#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Keep native builds rlib-only. wasm-bindgen consumes this build's cdylib.
CARGO_PROFILE_RELEASE_STRIP=debuginfo cargo rustc --locked --release --lib --target wasm32-unknown-unknown --crate-type cdylib
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/termigate_td.wasm"
