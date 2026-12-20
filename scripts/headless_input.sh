#!/usr/bin/env bash
# D452: prove that real input reaches a page through winit, with no interactive session. Like
# headless_window.sh it starts its own headless weston (`--backend=headless --renderer=gl`) in its own
# XDG_RUNTIME_DIR, then runs `meow-shell --frames 4 --input-probe` on tests/fixtures/input_probe.html.
# After the page has painted and its script has focused `<input id=probe>`, the shell feeds its own
# `window_event` a pointer move, a wheel turn down and the keys m-e-o-w, the winit events a person
# would make, and prints `input-probe: scrolled=<y> typed=<text>` a frame later.
#
# It fails loudly unless the shell exits 0, prints exactly one probe line, the viewport scrolled
# (y > 0), and the input holds exactly `meow`. Exit codes: 0 the proof held; the shell's own code when
# the run fails; 1 for a failed check or a timeout; 3 when weston is not on PATH.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd)
cd "$ROOT"

FRAMES=4
PAGE=tests/fixtures/input_probe.html
WANT_TEXT=meow
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
SHELL_BIN=$TARGET_DIR/debug/meow-shell

say() { echo "headless_input: $*" >&2; }
fail() { say "FAIL $*"; exit 1; }

# 1. Prerequisite: weston on PATH. A caller that wants to tolerate a missing compositor (T25's test)
#    checks `command -v weston` itself; here it is a non-zero exit. The headless backend module is
#    not looked up by path: weston keeps it under its own prefix (NixOS, e.g.), not under `/usr/lib`,
#    and a weston that cannot load it dies before creating its socket — the wait below names it and
#    prints its log, so a missing backend still fails loudly without hard-coding a prefix.
if ! command -v weston >/dev/null 2>&1; then
  say "SKIP weston not found on PATH"
  exit 3
fi
WESTON_VERSION=$(weston --version 2>/dev/null | head -n1)

# Build if the binary is missing or stale. -q keeps the build from mixing into captured output.
if ! cargo build -q --locked --workspace --bin meow-shell >&2; then
  fail "cargo build --locked --workspace --bin meow-shell failed"
fi
[ -x "$SHELL_BIN" ] || fail "no executable at $SHELL_BIN after cargo build"

# 2. Its own runtime dir and its own weston. Never touch another script's or the user's
#    XDG_RUNTIME_DIR, and never `pkill weston` — only the PID started here is killed (trap below).
#    A short, fixed `/tmp/mw.XXXXXX` prefix, not `$TMPDIR`: a deep TMPDIR (a nix-shell, say) makes
#    the socket path exceed the 108-byte `sun_path` limit and weston refuses to start.
RUNTIME_DIR=$(mktemp -d /tmp/mw.XXXXXX)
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

# 3. Run the shell against that socket, under a 60 s timeout: a window that never gets a frame
#    callback (occluded, or a compositor that stops sending frame events) must not hang the proof.
#    Its own XDG_RUNTIME_DIR/WAYLAND_DISPLAY, and DISPLAY/WAYLAND_SOCKET cleared so a real session's
#    compositor can never be what is measured.
if timeout 60 env -u DISPLAY -u WAYLAND_SOCKET XDG_RUNTIME_DIR="$RUNTIME_DIR" \
  WAYLAND_DISPLAY="$SOCKET" "$SHELL_BIN" --frames "$FRAMES" --input-probe "$PAGE" \
  >"$STDOUT_LOG" 2>"$STDERR_LOG"; then
  SHELL_RC=0
else
  SHELL_RC=$?
fi
cat "$STDOUT_LOG"
cat "$STDERR_LOG" >&2
# `timeout` uses 124 for "it timed out", which is not one of the shell's own codes, so name the
# timeout as the timeout rather than passing 124 off as the shell's failure.
if [ "$SHELL_RC" -eq 124 ]; then
  fail "meow-shell timed out after 60 s (timeout's own exit code, not the shell's)"
fi
say "meow-shell exited $SHELL_RC"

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

# 6. The probe's own line: exactly one, a scroll past 0, and the keys typed into the input.
probe_lines=$(grep -cE '^input-probe: ' "$STDOUT_LOG" || true)
if [ "$probe_lines" -ne 1 ]; then
  fail "expected exactly one 'input-probe: ' line, got $probe_lines"
fi
probe_line=$(grep -E '^input-probe: ' "$STDOUT_LOG")
scrolled=$(sed -nE 's/^input-probe: scrolled=([^ ]+) typed=.*$/\1/p' <<<"$probe_line")
typed=$(sed -nE 's/^input-probe: scrolled=[^ ]+ typed=(.*)$/\1/p' <<<"$probe_line")
if ! awk -v y="$scrolled" 'BEGIN { exit !(y + 0 > 0) }'; then
  fail "the wheel did not scroll the page: $probe_line"
fi
if [ "$typed" != "$WANT_TEXT" ]; then
  fail "the input holds '$typed', expected '$WANT_TEXT': $probe_line"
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

say "PROVED scrolled=$scrolled typed=$typed adapter='$adapter_line'"
exit 0
