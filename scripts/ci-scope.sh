#!/usr/bin/env bash
# Says how much of the CI a change asks for.
#
#   scripts/ci-scope.sh <event> < the files that changed, one a line
#
# There are three answers.
#
# A pull request that keeps to its own files is checked in minutes: the lint,
# the tests of the workspace, the page, and the window tests of the modules it
# touches. What reaches main has the same and no window: it was checked as a
# pull request.
#
# One that touches what every window stands on has every window test, and so
# has main once an hour (the event `hourly`), which is where pull requests
# meet.
#
# Everything (Windows, the action, a real bootloader, KiCad, the oldest
# compiler, the licenses) runs four times a day, when it is asked by hand, and
# for a pull request that changes how things are built or checked. One that
# changes what the workspace is built from has its licenses and its oldest
# compiler checked, and no more of the window than its own files ask for.
set -euo pipefail

event=${1:?the event that began the run}

# Everything there is to check.
whole() {
    echo "full=true"
    echo "deps=true"
    echo "shards=[1,2,3,4,5,6]"
    echo "of=6"
    echo "filter="
}

# Every window test, in six shards, and none of what only the whole has.
windows() {
    echo "full=false"
    echo "deps=$1"
    echo "shards=[1,2,3,4,5,6]"
    echo "of=6"
    echo "filter="
}

case "$event" in
    pull_request) ;;
    # What reaches main was checked as a pull request, window and all. Here it
    # is only seen to build and to pass together: many things reach main in
    # an hour, and each would hold six machines for twenty minutes.
    push)
        echo "full=false"
        echo "deps=false"
        echo "shards=[]"
        echo "of=0"
        echo "filter="
        exit
        ;;
    # Every hour, on main: where pull requests meet, the window says whether
    # they hold together.
    hourly)
        windows false
        exit
        ;;
    # Four times a day, and by hand.
    *)
        whole
        exit
        ;;
esac

# The modules of the window that changed, whether what every window stands on
# did, whether how it is built or checked did, and whether what it is built
# from did.
modules=()
wide=
built=
deps=false
while IFS= read -r file; do
    case "$file" in
        # How it is built, what it is built from and how it is checked.
        .github/* | action.yml | scripts/ci-* | scripts/web.sh | tools/* | deny.toml | rust-toolchain.toml) built=yes ;;
        Cargo.toml | Cargo.lock | crates/*/Cargo.toml) deps=true ;;
        # What every window is drawn through, and what every feature stands on.
        crates/app/src/app.rs | crates/app/src/main.rs) wide=yes ;;
        crates/app/src/theme.rs | crates/app/src/text.rs) wide=yes ;;
        crates/app/src/feature.rs | crates/app/src/states.rs) wide=yes ;;
        crates/app/src/bars.rs | crates/app/src/column.rs | crates/app/src/keys.rs) wide=yes ;;
        # The list of the modules: a line of it comes with the files of its
        # module, and those say what to check.
        crates/app/src/lib.rs) ;;
        # The list of the features: a line of it is checked by what holds for
        # all of them, and by the tests of the feature that comes with it.
        crates/app/src/features.rs) modules+=(bars feature keys) ;;
        crates/app/src/*)
            module=${file#crates/app/src/}
            module=${module%%/*}
            modules+=("${module%.rs}")
            ;;
    esac
done

if [ -n "$built" ]; then
    whole
    exit
fi

if [ -n "$wide" ]; then
    windows "$deps"
    exit
fi

# The lint, the tests of the workspace and the page, and nothing of the window.
narrow() {
    echo "full=false"
    echo "deps=$deps"
    echo "shards=$1"
    echo "of=$2"
    echo "filter=$3"
}

if [ ${#modules[@]} -eq 0 ]; then
    narrow "[]" 0 ""
    exit
fi

mapfile -t modules < <(printf '%s\n' "${modules[@]}" | sort -u)

# How many window tests those modules hold, counted where they are written.
tests=0
for module in "${modules[@]}"; do
    for path in "crates/app/src/$module.rs" "crates/app/src/$module"; do
        if [ -e "$path" ]; then
            # Finding none is an answer, not a failure.
            found=$({ grep -rh '#\[ignore' "$path" || true; } | wc -l)
            tests=$((tests + found))
        fi
    done
done

filter="^($(
    IFS='|'
    echo "${modules[*]}"
))::"

# Each takes some ten seconds. Past what two machines do in the time the page
# takes to build, the whole is as quick, and says more.
if [ "$tests" -gt 60 ]; then
    windows "$deps"
elif [ "$tests" -gt 25 ]; then
    narrow "[1,2]" 2 "$filter"
elif [ "$tests" -gt 0 ]; then
    narrow "[1]" 1 "$filter"
else
    narrow "[]" 0 ""
fi
