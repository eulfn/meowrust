# Findings index

One row per accepted finding. The full text lives in `docs/findings/NNN-<topic>.md`; the Orchestrator copies
each accepted Researcher result there (one writer per file) and notes who wrote it.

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
| F014 | the slow pages: bbc.com/news spends 12.1 s of its load fetching 50 `<script src>` tags one at a time; fetching them six at a time takes the phase to 6.4 s (`meow_js::collect`, D87) | load-speed task, Developer measurement | docs/findings/014-load-speed.md | 2026-12-11 |
