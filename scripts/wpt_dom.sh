#!/usr/bin/env bash
# Run WPT's dom/nodes tests under meow-shell and report, per file, how many of testharness.js's
# assertions passed. A measurement, not a gate: the exit code says whether the sweep ran (0), weston
# is missing (3) or a prerequisite is missing (1); a failing test does not change it.
#
# Each test page is rewritten next to itself (hidden `.wpt-` copy, so its relative `support/` scripts
# still resolve): `/resources/testharness.js` becomes the file's text inlined, and
# `/resources/testharnessreport.js` becomes a reporter that prints one `WPT <status> <name>` line per
# result and `WPT DONE` when the harness completes; meow-js prints those to stderr as
# `meow-js console: log: WPT ...`. `--frames 3` under a private headless weston, exactly as
# scripts/compat_survey.sh starts one, with a fresh profile per file.
#
# WPT is a gitignored sparse clone (`ref/wpt`, pinned); set `WPT_DIR` when your checkout has none:
#
#     WPT_DIR=/path/to/ref/wpt scripts/wpt_dom.sh [file.html ...]
#
# Files skipped: `*-manual`, any page with an `<iframe` or `window.open(`, and pages with no
# testharness.js tag (crash tests and support pages). Usage: scripts/wpt_dom.sh [name.html ...].

set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
WPT=${WPT_DIR:-$ROOT/ref/wpt}
NODES=$WPT/dom/nodes
HARNESS=$WPT/resources/testharness.js
TIMEOUT=${WPT_TIMEOUT:-20}
FRAMES=${WPT_FRAMES:-3}
SHELL_BIN=${MEOW_SHELL_BIN:-$ROOT/target/release/meow-shell}
OUT=${WPT_OUT:-$(mktemp -d /tmp/mw-wpt.XXXXXX)}

say() { echo "wpt_dom: $*"; }
fail() {
  say "$*"
  exit 1
}

[ -d "$NODES" ] || fail "no dom/nodes under $WPT (git -C $WPT sparse-checkout add dom/nodes resources, or set WPT_DIR)"
[ -f "$HARNESS" ] || fail "no testharness.js at $HARNESS"
[ -x "$SHELL_BIN" ] || fail "no executable at $SHELL_BIN (cargo build --release -p meow-shell)"
command -v weston >/dev/null 2>&1 || {
  say "SKIP weston not found on PATH"
  exit 3
}
mkdir -p "$OUT/profiles"

# One weston for the whole sweep: its own runtime dir, its own socket, only the PID started here is
# killed. The short `/tmp` prefix keeps the socket path inside the 108-byte `sun_path` limit.
RUNTIME_DIR=$(mktemp -d /tmp/mw.XXXXXX)
SOCKET="mwpt-$$"
SOCKET_PATH=$RUNTIME_DIR/$SOCKET
WESTON_LOG=$RUNTIME_DIR/weston.log
WESTON_PID=""
# The page copy the loop is running, so an interrupted run does not leave it in the WPT clone.
CURRENT_COPY=""
cleanup() {
  if [ -n "$WESTON_PID" ] && kill -0 "$WESTON_PID" 2>/dev/null; then
    kill "$WESTON_PID" 2>/dev/null || true
    wait "$WESTON_PID" 2>/dev/null || true
  fi
  [ -n "$CURRENT_COPY" ] && rm -f "$CURRENT_COPY"
  rm -rf "$RUNTIME_DIR"
}
trap cleanup EXIT

XDG_RUNTIME_DIR="$RUNTIME_DIR" weston --backend=headless --renderer=gl \
  --socket="$SOCKET" --no-config >"$WESTON_LOG" 2>&1 &
WESTON_PID=$!
waited=0
while [ ! -S "$SOCKET_PATH" ]; do
  if ! kill -0 "$WESTON_PID" 2>/dev/null; then
    say "weston exited before creating $SOCKET_PATH"
    cat "$WESTON_LOG" >&2 || true
    exit 1
  fi
  waited=$((waited + 1))
  if [ "$waited" -gt 150 ]; then
    say "weston did not create $SOCKET_PATH within 15 s"
    cat "$WESTON_LOG" >&2 || true
    exit 1
  fi
  sleep 0.1
done
say "compositor up after $((waited * 100)) ms; output in $OUT"

# Write `<page>` as a runnable copy with the harness inlined and the reporter installed. Fails when the
# page has no harness tag (the caller counts it as skipped).
rewrite() {
  python3 - "$1" "$HARNESS" "$2" <<'PY'
import re, sys

src, harness, out = sys.argv[1:4]
html = open(src, encoding="utf-8", errors="replace").read()
js = open(harness, encoding="utf-8", errors="replace").read()
reporter = (
    "<script>\n"
    "var WPT_STATUS = ['PASS', 'FAIL', 'TIMEOUT', 'NOTRUN', 'PRECONDITION_FAILED'];\n"
    'add_result_callback(function (t) {\n'
    '  console.log("WPT " + (WPT_STATUS[t.status] || t.status) + " " + t.name);\n'
    "});\n"
    'add_completion_callback(function () { console.log("WPT DONE"); });\n'
    "</script>"
)
tag = r'<script[^>]*\bsrc=["\']?(?:\.\./)*/resources/testharness\.js["\']?[^>]*>\s*</script>'
html, n = re.subn(tag, lambda _m: "<script>\n" + js + "\n</script>", html, count=1)
if n == 0:
    sys.exit(3)
report = r'<script[^>]*\bsrc=["\']?(?:\.\./)*/resources/testharnessreport\.js["\']?[^>]*>\s*</script>'
html, n = re.subn(report, lambda _m: reporter, html, count=1)
if n == 0:
    # A page that loads only testharness.js keeps its own report tag shapes out of the way.
    inline = "<script>\n" + js + "\n</script>"
    html = html.replace(inline, inline + reporter, 1)
open(out, "w", encoding="utf-8").write(html)
PY
}

