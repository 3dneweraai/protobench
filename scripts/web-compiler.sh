#!/usr/bin/env bash
# Puts the compiler of the page in web/avr/<version>/, where the page asks for
# it: the one web/compiler/kept.js names, by its checksum. It was made by
# .github/workflows/browser-compiler.yml and is kept beside the releases. What
# is already there is not fetched again.
#
# Without it the page still opens, and says that the compiler cannot be
# reached: `PROTOBENCH_NO_COMPILER=1 scripts/web.sh` builds one so.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/.*version: "\([^"]*\)".*/\1/p' web/compiler/kept.js)
sha256=$(sed -n 's/.*sha256: "\([^"]*\)".*/\1/p' web/compiler/kept.js)
folder=web/avr/$version
if [ "$(cat "$folder/sha256" 2>/dev/null)" = "$sha256" ]; then
    exit
fi
from=https://github.com/3dneweraai/protobench/releases/download/browser-compiler-$version/browser-compiler.tar
part=$(mktemp -d)
trap 'rm -rf "$part"' EXIT
curl -fsSL --retry 5 --retry-all-errors -o "$part/all.tar" "$from"
if command -v sha256sum > /dev/null; then sum=(sha256sum); else sum=(shasum -a 256); fi
echo "$sha256  $part/all.tar" | "${sum[@]}" -c - > /dev/null
rm -rf web/avr
mkdir -p "$folder"
tar -xf "$part/all.tar" -C "$folder"
echo "$sha256" > "$folder/sha256"
du -sh "$folder"
