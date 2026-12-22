f="^error|panicked|FAILED|test result|rror\["
cargo test -p ardia-app --test integration > /tmp/i.txt 2>&1; i=$?; echo "== integration"; grep -E "$f" /tmp/i.txt | head -20
cargo test -p ardia-app --lib undo_reopen > /tmp/u.txt 2>&1; u=$?; echo "== undo"; grep -E "$f" /tmp/u.txt | head -20
cargo test -p ardia-state > /tmp/s.txt 2>&1; s=$?; echo "== state"; grep -E "$f" /tmp/s.txt | head -30
cp ci-undo/undo_siblings.rs crates/ardia-state/tests/undo_siblings.rs
cargo test -p ardia-state --test undo_siblings > /tmp/r.txt 2>&1; r=$?; echo "== same mistake elsewhere"; grep -E "^test |test result|^error|panicked|left:|right:|assertion" /tmp/r.txt | head -60
echo "integration $i undo $u state $s siblings $r"
echo "a deliberate failure, so the log comes back"; exit 1
