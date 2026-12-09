# Progress

One row per finished milestone. Numbers, not adjectives. Bench numbers are what `scripts/bench.sh` printed
(minimum of four runs after a warm-up); `fetch` is the `meow-net` example alone, `parse` is the whole
`meow dump` on that page.

| milestone | date | tasks done/planned | fix rounds | gate summary | small fetch/parse (ms) | medium fetch/parse (ms) | large fetch/parse (ms) | notes |
|---|---|---|---|---|---|---|---|---|
| M0 pilot | 2026-12-09 | 8/13 | 0 | `GATE ok tests=20/20 perf=skipped` (pre-review tree) | 0.88 / 0.99 | 0.81 / 5.28 | 1.13 / 47.49 | **Not finished.** Review returned changes-requested on 2026-12-09; fix tasks T9-T12 and a re-review (T13) are open. peak RSS 11.7 MiB fetch, 22.3 MiB parse of the 1 MiB page; wall clock on this laptop swings 1.2-1.9x (docs/WORKFLOW_LOG.md) |

## How to add a row
1. Run `scripts/gate.sh --perf` on the committed tree and copy its `GATE ok ...` line verbatim.
2. Copy the `stage=<name> page=<page> wall_ms=<n> peak_kib=<n>` lines from `scripts/bench.sh`.
3. Count fix rounds from `.team/tasks/` results and the WORKFLOW_LOG entry for the milestone.
4. Anything the workflow got wrong goes in docs/WORKFLOW_LOG.md, not here.