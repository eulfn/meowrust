#!/usr/bin/env bash
# One test program per big crate: meow-js and meow-shell link their integration tests into a single binary each
# (`--test js`, `--test shell`), because every `tests/<file>.rs` as its own program meant some two hundred copies of the
# whole engine to link, store and load. `tests/all.rs` lists the files as modules. This writes that list from the files
# there; with `--check` it changes nothing and fails when the list is out of date.
# Usage: test_modules.sh [--check] [root]
set -euo pipefail

CHECK=0
if [ "${1:-}" = --check ]; then CHECK=1; shift; fi
ROOT=${1:-$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)}
stale=0
for crate in meow-js meow-shell; do
  dir=$ROOT/crates/$crate/tests
  [ -f "$dir/all.rs" ] || continue
  want=$(
    sed '/^#\[path/,$d' "$dir/all.rs"
    find "$dir" -maxdepth 1 -name '*.rs' ! -name all.rs -printf '%f\n' | LC_ALL=C sort |
      while IFS= read -r file; do printf '#[path = "%s"]\nmod %s;\n' "$file" "${file%.rs}"; done
  )
  if [ "$want" != "$(cat "$dir/all.rs")" ]; then
    stale=1
    [ "$CHECK" = 1 ] || printf '%s\n' "$want" >"$dir/all.rs"
  fi
done
if [ "$CHECK" = 1 ] && [ "$stale" = 1 ]; then
  echo "TESTS fail: a file in crates/*/tests/ is not listed in its tests/all.rs; run scripts/test_modules.sh"
  exit 1
fi
