#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist/stchess-web"
WASM="$ROOT/target/wasm32-unknown-unknown/release/stchess_web.wasm"

cargo build --release -p stchess-web --target wasm32-unknown-unknown
rm -rf "$DIST"
mkdir -p "$DIST"
cp "$ROOT"/crates/stchess-web/static/* "$DIST"/
cp "$WASM" "$DIST/stchess_web.wasm"

printf 'Static web app written to %s\n' "$DIST"