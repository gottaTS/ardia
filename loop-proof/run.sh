set -uo pipefail
F=crates/ardia-sync/src/folder_news.rs
echo "== tests"; cargo test --locked -p ardia-sync --lib 2>&1 | grep -E "^error|^ +--> |^test result|FAILED|panicked|folder_news|folder_change|^warning: unused"; echo "tests exit ${PIPESTATUS[0]}"
echo "== clippy"; cargo clippy --locked -p ardia-sync --all-targets -- -D warnings 2>&1 | grep -E "^error|^warning: unused|-->" | head -20; echo "clippy exit ${PIPESTATUS[0]}"
[ "${1:-}" = revert ] || exit 0
echo "== every report counts, as before"; cp $F /tmp/f.rs
perl -0pi -e 's/if self\.seen\.get\(&path\)\.is_some_and\(\|known\| \*known == look\) \{\s*continue;\s*\}//' $F; cmp -s $F /tmp/f.rs && echo "revert did not apply"
cargo test --locked -p ardia-sync --lib folder_news 2>&1 | grep -E "^error|^test |test result|left:|right:|panicked|a metadata|a new file"; cp /tmp/f.rs $F
