#!/usr/bin/env bash
# Proves scripts/gate.sh (docs/REQUIREMENTS.md R7-R11) and bench.sh's runnability.
# Everything runs in throwaway directories under $TMPDIR; the project's target/ is never touched.
set -euo pipefail

HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
SCRIPTS=$(dirname "$HERE")
PROJ=$(dirname "$SCRIPTS")
GATE=$SCRIPTS/gate.sh
BENCH=$SCRIPTS/bench.sh

TMP=$(mktemp -d "${TMPDIR:-/tmp}/meowrust-selftest.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
TARGET_DIR=$TMP/target
OUT=$TMP/out

FAKE_LOAD=$TMP/loadavg-idle
printf '0.00 0.00 0.00 1/100 12345\n' >"$FAKE_LOAD"
RUN_LOADAVG=$FAKE_LOAD # fake 1-minute load the gate reads instead of /proc/loadavg (GATE_LOADAVG)
RUN_CPUS=64            # fake CPU count (GATE_CPUS), so the load guard only fires when a check says so

checks=0
failed=0
ok() { checks=$((checks + 1)); printf 'ok %d - %s\n' "$checks" "$1"; }
bad() { checks=$((checks + 1)); failed=1; printf 'not ok %d - %s\n' "$checks" "$1"; }

# clippy is a gate dependency; without it the gate cannot be proven (docs/KNOWN_ISSUES.md, KI1).
if ! clippy_version=$(cargo clippy --version 2>&1); then
  echo "selftest: cargo clippy --version failed: $clippy_version"
  exit 1
fi

run_gate() { # run_gate <dir> [gate args...]
  local dir=$1
  shift
  (cd "$dir" && CARGO_TARGET_DIR=$TARGET_DIR GATE_LOADAVG=$RUN_LOADAVG GATE_CPUS=$RUN_CPUS \
    bash "$GATE" "$@") >"$OUT" 2>&1
}

new_crate() { # new_crate <dir> <package name>
  mkdir -p "$1/src"
  cat >"$1/Cargo.toml" <<EOF
[package]
name = "$2"
version = "0.1.0"
edition = "2024"

[workspace]
EOF
}

# 1: a directory with no manifest.
NOMANIFEST=$TMP/nomanifest
mkdir -p "$NOMANIFEST"
if run_gate "$NOMANIFEST"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 2 ] && [ "$(cat "$OUT")" = "GATE fail no Cargo.toml" ]; then
  ok "no manifest: exit 2 and 'GATE fail no Cargo.toml'"
else
  bad "no manifest: exit $rc, output: $(cat "$OUT")"
fi

if run_gate "$NOMANIFEST" --bootstrap; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && [ "$(cat "$OUT")" = "GATE ok tests=0/0 perf=skipped" ]; then
  ok "no manifest --bootstrap: exit 0 and 'GATE ok tests=0/0 perf=skipped'"
else
  bad "no manifest --bootstrap: exit $rc, output: $(cat "$OUT")"
fi

