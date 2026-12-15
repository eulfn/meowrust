# Known issues

`- <issue> | <severity> | found by (role/task) | <status>`

- The plan asks for 2 Developers in parallel in M0, but `crates/meow-cli` path-depends on `crates/meow-net`,
  so T3 and T4 run in sequence. Parallel batching only pays off for tasks with no build edge between them.
  | minor | Orchestrator, Phase 0 | to confirm during M0, then fold into the WORKFLOW_LOG changes
- File inputs are inert: blitz-dom's `file-input` feature is off (D162), so `<input type=file>` opens no
  picker and never exposes a local path in its value; a POST that includes one sends no file part.
  | minor | audit-file-input-crash | open (by design)
- Decoded images now share a per-document pixel budget (D163): 128 Mpx / 512 MiB RGBA, charged from
  the declared header size. An image whose header gives no size keeps the old path, bounded by the
  body cap and the decoder's own limits. | minor | audit-image-budget | recorded
- JS error and console lines are cut to 4 KiB and only the newest 64 errors are kept (D166), so a page
  can still fill stderr with 64 bounded error lines from one burst; the old unbounded growth is gone.
  | minor | audit-js-error-log | open (bounded by design)
- The 10% perf tolerance in R10 is untested against the noise of this laptop. The first real regression check
  happens at M1; if it flaps, the fix is more repetitions, not a looser threshold. | minor | Orchestrator,
  Phase 0 | open
- `parse/medium` was flagged as too short to measure reliably. Moot for the gate now that `wall_ms` is not
  judged, but it still matters for M8's real performance work, where the answer is A/B inside one process
  rather than two independent runs. | minor | T8 | recorded for M8
- `meow dump` matches `<title>` by local name only, so an `<svg><title>` that appears earlier in the document
  would be reported as the page title. Nothing in `bench/pages/` does this. | minor | T4 | open, revisit when
  the DOM gets its own type in M2
- `docs/LICENSE` (since 74f1ac2) dual-licenses the project MIT OR Apache-2.0, but no `Cargo.toml` carries a
  `license` field, so `cargo metadata` and crates.io still see no licence; filling that in is
  02-audit-scripts-hygiene's job. | minor | T17 Researcher | open, `Cargo.toml` license field pending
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
- **The address bar is a title-bar entry mode, not a drawn field (D20).** Ctrl+L, type, Enter/Esc; no click-to-focus,
  caret movement or selection, and the typed text lives only in the window title. Ctrl+V and Shift+Insert paste the
  clipboard's first non-blank line at the end (control and bidi-override characters dropped, the entry capped at
  `MAX_ENTRY_BYTES`, 8 KiB); `UrlEntry::paste` is tested window-free, the clipboard read itself needs a window. The key paths are unit-tested
  but a real key press into the window is untested headless. It completes from history and bookmarks (D84) with one
  best match, shown in the title; there is no list to cycle through (no widget to draw it in), no frecency beyond
  recency, and the completion is never spliced into the text. | minor | M3 A2 | open
