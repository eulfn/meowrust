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
  (cd "$dir" && CARGO_TARGET_DIR=$TARGET_DIR bash "$GATE" "$@") >"$OUT" 2>&1
}

new_crate() { # new_crate <dir> <package name>
  mkdir -p "$1/src"
  # generate-lockfile needs a target; each case overwrites this placeholder with its own lib.rs.
  : >"$1/src/lib.rs"
  cat >"$1/Cargo.toml" <<EOF
[package]
name = "$2"
version = "0.1.0"
edition = "2024"

[workspace]
EOF
  lock_tree "$1"
}

# gate.sh runs its cargo steps under `--locked`, which refuses a tree whose Cargo.lock it would have to
# write, so every throwaway crate needs one before the gate is driven in it.
lock_tree() {
  if ! (cd "$1" && cargo generate-lockfile --offline >/dev/null 2>&1); then
    echo "selftest: cargo generate-lockfile --offline failed in $1" >&2
    exit 1
  fi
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

# 3b: the full gate builds every workspace test binary once and runs four at a time (docs/findings/
# 018-gate-time.md). Two integration binaries that each hold for 700 ms can only overlap if they run
# beside each other; cargo's own runner starts them one after another, so this check is red on the
# serial gate and green on the parallel one. `TEST ok 2/2` proves both binaries ran and both counted.
PAR_CRATE=$TMP/parallel
new_crate "$PAR_CRATE" selftest-parallel
cat >"$PAR_CRATE/src/lib.rs" <<'EOF'
//! Selftest fixture: the integration binaries carry the tests.
EOF
mkdir -p "$PAR_CRATE/tests/mark"
cat >"$PAR_CRATE/tests/mark/mod.rs" <<'EOF'
//! Writes when this binary held, so the selftest can tell whether two binaries ran at the same time.

use std::io::Write;

pub fn hold(tag: &str) {
    let Ok(path) = std::env::var("SELFTEST_MARK") else {
        return;
    };
    let stamp = |edge: &str| {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock")
            .as_millis();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .expect("the mark file");
        writeln!(file, "{tag} {edge} {ms}").expect("a mark line");
    };
    stamp("start");
    std::thread::sleep(std::time::Duration::from_millis(700));
    stamp("end");
}
EOF
for tag in one two; do
  printf 'mod mark;\n\n#[test]\nfn holds_for_a_moment() {\n    mark::hold("%s");\n}\n' "$tag" \
    >"$PAR_CRATE/tests/$tag.rs"
done
export SELFTEST_MARK=$TMP/marks
: >"$SELFTEST_MARK"
if run_gate "$PAR_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'TEST ok 2/2 ignored=0' "$OUT"; then counted=ok; else counted=bad; fi
overlap=$(python3 - "$SELFTEST_MARK" <<'PY'
import sys

spans = {}
for line in open(sys.argv[1], encoding="utf-8"):
    tag, edge, ms = line.split()
    spans.setdefault(tag, {})[edge] = int(ms)
if len(spans) < 2 or any(len(s) != 2 for s in spans.values()):
    print(f"marks incomplete: {spans}")
    sys.exit(1)
a, b = (spans[tag] for tag in sorted(spans)[:2])
print("overlapped" if a["start"] < b["end"] and b["start"] < a["end"] else "serial")
PY
) || overlap="unreadable"
if [ "$counted" = ok ] && [ "$overlap" = overlapped ]; then
  ok "two test binaries ran at the same time and both were counted ($overlap)"
else
  bad "parallel test binaries: exit $rc, $counted, holds: $overlap; output: $(cat "$OUT")"
fi

# 3c: a failing integration binary fails the gate with its own output. The parallel runner starts the
# binaries itself, so this failure path is its code; the assertion's stdout is what must reach the log.
FAILBIN_CRATE=$TMP/failbin
new_crate "$FAILBIN_CRATE" selftest-failbin
cat >"$FAILBIN_CRATE/src/lib.rs" <<'EOF'
//! Selftest fixture: the integration binary carries the test.
EOF
mkdir -p "$FAILBIN_CRATE/tests"
cat >"$FAILBIN_CRATE/tests/boom.rs" <<'EOF'
#[test]
fn reports_its_own_failure() {
    println!("selftest-binary-failed");
    assert_eq!(1, 2, "the failing binary's own assertion");
}
EOF
if run_gate "$FAILBIN_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -qx 'TEST fail' "$OUT" && grep -q 'selftest-binary-failed' "$OUT"; then
  ok "a failing test binary fails the gate and its own output is in the log"
else
  bad "failing test binary: exit $rc, output: $(cat "$OUT")"
fi

# 3d: the parallel runner needs bash 5.1's `wait -n -p`; on 5.0 and older the option is refused with
# rc=2 and no pid, so a failed binary would leave no trace and a red suite could print `TEST ok`. The
# gate must refuse by name and exit 2 before any work. No bash 4 lives on this box, so the refusal is
# driven on a copy whose version comparison is forced to fail: the branch under test is what runs.
OLD_GATE=$TMP/gate-old-bash.sh
if python3 - "$GATE" "$OLD_GATE" <<'PY'
import sys

src = open(sys.argv[1], encoding="utf-8").read()
needle = (
    'if [ "${BASH_VERSINFO[0]}" -lt 5 ] || '
    '{ [ "${BASH_VERSINFO[0]}" -eq 5 ] && [ "${BASH_VERSINFO[1]}" -lt 1 ]; }; then'
)
if needle not in src:
    sys.exit(1)
open(sys.argv[2], "w", encoding="utf-8").write(src.replace(needle, "if true; then", 1))
PY
then
  if (cd "$NOMANIFEST" && bash "$OLD_GATE") >"$OUT" 2>&1; then rc=0; else rc=$?; fi
  if [ "$rc" -eq 2 ] && grep -qE '^GATE fail bash .*: the parallel test runner needs bash 5\.1' "$OUT" \
    && ! grep -q '^FMT' "$OUT"; then
    ok "old bash: one 'GATE fail bash' line and exit 2, before any step"
  else
    bad "old bash: exit $rc, output: $(cat "$OUT")"
  fi
else
  bad "old bash: gate.sh has no version comparison the selftest can pin"
fi

# 3e: a memory-short box must not stall the runner, and must not run two binaries either. A floor
# above any real MemAvailable makes the memory gate false for every binary; with nothing running the
# next one must still start (one binary at a time is exactly the old serial gate's load) instead of
# sleeping for ever. The marks are the assertion: on the sleeping gate this run never ends, and on a
# gate that ignores the floor the two binaries still overlap.
: >"$SELFTEST_MARK"
if (cd "$PAR_CRATE" && CARGO_TARGET_DIR=$TARGET_DIR SELFTEST_MARK=$SELFTEST_MARK \
    GATE_MEMORY_FLOOR_KB=999999999999 timeout 120 bash "$GATE") >"$OUT" 2>&1; then rc=0; else rc=$?; fi
floored=$(python3 - "$SELFTEST_MARK" <<'PY'
import sys

spans = {}
for line in open(sys.argv[1], encoding="utf-8"):
    tag, edge, ms = line.split()
    spans.setdefault(tag, {})[edge] = int(ms)
if len(spans) < 2 or any(len(s) != 2 for s in spans.values()):
    print(f"marks incomplete: {spans}")
    sys.exit(1)
a, b = (spans[tag] for tag in sorted(spans)[:2])
print("overlapped" if a["start"] < b["end"] and b["start"] < a["end"] else "serial")
PY
) || floored="unreadable"
if [ "$rc" -eq 0 ] && grep -qx 'TEST ok 2/2 ignored=0' "$OUT" && [ "$floored" = serial ]; then
  ok "memory floor forced short: one binary at a time and the run still ends in TEST ok"
else
  bad "memory floor forced short: exit $rc, holds: $floored; output: $(cat "$OUT")"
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

# SEAM: a test seam imported under another name in a crate's src/ is a failure even though no call
# carries the seam's name. The module is cfg'd out, so fmt, clippy and the tests still pass and the
# gate's text check is what reads the line. The crate sits under crates/, the path the check reads.
SEAM_DIR=$TMP/seam
mkdir -p "$SEAM_DIR/crates/selftest-seam/src"
printf '[workspace]\nmembers = ["crates/selftest-seam"]\nresolver = "2"\n' >"$SEAM_DIR/Cargo.toml"
printf '[package]\nname = "selftest-seam"\nversion = "0.1.0"\nedition = "2024"\n' \
  >"$SEAM_DIR/crates/selftest-seam/Cargo.toml"
cat >"$SEAM_DIR/crates/selftest-seam/src/lib.rs" <<'EOF'
//! A test seam imported under another name: the call (`fast(..)`) does not carry the seam's name.

#[cfg(any())]
mod hidden {
    use meow_js::with_idle_scale as fast;

    pub fn run() {
        fast(1.0, || {});
    }
}
EOF
lock_tree "$SEAM_DIR"
if run_gate "$SEAM_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx "SEAM fail: a meow-js test seam is imported into a crate's src/" "$OUT"; then
  ok "SEAM: an aliased import of a test seam fails the gate"
else
  bad "SEAM alias: exit $rc, output: $(cat "$OUT")"
fi

# 6: --perf with no baseline fails loudly, it is never a silent pass (R10).
if run_gate "$PASS_CRATE" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'GATE fail no baseline' "$OUT"; then
  ok "--perf with no baseline: exit 1 and 'GATE fail no baseline'"
else
  bad "--perf with no baseline: exit $rc, output: $(cat "$OUT")"
fi

# 7: bench.sh on the real project asserts the output shape, not which stages exist.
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
  for stage in load parse; do
    case $stage in
      load) crate=crates/meow-net ;;
      parse) crate=crates/meow-cli ;;
    esac
    if [ "$stage" = load ] && [ ! -f "$PROJ/crates/meow-net/examples/load_bench.rs" ]; then
      grep -qx 'stage=load status=absent' "$OUT" ||
        problem="crate exists without the bench example, but no 'stage=load status=absent'"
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

