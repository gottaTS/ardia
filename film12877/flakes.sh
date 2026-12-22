#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH"; set -o pipefail
A=platform::app_shell::platform::menu::tests::sync_menu_defers_while_native_menu_tracks_and_flushes_after_end
B=platform::handoff_pressed::a_press_in_the_page_folds_the_card_and_cancel_still_answers
C="platform::acl_tests::an_access_list_that_lets_someone_else_in_is_refused_like_the_old_app platform::app_shell::tests::a_relaunch_in_the_same_pump_as_the_last_window_closing_opens_a_window platform::file_arms::tests::an_upload_arm_ends_once_its_tab_shows_another_document_or_unbinds platform::menu_tracking_tests::notification_center_begin_and_end_drive_tracking_synchronously platform::updater::tests::switch_check_state_machine_resumes_and_retries"
measure() {
  bin=$(cargo test --no-run -p ardia-app --lib --message-format=json 2>/tmp/build.log | python3 -c 'import json,sys
for l in sys.stdin:
    try: d=json.loads(l)
    except ValueError: continue
    if d.get("executable") and d.get("target",{}).get("name")=="ardia_app": print(d["executable"])' | tail -1)
  [ -x "$bin" ] || { tail -30 /tmp/build.log; echo "$1: no test binary"; return 1; }
  cp "$bin" "/tmp/$1.bin"
  (cd crates/ardia-app && for t in menu:"$A" handoff:"$B" handoff-group:"$B $C" menu-group:"$A $C"; do
    name=${t%%:*}; tests=${t#*:}; rm -rf /tmp/o; mkdir /tmp/o
    seq 1 240 | xargs -P 6 -I{} bash -c 'n=$1; shift; perl -e "alarm 60; exec @ARGV" -- "$@" --exact > /tmp/o/$n.log 2>&1; echo $? > /tmp/o/$n.rc' _ {} "/tmp/$1.bin" $tests
    echo "MEASURE $1 $name: runs $(ls /tmp/o/*.rc | wc -l) failed $(grep -Lx 0 /tmp/o/*.rc | wc -l) calendar $(grep -l 'ardia-calendar' /tmp/o/*.log | wc -l) pill $(grep -l 'the pill replaces the card' /tmp/o/*.log | wc -l) ran $(grep -h '^running' /tmp/o/1.log)"
    f=$(grep -Lx 0 /tmp/o/*.rc | head -1); [ -n "$f" ] && grep -a 'panicked\|Detected\|the pill' -A1 "${f%.rc}.log" | head -4 | cut -c1-260
  done)
}
here=$(git rev-parse HEAD)
git fetch -q --depth 1 origin 0267c3e25a5a3197165814b6e7872f53989add6b && git checkout -q 0267c3e25a5a3197165814b6e7872f53989add6b -- crates third_party Cargo.lock Cargo.toml packages/core-rs && git diff --cached --stat | tail -1
measure main
git checkout -q $here -- crates third_party Cargo.lock Cargo.toml packages/core-rs
git diff --quiet $here -- crates && echo "branch restored"
measure branch
echo "done"
