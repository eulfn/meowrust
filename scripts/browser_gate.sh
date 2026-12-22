#!/usr/bin/env bash
# fmt, clippy and tests of browser/, the browser on Servo. It is a workspace of its own, so gate.sh's --workspace does
# not reach it; gate.sh runs this when a branch changes it. Last line: `BROWSER ok <passed>`.
# Every checkout builds in one folder: Servo's crates take 11 minutes and 5 GB, once here instead of once per checkout.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../browser"
export CARGO_TARGET_DIR=${MEOW_BROWSER_TARGET:-$HOME/.cache/meowrust-browser/target} CARGO_TERM_COLOR=never
export XDG_DATA_HOME=$CARGO_TARGET_DIR/tmp/data # not the profile of whoever runs this
# Cargo goes by file dates: what another checkout built after this one was edited would pass for this one's, and its
# tests with it. So the files of each crate that differs from what was last built there are made the newest. Not of every
# crate: Servo's script crate alone takes minutes.
mkdir -p "$CARGO_TARGET_DIR/built"
if [ "$(cat "$CARGO_TARGET_DIR/checkout" 2>/dev/null)" != "by content" ]; then
  rm -f "$CARGO_TARGET_DIR"/built/* # an older version of this script was here
  echo "by content" >"$CARGO_TARGET_DIR/checkout"
fi
for crate in . vendor/* ../crates/meow-nav ../crates/meow-profile; do
  files() { find "$crate" \( -name target -o -path ./vendor \) -prune -o -type f "$@"; }
  now=$(files -print0 | sort -z | xargs -0 sha256sum | sha256sum)
  built=$CARGO_TARGET_DIR/built/$(basename "$(realpath "$crate")")
  [ "$now" = "$(cat "$built" 2>/dev/null)" ] && continue
  files -exec touch {} +
  echo "$now" >"$built"
done
[ $# = 0 ] || exec cargo test --locked --release "$@" # one test, for whoever works on it
cargo fmt --check
cargo clippy --locked --release --all-targets --no-deps -- -D warnings # not the crates in vendor/
out=$(cargo test --locked --release 2>&1) || { printf '%s\n' "$out"; exit 1; }
passed=$(grep -oE '^test result: ok\. [0-9]+' <<<"$out" | awk '{ n += $4 } END { print n + 0 }')
[ "$passed" -gt 0 ] || { printf '%s\n' "$out"; echo "no test ran"; exit 1; }
echo "BROWSER ok $passed"
