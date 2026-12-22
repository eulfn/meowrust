#!/usr/bin/env bash
# fmt, clippy and tests of browser/, the browser on Servo. It is a workspace of its own, so gate.sh's --workspace does
# not reach it; gate.sh runs this when a branch changes it. Last line: `BROWSER ok <passed>`.
# Every checkout builds in one folder: Servo's crates take 11 minutes and 5 GB, once here instead of once per checkout.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../browser"
export CARGO_TARGET_DIR=${MEOW_BROWSER_TARGET:-$HOME/.cache/meowrust-browser/target} CARGO_TERM_COLOR=never
export XDG_DATA_HOME=$CARGO_TARGET_DIR/tmp/data # not the profile of whoever runs this
cargo fmt --check
cargo clippy --locked --release --all-targets --no-deps -- -D warnings # not the crates in vendor/
out=$(cargo test --locked --release 2>&1) || { printf '%s\n' "$out"; exit 1; }
passed=$(grep -oE '^test result: ok\. [0-9]+' <<<"$out" | awk '{ n += $4 } END { print n + 0 }')
[ "$passed" -gt 0 ] || { printf '%s\n' "$out"; echo "no test ran"; exit 1; }
echo "BROWSER ok $passed"
