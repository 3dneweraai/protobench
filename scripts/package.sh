#!/bin/sh
# Packs the `protobench` command that was built for a target, with the README,
# the licenses and the notices of what is inside of it (scripts/notices.py), into
# dist/: a .zip for Windows, a .tar.gz for the rest.
#
#     cargo build --release -p protobench --locked --target <target>
#     scripts/package.sh <target>
#
# With no target, it packs what `cargo build --release` made for this
# computer. The name of the file has no version in it, so that the newest one
# always has the same address.
set -eu
cd "$(dirname "$0")/.."

if [ $# -ge 1 ]; then
  target=$1
  built=target/$target/release
else
  target=$(rustc -vV | sed -n 's/^host: //p')
  built=target/release
fi

case $target in
  *windows*) program=protobench.exe ;;
  *) program=protobench ;;
esac
[ -f "$built/$program" ] || { echo "there is no $built/$program: build it first" >&2; exit 1; }

name=protobench-$target
rm -rf "dist/$name" "dist/$name.zip" "dist/$name.tar.gz"
mkdir -p "dist/$name"
cp "$built/$program" README.md README.pt-BR.md LICENSE-MIT LICENSE-APACHE "dist/$name/"
python=$(command -v python3 || command -v python)
"$python" scripts/notices.py "$target" > "dist/$name/THIRD-PARTY-NOTICES.txt"

cd dist
case $target in
  *windows*)
    if command -v 7z >/dev/null 2>&1; then
      7z a -tzip -bso0 -bsp0 "$name.zip" "$name"
    else
      zip -qr "$name.zip" "$name"
    fi
    ;;
  # On a Mac, with none of the files it would add about each file.
  *) COPYFILE_DISABLE=1 tar -czf "$name.tar.gz" "$name" ;;
esac
rm -rf "$name"
ls -l "$name".*
