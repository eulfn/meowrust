# Finished plan phases moved out of docs/IMPLEMENTATION_PLAN.md


This run covers Phase 0 (the workflow) and the M0 pilot. It was planned as 6 tasks and finished with 13
(T1–T13): T9–T13 were added after the first review and after the user answered R10, which broke the 8-task
ceiling in CONTRIBUTING.md — recorded in docs/WORKFLOW_LOG.md. From T3 on, every task's check command is
`scripts/gate.sh`; T1 and T2 cannot use it — T1 writes the gate and must be checked by its own selftest, T2 is
research (see docs/DECISIONS.md, D2).

Order: T1 and T2 are independent. T3 must finish before T4 because `meow-cli` path-depends on `meow-net`
(the plan's "2 Developers in parallel" does not hold here; recorded in docs/KNOWN_ISSUES.md, KI3).

- [x] T1 workflow scripts: gate.sh, bench.sh, page generator, bench pages, workflow selftest | role: developer | files: scripts/**, bench/pages/** | reqs: R7,R8,R9,R10,R11,R12,R13,R14,R15 | skills: shell-script-patterns,anti-slop-coding | check: `bash scripts/tests/workflow_selftest.sh`
- [x] T2 research: pick the HTTP fetch crate and confirm the parse stack | role: researcher | reqs: R17 | skills: release-stability-research,grounded-citations | check: `cargo info ureq && cargo info reqwest && cargo info html5ever && cargo info markup5ever_rcdom`
- [x] T3 workspace plus meow-net: fetch a URL or read a local file, return bytes | role: developer | files: Cargo.toml, Cargo.lock, crates/meow-net/** | reqs: R17,R19 | skills: anti-slop-coding | check: `scripts/gate.sh -p meow-net`
- [x] T7 gate noise slack: wall_ms is judged with 1 ms of absolute slack so sub-5 ms stages do not flap | role: developer | files: scripts/** | reqs: R10 | skills: shell-script-patterns,anti-slop-coding | check: `bash scripts/tests/workflow_selftest.sh`
- [x] T8 perf measurement: min-of-N wall time and a load guard, so the perf gate is a signal and not laptop noise | role: developer | files: scripts/** | reqs: R10,R13 | skills: shell-script-patterns,anti-slop-coding | check: `bash scripts/tests/workflow_selftest.sh`
- [x] T4 meow-cli: `meow dump <url|file>` prints the DOM tree and the title | role: developer | files: crates/meow-cli/**, Cargo.toml, Cargo.lock | reqs: R1,R2,R3,R4,R5,R6 | skills: anti-slop-coding | check: `scripts/gate.sh -p meow-cli`
- [x] T5 tests: CLI end-to-end on the bench pages, error paths, offline suite, first bench baseline | role: tester | files: crates/meow-cli/tests/**, crates/meow-net/tests/**, bench/baseline.json | reqs: R1,R2,R3,R4,R6,R13,R19,R20 | skills: test-driven-development | check: `scripts/gate.sh`
- [x] T6 review the M0 tree and the gate/bench tooling against every requirement | role: reviewer | reqs: R1,R2,R3,R4,R5,R6,R7,R8,R9,R10,R11,R12,R13,R14,R15,R17,R19,R20 | skills: requesting-code-review | check: `scripts/gate.sh`
- [x] T9 perf judgement: judge peak_kib only and keep wall_ms as history; --perf without a baseline fails | role: developer | files: scripts/** | reqs: R10 | skills: shell-script-patterns,anti-slop-coding | check: `bash scripts/tests/workflow_selftest.sh`
- [x] T10 net timeouts: connect and overall timeouts, proven against a silent socket | role: developer | files: crates/meow-net/** | reqs: R21,R19 | skills: anti-slop-coding | check: `scripts/gate.sh -p meow-net`
- [x] T11 research: how to decode a page by its declared encoding | role: researcher | reqs: R17,R22 | skills: grounded-citations,release-stability-research | check: `cargo info encoding_rs && cargo info html5ever`
- [x] T12 charset decoding in meow-cli: BOM and meta charset, windows-1252 text prints correctly | role: developer | files: crates/meow-cli/**, Cargo.toml, Cargo.lock | reqs: R22 | skills: anti-slop-coding | check: `scripts/gate.sh -p meow-cli`
- [x] T13 re-review the fixed M0 tree | role: reviewer | reqs: R1,R2,R3,R4,R5,R6,R7,R8,R9,R10,R11,R12,R13,R14,R15,R16,R17,R18,R19,R20,R21,R22 | skills: requesting-code-review | check: `scripts/gate.sh`

## After the plan lines
- The Orchestrator writes docs/WORKFLOW_LOG.md (R18): wall time per role, fix rounds, `ok:false` runs,
  overclaims, the failing-test proof, and at most 3 workflow changes before M1.
- The Orchestrator runs the R20 exit check and the R19 offline proof again at the end, on the committed tree.

## M1 — research and architecture
The plan file is `2026-12-10_meowrust-m1.md` (outside the repo). Its tasks T1–T8 are T14–T21 here so that plan ids stay
unique and team.py's done/total count stays honest (M0 above uses T1–T13). Mapping: plan T1 = T14, T2 = T15,
T3 = T16, T4 = T17, T5 = T18, T6 = T19, T7 = T20, T8 = T21.

M1 produces one evidence-backed decision, not engine code in `src/`. Researchers are read-only in the tracked tree
(team.py grants a researcher no write rights); their result files are copied into `docs/findings/NNN-*.md` by the
Orchestrator. Only T14 touches a shipped crate; T19 builds Blitz under `ref/`, which is gitignored and invisible
to the file-rule snapshot.

Order: T14, T15, T16, T17, T18 are independent; T19 needs T15; T20 needs T15–T19; T21 needs T20.

- [x] T14 meow-net body cap: a named `MAX_BODY_BYTES` with an error naming the URL and the cap, replacing ureq's silent 10 MiB `read_to_vec` limit; proven by a loopback server | role: developer | files: crates/meow-net/** | reqs: R4,R19,R23 | skills: anti-slop-coding | check: `scripts/gate.sh -p meow-net`
- [x] T15 research: Blitz — versions, release dates and licences of blitz-dom/blitz-html/blitz-net/blitz-paint/blitz-shell and their stylo/taffy/parley/vello/winit pins; MSRV against our 1.99.0; the public API for bytes -> laid-out document -> screenshot or window; what Blitz lacks (JS, tabs, devtools) | role: researcher | reqs: R24 | skills: release-stability-research,grounded-citations | check: `cargo info blitz-dom && cargo info blitz-html`
- [x] T16 research: the own stack — the same facts for html5ever, stylo, lightningcss, taffy, parley, vello, wgpu and winit, and what we would still have to write ourselves (DOM type, style-tree glue, text pipeline, paint list) | role: researcher | reqs: R24 | skills: release-stability-research,grounded-citations | check: `cargo info stylo && cargo info lightningcss && cargo info taffy && cargo info parley && cargo info vello && cargo info wgpu && cargo info winit`
- [x] T17 research: JavaScript — boa and any alternative with a Rust embedding story (version, release date, licence, ECMAScript conformance figure, how it binds to a DOM) | role: researcher | reqs: R24 | skills: release-stability-research,grounded-citations | check: `cargo info boa_engine`
- [x] T18 research: conformance — html5lib-tests (size, format, how to run offline from a `ref/` clone), a WPT subset runnable without a network, and the pass-count line M2's gate should print | role: researcher | reqs: R24 | skills: grounded-citations | check: `test -d ref/html5lib-tests && ls ref/html5lib-tests | head -5`
- [x] T19 Blitz spike (needs T15): build blitz-html + blitz-dom in `ref/spike-blitz/` only; load `bench/pages/large.html`; record clean build time, peak RSS, parse+layout wall time, and whether a screenshot or window renders on this laptop (Iris Xe, Wayland), or the exact build error if it does not build | role: developer | files: ref/spike-blitz/** | reqs: R25 | skills: spike,anti-slop-coding | check: `cargo build --manifest-path ref/spike-blitz/Cargo.toml`
- [x] T20 architecture decision (needs T15–T19): write docs/ARCHITECTURE.md and a `## D` entry in docs/DECISIONS.md citing the finding numbers; rewrite M2–M5 in docs/MILESTONES.md for the chosen route; add the M2 requirements (R26 and up) to docs/REQUIREMENTS.md; map every requirement to a task in docs/IMPLEMENTATION_PLAN.md | role: architect | files: docs/ARCHITECTURE.md, docs/DECISIONS.md, docs/MILESTONES.md, docs/REQUIREMENTS.md, docs/IMPLEMENTATION_PLAN.md | reqs: R24,R25 | skills: grounded-citations | check: `grep -c '^## D' docs/DECISIONS.md && grep -c 'R[0-9]' docs/IMPLEMENTATION_PLAN.md`
- [x] T21 review (needs T20): a fresh Reviewer checks every claim in the decision against the finding files, re-runs two `cargo info` commands and the spike build, and names any claim without a source | role: reviewer | reqs: R1,R4,R19,R23,R24,R25 | skills: requesting-code-review | check: `scripts/gate.sh`


- [x] T27 research: the Blitz window-backend facts — `cargo info` versions and crates.io release dates and licences for blitz-shell, anyrender_vello, vello, wgpu and winit, plus the resolved tree of the window feature, so R27's pinning is grounded (the finding T27 produces) | role: researcher | reqs: R17,R24,R27 | skills: release-stability-research,grounded-citations | check: `cargo info blitz-shell && cargo info anyrender_vello && cargo info vello && cargo info wgpu && cargo info winit`
- [x] T28 the decoder on the window's path (prerequisite of T22, added after T27): move `crates/meow-cli/src/encoding.rs` into `crates/meow-net/` and expose it as `meow_net::decode(bytes, charset)`, with `meow-cli` calling it, so `meow-shell` can decode a page without depending on the CLI crate and R22 keeps one implementation | role: developer | files: crates/meow-net/**, crates/meow-cli/**, Cargo.toml, Cargo.lock | reqs: R22 | skills: anti-slop-coding | check: `scripts/gate.sh`
- [x] T22 meow-shell crate (needs T27): open a Blitz window, load a target through meow-net, render N frames with `--frames N` and exit 0; error naming the cause and a non-zero exit when there is no compositor/adapter or the page cannot load | role: developer | files: crates/meow-shell/**, Cargo.toml, Cargo.lock | reqs: R26,R27,R28,R29 | skills: anti-slop-coding | check: `scripts/gate.sh -p meow-shell`
- [x] T23 the headless window proof (needs T22): `scripts/headless_window.sh` starts its own `weston --backend=headless --renderer=gl` (D16: only `gl` advertises `zwp_linux_dmabuf_v1`), runs `meow-shell --frames 2 bench/pages/medium.html` against that socket, fails unless the shell printed `rendered 2 frames`, prints the wgpu `AdapterInfo` and fails on a CPU/software adapter, kills only the weston it started, and records the exit code, frame count and adapter in docs/PROGRESS.md (R30a) | role: developer | files: scripts/**, crates/meow-shell/src/main.rs, docs/PROGRESS.md | reqs: R26,R30 | skills: shell-script-patterns | check: `scripts/headless_window.sh`
- [x] T24 per-stage bench (needs T22, T31): add `style`, `text` and `layout` stages to `scripts/bench.sh` (min-of-N wall time and peak RSS on the fixture pages, driving meow-shell's resolve path with the D18 feature set); `text` is Parley inline-text construction (blitz-dom's `pconstruct` / `resolve_deferred_tasks`) and `layout` is box/taffy layout only, not folded together (R31), and re-record `bench/baseline.json`; `--perf` judges `peak_kib` for `parse/large` only (R10) | role: developer | files: scripts/**, bench/baseline.json | reqs: R13,R10,R31 | skills: shell-script-patterns | check: `bash scripts/tests/workflow_selftest.sh`
- [x] T36 the M2 re-review's nine nits (one pass, both verdicts were APPROVED): `scripts/headless_window.sh` finds weston's headless backend without the hard-coded `/usr/lib` glob (NixOS keeps it under weston's prefix), wraps the `meow-shell` run in `timeout 60` (a window that never gets a frame callback must not hang the M2 exit criterion), and uses a short `/tmp/mw.XXXXXX` runtime dir (a deep `TMPDIR` overflows the 108-byte `sun_path` limit); `crates/meow-shell/src/main.rs` says "the adapter the probe selected" rather than "the adapter the run actually used", includes `info.location()` in the panic-hook line, and its adapter-probe test no longer depends on the ambient `WGPU_ADAPTER_NAME`; `docs/DECISIONS.md` D16 says "M2 code review finding 3"; `docs/ARCHITECTURE.md` cites "the M1 review, issue #5" instead of an out-of-repo review path and drops "box-density" from its first bullet | role: developer | files: scripts/headless_window.sh, crates/meow-shell/src/main.rs, docs/DECISIONS.md, docs/ARCHITECTURE.md | reqs: R26,R28,R30 | skills: anti-slop-coding,shell-script-patterns | check: `scripts/headless_window.sh`
- [x] T25 tests (needs T22, T23): meow-shell window path end-to-end — `--frames` exits 0, a bad target errors without a crash, a missing compositor errors non-zero — plus the offline suite | role: tester | files: crates/meow-shell/tests/** | reqs: R19,R26,R28,R29 | skills: test-driven-development | check: `scripts/gate.sh`
- [x] T29 M1 review #5 corrections (added after T22; the review is folded into M2 — full text in `2026-12-10_meowrust-m2.md` (outside the repo)): correct the ARCHITECTURE/M8 layout diagnosis (Parley inline-text construction hitting fontconfig per text segment, not per-box style/layout), fix the `large.html` element counts and the "not a realistic page" claim, commit the scale-page generator so the table is reproducible, decide the Blitz feature set (`floats`, `complex-scripts`) in a D-entry, re-point or relabel D14/M7's conformance runner at `blitz_html::HtmlDocument`, state a policy for panics inside Blitz in the bad-page corpus, fix D13's v8 wording and D16's weston evidence, add KNOWN_ISSUES entries (per-machine perf baseline; the unguarded panics under a broken compositor), amend R31 to separate text construction from style/layout, and add R32 (sub-resources through a `blitz_traits::net::NetProvider` on `meow-net`, M3) and R33 (first-load cost: M2 measures, M8 targets) | role: architect | files: docs/ARCHITECTURE.md, docs/DECISIONS.md, docs/MILESTONES.md, docs/KNOWN_ISSUES.md, docs/REQUIREMENTS.md, docs/IMPLEMENTATION_PLAN.md, scripts/gen_scale_pages.py, scripts/gen_bench_variants.py | reqs: R16,R24,R31 | skills: grounded-citations | check: `scripts/gate.sh`

### Added after the M1 review (issue #5), alongside T29
T30–T32 are M2 work; T33 is M3 (R32). Ids T22 and T27–T29 were taken; these continue the sequence.

- [x] T30 first-load probe (needs T22): measure `medium.html`'s first resolve phase by phase (blitz-dom's `log-phase-times` feature or our own timers) and record the numbers and the dominant phase in docs/PROGRESS.md; investigate why fontique calls fontconfig per text run (cache key / shared `FontContext` via `DocumentConfig.font_ctx`) | role: developer | files: crates/meow-shell/**, docs/PROGRESS.md | reqs: R33 | skills: anti-slop-coding | check: `scripts/gate.sh`
- [x] T31 Blitz feature set (needs T22): set `blitz-dom = { version = "=0.3.0-beta.7", features = ["floats", "complex-scripts"] }` in the workspace `Cargo.toml` and update `Cargo.lock` (D18), so ordinary float CSS lays out and complex scripts shape; T24's bench uses the same set | role: developer | files: Cargo.toml, Cargo.lock | reqs: R27 | skills: anti-slop-coding | check: `scripts/gate.sh`
- [x] T32 perf gate (needs nothing; amends R10): `scripts/perf_compare.py` judges only `parse/large` — every other key stays measured and reported, because the start-up keys move ~2 MiB with the toolchain build itself (D10) — with a selftest case for a regressed `parse/large` and an ignored `load/*` | role: developer | files: scripts/perf_compare.py, scripts/tests/** | reqs: R10 | skills: shell-script-patterns | check: `bash scripts/tests/workflow_selftest.sh`
- [x] T34 R28's no-adapter branch, made reachable and exercised (ORCH's T24; `T24` above is the bench): the adapter probe runs before the event loop, so `--frames` on a machine with no usable adapter exits non-zero with a message naming the cause instead of being masked by winit's no-compositor error; plus the R28/R29 failure paths proven by tests that need no display (a target that 404s on a loopback server and one over `MAX_BODY_BYTES` exit 1 naming it with no window) | role: developer | files: crates/meow-shell/** | reqs: R28,R29 | skills: anti-slop-coding,test-driven-development | check: `scripts/gate.sh -p meow-shell`
- [x] T35 the M2 code review's open findings on `b3a990c` (CHANGES REQUESTED): the probe selects the adapter the way the renderer does (`wgpu::util::initialize_adapter_from_env_or_default(&instance, None)`), a process-wide `std::panic::set_hook` prints `meow-shell: <payload>` and exits 1 so no path exits 101 (covers the compositor killed mid-run, F008 §5's other `expect` sites), `--frames N` exits 1 when fewer than N frames were rendered, the wrong first-paint comment is corrected, and a display-free `WGPU_ADAPTER_NAME=nope` test pins the panic path | role: developer | files: crates/meow-shell/** | reqs: R28,R29 | skills: anti-slop-coding,test-driven-development | check: `scripts/gate.sh -p meow-shell`

## Archived 2026-12-15: the last docs/IMPLEMENTATION_PLAN.md

It described the retired /team two-lane workflow and is no longer maintained. Current state: docs/ALPHA.md; open problems: docs/KNOWN_ISSUES.md.

### Implementation plan

The completed M0, M1 and M2 task lines are kept verbatim in
docs/archive/IMPLEMENTATION_PLAN-history.md; what remains follows.

#### M2 — a real window with a page
Route: docs/DECISIONS.md D16 (window first) and D12 (Blitz); the window crate set is pinned from a finding
(R27) before it enters `Cargo.toml`. Sequence: T27 (finding) -> T28 (the decoder reachable from the window) ->
T22 (the crate) -> T23 (headless proof) -> T24 (staged bench needs the crate) -> T25 (tests) -> T26 (review).
T23 and T24 both touch `scripts/`, so they are ordered, never parallel.
T28 was added after F008: `crates/meow-cli/src/encoding.rs` is private to the CLI crate, so the window could not
decode a page without a second decoder or depending on `meow-cli`. Moving it into `meow-net` (which already
carries the response's `charset` label) keeps R22 in one place, as D15 says.

- [ ] T26 review (needs T25): a fresh Reviewer checks the M2 tree and the window proof against R26–R31, re-runs `scripts/headless_window.sh`, and names any claim without a source | role: reviewer | reqs: R26,R27,R28,R29,R30,R31 | skills: requesting-code-review | check: `scripts/gate.sh`

- [ ] T33 **LANE B (ORCH task L1) — do not run in this lane**: `crates/meow-net` is owned by the second developer until ORCH says the merge landed. sub-resources (needs T22): implement `blitz_traits::net::NetProvider` on `meow-net` (a GET through the `MAX_BODY_BYTES` cap, the same error naming, `base_url` set on the document) and install it on `DocumentConfig.net_provider` in `meow-shell`; a fixture page with an external stylesheet and an image loads both (M3, R32) | role: developer | files: crates/meow-net/**, crates/meow-shell/**, Cargo.toml, Cargo.lock | reqs: R32 | skills: anti-slop-coding | check: `scripts/gate.sh`

Requirement coverage: M2 delivers R26–R31 and R33 (R31 on T24, R33 on T30). R1–R22 stay on their M0 tasks
(T1–T13; R16 and R18 are the Orchestrator's own documents — MILESTONES/FINDINGS/PROGRESS and WORKFLOW_LOG —
reviewed by T13); R23 on T14; R24 and R25 on T20. R32 is delivered in M3 (T33). Every requirement R1–R33
appears on at least one task line.

Notes for the build phase:
- T19's check builds a large dependency tree (stylo, taffy, parley, vello, wgpu). Run it with `--timeout 3600` so the
  role's own `--run-budget` is not the thing that kills a legitimate cold build.
- The researcher briefs must say explicitly that `ref/` is gitignored and may be written (clone, spike inputs), while
  every tracked file stays untouched.