# 8: a test that builds its own dir from the OS temp dir fails the gate, whichever spelling it
# takes. /tmp is RAM on this laptop, and the leftovers of 2026-12-16 held 3.3 GB until the machine
# swapped; a test dir goes through common::TmpDir under target/tmp instead. The check is text only,
# but the gate reaches it after the cargo steps, so the crate builds and its test passes.
TMPDIR_CRATE=$TMP/tmpdir
SELFTEST_CRATE=$TMPDIR_CRATE/crates/selftest-tmpdir
mkdir -p "$SELFTEST_CRATE/src" "$SELFTEST_CRATE/tests"
printf '[workspace]\nmembers = ["crates/selftest-tmpdir", "crates/selftest-tmpdir/local-tempfile"]\nresolver = "2"\n' >"$TMPDIR_CRATE/Cargo.toml"
printf 'pub fn answer() -> u32 {\n    42\n}\n' >"$SELFTEST_CRATE/src/lib.rs"
mkdir -p "$SELFTEST_CRATE/local-tempfile/src"
printf '[package]\nname = "tempfile"\nversion = "0.1.0"\nedition = "2024"\n' >"$SELFTEST_CRATE/local-tempfile/Cargo.toml"
printf 'pub fn tempdir() -> u32 {\n    0\n}\n' >"$SELFTEST_CRATE/local-tempfile/src/lib.rs"

