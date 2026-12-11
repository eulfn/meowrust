# Handoff history moved out of docs/HANDOFF.md

Last updated: 2026-12-09T23:58Z by the orchestrator.


## Where we left off
- **M0 (fetch + parse CLI): done**, merged on `main` at `0c678f1`. `GATE ok tests=54/54 perf=skipped`
  re-checked by the orchestrator on 2026-12-09 after PR #1 merged.
- **M1 (research + architecture): in progress** on branch `m1/stack-decision`, started 2026-12-09T16:20Z.
  Commit `5cba33c` holds the M1 requirements (R23–R25) and the plan (tasks T14–T21 in
  docs/IMPLEMENTATION_PLAN.md). Done and gate-checked by the orchestrator: T14 (fetch body cap, 32 MiB, R23), T15 (Blitz facts, F003), T16 (assembled-stack facts, F004), T17 (JavaScript engine options, F005). T18 (conformance, F006) done too. Running: T19 (Blitz spike). Review of T14-T18 requested in GitHub issue #4; Hermes holds before T20 until the review is approved. Next: T19 Blitz spike, T20 architecture decision, T21 review.
- Branch `m1/stack-decision` was merged into `main` (`e755c5f`, pushed) at the owner's request. Work continues on `main`.

## M1 in one paragraph
Decide the stack for everything after M0: build on **Blitz** (blitz-dom and blitz-html, which already combine
stylo, taffy, parley and vello) or assemble our own from html5ever, stylo or lightningcss, taffy, parley,
vello or wgpu, winit, boa. Eight tasks: a body-size cap for fetches (T14), four research findings (T15–T18), a
Blitz spike in `ref/` (T19), the architecture decision (T20), a review (T21). Direction: lean Blitz unless
the spike fails to build or render on the target machine (Intel Iris Xe, Wayland).

## Next actions
1. T20 (architecture decision) is running; then T21 (review).
2. After each batch the orchestrator runs `scripts/gate.sh` itself and records the result in the log below.
3. When T21 passes: gate green, push `main`, tag `m1`, and add the review request here.
4. The reviewing Claude reviews the pushed commits and tag (open an issue or comment on the commit). Then M2 (parse + DOM) is planned.


| 2026-12-09 16:20 | M1 started in a fresh Hermes session. Plan: .hermes/plans/2026-12-10_meowrust-m1.md |
| 2026-12-09 16:30 | Hermes committed the M1 plan to `main`; orchestrator moved it to `m1/stack-decision` and reset local `main` to `origin/main` |
| 2026-12-09 16:35 | This file created |
| 2026-12-09 16:50 | Owner authorised merge/push to `main`; `m1/stack-decision` merged (`e755c5f`), gate `GATE ok tests=54/54` |
| 2026-12-09 17:02 | T14, T15, T16, T17 committed by Hermes; orchestrator ran `scripts/gate.sh`: `GATE ok tests=56/56`, offline suite passes; `MAX_BODY_BYTES` = 32 MiB (R23: 16-64); `cargo info blitz-dom` matches F003 |
| 2026-12-09 17:12 | T18 done, gate 56/56. Review request for T14-T18 opened as issue #4. Hermes told to hold before T20 until approval |
| 2026-12-09 17:30 | Reviewer status (not a verdict): issue #4 review paused partway. `cargo info` matches F003, F004 and part of F005; release dates match for blitz-dom, parley, taffy, stylo, winit. Not yet run: gate, offline suite, v8/deno_core, F006. Hermes keeps holding before T20 |
| 2026-12-09 17:55 | T19 (Blitz spike, F007) done earlier: builds and renders a PNG headlessly; style+layout of the 1 MiB page takes ~5.2 s in release, the number T20 must address. Issue #2 (lithxzl04): baseline re-recorded on the reference laptop, `GATE ok tests=56/56 perf=ok`, closed by `dffff2b`. Review of #4 still open; if no verdict by 2026-12-10 17:07Z, T20 proceeds and the open checks move to the M1-end review |
| 2026-12-09 18:40 | Reviewer's Claude is running on its owner's machine (tmux session, own clone) with its job note; it acknowledged and started the issue #4 review. Hermes (moved to a Telegram topic) still holds before T20 |
