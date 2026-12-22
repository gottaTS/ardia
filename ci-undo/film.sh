set -uo pipefail
root=$PWD; out=$root/target/film; mkdir -p "$out" "$HOME/film/x"
sudo apt-get update -q >/dev/null 2>&1; sudo apt-get install -y -q xvfb ffmpeg mold >/dev/null 2>&1 || echo "apt failed"
sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0 >/dev/null 2>&1 || true
v=0.2.53-nightly.4; f=Ardia-$v-linux-x64.tar.xz; u=https://github.com/ardia-browser/ardia/releases/download/v$v
curl -fsSL -o "$HOME/film/$f" "$u/$f" && curl -fsSL -o "$HOME/film/$f.sha256" "$u/$f.sha256" || exit 1
[ "$(cut -d' ' -f1 "$HOME/film/$f.sha256")" = "$(sha256sum "$HOME/film/$f" | cut -d' ' -f1)" ] || { echo "checksum mismatch"; exit 1; }
tar -xJf "$HOME/film/$f" -C "$HOME/film/x"; package=$(dirname "$(dirname "$(find "$HOME/film/x" -path '*bin/ardia' | head -1)")")
python3 ci-undo/patch-film.py || exit 1
build() { SECONDS=0; lib=$(scripts/linux/build-gpui.sh app-lib --cpu x64 --native --target-dir "$root/target/film-lib" 2>"$out/build-$1.log" | tail -1); [ -f "$lib" ] || { tail -60 "$out/build-$1.log"; exit 1; }; mkdir -p "$HOME/film/$1"; cp -a "$package" "$HOME/film/$1/"; cp "$lib" "$HOME/film/$1/$(basename "$package")/lib/ardia/libardia_app.so"; echo "$1 built in $SECONDS s: $(sha256sum "$lib")"; }
build after || exit 1
git apply ci-undo/before.patch || exit 1
grep -c "replaced_ids" crates/ardia-state/src/lib.rs && { echo "the fix is still there"; exit 1; }
build before || exit 1
df -h / | tail -1
for s in undo-after-reopened-tab undo-after-reopened-window; do
  echo "== $s"; timeout 300 scripts/agent/film-flow --scenario $s --before "$HOME/film/before/$(basename "$package")" --after "$HOME/film/after/$(basename "$package")" --out "$out/$s.mp4" --mode light --timeout-seconds 120 2>&1 | tail -15
  [ -f "$out/$s.mp4" ] && ffmpeg -v error -y -i "$out/$s.mp4" -vf "fps=1,scale=1200:-1,tile=2x12" -frames:v 1 "$out/$s.png"
done
ls -la "$out"; exit 0
