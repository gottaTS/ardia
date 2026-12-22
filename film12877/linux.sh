#!/bin/bash
set -euo pipefail
out="$PWD/target/film12877-linux"; work="$RUNNER_TEMP/film"; mkdir -p "$out" "$work"
exec > >(tee "$out/build.log") 2>&1
trap 'code=$?; [ $code = 0 ] || echo "SCRIPT FAILED with $code near line $LINENO"; sleep 1; exit 0' EXIT
v=0.2.53-nightly.5
sudo apt-get update -qq
sudo apt-get install -y -qq --no-install-recommends fonts-dejavu-core xdotool wmctrl openbox xvfb xauth ffmpeg curl zstd xz-utils openssl binutils mold unzip mesa-vulkan-drivers libvulkan1 libnss3 libnspr4 libatk1.0-0t64 libatk-bridge2.0-0t64 libatspi2.0-0t64 libcups2t64 libgbm1 libasound2t64 libgtk-3-0t64 libsecret-1-0 libxtst6 dbus-x11 desktop-file-utils >/dev/null
sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0 || true
curl -fsSL --retry 3 -o "$work/before.tar.xz" "https://github.com/ardia-browser/ardia/releases/download/v$v/Ardia-$v-linux-x64.tar.xz" &
fetch=$!
mkdir -p "$work/b"
if [ -z "${REHEARSE:-}" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
  printf '%s\t%s\t%s\n' 32bb3e952b94e89cb080de22e4b51c2c8775c552 engine-32bb3e952b94 67252f7da6a9987fe2785a9c6ce8c1a9220943b06956400b3f96fcc46d5ccc75 >> packages/ardiacore/prebuilt-engines-linux.tsv
  engine=$(scripts/linux/fetch-engine.sh --cpu x64 | tail -1)
  echo "engine: $engine"
  lib=$(CARGO_INCREMENTAL=0 scripts/linux/build-gpui.sh app-lib --native --cpu x64 --profile ci-package | tail -1)
  python3 scripts/linux/package.py --out "$engine" --app-lib "$lib" --stage-only "$work/a/ardia" --allow-host-glibc --version "$(sed -n 's/^ARDIA_VERSION=//p' version.env)"
  after=$(find "$work/a" -path '*/bin/ardia' | head -1 || true)
  echo "after: $after"
fi
wait $fetch
tar -xJf "$work/before.tar.xz" -C "$work/b"
rc=0
film() {
  xvfb-run -a -s "-screen 0 1600x900x24" bash -c 'openbox & sleep 1; node film12877/film.mjs "$1" "$2" "$3"' film "$1" "$2" "$out/$2" || { echo "film $2 failed"; rc=1; }
}
film "$work/b/ardia/bin/ardia" before
[ -n "${REHEARSE:-}" ] || film "$after" after
join_films() {
  cd "$out" || return
  for s in before after; do [ -s "$s/film-$s-captioned.mp4" ] || cp "$s/film-$s.mp4" "$s/film-$s-captioned.mp4" || return; done
  if true; then
    ffmpeg -v error -y -i before/film-before-captioned.mp4 -i after/film-after-captioned.mp4 -filter_complex '[0:v][1:v]concat=n=2:v=1[v]' -map '[v]' -c:v libx264 -preset veryfast -crf 22 -pix_fmt yuv420p -movflags +faststart linux-before-after.mp4 && echo "joined film"
  fi
}
join_films
echo "films done $rc"
