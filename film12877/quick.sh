#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH"; set -o pipefail
cargo test --no-fail-fast -p ardia-app --lib -- held_windows counted::guard home_openings release_notes 2>&1 | grep -a "test result\|FAILED\|panicked\|^error" -A4 | tail -40; t=${PIPESTATUS[0]}
grep "^A=\|^one()\|^cargo test\|^one .*sync-never\|^one .*switching-shows\|^one .*switch-after" film12877/revert.sh > /tmp/r.sh; bash /tmp/r.sh
echo "RESULT tests $t"; [ "$t" = 0 ]
