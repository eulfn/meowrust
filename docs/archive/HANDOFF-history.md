# Handoff history moved out of docs/HANDOFF.md

Last updated: 2026-12-09T23:58Z by the orchestrator.


## Where we left off
- **M0 (fetch + parse CLI): done**, merged on `main` at `0c678f1`. `GATE ok tests=54/54 perf=skipped`
  re-checked by the orchestrator on 2026-12-09 after PR #1 merged.
- **M1 (research + architecture): in progress** on branch `m1/stack-decision`, started 2026-12-09T16:20Z.
  Commit `5cba33c` holds the M1 requirements (R23–R25) and the plan (tasks T14–T21 in
  docs/IMPLEMENTATION_PLAN.md). Done and gate-checked by the orchestrator: T14 (fetch body cap, 32 MiB, R23), T15 (Blitz facts, F003), T16 (assembled-stack facts, F004), T17 (JavaScript engine options, F005). T18 (conformance, F006) done too. Running: T19 (Blitz spike). Review of T14-T18 requested in GitHub issue #4; work holds before T20 until the review is approved. Next: T19 Blitz spike, T20 architecture decision, T21 review.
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
4. The reviewer reviews the pushed commits and tag (open an issue or comment on the commit). Then M2 (parse + DOM) is planned.

## Archived 2026-12-15: the last docs/HANDOFF.md

It described the retired /team two-lane workflow and is no longer maintained. Current state: docs/ALPHA.md; open problems: docs/KNOWN_ISSUES.md.

### Handoff

The single file a reviewer (or anyone arriving cold) reads first. It says where the project stands, what
was done last, what is next, and how to give feedback. Only the orchestrator edits it; workers and
reviewers do not (one writer per file). Paths are relative to the repo root. Times are UTC.

Last updated: 2026-12-12 by lith/docs-slim-2 (docs slimmed). The 2026-12-09 state and the M1
paragraph are kept verbatim in docs/archive/HANDOFF-history.md.

#### Project
meowrust: a web browser in Rust, built on existing engine crates.

**Goal (set by the owner):** a working Rust browser that can be used like a normal browser. Alpha first:
functionality and testing before polish; a full version later. The orchestrator owns the plan and keeps it on track.

**Alpha = all of these work on ordinary websites:** type a URL and load it (http/https); render HTML + CSS readably;
click links; back/forward/reload; scroll; several tabs; text input and simple forms; basic JavaScript; does not crash on
bad pages. Each item gets a test or a scripted check before it counts. See README.md, docs/MILESTONES.md (M0–M8),
docs/REQUIREMENTS.md (R1–R31 so far) and CONTRIBUTING.md (the working agreement).

#### Roles, rules and log
The roles, working rules and event log of the retired two-lane workflow were removed on 2026-12-20;
they are in the git history of this file. The current working agreement is CONTRIBUTING.md.