- **Navigation loads on the UI thread.** A slow server used to freeze the window up to the 30 s fetch timeout;
  D94 moved the fetch to a worker thread and Esc stops it, proved by `crates/meow-shell/tests/loading.rs`
  (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`,
  `a_stopped_history_move_leaves_the_position_where_it_was`). Still open: no drawn progress or cancel control.
  | minor | M3 A2 | fixed by D94; progress UI open
- **Links and forms: `target=_blank` — and any form target that names a window — opens a background tab.** Blitz ignores `target`, so a press on a
  `target=_blank` link (or Enter on it) sends the page's synthetic click first: its listeners run, and the
  background tab, the Ctrl-click path, is the navigation that click queues, so a listener calling
  `preventDefault` leaves the tab count alone. A link's named target still navigates in place. A form with
  `target=_blank` on the form (or `formtarget` on its submit control) takes the same path (D159): the shell carries
  the target on the queued submit, and the result's history starts in the new tab while this tab keeps its document.
  A form target that is not `_self` or `_top` does the same, because this browser has no named windows to reuse;
  `_self`, `_top` and an empty target submit in place. Keyboard scrolling
  yields only to a focused text field; wheel scrolling is blitz-shell's. A link click now goes through the same
  worker-backed navigation as the address bar (D94), so it no longer blocks the window. | minor | M4 | open
- **M5 (tabs, forms): form submits need http(s), and a few form rules are missing.** A form is sent only when its action
  resolves to http or https (GET with the query the shell builds, POST through `meow_net::post` with the jar, D44); a form
  on a `file://` page with a `file:` action GETs that file with its query (Blitz drops it, the shell queues it: `queue_file_form`,
  `tests/file_forms.rs`) and a POST to `file:` is refused with a page, PUT/DELETE are logged and dropped, and a POST that includes a file input sends
  no file part (multipart carries text fields only). The data set itself is the shell's (D70), so `<select>`, `<textarea>`,
  hidden inputs, a control that names the form with `form=`, the clicked submit control and a clicked `<input type=image>`'s
  coordinates are sent, and a click on a `<label>` submits the form of the control the label stands for (D82); still missing
  are a submit control's default label as its value, and `<object>`. A control inside a disabled `<fieldset>`
  (outside its first legend) is not sent, and POST bodies (urlencoded and multipart) normalise line breaks to CRLF. blitz-dom tracks no `<select>` selectedness, so the `selected` attribute is what the shell
  reads.
  Tabs: no visible tab strip (title only), background tabs load on a worker like any navigation (D94), and a closed tab's document
  is simply dropped. The Ctrl/middle-click and tab swap paths run only in a real window and are not covered headless.
  | minor | M5 lane A |
  open
