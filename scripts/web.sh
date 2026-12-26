#!/usr/bin/env bash
# Builds the browser version into web/pkg. Needs the wasm32-unknown-unknown
# target and wasm-bindgen-cli, of the version in Cargo.lock.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p protobench --lib --release --target wasm32-unknown-unknown --locked
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
  target/wasm32-unknown-unknown/release/protobench.wasm
ls -l web/pkg
