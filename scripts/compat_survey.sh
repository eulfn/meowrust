#!/usr/bin/env bash
# What a released meow-shell makes of the web: 25 real, mostly static pages, each loaded on its own in
# `--frames 2` mode under a private headless weston, recording per site the load result, the time to
# the first frame, the wall time of the run, whether the shell crashed, and how many JavaScript errors
# the page's scripts logged.
#
# This is not a test and deliberately outside the gate: it needs the network, and what it records is
# what the network and those 25 sites said on one day, not a property of this tree. Nothing here is a
# pass/fail criterion — the script exits 0 once it has run, whatever the pages did.
#
# The numbers it prints are the ones a finding quotes. `first ms` is the shell's own `first frame
# <n> ms` line — the time a person waits for something to appear — with `-` for a run that painted no
# frame (a load error, say). The wall time is the whole `--frames 2` run (process start, fetch, parse,
# style, layout, two paints, and every script or sub-resource it waited for after the first paint), so
# it is an upper bound on that time, not the number to quote for perceived speed. Sub-resources (CSS,
# images, scripts that arrive late) are not necessarily in it: the run ends after the second frame.
# The peak KiB column is the run's resident high-water mark as its parent saw it (`ru_maxrss`), the
# number to quote when the question is memory; the wall time now spans the python3 wrapper too (about
# 20 ms of startup).
#
# Screenshots are not taken: the headless path has no trigger for one (D53's Ctrl+Shift+S is a key
# press, and this binary has no flag for it). F011 records that as a gap with a proposed task.
#
# Usage: scripts/compat_survey.sh [--out DIR] [--no-build]
#   --out DIR   keep each run's stdout/stderr, the table, the summary and each site's browser profile
#               there (default: a fresh temp dir, named in the last line so the files can be read
#               afterwards; the profiles themselves are removed per site unless --out was given, and
#               the warm shader cache — tens of MB — is dropped unless --out was given)
#   --no-build  skip `cargo build --release -p meow-shell` (for a caller that just built it)
#
# Exit codes: 0 the survey ran; 3 weston is not on PATH; 1 the release binary is missing or the build
# failed; 2 usage.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd)
cd "$ROOT"

FRAMES=2
TIMEOUT=${TIMEOUT:-45}
OUT=""
BUILD=1
# A caller who names --out wants the files afterwards; the per-site browser profiles are files too.
KEEP_PROFILES=0

while [ $# -gt 0 ]; do
  case "$1" in
    --out)
      OUT=${2:?--out needs a directory}
      KEEP_PROFILES=1
      shift 2
      ;;
    --no-build)
      BUILD=0
      shift
      ;;
    *)
      echo "usage: scripts/compat_survey.sh [--out DIR] [--no-build]" >&2
      exit 2
      ;;
  esac
done

say() { echo "compat_survey: $*" >&2; }
fail() { say "FAIL $*"; exit 1; }

# The 25 pages, as `name<TAB>url`. Mostly static on purpose: a survey of pages that need a script to
# show anything says more about the JavaScript engine than about the loader, style and layout path
# this round is about. The ones that do need scripts are here because a browser is judged by them too.
SITES=$(cat <<'EOF'
example-com	https://example.com/
wikipedia-article	https://en.wikipedia.org/wiki/Rust_(programming_language)
info-cern	https://info.cern.ch/
gnu	https://www.gnu.org/
debian	https://www.debian.org/
cnn-lite	https://lite.cnn.com/
npr-text	https://text.npr.org/
hacker-news	https://news.ycombinator.com/
lobsters	https://lobste.rs/
old-reddit	https://old.reddit.com/
duckduckgo-html	https://html.duckduckgo.com/html/?q=rust+programming
rust-lang	https://www.rust-lang.org/
docs-rs	https://docs.rs/ureq/latest/ureq/
crates-io	https://crates.io/crates/ureq
github-readme	https://github.com/rust-lang/rust/blob/master/README.md
arch-wiki	https://wiki.archlinux.org/title/Main_page
man7-grep	https://man7.org/linux/man-pages/man1/grep.1.html
mozilla	https://www.mozilla.org/
w3c	https://www.w3.org/
craigslist	https://seattle.craigslist.org/
kernel-org	https://www.kernel.org/
lwn	https://lwn.net/
plain-css	https://motherfuckingwebsite.com/
rust-blog	https://blog.rust-lang.org/
bbc-news	https://www.bbc.com/news
EOF
)
COUNT=$(printf '%s\n' "$SITES" | grep -c .)
if [ "$COUNT" -ne 25 ]; then
  fail "the list has $COUNT sites, not 25"
