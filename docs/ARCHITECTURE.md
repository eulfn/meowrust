# Architecture

M0 shipped two crates and one direction of data flow (`meow-net` bytes -> `meow-cli` tree print); that is
still exactly what `meow dump` does. M1 chose the real engine stack for everything after M0 (see the
`## D12` entry in docs/DECISIONS.md) and this file describes the crate layout and data flow from M2 on.
Requirements are in docs/REQUIREMENTS.md, milestones and their exit commands in docs/MILESTONES.md.

## The chosen stack: Blitz (D12)

The browser is built on **Blitz 0.3.0-beta.7** (`blitz-dom`, `blitz-html`, `blitz-traits`, `blitz-paint`,
`blitz-shell`; MIT OR Apache-2.0, MSRV 1.96.0 — F003). Blitz is the only published crate set that already
implements the layers an assembled stack would still have to write (F004 §4):

- **parse + DOM + style + layout + text** — `blitz-dom`/`blitz-html` combine stylo (style, MPL-2.0),
  taffy 0.16.1 (layout, MIT) and parley 0.14.0 (text, Apache-2.0 OR MIT) into one tree, on top of
  html5ever (F003 §2).
- **paint** — `blitz-paint` paints a blitz-dom document into an anyrender scene; the headless CPU renderer
  (`anyrender_vello_cpu`) runs with no window and no wgpu, and the window renderer (`anyrender_vello`) uses
  vello 0.12.1 on wgpu (F003 §2, F007 §7).
- **window** — `blitz-shell` is the winit shell; the window path pulls wgpu 30.0.2, vello 0.12.1 and
  winit 0.31.0-beta.5 (F007 §7).

What Blitz does **not** give, and therefore what meowrust writes:

