#!/usr/bin/env bash
# Proves that real input reaches a page through winit, with no interactive session. Like
# headless_window.sh it starts its own headless weston (`--backend=headless --renderer=gl`) in its own
# XDG_RUNTIME_DIR, then runs `meow-shell --frames 9 --input-probe` on tests/fixtures/input_probe.html.
# After the page has painted and its script has focused `<input id=probe>`, the shell feeds its own
# `window_event` the winit events a person would make, in five steps, and prints one line after each:
#
#   1. a pointer move, a wheel turn down and the keys m-e-o-w:
#      `input-probe: scrolled=<y> typed=<text>`;
#   2. a click on the page (the field loses the focus) and a PageDown:
#      `input-probe: page-down scrolled=<y>`, past the wheel's own;
#   3. Ctrl+F, `meow`, Enter: `input-probe: find-status <title>`;
#   4. F1: `input-probe: f1-title <title>`, the help page;
#   5. Ctrl+L, `?probe=1` typed onto the page's own address, Enter:
#      `input-probe: address url=<url> title=<title>`.
#
# It fails loudly unless the shell exits 0, prints all five lines once each, and every one says what
# its step must have done. Exit codes: 0 the proof held; the shell's own code when the run fails; 1
# for a failed check or a timeout; 3 when weston is not on PATH.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd)
cd "$ROOT"

FRAMES=9
PAGE=tests/fixtures/input_probe.html
WANT_TEXT=meow
WANT_FIND="find: meow (1/1)"
WANT_F1="Help — "
WANT_URL="file://$ROOT/$PAGE?probe=1"
WANT_TITLE="input probe — "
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
#    Under ./target, not /tmp (which is RAM on this laptop) and not a deep TMPDIR (a nix-shell, say),
#    whose socket path would exceed the 108-byte `sun_path` limit and make weston refuse to start.
mkdir -p "$TARGET_DIR"
RUNTIME_DIR=$(mktemp -d "$TARGET_DIR/mw.XXXXXX")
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

# 6. The probe's own lines: one per step, each saying what its step must have done.
probe_lines=$(grep -cE '^input-probe: ' "$STDOUT_LOG" || true)
if [ "$probe_lines" -ne 5 ]; then
  fail "expected exactly five 'input-probe: ' lines, got $probe_lines"
fi

# one_line RE WHAT: the single line matching RE, or a failure naming WHAT.
one_line() {
  local count
  count=$(grep -cE "$1" "$STDOUT_LOG" || true)
  if [ "$count" -ne 1 ]; then
    fail "expected exactly one $2 line, got $count"
  fi
  grep -E "$1" "$STDOUT_LOG"
}

# 6a. The pointer and the wheel moved the page and the keys typed the word.
probe_line=$(one_line '^input-probe: scrolled=[^ ]+ typed=.*$' 'pointer/wheel/typed')
scrolled=$(sed -nE 's/^input-probe: scrolled=([^ ]+) typed=.*$/\1/p' <<<"$probe_line")
typed=$(sed -nE 's/^input-probe: scrolled=[^ ]+ typed=(.*)$/\1/p' <<<"$probe_line")
if ! awk -v y="$scrolled" 'BEGIN { exit !(y + 0 > 0) }'; then
  fail "the wheel did not scroll the page: $probe_line"
fi
if [ "$typed" != "$WANT_TEXT" ]; then
  fail "the input holds '$typed', expected '$WANT_TEXT': $probe_line"
fi

# 6b. PageDown scrolled further than the wheel: the click took the focus off the field.
down_line=$(one_line '^input-probe: page-down scrolled=[^ ]+$' 'page-down')
down=$(sed -nE 's/^input-probe: page-down scrolled=([^ ]+)$/\1/p' <<<"$down_line")
if ! awk -v a="$scrolled" -v b="$down" 'BEGIN { exit !(b + 0 > a + 0) }'; then
  fail "PageDown did not scroll past the wheel ($scrolled -> $down): $down_line"
fi

# 6c. Find found the one word and named it.
find_line=$(one_line '^input-probe: find-status .+$' 'find-status')
find_status=${find_line#input-probe: find-status }
if [ "$find_status" != "$WANT_FIND" ]; then
  fail "the find status is '$find_status', expected '$WANT_FIND': $find_line"
fi

# 6d. F1 showed the generated help page, whose title names it.
f1_line=$(one_line '^input-probe: f1-title .+$' 'f1-title')
f1_title=${f1_line#input-probe: f1-title }
case $f1_title in
  "$WANT_F1"*) ;;
  *) fail "the title after F1 is '$f1_title', expected it to start '$WANT_F1': $f1_line" ;;
esac

# 6e. Ctrl+L, the address and Enter loaded the page, and the tab kept its address.
address_line=$(one_line '^input-probe: address url=[^ ]+ title=.*$' 'address')
url=$(sed -nE 's/^input-probe: address url=([^ ]+) title=.*$/\1/p' <<<"$address_line")
title=${address_line##* title=}
if [ "$url" != "$WANT_URL" ]; then
  fail "the tab's URL is '$url', expected '$WANT_URL': $address_line"
fi
case $title in
  "$WANT_TITLE"*) ;;
  *) fail "the title after the address load is '$title', expected it to start '$WANT_TITLE': $address_line" ;;
esac

# 7. Name the adapter and reject a software/CPU device, so llvmpipe passing as the Intel GPU is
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

say "PROVED scrolled=$scrolled page-down=$down find='$find_status' f1='$f1_title' url=$url title='$title' adapter='$adapter_line'"
exit 0
