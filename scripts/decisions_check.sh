#!/usr/bin/env bash
# docs/DECISIONS.md is append-only and merged from branches, so a bad resolve leaves one entry with
# two headings, a heading with no number, or two entries sharing a number. Reads text only, needs no
# cargo. Usage: decisions_check.sh [file] (default: docs/DECISIONS.md).
set -uo pipefail

ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
FILE=${1:-$ROOT/docs/DECISIONS.md}
case $FILE in /*) ;; *) FILE=$PWD/$FILE ;; esac

if [ ! -f "$FILE" ]; then
  echo "decisions_check: no such file: $FILE"
  exit 2
fi

awk '
  { line[NR] = $0 }
  END {
    bad = 0
    decisions = 0
    for (i = 1; i <= NR; i++) {
      if (line[i] !~ /^## /) continue
      # The one section header that is not a decision: the older ones are bullets under it.
      if (line[i] == "## Earlier decisions") continue
      if (line[i] !~ /^## D[0-9]+: ./) {
        printf "%s:%d: heading is not `## D<number>: <title>`: %s\n", FILENAME, i, line[i]
        bad = 1
        continue
      }
      num = line[i]
      sub(/^## D/, "", num)
      sub(/:.*/, "", num)
      if (num in at) {
        printf "%s:%d: D%s repeats the heading at line %d\n", FILENAME, i, num, at[num]
        bad = 1
      } else {
        at[num] = i
        decisions++
      }
      if (i + 1 > NR || line[i + 1] != "") {
        printf "%s:%d: no blank line under the heading\n", FILENAME, i
        bad = 1
      } else if (i + 2 > NR || line[i + 2] == "" || line[i + 2] ~ /^## /) {
        printf "%s:%d: the heading carries no body\n", FILENAME, i
        bad = 1
      }
    }
    if (bad) {
      print "decisions_check: FAIL " FILENAME
      exit 1
    }
    printf "decisions_check: ok %d decisions\n", decisions
  }
' "$FILE"
