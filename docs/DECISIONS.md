# Decisions

## Earlier decisions

- D1: One Cargo workspace, crates in `crates/*`, edition 2024
- D2: `scripts/gate.sh` is the only definition of done
- D3: Peak RSS measured with `python3 resource.getrusage`, not `/usr/bin/time -v`
- D4: Fetch with ureq 3.6.0 (decided in T2)
- D5: Parse with html5ever plus markup5ever_rcdom
- D6: Hand-rolled argv parsing in M0, no `clap`
- D7: The offline proof is a network namespace, not a proxy setting
- D8: Reference source lives in `ref/`, gitignored
- D9: Decode with `encoding_rs` 0.8.44 before html5ever sees the bytes
- D10: The `fetch` bench stage is renamed `load`, and only `parse/large` judges memory
- D11: A fetched body is capped at `MAX_BODY_BYTES` = 32 MiB, and the cap error names the URL
- D12: Build on Blitz — the stack for everything after M0
- D13: JavaScript engine — rquickjs 0.15.0
- D14: Conformance targets — the WPT tree-construction `.dat` runner, not `wpt run`
- D15: Fetch and decode with `meow-net`, not `blitz-net`
- D16: The first milestone after M1 opens a window (M2), before any styling work
- D17: the window path's pins and its failure contract (M2)
- D18: the Blitz feature set — `default` plus `floats` and `complex-scripts` (amends D12/R27)
- D19: `image` 0.25 with only the `png` feature in meow-shell
- D20: the address bar is a title-bar entry mode (Ctrl+L), not a drawn field (M3 A2)
- D21: meow-nav depends on `url` 2.5.9
- D22: meow-nav depends on `ureq` 3.6.0 (the version meow-net pins)
- D23: link clicks are queued by a `NavigationProvider` and loaded on the event loop (M4)
- D24: tabs are Navigators whose documents are swapped in and out of the one View (M5)
- D25: meow-js — rquickjs host, a thin DOM over blitz-dom node ids (M6)
- D26: fontique 0.14.0 is vendored with a 6-line fallback-cache fix (R33, F009)
- D27: events and timers — the engine outlives the scripts, `PageDoc` feeds it from Blitz's own dispatch (M6 part 2)
- D28: conformance is an in-process `.dat` runner over `blitz_html::HtmlDocument` (M7, F006)
- D29: page text printed to stderr is escaped, so a page's `console.*` cannot drive the terminal
- D31: conformance 1157 -> 1161: four runner faults fixed, the other 812 are in blitz-html/html5ever (M7)
- D32: a native call checks the document deadline, and each document has a DOM budget (M6 review J2/J3)
- D33: hostile-script probes J1-J5 run as child-process corpus cases (M6/M7)
- D34: `window.localStorage` and `window.sessionStorage` (M6)
- D30: cookies are one in-memory jar, first-party only (alpha)
- D35: the CSS layout smoke set is 60 hand-derived boxes; an unlisted failure is a regression (M7)
- D36: bookmarks and visits are TSV files under $XDG_DATA_HOME, listed by generated internal pages
- D37: docs/ARCHITECTURE.md is checked against the code, and says where each boundary is enforced
- D38: the mouse side buttons are Back/Forward, Alt+Home is the start page, F5 reloads, Escape is inert
- D39: a release is one tarball built by `scripts/release.sh`, and the user installs it without root
- D41: Ctrl+= / Ctrl+- / Ctrl+0 zoom the page, and the zoom belongs to the tab
- D42: typed text that is not a URL is a web search (DuckDuckGo's HTML page)
- D40: an in-memory HTTP cache, 64 MiB, least recently used, for GETs on the shared agent
- D43: M8 order of work, from the first measurement after the fontique fix (F010)
- D44: one renderer for every error page, in `meow-nav`
- D46: an image or a text response gets a page this browser generates (M6)
- D45: a top-level response that is not a page is saved as a download (M5/M6)
- D47: a page's `fetch()` runs on its own thread and settles on the event loop
- D48: a form POST goes through `meow_net::post`, and its history entry never re-sends it
- D51: the html5lib tokenizer suite runs through html5ever's own tokenizer, offline, with its own count
- D52: every request says what this build is and what it can use
- D49: text selection is blitz-dom's, the clipboard is winit's, and only select-all is ours
- D50: a new tab and a launch without a target show a generated start page
- D56: (the same decision as D52, recorded twice by a merge — this number is kept only to say so)
- D53: page title cleaning and meta refresh live in meow-nav as pure functions
- D54: a panic writes one crash report with the backtrace and every tab's URL, and prints its path
- D55: alpha is defined by docs/ALPHA.md, and a status line needs a file or a test behind it
- D57: Ctrl+Shift+S paints the frame through the window's own painter and writes a PNG
- D58: the gate's test count includes the vendored fontique run and names the ignored tests
- D59: the compatibility survey is a script outside the gate, and it goes before the next round of page fixes
- D60: a cross-site form POST carries no cookies and names the submitting document (S4)
- D61: Tab walks the page's focusable elements, and Enter or Space activates them
- D64: markup deeper than 8192 levels is refused at parse time instead of aborting the window (S10)
- D62: a download is the user's, never a page's, and never a history entry
- D65: an https document does not load http sub-resources (S5)
- D63: a 4xx/5xx HTML body is the page; only transport and non-HTML errors stay errors
- D68: cookies may never be scoped to a public suffix
- D66: the page JS budget counts time spent in JS; `innerHTML` input is capped at 16 KiB; over-budget node charges stick
- D69: A bounded wait on a process-wide in-flight count before the shell exits (F011 failure 1)
- D67: the desktop colour scheme is honoured, and Ctrl+Shift+D flips it
- D70: a form submit sends the data set the shell walks, not the entry list blitz-dom builds
- D71: the address bar and the history stack have properties, and the properties were shown to bite
- D72: a title is rewritten only when it is a whole element, and its end tag is searched for after its `>`
- D73: redirects are followed by hand, so each hop re-checks the jar, mixed content and the fetch origin; a site is its registrable domain from the PSL
- D74: the initiator travels on the navigation request, a meta refresh is the page's, and a refused download is not history
- D75: localStorage is capped in total across origins, each file names its origin, and a save is atomic
- D76: the depth scan keeps the markup's open elements, so `/>`, unmatched end tags and raw text cannot hide nesting — and it is linear in the page
- D77: the prelude has `self` and a browser-shaped `navigator`, and `navigator.userAgent` is the wire's UA
- D78: the crash hook's guard is documented as it is, the panic trigger is debug-only, and the code cites the entries that decided what it claims
- D79: a public-suffix cookie is dropped by naming it the way the jar stored it
- D80: a read-watch names the members a page misses, the survey's list is implemented, and the DOM interfaces exist
- D81: a certificate failure is the one error page the user may overrule — for that host, and for this run only
- D82: a response that came through a redirect is not stored in the HTTP cache
- D83: a storage file is counted by its block, its total is checked in UTF-8 bytes, a failed save rolls back, and it is named by its origin
- D84: the dark-mode probe is bounded, a label submits its control's form, and the proxy test's `unsafe` is recorded
- D85: the compat survey runs twice — a release build for what a user sees, a debug build with the read-watch for what a page wanted
- D86: the open tabs' URLs are saved atomically on change and reopened when a launch has no target
- D87: the address bar shows one completion from history and bookmarks, and Enter loads what it shows
- D88: the depth scan stops at the cap, counts a name per lookup, and counts the levels a table inserts
- D89: one note per upstream bug we carry — a reproduction, the numbers, our workaround and an issue text — and nothing filed
- D90: `URL`, `URLSearchParams` and `matchMedia` wrap the loader's own parser, and `createElement` takes the DOM's element names
- D91: a page's external scripts are fetched six at a time, then run in document order
- D92: Enter takes a completion only on a prefix of what was typed, from an address the user typed or bookmarked
- D93: the depth guard measures the parsed tree, and the scan is only the early exit in front of it
- D94: a navigation fetches on a worker thread, so a slow server cannot freeze the window; Esc stops it
- D95: the small batch-6 findings — a linear form snapshot, a bounded history file, text for non-HTML types, and findings cited instead of decision numbers
- D96: a restored tab is shown by its Content-Type, and the session opens after the window (batch-6 T3)
- D97: page build is fuzzed, and Ctrl+F survives a document with no root element
- D98: the typed mark travels with its load, and the depth scan models implied sibling end tags (U1, U3)
- D99: a settings file: search engine, home page, zoom and colour scheme
- D100: a minimal `customElements` in the JS prelude
- D101: ParentNode/ChildNode members and `matches`/`closest` in the JS prelude
- D102: a script-built deep DOM is refused, and an unclean exit stops the session restore (F1)
- D103: a navigation request carries its source document, and a stale one is dropped (F2)
- D104: the startup target and restored tabs live at their final URL, not the address asked for (F3)
- D105: request caps — eight sub-resources, sixteen `fetch()`es, and no image over 4096 x 4096 pixels (F4)
- D106: mixed content is checked before the HTTP cache is asked (F5)
- D107: the depth limit is enforced inside the DOM natives (P2-1)
- D108: `parse_http_date` range-checks every field before it calculates (P2-2)
- D109: forms are read after the page's listeners ran, and `location` is assignable (P2-4, P2-5)
- D111: batch-7 follow-ups: U2 (end tags that make elements), T7, U8, N4; the rest recorded as not done
- D112: the help page is generated from the key table, and a test feeds every row back through `key_action`
- D113: URL-valued members read back as resolved strings — `link.href`, `a.href`, `img.src`, `document.scripts`
- D114: the HTTP cache is keyed by top-level site, and a 304 without its entry repeats the request (P2-13, P2-14)
- D115: Esc keeps a download from being saved, and a save is written under a temporary name first (FR5, FR9)

The full text of D1-D115 is kept verbatim in docs/archive/DECISIONS-D1-D115.md.

## D116: the refusal page a timer or event swaps in keeps the page's config and viewport (P2-12)

Why: the pass-2 review's P2-12. `PageDoc::refuse_if_too_deep` (the swap after a timer, a settled `fetch()` or an event, D102)
built the refusal document with `DocumentConfig::default()`: no base URL, no net or shell provider, no parser provider, and a default
viewport. The shell sets the zoom and colour scheme only when a document is swapped into the window, not when a page swaps its own
document, so the refusal page showed at 100% zoom, the default scheme and size until the next navigation.

How: `lib.rs::page_config` is the one place a page's `DocumentConfig` is made, and `build_page` gives the `PageDoc` a closure that
makes it again (`PageDoc::with_config`), over the same base and shell. The swap uses that config and carries the old document's
`Viewport` over (`set_viewport`). A `PageDoc` built by hand (a test) has no closure and falls back to the default config.
Not covered: the refusal document still gets a new document id (D102).

Test: `the_refusal_a_timer_causes_keeps_the_pages_base_and_viewport` in `tests/script_depth.rs`, written before the change.
D101 and D105 to D114 are held by other branches, so this is D115.

## D117: the page's JS budget refills while the page is idle (FR4)

Why: `PAGE_BUDGET` (5 s) was JS time for the whole life of a page, spent and never returned, so a page that had used it stopped
answering events and timers for good. A long-lived application hits that in ordinary use.

How: `Js` remembers when its last call into JS ended (`last`), and `reset_budget` gives back `PAGE_REFILL` (0.25) of the idle
time since then, to the most the page has spent. The budget is now a burst of 5 s that comes back at a quarter of a second of
JS per idle second. Runaway scripts stay bounded: one call is still capped at `SCRIPT_BUDGET` (2 s), scripts that run back to
back earn nothing between calls and hit the same 5 s cap (the existing `a_page_gets_at_most_five_seconds_of_script_time_in_total`
is unchanged), and a page that never idles is held to the burst. A page that is busy 20% of the time or less is never throttled;
one that spins in every timer tick runs at a quarter of the CPU, which is what the old rule killed it for.

Test: `idle_time_gives_a_spent_page_budget_back` (a unit test, setting `spent` and `last` directly), written before the change
and not run (no cargo on this machine). D113 and D114 are on staging; D115, D116 are held by other branches, so this is D117.
## D119: the conformance data is found relative to the checkout, and the gate fails on a skip (P2-6)

Why: the pass-2 review's P2-6. `DEFAULT_DIR` of both suites was `/home/eulfen/meowrust/ref/...`, so on any other machine without
the two environment variables both suites printed `SKIP CONFORMANCE`, `gate.sh` accepted that line, and the test and the unit tests
returned early and counted as passes: a `GATE ok` proved nothing about either suite.

How: both defaults are `concat!(env!("CARGO_MANIFEST_DIR"), "/../../ref/...")`, this checkout's gitignored `ref/`, so a machine
that clones `ref/` next to the sources needs no variable. `scripts/gate.sh` now fails the conformance step when the log has a
`SKIP CONFORMANCE` line, naming the line and the three ways out (clone `ref/`, set the two directory variables, or
`MEOW_ALLOW_SKIP=1`); with `MEOW_ALLOW_SKIP=1` it prints `GATE note: conformance skipped (MEOW_ALLOW_SKIP=1)` before `GATE ok`.
The review asked for the SKIP in the `GATE ok` line itself; that line's format is parsed (`workflow_selftest.sh`), so the note is the
line before it. A git worktree has no `ref/` of its own (it is gitignored), so `gate.sh` points both variables at the main checkout's `ref/`
when the worktree has none and the caller set neither; with no `ref/` anywhere it fails, unless `MEOW_ALLOW_SKIP=1`.

Not changed: the cargo tests still return early when the data is absent (the gate's own step is the check, and a
`cargo test` on a machine without `ref/` stays usable). Test: `the_default_data_paths_are_relative_to_this_checkout` in
`meow-conformance/tests/conformance.rs`; written before the change and not run (no cargo on this machine). D101 and D105 to
D109 are held by unmerged branches, so this is D119.
Date: 2026-12-11.

## D118: a `file://` page is its own storage origin, and a very long origin gets a hashed file name

- **Why.** Full review, meow-js low 3 and 6. Every local page shared the one `file` origin, so a downloaded
  `.html` read and wrote every other local page's `localStorage`; and an origin whose escaped name passed 255
  bytes could not be written (that page only). Two storage comments also described a hashed name that the code
  does not use.
- **What.** `storage_origin` gives a `file://` page `file://<path>` (query and fragment dropped). `origin_file`
  keeps the escaped name up to 200 bytes (`.json` included, room for `.tmp`); past that it is the first 120
  bytes, `~` (never in an escaped name) and a 128-bit FNV-1a hash. The comments now say so.
- **Test change.** `every_file_page_shares_one_origin` asserted the old behaviour; it is replaced by
  `each_file_page_is_its_own_origin`, because the behaviour is what this decision changes.
- **Not done.** Existing `file.json` storage is orphaned (no migration). A directory-wide origin was not
  chosen: it would still share between unrelated files in `~/Downloads`.
## D120: settings hardening (full review, meow-shell low 6: batch 9 S1-S3 and `home`)

- S1: with neither `XDG_CONFIG_HOME` nor `HOME` an absolute path, there is no settings file (`settings::path_from`
  returns `None`). It used to fall back to `./meowrust/settings`, so a browser started in a downloads folder read
  settings anyone could put there. A relative or empty value is ignored, as the XDG spec says.
- S2: `settings::read` reads only a regular file (a FIFO would block the start) and at most `MAX_BYTES` (64 KiB);
  more is an error, reported like any unreadable file, and the browser starts with the defaults.
- S3: `search` must be https; an http engine would send every typed search in the clear. `home` may still be http.
- `Navigator::sibling` copies `home`, so Alt+Home works in new and restored tabs, not only the first.
- Not done: `store::data_home` (history, session, crash reports) still falls back to the current directory without
  `HOME`; that is the same pattern in another module, left for its own task.

## D132: three c9941cf follow-ups — an upper bound on implied levels, a `__proto__` key, and failed restores

Review `20261211T022759Z-staging-c9941cf`, after-promotion items. Tests were written against staging first and
failed there; each fix makes its test pass.

- **P2-1 residual.** `setHtml` counted 1.5 levels per opening tag. `<table><td>` is two tags but four levels in
  Blitz's parse, so a parent a few thousand deep plus a 16 KiB string could build past `MAX_TREE_DEPTH` once.
  Count two levels per tag — an upper bound, and the smaller change; the alternative (measure the parsed subtree
  and drop it) would add a second depth walk to every `innerHTML`.
- **P2-15.** `localStorage`'s snapshot was a plain `{}`, so a key named `__proto__` changed the snapshot's
  prototype and was silently lost on the next save. Use `Object.create(null)`.
- **Offline restore.** `poll_restore` removed a saved URL from `restoring.urls` before it knew whether the fetch
  had landed. Keep it until a tab actually opens, so an offline launch does not erase its saved tabs on the next
  save. The other after-promotion items were either already on staging or not crash/security/data-loss (see the
  report).

## D122: the depth guard measures only after a native changes the tree (P2-8)

- **Why.** The pass-2 review's P2-8: `refuse_if_too_deep` walked every node after an event or tick that ran no
  native at all, so a pointer move on a page near `MAX_NODES` paid a full-tree walk for no possible depth change.
- **How.** Every native that may mutate the document goes through `native_write!`, which advances
  `Js::tree_changes`. `PageDoc` remembers the count it last measured at and skips the walk while it is unchanged.
  A document with no engine is still measured, so the refusal page keeps the base, providers and viewport of a
  hand-built page (P2-12, D116); the guard stays public for that caller.
- **Test.** `crates/meow-js/tests/tree_changes.rs` pins the count; the existing `script_depth.rs` refusal test
  covers the no-engine path. D121 is claimed by the rebased P2-7 branch, so this is D122.
## D123: text editing is Blitz's; the shell only keeps its keys out of a focused field, and Tab leaves a textarea
Why: the brief asked for browser-like text fields: caret moves, selection, Home/End, Ctrl+A/C/X/V. Checked
`blitz-dom` 0.3.0-beta.7 first (`node/text.rs::apply_keypress_event`): it already does arrows, Ctrl+arrows by word,
Shift selection, Home/End, Ctrl+Home/End, Delete/Backspace, Ctrl+A, Ctrl+X/C (to the window's clipboard) and Ctrl+V
(asks the window for the text), and Enter submits a single-line field or inserts a newline in a textarea. blitz-shell
carries the clipboard. The shell already hands Ctrl+A and the scroll keys back to a focused field
(`page_wants_keys`, D61-era). So no editing code is written.

Decision: add tests that pin each key (`crates/meow-shell/tests/text_editing.rs`) and that `key_action` leaves them to
the page. Tab inside a textarea moves focus to the next control (the shell's `FocusNext`, and Blitz's own handler does
the same) and never inserts a tab character, as in a browser with no tab-trapping script; a tab can be pasted.
Dependency: `keyboard-types` `=0.8.3` as a dev-dependency of meow-shell only, because the tests build key events with
`Modifiers`, which blitz-traits does not re-export. It is the version already in Cargo.lock through blitz-traits (checked
in the cargo registry), so nothing new is compiled; Cargo.lock gains only meow-shell's edge to it.
Not covered: what Ctrl+C/X put on the clipboard and what Ctrl+V pastes need a window's clipboard, so the tests only pin
that copy keeps the value, cut empties it, and paste is never inline. Written without cargo (not run); D107 is held by
the unmerged p2-1 branch, so this is D108.
## D124: all four photograph formats, and the WebP header gap (alpha gap 1)

Why: `docs/ALPHA.md`'s first daily-use gap. `meow-shell/Cargo.toml` named only `image`'s `png` feature (D19), but
`blitz-paint`'s default `svg` feature already enables `anyrender_svg`'s four `image_format_*` features, so Cargo's
feature unification had been compiling the JPEG/GIF/WebP decoders all along (finding 015). The declaration was
misleading and fragile, not the whole story.

How: name `png`, `jpeg`, `gif` and `webp` explicitly in `meow-shell`; pin `image =0.25.10` and its three
resolved decoders (`zune-jpeg =0.5.15`, `gif =0.14.2`, `image-webp =0.2.5`) in the workspace. No package or
binary-size cost: the tree stays at 450 unique normal-dependency lines and the debug binary grows 3,232 bytes
(the new header check). The real gap was D105's declared-size refusal: `image_size` read WebP `VP8X` only, so a
25-byte `VP8L` or 30-byte `VP8` file could declare 16,384 x 16,384 and reach Blitz's decoder, which calls
`decode()` with no `.limits()` and therefore uses `image`'s default 512 MiB `max_alloc`. Read both headers
before decode so the 4096 x 4096 (= 64 MiB RGBA) cap holds for every WebP kind. `oversized_image` is exported
from `meow-net` so a shell-side test can assert the cap directly. Tests: `tests/image_formats.rs` with 2x2
JPEG/GIF/WebP fixtures (690/46/52 bytes), a truncated JPEG, an oversized `VP8X` and a `VP8L` header built in
the test; written before the fix and failing until the header check landed.

D121 is held by another unmerged branch, so this is D122.
Date: 2026-12-11.

## D121: Enter and Space activate through the page's own document, so its JavaScript runs (P2-7)

Why: the pass-2 review's P2-7. `interact::activate` sent the synthetic click to the plain `BaseDocument`, so it did not pass
through `PageDoc::handle_ui_event` and `drive()` never ran: Enter or Space on a focused `<button onclick=…>` did nothing unless the
button was a form submit, and Enter on a focused link skipped the page's click handlers, `preventDefault` included. A keyboard-only
user could not use JS-driven controls.

How: `interact::plan_activation` decides what the key does (a link with its click, a button with its click, or nothing) without
sending anything, and `activate` (the window-free path the existing tests use) is now that decision plus the old direct clicks.
`PageDoc::activate` takes the decision and sends the same pointer-down and pointer-up pair through its own `handle_ui_event`, as a
mouse click does, so listeners run first, the form snapshot is taken (and retaken after them, D109) and a link's navigation arrives
through the `LinkNav` queue. A document without script keeps the direct path (a link is returned for `Navigator::go`).
`main.rs` hands the key to the `PageDoc` and only falls back to the plain document for a built-in page that is not one.

Not covered: a link activated this way now navigates through the `LinkNav` queue instead of `Navigator::go`, so the request
carries the click's usual `Download::Allow` and a source document (F2), and the window path itself has no window-free test.
Tests: three in `tests/js_events.rs`, written before the change and not run (no cargo on this machine). D101 and D105 to D111 are
held by unmerged branches, so this is D121.
Date: 2026-12-11.

## D125: Space toggles a focused checkbox or radio, Enter does not (KNOWN_ISSUES)

- **Decision per control kind.** Space on a Tab-focused checkbox or radio is a click through the same path as a
  pointer click (`plan_activation`, then `PageDoc::activate`), so Blitz's own default action flips the box or
  selects the radio and the page's `click` listeners run first and may `preventDefault`. Enter does nothing on
  them, as in other browsers; Space on a button or link and Space in a text field are unchanged (a text field
  never reaches `plan_activation` as a toggle, so the page types the space).
- **No `nav.rs` change.** `key_action` already hands Space to the page as `Pass`; the decision lives in
  `interact::plan_activation`, which is the one place that knows the focused element's kind.
- **Unchecked.** `change` events for a keyboard toggle come from Blitz's click default, as for the pointer; nothing here fires
  them separately. Tests in `tests/activate.rs`, written before the change and not run on this machine.
## D126: certificate exception binding (T5 points 1 and 2): the source rule already holds, pinning needs its own TLS connector

Why: T5 points 1 and 2 of the batch-7 review, deferred in D95. Checked against `origin/staging`, nothing built.

Point 2, binding the grant to the document and a user action: this already holds, and is tested. The only
caller of `meow_net::accept_certificate` is `Navigator::certificate_continue_next`, reached from
`main.rs` only for a `meow:cert-continue` click that (a) comes from the document on screen (`request.source`,
F2), (b) is not a script navigation (`Download::Refuse` is dropped, U1) and (c) happens while that
document is a certificate page (`showing_certificate`, read from the document itself, so a tab switch or a
swap leaves nothing behind). `certificate.rs::only_a_click_on_the_certificate_page_reaches_its_controls`
pins (c). A sub-resource or download cannot grant: only the shell calls it.

Point 1, pinning the exception to the certificate the user saw, is not done, and cannot be done inside
ureq 3.6.0: `TlsConfig` only offers `disable_verification` (its `DisabledVerifier` accepts everything), the
`RustlsConnector` builds its `ClientConfig` itself, and neither it nor the response exposes the peer's
certificate, so there is no place to read a leaf's SHA-256 or to compare one. A pin needs our own
`Connector` for `Agent::with_parts`, which `build_agent` already passes: a copy of ureq's `RustlsConnector`
(its `TransportAdapter` and `RustlsTransport` are private, so those come along) using a `ClientConfig` whose
`ServerCertVerifier` (1) on the verified path delegates to rustls and, on failure, records the leaf's
SHA-256 so `CertificateFailure` can carry it, and (2) on an accepted host checks `(host, port)` against the
stored fingerprint and nothing else. That is a few hundred lines of unversioned ureq API with no way to
build them on the machine this was written on, and it changes `accept_certificate`'s signature, which
`fr-cert-hostport` is changing at the same time; so it is left as its own task, to be done after that one.

Date: 2026-12-11.
## D127: a second Back or Forward steps from the entry the first is heading to (U7)
Why: one load is pending per window, so a second Back abandons the first's load; it then peeked `-1` from the entry still
shown, which is the same entry, and two quick presses moved one step.

How: `Navigator` keeps `heading`, the offset of the history move still loading (0 when none). `back_next` and
`forward_next` (`move_next`) peek at `heading ± 1` and record it; the load carries `Step::Move(offset)`, and `land` moves
the history by that offset (`History::go`) and resets `heading`. Anything else resets it: a typed or link load, a form
POST, a reload, a landed page, and Esc (`Navigator::forget_moves`, called by the shell's `stop_load`), so a Back during a
typed or link load steps from the entry that load replaces, and a Back after Esc steps from the page on screen. A POST
entry moves at once, as before. `Loading`'s stop flag and Esc handling are unchanged.
Test: `tests/navigation.rs` (a double Back lands two entries back and a Forward then returns one; each of the other cases
above). Written before the code and not run (no cargo on this machine). Date: 2026-12-11.
## D128: an accepted certificate is keyed by host and port (T5 points 1-2)
Why: "Continue anyway" on the certificate page accepted a host name, so the unverified agent also served every other
port of that host: accepting `https://dev.test:8443` made `https://dev.test` and any service on any port of the machine
skip certificate verification. The exception is for the server the user was shown.

How: `ACCEPTED_CERTIFICATES` holds `(host, port)`; `accept_certificate` and `certificate_accepted` take the port. The
port comes from the URL (the scheme's default when none is written), via `server_of`, in `accepted_host` and so in
every agent choice (`agent_for`, the top-level hop, the isolated hop). The shell reads it from the certificate page's
own address. Not done: pinning the certificate itself, and binding the click to the source document (T5 point 3 was
D-earlier; the other points stay open).
Test: `crates/meow-shell/tests/certificate.rs::an_accepted_certificate_does_not_cover_another_port_of_the_host`, two
TLS servers on one address; written before the fix and not run. Date: 2026-12-11.
## D129: each page's engine owns its node-handle table (review of fef01ea, B1)

- **Problem.** P2-11 (D-entry for node ids) kept the raw-id/handle table in one `thread_local`, shared by every
  document and tab on the window thread, and nothing ever removed an entry. A page that rebuilt nodes in a loop,
  or reloaded itself, grew the table until the process was killed, and the sequential handles let one page
  watch how many nodes another tab's scripts touched.
- **Decision.** The table is a field of `Js`. `fid` and `unfid` use whichever table is active; `Js` makes its own
  active around every call into JS (`host`, `eval`, and construction) and puts the previous one back after, so the
  table is freed with the page. A bare `fid` outside any engine uses the thread's own table (tests only).
  `setText` on an element now charges `DOM_NODES` for the text node it creates, so one document's table stays
  bounded by `DOM_NODES` plus its parsed nodes.
- **Checked.** `tests/node_handles.rs` has a second-document test. The `setText` charge has no test of its own:
  hitting 200 000 nodes through `textContent` inside the 2 s script budget is too slow in a debug build.
  Written and not run on this machine.
## D130: rebase of P2-15/P2-16 onto staging keeps both sides' meow-js tests; onload yields to a spent budget

Why: both sides added a test at the same `#[test]` slot at the end of `crates/meow-js/src/lib.rs` — staging's
FR4 idle-refill test and the branch's temp-name test — and both added a `use` to the test module. Taking
either side alone would drop the other's behaviour: the idle refill or the `.tmp` naming fix. The same
branch's new `<body onload>` support introduced a second, non-conflicting failure: its `load` lifecycle hook
called `n.query("body")` unconditionally, so a page whose four spinning scripts had spent the budget got a
fifth `script budget exceeded` error and broke staging's `a_page_gets_at_most_five_seconds_of_script_time_in_total`
(4 errors, unchanged).

How: the conflict keeps both tests and both imports (the branch's `Path`/`tmp_path` arriving in 8b84c21), so
the FR4 refill and the temp-name fix both stand. The onload lookup is wrapped in a `try`: a page with no budget
left cannot run the handler either, so the lookup is skipped quietly instead of logging a second error;
`<body onload>` still fires with time left (`prelude_apis.rs::body_onload_fires`, unchanged). No test was edited.
Number: D121 is claimed by the rebased P2-7 branch and D122/D123 are on staging, so this is D124.
Date: 2026-12-11.

## D131: style declarations share one proxy handler, so a deep page still fits the J5 deadline
Why: P2-15 added CSSStyleDeclaration reads by building `decls`, `live` and `put` closures in every
`Element` constructor. The J5 probe builds 8000 nested elements, so 24000 closures were made before
layout even began; the two J5 probes were killed at their 15 s limit both in the merged tree and in
isolation (21.6 s for one page in a quiet checkout, against about 10 s on staging). The closures were
allocation cost, not behaviour: the probe never reads a style.

How: `styleDecls`, `styleLive`, `stylePut` and one `styleHandler` are created once when the prelude
loads. `Element.style` is a getter that makes the `{ id, cur: null }` proxy on first read and caches it
as an own property, so a page that never reads style makes no proxy at all. `cssText`, `setProperty`,
`removeProperty`, `getPropertyValue` and the cached parse of the attribute behave exactly as before,
and the meow-js style tests still pass. The full gate ran green twice in a row; no test or deadline
was changed.
Number: D124 was the last entry on this branch, so this is D125. Date: 2026-12-11.

## D138: one retry flag for a 304 with no entry, and a named cache partition for hostless documents (fef01ea review items 4, 5)

- **Retry.** The P2-13 repeat of a 304 whose entry had gone called `send` again, so a thread that kept storing
  and evicting an entry could make it recurse for as long as the race lasted. `send` now calls `send_once` with
  `retry = true`, the repeat passes `false`, and a second 304 goes on as the response it is. Two requests at
  most per call, and no stack that grows with the race.
- **Partition.** P2-14's partition was `site_of(..)`, which is empty for a URL with no host, so every `file:` and
  `data:` document, and every request with no document, shared one partition. `site::partition_of` names them
  `file`, `data` and `none` (an isolated request is `none`), so one kind's cached copy is never another's hit.
- **Unchanged.** A `file:` page still shares its partition with other `file:` pages, as pages of one site do.
  Tests in `tests/http_cache.rs`, written before the change and not run on this machine; the retry test passes
  on the old code too, because the old repeat was unconditional and could not 304 twice without a third thread,
  so it pins the request count rather than proving a regression.

## D133: the crashes directory keeps 20 reports, and one report is bounded (crash-report-cap)

- **Problem.** `crash::write_into` added a file per panic and nothing removed one, so a crash loop filled the
  state directory, and `Session::after_crash` scans that directory at every start.
- **Decision.** After writing, `write_into` keeps the newest `KEEP_REPORTS` (20) regular `*.txt` files, the one
  just written always among them. Newest is by modified time, then by name (a name starts with its UTC
  stamp, and a filesystem clock can tie two crashes of one second). A symlink is never followed (it is not a
  regular file by `symlink_metadata`), other files are untouched and a failed delete is silent. A third crash
  in one second used to overwrite the second (`-<pid>` was tried once); it now gets `-<pid>-1`, and so on.
- **Size.** `report_text` cuts the message, location and each tab line to 2 KiB (a page controls tab URLs and
  can be quoted in a panic message), lists at most 100 tabs and keeps at most 64 KiB of backtrace, so one
  report is under about 300 KB.
- **Not covered.** The limit is by count, not bytes of the directory; 20 reports of 300 KB is 6 MB. Tests in
  `tests/crash_report.rs`, written before the change and not run on this machine.

## D134: a GET form on a `file:` page submits; a POST is refused with a page (alpha item 7)

- **Problem.** Blitz submits only http(s) actions, so a form on a `file://` page did nothing.
- **Decision.** After Blitz and the page's own listeners have had their say (`queue_file_form`, called from the
  script path in `JsHandler::handle_event` after the submit and from `PageDoc::handle_ui_event` for a page with
  no script), a GET form whose resolved action is a `file:` URL queues a navigation to that URL with the form
  snapshot as its query. A POST to `file:` is refused with a page instead of being dropped. A submit a script
  prevented queues nothing.
- **Rebase note.** Keyboard activation (P2-7, D121) reaches the same path as a pointer click through
  `PageDoc::handle_ui_event`, so Enter and Space on a focused submit button submit a `file:` form too.
- **Unchecked.** `tests/file_forms.rs` was written before the change and is not run on this machine.

## D135: the GIF size check reads the first frame as well as the screen (fef01ea review, item 1)

- **Problem.** The header check read only the logical screen. image 0.25's `GifDecoder` allocates by the first image
  descriptor's frame, so a 1x1 screen with a 65535x65535 frame passed the check and could cost hundreds of MiB
  per decode, with up to 8 decodes at once.
- **Decision.** `provider::gif_size` walks the blocks after the header (global colour table, extension blocks and
  their sub-blocks) to the first image descriptor and reports the larger, by area, of the screen and that frame.
  Every index is a `get`, so a truncated file ends the walk and leaves the screen size. An unknown block also ends
  it: the decoder will refuse such a file itself.
- **Not covered.** Later frames (the decoder allocates per frame, but the `image` limits apply to each) and
  animation memory over many frames. Tests in `tests/gif_size.rs`, written before the change and not run here.
## D136: `getComputedStyle` answers from the inline style and the initial values (M6)

- **Why a shortcut.** Scripts run before any style pass, so blitz-dom has no computed values on the nodes to
  read. A pass per call would be a layout inside the script budget, which the budget exists to prevent.
- **Decision.** `window.getComputedStyle(el)` returns a read-only object (`getPropertyValue`, and camelCase
  access): the element's inline `style` attribute first, then the initial `display` (inline for phrasing tags,
  block otherwise) and `visibility` (visible), and `""` for every other property. A non-element throws a
  `TypeError`; writes are ignored. Pure prelude JS over `getAttr` and `tag`; no new native.
- **Limits.** A stylesheet rule is not seen, so a page that hides an element with CSS reads `block`. Upgrade
  when a computed read is available after the first style pass. Tests in `tests/computed_style.rs`, written
  before the change and not run on this machine.
## D137: a minimal `XMLHttpRequest` on top of `fetch` (alpha item 8)
Why: older scripts call `new XMLHttpRequest()` and threw "XMLHttpRequest is not defined", so the rest of their script never ran.

How: a class in `prelude.js`, built on `g.fetch` so every rule is fetch's: same origin only, the forbidden-header filter,
GET and POST only, the in-flight cap, a refusal being a network error (`onerror`, status 0). Supported: `open`
(asynchronous only: a third argument of `false` throws `InvalidAccessError`), `setRequestHeader`, `send` with a string body,
`abort`, `readyState`, `status`, `statusText` (a table of common reasons), `responseText`/`response`, `getResponseHeader`,
`getAllResponseHeaders`, the `onreadystatechange`/`onload`/`onerror`/`onabort`/`onloadstart`/`onloadend` handlers and
`addEventListener`. Not done: `responseType` other than text, `upload`, `timeout`, `overrideMimeType` (a no-op),
`FormData` bodies, progress events. States 2 and 3 fire together with 4 because fetch hands the whole response over at
once; `abort` cannot cancel the request in flight, it ignores the result.
Test: `crates/meow-js/tests/xhr.rs`, loopback; written before the code and not run (no cargo on this machine).
Date: 2026-12-11.

## D139: a hidden tab refills its JS budget at a tenth of the visible rate

Why: FR4 (D117) hands back 0.25 s of JS per idle second, so a busy loop in a background tab wakes up
as soon as it is interrupted and keeps one quarter of a core busy indefinitely (full-review item 2 of
fef01ea).

How: `Js::set_visible(bool)` settles the idle time at the current rate and then switches the rate used
by the next refill: `PAGE_REFILL_HIDDEN = PAGE_REFILL / 10 = 0.025` when hidden, `PAGE_REFILL` when
visible. Settling on the switch matters: ten hidden seconds must not be credited at the visible rate
when the tab is shown again. The visible rate, the 2 s script budget and the 5 s page budget are
unchanged. `PageDoc::set_visible` forwards to the engine; `Tabs` gains a visibility callback that
marks an opened tab hidden and both sides of a switch (and the tab promoted by a close) accordingly,
and `main.rs` installs it with a `PageDoc` downcast. Test: `crates/meow-js/tests/page_refill_hidden.rs`
measures a full second after 4 idle seconds when visible, about a tenth when hidden, and a full second
again after showing the page; written first and red until `set_visible` existed. The tab wiring is
pinned by `nav.rs::tests::switching_tabs_tells_both_pages_whether_they_are_visible`.

D125-D128 are taken on staging, so this is D129. Date: 2026-12-11.
## D140: the observer constructors are prelude-level stubs, not layout observers

Why: a page that constructed `MutationObserver`, `IntersectionObserver` or `ResizeObserver` at load aborted the
rest of its inline script with a ReferenceError, because none of the three existed in `prelude.js`.

How: install all three at the end of the prelude IIFE. `MutationObserver` wraps the native-backed *prelude methods*
(`appendChild`, `removeChild`, `insertBefore`, `setAttribute`, `textContent`, `innerHTML`) rather than the natives,
so no Rust-side native was needed; each record carries type, target, addedNodes, removedNodes and attributeName,
and a microtask delivers the batch. There is no native that removes an attribute, so `removeAttribute` clears the
value to `""` with an explicit `shortcut:` comment. `IntersectionObserver` fires one synthetic visible record
(`isIntersecting: true`, `intersectionRatio: 1`) per observed element and `ResizeObserver` never fires; neither
reads layout, as marked by `shortcut:` comments. `disconnect()` stops later records but lets already queued ones
deliver. Tests: `crates/meow-js/tests/observers.rs` was written first and stayed red until the constructors landed;
the deliberate gaps are listed in `docs/KNOWN_ISSUES.md`.

D121 is held by another unmerged branch and D122-D124 are on staging, so this is D125.
## D141: the corpus probes get one child at a time and a deadline that fits a loaded machine

Why: the merged `hermes/find-scroll-proof` gate failed on j5_8000 and j5_9000 with `status None after 15.0s`,
while the same tests passed on the branch alone. The 15 s limit in `crates/meow-corpus/tests/js_corpus.rs`
is wall-clock, the deepest probes spend about 10 s of CPU laying out 8-9k nested nodes in a debug build,
and six probes in that binary run at once while cargo builds other crates. The failure was the harness's
guard flapping, not a page or find-code regression: the probe had built and was still laying out.

Decision: `LIMIT` is 60 s so the guard still bounds a lost child but tolerates a shared machine, and
`run()` holds a mutex so only one child probe runs at a time instead of five siblings competing for
CPU and memory. No assertion, case or page changed; `finished()` still requires exit 0 and `PROBE_DONE`,
and J3's layout probe stays `#[ignore]`d on its own measured 60 s result (D33).
Test: `scripts/gate.sh` runs the full workspace suite; j5_8000 and j5_9000 must finish in it.
A second gate run exposed the same class of flake in `crates/meow-js/tests/tree_depth.rs`: its join
test built two 5000-node chains with 10000 JS `appendChild` calls and could hit the 2 s `SCRIPT_BUDGET`
before the depth check ran (`script budget exceeded` instead of `nest too deeply`). It now builds each
detached chain with the native `innerHTML` parse and still joins at the deepest node with `appendChild`,
so the assertion about the join's depth check is unchanged and the setup no longer races a budget.
## D142: filter the link queue by source before taking the newest request

Why: the c9941cf F2 review found that `main.rs` took the newest queued navigation and only then dropped
it when its source document was no longer on screen. A late request from a replaced script could queue
after the user's click on the live page, so the valid click was discarded with the stale one.

Decision: `LinkNav::take_last_for(source)` retains only requests whose `source` is that document and
returns the newest of them, clearing every other request in the same call. `proxy_wake_up` passes the
id of the document on screen. The certificate-page controls and the typed-load rule run after the
filter exactly as before; `take_last` stays for callers that want the newest of any source.
Test: two cases in `crates/meow-shell/tests/interaction.rs` (A from source 1 then B from source 2:
`take_last_for(1)` is A and leaves nothing; `take_last_for(3)` is `None` and clears both) failed to
compile before the method existed and pass after it landed.
Date: 2026-12-11.

## D143: a GIF frame's declared size is read before decode (f616912 review, the open GIF item)

Why: `oversized_image` read only a GIF's logical screen size. `image-0.25.10`'s gif decoder is built with
`Limits::no_limits` (`codecs/gif.rs:65`), and `read_image` gives a frame that does not match the screen its own
`frame.width * frame.height * 4` buffer (`codecs/gif.rs:164-176`), so a 24-byte file can ask for gigabytes and
the kernel kills the browser by OOM. This is the fef01ea review's open GIF item and the only crash/security
item of the f616912 review not already fixed on staging. A first-frame-only check (D135) stopped the smallest
such file, but any later frame still reached the decoder.

How: `meow-net`'s `gif_size` walks the logical screen descriptor, the global colour table and each block
(image descriptors 0x2C, extensions 0x21, trailer 0x3B), skipping data sub-blocks by their length bytes, and
returns the largest frame or the screen, whichever holds more pixels, so every frame is read and D135's
first-frame answer is inside it; the screen stays the answer for a file the walk cannot follow.
`oversized_image` then holds that to `MAX_IMAGE_PIXELS` as it already does for PNG, JPEG and WebP. Tests in
`meow-net/src/provider.rs`, written first and red on the old code.
Number: D142 was the highest across all refs, so this is D143. Date: 2026-12-11.
## D144: a history entry remembers the scroll offset it was left at (back/forward scroll restore)

Why: Back and Forward rebuilt the page and showed it from the top, because a history entry held only its URL
(`meow-nav` `History`) and a document's scroll offset lives on the document, which a navigation replaces. A
reader who scrolled down a long page and pressed Back lost their place.

How: `History`'s entry is now `{ url, reached, scroll }`. `Navigator::set_scroll` records the viewport's `y`
on the entry being left; the shell calls it just before a navigation that pushes, moves or reloads history
(Back, Forward, Reload, Home, an address entry, a link or form navigation, a meta refresh, the certificate
controls) and when `Tabs::switch` moves a tab away. A push gives the new entry `0.0`, so an ordinary link
navigation still starts at the top and a fragment link at its fragment. `Navigator::land` arms
`take_restore()` for a landed Back/Forward/Reload only; `show()` holds it in `pending_scroll`, and the first
`RedrawRequested` after the new document is laid out scrolls it there with `interact::scroll_to`, which lets
Blitz clamp an offset larger than the page now is. The offset stays in memory: it is not written to the
session file (which stores URLs) and never reaches a request.
Number: D141 and D142 are held by an unmerged branch, so this is D143. Date: 2026-12-11.
## D145: rebasing dynamic `<script>` insertion onto staging keeps both sides and is clippy-clean

Why: the branch makes `<script>` elements the page creates with `createElement` run once inserted, an
external `src` fetched through the parsed scripts' loader, with `load`/`error`, `document.currentScript`
and a 256-script cap (M6). Staging had meanwhile given each page its own node-handle table (P2-11) and
`location.*`/`document.location` navigation (D109), so the rebase conflicted in `meow-js/src/lib.rs`
(the `Js` fields and `Js::new`) and in the KNOWN_ISSUES M6 bullet. The merged tree then failed the gate
on two clippy lints: `Url::parse(&doc.url().to_string())` was a pointless round-trip, and `install`'s
`rquickjs::Result<(Rc<Cell<u64>>, Rc<RefCell<Added>>)>` tripped `type_complexity`.

How: keep both sides. `Js` owns `handles` (P2-11) and `added`/`script_fetches` (M6) together; `install`
returns `rquickjs::Result<Installed>` with `Installed = (Rc<Cell<u64>>, Rc<RefCell<Added>>)`, so the
tree-change counter (P2-8) and the added-script queue reach `Js::new` in one value. The base for an added
external script is `doc.url().clone()`, not a `to_string`/`parse` round-trip. The KNOWN_ISSUES bullet
keeps staging's `location.*` facts (one copy of the timer sentence) and the branch's added-script
behaviour. No test was edited to pass.
Number: D143 and D144 are held by unmerged branches, so this is D145. Date: 2026-12-11.

## D146: rebasing target=_blank background tabs onto the scroll-restore staging keeps both sides (alpha item 3)

Why: the branch opens a `target=_blank` link in a background tab, the Ctrl-click path, by click and by Enter,
and leaves the current tab where it was. It had already been rebased once against the tab-cap staging
(recorded then as D144); staging then merged the history scroll restore as D144 and gained
`interact::scroll_to` plus `main.rs`'s `pending_scroll`. Replaying the branch conflicted in `interact.rs`
(`scroll_to` sat where the branch split out `anchor_at`), in `main.rs` (the `interact` import list) and in
`DECISIONS.md` (two entries appended at the same point).

How: both behaviours stand. `scroll_to` and the branch's `anchor_at`/`link_at`/`new_tab_link_at`/
`hovered_new_tab_link` all remain; `main.rs` imports `scroll_to` and `hovered_new_tab_link` together, so the
scroll restore and the background-tab open both work. The earlier resolution (staging's tab cap
`MAX_OPEN_TABS` and the KNOWN_ISSUES bullet keeping both sides) is unchanged. This entry is renumbered
because staging now holds D143 and D144 and `lith/js-dynamic-scripts` holds D145. No test was edited to pass.
Number: D145 is the highest across all refs, so this is D146. Date: 2026-12-11.

## D147: a session the next save would overwrite is set aside, and the rebase keeps the no-data-home guard

Why: `Session::load` kept only the lines that were http(s) URLs, so a file that held something but no
usable URL read as "no session", and the next `save` — written on every title change — replaced it with
just the tabs open then. The run marker and the crash report only cover a crash of this build, and the
temp-and-rename only protects our own write, so a hand-edited, truncated or foreign-cut file was
destroyed. The A1 branch renames such a file to `session.unclean` (the name `set_aside` already uses)
once, before anything can write over it, and prints the path. Staging meanwhile made the data home an
`Option` (a relative or absent `XDG_DATA_HOME`/`HOME` means an inert profile), so the rebase conflicted in
`load` and `keep_unreadable`, which both used `&self.path`.

How: keep both. `load` returns `[]` at once when there is no path; otherwise it keeps the A1 behaviour,
and `keep_unreadable` takes the same guard before it computes the `session.unclean` name. `set_aside`
already moves nothing in a read-only session (another instance owns it) and now also nothing when there is
no path, so a service or sandbox with no data home still writes nowhere. Tests first on the branch: the
text-garbage case failed before the fix and now pins the kept copy, the second-load no-op and the following
save writing a fresh session without touching the copy; the not-UTF-8 case is kept the same way;
`a_loadable_or_empty_session_is_not_set_aside` pins the untouched cases. The whole session suite (unit and
integration) stays green, and no test was edited to pass.
Number: D146 is the highest across all refs, so this is D147. Date: 2026-12-12.
## D148: an unparseable storage file is renamed aside rather than replaced

Why: `makeStorage`'s `load` parsed an origin's storage file with `JSON.parse` and treated a failure as an
empty store, so the page's next `setItem` wrote that empty map back and destroyed every key with no copy left
— a hand edit, a file cut short by a killed run and another program's clobber all ended that way.

How: on a parse failure `load` calls a new `storeAside` native before carrying on with the empty store. The
native renames the origin's file to a sibling `*.json.aside` in the same directory: the module reads and counts
only `*.json`, so the copy is never loaded again and does not count toward the total quota, and the next save
replaces a path that no longer exists, so a second write makes no second copy. It is best effort — a rename
that fails leaves the page working with the empty store, as before. The saved session gets the same treatment
(`Session::set_aside`, `session.unclean`), so both kinds of profile data survive a file this build cannot read.

Rebase: staging had meanwhile given each `data:` document a store of its own (two `data:` pages no longer
sharing the opaque `null` origin), adding three tests at the same end of `storage_disk.rs`. Both sides stand:
the `data:`-origin, same-URL and no-URL tests, and the aside test after them. No test was edited to pass.
Number: D146 is the highest across all refs, so this is D147. Date: 2026-12-11.
## D149: every profile writer takes one absolute-directory rule, and the rebase keeps both test groups

Why: 5778ae3 made history, bookmarks and the session live only under an absolute data home, but three writers
kept rules of their own: `meow-js`'s `storage_dir` took a non-empty `XDG_DATA_HOME` — relative or not — or a
`HOME`, so `localStorage` could land under the working directory; `crash::crashes_dir` rejected a relative
`XDG_STATE_HOME` but took a relative `HOME`; and `screenshot::pictures_dir` took any `HOME`, including the
empty one, whose `Pictures` is relative. All three put page data in whatever directory the browser happened to
be started in.

How: meow-shell has one rule, `store::dir_from(var, home, suffix)` — the absolute directory the variable
names, else an absolute `HOME` joined with the writer's suffix, else nothing — with `dir_from_env` reading the
environment and `data_home` as the same rule with `.local/share`. `crash::crashes_dir` uses it with
`XDG_STATE_HOME`/`.local/state`, so a *relative* `XDG_STATE_HOME` is now ignored like any other and the report
lands under an absolute `HOME` rather than nowhere, and `pictures_dir` is an absolute `HOME`'s `Pictures`.
meow-js no longer reads the environment at all: its storage directory is only what `set_storage_dir` set, and
the shell calls the new `store::use_profile_storage()` on the window thread at startup, before any document is
built — a page's scripts write `localStorage` while it is parsed — pointing `localStorage` at the data home's
`meowrust/storage` or at nothing (a no-op, as before).

Tests first: three cases in `crates/meow-shell/tests/session.rs` (a relative `HOME`, a relative
`XDG_DATA_HOME`, an empty `HOME`, each with a temporary working directory) assert that a panic report, a
screenshot path and a `localStorage` write leave it empty, plus a rule table in `store.rs`'s `mod tests` and an
absolute-`HOME` regression case. Red before the fix: with a relative `HOME` the crash directory was
`relative-home/.local/state/meowrust/crashes` and the screenshot directory `relative-home/Pictures` with the
report written there, and with a relative `XDG_DATA_HOME` the storage write landed in `relative/`.

Rebase: staging had meanwhile added the restore-cap test and its `tab_nav`/`open_restored` helpers at the same
end of `tests/session.rs`, so the rebase conflicted there. Both sides stand: the restore-cap helpers and test
first, then the profile-directory helper and its four tests, with both import sets. No test was edited to pass.
Number: D148 is the highest across all refs, so this is D149. Date: 2026-12-12.

## D150: the script integrity check's two direct dependencies are the ones the TLS stack already carries

Why: `integrity_refusal` (S-sri) needs a SHA-2 digest of a script's bytes and the base64 its attribute is
written in. Hand-rolling either would be a security primitive written for one call site; the tree already
builds both, through rustls 0.23.48 (`aws-lc-rs` for its TLS hashing) and ureq 3.6.0 (`base64` for HTTP
header decoding).

How: `Cargo.toml` pins `aws-lc-rs = "=1.19.0"` (licence `ISC AND (Apache-2.0 OR ISC)`, the version rustls
already resolved) with `default-features = false, features = ["aws-lc-sys"]`, and `base64 = "=0.23.1"`
(licence `MIT OR Apache-2.0`), each with `Cargo.toml`'s comment beside it. meow-js takes both through
`.workspace = true`. `Cargo.lock` gains only the two edges from meow-js to packages already in the graph, so
no new package is downloaded, built, or audited for the first time — the versions and licences above are the
ones already recorded for the TLS stack. The check uses `digest(SHA256/SHA384/SHA512, bytes)` and the four
`base64::engine::general_purpose` engines (standard and URL-safe, padded and not), never a hash written here.

Ceiling: the workspace comment in `Cargo.toml` and this entry record why the two are direct dependencies of
meow-js rather than reached through ureq/rustls, which do not re-export them.

Review: 20261212T013530Z-staging-30150b4-review.md item 4. Date: 2026-12-12.

## D151: `CustomEvent` and `window.postMessage` (alpha item 8)
Why: scripts that build their own events or talk to the frame with `postMessage` threw "not defined", so their
handlers were never installed.

How: both classes live in one block at the end of `prelude.js`, on top of the prelude's `Ev` and `ET`. `CustomEvent`
inherits `Ev`, keeps every field from its init (`bubbles`, `cancelable`, `detail`) and defaults `detail` to `null`.
`MessageEvent` adds `data`, `origin` and `source`. `window.postMessage(data, targetOrigin)` reads the page's own
origin from the existing `locationParts()[8]`, drops the message when `targetOrigin` is neither `*` nor that origin,
and otherwise queues `new MessageEvent("message", { data, origin, source: window })` through `addTimer(fn, 0, false, [])`,
so delivery happens on the next tick and reaches `onmessage` and `addEventListener("message", ...)` on the window.
No native, no new dependency.

Limits: `targetOrigin === "/"` is not special-cased, and there is no cross-frame routing, `MessagePort`s or structured
clone: `data` goes through as given. The event is not composed and does not bubble. Tests in
`crates/meow-js/tests/messaging.rs`, written before the implementation: detail and bubbling first, then the
asynchronous delivery and the foreign-origin drop.
Date: 2026-12-11.
## D153: reopening a closed tab keeps staging's open-tab cap

Why: a `Ctrl+Shift+T` reopen creates a new tab, so it is subject to the same `MAX_OPEN_TABS` limit as
`Ctrl+T`. Staging enforced that limit in the `Action::NewTab` arm; the reopen branch had moved tab
creation into one `new_tab` helper before staging added the cap, and its arm popped the closed URL before
opening anything. Dropping either check would break one side: either a reopen could exceed the cap, or a
refused reopen would consume the URL and lose the tab forever.

How: both the `NewTab` and `ReopenTab` arms check `Tabs::is_full()` and show the ordinary tab-limit title
before calling the shared helper; the reopen check comes first so a refusal never pops the stack. The helper
keeps staging's `script_policy: None` field on its start page, and the tab list and generated help keep the
branch's `Ctrl+Shift+T` binding and closed-URL stack.

Rebase: staging had edited the same `Action::NewTab` arm and the same import block of `tests/tabs_forms.rs`.
Both sides stand: staging's cap and its test imports/helpers, and the reopen arm, stack tests and `url::Url`
import. No test was edited to pass. Number: D152 is taken by `hermes/portal-read-deadline`, so this is
D153. Date: 2026-12-12.
## D155: a page's inline-handler gate lives on its engine, not on the window thread

Why: b1f914c review item 1. The prelude's `inlineHandlersAllowed` native read a thread-local that
`set_script_policy` set while building a page. In a window with several live engines, building a page
without a policy set it back to `true`, so a CSP-strict page's `on…=` attributes started running; building
a strict page last took the handlers away from plain pages. That is a silent lapse of S13, not a cosmetic
difference.

How: `Js` owns an `Rc<Cell<bool>>`, initialised to `true`, that `set_script_policy` sets from
`allows_inline(None)`. `install` creates the cell, gives the native a clone to read on each dispatch and
returns the cell to `Js::new`, the same way P2-11's node handles are captured. A new test builds a strict
page and then a plain one and dispatches a click to each: the strict handler stays unrun and the plain one
still runs. No policy rule changed; only where the answer is kept.

Ceiling: this fixes the two-live-pages case only. A policy still cannot grant inline handlers by nonce
(a handler cannot carry one), and a policy is still set before any script runs in the engine.

Review: 20261212T051218Z-staging-b1f914c-review.md item 1. Date: 2026-12-12.
## D152: the portal read has a process-level deadline
Why: D84's `--timeout=1` bounds `gdbus`'s D-Bus call but not the process: a portal (or a `gdbus` stub) that
accepts the connection and never answers kept `scheme::detect()` waiting indefinitely before the window
opens, with no window yet to show the user. ALPHA.md recorded this as D67's uncovered gap.

How: `scheme::portal_setting()` spawns `gdbus` with stdout piped and stderr discarded, then polls
`try_wait()` every 5 ms against a 300 ms deadline. On expiry it kills and reaps the child and returns
`None`, exactly the "no portal" result, so `detect()` falls through to `GTK_THEME` and then light. A child
that exits successfully has its stdout read as before; a failed one is `None`. The 5 ms poll keeps the
overrun small without a busy loop, and no new dependency is involved.

Limits: a child that ignores SIGKILL cannot exist, but a subclass that forks a grandchild could leave it
running; the stub used by the test `exec`s `sleep`, so killing it reaps the process. The env stubs in
`tests/dark_mode.rs` use `unsafe` `set_var`, as `tests/session.rs` already does, because Rust 2024 makes
process-wide env mutation unsafe; a static mutex serialises every stub in that binary and a drop guard
restores both variables. Test: a hanging stub was watched failing at 5 s before the change, then green at
0.3 s; the fallback, the timely answer and the page resolve are covered in the same file.
## D154: userinfo stays on the request, never in a recorded or shown URL

Why: `parse_entry` accepts `https://user:pass@host/p`. The earlier reading of this decision said the
credentials were inert because meowrust builds no `Authorization` header — but ureq 3.6.0 does: its
`sendreq` turns the request URI's userinfo into `Authorization: Basic` when the caller gave none
(checked in `ureq-proto-0.7.2/src/client/sendreq.rs:144-149` and ureq's own `username_password_from_uri`
test). With no Basic-auth prompt anywhere in the browser, stripping userinfo from the request made every
HTTP Basic site unreachable. The credentials must reach the server; they must not reach the profile.

How (corrected by D158): `meow_nav::without_userinfo` removes only the authority's userinfo (an `@` in
a path, query or fragment is data). `History::push_reached` strips on record, which covers the session,
bookmarks, the crash tab list and any title that falls back to the recorded URL. The response's final
URL is stripped too (`clean_final_url`), as are error-page URLs and their retry links. The *request*
keeps the typed URL in `load`, `post_http` and `fetch_page`, so ureq can send Basic auth.
`parse_entry` still parses a userinfo URL as before; no test was edited to pass.

Verify: `crates/meow-nav/tests/history.rs` checks that a pushed URL loses `user:pass@`, that the same
address without credentials is unchanged, and that a credential-looking query value survives.
`crates/meow-shell/tests/session.rs` loads a userinfo URL and a redirect to one, then checks
`history.tsv`, `bookmarks.tsv`, the session file, a crash report and `Tabs::title()` for `pass@`.
`crates/meow-shell/tests/userinfo_auth.rs` checks the other half: a loopback server sees
`Authorization: Basic ...`, while `history.tsv`, the page URL and a failed load's error page hold no
password.
Date: 2026-12-12.

## D158: keep Basic-auth credentials on the wire, clean them from every error page

Why: the fbe57fd review blocker showed D154's premise was false: ureq, not meowrust, makes
`Authorization: Basic` from a request URL's userinfo, so stripping it before the request removed the
browser's only way to reach an HTTP Basic site. Privacy still holds if only the *recorded or shown*
URL is stripped.

How: `Navigator::load`, `post_http` and `fetch_page` pass the typed URL through to meow-net. A
separate `shown` URL (or `clean_final_url`) feeds the document, history, title and error target;
`clean_error` maps every URL-carrying `LoadError` through the same strip before it reaches an error
page, so a failed Basic-auth load does not print the password in the page or its "Try again" link.
Redirects remain safe: meow-net builds each hop from the `Location` URL, which carries no credentials
from the original. No new dependency; no test was edited to pass.

Verify: `crates/meow-shell/tests/userinfo_auth.rs` was RED on a loopback server with no
`Authorization` header, then GREEN after the change, for both a 200 page and a 404 error page; it
also checks `history.tsv` and the error HTML have no `pass@`.
Date: 2026-12-12.

## D156: the HSTS table shares its free half and sweeps expired hosts on insert

Why: b5a5556 review 1 measured the new per-site share against the table's free half: one wildcard-certificate
site can ask for HSTS on 2049 hosts while the table is under half full, so about 33 sites fill all 4096 slots
and no host visited later in the run is learned — fail-open to pre-HSTS behaviour. Review 2 found that an
expired entry is dropped only when that exact host is looked up in `upgrade_in`, so a `max-age=1` host nobody
revisits keeps its slot for the whole run.

How: `MAX_HOSTS_PER_SITE_EARLY = MAX_HOSTS / 4` bounds a site even while the table has room, leaving the
existing 64-host share for pressure; neither cap forgets a host already learned. Before a new host is filed,
`remember` runs the same `entries.retain(|_, e| e.expires > now)` sweep `upgrade_in` uses, but only once the
table is at least half full, so a short header can no longer reserve a slot until the run ends. The per-host
update path still refreshes in place and `max-age=0` still forgets that host.

Tests first: `expired_entries_give_their_slots_back_to_new_hosts` ages a full table without sleeping and
`one_site_cannot_take_the_free_half_of_the_table` fills one site to 2049; both failed on staging (13 passed,
2 failed, `hsts::tests`), the first with “a host visited after the junk expired was not learned” and the
second with “one site took 2049 hosts while the table had room”. Number: D155 is taken by
`hermes/followups-b1f914c`, so this is D156. Date: 2026-12-12.


## D157: an HSTS header from an accepted certificate is ignored

Why: e1afed9 review 1. The accepted-certificate agent serves hosts whose certificate error the user
overrode (D81), but `send_once` still fed that response's `Strict-Transport-Security` to `hsts::observe`.
RFC 6797 8.1 says a header received with a certificate error is ignored; otherwise a server whose bad
certificate was accepted could pin itself — and, with `includeSubDomains`, its subdomains — to https for
the rest of the run. Skipping the header at the one place the accepted agent is chosen is the smallest
honest fix: verified responses keep exactly the same path.

How: after the redirect loop, `send_once` calls `hsts::observe` only when `accepted_host(&current)` is
false. Nothing else changes: `upgrade` still rewrites only http URLs of hosts learned from verified
responses, and a host that was never learned is never upgraded.

Verify: `crates/meow-shell/tests/hsts.rs` now checks that a header served over an accepted certificate
does not make a later `http://` address reach the TLS server; the test failed before the fix and passes
after it. The `hsts.rs` unit tests still cover observe, upgrade, expiry and both caps.

Number: D154 is on `hermes/url-userinfo-secret` and D155 is now on staging, so this is D156.
Date: 2026-12-12.

## D160: the text cap measures text layout will see, and an error page clips what it quotes

Why: f0dc329 review items 1 and 2. The 2 MiB cap exists to bound the layout pass, but it summed every
text node, so a page whose inline JSON state, CSS or template contents were large was refused although
its rendered text was small. And `error_page_html` quoted the whole address into the refusal for an
over-long URL, so that page was itself refused and the user saw "too much text" instead of the reason.

How: `depth::measure` skips a text node whose parent is `script`, `style`, `template` or `noscript`;
the walk stays iterative and every other text node still counts. `error_page_html` clips the shown
address and the detail to 256 characters, with `…` when it truncated; escaping and the retry link are
unchanged. Both new tests were RED first: the first built a page with 2.4 MiB of inert text and got the
refusal, the second built an over-long-URL refusal and got a 3 MiB page.

Ceiling: genuinely visible text over 2 MiB is still refused (the deliberate trade), and a text page
still shares the page cap — the review's separate suggestion of a higher bound or truncation for
`view.rs` is not taken here. The clip is on displayed text, not on the retry target.

Review: 20261211T210550Z-staging-f0dc329-review.md items 1 and 2. Date: 2026-12-12.

## D159: a refused or non-secure `Set-Cookie` keeps the cookie it replaced, and a `Secure` cookie keeps its flag

Why: an audit of `crates/meow-net/src/lib.rs`. `cookie_store` 0.22.1 files a host-only cookie and a
`Domain=` cookie of the same name under one `(domain, path, name)` key, and ureq files every `Set-Cookie`
inside `call()`, before `send_once` sees the response. So (a) a sibling subdomain's
`sid=v; Domain=example.com; Path=/` replaces the apex's host-only `sid`; (b) a refused
`__Host-sid=x; Domain=example.com; Path=/` either replaces the real `__Host-sid` or, with `Max-Age=0`,
expires it, and `drop_prefixed_cookies` then deletes the entry — a forced logout; and (c) a response over
http overwrites a `Secure` cookie, which 6265bis 5.4 forbids. The root of (c) is worse: ureq files a
response's cookies through `cookie_store`'s `From<Cookie> for RawCookie`, which keeps only the name,
value, domain, path and expiry, so the `Secure` flag never reaches the jar and a `Secure` cookie is sent
over http in the first place.

How: before each hop, `hop_cookie_snapshot` records the cookies filed under the hop's host or a parent of
it, each as the `Set-Cookie` string that files it again (the jar exposes no key, so the domain and path
are read back with `get` over the parent domains and the paths the jar names). After `call()` and the
existing drops — kept in order — `keep_cookie_attributes` (then `keep_secure_cookies`) re-files this
response's kept `Secure` values through the jar's own `Cookie::parse`, which keeps the flag; then
`restore_clobbered_cookies` files a snapshot value back under its own domain and path when the header
was refused by the prefix or public-suffix rule, came over http for a `Secure` cookie, or carried a
`Domain=` replacing a host-only one. `cap_cookies` still runs last. Tests first: four cases in `crates/meow-net/tests/redirect_proxy.rs`
(the apex host-only cookie vs a subdomain's `Domain=` cookie; a refused `__Host-` with and without
`Max-Age=0`; an http overwrite of a `Secure` cookie) were red on the pre-fix tree, showing the attacker's
value or an empty `Cookie` header, and pass now.

Ceiling: a `Domain=` cookie that replaces a host-only one always leaves the host-only one in place —
`cookie_store` cannot hold both — so a site that sets a host-only cookie and then a `Domain=` cookie of
the same name on its own host loses the second. A host-only cookie filed under a request URL's default
path that no other cookie names is not snapshotted. `HttpOnly` and `SameSite` are still dropped by the
same ureq path, but nothing enforces them here, so only `Secure` is re-filed.

Review: audit of the cookie jar (hermes/audit-cookie-overwrite). Date: 2026-12-12.
## D161: a cwd file whose name reads as a host does not shadow it

Why: `parse_entry` let "a path that exists" win before the host reading. A download's name comes from
`Content-Disposition`, and an extracted archive or a clone can hold anything, so a file named
`paypal.com` in the working directory made typing `paypal.com` open `file:///<cwd>/paypal.com` —
attacker HTML in a file origin, with file sub-resources allowed, and only the page-chosen title on
screen. Firefox and Chrome take only explicit paths as files.

How: a cwd file still beats a search reading ("notes", "my notes.txt": no dot, or whitespace) but not
a host reading — a dot, no whitespace, no `/` or `\`, and not starting with `.` or `~`. Such an entry
is a host, so `example.com` loads `https://example.com/` even when a file of that name is present; the
file needs `./example.com` or an absolute path. `reads_as_host` holds the predicate; item 3 of
`parse_entry`'s contract is updated.

Verify: `crates/meow-nav/tests/history.rs` adds
`a_cwd_file_named_like_a_host_does_not_shadow_the_host`, which was RED first (`example.com` with a
file of that name opened the file) and GREEN after, for both `example.com` (host) and `./example.com`
(file); `entry_local_paths` now uses `./page.html` for the relative-file case, and
`an_existing_path_beats_a_search` ("notes", "my notes.txt") still passes. Date: 2026-12-12.
## D162: a form's `target=_blank` rides on its submit, not on the click that started it

Why: M5's `target=_blank` form submitted in place, although a `target=_blank` link opened a background tab.
Blitz's `NavigationOptions` has no target, so the shell never saw what the form asked for.

How: `snapshot_form`, already taken before the event reaches Blitz for the D70 data set, also reads `formtarget`
on the clicked submit control or the form's `target`, and stores a `_blank` flag (trimmed, case-insensitive as for
links) beside the data set. `LinkNav::navigate_to` puts that flag on the queued `NavRequest`, only for a form
submit — a link inside a form carries no content type and cannot inherit the form's target. `main.rs` routes such a
request through `Navigator::open_form_next`, which uses a sibling navigator and the same GET/POST rules: the URL
cap, scheme refusal, the encoded body and content type, the cross-site `doc_url` and the POST history mark are
unchanged. The new tab's history starts at the result; the submitting tab keeps its document and URL.

Ceiling: only `_blank` opens a tab. A named target, `_self`, `_parent` and `_top` still submit in place, and there is
no `window.opener` (as for a `target=_blank` link, D146). `target=_blank` on a control with `formtarget=_self`
submits in place: the control wins.

Verify: `crates/meow-shell/tests/tabs_forms.rs::a_target_blank_form_opens_a_background_tab_and_leaves_this_one`
is RED on the old code (`NavRequest` had no `new_tab`), and checks a blank GET and POST in new tabs with their own
history, plus `_self` and target-less replaces. `a_form_target_is_consumed_by_the_navigation_that_follows_it` is RED
with a short-circuiting `content_type.is_some() && take_form_new_tab()`: a script navigation left the mark for a
later `form.submit()`, which then opened a tab. Number: D158 is already used twice on staging, so this is D159.
Date: 2026-12-12.
## D163: CSP3's parse quirks — first directive wins, `'unsafe-inline'` yields to a nonce or hash, and `'strict-dynamic'` is read

Why: an audit of `crates/meow-net/src/lib.rs`. `Policy::parse` kept the *last* `script-src`, so
`script-src 'none'; script-src *` allowed everything; a future policy could reopen what the first half
closed. `allows_inline` returned true whenever `'unsafe-inline'` was listed, even next to a nonce, so the
common strict policy `'nonce-R' 'unsafe-inline' 'strict-dynamic' https:` ran every inline script, injected
ones included. `'strict-dynamic'` was not read at all, so `https:` also admitted any https script, and
`allows_external` had no nonce argument, so `script-src 'nonce-R'` refused every `<script src>` that
carried the nonce (the two callers are `crates/meow-js/src/lib.rs`).

How: `Policy::parse` keeps the first `script-src` and the first `default-src` (`script-src` still wins
over `default-src`). A `'sha256-…'`/`'sha384-…'`/`'sha512-…'` token — recognised by `is_hash_source`,
never matched, only remembered as `has_hash` — and a `'nonce-…'` source both make `allows_inline` ignore
`'unsafe-inline'`; a nonce still admits its own script. `'strict-dynamic'` parses to a new
`Source::StrictDynamic` that matches no URL, and when present `allows_inline` ignores `'unsafe-inline'`
and `allows_external` ignores host, scheme, `'self'` and `*` (only a nonce admits an external script
then). `allows_external` now takes the element's `nonce`; both `meow-js` call sites — `allowed_by_policy`
for parsed scripts and the added-script path — pass it. The fail-open rule is unchanged: a list whose
every token this build cannot judge still parses to `sources: None`.

Tests first: three cases in `crates/meow-net/tests/csp_policy.rs` (a repeated `script-src`, and
`'unsafe-inline'` beside a nonce for inline and for external under `'strict-dynamic'`) failed on the old
tree with "a second script-src reopened the first", "an inline script without the nonce ran" and "https:
still admitted an https script"; a fourth pins that a nonced external script is authorised, and
`crates/meow-js/tests/script_fetch.rs` (a nonced `<script src>` runs under `script-src 'nonce-R'`) was red
because the fetch never happened. All pass now.

Ceiling: `'strict-dynamic'` here ignores the four expressions the audit named and, as CSP3 says, admits
a script the page's own script adds whatever its URL (`allows_added_external`); a parser-inserted script
still needs the nonce. Hashes are never verified, so a hash-only policy still fails open, and `has_hash`
only suppresses `'unsafe-inline'`. KNOWN_ISSUES keeps the rest.

Review: audit of the script-src parse (hermes/audit-csp-parse). Date: 2026-12-12.

## D164: blitz-dom's `file-input` feature stays off

Why: D18 left blitz-dom's `default` on, and `default` includes `file-input`. Blitz builds that input's
button and label children only when an `<input type=file>` is inserted; a script that retypes an
existing input with `setAttribute('type','file')` never builds them. The click default action still
indexes those children, so one pointer click panicked in `events/pointer.rs:785` and the window's panic
hook (D17) exited 1: a hostile page plus one click closed the browser. A picked file was also written
as a full local path into the page-readable `value` attribute. The feature buys nothing here:
`interact.rs` leaves file inputs out of the form data set (D70) and no file part is sent.

How: the workspace dependency is now `default-features = false` with the features named explicitly —
`svg`, `woff`, `accessibility`, `system-fonts`, `custom-widget`, `text-transform-icu`, and D18's
`floats` and `complex-scripts`. That is D18's set with `file-input` removed; this workspace line is
what enables the feature (blitz-shell, blitz-html and blitz-paint already take blitz-dom with defaults
off). Enter on a focused file input reaches no default action either way; the click path is the crash.

Verify: `crates/meow-shell/tests/js_events.rs` adds
`a_file_input_added_by_a_script_is_inert_when_activated`: `build_page` runs the retyping script,
focus plus Enter and a pointer click then leave the document and the link queue alone. It was RED on
the old feature set (`index out of bounds: the len is 0 but the index is 1` at `pointer.rs:785:69`)
and GREEN after this change. Review: audit of a script-retyped file input (hermes/audit-file-input-crash).
Date: 2026-12-12.
## D165: the text cap's inert-text exemption is enforced by a UA `!important` sheet

Why: efc3ebc review 1. 9a394da stopped the J3 text cap counting text under script, style, template and
noscript, on the grounds that layout never lays it out. That holds only while those elements are
`display: none`, and blitz's UA rule for them is not `!important` (`default.css`: `script, …, title {
display: none; }`), so an author rule `script{display:block}` beat it. A big `<script type=text/plain>`
(under the body cap, no JS) was then laid out after the cap had skipped it — tens of MiB at about 5 s
per MiB on the window thread, out of reach of the JS budget, where on the pre-9a394da tree the same page
was refused at 2 MiB.

How: every page document is built with a second UA sheet, `script, style, template, noscript { display:
none !important; }` (`meow_shell::inert_text_ua_sheet`, added to `page_config`). A UA `!important`
declaration outranks every author declaration in the cascade, so the exemption is true whatever the
page asks; `measure`'s four-way skip is unchanged, and the usability half (large inline JSON or CSS
does not refuse a page whose visible text is small) still holds.

Verify: `crates/meow-shell/tests/deep_pages.rs` adds `an_author_rule_cannot_lay_out_text_the_cap_skips`.
It was RED first — under `script,style,template,noscript{display:block}` the script's computed display
was not `none`, and resolving the 2 MiB page took 10 s — and GREEN after. Date: 2026-12-12.

## D166: one document's decoded images share a 512 MiB pixel budget

Why: D105 refused a single image over 4096 x 4096, but Blitz decodes every smaller image to RGBA and
holds it in the document's image cache for the document's life, keyed by URL. A hundred `<img>` tags
with distinct query strings on one 50 KB one-colour 4096 x 4096 PNG kept about 6.4 GiB, killed every
tab and left the next launch with an unclean session. The per-image cap checked only one image at a
time, and the body cap checked compressed bytes, not the decoded buffer.

How: `MeowNetProvider` gets an `AtomicU64` of pixels admitted and a budget of
`MAX_IMAGE_PIXELS_PER_DOCUMENT` = 128 * 1024 * 1024 pixels (512 MiB of RGBA). A document gets one
provider (`meow-shell/src/lib.rs`), so the counter is per document. `image_size` now returns the
declared size for any image whose header carries one, rather than only for an oversized image;
the provider keeps the old per-image refusal, then charges the declared pixels with a compare-exchange
loop. An image that would pass the budget is refused with an error naming the budget; a failed image
is never charged. Headers with no readable size keep the old path. Smallest choice: `oversized_image`
keeps its D105 contract and wrapper, so the format tests and the shell-side cap test stay as they are.

Verify: `crates/meow-net/tests/provider.rs::a_document_image_budget_refuses_the_image_that_would_exceed_it`
was RED with no `with_image_budget` constructor, then GREEN: a test-only 9-pixel budget admits two
2 x 2 PNGs served under distinct query strings and refuses the third with `over the document's 9 pixel
budget`. Date: 2026-12-13.

## D167: an HSTS host's certificate error has no way through, and an accepted certificate's HSTS is ignored

Why: two RFC 6797 rules the shell broke. (1) Section 12.1: a host with a live `Strict-Transport-Security`
entry must not let the user override a certificate error, but every certificate failure became the
overridable page (D81) and "Continue anyway" accepted it — so the one host that asked to be reached over
https only was the one a user could click through. (2) Section 8.1: a header received on a connection with
a certificate error is ignored, so an accepted (unverified) server's `max-age=0` must not delete the
entry; on this base that half was already fixed by D157 (`send_once` calls `hsts::observe` only when
`accepted_host(&current)` is false), so it needed a regression test rather than a second fix.

How: `meow_net::hsts_known(host)` answers whether a host has a live entry (its own, or a parent's with
`includeSubDomains`), and a `#[doc(hidden)]` `hsts_seed` lets a test put an entry in without a verified
https load (the self-signed fixtures never can). `LoadError::Certificate` gains `overridable`, set to
`!hsts_known(&host)` in `From<NetError>`; `error_page_html` renders "Continue anyway" only when it is true
and keeps "Go back" either way. The shell's `CertPage` carries `reason` and `overridable`;
`certificate_continue_next` for a non-overridable page re-renders that same page without accepting the
certificate or navigating, so a forced `meow:cert-continue` is a no-op.

