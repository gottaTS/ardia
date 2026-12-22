#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH"; set -o pipefail
cargo clippy -p ardia-app --all-targets --no-deps --locked -- -D warnings 2>&1 | tail -30; c=$?
bash film12877/revert.sh
echo "RESULT clippy $c"; [ $c = 0 ]
