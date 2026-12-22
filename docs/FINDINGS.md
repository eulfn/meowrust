# Findings index

One row per finding. The full text lives in `docs/findings/NNN-<topic>.md`. A finding is a dated
measurement and is never rewritten; when a later change makes it out of date, the row says so here.

| id | topic | source | file | date |
|---|---|---|---|---|
| F000 | environment and API probe (gate tools, bench measurement, html5ever/ureq API) | Orchestrator probe, not a Researcher result | docs/findings/000-environment.md | 2026-12-09 |
| F001 | fetch crate and parse stack: versions, dates, licences, recommendation | T2 Researcher | docs/findings/001-fetch-and-parse-crates.md | 2026-12-09 |
| F002 | decoding by declared encoding: html5ever cannot, encoding_rs 0.8.44, sniffing order | T11 Researcher | docs/findings/002-encoding.md | 2026-12-09 |
| F003 | Blitz stack: crates, pins, MSRV, API, what it lacks, licence, build weight | T15 Researcher | docs/findings/003-blitz.md | 2026-12-10 |
| F004 | assembled stack: crates, pin graph, stylo vs lightningcss, the work we would own | T16 Researcher | docs/findings/004-own-stack.md | 2026-12-10 |
| F005 | JavaScript engines: boa, rquickjs, v8/deno_core, mozjs — versions, conformance, DOM binding, cost | T17 Researcher | docs/findings/005-javascript.md | 2026-12-10 |
| F006 | conformance targets: html5lib-tests and WPT tree-construction, case counts, an offline harness (Orchestrator re-counted the `.dat` files at 62, not 59) | T18 Researcher | docs/findings/006-conformance.md | 2026-12-10 |
| F007 | Blitz spike: cold build cost, `large.html` parse/style/layout timing and RSS, headless PNG render | T19 Developer | docs/findings/007-blitz-spike.md | 2026-12-10 |
| F008 | the window backend: blitz-shell/anyrender_vello/vello/wgpu/winit versions and dates, the resolved window tree (exactly one wgpu 30.0.2), the blitz-shell window API, and its panic-only failure paths | T27 Researcher | docs/findings/008-window-backend.md | 2026-12-10 |
| F009 | first load: `medium.html`'s first resolve is 513 ms, 97.4 % of it Parley inline-text construction, one fontconfig `FcFontMatch` per shaped block (a Latin document *with* a `lang` attribute can never cache its fallback in fontique 0.14 — deleting `lang="en"` drops it to 36 ms); a shared `FontContext` changes nothing | T30 Developer | docs/findings/009-first-load.md | 2026-12-10 |
| F010 | where first load goes after the fontique fix: the M8 starting measurement | M8 measurement | docs/findings/010-m8-first-measurement.md | 2026-12-10 |
| F011 | what 25 real pages do in meow-shell: 23 render two frames, 2 never load, and what the rest costs | compatibility survey | docs/findings/011-compat-survey.md | 2026-12-10 |
| F012 | a public-suffix list for cookies (S3) | security fix research | docs/findings/012-public-suffix.md | 2026-12-10 |
| F013 | the same 25 pages after F011's five fixes: 24 of 25 render, 14 JavaScript errors remain | compatibility survey re-run | docs/findings/013-compat-survey-rerun.md | 2026-12-11 |
| F014 | the slow pages: bbc.com/news spends 12.1 s of its load fetching 50 `<script src>` tags one at a time; fetching them six at a time takes the phase to 6.4 s (`meow_js::collect`, D87) | load-speed task, Developer measurement | docs/findings/014-load-speed.md | 2026-12-11 |
| F015 | JPEG, GIF and WebP for `<img>` (alpha gap 1) | image-formats task | docs/findings/015-image-formats.md | 2026-12-11 |
| F016 | the ~18 ms fixed cost in `from_html`: the per-document fontique/fontconfig collection, 18.6–25 ms of `parse`; per navigation, not per process; sharing a `FontContext` in `page_config` saves it | parse-fixed-cost measurement | docs/findings/016-parse-fixed-cost.md | 2026-12-16 |
| F017 | WPT `dom/nodes` under `meow-shell`: 0 assertions yet — testharness.js stops on a missing `window.parent` (205 of 206 pages), 160 no DONE, 46 timeouts; a probe shows `parent`/`top`/`opener` unlock the harness | DOM-API check, first measurement | docs/findings/017-wpt-dom.md | 2026-12-16 |
| F018 | the gate's ~440 s: 63 % is running 163 built test binaries one after another (top 20 = 83 % of the run, three meow-js binaries sleep on the wall clock), 35 % the rebuild; merging the sleepers, halving the 8 s idles and one `it` binary per crate are ≈75–85 s of it | gate time | docs/findings/018-gate-time.md | 2026-12-16 |
| F019 | first paint waits for every script: the six build paths and the one place scripts run, the rules and tests that assume "before the first paint", a split (prepare, paint, then run scripts on the next turn), the saving from F014's numbers (bbc ≈ 6.4 s) and its risks, and six tasks each with a failing test | design, no code change | docs/findings/019-first-paint-before-scripts.md | 2026-12-16 |
| F020 | our engine beside Servo 0.9.0 on 52 sites: 25 look right on ours, 38 on Servo under an honest name; names pages can call, speed, memory, crashes, what building on the `servo` crate costs and what it leaves to us | Servo becomes the engine | docs/findings/020-engine-check.md | 2026-12-22 |

## Out of date

- F007, F009: the per-block fontconfig cost they measured is fixed by the vendored fontique fallback-cache
  fix (vendor/fontique/VENDORED.md); F010 is the measurement after it.
- F011: superseded by F013 (the same 25 pages after the fixes). The nightly survey now writes a fresh table
  per main version (scripts/compat_survey.sh).
- F014: its "D87" is the decision "a page's external scripts are fetched six at a time, then run in document
  order" (D91 today); decision numbers were
  renumbered when branches merged, so search docs/DECISIONS.md by title.
