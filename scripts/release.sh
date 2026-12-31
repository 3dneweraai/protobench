#!/bin/sh
# Makes the folder of a release, whole, from what scripts/package.sh left for
# each target: the packages, the install scripts, and the checksums of all of
# them.
#
#     scripts/release.sh <folder of the packages> <folder to make>
#
# What is tried by scripts/try-release.sh and what a tag publishes is this same
# folder: it is made once, in .github/workflows/release.yml.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
from=$1
to=$2

rm -rf "$to"
mkdir -p "$to"
for name in x86_64-unknown-linux-gnu.tar.gz x86_64-pc-windows-msvc.zip \
  aarch64-apple-darwin.tar.gz x86_64-apple-darwin.tar.gz; do
  cp "$from/protobench-$name" "$to/"
done
cp "$here/install.sh" "$here/install.ps1" "$to/"
cd "$to"
sha256sum -- * > ../SHA256SUMS.part
mv ../SHA256SUMS.part SHA256SUMS
cat SHA256SUMS
