#!/usr/bin/env bash
set -uo pipefail
export FONTCONFIG_FILE=$PWD/third_party/gpui/gpui_linux/src/linux/test-fonts.conf
check() {
  node scripts/ui-goldens.mjs check >"$1.log" 2>&1
  echo "RESULT $1: exit $?, $(grep -c '^golden .*: same' "$1.log") same, $(grep '^golden ' "$1.log" | grep -vc ': same') changed; $(grep -A1 'panicked' "$1.log" | tail -1)"
  grep -E '^error' -A8 "$1.log" | head -20
}
check with-the-fix
sed -i 's/"test-support", "wayland", "x11", "font-kit"/"test-support", "font-kit"/' crates/ardia-ui/Cargo.toml
check features-removed