fi

# The release binary, as the finding says: a debug build is not what a user runs.
if [ "$BUILD" -eq 1 ]; then
  say "building meow-shell --release"
  if ! cargo build --release -q -p meow-shell >&2; then
    fail "cargo build --release -p meow-shell failed"
  fi
fi
SHELL_BIN=${MEOW_SHELL_BIN:-$ROOT/target/release/meow-shell}
[ -x "$SHELL_BIN" ] || fail "no executable at $SHELL_BIN"

# weston on PATH, as in scripts/headless_window.sh: no compositor means no window, so this is a
# non-zero exit rather than a survey full of unexplained failures.
if ! command -v weston >/dev/null 2>&1; then
  say "SKIP weston not found on PATH"
  exit 3
fi

if [ -z "$OUT" ]; then
  OUT=$(mktemp -d /tmp/mw-survey.XXXXXX)
fi
mkdir -p "$OUT"
# The timings below are only as good as the machine they were taken on, so the load average is
# recorded with them: a laptop compiling something else turns a 1 s page into a 30 s one.
LOAD_START=$(cut -d' ' -f1-3 /proc/loadavg)
say "runs in $OUT; binary $SHELL_BIN ($("$SHELL_BIN" --version 2>/dev/null || echo 'no --version'))"
say "load average $LOAD_START"

