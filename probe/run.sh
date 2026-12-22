set -uo pipefail
root=$PWD
out=$root/target/launch-probe
mkdir -p "$out"
echo "strace: $(command -v strace || echo missing) $(strace -V 2>/dev/null | head -1)"
echo "cc: $(command -v cc)"; dpkg -S "$(command -v strace 2>/dev/null)" 2>&1 | head -1
sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0
scripts/linux/apt-install.sh xvfb xauth libvulkan1 mesa-vulkan-drivers bubblewrap libnss3 libnspr4 libatk1.0-0t64 libatk-bridge2.0-0t64 libatspi2.0-0t64 libcups2t64 libdbus-1-3 libx11-6 libx11-xcb1 libxcb1 libxcb-xinput0 libxcb-xkb1 libxcomposite1 libxcursor1 libxdamage1 libxext6 libxfixes3 libxi6 libxinerama1 libxrandr2 libxtst6 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-cursor0 libwayland-egl1 libfontconfig1 libfreetype6 gnome-keyring libgbm1 libdrm2 libexpat1 libcairo2 libpango-1.0-0 libudev1 libasound2t64 libglib2.0-0t64 libgtk-3-0t64 libsecret-1-0 xz-utils zstd curl openssl dbus-x11 x11-utils gdb >"$out/apt.log" 2>&1 || tail -5 "$out/apt.log"
command -v strace || scripts/linux/apt-install.sh strace
engine=$(packages/ardiacore/scripts/fetch-engine.sh --arch linux-x86_64 --nearest --deepen) || exit 1
UBO_VENDOR_DIR=$RUNNER_TEMP/ubo-out UBO_LOCKED=1 bash crates/ardia-app/resources/ubo.sh || exit 1
for archive in "$AGENT_DOWNLOADS"/*/linux-ci-bins-x64/linux-bins.tar.zst; do
  id=$(basename "$(dirname "$(dirname "$archive")")")
  bins=$RUNNER_TEMP/bins-$id; mkdir -p "$bins"
  tar -I 'zstd -d -T0' -xf "$archive" -C "$bins"; chmod +x "$bins/ardia-update-verify"
  python3 scripts/linux/package.py --cpu x64 --out "$engine" --app-lib "$bins/libardia_app_host.so" --content-blocker "$RUNNER_TEMP/ubo-out/ubo/ext" --version 0.2.53 --update-verify "$bins/ardia-update-verify" --destination "$RUNNER_TEMP/Ardia-$id.tar.xz" --fast --allow-host-glibc || exit 1
  export HOME=$RUNNER_TEMP/home-$id XDG_RUNTIME_DIR=$RUNNER_TEMP/run-$id
  mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"
  node probe/probe.mjs "$RUNNER_TEMP/Ardia-$id.tar.xz" "$out/$id" "${LAUNCHES:-10}"
done
exit 0
