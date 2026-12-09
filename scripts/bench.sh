#!/usr/bin/env bash
# Wall time (ms) and peak RSS (KiB) per (stage, page). Run from the project root.
# This script only measures; gate.sh --perf owns the regression judgement.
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

if [ ! -d "$ROOT/crates/meow-cli" ]; then
  # meow-net alone cannot be timed: nothing builds a binary that drives it yet.
  echo "stage=fetch status=absent"
  echo "stage=parse status=absent"
  exit 0
fi

if [ -d "$ROOT/crates/meow-net" ]; then
  STAGES=(fetch parse)
  # M0 has one entry point, `meow dump`, which fetches and parses in the same process.
  # fetch is therefore timed with the same command as parse until meow-net gets its own.
  echo "bench: note: stage=fetch and stage=parse time the same meow dump invocation in M0" >&2
else
  STAGES=(parse)
  echo "stage=fetch status=absent"
fi

export CARGO_TERM_COLOR=never
cargo build -q --release -p meow-cli

TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}
BIN=$TARGET_DIR/release/meow
if [ ! -x "$BIN" ]; then
  echo "bench: no executable at $BIN after cargo build" >&2
  exit 1
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/meowrust-bench.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
METRICS=$TMP/metrics

for stage in "${STAGES[@]}"; do
  for page in small medium large; do
    measured=$(python3 - "$BIN" "bench/pages/$page.html" <<'PY'
import resource
import statistics
import subprocess
import sys
import time

cmd = [sys.argv[1], "dump", sys.argv[2]]
walls = []
for _ in range(3):  # one process per run; median wall time, peak RSS is monotone per parent
    start = time.perf_counter()
    proc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    walls.append((time.perf_counter() - start) * 1000.0)
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr.decode("utf-8", "replace"))
        sys.exit(1)
peak_kib = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
print(f"wall_ms={statistics.median(walls):.2f} peak_kib={peak_kib}")
PY
    ) || {
      echo "bench: measurement failed: $stage/$page" >&2
      exit 1
    }
    line="stage=$stage page=$page $measured"
    echo "$line"
    echo "$line" >>"$METRICS"
  done
done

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