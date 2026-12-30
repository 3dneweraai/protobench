#!/usr/bin/env bash
# Measures how close Protobench is to what it is compared with, and holds it to
# the numbers that are published in web/accuracy.
#
#   scripts/accuracy.sh                    all of it
#   scripts/accuracy.sh datasheet          what needs no C library
#   scripts/accuracy.sh simavr ngspice     some of it
#   scripts/accuracy.sh judge              only what was measured before
#
# simavr needs libsimavr-dev, libelf-dev and make, and ngspice needs
# libngspice0 (the names are those of Debian and Ubuntu).
#
# The numbers go to target/accuracy: a file for each measure, and in `new` the
# files that would be published. To publish them, copy those into web/accuracy.
set -euo pipefail
cd "$(dirname "$0")/.."

folder=$PWD/target/accuracy
export PROTOBENCH_ACCURACY=$folder/measures
parts=${*:-datasheet simavr ngspice}
is_well=0

if [ "$parts" != judge ]; then
    rm -rf "$folder"
fi
for part in $parts; do
    # One that fails does not keep the others from being measured.
    case $part in
        datasheet)
            cargo test -p protobench-accuracy --locked --no-fail-fast --test datasheet || is_well=1
            ;;
        simavr)
            make -C tools/simavr-bridge
            cargo test -p protobench-engine-simavr --locked --no-fail-fast -- --ignored || is_well=1
            ;;
        ngspice)
            cargo test -p protobench-circuit-ngspice --locked --no-fail-fast -- --ignored || is_well=1
            ;;
        judge) ;;
        *)
            echo "what is $part? One of datasheet, simavr, ngspice and judge" >&2
            exit 2
            ;;
    esac
done

accuracy() { cargo run --quiet -p protobench-accuracy --locked -- "$@"; }
accuracy show "$PROTOBENCH_ACCURACY"

# Only a run of everything can be held to what is published.
if [ "$parts" = judge ] || [ $# = 0 ]; then
    mkdir -p "$folder/new"
    cp web/accuracy/history.json "$folder/new/" 2>/dev/null || true
    log=${GITHUB_RUN_ID:+$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID}
    accuracy publish "$PROTOBENCH_ACCURACY" "$folder/new" \
        "$(git rev-parse HEAD)" "$(date -u +%F)" ${log:+"$log"}
    accuracy judge web/accuracy "$folder/new" | tee "$folder/verdict.md" || is_well=1
fi
exit $is_well
