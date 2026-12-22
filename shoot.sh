#!/usr/bin/env bash
set -euo pipefail
export ARDIA_SHOTS="$PWD/target/whats-sent" ARDIA_SHOT_ONLY=whats-sent-speed
mkdir -p "$ARDIA_SHOTS"
ARDIA_SHOT_LABEL=before cargo test -p ardia-ui --test shots
cp whats-sent-after.json crates/ardia-ui/src/settings/whats_sent.json
ARDIA_SHOT_LABEL=after cargo test -p ardia-ui --test shots
ls -la "$ARDIA_SHOTS"
