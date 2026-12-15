# Milestone bodies moved out of docs/MILESTONES.md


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
through `meow-net` (D15), renders N frames on request and exits. Blitz is built with its `floats` and
`complex-scripts` features on (D18), so ordinary float-based CSS lays out correctly.
Exit criteria (all on the committed tree):
```
scripts/gate.sh --perf
scripts/headless_window.sh                                        # weston --backend=headless --renderer=gl + meow-shell --frames 2, exit 0
test "$(cargo tree -i wgpu | grep -c '^wgpu ')" -eq 1             # one wgpu version; vello supplies the pin (R27)
```
`scripts/headless_window.sh` must pass `--renderer=gl`: only that weston renderer advertises
`zwp_linux_dmabuf_v1`, which a GPU wgpu client on Mesa needs to present (D16), and it must fail when the adapter
is `DeviceType::Cpu` so a software adapter cannot pass as the Intel GPU. `--perf` now judges `parse/large` only
(R10), because the other keys move ~2 MiB with the toolchain build itself (the M1 review measured `load/*` and
`parse/small|medium` at +17.7-19.4% on a different toolchain build).
Human step (recorded in docs/PROGRESS.md): on the real desktop session, `cargo run -p meow-shell --
bench/pages/medium.html` shows the page in a window. Also recorded in docs/PROGRESS.md: `medium.html`'s
first-resolve phase breakdown and its dominant phase (R33, T30). Requirements: R26, R27, R28, R29, R30, R31, R33
(R32 is delivered in M3).

