# Implementation plan

This run covers Phase 0 (the workflow) and the M0 pilot. It was planned as 6 tasks and finished with 13
(T1–T13): T9–T13 were added after the first review and after the user answered R10, which broke the 8-task
ceiling in AGENTS.md — recorded in docs/WORKFLOW_LOG.md. From T3 on, every task's check command is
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