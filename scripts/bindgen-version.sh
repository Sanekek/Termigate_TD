#!/bin/sh
# Read the resolved version, including when Cargo.toml allows a newer patch.
awk '/^name = "wasm-bindgen"$/ {getline; gsub(/"/, "", $3); print $3; exit}' "$(dirname "$0")/../Cargo.lock"