- JavaScript (M6, D25/D26) gaps: `TextDecoder` is utf-8 only, `structuredClone` copies plain data (no
  `Blob`/`File`/`ImageData`/transfer), `FormData` holds strings only and reads a form by its markup
  (`checked`/`selected` attributes, no files; `fetch`, `sendBeacon` and XHR send a `FormData` body as
  `application/x-www-form-urlencoded`, so a multipart-only endpoint sees no fields until File/Blob
  support brings multipart);
  `XMLHttpRequest` is asynchronous and text-only (D125), no `IndexedDB`, no
  modules; classic scripts honour `async` and `defer` (D185), and every parsed script still runs before the
  first paint. The DOM matches `prelude.js` today: the document has
  `getElementById`, `querySelector`/`querySelectorAll`, `getElementsByTagName`/`getElementsByClassName`,
  `getElementsByName`, `createElement`, `createTextNode`, `body`/`head`/`documentElement`, `title`,
  `scripts`/`currentScript`, `links`/`anchors`/`images`, `readyState`, `hidden`, `fonts`, `hasFocus`,
  `characterSet`/`contentType` (the response's encoding label, uppercased, and MIME type),
  `activeElement` (the focused element, else the body),
  `createEvent` and `location` (`cookie` is the stub its own entry
  describes; `referrer` is the initiating page's URL, empty for a typed address, a bookmark, a history
  move or a restored tab); a node has `parentNode`/`parentElement`, `childNodes`/`children`, `firstChild`/`lastChild`,
  `firstElementChild`/`lastElementChild`, `nextSibling`/`previousSibling`/`nextElementSibling`/
  `previousElementSibling`, `nodeType`/`nodeName`/`tagName`, `textContent`/`innerText`/`innerHTML`, `cloneNode`
  (a deep clone copies the children in document order, and a cloned `<script>` never runs), and
  `data`/`nodeValue` on text nodes; an element has `id`, `className`, `classList`, `style` (property reads and
  writes, `setProperty`, `removeProperty`, `getPropertyValue`, `cssText`), `dataset`, `getAttribute`/
  `setAttribute`/`hasAttribute`/`removeAttribute`/`getAttributeNames`, `appendChild`/`insertBefore`/
  `removeChild`, `prepend`/`append`/`before`/`after`/`replaceWith`/`remove()`, `matches`/`closest`,
  `insertAdjacentHTML`, `focus`/`blur` (blitz's own focus state: a `disabled` control and a detached
  node are refused), and URL-valued `href`/`src` on the tags that have them; `scrollIntoView` puts
  the element's top at the viewport top (or, with `false`/`{block: "end"}`, its bottom at the bottom;
  `behavior: "smooth"` scrolls at once, and a `display:none` element does nothing); form state is `value` (input,
  textarea, select, option), `checked`/`defaultChecked`/`disabled`, and a select's `options`/`selectedOptions`/
  `selectedIndex` with an option's `selected`/`value` (`form_state.rs`; a change by script fires no event and a
  radio is exclusive within its form); globally there is `getComputedStyle` (D128: the inline style, then the
  initial `display`/`visibility`, `""` for the rest, because no style pass has run while scripts do),
  `getSelection` (D49: `toString` reads the text Ctrl+C copies, `rangeCount`/`isCollapsed` count the
  selection's ranges without building it — a selection made only of inline boxes is still a range — and
  `removeAllRanges` clears it; no `anchorNode`/`focusNode`/`getRangeAt`) and
  `customElements` (D100; the class constructor never runs, only `connectedCallback`), and the `HTMLElement`/
  `HTMLLinkElement`/`HTMLScriptElement` interfaces exist for `instanceof`. `DOMParser` parses `text/html`
  into a fragment-backed object whose `documentElement` is its body (no `head`, `createElement` or
  `importNode`), and one parse is held to the same 16 KiB `innerHTML` cap, so a whole fetched page
  cannot be parsed through it. Absent: `document.write`, `outerHTML` and a rendered shadow tree —
  `attachShadow`/`shadowRoot` exist so a component's `connectedCallback` runs and can fill its root,
  but nothing in that root is styled or laid out. blitz-dom's selected-text read stays
  quadratic in one hostile shape: it scans every inline box of a root for each object-replacement
  character the selection covers, inside one native call the script deadline cannot interrupt, so one
  `toString()` or Ctrl+C over a big page with many inline boxes pays it; `rangeCount`/`isCollapsed` no
  longer reach that path.
  Events: `click dblclick mousedown mouseup keydown keyup input focus blur change submit`, `DOMContentLoaded`, `load`,
  `beforeunload`, `unload`, `message`; `CustomEvent` carries `detail`, and `window.postMessage(data, targetOrigin)` delivers a `MessageEvent`
  (`data`, the page's own `origin`, the window as `source`) on a zero-delay timer, dropping a foreign `targetOrigin`
  silently. There is no capture phase (`capture` is treated as bubble), no `mousemove`/`mouseover`/`resize`/`wheel`, no touch,
  `change` only for text fields (on blur), `submit` is synthesized from a click on a submit button or Enter in a text
  field (nearest `<form>` ancestor; the `form=` attribute and implicit-submission blocking are ignored). `scroll` fires once
  per viewport move through the shell's own scroll (a key, Home/End, a restored offset), at the document and window with
  `scrollY`; the wheel path is blitz-shell's and fires none. Timers: a
  repeating timer is clamped to >= 4 ms and runs once per tick; a tick runs at most 100 callbacks; `requestAnimationFrame`
  is a 16 ms timer, not vsync. Only the active tab's timers run (a background tab's pause), and a hidden tab
  earns no idle refill of its JS budget at all (FR4/D129): whatever is still delivered to it — a settling
  `fetch()`, an event — runs only while its page budget has time left, and once the 5 s is spent nothing in
  it runs until the tab is shown, when it earns the visible rate again; a `setInterval` in a hidden tab
  therefore stops. `location.href = x`
  navigates through the same queue as a link, including from a script that runs while the page loads: the
  request waits with the page until the window's queue is installed (D201). `location.replace`, `location.reload`
  and `document.location` take the same queue (D109, `crates/meow-shell/tests/js_events.rs`), and a
  `location.replace` takes the current history entry's place instead of adding one — it is also what a load-time
  script uses to redirect without leaving its own page in history. `history` keeps this document's
  `pushState`/`replaceState` entries in the page with no navigation (a cross-origin URL is a `SecurityError`), and
  `back`/`forward`/`go` fire `popstate` within them but never leave the document; only `location` and a
  relative `fetch` input see a pushed URL (`document.URL` and links keep the loaded address) and `go(0)` does nothing
  (`meow-js/tests/history_api.rs`); there is no `window.open`.
  A `<script>` the page makes with `createElement` runs once it is in the document
  (inline at once, a `src` fetched on a thread through the parsed scripts' loader, then `load` or `error` on the
  element), at most `MAX_ADDED_SCRIPTS` (256) per page; one parsed by `innerHTML` never runs, as in a browser, and
  an inline one inserted with no text is dropped rather than run when text arrives later.
  `document.title = x` writes the document's `<title>`, creating one in `<head>` when the page has none. A page
  with scripts costs one throwaway `BaseDocument::new` (system font scan) per load. A script, handler or timer
  callback that never returns is cut at 2 s each, but the UI thread is blocked until then (everything runs
  synchronously on the event loop).
  Storage (D34) is `localStorage` (one JSON file per origin under the data directory, 5 MiB per origin, read
  when the document first touches it; writes are batched per second from a Rust-owned map, D181; a
  batched merge that would pass the origin or all-origin cap drops that key and logs it) and
  `sessionStorage` (that document alone,
  never on disk); two live tabs of one origin keep each other's keys, since each write merges per key, and only a key
  both tabs write is last-writer-wins; a document with an opaque origin (`about:`,
  `blob:`, or one built with no address of its own) keeps a store of its own in memory — never shared with
  another document and never written — and a file that does not parse is treated as empty. Since D118 a `file://` page
  owns `file://<path>` as its own origin instead of sharing one `file` store, and an escaped origin over 200
  bytes gets a hashed file name (`crates/meow-js/tests/storage_disk.rs`).
  | minor | M6 | open
