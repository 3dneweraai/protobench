#!/usr/bin/env bash
# What `ci-scope.sh` answers, asked with changes of each kind.
set -euo pipefail
cd "$(dirname "$0")/.."

failed=0

# says <what it is> <event> <a line the answer must have> <files...>
says() {
    local what=$1 event=$2 line=$3
    shift 3
    local answer
    answer=$(printf '%s\n' "$@" | scripts/ci-scope.sh "$event")
    if ! grep -qxF -- "$line" <<<"$answer"; then
        echo "FAILED: $what: no line \`$line\` in"
        echo "$answer" | sed 's/^/    /'
        failed=1
    fi
}

says "what reaches main was checked for its window as a pull request" push "shards=[]" crates/app/src/shelf.rs
says "what reaches main is not everything" push "full=false" crates/app/src/shelf.rs
says "main has every window test once an hour" hourly "shards=[1,2,3,4,5,6]"
says "the hour is not everything" hourly "full=false"
says "what reaches main was checked for what it is built from as a pull request" push "deps=false" Cargo.lock
says "the clock asks for everything" schedule "full=true"
says "what is asked by hand is everything" workflow_dispatch "full=true" README.md
says "a module of the window brings its own window tests" pull_request "filter=^(shelf)::" crates/app/src/shelf.rs
says "a module of the window is not the whole" pull_request "full=false" crates/app/src/shelf.rs
says "a file inside a module is of that module" pull_request "filter=^(palette)::" crates/app/src/palette/places.rs crates/app/src/palette.rs
says "two modules are both asked for, each once" pull_request "filter=^(select|shelf)::" crates/app/src/shelf.rs crates/app/src/select.rs crates/app/src/shelf.rs
says "another crate has no window test of its own" pull_request "shards=[]" crates/project/src/paths.rs
says "another crate is not the whole" pull_request "full=false" crates/project/src/paths.rs
says "documents ask for no window" pull_request "of=0" README.md docs/mcp.md
says "a file that is gone asks for no window" pull_request "shards=[]" crates/app/src/no_such_module_was_ever_here.rs
says "the bars are what every window has" pull_request "shards=[1,2,3,4,5,6]" crates/app/src/shelf.rs crates/app/src/bars.rs
says "every window test is not everything" pull_request "full=false" crates/app/src/shelf.rs crates/app/src/bars.rs
says "a new feature is not every window" pull_request "of=1" crates/app/src/features.rs crates/app/src/sound.rs
says "the list of the features is checked by what holds for all of them" pull_request "filter=^(bars|feature|keys|sound)::" crates/app/src/features.rs crates/app/src/sound.rs
says "the inspector is a module as any other" pull_request "filter=^(panels)::" crates/app/src/panels.rs
says "the trail is a module as any other" pull_request "filter=^(trail)::" crates/app/src/trail.rs
says "what every feature stands on is every window test" pull_request "shards=[1,2,3,4,5,6]" crates/app/src/column.rs
says "the keys are every window test" pull_request "shards=[1,2,3,4,5,6]" crates/app/src/keys.rs
says "a browser test asks for no window" pull_request "shards=[]" scripts/web-tests/bench.mjs docs/tools/run.md
says "the window itself has every window test" pull_request "shards=[1,2,3,4,5,6]" crates/app/src/app.rs
says "the window itself has no dependency to check" pull_request "deps=false" crates/app/src/app.rs
says "what it is built from has its licenses and its oldest compiler checked" pull_request "deps=true" Cargo.lock
says "what it is built from is not the whole" pull_request "full=false" Cargo.lock Cargo.toml
says "a crate's own dependencies bring no window" pull_request "shards=[]" crates/project/Cargo.toml
says "a new dependency of the window brings only its module's window tests" pull_request "filter=^(shelf)::" crates/app/Cargo.toml crates/app/src/shelf.rs
says "a change of files alone has no dependency to check" pull_request "deps=false" crates/app/src/shelf.rs
says "the list of the modules is checked by the module it names" pull_request "filter=^(shelf)::" crates/app/src/lib.rs crates/app/src/shelf.rs
says "the list of the modules alone asks for no window" pull_request "shards=[]" crates/app/src/lib.rs
says "everything checks what it is built from too" schedule "deps=true" README.md
says "how it is checked is everything" pull_request "full=true" .github/workflows/ci.yml
says "the action others use is everything" pull_request "full=true" action.yml
says "the scope itself is everything" pull_request "full=true" scripts/ci-scope.sh
says "many window tests are every window test" pull_request "shards=[1,2,3,4,5,6]" crates/app/src/mcp/mod.rs crates/app/src/sketches.rs crates/app/src/palette.rs crates/app/src/shelf.rs crates/app/src/select.rs crates/app/src/scope.rs crates/app/src/sharing.rs crates/app/src/projects.rs crates/app/src/kept.rs
says "many window tests are not everything" pull_request "full=false" crates/app/src/mcp/mod.rs crates/app/src/sketches.rs crates/app/src/palette.rs crates/app/src/shelf.rs crates/app/src/select.rs crates/app/src/scope.rs crates/app/src/sharing.rs crates/app/src/projects.rs crates/app/src/kept.rs
says "nothing changed asks for nothing of the window" pull_request "shards=[]"

[ "$failed" = 0 ] && echo "ci-scope: every answer is as expected"
exit "$failed"
