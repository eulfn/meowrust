#!/usr/bin/env bash
# Doc drift: every test file docs/MILESTONES.md and docs/ALPHA.md name must exist. A name is a
# `crates/<crate>/tests/<name>.rs` path or a `cargo test -p <crate> --test <name>` command; both mean
# crates/<crate>/tests/<name>.rs. Usage: check_doc_tests.sh [root] (default: the current directory).
# Prints `DOCS ok refs=<n>`, or `DOCS fail` and one line per missing file, and exits 1.
set -euo pipefail

ROOT=${1:-$PWD}
refs=0
missing=()
for doc in docs/MILESTONES.md docs/ALPHA.md; do
  [ -f "$ROOT/$doc" ] || continue
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    refs=$((refs + 1))
    [ -f "$ROOT/$path" ] || missing+=("$doc names $path, which does not exist")
  done < <(
    {
      grep -oE 'crates/[A-Za-z0-9_-]+/tests/[A-Za-z0-9_]+\.rs' "$ROOT/$doc" || true
      grep -oE 'cargo test -p [A-Za-z0-9_-]+ --test [A-Za-z0-9_]+' "$ROOT/$doc" |
        sed -E 's#^cargo test -p ([^ ]+) --test (.+)$#crates/\1/tests/\2.rs#' || true
    } | sort -u
  )
done

if [ ${#missing[@]} -gt 0 ]; then
  echo "DOCS fail"
  printf '%s\n' "${missing[@]}"
  exit 1
fi
echo "DOCS ok refs=$refs"
