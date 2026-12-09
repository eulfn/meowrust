# Workflow log

The point of this run was the workflow, not the browser. This file records what the pilot cost, where it
misled us, and the changes to apply before M1. Numbers only; adjectives are not evidence.

## Wall time per role (from `team.py`'s own timings)

| task | role | wall time | attempts | outcome |
|---|---|---|---|---|
| T1 workflow scripts | developer | 380 s | 1 | done, accepted |
| T2 fetch/parse research | researcher | 338 s | 2 (first result file had the wrong format) | done, accepted |
| T3 workspace + meow-net | developer | 265 s | 1 | work good, run reported `ok:false` (see below) |
| T1 round 2: bench fetch stage | developer | 251 s | 1 | work good, run reported `ok:false` (see below) |
| T7 gate noise slack | developer | 252 s | 1 | done, accepted |
| T4 meow-cli | developer | 548 s | 2 | done, accepted |
| T5 tests + first baseline | tester | 319 s | 1 | pass |
| T8 min-of-N + load guard | developer | 275 s | 1 | done, accepted |
| **total role time** | | **2 628 s ≈ 44 min** | | 8 runs, 6 accepted first time |

Orchestrator time is not in that number: reading, verifying each run myself, six commits, and the measurement
investigation below took roughly as long again.

## Fix rounds per task
- No task needed a fix round. The three extra runs (T7, T8, T1 round 2) were new requirements found by
  measuring, not repairs of failed work.
- Two runs consumed their automatic retry: T2 (result format) and T4 (result format). Both then passed.

## `ok:false` runs and why
1. **T3** — `violations: ["Cargo.lock: not allowed for developer"]`. The brief asked the developer to commit
   the lockfile; T3's `files:` did not list it. My omission. Fixed by adding `Cargo.lock` to the plan line,
   keeping the tree (reverting a lockfile would break the build).
2. **T1 round 2** — `violations: ["docs/IMPLEMENTATION_PLAN.md: not allowed for developer"]`. The developer
   did not touch it: **I** edited the plan while the role was running, and `team.py` compares a snapshot taken
   at start, so it attributed my edit to the role. Cost: one confusing result. Rule for me: never write to the
   project while a role runs.

## Overclaims
None outright. One claim did not reproduce: **T5** reported `gate.sh --perf` exit 0 (`perf=ok`), and my run of
the same command on the same tree failed with `parse/medium wall_ms 7.52 -> 15.67 (+108.4%)`. T5 had disclosed
the transient failure and diagnosed it as load; the claim was true when made and false two minutes later.
That is exactly what a "done" means nothing without a reproducible check should look like, and it is the
reason for change 3 below.

## Proof that the gate catches a failure
Run by the Orchestrator on the finished tree, 2026-12-09:

```
$ scripts/gate.sh            # with crates/meow-cli/tests/zz_gate_proof.rs holding assert_eq!(2 + 2, 5)
FMT ok
CLIPPY ok
TEST fail
command: cargo test --workspace
...
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
GATE_EXIT=1

$ rm crates/meow-cli/tests/zz_gate_proof.rs && scripts/gate.sh
FMT ok
CLIPPY ok
TEST ok 20/20
GATE ok tests=20/20 perf=skipped        (exit 0)
```
The step order is real: a formatting-only mistake stops at `FMT`, a clippy lint at `CLIPPY` (both proven in
`scripts/tests/workflow_selftest.sh`, checks 5 and 6), a wrong result at `TEST`.

## The measurement problem (the pilot's real finding)
`bench.sh` measures five runs per stage/page and reports the minimum; `gate.sh --perf` compares it to
`bench/baseline.json`. On this laptop that comparison is **not reproducible**:

