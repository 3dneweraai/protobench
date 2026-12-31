#!/usr/bin/env bash
# Opens the window of an installed `protobench`, waits until the system says it
# is on the screen, and takes a picture of the screen for a person to look at.
#
#     scripts/try-window.sh <protobench> <picture.png>
#
# It needs a screen: on Linux one that is not there will do, by xvfb-run, with
# xdotool and ImageMagick.
set -euo pipefail

command=$1
picture=$2
said=$(mktemp)

case $(uname -s) in
  MINGW* | MSYS*) on=windows ;;
  Darwin) on=macos ;;
  *) on=linux ;;
esac

# The names of the windows that are on the screen, one a line, as the system
# tells them.
windows() {
  case $on in
    linux) xdotool search --onlyvisible --name Protobench getwindowname 2> /dev/null || true ;;
    macos)
      swift - << 'SWIFT' 2> /dev/null || true
import CoreGraphics
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for one in all where (one[kCGWindowLayer as String] as? Int) == 0 {
  let size = one[kCGWindowBounds as String] as? [String: Any] ?? [:]
  print(one[kCGWindowOwnerName as String] ?? "", size["Width"] ?? 0, size["Height"] ?? 0)
}
SWIFT
      ;;
    windows)
      powershell.exe -NoProfile -Command \
        "Get-Process protobench -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | ForEach-Object MainWindowTitle" | tr -d '\r'
      ;;
  esac
}

"$command" example:crossing > "$said" 2>&1 &
window=$!
trap 'kill "$window" 2> /dev/null || true' EXIT

seen=
for _ in $(seq 40); do
  kill -0 "$window" 2> /dev/null || break
  seen=$(windows | grep -i protobench || true)
  if [ -n "$seen" ]; then break; fi
  sleep 1
done
# What is in it comes some frames after it.
sleep 8

case $on in
  linux) import -window root "$picture" || true ;;
  macos) screencapture -x "$picture" || true ;;
  windows)
    powershell.exe -NoProfile -Command "
      Add-Type -AssemblyName System.Windows.Forms, System.Drawing
      \$screen = [Windows.Forms.SystemInformation]::VirtualScreen
      \$to = New-Object Drawing.Bitmap \$screen.Width, \$screen.Height
      [Drawing.Graphics]::FromImage(\$to).CopyFromScreen(\$screen.Location, [Drawing.Point]::Empty, \$screen.Size)
      \$to.Save('$(cygpath -w "$picture")')" || true
    ;;
esac

sed 's/^/    /' "$said"
if ! kill -0 "$window" 2> /dev/null; then
  echo "FAILED: the program ended by itself" >&2
  exit 1
fi
[ -n "$seen" ] || { echo "FAILED: the system shows no window of it" >&2; exit 1; }
echo "On the screen: $seen"
[ -s "$picture" ] || echo "There is no picture of it: the system gave none."