# The gate prints a hit with its file and line; the `TMPDIR fail` line and cargo's `Compiling
# tempfile` line are not a proof, so a case asks for the hit line itself — a `temp.rs:` or
# `Cargo.toml:` line that carries the offending text.
printed() { # printed <file prefix> <text>
  awk -v file="$1" -v text="$2" 'index($0, file) && index($0, text) { found = 1 } END { exit !found }' "$OUT"
}

tmpdir_case() { # tmpdir_case <description> <printed text> <test body> [dependency line] [hit file]
  local what=$1 text=$2 body=$3 dep=${4:-} hit=${5:-temp.rs:}
  printf '[package]\nname = "selftest-tmpdir"\nversion = "0.1.0"\nedition = "2024"\n' >"$SELFTEST_CRATE/Cargo.toml"
  if [ -n "$dep" ]; then printf '\n[dependencies]\n%s\n' "$dep" >>"$SELFTEST_CRATE/Cargo.toml"; fi
  printf '#[test]\nfn builds_a_dir() {\n%s\n}\n' "$body" >"$SELFTEST_CRATE/tests/temp.rs"
  lock_tree "$TMPDIR_CRATE"
  if run_gate "$TMPDIR_CRATE"; then rc=0; else rc=$?; fi
  if [ "$rc" -ne 0 ] && grep -q '^TMPDIR fail' "$OUT" && printed "$hit" "$text"; then
    ok "$what: exit $rc, 'TMPDIR fail' and the hit line printed"
  else
    bad "$what: exit $rc, output: $(cat "$OUT")"
  fi
}

tmpdir_case 'env::temp_dir' 'env::temp_dir' '    assert!(std::env::temp_dir().exists());'
tmpdir_case 'std::env::{self, temp_dir}' 'use std::env::{self, temp_dir}' '    use std::env::{self, temp_dir};
    let _ = env::var("HOME");
    assert!(temp_dir().exists());'
tmpdir_case 'TMPDIR' 'TMPDIR' '    let _ = std::env::var("TMPDIR");'
tmpdir_case 'tempfile' 'tempfile =' '    assert_eq!(tempfile::tempdir(), 0);' 'tempfile = { path = "local-tempfile" }' 'Cargo.toml:'

# rustfmt breaks a braced import where the list stops fitting: one name per line, or the list on a
# continuation line. Both layouts are planted (the `skip` keeps rustfmt from undoing them), because
# a grep that reads one line at a time sees neither.
tmpdir_case 'multi-line std::env import' 'temp_dir,' '    #[rustfmt::skip]
    use std::env::{
        self,
        temp_dir,
    };
    let _ = env::var("HOME");
    assert!(temp_dir().exists());'
tmpdir_case 'continuation-line std::env import' 'temp_dir,' '    #[rustfmt::skip]
    use std::env::{
        self, temp_dir,
    };
    let _ = env::var("HOME");
    assert!(temp_dir().exists());'

# The repo spells a dependency `name.workspace = true` in the crate and the version in the root's
# [workspace.dependencies]; the root line is a hit of its own, so the case asks for the crate's line
# and proves that spelling is scanned.
printf '[workspace]\nmembers = ["crates/selftest-tmpdir", "crates/selftest-tmpdir/local-tempfile"]\nresolver = "2"\n\n[workspace.dependencies]\ntempfile = { path = "crates/selftest-tmpdir/local-tempfile" }\n' >"$TMPDIR_CRATE/Cargo.toml"
printf '[package]\nname = "selftest-tmpdir"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\ntempfile.workspace = true\n' >"$SELFTEST_CRATE/Cargo.toml"
printf '#[test]\nfn builds_a_dir() {\n    assert_eq!(tempfile::tempdir(), 0);\n}\n' >"$SELFTEST_CRATE/tests/temp.rs"
lock_tree "$TMPDIR_CRATE"
if run_gate "$TMPDIR_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -q '^TMPDIR fail' "$OUT" && printed 'Cargo.toml:' 'tempfile.workspace = true'; then
  ok "tempfile.workspace = true: exit $rc, 'TMPDIR fail' and the crate's line printed"
else
  bad "tempfile.workspace = true: exit $rc, output: $(cat "$OUT")"
fi

# A dependency declared as its own table is the same entry under another spelling.
printf '[package]\nname = "selftest-tmpdir"\nversion = "0.1.0"\nedition = "2024"\n\n[dev-dependencies.tempfile]\npath = "local-tempfile"\n' >"$SELFTEST_CRATE/Cargo.toml"
lock_tree "$TMPDIR_CRATE"
if run_gate "$TMPDIR_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -q '^TMPDIR fail' "$OUT" && printed 'Cargo.toml:' '[dev-dependencies.tempfile]'; then
  ok "[dev-dependencies.tempfile]: exit $rc, 'TMPDIR fail' and the table line printed"
else
  bad "[dev-dependencies.tempfile]: exit $rc, output: $(cat "$OUT")"
fi

# The import spellings that hide a bare `temp_dir()` from the qualified-path grep: a nested group,
# a glob and an alias. The root goes back to a plain workspace so a hit can only be the import.
printf '[workspace]\nmembers = ["crates/selftest-tmpdir", "crates/selftest-tmpdir/local-tempfile"]\nresolver = "2"\n' >"$TMPDIR_CRATE/Cargo.toml"
tmpdir_case 'nested std::{env::{self, temp_dir}}' 'use std::{env::{self, temp_dir}}' '    #[rustfmt::skip]
    use std::{env::{self, temp_dir}};
    let _ = env::var("HOME");
    assert!(temp_dir().exists());'