| measurement | value |
|---|---|
| same binary, 8 consecutive runs in one process, `parse/large` | 73.4 – 89.7 ms (1.22× spread) |
| three `bench.sh` runs minutes apart, `parse/large` (min of 5 each) | 57.9 / 99.5 / 110.9 ms (1.9× spread) |
| the same three runs, `parse/medium` (min of 5 each) | 12.5 / 8.5 / 11.5 ms |
| the same three runs, `peak_kib` | ±2 % |
| 1-minute load while measuring | 3.5 – 6.8 on 8 CPUs (Brave, Discord, the desktop session) |

So a 10 % wall-clock rule fires on noise, at every scale from 1 ms to 110 ms. `peak_kib` is the only metric
that behaves. M0's baseline (`bench/baseline.json`, saved 14:03:40Z) has `parse/large 47.49 ms`, taken in a
quiet moment, and gate.sh passed against it a minute later — a baseline that low will look "regressed" most
of the time. **This needs a decision before M1** (see the last section).

## The three workflow changes applied before M1
1. **A task that creates a Cargo workspace must list `Cargo.lock` in `files:`.** `cargo` writes it on the
   first build, so the file rule flags a legal artifact and the run ends `ok:false` for nothing. Applied to
   T3's plan line; the same applies to every future workspace-creating task.
2. **The Orchestrator does not write to the project while a role runs.** Even a doc tick is attributed to the
   role as a violation, because `team.py` snapshots the tree at start. Wait for the run to exit, then edit.
3. **Tasks with a build edge do not run in parallel.** The plan asked for two Developers in parallel in M0;
   `meow-cli` path-depends on `meow-net`, so T3 → T4 ran in sequence. The only batch that was safe (and used)
   was T1 + T2 (scripts vs research, no shared files, no dependency). `--parallel` is for tasks with disjoint
   files *and* no path dependency.

## Open for the user (a 4th change, so I did not make it)
Wall-clock judging at 10 % is not measurable on this machine; the options are (a) judge only `peak_kib` and
record `wall_ms` as history, (b) fail only on a gross regression (roughly 2.5×, which no noise span here
reaches), or (c) keep 10 % and accept a gate that flaps when the laptop is busy. This belongs to the user
because it changes what R10 means. Whatever is chosen, the bench methodology that actually works for
performance work — A/B in one process, warm-up, many repetitions, the *difference* rather than two
independent runs — is an M8 problem, not an M0 one.

## Independent review (T6, fresh Reviewer, 356 s)
Verdict: **changes-requested**, no BLOCKER.

- Reproduced independently: `gate.sh` exit 0 (`tests=20/20`), the 18-check selftest, the `unshare -rn` offline
  proof, `-p meow-net` 5/5 and `-p meow-cli` 15/15, R1–R15 by hand, and the cross-suite sum 6+3+4+2+5 = 20
  behind `tests=20/20`. No secrets, no `unsafe`, no panics, no shell injection in the added lines.
- **MAJOR-1** `gate.sh --perf` exits 1 on the committed tree at load 2.71 (`parse/large 47.49 -> 64.99`,
  `parse/medium 5.28 -> 7.52`) while `git diff` over the measured sources is empty and a rerun minutes later
  was inside tolerance. Cause: machine noise, not code. No code fix is implied — it is the same open decision
  as above, and it is why the verdict is not `approve`.
- MINOR-2 (R17 partial: html5ever/markup5ever version, date and licence missing from DECISIONS.md) — fixed by
  the Orchestrator in D5 during this milestone.
- MINOR-3 (a text node with an embedded newline or `"` breaks "one node per line") — recorded in
  docs/KNOWN_ISSUES.md, deferred to M2 where the DOM stops being `markup5ever_rcdom`.
- MINOR-4 (PROGRESS.md labelled decimal MB as MiB) — corrected to 11.7 / 22.3 MiB.
- MINOR-5 (`bench.sh` comment vs `walls[1:]` behaviour) and the missing-baseline observation — recorded in
  docs/KNOWN_ISSUES.md.
