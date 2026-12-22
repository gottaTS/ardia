#!/bin/bash
set -uo pipefail
out=$PWD/target/tripwire-probe
mkdir -p "$out"
exec > >(tee "$out/log.txt") 2>&1
step() { echo "::: $1 at ${SECONDS}s"; }
step selftest
node scripts/ci/tripwire.mjs selftest; echo "selftest=$?"
step packages
sudo scripts/linux/apt-install.sh xvfb xauth xcompmgr ffmpeg xz-utils zstd libwayland-client0 dbus dbus-x11 gnome-keyring mesa-vulkan-drivers libgtk-3-0t64 libnss3 libgbm1 libasound2t64 libvulkan1 libxcb-xkb1 libxkbcommon-x11-0 libwayland-client0 libwayland-cursor0 libwayland-egl1 binutils strace >"$out/apt.txt" 2>&1; echo "apt=$?"
sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0
work=$(mktemp -d)
base=https://github.com/ardia-browser/ardia/releases/download
version=0.2.53-nightly.5
step downloads
curl -fsSL -o "$work/app.tar.xz" "$base/v$version/Ardia-$version-linux-x64.tar.xz"
curl -fsSL -o "$work/appsym.tar.xz" "$base/v$version/Ardia-$version-linux-x64-symbols.tar.xz"
mkdir -p "$work/app" "$work/sym/app"
tar -xJf "$work/app.tar.xz" -C "$work/app"
tar -xJf "$work/appsym.tar.xz" -C "$work/sym/app"
browser=$(find "$work/app" -path '*lib/ardia/ardia' -type f | awk 'NR==1')
id=$(readelf -n "$browser" | awk '/Build ID/ {print $3; exit}')
echo "browser=$browser id=$id"
readelf -SW "$browser" | grep -E 'eh_frame|gcc_except|symtab'
for tag in "$@"; do
  mkdir -p "$work/sym/$tag"
  curl -fsSL -o "$work/e.tar.xz" "$base/$tag/ArdiaCore-${tag#engine-}-linux-x64-symbols.tar.xz" || { echo "no symbols for $tag"; continue; }
  tar -xJf "$work/e.tar.xz" -C "$work/sym/$tag"
  if [ -n "$(find "$work/sym/$tag" -path "*.build-id/${id:0:2}/${id:2}.debug")" ]; then echo "engine symbols: $tag"; break; fi
  echo "$tag is another engine"; rm -rf "${work:?}/sym/$tag"
done
symbols=()
for one in "$work"/sym/*; do symbols+=(--symbols "$one"); done
root=$(dirname "$(dirname "$(dirname "$browser")")")
for pass in 1 2; do
  step "smoke $pass"
  timeout -k 30 600 node scripts/ci/tripwire.mjs run --out "$work/rec$pass" --program ardia -- scripts/linux/keyring-session node scripts/linux/smoke-gpui.mjs --app "$root" --out "$out/smoke$pass" --no-sandbox --no-features
  echo "smoke$pass=$?"
  ls -las "$work/rec$pass"
  step "report $pass"
  node scripts/ci/tripwire.mjs report --out "$work/rec$pass" "${symbols[@]}" --program ardia --json "$out/app$pass.jsonl" --top 25; echo "report$pass=$?"
done
rm -rf "$out"/smoke*/scratch-data
step tests
archive=$(find "${AGENT_DOWNLOADS:-/none}" -maxdepth 2 -name gpui-linux-tests -type d | awk 'NR==1')
if [ -n "$archive" ]; then
  python3 -I -c 'import json,sys; m=json.load(open(sys.argv[1])); print(m["root"]); print(m["packages"], m["harnesses"])' "$archive/manifest.json"
  build_root=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["root"])' "$archive/manifest.json")
  if [ ! -e "$build_root" ]; then sudo mkdir -p "$(dirname "$build_root")"; sudo ln -s "$PWD" "$build_root"; fi
fi
step done
exit 0
