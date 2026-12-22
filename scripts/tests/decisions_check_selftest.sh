#!/usr/bin/env bash
# Proves scripts/decisions_check.sh refuses the merge damage it exists for: two headings over one
# entry, two entries sharing a number, a numbered heading with no body, and a dated entry with no
# `Date:` line or no blank line before the next heading. Each case is planted in a scratch copy
# under $TMPDIR; docs/DECISIONS.md itself is only read.
set -uo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
SCRIPTS=$(dirname "$HERE")
PROJ=$(dirname "$SCRIPTS")
CHECK=$SCRIPTS/decisions_check.sh
DOC=$PROJ/docs/DECISIONS.md

TMP_ROOT=${1:-${TMPDIR:-$PROJ/target}}
mkdir -p "$TMP_ROOT"
TMP=$(mktemp -d "$TMP_ROOT/decisions-selftest.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

checks=0
failed=0
ok() { checks=$((checks + 1)); printf 'ok %d - %s\n' "$checks" "$1"; }
bad() { checks=$((checks + 1)); failed=1; printf 'not ok %d - %s\n' "$checks" "$1"; }

refused() { # refused <name> <planted copy> <line the report must name>
  if ! out=$(bash "$CHECK" "$2" 2>&1); then
    if printf '%s\n' "$out" | grep -q "$3"; then ok "$1"; else bad "$1: refused, but not for the planted reason: $out"; fi
  else
    bad "$1: accepted the planted damage"
  fi
}

# The tree's own log is the baseline: a checker that refuses everything would pass every case below.
if out=$(bash "$CHECK" "$DOC" 2>&1); then
  ok "the tree's own log passes"
else
  bad "the tree's own log passes: $out"
fi

# One entry, both sides' heading: the copy repeats the first decision heading.
awk '!done && /^## D[0-9]+: / { print; print; done = 1; next } { print }' "$DOC" >"$TMP/two-headings.md"
refused "a duplicated heading is refused" "$TMP/two-headings.md" "carries no body\|repeats the heading"

# Two entries over one number: the copy renumbers the second decision to the first's.
awk '
  { line[NR] = $0 }
  END {
    first = ""; second = ""
    for (i = 1; i <= NR; i++) {
      if (line[i] ~ /^## D[0-9]+: / && first == "") first = i
      else if (line[i] ~ /^## D[0-9]+: / && second == "") { second = i; break }
    }
    num = line[first]; sub(/^## D/, "", num); sub(/:.*/, "", num)
    for (i = 1; i <= NR; i++) {
      if (i == second) sub(/^## D[0-9]+/, "## D" num, line[i])
      print line[i]
    }
  }
' "$DOC" >"$TMP/two-entries.md"
refused "a shared number is refused" "$TMP/two-entries.md" "repeats the heading"

# A heading a merge left without its number.
awk '!done && /^## D[0-9]+: / { print ""; print "## a decision with no number"; print; done = 1; next } { print }' \
  "$DOC" >"$TMP/unnumbered.md"
refused "an unnumbered heading is refused" "$TMP/unnumbered.md" "is not .## D"

# A numbered heading with nothing under it.
awk '!done && /^## D[0-9]+: / { print ""; print "## D9999: a planted heading with no body"; print ""; print; done = 1; next } { print }' \
  "$DOC" >"$TMP/no-body.md"
refused "a heading with no body is refused" "$TMP/no-body.md" "carries no body"

# The first entry from the dated range (D500 on), used by the two date-line cases below.
FIRST=$(awk '
  /^## D[0-9]+: / {
    num = $2
    sub(/^D/, "", num)
    sub(/:.*/, "", num)
    if (num + 0 >= 500) { print num; exit }
  }
' "$DOC")

# A dated entry whose Date line a merge dropped.
awk -v want="$FIRST" '
  { line[NR] = $0 }
  END {
    for (i = 1; i <= NR; i++) if (line[i] ~ /^## D[0-9]+: /) { h[++n] = i; num[n] = line[i] }
    for (k = 1; k <= n; k++) {
      s = num[k]; sub(/^## D/, "", s); sub(/:.*/, "", s)
      if (s == want) {
        j = (k < n) ? h[k + 1] - 1 : NR
        while (j > h[k] && line[j] == "") j--
        drop = j
        break
      }
    }
    for (i = 1; i <= NR; i++) if (i != drop) print line[i]
  }
' "$DOC" >"$TMP/no-date.md"
refused "a dated entry with no Date line is refused" "$TMP/no-date.md" "D$FIRST.*Date"

# A dated entry whose blank separator before the next heading a merge ate.
awk -v want="$FIRST" '
  { line[NR] = $0 }
  END {
    for (i = 1; i <= NR; i++) if (line[i] ~ /^## D[0-9]+: /) { h[++n] = i; num[n] = line[i] }
    for (k = 1; k <= n; k++) {
      s = num[k]; sub(/^## D/, "", s); sub(/:.*/, "", s)
      if (s == want) { drop = (k < n) ? h[k + 1] - 1 : 0; break }
    }
    for (i = 1; i <= NR; i++) if (i != drop) print line[i]
  }
' "$DOC" >"$TMP/no-blank.md"
refused "a dated entry with no blank line before the next heading is refused" "$TMP/no-blank.md" "D$FIRST.*blank"

if [ "$failed" -ne 0 ]; then
  echo "decisions_check_selftest: FAIL $checks checks"
  exit 1
fi
echo "decisions_check_selftest: ok $checks checks"
