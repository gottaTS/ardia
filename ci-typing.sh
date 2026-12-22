#!/bin/bash
set -uo pipefail
top=$PWD out=$PWD/target/android-ci; mkdir -p "$out"
export JAVA_HOME="$JAVA_HOME_17_X64" PATH="$HOME/.cargo/bin:$PATH" CARGO_PROFILE_DEV_DEBUG=0
yes | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --licenses >/dev/null 2>&1
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "platforms;android-36" "platforms;android-37.0" "build-tools;37.0.0" >/dev/null &
scripts/mobile/build-android-core.sh --host-only > "$out/core.log" 2>&1 || { tail -30 "$out/core.log"; exit 1; }
wait
ui=apps/android/app/src/main/kotlin/com/ardia/android/ui
t=apps/android/app/src/test/kotlin/com/ardia/android/ui
tests() {
  (cd apps/android && ./gradlew --console=plain --max-workers=4 -Pardia.core.abis=arm64-v8a -Pardia.core.prebuilt=true -PardiaBuildRoot="$RUNNER_TEMP/android" -x buildArdiaCore -x buildArdiaHostCore :app:testDebugUnitTest "$@") > "$out/gradle.log" 2>&1
  local rc=$?
  grep -E "^e: |FAILED|^BUILD|tests completed" "$out/gradle.log" | head -30
  python3 - "$RUNNER_TEMP/android" <<'P'
import glob, re, sys
t = f = 0
for p in glob.glob(sys.argv[1] + "/**/test-results/testDebugUnitTest/TEST-*.xml", recursive=True):
    h = re.search(r"<testsuite [^>]*>", open(p).read())[0]
    g = lambda k: int(re.search(k + r'="(\d+)"', h)[1])
    t += g("tests"); f += g("failures") + g("errors")
print(t, "tests", f, "failed")
P
  return $rc
}

why() { python3 - "$RUNNER_TEMP/android" <<'P'
import glob, re, sys
for p in glob.glob(sys.argv[1] + "/**/TEST-*Address*.xml", recursive=True):
    s = open(p).read()
    for name, message in re.findall(r'<testcase name="([^"]+)"[^>]*>\s*<failure message="([^"]*)"', s): print("  ", name, "->", message[:400])
P
}
echo "== with the fix"
tests; whole=$?; why
echo "== before the fix, same typing tests"
mkdir -p "$RUNNER_TEMP/kept/ui" "$RUNNER_TEMP/kept/t"; cp $ui/*.kt "$RUNNER_TEMP/kept/ui"; cp $t/*.kt "$RUNNER_TEMP/kept/t"
for f in AddressText AddressField SearchSheet SearchScopeBar; do cp typing-variants/old/$f.kt $ui/; done
for f in AddressTypingTest AddressTextTest SearchMorphTest; do cp typing-variants/old/$f.kt $t/; done
tests --tests '*AddressTypingTest*'; old=$?; why
echo "whole suite exit $whole, before-fix exit $old (should fail)"
exit 0
