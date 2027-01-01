#!/usr/bin/env bash
# Whether every example runs the same on this system and in a browser, to the
# last bit: a `digest` example says what each is at, here and compiled to
# WebAssembly, and the lines have to be the same. There is one of the examples
# of the bench, left in target/digest.txt, and one of the programs of the
# ESP32 and the ESP32-C3, left in target/digest-esp.txt. Needs what scripts/web.sh needs, and
# Node. WASM_BINDGEN names another wasm-bindgen.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target

# same <crate> <its example, and what is left> <the fewest lines there can be>
same() {
  local here="target/$2.txt" web="target/$2-web.txt"
  cargo run -p "$1" --example "$2" --locked > "$here"
  cargo build -p "$1" --example "$2" --release --target wasm32-unknown-unknown --locked
  "${WASM_BINDGEN:-wasm-bindgen}" --target nodejs --no-typescript --out-dir "target/$2" \
    "target/wasm32-unknown-unknown/release/examples/$2.wasm"
  node "target/$2/$2.js" > "$web"
  # One that says nothing is not the same as one that says nothing.
  [ "$(wc -l < "$here")" -gt "$3" ]
  diff "$here" "$web"
  echo "the same here and in a browser: $(wc -l < "$here") states"
}

same protobench-project digest 200
same protobench-engine-esp digest-esp 180