tmpdir_case 'glob std::env::*' 'temp_dir' '    use std::env::*;
    assert!(temp_dir().exists());'
tmpdir_case 'aliased std::env as e' 'e::temp_dir' '    use std::env as e;
    assert!(e::temp_dir().exists());'

# The rest are manifest spellings of the same dependency: a renamed `package = "tempfile"` value, a
# quoted key, and a target-specific table.
tmpdir_case 'renamed tempfile dependency' 'package = "tempfile"' '    assert_eq!(tmp::tempdir(), 0);' 'tmp = { package = "tempfile", path = "local-tempfile" }' 'Cargo.toml:'
tmpdir_case 'quoted tempfile dependency key' '"tempfile" =' '    assert_eq!(tempfile::tempdir(), 0);' '"tempfile" = { path = "local-tempfile" }' 'Cargo.toml:'
cat >"$SELFTEST_CRATE/Cargo.toml" <<'EOF'
[package]
name = "selftest-tmpdir"
version = "0.1.0"
edition = "2024"

[target.'cfg(unix)'.dev-dependencies.tempfile]
path = "local-tempfile"
EOF
printf '#[test]\nfn builds_a_dir() {\n    assert_eq!(tempfile::tempdir(), 0);\n}\n' >"$SELFTEST_CRATE/tests/temp.rs"
lock_tree "$TMPDIR_CRATE"
if run_gate "$TMPDIR_CRATE"; then rc=0; else rc=$?; fi
if [ "$rc" -ne 0 ] && grep -q '^TMPDIR fail' "$OUT" && printed 'Cargo.toml:' "[target.'cfg(unix)'.dev-dependencies.tempfile]"; then
  ok "[target.'cfg(unix)'.dev-dependencies.tempfile]: exit $rc, 'TMPDIR fail' and the table line printed"
else
  bad "[target.'cfg(unix)'.dev-dependencies.tempfile]: exit $rc, output: $(cat "$OUT")"
fi

# 9: a page-lifetime collection in the prelude needs its reason on the line above. A throwaway tree with
# a `crates/meow-js/src/prelude.js` holding one unmarked `new Map()` fails the gate and prints the line;
# the same declaration with `// bounded:` passes. The check reads text, but the gate reaches it after the
# cargo steps, so the crate builds and its (empty) suite passes.
BOUNDED_TREE=$TMP/bounded
mkdir -p "$BOUNDED_TREE/crates/meow-js/src"
printf '[workspace]\nmembers = ["crates/meow-js"]\nresolver = "2"\n' >"$BOUNDED_TREE/Cargo.toml"
printf '[package]\nname = "meow-js"\nversion = "0.1.0"\nedition = "2024"\n' \
  >"$BOUNDED_TREE/crates/meow-js/Cargo.toml"