| piece | who | where | finding |
|---|---|---|---|
| fetch + decode by declared encoding | meowrust (M0 already; the decoder moved from `meow-cli` into `meow-net` in T28 so the window can reach it) | `meow-net` | R22, R23 |
| sub-resource fetch for `<link rel=stylesheet>`, `<img>`, `@font-face` | meowrust (M3) | `meow-net`, implementing `blitz_traits::net::NetProvider` | R32, D15. Without it, blitz-dom 0.3.0-beta.7 falls back to `DummyNetProvider`, which drops every request, so a page's external CSS/images/fonts never load (M1 review, issue #5) |
| the application shell: URL bar, tabs, back/forward/reload, forms | meowrust | `meow-shell` (M2 onward) | F003 §5 (only in Blitz's `apps/browser` demo, `publish = false`) |
| the JavaScript host and DOM bindings | meowrust | `meow-js` (M6) | F003 §5 (Blitz's `blitz-vibey-script` is not published), D13 |
| the conformance harness | meowrust | M7 | F006 |

Rejected route: **assemble the stack ourselves** (html5ever + stylo + taffy + parley + vello/wgpu + winit).
F004 §4 shows that route still leaves the DOM type, the stylo->taffy style-tree glue, the text bridge and the
paint list to us — three of the five components get almost no crate help, and the only published
implementation of the stylo DOM contract (`TElement`/`TNode`/`TDocument`, 57 required methods) is Blitz
itself. The route buys nothing this project needs, so it is rejected (D12).

## Components

`crates/meow-net` (M0) — getting bytes and turning them into text. `load(target) -> Result<Loaded, NetError>`
fetches `http(s)` or reads a file, caps the body at `MAX_BODY_BYTES` = 32 MiB (R23) and carries a response's
`charset` label (R22). T28 moved the R22 decoder here from `meow-cli` (`src/encoding.rs`,
`decode(bytes, charset) -> (String, &'static str)`): the crate that knows the transport's `charset` label is the
crate that applies it, and both the CLI and the window can now decode without one depending on the other.

`crates/meow-cli` (M0) — the `meow` binary and its `dump` subcommand: fetch (`meow-net`), decode
(`meow_net::decode`), parse with html5ever + `markup5ever_rcdom`, print the tree and the title. This stays as the
CLI debug tool and the front-end the conformance harness drives; it is not the browser.

`crates/meow-shell` (M2) — the browser window. Opens a Blitz window (`blitz-shell` + `anyrender_vello` on
winit/wgpu), loads a target through `meow-net`, renders, and (from M3) grows the navigation shell: URL entry,
history, tabs, forms.

`crates/meow-js` (M6) — the rquickjs host (D13) and the DOM bindings that expose `blitz-dom` nodes to
scripts.

## Data flow (a page in a window, M2)

    argv/URL -> meow-net::load -> bytes -> decode by declared encoding (R22)
             -> blitz_html::HtmlDocument::from_html(&str, DocumentConfig)
             -> blitz-dom: style (stylo) -> layout (taffy) -> text (parley)
             -> blitz-paint / anyrender (vello_cpu headless, vello+wgpu in a window)
             -> blitz-shell window (winit) -> frame on screen
    any error on the way -> message naming the target + non-zero exit, never a panic (R28, R29)

`meow-net` stays the only module that touches the network or the filesystem; meowrust does **not** use
`blitz-net` for fetching (`blitz::launch_url` would), because reusing `meow-net` keeps R22's decode and R23's
body cap in one place (D15). That also means `meow-net` must be **installed** as Blitz's sub-resource fetcher:
with `DocumentConfig.net_provider` unset, blitz-dom 0.3.0-beta.7 uses `DummyNetProvider`, which drops every
request, so `<link rel=stylesheet>`, `<img>` and `@font-face` never load (M1 review, issue #5). M3 implements
`blitz_traits::net::NetProvider` on `meow-net` — a GET through the same `MAX_BODY_BYTES` cap and the same
error naming — and sets `base_url` on the document so relative URLs resolve (R32).

## Files

    Cargo.toml              workspace, members = ["crates/*"], workspace dependencies pinned here
    crates/meow-net/        src/lib.rs, src/error.rs, src/encoding.rs (+ tests)  -- M0 + T28 (decoder moved in)
    crates/meow-cli/        src/lib.rs, src/main.rs (+ tests/)          -- M0, unchanged
    crates/meow-shell/      the browser window (M2)
    crates/meow-js/         the rquickjs host + DOM bindings (M6)
    scripts/gate.sh         the definition of done (fmt, clippy, test, optional bench)
    scripts/bench.sh        wall time and peak RSS per stage
    scripts/headless_window.sh  starts a headless weston and runs meow-shell for N frames (M2)
    scripts/gen_pages.py    generates bench/pages/ (committed fixtures)
    scripts/gen_scale_pages.py, scripts/gen_bench_variants.py  generate bench/out/ (the scaling/table pages
                            docs/ARCHITECTURE.md quotes; bench/out/ is gitignored)
    bench/pages/            small/medium/large fixture pages, generated
    bench/out/              scale and table-vs-div pages, generated, gitignored
    bench/baseline.json     the numbers the gate compares against
    ref/                    reference source clones and spikes, gitignored, never inside src/

## External dependencies (post-M1)

Versions below are quoted only from a finding file (R24); a row that names a decision (D4, D9) carries the same
fact, with the finding it rests on named too. A dash means the version is not yet in a finding and must be
recorded before the dependency enters `Cargo.toml` (R17, AGENTS.md).

| crate | version | license | finding | why |
|---|---|---|---|---|
| blitz-dom | =0.3.0-beta.7 | MIT OR Apache-2.0 | F003 §1, F008 §2 | DOM + style (stylo) + layout (taffy) + text (parley) |
| blitz-html | =0.3.0-beta.7 | MIT OR Apache-2.0 | F003 §1, F008 §2 | html5ever-based parser into blitz-dom |
| blitz-paint | 0.3.0-beta.7 | MIT OR Apache-2.0 | F003 §1 | paints a blitz-dom document into an anyrender scene |
| blitz-shell | =0.3.0-beta.7 | MIT OR Apache-2.0 | F003 §1, F008 §1 | the winit window shell |
| anyrender_vello_cpu | 0.20.0 | MIT OR Apache-2.0 | F008 §6 | headless CPU renderer (no wgpu); 0.20.0 named in F008 §6, date 2026-12-08 and licence from the `cargo info` + crates.io API run for T29 |
| anyrender_vello | 0.17.0 | MIT OR Apache-2.0 | F008 §1 | window renderer (vello on wgpu); 0.17.0, 2026-12-08 |
| vello | 0.12.1 | Apache-2.0 OR MIT | F004 §1 | 2D renderer behind the window backend |
| wgpu | 30.0.2 (as resolved) | MIT OR Apache-2.0 | F004 §1, F007 §7, F008 §2 | GPU surface; pinned by vello 0.12.1 and anyrender_vello 0.17.0, not by us (D12, R27) — the workspace names no `wgpu` version of its own |
| winit | =0.31.0-beta.5 | Apache-2.0 | F004 §1, F008 §1 | window + event loop |
| rquickjs | 0.15.0 | MIT | F005 §2 | the JavaScript engine (D13) |
| html5ever | 0.40.1 | MIT OR Apache-2.0 | F004 §1 | the parser under blitz-html and under `meow dump` |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause | F002, D9 | decode by declared encoding (R22) |
| ureq | 3.6.0 | MIT OR Apache-2.0 | F001, D4 | blocking HTTP fetch |

The M2 window pins as they actually resolve (D17, F008 §1–§2): `blitz-dom`/`blitz-html`/`blitz-shell`
`=0.3.0-beta.7`, `anyrender_vello` 0.17.0, `winit` `=0.31.0-beta.5`, **one** resolved `wgpu` 30.0.2, and no
`wgpu` line of our own — `anyrender_vello` re-exports the pin it needs (`anyrender_vello::wgpu`). On the
committed tree `cargo tree -i wgpu` matches exactly one `wgpu` (30.0.2) and one `winit` (0.31.0-beta.5). The
`=` pins are exact because both are prereleases on a weekly cadence.

MSRV: the declared floor of the chosen stack is **1.96** (parley 0.14 / fontique, and the Blitz crates
themselves — F003 §3, F004 §5); the local toolchain is rustc 1.99.0. The project's effective MSRV rises from
1.88 (D9) to 1.96 when M2 adds Blitz.

**Licence note (F003 §6, F004 §5):** Blitz is MIT OR Apache-2.0. The only copyleft in the tree is MPL-2.0
(file-level, not viral) in the Servo style crates — `stylo`, `selectors`, `cssparser` and the `stylo_*`
family. meowrust is a "Larger Work" under MPL-2.0 §1.7, so our own files stay MIT/Apache-2.0 and we do not
relicense the repo; if we ever *modify* an MPL file, that file must be published under MPL-2.0. This is a
reading of the licence text, not legal advice.

## The `large.html` layout cost (F007, T20 and the M1 review's phase breakdown)

F007 measured 5.17-5.30 s of style+layout on `bench/pages/large.html` (1 MiB), 8.15x M0's peak RSS. The
question the decision had to settle was whether that page is pathological. Two measurements say it is
**not** — the page scales linearly — and a third says the cost is not where M1 first put it.

- **Linear, not superlinear.** The same page generator at 200/400/800/1614 articles: layout 636 / 1268 /
  2534 / 5157 ms — a flat ~3.18 ms per article (1.00x, 0.99x, 1.00x, 1.01x per article), so there is no
  quadratic term. `large.html` is a synthetic **box-density** stress page, not an algorithmic cliff.
- **Not tables.** An equivalent page with the same box count and text but every `<table>`/`<th>`/`<td>`
  replaced by a plain `<div>` lays out just as slowly (5.11-5.13 s, same as large.html's 5.08-5.42 s). So
  table layout is *not* the specific culprit. (The brief's "table layout is the expensive path" is a
  plausible hypothesis the measurement refutes.)

M1 attributed the time to "per-box style+layout". **That cause is wrong.** The M1 review measured the
opposite (M1 review, issue #5, `/home/eulfen/orch/reviews/20261209T234521Z-m1-review.md` — blitz-dom
0.3.0-beta.7 built with its `log-phase-times` feature, `from_html` + `resolve_at_time_origin` at a 1200x800
viewport, on the reviewer's i5-4300U, ~2.7x slower than F007's machine):

- `large.html` first resolve ≈ **14.0 s**: **style 53-55 ms** (27-29 ms with `StyleThreading::Parallel`, so
  parallel style changes nothing overall: 13.9-14.2 s), **layout 127-156 ms**, **`pconstruct` ≈ 14 s**.
  `pconstruct` is `resolve_deferred_tasks` — Parley inline-text construction (`blitz-dom/src/resolve.rs:385`)
  — so about **99 % of the first load is text construction**, not style and not box layout.
- A relayout after a viewport resize is 54 ms and a resolve with nothing changed is 10 ms. `medium.html`
  follows the same shape: 1.35-1.41 s first resolve, 1.3-1.4 s of it `pconstruct`, 5 ms resize — so
  *interaction* after load is cheap and M4/M5 are not at risk; *first load of every page* is.
- Eight `gdb` stack samples put 7 in fontconfig's `FcFontMatch`, called from `fontique`'s
  `fallback_families`/`set_fallbacks` inside `parley::shape_text` — font-fallback matching runs per **shaped
  block** (one inline-layout construction), not per text segment or per text node: T30 counted 1,910 `FcFontMatch`
  calls for `medium.html`, exactly one per block with text (F009), and deleting the fixture's `lang="en"` — which
  makes fontique's fallback cache usable again — drops the first resolve from 513 ms to ~36 ms. The *cost* of each
  call scales with installed fonts (T30: the same 1,910 calls cost ~486 ms at 728 fonts and ~30 ms at 22).

Two factual errors in the earlier wording, both corrected here: `large.html` does not have "~21k boxes" —
it has **33,902 elements plus 19,370 non-blank text nodes** (Python's `html.parser`, per the review); and at
~31 bytes per element that is **ordinary HTML density**, so the "1 MiB of almost nothing but small boxes …
not a realistic page" claim is withdrawn.

What this changes for the plan (M2, M8):

- `large.html` stays a stress fixture; it is never a wall-clock baseline, and R10 already keeps wall time
  out of the gate (F007's and T20's numbers above are as measured).
- The bench grows a per-stage breakdown — `parse`, `style`, **`text`** and `layout` — so the first-load
  text cost is visible as its own number instead of folded into `layout` (R31, T24).
- **M8's lever is first-load text/font work** (R33): the `fontique`→fontconfig per-segment matching the
  review sampled. Incremental layout is already on by default (`DocumentConfig.incremental`) and parallel
  style is already an option, so those are *not* the lever — M8 is rewritten around text construction, and
  M2 measures where `medium.html`'s first resolve goes, phase by phase (R33, T30).

The scale pages this section quotes are regenerated by a committed command — earlier the only copies lived
in the gitignored `ref/`, so a reviewer could not re-run the table:

    python3 scripts/gen_scale_pages.py          # -> bench/out/scale/n{200,400,800,1614}.html
      n200.html  129173 bytes articles=200
      n400.html  258773 bytes articles=400
      n800.html  517973 bytes articles=800
      n1614.html 1049131 bytes articles=1614

and the table-vs-div page by `python3 scripts/gen_bench_variants.py` (`bench/out/variants/divs.html`).
`bench/out/` is gitignored, and the byte counts above are exactly what a re-run prints. The T20 timings were
taken with the spike's release `bench` mode (`ref/spike-blitz/`, gitignored); the phase breakdown is the
review's, and the confirming T20 re-run is in docs/PROGRESS.md ("M1 layout measurement").

## Failure modes

| failure | behaviour |
|---|---|
| missing local file / DNS / TLS error / HTTP >= 400 (dump) | error names the target, exit 1, no tree on stdout (R4) |
| body over `MAX_BODY_BYTES` | `NetError::BodyTooLarge` names the URL and the cap, exit 1 (R23) |
| no compositor, or no wgpu adapter (window) | error naming the cause, exit non-zero, no panic (R28) |
| a page that fails to load in the window | message naming the target, window stays usable or exits non-zero, never a crash (R29) |
| document has no `<title>` (dump) | the tree prints; title line reads `title: (none)` (R6) |

## Boundaries

- M0 (done): fetch + parse CLI. M1 (done, this run): the stack decision.
- M2: **a real window with a page** on the Blitz window path — the one piece F007 left unproven. No URL
  bar, tabs, forms or JS yet.
- M3 onward: navigation shell, interaction, tabs/forms, JavaScript, conformance, performance
  (docs/MILESTONES.md M2-M8, and the alpha checklist mapping there).