# One weston for the whole survey: its own runtime dir, its own socket, and only the PID started here
# is killed (never `pkill weston`). A short `/tmp` prefix keeps the socket path inside the 108-byte
# `sun_path` limit, as headless_window.sh explains.
RUNTIME_DIR=$(mktemp -d /tmp/mw.XXXXXX)
SOCKET="mws-$$"
SOCKET_PATH=$RUNTIME_DIR/$SOCKET
WESTON_LOG=$RUNTIME_DIR/weston.log
WESTON_PID=""
cleanup() {
  if [ -n "$WESTON_PID" ] && kill -0 "$WESTON_PID" 2>/dev/null; then
    kill "$WESTON_PID" 2>/dev/null || true
    wait "$WESTON_PID" 2>/dev/null || true
  fi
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
say "compositor up after $((waited * 100)) ms"

TABLE=$OUT/table.md
SUMMARY=$OUT/summary.txt
NOTES=$OUT/notes.txt
: >"$TABLE"
: >"$SUMMARY"
: >"$NOTES"
echo "| site | url | result | frames | wall ms | first ms | js errors | sub-res errors | console | note | peak KiB |" >>"$TABLE"
echo "|---|---|---|---|---|---|---|---|---|---|---|" >>"$TABLE"

ok=0
error=0
crash=0
timeout_count=0
peak_total=0
mkdir -p "$OUT/profiles"
# The Mesa shader cache a first run of a site must build costs about a second (six runs of
# https://example.com/: 1735 ms median with an empty XDG_CACHE_HOME, 465 ms with a warm shared one), so
# one untimed run warms a cache shared by the whole survey; HOME, CONFIG, DATA and STATE stay fresh per
# site, so cookies, session and storage still cannot cross sites, and the shader cache holds compiled
# programs, not page data.
CACHE=$OUT/cache
mkdir -p "$CACHE"
WARM_PROFILE=$OUT/profiles/.warmup
mkdir -p "$WARM_PROFILE/home" "$WARM_PROFILE/config" "$WARM_PROFILE/data" "$WARM_PROFILE/state"
WARM_URL=$(printf '%s\n' "$SITES" | head -n1 | cut -f2)
[ -n "$WARM_URL" ] || fail "no first site to warm the cache with"
timeout "$TIMEOUT" env -u DISPLAY -u WAYLAND_SOCKET XDG_RUNTIME_DIR="$RUNTIME_DIR" \
  WAYLAND_DISPLAY="$SOCKET" HOME="$WARM_PROFILE/home" XDG_CONFIG_HOME="$WARM_PROFILE/config" \
  XDG_DATA_HOME="$WARM_PROFILE/data" XDG_STATE_HOME="$WARM_PROFILE/state" \
  XDG_CACHE_HOME="$CACHE" "$SHELL_BIN" --frames "$FRAMES" "$WARM_URL" \
  >"$OUT/warmup.out" 2>"$OUT/warmup.err" || true
rm -rf "$WARM_PROFILE"
while IFS=$'\t' read -r name url; do
  [ -n "$name" ] || continue
  # Every run gets a fresh HOME, config, data and state dir of its own: the shell reads them, so with
  # the caller's they would restore the previous site's tabs (its session) and write history, session
  # and localStorage into the owner's real profile. The cache is the survey's one shared dir (above).
  PROFILE=$OUT/profiles/$name
  rm -rf "$PROFILE"
  mkdir -p "$PROFILE/home" "$PROFILE/config" "$PROFILE/data" "$PROFILE/state"
  start=$(date +%s%N)
  rc=0
  # One python3 per site waits for `timeout` and reads its RUSAGE_CHILDREN high-water mark, which
  # carries the shell's peak (bench.sh measures the same way), then exits with the run's own code, so
  # the result and crash logic below reads what `timeout` said. `ru_maxrss` is KiB on Linux and starts
  # at the wrapper's own fork image (a few MiB), which a browser run swamps.
  python3 - "$OUT/$name.peak" "$TIMEOUT" "$SHELL_BIN" "$FRAMES" "$url" "$OUT/$name.out" \
    "$OUT/$name.err" "$RUNTIME_DIR" "$SOCKET" "$PROFILE" "$CACHE" <<'PY' || rc=$?
import os
import resource
import subprocess
import sys

peak_file, timeout_s, shell, frames, url, out, err, runtime, socket, profile, cache = sys.argv[1:12]
env = dict(os.environ)
# The private compositor above and the fresh profile: nothing of the caller's session may leak in;
# only the shader cache is shared between the sites.
env.pop("DISPLAY", None)
env.pop("WAYLAND_SOCKET", None)
env.update(
    XDG_RUNTIME_DIR=runtime,
    WAYLAND_DISPLAY=socket,
    HOME=f"{profile}/home",
    XDG_CONFIG_HOME=f"{profile}/config",
    XDG_DATA_HOME=f"{profile}/data",
    XDG_STATE_HOME=f"{profile}/state",
    XDG_CACHE_HOME=cache,
)
with open(out, "wb") as stdout, open(err, "wb") as stderr:
    try:
        # `-k 5`: a shell that ignored SIGTERM would otherwise hold the survey open past its timeout.
        proc = subprocess.Popen(
            ["timeout", "-k", "5", timeout_s, shell, "--frames", str(frames), url],
            env=env,
            stdout=stdout,
            stderr=stderr,
        )
        try:
            rc = proc.wait()
        except KeyboardInterrupt:
            # Ctrl+C: ask `timeout` to stop its shell and wait for it, so the survey's EXIT trap kills
            # weston only once the run is gone; subprocess.run would SIGKILL `timeout` after 0.25 s and
            # leave meow-shell running with no watchdog.
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            raise
    except OSError as e:
        # The run never started (`timeout` missing, say): the reason goes into this site's .err, not
        # only the survey's stderr, so the table's note and the kept file agree.
        stderr.write(f"compat_survey: could not start the run: {e}\n".encode())
        rc = 1
with open(peak_file, "w") as peak:
    peak.write(str(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss))
# A child killed by a signal comes back negative; report it as $? would have.
sys.exit(rc if rc >= 0 else 128 - rc)
PY
  end=$(date +%s%N)
  ms=$(( (end - start) / 1000000 ))
  peak=$(cat "$OUT/$name.peak" 2>/dev/null || true)
  case "$peak" in
    '' | *[!0-9]*) peak=0 ;;
  esac
  peak_total=$((peak_total + peak))

  frames=$(sed -nE 's/^rendered ([0-9]+) frames$/\1/p' "$OUT/$name.out" | head -n1)
  frames=${frames:-0}
  # Time to the first frame, as the shell printed it in --frames mode; a run that painted none has no
  # line, and the cell says so.
  first=$(sed -nE 's/^first frame ([0-9]+) ms$/\1/p' "$OUT/$name.out" | head -n1)
  first=${first:--}
  js=$(grep -cE '^meow-js: ' "$OUT/$name.err" || true)
  # Sub-resources the provider refused ("meow-net: dropped <url>: <why>") and console output: the
  # first is a piece of the page that is missing, the second is the page talking, not failing.
  sub=$(grep -cE '^meow-net: ' "$OUT/$name.err" || true)
  console=$(grep -cE '^meow-js console: ' "$OUT/$name.err" || true)
  note=$(grep -m1 -E '^meow-shell: ' "$OUT/$name.err" | sed 's/^meow-shell: //' || true)
  if grep -qE 'panicked at' "$OUT/$name.err"; then
    result="crash"
    note=$(grep -m1 -E 'panicked at' "$OUT/$name.err" | sed 's/.*panicked at //' || true)
    crash=$((crash + 1))
  elif [ "$rc" -ge 128 ]; then
    # `timeout` passes a child's own signal death through as 128+N; a SIGABRT or SIGSEGV after the
    # frames were rendered is still a crash, whatever the stdout says.
    result="crash"
    note="killed by signal $((rc - 128))"
    grep -qE 'dumped core' "$OUT/$name.err" && note="$note (core dumped)"
    crash=$((crash + 1))
  elif [ "$rc" -eq 0 ] && [ "$frames" = "$FRAMES" ]; then
    result="ok"
    ok=$((ok + 1))
  elif [ "$rc" -eq 124 ]; then
    result="timeout"
    note="no exit within ${TIMEOUT}s"
    timeout_count=$((timeout_count + 1))
  else
    result="error"
    if [ -z "$note" ]; then
      if [ "$frames" = "$FRAMES" ]; then
        note="exit $rc after rendering $frames frames"
      else
        note="exit $rc, no 'rendered' line"
      fi
    fi
    error=$((error + 1))
  fi

  # The table's note is one line; `|` would end the cell.
  note=$(printf '%s' "$note" | tr -d '\r' | tr '|' '/' | cut -c1-120)
  printf '| %s | %s | %s | %s/%s | %s | %s | %s | %s | %s | %s | %s |\n' \
    "$name" "$url" "$result" "$frames" "$FRAMES" "$ms" "$first" "$js" "$sub" "$console" "$note" "$peak" >>"$TABLE"
  if [ "$result" != "ok" ]; then
    printf '%s\n' "$note" >>"$NOTES"
  fi
  say "$name: $result in ${ms}ms (js=$js)"
  # The profile's own files are kept only when the caller asked for the output directory; the run's
  # stdout and stderr stay either way.
  if [ "$KEEP_PROFILES" -eq 0 ]; then
    rm -rf "$PROFILE"
  fi
