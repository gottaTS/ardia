set -euo pipefail
. scripts/linux/image-fetch-engine.sh
v=0.2.53-nightly.4; l=target/live; r=target/live-results-mac; mkdir -p $r $l
checked_engine "$AGENT_DOWNLOADS/50957737547/engine-dev-mac-arm64" 0748dac0f2350ab1a776f9e26558becbea5a52d7 $l/engine & e=$!
curl -fsSL -o $l/a.zip https://github.com/ardia-browser/ardia/releases/download/v$v/Ardia-$v.zip
ditto -x -k $l/a.zip $l/before
wait $e
fw="Chromium Framework.framework"
[ "$(plutil -extract CFBundleShortVersionString raw "$l/engine/$fw/Resources/Info.plist")" = 159.0.8154.112 ]
file "$l/engine/$fw/Chromium Framework" | grep -q arm64
app=$(basename "$(find $l/before -maxdepth 1 -name '*.app')")
cp -cR $l/before $l/after
rm -rf "$l/after/$app/Contents/Frameworks/$fw"; cp -cR "$l/engine/$fw" "$l/after/$app/Contents/Frameworks/"
code=0
for side in before after; do
  codesign --force --deep -s - "$l/$side/$app"
  node scripts/linux/image-fetch-live-mac.mjs scripts/linux "$l/$side/$app" $side $r/$side.json || code=1
done
rm -rf $l/before $l/after $l/engine $l/a.zip
echo "both runs: exit $code"
