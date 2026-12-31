#!/bin/sh
# Installs the `protobench` command on Linux and macOS, with no password
# asked for:
#
#     curl -fsSL https://github.com/3dneweraai/protobench/releases/latest/download/install.sh | sh
#
# It fetches the newest release for this computer, checks it against the
# checksums published with it, puts `protobench` in ~/.local/bin, and gets a
# compiler for firmware if there is none here (`protobench doctor --fix`).
#
#     --no-compiler             Leaves the compiler for later.
#     PROTOBENCH_VERSION=v0.1.0 Installs that release, and not the newest.
#     PROTOBENCH_INSTALL_DIR=…  Puts the command in that folder.
#     PROTOBENCH_RELEASES=…     Fetches from another address than GitHub's.
#
# The checksum tells that what arrived is what was published. It does not
# tell who published it: that is whoever can publish a release there.
set -eu

releases=${PROTOBENCH_RELEASES:-https://github.com/3dneweraai/protobench/releases}
version=${PROTOBENCH_VERSION:-latest}
source=https://github.com/3dneweraai/protobench

fail() {
  echo "install: $*" >&2
  exit 1
}

# Which of the releases is for this computer.
target() {
  system=$(uname -s)
  chip=$(uname -m)
  case $system in
    Linux)
      case $chip in
        x86_64 | amd64) echo x86_64-unknown-linux-gnu ;;
        *) return 1 ;;
      esac
      ;;
    Darwin)
      # A shell run by Rosetta says the chip is Intel's when it is not.
      if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ]; then
        chip=arm64
      fi
      case $chip in
        arm64 | aarch64) echo aarch64-apple-darwin ;;
        x86_64) echo x86_64-apple-darwin ;;
        *) return 1 ;;
      esac
      ;;
    *) return 1 ;;
  esac
}

# fetch <address> <file>
fetch() {
  # Over the network, by HTTPS and nothing else.
  case $1 in
    https://*) secure="--proto =https --tlsv1.2" ;;
    *) secure= ;;
  esac
  if command -v curl >/dev/null 2>&1; then
    # shellcheck disable=SC2086 # Two options, or none.
    curl -fsSL $secure -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$2" "$1"
  else
    fail "curl or wget is needed to fetch $1"
  fi
}

# The SHA-256 of a file.
sum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "sha256sum or shasum is needed to check what was fetched"
  fi
}

# What is said when the program does not start here, by what the system said.
cannot_start() {
  echo "protobench does not start on this computer, and nothing was changed on it. It says:"
  echo "    ${1:-nothing at all}"
  case $1 in
    *libasound.so.2*)
      echo "The library that plays sound is not here. Install it, and run this again:"
      echo "    Debian, Ubuntu, Mint: sudo apt install libasound2t64   (libasound2 on older ones)"
      echo "    Fedora:               sudo dnf install alsa-lib"
      echo "    Arch:                 sudo pacman -S alsa-lib"
      ;;
    *GLIBC_*)
      echo "It needs glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36 or later."
      echo "With Rust installed, build it here: cargo install --locked --git $source protobench"
      ;;
    *)
      echo "It is built for Linux with glibc 2.35 or newer, and for macOS 11 or newer."
      echo "With Rust installed, build it here: cargo install --locked --git $source protobench"
      ;;
  esac
}

main() {
  compiler=yes
  for option in "$@"; do
    case $option in
      --no-compiler) compiler=no ;;
      *) fail "no option called $option" ;;
    esac
  done

  target=$(target) || fail "there is no release for this computer ($(uname -s) $(uname -m)).
With Rust installed, build it: cargo install --locked --git $source protobench"
  file=protobench-$target.tar.gz
  if [ "$version" = latest ]; then
    from=$releases/latest/download
  else
    from=$releases/download/$version
  fi
  folder=${PROTOBENCH_INSTALL_DIR:-$HOME/.local/bin}

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' INT TERM

  echo "Fetching $from/$file"
  fetch "$from/$file" "$work/$file" || fail "$from/$file could not be fetched"
  fetch "$from/SHA256SUMS" "$work/SHA256SUMS" || fail "$from/SHA256SUMS could not be fetched"

  expected=$(awk -v file="$file" '$2 == file || $2 == "*" file { print $1 }' "$work/SHA256SUMS")
  [ -n "$expected" ] || fail "SHA256SUMS does not have $file in it"
  got=$(sum "$work/$file")
  [ "$got" = "$expected" ] || fail "$file is not the file that was published:
its SHA-256 is $got, and not $expected. Nothing was installed."

  tar -xzf "$work/$file" -C "$work"
  mkdir -p "$folder"
  # Written beside the one that is there, seen to start, and only then moved
  # over it: one that runs is not written into, and one that works is not lost
  # to one that does not.
  new=$folder/protobench.new
  cp "$work/protobench-$target/protobench" "$new"
  chmod 755 "$new"
  if ! said=$("$new" --version 2>"$work/why"); then
    why=$(cat "$work/why")
    rm -f "$new"
    fail "$(cannot_start "$why")"
  fi
  mv -f "$new" "$folder/protobench"
  echo "Installed $said in $folder"

  case :$PATH: in
    *:$folder:*) call=protobench ;;
    *)
      call=$folder/protobench
      echo
      echo "$folder is not on your PATH. To call it by its name, add this line to"
      echo "the file your shell reads when it starts (~/.profile, ~/.bashrc or ~/.zshrc),"
      echo "and open a new terminal:"
      echo "    export PATH=\"$folder:\$PATH\""
      ;;
  esac

  echo
  if [ "$compiler" = yes ]; then
    "$folder/protobench" doctor --fix || true
  else
    "$folder/protobench" doctor || true
  fi

  if [ "$call" != protobench ]; then
    echo
    echo "Until $folder is on your PATH, give the assistant the whole of it:"
    echo "    claude mcp add protobench -- $call mcp"
  fi
  echo
  echo "To open the window: $call"
}

# Called at the end, so that a script that arrived in part does nothing.
main "$@"