printf 'pub fn answer() -> u32 {\n    42\n}\n' >"$BOUNDED_TREE/crates/meow-js/src/lib.rs"
bounded_prelude() { # bounded_prelude [line above the declaration]
  {
    printf '(function (n, g) {\n'
    [ $# -eq 0 ] || printf '%s\n' "$1"
    printf '  const seen = new Map();\n  g.seen = seen;\n})(null, globalThis);\n'
  } >"$BOUNDED_TREE/crates/meow-js/src/prelude.js"
}
lock_tree "$BOUNDED_TREE"
bounded_prelude
if run_gate "$BOUNDED_TREE"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'BOUNDED fail: a collection a page can append to needs a cap, pruning, or the reason it stays bounded' "$OUT" \
  && grep -q 'const seen = new Map();' "$OUT"; then
  ok "BOUNDED: an unmarked page-lifetime collection fails the gate and prints the line"
else
  bad "BOUNDED unmarked: exit $rc, output: $(cat "$OUT")"
fi

bounded_prelude '  // bounded: MAX_SEEN (10) drops the oldest.'
if run_gate "$BOUNDED_TREE"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'BOUNDED ok' "$OUT" && grep -qx 'GATE ok tests=0/0 perf=skipped' "$OUT"; then
  ok "BOUNDED: the same collection with '// bounded:' above it passes"
else
  bad "BOUNDED marked: exit $rc, output: $(cat "$OUT")"
fi

# A collection seeded with data hides the same hazard behind `= [` or a constructor argument, and `var`
# declares one just as `const` does. Each spelling gets the same pair the `new Map()` case has.
bounded_seeded_prelude() { # bounded_seeded_prelude [line above the declaration] [declaration]
  {
    printf '(function (n, g) {\n'
    [ -z "${1:-}" ] || printf '%s\n' "$1"
    printf '%s\n})(null, globalThis);\n' "${2:-  const x = [1];}"
  } >"$BOUNDED_TREE/crates/meow-js/src/prelude.js"
}
bounded_seeded_prelude
if run_gate "$BOUNDED_TREE"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'BOUNDED fail: a collection a page can append to needs a cap, pruning, or the reason it stays bounded' "$OUT" \
  && grep -q 'const x = \[1\];' "$OUT"; then
  ok "BOUNDED: an unmarked seeded array fails the gate and prints the line"
else
  bad "BOUNDED seeded: exit $rc, output: $(cat "$OUT")"
fi

bounded_seeded_prelude '  // bounded: constant'
if run_gate "$BOUNDED_TREE"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'BOUNDED ok' "$OUT" && grep -qx 'GATE ok tests=0/0 perf=skipped' "$OUT"; then
  ok "BOUNDED: the same seeded array with '// bounded:' above it passes"
else
  bad "BOUNDED seeded marked: exit $rc, output: $(cat "$OUT")"
fi

bounded_seeded_prelude '' '  var seen = new Map(entries);'
if run_gate "$BOUNDED_TREE"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'BOUNDED fail: a collection a page can append to needs a cap, pruning, or the reason it stays bounded' "$OUT" \
  && grep -q 'var seen = new Map(entries);' "$OUT"; then
  ok "BOUNDED: an unmarked 'var' collection built from an iterable fails the gate"
else
  bad "BOUNDED var seeded: exit $rc, output: $(cat "$OUT")"
fi

# --perf with a baseline, end to end, on a throwaway tree (proves R10's regression branch).
PERF_DIR=$TMP/perf
mkdir -p "$PERF_DIR/crates/meow-net" "$PERF_DIR/crates/meow-cli" \
  "$PERF_DIR/crates/meow-shell/src" "$PERF_DIR/crates/meow-shell/examples" \
  "$PERF_DIR/src" "$PERF_DIR/bench/pages"
cp "$PROJ"/bench/pages/*.html "$PERF_DIR/bench/pages/"
cat >"$PERF_DIR/Cargo.toml" <<'EOF'
[package]
name = "meow-cli"
version = "0.1.0"
edition = "2024"

[workspace]
members = ["crates/meow-shell"]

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
# A stub of meow-shell's phase_times probe: the tree needs one, because `parse`/`style`/`text`/`layout`
# are measured from that probe (R31), not from `meow dump`. It prints the two lines bench.sh reads.
cat >"$PERF_DIR/crates/meow-shell/Cargo.toml" <<'EOF'
[package]
name = "meow-shell"
version = "0.1.0"
edition = "2024"

[features]
phase-times = []
EOF
cat >"$PERF_DIR/crates/meow-shell/src/lib.rs" <<'EOF'
//! Test stub: scripts/tests/workflow_selftest.sh builds this in place of the real probe.
EOF
cat >"$PERF_DIR/crates/meow-shell/examples/phase_times.rs" <<'EOF'
//! Test stub: prints the same `parse_ms:` and `Resolve(...)` lines the real probe does.
fn main() {
    println!("page: stub");
    println!("bytes: 1");
    println!("viewport: 1200x800");
    println!("parse_ms: 10.00");
    println!("# first resolve");
    println!(
        "Resolve(1): 5.0ms (style: 1.0ms, damage: 1.0us, construct: 1.0us, pconstruct: 3.0ms, layout: 0.5ms, transform: 1.0us, paint_tree: 1.0us, c_damage: 1.0us, subdocs: 1.0us)"
    );
}
EOF
lock_tree "$PERF_DIR"
write_baseline() { # write_baseline <wall_ms> <peak_kib> [extra key]
  # The throwaway tree has crates/meow-net but no bench example, so only the probe stages are written
  # into this baseline; the tree measures style/text/layout/dump too, and only the probe's parse/large
  # peak_kib and four wall_ms keys are ever judged. The four judged wall keys carry the same numbers:
  # the stub probe measures them, and a baseline that omits a judged key fails by design.
  python3 - "$PERF_DIR/bench/baseline.json" "$1" "$2" "${3:-}" <<'PY'
import json
import sys

entries = {}
for stage in ("parse",):
    for page in ("small", "medium", "large"):
        entries[f"{stage}/{page}"] = {"wall_ms": float(sys.argv[2]), "peak_kib": int(sys.argv[3])}
if sys.argv[4]:
    entries[sys.argv[4]] = {"wall_ms": float(sys.argv[2]), "peak_kib": int(sys.argv[3])}
for key in ("text/medium", "text/large", "style/large", "layout/large"):
    entries[key] = {"wall_ms": float(sys.argv[2]), "peak_kib": int(sys.argv[3])}
doc = {"version": 1, "recorded_at": "2026-12-09T00:00:00Z", "entries": entries}
with open(sys.argv[1], "w", encoding="utf-8") as fh:
    json.dump(doc, fh, indent=2, sort_keys=True)
PY
}

# A crate dir without the bench example is reported absent, never timed as parse.
if (cd "$PERF_DIR" && CARGO_TARGET_DIR=$TARGET_DIR bash "$BENCH") >"$OUT" 2>&1; then rc=0; else rc=$?; fi
parse_lines=$(grep -cE '^stage=parse page=(small|medium|large) wall_ms=[0-9.]+ peak_kib=[0-9]+ runs=5$' "$OUT" || true)
if [ "$rc" -eq 0 ] && grep -qx 'stage=load status=absent' "$OUT" && [ "$parse_lines" -eq 3 ]; then
  ok "missing load example: 'stage=load status=absent' and parse measured alone"
else
  bad "missing load example: exit $rc, $parse_lines parse lines, output: $(cat "$OUT")"
fi

# bench.sh names its estimator (min of 5 with the warm-up dropped) on every metric line.
if [ "$rc" -eq 0 ] && grep -qE '^stage=[a-z]+ page=(small|medium|large) wall_ms=[0-9.]+ peak_kib=[0-9]+ runs=5$' "$OUT"; then
  ok "bench.sh prints wall_ms and runs=5 on every metric line"
else
  bad "bench.sh runs= field: exit $rc, output: $(cat "$OUT")"
fi

# An impossible baseline must still be caught; with peak_kib 1 any real run (thousands of KiB) makes
# the judged key parse/large a regression, and wall_ms is not judged at all.
write_baseline 0.01 1
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -q '^PERF regressed parse/large peak_kib' "$OUT" \
  && grep -qx 'GATE fail tests=0/0 perf=regressed' "$OUT" && ! grep -q '^PERF skipped' "$OUT"; then
  ok "--perf against an impossible baseline: exit 1, regression named, perf=regressed"
else
  bad "--perf regression: exit $rc, output: $(cat "$OUT")"
fi

# The <= 0 branch still guards peak_kib on the judged key: a zero baseline makes any measured value a
# regression.
write_baseline 100000 0
if run_gate "$PERF_DIR" --perf; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -q '^PERF regressed parse/large peak_kib 0 -> ' "$OUT" && grep -qx 'GATE fail tests=0/0 perf=regressed' "$OUT"; then
  ok "--perf with a zero peak_kib baseline: exit 1 and a peak_kib 0 -> N regression"
else
  bad "--perf zero peak_kib baseline: exit $rc, output: $(cat "$OUT")"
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

# Only parse/large peak_kib is judged among the peak keys (R10), and wall_ms only on the four keys the
# fontique-class cost showed up on; a wall_ms on any other key is recorded but never fails, however
# absurd. Fixed inputs keep these off the wall-clock noise bench.sh sees.
perf_rule() { # perf_rule <key> <old wall_ms> <old peak_kib> <new wall_ms> <new peak_kib>
  local key=$1 old_wall=$2 old_peak=$3 new_wall=$4 new_peak=$5
  local dir=$TMP/rule
  mkdir -p "$dir"
  # Every judged key is in the baseline, as in the real bench/baseline.json: the key under test with
  # the given numbers, the others flat. A judged key that vanished from a baseline is a failure by
  # design, so a one-key baseline would fail these cases on the missing keys instead of the rule.
  python3 - "$dir/baseline.json" "$key" "$old_wall" "$old_peak" <<'PY'
import json
import sys

judged = ("parse/large", "text/medium", "text/large", "style/large", "layout/large")
entries = {k: {"wall_ms": 100, "peak_kib": 100000} for k in judged}
entries[sys.argv[2]] = {"wall_ms": float(sys.argv[3]), "peak_kib": int(sys.argv[4])}
doc = {"version": 1, "recorded_at": "2026-12-09T00:00:00Z", "entries": entries}
with open(sys.argv[1], "w", encoding="utf-8") as fh:
    json.dump(doc, fh, indent=2, sort_keys=True)
PY
  # The log carries the key under test and a flat line for every other judged key.
  : >"$dir/bench.log"
  for other in parse/large text/medium text/large style/large layout/large; do
    if [ "$other" = "$key" ]; then
      printf 'stage=%s page=%s wall_ms=%s peak_kib=%s\n' "${key%%/*}" "${key##*/}" "$new_wall" "$new_peak" >>"$dir/bench.log"
    else
      printf 'stage=%s page=%s wall_ms=100 peak_kib=100000\n' "${other%%/*}" "${other##*/}" >>"$dir/bench.log"
    fi
  done
  python3 "$SCRIPTS/perf_compare.py" "$dir/baseline.json" "$dir/bench.log"
}

