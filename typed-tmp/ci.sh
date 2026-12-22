#!/usr/bin/env bash
set -euo pipefail
root=$PWD kit=$(cd "$(dirname "$0")" && pwd) work=$HOME/typed out=$PWD/target/typed-check
mkdir -p "$work/kit" "$work/app" "$out"; cp "$kit"/* "$work/kit/"
(sudo apt-get update -qq; sudo apt-get install -y -qq --no-install-recommends xvfb xdotool) >"$work/apt.log" 2>&1 || { tail -20 "$work/apt.log"; exit 1; }
if [ -n "${ENGINE_RUN:-}" ]; then
  got=$AGENT_DOWNLOADS/$ENGINE_RUN/engine-dev-linux-x64
  (cd "$got" && for sums in SHA256SUMS *.sha256; do [ ! -f "$sums" ] || sha256sum -c --quiet "$sums"; done)
  archive=$(find "$got" -name '*.tar.xz' ! -name '*-symbols.*' ! -name '*-source.*')
  [ "$(echo "$archive" | wc -l)" = 1 ] && [ -n "$archive" ] || { echo "expected one engine archive, found: $archive"; exit 1; }
  mkdir -p "$work/engine"; tar -xJf "$archive" -C "$work/engine"
  engine=$work/engine; [ -f "$engine/manifest.json" ] || engine=$(dirname "$(find "$work/engine" -name manifest.json | head -1)")
  app_lib=$(ARDIA_RELEASE_VERSION="$NIGHTLY" scripts/linux/build-gpui.sh app-lib --cpu x64 --native --target-dir "$root/target/typed-lib" 2>"$work/app-lib.log" | tail -1) || { tail -40 "$work/app-lib.log"; exit 1; }
  scripts/linux/release.sh "$NIGHTLY" --cpu x64 --engine "$engine" --app-lib "$app_lib" --ci-lane tar --skip-smoke --allow-dirty --out "$work/package" >"$work/package.log" 2>&1 || { tail -40 "$work/package.log"; exit 1; }
  tar -xJf "$(find "$work/package" -name "Ardia-$NIGHTLY-linux-x64.tar.xz")" -C "$work/app"
  echo "engine: Engine CI run $ENGINE_RUN, key $(cat "$got/engine-key")"
else
  name=Ardia-$NIGHTLY-linux-x64.tar.xz
  from=https://github.com/ardia-browser/ardia/releases/download/v$NIGHTLY
  curl -fsSL --retry 3 -o "$work/$name" "$from/$name"; curl -fsSL --retry 3 -o "$work/$name.sha256" "$from/$name.sha256"
  [ "$(cut -d' ' -f1 "$work/$name.sha256")" = "$(sha256sum "$work/$name" | cut -d' ' -f1)" ] || { echo "$name doesn't match its checksum"; exit 1; }
  tar -xJf "$work/$name" -C "$work/app"
  echo "engine: the published v$NIGHTLY package"
fi
sudo sysctl -qw kernel.apparmor_restrict_unprivileged_userns=0 || true
rc=0; timeout 600 python3 "$work/kit/check.py" "$work/app" "$out" 2>&1 | tee "$out/result.txt" || rc=$?
exit 0
