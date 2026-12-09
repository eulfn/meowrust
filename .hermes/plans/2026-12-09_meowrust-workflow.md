# meowrust: Hermes plan — workflow first (Phase 0 + M0 pilot)

Engine: build on existing Rust crates. All writing by Hermes (tk/deepseek-v4.1-flash:free).


### Goal of this run
Set up a workflow that can carry a project lasting months. Then run one small pilot milestone (M0) through it, measure how it went, and fix the workflow before any real browser work starts.

### Phase 0: workflow files (Orchestrator writes these; no Developer needed except for the gate script)
1. Run `T init ~/meowrust` (new project; git branch `main`). Save the user's request in `.team/goal.md`.
2. **`scripts/gate.sh`**: the only definition of "done". It runs, in order, and stops at the first failure:
   `cargo fmt --all --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace`.
   With `--perf`, it also runs `scripts/bench.sh` and exits 1 if any metric is more than 10% worse than `bench/baseline.json`.
   At the end it prints one summary line: `GATE ok tests=<passed>/<total> perf=<ok|skipped|regressed>`.
   Every plan line uses `check: scripts/gate.sh` (or `scripts/gate.sh -p <crate>` for a single crate).
3. **`scripts/bench.sh`** + `bench/pages/` (a few saved HTML pages: small, medium, and one large about 1 MB) + `bench/baseline.json`.
   Measure wall time for each stage that exists so far (fetch, parse, style, layout, paint) and peak RSS (`/usr/bin/time -v`). Use only what is installed; no hyperfine.
   The numbers are recorded, not judged, until M0 sets the first baseline.
4. **AGENTS.md** (through `T agents`). The Commands section gives the gate and bench commands. The Working agreement adds:
   - One milestone = one `/team` cycle with **at most 8 tasks**. Each new milestone starts in a **fresh Hermes session** (`/team continue`). Never carry a milestone across a compaction.
   - One task = one crate or module, roughly under 300 changed lines, one check command.
   - **No claim without gate output.** A task is accepted only when the Orchestrator has run `scripts/gate.sh` itself with exit 0. The commit message ends with the `GATE ok …` line.
   - At most **2 Developers in parallel** (`T batch --parallel 2`), and only on different crates.
   - New dependencies only through a Researcher finding: the version checked with `cargo info`, the last release date, and the license. Pin it in the workspace `Cargo.toml` and record it in `docs/DECISIONS.md`.
   - Reference source code is cloned into `ref/` (gitignored) and never into `src/`.
5. **docs/MILESTONES.md**: the roadmap below. Each milestone has exit criteria written as commands.
6. **docs/FINDINGS.md**: an index of the Researchers' results. The Orchestrator copies each accepted finding to `docs/findings/NNN-<topic>.md` (keeping one writer per file).
7. **docs/PROGRESS.md**: one row per finished milestone: date, tasks done/planned, fix rounds, gate summary line, bench numbers, and any overclaims caught. Use numbers, not adjectives.
8. Commit: `T commit ~/meowrust T0 -m "docs: workflow, gate, milestones" --all`.

### Phase 1: M0 pilot (tests the workflow, deliberately tiny)
The scope is a Cargo workspace with 2 crates:
- `meow-net`: fetch a URL or read a local file and return the bytes. Use a crate the Researcher picks; there are candidates in the M1 list.
- `meow-cli`: `meow dump <url|file>` parses the page with html5ever and prints the DOM tree and the `<title>`.

Plan lines: at most 4 tasks (Researcher check of the crate versions → 2 Developer tasks in parallel → Tester). Then run Review → finish.
Exit criteria: `scripts/gate.sh` exits 0, `meow dump bench/pages/small.html` prints the right title, and the first `bench/baseline.json` is committed.

**Workflow check after M0** (write this in `docs/WORKFLOW_LOG.md`):
- wall time per role, fix rounds per task, `ok:false` runs and why;
- every result file that said `done` when the Orchestrator's gate run failed (overclaims);
- proof that the gate catches a failure: add a failing `#[test]`, check that `scripts/gate.sh` exits non-zero, then revert it;
- 3 or fewer concrete changes to the briefs, task size or rules, applied before M1. If a change needs `team.py` or the skill itself to change, write it down and ask the user. Don't edit the skill on your own.

Stop after M0 and report to the user (at most 15 lines) before starting M1.

### Roadmap (later; each milestone is its own fresh /team cycle, refined at the time)
- **M1 Research + architecture**: Researchers compare building on **Blitz** (blitz-dom/blitz-html, which already combine stylo, taffy, parley and vello) against putting together our own stack from html5ever, stylo or lightningcss, taffy, parley, vello or wgpu, winit, and boa for JS. The Architect writes ARCHITECTURE.md and DECISIONS.md. Exit: decision recorded, with versions checked.
- **M2 Parse + DOM**, **M3 Style**, **M4 Layout + text**, **M5 Paint in a window**: each one is checked against fixtures in `bench/pages/` with snapshot tests and has bench numbers.
- **M6 Shell**: URL bar, back/forward, tabs, history.
- **M7 JS** (boa or another choice from M1), **M8 Performance pass** using the bench history in PROGRESS.md.
- Pick conformance targets (html5lib-tests, then a subset of WPT) in M1. Every milestone after that reports its pass count in its gate line.