if perf_rule parse/large 1.0 1000 1.9 1000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -q '^PERF wall_ms judged on ' "$OUT" && ! grep -q '^PERF regressed' "$OUT"; then
  ok "wall_ms 1.0 -> 1.9 ms on an unjudged key is never judged: exit 0"
else
  bad "wall_ms 1.0 -> 1.9: exit $rc, output: $(cat "$OUT")"
fi

if perf_rule parse/large 1.0 1000 50.0 1000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && ! grep -q '^PERF regressed' "$OUT"; then
  ok "wall_ms 1.0 -> 50.0 ms on an unjudged key is still never judged: the absurd case is the point, exit 0"
else
  bad "wall_ms 1.0 -> 50.0: exit $rc, output: $(cat "$OUT")"
fi

if perf_rule parse/large 1000 1000 1000 1110 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'PERF regressed parse/large peak_kib 1000 -> 1110 (+11.0%)' "$OUT" \
  && grep -q '^PERF wall_ms judged on ' "$OUT"; then
  ok "peak_kib 1000 -> 1110 KiB on parse/large regresses and names the key"
else
  bad "peak_kib regression: exit $rc, output: $(cat "$OUT")"
fi

# R10 as amended: only parse/large peak_kib is judged; the four cases below fail if the rule is wrong.
# 1: parse/large +11% over the baseline -> exit 1 and the key is named, in the exact wording gate.sh
# turns into perf=regressed.
if perf_rule parse/large 42.31 21448 42.31 23808 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'PERF regressed parse/large peak_kib 21448 -> 23808 (+11.0%)' "$OUT"; then
  ok "parse/large +11%: exit 1 and 'PERF regressed parse/large peak_kib 21448 -> 23808 (+11.0%)'"
else
  bad "parse/large +11%: exit $rc, output: $(cat "$OUT")"
fi

# 2: a start-up key (load/small) +19% while parse/large is unchanged -> exit 0, and the moved key is
# still printed so the reader can see it: its +19% must be visible while the exit code stays 0.
MULTI=$TMP/multi
mkdir -p "$MULTI"
cat >"$MULTI/baseline.json" <<'EOF'
{
  "version": 1,
  "recorded_at": "2026-12-09T00:00:00Z",
  "entries": {
    "load/small": {"wall_ms": 0.73, "peak_kib": 11964},
    "parse/large": {"wall_ms": 42.31, "peak_kib": 21448},
    "text/medium": {"wall_ms": 10, "peak_kib": 100000},
    "text/large": {"wall_ms": 10, "peak_kib": 100000},
    "style/large": {"wall_ms": 10, "peak_kib": 100000},
    "layout/large": {"wall_ms": 10, "peak_kib": 100000}
  }
}
EOF
printf 'stage=load page=small wall_ms=0.73 peak_kib=14237\nstage=parse page=large wall_ms=42.31 peak_kib=21448\nstage=text page=medium wall_ms=10 peak_kib=100000\nstage=text page=large wall_ms=10 peak_kib=100000\nstage=style page=large wall_ms=10 peak_kib=100000\nstage=layout page=large wall_ms=10 peak_kib=100000\n' >"$MULTI/bench.log"
if python3 "$SCRIPTS/perf_compare.py" "$MULTI/baseline.json" "$MULTI/bench.log" >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'PERF measured load/small peak_kib 11964 -> 14237 (+19.0%) not judged' "$OUT" \
  && ! grep -q '^PERF regressed' "$OUT"; then
  ok "load/small +19% (parse/large flat): exit 0 and the +19% is printed, never judged"
