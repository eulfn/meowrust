#!/usr/bin/env bash
# The definition of done: fmt, clippy, test, and optionally the bench.
# Run from the project root; the directory you are in is the tree under test.
# Output is a contract (docs/REQUIREMENTS.md R7-R11), scripts read it, so do not decorate it.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ROOT=$PWD

CRATE=""
PERF=0

usage() {
  echo "usage: gate.sh [-p|--crate <crate>] [--perf]"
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

# P2-6: the conformance data is the gitignored `ref/` of the checkout. A git worktree has none of its own, so
# use the main checkout's when this one has none and the caller has not pointed at the data.
if [ ! -d "$ROOT/ref" ]; then
  common=$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
  main=${common%/.git}
  if [ -n "$common" ] && [ -d "$main/ref" ]; then
    : "${MEOW_HTML5LIB_DIR:=$main/ref/wpt/html/syntax/parsing/resources}"
    : "${MEOW_HTML5LIB_TOKENIZER_DIR:=$main/ref/html5lib-tests/tokenizer}"
    export MEOW_HTML5LIB_DIR MEOW_HTML5LIB_TOKENIZER_DIR
  fi
fi

if [ ! -f "$ROOT/Cargo.toml" ]; then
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

if ! cargo clippy --locked "${CARGO_ARGS[@]}" --all-targets -- -D warnings >"$TMP/clippy.log" 2>&1; then
  step_fail CLIPPY "cargo clippy --locked ${CARGO_ARGS[*]} --all-targets -- -D warnings" "$TMP/clippy.log"
fi
echo "CLIPPY ok"

if ! cargo test --locked "${CARGO_ARGS[@]}" >"$TMP/test.log" 2>&1; then
  step_fail TEST "cargo test --locked ${CARGO_ARGS[*]}" "$TMP/test.log"
fi

# The vendored fontique (D25) is outside the workspace, so --workspace skips its tests: run its
# fallback-cache regression test. Only in the full gate; `-p <crate>` runs stay scoped.
if [[ ${#CARGO_ARGS[@]} -eq 1 && ${CARGO_ARGS[0]} == --workspace && -d "$ROOT/vendor/fontique" ]]; then
  if ! cargo test --locked -p fontique --lib >"$TMP/fontique.log" 2>&1; then
    step_fail TEST "cargo test --locked -p fontique --lib" "$TMP/fontique.log"
  fi
fi

# Sum the per-suite lines cargo prints, the vendored fontique run included when it ran (it is a
# separate `cargo test`, so before D56 its tests were run but never counted). A run we cannot count is a
# gate failure, never a guess. `#[ignore]`d tests are not in the pass/total figure; they are named on the
# TEST line so a growing pile of them is visible.
logs=("$TMP/test.log")
[ -f "$TMP/fontique.log" ] && logs+=("$TMP/fontique.log")
counts=$(python3 - "${logs[@]}" <<'PY'
import re
import sys

passed = failed = ignored = 0
for path in sys.argv[1:]:
    text = open(path, encoding="utf-8", errors="replace").read()
    suites = re.findall(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored", text)
    if not suites:
        sys.exit(1)
    passed += sum(int(p) for p, _, _ in suites)
    failed += sum(int(f) for _, f, _ in suites)
    ignored += sum(int(i) for _, _, i in suites)
print(f"{passed}/{passed + failed} {ignored}")
PY
) || {
  echo "TEST fail"
  echo "command: cargo test ${CARGO_ARGS[*]}"
  echo "gate: could not parse test counts from cargo output"
  cat "$TMP/test.log" || true
  exit 1
}
ignored=${counts##* }
counts=${counts%% *}
echo "TEST ok $counts ignored=$ignored"

# Non-network: a status doc that names a test file or test function no longer on the tree is a gate
# failure. Only runs where the doc and checker exist, so throwaway selftest trees stay scoped.
if [ -f "$ROOT/docs/ALPHA.md" ] && [ -f "$SCRIPT_DIR/docs_check.sh" ]; then
  if ! bash "$SCRIPT_DIR/docs_check.sh" "$ROOT/docs/ALPHA.md" >"$TMP/docs.log" 2>&1; then
    step_fail DOCS "bash scripts/docs_check.sh docs/ALPHA.md" "$TMP/docs.log"
  fi
  echo "DOCS ok"
fi

# M7/D28: the harness also runs as a cargo test (so its result folds into `tests=`). Cargo captures a
# passing test's stdout, so run the binary as its own step to surface the count (or the SKIP line).
# The `-p meow-conformance` gate must run it too: the crate-only path has no workspace step and would
# otherwise pass without ever running the harness.
if { [[ ${#CARGO_ARGS[@]} -eq 1 && ${CARGO_ARGS[0]} == --workspace ]] || [ "$CRATE" = meow-conformance ]; } \
   && [ -d "$ROOT/crates/meow-conformance" ]; then
  if ! cargo run -q --locked --bin meow-conformance >"$TMP/conformance.log" 2>&1; then
    step_fail CONFORMANCE "cargo run -q --locked --bin meow-conformance" "$TMP/conformance.log"
  fi
  # P2-6: a suite that found no data passed nothing, so a skip fails the gate unless the caller says it knows.
  if grep -q '^SKIP CONFORMANCE' "$TMP/conformance.log"; then
    if [ "${MEOW_ALLOW_SKIP:-}" != 1 ]; then
      echo "CONFORMANCE fail: a suite was skipped because its data is absent"
      grep '^SKIP CONFORMANCE' "$TMP/conformance.log"
      echo "clone ref/ here, point MEOW_HTML5LIB_DIR and MEOW_HTML5LIB_TOKENIZER_DIR at the data, or set MEOW_ALLOW_SKIP=1"
      exit 1
    fi
    echo "GATE note: conformance skipped (MEOW_ALLOW_SKIP=1)"
  fi
  grep -E '^(CONFORMANCE ok html5lib=|SKIP CONFORMANCE)' "$TMP/conformance.log" || {
    echo "CONFORMANCE fail"
    echo "command: cargo run -q --bin meow-conformance"
    cat "$TMP/conformance.log" || true
    exit 1
  }
  # The tokenizer suite is the second half of the same step (D51) and has its own line, so a suite that
  # stops reporting fails here rather than quietly shrinking the output.
  grep -E '^(CONFORMANCE ok html5lib-tokenizer=|SKIP CONFORMANCE html5lib-tokenizer=)' "$TMP/conformance.log" || {
    echo "CONFORMANCE fail: no html5lib-tokenizer line"
    echo "command: cargo run -q --bin meow-conformance"
    cat "$TMP/conformance.log" || true
    exit 1
  }
fi

# Doc drift: every test file docs/MILESTONES.md and docs/ALPHA.md name must exist. It needs no cargo, and a tree
# without those docs (the workflow selftest's throwaway crates) has nothing to check.
if [ -f "$ROOT/docs/MILESTONES.md" ] || [ -f "$ROOT/docs/ALPHA.md" ]; then
  bash "$SCRIPT_DIR/check_doc_tests.sh" "$ROOT"
fi

# A test seam that moves a limit stays a test's. `with_page_budget` climbs the page budget a call into
# JS is clamped to, `with_idle_scale` credits idle time faster than the clock and `with_batch_deadline`
# shortens the external-script batch deadline; a production path that called one could hide real work
# past the cap or wait past the deadline. Only their own definitions in meow-js may name a call. Reads
# text, needs no cargo.
if grep -rnE 'with_(page_budget|idle_scale|batch_deadline)\(' "$ROOT"/crates/*/src --include='*.rs' \
  | grep -vE 'pub fn with_(page_budget|idle_scale|batch_deadline)'; then
  echo "SEAM fail: a meow-js test seam is called from a crate's src/"
  exit 1
fi
echo "SEAM ok"

# A test dir must be a common::TmpDir under the checkout's target/tmp: /tmp is RAM on this laptop, and
# 3.3 GB of test leftovers there on 2026-12-16 pushed the machine into swap. The guard file itself
# names env::temp_dir in its doc comment, so crates/*/tests/common/mod.rs is the one file exempt.
# Reads text, needs no cargo.
tmpdir_hits=$(grep -rn 'env::temp_dir' "$ROOT"/crates/*/tests "$ROOT"/crates/*/src --include='*.rs' 2>/dev/null \
  | grep -vE '/tests/common/mod\.rs:' || true)
if [ -n "$tmpdir_hits" ]; then
  printf '%s\n' "$tmpdir_hits"
  echo "TMPDIR fail: a test dir must be a common::TmpDir under target/tmp (RAM-backed /tmp leaked 3.3 GB on 2026-12-16)"
  exit 1
fi
echo "TMPDIR ok"

# A decision is named in a code comment by its title, not its number (AGENTS.md): docs/DECISIONS.md
# entries get renumbered when branches merge and the old ones sit in docs/archive/, so a number
# written into a comment goes stale. The references already on the tree stay; only a line this branch
# adds to a crate's src/ may not carry one. Compared from the merge base, never the staging tip: a
# line staging has since edited or deleted shows up as added in this branch's tree and would be
# blamed on a branch that never touched it. Text only, no cargo; a tree with no origin/staging (the
# workflow selftest's throwaway crates) has no branch to compare against.
if git -C "$ROOT" rev-parse --verify -q origin/staging >/dev/null 2>&1; then
  base=$(git -C "$ROOT" merge-base origin/staging HEAD 2>/dev/null || true)
  added=""
  if [ -z "$base" ]; then
    echo "DECREF skipped"
  else
    added=$(git -C "$ROOT" diff "$base" -- 'crates/*/src/*.rs' 'crates/*/src/**/*.rs' \
      | grep -E '^\+' | grep -v '^+++' | grep -E '//.*\bD[0-9]+\b' || true)
    if [ -n "$added" ]; then
      printf '%s\n' "$added"
      echo "DECREF fail: name the decision by its title, not its number"
      exit 1
    fi
    echo "DECREF ok"
  fi
else
  echo "DECREF skipped"
fi

perf=skipped
if [ "$PERF" = 1 ]; then
  # No load guard: the four judged wall times are taken with the 3x rule (R10) that this machine's
  # 1.2-1.9x swing passes under, so a loaded run is judged, not skipped; a guard that could silently
  # skip a check would be worse than no guard.
  if [ ! -f "$ROOT/bench/baseline.json" ]; then
    echo "GATE fail no baseline"
    exit 1
  fi
  if ! bash "$SCRIPT_DIR/bench.sh" >"$TMP/bench.log" 2>&1; then
    step_fail BENCH "scripts/bench.sh" "$TMP/bench.log"
  fi
  set +e
  python3 "$SCRIPT_DIR/perf_compare.py" "$ROOT/bench/baseline.json" "$TMP/bench.log"
  perf_rc=$?
  set -e
  if [ "$perf_rc" -ne 0 ]; then
    echo "GATE fail tests=$counts perf=regressed"
    exit 1
  fi
  perf=ok
fi

echo "GATE ok tests=$counts perf=$perf"