#!/usr/bin/env bash
# Builds the browser version into web/pkg: the bench, and the little of it that
# the public page of a project reads its file with. Needs the wasm32-unknown-unknown
# target and wasm-bindgen-cli, of the version in Cargo.lock. The compiler the
# page has is fetched, once for each version of it.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p protobench -p protobench-page --lib --release --target wasm32-unknown-unknown --locked
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
  target/wasm32-unknown-unknown/release/protobench.wasm
wasm-bindgen --target web --no-typescript --out-dir web/pkg --out-name page \
  target/wasm32-unknown-unknown/release/protobench_page.wasm
ls -l web/pkg
# What the page compiles with, which is not made here.
if [ -z "${PROTOBENCH_NO_COMPILER:-}" ]; then scripts/web-compiler.sh; fi
