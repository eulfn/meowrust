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