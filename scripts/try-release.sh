#!/usr/bin/env bash
# Installs a release as a person does, on a computer that never had it, and
# uses what was installed from end to end.
#
#     scripts/try-release.sh <folder of the release>   # one that is not out yet
#     scripts/try-release.sh published                 # the one that is out
#
# The folder is served from this computer in the place of GitHub, and the lines
# that install are the ones the README has. It runs on Linux, macOS and Windows
# (in the Bash of Git), changes the account it runs in, and so is for a machine
# that is thrown away after: .github/workflows/release.yml.
#
#     TRY_SERVED=http://127.0.0.1:8765   The folder is served there already.
#     TRY_LACKS="libasound.so.2"         A library this computer lacks: it is to
#                                        be said, and TRY_THEN is run to get it.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
given=${1:?a folder, or published}
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$here/Cargo.toml" | head -1)
work=$(mktemp -d)
said=$work/said.txt
server=
waits=
trap 'for id in $server $waits; do kill "$id" 2>/dev/null || true; done' EXIT

case $(uname -s) in
  MINGW* | MSYS*) on=windows ;;
  Darwin) on=macos ;;
  *) on=linux ;;
esac

step() { printf '\n== %s\n' "$*"; }
fail() {
  echo "FAILED: $*" >&2
  exit 1
}
# Runs something, shows and keeps what it said, and wants it to end so.
ends() {
  local wanted=$1 ended=0
  shift
  "$@" > "$said" 2>&1 < /dev/null || ended=$?
  tr -d '\r' < "$said" | sed 's/^/    /'
  [ "$ended" = "$wanted" ] || fail "$* ended with $ended, and not $wanted"
}
# PowerShell folds an error where the line ends, with a bar before each line and
# colours in it: what is compared has none of that, and no spaces.
flat() { sed $'s/\x1b\\[[0-9;]*m//g' | tr -d ' |\r\n\t'; }
says() { flat < "$said" | grep -qF -- "$(printf '%s' "$1" | flat)" || fail "it does not say: $1"; }
sum() { if command -v sha256sum > /dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1; }

if [ "$on" = windows ]; then
  folder=$(cygpath "$LOCALAPPDATA")/Programs/protobench
  command=$folder/protobench.exe
  package=protobench-x86_64-pc-windows-msvc.zip
  shell=${TRY_POWERSHELL:-powershell.exe}
  # With `compiler` it gets one too, as it does when nothing is said.
  install() {
    if [ "$1" = compiler ]; then unset PROTOBENCH_NO_COMPILER; else export PROTOBENCH_NO_COMPILER=1; fi
    "$shell" -NoProfile -Command "irm $releases/latest/download/install.ps1 | iex"
  }
else
  folder=$HOME/.local/bin
  command=$folder/protobench
  case $on-$(uname -m) in
    linux-*) package=protobench-x86_64-unknown-linux-gnu.tar.gz ;;
    macos-arm64) package=protobench-aarch64-apple-darwin.tar.gz ;;
    macos-*) package=protobench-x86_64-apple-darwin.tar.gz ;;
  esac
  install() {
    if [ "$1" = compiler ]; then set --; else set -- --no-compiler; fi
    curl -fsSL "$releases/latest/download/install.sh" | sh -s -- "$@"
  }
fi

step "This computer has none of it"
uname -a
for name in protobench avr-gcc arduino-cli; do
  if command -v "$name"; then fail "$name is here already"; fi
done
[ ! -e "$folder/protobench" ] && [ ! -e "$command" ] || fail "$folder has one already"

if [ "$given" = published ]; then
  releases=https://github.com/3dneweraai/protobench/releases
else
  given=$(cd "$given" && pwd)
  releases=${TRY_SERVED:-}
  if [ -z "$releases" ]; then
    python=$(command -v python3 || command -v python)
    mkdir -p "$work/site/latest" "$work/site/download"
    cp -r "$given" "$work/site/latest/download"
    cp -r "$given" "$work/site/download/v$version"
    # One whose package is not what its checksums say.
    mkdir -p "$work/site/other/latest"
    cp -r "$given" "$work/site/other/latest/download"
    printf 'x' >> "$work/site/other/latest/download/$package"
    port=8765
    "$python" -m http.server "$port" --bind 127.0.0.1 --directory "$work/site" > "$work/server.txt" 2>&1 &
    server=$!
    releases=http://127.0.0.1:$port
    for _ in $(seq 50); do
      if curl -fs "$releases/latest/download/SHA256SUMS" > /dev/null; then break; fi
      sleep 0.2
    done
  fi
  export PROTOBENCH_RELEASES=$releases
