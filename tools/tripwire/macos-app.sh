#!/bin/bash
set -uo pipefail
out="${1:?usage: macos-app.sh FOLDER VERSION}"
version="${2:?usage: macos-app.sh FOLDER VERSION}"
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
sw_vers
echo "::: recorder"
node "$root/scripts/ci/tripwire.mjs" selftest | tail -n 1
library="$work/libtripwire.dylib"
node "$root/scripts/ci/tripwire.mjs" build --out "$library" || exit 1

echo "::: scenes"
clang++ -std=c++20 -fobjc-arc -O1 -g -fno-omit-frame-pointer -Wall -I"$root/tools/tripwire" -o "$work/macos-scenes" "$root/tools/tripwire/macos-scenes.mm" \
  -framework AppKit -framework CoreGraphics -framework IOKit -framework ServiceManagement || exit 1
mkdir "$work/scenes"
DYLD_INSERT_LIBRARIES="$library" ARDIA_TRIPWIRE_DIR="$work/scenes" "$work/macos-scenes" 2>&1 | tee "$out/scenes.txt"
echo "scenes exit=${PIPESTATUS[0]}"

echo "::: app"
curl -fsSL -o "$work/app.dmg" "https://github.com/ardia-browser/ardia/releases/download/v$version/Ardia-$version.dmg" || exit 1
mkdir "$work/mount" "$work/signed" "$work/scratch"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/mount" "$work/app.dmg" || exit 1
ditto "$work/mount/Ardia.app" "$work/signed/Ardia.app"
ditto "$work/mount/Ardia.app" "$work/scratch/Ardia.app"
hdiutil detach -quiet "$work/mount"
codesign -dv "$work/signed/Ardia.app" 2>&1 | grep -E 'flags|TeamIdentifier'
codesign --force --sign - --entitlements "$root/crates/ardia-app/resources/Ardia.entitlements" "$work/scratch/Ardia.app"
codesign -dv "$work/scratch/Ardia.app" 2>&1 | grep -E 'flags|TeamIdentifier'

try_app() {
  local kind=$1 data="$HOME/f6-$1" name
  name=$(defaults read "$work/$kind/Ardia.app/Contents/Info" CFBundleExecutable)
  mkdir -p "$data" "$work/rec-$kind"
  env ARDIA_BACKGROUND=1 ARDIA_DATA_DIR="$data" DYLD_INSERT_LIBRARIES="$library" ARDIA_TRIPWIRE_DIR="$work/rec-$kind" \
    "$work/$kind/Ardia.app/Contents/MacOS/$name" >"$out/$kind.log" 2>&1 &
  local pid=$!
  for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
  if kill -0 "$pid" 2>/dev/null; then echo "$kind: running after 40 s"; else wait "$pid"; echo "$kind: ended early, status $?"; fi
  echo "$kind: recordings: $(find "$work/rec-$kind" -name '*.tripwire' | wc -l | tr -d ' ')"
  if [ -n "$(find "$work/rec-$kind" -name '*.tripwire')" ]; then
    node "$root/scripts/ci/tripwire.mjs" report --out "$work/rec-$kind" --top 40 --json "$out/$kind.jsonl" 2>&1 | cut -c1-600 | tee "$out/$kind.txt"
  fi
  kill "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
}
try_app signed
try_app scratch
rm -rf "$work"
exit 0
