# Progress

One row per finished milestone. Numbers, not adjectives. Bench numbers are what `scripts/bench.sh` printed
(minimum of four runs after a warm-up); `fetch` is the `meow-net` example alone, `parse` is the whole
`meow dump` on that page.

| milestone | date | tasks done/planned | fix rounds | gate summary | small fetch/parse (ms) | medium fetch/parse (ms) | large fetch/parse (ms) | notes |
|---|---|---|---|---|---|---|---|---|
| M0 pilot | 2026-12-09 | 13/13 | 0 | `GATE ok tests=39/39 perf=ok` | 1.88 / 2.32 | 1.80 / 16.00 | 2.96 / 105.99 | Finished: second review approved (R1–R22 met). peak RSS 11.6 MiB fetch, 23.2 MiB parse of the 1 MiB page (+4% after `encoding_rs`); `wall_ms` recorded, not judged (R10 option a) — it swings 1.2-1.9x between runs on this laptop |

The measurement sections (Blitz spike, M1 layout, M2 headless proof, M2 first load, M2 staged
bench, M8 start) are kept verbatim in docs/archive/PROGRESS-history.md.

## How to add a row
1. Run `scripts/gate.sh --perf` on the committed tree and copy its `GATE ok ...` line verbatim.
2. Copy the `stage=<name> page=<page> wall_ms=<n> peak_kib=<n>` lines from `scripts/bench.sh`.
3. Count fix rounds from `.team/tasks/` results and the WORKFLOW_LOG entry for the milestone.
4. Anything the workflow got wrong goes in docs/WORKFLOW_LOG.md, not here.
