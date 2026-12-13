#!/usr/bin/env bash
# Every test path and backticked test-function name named in a status doc must exist.
# Non-network: it only reads the doc and greps the tree's test files.
set -uo pipefail

ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
DOC=${1:-docs/ALPHA.md}
case $DOC in /*) ;; *) DOC=$PWD/$DOC ;; esac

if [ ! -f "$DOC" ]; then
  echo "docs_check: no such document: $DOC"
  exit 2
fi

missing=0

# A path to a test file, e.g. `crates/meow-shell/tests/loading.rs`.
while read -r path; do
  if [ ! -f "$ROOT/$path" ]; then
    echo "docs_check: missing test file: $path"
    missing=1
  fi
done < <(grep -oE 'crates/[A-Za-z0-9_-]+/tests/[A-Za-z0-9_-]+\.rs' "$DOC" | sort -u)

# A backticked snake_case token is claimed to be a test function; a `fn <name>(`
# must appear in one of the tree's test files.
while read -r fn; do
  if ! grep -rqE "fn[[:space:]]+$fn[[:space:]]*\(" "$ROOT"/crates/*/tests/*.rs; then
    echo "docs_check: missing test function: $fn"
    missing=1
  fi
done < <(grep -oE '`[^`]+`' "$DOC" | tr -d '`' | grep -E '^[a-z][a-z0-9]*(_[a-z0-9]+)+$' | sort -u)

# A long line may appear only once in KNOWN_ISSUES.md: a duplicated status line is what a hunk
# applied twice leaves behind, and the prose around it repeats whole paragraphs.
KNOWN=$ROOT/docs/KNOWN_ISSUES.md
if [ -f "$KNOWN" ]; then
  while read -r line; do
    echo "docs_check: repeated line in docs/KNOWN_ISSUES.md: $line"
    missing=1
  done < <(awk 'length($0) > 60 && $0 ~ /[^[:space:]]/ { n[$0]++ } END { for (l in n) if (n[l] > 1) print l }' "$KNOWN")
fi

if [ "$missing" -ne 0 ]; then
  echo "docs_check: FAIL $DOC"
  exit 1
fi
echo "docs_check: ok $DOC"
exit 0