Verify: `crates/meow-shell/tests/certificate.rs::a_known_hsts_host_offers_no_certificate_continue` was RED
first (the page carried "Continue anyway" and Continue accepted the certificate), and now checks no
Continue, "Go back" kept, and no acceptance after Continue.
`crates/meow-shell/tests/hsts.rs::a_max_age_zero_from_an_accepted_certificate_leaves_the_entry_in_place`
seeds a live entry, accepts the self-signed server, loads its `max-age=0`, and asserts the entry survives
(it passes on the pre-change tree: D157 already skipped `observe` for an accepted host).

Ceiling: `accept_certificate` itself still accepts a known HSTS host when a caller reaches it directly;
only the shell's page and Continue are gated. The HSTS table is still run-only.

Review: audit of the HSTS/certificate path (hermes/audit-hsts-cert-recourse). Date: 2026-12-12.

## D168: DOM names are capped at 1 KiB and charged to the text budget

Why: audit of `audit-js-dom-budget-names`. J3's text budget counted only what `setAttr`/`setStyle`
copied as values and `create` added as nodes; the *names* went uncounted. Blitz keeps each attribute
and tag name as an atom and stylo keeps custom property names, outside the 64 MiB JS heap, so
`el.setAttribute("a".repeat(1<<20)+i, "")` in a loop, or `style.setProperty("--"+big+i, "x")`, added
about 1 MiB of uncharged native memory per call — gigabytes inside the script budget and its refills.

