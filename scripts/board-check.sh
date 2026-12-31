#!/bin/sh
# Has KiCad look at every board of a folder: its rules, what is joined, and
# whether it is the board of the schematic beside it. It also plots each as
# KiCad does, for `board-check.py` to compare with what a person sends to a
# factory. Runs where KiCad is.
#
#   scripts/board-check.sh <folder>
set -eu

folder=$1
version=$(kicad-cli version | cut -d. -f1,2)
share=/usr/share/kicad
mkdir -p "$HOME/.config/kicad/$version"
cp "$share/template/sym-lib-table" "$share/template/fp-lib-table" "$HOME/.config/kicad/$version/"
echo "$version" > "$folder/version"

look() {
  board=$1
  # What is found goes beside the project, and not in it.
  out=$(dirname "$(dirname "$board")")/found
  mkdir -p "$out/gerbers"
  kicad-cli sch erc --severity-all --format json -o "$out/erc.json" \
    "${board%.kicad_pcb}.kicad_sch" > /dev/null
  kicad-cli pcb drc --schematic-parity --severity-all --format json -o "$out/drc.json" \
    "$board" > /dev/null
  kicad-cli pcb export gerbers -o "$out/gerbers/" \
    --layers F.Cu,B.Cu,F.Mask,B.Mask,F.SilkS,B.SilkS,Edge.Cuts "$board" > /dev/null
  kicad-cli pcb export drill -o "$out/gerbers/" --excellon-separate-th "$board" > /dev/null
}

# Four at a time, as many as the machine of a check has.
running=0
for board in $(find "$folder" -path '*/kicad/*.kicad_pcb' | sort); do
  look "$board" &
  running=$((running + 1))
  if [ "$running" -ge 4 ]; then
    wait
    running=0
  fi
done
wait
