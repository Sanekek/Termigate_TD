#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# `npm run dev` opts into faster wasm builds. Packaged archives keep the
# shipping release profile.
if [[ ${TERMIGATE_FAST_WASM:-0} == 1 ]]; then
    export CARGO_PROFILE_RELEASE_LTO=thin
    export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
    export CARGO_PROFILE_RELEASE_OPT_LEVEL=2
fi
# Keep native builds rlib-only. wasm-bindgen consumes this build's cdylib.
CARGO_PROFILE_RELEASE_STRIP=debuginfo cargo rustc --locked --release --lib --target wasm32-unknown-unknown --crate-type cdylib
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/termigate_td.wasm"
