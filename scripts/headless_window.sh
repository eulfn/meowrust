#!/usr/bin/env bash
# R26/R30: prove the meow-shell window path with no interactive session, under a private headless
# weston. Starting the compositor itself, rather than assuming one, is the whole point: the shell it
# runs in has no display, so this is the check that a window really opens.
#
# It starts its own weston (`--backend=headless --renderer=gl`, the only renderer that advertises
# `zwp_linux_dmabuf_v1`, D16) in its own XDG_RUNTIME_DIR, runs `meow-shell --frames 2` against that
# socket, and fails unless the shell rendered exactly 2 frames on a non-CPU adapter.
#
# Exit codes: 0 the proof held; the shell's own code when it fails; 3 when a prerequisite is missing
# (weston or its headless backend) — the M2 exit criterion must not pass without the proof, so a
# missing compositor is a non-zero exit, not a skip that reports success.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd)
cd "$ROOT"

FRAMES=2
PAGE=bench/pages/medium.html
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
SHELL_BIN=$TARGET_DIR/debug/meow-shell

say() { echo "headless_window: $*" >&2; }
fail() { say "FAIL $*"; exit 1; }

# 1. Prerequisites: weston and the headless backend module it loads. A caller that wants to tolerate
#    a missing compositor (T25's test) checks `command -v weston` itself; here it is a non-zero exit.
if ! command -v weston >/dev/null 2>&1; then
  say "SKIP weston not found on PATH"
  exit 3
fi
shopt -s nullglob
BACKENDS=(/usr/lib/*/libweston-*/headless-backend.so /usr/lib/libweston-*/headless-backend.so)
shopt -u nullglob
if [ "${#BACKENDS[@]}" -eq 0 ]; then
  say "SKIP no weston headless backend module (libweston-*/headless-backend.so)"
  exit 3
fi
WESTON_VERSION=$(weston --version 2>/dev/null | head -n1)

# Build if the binary is missing or stale. -q keeps the build from mixing into captured output.
if ! cargo build -q -p meow-shell >&2; then
  fail "cargo build -p meow-shell failed"
fi
[ -x "$SHELL_BIN" ] || fail "no executable at $SHELL_BIN after cargo build"

# 2. Its own runtime dir and its own weston. Never touch another script's or the user's
#    XDG_RUNTIME_DIR, and never `pkill weston` — only the PID started here is killed (trap below).
RUNTIME_DIR=$(mktemp -d "${TMPDIR:-/tmp}/meowrust-headless.XXXXXX")
SOCKET="mw-$$"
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

say "weston: ${WESTON_VERSION:-unknown}; runtime dir $RUNTIME_DIR; socket $SOCKET"
XDG_RUNTIME_DIR="$RUNTIME_DIR" weston --backend=headless --renderer=gl \
  --socket="$SOCKET" --no-config >"$WESTON_LOG" 2>&1 &
WESTON_PID=$!

# Wait for the socket to appear (not a blind sleep); a weston that dies first is named.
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

# 3. Run the shell against that socket. Its own XDG_RUNTIME_DIR/WAYLAND_DISPLAY, and DISPLAY/
#    WAYLAND_SOCKET cleared so a real session's compositor can never be what is measured.
if env -u DISPLAY -u WAYLAND_SOCKET XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$SOCKET" \
  "$SHELL_BIN" --frames "$FRAMES" "$PAGE" >"$STDOUT_LOG" 2>"$STDERR_LOG"; then
  SHELL_RC=0
else
  SHELL_RC=$?
fi
say "meow-shell exited $SHELL_RC"
cat "$STDOUT_LOG"
cat "$STDERR_LOG" >&2

# A weston that died under the run is not the shell's failure to report.
if ! kill -0 "$WESTON_PID" 2>/dev/null; then
  say "weston died during the run"
  tail -n 20 "$WESTON_LOG" >&2 || true
  exit 1
fi

# 4. Exit with the shell's code when the run itself failed.
if [ "$SHELL_RC" -ne 0 ]; then
  exit "$SHELL_RC"
fi

# 5. A run that opens a window and exits 0 without rendering must not pass: demand exactly one
#    `rendered <N> frames` line and N == FRAMES (R26/T22's contract).
rendered_lines=$(grep -cE '^rendered [0-9]+ frames$' "$STDOUT_LOG" || true)
if [ "$rendered_lines" -ne 1 ]; then
  fail "expected exactly one 'rendered N frames' line, got $rendered_lines"
fi
rendered=$(sed -nE 's/^rendered ([0-9]+) frames$/\1/p' "$STDOUT_LOG")
if [ "$rendered" != "$FRAMES" ]; then
  fail "rendered $rendered frames, expected $FRAMES"
fi

# 6. Name the adapter and reject a software/CPU device, so llvmpipe passing as the Intel GPU is
#    impossible. The device type is the last field of the `adapter: <name> <backend> <type>` line.
adapter_lines=$(grep -cE '^adapter: ' "$STDOUT_LOG" || true)
if [ "$adapter_lines" -ne 1 ]; then
  fail "expected exactly one 'adapter: ' line, got $adapter_lines"
fi
adapter_line=$(grep -E '^adapter: ' "$STDOUT_LOG")
device_type=${adapter_line##* }
if [ "$device_type" = "Cpu" ]; then
  fail "adapter is a software/CPU device: $adapter_line"
fi

say "PROVED rendered=$rendered adapter='$adapter_line'"
exit 0