fi

if [ -n "${TRY_LACKS:-}" ]; then
  step "Without $TRY_LACKS it says so, and leaves nothing"
  ends 1 install none
  says "$TRY_LACKS"
  says "nothing was changed"
  [ -z "$(ls -A "$folder")" ] || fail "something was left in $folder"
  step "With what it said to install"
  sh -c "$TRY_THEN" > "$work/then.txt" 2>&1 || { cat "$work/then.txt"; fail "$TRY_THEN"; }
fi

step "Installed, with the compiler left for later"
ends 0 install none
says "Installed protobench $version in "
says "Firmware: NOT READY."
ends 0 "$command" --version
says "protobench $version"
cp "$command" "$work/first"

step "The doctor says what is missing"
ends 1 "$command" doctor
says "Firmware: NOT READY."
says "protobench doctor --fix"

step "And mends it"
ends 0 "$command" doctor --fix
says "Firmware: ready. Protobench's own avr-gcc"

step "A project, from its source to its scenarios"
project="$work/My projects/a blink, piscando"
mkdir -p "$project"
cp -r "$here/examples/blink/." "$project/"
rm "$project/blink.hex"
ends 0 "$command" build "$project"
[ -s "$project/blink.hex" ] || fail "no program was made"
ends 0 "$command" check "$project"
ends 0 "$command" test "$project"
says "2 passed, 0 failed."
ends 0 "$command" run "$project" --for 1s

step "Installed again, over an older one that is running"
# It waits for what an assistant says, and nothing is said.
sleep 120 2> /dev/null | "$command" mcp > /dev/null 2>&1 &
waits=$!
sleep 1
kill -0 "$waits" || fail "the server did not stay"
ends 0 install compiler
says "Installed protobench $version in "
says "There is a compiler here already: nothing to get."
says "Firmware: ready."
kill -0 "$waits" || fail "the one that was running stopped"
kill "$waits"
# Until it is gone, and not until what it was listening to is too.
for _ in $(seq 50); do
  if ! kill -0 "$waits" 2> /dev/null; then break; fi
  sleep 0.1
done
waits=
# An older one, by what is in it.
printf 'older' >> "$command"
ends 0 install none
[ "$(sum "$command")" = "$(sum "$work/first")" ] || fail "the older one is still there"
found=$(find "$folder" -type f -name 'protobench*' | wc -l | tr -d ' ')
[ "$found" = 1 ] || { ls -l "$folder"; fail "more than the command was left in $folder"; }

if [ "$given" != published ] && [ -z "${TRY_SERVED:-}" ]; then
  step "A package that is not the one published is refused"
  whole=$releases
  releases=$whole/other
  export PROTOBENCH_RELEASES=$releases
  ends 1 install none
  says "is not the file that was published"
  says "Nothing was installed."
  [ "$(sum "$command")" = "$(sum "$work/first")" ] || fail "the command was touched"
  releases=$whole
  export PROTOBENCH_RELEASES=$releases

  step "One release by its name"
  PROTOBENCH_VERSION=v$version ends 0 install none
  says "/download/v$version/$package"
fi

step "What the system thinks of a program that nobody signed"
case $on in
  macos)
    sw_vers
    codesign -dv "$command" 2>&1 | sed 's/^/    /' || true
    if xattr "$command" | grep quarantine; then fail "what the script installs is in quarantine"; fi
    echo "    the script leaves it with no mark of quarantine"
    spctl --status 2>&1 | sed 's/^/    /' || true
    spctl --assess --type execute -v "$command" 2>&1 | sed 's/^/    /' || true
    ;;
  windows)
    "$shell" -NoProfile -Command "
      [Environment]::OSVersion.VersionString
      (Get-AuthenticodeSignature '$(cygpath -w "$command")').Status
      if (Get-Item '$(cygpath -w "$command")' -Stream Zone.Identifier -ErrorAction SilentlyContinue) { 'MARKED' } else { 'the script leaves it with no mark of the web' }
      if ([Environment]::GetEnvironmentVariable('Path', 'User') -split ';' -contains '$(cygpath -w "$folder")') { 'on the PATH of the person' } else { 'NOT ON PATH' }
    " | tee "$said"
    if grep -q 'MARKED\|NOT ON PATH' "$said"; then fail "see above"; fi
    ;;
  linux)
    ldd "$command" | sed 's/^/    /'
    ;;
esac

step "All of it passed on $on, $(uname -m)"
