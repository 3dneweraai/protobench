#!/usr/bin/env bash
# Whether every example runs the same on this system and in a browser, to the
# last bit: the `digest` example says what each is at, here and compiled to
# WebAssembly, and the lines have to be the same. They are left in
# target/digest.txt. Needs what scripts/web.sh needs, and Node. WASM_BINDGEN
# names another wasm-bindgen.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
cargo run -p protobench-project --example digest --locked > target/digest.txt
cargo build -p protobench-project --example digest --release --target wasm32-unknown-unknown --locked
"${WASM_BINDGEN:-wasm-bindgen}" --target nodejs --no-typescript --out-dir target/digest \
  target/wasm32-unknown-unknown/release/examples/digest.wasm
node target/digest/digest.js > target/digest-web.txt
# One that says nothing is not the same as one that says nothing.
[ "$(wc -l < target/digest.txt)" -gt 200 ]
diff target/digest.txt target/digest-web.txt
echo "the same here and in a browser: $(wc -l < target/digest.txt) states"
