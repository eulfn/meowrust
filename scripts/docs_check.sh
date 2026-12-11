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

if [ "$missing" -ne 0 ]; then
  echo "docs_check: FAIL $DOC"
  exit 1
fi
echo "docs_check: ok $DOC"
exit 0
