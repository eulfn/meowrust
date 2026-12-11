# Known issues

`- <issue> | <severity> | found by (role/task) | <status>`

- clippy was not installed on this machine; the gate needs it. Installed with `rustup component add clippy`
  (0.1.99) during Phase 0. A fresh machine or a new toolchain needs that component before `scripts/gate.sh`
  can pass. | minor | Orchestrator, Phase 0 | fixed locally, gate now depends on it
- `scripts/gate.sh --bootstrap` lets the gate pass a tree with no workspace manifest (needed once, for T1's
  selftest). It must never be used once Cargo.toml exists; nothing enforces that yet. | minor | Orchestrator,
  Phase 0 | fixed: the flag and its selftest case are removed, a tree with no manifest always exits 2
- The plan asks for 2 Developers in parallel in M0, but `crates/meow-cli` path-depends on `crates/meow-net`,
  so T3 and T4 run in sequence. Parallel batching only pays off for tasks with no build edge between them.
  | minor | Orchestrator, Phase 0 | to confirm during M0, then fold into the WORKFLOW_LOG changes
- The 10% perf tolerance in R10 is untested against the noise of this laptop. The first real regression check
  happens at M1; if it flaps, the fix is more repetitions, not a looser threshold. | minor | Orchestrator,
  Phase 0 | open
- `meow_net::fetch` reads the body with ureq's `read_to_vec()`, whose default cap is 10 MiB. Real pages above
  that will fail as a `Transport` error rather than being fetched. | minor | T3 Developer | fixed in T14
  (2026-12-10): `MAX_BODY_BYTES` = 32 MiB, and a body over it returns `NetError::BodyTooLarge` naming the URL
  and the limit
- T3's first run ended `ok:false` on a file-rule violation: it created `Cargo.lock`, which the plan line did
  not list. The lockfile is legitimate (a workspace with binaries commits it) and the brief had asked for it,
  so the fix was to add `Cargo.lock` to T3's `files:` and keep the tree, not to revert it. | minor |
  Orchestrator, T3 | fixed in the plan line, recorded in docs/WORKFLOW_LOG.md
- **Resolved 2026-12-09 by decision (R10 option a):** the `--perf` comparison used to judge wall clock, which
  is not reproducible on this machine (identical binaries: 73-90 ms within one burst, 58-111 ms across runs, at
  load 3.5-6.8 on 8 CPUs) while `peak_kib` stays inside ±2%. The gate now judges `peak_kib` only and records
  `wall_ms` as history, so the flapping is gone at the cost of not catching a wall-clock-only regression. |
  resolved | T5, T8, T9, user | decided
- `parse/medium` was flagged as too short to measure reliably. Moot for the gate now that `wall_ms` is not
  judged, but it still matters for M8's real performance work, where the answer is A/B inside one process
  rather than two independent runs. | minor | T8 | recorded for M8
- `gate.sh --perf` with no baseline used to pass silently; it now exits 1 with `GATE fail no baseline`
  (R10). | — | Reviewer (T6) | fixed in T9
- The two timeout tests drive `fetch_with_timeout`, so the default `CONNECT_TIMEOUT`/`TOTAL_TIMEOUT` constants
  were asserted by no test. | minor | Reviewer (T13) | fixed: `shared_timeouts()` is what the shared agent is built
  with, `the_shared_agent_is_built_with_the_policy_timeouts` holds 10 s and 30 s, and the two tests run the fetch
  under a thread watchdog (`within` in `tests/net.rs`), so a missing timeout fails with a message and does not hang
- `meow dump` matches `<title>` by local name only, so an `<svg><title>` that appears earlier in the document
  would be reported as the page title. Nothing in `bench/pages/` does this. | minor | T4 | open, revisit when
  the DOM gets its own type in M2