How: `capped_name` refuses a name over `MAX_NAME_BYTES` (1 KiB) with a `RangeError` ("name is longer
than 1 KiB") in `setAttr`, `setStyle`, `create` and `delAttr`; `setAttr`, `setStyle` and `create` also
charge `name.len()` to the document's text budget. `getAttr` is a read and stays uncharged, and
`delAttr` charges nothing (it frees). 1 KiB is far past any real tag, attribute or property name.

Verify: `crates/meow-js/tests/dom.rs` adds four tests (over-long `setAttribute`, `setProperty`,
`createElement` and `removeAttribute` names are a `RangeError`) and
`dom_names_are_charged_to_the_text_budget`, which spends the budget with 1 MiB values and then lets
1 KiB names tip it. All were RED first (no throw; the name loop finished with no DOM budget error) and
GREEN after. Date: 2026-12-12.
## D169: JS error and console lines are capped at their source

Why: `Js::errors` took a whole page-controlled string per handler, timer and microtask error. A page
could throw a 16 MiB string on a zero-delay interval and grow the list (and stderr) by hundreds of MiB
per second; production never drains the list the way `meow-shell`'s unused `PageDoc::take_js_errors`
would. `console.log` of any size was likewise written whole to stderr.

How: `meow-js` caps at the two ingest points, not at `start`. `push_error` keeps only the newest 64
entries and `cut_log` reduces each to `MAX_LOG_BYTES` (4 KiB) with `LOG_CUT` (`...(cut)`) in place of
the tail. `write_line` — the seam every stderr line goes through, including `to_stderr` — applies the
same cut after `sanitize`. A line at or below the cap is borrowed unchanged and a line already cut is
short enough to pass through again, so `start` re-logging retained errors cannot add a second marker.
The first `MAX_LOG_BYTES - LOG_CUT.len()` bytes keep their exact format, which the error tests match.

Verify: `crates/meow-js/tests/events.rs` adds `a_throwing_interval_cannot_keep_unbounded_error_strings`
(200 ticks, `<= 64` entries, each `<= 4096` bytes) and `a_huge_console_line_is_cut_before_it_reaches_stderr`
(one line `<= 4096` bytes through `write_line`). Both were RED before the change (`kept 200 errors`;
`the line kept 1048598 bytes`) and GREEN after. Review: audit of unbounded JS error logging
(hermes/audit-js-error-log). Date: 2026-12-13.
## D170: a certificate exception is for the certificate it showed, not for whatever that server sends next

Why: D81 keys the exception by host:port for the whole run, and the agent that serves an accepted
host was built with `disable_verification`, so after one accepted bad certificate *any* certificate
that host:port presents is accepted silently — a different MITM certificate on another network, or
another site's page loading that server as a sub-resource. Firefox binds the exception to the
certificate it showed, and a certificate is what the user actually judged.

First checked, before writing any of this: ureq 3.6.0's `TlsConfig` cannot take a verifier of its
own (`disable_verification` and `root_certs` are the whole surface), and `RustlsConnector` keeps its
`ClientConfig` private. But `ureq::unversioned::transport::Connector` is public and chainable, and
`Agent::with_parts` takes a connector, so a crate can supply its own rustls wrapper without a fork
and without a patched dependency. That is the smallest hook that exists, and it is the one taken.

How: `crates/meow-net/src/lib.rs` now builds every agent on `()
.chain(ConnectProxyConnector).chain(TcpConnector).chain(PinnedTlsConnector)` — the chain ureq builds
by default — which does exactly what ureq's own rustls connector does (Mozilla's roots via
`webpki-roots`, no client certificate, same buffers, same transport shape, same error wrapping) with
`PinnedVerifier` in place of the stock verifier. `PinnedVerifier` runs `WebPkiServerVerifier`
unchanged; only when that refuses a chain does it check whether the end-entity certificate's SHA-256
is the one the user accepted for this host:port. Signature verification is still rustls's own, so an
accepted certificate still has to prove possession of its key; a chain that verifies normally is
accepted as before, so a server that fixes its certificate needs no second exception.
`disable_verification` is gone from this crate: nothing turns verification off any more.

The fingerprint then travels with the failure, not with the server. The verifier leaves the leaf on a
per-connection slot; when `complete_io` fails, the connector wraps rustls's own error in
`HandshakeRefusal { fingerprint, inner }` (its `Display` is the inner error's, so the page's words do
not change) and `CertificateFailure::fingerprint` reads it from that error. `LoadError::Certificate`
and the shell's `CertPage` carry it through, and `accept_certificate(host, port, fingerprint)` takes
it from the page that was clicked. It was built the other way first — the acceptance reading a
"last refused certificate" map per server — and that is a hole: any page can drive a failing request
to the same server and overwrite the entry between the certificate page appearing and the click, so
the click would accept a certificate the page never showed.
`a_failed_request_cannot_choose_which_certificate_continue_accepts` reproduces it and fails on that
version.

Ceiling: one certificate per server, so a server that legitimately rotates its certificate asks
again; the exception names the leaf, not the chain; a failure whose certificate did not come through
this crate's connector carries `fingerprint: None`, and then a click accepts nothing (only a test's
own agent can produce such an error); the rustls configuration is built per connection rather than per
agent (`// shortcut:` in the code), which costs a root-store copy and nothing measurable in a
handshake; `RootCerts` is read for Mozilla's roots only, so a configuration naming its own roots (or
`PlatformVerifier`, not a feature of this build) panics as ureq does, and nothing in this workspace
sets either; and the chain has no SOCKS connector — that feature is not enabled in this workspace, so
ureq's own default chain does not have one either, while an `http_proxy` `CONNECT` proxy still works
(`tests/redirect_proxy.rs`, which failed first when this chain went in without it).

Verify: `crates/meow-shell/tests/certificate.rs`,
`an_accepted_certificate_does_not_cover_a_different_certificate_for_that_server`, serves one
host:port with `fixtures/cert.der`, accepts it from the certificate page, then puts
`fixtures/cert2.der` (a different self-signed certificate, added here) on the same host:port and
requires the second to be refused with a page of its own — it failed before the fix, when the body of
the second server loaded. `a_failed_request_cannot_choose_which_certificate_continue_accepts` swaps
the server and drives a refused request to it while the first certificate page is on screen, then
requires the click to still be refused — it failed on the map version. The same file asserts the
fingerprint a failure carries is the fixture's SHA-256, meow-net's own tests cover that an acceptance
covers exactly the certificate it names and the digest itself, and `https://example.com` still
verifies, while `self-signed.badssl.com` and `wrong.host.badssl.com` still fail with rustls's own
words (checked by hand with `meow dump`).

Number: D168 is the newest entry on staging, so this is D169.
Date: 2026-12-12.
## D171: the trust anchors are Mozilla's root list bundled into the binary, and a release names it

Why: the TLS trust decision was recorded nowhere. ureq 3.6.0's default `rustls` feature resolves to
`rustls-webpki-roots`, so verification runs against Mozilla's root list as the `webpki-roots` crate
froze it — 1.0.12 in this Cargo.lock — compiled into the binary; `rustls-platform-verifier` is not a
dependency of this tree, and no OCSP or CRL check exists in the path. That is a real choice with real
consequences, and none of it was written down: a CA Mozilla distrusts later stays trusted until the
crate is bumped, locally added CAs are refused (the certificate interstitial, D81, is the only way
through), and nothing says when the list is refreshed.

How: the decision is recorded and made visible, with no runtime change. This entry names the anchors
and the update rule: **`cargo update -p webpki-roots` before each release** — the crate is not a
direct dependency, it arrives through ureq's `rustls` feature, so that update is what refreshes the
root list and nothing else moves it. `docs/KNOWN_ISSUES.md` records that revocation is not checked at
all. `scripts/release.sh` prints `release: webpki-roots <version>`, read out of `Cargo.lock` with
`sed`, so every release log names the root list its tarball carries.

Ceiling: the list is only as fresh as the crate, so the gap between a CA being distrusted and this
browser stopping trusting it is a release cycle plus a dependency bump, and no revocation status is
consulted in between. There is no API to add a CA (a test or a corporate proxy cannot install one; the
interstitial is the recourse). Reading the OS store via `rustls-platform-verifier`, or adding a
revocation check, are separate decisions and are out of scope here — and taking either would change
what the guard below proves.

Verify: no runtime code changed, so the guard is the existing
`crates/meow-shell/tests/certificate.rs`: a self-signed server must still be refused with a page that
offers a way through, and its module comment now names the bundled store as the reason. The release
line was checked by running `scripts/release.sh` with a stub `cargo` in a copied tree (throwaway, not
committed): without the new lines the log had no `webpki-roots` line, with them it prints
`release: webpki-roots 1.0.12`, and an empty `Cargo.lock` entry makes it fail rather than print
nothing.

Number: D165 is the newest entry on staging; nothing else in this tree claims D166.
Date: 2026-12-13.
## D172: a navigation does not carry the target site's `SameSite=Strict` cookies

Why: `cookie_store` 0.22.1 stores a cookie's `SameSite` setting but enforces none of it, and every
top-level hop shares one jar (`send_once`), so a navigation another site started — a link, `location=`,
a GET form, a redirect chain — carried this site's `SameSite=Strict` cookies. Strict is exactly the
setting a GET endpoint relies on for CSRF, so any page could trigger a state-changing GET with the
user's session. Cross-site POSTs and sub-resources were already covered (S4, D73); the navigation was
the gap.

How: `load_document_from(initiator, target)` names the page that started the navigation;
`load_document` is the typed-URL path (`None`). `Route` carries the initiator to `send_once`, which,
before each hop cross-site to it (`site::same_site`), snapshots and removes the jar's
`SameSite=Strict` cookies (`withhold_strict_cookies`) and puts them back once the hop's response has
been filed (`restore_withheld_cookies`), skipping a key the response itself set. ureq's store drops
`SameSite` on the way in, as it dropped `Secure` (S-c), so `keep_secure_cookies` becomes
`keep_cookie_attributes` and files a `Secure` or `SameSite` value again through the jar's
`Cookie::parse`; only then can the snapshot name a Strict cookie. meow-shell passes the current page's
URL (`page_initiator`) for a link, a script and a form, and `None` for a typed URL, a bookmark
(`meow://…`, not a site) and a history move.

Smallest choice: the initiator is fixed for the whole load, so a redirect chain keeps the original
page's site as the initiator, which is the top-level site a browser uses. `certificate_continue_next`
still goes through `go_next`, so a `Continue anyway` click is judged like a link from the page on
screen.

Reload (5.2): `land` remembers the initiator that produced the page on screen (`reload_initiator` in
the shell), and `reload_next` passes it again, so a UI reload of a page reached cross-site keeps
withholding its Strict cookies; a typed load or a move lands with `None`, so a reload of that page
sends them.

Verify: `crates/meow-net/tests/cookies.rs` adds
`a_cross_site_initiator_withholds_strict_cookies_but_not_lax_ones` (RED first: a Strict cookie went out
on a cross-site navigation) and `a_same_site_initiator_and_no_initiator_send_both_cookies`.
`crates/meow-shell/tests/samesite.rs::a_cross_site_link_and_its_reload_do_not_send_the_strict_cookie`
was RED on the reload half and GREEN after. Date: 2026-12-13.

## D173: `meow dump` output is linear in the node count, and bidi controls are escaped

Why: the dump indented two spaces per nesting level, so its size grew with the square of the depth —
100 000 nested `<span>` (600 KB in) printed about 10 GB and 1 000 000 about 1 TB, so `meow dump <url> >
out.txt` on a hostile page filled the disk while memory stayed flat. And `escape_controls` escaped only
`is_control` characters, so bidi embeddings, overrides and isolates (U+202A-202E, U+2066-2069) in the
title line, a tag, an attribute or a doctype name reached the terminal and could reorder what the user
read.

How: `pad` stops indenting at `MAX_INDENT` (100 levels, 200 spaces) and prefixes a deeper line with
`[depth N] `, so the output is linear and the depth is still readable. `escape_controls` now escapes the
same class `meow_js::sanitize` does (the same `matches!` line, no dependency); `escape_default` prints
them as `\u{202e}`.

Verify: `crates/meow-cli/src/lib.rs` tests first — 10 000 nested spans printed 100 MB and are now under
4 MB with the deepest line carrying `[depth …]`; a title holding U+202E printed it raw and now prints
`\u{202e}` in the `title: …` line, and tag, attribute and doctype names with U+202E/U+2066 are escaped.
10 000 (not 100 000) is used so the pre-fix run is observable: 100 000 would build about 10 GB.
Date: 2026-12-12.

## D174: a `<script>`'s type is the HTML type, and every dispatched event starts the handler engine

Why: two compatibility gaps in `crates/meow-js`. `classic_source` accepted only the empty string,
`text/javascript` and `application/javascript`, so an explicit `type` naming any of the other 13
essence strings never ran, while a script with no `type` but `language="vbscript"` ran as JavaScript.
And `has_inline_handlers` started an engine only for seven attributes, so a page whose only handler
was `ondblclick`, `onmousedown`, `onmouseup`, `onfocus` or `onblur` got no engine and the handler
silently never ran — although the shell dispatches exactly those types.

How: `script_type` implements HTML "prepare the script element" steps 10-11: the `type` attribute when
it is present (an empty one is JavaScript, and `language` is then ignored), else `text/` + a non-empty
`language`, else JavaScript. The value is stripped of leading and trailing ASCII whitespace and matched
ASCII case-insensitively, as a whole, against MIME Sniffing 4.6's 16 essence strings — so
`text/javascript; charset=utf-8` is a data block, not a classic script (HTML 4.12.1.2). The attribute
list now names every event the shell dispatches to an element: click, dblclick, mousedown, mouseup,
keydown, keyup, input, change, submit, load, focus and blur.

Verify: `crates/meow-js/tests/script_fetch.rs`'s
`the_type_and_language_attributes_decide_which_scripts_are_classic` was RED first (the log ran
`vbscript`), and `crates/meow-js/tests/events.rs`'s
`a_page_whose_only_inline_handler_is_any_dispatched_event_starts_an_engine` was RED at `ondblclick`
with "a page with only ondblclick got no engine". Date: 2026-12-13.

## D175: one page fetches at most 256 external scripts, 32 MiB of them together, within one 15 s deadline

Why: `collect` fetched every parsed `<script src>` before running any and kept every body in `fetched`
at the same time. The count was bounded only by `meow-shell`'s 1,000,000-node cap and each body by
meow-net's 32 MiB, so 300 script tags hold ~10 GiB and the OOM abort kills the whole browser, every
tab. The same fetch runs inside `build_page`, on the window thread, through six workers: with no
deadline for the batch, N stalled scripts freeze the window for ceil(N/6) x 30 s, and Esc cannot
reach it because the page does not exist yet.

How: the budget lives in `collect` and nowhere else. `MAX_EXTERNAL_SCRIPTS` (256 — the same number a
page may add by script) and `MAX_EXTERNAL_BYTES` (32 MiB) are checked before a worker takes a script,
and `SCRIPT_BATCH_TIMEOUT` (15 s, from the start of `collect`) stops the batch taking new ones. What
is left over fails with the reason named — `too many external scripts (over 256)`,
`script bodies over 32 MiB`, `script batch past its 15s deadline` — which reaches the page as the
existing per-script error (`meow-js: <src>:0: <why>`), fires `error` on the element, and the page goes
on. `fetch` returns the body's byte size with its text, so the budget counts fetched bytes rather than
the characters they decoded to; the added-script path maps the size away, since `MAX_ADDED_SCRIPTS`
and `MAX_PENDING_FETCHES` already bound it separately.

Ceiling: a body's size is unknown until it arrives, so the byte budget can be overshot by the fetches
already in flight (at most five, each up to 32 MiB); the deadline likewise waits for those, so the
real bound on a stalled batch is 15 s plus one fetch timeout (30 s), not 15 s. The budget is per page
load: a reload starts a fresh one, and a page that genuinely needs more than 256 external scripts has
the rest refused, named, rather than fetched. The count and the budget are per batch, so two frames do
not share them.

Verify: `crates/meow-js/tests/script_budget.rs` — 300 tags against a server with 64-byte bodies must
fetch exactly 256 (it fetched 300 first), 300 tags of 1 MiB bodies must serve at most the 32 MiB budget
plus the in-flight six (it served 300 MiB first), and 300 tags against a server that holds every
request 20 s must return inside the deadline plus one fetch timeout with the workers having taken at
most the six they already had (it was still fetching at 60 s first). The `meow-js` suite, the gate and
the headless proof stay green.

Number: D168 is the newest entry on staging (D167 is the HSTS one); nothing else in this tree claims
D169.

## D176: the cookie cap is two walks of the acceptance order, not one per cookie

Why: `cap_cookies` ran once per response while holding both the shared acceptance order and the shared
jar lock. It ran `order.retain` once per `Set-Cookie` line, and its trim loop rescanned the whole order
— every site's entries — for each cookie it removed. ureq's 64 KiB header cap fits ~3,000 small
`Set-Cookie` lines, which made ~10^7 compares and jar lookups on that one response, and every
first-party request waited behind the lock while it ran. A page could ask for that on every redirect
hop; nothing about the page was malformed.

How: the incoming keys are collected in one walk of the headers into a map, so a cookie the response
names twice keeps its later value in the later place, and one `retain` takes them out of the order
before they are appended. Then one walk of the order rebuilds it without the site's dead cookies and
records the site's live ones with their place and size, so the cap is arithmetic over that list: a
cookie bigger than the whole byte budget is dropped on its own, then the oldest, until both
`MAX_COOKIES` and `MAX_COOKIE_BYTES` hold, and the removals are applied from the back. Other sites'
entries are left where they are. The two walks are counted by a thread-local test instrument,
`ORDER_PASSES`, which is compiled only for tests.

Ceiling: the cap is still per response and per site, so a page that answers with 3,000 cookies every
hop pays the two walks (and the parse of 3,000 lines) per hop, and the jar still holds every site's
cookies under one lock — what is gone is the quadratic factor, not the lock. The order still has to be
remembered here because ureq's jar exposes no creation time and iterates in hash order; that is
unchanged. The oversized-cookie rule is untouched: such a cookie is dropped alone, not the jar around
it.

Verify: `crates/meow-net/src/lib.rs`,
`tests::three_thousand_set_cookies_are_capped_in_two_passes`, seeds one agent's jar with 3,000 cookies,
feeds `cap_cookies` one `HeaderMap` of the same 3,000 `Set-Cookie` values on a fresh order, and holds
two things: the jar ends at `MAX_COOKIES` and the order is walked at most twice. It failed first at
5,822 walks (6.45 s in a debug build, for one response) and passes at 2 (0.13 s). Every test in
`crates/meow-net/tests/cookies.rs` and the crate's unit tests are unchanged and green.

Number: D171 is the newest entry on staging; nothing else in this tree claims D172.
## D177: a cross-site form POST keeps the cookie its response sets

Why: `post_for` ran on `Route::for_document`, so a hop off the document's site was served by a fresh
agent whose jar died with the hop — the POST carried no cookie (D60, correct) and the response's
`Set-Cookie` was thrown away too (not correct). RFC 6265bis 4.1.2.7 says cookies "can be set along
with any top-level navigation, cross-site or otherwise" (storage model 5.7 step 18). Every OIDC
`response_mode=form_post` and SAML POST-binding login lands exactly here: the identity provider's page
posts the assertion back to the app, the app answers with the session cookie, and the app's next page
arrived without a session.

How: `Route` gained a `navigation` flag, set only by the new `Route::for_form_post`, which only
`post_for_with_limit` uses — a sub-resource's or a `fetch()`'s route never sets it, so D30's rule for
third-party responses is unchanged. In the hop loop, a navigation's cross-site hop (a fresh agent and
so no order) now: snapshots the destination jar for the hop URL, files what the hop's jar took from
this response into the jar that outlives the hop — the shared jar, or an accepted host's own (D81) —
with `insert` at the hop URL, and runs the rest of the pipeline there instead of on the throwaway jar
— public-suffix drop, prefix drop, attribute re-filing, `restore_clobbered_cookies` against that
snapshot (so the response cannot illegally overwrite a jarred cookie), and the cap under the
destination jar's order. The POST itself still carries nothing, and a same-site hop is unchanged (it
already used the shared jar).

Ceiling: the hop's *request* still sends no cookies, so a flow that needs one on the cross-site POST
itself — an OIDC `state` or correlation cookie filed `SameSite=None` — stays broken, which
`docs/KNOWN_ISSUES.md` now records; a browser would send those. The redirect that answers the POST is
the same navigation, so the page reached by that 303 is still served by a fresh agent and sees no
cookie — it is the next top-level navigation that has it. A hop to a host whose certificate the user
accepted files into that host's own jar (D81), like its other loads, so the cookie never reaches the
jar verified connections use.

Verify: `crates/meow-net/tests/cookies.rs`,
`a_cross_site_form_post_keeps_the_cookie_its_response_sets` — a page on one site posts to another, the
target answers `303 See Other` with `Set-Cookie: sid_sso=1`, and the app's next top-level GET must
carry it, while the POST itself must not. It failed first with "the app's next page had no session
cookie: []" and passes now; the other twelve tests in that file, including the third-party sub-resource
one, are unchanged and green, as is the rest of the crate's suite.

Number: D172 is the newest entry on staging; nothing else in this tree claims D173.
Date: 2026-12-13.
## D178: `filename*` wins over `filename` wherever it appears, and a malformed one is ignored

Why: `header_filename` returned the first `filename`/`filename*` parameter it met, so a server that
sent `attachment; filename="a.pdf"; filename*=UTF-8''b%20c.pdf` saved `a.pdf`. RFC 6266 4.3 says
`filename*` names the file whenever both are present, whatever the order.

How: the scan remembers the first non-empty `filename` and keeps looking; a `filename*` is used as soon
as one parses as an RFC 5987 ext-value (the `charset''` prefix before an all-ASCII, percent-encoded
payload whose every `%` carries two hex digits), and only when none does the remembered `filename` win.
A malformed ext-value is ignored rather than decoded leniently, so `filename*=UTF-8''b%2` falls back to
`filename`, and a value without the `charset''` shape (`filename*=plain.pdf`, or a non-empty language
part) is malformed too. The result still goes through `sanitize` and `truncate`.

Verify: `crates/meow-nav/src/download.rs::filename_star_wins_over_filename_in_either_order` was RED
first (the `filename`-first order saved `a.pdf`) and GREEN after, for both orders plus the malformed
fallback. Date: 2026-12-13.

## D179: only http(s) and plain paths get a base URL, and the shell's pages share one escaper

Why: `base_url` treated every non-http target as a local path, so the internal `meow://start`,
`meow://history`, `meow://bookmarks` and `meow://help` documents were built with a
`file:///<cwd>/meow:/…` base and a `MeowNetProvider` that serves `file://`. Nothing hostile reached
them (the store escapes titles and URLs), but an internal page should carry no file origin at all. The
shell also had four copies of the same HTML escaper, the node-count refusal page reused the nesting
page's title, and the D129 comment described a refill rate the code no longer applies.

How: `base_url` parses the target; only `http`/`https` keep it as their own base, any other scheme gets
`None` (the internal pages, and `file:` — a local file is named by its path, which still becomes a
`file:` URL), and a target that does not parse as a URL is a path, made absolute.
`meow_nav::view::escape` is public and is the one escaper `nav`, `store` and `help` use; it already
escapes both quotes, so `store`'s attribute-only `'` escape is covered. `refusal_nodes` now titles its
page for `MAX_NODES`, and the main-window comment says a background tab is never ticked.

Verify: `crates/meow-shell/src/lib.rs::base_url_takes_only_http_https_or_a_plain_path` was RED first
(`meow://start` produced a file URL) and GREEN after;
`crates/meow-shell/src/depth.rs::the_node_refusal_names_the_node_limit` was RED on the old title and
GREEN after. Date: 2026-12-13.

## D180: a `fetch()` is checked against the document's origin, and meow-net has one way to ask for each thing

Why: `fetch_page` is the one call a page's `fetch()` goes through, and it took the document's URL only
for `Origin` and the cache partition. The origin a request had to stay on was read from the *request*
URL, so the check held redirects to where they started and never asked whether the start was the
document's origin at all: a caller that forgot to compare (meow-js does compare today) fetched another
origin's bytes from the shared jar, cache and cookies. The public API also offered two ways to do what
it should: `post`/`post_with_limit`, which send a cross-site POST on the shared jar — a navigation's
job, and the shared jar is what a navigation must not use (D60/D173) — and `MeowNetProvider::new` with
`Default`, a provider with no document, which every real caller has to replace with `new_for` anyway.
`cookie_key` was `cap_key` with the `Domain` attribute required, a second copy of the same parser.

How: the origin is now `site::origin` of the document for a `Jar::ForDocument` route, and the request
is compared with it before the cache is asked and before anything is sent; redirect hops are held to
the same origin as before. A caller that forgets is refused, not served. `post`/`post_with_limit`,
`MeowNetProvider::new` and `impl Default for MeowNetProvider` are gone; the tests name a document and
use `post_for`/`post_for_with_limit`/`new_for`. `cap_key` is the one parser and reports whether the
value named a `Domain` attribute, so `claims_public_suffix` can keep the public-suffix rule off a
host-only cookie. The `.lock().unwrap()` calls in `cap_cookies` and `hsts` take a poisoned mutex's
contents instead of panicking, like the rest of the crate: one panic while holding the lock must not
turn every later request into a panic.