done <<<"$SITES"

# The warm shader cache is tens of MB of Mesa state and is only worth keeping with the rest of an
# --out run; without one, the temp dir keeps the table, the summary and every run's output, not this.
[ "$KEEP_PROFILES" -eq 1 ] || rm -rf "$CACHE"

# The middle of each timing column, so a finding can quote one number over the 25 sites: the median
# wall time and the median time to the first frame — `-` when no run printed one. `ok k/n` is the
# loaded count the last line of the summary starts with.
column() { # column <number>
  awk -F'|' -v c="$1" '$4 ~ /(ok|error|timeout|crash)/ && $c ~ /[0-9]/ { gsub(/ /, "", $c); print $c }' "$TABLE"
}
median() { # the middle number of stdin, one per line; `-` when there is none
  sort -n | awk '{ v[NR] = $1 } END { if (NR == 0) print "-"; else print v[int((NR + 1) / 2)] }'
}
median_wall=$(column 6 | median)
median_first=$(column 7 | median)
echo "median wall $median_wall ms, first $median_first ms, ok $ok/$COUNT" >>"$TABLE"

{
  echo "sites: $COUNT  ok: $ok  error: $error  crash: $crash  timeout: $timeout_count  peak KiB total: $peak_total"
  echo "binary: $SHELL_BIN"
  echo "frames asked: $FRAMES   per-run timeout: ${TIMEOUT}s"
  echo "load average: at start $LOAD_START; at end $(cut -d' ' -f1-3 /proc/loadavg)"
  echo
  echo "distinct notes for the runs that did not render, most frequent first:"
  sort "$NOTES" | uniq -c | sort -rn
} >>"$SUMMARY"

cat "$TABLE"
echo
say "summary in $SUMMARY"
say "runs kept in $OUT"
