#!/usr/bin/env bash
set -uo pipefail
crates=(-p ardia-fs -p ardia-state -p ardia-ui -p ardia-app)
new=(store::reader_tests store::download_progress retry_tests a_refused_session_save_waits_longer coordinator::quit::saving a_state_file_refused_before_the_quit)
run() { timeout 1500 cargo test --locked --no-fail-fast "${crates[@]}" --lib --tests -- "$@" 2>&1 | grep -E "^(test |error|warning: unused|thread .*panicked|failures:|test result: FAILED)|^ +-->|assertion" ; }
scripts/gpui-checks.sh --crates ardia-fs,ardia-state,ardia-ui,ardia-app clippy test; main=$?
echo "F9 main exit=$main"
echo "F9 pass 0: the new tests with every fix in place"
run "${new[@]}" | tee pass0.txt
python3 -I - <<'PY'
def edit(path, *pairs):
    text = open(path).read()
    for old, new in pairs:
        assert text.count(old) == 1, (path, text.count(old), old)
        text = text.replace(old, new)
    open(path, "w").write(text)
edit("crates/ardia-state/src/store.rs",
     ("            let Published {\n", "            let _undone = shared.committing.lock();\n            let Published {\n"),
     ("        let published = self.shared.published.read();\n        (published.revision", "        let _undone = self.shared.committing.lock();\n        let published = self.shared.published.read();\n        (published.revision"),
     ("LONGEST_RETRY_DELAY: Duration = Duration::from_secs(30)", "LONGEST_RETRY_DELAY: Duration = Duration::from_secs(5)"))
edit("crates/ardia-fs/src/durable/writer.rs",
     ("LONGEST_RETRY: Duration = Duration::from_secs(30)", "LONGEST_RETRY: Duration = Duration::from_secs(1)"),
     (".filter(|e| e.out_of_space)", ".filter(|_| false)"))
edit("crates/ardia-app/src/coordinator/quit/saving.rs",
     ("    if start(&app.store) {", "    finish_or_warn(&app.store);\n    if start(&app.store) || true {"),
     ("    ardia_fs::durable::flush(left.min(SAVE_LIMIT))", "    left > Duration::MAX || true"))
PY
echo "F9 pass 1: the fixes undone"
run store::reader_tests::a_save store::reader_tests::readers store::download_progress retry_tests a_refused_session_save_waits_longer coordinator::quit::saving a_state_file_refused_before_the_quit | tee pass1.txt
git checkout -q crates/ardia-state
python3 -I - <<'PY'
path = "crates/ardia-state/src/store/published.rs"
text = open(path).read()
old = "        let revision = before.revision + 1;\n"
assert text.count(old) == 1
text = text.replace(old, old + "        self.replace(Published { state: Arc::clone(next), ..before.as_ref().clone() });\n")
open(path, "w").write(text)
PY
echo "F9 pass 2: a state published before its revision"
timeout 900 cargo test --locked "${crates[@]}" --lib -- in_every_order 2>&1 | grep -E "^(test |error|thread)|mix of two|assertion" | tee pass2.txt
bad=0
want() { grep -qE "^test .*$1.* \.\.\. $2" "$3" || { echo "F9 MISSING in $3: $1 $2"; bad=1; }; }
names=(a_save_finishes_while_a_commit_holds_the_store readers_answer_with_the_last_whole_commit a_tick_still_committing_during_a_save an_hour_on_a_full_disk the_first_save_that_lands_frees a_refused_session_save_waits_longer a_system_quit_behind_a_stuck_save a_state_file_refused_before_the_quit)
for name in "${names[@]}"; do want "$name" ok pass0.txt; want "$name" FAILED pass1.txt; done
want in_every_order_of_commits_and_reads ok pass0.txt
want in_every_order_of_commits_and_reads FAILED pass2.txt
echo "F9 proof bad=$bad main=$main"
[ "$main" = 0 ] && [ "$bad" = 0 ]
