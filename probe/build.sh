set -uo pipefail
out=$PWD/target/launch-bins
mkdir -p "$out"
sudo apt-get install -y -qq mold >/dev/null 2>&1 || true
build() {
  local name=$1 started=$SECONDS lib
  if lib=$(scripts/linux/build-gpui.sh app-lib --native --cpu x64 --profile ci-package --target-dir "$PWD/target/app"); then
    mkdir -p "$out/$name" && cp "$lib" "$out/$name/libardia_app_host.so"
  fi
  echo "built $name: $((SECONDS - started)) s, $(ls -la "$out/$name" 2>&1 | tail -1)"
}
build main
for undo in undo-13666 undo-13637; do
  git apply "probe/$undo.patch" && build "$undo"
  git apply -R "probe/$undo.patch"
done
exit 0
