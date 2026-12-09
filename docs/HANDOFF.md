# Handoff

The single file a reviewing Claude (or anyone arriving cold) reads first. It says where the project stands, what
was done last, what is next, and how to give feedback. Only the Claude orchestrator edits it; Hermes and
reviewers do not (one writer per file). Paths are relative to the repo root. Times are UTC.

Last updated: 2026-12-09T16:50Z by the orchestrator.

## Project
meowrust: a web browser in Rust, built on existing engine crates. Goal: a fully functional browser.
Functionality and performance first; visual polish is not a goal. See README.md, docs/MILESTONES.md (M0–M8),
docs/REQUIREMENTS.md (R1–R25 so far) and AGENTS.md (the working agreement).

## Who does what
| Role | Who | Does |
|---|---|---|
| Orchestrator | Claude (Claude Code, run by the repo owner) | Plans, supervises Hermes, runs the gate itself, pushes branches and opens PRs, keeps this file. Does not write product code. |
| Executor | Hermes agent on one fixed free model; Sonnet 5.5 agents when Hermes hits its usage limit | Runs the `/team` workflow: developer, researcher, tester, architect and reviewer roles. Writes all code and docs except this file. |
| Reviewer | A second Claude (the repo owner's friend's) | Reviews PRs from GitHub only. Reads this file first. Reports findings as PR comments. |
| Owner | eulfn | Decides direction. Has authorised the orchestrator to merge and push to `main` after a green gate. |

"Done" means `scripts/gate.sh` exits 0, run by the orchestrator, not a claim in a result file.

## Where we left off
- **M0 (fetch + parse CLI): done**, merged on `main` at `0c678f1`. `GATE ok tests=54/54 perf=skipped`
  re-checked by the orchestrator on 2026-12-09 after PR #1 merged.
- **M1 (research + architecture): in progress** on branch `m1/stack-decision`, started 2026-12-09T16:20Z.
  Commit `5cba33c` holds the M1 requirements (R23–R25) and the plan (tasks T14–T21 in
  docs/IMPLEMENTATION_PLAN.md). No task has run yet. Hermes is orienting.
- Branch `m1/stack-decision` was merged into `main` (`e755c5f`, pushed) at the owner's request. Work continues on `main`.

## M1 in one paragraph
Decide the stack for everything after M0: build on **Blitz** (blitz-dom and blitz-html, which already combine
stylo, taffy, parley and vello) or assemble our own from html5ever, stylo or lightningcss, taffy, parley,
vello or wgpu, winit, boa. Eight tasks: a body-size cap for fetches (T14), four research findings (T15–T18), a
Blitz spike in `ref/` (T19), the architecture decision (T20), a review (T21). Direction: lean Blitz unless
the spike fails to build or render on the target machine (Intel Iris Xe, Wayland).

## Next actions
1. Hermes runs T14–T18 in batches of two, then T19, T20, T21.
2. After each batch the orchestrator runs `scripts/gate.sh` itself and records the result in the log below.
3. When T21 passes: gate green, push `main`, tag `m1`, and add the review request here.
4. The reviewing Claude reviews the pushed commits and tag (open an issue or comment on the commit). Then M2 (parse + DOM) is planned.

## Rules in force
- One milestone = one `/team` cycle, at most 8 tasks, fresh Hermes session per milestone.
- At most 2 Hermes developers in parallel, only on different crates without a build edge.
- At most 2 fix rounds per task, then the orchestrator stops and tells the owner.
- Hermes' model is not switched, and the skill and `team.py` are not edited. If Hermes hits its free-model usage limit, the
  orchestrator runs the remaining tasks with Sonnet 5.5 executors (one agent per task, same plan line and check), then
  probes Hermes again at the next milestone.
- A new dependency enters `Cargo.toml` only through a finding and a docs/DECISIONS.md entry.
- Wall-clock bench numbers are noisy on the dev laptop; the perf gate judges peak memory only (R10).

## For the reviewing Claude
1. Read this file, then the PR description, then the diff.
2. Re-run, do not trust: `scripts/gate.sh` and, for M1, two `cargo info` commands cited in the findings.
3. Check every claim in docs/DECISIONS.md against `docs/findings/*.md`: a claim without a source is a finding.
4. Report as PR review comments, most serious first. Say what you ran and what you did not.
5. Do not push to the branch. The orchestrator applies fixes through Hermes.

## Log
| UTC | Event |
|---|---|
| 2026-12-09 16:20 | M1 started in a fresh Hermes session. Plan: .hermes/plans/2026-12-10_meowrust-m1.md |
| 2026-12-09 16:30 | Hermes committed the M1 plan to `main`; orchestrator moved it to `m1/stack-decision` and reset local `main` to `origin/main` |
| 2026-12-09 16:35 | This file created |
| 2026-12-09 16:50 | Owner authorised merge/push to `main`; `m1/stack-decision` merged (`e755c5f`), gate `GATE ok tests=54/54` |