# The pages to run: the arguments when given, else every top-level dom/nodes page that is a harness
# test and does not need a second browsing context.
pages=()
if [ "$#" -gt 0 ]; then
  for name in "$@"; do pages+=("$NODES/$name"); done
else
  while IFS= read -r page; do pages+=("$page"); done \
    < <(find "$NODES" -maxdepth 1 -name '*.html' ! -name '.wpt-*' | sort)
fi

rows=$OUT/rows.tsv
: >"$rows"
ran=0
passed=0
failed=0
asserts=0
no_done=0
crashed=0
timed_out=0
skipped=0
budget=0

for page in "${pages[@]}"; do
  base=$(basename "$page")
  case "$base" in
    *-manual*)
      skipped=$((skipped + 1))
      printf '%s\tSKIP manual\t0\t0\t0\n' "$base" >>"$rows"
      continue
      ;;
  esac
  if grep -qE '<iframe|window\.open\(' "$page"; then
    skipped=$((skipped + 1))
    printf '%s\tSKIP iframe/window.open\t0\t0\t0\n' "$base" >>"$rows"
    continue
  fi
  copy=$NODES/.wpt-$base
  CURRENT_COPY=$copy
  if ! rewrite "$page" "$copy" 2>/dev/null; then
    rm -f "$copy"
    skipped=$((skipped + 1))
    printf '%s\tSKIP no harness\t0\t0\t0\n' "$base" >>"$rows"
    continue
  fi

  profile=$OUT/profiles/$base
  rm -rf "$profile"
  mkdir -p "$profile/home" "$profile/config" "$profile/data" "$profile/state" "$profile/cache"
  rc=0
  timeout "$TIMEOUT" env -u DISPLAY -u WAYLAND_SOCKET \
    XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$SOCKET" \
    HOME="$profile/home" XDG_CONFIG_HOME="$profile/config" XDG_DATA_HOME="$profile/data" \
    XDG_STATE_HOME="$profile/state" XDG_CACHE_HOME="$profile/cache" \
    "$SHELL_BIN" --frames "$FRAMES" "$copy" >"$OUT/$base.out" 2>"$OUT/$base.err" || rc=$?
  rm -f "$copy"
  CURRENT_COPY=""
  ran=$((ran + 1))
  grep -q 'script budget exceeded' "$OUT/$base.err" && budget=$((budget + 1)) || true

  # `meow-js console: log: WPT <status> <name>` is one test result; count PASS apart from the rest.
  results=$OUT/$base.results
  sed -n 's/^meow-js console: log: WPT //p' "$OUT/$base.err" >"$results"
  done_line=0
  if grep -qx 'DONE' "$results"; then
    done_line=1
  fi
  grep -v '^DONE$' "$results" >"$results.t" || true
  mv "$results.t" "$results"
  file_total=$(wc -l <"$results")
  file_pass=$(grep -c '^PASS ' "$results" || true)
  file_fail=$((file_total - file_pass))
  passed=$((passed + file_pass))
  failed=$((failed + file_fail))
  asserts=$((asserts + file_total))

  if [ "$rc" -eq 124 ]; then
    timed_out=$((timed_out + 1))
    result="TIMEOUT"
  # Only the panic hook's own lines are crashes; other `meow-shell:` lines (a request still in
  # flight, a refused form action, a read-only session) are the shell talking, not dying.
  elif [ "$rc" -ge 128 ] \
    || grep -qE '^meow-shell: (crash report|could not write a crash report)' "$OUT/$base.err"; then
    crashed=$((crashed + 1))
    result="CRASH rc=$rc"
  elif [ "$done_line" -eq 0 ]; then
    no_done=$((no_done + 1))
    result="no WPT DONE rc=$rc"
  else
    result="ok"
  fi
  printf '%s\t%s\t%s\t%s\t%s\n' "$base" "$result" "$file_pass" "$file_fail" "$file_total" >>"$rows"
done

awk -F'\t' '{printf "%-58s %-20s %4s %4s %4s\n", $1, $2, $3, $4, $5}' "$rows"
echo
echo "files run:   $ran"
echo "files skip:  $skipped (manual, iframe/window.open, no harness)"
echo "no DONE:     $no_done"
echo "crashed:     $crashed"
echo "timed out:   $timed_out (limit ${TIMEOUT}s)"
echo "budget hits: $budget (a file whose script hit the 2 s / 5 s JS budget)"
echo "asserts:     $passed passed, $failed failed, $asserts total"
say "results in $OUT"