Ceiling: `post_for` still exists and still takes a document URL from its caller, so a caller can name
the wrong document; the check catches a request on another origin, not a wrong document on the right
one. A `file://` document has no origin to compare, so those requests are unchecked as before. The
provider still has `with_limit`, which takes a document URL too.

Verify: `crates/meow-net/tests/net.rs`,
`fetch_page_refuses_a_cross_origin_request_before_it_is_sent`, binds a listener on a second loopback
host, calls `fetch_page` with a document on the first, and asserts the error names the origin and the
listener saw no connection. It failed first by sending the request and answering 200. `cargo test -p
meow-net` is green, including every migrated test in `post.rs`, `headers.rs`, `http_cache.rs`,
`redirects.rs`, `cookies.rs` and `provider.rs`.

Number: D176 is the newest entry on staging; nothing else in this tree claims D177.
Date: 2026-12-13.

## D181: `localStorage` writes are batched per second from a Rust-owned map

Why: every `setItem` and `removeItem` re-read the origin's whole file (up to 5 MiB), parsed it,
stringified it, scanned the storage directory for the total cap, wrote the whole file and renamed it,
all synchronously on the window thread. A visible page at the refill rate could sustain tens of MB/s
of disk writes for as long as it stayed open, and 1,000 small writes in one script hit the 2 s script
budget before they finished.

How: `meow-js`'s `Storage` owns the origin's map, its quota bytes, a dirty bit and the last write time.
`storeGet`/`storeSet`/`storeRemove`/`storeClear`/`storeKeys` read and change that map; `storeSet` checks
the per-origin quota and the total cap before it changes anything, and a refusal leaves the map alone.
The prelude seeds the map from the file once and then reads only the natives; `sessionStorage` stays in
JS. The first change after loading is written at once, so an unwritable directory still throws inside
`setItem` as before; every later change is flushed at most once a second from `Js::tick` and once when
the `Js` is dropped. The origin line, atomic write, 0600 files, total cap and aside logic are unchanged.

Verify: `crates/meow-js/tests/localstorage.rs::a_thousand_set_items_write_the_file_at_most_twice` runs
1,000 `setItem` calls in one script and counts `write_atomic` calls through a `#[doc(hidden)]` thread
seam: at most two writes, and the last key is on disk. It was RED before (the calls exhausted the script
budget rewriting the growing file) and GREEN after. Date: 2026-12-13. Review: audit of per-change
storage writes (hermes/audit-js-storage-writes).
## D182: Enter on a scriptless page's link goes through `LinkNav`, and a navigation loop keeps one request

Why: `PageDoc::activate` handed a focused link back as `Activation::Link` when the page had no engine,
and the window then called the synchronous `Navigator::go`, which ran the whole load on the event loop:
a slow server froze the window for its 30 s timeout, Esc could not stop it, and a download was saved
with no stop flag. This covered the generated history, bookmarks, start and error pages. And
`LinkNav::navigate_to` pushed every request, so a script setting `location.href` in a loop queued one
URL per call (each up to the 2 MiB cap) until the next wake — hundreds of MiB outside the engine's
memory budget, though only the newest request per document is ever used.

How: the scriptless arm is gone, so the synthetic click takes the same path as a mouse click and the
link arrives through `LinkNav`; the window's remaining `Activation::Link` arm uses `go_next` +
`apply_next`, so no Enter navigation runs on the event loop. `navigate_to` drops the queued request from
the same document before pushing the new one, which is the only one `take_last_for` would use. Three
tests expected several queued requests from one document and now express the same behaviour under the
rule: the two click tests drain between clicks, and the `location.replace`/`reload`/`document.location`
test runs each API on a page of its own.

Verify: `crates/meow-shell/tests/activate.rs::enter_on_a_scriptless_pages_link_queues_it_for_the_loop`
was RED (`Activation::Link` instead of `Clicked`) and
`crates/meow-shell/tests/interaction.rs::a_loop_of_navigations_from_one_document_leaves_one_request` was
RED (`the queue kept 10000 requests`); both are green. Date: 2026-12-13.
## D183: the after-promotion review's security and crash fixes

Why: three findings from the 08c4a5f review. (1) An HSTS entry learned (or widened with
`includeSubDomains`) after the user accepted a certificate exception left that exception in force,
although RFC 6797 12.1 gives no recourse on a host that asked for https only. (2) `<iframe srcdoc>` and
fetched frames are parsed by blitz through the HTML provider, a path that never saw the shell's depth,
node and text caps, so an iframe could build the tree the top-level page is refused for. (3) A
`target=_blank` form started its POST even when the tab strip was full, and `poll_load` then discarded
the result.

How: `hsts::remember` calls `forget_certificates_under` whenever it inserts an entry or widens one to
cover subdomains. `meow-shell`'s `page_config` installs `GuardedHtmlProvider`: it adds the inert-text
UA sheet, refuses a sub-document over `MAX_DEPTH`/`MAX_NODES` before parsing it, and replaces one over
`MAX_TEXT_BYTES` after parsing with an empty document. The `target=_blank` branch checks the strip
before `open_form_next`, exactly as `open_background` does.

Verify: `crates/meow-net/src/hsts.rs::learning_hsts_drops_a_certificate_exception_it_covers` was RED
first (the exception stayed in force) and GREEN after;
`crates/meow-shell/tests/deep_pages.rs::an_iframe_cannot_bypass_the_depth_cap` was RED first (it built
an 8196-level sub-tree past the 8192 cap) and GREEN after; the main-window unit test
`a_full_tab_strip_refuses_a_background_tab` covers the form guard. Date: 2026-12-13. Review:
20261213T010827Z staging 08c4a5f (items 3, 5 and pre-review item 1).

Review 80052db blockers: `flush` no longer clears the map when `cleared` is set — after `clear()` the map
already holds exactly the keys set since then — and `merge_with_file` checks each touched key's candidate
merged map against `STORAGE_QUOTA` and `storage_fits` before accepting it; a refused key keeps the file's
entry and is logged once by `tick`/`Drop`, while removals always apply. Tests:
`two_tabs_cannot_merge_past_the_origin_quota` was RED at 6,291,480 bytes against the 5,242,880 byte quota
and GREEN after; `clear_then_set_in_one_batch_keeps_the_new_value` was RED with `{}` and GREEN after.
Date: 2026-12-13. Review: 20261213T074630Z staging 80052db.
## D184: the Strict snapshot probes every directory of the request path

Why: the cross-site `SameSite=Strict` withholding (D167) named a cookie only if the pre-request
snapshot could find it. The snapshot tried `/`, the request's own default path and the paths other
cookies explicitly name, so a Strict host-only cookie set from `/a/set` without a `Path` attribute —
filed under `/a` (RFC 6265 5.1.4) — was withheld on a request to `/a/b` (whose default path is `/a`)
but not on a request to `/a/b/c` (whose default path is `/a/b`, which does not name it). The cookie
still matches `/a/b/c` by path, so a cross-site navigation sent it: the CSRF defence the attribute
promises was absent for any page served below the directory that set it.

How: `path_candidates` returns the request's own path and every directory above it (`/a/b/c`, `/a/b`,
`/a`, `/`), and the snapshot probes all of them. Every cookie the jar would send to the hop has a
stored path that is the request path or one of its ancestors, so the snapshot now names all of them;
the withhold/restore key and text are unchanged. The paths the rest of the jar names were dropped
with the O(jar × paths) cost (033ffbc review 2): a pathless cookie filed under a directory this
request cannot carry is not one the hop would send.

Verify: `crates/meow-net/tests/cookies.rs::a_strict_cookie_filed_under_an_unmentioned_directory_is_still_withheld`
was RED first (`["ssa_strict=1"]` went out on the cross-site hop) and GREEN after. Date: 2026-12-13.
Review: 20261213T032421Z staging 9113478 (carried-over item, SameSite c).
## D185: a clicked `<input type=image>` submits its coordinates

Why: `<input type=image>` is a submit button, and a page that draws its button as an image reads `name.x`/`name.y`
to know which region was clicked (M5). The shell collected only the clicked control's `name=value`, and blitz's
click handler has no image-button branch at all (`input type=submit` and `<button>` only), so the click sent
nothing: no coordinates, and for an http action no submit either.

How: `snapshot_form` and `queue_file_form` take the click's page coordinates; `form_entries` gives the clicked
image button `name=x.y` plus the integer `name.x`/`name.y` (the click minus the node's absolute position,
rounded), and an image the click did not reach contributes nothing. `image_position` does that arithmetic;
`submit_image` walks label and ancestors to the clicked image button and calls blitz's own `submit_form`, so the
action, method and enctype rules stay blitz's — the entries sent are the shell's snapshot, which carries the
coordinates. Both the script and the scriptless path (and the shell's activation of a focused control) call it
after the page's listeners, and only when the click was not prevented.

Verify: `crates/meow-shell/tests/form_controls.rs::a_clicked_image_button_sends_its_coordinates` was RED first
(nothing submitted) and GREEN after: the image clicked at its centre sends `q=x&go=53.23&go.x=53&go.y=23`
(the centre of its laid-out box), and the unclicked image adds no field.
`crates/meow-shell/tests/js_events.rs::an_image_button_on_a_scripted_page_submits_its_coordinates` pins the
scripted path and `a_prevented_submit_stops_an_image_button` pins that the submit event still cancels it.
Date: 2026-12-13. Review: M5 (KNOWN_ISSUES).

## D186: a storage flush lays the batch's last write per key over the file in one pass

Why: the batched localStorage flush (D181) merged `touched` over the other tab's file by cloning the
whole map and re-serialising it for every entry of the batch, and `touched` held one entry per
setItem, duplicates included. The script budget bounds the setItems, not the flush that follows them:
a page that kept a 1 MiB value and wrote one small key 20 000 times in one script froze the window in
the drop flush for 369 s in the blocker's test, with Esc unreachable, and a legitimate page saving
often with a large store paid the same cost.

How: `merge_with_file` keeps only the last write of each key, computes `storage_total` once, and
tracks the map's key+value bytes and the exact `json_object` length incrementally (`json_string_len`
mirrors `push_json_string`, plus the colon and the commas), so no per-key clone or serialisation
remains. A key is accepted only while both caps hold; a refused key keeps the file's entry and one
dropped message is logged, as before. `storage_fits` is now `fits_total(storage_total(path), ..)`, so
the `set` path and the merge share the total-cap arithmetic.

Verify: `crates/meow-js/tests/localstorage.rs::many_writes_of_one_key_merge_in_one_pass` was RED first
(the batch took 369.5 s against its 5 s bound) and GREEN after (the whole 10-test suite runs in
1.35 s); the last write still wins in the file, and `two_tabs_cannot_merge_past_the_origin_quota` and
`clear_then_set_in_one_batch_keeps_the_new_value` stay green. Date: 2026-12-13. Review:
20261213T111723Z staging 15e36c8 (the blocker).

## D187: SameSite covers the whole navigation chain, and an iframe is held to the page limits

Why: the ede5347 review's non-blocking items. RFC 6265bis 5.2 judges a navigation as a whole: a link on
A through a cross-site redirector and back to A sent A's `SameSite=Strict` cookies on the return hop,
because the check was per hop against the initiator. And a hop that withheld a Strict cookie put its
older value back after the response, undoing a rotation another request had made while the hop was in
flight. The review's other two items — a Path-less Strict cookie filed under a parent directory, and
`<iframe>` sub-documents skipping `build_page`'s caps and the inert-text sheet — reached staging
separately while this branch was in review (D184's `path_candidates`, D183's `GuardedHtmlProvider`);
this branch keeps those implementations and their tests and carries only the two behaviours above.

How: `send_once` remembers that a hop was cross-site to the initiator and keeps withholding Strict
cookies for the rest of the chain, so the return hop no longer sends them. `restore_withheld_cookies`
leaves the jar's value alone when it differs from the withheld text, so a request that rotated the
cookie while the hop was in flight wins. The snapshot's ancestor probing is staging's `path_candidates`
and `page_config` keeps `GuardedHtmlProvider`; the parent-path and iframe tests below run against them.

Verify: `crates/meow-net/tests/cookies.rs`
`a_chain_that_went_cross_site_keeps_withholding_strict_cookies_on_the_way_back` (RED: `["ss_chain=1"]`),
`a_strict_cookie_under_a_parent_path_is_still_withheld` (RED: `["ss_deep=1"]`),
`a_slow_hop_does_not_put_a_withheld_cookie_back_over_a_newer_one` (RED: `["ss_rot=1"]`); and
`crates/meow-shell/tests/deep_pages.rs` `an_iframe_srcdoc_cannot_skip_the_page_limits` (RED: "the
iframe sub-document was built at depth 8196, past MAX_DEPTH"). All four pass on the rebased tree; the
parent-path and iframe ones exercise D184's `path_candidates` and D183's `GuardedHtmlProvider`; the rest
of both files is green.

Number: D187 (the next free at commit time).
Date: 2026-12-13.
## D188: an HTTP `Refresh` header is followed through the meta-refresh route

Why: `Refresh: 5;url=…` is the meta-refresh instruction sent as a header; old sites and some
redirectors still use it, and nothing read it, so the page sat there where a browser moves on. It is
a page-asked navigation, so it must be held to the meta rule: it may not save a file (S11/B2), a
scheme the browser does not follow is refused, and it never fires before the first paint.

How: `meow_net::Loaded` carries the final response's `Refresh` header as sent, beside the CSP and
HSTS reads of that response (a cache hit carries none, because the cache keeps no headers).
`meow-shell` parses it with `meow_nav::parse_refresh` against the final URL into `Page.refresh`, and
the window queues it through the same `page_refresh` result and `follow_refresh_next` call the meta
form uses (`Download::Refuse`, one timer in `about_to_wait`); when both name a target the header
wins. The parser's audit gaps (04-meow-nav finding 3) close with it: a bare target (`5; https://x`),
spaces around `url =`, and a fractional delay (`0.5`); a missing `;`, an empty target, or a negative,
NaN or infinite delay still parses to nothing.

Verify: `crates/meow-net/tests/headers.rs::a_document_response_carries_the_refresh_header` was RED
first (`Loaded` had no `refresh`), then
`crates/meow-shell/tests/navigation.rs::{a_refresh_header_navigates_through_the_meta_route,
a_refresh_header_delay_is_held_and_a_second_load_cancels_it, an_unparseable_refresh_header_changes_nothing}`
and the parser tests in `crates/meow-nav/tests/page_meta.rs` (`a_refresh_without_the_url_name_still_names_a_target`,
`spaces_around_the_url_equals_are_the_url_form`, `a_fractional_delay_is_kept`). Date: 2026-12-13.

## D189: classic `<script async>` and `<script defer>` order the page's scripts

Why: both attributes were ignored, so a deferred bundle ran before the parser's own scripts (and could
hold them up) and an async script still waited for document order. A browser starts `async` scripts as
their bytes arrive, runs `defer` scripts after parsing but in document order, and ignores both on an
inline element.

How: `classic_source` records `async`/`defer` on an external script (`async` wins when both are
present; inline scripts stay parser scripts). `collect` still fetches every external script
concurrently under the existing caps and SRI check, records the order in which those fetches complete,
and returns the scripts in execution order: the parser's own scripts in document order, then `async`
scripts in fetch-completion order, then `defer` scripts in document order. Inline scripts are always in
the first group, so the attributes change nothing there. The script cap, labels, numbered order and
SRI `error` path are unchanged.

Verify: `crates/meow-js/tests/script_fetch.rs::a_deferred_script_waits_for_the_parser_and_keeps_document_order`
was RED first (`slow;fast;parser;` against `parser;slow;fast;`) and GREEN after;
`an_async_script_runs_when_it_lands_not_in_document_order` was RED (`slow;fast;` against `fast;slow;`)
and GREEN after; `a_script_with_neither_attribute_is_unchanged` and
`async_and_defer_are_ignored_on_an_inline_script` guard the old behaviour. Date: 2026-12-13.
## D190: the `fetch()` origin check names the URL before the HSTS upgrade

Why: D180's check compares a request against the document's origin, but by then `send_once` had already
replaced the URL with the HSTS upgrade of it. A host that became https-only (S-hsts) after an http page
loaded turned every same-origin `fetch()` from that page into `https://…` against a document whose origin
is `http://…`: a scheme difference, so the fetch was refused for "leaving the document's origin" though it
named the document's own host and port. The upgrade is not a move to another origin; it is how the same
request is carried.

How: the comparison runs on the URL as the page named it, and a redirect hop is compared before it is
upgraded. The upgrade still happens — nothing goes to an HSTS host in the clear — and a request that was
cross-origin before the upgrade is still refused before anything is sent: the upgrade keeps the host and
port and changes only the scheme.