- **`file://` pages no longer share one storage origin (D116), so any `localStorage` a local page saved under the old
  shared `file` origin is orphaned.** One-time loss, deliberate: per-file origins stop one local page (a downloaded
  attachment) reading another's storage. The old `file.json` stays on disk, read by nobody. | minor | staging f616912
  review | open, by design
- **Local pages lost the old shared `file` localStorage (D118), so what a `file://` page stored before that
  change is no longer read.** Since D118 a `file://` page's origin is `file://<path>`, so each local page has its
  own store and the old shared `file` store is neither read nor migrated. Data loss, deliberate: the shared store
  let one local page read (and overwrite) another's data, and the browser refuses that over keeping a one-time
  orphan. The old store file stays in the data directory under origin `file` and can be read or copied by hand.
  | data loss | D118 | open, deliberate; the old `file` store is not migrated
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
  one call that the 2 s budget cannot cut. A real bound needs a faster or parse-time-bounded parser in blitz-dom, or a
  refuse-by-estimate check before parsing oversized markup. **Since D66:** one `innerHTML` input is capped at 16 KiB
  (about 2 300 minimal elements, 1-2 s in a debug build), so the minutes-long case is closed for minimal markup;
  active-formatting reconstruction still turns that 16 KiB into several hundred thousand elements — about 600 000 at
  the size that motivated D200 — and one such call is seconds past the 2 s budget. **Since D200:** a spent node
  budget refuses `innerHTML` before the parse and a call that goes over removes its own nodes, so the repeated-parse
  case is closed, but one reconstruction call itself still cannot be interrupted. `setText`/`setAttr` keep the 1 MiB
  cap and the same budget still cannot interrupt a native call. | minor | J2 review, js-budgets Developer | mitigated,
  blitz-dom's parser
