#!/usr/bin/env bash
set -uo pipefail
root=$PWD; kit=$root/gpu-stress; out=$root/target/gpu-stress; mkdir -p "$out/bin" "$out/runs" "$out/layer"; w=third_party/gpui/gpui_wgpu/src
stage() { echo; echo "==== $* ($(date +%T))"; }
stage machine
(sudo apt-get update --allow-releaseinfo-change -qq; sudo apt-get install -y -qq sway grim imagemagick vulkan-validationlayers libvulkan-dev vulkan-tools gcc pciutils) >"$out/apt.log" 2>&1 || tail -5 "$out/apt.log"
ls -la /dev/dri 2>&1 | head -5; lspci | grep -i "vga\|3d\|display" || echo "no PCI display device"
vulkaninfo --summary 2>/dev/null | grep "deviceName\|deviceType\|driverName\|apiVersion"
dpkg -s vulkan-validationlayers | grep Version; ls /usr/share/vulkan/explicit_layer.d
stage layer
gcc -shared -fPIC -O1 -fvisibility=hidden -Wl,-Bsymbolic -o "$out/layer/liblose.so" "$kit/lose.c" -lpthread 2>&1 | head -40; ls -la "$out/layer"
cat >"$out/layer/lose.json" <<JSON
{"file_format_version":"1.2.0","layer":{"name":"VK_LAYER_ARDIA_lose","type":"GLOBAL","library_path":"$out/layer/liblose.so","api_version":"1.3.275","implementation_version":"1","description":"loses the device on request"}}
JSON
VK_ADD_LAYER_PATH="$out/layer" vulkaninfo --summary 2>/dev/null | grep "VK_LAYER_ARDIA_lose\|VK_LAYER_KHRONOS_validation"
cp -r $w "$out/fixed-src"
build() {
  rm -rf $w; if [ "$1" = fixed ]; then cp -r "$out/fixed-src" $w; else cp -r "$kit/pushed" $w; fi
  if [ "$1" = baseline ]; then rm $w/fast/pipelines.rs; cp "$kit"/baseline/{wgpu_renderer,wgpu_context,gpui_wgpu}.rs $w/; cp "$kit/baseline/mod.rs" $w/fast/mod.rs; fi
  python3 "$kit/patch.py" $w "$1" || return 1
  cargo build --profile test --locked -p gpui_platform --features x11,wayland --example gpu_stress >"$out/build-$1.log" 2>&1 || { grep -A14 "^error" "$out/build-$1.log" | head -90; return 1; }
  cp target/debug/examples/gpu_stress "$out/bin/$1"; echo "built $1"
}
mkdir -p third_party/gpui/gpui_platform/examples; cp "$kit/gpu_stress.rs" third_party/gpui/gpui_platform/examples/
for v in fixed pushed baseline; do stage build $v; build $v; done
rm -rf $w; cp -r "$out/fixed-src" $w; rm -rf third_party/gpui/gpui_platform/examples