Verify: `crates/meow-net/tests/hsts_fetch.rs` — a same-origin GET and a same-origin `301` to the host's
`http://` address, from an http document whose host is HSTS-known, were RED first ("a fetch() may not
leave the document's origin") and GREEN after, answering `200` over the TLS-only fixture server.

## D191: a document's `<meta http-equiv="Content-Security-Policy">` is applied before its first script

Why: only a response header was read, so a static site that can declare its policy solely in its own
markup got no script protection at all, although every browser applies the meta form. `KNOWN_ISSUES`
named this among the deliberate fail-open choices.

How: after the parse and depth guard, and before `meow_js::start_with_policy`,
`build_page_with_policy` takes the first `meta[http-equiv]` whose value matches
`Content-Security-Policy` case-insensitively, parses its `content` with `ScriptPolicy::parse`, and
intersects it with the header through the new `ScriptPolicy::intersect` (the two policy lists
concatenated, which is the same every-policy rule `allows_inline`/`allows_external` already apply). A
document with no such meta, no `content`, or a policy that restricts nothing keeps exactly the header's
behaviour; a meta policy can only tighten it.

Verify: `crates/meow-shell/tests/csp.rs::a_meta_only_policy_refuses_inline_and_never_fetches_the_external_script`
was RED first (`left: "inline;self;"`, `right: ""`) and GREEN after;
`a_meta_unsafe_inline_cannot_reopen_a_header_script_src_none` keeps the intersection closed;
`a_meta_policy_the_parser_cannot_use_leaves_the_page_unchanged` keeps an unusable meta fail-open.
Date: 2026-12-13.
## D192: Space and Enter on a focused checkbox or radio follow the browser's activation

Why: `interact::activate` (D61) followed links and clicked buttons. Space on a checkbox or radio
already reached a click, but Enter on a checkbox did nothing, neither activation fired the `change`
browsers send after the `input`, and the KNOWN_ISSUES entry left the rule undecided. A settings or
consent form built from checkboxes could be filled with Tab and clicked with the mouse, but not
operated from the keyboard alone.

How: `plan_activation` routes Space on a checkbox or radio and Enter on a checkbox through the same
`Planned::Click` a pointer takes, so Blitz toggles the control and queues its `input`; a radio answers
Space only, as in other browsers. `PageDoc::activate` sets a thread-local activation flag around that
click and delivers any queued event; the JS handler fires `change` after an activation's `input` for
the toggled control (Blitz has no change event of its own). A pointer click leaves the flag unset, so
its events, the click path, the Tab order, disabled controls and the form data set are unchanged.
Space on a link still falls through to scrolling, and Enter on a link or submit button keeps its
navigation.

Verify: `crates/meow-shell/tests/tab_focus.rs::space_toggles_a_focused_checkbox`,
`enter_toggles_a_focused_checkbox` (RED first: Enter planned `Activation::None`),
`space_checks_a_radio_and_unchecks_its_sibling`, `enter_leaves_a_focused_radio_alone`; and
`crates/meow-shell/tests/js_events.rs::space_on_a_focused_checkbox_fires_input_then_change` (RED first:
`input;` with no `change`). `activate.rs`'s `enter_on_a_checkbox_does_nothing`, which pinned the old
rule, is now `enter_toggles_a_focused_checkbox` asserting the new one. Space-on-a-link and
Enter-on-submit stay green. Date: 2026-12-13. Review: the D61 KNOWN_ISSUES gap.

## D193: a failed first save is retried, and a hop's `Max-Age=0` logout reaches the shared jar

Why: two carried-over after-promotion items. `Storage::flush` set `last_flush` before
`write_atomic`, so when the first `setItem` hit an unwritable directory, the value rolled back but the
batch looked already flushed: later `setItem` calls returned success without trying to write, and the
page could believe a value was stored. Separately, a cross-site navigation's response runs on a
throwaway jar (`file_hop_cookies` copies what it filed into the shared jar); `Max-Age=0` only removes
the cookie from the throwaway jar, so the shared session cookie survived a logout.

How: `flush` keeps the previous `last_flush` and restores it when `write_atomic` fails, so the next
change is still a first write and throws again. `file_hop_cookies` also files the response's
`Max-Age=0` headers through the destination jar's own `insert`, which refuses a `Domain` that does not
match the responding host and then expires the cookie the header names, before copying the hop's
surviving cookies. Reading the key with `cap_key` and removing it skipped that check, so any page could
name another site's domain and end its session (review of ac8b4f6, blocker 1).

Verify: `crates/meow-js/tests/storage_disk.rs::a_second_write_after_a_failed_first_still_throws` was
RED first (`yes/no`) and GREEN after;
`crates/meow-net/tests/cookies.rs::a_cross_site_post_propagates_a_max_age_zero_deletion` was RED first
(the session cookie was still sent) and GREEN after;
`crates/meow-net/tests/cookies.rs::a_cross_site_response_cannot_delete_another_sites_cookie` was RED
first (the bank's cookie was gone: `[]`) and GREEN after. Date: 2026-12-13. Review: 20261213T153257Z
staging b98910f, 20261213T173104Z staging ac8b4f6.

## D194: iframe caps are one budget for the whole page, not one per sub-document

Why: `GuardedHtmlProvider` checked `MAX_DEPTH`/`MAX_NODES`/`MAX_TEXT_BYTES` independently in every
frame, so nested frames (up to Blitz's ten levels) could build ten full trees. The pre-parse scan also
did not count void start tags, so a frame built from `<br>` passed reservation at one node.

How: `PageBudget` is one `Arc` of atomic node and text counts, held by the provider and inherited by
Blitz's iframe configs. The main document reserves its scan's node upper bound before parsing and gives
back the unused part after measuring; a frame reserves `scan.nodes + IMPLIED` before its own parse,
refuses with an empty document when the page budget would pass its node limit, measures its tree,
returns the unused reservation, and adds its rendered text. Depth stays per document. The production
limit is `MAX_NODES`; `build_document_with_node_budget` is the doc-hidden seam that gives a test a small
limit instead of a million-node fixture. `depth::scan` now counts void start tags, and a `<col>`'s
implied `colgroup`, so its node count is the upper bound the reservation needs.

Verify: `crates/meow-shell/tests/deep_pages.rs::iframe_node_budgets_are_shared_by_the_whole_page` was
RED first (two frames built 1,002,008 nodes past the 1,000,000 page budget) and GREEN after;
`crates/meow-shell/src/depth.rs::void_start_tags_are_counted_as_nodes` covers the scan undercount.
Date: 2026-12-13. Review: 20261213T153257Z staging b98910f (carried-over iframe item).
Date: 2026-12-13.

## D196: a local file is recorded under its own file URL

Why: `meow-shell index.html` read the file correctly — `load_document` treats a non-URL target as a
path — but the page's recorded address came from passing that bare name through `parse_entry`, whose
host reading beats a same-named file (D159). History, the session and the address bar therefore named
`https://index.html/`, a site that was never contacted, and a saved session would reopen a host rather
than the file.

How: `load_document` (meow-net) now reports a file's canonical `file:///…` URL as its final URL (it
echoed the target string before), and a `file:///…` target is read back as the path it names, so a
restored tab whose session saved the file URL opens the file. `parse_entry` is untouched: a typed site
name still beats a same-named file in the working directory, and the displayed URL is the one the read
actually came from.

Verify: `crates/meow-shell/tests/local_target.rs::a_file_start_target_is_recorded_as_the_file_it_opened`
was RED first (`left: "https"`, `right: "file"` — the file was recorded as `https://index.html/`) and
GREEN after; it also loads the recorded address again and gets the same bytes.
`parse_entry`'s host rule tests stay green. Date: 2026-12-13.
## D197: a cross-site form POST carries the destination's `SameSite=None` cookies

Why: D60 gave a cross-site navigation hop an empty jar — the plain equivalent of the Lax default
browsers apply — so a flow that needs a cookie *on the POST itself* could not work: an OIDC
`response_mode=form_post` whose `state` or correlation cookie is filed `SameSite=None`, or a SAML
POST binding's relay state. D173 kept the response's `Set-Cookie`; the request still carried nothing,
where a browser sends exactly the `SameSite=None` ones. That is the gap `docs/KNOWN_ISSUES.md`
recorded after D173.

How: `send_once` already snapshots the jar that outlives the hop — the shared jar, or an accepted
host's own (D81) — for the hop URL (`hop_cookie_snapshot`), for the `Strict` withholding. In a
navigation hop, `carry_same_site_none` walks that snapshot and copies into the throwaway hop agent
only the cookies whose text names `SameSite=None`, through the jar's own `Cookie::parse`/`insert`, so
the hop's jar applies the cookie's domain and path when it builds the header and a `Secure` one still
needs https. `None` is a site's own instruction to be sent on exactly this kind of request; `Lax` and
`Strict` stay behind (this hop is cross-site), the snapshot's domain scope keeps every other site's
cookies out, and the copy lives in a jar that dies with the hop — so every request but the POST
carries nothing (D60), and a sub-resource's or a `fetch()`'s route is not a navigation, so it is
untouched.

Ceiling: the rule is per-hop, so a redirect the POST answers carries the destination's own
`SameSite=None` cookies again (browsers do the same for a same-site redirect), never the initiator's.
A site that files a `SameSite=None` session cookie without a CSRF token is now exposed to login CSRF
in this browser, as in any other: D60's blanket refusal narrowed to the setting the site itself chose.

Verify: `crates/meow-net/tests/cookies.rs`,
`a_cross_site_form_post_carries_only_the_same_site_none_cookies` — B files `ssp_none` (`SameSite=None`)
and `ssp_lax` (`SameSite=Lax`) on a load of its own; A posts a form to B, and the POST must carry
`ssp_none=1` and not `ssp_lax=1`; a sub-resource from A to B must carry neither. It failed first with
"the cross-site POST did not carry the SameSite=None cookie: []" and passes now, and the file's other
seventeen tests — the third-party sub-resource, the form-POST response filing, the `Strict` withholding
and the same-site cases — are unchanged and green.

Number: D192 is the newest entry on staging; nothing else in this tree claims D193.
Date: 2026-12-14.
## D198: a generated page has one constructor, so a new field has two places to be set

Why: every field added to `Page` (`refresh` was the last) had to be added to each of its literals, and
a missed one took the wrong default with nothing to catch it (N6 of the 20261212T142747Z structure
review).

How: `Page::generated(url, html)` names the pages this browser generates itself (help, start,
bookmarks, history, a blank page) and `Page::failed(url, html)` the form-resubmission stop, which
differs only in `failed`. Five literals that matched one exactly use them. The literals left alone
differ on purpose: about:blank, the `file:` load, the http load and `post_http`, `error_page` and the
session-restore page carry a target, `downloaded`, `script_policy` or `refresh` of their own. The
rebase added `refresh: None` to the constructor, so the field the Refresh work added is kept.

Verify: no test was edited; the unchanged suite and `scripts/gate.sh` are green, and the headless
proof is unchanged. Date: 2026-12-14.
## D199: one rule decides what a top-level response becomes

Why: the 4xx rule ("show the body only if it is a page, with HTTP nnn in the title") was written in
three places, and the copies had already drifted: the session restore never called `status_title`, so a
restored 404 tab lost the status in its title, and `fetch_page` never called `download::should_download`,
so a `Content-Disposition: attachment` response was rendered as a page in that site's origin at startup
or on restore while the same URL in a tab was refused or saved (S11; N1 of the 20261212T142747Z structure
review).

How: `TopLevel` and `top_level_view(url, loaded, status)` in nav.rs are that one rule: a 4xx/5xx page
that is not an attachment is `Page` with `status_title`, any other 4xx/5xx body is `StatusPage` (the
built-in error page, never the server's bytes), an attachment is `Attachment` and every other non-page
is `NotAPage`. `load_http` matches on it and returns the Refresh work's `LoadedHttp` (the response's
`refresh` kept; `None` for the generated download pages), and `fetch_page` uses it for
`Fetched.html`/`page`. main.rs's two 4xx branches are gone. A startup target or restored tab that
answers 4xx with a non-page body now lands on the built-in status error page instead of failing the
startup, and a restored 4xx page keeps its status title.

Verify: `crates/meow-shell/tests/top_level.rs` (an attachment is an `Err`, a 4xx HTML body comes back
titled `HTTP 404`), the unchanged `session.rs` and `http_error_body.rs` cases, and the gate. Rebased on
940871c, where the Refresh work added `Page`/`LoadedHttp.refresh`: the merged rule keeps that field.
Date: 2026-12-14.

## D200: a cross-site navigation's deletion also follows a past `Expires`, for the hop's own domain only

Why: D193 made a cross-site navigation's `Max-Age=0` remove the destination jar's cookie, but a logout
can also arrive as an `Expires` in the past, which `cookie_store` honours the same way — that half still
left the session in the shared jar. And a deletion is the hop's to make only for a host it could write:
a `Domain=` naming another site must not end that site's cookie.

How: `deletes_cookie` mirrors the jar's expiry rule — `Max-Age` zero (the parser folds a negative value
into it), or, when the header names no `Max-Age` (which the jar prefers when both are present), an
`Expires` already past. `file_hop_cookies` then files each such header through the destination jar's own
`insert`, as a same-site response's is: insert refuses a `Domain` that does not domain-match the
responding host — so a hop cannot name another site's cookie, and a public suffix is refused too — then
expires the cookie the header names (`StoreAction::ExpiredExisting`), before copying the surviving
cookies. The insert route is the ac8b4f6 review's blocker 1 folded in: reading the key with `cap_key`
and removing it skipped that check. A refused deletion — a `__Host-` value without its prefix's
attributes, a public suffix, a `Secure` cookie over http — is still put back by
`restore_clobbered_cookies`, exactly as for a same-site response.

Verify: `crates/meow-net/tests/cookies.rs::a_cross_site_form_post_deletes_the_cookie_its_response_expires`
was RED first (`a cross-site POST's Max-Age=0 left the session cookie in the jar: ["sid_b=1",
"sid_b_exp=1"]`) and GREEN after; `a_same_site_form_post_deletes_the_cookie_its_response_expires` pins
the path that already worked; `a_cross_site_response_cannot_delete_another_sites_cookie` was RED first
under `cap_key` + `remove` (the bank's cookie was gone: `[]`) and stays GREEN on the insert path; D193's
`a_cross_site_post_propagates_a_max_age_zero_deletion`, D177's
`a_cross_site_form_post_keeps_the_cookie_its_response_sets` and
`redirect_proxy.rs::a_refused_host_prefix_cookie_with_max_age_zero_does_not_log_the_user_out` stay
green. Date: 2026-12-14.

## D201: a script's click is played one batch per tick, and a click on itself is a no-op

Why: `HTMLElement.click()` queues the click for the shell to play, and `drain_clicks` played the whole
queue in a `while` loop. A listener that called `click()` — on itself or on another element — therefore
re-entered that loop forever: `b.onclick = () => b.click(); b.click();` never returned, and even a
few-µs listener kept the window thread busy for minutes, past what the page budget or Esc could reach
(review of ac8b4f6, blocker 2).

How: `drain_clicks` takes one batch at entry and plays only that; clicks its listeners queue wait for
the next tick. `next_timer` reports a wake-up while a click is queued, so a cascade still runs even with
no timer due. The engine's `click` native ignores a `click()` on the element whose own click is being
dispatched — the HTML standard's click-in-progress flag, an `Rc<Cell<Option<NodeId>>>` the shell sets
around each pointer pair — and the pending queue is capped at 16, so a listener that clicks other
elements cannot grow it while the window thread is busy.

Verify: `crates/meow-shell/tests/js_events.rs::a_click_handler_that_clicks_itself_ends` was RED first
(one tick played 39 clicks; its handler stops after 20 so a regression fails the assertion instead of
hanging the suite) and GREEN after; `a_click_a_listener_queues_wakes_the_loop` was RED first (the
queued click left `next_timer` empty) and GREEN after. The `click()` target, link, disabled-control and
preventDefault tests stay green. Date: 2026-12-14. Review: 20261213T173104Z staging ac8b4f6.
## D202: every CSP meta is intersected, not just the first

Why: b7bcf47 read only the first `<meta http-equiv="Content-Security-Policy">`. CSP3 enforces every
meta policy on the document; a page with a permissive first tag and a strict second one kept the loose
policy here, so a security header it declared in markup was ignored.

How: `page_script_policy` walks all matching metas, parses every usable `content`, and intersects them
with each other (and then with the response header). A missing content or an unusable policy adds no
restriction, as before; a document with no usable meta still leaves the header alone.

Verify: `crates/meow-shell/tests/csp.rs::every_meta_policy_is_intersected` was RED first (`inline;`
where the second meta's `script-src 'none'` should have refused it) and GREEN after; the existing
meta-only, header-intersection and unusable-meta tests stay green. Date: 2026-12-14. Review:
20261213T160706Z staging 6e67430 (after-promotion item).
Verify: with a 1,000-node budget, `iframe_node_budgets_are_shared_by_the_whole_page` (two 600-node
frames) leaves the second frame empty and the first rendering, and
`a_frame_within_the_page_budget_still_renders` keeps one 600-node frame rendering;
`crates/meow-shell/src/depth.rs::void_start_tags_are_counted_as_nodes` covers the scan undercount, and
the existing depth/page-limit tests stay green. Date: 2026-12-13. Review: b98910f carried-over iframe
item and the frame-node-budget task.

## D203: a load-time script's navigation is queued with its page and played when the window's queue is ready

Why: `build_page` runs a page's scripts before the window installs its `LinkNav`, so a `location.href`
in an inline script handed its request to Blitz's default no-op provider: the navigation went nowhere
(KNOWN_ISSUES, M6). That is exactly how a redirect page is written, and a tab started on one stayed on
the redirecting page. The old code took and dropped the request's S11 mark after the scripts — so the
user's next navigation could not inherit it — but dropped the request with it.

How: `build_page_with_policy` installs a `LinkNav` of its own before the scripts run, so the request is
built exactly as the window's queue builds a post-paint one: `navigate_to` binds the script's
`Download::Refuse` mark to it (and the drain keeps every S11/B2 rule), and the queue is carried on the
page (`PageDoc::with_pending_navigation`). Once the window has installed its own `LinkNav` (`main.rs`'s
start and `make_doc`), it calls `PageDoc::deliver_pending_navigation`, which requeues the requests and
wakes the loop; the drain takes `Navigator::replace_next` for a `replace` request and `go_next` for the
rest, so the URL cap, the form snapshot and the scheme refusals are the one funnel every other
navigation uses — `javascript:`, `data:` and a `file:` from a web page stay refused. Nothing is
delivered before that call, so a document built where no queue follows (`build_document`, a test) still
drops them, and the mark cannot leak: the capture took it.

`location.replace` needed its own carry: the prelude calls `n.navigate(href, true)` for it (`false` for
`href`, `assign`, `reload` and the global setter), the native sets `SCRIPT_REPLACE` beside the
navigation mark, `LinkNav` takes it onto `NavRequest::replace`, and `Step::Replace` lands it through
`History::replace`, which overwrites the current entry and drops forward ones instead of pushing.
Before this, `replace` was documented as not avoiding an entry (P2-5); it now does, which is what lets
a load-time redirect not leave the redirecting page in Back.

Verify: `crates/meow-shell/tests/js_events.rs::a_load_time_location_href_reaches_the_page_queue` was RED
first (`a load-time location.href went nowhere`, `left: 0`, `right: 1`) and GREEN after;
`navigation.rs::a_load_time_location_href_lands_the_next_page_as_the_tabs_page` (the request carries
`Download::Refuse` and lands `/next`), `a_load_time_location_replace_does_not_add_a_history_entry` (the
request carries `replace`, and `Back` after it is `None`), and
`a_load_time_javascript_location_navigates_nowhere` (the navigator's refusal page, current URL
unchanged) pin the rest, written against the seam before it existed. The existing `location` tests,
D109's `location_replace_reload_and_document_location_navigate`, and the S11 test — now
`downloads.rs::a_load_time_script_navigation_does_not_mark_the_users_next_one`, which delivers the
queued request before the click — stay green. Date: 2026-12-14.
## D204: `cap_cookies` builds the order in one pass instead of removing by index

Why: the cap rebuilt the acceptance order without this site's dead cookies, then dropped the over-cap
entries with `order.remove(at)` once per index. `VecDeque::remove` shifts the tail on every call, so a
response naming 3,000 `Set-Cookie` values paid ~2,800 shifts of a 3,000-entry deque while holding the
shared jar lock, and every first-party request waited behind it (review carried-over item).

How: the walk that drops dead entries also records where each live cookie sits; after the count and
byte arithmetic the survivors are kept in place by one `VecDeque::retain`, which takes each dropped
cookie out of the jar as its key goes by. No `remove(at)` call remains.

Verify: `crates/meow-net/src/lib.rs::three_thousand_set_cookies_are_capped_in_two_passes` now also
resets and reads a test-only `ORDER_REMOVES` counter: RED first (2,820 per-index removals), GREEN after
(0), with the site still at `MAX_COOKIES` and inside `MAX_COOKIE_BYTES`; the other cap tests in
`crates/meow-net/tests/cookies.rs` stay green. Date: 2026-12-14.

## D205: the hop snapshot probes this site's cookie paths, and a temp file is never opened through a stale symlink

Why: two fd56c7b review follow-ups were security or data-loss. `hop_cookie_snapshot` probed a cookie
without a `Path` attribute only under the request's own path candidates, but a response may replace
such a cookie by naming the path it is filed under — and that path can be one another cookie of the
same site states explicitly. The snapshot then missed the cookie, so `restore_clobbered_cookies` could
not put back a `Secure` value an http response had overwritten. Separately, `write_private` opened its
temp path with `truncate`, so a symlink planted there was followed and its target truncated and
chmodded.

How: the snapshot's candidates now also carry this site's explicit cookie paths — never another site's,
and bounded by the per-site cookie cap, which is what the cost test measures. `write_private` removes a
stale temp and recreates it with `create_new`, so the write never follows a symlink and a path that
reappears between the remove and the open fails instead. The review's third item, `page_script_policy`
reading only the first `<meta http-equiv>`, already has its rule on staging (D202); this branch's
duplicate implementation was dropped in the rebase and its
`every_meta_content_security_policy_restricts_the_document` unit test kept.

Verify: `crates/meow-net/src/lib.rs::the_snapshot_sees_a_pathless_cookie_a_site_cookie_names_the_path_of`
was RED first (the cookie missing from the snapshot) and GREEN after;
`a_hop_snapshot_does_not_probe_every_path_in_the_jar` keeps a hundred other-site paths out of the count
with the ceiling now per site rather than six probes;
`crates/meow-shell/src/store.rs::write_private_does_not_follow_a_symlink_at_the_temp_path` was RED first
(the symlink's target overwritten) and GREEN after, alongside the kept meta-CSP unit test. That run:
GATE ok tests=940/940. Date: 2026-12-14.
## D206: a spent node budget refuses `innerHTML` before the parse, and a refused call keeps nothing

Why: `setHtml` parsed first and charged the node budget afterwards, so a page whose `DOM_NODES` was already
spent still had every later `innerHTML` parsed. Active-formatting reconstruction turns one 16 KiB string into
hundreds of thousands of elements (900 `<b>`s closed by one `</div>`, reopened by each repeated `<div>x</div>`;
540 repeats build about 490 000, measured), so each call was seconds of native work the script budget cannot
interrupt and hundreds of MB, and the nodes of the call that went over stayed in the tree.

How: `DomBudget::spent` refuses a call whose budget is already over `DOM_NODES` before `set_inner_html` runs,
and when the post-parse charge fails the call's nodes are removed with `remove_and_drop_all_children`, as the
measured depth refusal already does. The charge is still recorded before it fails (S8), so the budget stays
spent and the next call is refused at once.

Verify: `crates/meow-js/tests/budgets.rs::a_spent_node_budget_refuses_inner_html_before_the_parse` was RED first
(the tree held 271 514 nodes after the refused parses) and GREEN after: the tree stays under `DOM_NODES`, the
fourth assignment throws `DOM budget exceeded` without growing the tree, and the target's existing child
survives. Date: 2026-12-14.
## D207: a carried `SameSite=None` cookie is filed under its own key, not the destination's

Why: `carry_same_site_none` parsed each snapshot cookie against the destination's URL.
`hop_cookie_snapshot` probes every parent domain of the destination, and a host-only cookie's raw text
names no `Domain=` (cookie_store keeps it as it was set), so a host-only cookie of `example.com`
became host-only for `a.example.com` in the hop's jar — sent to the subdomain — and `file_hop_cookies`
then filed that widened copy in the shared jar, where it stayed. Any subdomain was enough to take a
parent domain's `SameSite=None` session cookie (review of ae55e9c).

How: the carry files each cookie with `restore_uri(&key.1, &key.2)`, as the restore paths already do,
so the hop only ever holds the domain the cookie had, and it returns the strings it carried.
`file_hop_cookies` skips a hop cookie whose string is still one of those — it is already in the
destination jar where it belongs, and refiling it under the navigation's URL would widen it; a cookie
the response replaced has a different string and is still filed.

Verify: `crates/meow-net/src/lib.rs::a_carried_cookie_keeps_its_own_domain_and_is_not_filed_at_the_destination`
was RED first (the shared jar took a host-only `a.example.com` copy) and GREEN after, with the
parent-domain cookie still in the jar; `tests/cookies.rs::a_cross_site_form_post_carries_only_the_same_site_none_cookies`
stays green. Date: 2026-12-14.

## D208: a `target=_blank` link's click reaches the page before its tab opens

Why: Blitz ignores `target`, so the shell caught a press on a `target=_blank` link — and Enter on one — and
opened the background tab the Ctrl-click way before the page saw anything: the link's own click listeners
never ran, and `preventDefault` could not keep the tab closed. `Planned::NewTab` carried only the URL.

How: `Planned::NewTab` carries the synthetic click `Planned::Link` already has. `PageDoc::activate` sends it
for Enter and `PageDoc::blank_link_click` for the pointer press, both through `interact::blank_click`, which
marks the click's URL while the dispatch runs. `LinkNav::navigate_to` reads the mark and sets `new_tab` on the
navigation it queues — the flag main.rs already uses for a form's `target=_blank` submit — so the tab is
Blitz's own default action: a listener that calls `preventDefault` skips it, and the mark ends with the
dispatch, so a listener's script navigation cannot take it. Ctrl- and middle-click stay browser shortcuts
that ask the page nothing.

Verify: `crates/meow-shell/tests/js_events.rs::enter_on_a_target_blank_link_reaches_the_page_and_still_opens_a_tab`
was RED first ("the page's click listener did not run"); the listener, the pointer press and both
`preventDefault` cases pass now; `crates/meow-shell/tests/tabs_forms.rs` shows the tab count (one tab only
when the click was not prevented), and the existing `target=_blank` link and form tests stay green unedited.
Rebased onto e9e2ac8, where the one-batch click loop (D201) is in place: the `page.rs` conflict was the
import list, and both sides' names are kept. Date: 2026-12-14.

## D209: comment citations name the decision entries they mean

Why: four comments cited the wrong entries: the external-script budget said D169 (D175), the cookie
cap's two walks and its `ORDER_PASSES` guard said D172 (D176), and the cross-site form POST's kept
cookies said D173 (D177). Readers following those citations landed on unrelated decisions.

How: those comments now cite D175, D176 and D177 respectively. No code or behaviour changed. The
localStorage citation the review listed was already D181 on staging. The two D169 cites in
`crates/meow-shell/tests/certificate.rs` name the certificate exception (D170); they were outside this
fix's list and are left for their own change.

Verify: `scripts/gate.sh` on the rebased branch (comments only); the `file_hop_cookies` conflict was
resolved by keeping staging's deletion paragraph and `carried` parameter beside the corrected
citation. Rebased on 5d5d2be, where D200-D208 are taken, so this is D209. Date: 2026-12-13. Review:
structure review N3, decision-number citations.

## D210: `navigator.permissions` answers `denied` for every name

Why: the Permissions API did not exist, so the common feature detection
`navigator.permissions.query({name: 'geolocation'})` threw a TypeError and took the rest of a page's
script with it — a page that would simply run its no-geolocation fallback never got there. This browser
grants no permission (it has no geolocation, notifications or camera code), so the honest answer is
`denied` for every name.

How: the prelude adds `PermissionStatus` — a `name` echoing the descriptor, `state` always `"denied"`, and
`addEventListener`/`removeEventListener` from the prelude's `ET` — plus `navigator.permissions.query`,
which resolves one for any non-empty string `name` and rejects with a `TypeError` for a descriptor that
has none, as the spec's `query` does. Nothing dispatches `change`, so it never fires.

Verify: `crates/meow-js/tests/compat_interfaces.rs::navigator_permissions_answers_denied_and_never_calls_change`
was RED first (`threw:TypeError`) and GREEN after: an `async` script awaits the query, reads `state` and
`name`, adds a `change` listener that is never called, sees `TypeError` from `query({})`, and runs the rest
of its script after the await. Date: 2026-12-14.
## D211: the hop snapshot walks only this host's keys, not every site's cookie

Why: `hop_cookie_snapshot` cloned and parsed every cookie in the jar on every hop — every site's —
under the shared jar lock, then probed each one (b98910f review). A hop's response can only replace a
cookie filed under its host or a parent domain, so the other sites' cookies have no business in the
walk.

How: the jar that outlives a request already keeps its accepted keys in `SHARED_COOKIE_ORDER` /
`ACCEPTED_COOKIE_ORDER` — `(site, name, domain, path)`, maintained by `cap_cookies` — and `send_once`
already picks the order of the agent it files into. The snapshot now walks that order and visits the
jar only for the keys whose domain is this host's or a parent of it (`jar.get(domain, path, name)`)
instead of iterating the whole jar and reconstructing keys by probing; the order lock is taken before
the jar lock, as `cap_cookies` does, so a snapshot and a cap on two threads cannot deadlock. The path
rule is unchanged (a pathless cookie is seen only under a default path this request can carry), so the
result for this host is the same set. A fresh agent's jar dies with its response and has no order; it
holds only what that hop carried, and `whole_jar_snapshot` keeps the old walk for it (D60/D193).

Ceiling: the shared acceptance order is still scanned — its tuples are cheap, not cloned cookie
strings — and a cookie another thread files into the shared jar between that order and the jar read is
not seen (KNOWN_ISSUES, the snapshot entry).

Verify: `crates/meow-net/src/lib.rs::a_hop_snapshot_visits_only_this_hosts_cookies` was RED first
(`202 jar entries visited for 2 cookies` — the whole-jar walk) and GREEN after: with 200 other-site
cookies and 2 of this host's in the jar and order, the snapshot visits at most 4 entries and returns
the same two cookies as the whole-jar walk (sorted). The existing cost test
(`a_hop_snapshot_does_not_probe_every_path_in_the_jar`, through the fallback) and the Strict-withholding
tests in `crates/meow-net/tests/cookies.rs` stay green. Rebased on 5d5d2be, where D209 is the citation
fix, so this is D210; the `lib.rs` conflict kept staging's two-part cost test and passed `None` for the
freshest agent's walk. Date: 2026-12-14.

## D213: the request that may stream a download runs without the agent's 30 s global

Why: every request ran on the shared agent, whose `timeout_global(30 s)` covers the body, and the
top-level fetch that may be saved already used the 256 MiB download cap: any file slower than about
8 MiB/s was cut and its temporary file removed — the file the user asked for was lost, and a cap that
cannot survive its own timeout is self-contradictory.

How: `document_download_from` starts the top-level fetch on the shared agent with a request-level budget
(ureq's `RequestBuilder::config`): no `timeout_global`, `timeout_connect` kept, and `timeout_recv_body` at
`DOWNLOAD_BODY_TIMEOUT` (30 minutes — 256 MiB at about 146 KiB/s). A transfer that keeps making progress
finishes; a body that stops arriving still ends at that bound. The agent is still the shared one, so the
cookie jar — the session a download has to carry — is the same. A dedicated download agent was the first
choice, but ureq keeps the jar on the agent and offers no way to share one: a second agent would send no
cookie on a logged-in download and file the response's `Set-Cookie` into a jar that dies with the request.
A page read from this same response is bounded by its 32 MiB cap and the body budget instead of the 30 s
global; every other page path keeps the agent's global untouched. The shell's Esc stop is the separate
stop task's business.

Verify: `crates/meow-net/src/lib.rs::a_streamed_download_runs_without_the_agents_global_budget` was RED
first (a 1.2 s dribbled body cut at a 500 ms global, and the download budget did not let it finish) and
GREEN after: the same body completes under the download budget, and a server that promises two chunks and
sends one is ended by a 600 ms body budget. Date: 2026-12-14.

## D212: a hop's response cookies are filed by header, never copied back from the hop's jar

Why: `file_hop_cookies` copied the hop's jar back into the jar that outlives it and skipped the copies
[`carry_same_site_none`] had put there by exact string (D207). A response that sets a cookie whose text
is exactly a carried parent's — the subdomain's own host-only cookie, same name, value and attributes —
produces two identical strings under different keys, so the skip dropped the response's own cookie too
and the site lost what it had just set (review of 048ecee, data loss). A cookie is identified by its
(domain, path, name) key; a jar iterated as strings cannot tell two keys apart.

How: `file_hop_cookies` no longer reads the hop's jar. It files every `Set-Cookie` header of the
response through the destination jar's own `insert`, which is what ureq's `call()` did on the hop, with
the same rules: a `Domain=` that does not domain-match the responding host and a public suffix are
refused, and a `Max-Age=0` or past `Expires` expires the cookie the header names (D173's deletion rule
and D207's widening fix now hold structurally — the carried copies stay in the hop's jar and are never
read back — instead of by string comparison). `carry_same_site_none` returns nothing; `deletes_cookie`
is gone with the filter it served.

Verify: `crates/meow-net/src/lib.rs::a_response_cookie_with_a_carried_cookies_text_is_still_filed_under_its_own_key`
was RED first (`the response's own cookie was dropped with the carried copy`) and GREEN after;
`a_carried_cookie_keeps_its_own_domain_and_is_not_filed_at_the_destination` and the Strict-withholding
tests in `crates/meow-net/tests/cookies.rs` stay green. Date: 2026-12-14.
## D215: an automatic-refresh chain that closes a short loop is dropped

Why: two pages that refresh to each other (A to B to A, by `<meta http-equiv=refresh>` or an HTTP
`Refresh` header) looped forever at the refresh delay: only a refresh to the page itself was filtered, so
each landing armed the next fetch and nothing stopped the round. An ordinary timed redirect (A to B,
which has no refresh) and a page the user navigates to again must keep working.

How: `RefreshChain` holds the URLs the tab's automatic refreshes were followed to. `Shell::show` resets it
for a navigation the user made and, when the landing came from a refresh (`refresh_landing`, set by the
due-refresh path), refuses the next instruction if it targets a URL already in the chain at a wait of at
most one second — the ping-pong — so the page stays, as with a self-refresh. A longer wait (the page's own
rotation) is left alone, and the chain remembers at most 16 hops, so the check is finite. Ceiling: the
`refresh_landing` flag is consumed by the next `show`, so a user navigation that lands between a refresh's
start and its landing borrows the bit and skips one chain reset; the chain then only refuses sooner, never
follows a loop.

Verify: `crates/meow-shell/src/main.rs::a_short_refresh_ping_pong_is_dropped_but_a_timed_redirect_and_a_new_visit_run`
was RED first (the unbounded chain followed A to B to A forever) and GREEN after: two 0 s hops run once and
the third is dropped, a 5 s rotation keeps running, and a reset chain follows again. The full ping-pong
lives in the window's event loop, which no headless test drives; the bound is the scheduling decision
`show` now makes. Date: 2026-12-14.

## D214: a top-level page runs the same cache tail as a subresource

Why: `document_start`/`FetchedDocument::read` is the path a top-level page takes (the shell's page
load), and it stopped after `send_start`: the tail `send_once` runs at its end — `cache::store` for a
storable first-hop `200`, `cache::remove` for a redirected, non-storable or failed answer — never
ran. A repeat visit of a page the server marked cacheable cost a full fetch, and a cached copy that a
later `no-store` answer or a redirect replaced was never removed (review of 43634cb,
"document_start skips send_once's cache tail").

How: `FetchedDocument` carries the `Started` key, its `cache_meta(headers)` and the redirect count to
the read. Once the body is read, `read` runs `send_once`'s rule unchanged: a `200` with no redirect
whose meta `cache::storable` accepts is stored as a `Hit` (body, charset, final URL,
`Content-Type`/`Content-Disposition`/`CSP`), and any other answer — non-`200`, redirected, `no-store`,
past `MAX_ENTRY_BYTES` — calls `cache::remove` on the key. A read that fails does the same: a body
that never arrived is no page, and the copy the URL had no longer answers for it. `stream` (a
download) drops the entry instead of storing: the bytes go to a file, and a download is not the page
a cached copy holds. A hit (`FetchedBody::Cached`) carries no key, so reading one files nothing.

Verify: `crates/meow-net/tests/http_cache.rs::a_top_level_page_is_stored_and_served_from_the_cache`,
`a_top_level_no_store_answer_removes_the_cached_copy`,
`a_top_level_redirect_removes_the_entry_for_the_url_it_replaced` and
`a_failed_top_level_read_removes_the_cached_copy` were RED first (two loads made two requests, and the
second load carried no `If-None-Match`), and the existing subresource cache tests stay green, as does
`scripts/gate.sh`. Date: 2026-12-14.

## D216: `requestIdleCallback` runs on the timer list, one tick later

Why: `requestIdleCallback`/`cancelIdleCallback` did not exist, so the schedulers that use them without a
`setTimeout` fallback — several analytics and framework builds — threw on the page's first line instead of
deferring their work.

How: the prelude puts each idle callback on the timer list the shell ticks, due one millisecond after it is
asked for, so it never runs inside the asking script and counts toward the same `MAX_TIMERS_PER_TICK` cap.
Its deadline's `timeRemaining()` is what is left of the tick's 4 ms share — the same 4 ms the interval clamp
keeps — and never goes negative, and `didTimeout` is true when the tick that ran the callback was already
past its `timeout`, which schedules nothing by itself here because a tick always comes. `cancelIdleCallback`
shares `clearTimeout`'s list filter.

Verify: `crates/meow-js/tests/events.rs::idle_callbacks_run_on_a_later_tick_with_a_deadline` was RED first
(`requestIdleCallback is not defined`) and GREEN after: nothing runs during the load, both live callbacks run
on the next tick (`timeRemaining()` a non-negative number, `didTimeout` false without a timeout and true with
`timeout: 1`), and the cancelled handle never runs. The timer-order and per-tick-cap tests stay green.
Date: 2026-12-14.
## D217: the shell's own scroll fires one `scroll` event

Why: the viewport moved — the scroll keys, Home/End, `scroll_to`, a restored offset — but no `scroll`
event was delivered, so infinite scroll, sticky headers and lazy loading never woke (KNOWN_ISSUES, JS
events). Wheel scrolling is blitz-shell's and stays outside this path.

How: `PageDoc::scroll`/`scroll_to` wrap `interact::apply_scroll`/`scroll_to`; when the offset moved they
send one `scroll` at the document and window through the new `Js::scrolled` and the prelude's
`walk([document, g])`, carrying the new `scrollY`. The dispatch runs inside `Js::enter`, because outside
it the natives write through the empty placeholder document — a listener's `getElementById` returned null
and every DOM write was lost. No ancestor walk, and no event for a scroll that did not move. The shell's
two call sites (the scroll keys and the restored history offset) go through the PageDoc methods.

Verify: `crates/meow-shell/tests/js_events.rs::a_scroll_fires_one_scroll_event_with_the_new_offset` kept
the page at "ready" with no event before the fix; now one Down key logs `1@40` once, `scroll_to(0)` logs
`2@0` once, and a second `scroll_to(0)` logs nothing. Rebased onto e38dfc4: the `js_events.rs` conflict
kept both the click-chain and the scroll tests, and D211-D213 are taken by the hop snapshot, the
response-cookie filing and the refresh chain, so this is D214. Date: 2026-12-14.

## D218: `location.hash = …` is a same-document fragment navigation

Why: `location.hash` was a getter only, so the assignment every SPA router, in-page anchor, tab strip
and carousel makes — `location.hash = "#section"` — silently did nothing.

How: the setter rewrites the current href's fragment (a leading `#` added when absent, an empty value
leaving the bare `#` a browser leaves, an equal value returning before anything else), records the new
URL with `history.pushState` — no load follows to reset `location`, so that entry is what the getter
reads back — and queues `n.navigate`, the same queue `location.href` uses. The shell's navigate drain
calls `interact::scroll_to_fragment` before it starts a load: when the request is the document on screen
with a different fragment, it scrolls that document to the fragment (or to the top for an empty one) and
fetches nothing, the move a clicked `#link` already makes inside Blitz. The fragments must differ, or a
reload — `location.reload()` now asks for the document's own address, not a pushed-history URL — would be
turned into a scroll (D248: the setter marks its request, so the shell does not compare URLs).
`location.hash` reads a bare `#` back as "".

Ceiling: the shell's own history (Alt+Left, Back/Forward) does not see the pushes; the page's
`history.back()` does. `document.URL` and relative resolution still use the loaded address (M6's existing
shortcut), because Blitz's document URL cannot be rewritten.

Verify: `crates/meow-shell/tests/js_events.rs::setting_location_hash_scrolls_the_page_without_a_request`
was RED first (`location.hash = '#two' queued no navigation`) and GREEN after: the scroll moves to `#two`
with no request counted by a loopback server, `location.hash` reads back `#two`, an equal value queues
nothing and moves nothing, `""` returns to the top (and reads back ""), and the page keeps its document.
Rebased onto b28ee30, where D214-D217 are taken by the cache tail, `requestIdleCallback` and the
scroll event, so this is D218. Date: 2026-12-14.
## D219: a withheld cookie keeps its expiry, because it goes back as the jar's object

Why: `withhold_strict_cookies` took a `SameSite=Strict` cookie out of the jar for a cross-site
navigation and `restore_withheld_cookies` parsed its `Set-Cookie` text again to put it back.
`cookie_store` sets `expires = now + Max-Age` when it parses, so the lifetime restarted from the
restore: a `Max-Age=3` cookie 1.5 s into its life came back with a full 3 s after a slow hop, and the
page after the navigation was sent a cookie whose own expiry had already passed
(`a_cross_site_navigation_does_not_restart_a_strict_cookies_max_age` was RED first). The hop's
`SameSite=None` copies and a response's own cookies are parsed within the same request too — the
copy in a jar that is fresh every hop, and D212 files a response's headers once — so the Strict path
is the one that holds a cookie across time, and the one this fixes.

How: `ureq::CookieJar::remove` hands out the owned cookie with the absolute expiry the jar stored, and
`insert` stores that expiry, so the withheld list carries the cookies themselves and
`restore_withheld_cookies` inserts them back unchanged. A cookie that expired while the hop was out
stays expired; the newer-value check still compares the jar's current rendering with the withheld
cookie's, and a key the response itself set still drops the old one. No domain, path or cross-site
rule changes: the keys, the public-suffix and prefix drops, the cap and the Strict check run as
before.

Verify: `crates/meow-net/tests/cookies.rs::a_cross_site_navigation_does_not_restart_a_strict_cookies_max_age`
was RED first (`a cross-site navigation restarted the Strict cookie's Max-Age: ["ss_max_age=1"]`) and
GREEN after; the slow-hop rotation case and the whole `--test cookies` suite stay green, as does
`scripts/gate.sh`. Date: 2026-12-14.
## D220: a document hears `beforeunload` then `unload` before the shell replaces or drops it

Why: neither event was ever dispatched, so a page's cleanup — saving a draft, clearing a lock, sending
the last beacon — never ran when the window navigated or a tab closed, and a site that branches on the
`beforeunload` handshake took the wrong path.

How: `PageDoc::unload` sends both lifecycle events through the engine, `beforeunload` first and `unload`
second, each on the document and then the window (the prelude's `lifecycle` walk), inside `Js::enter`,
so the page budget bounds them like any other script. `unload_document` downcasts the `dyn Document` a
window holds and calls it when the document is a `PageDoc`. The shell calls it from `show` — before the
new page is built, so the old one is still the one on screen — and from the `Ctrl+W` close closure,
before `Tabs::close` drops the closed tab's document. A handler's returned string prompts nothing (this
build draws no dialog) and a throwing handler is logged by the event dispatch without stopping the rest
or the navigation.

Ceiling: quitting the window drops the documents without this, `Tabs::switch` keeps a document and so
fires nothing (as a browser does), and a page that has spent its page budget has nothing left to run a
handler.

Verify: `crates/meow-shell/tests/js_events.rs::leaving_a_document_runs_beforeunload_then_unload_once`
was RED first (the method did not exist; with `PageDoc` stashed the test failed to compile, `method not
found in PageDoc`) and GREEN after, writing `d-before,w-before,d-unload,w-unload,` in that order;
`a_throwing_unload_handler_does_not_stop_the_rest` proves the throw is logged and the listener after it
still runs; `a_document_with_no_engine_has_nothing_to_unload` covers a page with no scripts; and
`crates/meow-shell/tests/tabs_forms.rs::closing_a_tab_unloads_the_document_it_drops` runs the same close
closure main.rs uses and sees `before,unload` before the drop. Rebased onto c4ce2ec: the `js_events.rs`
conflict kept both the scroll test and the unload tests, and D216-D217 are the idle callback and the
scroll event, so this is D220. Date: 2026-12-14.
## D221: a `target=_blank` click is marked by the click, not by the URL it resolved to

Why: the shell marked a blank link's navigation by the URL it resolved at the pointer press, and the
navigation provider compared that URL with the one Blitz queued. A listener that rewrote the link's
`href` during its own click made Blitz queue the new URL, so the comparison failed and the click
navigated in place instead of opening the tab the link asked for (review of 048ecee).

How: `blank_click` sets a flag for the dispatch instead of storing a URL. `LinkNav::navigate_to` marks
the request as a tab when that flag is set, the navigation carries no content type (a form's does, and
has its own mark) and it is not a script navigation — a listener's own `location` navigation carries
the script mark, so it never takes the click's. No URL is compared: Blitz reads the element's `href`
when it performs the click's default action, after the listeners, so the tab opens at the rewritten
URL, and `preventDefault` skips the default action, so the click queues nothing.

Verify: `crates/meow-shell/tests/js_events.rs::a_listener_that_rewrites_a_blank_links_href_still_opens_a_tab`
was RED first (`the rewritten blank link was queued in place`) and GREEN after, the request carrying
`http://example.com/other`; `a_prevented_rewrite_of_a_blank_link_queues_no_tab` and
`a_listener_that_rewrites_a_plain_links_href_navigates_in_place` pin the other sides, and
`crates/meow-shell/tests/tabs_forms.rs::a_rewritten_blank_link_opens_a_tab_at_the_new_url` drives the
same request through the tab model; the existing blank-link, Ctrl-click and mouse-press tests stay
green. Date: 2026-12-14.

## D222: a throw reaches the page before the engine's log line

Why: a script, handler or timer callback that threw only reached `log_error`'s bounded line (D166).
`window.onerror` did not exist and no `error` event was dispatched, so a page's crash reporter — which
real sites install first — never learned about its own errors (review of D166).

How: the prelude reports every uncaught throw. `window.onerror(message, source, line, col, error)` is
called first when one is set; it is not an event listener, and returning `true` handles the error, per
HTML's legacy handling. Then the cancelable `error` event fires on window with `message`, `filename`,
`lineno`, `colno` and `error`; `preventDefault` handles it too. The engine's `meow-js: …` line is
written only when neither took it. A script's throw is caught after JS unwound (`eval`), so it carries
the label and line the engine named (`describe_parts`) and a null `error`; a handler's or timer's
throw carries the message and the thrown value. Two guards keep the report from becoming another
throw: a handler that throws while reporting is logged, never reported again, and a page with no
budget left (or a disposed engine) skips the dispatch and logs, since no listener could run there.
A `src` script is the one exception: the page hears `"Script error."` with no source and line 0,
because QuickJS puts source text in its messages and the bytes may come from another origin, a
cookie-bearing URL or a `file:` sibling — the engine's own log line keeps the real message, and every
`src` script is muted since the final URL after redirects is not kept.

Verify: `crates/meow-js/tests/events.rs::a_script_throw_calls_the_pages_window_onerror`,
`an_error_listener_sees_a_script_throw_and_prevent_default_keeps_the_log_empty` and
`a_timer_throw_calls_the_pages_window_onerror` were RED first (`window.onerror saw "0"` — the handler
was never called) and GREEN after, as is
`crates/meow-js/tests/budgets.rs::a_script_throw_with_no_handler_leaves_one_log_line`; the existing
hostile-interval test (`a_throwing_interval_cannot_keep_unbounded_error_strings`) and the rest of
`events` and `budgets` stay green, as does `scripts/gate.sh`. Rebased onto e19d952, where D216-D221 are
taken (`requestIdleCallback` among them, whose callback reports through the same `reportError` now), so
this is D222. Date: 2026-12-14.

## D223: `document.forms` and `form.elements` are collections rebuilt on every read

Why: the prelude had no `document.forms` and no `form.elements`, so `document.forms[0]` threw and a
library that walks a form's controls lost the rest of its script (`cannot read property 'length' of
undefined`).

How: a small `collection(items)` helper in the prelude builds a plain object with a numeric index for
each element, `length`, `namedItem` (a `name` or `id` match, null when nothing matches) and
`Symbol.iterator`. `document.forms` returns `collection(document.querySelectorAll("form"))` and
`form.elements` returns the form's `input,select,textarea,button,fieldset,output,object` descendants —
rebuilt on each read, so the list is live at the next read rather than a stale snapshot, and no new
native call or per-node bookkeeping is needed. Only the form's own subtree is listed: a control
associated by `form=` elsewhere is not included (smallest choice; the task asks for the outside control
to be absent).

Verify: `crates/meow-js/tests/dom_members.rs::document_forms_and_a_forms_elements` was RED first
(`cannot read property 'length' of undefined`) and GREEN after: `length` counts the forms, `[0]` is the
first in tree order, `namedItem` finds a form by name and by id, a missing name is null, a form's
control count and index (a `SELECT`) are right, a control outside the form is absent from `elements`,
the iterator spreads both, and a form the script adds after the first read is in the next read.
Date: 2026-12-14.
## D224: a script's `form.submit()` is queued and played on the event loop

Why: the prelude had no `HTMLFormElement.submit`, so `form.submit()` — the call a page makes to submit
without its submit button, and the fallback path many routers use — threw a `TypeError` and took the
rest of the script with it. A click on a submit control reaches the form data set, but the engine holds
the document while a script runs, so a script cannot run that path itself.

How: `Element.prototype.submit()` calls `n.formSubmit`, which records the form's node id in the engine
(the way `el.click()` records itself, bounded by `MAX_PENDING_FORMS`); `PageDoc::tick` drains the queue
and plays each id through `interact::queue_form_submit`, which builds the data set `form_data` builds
for a click — with no submitter, since `submit()` has none, so no control's
`formaction`/`formmethod`/`formenctype`/`formtarget` applies and no submit control's name goes out —
sets the form's own `target` as the new-tab mark, and queues the navigation through the same provider a
click uses. `submit()` fires no `submit` event; the primitive is defined that way, and the test asserts
a listener on the form never runs. A form no longer in the document when the tick plays the queue sends
nothing (`flags.is_in_document`, checked because Blitz's removal is deferred). A `file:` action is
dropped, as Blitz drops it for a click.

Ceiling: `submit()` names no submitter and fires no event, which is the primitive's definition; the
event a page wants (validation, `preventDefault`, a submitter) is `requestSubmit()` (D242).

Verify: `crates/meow-shell/tests/form_controls.rs` was RED first (`form.submit() queued no navigation`
for the POST and the `target=_blank` form) and GREEN after: the whole form goes in one urlencoded POST
(disabled, unnamed and the unclicked submit button excluded), the form's `submit` listener never runs,
`target=_blank` opens a background tab with the page keeping its document, and a form removed before
the tick sends nothing; `crates/meow-shell/tests/post_forms.rs::a_scripted_form_submit_reaches_the_server`
drives the same queue into the login server and sees `POST /login body=user=a&pass=b`. Rebased onto
e19d952; at commit time staging was aa357a3, where D217-D222 are taken by the scroll event,
`location.hash`, the withheld cookie's expiry, `beforeunload`/`unload`, the blank-link mark and the
throw report, so this is D223. Date: 2026-12-14.

## D225: a `<noscript>`'s content is text before the parse and one text node after it

Why: blitz parses with scripting off, so a `<noscript>`'s content is built as real elements — queryable,
and an `<img>` in it is fetched — where a scripting browser keeps the whole content as one text node.
Hiding them with the UA sheet is not enough: a page that reads `noscript.textContent` or queries inside it
sees elements.

How: the content is made text on both sides of the parse. Before it, `noscript_text_markup` walks the
markup (skipping comments and the raw-text elements, so a `<noscript>` in a script string is left alone)
and turns each `<noscript>`'s inner markup into an HTML comment of the escaped markup; the element and
its attributes stay. After it, `noscript_text` walks the tree and replaces every `<noscript>`'s children
with one text node holding the unescaped markup. The comment is what makes the head work: html5ever's
in-head noscript mode drops character tokens but keeps comments, and a body `<noscript>` could keep plain
escaped text — one carrier for both is simpler than two rules. Pre-parse rather than only post-parse
because blitz starts an `<img src>` fetch while it parses the element (`set_attribute` → `load_image`),
so a post-parse pass drops the nodes but not the request. The escape leaves no literal `-->`, so the
comment cannot end early; the unescape is one pass, so `&amp;lt;` in the page comes back as `&amp;lt;`.

Ceiling: the rewrite uses the same `outer_html`/`text_content` blitz's serializer does, so the text holds
the markup as serialized, not the page's exact bytes; a `</noscript>` inside the content ends it at the
first one, as the tokenizer would with scripting off.

Verify: `crates/meow-shell/tests/noscript.rs` was RED first (`the noscript kept its elements: [(true,
"x"), (true, "")]`) and GREEN after: `<noscript><p>x</p><img src=/a.png></noscript>` has one text child
holding the markup, `querySelector("noscript img")` is null, the loopback server never sees `/a.png`, and
a `<noscript>` in `<head>` reads the same; the depth and find tests stay green. Date: 2026-12-14.
## D226: `Element.scrollIntoView` scrolls the viewport from the layout it has

Why: every "jump to this row", "focus this error" and carousel-to-item call threw "not a function"
(KNOWN_ISSUES' list of missing members), which took the rest of the script with it.

How: the prelude's `Element.scrollIntoView(arg)` works out `end` from the argument — `false` or
`{block: "end"}` — and hands it to the `scrollIntoView` native, which reads `get_client_bounding_rect` on
the box the layout already has and moves the viewport with `scroll_viewport_by`, the same reads
`find.rs::match_y` and the scroll keys use, so no style or layout pass runs. The default (or `true` or
`{block: "start"}`) puts the element's top at the viewport top; `false` or `{block: "end"}` its bottom at
the viewport bottom; `behavior: "smooth"` is accepted and scrolls at once; a node with no box
(`display:none`, detached) or one already aligned leaves the scroll alone and asks for no redraw.

Ceiling: no smooth animation, no `inline` alignment, no `scrollMode`, and no `container` — the box scrolled
is always the viewport.

Verify: `crates/meow-shell/tests/interaction.rs::scroll_into_view_aligns_the_element_and_skips_a_boxless_one`
was RED first ("start alignment put the viewport at 0 instead of 2067") and pins start and end alignment on
an 800x600 viewport, the `display:none` no-op and an in-view element still aligned;
`crates/meow-shell/tests/js_events.rs::a_scripts_scroll_into_view_reaches_the_shell` proves the prelude
method and the native are wired, `{block: "end"}` included. Rebased onto aa357a3, where D211-D222 are taken,
so this is D223. Date: 2026-12-14.

## D227: `window.name` belongs to the tab

Why: `window.name` did not exist, so a real site's login-flow return path or checkout step read
`undefined`, wrote nowhere, and lost its state at the next navigation.

How: the prelude defines `window.name` as an accessor over two plain natives (`windowName` and
`setWindowName`) that read and write one `Rc<RefCell<String>>` cell. The cell is the tab's: `Tab` in
`nav.rs` owns it (`window_name`), `build_page_named` hands it to the engine before the first script
runs, and every document the shell builds in that tab — a click, a history move, a reload — gets the
same cell, so a write survives a same-origin navigation and the next page is born with the name
already set. The cell is kept only within the origin that wrote it: a document whose own address is
another origin — a typed address, a link, a redirect — starts with the name cleared, because a page
must not leave a value the following site reads (the later "window.name is cleared when the tab
crosses an origin" decision; it compares origins, so a move to another subdomain also starts empty,
and a document with no origin to share, `file:` or `data:`, starts empty — against any other such
document too, since every opaque origin serialises as "null"). A new tab (Ctrl+T,
Ctrl+Shift+T, a `target=_blank` link or form, a restored tab) creates a fresh empty
cell and never shares it. The write is a plain native, not `native_write!`: it changes no document,
so it charges no DOM budget. The value is capped at `MAX_WINDOW_NAME_BYTES` (2 KiB, documented beside
the native in meow-js) and a longer value is truncated at a character boundary rather than refused.

Verify: `crates/meow-shell/tests/js_events.rs::a_window_name_belongs_to_the_tab_and_the_next_document_is_born_with_it`,
`a_window_name_starts_as_the_empty_string` and `a_window_name_over_the_cap_is_truncated_not_refused`,
plus `crates/meow-shell/tests/tabs_forms.rs::a_window_name_is_per_tab_and_survives_a_navigation_and_a_reload`,
were RED first (the tests did not compile: `build_page_named`, `new_window_name`, `WindowName` and
`MAX_WINDOW_NAME_BYTES` did not exist) and GREEN after: a page writes `flow-2`, its next document
reads it, a reload keeps it, a second tab reads `""` and its write leaves the first tab's value
alone, a 4 KiB value reads back at the 2 KiB cap, and the rest of the suite stays green.
`scripts/gate.sh` is `GATE ok tests=1013/1013 perf=skipped` and `scripts/headless_window.sh` prints
`PROVED rendered=2`. Rebased onto 4ab8b68: this entry was D220 on its branch and D211-D225 are taken here,
so it is D226; the `meow-js` conflict kept both the `forms` queue (D217) and the `window_name` cell, and
the shell's `show` says the old document's goodbye (D220) before building the new one with the tab's name.
Date: 2026-12-14.

## D228: the storage merge indexes both maps instead of scanning them per key

Why: review b98910f — `merge_with_file` did a linear `find` in the loaded map and a linear
`position` in the file for every touched key, so a tab that touched 20 000 keys over a 20 000-entry
file paid about 4 x 10^8 key comparisons on the window tick.

How: one `HashMap` of the loaded map's keys and one of the file's keys to their position are built
once per flush; each touched key is then two O(1) lookups. Replacements and removals are staged by
position (`replaced`, `gone`) instead of mutating the file vector inside the loop, so the indices
never shift; a `live` count keeps the JSON comma rule exact, and the survivors are emitted in file
order followed by the appended keys in batch order — the same file, byte for byte. The quota checks
still run per accepted key with the same byte and JSON totals. `or_insert` keeps the first entry for
a key, which is the one the scans found.

Verify: `crates/meow-js/tests/storage_disk.rs::a_twenty_thousand_key_merge_is_indexed_and_writes_the_old_file`
was RED first on the scanning merge (`the merge made 400269500 key comparisons`, 8.17 s) and GREEN
after (40 000 comparisons, 0.19 s), with the written file equal to the old merge's order (19 000
replaced keys in file order, 500 removed, 500 appended). The test drives the flush through a
`#[doc(hidden)] flush_store_for_test`, because a 20 000-key batch cannot be built through `setItem`
inside the script budget — each write scans the loaded map, the same O(entries) flaw in the set
path, which this task does not change. `localstorage.rs`'s two-tabs-quota, clear-then-set and
many-writes tests, `storage_disk.rs` and `storage_hardening.rs` stay green. Date: 2026-12-14.

## D229: one TLS client configuration per (host, port), so resumption happens

Why: `PinnedTlsConnector::connect` built a `ClientConfig` for every connection, and rustls keeps its session
cache and resumption inside one, so every connection to a host was a full handshake — the review's "no TLS
resumption (per-connection ClientConfig)".

How: `client_config` looks the `(host, port)` up in `TLS_CONFIG_CACHE` (`OnceLock<Mutex<HashMap<…>>>`) and
returns the cached `Arc<ClientConfig>`; the build (a root store copy, the verifier) runs outside the lock and
the result is stored under `MAX_TLS_CONFIGS = 64`, an arbitrary entry going when the map is full — the map is
a reuse cache, not a policy, so losing any one entry costs one handshake later. The verifier reads the
accepted-certificate table during each handshake, so a cached configuration still honours an acceptance made
after it was built; the certificate tests do exactly that retry and stay green. The refusal diagnostic moved
out of the configuration into a thread-local ([`REFUSED`]): a cell inside a configuration shared by two
connections would let them report each other's certificate.

Ceiling: the key is (host, port) only, so two agents built with different `TlsConfig` settings would share a
configuration; every agent here comes from `build_agent`, which sets one. A platform verifier is not a
feature of this build.

Verify: `crates/meow-net/src/lib.rs::one_tls_config_serves_every_connection_to_a_host` was RED first
(`left: 2`, two connections to one host built two configurations) and GREEN after, with a second host
building its own; the count is the test-only `TLS_CONFIGS` thread-local, the `ORDER_PASSES` pattern.
`crates/meow-shell/tests/certificate.rs` (11) and `hsts.rs` (2) stay green. Date: 2026-12-14.
## D230: form and input IDL attributes reflect their attributes

Why: alpha item 7's script side — `input.type`, `input.name`/`placeholder`, the constraint members
and a form's `action`/`method`/`enctype`/`target`/`noValidate` were undefined, so
`input.type === "checkbox"` was false and `form.action` read undefined.

How: the prelude's `HTMLElement` prototype gets tag-gated reflectors built from three small helpers:
`textReflect` (the attribute, an HTML default, optional lowercasing), `boolReflect` (presence; the
setter adds or removes the attribute) and `actionReflect` (the attribute resolved against the
document through `new URL(value, n.getHref())`, "" when absent). Inputs reflect `type` (default
`text`, lowercased), `name`, `placeholder`, `required`, `multiple`, `min`, `max`, `step` and
`pattern`; forms reflect `action`, `method` (lowercased, default `get`), `enctype` (default
`application/x-www-form-urlencoded`), `target` (default "") and `noValidate`. Every getter returns
`undefined` on a tag its interface does not cover, and a setter there stores an ordinary own property
instead of dropping the write, which is what a browser does and what a custom element's
`connectedCallback` relies on to keep state.

Verify: `crates/meow-js/tests/form_reflection.rs::form_and_input_idl_attributes_reflect_their_attributes`
was RED first (every read came back empty: `,,,,,,,,`) and GREEN after: the checkbox input reads
`checkbox,n,p,true,false,,,,`, a typeless input reads `text`, the form reads
`post,text/plain,http://example.com/go,true`, a bare form reads
`get,application/x-www-form-urlencoded,,`, a div reads `undefined` for action/type/method/required,
`required = false` removes the attribute, `name = "renamed"` sets it, and a div's `action = …` leaves
its own attribute untouched while the property reads `/set` back, and a custom element's
`connectedCallback` write and a button's `name` survive the same way. `dom_members.rs` and the rest
of the suite stay green, and
`scripts/gate.sh` prints `GATE ok`. Date: 2026-12-14.
## D231: `alert`, `confirm` and `prompt` answer with the safe value and draw nothing

Why: the three legacy dialog calls did not exist, so a submit handler's `confirm('Discard?')` — or an
`alert(...)` before a destructive action — threw a `TypeError` and took the rest of the handler with it
(alpha item 8's basic JavaScript).

How: the prelude's globals block ends with the three stubs, each stringifying its arguments first so an
object reaches the stub instead of throwing inside it: `alert` returns undefined, `confirm` returns false
(there is no user here to consent, so that is the safe answer), `prompt` returns null (nothing is entered),
and nothing is written to stderr. A page that branches on the answer takes its "no" path instead of dying.

Ceiling: no dialog is drawn and no answer can ever be given; a real modal — and the `<dialog>` element —
needs the window to own focus and input, which it does not.

Verify: `crates/meow-js/tests/dialogs.rs::alert_confirm_and_prompt_answer_without_a_dialog` was RED first
(`confirm is not defined`) and GREEN after: the page records `function|false|null` in `document.title`, a
second call inside `try`/`catch` with an object, an array and `null` does not throw, and `errs` is empty.
Date: 2026-12-14.

## D232: `document.URL`, `documentURI`, `baseURI` and `compatMode`

Why: KNOWN_ISSUES' location entry assumed `document.URL` existed, but the document object had none of
the four members, so a script reading `document.URL` for a canonical link or `document.compatMode` for
a layout branch got undefined.

How: `document.URL`, `document.documentURI` and `document.baseURI` return `n.getHref()`, the loaded
address. A URL a `history.pushState` left behind belongs to `location.href`, the shortcut
KNOWN_ISSUES and D218 already document; `baseURI` is the same string because no `<base>` handling
exists. `compatMode` is `"CSS1Compat"`: Blitz exposes no quirks mode, so a layout branch takes that
path every time. `lastModified` stays absent on purpose — this engine carries no response date to answer
it; `characterSet` and `contentType` came later, from the response's own metadata (see the
`document.characterSet`/`document.contentType` entry).

Verify: `crates/meow-js/tests/document_metadata.rs::document_metadata_names_the_loaded_address_and_its_mode`
was RED first (the URL members and `compatMode` all read empty) and GREEN after: all three equal
`http://example.com/dir/page`, `compatMode` is `CSS1Compat`, and after
`history.pushState(null, '', '/other')` `location.href` is `http://example.com/other` while
`document.URL` is still the loaded address. The `history_api`, `url_spec` and `url_attributes` suites
stay green. Date: 2026-12-14.
## D233: `Referer` is sent from the page's URL, and `document.referrer` reads it back

Why: the browser sent no `Referer` at all, and `document.referrer` did not exist, so a site's hotlink
rule, POST-CSRF check or analytics gate took the wrong branch. Browsers send a `Referer` by default;
matching their policy is what makes those checks answer the way the site expects.

What: `meow-net`'s one request funnel (`send_start` → `request`) now adds `Referer` from the request's
initiating document, never from a page's script. `Route` grew a `referrer` field beside `initiator`:
the two agree for a link, but a sub-resource, a form POST and a `fetch()` name their page while their
`initiator` stays `None`, so `SameSite=Strict` withholding (the `initiator`'s other job) is untouched.
The value follows the default browser rule (`referer_for`): the full page URL when the request is on
the page's own origin, only `scheme://host[:port]/` when it crosses origins, and no header at all on
an https-to-http downgrade. The fragment and any userinfo are dropped, and the redirect chain keeps
the original page, because the initiating document never changes per hop. A typed load, a bookmark, a
history move and a restored tab have no initiating document and send none.

What: the initiating document also reaches the page itself. `Page` carries `referrer` (filled by
`Navigator::land` from the load's initiator, cut by the policy and against the final URL after
redirects — the URL the destination actually has, so a same-origin exit link that lands cross-origin
exposes only its origin; `None` for a generated page, a move or a restored tab).
`build_page_with_referrer` hands it to `meow_js::start_with_policy_and_name`, which takes the tab's
`window.name` cell (D227) and the referrer into the same engine build, and a new `referrer` native
answers `document.referrer` with that cut — the origin across origins, no fragment or userinfo, nothing
on a downgrade — computed against the final URL after redirects, so a page cannot read what the
`Referer` header refused. The two per-document facts share one builder and one engine entry rather than
a constructor per combination.

Test first: `crates/meow-net/tests/headers.rs` pins the four wire cases (`a_subresource_from_a_page_…`
`carries_the_full_page_url`, `a_cross_origin_request_carries_only_the_page_origin`,
`an_https_page_asking_for_http_sends_no_referer`, `a_typed_load_sends_no_referer`), all RED before the
funnel changed; `crates/meow-shell/tests/js_events.rs::
document_referrer_names_the_page_a_link_came_from` reads "" for a typed page and the previous URL for a
page a link reached, RED first (`"undefined"`). The header, cookie, navigation, tab, scroll-into-view,
`window.name`, hashchange, dialog, form-reflection and loading suites stay green. Date: 2026-12-14.
## D234: `MouseEvent`, `KeyboardEvent` and `FocusEvent` constructors

Why: `window.Event` existed, but the three interfaces did not, so a page building a synthetic event
(`new MouseEvent('click', {bubbles: true})`) threw and a feature-detection library took the wrong
path.

How: three classes beside `Event` in the prelude, each extending `Ev` (so `dispatchEvent` accepts
them) and copying the spec's init fields with its defaults — MouseEvent's `detail`, `screenX`/`Y`,
`clientX`/`Y`, four modifiers, `button`, `buttons`; KeyboardEvent's `key`, `code`, `location`,
`repeat`, `isComposing`, four modifiers and the legacy `keyCode`/`charCode`; FocusEvent's
`relatedTarget`. `type`, `bubbles` and `cancelable` stay the base's, and the base still copies every
init member, as `Event` already does.

Verify: `crates/meow-js/tests/event_constructors.rs::mouse_keyboard_and_focus_events_carry_their_init_fields`
was RED first (`MouseEvent is not defined`) and GREEN after: `new MouseEvent('click', {bubbles: true,
clientX: 7})` reads 7 and a div's listener sees `click,7,true` through `dispatchEvent` (which returns
true), `new KeyboardEvent('keydown', {key: 'Enter', code: 'Enter', keyCode: 13})` reads those,
`new FocusEvent('focus', {relatedTarget: el})` returns the element, and bare instances read the spec
zeros/false/""/null (`key` and `code` empty, `keyCode`/`charCode` 0). The `events`,
`compat_interfaces` and `messaging` suites stay green. Date: 2026-12-14.

## D235: the document answers `getElementsByName` and the `links`/`anchors`/`images` collections

Why: an ordinary page reads `document.getElementsByName('csrf')` and `document.links.length` before
its own code does anything; both were undefined, so the script stopped on a `TypeError` and the page
stayed blank where a browser would have drawn it.

What: `getElementsByName(name)` selects `[name]` through `querySelectorAll` and filters on the exact
`name` attribute, so a name containing a quote cannot break a selector and the answer is in document
order. `links` is `a[href],area[href]`, `anchors` is `a[name]` and `images` is `img`; each is an array
in document order built by a fresh query on every read, as `scripts` already was, so the tree is the
only state and a node the page removes leaves the next answer.

Test first: `crates/meow-js/tests/document_collections.rs::
named_lookups_and_link_collections_follow_the_tree` was RED first (`not a function`) and GREEN after;
it pins the order (the `area` last in `links`), the counts (two named inputs, three links, one anchor,
two images) and that a removed link is gone from the next read. Date: 2026-12-14.

## D236: `compareDocumentPosition`, `isEqualNode` and `normalize` on the node object

Why: a library that sorted node handles, decided whether two handles were the same element, or relied
on adjacent text being merged threw on the first call, and text nodes a script built stayed
unmerged.

How: three `Node.prototype` methods over the existing natives. `compareDocumentPosition` walks the
ancestor chains with the prelude's `pathOf`: different roots give DISCONNECTED (1), another node on
one side gives PRECEDING|CONTAINS (2|8) when it is the ancestor or FOLLOWING|CONTAINED_BY (4|16) when
it is the descendant, and distinct branches are ordered by their children's indices at the common
ancestor; a node against itself is 0. `isEqualNode` compares node type, tag case-insensitively, every
attribute name and value (`n.attrNames`/`n.getAttr`), children recursively, and text by `n.getText`;
a null, document or other non-node argument is false. `normalize` walks the child list, folds each
run of adjacent text children into the first (concatenating `data`), drops an empty text node,
recurses into element children and leaves them in place; the siblings are removed only after the
merged text is written, because that write can be refused (merged text over the text budget) and an
earlier removal lost their text from the page.

Ceiling: the implementation-specific bit (32) is not set on a disconnected pair, and the document
object itself is not a `Node` here, so it is never an argument.

Verify: `crates/meow-js/tests/node_order.rs::node_order_equality_and_normalization` was RED first
(`not a function`) and GREEN after: `a.compareDocumentPosition(b)` is 4 with no PRECEDING bit,
`b.compareDocumentPosition(a)` is 2, the parent/child pair is 20 (4|CONTAINED_BY) and 10
(2|CONTAINS), a detached node is 1 from either side, a node against itself is 0, a deep clone is
`isEqualNode` its source but a different handle, one changed attribute makes it unequal, null and the
document read false, and three adjacent text nodes normalize to one with the same text (`3` children,
`onetwothreefour`, element child in place). A later test,
`a_normalize_that_cannot_write_the_merge_keeps_the_text`, was RED first (`true,1,600000`: the
sibling's text was gone after the refused write) and GREEN after (`true,2,1200000`). The `dom`,
`dom_members` and `events` suites stay green. Date: 2026-12-14.
## D237: `navigator.sendBeacon` is a same-origin POST the document going away cannot abort

Why: a page's unload hook (`beforeunload`/`unload`, D220) has no other way to send its analytics or
logout ping, and `navigator.sendBeacon` did not exist: the one call the handler makes threw as the
document went away, so the ping was lost exactly when it was needed.

What: `sendBeacon(url, data)` sends a POST with a `text/plain;charset=UTF-8` body through the existing
`fetchStart`, on the fetch thread, and answers true; the page keeps no id in `FETCHES` and never sees a
response — the native's own in-flight entry is what bounds the request, so the document being replaced
does not abort it. The native's last argument marks the request ignored: its thread skips decoding the
response, and the poller drops the result before any fetch handler runs, so a beacon cannot wake the
page as a settled fetch. It answers false, and sends nothing, for a body over 64 KiB of UTF-8 bytes, for a
target refused by `fetchStart`, and for a cross-origin URL: this build's fetch is same-origin only, so
a cross-origin beacon is not sent at all rather than half-sent.

Test first: `crates/meow-js/tests/beacon.rs::a_beacon_posts_its_body_and_the_page_never_sees_a_response`
was RED first (`not a function`) and GREEN after: the loopback server reads `POST /beacon` carrying
`x=1` under the beacon content type, and the page read true. `a_beacon_over_the_cap_or_off_origin_sends_nothing`
pins 64 KiB + 1 and the cross-origin false with nothing reaching the wire, and
`crates/meow-js/tests/fetch.rs::a_beacon_posts_through_the_fetch_thread_and_stays_out_of_the_pages_fetches`
pins the same wire result beside the fetch suite and that the poller reports no settled fetch for it.
The fetch, XHR and abort suites stay green. Date: 2026-12-14.
## D238: find-in-page folds Unicode case when either side needs it

Why: `find_matches` lowered the needle and every text node with `to_ascii_lowercase`, so `ångström`
never matched `ÅNGSTRÖM`, and the `TextMatch.offset` it returned indexed the lowered copy rather
than the page's text.

How: the needle is folded once with `char::to_lowercase`. An ASCII text node keeps the fast path
(`to_ascii_lowercase`, whose offsets are the original's). A non-ASCII text node is folded with
`char::to_lowercase` into one string plus a per-character table of the source byte offset of each
folded character (a lowercase that expands to several characters maps all of them to the same
source); each match's folded offset is walked forward a character at a time to that source offset,
so `TextMatch.offset` points into the original `text.content`. No new dependency (std only);
`MAX_MATCHES`, document order and the skipped head/script/style/noscript/template text are
unchanged.

Ceiling: the table is per folded character, so a text node still stores one `usize` per produced
character (not per byte); matching remains non-overlapping and within one text node.

Verify: `crates/meow-shell/tests/find_case.rs` was RED first (`ångström` found nothing) and GREEN
after: `ångström` finds `x ÅNGSTRÖM` once at offset 2, `ÄRGER` finds `ärger` at 0, ASCII offsets
stay 0 and 8, a non-ASCII miss is empty, and style/script text is still skipped. `find_scroll.rs`,
`find_cap.rs` and the find unit tests stay green. Date: 2026-12-14.

## D239: a damaged bookmarks file is copied aside before the rewrite that drops its lines

Why: `Store::bookmark` rewrites `bookmarks.tsv` whole, and the reader skips a line whose cells are
missing, so one Ctrl+D deleted that line for good — the rewrite's own comment said a malformed line is
not copied. A byte that is not UTF-8 fared no better: the lossy read kept the readable records but the
rewrite then wrote the replacement character in its place.

What: before the rewrite, `bookmark` reads the file once and, when a line would be skipped or the bytes
do not decode, copies the original bytes to `bookmarks.tsv.bak` through the same atomic, 0600
`rewrite_bytes` the file itself uses. An existing `.bak` is kept rather than replaced: after the first
damaged write it is the only copy of what that write lost. A clean file writes no backup; a file that
cannot be read still refuses the write, and so does a backup that cannot be written — the rewrite now
waits for it rather than dropping the lines it holds.

Test first: `crates/meow-shell/tests/bookmarks.rs::a_damaged_line_is_backed_up_before_the_rewrite`
was RED first (`the backup: NotFound`) and GREEN after; `a_second_damaged_write_keeps_the_first_backup`
and `a_byte_that_does_not_decode_is_backed_up_verbatim` pin the keep-first and verbatim-bytes rules,
and `a_clean_bookmarks_file_writes_no_backup` the negative half. The duplicate, ceiling, trim and
`one_unreadable_byte_does_not_cost_every_saved_bookmark` tests stay green. Date: 2026-12-14.

## D240: a page's `Referrer-Policy` decides its next navigation's `Referer`

Why: `referer_for` computed the header from the initiator's URL alone, so a page that answered
`Referrer-Policy: no-referrer` (or `same-origin`, `origin`, `origin-when-cross-origin`) still leaked
its address on the next link, and the policy was not even parsed.

How: `meow_net::ReferrerPolicy` (`NoReferrer`, `SameOrigin`, `Origin`, `OriginWhenCrossOrigin`, the
default `StrictOriginWhenCrossOrigin`) parses the response header's comma-separated tokens and keeps
the last one this build knows. `Started` parses the final response's header, and `Loaded` /
`FetchedDocument` carry the policy to the shell. `Route` carries it for every hop;
`document_download_from_with_referrer` and `post_for_with_referrer` are the entry points the shell's
`load_http` / `post_http` call, while the old functions keep the default for every other caller. The
`Navigator` remembers the policy of the page on screen (`land` and the shell's `show`), and every new
`Job` copies it, so a link, a form, a history move and a reload all send what that page allowed.
`referer_for(initiator, target, policy)` then applies it: `no-referrer` nothing, `same-origin` the
full URL only on the page's origin, `origin` the origin alone, `origin-when-cross-origin` the full URL
on-origin and the origin cross-origin, and the default strict policy the same plus nothing on an
https-to-http hop.

Ceiling: sub-resource requests (`Route::for_document` / `for_fetch`) still use the default policy, as
the task scoped; a cache hit and a local file have no header and carry the default. `strict-origin`
and `unsafe-url` are not in the build's list, so a header naming only them falls back to the default
rather than sending more or less than a browser would.

Verify: `crates/meow-net/tests/referrer.rs` (RED first: `document_download_from_with_referrer` did not
exist) covers each policy's next-hop `Referer`, a cross-origin `origin-when-cross-origin` hop sending
only the origin, the strict https-to-http hop sending none, the header's last known token and a POST's
policy; `crates/meow-shell/tests/navigation.rs::
a_pages_referrer_policy_travels_to_the_next_links_request` proves a response's `Referrer-Policy: origin`
reaches the next link's request (RED first: `Page.referrer_policy` did not exist). Date: 2026-12-14.
## D241: `window.name` is cleared when the tab crosses an origin

Why: the tab's name cell outlived every navigation, so a page on one site could leave a tracking
value that the next, cross-origin site read (`window.name` is a well-known fallback for state a
browser does not hand across sites). Browsers reset the name on a cross-origin navigation.

What: `WindowName` (`Rc<meow_js::WindowName>`) now holds the value and the origin of the document that
last wrote it; the `setWindowName` native records `url`'s origin beside the value it truncates and
stores. `start_with_policy_and_name` compares the new document's `base` origin with the stored one and
clears the name when they differ. Same-origin navigation and a reload keep it — a `file:`/`data:`
reload is a navigation to an opaque origin, so it starts empty instead; a new tab starts empty,
and a document with no address — or one whose address does not parse — leaves the cell as it was.

Test first: `crates/meow-shell/tests/tabs_forms.rs::a_window_name_does_not_cross_an_origin` was RED
first (a document at `http://other.test/` read `flow-2`, the previous site's value) and GREEN after:
`http://example.com/` writes `flow-2`, `http://example.com/next` reads it, `http://other.test/` reads
`""`, and returning to the first origin still reads `""`. The per-tab/navigation/reload, truncation
and empty-string tests stay green. Date: 2026-12-14.

## D242: `requestSubmit()` runs the submit event a click would, then the click's own rules

Why: a form had `submit()` (queued, no event, no submitter, D223) but no `requestSubmit(submitter?)`,
which frameworks call to run their validation and `submit` handlers; a page that wanted the event and
`preventDefault` had no API for it.

What: the form element resolves its submitter — the one passed (a submit button this form owns and has
enabled, else a `TypeError`), or the form's first such button — fires one bubbling cancelable `submit`
carrying it, and when unprevented queues the form through a new `formRequestSubmit` native with that
submitter. The queue now carries `(form, submitter)`; the shell drains it through
`queue_form_submit`, which applies the submitter's `formaction`/`formmethod`/`formenctype`/`formtarget`
and puts its name and value in the data set exactly as the click path does. `form.submit()` still names
no submitter and fires no event.

Test first: five cases in `crates/meow-shell/tests/form_controls.rs` were RED (no navigation queued, an
empty listener log) and GREEN after; they cover the default button, an explicit one, a prevented event
with one listener and the submitter name, a form with no button (GET query), and `TypeError` for a text
input, a disabled button and a detached one. Date: 2026-12-14.
## D243: `style-src` holds a page's own inline CSS before the style pass

Why: `Content-Security-Policy` was enforced for scripts only, so a page whose header said
`style-src 'none'` still applied its `<style>` blocks and `style=` attributes — the policy answered for
every script and for no style.

What: `Policy` keeps a second source list, `style_sources`, from `style-src` (else `default-src`, first
occurrence only, `'strict-dynamic'` ignored, an empty list a restriction with no matching source), and
`allows_inline_style` answers on a nonce or `'unsafe-inline'`. A nonce or hash source makes
`'unsafe-inline'` inert here too (CSP3): the hash is dropped from the list and a hash-only list is a
restriction with no matching source, so a page that pins its styles with a hash refuses every inline
style rather than falling open (this build cannot match a style's text to its hash). A list naming only
tokens this build cannot judge stays fail-open, as the script rule's unjudgeable tokens do. The shell
scrubs the parsed document before scripts and the first style pass: a refused `<style>` keeps its node
and loses its text, a refused `style=` attribute is deleted; linked stylesheets stay with Blitz's net
provider. Merged with the hash-source work: the script list keeps its decoded `HashSource`s and the
`has_hash` suppression while the style list is parsed from the same header text, so `script-src` and
`style-src` can be stated together. The build runs that scrub once, before the scripts;
`PageDoc::refuse_if_too_deep` runs it again whenever a script has changed the tree (the same change
signal that gates the depth measure), so a `style=` attribute or a `<style>` element a script adds with
`setAttribute('style')`, `innerHTML` or `appendChild` is refused before the next style pass — one extra
O(nodes) pass on a changed tick, which is the bound the depth measure already pays. Ceiling:
`style-src-elem`/`style-src-attr` are not parsed yet (their own fallback chains).

Test first: `crates/meow-shell/tests/csp.rs` was RED (three refusal cases saw a 123px box) and GREEN
after; the five style cases cover `'none'`, `'unsafe-inline'`, the `default-src` fallback, a nonce and a
`style=` attribute. A later test,
`crates/meow-net/tests/csp_policy.rs::a_style_hash_or_nonce_makes_unsafe_inline_inert`, was RED first
(`a style hash did not suppress 'unsafe-inline'`) and GREEN after: `'sha256-…' 'unsafe-inline'` and a
hash-only list refuse an unhashed style, a nonce suppresses `'unsafe-inline'` and a matching nonce still
runs its style. The script cases stay green. A later test,
`crates/meow-shell/tests/csp.rs::a_style_a_script_adds_is_held_to_the_policy`, was RED first
(`style-src 'none': a style the script added to #box set 123px`) and GREEN after: under `'none'` a
timer's `setAttribute('style', …)`, its `innerHTML` markup and the `<style>` element it appends all
apply nothing, and under `'unsafe-inline'` all three still apply; `a_nonce_lets_a_script_add_its_style_block`
pins that a nonce a script sets on the element it builds still admits the sheet. Date: 2026-12-14.

## D244: `form.reset()` restores every control from its markup default

Why: a page that calls `form.reset()` after a failed validation threw, because a form had no
`reset()`, and `defaultValue` was missing too (`defaultChecked` already existed).

How: `reset()` on the form element fires one bubbling cancelable `reset` through `dispatchEvent` and
returns when the event was prevented; a `_resetting` flag held across the body in a `try`/`finally`
makes a listener that calls `reset()` again a no-op, as a browser's "locked for reset" does. Otherwise
it walks the form's existing `elements` collection (the D220 ownership walk): an input's value comes
back from its markup default (a file input is left alone — its value is the user's pick), a checkbox
or radio's `checked` from its `checked` attribute through `n.setChecked`, a textarea's value from its
original text, and a select each option's selected state from the `selected` attribute through `_mark`.
Because the `selected` attribute is the engine's only selectedness state (D70) and a script's choice
rewrites it, `_mark` now remembers the attribute an option had the first time it is changed
(`_defaultSelected`), and `reset` replays that; an option nothing touched still carries its authored
attribute. The `value` attribute is the value state the same way, so the `value` setter remembers the
attribute it replaces the first time a script writes (`_defaultValue`), and `defaultValue` and `reset`
read that instead of the rewritten attribute — except for an input whose value mode is "default"
(`hidden`, `submit`, `image`, `reset`, `button`, `checkbox`, `radio`, `file`), where the attribute is
the value itself: the write already is the default, so nothing is remembered and a reset leaves it
alone. `defaultValue` is that remembered `value` attribute, or a textarea's text content, with the same
setters `defaultChecked` has.

Test first: the two tests in `crates/meow-shell/tests/form_controls.rs` were RED first
(`TypeError: not a function` from the timer, the reset never ran, `#seen` empty) and GREEN after:
typing, a checkbox, a radio and another option all come back (`alice|true|false|true|s|hello world`),
the listener sees `bubbles`/`cancelable`, `defaultValue`/`defaultChecked` read the markup, and a
prevented reset leaves `alicex|false|l`. Two later tests were RED first and GREEN after: a `reset`
listener that calls `f.reset()` ran 54 times (`54` instead of `1`) and now runs once with no error, and
`input.value = 'bob'` after a `value=alice` markup read `bob|bob` before the reset and now reads
`bob|alice`, with the reset restoring `alice`. A review later found that remembering the attribute for
every type undid a script write to a hidden input (a reset restored the markup token, so a submitted
form sent the wrong value): `a_script_write_to_a_default_mode_input_survives_a_reset` was RED first
(`a|a`) and GREEN after (`b|b`). The other form_controls, `form_state` and POST tests
stay green. Date: 2026-12-14.

## D245: `window.isSecureContext` reads the document's URL, and a `file:` target is its own base

Why: `window.isSecureContext` did not exist, so a page gating crypto, clipboard or service-worker code
on it read `undefined` and took the wrong branch. `base_url` also gave a `file:` target no base — only
a plain path became a file URL — so the document reported blitz's default `data:` URL, not the file it
came from.

What: the prelude defines `isSecureContext` as an accessor over the document's URL: https, `file` and
`http` on the loopback hosts (`localhost`, `127.0.0.1`, `[::1]`) are secure, plain `http` elsewhere and
an address that does not parse are not. It is an accessor, not a value, because the prelude is
evaluated against the placeholder document before the real one is swapped in (`Js::enter`).
`base_url` now returns a `file:` target as its own base, as it already did for a plain path, so the
document knows the file it was loaded from — which is what makes the `file` rule answer true, and fixes
`document.URL`/`baseURI` for such a page — while an internal `meow://` page still has none.

Test first: `crates/meow-shell/tests/secure_context.rs::is_secure_context_follows_the_document_url` was
RED first (`undefined`, then `false` for the file page) and GREEN after; it pins https, plain http,
`localhost:8080`, `127.0.0.1`, `[::1]:8080` and `file:///tmp/x.html`. The compat_globals,
compat_interfaces and file-page suites stay green. Date: 2026-12-14.
## D246: `document.defaultView` and `node.ownerDocument`

Why: framework code reaches the window from any element with `el.ownerDocument.defaultView`, and both
steps were missing, so the read was `undefined` and the next property access threw.

How: `defaultView` is a getter on the document object answering the global object `g`, the same object
`window` exposes. `ownerDocument` is a getter on `Node.prototype` answering the document for every
element and text node. The document here is a plain object rather than a `Node` wrapper, so there is no
document node for a node's tree walk to end at and no per-node owner to look up: the same document is
the answer for the whole tree, and the document object itself answers `ownerDocument` as `null`, as a
browser's document does (there is no parent document here to point at).

Verify: `crates/meow-js/tests/node_identity.rs` was RED first (the script threw on
`document.defaultView.document`: "cannot read property 'document' of undefined") and GREEN after:
`document.defaultView === window`, `el.ownerDocument === document`, a text node's `ownerDocument` is
`document`, `document.defaultView.document === document` and `el.ownerDocument.defaultView === window`.
A later test, `the_document_has_no_owner_document`, was RED first (`false,undefined`: the document's
member did not exist) and GREEN after (`true,null`): the document object answers `null`, so code that
spots a Document by `ownerDocument === null` reads right. The `dom_members` and `dom` suites stay
green. Date: 2026-12-14.

## D247: `item(i)` on every node list the prelude returns

Why: a page or framework indexes a list with `nodes.item(0)`; the arrays `querySelectorAll`,
`getElementsByTagName`/`getElementsByClassName`, `childNodes` and `children` returned had length,
indices and iteration but no `item`, so the call threw.

How: one `nodeList(items)` helper beside `collection` tags the array those reads already build with
`item(i)`, which truncates the index and answers the entry at `0 <= i < length`, null past either end
(so `-1` and `9` are null rather than undefined). It wraps the document's and an element's
`querySelectorAll`, `Node._kids`, `Element.children`, the `getElementsByName` filter's fresh array and
the empty list `getElementsByClassName` answers for an empty class name;
`document.scripts`/`links`/`anchors`/`images` and `getElementsByTagName`/`getElementsByClassName`
reach it through `querySelectorAll`. The result stays
a real array, so `.find`, `.filter`, `.forEach`, `indexOf` and spread keep working, and `collection`
(the forms/`namedItem` surface) is untouched.

Verify: `crates/meow-js/tests/node_list.rs` was RED first ("not a function" on
`querySelectorAll('p').item(1)`) and GREEN after: the second p by `item(1)`, null for `item(9)` and
`item(-1)`, `childNodes.item(0)` is `firstChild`, `children.item(0)`, `getElementsByTagName('p').item(0)`,
`document.scripts.item(0)`, `getElementsByClassName('k').item(0)` and null from an empty class match.
A later test, `a_named_collection_answers_item`, was RED first ("not a function" on
`getElementsByName('n').item(0)`) and GREEN after (`one,two,null`). `dom_members`,
`document_collections` and `dom` stay green. Date: 2026-12-14.

## D248: the hash setter marks its request, so a fragment move never loads

Why: D218 had the shell infer a fragment move by comparing the request URL with `doc.url()` — the
address the page was loaded at. Two ordinary cases fell through to a full load: setting a hash back to
the fragment the page was loaded with (the URL equals the loaded one, so it read as a reload), and
setting one after `pushState` changed the entry's path (the path differs, so the shell fetched a URL
the page never loaded, often a 404). Both lost the page's state, worse than the no-op the setter was.

How: the setter queues a request carrying its own mark instead of a URL to compare. `meow-js` has
`SCRIPT_FRAGMENT` beside `SCRIPT_NAVIGATION`/`SCRIPT_REPLACE`, set by a new `navigateFragment` native
(a copy of `navigate` with `replace = false`) and taken by `LinkNav::navigate_to` before the URL-cap
return, so it cannot leak into the next navigation. It lands on `NavRequest::fragment` (false for a
POST, which never comes from the setter). `interact::scroll_to_fragment(doc, url, marked)` scrolls the
page's document and answers true for a marked request whatever URL it names; an unmarked request keeps
D218's URL rule, so a fragment link that reaches the queue and a reload behave as before. `main.rs`'s
`fragment_navigation` passes the mark through.

Ceiling: a marked request still travels the queue's newest-per-document rule, and U1/F4 still refuse
it while a typed load or the abandoned-fetch cap is in the way (the review's later item).

Verify: two tests in `crates/meow-shell/tests/js_events.rs` were RED first (no `NavRequest::fragment`,
`scroll_to_fragment` took two arguments) and GREEN after: a page loaded at `#one` that sets `#two` and
then back to `#one` marks both requests, scrolls back under 100 px and the loopback server counts 0,
while the unmarked rule still answers false for the same URL; and a `pushState` to `/hash/inbox`
followed by `location.hash = 'x'` marks a request for `/hash/inbox#x`, scrolls it, counts 0 and keeps
`location.pathname` at `/hash/inbox`. `setting_location_hash_scrolls_the_page_without_a_request` was
updated to the new signature without loosening an assertion. Date: 2026-12-14.
## D249: the `scrollIntoView` rect walk refuses a stale layout link

Why: `Element.scrollIntoView` read Blitz's cached layout links through `get_client_bounding_rect`.
A page that moves a node out and then frees the ancestors it was laid out under (`innerHTML`,
`textContent`) before the next layout leaves those links naming a freed slot, and Blitz indexes the
slot with panic — the whole browser died, because no `catch_unwind` wraps a page native.

How: `scroll_into_view` refuses when any cached link Blitz's rect walk may follow (`layout_parent`
and `containing_block()`, transitively) is dead. `layout_links_live` walks those links with a visited
set, so the work is bounded by the tree and a link that cycles cannot loop it; a live chain still
scrolls exactly as before and no layout pass is forced. A non-atomic inline has no box of its own: its
rect is the union of the inline root's cached text-layout fragments, whose span ids a script can free
inside the same paragraph, so the native scrolls the inline root's own box instead — reached only
through the links the guard just checked. The shell's find-in-page step (`find::match_y`) reads the
same rects for a match's parent, so it takes the same guard and the same inline-root swap;
`layout_links_live` is public for it.

Verify: two `crates/meow-shell/tests/js_events.rs` tests were RED first — the block page panicked at
blitz-dom `document.rs:2925` ("invalid SlotMap key used") and the inline page at `node.rs:1759`
(`Option::unwrap` on `None`) — and GREEN after: each page moves its target out, empties the old
ancestor with `innerHTML`, calls `scrollIntoView`, then sets `document.title = 'ran'`; the title reads
`ran` and the viewport stays at 0. A third test was RED first (panicked at `node.rs:1904`) and GREEN
after: a page empties a sibling inline's `innerHTML` in the same paragraph and scrolls a span, which
now lands on the paragraph's top instead of walking the freed span id. A fourth, in
`crates/meow-shell/tests/find_scroll.rs`, was RED first at the same `node.rs:1904` and GREEN after: a
page frees a span inside a paragraph and a find step over a match in its sibling reads the paragraph's
box instead of the freed id.
`a_scripts_scroll_into_view_reaches_the_shell` stays green.

Ceiling: the rect is still the last frame's (a node appended in the same script has no box yet), an
inline target scrolls to its paragraph's top rather than its own line, and `{block: "nearest"}`/
`"center"` are still treated as `"start"` — the review's later items. Date: 2026-12-14.

## D250: a `scroll` listener's tree is measured and refused like a timer's

Why: `PageDoc::scrolled` ran the page's `scroll` listeners and returned, while `tick` and `drive`
both end by playing queued clicks and re-measuring the tree. A listener could therefore build text
past the shell's layout cap (2 MiB) and keep it up to the JS text budget (64 MiB); the next style
and layout pass on the window thread then froze every tab — the limiter every other page path
enforces was bypassed through the new scroll event.

How: `scrolled` now calls `drain_clicks` (bounded by the one-second click window) and
`refuse_if_too_deep` (measures only when the engine's tree-changes counter moved) after the listener
block, the same two lines `drive` has, before it answers `true`. No limit moves.

Verify: `crates/meow-shell/tests/js_events.rs::a_scroll_listeners_text_past_the_layout_cap_is_refused`
was RED first (the listener appended 3 × 900 000 characters and the page kept them, with no
`#reason`) and GREEN after: one Down key scrolls and the refusal document is what the page shows. The
scroll-event and scrollIntoView tests and `script_depth` stay green. Date: 2026-12-14.
## D251: `rangeCount` and `isCollapsed` are read from the selection's ranges, not its text

Why: both properties called `selectedText`, which builds the whole selected string just to test it for
null. After Ctrl+A on a big page that is O(page text) per property read, and a page's timer can run it
again and again, so a hostile page could make every tick pay it. It also answered `0`/`true` for a
selection made only of inline boxes (a control, an image), where a browser has one range that is not
collapsed.

What: a new `hasSelection` native answers `!get_text_selection_ranges().is_empty()` — a field read —
and both properties use it; `toString` still builds the text, which is what Ctrl+C copies. The
quadratic inline-box scan inside blitz-dom's selected-text read is upstream and stays, now named in
KNOWN_ISSUES: a selection covering many inline boxes still pays it on `toString`/Ctrl+C, but the two
properties no longer reach it. A gate check (`SEAM ok`) fails when a crate's `src/` calls
`with_page_budget`, the test seam that raises the page budget a call into JS is clamped to.

Test first: `crates/meow-shell/tests/selection.rs::a_selection_of_an_inline_box_alone_is_a_range` was
RED first (`selected:0|true`) and GREEN after: a paragraph whose text is one `<input>` box is selected,
and the page's timer reads `rangeCount`/`isCollapsed` as 1/false. The drag, Ctrl+A and clear tests stay
green. The gate check was proven red with a planted `src/` caller and green without. Date: 2026-12-14.
## D252: `classList.replace` answers false for a token that is not there

Why: `replace` threw `NotFoundError` when the old token was absent. Every browser returns false, so the
guard idiom a page writes — `if (!el.classList.replace(a, b)) el.classList.add(b)` — threw instead and
stopped the rest of the script.

What: a missing token answers false and leaves the list alone; a present one is replaced in place and
answers true, as before. No token validation is added: an empty or whitespace-bearing argument is still
accepted where a browser would throw (a named gap, not a crash). The existing test pinned the throw and
now expects the false answer, which the spec and every browser give.

Test first: `crates/meow-js/tests/classlist.rs::replace_of_a_token_that_is_not_there_answers_false` was
RED first (`Error: the token is not in the list`) and GREEN after; the item/value test follows the new
answer, and `dom_members`/`dom` stay green. Date: 2026-12-14.

## D253: One feature set for gate and headless builds

Why: `scripts/gate.sh` builds with `cargo test --workspace`, but `scripts/headless_window.sh` built with
`cargo build -p meow-shell` and the gate's conformance step ran `-p meow-conformance`. A `-p` selection
resolves features for that crate alone: `markup5ever` and `web_atoms` lose the `serde` feature a workspace
member enables, so every crate above them gets a new artifact hash. `cargo tree --format '{p} {f}'` names
`serde` on both under `--workspace` and on neither under either `-p`. A gate followed by the headless proof
therefore compiled the browser stack three times.

How: the headless build is `cargo build --workspace --bin meow-shell`, the gate's conformance run is
`cargo run --locked --bin meow-conformance`, and every failure message prints what ran. Without `-p` the
selection resolves for all members, so the headless build asks for the artifacts the gate just made:
`cargo build --workspace --bin meow-shell --message-format=json` names `libmarkup5ever-f6fc13cd77f8647d`,
`libweb_atoms-91fcdad84a34e898` and `libblitz_dom-92570e9c4a9a0c69` — the same three that
`cargo test --workspace --no-run` names — where `-p meow-shell` asks for `bd362b81`, `a65a4b75` and
`4417d122`, and `-p meow-conformance` for `5dc659de`, `532c65a2` and `6bc51d0a`.

Ceiling: the conformance run is not one too. `--bin meow-conformance` keeps the members' feature
resolution (`markup5ever` still has `serde`) but its unit graph is not `cargo test --workspace`'s: it names
`libblitz_dom-0cc757983b5aba55`, and `--workspace --bin meow-conformance` names that same file, so adding
the flag would not change it. The gate therefore builds two copies of the browser stack on a cold target,
not one — down from three across a gate plus the headless proof. The conformance counts are unchanged:
1161/1973 and 6793/6824.

Proof: with the change, `ls target/debug/deps/libblitz_dom-*.rlib | wc -l` was 9 after `scripts/gate.sh`, 9
after `cargo build --workspace --bin meow-shell` (0 `Compiling` lines; `Finished ... in 0.88s`) and 9 after
`scripts/headless_window.sh` (`PROVED rendered=2`, Intel Iris Xe): the headless proof adds no copy. Before
the change the count read 8 and also held across the same two commands, because an older run had already
left both selectors' copies on disk — on a warm tree the cost is a rebuild, which is what the three hashes
above record. Gate line: `GATE ok tests=1065/1065 perf=skipped`. Date: 2026-12-14.
## D254: `window.scrollTo`/`scrollBy` queue a viewport move for the shell's tick

Why: a page's back-to-top button or scroll-restoration script called `window.scrollTo`/`scrollBy` and
threw; a page had no way to move the viewport from script.

How: the prelude's two globals parse the numeric `(x, y)` form and the object `({top, left, behavior})`
form — `left` ignored, `behavior` accepted (it scrolls at once), a missing or non-numeric `top` read as
0 — and call one native, and `window.scroll` is the same function as `window.scrollTo`, as in a
browser. The engine holds the document while a script runs, so the native only records one pending
`ScrollRequest`: a `To` replaces it and a `By` adds to it (`To(y)`+`By(d)` = `To(y+d)`), so a loop of
scrolls in one tick coalesces into one move — the last request is never dropped, and the page pays one
move and one `scroll` event per tick, not one per call. `PageDoc::tick` takes the slot after the
timers: `To` goes through the shell's clamped `scroll_to`, `By` reads the current offset and adds the
delta, and the one `scroll` event fires only when the offset actually moved. `next_timer` gives a
pending scroll its own wake-up, so an event handler's scroll is applied on the next tick. The offset is
clamped to the document, so a huge value stops at the end and a no-op move fires nothing.

Ceiling: `left` is ignored; `scrollY`/`pageYOffset` do not read the shell's offset yet; a page that
queues a scroll and reads the offset in the same task sees the old value.

Test first: `crates/meow-shell/tests/js_events.rs::
window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move` was RED first (`scrollTo` was
undefined and the viewport stayed at 0) and GREEN after: `scrollTo(0, 500)` lands at 500 with one
event, `scrollBy(0, -100)` at 400, `scrollTo({top: 0, behavior: 'smooth'})` at 0, a huge value at the
document end, and the same huge value again moves nothing and fires nothing (events `1..4`). A later
test, `scrolls_in_one_tick_coalesce_to_the_last_request`, was RED first (the final `scrollTo(0, 0)`
past the old 64-request cap left the viewport at 64) and GREEN after; `a_scrolling_loop_costs_one_move_and_one_event`
pins the 500-call loop as one 500px move with one event, and `window_scroll_aliases_scroll_to` the
alias. `scrollIntoView`, the key scrolls and the hash-scroll test stay green. Date: 2026-12-14.

## D255: an event a script builds cannot claim to be trusted

Why: `Event`'s constructor copied every member of the init dictionary onto the object, `isTrusted`
included, and the field stayed writable afterwards. `isTrusted` is the flag in-page security code uses
to tell the user's own event from a script's, so a page could hand a dispatched event a trusted-looking
click — the one check an ad or payment library has against scripted engagement.

How: after the init copy, `Ev` defines `isTrusted` as an own, enumerable `false` that is neither
writable nor configurable. A property the init copy already made writable and configurable keeps those
attributes when it is only redefined (ValidateAndApplyPropertyDescriptor), so all four attributes are
named: an init member is overwritten in place, and a later assignment or `delete` changes nothing. A
native event still reads false, as it did before (nothing sets it true), so no page that branched on it
changes answer.

Verify: `crates/meow-js/tests/event_constructors.rs::an_event_cannot_claim_to_be_trusted` was RED
first (`true,true,true`: the field written directly and through `MouseEvent`/`FocusEvent` init) and
GREEN after (`false,false,false`). A later test, `an_is_trusted_init_member_cannot_be_reclaimed`, was
RED first (`",true"`: an init member named `isTrusted` left the flag writable, so a later write took and
`delete` removed it) and GREEN after (`false,false`);
`mouse_keyboard_and_focus_events_carry_their_init_fields` stays green. Date: 2026-12-14.

## D256: `window.Image` and an img's `width`/`height` for preloaders

Why: the preloader older pages open with (`var i = new Image(); i.src = "/next.png"`) threw, taking
the rest of that script with it. `document.images` already existed from the document-collections
task, but an `img` had no `width`/`height` IDL members, so a sized preloader could not be made.

How: `Image` is a constructor over the document's own `createElement("img")`, so the element is a
real detached `img` (`parentNode` null, `src` resolved by the same `urlAttr` rule as any created
image) and is in `document.images` only once the page appends it. The optional `(w, h)` arguments go
through new img-gated `width`/`height` reflectors: the content attribute as a non-negative integer,
0 when absent, with an own property on any other tag as the other reflectors do. `document.images`
stays the array-backed snapshot `querySelectorAll("img")` builds on each read; its comment now says
so, and that `naturalWidth`, `complete`, `decode()` and loading are out of scope (this build loads
no page images). The constructor adds no capability `createElement` did not have, so the DOM-node
and script budgets still bound a page that makes them in a loop.

Test first: `crates/meow-js/tests/images.rs::
image_constructor_and_the_images_collection_behave_like_a_browser` was RED first (`Image is not
defined`) and GREEN after: `IMG`, detached, its resolved `src` equal to a created element's,
width/height 10/20, two parsed images then one appended (the earlier read stays 2, the next is 3),
and the preload absent from the collection. Date: 2026-12-14.

## D257: `document.characterSet` and `document.contentType` come from the response

Why: a page that picks a parser or a charset branch read `undefined` from both, so every such branch
took the wrong path — the engine knew the encoding it had decoded with and the MIME type it had
chosen, but neither reached the document.

How: the response's facts travel with the page. `meow-net`'s `Loaded` already carried `charset` and
`content_type`; the shell keeps them on `Page`, `Fetched` and its http load result, decides the type
once (`document_type`: the `Content-Type` essence, lowercased, or — for a file, which has no header —
the extension the view already decides by), and hands both to `build_page_with_referrer`/
`build_page_named`, which pass them to `meow_js::start_with_policy_and_name`. Two natives beside
`getHref` answer them and the prelude exposes getters only: `characterSet` is the label uppercased
(`UTF-8` when the response named none), `contentType` the decided type (`text/html` for a generated
page). A script cannot write either — the getter has no setter and the write is ignored; the test
proves it.

Verify: `crates/meow-shell/tests/document_meta.rs` was RED first (`undefined|undefined`) and GREEN
after: a loopback page served `text/html; charset=iso-8859-2` reads `ISO-8859-2|text/html` from its
own script, a page with no charset reads `UTF-8|text/html`, a `.txt` file's page reports `text/plain`,
an `.html` file's page reads `UTF-8|text/html`, and a page assigning both values changes nothing. The
`document_metadata`, `js_events` and `tabs_forms` suites stay green. Date: 2026-12-15.
## D258: `DOMParser().parseFromString(…, 'text/html')` for fragments

Why: template libraries and sanitizers parse markup with `new DOMParser().parseFromString(…, 'text/html')`
before inserting it; the constructor did not exist, so their code threw.

How: a prelude-only class — no native. `parseFromString` builds one detached element with the
document's `createElement` and puts the markup through its `innerHTML` setter, so the same depth and
node budgets as every `innerHTML` apply, the markup takes the detached path (its `<script>` elements
never run), and lookup is delegated to that element. The result is a document-like object: `body` and
`documentElement` are the detached element, `querySelector`/`querySelectorAll` delegate to it,
`getElementById` filters its `[id]` elements by the exact attribute (no selector escaping), and
`title` reads the first parsed `<title>`. Any other type string throws a `TypeError`. shortcut: this
is not a full Document — no head/body split, no live document and only `text/html`; the shortcut
comment sits on the class.

Ceiling: the parsed nodes are charged to the same per-document node budget as `innerHTML`, so a page
that parses in a loop is bounded like one that assigns `innerHTML` in a loop; the depth precheck
refuses deep markup before Blitz parses it, but markup deep enough to reach it is over the 16 KiB
`setHtml` cap first (one 3-byte tag per level, so 8195 levels take 24 KiB), which makes the size cap
the refusal a `parseFromString` caller actually sees.

Test first: `crates/meow-js/tests/domparser.rs::
a_parsed_fragment_answers_lookups_and_runs_no_scripts` was RED first (`DOMParser is not defined`) and
GREEN after: `#b` reads `hi`, `getElementById('a')` is a `DIV`, one `p` is found, the parsed script
left `window.ran` undefined, `text/xml` answered `TypeError`, and `<div>` repeated 5000 times was
refused with `RangeError` instead of crashing. Date: 2026-12-14.

## D259: `MessageChannel` delivers port messages on the timer list

Why: YouTube stopped at `MessageChannel is not defined` (GitHub issue 8) — the globals did not exist,
so the script threw before the player could start.

How: the prelude defines `MessagePort` and `MessageChannel` beside `MessageEvent` and
`window.postMessage`. `new MessageChannel()` builds two ports and points each at the other; a
`postMessage(data)` on one appends a `message` `MessageEvent` to the other's queue, and if that port is
started, schedules its delivery with `addTimer(…, 0, …)` — the path `window.postMessage` uses — so it
never runs inside the script that posted and the post order is the timer order. A port starts by
`start()` or by setting `onmessage`; an `addEventListener("message", …)` alone is a listener, not a
start, so a message posted before either waits. The event carries the spec's empty `ports` sequence,
so a page that reads `e.ports.length` gets 0 rather than a throw. `close()` drops the queue and refuses
delivery, including a message already scheduled. shortcut: the data is passed unserialised, like
`window.postMessage` today, and the optional transfer list is not implemented.

Verify: `crates/meow-js/tests/messaging.rs` was RED first (all four cases: `MessageChannel is not
defined`) and GREEN after: nothing arrives before the tick, three posts arrive in order as
`MessageEvent`s, a message queued before `start()` arrives only on the tick after it, a listener alone
delivers nothing, `onmessage` starts the port, and a closed port delivers nothing. `scripts/gate.sh`
prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-14.

## D260: `document.createDocumentFragment` moves its children, never itself

Why: list-building scripts (`var f = document.createDocumentFragment(); …; host.appendChild(f)`)
threw, because the factory did not exist.

How: a prelude class, no native. blitz keeps no fragment node, so the fragment is a detached element
behind the scenes: the wrapper reports `nodeType` 11 and `nodeName` "#document-fragment", holds its
children in that element, and delegates `appendChild`, `insertBefore`, `append`, `prepend`,
`querySelector` and `querySelectorAll` to it. On the receiving element, `appendChild`,
`insertBefore`, `append`, `prepend`, `replaceChildren` and the new `replaceChild` detect the wrapper
and move its children in order, before the reference where one was named. Each move is the same
`append`/`insertBefore` native a normal insert takes, so the self/descendant check, the depth ceiling
and the inserted-script accounting all still apply. The container is never inserted, and the fragment
is empty afterwards. shortcut: only the list-builder surface is present — no `Range` and no
clone/replace on the fragment itself — and the backing element is an implementation detail.

Verify: `crates/meow-js/tests/document_fragment.rs` was RED first (`not a function`) and GREEN after:
`nodeType` 11 and `#document-fragment`, three appended children arriving in order with the fragment
empty afterwards, each child's `parentNode` the target, a second append moving nothing, the fragment
never in the tree, and the same move through `insertBefore`, `replaceChild`, `append` and `prepend`.
Date: 2026-12-14.
## D261: `window.performance` names a time origin and a navigation timing

Why: youtube.com's load beacon threw on `performance.timing.responseStart` — `window.performance`
was only `{ now }` — so a page reading the standard navigation timing to send a beacon threw exactly
when it ran.

How: the prelude defines `performance.timeOrigin` as `Date.now()` when the prelude is evaluated (the
engine is created then, once per document) and `performance.timing` with the seven marks a beacon
reads — navigationStart, fetchStart, requestStart, responseStart, responseEnd,
domContentLoadedEventEnd, loadEventEnd — all equal to that origin: this build does not time the
network, and a shortcut that says so is what keeps the member present instead of throwing.
`getEntriesByType` and `getEntriesByName` answer empty arrays and `mark`, `measure`, `clearMarks` and
`clearMeasures` are no-ops that store nothing, so a page marking in a loop adds no memory. `now()` is
unchanged — monotonic milliseconds since the engine started.

Verify: `crates/meow-js/tests/performance_timing.rs::performance_names_a_time_origin_and_a_navigation_timing`
was RED first (`cannot read property 'responseStart' of undefined`) and GREEN after: `responseStart`
is a finite number above zero, every mark equals `timeOrigin`, `now()` rises across a busy loop, both
entry lookups answer 0, and 1000 `mark` calls followed by a lookup still answer 0 — nothing is
stored. Date: 2026-12-15.
## D262: `el.attributes` is a snapshot named-node map

Why: framework code iterating `el.attributes` or calling `el.attributes.getNamedItem` threw — the
element had `getAttributeNames` and `getAttribute` but no `attributes`, so a script that walks a
control's attributes (a form library copying them onto a clone) broke on `undefined.length`.

How: the element's `attributes` is a getter that builds the map on each read from `n.attrPairs`, one
native walk that returns `[name, value, …]` with each name's stored case (so an SVG `viewBox` keeps its
name and value): `length`, `item(i)` (`null` for a non-index or out-of-range argument), the entries as
own indexed properties for the common `attributes[i]` loop, `getNamedItem(name)` (`null` when absent)
and an iterator over `{name, value, nodeName, nodeValue}`. It is a snapshot, not a live map — a
`setAttribute` after the read is not in a map the page already holds, so a loop that adds attributes
cannot grow the list it iterates. A read is linear in the element's attributes; the setters cap the
names and values a script sets, but the parser's attributes are not bounded by those setters, so the
walk costs the document's own attribute count rather than a fixed ceiling.

Verify: `crates/meow-js/tests/element_attributes.rs::an_elements_attributes_are_a_snapshot_named_node_map`
was RED first (`cannot read property 'length' of undefined`) and GREEN after: `id`, `class` and
`data-x` give length 3, `item(0)`'s name and value agree with `getAttribute`, `getNamedItem('class').value`
is `c`, a missing name and item 9 are `null`, `for…of` visits all three with `nodeName`/`nodeValue`
equal to name/value, and after `setAttribute('title')` the held map still has 3 while a fresh read has
4. The `dom_members` classList/getAttribute cases stay green. Date: 2026-12-15.
## D263: `TextEncoder`, `TextDecoder`, `structuredClone` and `FormData` in the prelude

Why: sites assume these four globals; a bundle that touches one threw and the rest of its script never
ran. They were written once on `lith/js-encoding` (its decision number there was D129) and never
merged: its gate was red on `form_data_appends_sets_and_reads_back`, and the prelude has moved far
since.

How: one block at the end of `prelude.js`, no native. `TextEncoder`/`TextDecoder` are utf-8 only
(labels `utf-8`, `utf8`, `unicode-1-1-utf-8`, any other a `RangeError`), with `fatal`, `ignoreBOM`, and
`ArrayBuffer`/view input; a bad sequence is one U+FFFD. `structuredClone` handles primitives, plain
objects and arrays, `Date`, `RegExp`, `Map`, `Set`, `ArrayBuffer`, typed arrays and `Error`, keeps cycles
and shared references, and throws `DataCloneError` for functions, symbols and DOM nodes. `FormData` has
the usual string methods and iteration; built from a form it reads named, enabled controls by their
attributes (the `shortcut:` comment says the shell's own data set is not reachable).

Ceiling: the old change also carried `requestIdleCallback` and a `fetch` body of `multipart/form-data`;
neither is here — this tree's `requestIdleCallback` is its own (a deadline measured against the tick's
share of a frame) and the fetch body path is untouched, so `FormData` holds strings only and nothing
serialises it yet. `TextDecoder` is utf-8 only and `structuredClone` copies plain data (no `Blob`/`File`/
`ImageData`/transfer).

Root cause of the old red test: `f.get("zz")` inside `[…].join("|")`. `Array.prototype.join` renders a
`null` as the empty string, so the assertion's `null` field required `get()` to return the string
`"null"`; a spec-correct `get()` returns `null` and joins as `""`. The ported code keeps the spec's
return value, and the assertion reads the key through `String(...)`, which still pins `null` (a wrong
`undefined` would print `undefined`).

Verify: `crates/meow-js/tests/encoding.rs` was RED first (`TextEncoder`/`FormData`/`structuredClone`
not defined) and GREEN after, six cases: the utf-8 round trip, the clone's cycle and shared-reference
identity, the three `DataCloneError` refusals, the FormData method set, a form's named controls, and a
hostile 5 000-deep object refused with a catchable `RangeError` while the page keeps running.
delivers nothing, `onmessage` starts the port, and a closed port delivers nothing. Two later tests:
`a_message_event_carries_an_empty_ports_sequence` was RED first (`""`: the listener threw on
`e.ports.length`) and GREEN after (`0,true`), and `a_closed_port_delivers_nothing_to_a_listener` pins
the close check on the `addEventListener` path, where dropping the handler alone would not stop it.
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-14.

## D264: `console.time`/`timeEnd`/`timeLog`, `count`/`countReset` and `assert`

Why: pages measure themselves with `console.time`/`timeEnd` and count with `console.count`; only
`log`/`info`/`warn`/`error` existed, so the call threw and the rest of that script was lost.

How: prelude members only, no native. Every line goes through the same console object and so the same
`meow-js console:` stderr line (`log`, `warn`, `error`); `time` records `performance.now()` under the
label (a missing label is "default"), `timeEnd` prints `label: <ms> ms` and forgets it, `timeLog`
prints without forgetting, `count` prints `label: <n>`, `countReset` forgets the count, and `assert`
prints `Assertion failed: <arguments>` at error level when the condition is falsy. A `timeEnd` or
`timeLog` for an untimed label prints one warning line and nothing else; nothing throws. The members
are defined with `Object.defineProperties`, so they stay non-enumerable as a platform console's are.

Ceiling: a page can name labels without end, so both tables keep the newest thousand and drop the
oldest; a dropped label behaves like one that was never timed.

Verify: `crates/meow-js/tests/console.rs` was RED first (`not a function`) and GREEN after:
`default: 1`, `default: 2`, `t: <number> ms`, `default: 1` after `countReset`, `Assertion failed: m`
with `assert(true)` silent, the stray `timeEnd('x')` warning, the timing members absent from
`Object.keys(console)`, and a 1200-label flood dropping only the oldest. Date: 2026-12-14.

## D265: `Response.clone()` and `bodyUsed` copy the body string, not a stream

Why: a wrapper that clones a response before parsing it threw — `Response` had `text()`/`json()` but
no `clone()` and no `bodyUsed`, so a caching or retry wrapper died on `r.clone` exactly when it had a
response in hand.

How: `bodyUsed` is true once `text()` (and so `json()`) consumed `_body`, which this build holds whole.
`clone()` returns a new `Response` with the same status, its own copy of the headers, the same body
string, `url` and `redirected`; each copy consumes its own body, so the clone and the original read
independently and no second request is sent. A clone taken after the body was used throws a
`TypeError`, as a browser's does — the body is not re-fetched to satisfy it.

Verify: `crates/meow-js/tests/fetch.rs::a_response_clones_before_its_body_is_used` was RED first
(`ERR TypeError: not a function`) and GREEN after: a loopback response cloned before reading gives two
equal `text()` results and equal `url`/`redirected`/`status`/`Content-Type`, `bodyUsed` is false and
false before the read and true and true after, `clone()` on either spent body throws a `TypeError`, and
the server saw one request. The other fetch, text, JSON and header cases stay green. Date: 2026-12-15.

## D266: `view-source:` URLs and Ctrl+U

Why: a typed `view-source:http://…` was read as a search (or refused as an unknown scheme), so there
was no way to see a page's markup — the standard step before deciding whether a page is safe to show.

How: `parse_entry` (meow-nav) recognizes the `view-source:` prefix and accepts only an absolute
http(s) inner URL; a nested `view-source:`, a `file:` URL or any other scheme is a bad entry and gets
the error page before any request. `nav::load` branches on the scheme: the inner URL is fetched with
the same navigation request (`document_download_from_with_referrer` — the cookie jar, redirects,
certificate trust and the navigator's body cap; never a download), decoded with the response's
charset, and rendered by `source.rs` with `BUILT_IN_STYLE` and `meow_nav::view::escape` over every
line, each prefixed with a line number. The generated page carries no script, no sub-resource and no
script policy; nothing from the response is parsed. Its URL and title are `view-source:<final URL>`, so
Back and Reload go through the same branch. Ctrl+U is a binding (`KeyCode::KeyU` plus Ctrl, listed in
the help table) that opens `view-source:<current URL>` in a new tab through the typed-entry path; it
does nothing on a generated `meow://` page and respects the tab cap.

Ceiling: the shown text is capped at `source::SOURCE_BYTES` (1 MiB) under the navigation's own body
cap; past it the page prints how many bytes were cut. The escaping is linear in the shown bytes, and
the page's lines are the only loop.

Verify: `crates/meow-shell/tests/view_source.rs` was RED first (the action was missing, so the test
did not compile) and GREEN after: the two markup lines come back escaped with `1`/`2` line numbers and
the script tag is inert text, a 2 MiB body is cut with `source cut at … of 2097152 bytes`, nested
`view-source:`, `file:` and `ftp:` entries are refused with the usual error page and no history entry,
and Ctrl+U is the bound action in the help table. Date: 2026-12-15.

## D267: a stylesheet's root-path absolute URL is repaired at the request boundary

Why: the BBC survey logged `meow-net: dropped https://www.bbc.com/https://static.files.bbci.co.uk/…/Freight_Disp_Light.woff2: HTTP status 404` — the font fetched from the page's host. The stylesheet does not name an absolute URL: it names `url(/https://static.files.bbci.co.uk/…/Freight_Disp_Light.woff2)`, an absolute URL behind a root path, which `Url::join` — and every browser — resolves onto the page's host. The request is spec-correct; the font still 404s, and every such URL in such a stylesheet with it.

How: the URL the page named is always fetched first, so a path proxy keeps its request — `https://proxy/https://target/…` is how a site routes a resource on purpose, and every browser asks the proxy. A request whose path's first segment is itself an absolute `http(s)` URL is repaired (`/https://host/x` → `https://host/x`, with the outer query moved over when the inner URL has none) and tried only when the named URL answers **404**, which is where BBC's server lands for the doubled form. Every other answer, error included, is the named URL's: only that one status can mean "this path is not a proxy, it is the doubled URL". It is a compatibility fallback, not a policy: it grants nothing a page could not ask for by naming that URL outright, it never leaves `http(s)`, and every later step (same-site cookies, mixed content, HSTS, redirects) runs on whichever URL the request that answered went to. Navigation URLs do not pass through it, so a typed address keeps its meaning.

Verify: `crates/meow-shell/tests/subresource_urls.rs::a_root_path_absolute_resource_url_falls_back_from_its_404` was RED first (the page's host saw no probe of the nested path: the font went straight to the host inside it) and GREEN after: the page host logs exactly one `GET /http://…/f.woff2`, answers 404, and the font's own host then serves `GET /f.woff2`. `a_path_proxy_that_answers_is_not_bypassed` was RED first (the proxy was never asked; the target got `GET /f.woff2`) and GREEN after: the page host that answers the nested path keeps the request and the target host sees nothing. `crates/meow-net/src/provider.rs::tests::a_root_path_naming_an_absolute_url_is_repaired` pins the repair and its refusals (a plain path, `xx:https://…`, a non-http(s) scheme, an inner URL that does not parse). The BBC shape is what the 404 fallback models; the earlier claim that the page's absolute `<link rel=preload>` is repaired too is dropped — the test could not prove it and Blitz may not fetch preloads at all. Known limit: when the nested URL answers 404 and the repaired direct URL is fetched, the target sees the browser's own address for that one request — the fallback trades the proxy's hiding for the resource, and only when the resource is missing anyway. Date: 2026-12-15.

## D268: `Node`, `Element` and `Text` are exported as globals

Why: mozilla.org's bundle died on its first line with `Element is not defined` — the compat survey
recorded that on both mozilla.org and w3.org — although the wrappers were already built on `class Node`,
`class Element extends Node` and `class HTMLElement extends Element`. Only `g.HTMLElement` and the two
HTML subclasses had been exported, so a site's feature detection found nothing.

How: `g.Node`, `g.Element` and `g.Text` are the chain's own classes, exported beside `g.HTMLElement`;
no class is added and no wrapper changes, so every `instanceof` answer matches the prototype chain a
page can already reach through `document.body`. `Document` and `CharacterData` have no class in this
prelude (the document is a plain object and `Text` extends `Node` directly), so there is nothing to
export for them. A page-made wrapper (`new Element()`) carries an internal handle it cannot forge;
every native refuses a stale one with a catchable error, which the test pins.

Verify: `crates/meow-js/tests/interfaces.rs` was RED first (`Element is not defined`) and GREEN after:
a created div is `instanceof` `Element`, `Node` and `HTMLElement`, a text node is `Node` and `Text` but
not `Element`, `document.body` is an `Element`, `Object.getPrototypeOf(document.body) ===
HTMLElement.prototype` with `Element.prototype` and `Node.prototype` above it, `Element.prototype.marker =
7` is visible on an existing and a created element, `new Event('x')` is an `Event`, and three
page-made wrappers throw catchable errors while the page finishes its script. `compat_interfaces` and
`dom_members` stay green; one `scripts/compat_survey.sh --no-build` run (the debug binary, the release
one absent) reads mozilla.org and w3.org `ok 2/2`, `mozilla.err` empty and no `Element is not defined`
in either `.err`. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-15.
## D269: a default-mode input's `defaultValue` is its `value` attribute, not a stash

Why: `defaultValue`'s setter stashed `_defaultValue` for every input, including the value-mode-
"default" types (hidden, submit, image, reset, button, checkbox, radio, file) where the `value`
attribute is the only state. `h.defaultValue = 'x'; h.value = 'y'` then left the stash at `x`, so
`defaultValue` read `x` and `form.reset()` wrote `x` back — the token the page had just written was
lost. A stash saved while an input was `type=text` also survived a switch to `type=hidden`, and the
next reset restored the old text default into the hidden field.

How: one prelude helper names the default-mode input types. In default mode `set defaultValue` writes
only the attribute and clears any saved stash (a later `type=text` switch then reads the attribute, not
the old default); `set value` clears any stash, while the non-default path keeps today's save; and
`defaultValue`'s getter reads the attribute directly in default mode, so a stash saved before the
switch to `type=hidden` is unreachable. A text field's behavior is unchanged: the first `value` write
saves the authored attribute and `reset()` restores it.

Verify: `crates/meow-shell/tests/form_controls.rs::default_mode_inputs_reset_to_the_last_written_value`
was RED first (`x,x|alice,alice|zed,zed`) and GREEN after (`y,y|alice,alice|written,written`), with
`a_form_reset_restores_every_control_from_its_markup_default`, the prevented reset and the other reset
cases (26 tests in the file) staying green;
`a_default_value_write_in_hidden_mode_clears_the_stale_stash` later pinned the hidden→text switch.
Date: 2026-12-15.
## D270: `window.focus`/`blur` are no-ops and `attachShadow` gives a component a root to fill

Why: two real-site handlers died on a missing member and took the rest of their scripts with them. On
man7.org and w3.org, statcounter's `load` handler calls `window.focus()` before it registers its
`blur` listener, so the whole handler threw `not a function`; on docs.rs, `RustdocTopBarElement`'s
`connectedCallback` calls `this.attachShadow({mode: 'open'})` and fills the root, so the top bar's
component threw at the same point (`MEOW_JS_TRACE_MISSING=1` on the theme: `missing
Document.webkitVisibilityState` then the throw, and `missing RustdocTopBarElement.attachShadow`).

How: `window.focus` and `window.blur` are functions that do nothing — this shell has one window, and
the call is the only thing a handler needs from them. `Element.attachShadow(init)` refuses a missing
init, a mode other than `open`/`closed` (TypeError) and a second root on one element
(DOMException `NotSupportedError`), then makes a `DocumentFragment` over a detached div (the same
container `createDocumentFragment` uses, so the node budget counts it), records `mode`/`host` and
returns it; `element.shadowRoot` answers it in `open` mode and null in `closed`, as a browser does.
`DocumentFragment` also gained an `innerHTML` accessor through the element's detached setter, so the
root can be filled; the parser keeps a `<script>` in it inert and the 16 KiB/depth caps apply.
Ceiling: nothing in a shadow root is styled or laid out — the DOM is real and script-readable, the
render is not — and the element kinds a browser refuses as hosts (`<a>`, `<img>`, …) are accepted
here; `attachShadow` on one element in a loop throws after the first, so it cannot grow the tree.

Test first: `crates/meow-js/tests/custom_elements.rs::a_component_that_attaches_a_shadow_root_can_fill_it`
was RED first (`connectedCallback: TypeError: not a function`) and GREEN after (`shadow text,true`),
`attach_shadow_refuses_a_bad_init_and_a_second_root` pins `TypeError,TypeError,null:closed,NotSupportedError`,
and `crates/meow-js/tests/compat_globals.rs::window_focus_and_blur_exist_and_do_nothing` was RED first
(`load handler: TypeError: not a function`) and GREEN after (`focused,function,undefined`). The
`document_fragment`, `dom` and `custom_elements` suites stay green. Date: 2026-12-15.
## D271: a non-finite scroll request cannot poison the viewport

Why: `scrollBy(0, Infinity); scrollBy(0, -Infinity)` in one tick summed to `By(NaN)` in the single
coalescing slot, and `NaN.clamp(0, 1e9)` is NaN, which blitz kept: every later key, Home and
`scrollTo` then computed from NaN, and the shell's "the offset moved" compare read a change on every
tick, so the page's own `scroll` listener ran forever — a page could keep its tab busy for good.

How: `window.scrollTo`/`scrollBy` pass a number through as it is (a missing or unparsable coordinate
is still 0), so `scrollTo(0, NaN)` reaches the native instead of a `|| 0` quietly making it a scroll
to the top; the native drops a non-finite request before it can touch the slot. Every coalesced sum is
held to `MAX_SCROLL_OFFSET` (±1e9, the range the shell clamps to), so two finite requests cannot reach
an infinity either. The single slot and the one-move-per-tick behaviour are unchanged, and
`interact::scroll_to` clamps to the same constant rather than its own literal.

Verify: `crates/meow-shell/tests/js_events.rs::a_non_finite_scroll_request_cannot_poison_the_viewport`
was RED first (the viewport read NaN) and GREEN after: the Infinity pair leaves `y` at 0.0 and fires
no event, a later `scrollTo(0, 200)` lands exactly on 200, ten further ticks fire none,
`scrollTo({top: Infinity})` and `scrollTo(0, NaN)` move nothing, two `scrollBy(0, 1e308)` leave a
finite offset, and `scrollTo(0, 400)` still gives 400. The other scroll tests stay green.
Browser note: CSSOM View normalizes a non-finite value to 0 (a scroll to the top); this build drops it
instead, so `scrollTo(0, NaN)` moves nothing. The difference is a compat edge for a page passing
NaN/Infinity, and dropping is what makes the NaN poisoning impossible. Date: 2026-12-15.
## D272: a `view-source:` failure names the cleaned inner URL

Why: `view_source_page` passed the requested `view-source:` URL to `error_page`. `without_userinfo`
only strips the authority userinfo of a URL with a host, and a `view-source:` URL keeps its inner
address in an opaque path, so a typed `view-source:http://user:secret@host/` that failed reached the
page's URL, its base and the shell's tab state with the password in it.

How: the failure name is built once as `view-source:` plus `without_userinfo(inner)`, and both the
request failure and the read failure use it, so the error page, its retry link, the page URL and its
base name no credentials — the request itself still carries them, as a normal navigation's does. A
refused `view-source:` entry is named the same way: `parse_entry` strips the userinfo of a parseable
inner URL before it builds the `BadUrl` name (text that does not parse is not echoed), and the shell
names the error page from that string instead of the raw typed input, so `view-source:ftp://u:pw@h/`
does not show the password on the entry error page either.

Verify: `crates/meow-shell/tests/view_source.rs::
credentials_in_a_view_source_address_stay_off_the_error_page` was RED first (the page URL held
`secret`) and GREEN after (a closed-port address fails with neither the body nor the URL containing
it); `credentials_in_a_refused_view_source_entry_stay_off_the_error_page` was RED first (the `ftp:`
entry's error page showed `secret`) and GREEN after, for both a refused scheme and an unparsable port.
The refusal test now also binds a non-blocking listener and asserts the refused `view-source:`,
`file:` and `ftp:` entries made no connection at all. Date: 2026-12-15.

## D273: `new Response(body, init)` takes the spec shape

Why: the global exposed the internal five-argument constructor `(status, headers, body, url,
redirected)`, so a page's spec call `new Response("x", {status: 201})` built a Response whose status
was `"x"`, whose headers were a plain object and whose body was dropped (`text()` resolved
`undefined`) — page data lost, and page code touching `headers.get` threw.

How: the class takes `(body, init)` and fills status 200, an empty `Headers`, `body` as a string
(`""` when null) and empty `url`/`redirected` by default; `clone()` goes through the same shape, so
each copy gets its own `Headers`. The fetch thread builds its answer with a private
`responseFromNetwork` factory, which fills the network fields after a normal construction.

Verify: `crates/meow-js/tests/fetch.rs::
a_response_built_by_script_has_the_spec_shape_and_keeps_its_body` was RED first (the title stayed
`waiting`: the plain headers object had no `get`) and GREEN after: `201|true|true|1|201|2|x|200|true|
true`, i.e. status/ok, real `Headers`, the body read, the clone's headers independent, and
`new Response()` at 200 with an empty body; the existing fetch/clone tests stay green. Date:
2026-12-15.

## D274: a later review pass: attribute indexing, FormData bodies, streamed UTF-8, window message ports

Why: four review items were crash, data-loss or security in practice. The attributes map had no
indexed access (the common `attributes[i]` loop threw), answered `item('length')` with the array's
`length` and `item('__proto__')` with `Array.prototype`, and read an SVG `viewBox` as `""`;
`fetch`/`sendBeacon`/XHR turned a `FormData` body into its string form, so a script-posted form reached
the server as junk; `TextDecoder.decode(…, {stream: true})` ignored the stream flag and replaced a
multi-byte character split at the chunk boundary, and reported one U+FFFD for an overlong or surrogate
form where the spec gives three; and `window.postMessage`'s event had no `ports`, so `e.ports.length`
threw there.

How: `el.attributes` is built from one `n.attrPairs` walk (stored case, one call), exposes the entries
as own indexed properties, and `item` answers only a finite non-negative integer index. `fetch` encodes
a `FormData` body with `formEnc` into `application/x-www-form-urlencoded` pairs unless the page set its
own content type; XHR passes the `FormData` through (it used to stringify it first) and `sendBeacon`
encodes it the same way. `TextDecoder` holds an unfinished sequence on itself between `stream` calls
and checks the second byte's range (E0 A0–BF, ED 80–9F, F0 90–BF, F4 80–8F) so each malformed lead is
one replacement. `window.postMessage`'s init carries `ports: []`, like the port dispatch.

Ceiling: the decoder holds at most one incomplete UTF-8 sequence (≤ 3 bytes) on the instance; the
attribute walk and the FormData pair list are linear in what the page or the parser already bounds
(DOM attributes; script budget), and the encoded body goes through the same `fetchStart` size checks a
string body does.

Verify: new tests, each RED first and GREEN after:
`element_attributes.rs::attributes_index_like_a_browser_and_keep_attribute_case` (indexed loop,
`item('length')`/`item('__proto__')` null, `getNamedItem('viewBox').value` is `0 0 1 1`);
`fetch.rs` `a_form_data_body_is_sent_urlencoded_not_stringified` and
`a_beacon_form_data_body_is_sent_urlencoded`; `xhr.rs::a_post_sends_a_form_data_body_urlencoded`;
`encoding.rs::a_streamed_character_survives_the_chunk_boundary` (`é😀x|3,3`); and
`messaging.rs::a_window_message_event_carries_an_empty_ports_sequence`. Date: 2026-12-15.

## D275: a later review pass: CSSOM under a style policy, un-forgeable node handles

Why: `el.style.cssText = …` wrote the `style` attribute, so the post-script CSP re-scrub deleted the
declarations under a `style-src` without `'unsafe-inline'` — CSSOM is not inline style, a browser does
not block it, and a page hiding an overlay that way stopped working (data loss under a strict policy).
The node constructors took a bare internal id: `new Element(document.body._id)` built a second wrapper
for a real node, bypassing the cache (forked identity and listener maps) and reaching nodes the page
had no other route to — the interfaces test's "cannot forge" claim was false.

How: `cssText` clears the declarations through `n.setStyle` and writes each `prop: value` pair through
`stylePut`, the same natives `el.style.x` uses, so the scrub (which removes the attribute, not the
parsed block) does not see it. `Node` takes a module-private token as its second constructor argument;
`wrap`, `createDocumentFragment` and `attachShadow` pass it, and a page call without it throws
`TypeError` (the spec's illegal-constructor answer).

Ceiling: `styleDecls` still reads the attribute, so a cached style proxy after a scrub can report
declarations the engine dropped (a reading mismatch, not safety); `Node.ELEMENT_NODE` constants remain
missing.

Verify: `crates/meow-shell/tests/csp.rs::a_css_text_write_survives_a_style_none_policy` was RED first
(`style-src 'none'` left #box at its default width) and GREEN after in both policies;
`interfaces.rs::a_page_cannot_forge_a_valid_node_handle` was RED first (the forged ids wrapped without
a throw) and GREEN after (all four constructor calls throw `TypeError`); and
`form_controls.rs::a_default_value_write_in_hidden_mode_clears_the_stale_stash` was RED first
(`zed,zed`) and GREEN after (`d,d`). Date: 2026-12-15.
## D276: a later review pass: attribute default writes, the fragment's parent, observer records and performance entries

Why: four review items were crash or data-loss in practice. After a script's first `value` write saved
the markup default, `setAttribute('value', …)`/`removeAttribute('value')` left it stale, so
`defaultValue` and a reset restored the old attribute value. A fragment's children read `parentNode`
as the ordinary `<div>` wrapper that backs the fragment, so appending that "parent" put the container
itself into the page, and `DocumentFragment` was not a global, so `x instanceof DocumentFragment`
threw. Moving a fragment into the page reported `addedNodes: [frag]` (empty) to a MutationObserver,
`replaceChild` reported nothing, and `performance.mark('x').startTime` threw because `mark`/`measure`
returned `undefined`; `getEntries`, `navigation` and `toJSON` were absent.

How: the `value` attribute writes update a saved `_defaultValue` (to the new text, or `""` on removal),
when one is saved. `createDocumentFragment` creates the backing element without a wrapper and puts the
fragment itself in the wrapper cache, so children name it as their parent and the container cannot be
reached; `DocumentFragment` is on the global object. `adoptFragment` records one childList entry per
moved child, the patched `appendChild`/`insertBefore` skip fragments, and the newly patched
`replaceChild` records the old child (and a plain new child) once. `performance.mark`/`measure` return
the spec's entry objects with the same no-storage rule; `getEntries()` is `[]`, `navigation` is
`{type: 0, redirectCount: 0}` and `toJSON()` names the time origin.

Ceiling: `mark`/`measure` still store nothing; the entries are fresh objects each call. Coalesced
`To`+`By` requests still sum before the shell clamps, so `scrollTo(0,-500); scrollBy(0,100)` is not a
browser's per-call clamp — the minor item was left as a documented limitation, not a crash.

Verify: each test was RED first and GREEN after —
`form_controls.rs::writing_the_value_attribute_updates_the_saved_default` (`a,a` before),
`document_fragment.rs::a_fragments_children_name_it_as_parent_and_it_is_a_global` (`DocumentFragment
is not defined`), `observers.rs::a_fragments_move_reports_its_children_not_the_fragment`, and
`performance_timing.rs::performance_names_a_time_origin_and_a_navigation_timing` (`undefined` before).
Date: 2026-12-15.

## D278: a stream strips a UTF-8 BOM only at its start

Why: `TextDecoder.decode` stripped `EF BB BF` at the start of every `stream: true` chunk, so a later
chunk that legitimately began with those three bytes lost a real U+FEFF — page data, not a marker.

How: the decoder keeps `_bomDone`: the BOM is stripped only while it is false, it becomes true once a
chunk with bytes left no held tail behind, and a non-stream decode ends the stream and resets it. A
BOM split across chunks is still stripped because the held tail keeps `_bomDone` false until the
sequence completes.

Verify: `crates/meow-js/tests/encoding.rs::a_stream_reports_a_bom_only_at_the_start` was RED first
(`ab|a`) and GREEN after (`a\u{FEFF}b|a`): a streamed `a` then `EF BB BF b` keeps the U+FEFF, while a
fresh decoder still strips a leading BOM. Date: 2026-12-15.

## D277: `CSS.escape` serializes an identifier for selector builders

Why: selector-building libraries call `CSS.escape(id)` before `querySelector('#' + …)`; the global did
not exist, so the page threw a ReferenceError at load and lost the rest of its script.

How: one prelude global with `escape(value)`, implementing CSSOM's serialize-an-identifier: `String`
comes first (a conversion that throws answers `""`), a lone `-` is `\-`, NUL becomes U+FFFD, a control
or a digit that would start (or follow a `-` at the start of) an identifier becomes a lowercase hex
escape with a trailing space, code points at or above 0x80, `-`, `_`, digits and ASCII letters are
kept, and anything else is backslash-escaped. The loop is linear in the string and allocates one
output; it neither recurses nor retries, and nothing about it is capped by a page.

Verify: `crates/meow-js/tests/css_escape.rs::css_escape_serializes_an_identifier_like_the_spec` was RED
first (`CSS is not defined`) and GREEN after: `a\ b`, `\30 x`, `\-`, `-\31 a`, `--foo`, `\1 `, `\7f `,
`é`, the empty string, `\31 23` for the number 123, a throwing `toString` answers without throwing, and
`querySelector('#' + CSS.escape(id))` matches the element whose id holds a space. Date: 2026-12-15.
## D279: `element.focus()`, `blur()` and `document.activeElement` are blitz's focus state

Why: a page that autofocuses a field on load (`input.focus()`), or a focus manager that reads
`document.activeElement`, threw or read `undefined`: the element prototype had no `focus`/`blur` and the
document no `activeElement`, although blitz already keeps the focus state that Tab moves.

How: two natives beside the DOM natives answer blitz's own state — `set_focus_to`, which queues the
`focus`/`blur`/`focusin`/`focusout` events the Tab path fires, refuses a node that is not in the
document, and only marks the two elements' state plus requests the redraw the `:focus` rule needs (no
style or layout pass, no tree change); and `get_focussed_node_id`, from which `document.activeElement`
is read. The prelude refuses a control the markup marks `disabled` (the attribute is present,
whatever its value) before the native is reached, `blur()` hands the focus to the body only when this
element holds it, and `document.activeElement` answers the body when blitz answers its root element
(`<html>`) because nothing is focused. A focus handler that calls `focus()` on the element that already
holds it queues nothing, so it cannot repeat its own event.

Verify: `crates/meow-js/tests/focus_api.rs` was RED first (`document.activeElement` undefined) and GREEN
after: `focus()` on a text input makes `activeElement` that input and fires one `focus`, the previous
element gets one `blur`, `blur()` moves the focus to the body, a fresh page's `activeElement` is the
body, a `disabled` input and a detached element take no focus, and a `focus` handler that calls
`focus()` again fires no second event. The `tab_focus` and `text_editing` suites stay green.
Date: 2026-12-15.
## D280: the Tab walk skips a `disabled` attribute Blitz cannot read

Why: `interact::focusables` asked `ElementData::is_focussable`, which reads `disabled` through
`attr_parsed::<bool>`: the parser writes a bare `<input disabled>` as an empty value, which does not
parse as true, so a disabled field or button stayed in the Tab order — a user tabbed into a control
that does nothing, and Shift+Tab landed there too.

How: `focusables` drops any node carrying the `disabled` attribute — its presence, whatever the value,
which is what the HTML spec makes it — before `is_focussable` is asked. Tab and Shift+Tab walk that one
list, so both directions skip it; nothing else in the order changes and no Blitz state is touched. The
upstream flag is still wrong, which the KNOWN_ISSUES entry records.

Verify: `crates/meow-shell/tests/tab_focus.rs` was RED first (the walk read `first, go, q, submit,
before, off, after, off-button, on, last`) and GREEN after with both controls gone from both
directions; new cases read Tab from the field before the disabled input landing on the field after it,
Shift+Tab back past it, a disabled button skipped, and an enabled twin with the same markup still
taking focus. `tests/fixtures/focus.html` gained `before`/`after`/`off-button`/`on` around the existing
`off` field without reordering the rest. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-15.
## D281: `scrollY` and `pageYOffset` read the shell's offset

Why: a scroll listener or a back-to-top script read `window.scrollY`, got `undefined`, and took the
wrong branch (the ALPHA scroll row named the gap).

How: the `Js` struct carries the offset in a cell beside `visible`; `PageDoc::tick` and `drive` write
`inner().viewport_scroll().y` before every call into JS, and `Js::scrolled(y)` writes it before a
scroll event is dispatched, so a listener woken by the move reads the new offset. Both globals are
getters on the prelude's window object, reading one native (`n.scrollY`) and sharing one no-op setter,
so an assignment changes nothing. The value is the offset as of the script's start: a script that
scrolls and reads it in the same task still sees the old number, as in a browser, and the shell's
clamp stays the only writer of the real viewport.

Verify: `crates/meow-shell/tests/js_events.rs::scroll_y_and_page_y_offset_read_the_shells_offset` was
RED first (`undefined,undefined`) and GREEN after: a fresh page reads `0,0`, a timer after
`scrollTo(0, 500)` reads `500,500`, the listener woken by that move reads 500, `scrollY = 7` changes
nothing, and a scroll to the bottom reads the clamped end. Date: 2026-12-15.
## D282: a comment is a `Comment` node, and `document.createComment` makes one

Why: `<!--x-->` in markup was wrapped as an `HTMLElement` whose tag is null — `nodeType` 1, `nodeName`
null, `tagName` null, no `data` — so a page walking `childNodes` or cloning a node saw a broken element,
and `document.createComment` did not exist at all.

How: the `kind` native answers 8 for a comment (blitz has no `is_comment` predicate, so the node's data
is the only place the kind says so), `wrap` builds a `Comment` for it, and the element, text and comment
helpers now accept a comment id where they accept any node: `parent`, `nextSibling`, `childNodes`,
`data`/`nodeValue`/`textContent` (read and write in place, blitz's `text_content` walks children and a
comment has none) and `innerHTML`, which writes `<!--data-->` because blitz's serializer drops a comment.
`createComment` charges text and a node through the same write budget `createTextNode` uses, so the page's
node budget counts it. A comment keeps no children and contributes nothing to its parent's `textContent`.

Verify: `crates/meow-js/tests/comments.rs` was RED first (`document.createComment` was not a function)
and GREEN after: a parsed comment is nodeType 8, `#comment`, `data` `x`, no `childNodes` and no
`children`, its parent reads `""` for `textContent`, `createComment('y')` appends and `innerHTML` holds
`<!--y-->`, and a write to `data` re-serializes as `<!--z-->`. The `dom`, `dom_members` and
`dom_mutators` suites stay green. Date: 2026-12-15.

## D283: `form-action` is parsed and held to at the submit, before the request is queued

Why: a page under `Content-Security-Policy: form-action 'none'` could still submit a form — the policy
parsed only `script-src`/`style-src`, and nothing between the submit and the request consulted it, so an
injected form could POST a page's data anywhere.

How: `ScriptPolicy` keeps a `form_sources` list beside `style_sources`, parsed from `form-action` with no
`default-src` fallback (the directive has none): only sources that can match a URL count, so a list of
script tokens alone restricts nothing, while an empty directive restricts every action. `allows_form_action`
reuses the existing `Source` matcher — `'none'`, `'self'`, schemes, hosts and `*` — for both URLs read as
strings, the way the request path reads them. The shell holds a submit to it at its choke point,
`queue_form_submit` (what `form.submit()`/`requestSubmit()` queue), and for a click or Enter — whose submit
is Blitz's own default action — the policy is checked in the event handler and the default prevented. A
refused submit queues nothing, sends nothing, leaves the page in place, and logs one stderr line naming the
refused action, escaped and cut to 200 characters like the other page-derived strings the shell prints.

Verify: `crates/meow-shell/tests/csp.rs::form_action_refuses_a_submit_the_policy_does_not_allow` was RED
first (a submit under `form-action 'none'` was queued) and GREEN after: under `'none'` the timer runs and
leaves the page in place with nothing on the `LinkNav` and no `/save` at the server, `'self'` and a page
with no policy queue the document's own action, and `'self'` refuses an action on a foreign loopback
origin. The `form_controls` `form.submit()` cases stay green. Date: 2026-12-15.
## D284: `document.importNode` copies through `Node.cloneNode`

Why: the turbo/htmx pattern — fetch markup, parse it with `DOMParser`, then
`document.importNode(doc.body.firstElementChild, true)` before inserting — threw `not a function` and
took the rest of that script with it.

How: `document.importNode(node, deep)` refuses anything that is not a `Node` wrapper with a `TypeError`
(the document here is a plain object, not a `Node`, and a browser cannot import a document either) and
otherwise returns `node.cloneNode(!!deep)`: a shallow copy unless `deep`. The copy is made by the same
`create`/`append` natives a script-built tree uses, so it is charged the same node and text budgets and
refused by the same depth check; it belongs to this document, is detached, and the original keeps its
parent and children. A copied `<script>` is created untracked and never runs, exactly as one from
`innerHTML` does not.

Verify: `crates/meow-js/tests/import_node.rs` was RED first (`importNode` was `not a function`) and
GREEN after: a `DOMParser` fragment imported deep gives a detached copy with the same tag, class, id
and text whose `ownerDocument` is the document while the parsed node keeps its parent and child;
`deep` false copies no children; a text node imports; `document.importNode(document)` is a `TypeError`;
the copy appends and queries like any node; and an imported fragment carrying a `<script>` inserts it
without running it. The DOM and DOMParser suites stay green. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-15.

## D285: `document.createElementNS` builds HTML and SVG, and refuses everything else

Why: libraries build SVG icons, ads and inline charts through `createElementNS`; the member was absent, so
every such library threw on its first call and the rest of the page's script stopped.

How: the `createNS` native charges and validates the name exactly as `create` does (a name past the cap is
a `RangeError`, a name outside the DOM's `Name` rule — including the empty one — is the same refusal
`createElement` raises, a `TypeError`-shaped `Error` from the same `throw`), and builds the element only in
the two namespaces this engine lays out: `http://www.w3.org/1999/xhtml` (with `create`'s lowercased name)
and `http://www.w3.org/2000/svg` (kept as written, as XML is). Any other namespace is refused with that
same error rather than building an element nothing styles or lays out. One node is charged from the budget
and the name from the text budget, as `create` charges them; a `<script>` is tracked for running only in
the HTML namespace, so an SVG script element is never executed.

Verify: `crates/meow-js/tests/dom_members.rs::
create_element_ns_builds_an_svg_subtree_and_refuses_another_namespace` was RED first (`createElementNS`
was not a function) and GREEN after: an SVG subtree with two `path` children is found by
`querySelector('svg path')`, keeps both `d` attributes through `innerHTML`, a foreign namespace and an
empty name are refused identically to `createElement('')` (compared against that refusal in the page, not
restated), and `createElement('DIV')` still builds the lowercased HTML `div`. Date: 2026-12-15.
## D286: a mid-stream BOM split is content, and a refused entry hides its password

Why: two review findings. (1) `TextDecoder` marked the stream's start passed only when a chunk left no
unfinished sequence, so a BOM split after the first byte (`[0x61,0xef,0xbb]` then `[0xbf,0x62]`) was
still stripped and the page lost the U+FEFF its data carried. (2) `parse_entry`'s `BadUrl` echoed the
typed text, so `http://user:secret@127.0.0.1:99999/` (an invalid port) and `ftp://user:secret@h/` (an
unfetchable scheme) put the password on the error page, its title and its retry link.

How: (1) the stream's start is passed when a chunk leaves no tail, when the tail is shorter than the
chunk (a byte before it was decoded), or when the chunk is three or more bytes — an unfinished sequence
a BOM could still become is at most two bytes; a non-stream call still resets it. (2) `bad()` names the
entry with `without_userinfo` when the text parses as a URL, and with the scheme alone when it does not,
as the view-source branch already did; a text without userinfo keeps its exact form, so the error page
still shows and retries what the user typed.

Verify: `crates/meow-js/tests/encoding.rs::a_bom_split_after_the_first_byte_is_content` was RED first
(`ab|ab|a`) and is GREEN (`a\u{feff}b|a\u{feff}b|a`, while a BOM split at the very start still reads
`a`); `crates/meow-nav/tests/history.rs::a_refused_entry_does_not_echo_its_password` was RED first
(`BadUrl("http://user:secret@127.0.0.1:99999/")`) and is GREEN (`BadUrl("http:")`,
`BadUrl("ftp://h/")`); the `parse_entry_answers_every_string` property now asserts a refusal never
contains the password of a URL-parsing input. The encoding, history, properties and error_page suites
stay green, `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-15.
## D287: a relative `fetch` resolves against the pushed `location`

Why: after `history.pushState(state, '', '/sub/')` a relative `fetch('x')` still resolved against the
loaded address and asked `/x`, so an SPA that pushed a route and fetched a sibling asked the wrong
URL; the KNOWN_ISSUES history entry recorded it.

How: the prelude resolves the input once before `fetchStart` (`resolveFetchUrl`): an absolute URL,
`data:`/`blob:` included, parses with no base and is left alone; anything else parses against
`location.href`, which already reads the current history entry; a string neither parse accepts is
passed through unchanged, so `fetchStart` keeps today's "invalid url" refusal. The resolved string is
the one `fetchStart` and the request's own checks see, and XHR inherits it because it goes through
`fetch`. `document.URL`, the document's base, link resolution and sub-resource URLs still use the
loaded address.

Verify: `crates/meow-js/tests/fetch.rs::a_relative_fetch_resolves_against_the_pushed_location` was RED
first (the request line read `/x` after `pushState('/sub/')`) and GREEN after, expecting `/sub/x`, then
`/abs` for an absolute URL, then `/x` again after `history.back()`, with no extra request; the
js_events history/popstate tests stay green. Date: 2026-12-15.
## D288: `script-src-elem` and `script-src-attr` are parsed and judged apart

Why: CSP3 splits the script directive three ways, and the policy read only `script-src`, so a page that
pinned its handlers with `script-src-attr 'none'` while allowing elements still ran them: the inline
`on…=` attribute is judged by a list of its own, not by the one `<script>` elements and external scripts
read.

How: `Policy` keeps an `attr_sources` list (and `attr_has_hash`) beside `sources`, both built by one
`script_list` helper that applies the same rules — an empty directive restricts everything, a list of only
tokens this build cannot judge restricts nothing, and a hash-only list restricts to the inline script it
names. The element list resolves `script-src-elem`, then `script-src`, then `default-src`; the attribute
list resolves `script-src-attr`, then `script-src`, then `default-src`. `allows_inline`,
`allows_inline_script`, `allows_external` and `allows_added_external` keep reading the element list, and
the new `allows_inline_handler` reads the attribute list; the engine's inline-handler gate now calls it, so
a page that pins its handlers loses them and keeps its scripts. Both lists count in the parse filter, so a
header naming only a variant is a policy rather than nothing. Nothing about matching, the caps or the
script budget changes: the lists are read once, at build time.

Verify: `crates/meow-net/tests/csp_policy.rs::script_src_elem_and_attr_override_script_src_for_their_own_kind`
and `::each_variant_falls_back_to_script_src_and_default_src` were RED first (`allows_inline_handler` did
not exist) and GREEN after: `script-src-elem` overrides `'self'` for elements, `script-src-attr 'none'`
refuses handlers while the element list still runs the inline `<script>`, and each variant falls back to
`script-src` then `default-src`. `crates/meow-shell/tests/csp.rs::
script_src_attr_holds_the_pages_handlers_and_elem_its_scripts` was RED for the same reason and proves end
to end that a click runs no `onclick=` handler under `script-src-attr 'none'` and that the same handler runs
under `script-src 'none'; script-src-attr 'unsafe-inline'`. Date: 2026-12-15.
