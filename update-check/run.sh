#!/usr/bin/env bash
set -euo pipefail
export ARDIA_ARCH=arm64
root="$PWD"
work="$(cd "$(mktemp -d "${RUNNER_TEMP:-/tmp}/update-check.XXXXXX")" && pwd -P)"
say() { echo "CHECK $(date -u +%H:%M:%S) $*"; }
die() { say "FAIL $*"; exit 1; }
min_macos="$(sed -n 's/^ARDIA_MIN_MACOS=//p' version.env)"
from=0.2.98 from_build=29800 to=0.2.99 to_build=29900
id=com.ardia.browser.updatecheck
plist() { /usr/libexec/PlistBuddy -c "Print :$2" "$1/Contents/Info.plist"; }

say "building the release app at $(git rev-parse HEAD~0)"
mkdir -p "$work/dist"
framework="$(scripts/build-gpui-macos.sh --release --print-framework | tail -1)"
[ -d "$framework" ] || die "no engine: $framework"
scripts/release/gpui-archive.sh "$work/dist" "$framework" "$root/target" "$to" "$to_build" stable "$min_macos"
built="$work/dist/Ardia.xcarchive/Products/Applications/Ardia.app"
[ -d "$built" ] || die "no app was built"
say "built $(plist "$built" CFBundleShortVersionString), $(lipo -archs "$built/Contents/MacOS/Ardia"), opt-level s, thin LTO"

. "$root/.agents/skills/release/scripts/lib/harness.sh"
key="$(test_signing_key "$work")"
swiftc -O .agents/skills/release/scripts/quit.swift -o "$work/quit"
mkdir -p "$work/new" "$work/feed"
ditto "$built" "$work/new/Ardia.app"
retag "$work/new/Ardia.app" "$id" "$key" -
ditto -c -k --keepParent "$work/new/Ardia.app" "$work/feed/Ardia-$to.zip"
signature="$("$work/ed25519" sign "$work/feed/Ardia-$to.zip" "$work/key")"
python3 -I -u update-check/serve.py "$work/feed" "$work/requests.log" > "$work/port" &
server=$!
trap 'kill $server 2>/dev/null || true' EXIT
for _ in $(seq 50); do [ -s "$work/port" ] && break; sleep 0.2; done
port="$(cat "$work/port")"
cat > "$work/feed/appcast.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"><channel><title>Ardia</title>
<item><title>$to</title><pubDate>$(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')</pubDate><sparkle:version>$to_build</sparkle:version><sparkle:shortVersionString>$to</sparkle:shortVersionString><sparkle:minimumSystemVersion>$min_macos</sparkle:minimumSystemVersion>
<enclosure url="http://127.0.0.1:$port/Ardia-$to.zip" length="$(stat -f %z "$work/feed/Ardia-$to.zip")" type="application/octet-stream" sparkle:edSignature="$signature"/></item>
</channel></rss>
XML
mtree -c -k type,mode,link,size,sha256digest -p "$work/new/Ardia.app" > "$work/new.mtree"

launch() {
  open -n -g -a "$1" --stdout "$3" --stderr "$3" --env ARDIA_BACKGROUND=1 --env ARDIA_DATA_DIR="$2" --env ARDIA_LOG=info \
    --env ARDIA_UPDATE_FEED="http://127.0.0.1:$port/appcast.xml" --args --no-onboarding --use-mock-keychain --password-store=basic
}
wait_for() {
  local end=$((SECONDS + $3))
  until grep -q "$1" "$2" 2>/dev/null; do [ "$SECONDS" -lt "$end" ] || return 1; sleep 0.5; done
}
stop() {
  local pid
  pid="$(pgrep -f "^$1/Contents/MacOS/Ardia" | head -1 || true)"
  [ -n "$pid" ] || return 1
  "$work/quit" "$pid" >/dev/null || true
  for _ in $(seq 60); do kill -0 "$pid" 2>/dev/null || return 0; sleep 0.5; done
  return 1
}
show() { grep -E "updater|Sparkle|panick" "$1" | cut -c1-220 | sed 's/^/      app: /' | head -40 || true; }

failed=0
for round in 1 2 3; do
  dir="$work/r$round" app="$work/r$round/Ardia.app" log="$work/r$round/app.log"
  mkdir -p "$dir"
  defaults delete "$id" >/dev/null 2>&1 || true
  : > "$work/requests.log"
  ditto "$built" "$app"
  /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $from" -c "Set :CFBundleVersion $from_build" "$app/Contents/Info.plist"
  retag "$app" "$id" "$key" -
  began=$SECONDS
  launch "$app" "$dir/d" "$log"
  if ! wait_for "Sparkle started on" "$log" 90; then say "round $round FAIL the updater didn't start"; tail -30 "$log"; failed=1; stop "$app" || true; continue; fi
  say "round $round: updater started after $((SECONDS - began)) s"
  if ! wait_for "update $to is ready to install" "$log" 180; then say "round $round FAIL the update wasn't found and downloaded"; show "$log"; cat "$work/requests.log"; failed=1; stop "$app" || true; continue; fi
  grep -q "GET /appcast.xml" "$work/requests.log" && grep -q "GET /Ardia-$to.zip" "$work/requests.log" || { say "round $round FAIL the feed or zip wasn't fetched"; failed=1; }
  say "round $round: $to found, downloaded and ready after $((SECONDS - began)) s"
  stop "$app" || { say "round $round FAIL the app didn't quit"; failed=1; continue; }
  end=$((SECONDS + 90))
  until [ "$(plist "$app" CFBundleVersion 2>/dev/null)" = "$to_build" ] || [ "$SECONDS" -ge "$end" ]; do sleep 0.5; done
  sleep 2
  now="$(plist "$app" CFBundleVersion 2>/dev/null || echo none)"
  differences="$(mtree -p "$app" -f "$work/new.mtree" 2>&1 | head -5 || true)"
  if [ "$now" = "$to_build" ] && [ -z "$differences" ] && codesign --verify --deep --strict "$app"; then
    say "round $round PASS installed on quit: build $from_build became $now, identical to the new app, signature valid"
  else
    say "round $round FAIL installed build is $now; differences: ${differences:-none}"; show "$log"; failed=1; continue
  fi
  if launch "$app" "$dir/d" "$dir/after.log" && wait_for "Sparkle started on" "$dir/after.log" 90; then
    say "round $round PASS the updated app opens and its updater starts"
  else
    say "round $round FAIL the updated app or its updater didn't start"; tail -20 "$dir/after.log"; failed=1
  fi
  stop "$app" || true
  show "$log"
done
[ "$failed" = 0 ] && say "ALL PASS" || say "SOME FAILED"
exit "$failed"
