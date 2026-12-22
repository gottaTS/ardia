set -euo pipefail
. scripts/linux/image-fetch-engine.sh
v=0.2.53-nightly.4; f=Ardia-$v-linux-x64.tar.xz; l=target/live; r=target/live-results-linux; mkdir -p $r $l/before
checked_engine "$AGENT_DOWNLOADS/50957737547/engine-dev-linux-x64" 3801abe542343e88953ce2f794b0180e86e0d2da $l/engine & e=$!
curl -fsSL -o $l/$f https://github.com/ardia-browser/ardia/releases/download/v$v/$f
echo "bb746f0afbdcae0e54ec6992a1b2539e82afaeb4da82edf88612bb5469b9be54  $l/$f" | sha256sum -c
tar -xf $l/$f -C $l/before --strip-components=1
wait $e
python3 -I - $l/engine/ardiacore-linux-x64/manifest.json <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
want = {"source_commit": "e17eebd0a8da86cfc67a923a4243f732354f62c0", "target_os": "linux", "target_cpu": "x64", "chromium_version": "159.0.8154.112"}
assert {k: m[k] for k in want} == want, m
PY
python3 scripts/linux/package.py --out $l/engine/ardiacore-linux-x64 --app-lib $l/before/lib/ardia/libardia_app.so --stage-only $l/after --no-ubo-seed
cp -an $l/before/lib/ardia/. $l/after/lib/ardia/
code=0
for side in before after; do
  timeout 200 xvfb-run -a -s '-screen 0 1280x1024x24' node scripts/linux/image-fetch-live.mjs scripts/linux $l/$side $side $r/$side.json || code=1
done
rm -rf $l/before $l/after $l/engine $l/$f
echo "both runs: exit $code"
