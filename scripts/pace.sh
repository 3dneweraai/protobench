#!/usr/bin/env bash
# How fast the bench runs in a browser: the cases of the `pace` example, built
# as the page is and run in a headless Chrome. Needs what scripts/web.sh needs,
# and Node. WASM_BINDGEN names another wasm-bindgen.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p protobench-project --example pace --release --target wasm32-unknown-unknown --locked
"${WASM_BINDGEN:-wasm-bindgen}" --target web --no-typescript --out-dir target/pace \
  target/wasm32-unknown-unknown/release/examples/pace.wasm
node scripts/pace.mjs target/pace
