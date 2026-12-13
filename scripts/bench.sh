#!/usr/bin/env bash
# Wall time (ms) and peak RSS (KiB) per (stage, page). Run from the project root.
# Stages: `load` (meow-net), the R31 stages `parse`/`style`/`text`/`layout` (the meow-shell
# `phase_times` probe over the window's own calls), and `dump` (meow-cli's html5ever parse, kept as
# its own number because it is not the browser's parse path).
# wall_ms is the minimum of the 4 runs after a warm-up; this script only measures, gate.sh --perf
# judges (peak_kib for parse/large, R10).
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

if [ ! -d "$ROOT/crates/meow-net" ] && [ ! -d "$ROOT/crates/meow-cli" ] && [ ! -d "$ROOT/crates/meow-shell" ]; then
  echo "stage=none"
  exit 0
fi

export CARGO_TERM_COLOR=never
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}

# load: meow-net on its own, through its bench example, reading the page file (no network).
# No example, no load measurement.
LOAD_BIN=""
if [ -f "$ROOT/crates/meow-net/examples/load_bench.rs" ]; then
  cargo build -q --locked --release -p meow-net --example load_bench
  LOAD_BIN=$TARGET_DIR/release/examples/load_bench
  if [ ! -x "$LOAD_BIN" ]; then
    echo "bench: no executable at $LOAD_BIN after cargo build" >&2
    exit 1
  fi
else
  echo "stage=load status=absent"
fi

# parse/style/text/layout: the window's own path (meow-net -> decode -> from_html -> resolve) driven
# by the `phase_times` probe. It needs `--features phase-times` so blitz-dom prints its per-phase
# line: `parse` is the probe's `parse_ms`, and `style` / `text` / `layout` come from that line
# (`text` = `pconstruct`, Parley inline-text construction).
PROBE_BIN=""
if [ -f "$ROOT/crates/meow-shell/examples/phase_times.rs" ]; then
  cargo build -q --locked --release -p meow-shell --example phase_times --features phase-times
  PROBE_BIN=$TARGET_DIR/release/examples/phase_times
  if [ ! -x "$PROBE_BIN" ]; then
    echo "bench: no executable at $PROBE_BIN after cargo build" >&2
    exit 1
  fi
else
  for stage in parse style text layout; do
    echo "stage=$stage status=absent"
  done
fi

# dump: the CLI's html5ever + markup5ever_rcdom parse. Kept as its own stage, not as `parse`, because
# it is not the browser's parser path (R31).
DUMP_BIN=""
if [ -d "$ROOT/crates/meow-cli" ]; then
  cargo build -q --locked --release -p meow-cli
  DUMP_BIN=$TARGET_DIR/release/meow
  if [ ! -x "$DUMP_BIN" ]; then
    echo "bench: no executable at $DUMP_BIN after cargo build" >&2
    exit 1
  fi
else
  echo "stage=dump status=absent"
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/meowrust-bench.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
METRICS=$TMP/metrics

measure() { # measure <stage> <page> <command...>  -- wall time of the whole child process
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

measure_probe() { # measure_probe <parse|resolve> <page>  -- `resolve` prints the style, text and layout lines from one run
  local stage=$1 page=$2
  local measured
  measured=$(python3 - "$PROBE_BIN" "$stage" "bench/pages/$page.html" <<'PY'
import re
import resource
import subprocess
import sys

probe, stage, page = sys.argv[1:4]

# The stage's own wall time is measured inside the probe (or by blitz-dom), not by timing the child:
# `style`/`text`/`layout` all sit inside one `resolve_at_time_origin`, so the child's wall time would
# be the whole resolve for each of them. blitz-dom's `debug_timer` prints `ns`/`us`/`ms`/`s`, so each
# field carries its own unit.
UNIT_MS = {"ns": 1e-6, "us": 1e-3, "ms": 1.0, "s": 1000.0}
# R31's `text` is Parley inline-text construction, which blitz-dom times as `pconstruct`.
FIELDS = {"style": "style", "text": "pconstruct", "layout": "layout"}


def stage_ms(out, name):
    field = FIELDS.get(name)
    if field is None:
        match = re.search(r"^parse_ms:\s*([0-9.]+)", out, re.M)
        if match is None:
            sys.exit(f"probe printed no parse_ms line for stage {name}")
        return float(match.group(1))
    line = next((ln for ln in out.splitlines() if ln.startswith("Resolve(")), None)
    if line is None:
        sys.exit(
            f"probe printed no `Resolve(...)` line for stage {name}; "
            "is blitz-dom's log-phase-times enabled?"
        )
    match = re.search(rf"\b{re.escape(field)}:\s*([0-9.]+)(ns|us|ms|s)\b", line)
    if match is None:
        sys.exit(f"`Resolve(...)` line has no {field} field for stage {name}: {line}")
    return float(match.group(1)) * UNIT_MS[match.group(2)]


RUNS = 5
names = ["style", "text", "layout"] if stage == "resolve" else ["parse"]
walls = {name: [] for name in names}
for _ in range(RUNS):
    proc = subprocess.run(
        [probe, page, "--stage", "layout" if stage == "resolve" else stage], stdout=subprocess.PIPE, stderr=subprocess.PIPE
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr.decode("utf-8", "replace"))
        sys.exit(1)
    out = proc.stdout.decode("utf-8", "replace")
    for name in names:
        walls[name].append(stage_ms(out, name))
# `parse` stops before the resolve, so its peak is the parse's; `style`/`text`/`layout` come from one
# first-resolve run per iteration (blitz-dom cannot be stopped between the three phases), so they
# share its peak and differ only in the wall time above.
peak_kib = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
for name in names:
    print(f"stage={name} wall_ms={min(walls[name][1:]):.2f} peak_kib={peak_kib} runs={RUNS}")
PY
  ) || {
    echo "bench: measurement failed: $stage/$page" >&2
    exit 1
  }
  echo "$measured" | sed "s/^\(stage=[^ ]*\)/\1 page=$page/" | tee -a "$METRICS"
}

if [ -n "$LOAD_BIN" ]; then
  for page in small medium large; do
    measure load "$page" "$LOAD_BIN"
  done
fi
if [ -n "$PROBE_BIN" ]; then
  for stage in parse resolve; do
    for page in small medium large; do
      measure_probe "$stage" "$page"
    done
  done
fi
if [ -n "$DUMP_BIN" ]; then
  for page in small medium large; do
    measure dump "$page" "$DUMP_BIN" dump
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