else
  bad "load/small +19%: exit $rc, output: $(cat "$OUT")"
fi

# 3: a baseline key the current run did not measure -> exit 1 with 'stage missing', even though the
# measured key (parse/large) is fine: a lost claim is a failure, and it applies to reported keys too.
printf 'stage=parse page=large wall_ms=42.31 peak_kib=21448\n' >"$MULTI/bench.log"
if python3 "$SCRIPTS/perf_compare.py" "$MULTI/baseline.json" "$MULTI/bench.log" >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'stage missing: load/small' "$OUT"; then
  ok "unmeasured baseline key: exit 1 and 'stage missing: load/small'"
else
  bad "unmeasured baseline key: exit $rc, output: $(cat "$OUT")"
fi

# 7: a judged key missing from the baseline -> exit 1 with 'baseline missing', even though every key
# the baseline does carry is fine: the comparison walks the baseline, so a vanished key would stop
# being judged and the gate would still pass.
cat >"$MULTI/baseline.json" <<'EOF'
{
  "version": 1,
  "recorded_at": "2026-12-09T00:00:00Z",
  "entries": {
    "load/small": {"wall_ms": 0.73, "peak_kib": 11964}
  }
}
EOF
printf 'stage=load page=small wall_ms=0.73 peak_kib=11964\n' >"$MULTI/bench.log"
if python3 "$SCRIPTS/perf_compare.py" "$MULTI/baseline.json" "$MULTI/bench.log" >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'baseline missing: parse/large' "$OUT" \
  && grep -qx 'baseline missing: text/medium' "$OUT"; then
  ok "a judged key missing from the baseline: exit 1 and 'baseline missing: ...'"
else
  bad "baseline missing a judged key: exit $rc, output: $(cat "$OUT")"
fi

# 4: parse/large improving (or inside tolerance) -> exit 0, never a regression.
if perf_rule parse/large 42.31 21448 42.31 20000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'PERF ok parse/large peak_kib 21448 -> 20000 (-6.8%)' "$OUT" \
  && ! grep -q '^PERF regressed' "$OUT"; then
  ok "parse/large -6.8% (improved): exit 0, never a regression"
else
  bad "parse/large -6.8%: exit $rc, output: $(cat "$OUT")"
fi

# 5: wall_ms on a judged key (text/medium, text/large, style/large, layout/large) regresses past
# max(3x, +20 ms): 100 -> 2000 ms is the fontique-class 20x and must fail, naming the key and metric.
if perf_rule text/large 100 100000 2000 100000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -q '^PERF regressed text/large wall_ms' "$OUT"; then
  ok "text/large wall_ms 100 -> 2000 ms (20x): exit 1 and 'PERF regressed text/large wall_ms'"
else
  bad "text/large wall_ms 20x: exit $rc, output: $(cat "$OUT")"
fi

# 6: the same key at 1.8x, inside the 1.2-1.9x wall-clock swing, is noise: exit 0.
if perf_rule text/large 100 100000 180 100000 >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && ! grep -q '^PERF regressed' "$OUT"; then
  ok "text/large wall_ms 100 -> 180 ms (1.8x): exit 0"
else
  bad "text/large wall_ms 1.8x: exit $rc, output: $(cat "$OUT")"
fi

# 22) docs_check.sh: a doc naming a test file that is not on the tree fails with exit 1.
DOCS_CHECK=$SCRIPTS/docs_check.sh
BAD_DOC=$TMP/missing-test-doc.md
cat >"$BAD_DOC" <<'BAD'
This doc claims proof from `crates/meow-shell/tests/never_existed.rs`.
BAD
if (cd "$PROJ" && bash "$DOCS_CHECK" "$BAD_DOC") >"$OUT" 2>&1; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -q 'crates/meow-shell/tests/never_existed.rs' "$OUT"; then
  ok "docs_check: a doc naming a missing test file exits 1 and names it"
else
  bad "docs_check: doc naming a missing test file should exit 1 and name it (rc=$rc): $(tr '\n' ' ' <"$OUT")"
fi

