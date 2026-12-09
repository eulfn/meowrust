#!/usr/bin/env bash
# The definition of done: fmt, clippy, test, and optionally the bench.
# Run from the project root; the directory you are in is the tree under test.
# Output is a contract (docs/REQUIREMENTS.md R7-R11), scripts read it, so do not decorate it.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$PWD

CRATE=""
PERF=0
BOOTSTRAP=0

usage() {
  echo "usage: gate.sh [-p|--crate <crate>] [--perf] [--bootstrap]"
}

while [ $# -gt 0 ]; do
  case $1 in
    -p|--crate)
      [ $# -ge 2 ] || { echo "gate: $1 needs a crate name" >&2; exit 2; }
      CRATE=$2
      shift 2
      ;;
    --perf)
      PERF=1
      shift
      ;;
    --bootstrap)
      BOOTSTRAP=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "gate: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ ! -f "$ROOT/Cargo.toml" ]; then
  if [ "$BOOTSTRAP" = 1 ]; then
    # Selftest-only escape hatch for a tree with no manifest (docs/KNOWN_ISSUES.md, KI2).
    echo "GATE ok tests=0/0 perf=skipped"
    exit 0
  fi
  echo "GATE fail no Cargo.toml"
  exit 2
fi

export CARGO_TERM_COLOR=never

TMP=$(mktemp -d "${TMPDIR:-/tmp}/meowrust-gate.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

step_fail() { # step_fail <STEP> <command> <log>
  echo "$1 fail"
  echo "command: $2"
  cat "$3" || true
  exit 1
}

if [ -n "$CRATE" ]; then
  FMT_ARGS=(-p "$CRATE" --check)
  CARGO_ARGS=(-p "$CRATE")
else
  FMT_ARGS=(--all --check)
  CARGO_ARGS=(--workspace)
fi

if ! cargo fmt "${FMT_ARGS[@]}" >"$TMP/fmt.log" 2>&1; then
  step_fail FMT "cargo fmt ${FMT_ARGS[*]}" "$TMP/fmt.log"
fi
echo "FMT ok"

if ! cargo clippy "${CARGO_ARGS[@]}" --all-targets -- -D warnings >"$TMP/clippy.log" 2>&1; then
  step_fail CLIPPY "cargo clippy ${CARGO_ARGS[*]} --all-targets -- -D warnings" "$TMP/clippy.log"
fi
echo "CLIPPY ok"

if ! cargo test "${CARGO_ARGS[@]}" >"$TMP/test.log" 2>&1; then
  step_fail TEST "cargo test ${CARGO_ARGS[*]}" "$TMP/test.log"
fi

# Sum the per-suite lines cargo prints. A run we cannot count is a gate failure, never a guess.
counts=$(python3 - "$TMP/test.log" <<'PY'
import re
import sys

text = open(sys.argv[1], encoding="utf-8", errors="replace").read()
suites = re.findall(r"test result: ok\. (\d+) passed; (\d+) failed", text)
if not suites:
    sys.exit(1)
passed = sum(int(p) for p, _ in suites)
failed = sum(int(f) for _, f in suites)
print(f"{passed}/{passed + failed}")
PY
) || {
  echo "TEST fail"
  echo "command: cargo test ${CARGO_ARGS[*]}"
  echo "gate: could not parse test counts from cargo output"
  cat "$TMP/test.log" || true
  exit 1
}
echo "TEST ok $counts"

perf=skipped
if [ "$PERF" = 1 ]; then
  if ! bash "$SCRIPT_DIR/bench.sh" >"$TMP/bench.log" 2>&1; then
    step_fail BENCH "scripts/bench.sh" "$TMP/bench.log"
  fi
  if [ -f "$ROOT/bench/baseline.json" ]; then
    set +e
    python3 - "$ROOT/bench/baseline.json" "$TMP/bench.log" <<'PY'
import json
import sys

entries = json.load(open(sys.argv[1], encoding="utf-8"))["entries"]
current = {}
for line in open(sys.argv[2], encoding="utf-8"):
    fields = dict(part.split("=", 1) for part in line.split() if "=" in part)
    if {"stage", "page", "wall_ms", "peak_kib"} <= fields.keys():
        current[f"{fields['stage']}/{fields['page']}"] = {
            "wall_ms": float(fields["wall_ms"]),
            "peak_kib": float(fields["peak_kib"]),
        }

bad = False
for key in sorted(entries):
    before = entries[key]
    if key not in current:
        # A stage that stopped being measured is a lost claim, not a pass.
        print(f"stage missing: {key}")
        bad = True
        continue
    after = current[key]
    for metric in ("wall_ms", "peak_kib"):
        old = float(before[metric])
        new = after[metric]
        if old <= 0:
            if new > 0:
                print(f"PERF regressed {key} {metric} 0 -> {new:g}")
                bad = True
        elif new > old * 1.10:
            print(f"PERF regressed {key} {metric} {old:g} -> {new:g} ({new / old * 100 - 100:+.1f}%)")
            bad = True
sys.exit(1 if bad else 0)
PY
    perf_rc=$?
    set -e
    if [ "$perf_rc" -ne 0 ]; then
      echo "GATE fail tests=$counts perf=regressed"
      exit 1
    fi
    perf=ok
  fi
fi

echo "GATE ok tests=$counts perf=$perf"