Xvfb :77 -screen 0 1280x1024x24 >/dev/null 2>&1 &
export XDG_RUNTIME_DIR=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"
printf 'output * resolution 1280x1024\noutput * bg #101010 solid_color\nseat * hide_cursor 0\n' >"$out/sway.conf"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c "$out/sway.conf" >"$out/sway.log" 2>&1 &
sleep 4; way=$(cd "$XDG_RUNTIME_DIR" && ls -d wayland-[0-9] | head -1); echo "sway socket: $way"
go() {
  local display=$1 variant=$2 name=$3 limit=$4; shift 4
  local d="$out/runs/$display/$variant-$name"; mkdir -p "$d"; local e=(DISPLAY=:77); local grab="import -window root $d/shot.ppm"
  [ "$display" = wayland ] && { e=(WAYLAND_DISPLAY=$way); grab="grim -t ppm $d/shot.ppm"; }
  local t0=$(date +%s%N)
  timeout -k 5 "$limit" env -u DISPLAY -u WAYLAND_DISPLAY "${e[@]}" RUST_BACKTRACE=0 STRESS_GRAB="$grab" "$@" "$out/bin/$variant" >"$d/log" 2>&1
  echo "$? $(( ($(date +%s%N) - t0) / 1000000 ))" >"$d/rc"
}
LOSE="VK_ADD_LAYER_PATH=$out/layer VK_INSTANCE_LAYERS=VK_LAYER_ARDIA_lose"
losses() {
  local s=$1 n
  go $s fixed reference 60 STRESS_MODE=lose
  for n in 2 3 4 5 6 7 8 9 10; do go $s fixed lost-in-build-$n 60 STRESS_MODE=lose STRESS_EXPECT=1 $LOSE LOSE_AT=$n; done
  go $s fixed lost-three-times 60 STRESS_MODE=lose STRESS_EXPECT=3 $LOSE LOSE_AT=4,8,12
  for n in 1 2 3; do go $s fixed lost-by-main-in-slow-build-$n 60 STRESS_MODE=lose STRESS_EXPECT=1 $LOSE LOSE_SUBMITS_DURING_BUILD=1 LOSE_SLOW_MS=$((n * 150)); done
  go $s fixed control-lost-in-submit 60 STRESS_MODE=lose STRESS_EXPECT=1 $LOSE LOSE_AT_SUBMIT=15
  go $s baseline reference 60 STRESS_MODE=lose
  go $s baseline control-lost-in-submit 60 STRESS_MODE=lose STRESS_EXPECT=1 $LOSE LOSE_AT_SUBMIT=15
  go $s baseline lost-in-build-4 60 STRESS_MODE=lose STRESS_EXPECT=1 $LOSE LOSE_AT=4
  for n in 1 3 6; do for v in pushed fixed; do go $s $v worker-panics-in-build-$n 60 STRESS_MODE=lose STRESS_PANIC_AT=$n; done; done
}
checks() {
  local s=$1 v
  for v in baseline fixed; do for m in windows provoke; do
    [ $v-$m = baseline-provoke ] && continue
    local d="$out/runs/$s/$v-validated-$m"; mkdir -p "$d"
    printf 'khronos_validation.debug_action = VK_DBG_LAYER_ACTION_LOG_MSG\nkhronos_validation.report_flags = error,warn\nkhronos_validation.log_filename = %s\nkhronos_validation.enable_message_limit = false\n' "$d/validation.txt" >"$d/vk_layer_settings.txt"
    go $s $v validated-$m 300 STRESS_MODE=$m VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation VK_LAYER_SETTINGS_PATH="$d/vk_layer_settings.txt" VK_LOADER_DEBUG=layer
  done; done
}
stage lost device; losses x11 & a=$!; losses wayland & b=$!; wait $a $b
stage validation; checks x11 & a=$!; checks wayland & b=$!; wait $a $b
stage results
python3 "$kit/results.py" "$out/runs"

stage tests on the final code
cargo test --locked -p gpui_linux --test pipelines --test shadow_knockout 2>&1 | grep "^test \|^test result\|^error\|panicked" 
GPUI_ATTACHED_REQUIRE_DISPLAY=1 xvfb-run -a -s "-screen 0 1280x1024x24" cargo test --locked -p gpui_platform --features x11 --test attached_linux 2>&1 | grep "all checks\|panicked\|^error"
bin=$(ls -t target/debug/build/gpui_linux/*/out/pipelines-* target/debug/deps/pipelines-* 2>/dev/null | grep -v "\.d$" | head -1)
fails=0; for i in $(seq 1 200); do "$bin" worker >/dev/null 2>&1 || fails=$((fails+1)); done; echo "worker tests repeated 200 times, $fails failures"
stage the same tests with a LazyLock, which must fail
python3 - <<'PY'
import pathlib
p = pathlib.Path("third_party/gpui/gpui_wgpu/src/fast/deferred.rs"); s = p.read_text()
for a, b in [("    sync::{Arc, OnceLock},", "    sync::{Arc, LazyLock},"), ("    value: OnceLock<T>,\n    build: Build<T>,\n", "    value: LazyLock<T, Build<T>>,\n"), ("            value: OnceLock::new(),\n            build,\n", "            value: LazyLock::new(build),\n"), ("        self.value.get_or_init(&self.build)\n", "        &self.value\n")]:
    assert s.count(a) == 1, a; s = s.replace(a, b)
p.write_text(s)
PY
cargo test --locked -p gpui_linux --test pipelines worker 2>&1 | grep "^test \|^test result\|^error\|panicked\|poison"
true