- The observer constructors are present now (pages that constructed one at load used to abort the rest of their script),
  but they are deliberately partial. `MutationObserver` sees only changes made through the prelude's native-backed
  `appendChild`, `removeChild`, `insertBefore`, `setAttribute`, `removeAttribute`, `textContent` and `innerHTML`
  methods; parser, layout and direct-native changes are invisible, and `attributeFilter`,
  `attributeOldValue` and `characterDataOldValue` are ignored. `removeAttribute` calls the `delAttr`
  native and reports the removal as an `attributes` record. `IntersectionObserver` reads no layout and
  delivers one synthetic visible record per observed element (`isIntersecting: true`, `intersectionRatio: 1`);
  `ResizeObserver` never calls back on its own. Neither tracks real geometry, so a script cannot use them to react to
  an actual resize or scroll into view. | minor | js-observers | open, intentional stubs pinned by
  `crates/meow-js/tests/observers.rs`
- **Blitz's `is_focussable` reads `disabled` through `attr_parsed::<bool>`**, which the bare attribute the parser writes
  for `<input disabled>` does not satisfy (D61). The Tab order no longer trusts it: `interact::focusables` drops any node
  carrying the `disabled` attribute before it asks, so a disabled field or button is skipped in both directions, and
  `tests/tab_focus.rs` pins that with `tests/fixtures/focus.html` (the enabled twin with the same markup still focuses).
  Blitz's own focus APIs (`focus_next_node`/`focus_prev_node`) still see such a control as focusable; the shell does not
  call them. | minor | D61, blitz-dom | open upstream, fixed in the shell's walk
- Text fields: Tab inside a `<textarea>` moves focus instead of typing a tab (D108), and the clipboard side of Ctrl+C/X/V
  is only exercised in a real window; the window-free tests cannot read it back. | minor | D108 | open, needs a
  clipboard-aware shell provider in the tests
- The S3 cookie fix rejects a `Set-Cookie` whose `Domain` is a public suffix when `send` sees the final response (F012). One gap remains: `Set-Cookie` on a redirect hop is stored by ureq before the final response, so a hop naming a public suffix is not removed here. | minor | batch3 S3 review | open, needs a decision on manual redirects and on checking every hop
- Content-Security-Policy (`script-src`, falling back to `default-src`) is enforced for `<script>` elements
  only, and fails open in ways chosen for compatibility: a list naming only hashes or other tokens this build
  cannot judge restricts nothing, `*.example.com` also matches `example.com`, a
  `<meta http-equiv="Content-Security-Policy">` policy is
  read and intersected with the header before the first script (D184), and a
  handler assigned from script (`el.onclick = fn`) is not treated as inline script while an `on…=` attribute is
  (it needs `'unsafe-inline'`). `'strict-dynamic'` ignores host, scheme, `'self'` and `'unsafe-inline'`
  (D163) and admits a script the page's own script adds, without its own nonce (CSP3,
  `allows_added_external`); a parser-inserted script still needs the nonce, and hash sources are never
  verified. `Content-Security-Policy-Report-Only`
  is ignored, as browsers ignore its
  enforcing half. Nothing else — sub-resources other than scripts, styles, frames — is held to the policy, so
  CSP here is not a security boundary yet. | minor | hermes/followups-6079b2b (S13 review 3), hermes/audit-csp-parse (D159) | open, one line
  each until a task closes them
- The cookie-overwrite fix (D159) restores the cookie a `Domain=` header replaced only when it can name
  that cookie's key: a host-only cookie and a `Domain=` cookie of the same name over the site's own host
  cannot both be held by `cookie_store`, so the host-only one cannot always be put back. ureq's
  own store drops `HttpOnly` and `SameSite` when it files a response cookie; `Secure` and `SameSite` are
  re-filed (D159, D167) so the Secure rule and the cross-site Strict withholding have the flag to read, and
  `HttpOnly` is not, since nothing reads it. | minor | hermes/audit-cookie-overwrite (D159) | open, one line
  until `cookie_store` keys on the host-only flag