# 2: a crate with one passing test.
PASS_CRATE=$TMP/pass
new_crate "$PASS_CRATE" selftest-pass
cat >"$PASS_CRATE/src/lib.rs" <<'EOF'
pub fn answer() -> u32 {
    42
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_is_42() {
        assert_eq!(answer(), 42);
    }
}
EOF
if run_gate "$PASS_CRATE"; then rc=0; else rc=$?; fi
summary=$(grep -E '^GATE ok tests=[0-9]+/[0-9]+ perf=(ok|skipped|regressed)$' "$OUT" || true)
summary_count=$(printf '%s\n' "$summary" | grep -c . || true)
total=${summary##*tests=}
total=${total%%/*}
if [ "$rc" -eq 0 ] && [ "$summary_count" -eq 1 ] && [ "${total:-0}" -ge 1 ]; then
  ok "passing crate: exit 0, final line '$summary' with total >= 1"
else
  bad "passing crate: exit $rc, '$summary' (count $summary_count), output: $(cat "$OUT")"
fi

# 3: the same crate with a failing assertion.
FAIL_CRATE=$TMP/fail
new_crate "$FAIL_CRATE" selftest-fail
cat >"$FAIL_CRATE/src/lib.rs" <<'EOF'
pub fn answer() -> u32 {
    42
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_is_42() {
        assert_eq!(answer(), 7);
    }
}
EOF
if run_gate "$FAIL_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -qx 'TEST fail' "$OUT"; then
  ok "failing test: exit $rc and the TEST step is named"
else
  bad "failing test: exit $rc, output: $(cat "$OUT")"
fi

# 4: the same crate with a formatting violation.
FMT_CRATE=$TMP/fmt
new_crate "$FMT_CRATE" selftest-fmt
cat >"$FMT_CRATE/src/lib.rs" <<'EOF'
pub fn answer() -> u32 {
    let n=42;
    n
}
EOF
if run_gate "$FMT_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -qx 'FMT fail' "$OUT"; then
  ok "formatting violation: exit $rc and the FMT step is named"
else
  bad "formatting violation: exit $rc, output: $(cat "$OUT")"
fi

# 5: the same crate with a clippy warning.
CLIPPY_CRATE=$TMP/clippy
new_crate "$CLIPPY_CRATE" selftest-clippy
cat >"$CLIPPY_CRATE/src/lib.rs" <<'EOF'
pub fn answer() -> u32 {
    let unused = 42;
    42
}
EOF
if run_gate "$CLIPPY_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -qx 'CLIPPY fail' "$OUT"; then
  ok "clippy warning: exit $rc and the CLIPPY step is named"
else
  bad "clippy warning: exit $rc, output: $(cat "$OUT")"
fi

# 6: --perf with no baseline.
if run_gate "$PASS_CRATE" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -Eq '^GATE ok tests=[0-9]+/[0-9]+ perf=skipped$' "$OUT"; then
  ok "--perf with no baseline: perf=skipped"
else
  bad "--perf with no baseline: exit $rc, output: $(cat "$OUT")"
fi

# 8: bench.sh on the real project asserts the output shape, not which stages exist.
# Crates are detected with [ -d crates/... ], so this check stays true before and after meow-cli lands.
if (cd "$PROJ" && bash "$BENCH") >"$OUT" 2>&1; then rc=0; else rc=$?; fi
problem=""
metric_re='^stage=[a-z]+ page=(small|medium|large) wall_ms=[0-9.]+ peak_kib=[0-9]+ runs=[0-9]+$'
if [ "$rc" -ne 0 ]; then
  problem="exit $rc"
elif ! grep -q '^stage=' "$OUT"; then
  problem="no stage= line"
elif grep -E '^stage=[a-z]+ page=' "$OUT" | grep -qvE "$metric_re"; then
  problem="a metric line is malformed"
else
  for stage in fetch parse; do
    case $stage in
      fetch) crate=crates/meow-net ;;
      parse) crate=crates/meow-cli ;;
    esac
    if [ "$stage" = fetch ] && [ ! -f "$PROJ/crates/meow-net/examples/fetch_bench.rs" ]; then
      grep -qx 'stage=fetch status=absent' "$OUT" ||
        problem="crate exists without the bench example, but no 'stage=fetch status=absent'"
    elif [ -d "$PROJ/$crate" ]; then
      count=$(grep -cE "^stage=$stage page=(small|medium|large) wall_ms=[0-9.]+ peak_kib=[0-9]+ runs=[0-9]+$" "$OUT" || true)
      [ "$count" -eq 3 ] || problem="stage=$stage has $count metric lines, expected 3"
    else
      grep -qx "stage=$stage status=absent" "$OUT" ||
        problem="stage=$stage crate is missing, but no 'status=absent' line"
    fi
    [ -z "$problem" ] || break
  done
fi
if [ -z "$problem" ]; then
  ok "real project bench.sh: exit 0, metric lines well formed, absent stages named"
else
  bad "real project bench.sh: $problem; output: $(cat "$OUT")"
fi

# --perf with a baseline, end to end, on a throwaway tree (proves R10's regression branch).
PERF_DIR=$TMP/perf
mkdir -p "$PERF_DIR/crates/meow-net" "$PERF_DIR/crates/meow-cli" "$PERF_DIR/src" "$PERF_DIR/bench/pages"
cp "$PROJ"/bench/pages/*.html "$PERF_DIR/bench/pages/"
cat >"$PERF_DIR/Cargo.toml" <<'EOF'
[package]
name = "meow-cli"
version = "0.1.0"
edition = "2024"

[workspace]

[[bin]]
name = "meow"
path = "src/main.rs"
EOF
cat >"$PERF_DIR/src/main.rs" <<'EOF'
fn main() {
    let mut args = std::env::args().skip(1);
    let _command = args.next();
    let path = args.next().unwrap_or_default();
    let _data = std::fs::read(&path);
}
EOF
write_baseline() { # write_baseline <wall_ms> <peak_kib> [extra key]
  # The throwaway tree has crates/meow-net but no bench example, so only parse is measured.
  python3 - "$PERF_DIR/bench/baseline.json" "$1" "$2" "${3:-}" <<'PY'
import json
import sys

entries = {}
for stage in ("parse",):
    for page in ("small", "medium", "large"):
        entries[f"{stage}/{page}"] = {"wall_ms": float(sys.argv[2]), "peak_kib": int(sys.argv[3])}
if sys.argv[4]:
    entries[sys.argv[4]] = {"wall_ms": float(sys.argv[2]), "peak_kib": int(sys.argv[3])}
doc = {"version": 1, "recorded_at": "2026-12-09T00:00:00Z", "entries": entries}
with open(sys.argv[1], "w", encoding="utf-8") as fh:
    json.dump(doc, fh, indent=2, sort_keys=True)
PY
}

# A crate dir without the bench example is reported absent, never timed as parse.
if (cd "$PERF_DIR" && CARGO_TARGET_DIR=$TARGET_DIR bash "$BENCH") >"$OUT" 2>&1; then rc=0; else rc=$?; fi
parse_lines=$(grep -cE '^stage=parse page=(small|medium|large) wall_ms=[0-9.]+ peak_kib=[0-9]+ runs=5$' "$OUT" || true)
if [ "$rc" -eq 0 ] && grep -qx 'stage=fetch status=absent' "$OUT" && [ "$parse_lines" -eq 3 ]; then
  ok "missing fetch example: 'stage=fetch status=absent' and parse measured alone"
else
  bad "missing fetch example: exit $rc, $parse_lines parse lines, output: $(cat "$OUT")"
fi

# bench.sh names its estimator (min of 5 with the warm-up dropped) on every metric line.
if [ "$rc" -eq 0 ] && grep -qE '^stage=[a-z]+ page=(small|medium|large) wall_ms=[0-9.]+ peak_kib=[0-9]+ runs=5$' "$OUT"; then
  ok "bench.sh prints wall_ms and runs=5 on every metric line"
else
  bad "bench.sh runs= field: exit $rc, output: $(cat "$OUT")"
fi

# An impossible baseline must still be caught; peak_kib is asserted because wall_ms 0.01 vs a ~1 ms
# current run lands inside the 1 ms slack window (that window is what the rule checks below cover).
# The idle fake load in run_gate is what keeps the guard out of the way here.
write_baseline 0.01 1
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -q '^PERF regressed parse/small peak_kib' "$OUT" \
  && grep -qx 'GATE fail tests=0/0 perf=regressed' "$OUT" && ! grep -q '^PERF skipped' "$OUT"; then
  ok "--perf against an impossible baseline: exit 1, regression named, perf=regressed"
else
  bad "--perf regression: exit $rc, output: $(cat "$OUT")"
fi

# Under load the perf step is skipped, not judged, even though that baseline would regress.
BUSY_LOAD=$TMP/loadavg-busy
printf '99.50 99.00 98.00 3/500 23456\n' >"$BUSY_LOAD"
write_baseline 0.01 1
RUN_LOADAVG=$BUSY_LOAD
RUN_CPUS=2
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
RUN_LOADAVG=$FAKE_LOAD
RUN_CPUS=64
if [ "$rc" -eq 0 ] && grep -qx 'PERF skipped: load 99.50 on 2 cpus' "$OUT" && grep -qx 'GATE ok tests=0/0 perf=skipped' "$OUT"; then
  ok "load above the CPU count: 'PERF skipped: load 99.50 on 2 cpus' and perf=skipped, exit 0"
else
  bad "load guard: exit $rc, output: $(cat "$OUT")"
fi

# wall_ms still fails the gate end to end: a zero wall_ms baseline makes any measured value a
# regression through the unchanged old <= 0 branch, so this proves the wiring without the noise.
write_baseline 0 10000000
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -q '^PERF regressed parse/small wall_ms 0 -> ' "$OUT" && grep -qx 'GATE fail tests=0/0 perf=regressed' "$OUT"; then
  ok "--perf with a zero wall_ms baseline: exit 1 and a wall_ms regression named"
else
  bad "--perf zero wall_ms baseline: exit $rc, output: $(cat "$OUT")"
fi

write_baseline 100000 10000000 parse/giant
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'stage missing: parse/giant' "$OUT" && ! grep -q '^PERF regressed' "$OUT"; then
  ok "--perf with an unmeasured baseline key: exit 1 and 'stage missing'"
else
  bad "--perf missing key: exit $rc, output: $(cat "$OUT")"
fi

write_baseline 100000 10000000
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'GATE ok tests=0/0 perf=ok' "$OUT"; then
  ok "--perf within tolerance: exit 0 and perf=ok"
else
  bad "--perf within tolerance: exit $rc, output: $(cat "$OUT")"
fi

# The wall_ms slack rule (R10), fed the exact numbers from the brief. Driving these through a
# real bench would put them on the very noise the slack exists to absorb, so they call the comparison
# gate.sh calls, with fixed inputs.
perf_rule() { # perf_rule <old wall_ms> <old peak_kib> <new wall_ms> <new peak_kib>
  local dir=$TMP/rule
  mkdir -p "$dir"
  cat >"$dir/baseline.json" <<EOF
{
  "version": 1,
  "recorded_at": "2026-12-09T00:00:00Z",
  "entries": {"parse/small": {"wall_ms": $1, "peak_kib": $2}}
}
EOF
  printf 'stage=parse page=small wall_ms=%s peak_kib=%s\n' "$3" "$4" >"$dir/bench.log"
  python3 "$SCRIPTS/perf_compare.py" "$dir/baseline.json" "$dir/bench.log"
}

if perf_rule 1.0 1000 1.9 1000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && [ ! -s "$OUT" ]; then
  ok "wall_ms 1.0 -> 1.9 ms is inside the 1 ms slack: no regression"
else
  bad "wall_ms slack: exit $rc, output: $(cat "$OUT")"
fi

if perf_rule 1.0 1000 5.0 1000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'PERF regressed parse/small wall_ms 1 -> 5 (+400.0%)' "$OUT"; then
  ok "wall_ms 1.0 -> 5.0 ms still regresses through the slack"
else
  bad "wall_ms regression through slack: exit $rc, output: $(cat "$OUT")"
fi

if perf_rule 1000 1000 1000 1110 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'PERF regressed parse/small peak_kib 1000 -> 1110 (+11.0%)' "$OUT" \
  && ! grep -q 'wall_ms' "$OUT"; then
  ok "peak_kib 1000 -> 1110 KiB still regresses: the slack is wall_ms only"
else
  bad "peak_kib regression: exit $rc, output: $(cat "$OUT")"
fi

if [ "$failed" -ne 0 ]; then
  echo "selftest: FAILED"
  exit 1
fi
echo "selftest ok ($checks checks)"