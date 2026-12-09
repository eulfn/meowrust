#!/usr/bin/env bash
# Wall time (ms) and peak RSS (KiB) per (stage, page). Run from the project root.
# wall_ms is the minimum of 5 runs minus the warm-up; this script only measures, gate.sh --perf judges.
set -euo pipefail

ROOT=$PWD

SAVE=0
if [ $# -gt 1 ]; then
  echo "bench: at most one argument (--save)" >&2
  exit 2
fi
case ${1:-} in
  --save) SAVE=1 ;;
  "") ;;
  -h|--help) echo "usage: bench.sh [--save]"; exit 0 ;;
  *) echo "bench: unknown argument: $1" >&2; exit 2 ;;
esac

if [ ! -d "$ROOT/crates/meow-net" ] && [ ! -d "$ROOT/crates/meow-cli" ]; then
  echo "stage=none"
  exit 0
fi

export CARGO_TERM_COLOR=never
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}

# load: meow-net on its own, through its bench example, reading the page file (no network).
# No example, no load measurement.
LOAD_BIN=""
if [ -f "$ROOT/crates/meow-net/examples/load_bench.rs" ]; then
  cargo build -q --release -p meow-net --example load_bench
  LOAD_BIN=$TARGET_DIR/release/examples/load_bench
  if [ ! -x "$LOAD_BIN" ]; then
    echo "bench: no executable at $LOAD_BIN after cargo build" >&2
    exit 1
  fi
else
  echo "stage=load status=absent"
fi

# parse: the whole `meow dump`, loading included.
PARSE_BIN=""
if [ -d "$ROOT/crates/meow-cli" ]; then
  cargo build -q --release -p meow-cli
  PARSE_BIN=$TARGET_DIR/release/meow
  if [ ! -x "$PARSE_BIN" ]; then
    echo "bench: no executable at $PARSE_BIN after cargo build" >&2
    exit 1
  fi
else
  echo "stage=parse status=absent"
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/meowrust-bench.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
METRICS=$TMP/metrics

measure() { # measure <stage> <page> <command...>
  local stage=$1 page=$2
  shift 2
  local measured
  measured=$(python3 - "bench/pages/$page.html" "$@" <<'PY'
import resource
import subprocess
import sys
import time

# 5 runs, the first as a warm-up (cold page cache, cold branch predictor). The minimum of the rest is
# the least-contended run, i.e. the closest thing to the true cost; a median on a laptop under load
# measures the other programs. Peak RSS is monotone per parent, so the max over the 5 is the honest peak.
RUNS = 5
cmd = sys.argv[2:] + [sys.argv[1]]
walls = []
for _ in range(RUNS):
    start = time.perf_counter()
    proc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    walls.append((time.perf_counter() - start) * 1000.0)
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr.decode("utf-8", "replace"))
        sys.exit(1)
peak_kib = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
print(f"wall_ms={min(walls[1:]):.2f} peak_kib={peak_kib} runs={RUNS}")
PY
  ) || {
    echo "bench: measurement failed: $stage/$page" >&2
    exit 1
  }
  echo "stage=$stage page=$page $measured" | tee -a "$METRICS"
}

if [ -n "$LOAD_BIN" ]; then
  for page in small medium large; do
    measure load "$page" "$LOAD_BIN"
  done
fi
if [ -n "$PARSE_BIN" ]; then
  for page in small medium large; do
    measure parse "$page" "$PARSE_BIN" dump
  done
fi

if [ "$SAVE" = 1 ]; then
  python3 - "$METRICS" "$ROOT/bench/baseline.json" <<'PY'
import datetime
import json
import sys

entries = {}
with open(sys.argv[1], encoding="utf-8") as fh:
    for line in fh:
        fields = dict(part.split("=", 1) for part in line.split() if "=" in part)
        entries[f"{fields['stage']}/{fields['page']}"] = {
            "wall_ms": round(float(fields["wall_ms"]), 2),
            "peak_kib": int(fields["peak_kib"]),
        }

recorded_at = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat()
baseline = {"version": 1, "recorded_at": recorded_at.replace("+00:00", "Z"), "entries": entries}
with open(sys.argv[2], "w", encoding="utf-8") as fh:
    json.dump(baseline, fh, indent=2, sort_keys=True)
    fh.write("\n")
PY
  echo "bench: wrote bench/baseline.json" >&2
fi