- No certificate revocation is checked: rustls-webpki verifies the chain against the bundled roots and stops
  there, so no OCSP or CRL is consulted for a server or its chain, and a certificate revoked after it was
  issued keeps being accepted until the root list moves (D166). Local CAs are refused for the same reason —
  the certificate interstitial (D81) is the only way past a failure. | minor | audit-root-store | open,
  recorded in D166; `rustls-platform-verifier` and any revocation check are separate decisions
- The cross-site `SameSite=Strict` withholding (D167) names every cookie the jar would send (D184
  probes each directory of the request path). The jar lock cannot be held across `call()`, so the hop
  removes the Strict cookies, sends, and puts them back; a same-site request that overlaps that window
  on another thread could miss the Strict cookie. `SameSite=Lax` and `SameSite=None` are sent on every
  top-level navigation, as a browser sends `Lax` for a top-level GET. A move (Back/Forward) lands with
  no initiator, so a reload of that entry sends the Strict cookies even when the entry was first
  reached cross-site. | minor |
  hermes/audit-samesite-strict (D167) | open, one line until the jar scopes cookies to a request
- A cookie filed under a directory this request's path does not name is not in the pre-request snapshot, so a host-only `SameSite=Strict` cookie there is not withheld on a cross-site hop, and a `Domain=` cookie from this host would not have it restored. The old scan had the same hole for a cookie no other cookie named; the snapshot now probes only the request's default paths and a cookie's own `Path`, so the hole is explicit and the scan is bounded (033ffbc review 2). | minor | hermes/cookie-snapshot-cost | open, by design
- A download over 32 MiB was refused like a page, and any download was held in memory whole: `download.rs`
  took its bytes from `meow_net::load_document`, whose body cap is `MAX_BODY_BYTES` (32 MiB, counted after gzip
  decoding), and `download::save` wrote the one in-memory `bytes` slice. A download now streams from
  `meow_net::document_download_from` into the temporary file `download::save_stream` writes beside the target
  and renames into place, so its cap is `MAX_DOWNLOAD_BYTES` (256 MiB), no body is held in memory, and the
  request runs without the agent's 30 s `timeout_global` under `DOWNLOAD_BODY_TIMEOUT` (D213).
  | minor | audit-download | fixed 2026-12-14
- A cookie filed under a directory this request's path does not name is not in the pre-request snapshot, so a host-only `SameSite=Strict` cookie there is not withheld on a cross-site hop, and a `Domain=` cookie from this host would not have it restored. The old scan had the same hole for a cookie no other cookie named; the snapshot now probes only the request's default paths and a cookie's own `Path`, so the hole is explicit and the scan is bounded (033ffbc review 2), and since D209 it walks the jar's own acceptance order rather than every cookie — so a cookie another thread files into the shared jar between that order and the jar read is not in the snapshot either. | minor | hermes/cookie-snapshot-cost | open, by design
- A download over 32 MiB cannot be saved, and a download of any size is held in memory whole: `download.rs`
  takes its bytes from `meow_net::load_document`, whose body cap is `MAX_BODY_BYTES` (32 MiB, counted after gzip
  decoding), and `download::save` writes the one in-memory `bytes` slice. Saving a larger file needs a streaming
  fetch-to-file path. | minor | audit-download | open, needs streaming fetch-to-file
- `document.cookie` is a stub: the prelude's getter always returns `""` and its setter drops the write, so a
  page's cookie-based login (double-submit CSRF), consent banner or session check reads an empty jar and can
  never set one. A parked task covers it (`held/lith-03-document-cookie`). | minor | audit-document-cookie |
  open, parked
- A cross-site form POST sends no cookie at all (D60), the plain equivalent of the Lax default browsers
  apply, so a login flow that needs one *on that POST* — an OIDC `state` or correlation cookie filed
  `SameSite=None`, a SAML relay state — was not served: the response's `Set-Cookie` is kept (D177), and
  the POST now carries the destination's `SameSite=None` cookies and only those (D193), so `Lax` and
  `Strict` still stay behind and a site that files `None` without a CSRF token is exposed to login CSRF
  as in any browser. | minor | hermes/cross-site-post-cookies | fixed 2026-12-14 in D193
