#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH"; set -o pipefail
cargo test --no-fail-fast -p ardia-app --lib -- held_windows launch_open last_window auto_clean_up new_tab_pages tab_lifecycle reconcile menu links policy sync_engine counted::guard release_notes control_events control_decide handoff plugins::v3 events_pump 2>&1 | grep -a -v -E ' ok$|Compiling|Download' | tail -120; t=$?
echo "RESULT tests $t"; [ $t = 0 ]
