# Workflow log

A historical record of the M0 pilot (2026-12-09), kept for its wall-clock noise numbers, which
`scripts/perf_compare.py` and docs/REQUIREMENTS.md cite. The workflow it describes is retired (CONTRIBUTING.md has the
current one).

The point of this run was the workflow, not the browser. This file records what the pilot cost, where it
misled us, and the changes to apply before M1. Numbers only; adjectives are not evidence.

The pilot's timing, retries, overclaims and review sections are kept verbatim in
docs/archive/WORKFLOW_LOG-history.md.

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