## M3 — the navigation shell: a URL, history, reload, errors
Alpha: type a URL and load it (http/https); back/forward/reload; the first cut of "does not crash on bad
pages". URL entry, fetch through `meow-net` (R22, R23), a history stack with back/forward/reload, and an error
surface for a bad target instead of a crash. M3 also delivers **R32**: `meow-net` implements
`blitz_traits::net::NetProvider`, so a loaded page's `<link rel=stylesheet>`, `<img>` and `@font-face`
sub-resources load — without it blitz-dom 0.3.0-beta.7 falls back to `DummyNetProvider` and drops every request
(D15, M1 review issue #5 finding 1).
Exit criteria:
```
scripts/gate.sh --perf
cargo test -p meow-nav --test history           # the history and address rules, window-free
cargo test -p meow-shell --test navigation      # window-free: drives the shell logic, needs no compositor
cargo test -p meow-nav --test history         # window-free: the history stack in meow-nav; the shell side is crates/meow-shell/tests/navigation.rs
cargo test -p meow-shell --test subresources    # fixture page with an external stylesheet + an image: both load (R32)
```
Human step (docs/PROGRESS.md): type a URL, navigate, go back, forward, reload; a page whose look comes from an
external stylesheet renders styled, not unstyled. Requirements: R32.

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
and key events into a text field, and submitting a simple form. A form submit is a POST through a
`NavigationProvider`, and `meow-net` is GET-only (`agent.get`, D15) — so the POST path is M5's work, not part of
M3's `NetProvider` (R32); recording it here keeps it from being lost.
Exit criteria:
```
scripts/gate.sh --perf
cargo test -p meow-shell --test tabs_forms    # window-free: drives the shell logic, needs no compositor
cargo test -p meow-shell --test post_forms    # a simple form submits a POST through meow-net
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
`0f9391c`, D14) drives its cases through `blitz_html::HtmlDocument` — the browser's own parser path, not
`meow-cli`'s `markup5ever_rcdom` — and serializes the blitz-dom tree, as a regression guard on the parser
meowrust ships; its cases fold into `tests=`, and the gate prints a `CONFORMANCE ok html5lib=<passed>/<total>`
step line. The **crash check** is a bad-page corpus (truncated markup, a page over `MAX_BODY_BYTES`, hostile
nesting, and one case that panics inside Blitz) exercised through the window: each case must not crash the
process, and a panic inside Blitz must surface as an error naming the target with a non-zero exit (R29; the
panic policy is in D14).
Exit criteria:
```
scripts/gate.sh --perf
unshare -rn sh -c 'ip link set lo up && cargo test --workspace'    # still offline-clean (R19)
cargo test -p meow-shell --test bad_pages                         # the corpus, Blitz-panic case included, no crash
```
And the gate's step lines include `CONFORMANCE ok html5lib=<passed>/<total>`.

## M8 — performance pass
Alpha: (no new feature) make it fast. Use the per-stage bench numbers (R31, and R33's phase breakdown) to find
the real cost centres. The M1 review showed `large.html`'s ~14.0 s first resolve is ~99% `pconstruct` (Parley
inline-text construction hitting fontconfig's `FcFontMatch` — one call per shaped block, not per text segment,
F009), and that a relayout after load is
5-54 ms — so the lever is **first-load text/font work**, not box layout. Incremental layout is already on by
default (`DocumentConfig.incremental`) and parallel style is already an option, so neither is the lever; the work
is a shared/cached font context (`DocumentConfig.font_ctx`), a cheaper font-fallback path, or an upstream issue to
Blitz/parley/fontique (M1 review, issue #5, finding 2).
Exit criteria:
```
scripts/gate.sh --perf
```
with the `text` stage (R31) improved or its cost justified in docs/DECISIONS.md, and the first-load numbers
recorded in docs/PROGRESS.md.

| type a URL and load it (http/https) | M3 | human step in docs/PROGRESS.md + `cargo test -p meow-nav --test history` |
| render HTML + CSS readably | M2 | `scripts/headless_window.sh` renders a page; human step shows it |
| click links | M4 | `cargo test -p meow-shell --test interaction` + human step |
| back/forward/reload | M3 | `cargo test -p meow-nav --test history` + human step |

## Archived 2026-12-15: the last docs/MILESTONES.md

It described the retired /team two-lane workflow and is no longer maintained. Current state: docs/ALPHA.md; open problems: docs/KNOWN_ISSUES.md.

### Milestones

One milestone = one `/team` cycle, at most 8 tasks, in a fresh Hermes session. Never carry a milestone across
a compaction. Every milestone reports its numbers in docs/PROGRESS.md and its pass counts in the gate line.

Each milestone's full body and exit criteria are kept verbatim in
docs/archive/MILESTONES-history.md; the current state of each milestone is in docs/ALPHA.md.

#### Alpha checklist -> milestone -> check

| alpha item (docs/HANDOFF.md) | milestone | how it is checked |
|---|---|---|
| type a URL and load it (http/https) | M3 | human step in docs/PROGRESS.md + `cargo test -p meow-nav --test history` + `cargo test -p meow-shell --test navigation` |
| render HTML + CSS readably | M2 | `scripts/headless_window.sh` renders a page; human step shows it |
| click links | M4 | `cargo test -p meow-shell --test interaction` + human step |
| back/forward/reload | M3 | `cargo test -p meow-nav --test history` + `cargo test -p meow-shell --test navigation` + human step |
| scroll | M4 | `cargo test -p meow-shell --test interaction` + human step |
| several tabs | M5 | `cargo test -p meow-shell --test tabs_forms` + human step |
| text input and simple forms | M5 | `cargo test -p meow-shell --test tabs_forms` + `cargo test -p meow-shell --test post_forms` + human step |
| basic JavaScript | M6 | `cargo test -p meow-js` + human step |
| does not crash on bad pages | M7 (first cut in M3) | the bad-page corpus test (`cargo test -p meow-shell --test bad_pages`); the `CONFORMANCE ok html5lib=<passed>/<total>` count is a parser regression guard, not the crash check |

Every alpha item is delivered by a milestone above and each names a command plus, where the item is visual
(windows, clicks, tabs), one explicit human step recorded in docs/PROGRESS.md — because the shell the roles run
in has no display (F007 §1).
