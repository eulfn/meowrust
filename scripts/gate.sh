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

# docs/findings/018-gate-time.md's parallel runner is driven by `wait -n -p`, which bash 5.0 and older
# refuse with rc=2 and no pid: a failed binary would leave no trace and a red suite could print
# `TEST ok`. Refuse by name, before any work, when the shell cannot run the runner.
if [ "${BASH_VERSINFO[0]}" -lt 5 ] || { [ "${BASH_VERSINFO[0]}" -eq 5 ] && [ "${BASH_VERSINFO[1]}" -lt 1 ]; }; then
  echo "GATE fail bash ${BASH_VERSION}: the parallel test runner needs bash 5.1 or later (wait -n -p)"
  exit 2
fi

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

# D512: a fresh checkout fetches the conformance data itself, once, instead of failing on SKIP CONFORMANCE.
# MEOW_ALLOW_SKIP=1 keeps the skip (no network is asked for); an env var pointing elsewhere is used as given.
# A tree without the harness (the workflow selftest's throwaway crates) has no use for the data.
if [ "${MEOW_ALLOW_SKIP:-}" != 1 ] && [ -d "$ROOT/crates/meow-conformance" ] \
  && { [ ! -d "${MEOW_HTML5LIB_DIR:-$ROOT/ref/wpt/html/syntax/parsing/resources}" ] \
    || [ ! -d "${MEOW_HTML5LIB_TOKENIZER_DIR:-$ROOT/ref/html5lib-tests/tokenizer}" ]; }; then
  if [ -n "${MEOW_HTML5LIB_DIR:-}${MEOW_HTML5LIB_TOKENIZER_DIR:-}" ]; then
    echo "GATE fail conformance data: MEOW_HTML5LIB_DIR or MEOW_HTML5LIB_TOKENIZER_DIR names a directory that is not there"
    exit 2
  fi
  echo "GATE note: conformance data missing, fetching it (bash scripts/fetch-conformance-ref.sh)"
  if ! bash "$ROOT/scripts/fetch-conformance-ref.sh"; then
    echo "GATE fail conformance data: the fetch failed (offline?); run bash scripts/fetch-conformance-ref.sh with network access, or set MEOW_ALLOW_SKIP=1 to skip the conformance step"
    exit 2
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

if [ -n "$CRATE" ]; then
  if ! cargo test --locked -p "$CRATE" >"$TMP/test.log" 2>&1; then
    step_fail TEST "cargo test --locked -p $CRATE" "$TMP/test.log"
  fi
else
  # F018 (docs/findings/018-gate-time.md): `cargo test --workspace` started its 163 binaries one
  # after another, and 63 % of the gate was that run. Build them once, then run four at a time;
  # their logs are concatenated in one fixed order, so the count below and the TEST line do not move.
  if ! cargo test --locked --workspace --no-run --message-format=json-render-diagnostics \
      >"$TMP/build.json" 2>"$TMP/build.log"; then
    step_fail TEST "cargo test --locked --workspace --no-run" "$TMP/build.log"
  fi
  python3 - "$TMP/build.json" >"$TMP/binaries" <<'PY'
import json
import os
import re
import subprocess
import sys

rows = set()
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
    try:
        message = json.loads(line)
    except json.JSONDecodeError:
        continue
    if message.get("reason") != "compiler-artifact" or not message.get("profile", {}).get("test"):
        continue
    binary = message.get("executable")
    if binary:
        rows.add((binary, message["manifest_path"]))
for binary, manifest in sorted(rows):
    # A crate whose test files are one program (scripts/test_modules.sh) runs each file in a process of
    # its own, as when each was a program: a test may set what is process-wide.
    names = {}
    if os.path.isfile(os.path.join(os.path.dirname(manifest), "tests", "all.rs")) and re.fullmatch(
        r"(js|shell)-[0-9a-f]+", os.path.basename(binary)
    ):
        listed = subprocess.run([binary, "--list", "--format", "terse"], capture_output=True, text=True, check=True)
        for line in listed.stdout.splitlines():
            if line.endswith(": test"):
                names.setdefault(line.split("::", 1)[0], []).append(line[: -len(": test")])
    for module in sorted(names) or [""]:
        print(f"{binary}\t{manifest}\t{' '.join(names.get(module, []))}")
