set -u
F=crates/ardia-app/src/windows_updates.rs; cp $F keep.rs; bad=0
t() { timeout "$4" cargo test --locked -p ardia-app --lib -- "$2" > out.txt 2>&1; rc=$?; echo "$1: exit $rc (wanted $3)"; grep -aE "^test .*$2|^test result|panicked at|left:|right:|^error" out.txt | cut -c1-240 | head -8; [ "$rc" = "$3" ] || bad=1; }
A=no_change_ever_writes_over_settings_that_cant_be_read; B=quitting_gives_up_on_a_refused_save_at_its_limit
t "guard in place" $A 0 3000
t "limit in place" $B 0 600
perl -0pi -e 's/let Ok\(saved\) = read_prefs\(path\) else \{\s*return;\s*\};/let saved = read_prefs(path).unwrap_or_default();/' $F
cmp -s $F keep.rs && { echo "GUARD NOT REMOVED"; bad=1; }
t "without the read guard" $A 101 2400
cp keep.rs $F
perl -pi -e 's/flush_path\(path, wait_at_most\)/flush_path(path, wait_at_most.max(Duration::from_secs(600)))/' $F
cmp -s $F keep.rs && { echo "LIMIT NOT REMOVED"; bad=1; }
cargo test --locked -p ardia-app --lib --no-run > /dev/null 2>&1; echo "built: $?"
t "without the quit limit" $B 124 60
echo "GUARDS $([ $bad = 0 ] && echo HOLD || echo FAIL)"; exit $bad
