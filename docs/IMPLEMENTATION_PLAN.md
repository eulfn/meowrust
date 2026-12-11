# Implementation plan

The completed M0, M1 and M2 task lines are kept verbatim in
docs/archive/IMPLEMENTATION_PLAN-history.md; what remains follows.

## M2 — a real window with a page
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
