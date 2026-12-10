#!/usr/bin/env bash
# F011 failure 1: the shell must not die at exit while a fetch thread is still inside TLS. The
# compatibility survey saw one page in 100 die that way — SIGABRT, exit 134, core dumped, with the main
# thread in `_dl_fini` and a worker thread in a rustls handshake — so this runs one page many times
# over and fails when any run ends on a signal.
#
# It starts its own headless weston (the same setup as `scripts/headless_window.sh`, so the runs are
# real window runs on a real page), runs `meow-shell --frames 2 <page>` RUNS times, and reports every
# exit code it saw. A run that fails to fetch never reached the network, so it cannot test the exit
# path and is retried (up to EXIT_LOOP_FETCH_RETRIES, default 4); a signal, a timeout or any other
# non-zero exit is never retried. Exit codes: 0 the loop held; 1 a run ended on a signal (>= 128),
# timed out or failed for another reason; 3 weston is not on PATH.
#
# Usage: scripts/exit_loop.sh [page] [runs]     (default: https://www.gnu.org/ 50)
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd)
cd "$ROOT"

PAGE=${1:-https://www.gnu.org/}
RUNS=${2:-50}
FRAMES=2
RUN_TIMEOUT=${EXIT_LOOP_TIMEOUT:-60}
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
SHELL_BIN=$TARGET_DIR/debug/meow-shell

say() { echo "exit_loop: $*" >&2; }
fail() { say "FAIL $*"; exit 1; }

if ! command -v weston >/dev/null 2>&1; then
  say "SKIP weston not found on PATH"
  exit 3
fi
if ! cargo build -q -p meow-shell >&2; then
  fail "cargo build -p meow-shell failed"
fi
[ -x "$SHELL_BIN" ] || fail "no executable at $SHELL_BIN after cargo build"

# Its own runtime dir and its own weston; never another script's, and only the PID started here is
# killed. A short fixed /tmp prefix keeps the socket path inside the 108-byte sun_path limit.
RUNTIME_DIR=$(mktemp -d /tmp/mw.XXXXXX)
SOCKET="mw-loop-$$"
SOCKET_PATH=$RUNTIME_DIR/$SOCKET
WESTON_LOG=$RUNTIME_DIR/weston.log
STDOUT_LOG=$RUNTIME_DIR/shell.stdout
STDERR_LOG=$RUNTIME_DIR/shell.stderr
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

say "page $PAGE, $RUNS runs of --frames $FRAMES, weston up"
signals=0
hang=0
other=0
gave_up=0
retried=0
waited_ms=0
FETCH_RETRIES=${EXIT_LOOP_FETCH_RETRIES:-4}
for i in $(seq 1 "$RUNS"); do
  run_ms=0
  attempt=0
  # A run that never reached the network cannot test the exit-under-load path. A fetch error here is
  # the machine's link (it is intermittently unreachable), not the shell, so retry only that case;
  # a signal, a timeout or any other non-zero exit is recorded on the first attempt.
  while :; do
    start=$(date +%s%N)
    if timeout "$RUN_TIMEOUT" env -u DISPLAY -u WAYLAND_SOCKET XDG_RUNTIME_DIR="$RUNTIME_DIR" \
      WAYLAND_DISPLAY="$SOCKET" "$SHELL_BIN" --frames "$FRAMES" "$PAGE" \
      >"$STDOUT_LOG" 2>"$STDERR_LOG"; then
      rc=0
    else
      rc=$?
    fi
    elapsed_ms=$(( ($(date +%s%N) - start) / 1000000 ))
    run_ms=$((run_ms + elapsed_ms))
    if [ "$rc" -ne 0 ] && [ "$rc" -lt 128 ] && [ "$rc" -ne 124 ] \
      && grep -q "failed to fetch" "$STDERR_LOG" 2>/dev/null \
      && [ "$attempt" -lt "$FETCH_RETRIES" ]; then
      attempt=$((attempt + 1))
      retried=$((retried + 1))
      continue
    fi
    break
  done
  waited_ms=$((waited_ms + run_ms))

  if [ "$rc" -ge 128 ]; then
    signals=$((signals + 1))
    say "run $i: exit $rc (a signal after ${elapsed_ms} ms) — last of stderr:"
    tail -3 "$STDERR_LOG" >&2 || true
  elif [ "$rc" -eq 124 ]; then
    hang=$((hang + 1))
    say "run $i: timed out after ${RUN_TIMEOUT} s (timeout's own 124)"
  elif [ "$rc" -ne 0 ]; then
    other=$((other + 1))
    say "run $i: exit $rc — last of stderr:"
    tail -3 "$STDERR_LOG" >&2 || true
  fi
  # The exit step names what it gave up on; counting it says how often the bound was the answer.
  if grep -q "still in flight" "$STDERR_LOG" 2>/dev/null; then
    gave_up=$((gave_up + 1))
  fi
done

say "runs=$RUNS signals=$signals timeouts=$hang other_nonzero=$other wait_gave_up=$gave_up fetch_retries=$retried mean_ms=$((waited_ms / RUNS))"
if [ "$signals" -gt 0 ]; then
  fail "$signals of $RUNS runs ended on a signal (the crash this loop exists for)"
fi
if [ "$hang" -gt 0 ]; then
  fail "$hang of $RUNS runs timed out"
fi
if [ "$other" -gt 0 ]; then
  fail "$other of $RUNS runs failed for another reason"
fi
say "OK $RUNS runs, no signal"
