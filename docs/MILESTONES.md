# Milestones

One milestone = one `/team` cycle, at most 8 tasks, in a fresh Hermes session. Never carry a milestone across
a compaction. Every milestone reports its numbers in docs/PROGRESS.md and its pass counts in the gate line.

## M0 — pilot: workflow plus fetch/parse CLI (this run)
Cargo workspace, `meow-net` + `meow-cli`, the gate, the bench, the first baseline. Deliberately tiny: it
exists to test the workflow.
Exit criteria (all must pass on the committed tree):
```
scripts/gate.sh                                             # exit 0, GATE ok ... perf=skipped
cargo run -q -p meow-cli -- dump bench/pages/small.html | grep -F 'title: meowrust bench: small'
test -f bench/baseline.json
unshare -rn sh -c 'ip link set lo up && cargo test --workspace'   # exit 0
```
Status: **done 2026-12-09** — `GATE ok tests=39/39 perf=ok`, second review approved, R1–R22 met.

## M1 — research and architecture
Researchers compare building on **Blitz** (blitz-dom/blitz-html, which already combine stylo, taffy, parley
and vello) against assembling our own stack from html5ever, stylo or lightningcss, taffy, parley, vello or
wgpu, winit, and boa for JS. A spike builds Blitz outside the tree (`ref/`, gitignored) and measures it. The
Architect then writes ARCHITECTURE.md and DECISIONS.md and rewrites M2–M5 for the chosen route.
Plan file: `.hermes/plans/2026-12-10_meowrust-m1.md` (its T1–T8 are T14–T21 in docs/IMPLEMENTATION_PLAN.md).
Exit criteria (all on the committed tree):
```
scripts/gate.sh --perf                                                    # exit 0, peak_kib not regressed
cargo info blitz-dom blitz-html stylo taffy parley vello wgpu winit boa_engine   # every version recorded in docs/findings/
grep -c '^## D' docs/DECISIONS.md                                         # >= 1, the stack decision exists
grep -c 'R[0-9]' docs/IMPLEMENTATION_PLAN.md                              # every requirement maps to a task
unshare -rn sh -c 'ip link set lo up && cargo test --workspace'           # exit 0, still offline-clean
```
Also: conformance targets named in DECISIONS.md, the spike's numbers in docs/PROGRESS.md, and R23–R25 met.

## M2 — parse and DOM
Own DOM type, html5lib-tests harness; snapshot tests on bench/pages/.
Exit: `scripts/gate.sh --perf` exit 0, with the html5lib pass count in the gate line.

## M3 — style
CSS parsing (lightningcss or stylo) and a computed-style tree.
Exit: `scripts/gate.sh --perf` exit 0; style stage has a bench number.

## M4 — layout and text
taffy for boxes, parley for text; snapshot tests of layout geometry.
Exit: `scripts/gate.sh --perf` exit 0; layout and text stages have bench numbers.

## M5 — paint in a window
vello or wgpu behind winit; the page from bench/pages/medium.html renders.
Exit: `scripts/gate.sh --perf` exit 0; a settled screenshot of the window is checked by eye.

## M6 — shell
URL bar, back/forward, tabs, history. `clap` earns its place here.
Exit: `scripts/gate.sh --perf` exit 0; manual checklist in docs/PROGRESS.md.

## M7 — JavaScript
boa, or whatever M1 chose, running inline scripts against the DOM.
Exit: `scripts/gate.sh --perf` exit 0; a small script test page passes.

## M8 — performance pass
Use the bench history in docs/PROGRESS.md to find the real cost centres and fix them.
Exit: `scripts/gate.sh --perf` exit 0 with every stage improved or justified in docs/DECISIONS.md.