# Progress

One row per finished milestone. Numbers, not adjectives. Bench numbers are the median of what `scripts/bench.sh`
printed; a missing stage is written as `-`.

| milestone | date | tasks done/planned | fix rounds | gate summary | bench small (fetch/parse, ms) | bench medium | bench large | notes |
|---|---|---|---|---|---|---|---|---|
| M0 pilot | (in progress) | -/6 | - | - | - | - | - | - |

## How to add a row
1. Run `scripts/gate.sh --perf` on the committed tree and copy its `GATE ok ...` line verbatim.
2. Copy the `stage=<name> page=<page> wall_ms=<n> peak_kib=<n>` lines from `scripts/bench.sh`.
3. Count fix rounds from `.team/tasks/` results and the WORKFLOW_LOG entry for the milestone.
4. Anything the workflow got wrong goes in docs/WORKFLOW_LOG.md, not here.