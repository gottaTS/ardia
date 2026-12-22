#!/bin/bash
set -euo pipefail
out="$PWD/target/film12877-windows"; work="$(cygpath -u "$RUNNER_TEMP")/film"; mkdir -p "$out" "$work"
exec > >(tee "$out/build.log") 2>&1
trap 'code=$?; [ $code = 0 ] || echo "SCRIPT FAILED with $code near line $LINENO"; sleep 1; exit 0' EXIT
v=0.2.53-nightly.5
curl -fsSL --retry 3 -o "$work/before.exe" "https://github.com/ardia-browser/ardia/releases/download/v$v/Ardia-$v-windows-x64-setup.exe" &
one=$!
command -v ffmpeg >/dev/null || choco install -y ffmpeg --no-progress --limit-output >/dev/null
export PATH="$PATH:/c/ProgramData/chocolatey/bin"
if [ -z "${REHEARSE:-}" ]; then
read -r release asset sha < <(python -c 'import json;p=json.load(open("scripts/windows/engine/prebuilt.json"));print(p["release"],p["x64"]["asset"],p["x64"]["sha256"])' | tr -d '\r')
curl -fsSL --retry 3 -o "$work/engine.zip" "https://github.com/ardia-browser/ardia/releases/download/$release/$asset" &
two=$!
cargo build --locked --profile ci-package -p ardia-app-host --target x86_64-pc-windows-msvc 2>&1 | tail -5
wait $two
echo "$sha  $work/engine.zip" | sha256sum -c -
mkdir -p "$work/unpacked"
/c/Windows/System32/tar.exe -xf "$(cygpath -w "$work/engine.zip")" -C "$(cygpath -w "$work/unpacked")"
engine=$(dirname "$(find "$work/unpacked" -name chrome.exe | head -1)")
pwsh -NoProfile -File scripts/windows/assemble-gpui.ps1 -Engine "$(cygpath -w "$engine")" -AppDll "$(cygpath -w "$PWD/target/x86_64-pc-windows-msvc/ci-package/ardia_app_host.dll")" -LauncherName Ardia.exe -TestBuild -Out "$(cygpath -w "$work/after")"
fi
wait $one
WORK="$(cygpath -w "$work")" pwsh -NoProfile -Command '$p = Start-Process "$env:WORK\before.exe" -ArgumentList "/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART","/DIR=$env:WORK\before" -PassThru; if (-not $p.WaitForExit(180000)) { throw "the installer did not finish" }; Start-Sleep 3; Get-Process Ardia -ErrorAction SilentlyContinue | Stop-Process -Force; "installer exit $($p.ExitCode)"'
before=$(find "$work/before" /c/Users/*/AppData/Local/Ardia /c/Users/*/AppData/Local/Programs -name Ardia.exe 2>/dev/null | head -1 || true)
echo "before: $before"
rc=0
film() { node film12877/film.mjs "$(cygpath -w "$1")" "$2" "$(cygpath -w "$out/$2")" || { echo "film $2 failed"; rc=1; }; }
pwsh -NoProfile -Command 'Get-Process SystemProperties* -ErrorAction SilentlyContinue | Stop-Process -Force; (New-Object -ComObject Shell.Application).MinimizeAll()' || true
[ -n "$before" ] && film "$before" before || echo "no nightly to film"
[ -n "${REHEARSE:-}" ] || film "$work/after/Ardia.exe" after
join_films() {
  cd "$out" || return
  for s in before after; do [ -s "$s/film-$s-captioned.mp4" ] || cp "$s/film-$s.mp4" "$s/film-$s-captioned.mp4" || return; done
  if true; then
    ffmpeg -v error -y -i before/film-before-captioned.mp4 -i after/film-after-captioned.mp4 -filter_complex '[0:v][1:v]concat=n=2:v=1[v]' -map '[v]' -c:v libx264 -preset veryfast -crf 22 -pix_fmt yuv420p -movflags +faststart windows-before-after.mp4 && echo "joined film"
  fi
}
join_films
echo "films done $rc"