PY
  if [ ! -s "$TMP/binaries" ]; then
    echo "TEST fail"
    echo "command: cargo test --locked --workspace"
    echo "gate: the test build reported no runnable binaries"
    cat "$TMP/build.log" || true
    exit 1
  fi

  jobs=4
  running=0
  failed=""
  mkdir -p "$TMP/tests"
  declare -A log_of=()

  memory_room() { # the owner's rule: a run starts only while memory is easy (build-lock.sh does the same)
    local pressure avail
    pressure=$(awk '/^some / { for (i = 1; i <= NF; i++) if ($i ~ /^avg10=/) { sub(/^avg10=/, "", $i); print $i; exit } }' \
      /proc/pressure/memory 2>/dev/null)
    avail=$(awk '/^MemAvailable:/ { print $2 }' /proc/meminfo 2>/dev/null)
    [ -n "$pressure" ] && [ -n "$avail" ] || return 0
    # 3 GiB unless the caller moves the floor; the workflow selftest raises it above any real
    # MemAvailable to drive the short-memory path on a roomy box.
    awk -v p="$pressure" -v a="$avail" -v floor="${GATE_MEMORY_FLOOR_KB:-3145728}" \
      'BEGIN { exit !(p <= 20 && a >= floor) }'
  }

  reap_one() { # take one finished binary; remember the first failure by its log
    local rc=0 pid=${1:-}
    wait -n -p pid || rc=$?
    running=$((running - 1))
    if [ "$rc" -ne 0 ] && [ -z "$failed" ]; then
      # The pid is what names the log. A shell that left `-p` empty anyway must not lose the failure:
      # the named sentinel below still fails the gate and prints every suite's log.
      failed=${pid:-unknown}
    fi
  }

  index=0
  # The divide is by physical cores: eight logical CPUs are four cores with a hyperthread sibling
  # each, and a test that measures its own wall time gets the sibling's time, not a spare core's.
  cores=$(awk -F: '
    /^physical id/ { split($2, f, " "); phys = f[1] }
    /^core id/ { split($2, f, " "); seen[phys "/" f[1]] = 1 }
    END { print length(seen) }
  ' /proc/cpuinfo 2>/dev/null)
  if [ -z "$cores" ] || [ "$cores" -lt 1 ] 2>/dev/null; then
    cores=$(nproc 2>/dev/null || echo 1)
  fi
  while IFS=$'\t' read -r binary manifest names; do
    while :; do
      [ -z "$failed" ] || break
      if [ "$running" -ge "$jobs" ]; then
        reap_one
      elif memory_room; then
        break
      else
        # Memory is short: one binary at a time is exactly the old serial gate's load, so start it
        # rather than sleep with nothing running — a sleep never frees the memory it is waiting for.
        # With a binary in flight, wait for it first.
        jobs=1
        if [ "$running" -gt 0 ]; then reap_one; else break; fi
      fi
    done
    [ -z "$failed" ] || break
    index=$((index + 1))
    log="$TMP/tests/$index.log"
    # Four binaries at once, each opening its own test threads, put more runnable threads on the
    # physical cores than the box can schedule; a test that measures its own wall time (depth_scan's
    # 1 MiB scan against 1 s, form_snapshot's 400 ms) then fails on the load, not on the code.
    # Dividing the cores keeps a measured test where a serial run leaves it. Tests that sleep still
    # overlap across binaries, which is the point.
    threads=$((cores / jobs))
    [ "$threads" -ge 1 ] || threads=1
    (
      # shellcheck disable=SC2086 # the names of one test file's tests, or none for a whole program
      cd "${manifest%/*}" && CARGO_MANIFEST_DIR="${manifest%/*}" \
        "$binary" ${names:+--exact $names} --test-threads="$threads" >"$log" 2>&1
    ) &
    log_of[$!]=$log
    running=$((running + 1))
  done <"$TMP/binaries"

  while [ "$running" -gt 0 ]; do
    reap_one
  done
  if [ -n "$failed" ]; then
    if [ -n "${log_of[$failed]:-}" ]; then
      step_fail TEST "cargo test --locked --workspace" "${log_of[$failed]}"
    fi
    # No pid named a log: show every suite's log rather than report a failure with nothing behind it.
    cat "$TMP"/tests/*.log >"$TMP/tests/unknown.log" 2>/dev/null || true
    step_fail TEST "cargo test --locked --workspace" "$TMP/tests/unknown.log"
  fi

  if ! cargo test --locked --workspace --doc >"$TMP/doc.log" 2>&1; then
    step_fail TEST "cargo test --locked --workspace --doc" "$TMP/doc.log"
  fi

  index=0
  : >"$TMP/test.log"
  while IFS=$'\t' read -r binary manifest; do
    index=$((index + 1))
    cat "$TMP/tests/$index.log" >>"$TMP/test.log"
  done <"$TMP/binaries"
  cat "$TMP/doc.log" >>"$TMP/test.log"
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
    # A suite's own result line counts whether it passed or not: a failing suite the runner did not
    # flag must still reach the total (and fail the gate below), never vanish from it.
    suites = re.findall(r"test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored", text)
    if not suites:
        sys.exit(1)
    passed += sum(int(p) for p, _, _ in suites)
    failed += sum(int(f) for _, f, _ in suites)
    ignored += sum(int(i) for _, _, i in suites)
print(f"{passed}/{passed + failed} {ignored} {failed}")
PY
) || {
  echo "TEST fail"
  echo "command: cargo test ${CARGO_ARGS[*]}"
  echo "gate: could not parse test counts from cargo output"
  cat "$TMP/test.log" || true
  exit 1
}
read -r counts ignored failures <<<"$counts"
if [ "${failures:-0}" -ne 0 ]; then
  echo "TEST fail"
  echo "command: cargo test ${CARGO_ARGS[*]}"
  echo "gate: $failures failing test(s) in a suite the runner did not flag"
  cat "$TMP/test.log" || true
  exit 1
fi
echo "TEST ok $counts ignored=$ignored"

# A test file nobody lists would never run (scripts/test_modules.sh writes the lists).
if [ -f "$SCRIPT_DIR/test_modules.sh" ] && ! bash "$SCRIPT_DIR/test_modules.sh" --check "$ROOT"; then
  exit 1
fi

# Non-network: a status doc that names a test file or test function no longer on the tree is a gate
# failure. Only runs where the doc and checker exist, so throwaway selftest trees stay scoped.
if [ -f "$ROOT/docs/ALPHA.md" ] && [ -f "$SCRIPT_DIR/docs_check.sh" ]; then
  if ! bash "$SCRIPT_DIR/docs_check.sh" "$ROOT/docs/ALPHA.md" >"$TMP/docs.log" 2>&1; then
    step_fail DOCS "bash scripts/docs_check.sh docs/ALPHA.md" "$TMP/docs.log"
  fi
  echo "DOCS ok"
fi

# docs/DECISIONS.md is append-only and merged from branches: a resolve that keeps both sides' heading
# leaves one decision looking like two and the numbering no longer follows the file — a state neither
# side's own diff shows. The check reads text only; the selftest plants each kind of damage, so it
# cannot rot into a script that passes everything.
if [ -f "$ROOT/docs/DECISIONS.md" ] && [ -f "$SCRIPT_DIR/decisions_check.sh" ]; then
  if ! bash "$SCRIPT_DIR/decisions_check.sh" "$ROOT/docs/DECISIONS.md" >"$TMP/decisions.log" 2>&1; then
    step_fail DOCS "bash scripts/decisions_check.sh docs/DECISIONS.md" "$TMP/decisions.log"
  fi
  if ! bash "$SCRIPT_DIR/tests/decisions_check_selftest.sh" "$TMP" >"$TMP/decisions-selftest.log" 2>&1; then
    step_fail DOCS "bash scripts/tests/decisions_check_selftest.sh" "$TMP/decisions-selftest.log"
  fi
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
# An import hides the call: `use meow_js::with_page_budget as fast;` and then `fast(..)`, or the same
# `use` wrapped over lines so the alias is on its own line. No crate's src/ imports a seam, whatever
# name it gives it.
if grep -rnE 'use .*with_(page_budget|idle_scale|batch_deadline)|with_(page_budget|idle_scale|batch_deadline)[[:space:]]+as[[:space:]]' \
  "$ROOT"/crates/*/src --include='*.rs'; then
  echo "SEAM fail: a meow-js test seam is imported into a crate's src/"
  exit 1
fi
echo "SEAM ok"

# A test dir must be a common::TmpDir under the checkout's target/tmp: /tmp is RAM on this laptop, and
# 3.3 GB of test leftovers there on 2026-12-16 pushed the machine into swap. The same hazard has several
# spellings, so the qualified path, any file that imports from `std::env` (a braced or nested group, a
# glob, an alias) and names `temp_dir` in it, the `TMPDIR` variable and a `tempfile` dependency in any
# crate's or the root manifest — under any key or `package =` value — are all scanned. A literal
# `/tmp/` is not: tests read it as a path (`file:///tmp/`, an error page's download name) and
# window_path.rs deliberately puts a short Wayland socket dir there. Reads text, needs no cargo.
tmpdir_hits=$(grep -rnE 'env::temp_dir|"TMPDIR"' \
  "$ROOT"/crates/*/tests "$ROOT"/crates/*/src "$ROOT"/crates/*/examples \
  "$ROOT"/crates/*/benches "$ROOT"/crates/*/build.rs --include='*.rs' 2>/dev/null || true)
# A bare `temp_dir()` after any other import of `std::env` — a braced or nested `use std::{env::…}`
# group, a glob `use std::env::*`, an alias `use std::env as e; e::temp_dir()` — has no `env::temp_dir`
# left to match, and rustfmt breaks a braced list wherever it stops fitting. So a file that imports
# from `std::env`/`std::{env` is read whole and every line naming `temp_dir` is a hit.
tmpdir_imports=$(grep -rlE 'std[[:space:]]*::[[:space:]]*(env|\{[^}]*env)' \
  "$ROOT"/crates/*/tests "$ROOT"/crates/*/src "$ROOT"/crates/*/examples \
  "$ROOT"/crates/*/benches "$ROOT"/crates/*/build.rs --include='*.rs' 2>/dev/null |
  while IFS= read -r file; do
    awk -v at="$file" 'index($0, "temp_dir") { printf "%s:%d:%s\n", at, FNR, $0 }' "$file"
  done || true)
# The dependency has several spellings in a manifest: the key `tempfile = …`, `tempfile.workspace =
# true` or `"tempfile" = …`; a table header whose last segment is `tempfile`
# (`[dev-dependencies.tempfile]`, `[target.'cfg(unix)'.dev-dependencies.tempfile]`); and a renamed
# dependency's `package = "tempfile"` value. The root manifest is scanned too, so a workspace dependency
# is a hit wherever it is written; a member path that merely contains the name is not a key.
tempfile_hits=$(grep -nE '^[[:space:]]*"?tempfile"?[[:space:]]*([.=])|package[[:space:]]*=[[:space:]]*"tempfile"|^\[.*[.]"?tempfile"?\]' \
  "$ROOT"/Cargo.toml "$ROOT"/crates/*/Cargo.toml 2>/dev/null || true)
if [ -n "$tmpdir_hits" ] || [ -n "$tmpdir_imports" ] || [ -n "$tempfile_hits" ]; then
  [ -z "$tmpdir_hits" ] || printf '%s\n' "$tmpdir_hits"
  [ -z "$tmpdir_imports" ] || printf '%s\n' "$tmpdir_imports"
  [ -z "$tempfile_hits" ] || printf '%s\n' "$tempfile_hits"
  echo "TMPDIR fail: a test dir must be a common::TmpDir under target/tmp (RAM-backed /tmp leaked 3.3 GB on 2026-12-16)"
  exit 1
fi
echo "TMPDIR ok"

# BOUNDED: a collection the prelude keeps for the document's life is where an "unbounded" review finding
# comes from — a page appends to it and nothing removes the entries. So every Map, Set or array the
# prelude builds at its top indent — an empty `new Map()`, one seeded with `new Map(iter)`, a literal as
# `= [..]`, under `const`, `let` or `var` — must say, on its line or the one above, why it stays bounded:
# the cap constant, where an entry leaves, or the existing limit that stops it. Text only, no cargo; a tree
# with no prelude (the workflow selftest's throwaway crates) has nothing to check.
PRELUDE=$ROOT/crates/meow-js/src/prelude.js
unbounded=""
if [ -f "$PRELUDE" ]; then
  unbounded=$(awk '
    /^  (const|let|var) [A-Za-z_$][A-Za-z0-9_$]* = (new (Map|Set)\(|\[)/ {
      if (prev !~ /\/\/ bounded:/ && $0 !~ /\/\/ bounded:/) {
        printf "%d:%s\n", NR, $0
      }
    }
    { prev = $0 }
  ' "$PRELUDE")
fi
if [ -n "$unbounded" ]; then
  printf '%s\n' "$unbounded"
  echo "BOUNDED fail: a collection a page can append to needs a cap, pruning, or the reason it stays bounded"
  exit 1
fi
echo "BOUNDED ok"

# A decision is named in a code comment by its title, not its number (CONTRIBUTING.md): docs/DECISIONS.md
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

# The gate's own test is slow, so it runs only for a branch that changes what it tests. Run by nobody, it was
# red for a day with every case stopped at one new step (2026-12-22).
if git -C "$ROOT" rev-parse --verify -q origin/staging >/dev/null 2>&1; then
  base=$(git -C "$ROOT" merge-base origin/staging HEAD 2>/dev/null || true)
  if [ -n "$base" ] && ! git -C "$ROOT" diff --quiet "$base" HEAD -- scripts/gate.sh scripts/bench.sh \
    scripts/perf_compare.py scripts/docs_check.sh scripts/tests/workflow_selftest.sh; then
    if ! bash "$SCRIPT_DIR/tests/workflow_selftest.sh" >"$TMP/selftest.log" 2>&1; then
      grep '^not ok' "$TMP/selftest.log" | cut -c1-200 >"$TMP/selftest.fail" || true
      step_fail SELFTEST "bash scripts/tests/workflow_selftest.sh" "$TMP/selftest.fail"
    fi
    echo "SELFTEST ok"
  fi
fi

# The browser on Servo is a workspace of its own and slow to build, so only a branch that changes it, or a crate it
# uses, checks it.
if [ -z "$CRATE" ] && [ -d "$ROOT/browser" ] && git -C "$ROOT" rev-parse --verify -q origin/staging >/dev/null 2>&1; then
  base=$(git -C "$ROOT" merge-base origin/staging HEAD 2>/dev/null || true)
  if [ -n "$base" ] && ! git -C "$ROOT" diff --quiet "$base" HEAD -- browser scripts/browser_gate.sh \
    crates/meow-nav crates/meow-profile; then
    if ! bash "$SCRIPT_DIR/browser_gate.sh" >"$TMP/browser.log" 2>&1; then
      step_fail BROWSER "bash scripts/browser_gate.sh" "$TMP/browser.log"
    fi
    tail -1 "$TMP/browser.log"
  fi
fi

# `.hermes/` is this machine's planning space, never the repo's: a clone without the checkout's local
# ignore can `git add -A` it into a commit again (it happened once). A branch that adds any path under
# `.hermes/` fails the gate, so the next clone cannot repeat it. HEAD, not the worktree: the branch is
# what it committed, so an uncommitted delete of the file does not pass it. Compared from the merge
# base like DECREF: a path staging already carries is not blamed on this branch. Text only, no cargo; a
# tree with no origin/staging (the workflow selftest's throwaway crates) has no branch to compare
# against.
if git -C "$ROOT" rev-parse --verify -q origin/staging >/dev/null 2>&1; then
  base=$(git -C "$ROOT" merge-base origin/staging HEAD 2>/dev/null || true)
  if [ -z "$base" ]; then
    echo "HERMES skipped"
  else
    added=$(git -C "$ROOT" diff --name-only --diff-filter=A "$base" HEAD -- .hermes || true)
    if [ -n "$added" ]; then
      printf '%s\n' "$added"
      echo "HERMES fail: a branch may not add a path under .hermes/"
      exit 1
    fi
    echo "HERMES ok"
  fi
else
  echo "HERMES skipped"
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