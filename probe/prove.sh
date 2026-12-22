set -uo pipefail
root=$PWD; out=$root/target/launch-proof; mkdir -p "$out"
sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0
scripts/linux/apt-install.sh xvfb xauth libvulkan1 mesa-vulkan-drivers bubblewrap libnss3 libnspr4 libatk1.0-0t64 libatk-bridge2.0-0t64 libatspi2.0-0t64 libcups2t64 libdbus-1-3 libx11-6 libx11-xcb1 libxcb1 libxcb-xinput0 libxcb-xkb1 libxcomposite1 libxcursor1 libxdamage1 libxext6 libxfixes3 libxi6 libxinerama1 libxrandr2 libxtst6 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-cursor0 libwayland-egl1 libfontconfig1 libfreetype6 gnome-keyring libgbm1 libdrm2 libexpat1 libcairo2 libpango-1.0-0 libudev1 libasound2t64 libglib2.0-0t64 libgtk-3-0t64 libsecret-1-0 xz-utils zstd curl openssl dbus-x11 x11-utils gdb xcompmgr ffmpeg >"$out/apt.log" 2>&1 || exit 1
engine=$(packages/ardiacore/scripts/fetch-engine.sh --arch linux-x86_64 --nearest --deepen) || exit 1
UBO_VENDOR_DIR=$RUNNER_TEMP/ubo-out UBO_LOCKED=1 bash crates/ardia-app/resources/ubo.sh || exit 1
blocker=$RUNNER_TEMP/ubo-out/ubo/ext
node scripts/ubo/seed.mjs --if-unseeded --chrome "$engine/chrome" --blocker "$blocker" || exit 1
mkdir -p "$RUNNER_TEMP/older" "$RUNNER_TEMP/libs"
tar -I 'zstd -d -T0' -xf "$AGENT_DOWNLOADS"/*/linux-ci-bins-x64/linux-bins.tar.zst -C "$RUNNER_TEMP/older"; chmod +x "$RUNNER_TEMP/older/ardia-update-verify"
tar -xzf "$AGENT_DOWNLOADS"/*/agent-check-*/artifact.tgz -C "$RUNNER_TEMP/libs"
version=0.2.53
for name in main undo-13666 undo-13637; do
  python3 scripts/linux/package.py --cpu x64 --out "$engine" --app-lib "$RUNNER_TEMP/libs/$name/libardia_app_host.so" --content-blocker "$blocker" --version $version --update-verify "$RUNNER_TEMP/older/ardia-update-verify" --destination "$RUNNER_TEMP/$name/Ardia-$version-linux-x64.tar.xz" --fast --allow-host-glibc || exit 1
done
for name in main undo-13666 undo-13637; do
  package=$RUNNER_TEMP/$name/Ardia-$version-linux-x64.tar.xz
  export HOME=$RUNNER_TEMP/home-$name XDG_RUNTIME_DIR=$RUNNER_TEMP/run-$name
  mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"
  launches=10; [ "$name" = main ] || launches=3
  node scripts/linux/launch-work.mjs --package "$package" --out "$out/$name" --launches $launches >"$out/$name.txt" 2>&1
  echo "== $name: launch-work.mjs exit $?"; grep -E "^first|FAIL|WARN|INFO|over|Error|window" "$out/$name.txt" | sort | uniq -c | cut -c1-700
  started=$SECONDS
  env RELEASE_MODE=false timeout -k 30s 10m scripts/linux/keyring-session node scripts/linux/smoke-gpui.mjs --package "$package" --require-ubo --record --allow-unpainted --out "$out/smoke-$name" >"$out/smoke-$name.txt" 2>&1
  echo "== $name: smoke exit $? in $((SECONDS - started)) s"; sed -n '1,/launch.log ---/p' "$out/smoke-$name.txt" | grep -E "launch work|FAIL|WARN|budget|allows" | cut -c1-700
done
rm -rf "$out"/smoke-*/scratch-data
exit 0