- Not verified by the reviewer, fairly: the historical wall times and the temporary failing-test run cannot be
  re-executed; M1's commands are future work.

Cost of the review: one role run, five findings, two fixed immediately, three recorded. The gate was right on
everything it judged; what it could not judge — whether the perf numbers mean anything on this laptop — is the
one thing worth the user's attention.

## Second round (T9–T13): the decision, the two gaps, and a re-review
The user answered R10 with option (a) — judge `peak_kib` only, keep `wall_ms` as history — and named two
defects the first review had missed entirely:

| task | role | wall time | what it did |
|---|---|---|---|
| T9 | developer | 230 s | R10 option (a): `perf_compare.py` judges `peak_kib` only; the 1 ms slack and the load guard are gone with the reason for them; `--perf` with no baseline now fails |
| T10 | developer | 85 s | R21: shared `ureq::Agent` with 10 s connect / 30 s total; `fetch_with_timeout` for the tests; two loopback socket tests |
| T11 | researcher | 329 s | R22: html5ever cannot decode (its meta-charset routine is `pub(crate)`), `encoding_rs` 0.8.44, the Standard's sniffing order |
| T12 | developer | 408 s | R22: decode before parsing — BOM, 1024-byte `<meta>` prescan, else UTF-8; 17 tests |
| T13 | reviewer | 534 s | re-review of the fixed tree |

Total second round: 1 586 s ≈ 26 min of role time, plus the Orchestrator's verification of each.

**Both gaps were real and both were invisible to the first review** — no BRIEF asked the reviewer to think
about a server that never answers or a page that is not UTF-8, and nothing in the tree pointed at either.
The Orchestrator's own verification caught neither. That is the strongest signal this pilot produced: a review
only finds what it is pointed at, and "check every requirement" does not cover failure modes no requirement
mentions. The M1 review brief must name hostile inputs explicitly (hanging peers, exotic encodings, truncated
streams, huge pages) for every subsystem it touches.

### What the fixes cost, and what they prove
- R10 option (a) removed a judgement rather than adding machinery: the gate became simpler (17 selftest checks,
  down from 18) and stopped flapping. `wall_ms` is still measured; a 1.0 → 50.0 ms swing is recorded and passes,
  which is exactly the chosen semantics.
- R21 was proven three ways: the unit tests (500 ms timeout, 520-535 ms observed), removing the timeout in a
  scratch copy (the test then hangs — killed at 15 s), and end to end on the CLI (silent socket →
  `failed to fetch <url>: timeout: global`, exit 1, 30.0 s by the Orchestrator and 30.7 s by the reviewer).
- R22 was proven on pages the reviewer built itself: `windows-1252` `café` prints `café`, a declaration inside a
  comment or after byte 1024 is ignored, an unknown label falls back to UTF-8, and a UTF-16LE BOM beats a
  disagreeing `<meta charset="utf-8">`.

### Second review verdict: approve
No BLOCKER, no MAJOR; five MINOR findings, all closed: three stale KNOWN_ISSUES entries (the perf decision, the
moot `parse/medium` note, the now-implemented missing-baseline rule), README's `R1–R20`, the plan's "6 tasks"
header, and the finding doc's crate count (4 → 5, `rustversion` was forgotten). Its one open nit — that the two
timeout tests drive `fetch_with_timeout` rather than the production defaults, so removing the timeouts makes the
test hang instead of failing an assertion — is recorded in KNOWN_ISSUES for M2.

### The 8-task ceiling was broken
The milestone was planned at 6 tasks, reached 8 with T7/T8 (found by measuring), and finished at 13 after the
review and the user's decision. The ceiling in AGENTS.md is therefore either raised for review-driven fixes or
it is decoration. Recommended amendment for M1: count planned build tasks against the ceiling, and allow review
fixes as a separate, unbounded-by-number phase as long as each one carries a check — because the alternative
(stop at 8 with two known defects) is worse.