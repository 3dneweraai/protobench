#!/bin/sh
# Has KiCad open every schematic of a folder, check it and say what is joined
# to what in it. Runs where KiCad is, and leaves what it finds beside each file
# for `kicad-check.py` to read.
#
#   scripts/kicad-check.sh <folder>
set -eu

folder=$1
version=$(kicad-cli version | cut -d. -f1,2)
share=/usr/share/kicad
# The libraries KiCad gives everyone the first time it is opened.
mkdir -p "$HOME/.config/kicad/$version"
cp "$share/template/sym-lib-table" "$share/template/fp-lib-table" "$HOME/.config/kicad/$version/"
echo "$version" > "$folder/version"

find "$folder" -name '*.kicad_sch' | sort | while read -r sheet; do
  own=${sheet%.kicad_sch}
  echo "$sheet"
  kicad-cli sch erc --severity-all --format json -o "$own.erc.json" "$sheet" > /dev/null
  kicad-cli sch export netlist --format kicadsexpr -o "$own.kicad.net" "$sheet" > /dev/null
  case $sheet in
    */clean/*) kicad-cli sch export pdf -o "$own.pdf" "$sheet" > /dev/null ;;
  esac
done

# The footprints they ask for, as KiCad has them.
mkdir -p "$folder/footprints"
cat "$folder"/*/*/*.kicad.net | grep -o '(footprint "[^"]*")' | cut -d'"' -f2 | sort -u |
  while IFS=: read -r library name; do
    if [ "$library" = Protobench ]; then
      # Of ours, and in each project that has it.
      find "$folder" -path "*/protobench.pretty/$name.kicad_mod" | head -n 1 |
        while read -r own; do cp "$own" "$folder/footprints/$library:$name"; done
      continue
    fi
    cp "$share/footprints/$library.pretty/$name.kicad_mod" "$folder/footprints/$library:$name" ||
      echo "KiCad has no footprint $library:$name"
  done
