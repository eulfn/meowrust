# Handoff

The single file a reviewing Claude (or anyone arriving cold) reads first. It says where the project stands, what
was done last, what is next, and how to give feedback. Only the Claude orchestrator edits it; Hermes and
reviewers do not (one writer per file). Paths are relative to the repo root. Times are UTC.

Last updated: 2026-12-12 by lith/docs-slim-2 (docs slimmed). The 2026-12-09 state, the M1
paragraph and the older log rows are kept verbatim in docs/archive/HANDOFF-history.md.

## Project
meowrust: a web browser in Rust, built on existing engine crates.

**Goal (set by the owner):** a working Rust browser that can be used like a normal browser. Alpha first:
functionality and testing before polish; a full version later. The orchestrator owns the plan and keeps it on track.

**Alpha = all of these work on ordinary websites:** type a URL and load it (http/https); render HTML + CSS readably;
click links; back/forward/reload; scroll; several tabs; text input and simple forms; basic JavaScript; does not crash on
bad pages. Each item gets a test or a scripted check before it counts. See README.md, docs/MILESTONES.md (M0–M8),
docs/REQUIREMENTS.md (R1–R31 so far) and AGENTS.md (the working agreement).

## Who does what
| Role | Who | Does |
|---|---|---|
| Orchestrator | Claude (Claude Code on the repo owner's laptop) | Plans, splits work into two lanes, runs the gate itself on the committed tree, merges and pushes, keeps this file. Does not write product code. |
| Executor, lane A | Hermes agent on one fixed free model, owner's laptop | Runs the `/team` workflow (developer, researcher, tester, architect, reviewer roles) for window/shell/UI work; commits on `main`, never pushes. |
| Executor, lane B | The reviewer's machine: Claude Sonnet 5.5, separate session and checkout | Window-free tasks (networking, conformance, history logic, probes) on `lith/<task>` branches; the orchestrator pulls, gates and merges them. Never pushes. |
| Reviewer | The repo owner's friend's Claude (Opus 5.5), separate session | Code reviews of every crate change from both lanes, and milestone reviews. Never reviews code it wrote. Verdicts reach the orchestrator directly; on GitHub only `lithxzl04` counts. |
| Owner | eulfn | Decides direction. Has authorised the orchestrator to merge and push to `main` after a green gate. |

"Done" means `scripts/gate.sh` exits 0, run by the orchestrator, not a claim in a result file.

The 2026-12-09 "where we left off" and next actions are in the archive; the current state is
docs/ALPHA.md and docs/PROGRESS.md.

## Rules in force
- One milestone = one `/team` cycle, at most 8 tasks, fresh Hermes session per milestone.
- At most 2 Hermes developers in parallel, only on different crates without a build edge.
- At most 2 fix rounds per task, then the orchestrator stops and tells the owner.
- Hermes' model is not switched, and the skill and `team.py` are not edited. If Hermes hits its free-model usage limit, the remaining
  tasks run on Claude Sonnet: the reviewer's Claude (with its owner's consent) or the orchestrator's own Sonnet agents, one
  task per agent, same plan line and check. Work written by one side is reviewed by the other. Hermes is retried later.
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
| 2026-12-09 18:55 | Flow settled for unattended running: Hermes resumes M1 at T20 in a fresh session driven by the orchestrator once the #4 verdict arrives (or at the 24 h deadline, 2026-12-10 17:07Z). Reviewer's Claude has re-run `cargo info` for F005: v8, deno_core, rquickjs, boa_engine match; mozjs moved to 0.29.1 (finding pending) |
| 2026-12-09 22:35 | Issue #4 verdict from the reviewer's Claude (via its outbox): `CHANGES REQUESTED`, docs only. Five findings; the main one (boa_engine 0.22.0 cannot resolve with parley 0.14, ICU4X conflict) reproduced by the orchestrator. Gate and offline suite green (56/56). A fresh Hermes session got the five fixes as one task; T20 waits for the re-review |
| 2026-12-09 22:42 | Hermes applied the five #4 fixes in `2771137`; orchestrator gate `GATE ok tests=56/56`, pushed. Re-review of that commit requested from the reviewer's Claude; T20 waits for it |
| 2026-12-09 22:48 | Re-review of `2771137`: `VERDICT: APPROVED` (reviewer's Claude, via outbox). Hermes got GO for T20 with the alpha checklist, F007's layout cost, the window-on-Iris-Xe proof and the Boa/rquickjs constraint as requirements |
| 2026-12-09 23:06 | T20 committed (`04f6fa4`): D12 build on Blitz 0.3.0-beta.7, D13 rquickjs 0.15.0 (Boa blocked by the ICU4X conflict), M2-M8 rewritten window-first (M2 = a real window with a page). Gate `GATE ok tests=56/56`, pushed. T21 (review) running |
| 2026-12-09 23:40 | **M1 done.** T21 approved after 7 doc fixes. Orchestrator ran the M1 exit criteria: `GATE ok tests=56/56 perf=ok`, offline suite 56 passed, `cargo info` for all stack crates resolves. Tagged `m1`; review request issue #5 (also sent to the reviewer's Claude). M2 plan written; M2 starts in a fresh Hermes session |
| 2026-12-09 23:58 | M1 review (#5) by the reviewer's Claude: CHANGES REQUESTED, 7 findings (sub-resources never load; layout-cost diagnosis wrong, first load is fontconfig; conformance runner tests the wrong parser path; headless weston needs `--renderer=gl` — confirmed here on weston 14; Blitz feature flags undecided; D13 wording; per-machine perf gate). All accepted; folded into the M2 plan as T29/T30 + R32/R33 + a T25 change. Meanwhile Hermes did T22 (F008, pins: one wgpu 30.0.2) and a decoder move into meow-net; gate ok, pushed |
| 2026-12-10 02:10 | Two lanes from now on: Hermes (lane A, window/UI) and a Sonnet 5.5 builder on the reviewer's machine (lane B, window-free crates). Reviewer stays Opus and reviews both lanes. Lane B task L1 (R32 sub-resource loading on meow-net) started |
| 2026-12-10 02:50 | M2 tasks complete: Hermes reviewer APPROVE (all exit criteria reproduced). Lane B L1 (MeowNetProvider, R32) merged as 7da81d3 after a green gate (82/82). Hermes' free model hit its limit (429 on all accounts, ~30 h); lane A moves to Claude Sonnet agents on the owner's laptop. M3 plan written (two lanes). `m2` tag waits for the open code review of the last batch |
| 2026-12-10 03:05 | `main` force-pushed once (owner-approved): one lane-B commit carried a personal email; re-authored to the contributor's GitHub noreply address, trees unchanged. Anyone with a clone: `git fetch && git reset --hard origin/main`. A1 (sub-resources in the window, R32) merged; confirmed in a real window. M2 batch-2 review: changes requested, fixes in progress in both lanes |
| 2026-12-10 03:25 | M3 lane A: meow-nav (B1), address bar + back/forward/reload + error page (A2, D20-D22), Ctrl+L select-all fix merged. Gate 98/98, headless PROVED. Orchestrator's real-desktop check (X11 via xdotool): Ctrl+L, type a path, Enter loads it; Alt+Left back, Alt+Right forward, F5 reload all correct; a bad path shows the error page, no crash. Lane B L2: fontique fallback-cache bug found (~20x faster first load with a 6-line fix); vendoring it next (L3) |
| 2026-12-10 03:40 | M4 (links + scrolling) merged early from lane A: gate 105/105, headless PROVED; real-desktop check: relative link click navigates, back works, End scrolls, an absolute http link loaded example.com. M3 batch-1 review: CHANGES REQUESTED (DNS errors misclassified, N1) -> lane B in meow-net; nits -> lane A. Note for the reviewer's owner: the old commit 9ef1930 is still served by SHA until a GitHub Support purge |
| 2026-12-10 03:55 | M5 lane A (tabs, text input focus, GET forms, D24) merged: gate 115/115, headless PROVED. Real-desktop check: Ctrl+T / Ctrl+Tab / Ctrl+2 / Ctrl+W tabs correct; typed "meow cat" into a page's text field, Enter -> server saw GET /results.html?q=meow+cat and the results page opened. POST forms wait for meow-net POST (lane B) |
| 2026-12-10 04:10 | M4 review fix (Navigator::go: mailto/ftp/javascript links show an unsupported-scheme page, http->file refused) merged; real-desktop check: a mailto click shows the error page, no request. M6 part 1 merged (meow-js: rquickjs host, 64 MiB / 2 s limits, minimal DOM bindings, inline + src scripts, D25): gate --perf 134/134 ok, headless PROVED; real desktop: js.html's script replaced the heading, added a red box, changed the title. Next: events + timers (M6 part 2) |
| 2026-12-10 04:25 | M2 tagged `m2` (reviewer confirmed all batch-2 findings and N1 resolved). Lane B L3 merged: fontique vendored with the 6-line fallback-cache fix (D26): `medium.html` first load 520 ms -> 41 ms on the Iris Xe laptop. M5 batch reviewed: APPROVED, follow-ups F1 (all link/form/background-tab loads through Navigator::go) and F2 (visible SKIP when no GPU adapter) assigned. M6 part 2 (events, timers) in progress |
