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
cargo info blitz-dom && cargo info blitz-html && cargo info stylo && cargo info taffy && cargo info parley && cargo info vello && cargo info wgpu && cargo info winit && cargo info boa_engine   # engine versions match docs/findings/ (wgpu prints the resolved pin, not the newest)
grep -c '^## D' docs/DECISIONS.md                                         # >= 1, the stack decision exists
grep -c 'R[0-9]' docs/IMPLEMENTATION_PLAN.md                              # every requirement maps to a task
unshare -rn sh -c 'ip link set lo up && cargo test --workspace'           # exit 0, still offline-clean
```
Also: conformance targets named in DECISIONS.md, the spike's numbers in docs/PROGRESS.md, and R23–R25 met.

## M2 — a real window with a page (the Blitz window path, proven early)
F007 left the window path unproven — no `WAYLAND_DISPLAY`/`DISPLAY` in the CLI session — and every later
milestone renders through it, so M2 proves it before anything depends on it (D16). A new `meow-shell` crate
opens a Blitz window (`blitz-shell` + `anyrender_vello` on winit/wgpu), loads a page given on the command line
through `meow-net` (D15), renders N frames on request and exits.
Exit criteria (all on the committed tree):
```
scripts/gate.sh --perf
scripts/headless_window.sh                                        # weston headless + meow-shell --frames 2, exit 0
test "$(cargo tree -i wgpu | grep -c '^wgpu ')" -eq 1             # one wgpu version; vello supplies the pin (R27)
```
Human step (recorded in docs/PROGRESS.md): on the real desktop session, `cargo run -p meow-shell --
bench/pages/medium.html` shows the page in a window. Requirements: R26, R27, R28, R29, R30, R31.

## M3 — the navigation shell: a URL, history, reload, errors
Alpha: type a URL and load it (http/https); back/forward/reload; the first cut of "does not crash on bad
pages". URL entry, fetch through `meow-net` (R22, R23), a history stack with back/forward/reload, and an error
surface for a bad target instead of a crash.
Exit criteria:
```
scripts/gate.sh --perf
cargo test -p meow-shell --test history    # window-free: drives the shell logic, needs no compositor
```
Human step (docs/PROGRESS.md): type a URL, navigate, go back, forward, reload.

## M4 — interaction: links and scrolling
Alpha: click links; scroll. Hit-testing a click into a navigation, and wheel/keyboard scrolling of the
document in the window.
Exit criteria:
```
scripts/gate.sh --perf
cargo test -p meow-shell --test interaction    # window-free: drives the shell logic, needs no compositor
```
Human step (docs/PROGRESS.md): click a link on a real page; scroll a long page.

## M5 — tabs, text input and simple forms
Alpha: several tabs; text input and simple forms. Multiple documents in one window with tab switching, focus
and key events into a text field, and submitting a simple form.
Exit criteria:
```
scripts/gate.sh --perf
cargo test -p meow-shell --test tabs_forms    # window-free: drives the shell logic, needs no compositor
```
Human step (docs/PROGRESS.md): open two tabs and switch between them; type into a text field and submit a form.

## M6 — JavaScript
Alpha: basic JavaScript. Embed rquickjs 0.15.0 (D13), run inline `<script>` against the blitz-dom DOM, pump the
microtask queue (`Ctx::drain_jobs()`), and bound the engine with `Runtime::set_memory_limit` + an interrupt
handler, so a bad script is a caught error, not a dead process.
Exit criteria:
```
scripts/gate.sh --perf
cargo test -p meow-js    # window-free: drives the JS host, needs no compositor
```
Human step (docs/PROGRESS.md): a page whose inline script updates the DOM is visibly changed in the window.

## M7 — robustness and conformance
Alpha: does not crash on bad pages. The WPT tree-construction `.dat` runner (1973 cases, vendored from WPT
`0f9391c`, D14) runs as a regression guard on the parser, its cases fold into `tests=`, and the gate prints a
`CONFORMANCE ok html5lib=<passed>/<total>` step line; a bad-page corpus (truncated, huge, hostile markup) is
exercised through the window without a crash.
Exit criteria:
```
scripts/gate.sh --perf
unshare -rn sh -c 'ip link set lo up && cargo test --workspace'    # still offline-clean (R19)
```
And the gate's step lines include `CONFORMANCE ok html5lib=<passed>/<total>`.

## M8 — performance pass
Alpha: (no new feature) make it fast. Use the per-stage bench numbers (R31) to find the real cost centres —
F007 and the M1 measurement put style+layout of the box-dense `large.html` at ~5.2 s, linear in box count, so
the work is per-box cost: incremental layout, parallel style/layout, and avoiding a full relayout on every
frame.
Exit criteria:
```
scripts/gate.sh --perf
```
with every stage improved or its cost justified in docs/DECISIONS.md.

## Alpha checklist -> milestone -> check

| alpha item (docs/HANDOFF.md) | milestone | how it is checked |
|---|---|---|
| type a URL and load it (http/https) | M3 | human step in docs/PROGRESS.md + `cargo test -p meow-shell --test history` |
| render HTML + CSS readably | M2 | `scripts/headless_window.sh` renders a page; human step shows it |
| click links | M4 | `cargo test -p meow-shell --test interaction` + human step |
| back/forward/reload | M3 | `cargo test -p meow-shell --test history` + human step |
| scroll | M4 | `cargo test -p meow-shell --test interaction` + human step |
| several tabs | M5 | `cargo test -p meow-shell --test tabs_forms` + human step |
| text input and simple forms | M5 | `cargo test -p meow-shell --test tabs_forms` + human step |
| basic JavaScript | M6 | `cargo test -p meow-js` + human step |
| does not crash on bad pages | M7 (first cut in M3) | `CONFORMANCE ok html5lib=<passed>/<total>` + the bad-page corpus test |

Every alpha item is delivered by a milestone above and each names a command plus, where the item is visual
(windows, clicks, tabs), one explicit human step recorded in docs/PROGRESS.md — because the shell the roles run
in has no display (F007 §1).