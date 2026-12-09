# Progress

One row per finished milestone. Numbers, not adjectives. Bench numbers are what `scripts/bench.sh` printed
(minimum of four runs after a warm-up); `fetch` is the `meow-net` example alone, `parse` is the whole
`meow dump` on that page.

| milestone | date | tasks done/planned | fix rounds | gate summary | small fetch/parse (ms) | medium fetch/parse (ms) | large fetch/parse (ms) | notes |
|---|---|---|---|---|---|---|---|---|
| M0 pilot | 2026-12-09 | 13/13 | 0 | `GATE ok tests=39/39 perf=ok` | 1.88 / 2.32 | 1.80 / 16.00 | 2.96 / 105.99 | Finished: second review approved (R1–R22 met). peak RSS 11.6 MiB fetch, 23.2 MiB parse of the 1 MiB page (+4% after `encoding_rs`); `wall_ms` recorded, not judged (R10 option a) — it swings 1.2-1.9x between runs on this laptop |

## Blitz spike (T19, 2026-12-10)
Blitz 0.3.0-beta.7 builds and renders headlessly on this laptop (Intel Iris Xe, Wayland). The spike, its raw cargo
logs and the PNGs live in `ref/spike-blitz/` (gitignored); the full finding is docs/findings/007-blitz-spike.md.

| measurement | Blitz | M0 `meow dump` (same machine, same hour) |
|---|---|---|
| cold build, debug, parse+layout deps | 62.3 s, 3.62 GiB sampled peak, 215 crates, 1.9 G target | — |
| cold build, release + render | 112.6 s, 3.81 GiB sampled peak, 234 crates, 778 M target | — |
| `large.html` parse | 56.3–69.1 ms | 42.9–44.1 ms (the whole dump) |
| `large.html` style + layout | 5.17–5.30 s | none (M0 has no CSS or layout) |
| `large.html` peak RSS | 171.6 MiB | 21.1 MiB |
| headless screenshot, `medium.html` | 2400x8000 PNG, 369,077 B, 27–30 ms, 3/3 runs sha256-identical | — |
| window (wgpu) | not built: +94 crates, and no display in the CLI session | — |

Blitz parses 1.31x slower than M0's whole dump and adds 5.2 s of style+layout at 8.15x the memory. The two columns
are not like-for-like: M0 does no CSS, no layout and no text shaping, so most of that 5.2 s is work Blitz does and
M0 does not. The Orchestrator re-ran the build check (exit 0), re-hashed the three PNGs (one hash) and read the
rendered image itself (`meowrust bench: medium`, the Entry paragraphs and tables).

## How to add a row
1. Run `scripts/gate.sh --perf` on the committed tree and copy its `GATE ok ...` line verbatim.
2. Copy the `stage=<name> page=<page> wall_ms=<n> peak_kib=<n>` lines from `scripts/bench.sh`.
3. Count fix rounds from `.team/tasks/` results and the WORKFLOW_LOG entry for the milestone.
4. Anything the workflow got wrong goes in docs/WORKFLOW_LOG.md, not here.