- A text node containing a newline or a `"` breaks R6's "one node per line": `printf '<p>a\nb</p>' | meow dump -`
  prints `"a` then an unindented `b"`, and quotes are not escaped. Fix: escape `\n`, `"` and `\` inside the
  quoted text, plus a test for each. Ten tests pass because none covers it. | minor | Reviewer (T6) | fixed:
  text and attribute values print with `{:?}`, names and the title through `escape_controls`. The same gap let
  a page send raw ESC sequences to the terminal (e.g. `<title>\x1b]0;…\x07`), which is why it was not left for M2
- `scripts/bench.sh:3` says "minimum of 5 runs minus the warm-up" while the code takes the minimum of the four
  runs after the warm-up (`walls[1:]`). The docs state it correctly. | minor | Reviewer (T6) | open, comment
  only
- `gate.sh --perf` with no `bench/baseline.json` runs the bench, reports `perf=skipped` and exits 0, so a
  deleted or missing baseline passes silently. Worth a `GATE fail no baseline` when `--perf` was asked for.
  | minor | Reviewer (T6) | fixed in T9 (`GATE fail no baseline`, exit 1)
- The repository has no `LICENSE`/`COPYING` file and no `license` field in any `Cargo.toml`, so "meowrust is
  MIT/Apache-2.0" is stated nowhere on disk; the licence comparisons in docs/findings/ rest on that unstated
  assumption. | minor | T17 Researcher | open, decide the project licence at M2
- html5ever 0.40.1's tree builder is quadratic in nesting depth for `<div>`, `<ul><li>` and the like: each start
  tag scans the stack of open elements ("has a p element in button scope"). Upstream measured 64k nested `<div>`
  (704 KB) at 7.5 s; a page that size can stall `meow dump` for seconds to minutes. `<span>` does not trigger it,
  which is why the depth test uses it. Fixed upstream by servo/html5ever#811 (a nesting limit of 512, as browsers
  have; 64k `<div>` then take 135 ms), merged 2026-11-03 but not released yet: crates.io's newest is 0.40.1
  (2026-09-14). Other quadratic inputs stay open in servo/html5ever#812. | minor | review after M0 (#1) | open,
  upstream: bump html5ever and markup5ever_rcdom once the release after 0.40.1 ships; trees deeper than 512 are
  then reshaped, so recheck `deep_nesting_does_not_overflow_the_stack`
- ureq 3.6.0's `Body::charset()` only matches a lowercase, unquoted `charset=`: `Content-Type: text/html;
  Charset=iso-8859-2` yields `None`, so R22 falls through to the `<meta>` prescan, and `charset="utf-8"` keeps
  its quotes, which `meow-net` strips itself (`trim_matches` in `get`). Upstream fix: algesten/ureq#1250, open
  since 2026-12-09. | minor | review after M0 (#1) | open, upstream: once released, bump ureq and drop the
  `trim_matches`
- Published `boa_engine` 0.22.0 and `parley` 0.14.0 cannot share a dependency graph: `parley_engine` needs
  `icu_normalizer ^2.4.0` while `boa_engine 0.22.0` selects `~2.3.0`, so a crate depending on both fails
  `cargo generate-lockfile` (`failed to select a version for icu_normalizer`). Blitz (F003) and the assembled
  stack (F004) both build on Parley 0.14, so choosing Boa today means the DioxusLabs Boa git fork, an older
  Parley, or waiting for a Boa release on ICU4X 2.4. | major | review of #4 (lith's Claude), reproduced by the
  Orchestrator | resolved by D13 (rquickjs 0.15.0 chosen; Boa rejected for this conflict)
- `scripts/gate.sh --perf` is not portable across toolchains: on the M1 reviewer's laptop (nixpkgs rustc
  1.99.0, a different build) it reports `GATE fail tests=56/56 perf=regressed`, with `load/*` and
  `parse/small|medium` each at +17.7-19.4% (~+2.1 MiB) while `parse/large` passes (M1 review, issue #5, finding
  7). Those keys sit at process start-up RSS, which moves ~2 MiB with the toolchain build itself (the same
  code reads 11.9 MB on one build and 14.2 MB on nixpkgs rustc 1.99 — D10), not with M1 code. Amended R10
  (2026-12-10): `--perf` judges `parse/large` only; every other key stays measured and reported. The code fix
  is `scripts/perf_compare.py` (judge one key instead of all), carried by T32. | minor | M1 review, issue #5
  (finding 7) | fixed by the R10 amendment; code in T32
- Every failure on the Blitz window path is a panic, not a `Result` (F008 §5): no compositor is
  `create_default_event_loop`'s `unwrap` (`blitz-shell/src/lib.rs:66`), no adapter is
  `expect("Error creating DeviceHandle")` in `anyrender_vello`'s `resume`, and a compositor that goes away
  mid-run has no handling at all — a failed present is silently skipped (F008 §8). `meow-shell` catches the
  start-up cases it can (builds its own `EventLoop`, probes the adapter before any window exists — D17), but a
  panic *after* the window exists, or a compositor lost mid-run, has no `Result` to propagate; the bad-page
  corpus and D14's `catch_unwind`/child-process policy (M7) are where this is exercised and recorded. |
  major | F008 §5/§8, M1 review issue #5 | open; policy in D14/M7
- When the compositor dies mid-run, winit's own backend prints unprefixed lines to stderr before `meow-shell`'s
  error: killing weston under `--frames 1000000` gives `Io error: Broken pipe (os error 32)` twice, then
  `meow-shell: Exit Failure: 1`, exit 1. R28 is met (a named error, non-zero exit, no panic, no abort) but the
  output is noisier than the contract needs; suppressing winit's own stderr logging would mean a second hook on
  its `log`/`eprintln` path, which is not worth the coupling unless a caller parses our stderr. | minor |
  Orchestrator (T35 verification) | open, recorded
- **First load pays one fontconfig `FcFontMatch` per shaped block, and fontique 0.14.0 cannot cache it**: for a
  document that carries a `lang` attribute, `canonical_locale` (`fontique/src/fallback.rs:200-288`) lists only
  Arab/Beng/Deva/Ethi/Hani/Hebr/Tibt, so `FallbackMap::set_or_append` refuses the Latin+locale key, the
  single-slot `FallbackCache` (`collection/mod.rs:650`) stays pointed at the appended Han families, and every
  inline-layout construction re-queries the system. Measured (F009, T30): `medium.html` makes 1,910 calls and
  spends 500 of its 513 ms first resolve there; `large.html` 19,370 calls / 5.1 s; deleting the fixture's
  `lang="en"` drops the count to 2 and the first resolve to ~36 ms. Cost per call scales with installed fonts
  (~0.26 ms at 728, ~0.016 ms at 22). A shared/pre-built `FontContext` via `DocumentConfig.font_ctx` was tried and
  changes nothing, and no `meow-shell`-side fix exists. Upstream fix wanted: (i) key the fallback map on
  script+locale generally rather than only the listed scripts, and (ii) keep `Query::set_fallbacks` from leaving
  the one-slot cache pointing at the Han fallback. | major | T30 Developer (F009), Orchestrator re-run | open,
  upstream: this is M8's lever
- **`target/` on this machine is shared with other worktrees, so a stale test binary can fail the gate for no
  source reason.** T24's first `cargo test --workspace` failed 3/3 in `crates/meow-cli/tests/bench_pages.rs`
  (`dump … exit: 1`) although the same test passed in isolation and `meow dump <path>` worked by hand: the binary
  `target/debug/deps/bench_pages-*` had `CARGO_MANIFEST_DIR` baked in as a path inside a since-deleted git
  worktree under `/tmp` that shared this `target/`, so it read a fixture that is not here. ~16 such stale binaries
  were present. `cargo clean -p meow-cli -p meow-net -p
  meow-shell` cleared it and the suite then passed 75/75. A gate run taken before such a clean is untrustworthy,
  and the hazard returns whenever another worktree builds into this `target/`. The same hazard also breaks a branch
  that changes a *cross-crate* API: cargo's metadata hash for a workspace member does not include the worktree path,
  so two worktrees sharing this directory write the same rlib name and whichever built last wins — `hermes/downloads`
  (which adds `Loaded.content_type` in meow-net, `LoadError::Download` and `pub mod download` in meow-nav, and
  `Navigator::with_downloads` in meow-shell) failed `cargo test --workspace` and `cargo clippy --all-targets` with
  `E0432 no download in the root`, `E0599 no with_downloads` and `E0425 cannot find function`, because the linked
  `libmeow_nav-4fea79ddafb0f2cf.rlib` had `/home/eulfen/meowrust-wt-oc/crates/meow-nav` embedded in it: it came from
  the `hermes/mouse-nav` worktree, which has none of those items. `cargo clean -p meow-net -p meow-nav -p meow-shell`
  then a rebuild made both green; the source was never wrong (a build with only `meow-shell` cleaned just shifts the
  error to the next stale dependency). | minor | T24 Developer, confirmed
  by the Orchestrator's green `scripts/gate.sh --perf` afterwards; rlib case by the hermes/downloads task | environmental:
  use a per-worktree `CARGO_TARGET_DIR`, or `cargo clean -p …` (all workspace members that path-depend on an edited
  crate) when a test fails only inside the workspace run
- **R31's per-stage peak RSS is only separable for `parse`.** `style`, `text` and `layout` are computed inside one
  `resolve_at_time_origin` call in blitz-dom 0.3.0-beta.7, so the bench reports the same first-resolve peak for
  all three and only their wall times differ (the numbers stay honest; the RSS column does not separate them).
  Splitting it needs a blitz-dom API that does not exist at this version. | minor | T24 Developer (documented in
  `scripts/bench.sh` and docs/PROGRESS.md) | open, M8 may want it
- **`<img>` decodes PNG only.** meow-shell enabled just the `image` crate's `png` feature (D19), so jpeg, gif and
  webp images fail to decode and render as nothing. | minor | batch-2 review | fixed: D124 names all four
  features, pins the resolved decoders and closes the WebP `VP8L`/`VP8` declared-size gap; 2x2 JPEG/GIF/WebP
  fixtures now lay out at their natural size in `meow-shell/tests/image_formats.rs`. The GIF declared-size
  gap is closed too: `oversized_image` now walks the GIF blocks and holds a frame's own width and height to
  `MAX_IMAGE_PIXELS`, since a frame larger than the logical screen is decoded into a `frame.width *
  frame.height * 4` buffer (`image-0.25.10` `codecs/gif.rs:164-176`) with `Limits::no_limits`, so a tiny file
  could otherwise ask for gigabytes | minor | staging f616912 review | fixed in `meow-net`
- **The address bar is a title-bar entry mode, not a drawn field (D20).** Ctrl+L, type, Enter/Esc; no click-to-focus,
  caret movement or selection, and the typed text lives only in the window title. Ctrl+V and Shift+Insert paste the
  clipboard's first non-blank line at the end (control and bidi-override characters dropped, the entry capped at
  `MAX_ENTRY_BYTES`, 8 KiB); `UrlEntry::paste` is tested window-free, the clipboard read itself needs a window. The key paths are unit-tested
  but a real key press into the window is untested headless. It completes from history and bookmarks (D84) with one
  best match, shown in the title; there is no list to cycle through (no widget to draw it in), no frecency beyond
  recency, and the completion is never spliced into the text. | minor | M3 A2 | open
- **Navigation loaded on the UI thread.** A slow server froze the window up to the 30 s fetch timeout. | minor | M3 A2 |
  fixed in D94: every navigation fetches on a worker, the title shows a loading state and Esc stops it
  (`tests/loading.rs`: `a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`)
- **Navigation loads on the UI thread.** A slow server used to freeze the window up to the 30 s fetch timeout;
  D94 moved the fetch to a worker thread and Esc stops it, proved by `crates/meow-shell/tests/loading.rs`
  (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`,
  `a_stopped_history_move_leaves_the_position_where_it_was`). Still open: no drawn progress or cancel control.
  | minor | M3 A2 | fixed by D94; progress UI open
- **Links: `target` is the shell's, and only `_blank` on a link.** Blitz ignores `target`, so a press on a
  `target=_blank` link (or Enter on it) is caught before Blitz sees it and opens the link in a background tab, the
  Ctrl-click path; the page's click listeners on that link do not run, and a named target is in place. A form with
  `target=_blank` still submits in place: Blitz's `navigate_to` does not say which element asked. Keyboard scrolling
  yields only to a focused text field; wheel scrolling is blitz-shell's. A link click now goes through the same
  worker-backed navigation as the address bar (D94), so it no longer blocks the window. | minor | M4 | open
- **M5 (tabs, forms): form submits need http(s), and a few form rules are missing.** A form is sent only when its action
  resolves to http or https (GET with the query the shell builds, POST through `meow_net::post` with the jar, D44); a form
  on a `file://` page with a `file:` action GETs that file with its query (Blitz drops it, the shell queues it: `queue_file_form`,
  `tests/file_forms.rs`) and a POST to `file:` is refused with a page, PUT/DELETE are logged and dropped, and a POST that includes a file input sends
  no file part (multipart carries text fields only). The data set itself is the shell's (D70), so `<select>`, `<textarea>`,
  hidden inputs, a control that names the form with `form=` and the clicked submit control are sent, and a click on a
  `<label>` submits the form of the control the label stands for (D82); still missing are `<input type=image>`'s `.x`/`.y`,
  a submit control's default label as its value, and `<object>`. A control inside a disabled `<fieldset>`
  (outside its first legend) is not sent, and POST bodies (urlencoded and multipart) normalise line breaks to CRLF. blitz-dom tracks no `<select>` selectedness, so the `selected` attribute is what the shell
  reads.
  Tabs: no visible tab strip (title only), background tabs load on a worker like any navigation (D94), and a closed tab's document
  is simply dropped. The Ctrl/middle-click and tab swap paths run only in a real window and are not covered headless.
  | minor | M5 lane A |
  open
- JavaScript (M6, D25/D26) gaps: `XMLHttpRequest` is asynchronous and text-only (D125), no `IndexedDB`, no modules or `async`/`defer` ordering (every classic
  script runs in document order, before first paint); the DOM is `getElementById`, `querySelector(All)` (document and
  element), `createElement`, `createTextNode`, `title`, `body`/`head`/`documentElement`, and on nodes `parentNode`,
  `firstChild`/`lastChild`/`childNodes`/`children`, `nextSibling`/`previousSibling`, `textContent`, `innerHTML`, `id`,
  `className`, `classList`, `value` (text fields), `get/setAttribute`, `appendChild`, `removeChild`, `style.<prop> =`
  (set only), `insertBefore` and the ParentNode/ChildNode members `before`/`after`/`replaceWith`/`remove()`/`prepend`/`append`
  (D101, `meow-js/tests/dom_members.rs`), and `dataset` (D80, `compat_interfaces.rs`); no `removeAttribute`,
  `getComputedStyle` or `checked`, and no `select`.
  (set only), and `getComputedStyle` (D128: inline style, then the initial `display` and `visibility`, `""` for the rest, because no style pass has run while scripts do); no `insertBefore`/`removeAttribute`/`remove()`/`dataset`/`checked`, and no `select`.
  (set only); no `getComputedStyle`; `checked`, `defaultChecked`, `disabled`, a select's `value`/`selectedIndex`/`options` and an option's `selected`/`value` work (`tests/form_state.rs`, a script's change fires no event; a radio's exclusivity is within its form), `hasAttribute`/`removeAttribute` exist.
  (set only); `insertBefore` and `remove()` now exist, with `prepend`/`append`/`before`/`after`/`replaceWith`,
  `matches`/`closest`, `customElements` and stable node handles covered by `crates/meow-js/tests/dom_members.rs`,
  `crates/meow-js/tests/custom_elements.rs` and `crates/meow-js/tests/node_handles.rs`. Still absent:
  `removeAttribute`/`dataset`/`getComputedStyle` and `select`.
  Events: `click dblclick mousedown mouseup keydown keyup input focus blur change submit`, `DOMContentLoaded`, `load`;
  no capture phase (`capture` is treated as bubble), no `mousemove`/`mouseover`/`scroll`/`resize`/`wheel`, no touch,
  `change` only for text fields (on blur), `submit` is synthesized from a click on a submit button or Enter in a text
  field (nearest `<form>` ancestor; the `form=` attribute and implicit-submission blocking are ignored). Timers: a
  repeating timer is clamped to >= 4 ms and runs once per tick; a tick runs at most 100 callbacks; `requestAnimationFrame`
  is a 16 ms timer, not vsync. Only the active tab's timers run (a background tab's pause). `location.href = x`
  navigates through the same queue as a link, but not before the first paint (the provider is installed after
  `build_page`); `location.replace`, `location.reload` and `document.location` navigate through the same queue (D109,
  `crates/meow-shell/tests/js_events.rs`); `history` keeps this document's
  `pushState`/`replaceState` entries in the page with no navigation (a cross-origin URL is a `SecurityError`), and
  `back`/`forward`/`go` fire `popstate` within them but never leave the document; only `location` sees a pushed URL
  (`document.URL`, relative fetches and links keep the loaded address) and `go(0)` does nothing
  (`meow-js/tests/history_api.rs`); there is no `window.open`. Scripts added by script are not run.
  `build_page`); `location.replace`, `location.reload` and `document.location` navigate too (D109); there is no
  `history` or `window.open`. A `<script>` the page makes with `createElement` runs once it is in the document
  (inline at once, a `src` fetched on a thread through the parsed scripts' loader, then `load` or `error` on the
  element), at most `MAX_ADDED_SCRIPTS` (256) per page; one parsed by `innerHTML` never runs, as in a browser, and
  an inline one inserted with no text is dropped rather than run when text arrives later.
  `document.title = x` is ignored when the page has no `<title>`. A page with scripts costs one throwaway
  `BaseDocument::new` (system font scan) per load. A script, handler or timer callback that never returns is cut at
  2 s each, but the UI thread is blocked until then (everything runs synchronously on the event loop).
  Storage (D34) is `localStorage` (one JSON file per origin under the data directory, 5 MiB per origin, read
  when the document first touches it and written on every change) and `sessionStorage` (that document alone,
  never on disk); two live tabs of one origin are last-writer-wins, an opaque-origin page (the default document
  URL) shares one `null` store, and a file that does not parse is treated as empty. Since D118 a `file://` page
  owns `file://<path>` as its own origin instead of sharing one `file` store, and an escaped origin over 200
  bytes gets a hashed file name (`crates/meow-js/tests/storage_disk.rs`).
  | minor | M6 | open
- **`file://` pages no longer share one storage origin (D116), so any `localStorage` a local page saved under the old
  shared `file` origin is orphaned.** One-time loss, deliberate: per-file origins stop one local page (a downloaded
  attachment) reading another's storage. The old `file.json` stays on disk, read by nobody. | minor | staging f616912
  review | open, by design
- **(Fixed by D102 for scripts: the tree is measured again after scripts, timers and events; and by D107 inside the DOM natives.) Deeply nested *markup* is refused at parse time; a *script*-built deep DOM still overflowed the stack.**
  The 256 MiB worker stack (below) moved the abort from about 450 levels on an 8 MiB stack into the tens of
  thousands but not out of reach: re-measured by the batch 3 security review (S10) on that stack in a debug
  build, 20 000 nested `<div>` (about 100 KB of HTML) end in `has overflowed its stack`, SIGABRT, and 12 000
  complete but take 108 s. The recursion is per level and lives in blitz/stylo/parley, not in our code, so `meow_shell::build_page`
  now measures the tree the parser built — `depth::measure`, an iterative walk of the DOM right after the
  parse and before any style or layout pass — and replaces a page past `depth::MAX_DEPTH` (8192, between the
  two measurements with room on both sides) or `depth::MAX_NODES` (1 000 000) with a page naming the limit.
  Measuring instead of predicting is the fix for T2: three markup-only models in a row were bypassed by a
  pattern nobody had modelled, `<div/>`, then the table levels the parser inserts (R3), then active-formatting
  reconstruction (`<div><b>…</div>` repeated reopens every `<b>` the list still holds, 24 000 levels from
  300 KB of markup). The markup scan survives as the *early exit*: it still keeps the open-element stack,
  skips raw text, counts the `<tbody><tr>` a cell implies, stops at the first level past the cap, keeps the
  stack position of every open name so a matched or ignored end tag costs one lookup (R2) and the position of
  every open `<table>` so an end tag ignored behind one costs a comparison (T1), and it now also bounds the
  elements the parse can create — one per start tag plus one per element a formatting tag would reopen — so
  a reconstruction is refused *before* the parser spends the memory (the same input bounds to 40 504 504
  elements from 100 KB).
  Proof, and the reviewers' own probes: `cargo test -p meow-shell --test deep_pages` builds the 20 000-deep
  page on a 256 MiB thread, which aborted the test process (signal 6) before the cap and now passes in
  0.1 s; `--test depth_scan` holds `<div/>`, `<div></i>`, `<div></>`, `<div><xmp></div></xmp>`, `<b><div></b>`
  and 2 000 nested tables against the tree the parser builds, and scans 1 MiB in about 100 ms and 1 MiB of
  unmatched end tags in 13 ms; `--test depth_reconstruction` is T1 and T2 (`--ignored` for the end-to-end
  one: 4 × 8 000 formatting elements, which aborted the test process before the fix) and the walk test
  measures a 10 000-level tree; `--test depth_abort --ignored` refuses 20 000 self-closing divs and 4 096
  nested tables; `--test depth_html5lib` asserts `nesting_depth + 3 >= the built nesting depth` over all
  1 973 html5lib tree-construction cases (it skips when the gitignored `ref/wpt` clone is absent).
  Still open: the scan is a *model* of the parser, not a port of it, so an end tag that the parser's generic
  rule would stop at a special element other than a table is still honoured here (html5lib shows no such
  case, and over-counting implied end tags and foreign content is the safe direction). A *script*-built deep
  DOM is capped since D102/D107: `j5_2000_deep_js_nesting_does_not_crash` (`crates/meow-corpus/tests/js_corpus.rs`)
  is no longer `#[ignore]`d and `j5_8000…`/`j5_9000…` hold the limit from both sides; the markup cases are unchanged and still pass,
  since the cap is above their 5 000 levels (`cargo test -p meow-corpus -- --ignored known_issue`). | major |
  B2, S10, B3, N2, R2, R3 | markup: fixed 2026-12-10 with `tests/deep_pages.rs`, `tests/depth_scan.rs`,
  `tests/depth_html5lib.rs`; script-built DOM: fixed in D102 (`meow-shell/tests/script_depth.rs`) and D107
  (`meow-js/tests/tree_depth.rs`)
  case, and over-counting implied end tags and foreign content is the safe direction); a page whose *script*
  builds a deep DOM is now measured again after scripts, timers and events and refused at the same limit (D102),
  proved by `crates/meow-shell/tests/script_depth.rs` (`a_script_built_tree_is_held_to_the_markup_depth_limit`,
  `a_timer_built_tree_is_refused_before_the_next_style_pass`). `j5_2000_deep_js_nesting_does_not_crash`
  (`crates/meow-corpus/tests/js_corpus.rs`) is a stack probe, not the cap; the markup cases are unchanged and
  still pass, since the cap is above their 5 000 levels (`cargo test -p meow-corpus -- --ignored known_issue`).
  | major |
  B2, S10, B3, N2, R2, R3 | markup: fixed 2026-12-10 with `tests/deep_pages.rs`, `tests/depth_scan.rs`,
  `tests/depth_html5lib.rs`; script-built DOM: fixed by D102, guarded by `crates/meow-shell/tests/script_depth.rs`
- The M7 conformance runner (D28) measures the **tree**, not parse errors or quirks mode. Blitz ignores doctypes
  (`append_doctype_to_document` is a no-op), maps processing instructions to empty comments, parses with
  `scripting_enabled: false`, and does not expose quirks mode in the DOM, so all 694 doctype cases, 84 PI cases, the
  scripted cases and several foster-parenting cases are listed in `crates/meow-conformance/expected-failures.txt`
  with their reason. 812/1973 are expected failures; 1161/1973 pass (cause table: `cargo run -q -p meow-conformance -- --causes`; D31) and the step fails only on a change in either
  direction. Fragment cases use `innerHTML` on a synthetic context element rather than html5ever's native fragment
  parser, and one case with invalid UTF-8 in the `.dat` file differs by a U+FFFD. | minor | M7 conformance | open
- The conformance `.dat` files live in the gitignored `ref/wpt` clone (pinned at `0f9391c`); a checkout without it
  prints a `SKIP` line, and since D119 `scripts/gate.sh` fails on it unless `MEOW_ALLOW_SKIP=1`. The data is looked for in
  this checkout's `ref/`; set `MEOW_HTML5LIB_DIR` / `MEOW_HTML5LIB_TOKENIZER_DIR` to use it from elsewhere. | minor | M7
  conformance | data not vendored into git
- **A single `innerHTML` (or `setText`) call can still run for minutes inside Blitz, past the JS budget (J2, partly
  open).** The fix caps one call's *input* at 1 MiB and checks the deadline at every native's entry, but
  `set_inner_html` itself is superlinear in the elements it creates and a native call cannot be interrupted
  (QuickJS's handler only fires between JS instructions): `<b></b>` repeated 1k/2k/4k/8k/16k times took
  0.16/0.31/1.0/4.1/12.7 s in a debug build, so a 1 MiB input (~150 000 minimal elements) admits minutes of work in
  one call that the 2 s budget cannot cut. This also makes the node half of D32's DOM budget untestable end to end
  (creating 200 000 nodes needs either >2 s of JS-to-native calls or an `innerHTML` that parses for minutes), so it
  is unit-tested instead. A real bound needs a faster or parse-time-bounded parser in blitz-dom, or a refuse-by-estimate
  check before parsing oversized markup. **Since D66:** one `innerHTML` input is capped at 16 KiB (about 2 300
  minimal elements, 1-2 s in a debug build), so the minutes-long case is closed; `setText`/`setAttr` keep the 1 MiB cap and
  the same budget still cannot interrupt a native call. | minor | J2 review, js-budgets Developer | mitigated, blitz-dom's parser
- The observer constructors are present now (pages that constructed one at load used to abort the rest of their script),
  but they are deliberately partial. `MutationObserver` sees only changes made through the prelude's native-backed
  `appendChild`, `removeChild`, `insertBefore`, `setAttribute`, `textContent` and `innerHTML` methods; parser, layout and
  direct-native changes are invisible, and `attributeFilter`, `attributeOldValue` and `characterDataOldValue` are
  ignored. There is no native that removes an attribute, so
  `removeAttribute` clears its value to `""` instead of removing it. `IntersectionObserver` reads no layout and
  delivers one synthetic visible record per observed element (`isIntersecting: true`, `intersectionRatio: 1`);
  `ResizeObserver` never calls back on its own. Neither tracks real geometry, so a script cannot use them to react to
  an actual resize or scroll into view. | minor | js-observers | open, intentional stubs pinned by
  `crates/meow-js/tests/observers.rs`
- **A control that the markup marks `disabled` still takes focus**, so it stays in the Tab order (D61). Blitz stores
  `is_focussable` from `ElementData::flush_is_focussable`, which reads `disabled` through `attr_parsed::<bool>` — an
  empty attribute, which is what the parser writes for a bare `disabled`, does not parse as true. `tests/fixtures/focus.html`
  keeps such a field and `tests/tab_focus.rs` pins the order as it is, so the day Blitz reads it as false the tab-order
  test turns red and the expectation gets corrected rather than the bug spreading. | minor | D61, blitz-dom | open,
  blitz-dom's `flush_is_focussable`
- Text fields: Tab inside a `<textarea>` moves focus instead of typing a tab (D108), and the clipboard side of Ctrl+C/X/V
  is only exercised in a real window; the window-free tests cannot read it back. | minor | D108 | open, needs a
  clipboard-aware shell provider in the tests
- The S3 cookie fix rejects a `Set-Cookie` whose `Domain` is a public suffix when `send` sees the final response (F012). Two gaps remain: `Set-Cookie` on a redirect hop is stored by ureq before the final response, so a hop naming a public suffix is not removed here; and `site.rs:8` still uses the last-two-labels `same_site` heuristic, which treats `attacker.github.io` and `victim.github.io` as one site (no cookie for either can exist after S3, but sub-resource isolation still follows the heuristic). | minor | batch3 S3 review | open, needs a decision on manual redirects and a PSL-backed `registrable_domain`
- Space and Enter on a checkbox or radio that Tab focused do not toggle it: `interact::activate` (D61) follows links and
  clicks buttons only, and the checkbox click path Blitz has is reached by the pointer. | minor | D61 | open, needs a
  decision on what Space does to each control kind
- The S3 cookie fix rejects a `Set-Cookie` whose `Domain` is a public suffix when `send` sees the final response (F012). Two gaps were open: `Set-Cookie` on a redirect hop was stored by ureq before the final response, and `site.rs` used a last-two-labels `same_site` heuristic (`attacker.github.io` and `victim.github.io` one site). | minor | batch3 S3 review | fixed in D73: every agent has `max_redirects(0)` and `send` follows redirects itself, dropping a public-suffix cookie after each hop (`tests/redirect_proxy.rs` `s3_hop_a_redirect_cannot_toss_a_public_suffix_cookie`), and `site_key` is `psl::domain_str`'s registrable domain