# DECREF: a decision is named in a code comment by its title, not its number (CONTRIBUTING.md) — numbers
# change when branches merge. A throwaway git tree with an `origin/staging` ref: the base passes,
# a commit adding `// see D999` fails the gate, and one naming a title passes again.
DEC_DIR=$TMP/dec
mkdir -p "$DEC_DIR/crates/selftest-dec/src"
printf '[workspace]\nmembers = ["crates/selftest-dec"]\nresolver = "2"\n' >"$DEC_DIR/Cargo.toml"
printf '[package]\nname = "selftest-dec"\nversion = "0.1.0"\nedition = "2024"\n' >"$DEC_DIR/crates/selftest-dec/Cargo.toml"
dec_lib() { # dec_lib [comment line for the crate's src]
  printf 'pub fn answer() -> u32 {\n    42\n}\n' >"$DEC_DIR/crates/selftest-dec/src/lib.rs"
  [ $# -eq 0 ] || printf '%s\n' "$1" >>"$DEC_DIR/crates/selftest-dec/src/lib.rs"
}
dec_commit() { # dec_commit <comment line>
  dec_lib "$1"
  git -C "$DEC_DIR" add -A
  git -C "$DEC_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
    commit -qm "dec: $1"
}
dec_lib
lock_tree "$DEC_DIR"
git -C "$DEC_DIR" init -q
git -C "$DEC_DIR" add -A
git -C "$DEC_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
  commit -qm "dec: base"
git -C "$DEC_DIR" update-ref refs/remotes/origin/staging HEAD
if run_gate "$DEC_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'DECREF ok' "$OUT"; then
  ok "DECREF: a branch that adds no D-number comment passes"
else
  bad "DECREF base: exit $rc, output: $(cat "$OUT")"
fi

dec_commit '// see D999'
if run_gate "$DEC_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'DECREF fail: name the decision by its title, not its number' "$OUT" \
  && grep -q 'D999' "$OUT"; then
  ok "DECREF: an added '// see D999' fails the gate and prints the line"
else
  bad "DECREF D999: exit $rc, output: $(cat "$OUT")"
fi

dec_commit '// see "Build on Blitz"'
if run_gate "$DEC_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'DECREF ok' "$OUT" && grep -qx 'GATE ok tests=0/0 perf=skipped' "$OUT"; then
  ok "DECREF: the same line naming the decision's title passes"
else
  bad "DECREF title: exit $rc, output: $(cat "$OUT")"
fi

# DECREF compares against the merge base, not the staging tip: a branch cut before staging deleted a
# D-number line must not be blamed for the line still sitting in its own tree.
dec_lib '// see D998'
git -C "$DEC_DIR" add -A
git -C "$DEC_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
  commit -qm "dec: the branch's base carries a D-number line"
STAGING_BASE=$(git -C "$DEC_DIR" rev-parse HEAD)
git -C "$DEC_DIR" update-ref refs/remotes/origin/staging HEAD
dec_lib
git -C "$DEC_DIR" add -A
git -C "$DEC_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
  commit -qm "dec: staging drops the line"
git -C "$DEC_DIR" update-ref refs/remotes/origin/staging HEAD
git -C "$DEC_DIR" reset -q --hard "$STAGING_BASE"
if run_gate "$DEC_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'DECREF ok' "$OUT"; then
  ok "DECREF: a base line staging has since deleted is not blamed on the branch"
else
  bad "DECREF merge base: exit $rc, output: $(cat "$OUT")"
fi

# HERMES: `.hermes/` is this machine's planning space, never the repo's — a clone without the
# checkout's local ignore can `git add -A` it into a commit again (it happened once). A throwaway git
# tree with an `origin/staging` ref: the base passes, a commit adding `.hermes/plan.md` fails the gate
# and names the path, and removing it passes again.
HERMES_DIR=$TMP/hermes
mkdir -p "$HERMES_DIR/crates/selftest-hermes/src"
printf '[workspace]\nmembers = ["crates/selftest-hermes"]\nresolver = "2"\n' >"$HERMES_DIR/Cargo.toml"
printf '[package]\nname = "selftest-hermes"\nversion = "0.1.0"\nedition = "2024"\n' \
  >"$HERMES_DIR/crates/selftest-hermes/Cargo.toml"
printf 'pub fn answer() -> u32 {\n    42\n}\n' >"$HERMES_DIR/crates/selftest-hermes/src/lib.rs"
lock_tree "$HERMES_DIR"
git -C "$HERMES_DIR" init -q
git -C "$HERMES_DIR" add -A
git -C "$HERMES_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
  commit -qm "hermes: base"
git -C "$HERMES_DIR" update-ref refs/remotes/origin/staging HEAD
if run_gate "$HERMES_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'HERMES ok' "$OUT"; then
  ok "HERMES: a branch that adds no .hermes path passes"
else
  bad "HERMES base: exit $rc, output: $(cat "$OUT")"
fi

mkdir -p "$HERMES_DIR/.hermes"
printf 'plan\n' >"$HERMES_DIR/.hermes/plan.md"
git -C "$HERMES_DIR" add .hermes/plan.md
git -C "$HERMES_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
  commit -qm "hermes: a planning file"
if run_gate "$HERMES_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'HERMES fail: a branch may not add a path under .hermes/' "$OUT" \
  && grep -qx '.hermes/plan.md' "$OUT"; then
  ok "HERMES: an added .hermes/plan.md fails the gate and is named"
else
  bad "HERMES add: exit $rc, output: $(cat "$OUT")"
fi

# The branch is what it committed, not what the worktree shows now: deleting the committed file
# without committing the delete leaves HEAD holding the add, and the gate still refuses it.
rm -rf "$HERMES_DIR/.hermes"
if run_gate "$HERMES_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 1 ] && grep -qx 'HERMES fail: a branch may not add a path under .hermes/' "$OUT"; then
  ok "HERMES: an uncommitted delete does not hide the committed .hermes/plan.md"
else
  bad "HERMES worktree delete: exit $rc, output: $(cat "$OUT")"
fi

git -C "$HERMES_DIR" add -A
git -C "$HERMES_DIR" -c user.name=selftest -c user.email=selftest@users.noreply.github.com \
  commit -qm "hermes: drop the planning file"
if run_gate "$HERMES_DIR"; then rc=0; else rc=$?; fi
if [ "$rc" -eq 0 ] && grep -qx 'HERMES ok' "$OUT" && grep -qx 'GATE ok tests=0/0 perf=skipped' "$OUT"; then
  ok "HERMES: the same branch with the file removed passes again"
else
  bad "HERMES removal: exit $rc, output: $(cat "$OUT")"
fi

if [ "$failed" -ne 0 ]; then
  echo "selftest: FAILED"
  exit 1
fi
echo "selftest ok ($checks checks)"