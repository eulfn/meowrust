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

- D116: the refusal page a timer or event swaps in keeps the page's config and viewport (P2-12)
- D117: the page's JS budget refills while the page is idle (FR4)
- D119: the conformance data is found relative to the checkout, and the gate fails on a skip (P2-6)
- D118: a `file://` page is its own storage origin, and a very long origin gets a hashed file name
- D120: settings hardening (full review, meow-shell low 6: batch 9 S1-S3 and `home`)
- D132: three c9941cf follow-ups — an upper bound on implied levels, a `__proto__` key, and failed restores
- D122: the depth guard measures only after a native changes the tree (P2-8)
- D123: text editing is Blitz's; the shell only keeps its keys out of a focused field, and Tab leaves a textarea
- D124: all four photograph formats, and the WebP header gap (alpha gap 1)
- D121: Enter and Space activate through the page's own document, so its JavaScript runs (P2-7)
- D125: Space toggles a focused checkbox or radio, Enter does not (KNOWN_ISSUES)
- D126: certificate exception binding (T5 points 1 and 2): the source rule already holds, pinning needs its own TLS connector
- D127: a second Back or Forward steps from the entry the first is heading to (U7)
- D128: an accepted certificate is keyed by host and port (T5 points 1-2)
- D129: each page's engine owns its node-handle table (review of fef01ea, B1)
- D130: rebase of P2-15/P2-16 onto staging keeps both sides' meow-js tests; onload yields to a spent budget
- D131: style declarations share one proxy handler, so a deep page still fits the J5 deadline
- D138: one retry flag for a 304 with no entry, and a named cache partition for hostless documents (fef01ea review items 4, 5)
- D133: the crashes directory keeps 20 reports, and one report is bounded (crash-report-cap)
- D134: a GET form on a `file:` page submits; a POST is refused with a page (alpha item 7)
- D135: the GIF size check reads the first frame as well as the screen (fef01ea review, item 1)
- D136: `getComputedStyle` answers from the inline style and the initial values (M6)
- D137: a minimal `XMLHttpRequest` on top of `fetch` (alpha item 8)
- D139: a hidden tab refills its JS budget at a tenth of the visible rate
- D140: the observer constructors are prelude-level stubs, not layout observers
- D141: the corpus probes get one child at a time and a deadline that fits a loaded machine
- D142: filter the link queue by source before taking the newest request
- D143: a GIF frame's declared size is read before decode (f616912 review, the open GIF item)
- D144: a history entry remembers the scroll offset it was left at (back/forward scroll restore)
- D145: rebasing dynamic `<script>` insertion onto staging keeps both sides and is clippy-clean
- D146: rebasing target=_blank background tabs onto the scroll-restore staging keeps both sides (alpha item 3)
- D147: a session the next save would overwrite is set aside, and the rebase keeps the no-data-home guard
- D148: an unparseable storage file is renamed aside rather than replaced
- D149: every profile writer takes one absolute-directory rule, and the rebase keeps both test groups
- D150: the script integrity check's two direct dependencies are the ones the TLS stack already carries
- D151: `CustomEvent` and `window.postMessage` (alpha item 8)
- D153: reopening a closed tab keeps staging's open-tab cap
- D155: a page's inline-handler gate lives on its engine, not on the window thread
- D152: the portal read has a process-level deadline
- D154: userinfo stays on the request, never in a recorded or shown URL
- D158: keep Basic-auth credentials on the wire, clean them from every error page
- D156: the HSTS table shares its free half and sweeps expired hosts on insert
- D157: an HSTS header from an accepted certificate is ignored
- D160: the text cap measures text layout will see, and an error page clips what it quotes
- D159: a refused or non-secure `Set-Cookie` keeps the cookie it replaced, and a `Secure` cookie keeps its flag
- D161: a cwd file whose name reads as a host does not shadow it
- D162: a form's `target=_blank` rides on its submit, not on the click that started it
- D163: CSP3's parse quirks — first directive wins, `'unsafe-inline'` yields to a nonce or hash, and `'strict-dynamic'` is read
- D164: blitz-dom's `file-input` feature stays off
- D165: the text cap's inert-text exemption is enforced by a UA `!important` sheet
- D166: one document's decoded images share a 512 MiB pixel budget
- D167: an HSTS host's certificate error has no way through, and an accepted certificate's HSTS is ignored
- D168: DOM names are capped at 1 KiB and charged to the text budget
- D169: JS error and console lines are capped at their source
- D170: a certificate exception is for the certificate it showed, not for whatever that server sends next
- D171: the trust anchors are Mozilla's root list bundled into the binary, and a release names it
- D172: a navigation does not carry the target site's `SameSite=Strict` cookies
- D173: `meow dump` output is linear in the node count, and bidi controls are escaped
- D174: a `<script>`'s type is the HTML type, and every dispatched event starts the handler engine
- D175: one page fetches at most 256 external scripts, 32 MiB of them together, within one 15 s deadline
- D176: the cookie cap is two walks of the acceptance order, not one per cookie
- D177: a cross-site form POST keeps the cookie its response sets
- D178: `filename*` wins over `filename` wherever it appears, and a malformed one is ignored
- D179: only http(s) and plain paths get a base URL, and the shell's pages share one escaper
- D180: a `fetch()` is checked against the document's origin, and meow-net has one way to ask for each thing
- D181: `localStorage` writes are batched per second from a Rust-owned map
- D182: Enter on a scriptless page's link goes through `LinkNav`, and a navigation loop keeps one request
- D183: the after-promotion review's security and crash fixes
- D184: the Strict snapshot probes every directory of the request path
- D185: a clicked `<input type=image>` submits its coordinates
- D186: a storage flush lays the batch's last write per key over the file in one pass
- D187: SameSite covers the whole navigation chain, and an iframe is held to the page limits
- D188: an HTTP `Refresh` header is followed through the meta-refresh route
- D189: classic `<script async>` and `<script defer>` order the page's scripts
- D190: the `fetch()` origin check names the URL before the HSTS upgrade
- D191: a document's `<meta http-equiv="Content-Security-Policy">` is applied before its first script
- D192: Space and Enter on a focused checkbox or radio follow the browser's activation
- D193: a failed first save is retried, and a hop's `Max-Age=0` logout reaches the shared jar
- D194: iframe caps are one budget for the whole page, not one per sub-document
- D196: a local file is recorded under its own file URL
- D197: a cross-site form POST carries the destination's `SameSite=None` cookies
- D198: a generated page has one constructor, so a new field has two places to be set
- D199: one rule decides what a top-level response becomes
- D200: a cross-site navigation's deletion also follows a past `Expires`, for the hop's own domain only
- D201: a script's click is played one batch per tick, and a click on itself is a no-op
- D202: every CSP meta is intersected, not just the first
- D203: a load-time script's navigation is queued with its page and played when the window's queue is ready
- D204: `cap_cookies` builds the order in one pass instead of removing by index
- D205: the hop snapshot probes this site's cookie paths, and a temp file is never opened through a stale symlink
- D206: a spent node budget refuses `innerHTML` before the parse, and a refused call keeps nothing
- D207: a carried `SameSite=None` cookie is filed under its own key, not the destination's
- D208: a `target=_blank` link's click reaches the page before its tab opens
- D209: comment citations name the decision entries they mean
- D210: `navigator.permissions` answers `denied` for every name
- D211: the hop snapshot walks only this host's keys, not every site's cookie
- D213: the request that may stream a download runs without the agent's 30 s global
- D212: a hop's response cookies are filed by header, never copied back from the hop's jar
- D215: an automatic-refresh chain that closes a short loop is dropped
- D214: a top-level page runs the same cache tail as a subresource
- D216: `requestIdleCallback` runs on the timer list, one tick later
- D217: the shell's own scroll fires one `scroll` event
- D218: `location.hash = …` is a same-document fragment navigation
- D219: a withheld cookie keeps its expiry, because it goes back as the jar's object
- D220: a document hears `beforeunload` then `unload` before the shell replaces or drops it
- D221: a `target=_blank` click is marked by the click, not by the URL it resolved to
- D222: a throw reaches the page before the engine's log line
- D223: `document.forms` and `form.elements` are collections rebuilt on every read
- D224: a script's `form.submit()` is queued and played on the event loop
- D225: a `<noscript>`'s content is text before the parse and one text node after it
- D226: `Element.scrollIntoView` scrolls the viewport from the layout it has
- D227: `window.name` belongs to the tab
- D228: the storage merge indexes both maps instead of scanning them per key
- D229: one TLS client configuration per (host, port), so resumption happens
- D230: form and input IDL attributes reflect their attributes
- D231: `alert`, `confirm` and `prompt` answer with the safe value and draw nothing
- D232: `document.URL`, `documentURI`, `baseURI` and `compatMode`
- D233: `Referer` is sent from the page's URL, and `document.referrer` reads it back
- D234: `MouseEvent`, `KeyboardEvent` and `FocusEvent` constructors
- D235: the document answers `getElementsByName` and the `links`/`anchors`/`images` collections
- D236: `compareDocumentPosition`, `isEqualNode` and `normalize` on the node object
- D237: `navigator.sendBeacon` is a same-origin POST the document going away cannot abort
- D238: find-in-page folds Unicode case when either side needs it
- D239: a damaged bookmarks file is copied aside before the rewrite that drops its lines
- D240: a page's `Referrer-Policy` decides its next navigation's `Referer`
- D241: `window.name` is cleared when the tab crosses an origin
- D242: `requestSubmit()` runs the submit event a click would, then the click's own rules
- D243: `style-src` holds a page's own inline CSS before the style pass
- D244: `form.reset()` restores every control from its markup default
- D245: `window.isSecureContext` reads the document's URL, and a `file:` target is its own base
- D246: `document.defaultView` and `node.ownerDocument`
- D247: `item(i)` on every node list the prelude returns
- D248: the hash setter marks its request, so a fragment move never loads
- D249: the `scrollIntoView` rect walk refuses a stale layout link
- D250: a `scroll` listener's tree is measured and refused like a timer's

The full text of D1-D115 is kept verbatim in docs/archive/DECISIONS-D1-D115.md, and of D116-D250 in
docs/archive/DECISIONS-D116-D250.md.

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
is read. The prelude refuses a control the markup disables — its own `disabled` attribute, whatever its
value, or an ancestor `<fieldset disabled>`'s except inside that fieldset's first `<legend>` — and the
native focuses only a focusable element: a Tab stop (blitz's `is_focussable`) or any element with a
`tabindex`, `-1` included (a browser's "focus by script, skipped by Tab"), while a `<div>` with no
`tabindex`, the body and anything else without one take nothing, so a page's stray `container.focus()`
cannot pull the caret out of the field the user is typing in. `blur()` clears the focus with blitz's
`clear_focus`, which queues the same `blur`/`focusout` and drops `:focus-within`, and
`document.activeElement` answers the body when blitz answers its root element (`<html>`) because nothing
is focused. A focus handler that calls `focus()` on the element that already holds it queues nothing, so
it cannot repeat its own event.
native focuses only what the Tab order stops on (blitz's `is_focussable`: a `<div>` with no `tabindex`,
the body and anything else the walk skips take nothing), so a page's stray `container.focus()` cannot
pull the caret out of the field the user is typing in. `document.activeElement` answers the focused node
only while it is still in the document — blitz clears the focus when the focused subtree leaves it, and
the native repeats the membership check so the contract does not rest on that — and answers the body
when blitz names its root element (`<html>`) because nothing is focused. `blur()` clears the focus with
blitz's `clear_focus`, which queues the same `blur`/`focusout` and drops `:focus-within`. A focus handler
that calls `focus()` on the element that already holds it queues nothing, so it cannot repeat its own
event.

Verify: `crates/meow-js/tests/focus_api.rs` was RED first (`document.activeElement` undefined) and GREEN
after: `focus()` on a text input makes `activeElement` that input and fires one `focus`, the previous
element gets one `blur`, `blur()` leaves `activeElement` on the body, a fresh page's `activeElement` is
the body, a `disabled` input and a detached element take no focus, and a `focus` handler that calls
`focus()` again fires no second event. `only_a_focusable_element_can_take_the_focus` was RED first (the
`<div>` and the body took the focus) and `a_control_in_a_disabled_fieldset_is_not_focused` likewise (the
control inside the fieldset took it); `a_negative_tabindex_element_takes_script_focus` was RED first too
(a `tabindex=-1` menu kept the input's focus) and passes: a `tabindex=-1` element takes script focus, as
a browser's "focus by script, skipped by Tab" means it to. The `tab_focus`, `interaction`, `events`,
`js_events` and `text_editing` suites stay green.
control inside the fieldset took it). `removing_the_focused_node_leaves_the_body_active`,
`active_element_never_throws_after_the_body_is_removed` and (in the shell's `tab_focus`)
`tab_after_the_focused_element_is_removed_moves_on` pin the removed-node, removed-body and next-Tab
cases; they were green against this pin, because blitz's own removal steps already clear the focus —
the native's membership check keeps the getter's contract independent of that. The `tab_focus`,
`interaction`, `events`, `js_events` and `text_editing` suites stay green.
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
names. A `script-src-attr` list of only unjudgeable tokens falls back to `script-src`, then
`default-src`, instead of restricting nothing, so it cannot reopen the handlers `script-src` closed;
it never falls back to `script-src-elem`. The element list resolves
`script-src-elem`, then `script-src`, then `default-src`; the attribute
list resolves `script-src-attr`, then `script-src`, then `default-src`. `allows_inline`,
`allows_inline_script`, `allows_external` and `allows_added_external` keep reading the element list, and
the new `allows_inline_handler` reads the attribute list; the engine's inline-handler gate now calls it, so
a page that pins its handlers loses them and keeps its scripts. In that list a nonce, a hash or
`'strict-dynamic'` makes `'unsafe-inline'` inert for a handler, as CSP3 has it for an element. Both
lists count in the parse filter, so a
header naming only a variant is a policy rather than nothing. Nothing about matching, the caps or the
script budget changes: the lists are read once, at build time.

Verify: `crates/meow-net/tests/csp_policy.rs::script_src_elem_and_attr_override_script_src_for_their_own_kind`
and `::each_variant_falls_back_to_script_src_and_default_src` were RED first (`allows_inline_handler` did
not exist) and GREEN after: `script-src-elem` overrides `'self'` for elements, `script-src-attr 'none'`
refuses handlers while the element list still runs the inline `<script>`, and each variant falls back to
`script-src` then `default-src`. `crates/meow-shell/tests/csp.rs::
script_src_attr_holds_the_pages_handlers_and_elem_its_scripts` was RED for the same reason and proves end
to end that a click runs no `onclick=` handler under `script-src-attr 'none'` and that the same handler runs
under `script-src 'none'; script-src-attr 'unsafe-inline'`. `crates/meow-net/tests/csp_policy.rs::
strict_dynamic_makes_unsafe_inline_inert_for_handlers` was RED first (all three strict-dynamic cases
allowed the handler) and GREEN after; `::an_unjudgeable_attr_list_falls_back_to_script_src` was RED
first (`script-src 'none'; script-src-attr 'report-sample'` ran the handler) and holds that exception.
Date: 2026-12-15.

## D289: `form-action` covers a click inside a control, Enter in a field and a scriptless page

Why: the check looked only at the clicked node and only on the engine's event path. A click on
`<button><span>Go</span></button>` and every Enter in a text field found no submit control, so Blitz
submitted unchecked; a page with no script handed the event straight to Blitz, so the policy was not
consulted at all. An injected child span or a scriptless form could POST past `form-action 'none'`.

How: `click_submit_action` follows Blitz's own click walk: up from the clicked node the first submit
control wins, and the first `<label>` with a bound input hands the click to that input (Blitz's
`label_bound_input_element`: a `for=` target only when it is an input, else the first `<input>`
descendant) and the walk restarts there once — a second label hop is Blitz's own endless recursion and
is not followed — so the control meow checks is the control Blitz submits. `enter_submit_action`
resolves a single-line text field's form action, and `JsHandler` picks the one matching the event. The
scriptless path in `PageDoc::handle_ui_event` asks the same helpers with the hovered node (a click) or
the focused field (Enter) and never reaches Blitz when the policy refuses. The walk is bounded by the
DOM depth cap that already limits a page's tree, plus one label hop, and the checks run before any
snapshot or queue, so a refused submit still sends and queues nothing.

Verify: `crates/meow-shell/tests/csp.rs` was RED first and GREEN after: a click on a span inside a
submit button, Enter in a lone text field, and an image button each queue nothing under `'none'` and
queue the document's own action under `'self'`, on a page with scripts and on a page with none; a
label inside a submit button is checked against its own bound input, not the outer button (on the
pre-fix code that markup aborted in Blitz's `handle_click` label-to-input recursion instead of
queueing its POST); the original `form.submit()` policy test stays green. Date: 2026-12-15.

## D290: `cloneNode` and `importNode` copy a `DocumentFragment` and its children

Why: `cloneNode` answered null for every node type but an element, text and comment, so
`document.importNode(fragment, true)` — the second half of the turbo/htmx pattern — returned null and
the parsed markup was lost with no error.

How: a fragment clones into a fresh `document.createDocumentFragment()` and, when deep, appends each
child's own deep clone, so the copy is charged the same node and text budgets and refused by the same
depth check as any script-built tree; a shallow copy is an empty fragment. Other node types still
answer null, because no native hands a page a node this build cannot clone.

Verify: `crates/meow-js/tests/import_node.rs::an_imported_fragment_copies_its_children` was RED first
(the import read `null`) and GREEN after: a fragment holding a comment and a paragraph imports as
nodeType 11 with two children, the first a comment (8) and the second reading `a`; the existing deep
import test stays green. Date: 2026-12-15.
## D291: `img-src` holds the images a page names

Why: a page under `img-src 'none'` still had every image fetched through the sub-resource loader, so a
tracking pixel learned the page's address and carried the site's cookies: the policy named the list but
nothing judged it, and the request left the browser anyway.

How: `ScriptPolicy` parses `img-src` with the `default-src` fallback and keeps it as a list of its own
(`image_sources`, beside `script-src` with its elem/attr variants, `style-src` and `form-action`),
answering `allows_image` under every policy; the shell hands the response's policy to
`MeowNetProvider`, which refuses a disallowed image before its request thread is spawned, so no request,
no cookies and no page address leave the browser. The helper that judged a `style-src` list is
`url_sources` now that an `img-src` list is judged by the same URL rules; a `default-src`-only policy
still restricts images as it restricts scripts, and a policy naming none of them still restricts nothing
(`restricts`). A fresh cache hit is judged by the same list at the URL the copy came from, not only at
the one the page named, and every source follows CSP3's scheme-part matching: `http:`, `http://host`
and `'self'` on an http document also match the https upgrade HSTS or a redirect makes (each side on its
scheme's default port for `'self'`), while an `https:` source never matches http.

Verify: `crates/meow-net/tests/csp_policy.rs` pins parsing, the `default-src` fallback and the judging of
every URL a page may name (`img_src` cases, 20 tests); `crates/meow-shell/tests/csp.rs::img_src_none_never_fetches_the_pages_images`
proves the provider refuses the request itself, so a hostile page cannot make a disallowed image fetch,
and `img_src_judges_every_image_url_including_data` keeps `data:` images honest (24 tests).
`an_http_source_matches_the_https_upgrade` pins the http→https arms (`'self'` on the default ports
included, a non-default port has to agree), and the meow-net lib test
`a_cached_image_whose_final_url_the_page_refuses_is_not_served` proves a fresh hit is refused at the
URL it came from. The `form-action` cases from the other side of the rebase stay green in the same
runs, and the gate prints `GATE ok tests=1305/1305` with the headless proof `PROVED`. Date:
2026-12-15, the cache hit and the upgrade 2026-12-16.
## D292: the session file is capped at 512 KiB and a load never reads past it

Why: `Session::save` wrote every open tab's URL and `Session::load` read the whole file back with
`read_to_string`, so the file had no ceiling a page could not reach: a tab's URL may be
`MAX_URL_BYTES` (2 MiB) long and a window holds `MAX_OPEN_TABS` (64), which is 128 MiB of URLs for one
launch to read and parse at startup. KNOWN_ISSUES recorded it (review of a45dff9); this is the cap it
asked for.

How: `SESSION_MAX_BYTES` = 512 KiB, the same as the history's `HISTORY_MAX_BYTES`, and a URL may
spend at most `SESSION_URL_MAX_BYTES` = 8 KiB of it (the cap divided by `MAX_OPEN_TABS`), so one tab
cannot use up the budget the others need. `save` skips a URL at either limit and keeps the rest in
order, so the tab order a launch restores is unchanged and a URL that does not fit loses only its
own tab; `load` reads one byte past the cap and stops at the last complete line inside it, so a cut
never yields half a URL that parses as another address and a hand-edited or foreign file cannot make
a launch read it whole. A file that holds something but no usable URL is still set aside before a
save can overwrite it, and the lock, the atomic rename, the private modes and every other cap are
unchanged.

Verify: `crates/meow-shell/tests/session.rs::a_session_over_the_cap_writes_no_more_than_the_cap` was
RED first (four 200 KiB URLs wrote an 800 KiB file) and is GREEN (`MAX_OPEN_TABS` + 16 tabs of 8 KiB
each: the file is at most `SESSION_MAX_BYTES`, the tabs that fit kept in order, the rest skipped);
`::a_long_url_loses_only_its_own_tab` was RED first (a URL ten bytes under the whole budget left a
file holding only itself, so the three tabs beside it were lost) and is GREEN (the URL over
`SESSION_URL_MAX_BYTES` is skipped and the three tabs restore in order);
`::a_session_file_over_the_cap_is_not_read_whole` was RED first (the URL past the cap was restored)
and is GREEN (only the whole lines inside the cap are restored, so neither the late URL nor a URL cut
by the cap reaches the window). The session and store suites stay green, `scripts/gate.sh` prints
`GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-15.
under `script-src 'none'; script-src-attr 'unsafe-inline'`. Date: 2026-12-15.

## D293: `change` fires for a checkbox or radio only when the toggle moved it

Why: the shell fired `change` only for a text field leaving focus, plus a flag around a keyboard
activation, so a pointer click on a checkbox or radio toggled the control and fired `input` but never
`change` — the event frameworks and consent banners read. Blitz has no change event, and it queues
`input` for a radio click even when the radio was already checked.

How: the JS handler records the control a click is about to toggle — the click target, or the `<label>`
walked up to, following Blitz's own disabled/text stops — reading its checked state after the page's
click listeners ran and before the default action flips it. When the `input` Blitz queues for that flip
arrives, the record is taken once and `change` goes out through the same engine dispatch (budget,
guards, bubbling) only if the state read back before the page's `input` listeners ran moved. The
group's other radios receive no `input`, so they stay silent, and a click that leaves the state
unchanged fires none. The keyboard activation needed no separate path any more: it sends the same click.

Verify: `crates/meow-shell/tests/js_events.rs::a_checkbox_click_fires_change_once_for_the_clicked_control`,
`::a_radio_click_fires_change_for_the_clicked_radio_not_its_group` and
`::a_second_click_on_the_checked_radio_fires_no_change` were RED first (a click fired no `change`) and
GREEN after; `::a_label_click_fires_change_for_the_control_it_stands_for` covers the label step (it
fails when that step is removed), `::a_click_on_a_disabled_control_fires_no_change` the disabled stop,
and `::space_on_a_focused_checkbox_fires_input_then_change` the keyboard activation. Date: 2026-12-15.

## D294: the perf gate judges four wall times at 3x, and the baseline is re-recorded

Why: `bench/baseline.json` was saved before the vendored fontique fallback-cache fix (`vendor/fontique`), so it
still held `text/large` 5100 ms and `text/medium` 496 ms against 296 ms and 29 ms on the fixed tree (F009: one
fontconfig query per shaped block). `perf_compare.py` judged only `parse/large` peak_kib, so that 17x slowdown
could come back through the `text` stage unnoticed, and every wall number in the stale baseline hid the same way.

How: `perf_compare.py` keeps the `parse/large` peak_kib rule (10%) and also judges `wall_ms` of `text/medium`,
`text/large`, `style/large` and `layout/large`, a regression being `new > max(3 * old, old + 20)`: 3x clears the
measured 1.2-1.9x wall-clock swing of this machine (docs/WORKFLOW_LOG.md) while the fontique-class slowdown is
17x, and the +20 ms floor keeps a sub-millisecond baseline (`style/small` is 0.2 ms) off absolute noise.
`read_current` carries `wall_ms` beside `peak_kib`. `bench.sh --save` re-recorded the baseline on this tree
(`text/large` 327 ms, `text/medium` 34 ms), so the judged numbers are the fixed ones. R10 and R31's closing
sentence in `docs/REQUIREMENTS.md` and the README's Bench section state the rule, and the fontconfig
`FcFontMatch` item moved to `docs/archive/KNOWN_ISSUES-fixed.md` with the new numbers.

The selftest also generates a lock file for each throwaway crate (`cargo generate-lockfile --offline`):
`gate.sh` runs its cargo steps under `--locked`, and without one every fake-crate check died at CLIPPY on cargo
1.99 (`cannot create the lock file ... because --locked was passed`), which made the whole selftest red
independently of this change.

Verify: `scripts/tests/workflow_selftest.sh` was RED first for the new cases (`not ok 21 - text/large wall_ms
20x: exit 0`) and is GREEN at 23 checks: `text/large wall_ms` 100 -> 2000 exits 1 with `PERF regressed
text/large wall_ms`, 100 -> 180 exits 0. `scripts/bench.sh --save` then `scripts/gate.sh --perf` prints
`GATE ok ... perf=ok` with the four wall keys judged, and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-15.

## D296: An element's collections read the subtree it has, in one walk

Why: `getElementsByTagName` and `getElementsByClassName` existed only on the document, so
`el.getElementsByTagName('a')` — what older widgets call on a container — threw, and
`hasAttributes` was absent altogether; KNOWN_ISSUES' DOM inventory named neither. blitz-dom can run a
scoped selector, but a tag name is not a selector: a page passes `'*'`, a custom element's name, or a
name a selector rejects, and a browser answers each with a list, never a throw.

How: one native, `descendants`, walks the element's subtree once, in tree order, with an explicit
stack (no recursion a page can drive), and returns the matches as node ids. `"tag"` matches the name
ASCII case-insensitively, `'*'` every element and `""` none; `"class"` requires every whitespace
separated token to be in the element's `class` attribute, and an empty argument matches nothing. The
element itself is never a candidate and no selector is parsed. The walk visits nodes the tree already
holds and builds none, so it cannot raise or bypass the node caps (`DOM_NODES` for script-built
nodes, the shell's parse caps) and any number of reads leaves the tree the same size. The prelude
wraps the ids in the same list the document's own members return (index, `length`, `item`), rebuilt
on every read, and `hasAttributes` answers whether `getAttributeNames()` is non-empty.

Verify: `crates/meow-js/tests/dom_members.rs::element_collections_are_scoped_in_tree_order` was RED
first (`not a function`) and is GREEN (three `a` in tree order, two of class `x`, `'*'` every
descendant element but not the container, empty matches length 0, `item(1)`, and a read after a
removal follows the tree); `::has_attributes_answers_whether_any_attribute_is_set` is GREEN (false on
a bare `div`, true after `setAttribute`, false again after `removeAttribute`), and
`::a_page_cannot_make_a_collection_build_nodes` proves 5 000 script-built spans and 100 reads leave
the document's own element count unchanged. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-15.
## D297: `text/plain` forms are encoded as the HTML standard says

Why: `encode_form` knew two encodings — `multipart/form-data` and "everything else is urlencoded" —
and the form's `enctype` was carried through unchanged as the request's `Content-Type`. A form with
`enctype="text/plain"` therefore sent `a=1&b=2` under a `text/plain` header, so a plain-text endpoint
(a bot form, a debug endpoint) read one urlencoded line where the spec promises one `name=value`
line per control, and `&`, `=` and spaces arrived percent-encoded instead of as the page wrote them.

How: the three enctypes the HTML standard names are now the three the encoder knows. `text/plain`
gets one line per successful control — the name, `=`, the value, then CRLF — written literally, in
the same entry order the other encodings use, with the entry newlines normalised to CRLF as they are
for the others; the returned `Content-Type` is the constant `text/plain`, never the page's attribute
text, so a page still cannot choose the header. `multipart/form-data` and the urlencoded default are
unchanged, and a submit control's own `formenctype` still wins over the form's because the enctype is
resolved before the encoder is called. Entry iteration and the body's size are what they were: the
encoding is linear in the same bounded entry list, and it writes fewer bytes than the urlencoded form
of the same text.

Verify: `crates/meow-shell/tests/post_forms.rs::encode_form_makes_a_text_plain_body` was RED first
(the encoder answered `application/x-www-form-urlencoded`) and is GREEN (two controls give
`a=1\r\nb=2\r\n`, and a value holding `&`, `=` and a space arrives as written);
`::a_text_plain_form_posts_one_line_per_control` was RED for the same reason and proves the server
sees the `text/plain` header with that body; `::a_buttons_formenctype_overrides_the_forms` was RED
(a button's `formenctype="text/plain"` under a urlencoded form queued the form's type) and is GREEN.
`::a_pages_enctype_never_becomes_the_content_type` pins the constant answer against a page-chosen
enctype, `::encode_form_makes_urlencoded_and_multipart_bodies` stays green with a genuinely unknown
enctype as its urlencoded-default example, and the cross-site POST test is untouched. Date: 2026-12-15.

## D298: a `--frames` run reports time to first paint, before the frame count

Why: the number a person feels is not the whole run but the first painted frame, and nothing measured
it. `meow-shell --frames N` printed only `rendered N frames` and the adapter, so the survey's "wall
ms" — the whole run, including the exit path — was the only timing there was, and a page that took a
second to paint could not be told from one that painted at once and then spent the rest exiting.

How: `main` takes an `Instant` as its first statement, before the window thread exists, and hands it
to the loop in a `FrameClock` that holds the start, the frame count and the first-paint millis (0
until that frame is counted). `Shell` stores the elapsed whole ms when its counter goes 0 to 1, which
happens after the inner `window_event` has painted that frame, and never stores 0: a sub-millisecond
paint reads as 1 ms rather than as "no frame". In `--frames` mode `main` prints `first frame <ms> ms`
immediately before the `rendered` line, and only when a frame was painted — a run that reached none
prints no such line. Without `--frames` nothing is printed, and the `rendered` and `adapter:` lines
are byte-for-byte what they were: `scripts/headless_window.sh`, `scripts/compat_survey.sh` and the
window tests all parse them anchored, so the new line is additive. No cap, budget or loop a page can
reach changes, and the number is this process's own clock.

Verify: `crates/meow-shell/tests/window_path.rs::the_first_frame_reports_its_time_before_the_rendered_line`
was RED first (stdout held only `rendered 2 frames` and the adapter) and is GREEN: exactly one
`first frame <ms> ms` line, an integer > 0, before the `rendered` line; the neighbouring
`the_window_opens_under_a_private_compositor_and_renders_two_frames` still parses its count and
adapter. A release build run under the headless weston with `--frames 2` reports 305 ms for
`bench/pages/small.html`, 340 ms for `medium.html` and 875 ms for `large.html`, each exit 0.
## D299: Enter's implicit submission is the shell's decision

Why: Enter in a text field took blitz-dom's `implicit_form_submission` as its default action. Its
count of the fields that block the mechanism misses a control with no `type` attribute, which is
text, so a form with two plain fields and no button submitted; and it ignores the form's submit
button, so a form with two fields and a button did nothing — the opposite of a browser in both cases.
A scriptless page took the same count. The shell's synthesized `submit` also fired on the nearest
ancestor rather than on the form the field names with `form=`.

How: `enter_form` resolves the owner the way a click does, the `form=` target through the existing
owner lookup and the nearest `<form>` ancestor otherwise, and `implicit_submission_blocked` answers
the browser's rule: the form has no submit button and more than one field that blocks the mechanism,
a text-like `input` (an absent `type` is text; the date and time controls count; a checkbox, radio,
button, hidden, file or submit control does not). Both the scripted path and the scriptless one
refuse a blocked Enter — default action prevented, no `submit` event, nothing queued — and queue a
submitted one through `queue_enter_submit`, the same snapshot and queue a click uses (`file:` actions
through `queue_file_form`), which takes the default action away from Blitz's submit. The event is
fired on the owner: when the form is off the field's ancestor chain, the form itself is the event's
whole path. The decision walks the form's own controls once, bounded by the node cap like any other
submit; it builds nothing and changes no cap, and a refused Enter changes nothing else.

Verify: `crates/meow-shell/tests/form_controls.rs::enter_submits_a_one_field_form_and_refuses_a_two_field_one`
was RED first ("a two-field form with no submit button submitted") and is GREEN (one plain field
submits; two plain fields and two typed fields with no button refuse);
`::a_two_field_form_with_a_submit_button_still_submits` was RED first and is GREEN (two typed fields
plus a button submit, body `a=1&b=2`); `::enter_fires_the_submit_event_on_the_form_the_field_names`
pins the event's owner for a `form=` field on a scripted page (it ran on the ancestor before);
`::enter_in_a_field_that_names_another_form_submits_that_form` pins the request (blitz-dom already
resolved the owner for its own submit, so only the event target moved), and
`::a_bad_form_target_falls_back_and_hidden_fields_do_not_block` proves a `form=` naming a non-form
falls back to the ancestor, a thousand hidden fields are not blockers, and two real fields among them
still refuse. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-15.

## D300: a text control can move its own selection

Why: `selectionStart`, `setSelectionRange` and `select` were nowhere in the prelude, so a search box
that selects its text on focus, an autocomplete that replaces a completed range or a form that
highlights an invalid field threw instead of working — the caret was Blitz's and nothing could ask it
for a range.

How: one native, `selectRange`, sits beside the form-state natives and sets the field's own selection
through `BaseDocument::with_text_input`, the public way into the editor Blitz keeps the caret in; it
hands the driver the font and layout contexts, so no style or layout pass runs — the editor refreshes
only its own text layout, as a keypress does. `start`/`end` are counted in chars and clamped by
`clamp_selection`: a reversed pair is normalised to the same range the other way round, a range past
the text lands at its end, and a value that is not a number counts as 0, which is the standard's
clamping. The prelude adds `setSelectionRange(start, end)` and `select()` to every element but acts
only on a text field — an `<input>` whose type carries text, or a `<textarea>` — and returns quietly
otherwise; the native refuses the same way, so a wrong control type is a no-op rather than a throw.
`select()` is the whole value's range. Both walk the field's own text at most once, so a page cannot
make either cost more than the text it already holds, and no cap, budget or timeout changes.

Verify: `crates/meow-shell/tests/text_editing.rs` was RED first (`setSelectionRange` was undefined, so
the page's own call threw and nothing was selected) and is GREEN:
`set_selection_range_then_typing_replaces_the_range` (0..5 of "hello world", typing `x` gives
"x world"), `select_then_typing_replaces_the_whole_value` (a textarea), 
`an_out_of_range_and_a_reversed_range_land_as_a_browsers_do` (3..99 selects "lo", 4..2 selects "ll"),
and `a_range_call_on_a_checkbox_changes_nothing_and_throws_nothing` (the statements after both calls
run and the control keeps no value). The page sets its range from its own `setTimeout`, played by
`PageDoc::tick`: a click queues Blitz's `focus` event, and the window-free harness never flushes that
queue through the page's handler, so an `onfocus=` range cannot be exercised there (the shell's own
loop does poll it each frame). Date: 2026-12-15.
## D301: page JavaScript is entered through `with_js`, so its checks cannot be skipped

Why: `PageDoc` ran page JavaScript from several paths (`tick`, the UI-event driver, `scrolled`) and
each ended with the same two calls written by hand — play the clicks a listener queued, re-measure the
tree — so a new path could forget one (a review found `scrolled` once did, and `tick` measured only
when something had run). The checks are what keep a listener's tree away from the style and layout
passes that recurse over it.

How: `with_js` runs the entry point's step and then `after_js`, which drains the queued clicks (each
re-enters `with_js` through `drive`) and re-measures. Every path that touches the engine goes through
it: `drive` for events and clicks, `tick` for timers and settled fetches, `scrolled` for the scroll
events — `scroll`/`scroll_to`, `activate`, `blank_link_click` and `handle_ui_event` reach the engine
only through those. `unload` is the one exception: the document is about to be replaced or dropped, so
it plays no queued click (that would only navigate a dying page) and skips the re-measure, which is
why the method says so. `set_visible` runs no page script in this build (no `visibilitychange` is
dispatched), so it has nothing to check. No cap, budget or limit changed, and a measurement is still
gated on the engine's tree-change signal, so a path that ran nothing costs a compare.

One order moved with the funnel: `tick` used to play the clicks a listener queued before the form
submits and scrolls it queued, and now those run first and the clicks last, in `after_js` — so a
`form.submit()` that a played click makes waits one tick (`next_timer` wakes the loop at once through
`has_pending_form_submits`), and a click a scroll listener queues is played in the same tick.

Verify: `crates/meow-shell/tests/js_entry_points.rs` runs a listener for each entry point that puts
the document past the shell's 2 MiB text cap — the one cap a script can cross, since nesting is
refused by the natives one level under the shell's threshold — and expects the refusal page; all five
pass before and after the change (the pair was already written into each path), so they pin it.
`script_depth.rs` stays green 4/4, `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-15.

## D302: a page can walk its own subtree

Why: `document.createTreeWalker` was nowhere in the prelude, so the DOMPurify-style sanitizer loop and
template helpers that walk a subtree threw "not a function" and the rest of their script stopped.

How: `NodeFilter` carries the answers a filter gives (`FILTER_ACCEPT`/`FILTER_REJECT`/`FILTER_SKIP`)
and the mask bits a `whatToShow` is made of (`SHOW_ELEMENT`/`SHOW_TEXT`/`SHOW_COMMENT`/`SHOW_ALL` —
only the kinds of node this DOM has, with `SHOW_ALL` every bit, so a mask never lists them).
`document.createTreeWalker(root, whatToShow, filter)` returns a `TreeWalker`: `whatToShow` defaults to
`SHOW_ALL`, a filter is a function or an object with `acceptNode`, and a root that is not a node or a
filter with no `acceptNode` throws `TypeError` at creation, as a browser does. The walk is a loop over
`firstChild`/`nextSibling`/`parentNode`/`lastChild` — no recursion, so a deep tree costs heap, not
stack — and it creates no node and runs no style pass: every step is a read of the tree the page
already has. `FILTER_REJECT` hides an element with its subtree, `FILTER_SKIP` descends into it and
reports nothing, `whatToShow` filters by node type, and the root itself is never filtered, so a walk
starts below it. `currentNode`, `nextNode()`, `previousNode()` and `parentNode()` are the members a
sanitizer uses; `parentNode()` climbs to the nearest accepted ancestor and stops at the root. Every
step is one more native read, so a page's endless `while (nextNode())` is cut by the script budget like
any other loop, and the wrapper per node is the one the cache already keeps — no new cap, budget or
timeout changes.

Verify: `crates/meow-js/tests/tree_walker.rs` was RED first (`NodeFilter is not defined`) and is GREEN
over seven tests: a walk with `SHOW_ELEMENT|SHOW_TEXT` visits an element's children, a text node and a
`<script>` element in document order and skips the comment; a rejected element hides its subtree while
a skipped one is descended into; an object filter is asked once per node; `previousNode` walks back the
same path and `parentNode` climbs to the root; a bad root or filter throws `TypeError`; the walk ends
at the root's subtree; and a chain 8 000 levels deep — the deepest the engine's tree cap admits, built
by the parser because a script spends its budget first — walks to its end. Date: 2026-12-16.

## D303: a document's `<base href>` is the base every relative URL joins

Why: `<base href="/app/">` or a CDN base is how an SPA or a reverse proxy relocates every relative URL
the page names, and the shell ignored the element — `document.baseURI` was the loaded URL and links, form
actions and sub-resources resolved against the page itself, so such a site's links went to the wrong
place.

How: after the parse and before the first style pass and the scripts (`document.baseURI` must read it),
`install_base_href` takes the first `<base>` with an `href` in tree order, filters an empty one, joins it
against the page URL and installs it with blitz's `set_base_url` — which is what `doc.base_url().join(..)`
in the link and form call sites and the resource loader read. Only a base that is http(s) (a
`javascript:` or `data:` base is ignored) and on the page's own origin is taken: blitz keeps one URL for
the page and its base, and that URL is the origin every meow-js check reads — `localStorage`,
`window.name`, `fetch`'s same-origin base, `location.origin` — so a cross-origin (CDN) base would count
the page as another site and hand it that site's storage and cookies (KNOWN_ISSUES). Such a base is
ignored, and that is the one thing a browser does that this does not. Nothing is fetched for the base
itself. `document.baseURI` reads blitz's document URL, which is the installed base; `location` and
`document.URL` read the loaded address, which meow-js keeps apart from it (an SPA's router sees its deep
link, not the base).

Verify: `crates/meow-shell/tests/base_url.rs` was RED first (`document.baseURI` was the page URL on both
pages with a base, a cross-origin base moved `baseURI`, the link and `location.origin` to its origin, and
`location.pathname` on `/users/5` read `/`) and is GREEN over seven tests: a same-origin absolute base
moves a relative link and a relative form action there and `document.baseURI` reads it; a cross-origin
base is ignored for the base, the link and `location.origin`; `/root/` stays on the page's host and
`baseURI` alone follows it while `location.pathname` and `document.URL` keep the deep link; a
`javascript:` base is ignored; and no `<base>` (absent, empty, or `href=""`) keeps today's resolution.
Date: 2026-12-16.
## D304: `Blob`, `File` and `FileReader` hold bytes under the text cap, not the text budget

Why: a page that builds a download (`new Blob([...], { type })`), reads a constructed file, or asks a
response for its blob threw before and the rest of its script stopped; a bundle that feature-tests
`Blob` lost everything after it.

How: `Blob` stores one `Uint8Array` copied from its parts at construction — a string as UTF-8 through
the prelude's `TextEncoder`, an ArrayBuffer or a view of one byte for byte, a `Blob` as the bytes it
holds — with `size`, `type` (lowercased), `text()` and `arrayBuffer()` as resolved promises, and
`slice(start, end, type)` cutting bytes into a new `Blob` on `ToIntegerOrInfinity` rules (a type not
given is `""`, as the spec makes it). `File` extends it with `name` and `lastModified`. `FileReader`
runs `readAsText`/`readAsArrayBuffer` on the zero-delay timer the other async members use, reports
`readyState`/`result`/`error` and calls `onload`/`onerror`, and refuses a second read while one runs
with `InvalidStateError`. `Response.blob()` hands the body the page already holds back as a Blob of the
response's Content-Type and uses the body up once the Blob is built; over the per-blob cap it rejects
the promise instead of throwing, which skipped the caller's `.catch` and lost the body. Each Blob's
bytes are held under the text natives' 1 MiB per-blob cap through one native (`blobBytes`): a single
Blob past it is refused with `RangeError: string is larger than 1 MiB`, the same error a 1 MiB string
gets. They are not charged to the document's text budget: they are JS heap, already capped by the
engine's memory limit, and that budget only counts up — charged there, a page making one 100 KB Blob a
frame used the whole 64 MiB up after ~640 of them and every later text write threw, every blob long
since freed. No cap, timeout or script budget changes.

Verify: `crates/meow-js/tests/binary.rs` was RED first (`ReferenceError: Blob is not defined`, all
eight tests) and GREEN after: two strings sum to their UTF-8 bytes and `text()` round-trips, `slice`
cuts bytes and takes the type it is given or none, a `File` reports its name and `lastModified`,
`readAsText` and `readAsArrayBuffer` land on a tick with `onload` and the result, a second read while
one runs is refused with `InvalidStateError`, `response.blob().text()` is the body and `bodyUsed` is
true, and a 1 MiB + 1 Blob is refused with the text cap's error; 700 dropped 100 KB blobs leave the
text budget untouched, and `response.blob()` over the cap rejects instead of throwing. Date: 2026-12-16.

## D305: one click crosses at most one label

Why: blitz-dom's `handle_click` hands a label's click to the input the label is bound to, and the walk
from that input goes up to a label and hands the click over again — `handle_click` called itself with
the same input (a label wrapping its own control) or with the other label's input (two labels bound to
each other's control) until the stack ran out. One click on `<label><input type=submit></label>`, on
`<label>x <input type=range></label>` (its control has no arm that `break`s its walk), or on either of
two labels bound to each other's control took the whole browser down, on any page, before any policy
was consulted. The HTML rules are that a label does nothing when the activation target is its labeled
control or inside it, and that a label ignores the synthetic click a label itself sent; the shell
cannot enforce either from outside: the recursion is synchronous, inside Blitz's own click default
action.

How: blitz-dom 0.3.0-beta.7 is vendored (`vendor/blitz-dom`, `[patch.crates-io]` in the root manifest,
VENDORED.md) with both rules in the `label` arm of `handle_click_inner`. The hop is skipped when the
walk is the click a label sent (`from_label`), which bounds a click to one label, and when the bound
input is the click's target or an ancestor of it, where the walk continues above the label instead.
Nothing else in the crate changed. meow's own walk (`clicked_submit_control`/`submit_walk`) followed a
single label hop and never recursed; now it mirrors Blitz exactly.

Verify: `form_controls.rs` clicks a label wrapping its own submit control and pins one POST to the
form's action, clicks a label wrapping `<input type=range>` and pins that the click returns, and clicks
through two labels bound to each other's control — once with range inputs, once with a submit input in
each of two forms — and pins that the click returns and that only the first hop's control submits,
once. Without the `from_label` rule the two-label tests take the test binary down with a stack
overflow, and without the guard the wrapping-label tests do; with both every test passes and `csp.rs`'s
label tests stay green. No node, text or depth budget changed. Date: 2026-12-16.
## D306: a crate's integration tests share one binary

Why: every file in `crates/*/tests/` was its own test binary, each linked against the whole dependency
tree — 149 of them, 65 of them meow-shell's — and a gate run held the laptop's single build slot for
about 390 s, twice a task. meow-net's 17 files were 17 links of the same tree.

How: sixteen of them now live under `crates/meow-net/tests/it/`, one module each, with
`crates/meow-net/tests/it/main.rs` declaring `mod <name>;` — so `cargo test --workspace --test it` links
once and each test's full name is its module path (`cookies::a_name`). No test name or body changed; the
only edits the move needed are the two `include_bytes!("../fixtures/…")` paths it deepened. Two files
stay their own binaries because each reads a global that only holds while it is the only test running:
`redirect_proxy.rs` sets the process-wide `http_proxy` before the first agent is built (every loopback
request in `it` must not go through the fake proxy), and `inflight.rs` asserts the process-wide
in-flight counter is idle, which another module's request falsifies — its own file-level mutex covers
its own tests, not a sibling's. meow-net's tests are 159 before and after: 146 in `it`, 3 in `inflight`,
10 in `redirect_proxy`, and the workspace total is the gate's, unchanged.

Measured, second run of `touch crates/meow-net/src/lib.rs && cargo test --workspace --no-run`:
127.7 s before, 126.5–139.3 s after, `target/debug/deps` 35G before and 36G after. That measurement is
dominated by the 132 binaries of the crates that depend on meow-net, which relink either way, so the
saving is not visible in it: what the move changes is the marginal cost of a meow-net test edit — one
link (1.5 s measured) instead of sixteen (about 1.1 s each here) — and `cargo test --workspace --test it`
runs 146 tests in one process in 5.1 s, three runs green. Date: 2026-12-16.
## D307: a custom element's class constructor runs once per element

Why: docs.rs and crates.io logged `connectedCallback: TypeError: not a function`. `define` gave the
element the class's prototype and called `connectedCallback`, but never ran the constructor, so a class
field or an arrow member assigned in it was missing and the callback that read it threw (D100's
registry).

How: `constructElement` runs once per element from the two places an element meets its definition —
`wrap` (creation: `createElement`, or the first query of a parsed element) and `define`'s upgrade walk
— guarded by a `WeakSet`, so the walk's own `querySelectorAll` does not construct a second time. It
cannot `new` the class: the element is a wrapper over a node, and a class constructor always builds its
own object. So the constructor runs on a thin object whose prototype is the element —
`Reflect.construct(ctor, [], newTarget)` with `newTarget.prototype = el`, so the class's `super()`
reaches `HTMLElement`'s tokenless branch (any other tokenless `new HTMLElement()` stays "Illegal
constructor") — and every own member the constructor leaves is forwarded onto the element as an
accessor pair, so a closure that writes `this.hits` advances where the element reads it. A constructor
that throws, or returns another object, is logged once (`meow-js: custom element constructor: …`) and
the element keeps its prototype and stays usable. No loop or cap is added: construction is once per
element, it runs under the same script deadline as any callback, and a constructor that creates more
elements is bounded by the node budget.

Verify: `crates/meow-js/tests/custom_elements.rs` was RED first (no fields, no logged throw, no build
count) and is GREEN over nine tests, the four new ones being: the constructor's fields and arrow member
exist before `connectedCallback` reads them; an element created after `define` has them and keeps them
when inserted; a throwing constructor leaves the element usable and logs exactly one error; and
`define`'s walk constructs one element once. `interfaces.rs`'s `new HTMLElement()` stays illegal.
Date: 2026-12-16.
## D308: a `data:` URL is a document of its own, decoded in-process

Why: a `data:` URL worked as a sub-resource (`<img src="data:…">`) but not as a document: the typed
entry became a search for its text, a link was refused as an unsupported scheme, and a page could not
be built from a `data:text/html,…` payload at all.

How: `parse_entry` takes a `data:` entry as a URL (`Url::parse` percent-encodes the payload), and the
typed entry, the startup target and a restored tab decode the payload through the provider's own
`decode_data_url` under the page body cap — no network, no request. A page-started `data:` URL — a
link, a script's `location`, a targeted open, a `<meta http-equiv=refresh>` — is refused in the one
funnel every page navigation meets: it would be a page built from bytes a hostile page chose, in a tab
whose address bar shows nothing but `data:…`, and an opaque origin does not stop that spoof.
The media type (RFC 2397: everything before the comma, `text/plain` when it names no type; a `charset`
parameter picks the decoding label, `;base64` the transfer encoding) chooses the view exactly as an
http response's Content-Type does: `text/html` renders, `text/plain` is shown as text, an image shows
as an image (its `<img>` asks the provider for the same `data:` URL again), and an attachment type is
refused with a page naming it — a `data:` URL has no name to save it under. The `data:` URL stays the
document's URL and base: a relative link resolves to nothing, an absolute one still works. A `data:`
document's origin is opaque: its `localStorage` lives in that document's memory, the same URL included
never reaches another document's keys, and no store file is written. That drops the earlier per-URL
hashed store (S13's exception), because a URL a page can reproduce must not let it nail keys to it.

Verify: `crates/meow-shell/tests/data_urls.rs` was RED first (typed `data:` URLs searched and links
were refused; two `data:` documents read each other's keys; the too-large page named the search URL
instead) and GREEN after, over five tests: a typed `data:text/html,<p id=x>hi</p>` builds a page whose
`#x` reads hi with its own URL as base (a relative link does not resolve against it, an absolute one
does), a page-started `data:` navigation is the refusal page saying it was not opened (a link and a
refresh both; RED first as well, when the link loaded the page), a second `data:` document reads none
of a first one's keys and no store file appears, a payload past the body cap is the named too-large
page, and a `javascript:` link is still refused. `storage_disk.rs`'s two data: tests became one
asserting no file and no shared keys. Date: 2026-12-16.

## D310: a query's selector and a collection's class list are capped at 4 KiB

Why: a native call runs outside the script interrupt, so one `getElementsByClassName` with
`'a '.repeat(8e6)` was uncapped work: the match cost tokens x class tokens x nodes, and the review
measured minutes over a few thousand matching children (four children took 4.4 s in a debug build).
`document.getElementsByClassName` built the same token count into one selector, and
`querySelector(All)`, the scoped queries and `descendants` handed their strings to Blitz's parser
with no bound at all.

How: `MAX_SELECTOR_BYTES` (4 KiB) refuses a selector, class list or tag name with a `RangeError`
before Blitz sees it, in `query`, `queryAll`, `queryIn`, `queryAllIn` and `descendants`. The class
match is one pass over the element's `class` attribute against a `HashSet` of the wanted tokens, so
its cost is linear in the class text rather than the wanted tokens times class tokens, and repeated
tokens in the argument collapse to one. No cap is raised or bypassed, the walk still builds no nodes,
and a tag name still never reaches a selector parser: an over-cap name is refused, not parsed.

Verify: `crates/meow-js/tests/budgets.rs::a_class_list_past_the_selector_cap_is_refused_at_once` was
RED first (the read returned a list after 4.4 s) and is GREEN (a caught `RangeError`, both tests in
0.39 s); `::a_document_class_list_past_the_selector_cap_is_refused_at_once` was RED (the built
selector returned a list) and is GREEN for the same refusal. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-16.
does), a clicked `data:` link builds the same page, a second `data:` document reads none of a first
one's keys and no store file appears, a payload past the body cap is the named too-large page, and a
`javascript:` link is still refused. `storage_disk.rs`'s two data: tests became one asserting no file
and no shared keys. Date: 2026-12-16.

## D311: a label-driven click keeps both the vendored walk and the shell's guard

Why: the branch was cut before the vendored blitz-dom patch that bounds the label recursion (D305),
so its shell guard (`recursive_label`, `ClickGuard`, `submit_click_default`) and the vendored walk
describe the same hostile shape from two sides. The rebase keeps both: the shell still holds back and
performs the default action for the shapes it names, and every other click is bounded by the vendored
walk, which crosses at most one label. Staging's label refactor removed the branch's `label_control`
helper, so `submit_click_default` starts its search at the clicked node through `clicked_submit_control`,
the same bounded walk `submit_image` uses.

How: the guard runs once per click, before Blitz's default action, on the shape `recursive_label` names
(a label whose bound control is not disabled, a text field, a checkbox or a radio). It now also mirrors
the two stops that lie between the click and the label — a link with an `href` and the first
`<summary>` of a `<details>` — so a click whose default action the walk already handles is left to
Blitz instead of submitting the label's form. When it fires, the
scriptless path's `ClickGuard` and the scripted path's `JsHandler` prevent the default action and
`submit_click_default` sends the control's form once; an image button is still left to `submit_image`.
A click the guard does not name goes through Blitz unchanged. The submit search is the same bounded
ancestor walk, so no loop a page can trigger is added, and no cap or budget changes.

Verify: `crates/meow-shell/tests/form_controls.rs` is GREEN 45/45, carrying both the branch's
wrapping-label tests and staging's one- and two-label tests, the link-in-a-label and
summary-in-a-label cases, and a submit beside a `<input type=button>` in one label (all RED before the
walk stops and the search start were fixed); `crates/meow-shell/tests/csp.rs`'s label tests stay green;
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-16.

## D312: `connect-src` gates every request a page sends

Why: a page under `connect-src 'none'` could still `fetch` its own host, and the XHR built on fetch
and a beacon could send the same way; the directive was parsed nowhere, so the policy promised a
block the engine did not keep.

How: the parser reads `connect-src` (first occurrence, falling back to
`default-src` and not to `script-src`) into `connect_sources`, judged against the same URI and host
sources a script URL uses: `'none'` matches nothing, an empty list refuses every target, and a list
naming only tokens this build cannot judge (`'unsafe-inline'`, a nonce, an unknown token) refuses
every target too, as a browser does — only an absent directive is no restriction. One
native (`connectAllowed`) judges the URL the prelude resolved against `location` — the pushed history
entry included, so the policy sees exactly what `fetchStart` will ask — and the prelude calls it before
`fetchStart` in `fetch` and `sendBeacon` (XHR goes through `fetch`), so a refused target starts no
thread and makes no request; the fetch promise rejects with the `TypeError` a cross-origin refusal
gives, and a beacon reports `false`. An
allowed URL takes today's path unchanged, and the policy lives in the engine it was built for, so one
page cannot widen another's.

Verify: `crates/meow-shell/tests/csp.rs` was RED first (the fetch reached the server and resolved) and
GREEN after: `connect_src_none_refuses_fetch_xhr_and_beacon_without_a_request` (no `/x`, `/xhr` or
`/beacon` in the server's log, and the promise rejects with a `TypeError`),
`connect_src_self_sends_to_its_own_origin_and_refuses_another` (`/ok` is asked, the second origin's
log stays empty) and `connect_src_falls_back_to_default_src` (`default-src 'none'` refuses through the
fallback while `script-src 'unsafe-inline'` still runs the page's timer), and
`connect_src_judges_a_relative_fetch_at_the_pushed_location` was RED first (`sent`: the check
judged `/x` while the fetch asked `/sub/x`) and is GREEN after, a policy naming only `/x` refusing a
`fetch('x')` made after `pushState('/sub/')` with the server seeing no `/sub/x`.
`a_connect_list_that_names_no_matching_source_refuses_every_target` (one row per token kind) and
`a_default_src_of_modifiers_only_refuses_fetch_without_a_request` were RED first (the fetch was sent
and resolved) and are GREEN after. Date: 2026-12-15, the fail-closed list 2026-12-16.

## D313: a `--frames` run prints the first paint and the network totals, both before the frame count

Why: the branch's net line and staging's first-paint line ("a `--frames` run reports time to first paint,
before the frame count") were each written to print immediately before `rendered`, and the rebase puts both
in the same block. Dropping either would lose a number the run reports, so both stay, and the order is
fixed here rather than left to whoever edits the block.

How: a `--frames` run prints `first frame <ms> ms` when a frame was painted, then `net <bytes> bytes
<requests> requests <cache hits> cache hits`, then `rendered <N> frames`; the adapter line keeps its place
after the count. Both lines are additive: `scripts/headless_window.sh` and the survey parse `^rendered`
and `^adapter:` anchored, and the first-paint test requires its line before `rendered`, not immediately
before it. The counters are process-wide and never reset; no cap, timeout or budget a page can reach
changes.

Verify: `crates/meow-shell/tests/window_path.rs::the_first_frame_reports_its_time_before_the_rendered_line`
is GREEN with the net line between the two, and `crates/meow-net/tests/net_bytes.rs`::
two_loads_of_one_cacheable_page_count_its_bytes_one_request_and_one_hit is GREEN (one request, one cache
hit, at least the 1000 body bytes); `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh`
prints `PROVED`. Date: 2026-12-16.

## D314: a page reads when its response was last modified

Why: `document.lastModified` was nowhere in the prelude, so a page that prints "last updated" read
`undefined` and showed nothing, although the response's `Last-Modified` header carried the answer.

How: the header is threaded exactly as `Content-Type` and the charset are. meow-net keeps it on the
response it reads (`Loaded.last_modified`), and on a cache hit's stored copy ("a cache hit keeps the
response's Last-Modified"); a local file has none. The shell carries it from the fetch through `Page`
into `build_page_with_policy_and_budget`, which hands it to the engine beside `content_type`. A document
built with no response — the start page, the help page — passes `None`, as does every
`build_page`/`build_document` caller. The prelude's `get lastModified()` returns the header verbatim
when there is one and `new Date().toUTCString()` otherwise, which is the standard's answer for a
document with no such header; it reads one string and cannot throw, and it runs no style, layout or
native beyond that read. Nothing a page can call loops, retries or recurses here, no cap or budget
moves, and the header is a response's own value, so no cookie, storage or trust rule is touched.

Verify: `crates/meow-shell/tests/document_meta.rs` was RED first (`document.lastModified` read
`undefined`) and is GREEN: `the_document_reads_the_responses_last_modified_verbatim` (served
`Last-Modified: Tue, 15 Dec 2026 06:33:30 GMT`, the page reads that string back and its own
`new Date` parses it), `a_response_without_the_header_answers_a_date` (a date that parses, not
`undefined`), and `a_document_with_no_response_answers_a_date` (built by hand, still a date).
Date: 2026-12-16.
## D315: an over-cap Blob part is refused before it is encoded

Why: `new Blob([...])` encodes every string part to UTF-8 in the prelude (`TextEncoder.encode`,
a per-character JS loop), and only then does the `blobBytes` native refuse a total over
`MAX_STRING_BYTES`. A part already over the cap therefore spent ~1.1 s (debug build) producing bytes
that were thrown away, and the two tests that build a 1 MiB + 1 part
(`an_over_cap_blob_is_refused_with_the_text_cap_error`,
`a_response_blob_over_the_cap_rejects_instead_of_throwing`) lost their 2 s script budget to it in a
full gate, where the test binary's tests run in parallel.

How: a string part's length is checked through the same `blobBytes` native before `TextEncoder.encode`
runs. UTF-8 is never shorter than the JS string — every UTF-16 code unit is one to three bytes, and a
surrogate pair is two units for four bytes — so a character count over the cap is already a byte count
over it; the part is refused with the same `RangeError` and the native's message. No cap moved, and a
part under the cap takes the encoding path it always did.

Verify: both tests above were RED first (`interrupted (script budget exceeded)` at their over-cap
construction) and are GREEN after, the `binary` file alone at 10/10 in 1.16 s, and `scripts/gate.sh`
prints `GATE ok`. Date: 2026-12-16.

## D316: the engine is prepared without running the document's scripts

Why: F019 (`019-first-paint-before-scripts`) measured the first frame waiting for every classic
`<script>` (bbc.com/news: ~6.4 s of scripts before the paint). The engine and the script run have to
be two calls before the window can paint between them; this step only splits them in meow-js, so no
caller changes behaviour yet.

How: `prepare` builds the runtime, the prelude and the natives, resets a cross-origin `window.name`,
and decides whether the page has anything to run — a classic `<script>` the policy allows or an
inline `on...=` handler — with the same plan `collect` fetches from (`plan_scripts`), without
fetching. `Js::run_scripts` plans and collects the page's scripts, runs them in document order on the
prepared engine, then fires `DOMContentLoaded` and `load`. `start_with_policy_and_name` is `prepare`
followed by `run_scripts`, so every existing caller keeps one call, one engine and the same
`(Option<Js>, Vec<String>)`. Both budgets are started in `Js::named`, at `prepare`; `run_scripts`
never restarts them, and a script run after the page budget is spent is cut like any other script.
No cap, budget or timeout moved, and `readyState` is untouched (F019's step 5).

Verify: `crates/meow-js/tests/prepared.rs` was RED first (no `prepare`, no `run_scripts`) and is
GREEN: a page whose `<script>` sets the title and a `<p id=log>` shows the markup and an empty log
after `prepare`, the script's title and text after `run_scripts`; `start_with_policy_and_name` still
shows the script's values in one call; and a spin that spends a 300 ms page budget before
`run_scripts` leaves the title and log unscripted. Date: 2026-12-16.

## D317: the refill and the script batch have test seams that shorten the wait, not the cap

Why: F018 (`docs/findings/018-gate-time.md`) found `page_refill_hidden` 33 s, `script_budget` 20 s and
`page_refill` 14 s among the five slowest binaries of a gate run, and all three were waiting on the
wall clock rather than computing: the refill tests slept 8 s to earn the two seconds of JS a page gets
at the production quarter-second per idle second, and the stalled-batch test held every fetch 20 s so
that the batch's 15 s deadline passed. Every gate and every worker's run of those files paid it.

What: two test seams in meow-js, the shape the page and script budget overrides already have — a
thread-local with a `with_…` closure that restores it, `#[doc(hidden)]` and named only by its test.
`with_idle_scale` makes the refill credit idle time N times per real second, so the waits become the
real ones divided by N while the earn is unchanged; `with_batch_deadline` sets the deadline
`collect` reads, so the test that proves a stalled batch ends at its deadline holds each fetch past a
3 s deadline instead of a 15 s one and finishes in one 4 s wait. Neither seam raises anything: the
refill rate, the page and script budgets and the deadline itself are unchanged, and the deadline used
by a test is shorter than production's. The gate's SEAM step now fails on a call to either seam from a
crate's `src/`, as it already did for `with_page_budget`. A meow-js unit test pins the production rate
the shortened clock would otherwise stop proving: half an idle second earns 125 ms of JS.

Verify: `script_budget`'s stalled-batch test was RED without the seam (`left: 24, right: 6` — the
workers took four rounds of six with the 15 s deadline) and `page_refill_hidden`'s single test was RED
with the shortened sleep and no seam (`got 250.156499ms` for a one-second wait against the 500 ms
threshold); both are GREEN with the seams, and the three files are 12 s, 8 s and 4.5 s. The planted
`IDLE_SCALE` default of 8.0 turned the new rate test RED, so it does discriminate. `scripts/gate.sh`
prints `GATE ok`. Date: 2026-12-16.

## D318: A table test pins D312's fail-closed `connect-src` list

Why: `connect-src` gates every request a page sends, and D312 records that a list naming only tokens
this build cannot judge refuses every fetch: no source in such a list can match a URL, and a browser
refuses every fetch there. Only an absent directive is no restriction, and a policy that allows
anything says `*`. This entry pins that fail-closed list with a table test, so a later change to
`connect_sources` cannot quietly turn an unjudgeable list back into "no restriction".

How: `connect_sources` keeps the filter to the sources that can match a URL and always answers a
list: `None` only when neither `connect-src` nor its `default-src` fallback is named. An empty list
and a list naming only tokens this build cannot judge both become an empty source list, so every
`fetch`, XHR and beacon is refused before `fetchStart`; a list with any judgeable source is held to
that source alone. No cap, budget or timeout changes.

Verify: `crates/meow-net/tests/it/csp_policy.rs::a_fetch_list_that_names_no_matching_source_refuses_every_target`
walks one row per token kind — absent, empty, `'none'`, modifiers-only, unknown-only, host and mixed —
and the end-to-end
`crates/meow-shell/tests/csp.rs::a_default_src_of_modifiers_only_refuses_fetch_without_a_request`
shows the promise rejecting while the loopback server never sees `/unjudged`. Both pin the behaviour
D312 records; the branch was written before the rebase that landed D312, so its first run was red on
pre-rebase code and the table test adds regression cover rather than a new answer. `scripts/gate.sh`
prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-16.

## D319: one font collection per window thread, cloned into every document

Why: F016 (`docs/findings/016-parse-fixed-cost.md`) measured `HtmlDocument::from_html` on an 831-byte
page at 18.4 ms and found almost none of it is parsing: blitz's `BaseDocument::new` builds a font
collection for every document whose `DocumentConfig` carries no `font_ctx`, and that is a fontconfig
scan of all 732 installed fonts (`font_ctx` 18.8-22.4 ms in the same run; the page with one context
reused, 0.04 ms). `page_config` never set the field, so every navigation, every restored tab and every
`<iframe>` paid it.

What: `page_config` now carries a `FontContext`, and `page_font_ctx` builds it once per thread in a
thread-local `OnceCell` and clones it into every config. The context is the one blitz builds for a
document without one — the system font list, unshared, with the bundled bullet glyph registered, so
`Bullet, monospace, sans-serif` markers resolve as before — and nothing else. One per thread, not one
per process: blitz calls `source_cache.make_shared()` but leaves `collection.make_shared()` commented
out, so a collection's query caches are `&mut self` state that two threads must not share, and the
window thread is the only thread that builds documents.

No cross-site font state: the thread's collection is never handed out, only cloned (`page_font_ctx`
returns a copy), so the window's own is immutable once made. What a document shares with the next one
is fontique's `System` — the fontconfig list and its query caches, the same for every site and fed by
no page — behind an `Arc`. Everything a page writes is per document: `@font-face` registrations and the
fallback cache live in `Collection`'s `CommonData`, which `Clone` copies, and blitz makes the clone's
source cache shared from its own empty local one, so a page's font bytes die with its document.
`a_pages_font_family_stays_in_its_own_document` pins the `CommonData` half of that.

New dependency: `parley = "=0.14.0"` (Apache-2.0 OR MIT), for `parley::fontique::Blob` alone — blitz-dom
re-exports `FontContext` but not the `Blob` its `register_fonts` takes. Not a new package: blitz-dom
0.3.0-beta.7 already depends on parley 0.14.0 and the lock pins that version.

Test first: `crates/meow-shell/tests/font_ctx.rs` was RED first ("the first page did not build its font
collection": 0 collections for two pages) and GREEN after, and `font_context_builds` is the seam it
reads: two pages on one thread build one collection.

Verify: F016's command (`phase_times --split`, release, under the build lock) on the same loaded laptop,
`shell_again_ms` before -> after: small 26.75 -> 0.08, medium 42.48 -> 7.97, large 129.76 -> 104.89,
with `font_ctx_ms` 24.76 / 33.88 / 23.16 -> 19.82 / 20.98 / 21.53 measuring the same scan in both runs.
`scripts/bench.sh`'s `parse/*` rows do not move (24.05 / 35.03 / 95.73 -> 25.01 / 29.27 / 91.75): each is
one page in a fresh process, which builds the collection either way, and F016 said the first document of
a process or window saves nothing. `scripts/gate.sh` prints `GATE ok`. Date: 2026-12-16.

## D320: A startup certificate failure is the certificate page, not an exit

Why: the startup target was fetched by `main` through `fetch_page`, which reduces every failure to a
message, so a certificate error on a launch printed `meow-shell: the certificate for …` and exited 1
before a window opened, while the same address typed into the bar reached the certificate
interstitial `Navigator::enter` builds. The compat survey's info-cern row rendered 0/2 for that
reason: the run never showed the page or its "Continue anyway".

How: the startup target's document is built by `nav::startup_page`. Its fetch is `fetch_document`,
which keeps a certificate refusal structured (`StartupError::Certificate`) and reduces every other
failure to the exact message the startup prints; `startup_page` builds a `Page` from the response,
and for a `LoadError::Certificate` builds `error_page` — the same interstitial a typed address gets,
with the host, the reason, the fingerprint, and "Continue anyway" only when the host is overridable
(an HSTS host gets "Go back" only). `main` renders that page, attaches its `CertPage` to the document
so the shell's click path accepts the certificate the page shows, and does not log a failed page as
a visit. The refused address is still in history before that, because `main` records the typed start
target whether or not it loaded: "Continue anyway" loads that address in the entry's place when the
current entry already is it (`Step::Replace`), so the site is one entry and Back does not land on the
same page again, as it did when the load pushed a second one. A typed address has no entry while its
certificate page is up, so its Continue still pushes the site's single entry. Every other error still
prints `meow-shell: <message>` and exits 1, and a window that cannot start still exits 1.

Verify: `crates/meow-shell/tests/certificate.rs::a_startup_certificate_failure_is_the_certificate_page`
was RED first (`startup_page` answered the certificate message) and is GREEN: the startup document is
the interstitial, names `127.0.0.12` and the reason, carries the certificate field the click path
reads, and `certificate_click` on `meow:cert-continue` answers Continue;
`::a_startup_certificate_page_for_an_hsts_host_offers_no_continue` pins the withheld control. The
in-place rule was RED first too: `::continue_anyway_on_a_startup_failure_takes_the_entry_in_place`
against a self-signed server whose refused address redirects failed with `Back went to
Some("…/home")` (the address and the final URL as two entries) and is GREEN, while
`::a_second_continue_anyway_flow_still_loads_the_page` keeps the typed flow's single entry. The
file's 15 tests are GREEN, `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints
`PROVED`. Re-running the survey's info-cern row on this machine with `--frames 2
https://info.cern.ch/` renders `rendered 2 frames` (first frame 1137 ms) and exits 0, where the
survey recorded 0/2. Date: 2026-12-16.
## D321: the gate builds every test binary once and runs four at a time

Why: F018 (`docs/findings/018-gate-time.md`) measured `cargo test --workspace` starting its 163 test
binaries one after another: 227 s of a 440 s gate, 63 %, against 124 s of build. Many of those
binaries are waiting on the wall clock rather than computing (`page_refill_hidden` 33 s of sleeps),
so a serial run leaves the machine idle between them.

How: the full `--workspace` TEST step only (`-p` is unchanged) builds once with `cargo test --workspace
--no-run --message-format=json-render-diagnostics`, takes the `compiler-artifact` messages whose
`profile.test` is set and whose `executable` exists, and starts them four at a time, each with its
package directory as cwd and `CARGO_MANIFEST_DIR` set, writing to its own log under the gate's `$TMP`.
A binary starts only while `/proc/pressure/memory` `some avg10` is at most 20 and MemAvailable is at
least 3 GB — the same limits `build-lock.sh` queues on — otherwise the gate waits and N falls to 1.
Each binary gets `--test-threads` of physical cores / N: four binaries each opening their own test
threads put more runnable threads on the cores than the box can schedule, and a test that measures
its own wall time then fails on the load. Doc tests run afterwards as their own
`cargo test --workspace --doc`; the logs are then
concatenated in one sorted-by-executable order, so the count and the `TEST ok n/n` line are the same
as the serial run produced. A failing binary fails the TEST step with its own log.

Measured on one tree, after `touch crates/meow-js/src/lib.rs`, each run under `build-lock.sh`, memory
sampled every 2 s: serial gate 367.7 s and 348.0 s, parallel gate 259.5 s, 271.6 s and 312.3 s
(average 357.9 s → 281.1 s, 76.7 s saved). Pressure `some avg10` max 12.4 and 34.66 serial, 30.5,
24.52 and 11.69 parallel; MemAvailable min 5.0 and 4.3 GiB serial, 4.0, 4.2 and 5.4 GiB parallel, so
the 3 GB floor never crossed. All three parallel runs were green with `TEST ok 1298/1298 ignored=4`.
Those parallel times were taken with two test threads each; the merge gate then failed this branch on
`the_depth_scan_is_linear_in_the_page_size` (a 1 MiB scan against a 1 s bound) — four binaries, two
test threads each and each test's own helper thread put sixteen runnable threads on the four physical
cores, and the scan measured over 1 s. Dividing physical cores instead gives one test thread per
binary, and on the same loaded box the depth_scan suite fell from 12.45 s to 7.51 s (4.82 s alone)
with its 1 MiB scan from 358 ms to 280 ms (272 ms alone), and form_snapshot's snapshot from 195 ms to
66 ms (30 ms alone). Four binaries still overlap, so a binary that only sleeps still costs nothing.
The faster uncapped variant (each binary opening its own eight threads) averaged 186.9 s on the same
tree but failed twice in three runs: `end_tags_ignored_behind_a_table_are_linear` measured 1.163 s
against its 1 s bound and `form_action_refuses_a_submit_the_policy_does_not_allow` saw its timer not
run. The thread division is what keeps the faster runner green; no test was edited. One later gate on
the same tree, run while the owner's session held 6.4 GiB in swap, failed
`a_submit_with_a_large_datalist_snapshots_in_linear_time` at 470 ms against its 400 ms bound, its
binary taking 40.6 s against the 7.2 s F018 measured on a quiet tree — that run measured a much slower
machine, and the three measured runs above were green.

Verify: `scripts/tests/workflow_selftest.sh` gained two checks — two integration binaries that each
hold 700 ms must overlap and both be counted (`TEST ok 2/2`; red on the serial gate, `holds: serial`)
and a failing integration binary must fail the gate with its own output in the log. Date: 2026-12-16.

## D322: the shell prepares a page and runs its scripts on the PageDoc

Why: F019 (`docs/findings/019-first-paint-before-scripts.md`) measured the first frame waiting for every
classic `<script>` (bbc.com/news: ~6.4 s of scripts before the paint). The engine and its scripts are now
two calls in meow-js (`prepare` + `Js::run_scripts`, per the entry "the engine is prepared without running
the document's scripts"), and this gives meow-shell the same two halves, so the window can paint between
them in the next step.

What: `build_page_with_policy_and_budget` calls `meow_js::prepare` instead of
`start_with_policy_and_name`, and hands the `PageDoc` the engine marked "scripts due" with what running
them needs — the temporary `LinkNav` the build installs (a load-time navigation still waits there for the
window's own queue) and the main document's node-budget bookkeeping, `MainBudget`: the budget, the nodes
the markup scan reserved from it, and whether that reservation was taken. `PageDoc::run_scripts` is the
one place they run: it runs them, logs their errors, takes the queue's navigations into
`pending_navigation` as the build used to, then runs the F1 re-measure — the block that used to sit at
the end of the build — and the `adjust_main_budget` call, and clears the mark. A tree past a limit is
replaced by the refusal page with the config the build kept (base, providers, shell) *and* the viewport
the window has given the page by then, as `refuse_if_too_deep` already does for a tree a timer deepened;
the F1 block never needed the viewport because it ran before any window had one. Every existing entry
point (`build_page`, `build_page_with_policy`, `build_page_named`, `build_page_with_referrer`,
`build_document`, the node-budget test seam) is `build_page_unscripted` followed by `run_scripts`, so
every caller still gets a scripted page; `main.rs` is untouched — the window still runs them at build
until the next step.

No cap moved: the depth, node and text limits are judged by the same `over_limit`, the js budgets still
start at `prepare` (the clock starts earlier, never later) and `run_scripts` does not restart them, the
engine a refused page drops is dropped the same way, and nothing about cookies, storage or the
certificate trust changed.

Test first: `crates/meow-shell/tests/script_depth.rs` was RED first — `the build refused a page only its
script takes past a limit`, and the title test's `the unscripted page already shows the script's title` —
and is GREEN: a page a script takes past the text limit is not refused at the build, is refused by
`run_scripts`, and that refusal keeps the page's base URL, zoom and window size; a script-set title
appears only after `run_scripts`. The text limit stands in for depth there on purpose: the natives stop an
append at `MAX_TREE_DEPTH`, so only a `textContent` one level past it counts as past the limit, and
reaching that costs a full script budget of appends or a debug parse of an 8 000-level page — both flaky
under a gate run. The depth limit itself is still pinned by that file's other tests.

Verify: `scripts/gate.sh` prints `GATE ok` (tests=1318/1318) and `scripts/headless_window.sh` prints
`PROVED`. The first frame of `bench/pages/medium.html` on the headless wrapper (the exact
`cargo run --frames 3` command needs a display this shell has none of) is 4 597 ms without the change,
4 187 ms with it, and 2 022 ms on the gated tree in a quieter run: the spread is this loaded laptop, and
the split moves the same scripts and the same measure rather than adding work. Date: 2026-12-16.

## D323: a cache hit keeps the response's Last-Modified

Why: D314 threads the response's `Last-Modified` into `document.lastModified`, but the HTTP cache kept
no headers: the first load read the server's date, and the next, served from the stored copy, read
"now". A page that prints "last updated" changed its answer on a reload for no reason, and the date the
response carried was lost from the cache.

How: `cache::Hit` carries the response's `Last-Modified` beside the `Content-Security-Policy` it already
kept. The two places that file a `200` copy it from the response the headers name, the entry keeps it as
its revalidation validator (one string and one size charge, not a second copy), a `304` replaces it with
the header it carried, and `fetched_from_hit`/`cached_response` report it as the hit's date. Nothing a
page can call loops, retries or recurses here; no cap or budget moves, and the date is a response's own
value, so no cookie, storage or trust rule is touched.

Verify: `crates/meow-net/tests/it/http_cache.rs::a_cache_hit_keeps_the_responses_last_modified` was RED
first (`fetched_from_hit dropped the stored date`: `None` for a date the server sent) and is GREEN on
both document paths, with the server asked once. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-16.

## D324: meow dump refuses markup past the window's depth before the parse

Why: html5ever 0.40.1's tree builder scans its open elements on every start tag, so nested markup costs
time quadratic in the depth (`docs/KNOWN_ISSUES.md`, `docs/upstream/html5ever-nesting-cost.md`). The
window never paid it: `crates/meow-shell/src/depth.rs` refuses such a page first. `meow dump` had no such
guard, and its indent cap is on the printer, not the parse: 60 000 nested `<div>` took the tool 101.09 s in
a debug build, and 8 300 took 1.73 s.

What: `meow-cli`'s `dump` counts the markup's open levels before it parses, on html5ever's own tokenizer,
so the count sees exactly the tags the parse will see. A sink keeps the open-element stack — a start tag
first closes the sibling the parser would have ended (an open `p` before `li`/`dt`/`dd`, the open member
of a family that cannot nest, a table cell or row), then opens a level unless it is void; an end tag
closes the nearest open element of its name and everything above it, and an end tag with none open is
ignored — and answers the raw-text start tags (`title`,
`textarea`, `style`, `xmp`, `iframe`, `noembed`, `noframes`, `script`, `plaintext`), so what is inside
them is text and opens nothing; a comment or a CDATA section opens nothing either. Past `MAX_DEPTH` — the
same 8192 `depth.rs` refuses at — `dump` returns
`DumpError::TooDeep`, the binary prints one `meow: ` line and exits 1, and nothing of the tree reaches
stdout, not even the `title:` line. The decoded text is fed to the tokenizer in 64 KiB chunks, so a
refused page is tokenized only one chunk past the level that passed the limit, and the tokenizer's BOM
discard is off because a chunk boundary in the middle of a document must not drop one. The stack is a
`Vec` of interned names plus one position list per distinct name, so a start tag is a push and an end tag
is one lookup plus one pop per level it closes: linear in the page, and allocation-light.

No cap moved: 8192 is the shell's own number, no other limit is touched, and cookies, storage and
certificate trust are not involved. The count is a markup model, and `depth.rs` records where such a model
is bypassed — a formatting element the adoption agency reopens, the table levels the parser inserts — so a
page whose depth only the tree builder inserts still reaches the parser; those shapes stay open in
servo/html5ever#812.

Test first: `crates/meow-cli/tests/dump.rs` — the 60 000-level page was RED at 101.09 s with exit 0, and
the 8 300-level one was RED at exit 0 in 1.73 s; GREEN now: a page past the limit is refused with exit 1,
one `meow: ` line naming 8192 and no stdout, a 4 000-level page still dumps all 4 000 levels of its tree,
and the 60 000-level page is refused in well under a second (the whole suite ran in 0.67 s). The encoding
and URL suites are unchanged; `meow-cli`'s own unit tests pin the count at the limit, around void
elements and a stray end tag, inside a comment and each raw-text element, and on the sibling families the
parser closes — paragraphs, list items, options, `dt`/`dd`, table cells and rows — where the first guard
counted 9 000 siblings as 9 000 levels, and `tests/dump.rs` dumps a 9 000-element page of unclosed
paragraphs.

Verify: `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`, both on this
tree. Date: 2026-12-16.
## D325: A CSP table judges every input kind, and a single-label host is a host

Why: two reviews (`connect-src` tokens, and `data:` fonts/iframes judged by `img-src`) found the same
class of bug: each CSP decision in meow-net had a test for the reported shape and no row for the
neighbouring input kinds. The connect table, written first, found a real parse bug: `Source::parse`
required a host to contain a dot or be `localhost`, so `connect-src http://intranet:8080` was dropped
as an unknown token and `connect_sources`' fail-closed list refused every fetch. CSP3's host grammar
is `[ "*." ] 1*host-char *( "." 1*host-char )` with `host-char = ALPHA / DIGIT / "-"`, which names a
single-label host and an IPv4 address.

How: `Source::parse` checks the host part against that grammar instead of the dot/`localhost` rule. A
quoted keyword this build does not know (`'report-sample'`) and a path source (`/js/`) fail the
grammar and stay unjudgeable, as before. A host the grammar rejects but the old rule accepted
(`my_cdn.example.com`, `example.com.`, a quoted `"https://cdn.example.com"`) is a `Nothing` — a source
that matches no URL — not `None`: the old rule made it a source, so its list was a restriction, and
`None` would make a list of such tokens unjudgeable, which is fail-open for `script-src`, `style-src`,
`img-src` and `form-action`. `script-src https://my_cdn.example.com` therefore blocks, as Chrome's
empty rest does when it ignores the invalid source; a unit table pins that no token the old parser
turned into a source parses to `None` now. An IPv6 literal still fails the port split, and that matches
CSP3: its host-part cannot spell one, so no URL matches that source, and the fail-closed connect list
refuses every fetch (the table pins that answer). Two tables now pin the class:
`crates/meow-net/tests/it/csp_kinds.rs` walks each sub-resource kind Blitz sends — image, font with no
`Accept`, iframe with no `Accept`, stylesheet with `text/css,*/*;q=0.1` — at http same-origin, http
cross-origin, a typed `data:` URL and an untyped one, under `img-src 'self'`, `default-src 'self'` and
`img-src 'none'`, each row naming the directive that loads or refuses it; a font or iframe row only
requires that `img-src` never refuses it, since `font-src` and `frame-src` are not implemented.
`csp_policy.rs::a_fetch_list_that_names_no_matching_source_refuses_every_target` gains rows for a host
with a port, a single-label host, an IPv6 literal and a scheme, one document and target per row.

No cap, budget or timeout moves; the grammar check is a linear scan of one header token, and no
cookie, storage or certificate rule is touched.

Verify: the single-label row was RED first (`connect-src http://intranet:8080` for
`http://intranet:8080/api`: `left: false, right: true`) and is GREEN after; the provider table was
GREEN on its first run, so the `data:` font/iframe decision needed rows, not a fix. The fail-open
regression was RED first too: `csp_policy.rs::a_rejected_host_still_restricts_the_list` failed with
`this policy should restrict: script-src https://my_cdn.example.com`, and
`tests::a_token_the_old_rule_restricted_still_parses` failed on the same token (`left: false, right:
true`); both are GREEN after. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh`
prints `PROVED`. Date: 2026-12-16.

## D326: document.readyState follows the page lifecycle

Why: the prelude answered `"complete"` from the first script on, so a page that waited for
`DOMContentLoaded`, or branched on `"loading"`, ran its post-load code early. The prepare/paint split of
F019 made the lie visible: a page could read `"complete"` before its own scripts had run.

How: the engine keeps a `ReadyState` cell beside its policy. `prepare` starts it at `"loading"`,
`Js::run_scripts` keeps it there while the page's scripts run, and `Js::lifecycle` sets `"interactive"`
before `DOMContentLoaded` and `"complete"` before `load`, so a listener reads the stage its event marks.
`document.readyState` asks a native, so the value is the engine's and a page cannot move it. An engine
that never ran a page lifecycle — a document built by hand with `Js::new` — starts `"complete"`, which is
what the getter always answered; a document with no getter at all has no answer. Each of those two moves
also fires `readystatechange` at the document, non-bubbling and non-cancelable, before the lifecycle
event itself, so a page that branches on the state and otherwise waits on that event (the domready
helper) runs its init once instead of never. Script order and the budgets are untouched, and the read is
one native call like `document.characterSet`, so no loop, cap, cookie, storage or trust rule is involved.

Verify: `crates/meow-js/tests/events.rs::ready_state_follows_the_documents_lifecycle` was RED first
(`script:complete,dcl:complete,load:complete`) and is GREEN on `script:loading,dcl:interactive,load:complete`;
`crates/meow-js/tests/events.rs::a_page_with_no_scripts_reads_complete` pins the unchanged page.
`readystatechange_fires_at_each_move_before_the_lifecycle_events` was RED first (`dcl,load`, the event
never fired) and pins both handler kinds and both moves in order, and
`a_page_that_waits_for_complete_runs_its_init_once` was RED first (its init never ran) and pins the
helper pattern's single run; `a_runaway_readystatechange_listener_is_cut_by_the_script_budget` pins that
the added event obeys the script budget. The compat survey test now expects `"loading"` where it used to
pin the hardcoded `"complete"`. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints
`PROVED`. Date: 2026-12-16.

## D327: the window paints a page before it runs its scripts

Why: F019 measured the first frame waiting for every script — bbc.com/news showed nothing for ~6.4 s of
script fetching (F014's phase table) — and step 2 had split the engine from the run (`prepare` +
`PageDoc::run_scripts`) while every build entry point still ran the scripts before it returned. Steps 3 and
4 move the window's run to after the first frame.

What: the window's two builds (the startup page and `make_doc` for every navigation, tab and restore) use
`build_page_with_referrer_unscripted`, so the document handed to the view has its scripts due. At the top of
`about_to_wait`, before the turn's own work, `Shell::run_due_scripts` runs them for the page in the window
and for the pages of the tabs behind it (a parked page's scripts are due too, and its engine's budget is
already counting down). Each goes through `run_scripts_and_label`: deliver the page's queued navigation,
run the scripts, deliver what they queued, read `page_label`; the tab label, the window title and the next
frame then carry the script's title, and the view is asked for the redraw the scripted tree needs. The visit
a page owed history is recorded after its scripts have run (`Shell::record_pending_visit`, stashed by `show`
and by the startup path) instead of inside `show`, so history keeps the title the script set; a page
replaced before its scripts ran is recorded with its markup title, which is all there is.

No cap, budget or policy moved: the budget still starts at `prepare` (earlier, never later), the depth, node
and text limits are unchanged and the depth re-measure still ends `run_scripts` (a tree a script deepens is
refused a frame after the frame that showed it, the one-frame window F019 records), and cookies, storage and
certificate trust are untouched. `readyState` is unchanged (F019 step 5) and KNOWN_ISSUES now says so.

Test first: `crates/meow-shell/tests/window_path.rs` was RED at 3 900 ms against 838 ms with the script held
3 s: a loopback server holds `slow.js`, the same page runs held and not, the held run's first frame may not
inherit the wait, and its history entry carries the title the script set. `tests/tabs_forms.rs` pins `markup`
before and `scripted` after `run_scripts_and_label`, and the history title recorded with that label.

Verify: `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`, both on this
tree. First frame, release build, private headless weston: `bench/pages/medium.html` (no scripts) 295 ms
before and 447 ms after — start-up noise, there is nothing to move — and a local page of 20 inline scripts
(about 3 s of script) 3 272 ms before against 310 ms after, its run still taking 3 446 ms in all because the
scripts ran after the frame, as F019 expects (bbc's ~6.7 s -> ~0.4 s is the same shape at network scale).
Date: 2026-12-17.

## D328: the TMPDIR gate step scans every spelling of the OS temp dir

Why: the step matched only the text `env::temp_dir`, so `use std::env::{self, temp_dir}` with a bare
`temp_dir()`, a `use std::env::temp_dir` import, `env::var("TMPDIR")` and a `tempfile` dependency all
built under the OS temp dir and still passed. /tmp is RAM on this laptop: the leftovers of 2026-12-16
held 3.3 GB there until the machine swapped, so a test that writes there is the hazard the step exists
for.

How: the grep matches the qualified path and the `TMPDIR` variable over
`crates/*/{tests,src,examples,benches}` and `crates/*/build.rs`; a braced `std::env` import that binds
`temp_dir` is read as a block from `std::env::{` to its closing `}`, because rustfmt breaks the list
one name per line or across a continuation line and a line-at-a-time grep sees neither; and a
`tempfile` entry in any crate's or the root manifest fails whichever spelling it takes (`=`,
`.workspace = true` with the version in the root's `[workspace.dependencies]`, or its own
`[dev-dependencies.tempfile]` table). A literal `/tmp/` is still not scanned because tests read it as a
path (`file:///tmp/`, an error page's download name) and `window_path.rs` deliberately puts a short
Wayland socket dir there. R7 allows `CARGO_TARGET_TMPDIR`, which is under `target/`, for a crate with
no `tests/common`, and the blanket `tests/common/mod.rs` exemption is gone now that those four doc
comments say "the OS temp dir".

Verify: `workflow_selftest.sh` prints `selftest ok (43 checks)`, each spelling's case having been red under the
previous grep first (the two import layouts, `tempfile.workspace = true` and
`[dev-dependencies.tempfile]` cases exited 0 there), and each case asks for the printed hit line — a
`temp.rs:` or `Cargo.toml:` line carrying the text — rather than any line containing it, which the
`TMPDIR fail` line and cargo's `Compiling tempfile` line both satisfied before; `scripts/gate.sh`
prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.

## D329: the replaceable viewport globals and the Origin taint rebase onto staging keeps both sides

Why: the branch lets a strict-mode script assign `innerWidth`, `innerHeight` and `devicePixelRatio`
by replacing each accessor with a data property, as a browser's `[Replaceable]` does, and makes a form
POST's redirect taint need a hop that leaves the URL the request started on, so the page's direct
partner still sees its origin. Staging meanwhile rewrote `Source::parse` and appended its token table
at the same end of `meow-net/src/lib.rs`'s test module (D325, "A CSP table judges every input kind"),
and rewrote the CSP bullet in `docs/KNOWN_ISSUES.md`, so replaying the branch conflicted in both.

How: keep both sides. `mod tests` holds staging's `a_token_the_old_rule_restricted_still_parses` and
the branch's `a_cached_stylesheet_whose_final_url_the_page_refuses_is_not_served` as separate
functions; the KNOWN_ISSUES bullet keeps staging's frames/fonts/media sentence and adds the branch's
nonce-only `style-src` line, which is fail-closed. The `left_origin` hunk and the prelude's setters
merged without conflict and are unchanged. No test was edited to pass.

Number: the TMPDIR gate step was the highest on staging at D326, and `decision-merge-damage`
holds D327 for the paint entry and D328 for the TMPDIR entry's renumber, so this is D329.

Verify: `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`, both on
this tree. Date: 2026-12-17.

## D330: a CSP directive with no judgeable source restricts everything

Why: `script-src /js/` or `script-src 'report-sample'` names only tokens `Source::parse` rejects. The
parser read that as an unjudgeable list and left the rule fail-open, so a page that pinned its scripts
in a way this build cannot check ran every script — a divergence from CSP3, whose empty source list
matches nothing (0e947c6 review). An absent directive must still mean "no restriction", or every page
without a policy would lose its scripts.

How: a directive that is present but whose tokens are all ignored now parses to `Some(empty)`, the
same list an empty directive has. An unknown quoted keyword and a bare path are ignored, not
unjudgeable, so `script-src /js/` refuses every external script while `script-src
https://site.example/js/` keeps its host and path matching. The rule covers `script-src`,
`script-src-elem`, `script-src-attr`, `style-src`, `img-src` and `form-action`; `connect-src` was
already fail-closed. `script-src-attr` now falls back to `script-src`/`default-src` only when it is
absent. `Source::parse` and its old-parent `Nothing` fallback are unchanged, so a malformed host still
keeps its list a restriction.

Verify: `csp_policy::a_directive_with_no_judgeable_source_restricts_everything` (RED before the
change: `script-src 'report-sample'` did not restrict), `a_host_path_source_matches_its_prefix`,
`an_unjudgeable_attr_list_refuses_handlers`, and the unchanged
`no_header_and_directives_this_build_does_not_judge_restrict_nothing`; `csp_kinds` and the meow-shell
`csp` suite stay green. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints
`PROVED`. Date: 2026-12-17.

## D331: the depth scan's generic end tag stops at a special element

Why: the parser's generic end-tag rule walks up from the current node and stops at the first special
element it meets, ignoring the tag there; the scan closed the named element whenever it found one open.
`<kbd><div></kbd>` repeated is the case that shows the cost: the `</kbd>` never closes through the
`<div>`, so the page nests two levels per repetition, while the scan answered 2 for 3 000 repetitions
that build 6 002 levels. The early exit was blind exactly where the page is deep, and a page of 4 100
repetitions (8 200 levels, past `MAX_DEPTH`) reached the parser with the scan's answer of 2.

How: `Open` keeps the stack positions of the open special elements beside the table positions, and
`close` ignores a generic end tag when the innermost special sits above the match — one comparison, the
same shape as the table stop it replaces, so the cost stays linear and the `TOO_DEEP` early exit is
untouched. The special set is html5ever 0.40.1's `special_tag` verbatim, so `<select>`, `<p>`, `<td>`
and the rest stop the walk, not only `<table>`. End tags with a rule of their own (the block list, the
table's names, the formatting elements) still close through a special, and a formatting element still
comes back one level down through the adoption agency, so where a case is unclear the model counts
more, never less.

Verify: `a_generic_end_tag_stops_at_the_special_element_it_meets` was RED first (scan 2 against a built
6 002) and is GREEN; `a_page_the_model_hid_past_the_cap_is_refused_by_the_scan` was RED first (2 for a
page past the cap) and now answers `TOO_DEEP`; `the_table_chain_keeps_the_scan_answer` pins
`<table><td>` at 8 000 for 2 000 pairs and `<table><tr><td>` at 4 000 for 1 000;
`a_page_past_the_cap_is_refused_by_the_scan_and_the_measure` parses the same markup without the scan
and finds the measure past the cap and `over_limit` refusing it; `the_stop_never_lowers_the_scan_answer`
pins that an over-counted page keeps its old count (`<select><b>` × 200 still 400, `<b><select></b>` ×
200 still 201). The S10/B3 tests, `depth_reconstruction`, `depth_html5lib` over all 1 973 cases and
`deep_pages` stay green. Not covered, and still over-counting by design: the scan does not model the
start tags that re-open or rebuild (`<select>` when one is open, `<table>` inside `<table>`, active-
formatting reconstruction), so such a page is refused by the model although the parser would build it
shallower; the stop itself can only add open elements, so it never turns a refusal into a load.
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.

## D332: a form POST's form-action is judged on every redirect hop

Why: the queue-time check in `interact::queue_form_submit` judged only the action the form named, and
the POST then went through the network layer's hop loop, which judged each redirect for mixed content,
`img-src` and `style-src` but not `form-action`. A page under `form-action 'self'` could submit to its
own origin, have that origin answer 302 to another one, and the other origin received the submitted
body (the form-action `KNOWN_ISSUES` entry, now closed).

How: the submitting document's `ScriptPolicy` and URL travel on the POST the way `image_policy` and
`style_policy` travel on a sub-resource `Route`: the shell takes the policy from the page that owned the
form and hands it to `Page::nav::submit_next`, the job carries it to `meow_net`, and
`Route::for_form_post_with_policy` stores it. The hop loop asks `policy.allows_form_action(doc,
&current)` before the request for that hop goes out, so a refused origin sees no request; the refusal is
`NetError::Refused { url, reason }`, which `meow-nav` maps to its own `Refused` and the shell turns into
`Page::refused`. The shell prints the same bounded, escaped stderr line the queue path prints, keeps the
document on screen, and records no history entry — a refused landing is never shown or recorded. A POST
with no policy behaves exactly as before, and a hop the policy allows still carries the method and body
for a 307/308.

Number: D328 is the highest on staging; the two unmerged branches hold D326 and D192, so this is D329.

Verify: in `crates/meow-net/tests/it/redirects.rs`,
`a_form_post_redirect_is_held_to_form_action_at_every_hop` proves the refused origin's request log stays
empty and the error names form-action, `a_form_post_redirect_inside_the_policy_is_followed` proves an
allowed hop still lands its body, and `a_307_a_form_action_allows_keeps_the_body` proves an allowed 307
keeps the method and body; in `crates/meow-shell/tests/csp.rs`,
`a_submit_redirected_off_its_form_action_is_refused_and_the_page_stays` proves a real submit whose
allowed action redirects cross-origin leaves the second server with no request, returns a `refused`
page, and adds no history entry. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh`
prints `PROVED`. Date: 2026-12-17.

## D333: a deferred script runs with the document interactive

Why: `run_scripts` ran every script with `document.readyState` `"loading"`, but a `defer` script runs
after the parser is done: HTML has the document `"interactive"` by then, `DOMContentLoaded` comes after
the deferred batch, and only `load` makes it `"complete"`. A page that branched on the state — the
domready helper pattern — took the loading path inside its own deferred script. The d7cf03d review also
asked for the one-call assumption on `run_scripts`' Loading reset to be written down.

How: `collect` keeps each script's timing as a `deferred` flag on the script it builds, and
`run_scripts` sets `ReadyState::Interactive` when the deferred batch begins. The order is the parser's
own scripts, then `async`, then `defer`, so the parser's own and `async` scripts still read
`"loading"`; `DOMContentLoaded` and `load` keep their order and their listeners read `"interactive"`
and `"complete"` as before. The Loading reset now says in a comment that it is the one call for a
document (`PageDoc::run_scripts` takes `scripts_due` once; a second call would move the state back).

Number: D329 is the highest on staging and no unmerged branch holds D330, so this is D330.

Verify: `crates/meow-js/tests/events.rs` has `a_deferred_script_reads_the_document_interactive` (RED
first: the deferred script read `"loading"`), and the existing
`ready_state_follows_the_documents_lifecycle`, `readystatechange_fires_at_each_move_before_the_lifecycle_events`,
`a_page_that_waits_for_complete_runs_its_init_once` and `a_page_with_no_scripts_reads_complete` stay
green. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date:
2026-12-17.

## D334: `style-src-elem` and `style-src-attr` are parsed and judged apart

Why: CSP3 splits the style directive the way it splits scripts, but `Policy::parse` read only
`style-src`, so `style-src-attr 'none'` with no `style-src` left every `style=` attribute applying
(fail-open) and `style-src-elem` was ignored.

How: `Policy` keeps two style lists beside each other: `style_sources` resolves `style-src-elem`, then
`style-src`, then `default-src`, and governs `<style>` blocks (`allows_inline_style`, with the element's
nonce) and linked stylesheets (`allows_stylesheet`); `style_attr_sources` resolves `style-src-attr`,
then `style-src`, then `default-src`, and governs `style=` attributes through the new
`allows_style_attribute`. The attribute list never falls back to the element list: a nonce or hash never
authorises an attribute — a hash removes `'unsafe-inline'` from the list and a listed nonce makes it
inert, as for blocks — so only `'unsafe-inline'` allows it. Both lists count in the parse filter, so a
header naming only `style-src-attr` is a policy rather than nothing. The shell's `refuse_inline_styles`
asks the block list for `<style>` elements and the attribute list for `style=` attributes. No cap,
budget or trust rule changes; the lists are read once at build time.

Verify: `crates/meow-net/tests/it/csp_policy.rs::style_src_attr_overrides_style_src_for_style_attributes`,
`::style_src_elem_overrides_style_src_for_style_blocks`,
`::style_src_elem_nonce_does_not_authorise_a_style_attribute` and
`::style_src_attr_alone_refuses_only_attributes` were RED first (no `allows_style_attribute` method) and
GREEN after; `crates/meow-shell/tests/csp.rs::`
`style_src_attr_holds_style_attributes_and_elem_holds_style_blocks` proves end to end through the real
page path that `style-src 'unsafe-inline'; style-src-attr 'none'` keeps the block and strips the
attribute, and `style-src-elem 'none'; style-src 'unsafe-inline'` refuses the block and applies the
attribute. Existing `style-src`/`default-src` cases stay green. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.
## D335: a background tab's page owes its history visit until its parked scripts run

Why: a page opened in a background tab through `open_background`'s `Next::Load` lands in `poll_load`,
where the tab is added with no pending visit; the parked-scripts loop in `run_due_scripts` relabels it
but never records a visit, so a page opened in the background and later read was absent from history.

How: `Tabs` gains `owe_visit_at(i, url, typed)` for a non-active tab and `take_parked_visits`, which
drains only the tabs behind the active one, each with its own label. `poll_load`'s `Some(nav)` branch
owes a visit for the new tab when the landing did not fail (a refused landing returned earlier and owes
nothing). After `run_due_scripts`' parked loop updates the labels, it records those visits with
`Store::record_visit`, so history keeps the script-set title. Restored tabs land through
`start_restore`/`poll_restore`, not `poll_load`, and are unchanged. No cap, budget or trust rule
changes; the drain is bounded by the open-tab limit.

Verify: `crates/meow-shell/src/nav.rs::tests::a_parked_tabs_visit_is_drained_with_its_own_label` was RED
first (the methods did not exist) and GREEN after: `owe_visit_at(1, …)` is returned with tab 1's label
by `take_parked_visits`, not by the active tab's `take_visit`, and survives a switch. The existing
`a_pending_visit_stays_with_the_tab_that_showed_the_page`, tab-limit and restore tests stay green.
## D336: the depth scan closes an open `<p>` in button scope through wrapped elements

Why: `push_start` popped an open `<p>` only when it was on top of the scan's stack, so
`<span><p>a<p>b</span>` repeated grew the scan by two levels per repetition while the parser stayed two
deep (the next `<p>` closes the old one in button scope); about 4,100 repetitions reached `TOO_DEEP` and
an ordinary wrapped page was refused as too deep.

How: `Open` gains an O(1) `in_button_scope` lookup beside `in_default_scope` (the default HTML scope
boundaries plus `<button>`, with `<select>` now counted as the default-scope boundary it is) and a
`pop_through` helper that closes an element found in the `positions` map and everything above it. When a
`<p>` or a block start tag arrives and a `<p>` is in button scope, the scan pops through that `<p>`
instead of only the top, keeping the existing top-is fast path and the special-element end-tag rule
unchanged. Formatting elements above the `<p>` keep the old over-count, as the scan does not model
active-formatting reconstruction; `<table>` is left out of the closing set because it closes a `<p>`
only outside quirks mode, and foreign content keeps the old over-count because its rules do not run
the in-body p-closing rule. `MAX_DEPTH`, `TOO_DEEP` and the refusal page do not change, and the pops are
amortized linear in the pushed tags.

Verify: `crates/meow-shell/tests/depth_scan.rs::`
`a_paragraph_in_button_scope_closes_through_wrapped_elements` was RED first and GREEN after for
`<span>`, `<label>`, `<sup>` and `<kbd>` wrappers repeated 5,000 times (all below `TOO_DEEP`); the
existing upper-bound, linearity and table tests, and the `depth.rs` unit tests, stay green.
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.
## D337: `getComputedStyle` reads the document's resolved style after the inline style

Why: the M6 shortcut answered a property the inline `style` attribute does not name with the initial
`display`/`visibility`, and `""` for every other property, because no style pass had run while scripts
did; a page that measured a stylesheet rule, an inherited value or an element inside a `display: none`
subtree got `""` (or the initial `display`) instead of what the engine resolves.

How: a new native `computedStyle(node id, property)` beside `getAttr` returns blitz-dom's
`BaseDocument::resolved_style_value` for an element; blitz-dom resolves a `display: none` subtree's own
style on demand and answers `""` for an unknown property or a node outside the document. `computedValue`
keeps the inline `style` attribute's own string as the first answer, returns the native's string when it
is non-empty, and keeps the initial `display`/`visibility` fallback for a detached node. The native
answers `""` while no style pass has run — the document root has no primary styles, which is the order
`build_page` starts the page's scripts in — so the first script run keeps that fallback and resolved
values apply from the first frame on (timers and event handlers). The Proxy and
`getPropertyValue` are unchanged. No cap, budget or trust rule changes: the native refuses a stale handle
as `getAttr` does, and the script deadline still bounds what a page can call in a loop.

Verify: `crates/meow-js/tests/computed_style.rs` was RED first (stylesheet `display: flex` read `block`,
color `""`; inherited color `""`; the `display: none` subtree read `block`) and GREEN after:
`a_stylesheet_rule_gives_the_resolved_display_and_color`, `a_child_inherits_color_from_its_parent`,
`a_node_inside_display_none_resolves_its_own_display_and_color`,
`an_unknown_property_on_a_resolved_element_is_empty`,
`inline_style_still_wins_over_a_stylesheet_rule`, `a_detached_element_keeps_the_initial_display` and
`first_run_without_a_style_pass_keeps_the_initial_display` (RED before the fix, `inline|inline`; it runs
the page's scripts with no style pass, the order `build_page` uses) and the other ten tests stay green.
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-17.
## D338: `Response.formData()` parses urlencoded pairs and multipart text parts

Why: a page that POSTs a form with `fetch` and reads `response.formData()` threw, because `Response`
had `text`, `json`, `blob` and `clone` but no `formData`.

How: `Response.formData()` consumes the body once like `text()` (a used body rejects with a
`TypeError`), then parses by the Content-Type's essence: `application/x-www-form-urlencoded` splits
and decodes pairs as `URLSearchParams` does through `formDec`; `multipart/form-data` requires a
`boundary` parameter (quoted or unquoted), normalises line ends to CRLF with the existing
`multipartCrlf`, splits on `--boundary`, reads `Content-Disposition` `name` (quoted with backslash
escapes or unquoted; a `filename=` parameter is accepted and its value stays the part's string
text), ignores other part headers, drops text before the first boundary and the epilogue after
`--boundary--`. It resolves a `FormData` of string entries (binary parts stay out of scope); an
unsupported or malformed Content-Type or body rejects with a `TypeError`, after the body is spent.
Every scan is one pass over the body string and nothing new is kept, so no cap, timeout or script
budget changes.

Verify: `crates/meow-js/tests/fetch.rs` was RED first (`formData` not a function, five tests) and
GREEN after: urlencoded `a=1&b=two+words` gives `1` and `two words`, a multipart body with quoted
and unquoted names, a `filename=` part, a CRLF-normalised line break, an ignored part header and an
epilogue resolves every value, a second call rejects `TypeError`, `text/html`, a missing boundary
and a truncated body reject `TypeError`, an already-used body rejects `TypeError`, and the existing
Response tests stay green. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh`
prints `PROVED`. Date: 2026-12-17.
## D339: `innerHTML` and `outerHTML` serialize the whole subtree with an explicit stack

Why: `getHtml` and `getOuterHtml` wrapped a comment only as a direct child and left every other node
to Blitz's `Node::outer_html`, which writes a comment as nothing; a comment nested inside a child (a
`p` holding `<span><!--x--><b>y</b></span>`) was dropped from `innerHTML` and from a deep clone's
round trip, and `outerHTML` lost it at every depth.

How: `write_html` walks the node with an explicit `Vec` stack of open and close steps (the depth cap
is 8192, so a recursive serializer could overflow the thread's stack on a page-built tree). It writes
what Blitz's `outer_html` writes — elements with attributes in their stored order (`<tag />` when
childless), text escaped with `html_escape`'s text set (`&`, `<`, `>`), attribute values with its
quoted-attribute set (adding `"` and `'`), an HTML raw-text parent's text unescaped (style, script,
xmp, iframe, noembed, noframes, plaintext), an anonymous block or the document as nothing — and a
comment as `<!--data-->` at every depth. Two small escape helpers replace a new direct dependency on
`html-escape`, matching the character sets of the crate Blitz uses. No cap, budget or trust rule
changes: each node is visited once and the walk is bounded by the node budget.

Verify: `crates/meow-js/tests/comments.rs` was RED first (`p.innerHTML` read `<span><b>y</b></span>`
without the nested comment, and `span.outerHTML` and a comment created inside a nested element were
missing it) and GREEN after: `inner_html_writes_a_comment_nested_inside_a_child`,
`outer_html_carries_a_nested_comment`,
`a_created_comment_inside_a_nested_element_serializes_and_tracks_data` and
`inner_html_walks_a_deeply_nested_comment` (a 4000-deep chain with a comment at the bottom); the
existing comment, clone and `dom_members` `innerHTML` tests stay green. `scripts/gate.sh` prints
`GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.
## D340: `storage` events tell a tab about another tab's `localStorage` writes

Why: two live tabs of one origin kept each other's keys on disk by merging writes, but no `storage`
event was ever fired and a tab's map was only reloaded when it wrote, so a page syncing logout or
state across tabs never heard another tab's change.

How: the first `window.addEventListener('storage', …)` calls a new `watchStorage` native, which
binds the origin's store (reading its file into the `Storage` snapshot) and marks it watching. In
`Js::tick`, after flushing this tab's dirty write, a watching clean store re-reads the origin file
once, diffs it against the last-seen snapshot, merges the changed keys into the map and returns
them; each lands on the window as a non-bubbling `StorageEvent` (`type` `storage`, key, oldValue,
newValue, url, `storageArea: localStorage`) through `__meow.storageChanged`. A successful flush sets
the snapshot to the map it wrote, so a tab's own writes never fire on it; a file that cannot be read
is ignored and the snapshot and map are left alone. One pass over bounded entries per tick; a new
`#[doc(hidden)] storage_polls` test seam counts the reads; no cap, timeout or script budget changes.

Verify: `crates/meow-shell/tests/storage_tabs.rs` was RED first (`storage_polls` missing) and GREEN
after: another tab's `setItem` fires `storage` with key/`null`/`1`, `bubbles` false, the URL and
`localStorage` area, and `getItem` sees the value; a tab's own write or clear fires nothing while a
later write by another tab still does; a second origin gets none; a page without a listener never
polls; an unreadable file is ignored; one removal and one addition fire one event each; a dirty
write merged with another tab's change still reports that change, and a key this tab wrote and
another tab then changed reports the tab's value as the old one; the existing interleaving test
stays green. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-17.
## D341: `FileReader.readAsDataURL` builds a data URL in bounded base64 chunks

Why: a page that builds a Blob (a generated CSV, an image preview) and wants a URL for it had only
`readAsText` and `readAsArrayBuffer`; `readAsDataURL` was missing and the rest of the script stopped.

How: `readAsDataURL(blob)` runs on the same `_read` zero-delay timer, single-read rule and
`load`/`error` events as the other reads, and sets `result` to
`data:<blob.type or application/octet-stream>;base64,<bytes as base64>`. The bytes are converted in
bounded chunks of 3 * 4096 bytes — a multiple of 3 so no chunk's base64 carries padding to join
across, and bounded so `String.fromCharCode.apply` never spreads a megabyte onto the argument stack
— and each chunk is encoded by the prelude's own `btoa` (held as a local const so a page replacing
`window.btoa` does not change it). Work is bounded by the per-blob cap. No cap, timeout or script
budget changes.

Verify: `crates/meow-js/tests/binary.rs` was RED first (`readAsDataURL` not a function, three tests)
and GREEN after: a File of bytes 0,1,2 with type `text/plain` gives `data:text/plain;base64,AAEC`
on the tick with `readyState` 2, an untyped Blob gives `application/octet-stream`, a 1 MiB Blob's
data URL `atob` round-trips to the same bytes without a stack overflow (behind the budget test
seams, as the other large probes), and `readAsText`, `readAsArrayBuffer`, the second-read refusal
and the rest of the file stay green. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.

## D342: a FormData Blob or File is a binary multipart part

Why: `FormData` stored `String(v)`, so a page that appended a `Blob` or `File` uploaded
`"[object Object]"`, and the multipart serializer wrote every value as text. A file upload built
with `new File([bytes], "x.bin")` reached a server as a text part with no filename, no type and no
bytes.

How: `FormData.append`/`set` keep a `Blob` or `File` value as the object and stringify everything
else; `get`, `getAll`, `entries`, `values` and `forEach` hand the stored value back, and `set`,
`delete` and `has` keep matching by name. A Blob part is written as `Content-Disposition: form-data;
name="…"; filename="…"` (the File's name, else `blob`; escaped as a field name is), `Content-Type:`
the blob's type or `application/octet-stream`, a blank line, the raw bytes and CRLF; a string part
is unchanged. A Blob's type is now printable ASCII only (anything outside U+0020..U+007E is the
empty string, as the File API says), so a page-controlled type cannot inject a header line into the
part. `fetchStart` takes the body as a JS string, so when a FormData holds a Blob the prelude packs
the whole multipart body one byte per code unit (`packedBytes`: UTF-8 for every text piece, the
Blob's bytes raw) and passes `FETCH_BINARY_BODY` in its flags argument (shared with
`FETCH_IGNORE_RESPONSE`, because rquickjs's `Function::new` takes at most seven parameters);
`unpack_binary_body` reads the code units back as bytes and refuses one over 0xFF. `sendBeacon`
keeps its urlencoded FormData body (a Blob there is its string form) and XHR keeps handing its
FormData to fetch unchanged, so it is multipart too.

Ceiling: each Blob's bytes were already capped at 1 MiB by `blobBytes` at construction, the packed
body and the assembled multipart live in the 64 MiB JS heap, and the copy moved into the fetch
thread is the request body `fetch_page` already sends. The encoder is one pass over the entries the
FormData holds; the name, filename and type are escaped or dropped so no page-controlled byte
breaks the part framing.

Verify: `crates/meow-js/tests/fetch.rs::a_form_data_file_is_sent_as_a_binary_part_with_its_name_and_bytes`
was RED first (`get("f")` was the string `[object Object]`: `false,false,,false,false,true,false`)
and GREEN after: the server sees `filename="x.bin"`, `Content-Type: application/octet-stream`, the
256 bytes 0..=255 intact, the string entry as its own CRLF-normalised text part, `get("f")` is the
File, `getAll` and `entries` return it too, and the existing
`a_form_data_body_is_sent_multipart_not_stringified` stays green.
`a_file_name_and_blob_type_cannot_break_the_multipart_framing` was RED first (`typed.type === ""`
was false and the type's CRLF reached the part header; a second RED after that fix: a File whose
`_type` the script overwrote with `text/plain\r\nX-Injected: 1` still injected the header line) and
GREEN after: the filename with a quote and a line break is escaped to `a%22  X-Injected: 1`, every
part says `application/octet-stream` (including the overwritten `_type`, which `blobType` filters
again when the part is written), a plain Blob's filename is `blob`, and the body matches the
expected bytes exactly. The `fetch`, `xhr`, `binary` and `encoding` test files stay green.
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.
## D343: the depth scan leaves `<form>` out of the `<p>`-closing set

Why: the scan closes an open `<p>` on any start tag in `CLOSES_P` that is in button scope, but html5ever
ignores a `<form>` start tag while another form is open and no `<template>` is open, without closing the
`<p>` (tree_builder rules.rs). The scan popped the `<p>` and pushed the `form`, so a page of
`<form>` + (`<p>` + spans + `<form><object>`) repeated counted two levels per repetition where the parser
built about 242: 8 001 deep for a page the parser builds 968 000, inside the cap, so the scan answered
and the page was parsed in full and refused only then — the early limit the scan exists for was hidden
behind the model, and the upper bound the module doc and the scan test state was false.

How: `"form"` is out of `CLOSES_P` (the set is `[&str; 38]` now) and the const is `pub` because the depth
scan test walks it; the module doc and the const's comment say why. The scan now keeps the `<p>` open and
counts the `form` over it, over-counting by two per ignored form — the safe direction — and refuses such
a page at `TOO_DEEP` before the parser allocates. `MAX_DEPTH`, `TOO_DEEP`, `IMPLIED` and every refusal
path are unchanged; each of the other 37 names closes a `<p>` unconditionally in rules.rs.

Verify: `depth_scan.rs::an_ignored_nested_form_keeps_the_paragraph_open` was RED first — the big page
answered 320 where the parser builds 9 681 (and 50 against a built 244 on the small one) — and GREEN
after, asserting `TOO_DEEP` and `scan + IMPLIED >= built`. `every_closes_p_name_is_an_upper_bound` walks
all 38 names in that page shape and was RED for `form` (50 vs 244) and GREEN for every name after. The
rest of `depth_scan.rs` stays green. `scripts/gate.sh` prints `GATE ok` and
`scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.
## D344: `document.write` inserts at the running script, or at the end of `body` outside one

Why: an inline `<script>document.write('<p>…</p>')</script>` threw a TypeError and lost the rest of
the script, because `document` had no `write`/`writeln` (KNOWN_ISSUES listed it as absent).

How: `write`/`writeln` stringify every argument into one string (`writeln` ends it with a newline) and
insert the markup through the detached `innerHTML` setter's parse — the same 16 KiB cap, node and depth
budgets, and `RangeError` past the cap. While a script is running and its element is in the document,
the markup goes right after that element in its parent (the slot the parser would have filled), else it
is appended to `body`; a write never opens the document, so it appends. A `<script>` in the markup is
rebuilt with `createElement` and moved in instead of being inserted as parsed, so it runs through the
added-script queue like one the page appends and counts against MAX_ADDED_SCRIPTS.

Verify: `crates/meow-js/tests/document_write.rs` was RED first (the five `write` tests: `document.write`
was not a function) and GREEN after: a write after the running script leaves the `<p>` as its next
sibling and a later script reads it by id, a timer's write lands in `body`, a written `<script>` sets a
global on the next tick, a 16 KiB + 1 write throws `RangeError` and the page continues, and 300 written
scripts stop at the added-script cap (256 ran, the refusal is reported, the page continues);
`writeln_adds_the_newline_after_the_markup` covers the newline `writeln` adds after the markup.
`scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`. Date: 2026-12-17.
## D345: a revalidated copy is judged by the form-action of the URL it came from

Why: `document_start` returned a cached hit on a 304 without re-running the route's policy. A stale
entry can hold bytes fetched through a redirect: a page whose `form-action 'self'` submits a GET
form to `/a` revalidated `/a` with a 304 and was served a cross-origin landing page that had been
filed under `/a`, although the form never fetched that landing target. The fresh path already
judged every hop, so the revalidated path was the gap.

How: `document_start` builds its route with the submitting document's `form-policy` tuple (policy
and document URL, the pair the signature already carries) and passes that same route to
`send_start`; when the live response is a 304 with a revalidated key, it now calls
`cached_copy_refusal(&hit, route)` before `fetched_from_hit`, so the stored bytes are judged at the
URL they came from. A 304 without a cached entry still takes the old retry/live path, and an
allowed cached copy is served as before. No cap, timeout or trust rule changes; the cached copy
remains bounded by the body limit, and the refusal is the same form refusal the shell shows.

Verify: `crates/meow-shell/tests/csp.rs::a_get_form_does_not_serve_a_revalidated_copy_from_a_refused_redirect`
loads `/a` once (302 to a second origin), seeds the stale copy under `/a` with the landing bytes,
then submits a GET form to `/a` with `form-action 'self'`; the conditional request gets 304 and the
page is refused instead of served. The existing `csp` form-action and revalidation tests stay
green; `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.
Date: 2026-12-17.
## D346: the DOM interface objects a bundle reads `.prototype` of exist

Why: GitHub issue 8 lists YouTube's polyfill bundle dying on `cannot read property 'prototype' of
undefined`, and the prelude exported only `Node`, `Element`, `Text`, `HTMLElement` and two tag
interfaces. `EventTarget`, `Document`, `Window`, `CharacterData`, `Comment` and the per-tag
interfaces (`HTMLInputElement`, `HTMLAnchorElement`, …) were undefined, so a script that patches one
or tests `instanceof` against one threw and lost the rest of its run. `new EventTarget()`, the
emitter libraries subclass, threw the same way.

How: `EventTarget` is a class whose prototype carries the shared listener table, and `Node` extends
it, so `EventTarget.prototype.addEventListener` is the one every node calls; a standalone emitter has
no parent and dispatches to itself alone. `CharacterData` sits between `Node` and `Text`/`Comment`
and holds `data`/`nodeValue`. `wrap` picks an element's class from a constant tag table of empty
`HTMLElement` subclasses (audio and video under `HTMLMediaElement`), so every member still lives on
`HTMLElement` and only the chain changes; a custom element still gets its own class over it. The
document gets `HTMLDocument.prototype` (on `Document`, on `EventTarget`, not `Node`: the document is
a plain object with no node id, and `Node`'s getters would call the natives without one) and the
global gets `Window.prototype`. Every new constructor throws `TypeError`, as `HTMLElement`'s
tokenless path already did, so no page can forge a node handle. Nothing reaches a native that did not
before, and no cap, budget or trust rule moved. `div` stays a plain `HTMLElement` because
`tests/interfaces.rs` pins its prototype. This was not run against YouTube itself (the host was not
reachable from the machine it was written on), so whether issue 8's polyfill lines get further is
not proven.

Verify: three tests in `crates/meow-js/tests/interfaces.rs` were RED first and GREEN after:
`event_target_is_the_root_of_the_chain_and_a_standalone_emitter` (a patched
`EventTarget.prototype.addEventListener` sees an element's listener, `new EventTarget()` and a
subclass dispatch), `the_document_window_and_character_data_interfaces_exist` and
`an_element_is_wrapped_in_its_tags_interface` (`instanceof` per tag, `new Image()`, a prototype
member reaching only its tag, a custom element keeping its class, the constructors refused).

## D347: `document.createEvent` builds the interface its name picks, with the legacy `init*` calls

Why: `createEvent` returned a plain `Event` whatever it was asked for. YouTube's spf.js (GitHub
issue 8, "spf.js:10: Error: not a function") fires its navigation events with
`document.createEvent("CustomEvent")` followed by `initCustomEvent(...)`; the plain event had no
such member, so the call threw and the script stopped. Older click simulators do the same with
`createEvent("MouseEvents")` and `initMouseEvent`.

How: the prelude maps the lowercased name through the DOM's legacy table to the interface it
already has (`Event`, `CustomEvent`, `MouseEvent`, `KeyboardEvent`, `FocusEvent`, `MessageEvent`,
`StorageEvent`) and a new `UIEvent` (`view`, `detail`, now the parent of the mouse, keyboard and
focus events), and builds it uninitialized: empty type, not bubbling, not cancelable. A name outside
the table throws a `NotSupportedError` `DOMException`, as browsers do, so a touch-support probe
that calls `createEvent("TouchEvent")` reads the throw as "no touch". `CustomEvent` gains
`initCustomEvent(type, bubbles, cancelable, detail)`, `UIEvent` `initUIEvent`, and `MouseEvent`
the positional `initMouseEvent`. `initKeyboardEvent` is left out: its argument list differs
between engines. An `init*` call during a dispatch still re-initializes the event (the spec
ignores it); no page found depends on that. Not checked against YouTube itself: the host is
unreachable from the machine this was built on; the spf.js line was read from the published
spf 2.4.0 build.

Verify: `crates/meow-js/tests/create_event.rs` fails before and passes after: a
`createEvent("CustomEvent")` event inits, bubbles and reaches a listener with its `detail`; each
table name gives its interface and `TouchEvent` throws `NotSupportedError`; `initMouseEvent` and
`initUIEvent` set every argument. `compat_interfaces.rs`'s `createEvent('Event')` check stays
green. Date: 2026-12-18.

## D348: event dispatch runs the capture, target and bubble phases

Why: every listener was a bubble listener. `addEventListener(type, f, true)` ran after the target's
own listeners instead of before, so a framework that delegates from the root with capture
listeners (React attaches both kinds at its container) saw events in the wrong order, and a
capture listener on a form never heard a `focus` from one of its fields, because `focus` does not
bubble and the walk stopped at the target. `eventPhase` was never set, `composedPath()` did not
exist, the same function added for capture and for bubble was one listener, `passive` and
`signal` were ignored, and a listener removed by an earlier one in the same dispatch still ran.

How: `walk(ev, path, bubbles)` in the prelude runs the capture listeners from the outermost entry
down to the target's parent, then the target's listeners (capture first), then, when the event
bubbles, the bubbling listeners back out; `stopPropagation` stops between nodes and
`stopImmediatePropagation` between listeners, as before. `dispatchEvent` builds the path from the
target's ancestors and adds the window once the walk reaches the document; a shell event that does
not bubble arrives with its target alone, so its ancestors come from the tree for the capture
phase. A listener's identity is (type, function, capture); `passive` makes `preventDefault` a no-op
for that call; an aborted `signal` removes the listener (and an already aborted one adds nothing);
a removed listener is flagged so a dispatch under way skips it. `eventPhase` and the four phase
constants are on `Event` and every event, and `composedPath()` returns the path during dispatch and
`[]` after. Callers that hand `walk` an explicit list of targets (the lifecycle events at
`[document, window]`) keep the old behaviour: each entry still hears the event.

Verify: `crates/meow-js/tests/event_phases.rs` fails before and passes after: the nine-step capture,
target and bubble order through window, document and three elements; capture on a non-bubbling
event's ancestor; capture as part of a listener's identity; `stopPropagation` in a capture
listener keeping the event from the target; `passive`, `signal` and removal during dispatch. The
other meow-js and meow-shell event tests stay green. Date: 2026-12-18.

## D349: the address bar and find prompt edit at a caret

Why: the title-bar entry could only type and delete at its end, so fixing one letter in the middle of
a long URL meant deleting back to it and typing the rest again (docs/ALPHA.md "Missing for daily use",
item 4). Every other text field a user meets moves a caret with the arrows, Home and End.

How: `UrlEntry` keeps a `caret` byte offset, read through `UrlEntry::at`, which clamps it to the text
and to a character boundary, so a stored value can never split a character. Typing and paste insert at
it (still capped at `MAX_ENTRY_BYTES`, the cut now taken from the inserted text), Backspace deletes
before it and Delete after it, Ctrl+Backspace deletes the word before it. While editing, Left/Right,
Ctrl+Left/Right (a word is a run of alphanumerics, so `/ . : - ? & =` separate words), Home and End
are `Action::Move(Caret)`; outside editing they stay the page's, as before. A move from an all-selected
entry collapses it to its start (Left, Ctrl+Left, Home) or end. `UrlEntry::shown` is the one place the
title text comes from: `[text]` while selected, `text_` with the caret at the end (the format the
existing tests pin), `│` at the caret otherwise; the find prompt now uses it too. Delete used to act as
Backspace; it now deletes forward. No click-to-focus and no Shift selection: the entry lives in the
window title, and a drawn field belongs to the browser-chrome work.

Verify: `crates/meow-shell/tests/address_caret.rs` (key mapping in and out of editing, insertion in the
middle with the title, Backspace/Delete at both ends, word steps across a URL, selection collapse and a
two-byte character as one step) failed before and passes; `address_paste`, `address_suggest`,
`address_accept`, `navigation`, `text_editing` and `help_page` stay green, and the help page lists the
new keys. Date: 2026-12-18.

## D350: find selects the match it moves to, and Enter steps from that match

Why: Ctrl+F scrolled to a match without marking it, so on a page with several matches in view a person
could not tell which one the count meant (docs/ALPHA.md "Missing for daily use", item 8). Stepping by
scroll alone also meant two matches on one line, or on a page too short to scroll, never cycled: every
Enter landed on the same match, and a match on the page's first line was skipped by the first Enter.

How: `find::select_match` makes the match the document's text selection, which blitz-dom already
paints and Ctrl+C already copies, so no new drawing code is needed. A selection counts bytes into the
inline root's layout text (white space collapsed, inline boxes as one character), while a match counts
into its text node, so the match is mapped: the root's text nodes, in layout order and without nested
inline roots, are found in turn in the layout text, and the match's start and end follow its node's
collapsed text. When the layout text does not hold the node's text (a script changed the tree since the
last layout, or a `text-transform` changed its length), nothing is selected rather than wrong text. The
walk uses the document's own lookups, so a freed id ends it instead of panicking. `find::find_after`
is the step the window plays: after a match it takes the next in document order and wraps, and the
first Enter of a search takes the first match at or below the viewport top. The shell keeps the needle
and index of the last step and uses it only while the prompt still shows that search's status, so an
edit or a new Ctrl+F starts over. `find_step` keeps its scroll-only choice for the existing suites. A
miss clears the selection; Esc leaves the last match selected.

Verify: `crates/meow-shell/tests/find_highlight.rs` (the match is selected with the page's case, three
matches on one line cycle 1, 2, 3, 1, collapsed white space and a second paragraph, a non-ASCII match,
a miss clears the selection) failed before and passes; `find_step`, `find_scroll`, `find_case`,
`find_cap`, `selection` and the find unit tests stay green. Date: 2026-12-18.

## D351: a page's external scripts can be fetched off its thread before they run

Why: since D327 the window paints a page before its scripts run, but the run itself still fetched
every external script on the window thread (`collect`, six at a time). On `bbc.com/news` that is
several seconds after the first frame in which the window takes no key, no scroll and no Esc
(docs/ALPHA.md "Missing for daily use", item 1). The fetch has to be able to start, and finish, without
the page's thread waiting on it before the shell can run the scripts only once their bytes are here.

How: the fetch phase of `collect` is now `ScriptFetch`: the same workers (at most six at once), the
same limits (`MAX_EXTERNAL_SCRIPTS`, `MAX_EXTERNAL_BYTES`, the batch deadline read on the page's
thread), the same fill-in naming the limit that stopped a script, and the same landing order for
`async` scripts, but on detached threads with a shared slot table instead of a scope. `collect` starts
one and waits for it, so `run_scripts` without a prefetch behaves as before. `Js::prefetch_scripts`
starts one and keeps it in the engine, returning at once; its `wake` callback fires when the last
worker ends, and `Js::scripts_fetched` says so. `run_scripts` uses the prefetched bodies when the
page's planned `(src, integrity)` list is still the same, waiting for any still in flight, and
otherwise drops the prefetch and fetches as before. Dropping a fetch (the page went first) stops its
workers taking new scripts; a fetch in flight ends on its own timeout, as before. No cap, deadline or
policy changes, and nothing in the shell calls the prefetch yet.

Verify: `crates/meow-js/tests/prefetch.rs` (a prefetch of three scripts held 400 ms returns in under
250 ms, wakes once, runs nothing, and the run then takes under 300 ms with no second request; a run
started before the bodies land waits and fetches once; a page with no external script has nothing to
wait for) failed before and passes; `script_fetch` and `prepared` stay green, and the rest of meow-js
passes but for the timing-dependent `events.rs` interval test, which fails the same on staging here.

## D352: the window waits for a page's script bytes off its thread

Why: a page painted before its scripts (F019), but the turn that ran them still fetched every
external script on the window thread, so the window froze, keys and all, for as long as the slowest
script took to arrive, up to the page budget.

How: `PageDoc::prefetch_scripts` starts the engine's prefetch (D351) for a page whose scripts are
due, with a wake that posts to the event loop, and returns at once; `PageDoc::scripts_ready` is true
when nothing is due or every fetch it started has ended. `run_due_scripts` starts the prefetch for
the window's page and for each parked tab, and runs a page's scripts only once it is ready; the wake
brings the loop back to run them. A page with no external script is ready at once, and the run then
takes the prefetched bodies with no second request. Run order, caps and budgets are unchanged.

Verify: `crates/meow-shell/tests/script_prefetch.rs` (a page holding a 400 ms script returns from the
prefetch in under 250 ms, is not ready until the script lands, wakes once, and the run then labels
it with the script's title in under 300 ms and one request; an inline-only page is ready at once and
stays ready once run) failed before and passes; the rest of meow-shell passes but for the loopback
and GPU tests that fail the same on staging here.
Date: 2026-12-18.

## D353: moving many children out of one parent takes one pass

Why: every `innerHTML` parse ends with blitz-html moving the whole fragment from a temporary root
to the element, and the vendored blitz-dom took each moved child out of its old parent with its own
scan of that parent's list. One call of n siblings cost n²: 8 000 `<b></b>` took 1.2 s in a debug
build, inside one native call the script budget cannot interrupt (J2).

How: `add_children_to_parent` in `vendor/blitz-dom/src/mutator.rs` records each child's old parent,
and `detach_from_old_parents` takes the children leaving one parent out of its list in a single
pass. The restyle for the removals is asked at the lowest and highest index they left from instead
of once per child, which hints the same later siblings and edge children. No cap or budget changes;
`vendor/blitz-dom/VENDORED.md` records the change.

Verify: `crates/meow-shell/tests/inner_html_scale.rs` (8x the siblings took 50x as long before and
now under 20x, about 8x; a reconstructing `<p><b><i><u>` fragment stays in proportion; the moved
children keep their order, parent and ids) failed before and passes. In a debug build 8 000 siblings
now parse in 60 ms, and 8 000 reconstructing paragraphs (112 000 nodes) in 0.4 s, down from 1.6 s.

## D354: a wheel scroll fires the page's `scroll` event

Why: the shell fired `scroll` for its own scrolls (keys, Home/End, a script's `scrollTo`, a restored
offset), but a wheel is handled by blitz-dom inside blitz-shell, so a page scrolled by the wheel never
heard it: a lazy loader or sticky header that listens for `scroll` did nothing for a wheel.

How: `PageDoc` keeps the offset its last `scroll` event reported. A wheel event goes straight to the
event driver (it can submit nothing) and is followed by `PageDoc::report_scroll`, which fires one
`scroll` at the document and window when the viewport now differs from that offset. The window also
calls it after each redraw, for a fling blitz-dom animates between frames, and asks for another frame
when it fired. The shell's own scrolls record the offset they report, so nothing is reported twice.
A wheel's own `wheel` event is still not dispatched to the page.

Verify: `crates/meow-shell/tests/wheel_scroll.rs` (a wheel down fires one `scroll` with the new
`scrollY`, and a second step a second; a wheel up at the top fires nothing; a key scroll after a wheel
is its own event and is not reported again; a viewport move the shell did not make is reported once)
failed before and passes; the rest of meow-shell passes but for the loopback and GPU tests that fail
the same on staging here.
Date: 2026-12-18.


## D355: a file input sends the empty file a browser sends, and a file entry is a real part

Why: `form_data` skipped `<input type=file>` and `encode_form` dropped every non-text entry, so a
form with an optional upload field (a profile form with an avatar) reached the server without the
field. Many servers reject that body outright: the field is expected even when empty, and every
browser sends it.

How: a named, enabled file input now contributes `EntryValue::EmptyFile`, HTML's "no selected
files" entry, since no file can be chosen yet (the picker stays off, D162). In multipart that is a
part with `filename=""`, `Content-Type: application/octet-stream` and an empty body; a
`File(path)` entry is a part with the path's last component as `filename` and the file's bytes,
never the directory. The urlencoded, `text/plain` and GET encodings carry a file entry as its file
name, empty for `EmptyFile` (HTML "converting an entry list to a name-value pairs list"). The
multipart body is now built as bytes, so a binary file is sent unchanged. The filename goes through
the same quote and line-break escaping as a part's name.

Verify: `crates/meow-shell/tests/file_fields.rs` is RED on the old code (all three tests): a
multipart page form sends the empty file part in tree order, urlencoded and `text/plain` send
`avatar=` and skip a disabled or unnamed file input, and a `File` entry sends its name and its
non-UTF-8 bytes. `post_forms.rs::encode_form_makes_urlencoded_and_multipart_bodies` now checks
that the empty file part is present instead of absent (approved change of that test).

## D356: `element.style` answers `in`, lists its property names and indexes its declarations

Why: issue 8 (YouTube) loads the web-animations polyfill. It decides prefixed names with
`"transform" in document.documentElement.style`, and wraps an animated element's style in an object
whose accessors are built from `for (p in document.documentElement.style)`. The style proxy had no
`has`, `ownKeys` or descriptor trap, so `in` was false for every property and `for…in` listed the
proxy target's own `id` and `cur`. After an animation, the wrapper forwarded only those two names, and
a page's `el.style.display = "none"` set a plain field on the wrapper, never reaching the element.
`length`, `[i]` and `item(i)` read as property names and returned `""`.

How: the proxy keeps a fixed set of standard property names (camelCase, shorthands and longhands, no
vendor prefixes) and the declaration's own members. `has` answers for both and for an index below
`length`; `ownKeys` lists the indices of the current declarations and the property names, and
`getOwnPropertyDescriptor` reports them as enumerable data, so `for…in` and `Object.keys` see them and
not the target's fields. `length`, `[i]` and `item(i)` read the declarations in order (`item` past the
end is `""`, an index past the end is `undefined`); `parentRule` is `null`; `cssFloat` maps to `float`.
Ceiling: declarations read from the `style` attribute keep any `!important` text in the value and
report an empty priority. A property outside the list still reads and writes, but `in` is false for it.
A declared priority is remembered and reads back (`getPropertyPriority`, `cssText`), but Blitz applies
every inline declaration as Normal, so a stylesheet's `!important` rule still beats the page's inline
`!important`; teaching `setStyle` to carry the importance is a blitz-dom change, not a prelude one.

Verify: `crates/meow-js/tests/style_declaration.rs` is RED on the old prelude (all four tests): `in`
answers, `for…in` lists the names without `id`/`cur`, the declarations are indexed, and a wrapper
built from the listing (the polyfill's pattern) forwards a later `display = "none"` so the element
lays out with no height. Run against web-animations-js 2.3.2 (the published package YouTube's copy is
built from; YouTube itself is not reachable from the build machine), an animated element's style keeps
taking the page's writes afterwards.

## D357: a loading bar painted over the top of the page

Why: a navigation runs on a worker (D94) and only the window title said a page was loading, which a
title bar hidden by the desktop or a full-screen window does not show. ALPHA listed the loading
state as logic-only.

How: blitz-shell gives the document the whole window surface, so the shell owns no strip of its
own. `meow_shell::chrome::ChromeRenderer` wraps `VelloWindowRenderer`, forwards every renderer call,
and in `render` paints the page and then `paint_chrome` in the same scene: while
`ChromeState::loading_since` is set, a 3 CSS px blue rectangle from the left edge, scaled by the
window's scale factor, whose width is `bar_fraction` of the window (a tenth at once, easing toward
95%, never full). `Shell::sync_loading_bar` runs each `about_to_wait`: it sets the state from the
pending load (the active tab's only; a background tab's load draws nothing, as it leaves the title
alone), asks for a redraw when the state changes, and while loading asks for one every 50 ms,
merged into the loop's wait deadline, so an idle window still sleeps. The Ctrl+Shift+S screenshot
paints the document alone and never shows the bar. kurbo and peniko are pinned at the versions
anyrender already uses (Cargo.lock adds no package).

Verify: `crates/meow-shell/tests/chrome.rs`: nothing is drawn when idle; a loading state fills one
rectangle from (0, 0), `BAR_HEIGHT` times the scale tall and `bar_fraction` of the width; the
fraction is above zero, never shrinks and stays below one; and `ChromeRenderer` around a recording
renderer forwards the size, draws the page first and the bar after it only while loading. The bar
has not been looked at on a real screen: this machine has no GPU, so the look of the bar and the
50 ms repaint are unchecked by eye.
Date: 2026-12-18.

## D358: a drawn tab strip over the top of the page, with click-to-switch

Why: tabs existed (D24) but only the window title and a stderr line showed them, so a user could
not see the other tabs or pick one with the mouse. ALPHA listed "no tab strip".

How: the strip is painted by the renderer wrapper of D357, whose `Shell::sync_loading_bar` is now
`Shell::sync_chrome`: each turn it copies `Tabs::labels` and the active index into
`ChromeRenderer::tabs` and asks for a repaint when they change. `chrome::paint_frame` paints, with
two tabs or more, a 22 CSS px grey band across the top, one slot per tab sharing the width evenly
and never wider than 220 CSS px, the active slot white and the others light grey, and each title
shaped with parley in the page's own font collection (generic sans-serif, 12 px), clipped to its
slot; the loading bar then sits just under the strip. With one tab nothing is drawn, so a single
window looks as before. A left press whose position is inside the strip is the shell's
(`strip_press`, `chrome::tab_at`): on another tab's slot it switches as Ctrl+Tab does, and the press
and its release never reach the page. The strip covers the page's top 22 px instead of moving the
page down: shrinking the document's viewport and shifting every pointer event is the larger change,
and it cannot be checked on this machine.

Verify: `crates/meow-shell/tests/tab_strip.rs`: one tab draws nothing and takes no click; slots run
left to right without overlap, capped in width and inside a narrow window; a click in each slot
names that tab, below the strip or past the last slot none; the strip paints its band, both slots in
different colours, glyphs for both titles and one clip per title; the loading bar sits under it. The
D357 tests stay green. Not looked at on a real screen: this machine has no GPU.

## D359: `resize` fires at the window when the viewport's CSS size changes

Why: `innerWidth`/`innerHeight` already read the live viewport, but nothing told a page it had changed,
so a page that lays itself out from a `resize` listener (carousels, sticky headers, chart widgets, a
menu that collapses below a width) kept the layout of the size it was opened at. KNOWN_ISSUES listed
"no `resize`".

How: `PageDoc` keeps the viewport's size in CSS pixels (`window_size` over `scale_f64`, the same
numbers `innerWidth`/`innerHeight` answer) as the page last heard it. Each `PageDoc::tick`, before the
page's timers run, compares it with the current viewport; when it differs, `Js::resized` dispatches one
`resize` event at the window (not bubbling, not cancelable; listeners and `window.onresize`). The first
tick only records the size, so a page hears no resize for the size it was built with, and a drag or a
zoom that changed the size several times between ticks is one event, the way browsers fold resizes into
a frame. A zoom changes the CSS size and so fires it; a scale-factor change that leaves the CSS size
alone does not. Only the active tab ticks, so a background tab hears the change when it is shown. The
event costs one host call under the ordinary page budget; no new loop, cap or trust rule.

Verify: `crates/meow-shell/tests/resize_event.rs`: the build size fires nothing; a new window size
fires one `resize` at the window with the new `innerWidth`/`innerHeight`, not bubbling and not
cancelable, and a tick with no change fires nothing; two changes between ticks are one event, and a
return to the first size is a change; a zoom to 2 fires with half the size; `window.onresize` is
called.

## D360: the hover events reach page listeners

Why: Blitz already works out which element is under the pointer and fires `mouseover`,
`mouseout`, `mouseenter` and `mouseleave` when that changes, but the shell's JS handler dropped
them, so a page's hover menu or tooltip never opened. `mousemove` stays out: it fires on every
pointer move, while these fire once per element crossed.

How: `describe` in `crates/meow-shell/src/page.rs` maps the four Blitz events to their DOM names
with the same mouse init as `click` (coordinates, button, modifier keys). Blitz decides which
elements get each event and whether it bubbles (`mouseenter`/`mouseleave` do not), and the
prelude's `run` already honours that flag. `relatedTarget` is not set. No cap, timeout or trust
rule changes.

Verify: `crates/meow-shell/tests/mouse_over.rs` moves a synthetic pointer onto one element, then
another: `mouseover` reaches the element and bubbles to the document with a numeric `clientX`,
`mouseenter` does not bubble, moving across fires `mouseout` before `mouseover`, and a second move
inside the same element fires nothing. All four failed before the change. `scripts/gate.sh`
prints `GATE ok`.

## D361: `el.style` reads follow a write to the `style` attribute

Why: the style object parses the `style` attribute on its first read and keeps that copy, adding
its own writes to it. A later `setAttribute('style', …)`, `removeAttribute('style')` or
`toggleAttribute('style')` makes Blitz parse the attribute afresh, so the page showed the new
declarations while `el.style.color` and `cssText` kept answering with the old ones. Scripts that
reset an element's look through the attribute and then read it back (show/hide helpers, animation
libraries) got stale values.

How: the style object's state is kept on the element as a hidden `_styleState`, and the three
attribute methods drop its remembered copy when the attribute named is `style`, so the next read
parses the attribute again. Writes through `style` still go to the style natives only and not
into the attribute, which keeps them clear of the `style-src-attr` scrub as before; copying them
into the attribute would put them in that scrub's path, so it is left out. No cap, timeout or
trust rule changes.

Verify: `crates/meow-js/tests/style_attribute_reads.rs` reads `style.color`, then writes,
removes or toggles the attribute and reads again, and writes a property after an attribute write
and reads both back. All four failed before the change. `scripts/gate.sh` prints `GATE ok`.

## D362: `window.open` opens a background tab, only from the user's press

Why: `window.open` was missing, so a page's "open in new window" button, a share popup or a
sign-in helper threw a TypeError and stopped its script. A `target=_blank` link already opens a
background tab, so the same path serves a script's open. Left unchecked, an open on load or from a
timer is how pages flood tabs, so it is held to the user's own press, as browsers' popup blockers do.

How: `Js::dispatch` marks a user activation while it delivers a click, double click, mouse press or
release, key press or release, or the submit they cause; the new `openTab` native takes that mark
(so one press opens one tab) and requests the navigation with the script mark and a new-tab mark,
which `LinkNav` turns into `NavRequest::new_tab`. Script navigations still cannot save downloads.
The prelude's `window.open` sends `_self`, `_top` and `_parent` to the ordinary navigation, any
other target to `openTab`, opens nothing for an empty URL, and answers `null` for a new tab, since
no handle to the other page exists. No cap, timeout or trust rule changes; the URL cap on requests
still applies.

Verify: `crates/meow-shell/tests/window_open.rs`: a click listener's open queues one new-tab request
for the resolved URL and gets `null`; an open at load and one from a timer the click set queue
nothing; three opens in one click queue one tab; `_self` navigates in place. All five failed before
the change. `scripts/gate.sh` prints `GATE ok`.

## D363: a fetched body's bytes reach the page

Why: the fetch thread decoded every response to text before the page saw it, and `Response` had no
`arrayBuffer()`, so a page that loads a font, an image or any binary file through `fetch` threw a
TypeError, and `response.blob()` held replacement characters where the bytes were not text. An
`XMLHttpRequest` ignored `responseType`, so `json`, `arraybuffer` and `blob` requests got a string.

How: the fetch thread still decodes the body (the `Content-Type` charset, else a BOM or a `<meta>`,
else UTF-8, as for a page), and now also keeps the raw bytes when that text does not hold them
exactly — not UTF-8, a BOM, or bytes UTF-8 rejects. The poller hands those bytes over as an
`ArrayBuffer` beside the text. `Response.arrayBuffer()` returns a copy of them, or the text encoded as
UTF-8 when none were kept, since that is the same bytes; `blob()` builds from the bytes the same way,
and `clone()` carries them. A text body is therefore never held twice; a binary one is held as its
bytes and its decoded text. The XHR reads `arraybuffer` and `blob` through those methods and parses
`json` (`null` when it does not parse). No cap, timeout or trust rule changes: the 32 MiB body limit
and `Blob`'s 1 MiB cap stand.

Verify: `crates/meow-js/tests/binary_responses.rs`: `arrayBuffer()` returns six bytes that are not
UTF-8 exactly; `text()` on a Latin-1 body still reads `café`; a clone reads bytes while the original
reads text; XHR `arraybuffer`, `json` and `blob` answer in their shapes. The four tests of new
behaviour failed before the change (the Latin-1 one guards the text path); the `fetch` and `xhr`
tests stay green. `scripts/gate.sh` prints `GATE ok`.
Date: 2026-12-18.

## D364: element geometry reads the last layout

Why: `getBoundingClientRect` and `getClientRects` did not exist, so a page that measured an element
threw a `TypeError` and lost the rest of its run; `offsetWidth`/`offsetHeight` answered 0 forever,
and `offsetLeft`, `offsetTop`, `offsetParent`, `clientWidth`, `clientHeight`, `scrollWidth` and
`scrollHeight` were undefined. Sliders, sticky headers, lazy loaders and menus that place
themselves all read these.

How: a new native `geometry(node id)` beside `computedStyle` returns one list from the last layout:
the border box in the viewport (the box's own location, then `absolute_position` up through the
containing blocks, minus the viewport scroll), blitz-dom's `offset_top_left`, `client_width`/
`client_height` and `scroll_width`/`scroll_height`, and the offset parent's handle. A non-atomic
inline unions its line fragments from `inline_fragment_boxes`, placed from its inline root. When no
positioned ancestor qualifies, the offset parent falls back to `body` (CSSOM View's rule; blitz-dom
walks containing blocks, which skips `body` for an absolutely placed box), except for the root,
`body` itself and a fixed box. The list is empty, and every value reads 0 with a `null` offset
parent, before the first style pass (the same check `computedStyle` makes), for a node outside the
document, and when the element or an ancestor is unstyled or `display: none`. The prelude adds
`DOMRect`/`DOMRectReadOnly` (exported on the window), `getBoundingClientRect`, `getClientRects` (one
rect per element rather than one per line), and the getters; the root element's client size is the
viewport's (`innerWidth`/`innerHeight`), which is how a page measures the window. There is no
forced layout before a read: after a DOM change a script reads the previous frame's box, the same
lag `getComputedStyle` has. No cap, budget or trust rule moved: the native refuses a stale handle
as `getAttr` does, reads only, and the script deadline still bounds a loop of reads.

Verify: `crates/meow-shell/tests/element_geometry.rs` was RED first (the page's script threw on
`getBoundingClientRect`, so `#out` stayed empty) and GREEN after, eight tests:
`a_laid_out_box_reports_its_border_box`, `offset_and_client_sizes_follow_the_box_model`,
`a_block_in_the_flow_sits_below_its_margin`, `a_detached_element_has_no_box`,
`before_the_first_frame_the_box_is_zero`, `a_positioned_parent_is_the_offset_parent`,
`an_inline_element_reports_its_line_fragments` and
`the_root_client_size_is_the_viewport_and_a_hidden_element_has_no_box`.
`crates/meow-js/tests/compat_interfaces.rs` still reads `offsetWidth` as 0 on a page with no style
pass.
Date: 2026-12-18.

## D365: a press fires `pointerdown` and `pointerup` before the mouse events

Why: a page heard a press only as `mousedown`, `mouseup` and `click`. Menu, button and drag
libraries listen for `pointerdown` instead (a dropdown that opens on `pointerdown` never opened),
and `PointerEvent` was undefined, so a page that built one or tested `instanceof` against it threw.

How: the shell's event handler dispatches a `pointerdown` before the page's `mousedown`, and a
`pointerup` before its `mouseup`, at the same chain with the mouse's own fields plus the one mouse
pointer (`pointerId` 1, `pointerType` `"mouse"`, `isPrimary`, half pressure while down). When the
page cancels the `pointerdown`, the press's `mousedown` and `mouseup` are held back, as Pointer
Events requires; a thread-local flag set by the `pointerdown` and taken by the `pointerup` carries
that across the press. Only the page's compatibility events are skipped: Blitz's own handling of
the press, and the `click` it builds, go on. The prelude adds a constructible `PointerEvent`
(extending `MouseEvent`, exported on the window), and native events are now built as their
interface: pointer events as `PointerEvent`, presses and clicks as `MouseEvent`, the rest as
`Event`, with the same members as before. No `pointermove` (one call per pointer move, the same
reason `mousemove` is left out), pointer capture or touch pointers. No cap, budget or trust rule
moved: each press is two more dispatches through the existing path and its script deadline.

Verify: `crates/meow-shell/tests/pointer_events.rs` was RED first (no pointer events in the log,
`PointerEvent` undefined) and GREEN after: `a_press_fires_pointer_events_before_the_mouse_events`,
`a_pointer_event_is_a_mouse_pointer_that_bubbles`,
`a_cancelled_pointerdown_holds_back_the_mouse_events_but_not_the_click`,
`the_next_press_fires_the_mouse_events_again` and `a_page_can_build_a_pointer_event`.
`crates/meow-shell/tests/js_events.rs` stays green.
Date: 2026-12-18.

## D366: an `Intl` in the prelude that formats in US English

Why: QuickJS has no `Intl`, so `new Intl.NumberFormat(...)`, `Intl.DateTimeFormat` and the rest
threw a `ReferenceError` that ended the page's script, and storefronts, dashboards and news sites
format every price, date and count with them. `(1234.5).toLocaleString()` gave `1234.5` with no
grouping, and `localeCompare` compared code points, so `"a".localeCompare("B")` was 1.

How: one block at the end of `prelude.js`, no native. `NumberFormat` handles the decimal, percent
and currency styles (a fixed symbol table, the three-letter code with a no-break space otherwise,
zero decimals for yen-like currencies), fraction and significant digits, grouping, sign display and
compact notation; `DateTimeFormat` builds US-English patterns from the field options or
`dateStyle`/`timeStyle`, in UTC, an `Etc/GMT±N` zone or the local clock, with `formatToParts` and a
`resolvedOptions().timeZone`; `PluralRules` has English cardinal and ordinal rules; `Collator`
compares the letters first, then accents, then lowercase before uppercase, with `numeric` digit
runs; `RelativeTimeFormat` and `ListFormat` cover the long, short and `numeric: "auto"` forms. The
constructors answer a call without `new`, and `format`/`compare` are bound getters, so
`arr.sort(collator.compare)` works. `Number`, `BigInt` and `Date`'s `toLocale*String` and
`String.prototype.localeCompare` answer through the same code. Every locale resolves to `en-US`
(`supportedLocalesOf` keeps the English tags asked for), so a German page reads US formats rather
than a script that stopped. No cap, budget or trust rule moved: the code runs inside the script's
deadline and keeps no state a page can grow.

Verify: `crates/meow-js/tests/intl.rs` was RED first (every test threw `Intl is not defined`) and
GREEN after: `numbers_are_grouped_and_rounded`, `currency_percent_and_compact_styles`,
`dates_format_with_options_and_styles`, `plural_rules_pick_english_categories`,
`sorting_ignores_case_first_and_reads_numbers_when_asked`, `relative_time_and_lists` and
`locales_resolve_to_us_english`. The rest of meow-js, meow-shell, meow-cli and meow-corpus are
unchanged.

## D367: `elementFromPoint` and an element's own scroll offset

Why: `document.elementFromPoint` and `elementsFromPoint` did not exist, so a script that found what
sat under a point (drag and drop, tooltips, "is this element covered?") threw a `TypeError`; an
element's `scrollTop`/`scrollLeft` were undefined and `scrollTo`/`scrollBy` missing, so a chat
window that scrolled itself to the newest message, or a carousel that read its offset, did nothing
or threw.

How: three natives beside `computedStyle`. `pointHit(x, y, all)` asks blitz-dom's
`element_from_point`/`elements_from_point`, its hit test of the last layout at viewport
coordinates, topmost first. `scrollPos(id)` reads the element's `scroll_offset`, and
`scrollElement(id, x, y)` calls blitz-dom's programmatic `scroll_to` with an instant scroll, which
clamps to the box's scroll range, so a box with nothing to scroll stays at zero. Each answers
nothing (null, an empty list, zero, no move) before the first style pass, for a non-finite
coordinate and for an element outside the document; a coordinate is held to the ±1e9 the
window's own scroll already uses. The prelude adds `document.elementFromPoint`,
`elementsFromPoint`, and the element's `scrollTop`/`scrollLeft` getters and setters, `scrollTo`
(both forms, a member left out keeps its offset), `scroll` and `scrollBy`; the document element is
the page's scrolling element, so its offset reads and moves the window's. No `scroll` event fires
for an element's scroll. No cap, budget or trust rule moved: the natives refuse a stale handle as
`getAttr` does, the move changes no node in the tree, and the script deadline bounds a loop.

Verify: `crates/meow-shell/tests/element_from_point.rs` was RED first (the page's script threw, so
`#out` stayed empty) and GREEN after: `element_from_point_finds_the_topmost_element`,
`elements_from_point_lists_topmost_first_down_to_the_root`, `an_element_scrolls_within_its_range`,
`an_element_with_nothing_to_scroll_stays_at_zero` and
`before_the_first_frame_there_is_nothing_to_hit_or_scroll`.

## D368: `visibilitychange`, `pageshow` and `pagehide`

Why: `document.hidden` always answered false, `document.visibilityState` was undefined and no
`visibilitychange` fired, so a page that pauses a video, stops polling or saves a draft when its
tab goes to the background never did, and an analytics script that sends its last beacon on
`pagehide` (the event browsers recommend over `unload`) never sent it. `pageshow`, which some
pages wait on instead of `load`, never fired either.

How: the shell already tells each page's engine when its tab goes on or off screen (D129, for the
idle refill). `PageDoc::set_visible` now notices a change and, through `PageDoc::with_js` like every
other entry point, has the engine run `visibilitychange` at the document, bubbling to the window;
telling a page what it already is runs nothing. The prelude keeps the tab's visibility and a
"leaving" flag, and `document.hidden`/`visibilityState` read both. In the lifecycle, `pageshow`
(`persisted: false`) fires at the window after `load`; on `unload`, `pagehide` fires first, then the
page turns hidden — one `visibilitychange` if it was on screen — and then the `unload` listeners
run, the order the HTML unload steps give. `persisted` is always false: there is no back-forward
cache. No cap, budget or trust rule moved: the listeners run under the page's script budget, and the
shell's after-script checks (queued clicks, the depth and text re-measure) run after them.

Verify: `crates/meow-shell/tests/visibility_events.rs` was RED first (`visibilityState` undefined,
no events) and GREEN after: `a_page_starts_visible_and_shows_after_load`,
`hiding_and_showing_the_tab_fires_visibilitychange`,
`leaving_a_visible_page_hides_it_between_pagehide_and_unload`,
`leaving_a_hidden_page_fires_no_second_visibilitychange` and
`a_visibilitychange_listener_is_checked_after` (a listener that passes the text cap leaves the
refusal page, as the entry points in `js_entry_points.rs` do; that file's header still says
`set_visible` runs no script, and is left as it is). `compat_interfaces.rs` still reads
`document.hidden` as false.

## D369: `document.createRange` and `Range`

Why: `document.createRange` was undefined, so rich-text editors, highlighters, "copy this" buttons
and frameworks that turn markup into nodes with `createContextualFragment` threw a `TypeError` and
lost the rest of their script. `Text.splitText`, which range code and editors call, was missing
too.

How: one block at the end of `prelude.js`, no native. A `Range` keeps two boundary points over the
existing node wrappers; points compare through `compareDocumentPosition` and child indexes, as the
DOM's boundary-point order says, and a bad offset throws `IndexSizeError`. It has the setters,
`selectNode`/`selectNodeContents`, `collapse`, `cloneRange`, `compareBoundaryPoints`,
`comparePoint`/`isPointInRange`/`intersectsNode`, `toString`, `insertNode` (splitting a text node
at the point), `surroundContents`, and `cloneContents`/`deleteContents`/`extractContents`, which
keep the text cut at either end and the nodes wholly inside but copy or remove a partly selected
element in the middle whole rather than splitting it. `createContextualFragment` parses through a
detached element's `innerHTML` into a fragment, so a script in the markup does not run (a browser
runs it once inserted). A range is not live: it does not follow tree changes made after it was set.
Its rects are zero, since it reads no layout. All tree changes go through the existing
budget-checked methods; no cap, budget or trust rule moved.

Verify: `crates/meow-js/tests/range.rs` was RED first (`createRange` undefined) and GREEN after:
`a_range_reads_the_text_between_its_boundaries`,
`a_contextual_fragment_parses_markup_into_nodes`, `delete_extract_and_clone_contents`,
`insert_and_surround` (with `splitText`) and `boundaries_compare_and_reject_bad_offsets`.

## D370: `crypto.subtle.digest`, and the rest of `subtle` as rejecting stubs

Why: `crypto.subtle` was undefined. A single-page app's sign-in hashes its PKCE code verifier with
`crypto.subtle.digest("SHA-256", …)` before it sends the user to the identity provider, and cache
keys and content checks hash the same way, so those flows threw a `TypeError` at the first step.

How: a native `digest(algorithm, bytes)` beside `random` hashes with the SHA family the TLS stack
already carries (`aws-lc-rs`: SHA-1, SHA-256, SHA-384, SHA-512), so no dependency is added. The
prelude's `crypto.subtle.digest` takes the algorithm as a string or `{name}` in any case, takes an
`ArrayBuffer`, a typed array or a `DataView` (just the bytes it views), and resolves to an
`ArrayBuffer`; an unknown algorithm rejects with `NotSupportedError` and data that is not a buffer
with `TypeError`, as a browser's do. The other `subtle` methods exist, so a page's feature test
finds them, and reject with `NotSupportedError`. `crypto.subtle` is an accessor that answers
`undefined` outside a secure context (`window.isSecureContext`), which is where a browser hides it.
No cap, budget or trust rule moved: the bytes cross as one array under the page's memory limit,
and the hash runs inside the script's deadline.

Verify: `crates/meow-shell/tests/subtle_digest.rs` was RED first (`subtle` undefined) and GREEN
after: `digest_hashes_bytes_with_the_sha_family` (the published test vectors for "abc" and the
empty string, and a `DataView` over part of a buffer),
`an_unknown_algorithm_or_a_bad_input_rejects` and `subtle_exists_only_in_a_secure_context`.

## D371: `WebSocket`, on a thread per socket over this workspace's own TLS

Why: `WebSocket` was undefined, so chat, live scores, collaborative editors and dashboards that
update over a socket threw a `ReferenceError` or never connected. Fen chose to add it with a new
library for the protocol.

How: `tungstenite` 0.30.0 does the opening handshake and the framing, with only its `handshake`
feature: the TCP connection, the environment's HTTP `CONNECT` proxy (the one ureq honours) and the
TLS are `meow-net`'s, so a `wss:` socket is verified by the same rustls configuration, trust anchors
and accepted-certificate exceptions as the page's requests. It adds ten packages to the lock file
(`tungstenite`, the `sha1` chain and `data-encoding`), all MIT or Apache-2.0. `meow-net` refuses,
before any byte leaves, a scheme other than `ws`/`wss`, a `ws:` socket from an `https` page, and a
socket from a public page to this machine or the local network — by the host as written and by
every address it resolves to, so a name pointed at 127.0.0.1 is refused too — and upgrades `ws:` to
`wss:` for a host on the HSTS list. The handshake sends `Origin`, the user agent and the page's
subprotocols, and no cookies, so a socket cannot carry the user's session to a site the page does
not belong to. Messages and frames over 1 MiB close the socket with 1009. In `meow-js` each socket
runs on a thread of its own: the page's sends go to it over a channel, and its events come back
over one that holds 64, so a page that stops reading makes the thread wait rather than buffer.
`poll_fetches` hands those events to the page (64 a socket a poll) and `has_pending_fetches` stays
true while a socket is open, so the event loop keeps polling. The `wsOpen` native also checks the
page's `connect-src` (a socket's scheme mapped onto http(s)) and a cap of 16 sockets a page. The
prelude's `WebSocket` throws `SyntaxError` for a bad URL, scheme, fragment or subprotocol list and
`SecurityError` for mixed content, as a browser does; `send` before `open` is `InvalidStateError`,
and `close` checks its code and reason. A failure tells the page only that the connection failed,
never why, so a page cannot probe which hosts and ports answer. When the engine goes away, each
socket's thread sees its channel close, sends a 1001 close and ends.

Verify: `crates/meow-js/tests/websocket.rs` was RED first (`WebSocket` undefined) and GREEN after,
against a loopback server built on the same library:
`a_socket_opens_exchanges_text_and_binary_and_closes` (subprotocol, `Origin`, text, `ArrayBuffer`
messages both ways, a server close with code and reason),
`a_blob_is_the_default_binary_type`, `bad_urls_and_calls_throw_as_a_browser_does`,
`a_refused_connection_fires_error_then_an_unclean_close` and
`a_public_page_cannot_open_a_socket_to_this_machine`; and two unit tests in
`crates/meow-net/src/ws.rs` for the address and target rules. meow-net's 28 failing tests fail the
same way on staging in the environment this was written in.

## D372: JavaScript modules from the page's own origin

Why: `<script type="module">` was skipped as a data block, so a site built since about 2020 —
Vite, Next and most bundlers now ship modules, with a `nomodule` fallback at most — loaded and
then did nothing, and a page's `import()` threw. Fen chose modules as the next piece, as the
biggest step toward ordinary sites working.

How: rquickjs's `loader` feature (it adds `relative-path`, already in the lock file at that
version) gives QuickJS a resolver and a loader for each page. The resolver takes an absolute URL as
written and resolves a `/`, `./` or `../` path against the importing module (against the page for
an `import()` in a classic script); a bare specifier fails, since there are no import maps; and a
module from another origin is refused (a `file:` page reads its own files), because a cross-origin
module needs CORS and this build checks none, the same rule `fetch()` keeps. A module script is
planned with the others: deferred unless `async`, so it runs after the parser's scripts in document
order with the `defer` ones; a cross-origin `src` module is refused before anything is fetched; and
a classic script with `nomodule` no longer runs. Before the scripts run, the static imports of the
page's modules are found by a light scan (not a parse: a string in a comment may be fetched ahead,
and a miss is fetched later) and fetched ahead a level at a time, six at once, under the script
batch deadline. The loader takes a source fetched ahead, or fetches one when QuickJS asks; that
fetch's time moves the running script's deadline on and is left out of the page's budget, since it
is the network's, not the page's. A page loads at most 512 modules and 32 MiB of them. A module runs
through `Module::evaluate` under its URL (an inline one under the page's URL with its own fragment),
so each is strict, has its own scope and is linked once, and a top-level `await` settles with the
jobs it queued before the next script; its error is reported to the page unmuted, as its source is
the page's own origin. A module script the page inserts runs as a module the same way, and a script
element's `type`, `noModule`, `defer` and `async` now reflect their attributes so a loader can set
them. No cap, budget or trust rule moved beyond the module caps named here.

Verify: `crates/meow-js/tests/modules.rs` was RED first (no module ran) and GREEN after:
`a_module_runs_after_the_parser_scripts_in_document_order`,
`imports_load_relative_to_the_importing_module`, `a_module_is_strict_and_keeps_its_own_scope`,
`a_nomodule_script_does_not_run`, `top_level_await_and_dynamic_import`,
`a_failed_or_cross_origin_import_stops_that_module_only` and
`a_module_the_page_adds_runs_as_a_module`; two unit tests in `crates/meow-js/src/modules.rs` cover the
import scan and specifier resolution.
Date: 2026-12-19.

## D373: Cross-origin fetch and XHR, checked by CORS

Why: `fetch()` and XHR refused every other origin, so a page that reads an API on another host (a
CDN, a public JSON service, a sign-in provider's metadata) got `cross-origin fetch not supported yet`
and lost whatever depended on it. Fen chose to allow other origins, checked by CORS.

How: `fetchStart` sends a cross-origin http(s) request to `meow_net::fetch_cors` instead of refusing it.
That call carries the page's `Origin` and no cookies on any hop (a new `Jar::Credentialless` route, a
fresh agent per hop), refuses mixed content, and keeps a public page off this machine and the local
network on every hop, by the host as written or by any address it resolves to
(`site::private_network_refusal`). A request with a header outside the CORS safelist, or a body type
other than form, multipart or plain text, is preflighted with `OPTIONS` (no redirects, a 2xx, the
origin allowed, the method and every header named or `*`), and nothing else is sent when that fails.
The answer is handed back only when `Access-Control-Allow-Origin` is `*` or the page's origin (`*` or
`null` after a redirect to a third origin, which taints the origin), and then with only the safelisted
headers and those `Access-Control-Expose-Headers` names; `Set-Cookie` never. Any cross-origin failure
reaches the page as Fetch's bare `Failed to fetch`, so a page cannot tell a closed port from a refusal
and scan with it; the reason goes to stderr. XHR is built on fetch and gets all of this. A beacon stays
same-origin, since nobody reads its answer. `fetch.rs`'s cross-origin test pinned the old refusal
message; it now expects `Failed to fetch` and still checks that nothing was sent to the closed port.

Verify: `crates/meow-js/tests/cors.rs` (9 tests) was RED first (7 failed on the old refusal, the beacon
test passed) and GREEN after: a simple GET read with `Origin` and no `Cookie`, safelisted and exposed
headers only, a missing allow-origin rejected after the request went, a JSON POST preflighted and then
sent, a refused preflight sending no POST, XHR in both directions, a public page kept off loopback, a
beacon still refused, and a redirect to a third origin needing `*`. `site.rs` gained two unit tests.
meow-js, meow-shell, meow-net, meow-cli and meow-corpus match staging's results. Date: 2026-12-19.

## D374: Dedicated workers on their own thread and runtime

Why: `new Worker(...)` threw `ReferenceError`, so a page that moves parsing, search indexing or a
codec into a background script stopped at that line, and libraries that feature-test `Worker` chose
paths this browser could not run.

How: `workerStart` checks that the script is the page's own origin (a `SecurityError` otherwise, as
a browser throws) and allowed by the page's policy as a script a script adds, then starts a thread
(`meow-js/src/worker.rs`) with a QuickJS runtime of its own: a 32 MiB heap, a 2 s budget per task
and an interrupt that the page's `terminate()` (or the page going away) trips at once, so a busy
loop is stopped, not waited out. The thread fetches the script as the page's own same-origin request
and requires a JavaScript content type. Messages cross both ways as JSON text over bounded queues
(64 waiting, 1 MiB each); the page's queue full throws `QuotaExceededError`, the worker's blocks the
worker. `Js::poll_fetches` hands the page each message as a `MessageEvent` and each uncaught worker
error as an `error` event, and a worker whose thread ended leaves the list, so `has_pending_fetches`
keeps the loop awake only while a worker lives. At most 8 run at once. The worker's global is a small
prelude: `postMessage`, message listeners, `close`, same-origin `importScripts`, timers (at most 1000),
`console`, `location` and `navigator`; a listener or timer that throws is reported and the rest run.

Verify: `crates/meow-js/tests/workers.rs` (6 tests) was RED first (`ReferenceError`) and GREEN after: a
message round trip with no DOM in the worker, timers plus listeners plus `importScripts`, a throwing
and a missing script each firing `error`, a cross-origin URL throwing `SecurityError`, `terminate()`
stopping a busy loop well inside the 2 s budget and `close()` ending a worker from inside, and the
eighth worker as the last one allowed. meow-js and meow-shell match staging's results. Date: 2026-12-19.

## D375: IndexedDB, in memory for the document's run

Why: `indexedDB` was undefined, so any page that keeps a cache, a draft or its app state there
(YouTube's player and most offline-capable apps among them, and every idb-keyval style wrapper)
threw at its first `indexedDB.open` and stopped that path.

How: a block at the end of the prelude. Databases live in a map for the document's life; nothing goes
to disk, which keeps the disk caps and the per-site storage rules out of this change. Keys follow the
spec's order (numbers, dates, strings, binary, arrays) and are copied on the way in; values are copied
with the prelude's own `structuredClone` at the call, so a later change to the caller's object does not
reach the store. A store's records are a sorted array searched by binary search, and an index's
entries are built from the records on each read, so a write or an abort never has to keep an index in
step. Each transaction runs its requests one at a time, each as a microtask after the last one's events,
so a request a promise continuation makes joins the same transaction; it commits from a timer once its
queue is empty (after every microtask), and an abort puts back the record arrays (and for an upgrade,
the version and schema) it began with. `open` runs `upgradeneeded` in a versionchange transaction and
`success` after it commits; an older version is a `VersionError`. Stores support key paths (dotted
and compound), the key generator, `put`/`add`/`get`/`getKey`/`getAll`/`getAllKeys`/`count`/`delete`/
`clear`, indexes (unique and multi-entry) and cursors in all four directions with `continue`,
`advance`, `continuePrimaryKey`, `update` and `delete`.

Verify: `crates/meow-js/tests/indexeddb.rs` (6 tests) was RED first (`indexedDB is not defined`) and
GREEN after: an upgrade then a put read back as a copy, key paths with generated keys, indexes,
a reverse cursor, a key range count and a unique-index `ConstraintError`, an abort that restores what
it changed, requests chained through `await` staying in one transaction, reopening at a higher and a
lower version then deleting, and the key order with a bad key refused. meow-js and meow-shell match
staging's results. Date: 2026-12-19.

## D376: Canvas 2D drawing, into a bitmap that becomes the element's image

Why: `getContext("2d")` answered null (D80: no canvas backend), so charts, games, image editors,
video players' overlays and every library that draws on a canvas showed nothing or took a fallback.
Fen chose to reverse that and draw.

How: the prelude's `CanvasRenderingContext2D` keeps the state (styles, line settings, the transform and
its save/restore stack) and builds paths as flat segment lists in device coordinates, each point put
through the transform of its time, with arcs and ellipses turned into cubic curves of at most a
quarter turn; `Path2D` keeps its points untransformed (SVG path data included, arcs through SVG 2's
centre form) and goes through the transform when used. `meow-js/src/canvas.rs` draws those lists into
one premultiplied tiny-skia bitmap per canvas: fills, strokes (redrawn through the stroke-time
transform, so widths and dashes scale), clips as masks that `save`/`restore` keep, gradients as
shaders, `drawImage` as a pattern over the destination rectangle, and pixel reads and writes with
(de)multiplication. After each call into JS, `Js::enter` copies every bitmap that changed onto its
element through a small vendored blitz-dom method, `set_element_raster_image`, the same image slot a
loaded `<img>` fills, so layout and the painter draw it with no new paint path. The bitmap follows the
element's `width`/`height` (property or attribute): a change gives a fresh bitmap and default state.
tiny-skia (std and simd, as sctk-adwaita already builds it) and png were already in the lock, so no
package is new. Caps: 8,388,608 pixels per canvas, 64 MiB and 256 canvases per page.

Verify: `crates/meow-js/tests/canvas.rs` (10 tests): nine were RED first (`getContext` answered null)
and GREEN after, and the tenth (Path2D, clip and restore) was added with the change. They cover one
context per canvas, rectangles with clear and global alpha, arcs and strokes, transforms with restore,
image data and PNG export, gradients and drawing another canvas, resizing, the pixels arriving as
the element's image, and a canvas past the cap staying usable. `compat_interfaces.rs` still passes
(`typeof getContext("2d")` was "object" for null and stays "object"). meow-js, meow-shell, meow-cli
and meow-corpus match staging's results. Date: 2026-12-19.

## D377: Canvas text through the page's own fonts and text engine

Why: canvas drawing (D376) left `fillText`/`strokeText` as no-ops and `measureText` as a guess, so
chart labels, game scores and every canvas UI with words drew none, and code that sizes boxes from
`measureText` placed them wrongly. Fen chose to keep building on the open canvas PR.

How: the prelude parses the context's `font` shorthand (style and weight words, a size in any CSS
unit or keyword, an optional line height, and the family list) and keeps the old font when the new one
does not parse, as the spec says. `meow-js/src/canvas_text.rs` lays the string out with parley using
the document's own font context (a new vendored blitz-dom accessor, `font_context`), so the page's
system and `@font-face` fonts and their fallback apply exactly as to the page's text; each positioned
glyph's outline is read with skrifa into one tiny-skia path, flipped to y-down, with the baseline
start at the origin. The canvas fills or strokes that path placed at the text's position, moved for
`textAlign` and `textBaseline` and squeezed across for `maxWidth`, under the current transform, with the
style's gradient kept in the page's coordinates. `measureText` answers the layout's width, the fonts'
ascent and descent, and the glyph outlines' real vertical extent. skrifa 0.50 with `std` was already
built for blitz-dom and parley 0.14 for meow-shell, so the lock gains only two names on meow-js.

Verify: `crates/meow-js/tests/canvas_text.rs` (4 tests) was RED first (no ink, the estimate, the bad
font kept) and GREEN after: ink only where the text is, measuring that follows the string and the
font, right and centre alignment with the top baseline, and a stroke, a `maxWidth` squeeze and a bad
`font` ignored. `canvas.rs` still passes. meow-js and meow-shell match staging's results. Date:
2026-12-19.

## D378: IndexedDB saved per site, like localStorage

Why: IndexedDB lived only as long as its page (D375), so a site's cache, drafts and signed-in app
state were gone on every reload and navigation, which is most of what sites use it for. Fen chose to
keep building on the open IndexedDB PR.

How: the prelude reads the site's databases once, the first time a page uses `indexedDB`, and after
each committed readwrite or upgrade transaction (and a `deleteDatabase`) hands the whole set to a new
native as JSON. Values keep their kinds through tagged entries (dates, regular expressions, binary
data and typed arrays, maps, sets, blobs and files, `undefined`, NaN, the infinities, -0, BigInt and
objects reached twice, cycles included); keys go through the same form. `meow-js/src/idb_disk.rs`
keeps the file beside the site's `localStorage` file under `indexeddb/`, with the same name and the
same origin first line, so a collision or a planted file is not another site's data, and writes it
through the same private, atomic `write_atomic`, at most once a second from `Js::tick` and on drop. A
save over the site's 16 MiB or the 64 MiB total (each file counted as at least the storage file
floor) is refused before anything is staged, and the transaction aborts with a `QuotaExceededError`,
so nothing past the quota is kept. An aborted writable transaction saves the restored set, because
another transaction's commit may have saved its changes meanwhile. A site with no databases left has
its file removed.

Verify: `crates/meow-js/tests/indexeddb_disk.rs` (4 tests): the survive and quota tests were RED first
(`none`; the 17 MiB write committed) and GREEN after; the other-site and delete tests passed before
(nothing was saved at all) and pin that a site never reads another's file and a deleted database stays
deleted. `indexeddb.rs` still passes. meow-js and meow-shell match staging's results. Date: 2026-12-19.

## D379: fetch and XHR inside workers, under the page's rules

Why: workers (D374) had no network access, and the most common reason a page starts a worker is to
fetch and parse data off the main thread, so such code stopped at its first `fetch`. Fen chose to keep
building on the open workers PR.

How: the worker gets a `fetchStart` native that applies the page's rules (the worker's own origin,
which a worker shares with its page; `GET` or `POST`; the same header validation and forbidden-header
filter, through the crate's `header_pairs`) and runs `meow_net::fetch_page` on a thread of its own, at
most 16 at once. The worker's loop waits at most 5 ms while a fetch is out and hands each arrived
answer to the worker prelude's `fetchDone`, which settles the promise with a `Response` (status,
headers, url, `text`/`json`). A small `Headers` and an `XMLHttpRequest` built on that `fetch` complete it.

Verify: two tests in `crates/meow-js/tests/workers.rs` were RED first (no answer reached the page) and
GREEN after: a worker's GET with JSON, a POST with a header and body echoed back, and a refused
cross-origin fetch as a `TypeError`; and a worker's XHR. The six earlier worker tests still pass.
meow-js and meow-shell match staging's results. Date: 2026-12-19.

## D380: Canvas patterns and hit testing

Why: after canvas drawing and text (D376, D377), `createPattern` still answered null, so tiled
backgrounds and textured fills took a fallback, and `isPointInPath`/`isPointInStroke` always answered
false, so games and charts could not tell which shape a click landed on. Fen chose to keep building on
the open canvas PRs.

How: a `CanvasPattern` holds its source (another canvas or an `<img>`), its repetition and its own
transform; as a style it reaches the natives as a fourth style kind. The native finds the source's
pixels when the pattern is used (a copy for a canvas, so a canvas may tile itself; nothing for an
image not loaded yet) and the canvas draws it as a tiny-skia pattern shader under the page's transform
and the pattern's own. `no-repeat` pads the bitmap with a transparent pixel and spreads that edge; tiny-
skia has no one-axis repeat, so `repeat-x` and `repeat-y` repeat both ways (a named gap). Hit testing
renders the path, or its stroke under the stroke-time transform, into a one-pixel mask at the point's
pixel centre, without anti-aliasing, and answers whether that pixel is covered; the point is in the
canvas's own coordinates and a Path2D goes through the transform, as the spec says.

Verify: two tests in `crates/meow-js/tests/canvas.rs` were RED first (`createPattern` answered null;
every hit answered false) and GREEN after: repeat, no-repeat, a pattern transform and a bad repetition
refused; and a transformed path with nonzero and even-odd rules, a Path2D, and a stroke. The other
canvas tests still pass. meow-js and meow-shell match staging's results. Date: 2026-12-19.

## D381: Canvas shadows

Why: `shadowColor`, `shadowBlur` and the shadow offsets were kept as state and drawn as nothing, so
charts, buttons and cards drawn on a canvas lost their depth, and code that draws a glow with a
blurred shadow drew nothing at all. Fen chose to keep building on the open canvas PRs.

How: the context tells the native its shadow before a drawing whenever it changed (and a fresh
bitmap starts with none). When the shadow is visible (a colour with alpha and a blur or an offset, as
the spec says), each fill, stroke, text and image draws first into a layer of its own with no clip;
that layer's coverage is blurred with three box passes of a radius close to the spec's Gaussian of
half the blur (capped at 200), filled with the shadow's colour, and laid onto the canvas at the offset
in device pixels under the clip, then the drawing itself follows. `clearRect` casts none.

Verify: one test in `crates/meow-js/tests/canvas.rs` was RED first (no shadow pixels) and GREEN after:
a hard offset shadow beside its shape, a blurred shadow fading out past the edge, and a transparent
shadow casting nothing. The other canvas and canvas text tests still pass. meow-js and meow-shell
match staging's results. Date: 2026-12-19.

## D382: One branch for the open work (D347 to D381)

Why: thirty-five pull requests were open against staging at once, and nearly every pair of them
touched the same lines of `docs/ALPHA.md`, `docs/KNOWN_ISSUES.md`, `docs/USER_GUIDE.md`,
`crates/meow-js/src/lib.rs` or the prelude, so merging them one by one meant a conflict at almost
every step. Fen chose to merge them all into one branch and review that.

How: each branch was merged in its PR order onto staging. Where two branches added beside each
other (a field, a native, a prelude class, a known issue) both were kept; where two rewrote one
sentence of a document, the new sentence says what both branches made true. Two places needed more
than that: the cross-origin module refusal (D372) moved into a shared `refused_module` check that the
script prefetch (D351, D352) also uses, so a module from another origin is neither prefetched nor run;
and the stale "no `IndexedDB`" notes now point at D375 and D378. DECISIONS keeps every entry, in order.

Verify: the workspace builds, clippy and rustfmt are clean, and the gate's docs, seam, tmpdir,
bounded and decref checks pass. meow-js (one failing test), meow-shell (the same 21), meow-net (the
same 28, all needing network this machine lacks) and meow-cli with meow-corpus (all pass) match
staging's results test for test. A new test in `crates/meow-js/tests/modules.rs` pins the moved
refusal: a module script from another origin fails with its reason and the page's own module still runs.
Date: 2026-12-19.

## D383: Pointer moves reach the page as `pointermove` and `mousemove`

Why: a page heard nothing while the pointer moved, only when it crossed into another element
(D360). Drag handles, sliders, colour pickers, drawing apps, carousels you can swipe with the mouse
and effects that follow the pointer all listen for `mousemove` or `pointermove`, so none of them
moved. D360 left moves out because a pointer can report a thousand of them a second, each a call into
the page's script. Fen asked to keep building after the combined branch (D382).

How: Blitz already dispatches each pointer move as `PointerMove` and then its compatibility
`MouseMove`; the shell's event handler now passes both to the page, `pointermove` as a `PointerEvent`
for the one mouse pointer (id 1, primary, `buttons` and a pressure of 0.5 while a button is held) and
`mousemove` as a `MouseEvent`. The page hears at most one move each 16 ms on the window's clock (one a
frame at 60 Hz), the rate browsers coalesce moves to: a move closer than that to the last one heard
is dropped, `pointermove` and `mousemove` alike, and the next move, `mouseup` or `click` carries the
newer position. A clock that went backwards (a new window clock) restarts the count. As Pointer Events
asks, a cancelled `pointerdown` holds back `mousemove` until the press's `pointerup`. The hover and
move events (`mouseover` to `mouseleave`, `mousemove`) are now built as `MouseEvent` objects rather
than plain events with the same fields.

Verify: `crates/meow-shell/tests/mouse_move.rs` (4 tests) was RED first (no move reached the page)
and GREEN after: a move's `pointermove`, `mousemove` and its bubble to the document, in that order;
four moves 0, 5, 10 and 20 ms apart heard as two; a page with no move listener taking 200 moves without
an error; and `mousemove` held back after a cancelled `pointerdown` (that test fails with the hold-back
removed). `mouse_over.rs` and `pointer_events.rs` still pass. One existing test was changed, with a
reason: `xhr_reads_another_origin_that_allows_it` in `crates/meow-js/tests/cors.rs` (D373) wrote both
requests' outcomes into one element, so when the refused request's error landed before the allowed
one's `load`, the `load` overwrote it and the test failed under a loaded machine; each outcome now has
its own element and the same two outcomes are asserted. meow-js and meow-shell match staging.
Date: 2026-12-19.

## D384: A wheel turn reaches the page as a `wheel` event it can cancel

Why: the page heard a wheel only as the `scroll` it caused (D354), after the fact. Maps zoom on the
wheel, carousels and full-page scrollers move one slide per turn, and editors and canvases take the
wheel for themselves; all of them listen for `wheel` and most cancel it so the page stays still. None
of that worked. Fen asked to keep building.

How: blitz-dom already dispatches a `Wheel` event at the element under the pointer, through the shell's
handler, before its default action scrolls; the handler now passes it to the page as `wheel`, and a
cancelled one is reported as prevented, so blitz-dom only tracks the gesture and scrolls nothing. The
prelude builds it as a `WheelEvent` (a `MouseEvent` with `deltaX`, `deltaY`, `deltaZ`, `deltaMode` and
the `DOM_DELTA_*` constants, also constructible by a script). Deltas are in pixels (`deltaMode` 0, as
Chromium reports), a line counted as the 20 px blitz-dom scrolls by, with the DOM's sign: a turn
toward the user, which scrolls down, has a positive `deltaY`. Listeners are not made passive by
default on the window, document and body as Chromium does, so a listener that cancels works wherever
it is added.

Verify: `crates/meow-shell/tests/wheel_event.rs` (4 tests) was RED first (no `wheel` reached the page)
and GREEN after: a turn down is a `WheelEvent` and `MouseEvent` with a positive `deltaY` at the
element under the pointer, bubbling to the window, and the page still scrolls; a cancelled turn
leaves the page at the top; a pixel delta keeps its pixels; and a script can build a `WheelEvent`.
`wheel_scroll.rs` still passes. Date: 2026-12-19.

## D385: Shift selects part of the address bar's text

Why: the address bar (and find) could move a caret (D349) and select everything (Ctrl+A), but not a
part, so replacing a path's last segment or a search's last word meant deleting it one character or
word at a time. Shift+Home then typing, or Shift+Ctrl+Left then typing, are the everyday edits of any
text field. Fen asked to keep building.

How: `UrlEntry` keeps an `anchor` beside its caret; Shift with the arrow keys, Ctrl+arrows, Home or
End (`Action::Select`) moves the caret and leaves the anchor where the selection started, and the
selection is the text between them (none once they meet again). From an all-selected entry the
selection starts as the whole text anchored at its start, so Shift+Left shrinks it from the end. Typing,
a paste, Backspace, Delete and Ctrl+Backspace replace just the selection, and a plain move collapses it
to the side it goes (Left to its start, Right to its end), as text fields do. The title shows the
selected part in brackets, as it already showed an all-selected entry. The help page lists the key.

Verify: `crates/meow-shell/tests/address_select.rs` (7 tests) was RED first (no `Select` action, no
`select_to`) and GREEN after: the keys map to `Select` while editing, Shift+Left then typing replaces
the selected characters, Shift+Home then Backspace clears up to the caret, Delete removes only the
selection and a selection shrinks back to nothing, a plain move collapses it, Shift from an
all-selected entry shrinks it, and a paste replaces it. The caret, paste, accept and suggestion tests
and the help-page test still pass. Date: 2026-12-19.

## D386: Copy and cut from the address bar

Why: with part of the address selected (D385), or all of it after Ctrl+L, Ctrl+C did nothing, so
copying the page's address to send to someone meant leaving the browser for it. Fen asked to keep
building.

How: while the address bar or find is open, Ctrl+C and Ctrl+Insert (`Action::Copy`) take its
selection, and Ctrl+X and Shift+Delete (`Action::Cut`) take it out with `UrlEntry::cut`; nothing
selected copies nothing and leaves the clipboard alone. The key handler has no event loop, so it
leaves the text in `copy_wanted`, and `window_event` writes it to the clipboard right after, as plain
text, with the same winit call blitz-shell makes for a page's copy. The help page lists the keys.

Verify: `crates/meow-shell/tests/address_copy.rs` (4 tests) was RED first (no `Copy` or `Cut` action,
no `cut`) and GREEN after: the four keys map to copy and cut while editing and plain Delete still
deletes forward, an all-selected address copies whole and a cut empties it, a cut takes only a Shift
selection, and a cut with nothing selected changes nothing. The clipboard write needs a window and is
not tested headless. One existing test changed, with a reason: `select_all_and_copy_keys_map_to_actions`
in `crates/meow-shell/tests/navigation.rs` pinned Ctrl+C while editing as swallowed. That key never reached
the page while editing, so nothing a page relies on changes; the test now expects `Copy` there and still
pins Ctrl+C on a page as the page's. Date: 2026-12-19.
## D387: a `storage` listener polls at most twice a second, and only a file that may have changed

Why: the review of 42d2998, the merge that brought cross-tab `storage` events (D340), rejected it:
a page with a `storage` listener read and parsed the whole origin file on every clean tick, and a
page busy with timers or animation frames ticks hundreds of times a second, so one listener could
read a store of up to 5 MiB that often. The fix was started but never committed, and the rejection
holds `main` back. Fen asked for it to be fixed.

How: `Storage::poll` now takes the tick's time and looks at the file at most once each
`STORAGE_POLL_GAP` (500 ms). Before reading, it compares the file's size and modification time with
those of its last read, and skips the read when both are unchanged and the file had already stood
still for `STORAGE_SETTLED` (3 s) when it was read, so a write on a file system that keeps times to the
second still moves the time and is not missed; a fresher file is read again each poll. A listening
page with no timer of its own now asks the event loop to wake for its next poll
(`Js::next_storage_poll`, part of `PageDoc::next_timer`), so another tab's write reaches an idle
page within half a second instead of at the user's next key or click. A store holding a write not
yet flushed asks for no wake-up: its poll cannot run until the flush lands, and a deadline then is in
the past, so the loop would wake, tick, skip the poll and get the same deadline back, spinning the
window thread until the flush (for ever when the flush keeps failing; review of PR #50). Everything else in D340 is
unchanged: the diff, the events, a tab's own writes never firing on it.

Verify: in `crates/meow-shell/tests/storage_tabs.rs`, `a_busy_listening_page_polls_at_most_twice_a_second`
was RED first (100 ticks within 400 ms read the file 100 times) and GREEN after (one read, the change
still delivered, the next read after the gap); `an_unchanged_file_is_not_read_again` was RED first
(four more ticks a second apart read a settled, unchanged file four more times) and GREEN after, and
another tab's write is still read and delivered; `an_idle_listening_page_asks_to_wake_for_its_next_poll`
was RED without the wake (no deadline at all) and GREEN with it. `a_dirty_listening_store_does_not_ask_to_wake_at_once`
was RED on the PR (a deadline of now while dirty) and GREEN with the dirty check. The ten existing storage tests pass unchanged. Date: 2026-12-19.
## D388: a WebSocket's unsent data is capped at 16 MiB

Why: the owner's review of the WebSocket PR (D371) found that `wsSend` queued every message into an
unbounded channel for the socket thread. A page that loops `ws.send()` while the server reads slowly
grows that queue without end, and it lives outside the script heap's 64 MiB limit, so one page could
push the whole machine into swap.

How: before queueing, `wsSend` checks the bytes already sent and not yet written (`bufferedAmount`)
against `socket::MAX_BUFFERED`, 16 MiB. A send that would pass it is not queued; the socket is taken
out of the page's list, so its thread sees the page gone, closes and ends, and the prelude marks the
socket closing and reports an error and an unclean close (1006) on a later turn, as the spec asks
when a send buffer is full. Each message is still capped at 1 MiB, so the queue holds at most 16 MiB
for that socket, and 16 sockets a page bound the page's total.

Verify: `sends_past_the_buffer_cap_fail_the_socket_instead_of_queueing` in
`crates/meow-js/tests/websocket.rs` was RED first (a server that never reads, 40 sends of 1 MiB all
queued, `bufferedAmount` past 16 MiB, the socket still open) and GREEN after (the sends stop short of
40, `bufferedAmount` never passes 16 MiB, the socket is closing, then `error` and `close` 1006). The
other WebSocket tests still pass. Date: 2026-12-19.
## D389: a huge log line is cut before it is escaped

Why: `a_throwing_interval_cannot_keep_unbounded_error_strings` in `crates/meow-js/tests/events.rs`
failed on a slower machine, 3 runs in 10 on staging and every run on the combined branch there. Its
interval throws a 1 MiB string on each of 200 ticks, and each throw took about 40 ms in a debug
build: the error went to stderr and into the kept errors, and both paths escaped the whole megabyte
([`sanitize`]) before cutting it to 4 KiB. 200 throws spent the page's 5 s of script time, so a tick
was interrupted, and whether that interrupt landed among the 64 kept errors depended on the
machine's speed. The cost was the engine's, not the test's: any page that throws large values paid it.

How: `log_text` escapes only the head that can show. Escaping never shortens text, so the first
4 KiB of the escaped line come from at most that many bytes of the original; one byte more is kept,
so a longer line still comes out cut and marked exactly as before. `write_line` and `push_error`
both go through it. A 1 MiB throw now costs about 4 ms, and the test runs in about 1.4 s instead of
8.5 s.

Verify: `a_huge_error_is_cut_before_it_is_escaped` in `crates/meow-js/tests/events.rs` was RED first
(ten throws escaped 20,972,020 bytes, through a new `#[doc(hidden)] sanitized_bytes` seam) and GREEN
after (at most 16 KiB a throw, the ten errors still cut and marked). The unit test
`log_text_matches_escaping_the_whole_line_then_cutting` checks the new path against escaping the
whole line then cutting, for lines at and around the cap with an escape, a multi-byte character, a
bidi override or two escapes on each side of the cut. The throwing-interval test passes unchanged,
in about 1.4 s. Date: 2026-12-19.

## D390: socket threads are counted while they live, and a socket's memory is bounded both ways

Why: the review of PR #34 and of D388's send cap found three ways a page still grew memory or
threads outside every cap. A write the server never took timed out, the error was dropped, and the
frame stayed in tungstenite's write buffer (unbounded by default), while the counted queue let the
page send again. A socket the page failed or dropped left its list at once but its thread drained the
whole queue first, a blocked write at a time, so a page could fail and reopen sockets (or reload
itself) and hold hundreds of threads and their queued data. And only the active tab ticks, so a
background tab's sockets each kept up to 64 incoming messages of 1 MiB.

How: a failed write fails the socket (error, then close 1006). The page's sends go through a shared
queue; dropping the `Socket` marks it gone and empties the queue at once, and the thread ends at its
next turn. Every socket thread holds a slot of a browser-wide count, `MAX_LIVE_SOCKETS` (64, four
pages' worth), from before it starts until it ends, so a thread still waiting on the network after
its page let go of it is counted; past the count a new socket is refused like any other. A thread
stops reading while the page has not taken `MAX_INBOX` (4 MiB) of what it handed over, so the server
waits on TCP instead.

Verify: in `crates/meow-js/tests/websocket.rs`, `a_send_the_server_never_takes_fails_the_socket` was
RED first (never closed) and `unread_messages_stop_the_socket_reading_after_a_few_mib` was RED first
(the server pushed 74 MiB at a page that read none of it); `crates/meow-js/tests/websocket_threads.rs`
`socket_threads_of_pages_that_went_away_still_count` was RED first (a fifth page opened all 16 sockets
while 64 threads of gone pages waited on handshakes). All three GREEN after; the six existing socket
tests unchanged. Date: 2026-12-19.

## D391: worker and worker-fetch threads are counted while they live

Why: the review of PRs #37 and #42. `workerStart` counted the handles a page listed, and
`terminate()` drops the handle at once, but a worker thread waiting on its script's load (up to the
30 s network timeout) runs on; `new Worker(url).terminate()` in a loop grew threads without bound.
A worker's `fetch()` threads are not cancelled when the worker ends either, so terminating and
respawning workers piled up fetch threads, each holding up to a 32 MiB body.

How: the socket threads' rule (D390), through one helper, `LiveSlot`: every worker thread holds a
slot of a browser-wide count, `MAX_LIVE_WORKERS` (16, two pages' worth), and every worker fetch
thread one of `MAX_LIVE_WORKER_FETCHES` (32), from before the thread starts until it ends. Past the
count `new Worker` throws and a worker's `fetch()` rejects, as past the per-page and per-worker caps.

Verify: `crates/meow-js/tests/worker_threads.rs`
`worker_and_worker_fetch_threads_count_until_they_end`: step 1 (five workers in turn, each terminated
after starting 16 fetches of a URL that never answers) was RED first (no fetch refused), step 2 (40
workers whose script never arrives, each terminated at once) RED first (all 40 started); both GREEN
after. The worker tests in `workers.rs` pass unchanged. Date: 2026-12-19.

## D392: the clips a canvas's `save()` keeps are capped in bytes

Why: the review of the canvas PRs (#39, #43, #44). `save()` clones the current clip, a mask the
canvas's own size in bytes (8 MiB at the 8M-pixel cap), and a canvas may save 1024 times, outside
`MAX_CANVAS_BYTES`: one page could make its saved states hold about 8 GiB.

How: `Canvases` counts the bytes its saved clips hold, over every canvas of the page, and caps them
at `MAX_SAVED_CLIP_BYTES` (64 MiB, the bitmaps' own cap). Past it a state is saved without its clip,
so the matching `restore()` draws unclipped: wrong pixels for a page that saves that much, never more
memory. `restore()`, a canvas reset and dropping every clip give the bytes back.

Verify: `crates/meow-js/tests/canvas.rs` `saved_clips_are_capped_in_bytes` (100 saves of a 1 MiB clip)
was RED first (100 MiB held, counted from the masks themselves) and GREEN after (at most 64 MiB); the
13 other canvas tests pass unchanged. Date: 2026-12-19.

## D393: a module load waits only within the page's budgets

Why: the review of PR #35. The module loader fetched an import the prefetch had not brought (and
every `import()`) synchronously on the window thread, and moved the script's deadline on by the time
it took, leaving it out of the page's budget: a server that never answers held the window for the
30 s network timeout per import, up to 512 modules. The static-import prefetch joined its scoped
threads, so it waited past its 15 s deadline for whichever fetch was still out.

How: the loader fetches on a thread of its own and the window thread waits for it no later than the
running script's deadline; the wait is the script's time, charged like the rest of it, and a fetch
still out then fails that import (its thread ends within the network timeout). The prefetch's threads
are detached and the window stops waiting at its deadline, now `PAGE_BUDGET` (5 s) instead of the
network batch's 15 s, since it runs on the window thread; what it did not bring falls to the loader.
Shortcut: the prefetch still waits on the window thread; it can move off it as the classic scripts'
did (`prefetch_scripts`) if that wait shows on real sites.

Verify: in `crates/meow-js/tests/modules.rs`,
`a_dynamic_import_from_a_server_that_never_answers_is_held_to_the_script_budget` and
`a_static_import_from_a_server_that_never_answers_does_not_hold_the_page` were RED first (the page's
thread waited 31 s on one import) and GREEN after; the eight existing module tests and the budget
tests pass unchanged. Date: 2026-12-19.

## D394: a `--frames N` run ends once the page's owed scripts have run

Why: since D352 a page's scripts run only once their bytes have arrived off the window thread, so a
`--frames 2` run could paint its two frames and exit before a held script ran; the page's scripted
visit was then never recorded, and `a_held_load_time_script_does_not_hold_the_first_frame`
(`crates/meow-shell/tests/window_path.rs`, on staging since F019) failed on PR #15's branch and on
everything stacked on it (history.tsv missing), while it passes on staging.

How: a `--frames` run that reaches N while the window's page still has scripts due stops counting
frames and ends at the first turn on which none are due, right after `run_due_scripts`. An
interactive run (no `--frames`) is unchanged. The scripts' fetch ends within the batch deadline, so
the wait is bounded as the run was before D352.

Verify: that test failed on window-script-prefetch, combined and the stack's tip, and
passes after (10 runs of 10); the rest of `window_path.rs` and `script_prefetch.rs` pass. Date:
2026-12-19.

## D395: module fetch threads are counted browser-wide, and a spent budget starts none

Why: the review of 83469c1. Since the loader fetches a missed import on a thread of its own and
waits only within the script's budget (a module load waits only within the page's budgets), an
`import()` asked for once the budget was spent still started a thread that waited for nothing: a page
importing in a loop from a server that never answers left up to 512 threads per load, each alive up
to the network timeout, and a page that reloads itself added more each time.

How: the loader returns an error without starting a thread when the script's budget is spent, and
every module fetch thread (the loader's and the prefetch's) holds a slot of a browser-wide count of
16 while it lives. With no slot the loader fails the import and the prefetch starts no more threads
(what it does not bring falls to the loader).

Verify: `crates/meow-js/tests/module_threads.rs` (three loads of a page importing 40 modules from a
server that never answers leave at most 16 module threads) failed first with 127 and passes after;
`modules.rs` and `budgets.rs` pass unchanged. Date: 2026-12-19.

## D396: putImageData checks the image data's size, and image reads and writes touch only the bitmap

Why: the review of 83469c1. `ImageData`'s width and height are plain properties a page can rewrite,
and `putImageData` passed them to a native that looped over the claimed width × height in Rust,
which the script interrupt cannot stop (about 4.3e9 × 4.3e9 iterations from a forged size). Far-off
coordinates (1e300) saturated to `i64::MAX` and overflowed `x + col`, a panic in a debug build.

How: the `canvasWrite` native throws a `RangeError` unless width × height is under the canvas pixel
cap and matches the data's length; `Canvases::read` and `write` loop only over the part of the
rectangle that lies on the bitmap (`inside`), so their cost is bounded by the canvas and the sums
cannot overflow.

Verify: in `crates/meow-js/tests/canvas.rs`, `put_image_data_with_a_forged_size_is_refused_at_once`
(ran past the script budget, about 40 s) and
`image_data_at_far_off_coordinates_reads_and_writes_nothing` (panicked: attempt to add with
overflow) failed first and pass after; the rest of `canvas.rs` passes. Date: 2026-12-19.

## D397: imports are held to the page's script sources, and a file: page's imports to its folder

Why: the review of 83469c1. A module import asked only about the origin, so a same-origin path the
page's `script-src` leaves out still loaded; and a `file:` page could `import()` any file on the disk.

How: every import (prefetched or not) asks `ScriptPolicy::allows_module_import`: a policy with a
nonce or `'strict-dynamic'` admits the graph of a root it admitted (CSP3, the graph inherits the
nonce), any other is matched by URL. A `file:` page imports only from its own folder and below; a
page that imports `../shared.js` from disk is now refused. Classic `<script src>` is unchanged.

Verify: `imports_are_held_to_the_pages_script_src` and `a_file_page_imports_only_from_its_own_folder`
(`crates/meow-js/tests/modules.rs`) failed first and pass after. Date: 2026-12-19.

## D398: a worker is held to the page's connect-src, and drained a batch per poll

Why: the review of 83469c1. A worker's `fetch()`/XHR never asked the page's `connect-src`, and the
page drained each worker's channel until it was empty, which a worker posting as fast as it can
refills.

How: the worker takes the page's policy when it starts and `start_fetch` asks `allows_connect`;
`poll_workers` takes at most `EVENTS_PER_POLL` (64) events a worker a poll, as sockets do.

Verify: `a_worker_fetch_is_held_to_the_pages_connect_src` failed first;
`a_flooding_worker_is_drained_a_batch_per_poll` only proves every message still arrives (it passed
before too: the unbounded drain is a race with the worker, not shown by a test). Date: 2026-12-19.

## D399: a held key's repeats are not user activations

Why: the review of 83469c1. Each auto-repeated `keydown` let `window.open` open another tab.

How: `Js::dispatch` gives no activation to an event whose `repeat` is true.

Verify: `a_held_key_opens_one_tab_not_one_per_repeat` (`crates/meow-shell/tests/window_open.rs`)
opened 6 tabs before and opens 1 after. Date: 2026-12-19.

## D400: a public page's cross-origin connection is judged on the address it uses

Why: the review of 83469c1. `private_network_refusal` resolved the name, then ureq resolved it
again for the connection: a name that answered a public address first and a local one second (DNS
rebinding) reached this machine.

How: a public page's cross-origin hops and preflights use an agent whose resolver refuses local
addresses; what it returns is what gets connected to. The environment's HTTP proxy is let through
(with a proxy, the proxy resolves the target, and nothing here can judge that address).

Verify: `a_public_pages_cross_origin_agent_connects_to_no_local_address` (`meow-net`) connected to
loopback before and is refused after. A live rebinding name was not tried. Date: 2026-12-19.

The review's last item, shadow cost, needed no change: every canvas native asks the deadline before
it runs, so a loop of shadowed draws ends at the script budget
(`a_loop_of_shadowed_draws_ends_at_the_script_budget`).

## D401: every request a public page makes is judged on the address it connects to

Why: D400 covered a public page's cross-origin requests and preflights only. Its own-site requests
(a script, an image, its `fetch()`, a worker's fetch, a form POST) and its cross-site sub-resources
went through the shared agent or a fresh plain one, so a page whose name later answered 127.0.0.1 or
a local-network address (DNS rebinding) could still reach this machine, and a public page's `<img>`
could name `http://127.0.0.1:port/` outright.

How: every agent this crate builds resolves through `PublicResolver`. A cross-origin agent refuses a
local address always, as before; every other agent refuses one only while its thread is making a
request for a public document, which the redirect loop marks around each hop (`PublicOnly`). ureq's
blocking client resolves on the thread that makes the request, so the mark is seen by the resolver
of exactly that hop. The shared agent stays the one agent with the cookie jar, and a `localhost` the
user types, a `file:` page or a page on this machine still connect as before. The environment's HTTP
proxy is let through as in D400. WebSocket already dialled through the same check (`connect_tcp`).

Not covered: a GET form is a top-level navigation, like a link, and stays unjudged; a connection
the shared agent already holds open to a name is reused without a new lookup, so only a new
connection is judged.

Changed test: `a_third_party_resource_is_cached_per_top_level_site` used `http://a.test` and
`http://b.test` as the two sites, public pages loading from 127.0.0.1, which this refuses. It now
uses 127.0.0.2 and 127.0.0.3, two local sites, and still checks one copy per top-level site.

Verify: `a_public_pages_own_host_request_connects_to_no_local_address` (a name that answers
127.0.0.1 through a test-only resolver hook) and
`a_public_pages_cross_site_sub_resource_connects_to_no_local_address` connected before and are
refused after, run with no proxy in the environment; `a_local_page_still_reaches_local_addresses`
passes both ways. A live rebinding name was not tried. Date: 2026-12-19.

## D402: a file: page's imports are judged where the files really are

Why: the review of 9c0fe06. D397 kept a `file:` page's imports to its folder by comparing the URL
paths as written, so a symlink inside the folder that points outside it was let through, and a page
at the disk's root had the whole disk as its folder. A refused `../` import also said the file was
"another origin", which is not what happened.

How: `modules::in_folder` resolves the page's folder and the file with `canonicalize` before the
folder check, so a symlink is judged by where it leads. A page whose folder is the root may import
only the root's own files, never one in a folder under it. A path that cannot be resolved (a file
that is not there) is judged as written and then fails to load on its own. `modules::refusal` gives
each refusal its own words: "outside the page's folder" for a `file:` import, the cross-origin
words otherwise, and both the import resolver and an added module script use it.

Verify: `a_file_page_cannot_import_through_a_symlink_out_of_its_folder`,
`a_file_page_at_the_disk_root_imports_nothing_below_the_root` and
`an_import_out_of_a_file_pages_folder_says_so` (`crates/meow-js/tests/modules.rs`) failed before
and pass after; `a_root_page_imports_only_the_roots_own_files` checks the root rule on the URLs
alone. Date: 2026-12-19.

## D403: a test proves a poll takes at most a batch of a worker's messages

Why: the review of 9c0fe06. D398 bounded `poll_workers` to `socket::EVENTS_PER_POLL` messages per
worker and poll, but no test failed with the bound taken out: a real worker's queue holds as many
messages as one batch, so only a worker refilling it during the drain shows the difference, and that
is a race no test can win every time.

How: a `#[doc(hidden)]` seam, `Js::queue_worker_messages`, adds a worker with no thread whose outbox
already holds the messages, as a worker that outran the page leaves it. The page has no `Worker`
object for it, so the messages go nowhere. No runtime path calls it.

Verify: `one_poll_takes_at_most_a_batch_of_a_workers_waiting_messages`
(`crates/meow-js/tests/workers.rs`) sees 64, 64, 64 and 8 messages over four polls of 200 waiting;
with the bound replaced by an unbounded loop it saw 200, 0, 0, 0 and failed. Date: 2026-12-19.

## D404: the throwing-interval test holds the error log's limits, not the machine's speed

Why: `a_throwing_interval_cannot_keep_unbounded_error_strings` failed 3 of 10 runs on staging on
2026-12-19 with "interrupted (script budget exceeded)". Each tick builds a 1 MiB string: measured
here, that alone costs about 9 ms a tick in a debug build (QuickJS's `repeat`), and the throw and its
cut log line about 4 ms more, against 12 µs for a short throw. So the timer ticks are not slower than
the engine's error path makes them; the test's own string is the cost, and 200 ticks spent about
2.5 s of the 5 s page budget here and all of it on a loaded machine.

How: the test runs under `with_page_budget` of 600 s, the seam meant for this, and also checks that
the page threw more than 64 times, so the cap on kept errors is what held the count. Its other
checks (at most 64 errors kept, each at most 4096 bytes and cut) are unchanged.

Changed test: the one above, for the reason given. Verify: 10 green runs in a row, each about 2.5 s.
Date: 2026-12-19.

## D405: only a form-action refusal keeps the page on screen

Why: the review of a queued fix. `nav.rs` turned every `LoadError::Refused` of a GET form that had
a policy into the silent "page stays" refusal, whether or not the policy refused anything. Today only
`form-action` raises that variant, so nothing else was swallowed yet, but any later refusal of a
policied form's load would have been: the guard named the presence of a policy, not its verdict.

How: the shell keeps the page only when `form_action_refused` finds the page's `form-action` refuses
the URL that was refused; anything else is the error page an unpolicied form gets. The pre-cache
`form-action` check in meow-net now raises `NetError::Refused`, as the hop loop and the cached-copy
check already did, so a refused action loaded through the navigator is recorded as refused (nothing
sent, the page stays) instead of a "file could not be read" error page.

Verify: `only_the_form_action_refusal_keeps_the_page` (`meow-shell` lib) failed on the old guard and
passes; in `tests/csp.rs`, `a_policied_get_forms_redirect_loop_names_the_redirects` (an allowed
action redirecting to itself lands a failed page naming too many redirects) and
`a_get_form_its_form_action_refuses_still_sends_nothing` (failed before the meow-net change: it
landed a failed page) pass, and the existing GET and POST redirect tests stay green. Date: 2026-12-19.

## D406: a Request object, and fetch() takes one

Why: the review of a queued fix. There was no `Request` global, so `fetch(new Request(url))` threw,
and a page that built a Request to pass around (most fetch wrappers do) requested `[object Object]`
or never ran.

How: `class Request` in the prelude, next to `Headers` and `Response`. It takes a string, a URL or a
Request, and an init. `url` is resolved against `location.href` as `fetch()` resolves its own;
`method` is uppercased; `headers` is a `Headers`; it keeps `body`, `signal`, `credentials`, `mode`
and `redirect`. A GET or HEAD with a body is a `TypeError`. Its body is held as given, not as a
stream: `text()`, `json()` and `arrayBuffer()` use it up once, and `clone()` throws after that.
`fetch(request, init)` sends what the Request describes, with `init` overriding what it names, and
uses the Request's body up.

Verify: four tests in `crates/meow-js/tests/fetch.rs`, all failing before and passing after: a POST
with a header and a body built as a Request reaches the loopback server as described; a Request
made from another copies it with the overrides (and `fetch`'s own init overrides its headers); the
GET and HEAD body errors; and `clone()` before and after the body is read. Date: 2026-12-19.

## D407: a magic number behind whitespace does not sniff as an image

Why: the review of a queued fix. `payload_head`'s raw branch skips a `data:` URL's leading
whitespace so a long run of it cannot push an SVG out of the sniff's fixed window, but it skipped it
for the binary signatures too: `data:, BM…` and `data:,%20%89PNG…` sniffed as images although their
decoded bytes start with a space, which no image decoder takes.

How: after skipping leading whitespace the raw branch puts one space in front of the window. A
binary signature must stand at byte 0, so it no longer matches; the text shapes (`<svg`, `<?xml`,
`<!--`) are matched after `trim_ascii_start` and still do.

Verify: both URLs added to `the_sniff_matches_the_decoder_through_padding` (`meow-net` provider), which
compares the sniff with the decoder's bytes: `data:, BM6%00%00%00%00` failed before and both pass
after, with every earlier URL in the list unchanged. Date: 2026-12-19.

## D408: a script src with an absolute URL behind a root path is fetched from that URL

Why: the review of a queued fix. A src like `/https://static.example/x.js` (a broken CDN rewrite)
was joined onto the page's own host, so the page asked itself for `/https://static.example/x.js`.
meow-net already repairs that shape for stylesheets, fonts and images. Checked on staging 9c0fe06
before the change: the new test's server B saw no request at all.

How: meow-js joins every script src through `script_url`, which applies meow-net's own rule
(`repair_root_absolute`, now public): a root path whose first segment is an absolute http(s) URL
becomes that URL, and the outer query moves onto it when the inner URL has none. The parser's
scripts, added scripts, the policy checks and the fetch itself all use it, so a script is judged at
the URL it is fetched from. `//host/x.js`, plain root paths and relative srcs join as before.

Verify: `a_script_src_with_an_absolute_url_behind_a_root_path_is_fetched_from_that_url`
(`crates/meow-js/tests/script_fetch.rs`, two servers: B sees `/x.js` for the parsed script and
`/x.js?v=2` for one made with `createElement`, A sees no path starting with `/http`) failed before
and passes after; `ordinary_script_srcs_are_not_repaired` passes both ways. Date: 2026-12-19.

## D409: a window is its own parent and top, and nothing opened it

Why: the review of a queued fix. `window.parent`, `top`, `opener`, `frameElement`, `closed` and
`length` did not exist, so the frame-busting check older pages run (`if (top !== self)`) and code
that reads `window.opener` saw `undefined`.

How: the prelude defines them next to `self`. This build has no frames, so every window is a
top-level one: `parent` and `top` are the window, `opener` and `frameElement` are null, `closed` is
false and `length` is 0. Each is [Replaceable], as `innerWidth` is, so a strict-mode page that
assigns one (`window.opener = null` is common) replaces it instead of throwing.

Verify: `crates/meow-js/tests/window_identity.rs`: the identity and frame-busting tests failed before
and pass after; the strict assignment test passes both ways and guards the [Replaceable] setters.
Date: 2026-12-19.

## D410: a wrapper takes its name from the built-in class

Why: the review of a queued fix. `wrap` read `e.constructor.name` after a custom element's prototype
went in, so a page class with `static get name()` ran page code in the middle of wrapping. A getter
that looked up its own node (`getElementById`) found no cached wrapper yet, wrapped the node again,
read the name again, and recursed until the JS stack ran out.

How: the name is read from the built-in class before the prototype swap. The wrapper is still cached
before the custom element's constructor runs, so a constructor that reaches its own node gets this
wrapper, as before.

Verify: `a_class_whose_name_getter_reaches_its_own_node_is_wrapped_once`
(`crates/meow-js/tests/wrappers.rs`) failed with "Maximum call stack size exceeded" before and passes
after; `custom_elements.rs`, `dom_members.rs` and `node_handles.rs` stay green. Date: 2026-12-19.

## D411: a pooled connection to a local address carries no public page's request

Why: the review of D401. ureq resolves a name before it looks in its pool, so D401's resolver judges
the address the name answers now, not the address a pooled connection was opened to. A load nobody
judges (a URL the user typed, or one a page made the user open, after the name was rebound to
127.0.0.1) leaves a connection to this machine in the shared agent's pool; when the name answers a
public address again, a public page's own-host request passes the lookup and rides that connection.

How: the last link of every agent's connector chain, `MarkLocal`, marks a connection opened to a
local address. Its `is_open` answers "closed" while the thread makes a request for a public page
(`PublicOnly`), so ureq's pool passes the connection over and the request opens a new one, which the
resolver judges. Every other request reuses it as before, and a public page's own connections are
never marked, so its pooling is unchanged. A connection through the environment's proxy is to the
proxy and is not marked.

Chosen over the two ways the task named. A separate agent for judged requests needs the page's
cookies in a second jar, kept in step with the shared one on every request; judging page-started
top-level navigations instead would not close this case (a typed load still pools a local
connection) and would refuse every link a public page offers to `http://localhost`.

Verify: `a_public_pages_request_does_not_reuse_a_pooled_connection_to_a_local_address`
(`meow-net`, through the test-only resolver hook: a typed load of a name answering 127.0.0.1, then
the name answers a public address and the page fetches its own host) reached the server over the
pooled connection on D401's code and is refused after, with the server seeing one connection only.
Date: 2026-12-19.

## D412: no root element is not a panic in the vendored engine

Why: reviewer notes from 2026-12-17 to 19. The vendored blitz-dom calls `root_element()`, an unwrap,
in several places, and a page can leave its document with no root element by moving `<html>` into
a fragment.

How, site by site, as checked on staging e412df7:
- `scrolling.rs` (scroll to `#top` or an empty fragment): reachable. A page without a root that is
  sent to `#top` panicked the window thread. It now scrolls nothing and answers false.
- `resolve.rs` (the frame's resolve, and `resolve_layout`) and `stylo/traversal.rs`
  (`resolve_stylist`): guarded today by `resolve_at_frame_time`'s own check, but `handle_messages`
  runs between that check and the unwrap, and both functions are public. Each now returns early
  without a root; `resolve_stylist` checks before it enters the layout thread state, so no state
  is left entered.
- `stylo/dom.rs` (`is_html_document_body_element`) had the same unwrap through
  `first_element_child()`; it now answers false.
- `debug.rs` (`print_taffy_tree`): debug output nobody calls; it prints that there is no root.
- `mutator.rs` (every listed line): test code under `#[cfg(test)]`, which no page reaches; left as is.
- `node/svg.rs:34`: roxmltree's `root_element()` on a parsed SVG document, which always has one;
  not this unwrap.
- `document.rs`'s hit test already checks for a root before its unwrap.

The comment in `crates/meow-shell/tests/computed_style.rs` said a style pass had run; none does
there, so it now says only that the call must answer without panicking.

Verify: `a_fragment_scroll_on_a_page_without_a_root_element_does_not_panic`
(`crates/meow-shell/tests/js_events.rs`) panicked at the unwrap before and passes after; it also
key-scrolls, scrolls to the top and resolves a frame on the rootless page. `blitz-dom`'s own 114
tests pass. Date: 2026-12-19.

## D413: an interrupted FileReader read is over, and a Blob's bytes are its own

Why: reviewer notes from 2026-12-17 to 19. A FileReader conversion runs in a timer under the script
budget, whose interrupt no `try`/`catch` sees: when it was cut off, `readyState` stayed 1 for good and
every later read threw `InvalidStateError`. A Blob kept its bytes in the page-writable `_bytes`, so a
page could replace them after the constructor's 1 MiB check and every reader trusted the new array.
And `fetchStart` unpacked a binary body before checking the in-flight cap.

How:
- A reader notes when its conversion starts and ends. A read that started and never ended was cut
  off; the next read ends it (`readyState` 2, an `AbortError`) and starts. `readAsDataURL` builds its
  base64 in Rust (`bytesBase64`, the bytes handed over packed one to a character), which removes
  the slow JS loop that made a 1 MiB read the expensive part of a tick.
- A Blob's bytes live in a `WeakMap` in the prelude's closure. Every reader in the prelude (the
  FileReader, `text`, `arrayBuffer`, `slice`, multipart bodies, WebSocket sends, `structuredClone`,
  IndexedDB) goes through it.
- `fetchStart` checks `MAX_PENDING_FETCHES` right after the script budget, before the URL, the
  headers and the body, so a refused fetch unpacks nothing.

Verify, all failing before the change and passing after (except the third, which guards the new
encoder): `a_reader_whose_read_was_interrupted_takes_the_next_read` (a page Blob subclass whose
`type` getter never returns) and `a_blobs_bytes_cannot_be_replaced_by_the_page` in
`crates/meow-js/tests/binary.rs`; `a_large_blob_reads_as_the_same_data_url_btoa_gives`; in
`tests/fetch.rs`, `a_fetch_refused_for_the_cap_unpacks_no_body`, through a `#[doc(hidden)]` count of
unpacked bodies (10 unpacked before, 0 after); and the unit test
`base64_encode_matches_the_rfc_4648_vectors`. Date: 2026-12-19.

## D414: a form body is read as a browser reads it

Why: the review's form-body items. `Response.formData()` split a multipart body on `--boundary`
anywhere, so a value holding `--` and the boundary's letters broke the body; a boundary line padded
with spaces was refused; a urlencoded body lost a leading `?` as if it were a query; and one broken
percent escape left the whole pair undecoded, `+` included.

How: multipart splits on CRLF, `--` and the boundary (RFC 2046), with a CRLF put in front of the body
so the first delimiter matches, and trims spaces and tabs after a boundary before its CRLF. The
urlencoded reader keeps every character of the body. `formDec` turns `+` into a space first and, when
the whole string does not decode, decodes each run of escapes that does. The item that `formData()`
should not use a page-replaced `FormData` was already true on staging (`class FormData` is lexical);
its test is added and passed before the change.

Verify: in `crates/meow-js/tests/fetch.rs`,
`a_multipart_value_holding_dashes_and_the_boundary_letters_survives`,
`a_urlencoded_body_keeps_a_leading_question_mark`, `a_pair_with_a_bad_escape_still_decodes_the_rest`
and `a_boundary_line_may_carry_trailing_whitespace` failed on staging and pass;
`form_data_answers_with_the_browsers_class_after_the_page_replaces_it` passes on both. Date: 2026-12-19.

## D415: a custom element hears the callback that matches where it is

Why: the review of the custom element subtree walk. The walk collects every upgraded element of an
inserted or removed subtree before any callback runs, so a `connectedCallback` that took a later
collected element out of the document left that element hearing `disconnectedCallback` and then a
`connectedCallback` while detached. The walk also read `childNodes`, which a page can replace on any
node, so a container with a hidden `childNodes` hid the custom elements inside it.

How: `ceTree` walks node ids with the native `kind` and `kids`, wrapping only elements, and before each
callback checks that `isConnected` matches it: true for `connectedCallback`, false for
`disconnectedCallback`. An element moved by an earlier reaction is skipped; the move's own wrapper
already gave it the callback for where it went.

Verify: `an_element_removed_by_an_earlier_reaction_hears_no_connected_callback` logged
`up:r1:true,down:r2,up:r2:false` on staging and logs `up:r1:true,down:r2`;
`a_hidden_child_nodes_getter_does_not_hide_a_custom_element_from_the_walk` logged nothing on staging
and logs `up:h1` (`crates/meow-js/tests/custom_elements.rs`). Date: 2026-12-19.

## D417: fetch keeps a Request's mode and redirect, and a Request's fields are read-only

Why: the review of D406. `fetch(request)` passed on the Request's URL, method, headers, body and
signal but dropped its `credentials`, `mode` and `redirect`, and a page could overwrite `url`,
`method`, `headers` and `signal` on a Request after building it, which a browser does not allow.

How: a Request's fields are stored in a module `WeakMap` and read through getters, so assignment
changes nothing (and throws in strict code); `fetch` reads the stored fields, not the getters. It
passes all seven on, with `init` overriding any of them. Two of them now do something: a
`same-origin` mode refuses another origin (or an opaque one) before anything is sent, and an `error`
redirect rejects a response that arrived redirected. The network layer follows redirects itself and
has no way to stop at the first hop, so the redirected request was still made; `manual` and
`credentials` are carried but not acted on yet (`credentials: "omit"` would need the native request
to skip the jar).

Verify: in `crates/meow-js/tests/fetch.rs`, `a_requests_fields_are_read_only`,
`fetch_keeps_a_requests_mode_and_init_overrides_it` and
`fetch_keeps_a_requests_redirect_and_init_overrides_it` failed before the change (fields changed,
the cross-origin request was attempted, the redirected response resolved) and pass. Date: 2026-12-19.

## D418: a page is public by where its host answered, and a public host stays public

Why: the review of `e412df7` (D401). `site::public_document` decided by the host's spelling alone,
so `http://nas.local/`, `http://router.lan/` or `http://intranet.corp.example/` counted as public
pages. Those names answer LAN addresses, so every request such a page made to its own host (scripts,
styles, images, `fetch()`) was refused: the page loaded and was broken. A plain set of "hosts loaded
locally" would fix that and open a hole: a page loaded from a public address could rebind its name to
127.0.0.1 and `window.open` it, marking the host local and freeing the first tab's own-host requests.

How: one process-wide map, host to `Local` or `Public`, filled by top-level loads. A thread-local
`TopLevel` guard, held around each hop of a `Jar::TopLevel` request as `PublicOnly` is, tells the
resolver to record where the host answered: `Public` when any address is outside this machine and the
local network, `Local` when all are inside. Two rules:
- `Public` is permanent. Nothing changes it back, and it is never pushed out.
- `Local` is recorded only for a host that is not `Public`.
The map is capped at 4096 hosts. Past it a new `Local` host is not kept, so it is judged (the safe
side), and a new `Public` host takes a `Local` entry's place; when every entry is `Public` the new one
is not kept, which judges it just the same. `public_document` is a public page's host spelling test
and `map[host] != Local`; it is the only copy of the rule, so `ws.rs` now uses `site`'s
`public_document`, `local_host` and `local_address` instead of its own. Behind an HTTP proxy the
proxy resolves the name and nothing is recorded, so such hosts are judged by spelling as before.

The pool test from D411 (`a_public_pages_request_does_not_reuse_a_pooled_connection_to_a_local_address`)
now opens with one top-level load of its name at a public address. Without it, the name is only ever
seen on this machine, which makes its page a LAN page whose own-host requests may use the pooled
connection; the attack that test covers is a public page's, and a public page's name is now one first
loaded at a public address. The rest of the test is unchanged.

Verify: in `crates/meow-net/src/lib.rs`, `a_lan_site_opened_by_name_keeps_its_own_sub_resources`
failed on staging (its script was refused as a public page reaching the local network) and passes.
`a_host_first_seen_public_stays_judged_after_a_local_top_level_load` passes on staging, where every
name is judged by spelling, and failed with `Local` allowed to replace `Public` (the plain-set
design): the rebound page's own-host request connected. `a_public_mark_stays_and_the_reach_map_keeps_its_cap`
(`site.rs`) holds both rules and the cap on a small map. The own-host test and the edited pool test
passed 10 runs in a row. Date: 2026-12-19.

## D420: any lookup that finds a host outside marks it public; only a top-level load marks it local

Why: D418 recorded a host only on a top-level load's lookup. A top-level load can get a page with no
lookup at all: from the HTTP cache (a top-level load and a same-site sub-resource share a partition,
so `evil.example` loading `http://h2.evil.example/app.html` from its public address stores what a
later `window.open` of that URL reads back) or from a pooled connection. After rebinding the name to
127.0.0.1 and one `window.open` that resolves it (recorded `Local`), the cached attacker page ran as a
document whose host was local, so its own-host `fetch("/")` was never judged: worse than before D418,
when the name's spelling kept it public. The review of the D418 merge found it.

What: `PublicResolver::resolve` records every lookup not made through a proxy
(`site::record_resolved(host, addrs, top_level)`). An answer with any public address marks the host
`Public` whatever made the lookup; `Local` is still written only for a top-level load's lookup, and
never over `Public`. Every way an attacker's bytes can sit under a host URL (cache, pool, redirect
hop) starts with this process resolving that host to a public address, so the host stays judged.
Behind a proxy nothing is recorded and the host is judged by its spelling, the safe side.

Proof: `a_host_a_sub_resource_saw_public_stays_judged_after_a_local_top_level_load` (meow-net
`lib.rs`) failed before (the page's `/secret` reached the local server) and passes;
`only_a_top_level_lookup_marks_a_host_local` (`site.rs`) holds the two rules on the process map.
The D401, D411 and D418 tests are unchanged and pass. KNOWN_ISSUES now names the session-long, 4096-host
record and what filling it does. Date: 2026-12-20.
## D416: small follow-ups from the reviews of D405, D402 and the storage poll

Why: review notes that each needed a few lines. A throttled `localStorage` write waited for the
page's next event, because the event loop had no deadline for it. A listening page re-read a
missing or unreadable origin file every 500 ms. The deep `innerHTML` test stopped at 4000 levels of
an 8192-level cap. The `data:` page `form-action` test took its policy from an http page, not from
the page's own `<meta>`. A `file:` page's module loader checked a module's real path, then opened
the URL's path, so a symlink swapped in between was read.

How:
- `Js::next_storage_flush` gives the page's event loop a deadline a second after the store's last
  write attempt while it holds a write, and `PageDoc::next_timer` includes it. It counts from the
  last attempt, landed or not, so a write that keeps failing retries once a second, never at once.
- A poll that finds the origin file missing skips the read until the file exists, and one that
  could not read or parse it keeps the file's size and time and skips it while both stay the same.
- The deep serialization test builds its 8180-level chain by appends (one `innerHTML` parse is held
  to 16 KiB), a few levels short of the cap; it takes about 1.7 s in a debug build.
- The `data:` test enters the page and builds it the way the window does, and uses the policy the
  built page holds.
- `modules::fetch_module` judges a `file:` module again at load time and reads the real path it
  judged, for the prefetch and for the loader. A module `<script src>` element still goes through
  the shared script fetch after its own check.
- KNOWN_ISSUES records that a page-started top-level navigation to its own rebound name is not
  judged (D418). The `outerHTML` item was already done on staging.

Verify: `crates/meow-shell/tests/storage_tabs.rs`
`a_throttled_dirty_store_asks_to_wake_when_its_flush_is_due` and
`a_missing_or_unreadable_file_is_not_read_on_every_poll` failed on staging (no wake; 5 reads in five
polls) and pass; `modules::tests::the_loader_refuses_a_file_module_that_leads_out_of_the_folder`
read the outside file through the old load path and passes;
`a_data_pages_own_meta_form_action_judges_its_get_forms_hops` (`tests/csp.rs`) passes on both, as a
cover for the window's path. The edited `inner_html_walks_a_deeply_nested_comment`
(`meow-js/tests/comments.rs`) passed 10 runs in a row. Date: 2026-12-19.

## D419: fetch honours credentials "omit", and a Request's FormData body reads as what fetch sends

Why: the review of D417. `credentials` was carried through `fetch()` but not acted on, so
`new Request(url, { credentials: "omit" })` still sent the site's cookies. A Request with a FormData
body read as urlencoded pairs from `text()` and `arrayBuffer()`, while `fetch()` sent it as multipart.

How: the prelude sets a third `fetchStart` flag bit, `FETCH_OMIT_CREDENTIALS`, when the request's
`credentials` (from `init`, or from the Request with `init` overriding) is `omit`. The fetch thread
then calls meow-net's new `fetch_page_without_credentials`, which is `fetch_page` with the
cookie-less `Jar::Credentialless` route: a fresh agent on every hop, so no cookie is sent and none the
response sets is kept, with mixed content and the local network still judged on every hop.
`include` and `same-origin` act as before, and a cross-origin request never carries cookies. A
Request with a FormData body gets a boundary of its own and, unless the page set one, the
`multipart/form-data` content type naming it; `text()` and `arrayBuffer()` read the multipart under
that boundary, and `fetch(request)` encodes with the same boundary through a key no page can name.

Verify: in `crates/meow-js/tests/fetch.rs`, `credentials_omit_sends_no_cookie_and_keeps_none` (the
loopback server sees no `Cookie` header for `omit`, on `fetch()` and on a Request, sees it again when
`init` overrides, and the cookie an `omit` response set is never sent) and
`a_requests_form_data_body_reads_as_the_multipart_fetch_sends` failed before the change and pass.
Date: 2026-12-19.

## D421: a `data:` module is the page's own body, judged as a classic `data:` script

Why: an old reddit page's classic script does `import('data:text/javascript,…')`, and every such
import failed with "could not load module" — the compat run of 2026-12-17 logged four of them. The
loader knew `http(s)` and `file:` URLs only, and a `data:` URL was refused as another origin before
anything was decoded, so a site that spells a module out as a data URL (a common bundler and
polyfill shape) had every one of those imports fail.

How: `modules::data_module` decodes the URL's body through meow-net's `decode_data_url` — percent
encoded or `;base64` — in a function of its own, so a later change to the fetch path can grow without
touching it. A URL that names `text/javascript`, `application/javascript`, or no type at all runs;
anything else is refused before the body is decoded, and the error names the type. The body is read
under the cap a fetched module's response is read under (`MAX_BODY_BYTES`), and its decoded size is
counted into `MAX_MODULE_BYTES` and the load into `MAX_MODULES` like any other module's, so a
`data:` module can neither exceed the cap nor go uncounted. A `data:` URL is not judged by origin:
`modules::refusal` lets it through, and `modules::admits` holds it to
`ScriptPolicy::allows_external` — the check a classic `<script src="data:…">` gets — so
`script-src 'self'` refuses it, `script-src data:` admits it, and the importing module's nonce does
not carry to it (stricter than `allows_module_import`, which is the way a policy the build cannot
reason about should fail). A `data:` module's relative imports have no base to resolve against and
still fail, and a `<script type="module" src="data:…">` element still goes through the shared script
fetch, which does not load `data:` scripts. Nothing is fetched and no network is used.

Verify: `crates/meow-js/tests/data_modules.rs` was RED on staging — every import resolved to
"data:… is another origin, and cross-origin modules are not loaded" — and GREEN after:
`a_dynamic_import_of_a_data_module_runs_and_its_export_reads` (percent-encoded body),
`a_static_import_of_a_data_module_loads_it` (the prefetch queues it),
`a_data_module_is_refused_under_a_script_src_that_does_not_name_data` (refused under `'self'`, loads
under `data:`), `a_data_module_that_is_not_javascript_is_refused` (three non-JS types, page goes on),
`an_over_cap_data_module_is_refused_and_the_page_goes_on` (through the hidden
`with_data_module_cap` seam, since a test cannot spell out 32 MiB), and
`a_base64_body_and_an_untyped_url_load`; two unit tests in `modules::tests` cover the type and body
judgement and the relative import, and the fifteen tests of `tests/modules.rs` still pass.
Date: 2026-12-20.

## D422: a module file's open refuses a link or a pipe swapped in after the check

Why: `read_module_file` stats the path its folder check judged, then opens it, and compares the opened
file's device and inode with the stat's only after the open. A local process can replace the file with
a symlink between the two: the inode check refuses a link to a different file, but a link to the same
inode passes it, and a link to a FIFO blocks the open until a writer appears, so the loader's thread
never returns and nothing a page does stops it. A page cannot make a link, so this is a local process's
denial of service, but the open should refuse the swap rather than wait on it.

How: the loader's open is its own function, `modules::open_no_follow`, made with `O_NOFOLLOW` and
`O_NONBLOCK` through rustix. `O_NOFOLLOW` refuses a symlink at the final component (ELOOP) instead of
following it; `O_NONBLOCK` makes an open of a FIFO return at once, so a swapped-in pipe cannot wait.
The opened file's own metadata is still checked: it must be a regular file with the device and inode the
stat saw. rustix is not a new package — winit's Wayland stack already pulls 1.1.6, the version in the
lock file — and it is a unix-only dependency of meow-js. Neither flag changes a regular file's read.

Verify: in `crates/meow-js/src/modules.rs`,
`a_symlink_swapped_in_after_the_stat_is_refused_by_the_open` (the stat saw a regular file and a link to
the same inode took its place: RED, the open followed it; GREEN after) and
`a_fifo_swapped_in_after_the_stat_does_not_block_the_open` (RED, the open blocked past the test's 5 s;
GREEN after, refused as "not a regular file").
Date: 2026-12-20.

## D423: five runtime paths that skipped the rule their parse path keeps

Why: a code audit found five small gaps, each one a runtime path that was looser than the parser's
own: `document.write` scripts were trusted as page-added under `'strict-dynamic'`, `window.name` was
keyed to an origin rather than a site, a `style` attribute written after load skipped
`style-src-attr`, the page clock read to the nanosecond, and a crash report carried the query and
fragment of every tab's URL.

How:
- A `<script src>` written by `document.write` is parser-inserted, so CSP3 does not extend the
  page's `'strict-dynamic'` trust to it. The prelude marks the element it rebuilds
  (`writtenScript`), `Added`'s queue carries the flag, and the CSP check uses `allows_external` (the
  rule a parsed `<script src>` gets) instead of `allows_added_external` — a written script without
  the nonce is refused and never fetched, while a script the page appends with `createElement` keeps
  its trust, which is what `'strict-dynamic'` is for. `document.write` markup is still capped by the
  `innerHTML` setter's 16 KiB and the added-script count.
- `window.name` belongs to the site that wrote it, not to the tab for good: `WindowName` records
  `meow_net::site_of` of the document at its start, and a navigation to another site — or to a
  `file:`/`data:` document, which is no site at all — starts the name over. A navigation within the
  site keeps it, so `https://www.example.com` still reads what `http://example.com` wrote, as
  Firefox and Safari have it. The previous rule compared origins and so cleared within a site; a
  cross-site navigation already cleared and still does.
- A whole `style` block written after load — `setAttribute('style')`, or `style.cssText` — is inline
  CSS and is now held to `style-src-attr` (falling back to `style-src`, then `default-src`) exactly
  as the parser's own attributes are: a policy without `'unsafe-inline'` leaves the block as it was.
  The shell's own post-parse pass (`refuse_inline_styles`) already deleted a refused `style`
  attribute once a script had changed the tree, so a written attribute had no effect there; the
  engine now refuses it at the write, and `cssText` — which that pass never touched — is refused
  too. That reverses the CSSOM rule D275 set for a whole-block write; a single-property CSSOM write
  (`el.style.width = …`) is not the block, is not policed, and keeps D275's rule.
- `performance.now()` reads in whole 100 µs steps (the clock truncates to `as_micros() / 100`), as
  browsers coarsen theirs against timing fingerprints; truncation only holds the clock still, so a
  page that measures a load never sees it go backwards. The same clock backs `console.time`, event
  timestamps and timer scheduling, so they read in the same steps.
- A crash report's tab line drops the query and the fragment (`crash::tab_line`), since a report is a
  file a user may hand to someone else and a search or a token in those parts came from what they
  typed or the site put in it. Both sources of the tab list (the first page and `Tabs::urls`) go
  through the one formatter.

Verify: each test was RED on staging first and GREEN after.
`crates/meow-js/tests/script_fetch.rs`: `a_written_script_is_parser_inserted_under_strict_dynamic`
(without the nonce the log stayed empty, nothing was fetched and the refusal was reported; with
`nonce="R"` the script ran — it ran without the nonce before the change), and the existing
`a_strict_dynamic_page_may_add_its_own_script` still passes for a page-appended script.
`crates/meow-shell/tests/js_events.rs`:
`a_cross_site_navigation_starts_the_window_name_over` (the cross-site half already passed; the
same-site half read "" and reads the name now), and the tab-cell tests still pass.
`crates/meow-js/tests/style_attribute_reads.rs`:
`a_whole_style_write_under_a_policy_that_refuses_it_changes_nothing` (the writes applied under
`style-src-attr 'none'` before) and `a_style_property_write_is_not_held_to_the_attribute_policy`.
`crates/meow-shell/tests/csp.rs` had `a_css_text_write_survives_a_style_none_policy`, which asserted
the opposite; it is rewritten as `a_css_text_write_is_held_to_the_style_attribute_policy` (it failed
on the new rule first) and `a_style_property_write_survives_a_style_none_policy` holds the boundary.
`crates/meow-js/tests/performance_timing.rs`:
`performance_now_reads_in_hundred_microsecond_steps` (the read was in nanoseconds before), and the
navigation-timing test still passes on the coarser clock. `crates/meow-shell/tests/crash_report.rs`:
`a_tab_line_leaves_out_the_query_and_the_fragment` (the line carried `?q=secret#results` before), and
the report's own cases still pass; the nav unit test `urls_name_every_tab_and_mark_the_active_one`
pinned the query in `Tabs::urls` and pins the stripped line now. `scripts/gate.sh` and
`scripts/headless_window.sh` as usual.
Date: 2026-12-20.

## D424: `script-src` without `'unsafe-eval'` refuses every string-to-code path

Why: `ScriptPolicy` parsed `'unsafe-eval'` as a token it could not judge, so `eval` and
`new Function` ran under any policy — a page with a strict `script-src` could still hand a string to
the engine, which is the sink CSP's `'unsafe-eval'` exists to close, and the directive was accepted
and silently ignored.

How: `ScriptPolicy::allows_eval` reads `'unsafe-eval'` out of the `script-src` list, or out of
`default-src` where that list stands in for it; `script-src-elem` and `script-src-attr` never grant
it (CSP3 consults `script-src` alone), so a policy that names `'unsafe-eval'` only in an element
list still refuses, which is the stricter reading. The token is its own `Source::UnsafeEval`, which
matches no URL. QuickJS gives the embedder no eval hook, so the refusal is installed by replacing
values: the engine builds the prelude with the policy's own answer, before any page script runs —
it first called the prelude's `__meow.evalPolicy`, but that host call could fail and leave eval
open, and a page could reach it; a build argument cannot fail and is out of the page's reach — and
the prelude swaps `eval` and the global `Function` for refusing values and the `prototype.constructor`
of the function, async
function, generator and async generator kinds for one (plain, so `new Function(...)` throws
`EvalError` rather than the `TypeError` a constructed arrow raises). The global `Function` keeps the
real `Function.prototype`, so a bundle that reads `Function.prototype.call`/`bind`, tests
`instanceof Function` or writes to its prototype still loads, and its `prototype.constructor` points
back at the thrower. The real constructors
stay in the prelude's closure, where the inline-handler compiler uses one — an `on…=` attribute is
inline script, judged by `'unsafe-inline'`, never by `'unsafe-eval'` — and no page path reaches
them: `Reflect.construct` constructs the value it is handed, and every `.constructor` reachable from
a function, an object, an array or a class is the thrower. A timer given a string still runs
nothing (this build never compiled one) and now reports the refusal; with no policy or with
`'unsafe-eval'` nothing changes. A worker is a separate realm the page can only send JSON to, so its
own `eval` is not a way back into the page; the worker's own policy is not read, as KNOWN_ISSUES
says.

Verify: `crates/meow-js/tests/eval_policy.rs` was RED on staging first (every refusal test returned
a value instead of `EvalError`) and GREEN after: `a_direct_eval_is_refused_without_unsafe_eval`,
`an_indirect_eval_is_refused_without_unsafe_eval` (`(0, eval)` and `globalThis.eval`),
`a_function_constructor_is_refused_without_unsafe_eval` (`Function(...)` and `new Function(...)`),
`a_functions_constructor_property_is_refused_without_unsafe_eval`,
`an_async_functions_constructor_is_refused_without_unsafe_eval`,
`a_generators_constructor_is_refused_without_unsafe_eval`,
`an_async_generators_constructor_is_refused_without_unsafe_eval`,
`the_function_global_keeps_its_shape_under_a_refusal` (the global keeps `Function.prototype.call`
and `bind`, `instanceof Function`, the `prototype.constructor` slot and an uncurried builtin, and
`eval.name` reads `eval`; RED on the merge first),
`a_hostile_page_cannot_recover_a_constructor` (eight recovery routes, `Reflect.construct` and
`Object.getPrototypeOf` included, each `EvalError`), and
`a_string_timer_runs_nothing_and_an_inline_handler_still_runs` (two string timers reported and never
run, a function timer still runs, an inline `onclick` still compiles);
`unsafe_eval_allows_every_path` and `with_no_policy_every_path_works` hold the other side.

## D426: a cross-site hop withholds `SameSite=Strict` cookies in a jar of its own

Why: the withholding took the hop site's Strict cookies out of the shared jar before `call()` and put
them back after, because the jar lock cannot be held across the call. A same-site request to that site
that ran inside that window on another thread read the jar without them and went out without them — a
session cookie dropped from a request that had nothing to do with the cross-site navigation.

How: the rule now runs on a jar the hop owns. A top-level hop cross-site to the initiator is served by
a fresh agent ([`build_agent`]) instead of a clone of the shared one, and `carry_hop_cookies` fills
that jar with the cookies the shared jar would send, each filed under its own key's domain and path
([`restore_uri`]), less the `SameSite=Strict` ones. The hop's own jar applies the rest of the jar's
rules — domain-match, path-match, `Secure`, expiry — when ureq builds the `Cookie` header, so the hop
sends what the shared jar would less the Strict ones. The shared jar is only read, by the pre-request
snapshot the clobber restore also needs; it is never mutated for the hop. The response's `Set-Cookie`
is filed into the jar that outlives the hop exactly as for a form POST (`file_hop_cookies`), and the
drop rules (public suffix, prefix, insecure `None`), the attribute refile, the clobber restore and the
cap run on that jar as before. A host whose certificate the user accepted keeps its own jar as the
filing target (D81) and its connector: every agent checks the accepted fingerprint (D170).

Verify: `crates/meow-net/tests/it/cookies.rs`'s
`a_cross_site_hop_in_flight_does_not_hide_the_strict_cookie_from_a_same_site_request` was RED on
staging — the held cross-site hop had taken the Strict cookie out of the shared jar, and a same-site
load of the same site sent only the Lax one — and GREEN after; the same test proves the hop itself
still withholds Strict, still sends Lax, and still files its response's cookie into the shared jar. The
other SameSite tests still pass: `a_cross_site_initiator_withholds_strict_cookies_but_not_lax_ones`,
`a_chain_that_went_cross_site_keeps_withholding_strict_cookies_on_the_way_back`,
`a_slow_hop_does_not_put_a_withheld_cookie_back_over_a_newer_one`,
`a_cross_site_navigation_does_not_restart_a_strict_cookies_max_age`,
`a_same_site_initiator_and_no_initiator_send_both_cookies`, the two strict-path tests, and the form
POST and prefix tests.
Date: 2026-12-20.
## D427: a script's click is not the user's press

Why: `drain_clicks` plays `HTMLElement.prototype.click` as the pointer pair a user's click sends, through
the same `handle_ui_event` path, and `Js::dispatch` set the activation mark for any click, mousedown,
mouseup, key or submit. So `setTimeout(() => btn.click())` (or a load-time `btn.click()`) ran the
button's `window.open` with the mark set and opened a background tab with no input from the user.

How: `Js::dispatch` skips the mark while the click flag is set, and the shell sets that flag only around
the pair it plays for a script click (`drain_clicks`). A real pointer click never sees it set: the flag
lives only inside `drain_clicks`, which is not re-entrant and runs after the user's own dispatch has
returned and cleared the mark. The other script-dispatched events were checked and set nothing: a script's
`dispatchEvent` (any type) walks listeners in the prelude and never calls the engine's dispatch;
`requestSubmit`'s submit event is that same walk and its navigation is queued as a script's (`submit()`
queues too); `focus` dispatches nothing. The `submit` the engine synthesizes from a click (real or
script-made) goes through `Js::dispatch`, so a script-made click on a submit button is covered as well.
The activation a real click gets, and its one-open limit, are unchanged.

Ceiling: nothing new is queued or looped; a script click still takes `MAX_PENDING_CLICKS`, one batch per
tick and `MAX_SCRIPT_CLICKS_PER_SECOND`, and the mark still lives one dispatch and one tab open.

Verify: `crates/meow-shell/tests/window_open.rs` was RED first — `a_script_click_from_a_timer_opens_no_tab`
and `a_script_click_at_load_opens_no_tab` each opened a tab on staging — and GREEN after, with
`a_pointer_click_on_the_same_button_still_opens_one_tab` opening exactly one; the existing
`a_click_listener_opens_a_background_tab`, `a_load_time_open_opens_nothing`, `one_click_opens_one_tab`,
`an_open_from_a_timer_after_the_click_opens_nothing` and `a_held_key_opens_one_tab_not_one_per_repeat`
stay green. `scripts/gate.sh` prints `GATE ok` and `scripts/headless_window.sh` prints `PROVED`.

## D425: the window title names the site last

Why: the window title is the window's only site indicator, and it was the page's `document.title`
alone — a page could set `document.title = 'https://accounts.example.com'` and the window read as
that other site. `collapse` also left the Unicode bidirectional controls in the title, so a page
could have its title shown in an order it was not written in.

How:
- `page_meta::collapse` drops U+061C, U+200E, U+200F, U+202A–U+202E and U+2066–U+2069 as characters
  (not as a space): they set a direction a one-line title has no use for, and only reverse how the
  text after them reads.
- The window title is `<title> — <site>`, with `[active/total]` in front when more than one tab is
  open: the site is last, so the page's title cannot be the final word. `page_meta::site_of` names
  the site — the URL's host, or the file name for a `file:` page, which has no host — and the
  empty-title fallback of `display_title` uses it, so an untitled page shows the site alone and a
  local page its file name instead of the whole URL. A title that is only the site is not repeated.
  The `next: <tabs>` preview is gone from the window title: it would have to sit between the title
  and the site, and another page's title is not a trusted last word. The `[active/total]` counter
  stays because the window has no drawn tab strip (both are described in `docs/USER_GUIDE.md`).

Verify: RED on staging first, GREEN after: `crates/meow-nav/tests/page_meta.rs`:
`bidi_controls_are_not_shown_in_a_title` (U+061C survived before) and
`empty_title_falls_back_to_the_site_then_url` (a `file:` fallback was the whole URL);
`crates/meow-shell/src/nav.rs`: `the_title_ends_with_the_site_of_the_active_tab`,
`a_title_that_names_another_site_does_not_end_the_window_title` (it read
`[1/1] https://accounts.example - meow` before), `an_empty_title_shows_the_site_alone` and
`a_local_page_names_its_file`. `a_site_is_the_host_or_the_file_name` pins the helper `site_of` that
landed with the fix. `crates/meow-shell/tests/tabs_forms.rs` drives a scripted `document.title`
through `page_label` to `Tabs::title` in
`a_scripts_title_cannot_move_the_site_out_of_the_window_title` and
`a_scripts_title_with_a_bidi_control_is_flattened_for_the_window`, and the old
`[1/3] A - meow | next: B, C` assertions became `[1/3] A — nav_a.html` — the format change itself.
`scripts/gate.sh` and `scripts/headless_window.sh` as usual.
Date: 2026-12-20.

## D428: a timer's due is reachable through the deadline the engine reports

Why: the CSP `connect-src` tests hung for their 10 s deadline intermittently (`the request never
settled`), on main, with low load and 0.3 s passing runs. Not the network: at the deadline the page's
`#log` still read `idle`, `meow_net::inflight()` was 0, no thread was blocked, and a timer was still
pending — the `setTimeout(fn, 0)` that wraps the page's `fetch` had never run, so the fetch was never
started and its promise could never settle. The page clock counts in whole 100 µs steps, but the
deadline came back through two lossy roundings: `next_due` turned the due into `f64` seconds, an
`Instant`, and `run_timers` recomputed milliseconds from it, which lands *below* the recorded due for
12 % of the steps (measured over 600 000 steps: 73 507 short, the first at 4.9 ms → 4.8999999999999995).
The prelude's `t.due <= now` then never held, `next()` kept reporting the same due, and a loop that
ticks at the reported deadline — `settle`, and the shell's own event loop — spun on a timer that could
not fire.

How: one quantisation, `page_ms(t0, now)`, is now the single reading behind the `now` a script sees,
the `now` a timer's tick is judged by, and the deadline `next_due` hands back — so a due and the tick
that must reach it are the same number, not two roundings of it. `next_due` builds the deadline from
whole 100 µs steps, rounding up, so the deadline's own page time is at or past the due it came from; a
non-finite delay (`setTimeout(f, Infinity)`) or one no `Instant` can hold is still no deadline at all,
never a deadline in the past that would only spin the loop. No cap moved: the timer budget and
`MAX_TIMERS_PER_TICK` are untouched.

Verify: `crates/meow-js/tests/events.rs::a_timer_is_due_when_the_loop_ticks_at_the_deadline_it_reports`
was RED on the unfixed engine (10 of 300 consecutive delays fired, then the walk stalled on an
unreachable step) and GREEN after; the two `connect_src` tests in `crates/meow-shell/tests/csp.rs`
passed 30 of 30 runs (`for i in $(seq 30)`) where they had failed 4 of 5; `events` and the whole
`csp` file pass, plus `scripts/gate.sh` and `scripts/headless_window.sh`.
## D432: a fragment's style attribute is judged when the markup lands, not at the next style pass

Why: `style-src-attr` was checked in `setAttribute('style')` and in the `style.cssText` setter, and the
load path dropped refused `style=` attributes from the parsed document. A fragment a page inserts after
load — `innerHTML`, the `outerHTML` setter, `insertAdjacentHTML`, `document.write` — skipped both: it
carried its `style=` attribute straight into the tree, so the rule held only because the shell re-scrubs
every document whose tree a script changed before the next style pass. The engine itself left the
attribute in place for the rest of the task, and a page could read it back (`getAttribute('style')`,
`el.style`) although the policy had refused it.

How: `setHtml` is the one funnel every one of those routes parses through, so it now holds the fragment
to the page's `style-src-attr` at the write. When the policy refuses the attribute, `drop_style_attributes`
walks the subtree the call just inserted and clears every `style` attribute in it — the load path's own
rule (the attribute goes, the markup around it stands) — so the attribute never exists for the page to
read, in the same task or a later one. The walk is iterative and runs over a subtree the call has just
held to the node and depth caps, so nothing new is unbounded and no cap moved. String-to-code, script
insertion and `style-src-elem` are judged where they already were.

Already covered, and pinned as such: `setAttribute('style')` (`setAttr`) and `style.cssText`, and the
attribute-level routes the review named do not exist in this DOM subset at all — `setAttributeNS`,
`setAttributeNode`, `setNamedItem`, `Attr.value` and `createAttribute` are absent, so a page's call is a
`TypeError`, and `el.attributes` is a read-only snapshot; a test states each of those and that a non-style
`setAttribute` and a single-property CSSOM write still work. The shell's post-change scrub stays, as a
second line before the style pass for a tree a script built by other means.

Verify: `crates/meow-js/tests/style_attribute_reads.rs` was RED on the unfixed engine
(`an_inserted_fragment_drops_its_style_attribute_under_a_refusing_policy` read `width:123px|1|1` where it
wants `null|1|1`; `every_markup_route_drops_its_style_attribute_under_a_refusing_policy` read three
`width:1px`s) and GREEN after. `crates/meow-shell/tests/csp.rs` adds
`a_style_attribute_in_an_inserted_fragment_is_held_to_the_policy` (the three routes, `'none'` vs
`'unsafe-inline'`), `a_style_attribute_in_a_written_fragment_is_held_to_the_policy` (`document.write`)
and `no_attribute_member_carries_a_style_write_past_the_policy`; with the shell's scrub temporarily
disabled the two fragment tests fail, which is how they pin it. `scripts/gate.sh` and
`scripts/headless_window.sh` as usual.
Date: 2026-12-20.
## D442: Heavy pages run their scripts in slices

Why: after F019 the window paints the markup first and fetches the scripts off its thread, but the
document's parser-ordered scripts still ran in one call, so a page with many of them (bbc.com/news has
fifty, about 5 s of execution under the page budget) held the window thread for all of them: no paint and
no input until the last one and `load` had run (ALPHA "Missing for daily use" item 1).

How: `Js::run_scripts` is now `Js::begin_scripts` (collect, module prefetch, `"loading"`) plus
`Js::run_script_slice(doc, slice)`, which runs scripts in document order until the slice has passed (at
least one, never cut for the slice; each still has its own budget) and fires `DOMContentLoaded` and `load`
in the call that runs the last one. While a run is under way `Js::tick` runs nothing — no timer, no added
script — so the page sees exactly the order one uninterrupted run gives it, and `readyState` moves as
before. `PageDoc::run_script_slice` runs one slice and measures the tree after every slice, so a slice that
takes the tree past a limit is refused before any paint sees it and its later scripts never run; when the
run is over it takes the queued navigations and gives back the budget, as `run_scripts` did at its end
(`run_scripts` is one unlimited slice). The window runs one `SCRIPT_SLICE` (50 ms) per turn for the active
tab and for each parked tab, wakes itself for the next turn and asks for a redraw, so what the scripts built
so far is painted and input is handled between slices. A prefetch is not started again once a run has
taken the scripts' bodies.

Not covered: a single long script still holds the window for its whole run (the script budget bounds it);
input that reaches the page between slices finds the listeners the earlier scripts added, as it would in a
browser. The real-site survey (`scripts/compat_survey.sh`, weston and the open network) cannot run in the
container this was written in; `crates/meow-shell/examples/script_slices.rs` measures the window thread's
side on any page or file, without the GPU part of a paint.

Ceiling: no new loop or growth; the queue is the document's own scripts, collected once, and each turn runs
one slice plus a paint.

Verify: `crates/meow-js/tests/script_slices.rs` and `crates/meow-shell/tests/script_slices.rs` were RED
first (no `begin_scripts`, `run_script_slice` or `run_script_slice_and_label`) and GREEN after: a 1 ms slice
runs one 40 ms script per call with the page's order, readyState and event timing unchanged and a timer
held back while scripts are due; a long slice and `run_scripts` end the same way; a slice past a limit is
refused before the next paint. On a synthetic page of 50 scripts of 60 ms each (release, this container) the
longest stretch without input went from 3 012 ms to 62 ms and settle from 3 061 ms to 3 088 ms; 1 000 scripts
of 1 ms went from 1 003 ms to 52 ms, settle 1 052 ms to 1 032 ms. `scripts/gate.sh` prints `GATE ok`.
Date: 2026-12-20.

## D438: `window.name` belongs to its schemeful site

Why: the name was reset when the document's site changed, and "site" here was the registrable domain
(`site_of`), which ignores the scheme. A navigation from `https://example.com` to `http://example.com`
— a downgrade a network attacker or a captive portal could make — kept the name, so a page that trusts
`window.name` (a login flow's return path, a checkout step) read a value the https page wrote. The key
was the origin when this rule was added, and the origin includes the scheme; moving it to the site
dropped the scheme with it.

How: the key is now the schemeful site — the URL's scheme beside `site_of`'s registrable domain — and
the name is cleared when either changes, as before. A `file:` or `data:` document still has an opaque
origin and is no site at all, so it starts empty; a document with no address of its own leaves the
name as it was. The change is in `prepare`, the one place a document checks the cell against its own
address.

Verify: `crates/meow-shell/tests/js_events.rs`'s
`an_http_page_does_not_read_the_name_an_https_page_of_the_site_wrote` was RED on staging — the http
document read `[secret]` — and GREEN after; `a_cross_site_navigation_starts_the_window_name_over`
(the cross-site reset and the same-site keep) still passes, and so does the rest of the 65-test file.
Date: 2026-12-20.

## D437: a site holds half the browser's module fetch threads

Why: `MAX_LIVE_MODULE_FETCHES` (16) was one count for the whole browser while `MAX_MODULES` and
`MAX_MODULE_BYTES` were per page, so a page that kept starting module fetches its deadline abandoned
— an `import()` loop against a server that never answers, or a page that reloads itself — could
hold all 16 threads for the network timeout, and every other page's imports failed with "too many
module fetches in flight in this browser".

How:
- Pages with the same `meow_net::site_of` share a live count, including across tabs and reloads.
  Hostless pages keep their own count. Workers hold the counter until they exit, even after the
  page goes away. The site map holds weak references and drops expired entries on the next site lookup.
- Both prefetch workers and `PageLoader::load` take a site slot first (at most
  `MAX_SITE_MODULE_FETCHES` = 8), then a browser slot (still 16). Two sites can still fill the pool.
- The module caps themselves were already the page's: `for_page` builds the state in `Js::new`, and
  the shell builds a document — and so an engine — for every navigation (`build_page_*`). A test
  now pins it: a page refuses its 513th module and the page built after it loads one again.

Verify: RED on staging first, GREEN after: `crates/meow-js/tests/module_fetch_share.rs`:
`a_hanging_page_cannot_take_every_module_fetch_slot_from_another_page` (one page's 20 hanging timer
imports held all 16 fetch threads and the second page's import failed with "too many module fetches
in flight in this browser"; it now holds its 8 and the second page loads), which also pins that a
single page alone still gets its 8. The reload check expects the site refusal while those workers
are still alive. `crates/meow-js/tests/modules.rs`:
`a_new_page_gets_its_own_module_count` (the 513th `data:` module is refused; the next page build
loads one). The existing `module_threads.rs` (a page that reloads itself stays under the browser
cap), `modules.rs`, `data_modules.rs` and `prefetch.rs` still pass. `scripts/gate.sh` and
`scripts/headless_window.sh` as usual.
Date: 2026-12-20.

## D431: a top-level navigation a page starts is judged by where its host answers

Why: a public page's own requests already connected to no address on this machine or the local network
(D401, D418), but a top-level navigation the same page started — `location`, a click on a link,
`window.open`, a due meta refresh — was never judged: `Jar::TopLevel` asked no question about the
address, and its hops were not held to the public-page rule. A hostile page that got its own name
rebound to 127.0.0.1 could therefore open that name in a new document and land whatever answers here,
in that origin (KNOWN_ISSUES, "A page can open its own rebound name at the top level").

How: the same map and the same wording, at the two places every hop passes. `send_start` judges the
target before the cache is asked (as it already does for mixed content), and the hop loop judges each
redirect hop as the page's own requests are judged, so a redirect cannot carry the navigation to a
local address either. The refusal is the request path's own (`site::private_network_refusal` through
`refused`), so the shell draws the named error page it already draws for a refused load — no new page
and no new reason. A navigation the user starts names no initiator and is never judged, so a typed
`localhost` still connects, and a page that is local by its own host keeps today's behaviour.

Two things moved with it, both stricter: a page-started top-level hop also holds the public-page guard
over the connection itself (`PublicOnly`), so an answer that changes between the lookup and the connect
still reaches nothing; and only the user's own top-level load may mark a host local (`TopLevel`), since
a page-started navigation that found its own name here was refused and recording that answer would
have let the same page lift the judgement off its own host on its next try. The hop check sits above
the choice of jar, so a cross-site hop, a hop to an accepted host and a proxied hop are all judged
(D470); one boundary stays, recorded in KNOWN_ISSUES: a cached copy of a URL the user fetched
themselves can be shown without a lookup because no connection is made.

Verify: `crates/meow-shell/tests/mixed_content.rs` was RED on staging first
(`a_page_started_navigation_cannot_reach_a_local_address` loaded the loopback page) and GREEN after:
a page public by its host as written cannot navigate to a loopback address (the refusal names the
public-page rule, and the loopback server logs no request for it), while the same address typed by the
user (`None` initiator) and a page local by its own host both still load;
`a_refused_page_navigation_renders_the_named_error_page` proves the refusal lands as the failed error
page naming the reason. Eight fixtures in `crates/meow-net/tests/it/` (`cookies`, `headers`, `referrer`)
started their top-level navigation from a page public by its host as written (`attacker.example`) and
now start it from `attacker.localhost`, a local name whose own site still differs from the loopback
target: the rules they test (Strict cookies withheld, the https downgrade's missing `Referer`) are
unchanged, and the navigation they make is one a page may make. `scripts/gate.sh` and
`scripts/headless_window.sh` as usual.
## D444: The tab strip has its own room and buttons

Why: with two or more tabs the strip (D358) was painted over the top 22 px of the page, so the page's own
top edge was hidden under it, and it offered no close or new-tab buttons (ALPHA item 5).

How: the page is given the strip's room through blitz-shell's own safe-area inset: the shell sets the
view's `safe_area_insets.top` to `chrome::page_inset` (the strip's height in device pixels, rounded up; 0
with one tab) and the viewport to the surface less the insets. blitz-shell then lays the page out in that
height, paints it under the inset, and maps pointer positions past it (`pointer_coords` subtracts the
inset), so nothing else in the shell changes. blitz-shell resets the inset on a resize, so
`apply_page_inset` runs after every window event and when the strip appears or goes. In the strip, each
slot gets a close button (`chrome::close_box`, a 14 px square at its right end, drawn as an ×; the title is
clipped before it), and a new-tab button (`chrome::new_tab_button`, 22 px, a +) follows the last slot; the
slots share the width left after it. `chrome::strip_action` is the one decision a press on the strip goes
through: left on a tab switches, left on its close button or middle anywhere on a tab closes it, left on
the new-tab button opens one, any other press on the strip does nothing, and a press under the strip is the
page's. A tab behind the active one closes through the new `Tabs::close_background`, which keeps the window
on the tab it shows, hands back the closed page to unload and its owed history visit, and keeps its URL for
Ctrl+Shift+T as `Tabs::close` does; the active tab closes through the Ctrl+W path (`close_active_tab`), and
the new-tab button keeps Ctrl+T's tab cap.

Not covered: no drag, no close-on-hover styling, and the strip's look on a real screen is still unchecked
(the container this was written in has no GPU or weston); `the_buttons_are_drawn` checks the strokes in a
recorded scene.

Ceiling: nothing new is queued or grown; a press is one walk over the slots, at most `MAX_OPEN_TABS`.

Verify: `crates/meow-shell/tests/tab_strip_buttons.rs` was RED first (no `page_inset`, `close_box`,
`new_tab_button`, `strip_action` or `close_background`) and GREEN after: one tab takes no room and has no
buttons; two tabs move the page down by the strip's height at scales 1, 1.5 and 2; every button sits inside
its slot, the strip and the window, with 3 tabs and with 12 in a narrow window; left, middle and off-button
presses give the action their button names, and a press under the strip is the page's; each × and the + are
drawn; closing a background tab keeps the active one. The existing `tab_strip.rs` tests pass unchanged.
`scripts/gate.sh` prints `GATE ok`.
Date: 2026-12-20.

## D445: The address bar is a drawn field

Why: the address bar lived only in the window title (D20): nothing in the window showed the address, and a
click could not focus it or place the caret (ALPHA item 4).

How: a 26 px row (`chrome::address_row`) is drawn under the tab strip, or at the top with one tab, and holds
a field (`AddressField`: the text and, when focused, the caret's byte index). The page is given the strip's
and the row's room through the same safe-area inset as the strip (`chrome::chrome_inset`, rounded up), so
blitz-shell lays out, paints and maps pointers past it unchanged. Each turn the shell copies the field from
the entry: the typed text and its caret while the address bar is open, the tab's address and no caret
otherwise; a change is one repaint. A left press in the row opens the address bar on the tab's address if
it was closed and puts the caret at the clicked character: parley lays the text out with the field's font
and width, and `Cursor::from_point` picks the boundary nearest the press (`chrome::address_caret_at`), which
`UrlEntry::place_caret` floors to a character boundary, ending any selection. The release is swallowed. A
left press below the chrome while the address bar is open closes it and still goes to the page. The text is
clipped to the field, capped at 2048 bytes for drawing, and the caret is drawn as a 1 px line at
`chrome::address_caret_x`. `ChromeRenderer::address` is an `Option`: the shell sets it on its first turn,
and a renderer left at `None` draws no row, so other users of the renderer paint as before.

Not covered: no mouse selection or drag, no scrolling of long text to keep the caret in view, and the
completion is still shown only in the title. The click path needs a window, and the row's look on a real
screen is unchecked (the container this was written in has no GPU or weston).

Ceiling: nothing is queued or grown; a press lays out at most 2048 bytes once, and each repaint does the same.

Verify: `crates/meow-shell/tests/address_field.rs` was RED first (no `address_row`, `chrome_inset`,
`address_caret_at`, `address_caret_x`, `paint_window_chrome` or `UrlEntry::place_caret`) and GREEN after:
the row sits under the strip and the page under the row, with one and two tabs at scales 1, 1.5 and 2; a
click left of, inside and past the text puts the caret at the start, at the clicked character and at the
end; placing the caret ends a selection; the field draws its text, and a caret only when focused. The
existing `tab_strip.rs` and `tab_strip_buttons.rs` tests pass unchanged. `scripts/gate.sh` prints `GATE ok`.
## D441: Saved cookies outlive the run

Why: the cookie jar lived only in the shared agent's memory (`fn agent()` in meow-net), so every login was
lost when the browser closed.

How: `meow_net::set_cookie_dir(Option<PathBuf>)` names the folder that holds `cookies.tsv`. The shell's
session owner calls it once at startup with the data home's `meowrust/cookies`, before the target's request
(`store::use_profile_cookies`); a second, read-only instance keeps an in-memory jar and never writes over the
owner's file (F6). The call loads the file into the shared jar and its acceptance order: an expired line and
a session line are skipped, and each site gets at most the jar's own `MAX_COOKIES` and `MAX_COOKIE_BYTES`.
After that, every response that sets a cookie in the shared jar marks it changed, and one writer thread saves
500 ms after the burst: header line, then `domain \t path \t Set-Cookie string` per live persistent cookie in
acceptance order, written to `cookies.tsv.tmp` (0600, folder 0700), synced and renamed over the old file.
The shell's exit path calls `save_cookies_now` so the last window's change is kept. Session cookies and the
accepted-certificate jar (D81, run only, T5) are never written. The jar keeps the string a cookie was filed
with, and a `Max-Age` read back next week would expire later than it should, so the two places that file a
response's own header string (`file_hop_cookies`, `keep_cookie_attributes`) first turn `Max-Age` into the
absolute `Expires` it means, capped at 400 days (RFC 6265bis); ureq's own filing already stores an absolute
date. A file that is over 8 MiB, not text, or not headed by `# meowrust cookies 1` is logged on stderr and
nothing is loaded; the jar starts empty and the next save replaces it.

Not covered: no load-only path for the read-only second instance; cookies expire in the file only when the
next load skips them, not on a timer; a `document.cookie` write files the page's string through the same
`absolute_expiry`, so a `Max-Age` there is saved as an `Expires` (the same rule the response path uses).

Ceiling: the file read is capped at 8 MiB, each site at the jar's caps on load, a save is one pass over the
acceptance order under the order and jar locks, and saves are debounced to at most one per 500 ms burst plus
the exit save.

Verify: `crates/meow-net/tests/cookie_persist.rs` was RED first (no `set_cookie_dir` or `save_cookies_now`)
and GREEN after: a saved cookie is sent after a restart while an expired and a session line are not; a
server's persistent cookie is written with an absolute `Expires` and its flags, a session cookie is not, the
debounced writer saves without an explicit call, and no temporary file stays; a corrupt file starts an empty
jar and is replaced on the next save; a file with 400 cookies for one site loads at most 180. A unit test
holds `absolute_expiry`. `scripts/gate.sh` prints `GATE ok`.

## D448: The image requests are marked as images

Why: an `<img>` with a `data:` URL that was not `data:image/…` and did not sniff as an image was never
checked against `img-src` (KNOWN_ISSUES): Blitz sent an image request with no `Accept`, like a font's or a
frame's, so the provider could only guess from the URL, and a page under `img-src 'none'` still had
`data:text/plain,…` or `data:application/octet-stream,…` image requests answered.

How: the vendored blitz-dom marks the requests an `<img>` and a CSS image make with `Accept:
image/*,*/*;q=0.8` (`net::image_request`, `vendor/blitz-dom/VENDORED.md`, third change), the value the
provider already sent for an image-looking URL, so a server asked for a `.png` sees the same header as
before and an extension-less image URL now gets an image `Accept` as a browser's would. The provider's
`is_image_request` already treats an `Accept` that starts with `image/` as an image, so every URL such a
request names, of any scheme or media type, faces `img-src` before a thread or a request is spent on it.
A request without the mark (a font, an iframe, a stylesheet with its own `Accept`) is classified as
before, so `img-src` still never refuses those.

Not covered: `font-src` and `frame-src` are still not implemented (KNOWN_ISSUES).

Ceiling: one header on each image request; nothing is queued or grown.

Verify: `crates/meow-shell/tests/image_request_kind.rs`, through the real provider under a page policy:
`img_src_none_refuses_every_image_data_url_whatever_it_names` (two `<img>` and a CSS background with
`data:text/plain` and `data:application/octet-stream` URLs) and `only_image_requests_carry_the_image_mark`
(the images carry an image `Accept`, an inlined `@font-face` font does not and is not refused) were RED on
staging, where the images went through with no `Accept`, and are GREEN after;
`img_src_data_allows_the_same_urls` passes on both. The existing `csp.rs` tests and meow-net's provider
and CSP tests pass unchanged. `scripts/gate.sh` prints `GATE ok`.
Date: 2026-12-20.

## D453: The loading bar has a stop button

Why: a load could be stopped only with Esc (D94); the loading state was a thin bar with nothing to
click (ALPHA item 3).

How: while the active tab loads, a × sits at the right end of the address row
(`chrome::stop_button`, 18 px, inside the row's margin), and the address field ends before it so the
address never runs under it. `chrome::row_press` is the one decision a left press in the row goes
through, as `strip_action` is for the strip: on the × while loading it is `Stop`, anywhere else in the
row `Field`, outside the row `Outside`. The window checks it before the address field's own press, and
`Stop` runs `stop_load`, the path Esc takes, then swallows the release. With nothing loading the button
is not drawn and the spot is the field's. It sits in the address row rather than on the 3 px bar, which
is too thin to hit.

Not covered: no hover or pressed styling, and the look on a real screen is unchecked (the container
this was written in has no GPU or weston).

Ceiling: nothing is queued or grown.

Verify: `crates/meow-shell/tests/stop_button.rs` did not compile before (no `stop_button`, `row_press`
or `RowPress`) and passes after: the button shows only while loading, inside the address row at its
right end, with one and three tabs at scales 1, 1.5 and 2; a left press on it while loading is `Stop`,
the same press with nothing loading and a press elsewhere in the row are `Field`, and a press above or
below the row is `Outside`; the × is drawn while loading and not while idle. The existing `chrome.rs`,
`loading.rs`, `address_field.rs` and `tab_strip_buttons.rs` tests pass unchanged. `scripts/gate.sh`
prints `GATE ok`.
## D450: Forms send an unknown method as GET

Why: KNOWN_ISSUES and ALPHA item 7 said a form with `method=put` or `delete` was logged and dropped,
where a browser reads any method other than `post` and `dialog` as GET. Checked on staging first: both
submit paths already sent those as GET (Blitz's own submit parses an unknown method as GET, and the
shell's scripted submit only marks `post`), so the documents were stale. The check found a real gap
beside it: a script's `requestSubmit()` or `submit()` on a `method=dialog` form queued a GET navigation,
where Blitz's click path, like a browser, navigates nowhere.

How: `queue_form_submit` (a script's submit) and `queue_file_form` (a `file:` form's submit) read the
method once; `dialog` returns before anything is queued, `post` is a POST, and anything else is a GET
whose query the shell builds from the form, dropping the action's own query, as for `method=get`. The
shell's navigation sink still ignores a method other than GET and POST, now with a comment saying no
form produces one. KNOWN_ISSUES and ALPHA item 7 say what happens.

Not covered: a dialog form does not close its `<dialog>` or set `returnValue`; the dialog element
itself has no behaviour in this engine yet.

Ceiling: nothing new is queued or grown.

Verify: `crates/meow-shell/tests/form_methods.rs`: `a_click_sends_put_delete_and_unknown_methods_as_get`
and `a_script_sends_put_delete_and_unknown_methods_as_get` (`put`, `delete`, `PUT`, `Delete`, `patch`,
`bogus`: each a GET to the action with `q=a+b` and without the action's own query) pass on staging and
after, pinning the behaviour the documents now state; `a_dialog_form_navigates_nowhere` was RED on
staging (the scripted submit queued `/save?q=a+b`) and is GREEN after. `scripts/gate.sh` prints
`GATE ok`.
## D452: Real input reaches the page through winit

Why: the wheel and key tests drive the document with Blitz's own events; nothing showed that winit's
events, the ones a person's hand makes, get through the shell's `window_event` and blitz-shell's
translation to the page (ALPHA item 6).

How: `meow-shell --frames N --input-probe <page>` paints the page, lets its scripts run (the probe page
`tests/fixtures/input_probe.html` focuses its `<input id=probe>`), and after the second frame feeds its
own `window_event` the winit events of `input_probe::probe_events`: a `PointerMoved` to the window's
middle (so the page under it has the hover a wheel scrolls), a `MouseWheel` of five lines down, and
`KeyboardInput` presses and releases for m, e, o, w, built as winit builds them (`KeyEvent`'s fields
are public in winit 0.31). They take every step real input takes: the shell's own key handling, then
blitz-shell's. After the third frame it prints `input-probe: scrolled=<y> typed=<text>`
(`input_probe::probe_report`). `scripts/headless_input.sh`, built on `headless_window.sh`, runs that
under its own headless weston with `--frames 4` and fails unless the shell exits 0, prints exactly one
probe line, `y` is above 0 and the input holds exactly `meow`. `--input-probe` without `--frames` is a
usage error.

Not covered: the run itself needs weston and a GPU, so it is not in the gate; the window-free parts are.

Ceiling: a fixed handful of events, once per run; nothing a page can trigger.

Verify: `crates/meow-shell/tests/input_probe.rs` (the probe's events move the pointer, turn the wheel
down and spell `meow` in presses with text and releases without; the report reads the probe page's
scroll and its focused input, `scrolled=0 typed=` at first and a scroll past 0 with `typed=meow` after
the same input as Blitz events). Run on a machine with weston: `scripts/headless_input.sh` prints
`headless_input: PROVED scrolled=<y> typed=meow …` and exits 0. `scripts/gate.sh` prints `GATE ok`.
Date: 2026-12-20.

## D436: Raw HMAC keys for `crypto.subtle`

A page checking an HS256 token can import a raw secret and verify the signature in a secure context.
HMAC reuses the native SHA digests. Import hashes oversized keys and copies shorter keys into a
zero-padded block. A page-local WeakMap holds 64 or 128 bytes per live key under the page's memory
budget. No key is persisted, and export still rejects even for an extractable key.

Verification folds the length difference and every byte difference into one result without an early
exit. JavaScript provides no runtime timing guarantee.

`crates/meow-shell/tests/subtle_digest.rs` covers RFC 4231 case 1 for SHA-256 and SHA-512, a changed
tag, unsupported export and invalid key usage.
Date: 2026-12-21.
## D440: Script cookies use the real jar

Why: `document.cookie` was a stub (the getter read `""`, a write was dropped), so a page's cookie-based
login check, double-submit CSRF token or consent banner read an empty jar and could never set a cookie.

How: the shell installs a `meow_js::CookieProvider` on the window thread at startup
(`store::use_cookie_jar`, beside `use_profile_storage`), pointing at `meow_net::document_cookie` and
`meow_net::set_document_cookie`. meow-js never reaches for the jar itself: with no provider (the debug
tool, a test that did not ask) the getter reads `""` and a write goes nowhere. The document's loaded
address names the cookies, as it names the requests that carry them. Only an http(s) document has cookies;
`data:`, `file:`, `about:` and `blob:` documents read `""` and their writes are dropped. The read is the
snapshot a request to the document's URL takes (`hop_cookie_snapshot`) with the jar's own sending rules
applied (domain, path, `Secure` on https or loopback as `cookie_store` sends it), less every `HttpOnly`
cookie, longest path first and otherwise in acceptance order. A write is filed into the jar that document's
requests use as a `Set-Cookie` from its URL would be: snapshot, insert, then the public-suffix, prefix and
`SameSite=None` drops, the clobber restore and the per-site cap. Three rules apply to a script alone: a write
naming `HttpOnly` is dropped whole, and so is one whose key holds an `HttpOnly` cookie;
`Secure` from a document the jar does not count as secure is dropped whole too (RFC 6265bis 5.6 refuses
`Secure` over an insecure channel), so an http page cannot plant a cookie its host's https requests carry.
The filed value goes through `absolute_expiry`, so a `Max-Age` write is an `Expires` in the saved file, and
a write that files a cookie calls `cookies_changed`, so the debounced writer saves it without waiting for
exit — both as the response path files a server's cookie. For that to be
readable, `keep_cookie_attributes` now refiles a response's `HttpOnly` cookies too, as it already did for
`Secure` and `SameSite` ones (ureq's filing drops all three).

Not covered: there are no frame documents, so "a cross-site frame" is tested as a document on the other
site, which reads none of this site's cookies and cannot write into it with `Domain=`. There is no sandbox
flag, so a sandboxed document is not told apart. A write over http with `Secure` from a non-loopback document
is refused whole, which is stricter than the response path: a server's `Secure` `Set-Cookie` over http is
filed and the jar withholds it from http requests, while a script write can only be its own document's, so it
is dropped rather than stored for a later https request.

Ceiling: one write is at most `MAX_SCRIPT_COOKIE_BYTES` (8192) bytes, refused before parsing; each read and
write takes the jar lock once for a snapshot bounded by the per-site cookie cap and `MAX_PATH_PROBES`; the
per-site count and byte caps bound what a page can leave in the jar, and the script budget bounds how many
writes it can make.

Verify: `crates/meow-js/tests/document_cookie.rs` was RED first (no provider, no jar functions) and GREEN
after: a page's write is read back and sent on its next fetch and a `Max-Age=0` write removes it; a server's
`HttpOnly` cookie is hidden from the page, cannot be overwritten, and a script's `HttpOnly` write is
dropped; another site reads none of this site's cookies; opaque documents read `""`; no provider means no
jar. `crates/meow-shell/tests/document_cookie_jar.rs` shows the shell's page builder writes into the network
jar once `use_cookie_jar` ran. `a_script_write_is_saved_through_the_debounced_writer_and_loads_back` (in
`crates/meow-net/src/cookie_persist.rs`) was RED first — 10 s passed and the debounced writer never saved the
script's cookie — and GREEN after: a `Max-Age` write reaches the file with an `Expires`, and a fresh jar loads
it back. `a_secure_write_on_an_http_page_files_nothing_and_on_https_files_it` was RED first (the http write
was filed) and GREEN after. `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D
warnings` pass.
Date: 2026-12-20.

## D470: a page-started top-level navigation is judged on every hop, before a jar is chosen

Why: the top-level judgement — the entry URL in `send_start`, each redirect hop in the hop loop — ran in
the plain `Jar::TopLevel` arm only. A hop that changed jar (a cross-site hop, or one to a host the user
accepted a certificate for) built its own agent and skipped the check. Off a proxy the connector still
refused a local dial, but behind a proxy the connection is to the proxy, which the connector lets
through, so the name check was the only judgement left and two arms had none: a public page answered
`302` towards `http://127.0.0.1:PORT/` in a proxy setup reached this machine.

How: the check moved above the `match route.jar`, so every hop of a page-started navigation asks the
same question with the same wording before its jar is chosen; a load the user starts names no initiator
and is still never judged. Same map, same refusal, no new reason; the check resolves the hop's own
name, so it costs one lookup per hop, bounded by the hop cap. The user-visible effect: a public page
linking to a LAN device whose certificate the user accepted (a router on 192.168.x) is now refused,
where it loaded before; typing that address still works.

Verify: `crates/meow-net/tests/redirect_proxy.rs` was RED on staging first
(`a_proxied_redirect_hop_cannot_carry_a_page_started_navigation_to_this_machine`: the proxy forwarded
the hop and the loopback server took the request) and GREEN after: a public page's `302` towards a
loopback address behind a proxy is refused with the public-page wording and the loopback server logs no
request. The hop, accepted-host, mixed-content and navigation tests stay green.
## D482: Legacy cookies load as HttpOnly

Before script cookies used the shared jar, ureq's response conversion could drop `HttpOnly` from
saved cookies. A v1 line without the flag cannot tell us whether the server intended script access.
Load every valid v1 cookie as `HttpOnly`. Requests still send these cookies under the usual rules,
while scripts lose read and write access even to legacy cookies that were intentionally script-visible.
A server can restore script access by replacing the cookie.

Write v2 on the next save and load v2 cookies with the attributes recorded in the file. The cookie
persistence regression checks the legacy flag, the rewritten header and cookie, and the round trip
of a v2 cookie without `HttpOnly`.
## D484: A launch's reopen is one decision in `Session::launch_restore`

Why: whether a launch reopened the last run's tabs was `main.rs`'s own inline code — the ownership
lock, `after_crash`, `was_unclean`, `set_aside` and `load` interleaved in the startup path with no
test (ALPHA item 6), so nothing proved which tabs a second run reopened, and a change to any branch
could reopen the dead run's tabs with nothing to catch it.

How: `meow-shell::session::Session::launch_restore(owner, crash_newer, unclean)` returns a `Launch`:
the tabs to reopen, in saved order, and whether the title warns. A launch that does not own the
session reopens nothing; a crash report newer than the save, or the run marker a killed run left,
reopens nothing and warns. A clean session returns every saved URL in order. The saved list can
exceed `MAX_OPEN_TABS` because a save includes both open tabs and URLs still queued for restore.
`main` computes the three inputs once, before `set_aside` moves the file, then keeps its own two
`meow-shell:` lines and passes `restore.tabs` to `start_restore`. The warning rides in every window
title the shell sets (`window_title`, used by `refresh_title` and the paste path) as
`<title> — the last run crashed; its tabs were not reopened` (or "did not exit cleanly").

Not covered: the title's wording is not asserted end to end — that needs a real window; the test
holds the decision's output, not the drawn title.

Ceiling: the session read is capped at `SESSION_MAX_BYTES` (512 KiB). Startup fetches only the first
`MAX_TABS` (16) URLs and keeps the rest queued for the next save.

Verify: `crates/meow-shell/tests/session.rs` was RED first (no `launch_restore`) and GREEN after:
`a_clean_session_reopens_its_tabs_in_order`, `a_newer_crash_report_reopens_none_and_says_so`,
`a_non_owner_reopens_none`; inverting the crash branch
(`if false && (crash_newer || unclean)`) made the crash test fail at "none of the dead run's tabs
reopens", and the revert turned it green. `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings` are clean.
The regression test `a_saved_list_past_the_tab_cap_reopens_whole` checks that a clean launch
returns all saved URLs above the live tab cap.
Date: 2026-12-21.

## D481: WebSocket handshakes use the first-party cookie jar

Use the same site comparison as fetch. A cross-site handshake carries no cookies, including
`SameSite=Strict`. A same-site handshake reads the jar a fetch to the socket host and port would
use, including the separate jar for a host with an accepted certificate. Host, path and expiry
restrict the matching cookies, and the handshake can carry `HttpOnly` cookies. Only `wss:` can
carry `Secure` cookies, evaluated after the HSTS upgrade. Omit the header when no cookies match.
## D489: a conic gradient starts at three o'clock, as the spec says, and refuses a non-finite angle

Why: `createConicGradient` mapped the shader's x axis to twelve o'clock, so every sweep sat a quarter
turn away from what the canvas spec says (zero at three o'clock, angles turning clockwise on screen),
and a test pinned the wrong behaviour. A non-finite start angle or centre built a gradient that
`styleList` dropped for conic only, so a page's mistake drew nothing where `createLinearGradient` and
`createRadialGradient` throw.

How: the sweep transform is a plain rotation, `Transform::from_row(cos, sin, -sin, cos, x, y)` — the
shader's x axis is the start ray and its sweep turns that way with y down, so the page's angle maps
straight through. `createConicGradient` throws `TypeError` on a non-finite or missing argument, as the
other gradient constructors do, and the conic-only guard in `styleList` is gone; the native still
refuses a non-finite transform, so a style whose coordinates are changed after construction fails
closed and draws nothing.

Verify: `crates/meow-js/tests/canvas.rs` was RED on staging first (right of centre at angle 0 was
`126,129,0` and straight down was the green stop; `createConicGradient(NaN, 0, 0)` threw nothing) and
GREEN after: at angle 0 the right side is red-dominant and straight down is between red and green; at a
quarter-turn start angle the red ray is straight down and the right side is no longer red; a NaN angle,
an infinite centre and a missing argument each throw `TypeError` while a valid single-stop gradient
still paints.
Date: 2026-12-21.

## D502: A font and a worker are held to the page's CSP, and a policy naming only them is kept

`ScriptPolicy::parse` kept a policy only when it named a directive this build judged, and `font-src`
and `worker-src` were not judged: a page under `font-src 'none'` or `worker-src 'none'` fetched the
font and started the worker anyway, and the header was dropped whole, so nothing else in it held
either. That is looser than the policy the page sent, where the rules demand fail closed.

How: `font-src` is parsed, falling back to `default-src`, and judged in the provider before a font's
request goes out and again on every redirect hop, as `img-src` and `style-src` are. The kind is read
from the request, not guessed from a URL: `vendor/blitz-dom`'s `font_request` stamps an `@font-face`
fetch with `font/*,*/*;q=0.8`, the way `image_request` and `stylesheet_request` stamp theirs, so a
CDN's extension-less path and a `data:` face are fonts by their mark. `worker-src` is parsed, falling
back to `child-src` and then `default-src`, and `workerStart` consults it before a thread or a
runtime is made; the page's `script-src` list still holds the worker as it did. The keep list in
`ScriptPolicy::parse` now counts both, so a policy naming only `font-src` or `worker-src` restricts
its kind instead of being dropped.

Nothing looser: an unparseable list is still an empty source list and refuses every font or worker of
that kind, and no cap moves — a font body is still `MAX_BODY_BYTES`, workers still stop at
`MAX_WORKERS`, and the image and body budgets are untouched.

Verify: `crates/meow-net/tests/it/csp_policy.rs` and `csp_kinds.rs` hold a font to `font-src 'none'`,
`default-src 'none'`, a listed host and a `font-src`-only policy, and a worker to `worker-src 'none'`,
`child-src 'none'`, `default-src 'none'` and `'self'`; `crates/meow-net/tests/it/provider.rs` proves a
font redirect to a host `font-src` does not list is refused before its request while the listed host
is asked, and that a font is fetched under `img-src 'none'`;
`crates/meow-shell/tests/csp.rs` proves the font server takes no request under `font-src 'none'` where
a page without the header fetches the same font, and `crates/meow-js/tests/workers.rs` proves
`new Worker` throws a `SecurityError` and no script is fetched under `worker-src 'none'`, where
`'self'` admits it.
Date: 2026-12-21.

## D492: The input probe reports five steps, one report per step

Why: `--input-probe` fed winit's own pointer move, one wheel turn and three letters through the shell's
`window_event`, which left every "no real key press" row of docs/ALPHA.md open: the address bar's Enter, F1,
Ctrl+F and a key that scrolls. Typing into a field that a page script focused exercises no chord, no prompt
and no load, so the probe proved the keys reached the page and nothing about what the shell did with them.

How: the probe now runs five steps, one per frame, each sending its events through the shell's own
`window_event` and printing one line the frame after (the address step's line three frames after Enter):
a pointer move, a wheel turn and m-e-o-w; a click on the page and PageDown; Ctrl+F, `meow` and Enter; Esc and
F1; Ctrl+L, a typed address and Enter. The click comes before PageDown so the focused `<input>` does not take
the key, and Esc comes before F1 so the find prompt is closed. Ctrl+L seeds the entry with the page's own URL
and selects it, so the step sends one ArrowRight to collapse that selection to its end and types a query
(`?probe=1`) rather than a whole address: the URL the load lands on is the page's file with a query only that
entry could have produced. Typing `meow://bookmarks` was tried first and came back "Cannot load page" — an
internal page is a key, not an address — so the probe proves the typed-address path on a page that loads.
`scripts/headless_input.sh` reads all five lines, one each, and fails unless the wheel and PageDown moved the
viewport past each other, the input holds the typed word, find found its one match, F1's title is the help
page and the address line's URL and title are what that load must give.

Verify: `cargo test --workspace --test input_probe` was RED on staging first (the new tests could not compile
with no report builders) and GREEN after with 6 tests; `bash scripts/headless_input.sh` under its own headless
weston prints `PROVED scrolled=100 page-down=616.6 find='find: meow (1/1)' f1='Help — input_probe.html'
url=file:///…/input_probe.html?probe=1 title='input probe — input_probe.html'` on the Intel Iris Xe Vulkan
adapter, exit 0.
Date: 2026-12-21.

## D495: Heavy pages run their scripts to the end

Why: BBC News spent about 5 s executing scripts and the shared page budget interrupted two of
its largest bundles (finding 014). The window now paints and takes input between script slices,
so the ordinary page budget can stop cutting off a load that needs several turns.

How: finite slices charge their calls to a separate 30 s load allowance through
`DOMContentLoaded` and `load`. That gives six times the observed BBC execution time while bounding
queues of individually short scripts. Each call still has the 2 s interrupt guard. The allowance
carries across slices without idle refill. Classic and module evaluation, their microtasks, error
and lifecycle dispatch, and added-script passes use the load allowance when called inside a finite
slice. The callback deadline refresh uses the deadline of whichever allowance supplied the call.
The one-call runner, between-turn and post-load calls (including timer and event dispatch), page
idle refill, and the module-prefetch deadline retain their existing budget rules. Script ordering,
the six-at-a-time fetch, and tree checks after each window slice stay as before.

Not covered: a new BBC News measurement, or yielding within a single script. A slice can still
occupy a turn for the duration of the script it started.
Date: 2026-12-21.

## D493: scrollIntoView honors viewport block alignment

Why: pages that request centered or nearest alignment need the viewport to land at a different
offset than start alignment.

How: the prelude passes the block mode to the native. The native computes a viewport-relative
delta from the existing layout. Nearest uses the closer edge when both edge deltas point in the
same direction, so a fully visible box or one spanning the viewport stays put. Blitz clamps the
instant scroll to the viewport's scrollable range.

Verify: `crates/meow-shell/tests/find_scroll.rs` checks the offsets for all four modes, the
default for an options object, and the legacy `false` argument through the JavaScript entry point.
## D488: A title keeps its zero-width non-joiner

Why: the title filter stripped U+200B..=U+200C from a page's title, so a Persian or Indic title lost
the zero-width non-joiner that spells its letters and read as a different word. U+200D was already
kept for joined emoji; U+200C is the same kind of character — it shapes a letter, it does not reorder
or hide text the way a bidi control does.

How: only U+200B out of that range is stripped. The filter still drops U+00AD, U+061C,
U+200E..=U+200F, U+202A..=U+202E, U+2060..=U+2064, U+2066..=U+2069 and U+FEFF.

Not covered: U+200C is zero-width, so a Latin title can still be made to look like another word with
it (the kept U+200D has the same property); the window title is display-only text and a page's title
was never a security boundary. The other zero-width and bidi characters listed are still dropped.

Ceiling: no loop or allocation beyond the existing per-character filter, and the title is cut at
`TITLE_MAX` characters either way, so a page cannot grow the title past that.

Verify: `crates/meow-nav/tests/page_meta.rs` was RED first (the Persian title came back without its
U+200C bytes) and GREEN after: `a_zero_width_non_joiner_is_part_of_the_title` holds a Persian title
to its exact bytes, keeps U+200D, and still sees U+200B, U+202E and U+FEFF dropped;
`invisible_controls_are_not_shown_in_a_title` no longer claims U+200C is dropped. `cargo fmt --all
--check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.
Date: 2026-12-21.

## D503: A database file the page cannot parse is kept beside the next save

`indexedDB` reads a site's file once, and a body the prelude cannot parse was thrown away: the page
went on with an empty set and its next save wrote over the file, so one damaged file cost the site
everything it had stored. `localStorage` already avoids this by keeping a corrupt file, and the same
loss was reachable here.

The prelude reports the failed parse back (`idbLoaded`), and the document remembers the file. On the
next save — including a save that leaves the site with no databases — the file is renamed to
`<file>.bad` first, with one `meow-js: indexedDB:` line on stderr naming it, and only then written or
removed. If the rename fails the save is refused and retried like any failed write, so the bytes are
never overwritten without a copy. The keep happens once per document (the marker is cleared on
success), a `.bad` file is never read again and is not counted against the site's or the total quota,
and no size limit moves.

Verify: `crates/meow-js/tests/indexeddb_disk.rs` was RED first (the `.bad` file did not exist) and
GREEN after: a file whose body is not JSON loads as an empty set, the page's next save writes normally
with the damaged bytes kept beside it, a clean file is never copied, and a second save leaves the one
kept copy untouched.
Date: 2026-12-21.

## D499: A module on another origin runs on a CORS answer that allows the page

Why: the module loader refused every module on another origin, because it made no CORS request and had
no answer to judge. That is how github.com and bbc.com/news broke: both put their bundles on another
host (`githubassets.com`, `api.bbc.com`), so their module scripts failed with "… is another origin, and
cross-origin modules are not loaded" and the pages ran none of them. Fen chose to fetch those modules
the way a browser does, rather than keep the refusal.

How: a module on another http(s) origin is fetched through `meow_net::fetch_cors`, the same check the
page's `fetch()` makes: the request names the page's `Origin`, carries no cookie on any hop, and the
answer is read only when its `Access-Control-Allow-Origin` is `*` or the page's origin. The CORS answer
is the boundary because a module's bytes are code another origin chose to send, so only that origin can
say which pages may run it; this build cannot vouch for it by any other means. A missing
`Access-Control-Allow-Origin` is a refusal: the module does not run, the error names the origin that
refused, and it is not tried again (no retry, no second fetch without CORS). `fetch_module` and the
static prefetch both take that path, and an external module script's `src` (the engine's script fetch)
and a module the page adds carry the same flag, so every way to a cross-origin module makes the CORS
request. Same-origin and `data:` modules keep their paths, a `file:` page still reads only its own
folder, `script-src` still refuses before any request leaves, and the module caps (`MAX_MODULES`,
`MAX_MODULE_BYTES`, the live fetch bound) are unchanged.

Verify: `crates/meow-js/tests/modules.rs` was RED first —
`a_cross_origin_module_runs_on_an_answer_that_allows_the_page` failed with the same "another origin"
refusals the compat runs logged — and GREEN after: that test (a `src` and an import from a second
loopback port answering `Access-Control-Allow-Origin: *` both run, and the module's export reads),
`a_cross_origin_module_without_the_answer_does_not_run_and_the_page_keeps_going` (no header: neither
runs, the failure names the origin, the page's own module still runs),
`a_script_src_self_page_never_reaches_the_other_origin` (`script-src 'self'` sends no request to the
second server), and `a_file_page_still_refuses_a_module_from_another_origin` (no request either).
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets` and the meow-js test files are clean.
Date: 2026-12-21.

## D498: a surface that presents nothing for 180 frames in a row ends the run

Why: skipping a frame whose surface handed out no texture is what keeps a resize or a workspace switch
from closing the browser, but with no bound it also keeps a surface that never comes back from being
noticed: the shell exits only on `present_result`, and a skipped frame reports nothing, so a window whose
surfaces stay `Outdated`/`Lost` sits blank until Ctrl+C.

How: `PresentWatch`, beside `frame_outcome` in the vendored Vello renderer, counts the frames in a row
that failed fast. A frame that reaches the screen clears the count; the 180th fast failure in a row
answers a named reason, which `present_result` carries to the shell's existing exit path (the
`present failed:` line on stderr and exit 1). A resize or workspace switch recovers within a frame or
two, and an occluded window draws none at all on X11, but Wayland never sends `Occluded` (winit says
it is unsupported there), so a window on another workspace or minimised keeps rendering and each
acquire of its hidden surface times out after wgpu's 1 s frame timeout. `GetCurrentSurfaceTextureErr`
is a unit type, so a timeout cannot be told apart from `Outdated`/`Lost` by its value: the renderer
times `target_texture_view` and `maybe_blit_and_present` with `Instant` (the latter acquires the
surface itself when there is an intermediate texture) and passes the elapsed time into
`PresentWatch::step`. A `SurfaceUnavailable` that took at least 500 ms is the acquire timeout: it
returns `None` and leaves the count unchanged, so a hidden animating page never ends the run; only
fast failures count. The count is one `u32`, one increment per fast-failed frame and two `Instant`
reads: no timer, no new thread, nothing a page can grow.

Verify: `crates/meow-shell/tests/present_outcome.rs` was RED first (the watch, the limit and the reason
did not exist, an unresolved import) and GREEN after: the limit-th fast unavailable step answers the
reason, one step fewer does not, a presented frame clears the count, `RenderFailed`/`PollFailed` keep
their own immediate reasons, and the reason names the same number as the limit. The review fix added
`a_hidden_window_whose_acquire_times_out_never_ends_the_run` (RED first: the 180th 1000 ms step ended
the run; GREEN after: 10× the limit slow steps all answer `None`, then the limit-th fast step answers
the reason) and `a_slow_acquire_leaves_the_fast_failure_count_where_it_was` (fast failures before a
run of slow timeouts still reach the limit). The existing `window_present_result` case in
`crates/meow-shell/tests/failure_paths.rs` proves any reason `present_result` reports prints
`meow-shell: present failed: <reason>` and exits 1.
Date: 2026-12-21.

## D480: Validate cookies on every redirect hop

ureq 3.6 stores response cookies inside its redirect loop before middleware sees the returned
response. Its redirect history records URIs, so it cannot supply the intermediate headers for
cookie validation. Keep the existing manual loop and require `max_redirects(0)` on each GET and POST
request it issues, even if the supplied agent allows redirects. Each response's cookies go through
the existing public-suffix check before the loop follows its Location. The same loop owns the
20-redirect limit, Referer and mixed-content checks.

Coverage: the proxy stub checks two redirects for both `co.uk` and `github.io`, including an ordinary
host cookie on the intermediate request. The cookies integration suite checks the redirect limit.
## D505: A `Secure` cookie must arrive over a secure channel

Why: RFC 6265bis 5.6 ignores whole a `Secure` `Set-Cookie` that arrives over a channel that is not a
secure context. `keep_cookie_attributes` filed the flag whatever the channel was, `cap_cookies`
counted it, and `restore_clobbered_cookies` only undid an http overwrite of a cookie already marked
`Secure`, so a response over plain http could plant one fresh, and the host's later https requests
then carried it: cookie fixation, with the value the plain channel chose.

How: `secure_channel(url)` reads https, or http on loopback — a `localhost` host or a loopback
address — through `document_cookie::secure_context`, the function the page's own script write already
uses, so the response path and the script path cannot drift; a URL it cannot read is not secure, so
the cookie is refused and the request is never failed. `secure_over_insecure` reads `Secure` with the
jar's own parser, as the prefix rules do. `drop_insecure_secure_cookies` takes the value out of the
jar in `send`, before `keep_cookie_attributes` files the flag back, before `restore_clobbered_cookies`
could put it back and before `cap_cookies` counts it; `keep_cookie_attributes`, `cap_cookies` and
`file_hop_cookies` skip the header themselves (a hop files by hand and the drop in `send` never sees
its jar), and `restore_clobbered_cookies` treats a refused-channel header as a refused header, so the
cookie it replaced is put back.

Not covered: the loopback exception is what browsers do (a secure context), not what the draft's 5.6
literally says (the scheme must be https). A `.localhost` subdomain or an IPv4-mapped loopback address
is not loopback by the shared script parser either, so both paths treat them as plain and the two
rules stay identical. The proxy tests' http overwrite case moved to `tests/it/cookies.rs`.

Ceiling: no loop, retry or recursion past the response's own `Set-Cookie` headers, which the existing
cap bounds; no cap is raised, bypassed or dropped. The one hostile-page case — an http response
planting a `Secure` cookie that its host's https requests would carry — is the case the tests prove is
refused.

Verify: `an_http_response_cannot_plant_a_secure_cookie_for_its_hosts_https_requests` in
`crates/meow-net/tests/it/cookies.rs` was RED first (the https request carried `sp_plant=1`) and GREEN
after; `an_https_response_keeps_its_secure_cookie`, `an_http_loopback_response_keeps_its_secure_cookie`
and `an_http_response_cannot_replace_an_https_secure_cookie` prove nothing else moved;
`a_secure_cookie_from_a_plain_http_response_is_ignored` and `https_and_loopback_http_are_secure_channels`
in `crates/meow-net/src/lib.rs` hold the unit path and the channel table.
Date: 2026-12-21.

## D451: A file input asks the user for its files

Why: `<input type=file>` had no picker (ALPHA item 7), so every upload form sent the empty file a
browser sends with nothing chosen (D355), and no file could reach a server.

How: a user's click on a file input, on a `<label>` bound to one, or Enter or Space on a focused one,
when no listener prevented the click, asks the chooser (`file_picker::choose`). In a window that is
blitz-shell's `open_file_dialog`: rfd 0.17's xdg-desktop-portal `FileChooser` over D-Bus, with zenity as
rfd's own fallback, both already in the build. `multiple` lets more than one file be chosen; `accept`
becomes a filter of extensions (`.pdf` as is, a known media type as its extensions, `image/*`,
`audio/*` and `video/*` as their common ones; a token the table does not know adds nothing, and an
`accept` with nothing known is any file). The chosen files are kept by the shell, keyed by document and
input (`interact::set_chosen_files`); `form_data` sends one entry per file, and multipart sends each with
its name and the media type its extension stands for (`application/octet-stream` when unknown). When
neither the portal (a session bus with its service installed) nor zenity is there, the window asks for a
path in the address field ("Choose a file:", `;` between paths with `multiple`) and hands it to
`PageDoc::attach_files`, which takes only regular files, and only for the document the prompt was opened
on. Chosen files replace the input's; a cancel keeps them. `input` and `change` then fire at the input.

The page never names a file and never sees where one lives: a script's `click()` on the input or its
label opens nothing (no user activation; the prelude already refused the input's own `click()`), a
`value` the page writes is never read for a file input, and what the page reads as `value` is
`C:\fakepath\` and the first file's name, the string every browser reports, chosen over the bare name
for compatibility with pages that strip that prefix. At most 64 files and 64 MiB together are taken from
one choice; the rest is left out with a line on stderr.

Not covered: `input.files` and `File` objects for scripts; a script writing `value = ""` does not clear
the choice; `getAttribute('value')` shows the fake path, where a browser shows the markup's attribute; the
dialog blocks the event loop while it is open, as Blitz's own file-input code does; drag and drop.

Ceiling: one entry per file input the user chose for, each at most 64 paths, dropped with the document.

Verify: `crates/meow-shell/tests/file_picker.rs` (a chooser hook stands in for the dialog) did not compile
before (no `file_picker`, `take_file_prompt` or `attach_files`) and passes after: a click asks once with
the `accept` extensions and the form sends `photo.png` as `image/png` with its bytes and no directory;
`multiple` sends both files and a single input only the first; a script's click on the input or its
label never asks, and a page-written `value` names no file; the page reads `C:\fakepath\report.pdf` in
`change`, after `input`; a cancel keeps the last choice; with no chooser the prompt is asked for once, a
folder and a missing path are refused, and a typed file is sent; `accept` maps to extensions. A unit test
in `main.rs` covers the prompt's title and editing. The existing `file_fields.rs`, `post_forms.rs` and
`file_forms.rs` tests pass unchanged. `scripts/gate.sh` prints `GATE ok`. The real dialog is checked by
hand on a desktop.
Date: 2026-12-20.

## D509: A module script's data: src runs

Why: `<script type="module" src="data:text/javascript,…">` was refused with "data scripts are not loaded
from this page", though the same URL as an import ran. `collect` sent every external `src` through the
script fetch, which reads only http(s) and a file page's own files; the module loader already decodes a
`data:` module (`modules::data_module`) and `modules::refusal` allows one.

How: `collect` fills such a script's slot from the module loader's `data:` decode
(`modules::data_script`, the same media-type rule and the same body cap as a `data:` import), and
`fetch_keys` leaves it out, so the prefetch neither starts nor waits on a fetch for it. Its body counts
against `MAX_EXTERNAL_SCRIPTS` and `MAX_EXTERNAL_BYTES` with the fetched ones. The page's `script-src`
still judges it in `plan_scripts` (`allowed_by_policy`), so a policy without `data:` refuses it as it
refuses a `data:` import. A classic script's `data:` src stays refused, by the fetch as before.

Ceiling: nothing new can grow. The body is bounded by the existing per-body cap and the existing
per-page script caps, and no fetch is started.

Verify: `crates/meow-js/tests/data_module_script.rs` was RED first (4 of 5 failed: the module did not
run, its import did not run, the policy case with `data:` did not run, and a `text/plain` body gave the
fetch's refusal rather than "not JavaScript") and GREEN after; `crates/meow-js/tests/data_modules.rs`
stays green.
Date: 2026-12-21.

## D443: An innerHTML call stops at the budget

Why: one `innerHTML` (`setHtml`) call ran Blitz's `set_inner_html` to its end inside a single native call,
which the script budget cannot interrupt (QuickJS's interrupt handler only fires between JS instructions).
The D66 input cap and the D200 node-budget refusal bound how much one call can build, but the heaviest call
the node budget still admits (16 KiB whose paragraphs reopen 42 formatting elements each, about 78 000
nodes) took 411 ms in a debug build past any deadline (KNOWN_ISSUES J2, ALPHA item 2).

How: `setHtml` now parses through `set_inner_html_until` instead of Blitz's `set_inner_html`. It uses the
same parser and options Blitz's HTML provider uses (`blitz_html::DocumentHtmlParser` as html5ever's sink,
`parse_fragment_for_element` in the element's context), but feeds the markup 512 bytes at a time
(`HTML_PIECE`) and checks the script deadline before each piece. html5ever builds the fragment under its own
root beside the document's, so the parse comes first and the swap after: a parse that finishes replaces the
element's children with the fragment's and drops the root; a parse the deadline cuts drops the root and
everything under it, and the call throws `script budget exceeded`. The element is then **untouched**, not
whole: the page sees the state it had before the call, the same state a throw at the native's entry leaves,
and nothing half-built is ever in the tree, whereas making it whole would mean finishing exactly the work
the budget is there to stop. The depth precheck, node estimate, post-parse depth measure and node charge
around the parse are unchanged. meow-js now depends on blitz-html and html5ever directly (both already in
the workspace at their pins, through meow-shell and meow-cli); the lockfile gains one line.

Not covered: `setText` and `setAttr` still run to the end of one call (their 1 MiB input cap is the bound).

Ceiling: the overrun past the deadline is one 512-byte piece's parse, about 13 ms in a debug build for the
heaviest admitted markup; nothing new is kept.

Verify: `crates/meow-js/tests/inner_html_budget.rs` was RED first on staging ("a call ten times over its
budget finished") and GREEN after, 10 runs in a row: with a script budget a tenth of the whole parse's time
the call throws in under half that time, the element keeps its old child, the tree has exactly the nodes it
had, and the next write with a fresh budget lands. `scripts/gate.sh` prints `GATE ok`.
Date: 2026-12-20.

## D511: Smooth scrolling is the shell's

Why: every scroll the shell made jumped: a scroll key moved the viewport a whole page in one frame
(ALPHA.md "Missing for daily use" item 6).

How: `smooth_scroll::ScrollAnimator` is one glide of the viewport's y offset, an ease-out cubic over
150 ms sampled on the event loop's frame clock. Its first sample is taken at the request, so a key shows
on the next paint, and the last sample lands exactly on the target. `PageDoc::scroll_smooth` (the scroll
keys) and `PageDoc::glide_to` start a glide, or retarget the running one from where it stands, so a held
key never queues; the target is held to the scroll range first, and every sample is clamped to it again.
`advance_scroll` takes a sample, fires the page's `scroll` when the offset moved, and fires one
`scrollend` at the document and window when the glide ends. `about_to_wait` takes a sample every turn
and wakes the loop one frame later only while a glide runs (`next_scroll_frame`), so an idle page asks
for no frames. A script's `scrollTo`/`scrollBy` stays an instant move, `behavior: 'smooth'` included,
because `window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move` (`js_events.rs`) pins
it so; that move ends a running glide where it lands.

Not covered, and recorded in KNOWN_ISSUES: a script's `behavior: 'smooth'`, the wheel (still
blitz-shell's), fragment links and `scrollIntoView`, element scroll containers, and CSS
`scroll-behavior: smooth`, which stylo 0.25 does not parse for servo.

Ceiling: one animator per document and nothing queued; a glide ends 150 ms after its last request, and
the loop wakes at most once a frame while it runs.

Verify: `crates/meow-shell/tests/smooth_scroll.rs` (a glide ends exactly on its target, a second key
mid-way retargets it, both ends of the range hold, the page hears its `scroll` events and then one
`scrollend`, an idle page asks for no frames, and a script's move ends a running glide) and the curve's
unit tests in `crates/meow-shell/src/smooth_scroll.rs`, all driven by a clock the test advances;
`wheel_scroll.rs`, `wheel_event.rs` and `js_events.rs` stay green.
Date: 2026-12-21.

## D515: a removed node's recorded title, style and form work leaves the mutator

Why: the vendored blitz-dom mutator queues `<title>`, `<style>` and form-control nodes while they enter the
tree and flushes them when the mutator drops. A cut `innerHTML` parse (An innerHTML call stops at the budget)
drops its half-built fragment inside that same mutator, and `process_removed_subtree` never took the removed
nodes out of those queues. `flush()` then indexed a removed SlotMap key — `title_node` at `mutator.rs:1205`,
`process_style_element` at `document.rs:1450`, `reset_form_owner` at `form.rs:38` — and panicked, taking the
browser down. A page can trigger it on purpose by spending its script budget and then calling
`el.innerHTML` with a `<style>`/`<title>`/`<input>` in the first 512-byte piece.

How: `process_removed_subtree` in `vendor/blitz-dom/src/mutator.rs` now removes each removed node from
`style_nodes` and `form_nodes`, and clears `title_node` / `node_to_autofocus` when they name it. The stale
entry is removed where the node is, not hidden behind a `get_node` guard in `flush()`. No cap, budget,
cookie, storage or trust rule changes; `vendor/blitz-dom/VENDORED.md` records the change.

Verify: `crates/meow-js/tests/inner_html_budget.rs::a_cut_parse_with_recorded_nodes_leaves_nothing_stale`
was RED first on the old vendor (`invalid SlotMap key used` at `mutator.rs:1205`) and is GREEN, including
ten repeated runs; the element keeps its old child, the tree size, window title and stylesheet count stay
unchanged.
Date: 2026-12-21.

## D506: A move or a reload keeps how its history entry was reached for `SameSite=Strict`

Why: a history entry did not record the page that started the navigation that reached it, so a
Back/Forward move landed with no initiator (`move_next` passed `None`, and `land` stored that as
`reload_initiator`). RFC 6265bis 5.2 counts a reload as same-site only when the reloaded page was
itself reached by a same-site request, so after a move a page first reached cross-site was reloaded
with the site's `SameSite=Strict` cookies — the CSRF gap (audit-samesite-strict).

How: `meow-nav`'s `Entry` stores the initiator the entry was reached with (`History::push_reached`
and `History::replace` take it, and `Navigator::record` passes the load's own initiator). A
session-restored tab records none and behaves as before. `move_next` and `reload_next` pass the
target entry's value to the load as a SameSite-only initiator, a field of `Route` separate from
`initiator`. The rule in `send_start` that withholds `SameSite=Strict` cookies reads only that
field; `initiator` still decides the `Referer` and the private-network refusal, so a move or
move-reload names no initiator of its own: its `document.referrer` stays empty and it is not judged
by the private-network rule, as a typed load is not. No cap moves and no cookie a page's own
navigation could not reach is sent.

Verify: `crates/meow-nav/tests/history.rs` was RED first (`an_entry_keeps_how_it_was_reached_across_moves_and_a_reload`, `a_replaced_entry_takes_the_replacing_pages_initiator`: the methods and field did not exist) and `crates/meow-shell/tests/navigation.rs::a_reload_after_a_move_judges_the_strict_cookie_by_how_its_entry_was_reached` was RED with the old shell and net code (the move to `b.test` sent the Strict cookie) and GREEN after: the link sets the Strict cookie on `b.test`, Back then Forward and a reload carry no `Cookie` on `b.test`, the reload's `document.referrer` is empty, and a reload after a typed load of `b.test` still sends the cookie. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and the `history` and `navigation` test files are clean.
Date: 2026-12-21.

## D512: The gate fetches the conformance data it needs

Why: a fresh checkout could not be green. The conformance step reads the gitignored `ref/wpt` and
`ref/html5lib-tests` data, `scripts/gate.sh` only borrowed a main checkout's `ref/`, and without the data
the gate failed on `SKIP CONFORMANCE` unless `MEOW_ALLOW_SKIP=1` (D119; ALPHA.md "Before an alpha 1 tag"
item 4). `scripts/fetch-conformance-ref.sh` already fetched the pinned commits, but nothing ran it.

How: when either data directory is missing, no env var names another place, and `MEOW_ALLOW_SKIP` is not
1, the gate runs `scripts/fetch-conformance-ref.sh` before any other step; offline, it stops with one
`GATE fail conformance data` line that names the script and `MEOW_ALLOW_SKIP=1`. An env var naming a
directory that is not there fails at once with its own line rather than fetching somewhere else. The fetch
script keeps its name (the pin test in `crates/meow-conformance/src/lib.rs` reads it), stays a shallow,
sparse checkout of exactly `0f9391c` (WPT) and `c5495c5` (html5lib-tests), and is idempotent; it now
also checks that the checked-out commit is the pin, and removes its staging directory with a clear line
when the fetch fails.

Ceiling: two shallow, sparse fetches of fixed commits, at most once per checkout; nothing is fetched when
the data is there or the skip is set.

Verify: in a scratch copy of `scripts/` with no `ref/`, `bash scripts/gate.sh` printed the fetch note and
fetched both suites; with the proxy pointed at a closed port it printed `GATE fail conformance data: the
fetch failed (offline?)`; with `MEOW_ALLOW_SKIP=1` it fetched nothing. A second run of the fetch script
printed "already at" for both. With the data in place, the gate printed `CONFORMANCE ok html5lib=1161/1973`
and `CONFORMANCE ok html5lib-tokenizer=6793/6824`.
Date: 2026-12-21.

## D513: Scripts and fragment navigations glide too

Why: after D511 only the scroll keys glided. A page's own `scrollTo({ behavior: 'smooth' })`, its
`scrollIntoView({ behavior: 'smooth' })` and a `location.hash` jump still moved the viewport in one frame.

How: the pending script scroll carries the behavior of the last request in the tick (the prelude passes
`behavior === 'smooth'` to the native), and the shell's tick glides to a smooth one through the same
`PageDoc::glide_to` the keys use; a smooth `By` counts from where a running glide is going, so two in a
row add up. `scrollIntoView` with `behavior: 'smooth'` queues its distance as a smooth `By` (the
distance is `meow_js::scroll_into_view_delta`, split out of `scroll_into_view`, which still jumps for
the other behaviors). A fragment navigation the window routes (`fragment_navigation` in `main.rs`)
goes through `PageDoc::glide_to_fragment`: blitz-dom's fragment scroll runs, the jump is put back
before anything has heard it, and the same distance is glided. `'instant'`, `'auto'` and the
two-number form still jump and end a running glide where they land. The existing
`window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move` (`js_events.rs`), which pinned
`behavior: 'smooth'` as an instant move, now asks for `'instant'` in that step, with the orchestrator's
leave, and `scroll_into_view_honors_block_alignment` (`find_scroll.rs`) does the same in its one smooth
case, which checks alignment, not timing; the smooth cases have their own tests.

Not covered, and recorded in KNOWN_ISSUES: a clicked `#fragment` link (blitz-dom scrolls it itself while
it handles the click), the wheel, element scroll containers, and CSS `scroll-behavior`.

Ceiling: no new queue; the one pending script scroll and the one glide of D511.

Verify: `crates/meow-shell/tests/smooth_scroll.rs`: `a_smooth_script_scroll_to_glides_and_an_instant_one_jumps`,
`smooth_scroll_bys_add_up_from_the_running_target`, `a_smooth_scroll_into_view_glides_to_the_element`
and `a_fragment_navigation_glides`; `js_events.rs` and `interaction.rs` (the jumping `scroll_into_view`)
stay green.
Date: 2026-12-21.

## D510: Huge CSS lengths are clamped before layout

Why: a CSS length far outside what layout holds stopped debug builds in third-party debug asserts:
`padding:1e308px` tripped parley 0.14.0's line-break assert, and a grid or absolute page with a huge
offset or a `1000000%` margin tripped taffy 0.16.1's `ScrollableOverflow` assert. A release build laid
out garbage for the same pages, so a hostile page could make the window unusable in either build.

How: one shared clamp where computed values cross into layout. stylo_taffy 0.3.0-beta.7 is vendored
(`vendor/stylo_taffy/VENDORED.md`), and its conversion passes every length through `layout_px`
(+/-2^25 px, the range browsers lay out in; NaN becomes 0) and every percentage through
`layout_fraction` (+/-1,000,000%). That covers sizes, margins, paddings, borders, insets, gaps,
flex bases, grid tracks, `fit-content()` arguments and resolved `calc()` values. The text-layout
input, the width blitz-dom hands parley's line breaker, uses the same `layout_px`
(`vendor/blitz-dom/VENDORED.md`, fifth change). Values inside the range are untouched, so no
ordinary page lays out differently.

Ceiling: nothing grows. The clamp only narrows values, and no existing cap moves.

Verify: `huge_padding_text` and `huge_offsets_grid` in `crates/meow-corpus/tests/corpus.rs`
(`tests/corpus/huge-padding-text.html`, `tests/corpus/huge-offsets-grid.html`) were RED first in a
debug build (the parley `layout_max_advance` assert and the taffy `rect.left <= 0.0` assert) and GREEN
after; the rest of the corpus and the layout tests stay green.
Date: 2026-12-21.

## D496: The address bar suggests as you type

Why: an address or title can match several visits and bookmarks. The drawn address field has room to
show those matches and lets the user choose one with the keyboard or mouse.

How: the store ranks matches as before, keeps the best record per URL, and returns up to six rows
for the window. It reads only the two local store files, so typing sends no network requests. The
chrome draws clipped titles and URLs below the address row and uses the same row geometry for clicks.
Up and Down move the highlight without wrapping. Up from the first row returns to the typed text.
Enter opens the highlighted URL or the typed input, and clicking a row opens it directly. Escape
dismisses the dropdown first. Navigation, focus loss, and clicks away dismiss it as well. Dragging
selects using the field's existing caret positions, and double-click selects a word using the
same word boundaries as keyboard editing.

Not covered: network suggestions, changes to ranking, scrolling long field text, and the look on a
real screen.
## D516: Ctrl+Shift+B undoes its own last removal

Why: Ctrl+Shift+B removed the current page's bookmark with no way back — a mis-key on a page whose bookmark
held the only record of a long address lost it — and the title said "No bookmark removed" even when the
rewrite had failed and the record was still in the file.

How: `Store::unbookmark` answers `Option<Entry>` — the first record it removed, with the URL as saved, its
title and its own time — and the window keeps that record in an undo slot (`Shell.removed`, holding the page
URL the removal was made from). A Ctrl+Shift+B on that same page that finds nothing to remove puts the record
back through the new `Store::restore`, which writes it with the time it had, after every record of the same or
an older second, so a record removed from an ordered file lands where it left; the title says "Bookmark
restored". Ctrl+D and a successful removal on another page replace or clear the slot. A `None` is no longer
read as "nothing matched": `Store::is_bookmarked` asks the file, so a rewrite that failed fills no slot and
says "Cannot remove bookmark", never offering to restore a record the file still holds. The slot lives for the
run only: nothing about it is written to disk.

Not covered: only one record is kept for undo (a page's normalised duplicates are all removed and only the
first can come back); a restart forgets the slot; records of one second have no order of their own, so a
restored record joins the end of its second rather than the exact position it left.

Ceiling: the slot holds one `Entry` bounded by `RECORD_URL_MAX`; `restore` writes through the same capped
writer (`BOOKMARKS_MAX` records, `BOOKMARKS_MAX_BYTES`); and a press costs one file read, the same read the
removal already made.

Verify: `crates/meow-shell/tests/bookmarks.rs` was RED first (no `Option`, no `restore`, no `is_bookmarked`)
and GREEN after: a removal hands back the record with its URL, title and time; `restore` leaves the file the
removal found, byte for byte, with its old time; the restored record can be removed again with the same
answer; a read-only data home removes nothing, leaves nothing to restore and keeps `is_bookmarked` true.
`cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass.
Date: 2026-12-21.

## D504: One inline import map resolves a page's bare specifiers

Why: a bare specifier (`import 'react'`) had no URL, so the loader refused it and a page that ships an
import map — most bundler output built for a browser does — ran none of its modules. The map is the only
thing that says what the name means, so the loader reads it rather than guessing.

How: at most one `<script type="importmap">` whose text comes before any module script starts is parsed
into `ImportMap`; a second one, a `src` one, one after the first module, and one whose JSON does not
parse are each ignored with a logged line and change nothing. Its text is judged by the page's inline
`script-src` like any inline script's, and parsing is charged to the running script budget. `imports`
and `scopes` are matched by longest prefix, a scope applying to a referrer under its URL; a key and a
target ending in `/` map a prefix, anything else maps exactly. The mapped URL is then held to exactly
what an unmapped one is: the same origin, another origin only when its CORS answer allows the page, a
`data:` URL's type, the page's `script-src`, and the module caps. A bare specifier the map does not name
is still refused, and an entry the map blocks (`null` target) is a refusal too. The static prefetch
resolves through the same map, so a mapped import is fetched ahead like any other.

Verify: `crates/meow-js/tests/modules.rs` was RED first and is green:
`import_maps_resolve_exact_prefix_and_scoped_specifiers` (exact, prefix and scoped keys, the longest
prefix winning), `import_maps_are_inline_and_only_the_first_before_modules_counts` (second map, late map,
`src` map and broken JSON each ignored, an unmapped bare specifier still refused),
`mapped_imports_go_through_the_same_origin_and_script_policy_checks` (a mapped cross-origin URL without
a CORS answer is refused, and `script-src` refuses a mapped import).
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace --test modules` (22 passed) are clean on the rebase onto staging.
Date: 2026-12-22.

## D518: A script's cookie is saved, and `Secure` needs a secure origin

Why: a script's `document.cookie` write could be lost, and an http page could mark a cookie `Secure`.
Both fixes are already on staging (`4bf19368` and `42d9b03a`); this branch pins them with integration
tests. The cookie tests landed with the storage keep-aside change, which has its own entry ("An
unreadable or oversized store is kept aside").

How: no `meow-net` source changes on this branch. Staging's `set_document_cookie` files
`absolute_expiry(value)`, marks the shared jar dirty, and drops a write carrying `Secure` from a
non-secure origin through the same `secure_context` the read uses, so https and loopback keep it.

Not covered: a v1 cookie file still loads every cookie as `HttpOnly` ("Legacy cookies load as
HttpOnly"). A response's `Secure` cookie from an http URL is still filed, as "A `Secure` cookie must
arrive over a secure channel" says.

Verify: `crates/meow-net/tests/cookie_persist.rs` holds the two regression tests for the staging
fixes — `a_script_cookie_write_with_a_max_age_is_saved_for_the_next_run` and
`a_script_cannot_mark_a_cookie_secure_from_an_insecure_origin` (it reads `sc_plain_origin=1;
sc_secure_origin=1` back out of the jar). They are green on staging and were not RED before this
diff. The rest of that file, `crates/meow-js/tests/document_cookie.rs` and
`crates/meow-shell/tests/document_cookie_jar.rs` stay green, with `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-21.

## D501: Bad pages are hunted, not only listed

Why: the proof for "does not crash on bad pages" was a list — 25 markup cases and the hand-written JS
probes, every one a shape someone thought of. A hostile page is whatever nobody thought of, and the shapes
that stop a browser are not equally distributed: they cluster where arithmetic overflows, where a tree
mutation meets a layout pass, and where a third-party crate states an invariant in a `debug_assert`. A
generator that draws pages from a grammar and runs each through the real pipeline in a child process turns
"we looked at these" into "we looked at these and at a thousand we did not", and a child process is the only
way to see the two outcomes a thread cannot survive reporting: a native stack overflow (the process aborts)
and a call that never returns (the parent kills it at a deadline).

How: `crates/meow-corpus/tests/fuzz_pages.rs` builds a page from 1-8 pieces of a grammar — deep and
unbalanced nesting, misnested and unclosed tags, tables in odd places, huge attribute values and counts,
NULs and lying character references, CSS with values at the edge of the layout range plus nested `calc` and
`@import` loops, every layout mode mixed, and scripts that build and tear down the tree, observe it, re-arm
a timer, recurse or throw from a getter. Each page goes through `meow_shell::build_page` (parse, run every
script), one layout at 800x600 and four `tick`s in a child process, the test binary re-executed with
`MEOW_FUZZ_PAGE` set to a file under `target/tmp`; the parent kills it at 60 s and requires a zero exit
status, the completion line, no panic on stderr and peak resident memory under 512 MiB (measured: 39-47 MB
on the heaviest shapes). Twelve pages from a fixed seed per gate run, about 3.5 s in a debug build;
`MEOW_FUZZ_CASES` and `MEOW_FUZZ_SEED` widen a run, and a failure prints the shrunk page to paste into
`corpus.rs`. The grammar's numbers stay inside the range a browser's layout supports (1e8 px, which the
corpus already proves); a length far outside that range is the clamp's business ("Huge CSS lengths are
clamped before layout"), and the two pages it found guard it below.

Not covered: pages here have no net provider, storage directory or certificate decision, so those surfaces
stay with `corpus.rs` and `js_corpus.rs`. The generator is not coverage-guided: proptest shrinks a failing
page back to fewer pieces and shorter strings, not to a smaller shape that keeps the crash.

Verify: the file's first run found two crashes at a CSS length beyond `f32` — parley 0.14.0's line-break
assert on `padding:1e308px` and taffy 0.16.1's `ScrollableOverflow` assert on an absolute offset that far
out. Both are now regressions that run un-ignored in `corpus.rs` (`padding_beyond_f32_is_clamped`,
`absolute_offset_beyond_f32_is_clamped`, green against the clamp). The default fuzz run is green in about
3.5 s with 2 tests (`child` and the property), and `corpus.rs` keeps its file cases and its generated
cases green.
Date: 2026-12-21.

## D520: An unreadable or oversized store is kept aside

Why: a planted or foreign `localStorage` file can be over the total quota or unreadable by the
process. `storage_before_write` refused such a file on every flush, so every `setItem` of that
origin threw and each tick re-read up to the quota again until the user deleted the file.

How: `read_store_bytes` reads at most the quota plus one byte and reports a longer file as
`InvalidData`. `storage_before_write` renames an over-quota or permission-denied file to the next
`.aside` generation (the newest two copies are kept) and answers `Ok(None)` — an empty store, since
the refused bytes cannot be compared — so the write lands. The quota itself does not move, only that
origin's file is touched, a file that parses is compared and never kept aside, and a transient read
error is still refused so the next tick retries it. The first-touch `read_storage` reads through the
same bounded call, so a planted file is not allocated whole.

Verify: `crates/meow-js/tests/storage_hardening.rs` pins the oversized and unreadable cases (the
latter skipped as root), one aside copy across a second write, and a parseable store loading its
entries with no aside; `storage_disk.rs` keeps its aside and prune cases green.
Date: 2026-12-22.

## D523: a panic in a script slice clears the load flag, and a style write means what the mirror reads back

Why: a review of the sliced-load and CSSOM-priority work found three things. A panic through
`run_script_slice` left `in_load_slice` set and the page charged every later call to an exhausted
allowance that nothing refills, so it went dead; `el.style.color = 'red !important'` sent the raw text
to Blitz, whose parse fails and drops the declaration while the mirror still reported it (data loss);
and a whitespace-only value removed the declaration in Blitz while the mirror kept it. A parked tab's
sliced load keeps the 30 s load allowance: the shell slices a hidden tab on purpose so it is scripted
before the user switches to it, one turn runs at most one slice plus one script's `SCRIPT_BUDGET`, and
the total is spread over many turns like a visible tab's.

How: `Js::load_slice` is `in_load_slice` alone, and both `reset_budget` and `charge` read it; a drop
guard clears `in_load_slice` however the slice's call into JS ends. `stylePut`, the one write path for
the property setters, `setProperty` and `cssText`, splits a trailing `!important` off the value and
treats an empty or whitespace-only value as a removal in the mirror, as Blitz does. The declared
priority still reads back, but Blitz applies inline declarations as Normal, which the `element.style`
ceiling now says.

Verify: `crates/meow-js/tests/script_slices.rs::a_hidden_tabs_sliced_load_finishes_past_the_page_budget`
was RED first (a hidden tab's slices spent the 300 ms page budget and script 3 never ran) and GREEN
after (the load allowance runs all three scripts and the events);
`crates/meow-js/tests/style_declaration.rs::a_trailing_important_in_a_value_is_split_before_blitz_parses_it`
was RED first (the mirror reported `red !important` while Blitz kept `blue`) and GREEN after (resolved
color red, background rgb(1, 2, 3)); and
`a_whitespace_only_value_removes_the_declaration_from_the_mirror` was RED first and GREEN after.
Date: 2026-12-22.

## D522: A cookie file with an unknown header is set aside before it is replaced

Why: A later build that reads a future cookie format (a `# meowrust cookies 3` file, say) sees a header
it does not know, treats it as "not a cookie file", starts with an empty jar, and its next save writes
over the saved cookies. (Builds already shipped have no rename and still overwrite; the set-aside only
helps when a build reads a format newer than its own.)

How: `load_cookies` checks the first line: when it starts with `# meowrust cookies ` and no
`cookies.tsv.bak` exists yet, the file is renamed to `cookies.tsv.bak` before returning, so the next
save writes a fresh file and the original text survives for recovery. An empty, truncated or otherwise
non-cookie file is not renamed, and an existing `.bak` is never replaced. A rename failure is logged.

Not covered: a second other-version file while `cookies.tsv.bak` is occupied is logged and replaced;
a file over `MAX_COOKIE_FILE_BYTES` or not UTF-8 is still only logged and replaced on the next save.

Verify: `crates/meow-net/tests/cookie_persist.rs::a_file_with_an_unknown_header_is_set_aside_before_the_save_replaces_it`
was RED first and GREEN after; the rest of that file and the crate's unit tests stay green.
`an_empty_cookie_file_does_not_replace_an_existing_backup` and
`a_second_unknown_header_file_keeps_the_first_backup` were RED first and GREEN after the backup slot
was made non-destructive.
Date: 2026-12-22.

## D527: A restored bookmark the capped writer drops is a failed restore

Why: `Store::restore` inserted the record at its old position and returned true whenever the capped
rewrite succeeded, even when the file was at `BOOKMARKS_MAX` and the restored early record was the
oldest row the writer dropped, so the window said "Bookmark restored" for a record that was gone.

How: after a successful rewrite `restore` asks `is_bookmarked` for the record's URL and returns false
when it is absent; the window's failure message says "Cannot restore bookmark". The cap is unchanged.

Verify: `crates/meow-shell/tests/bookmarks.rs::restore_reports_failure_when_the_full_file_drops_the_restored_record`
was RED first (restore returned true) and GREEN after; the rest of that file stays green, with
`cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D526: A worker script's redirect is judged by worker-src

Why: a dedicated worker's script was fetched with the page's `fetch()` route, which holds every hop
to the page's origin but was never given the page's `worker-src` (falling back to `child-src`, then
`default-src`): the rule was applied once at `new Worker(url)`, so a same-origin script that answered
302 to another same-origin path the policy refused was fetched and run. The same gap was closed for
`img-src`, `style-src`, `font-src` and `form-action`; `worker-src` was left out, and a worker's
`importScripts` went through the same unchecked fetch.

How: `Route` gains a `worker_policy`, and `meow_net::fetch_worker` sends a worker's script through
`Route::for_worker` with `same_origin` set: every hop is judged by `allows_worker` before its
request goes out, as the other per-hop policies are, and a cached copy is judged at the URL its
bytes came from. A redirect the policy refuses is never sent. The page-origin rule already held on
every hop through the same route's origin check. `worker::load` uses it for the script and for
`importScripts`, which keeps the worker's script and imports under the same policy (stricter, never
looser). The directive itself, its fallbacks and `worker-src` behaviour at `new Worker` are unchanged.

Verify: `crates/meow-js/tests/workers.rs::a_worker_script_redirect_is_judged_by_worker_src_on_every_hop`
was RED first (under `worker-src <the server>/allow/`, `/allow/w.js` answered 302 to `/other/x.js`
and the worker ran it, posting `up`) and is GREEN after (the page sees the worker's error and the
second hop is never requested); `a_worker_script_redirect_cannot_leave_the_pages_origin` pins the
origin rule; the rest of the workers test file stays green.
Date: 2026-12-22.

## D529: Review leftovers are data-loss fixes: full restore refused, cookie backup kept, cell match, trailing !important

Why: the review of four approved tasks found non-blocking data loss. A cookie file that was empty,
truncated or not a cookie file was renamed over an existing `cookies.tsv.bak`, destroying another
version's real cookies. `Store::restore` into a full bookmarks file let the capped writer drop the
oldest saved record while returning true when the restored one survived in the middle. `unbookmark`
and `is_bookmarked` compared the raw text while `bookmark` saves tabs, CR and LF folded to spaces, so
a saved non-URL record could not be found. And `stylePut` left a trailing space after `!important` in
the value, which Blitz's parse refused while the mirror reported the declaration.

How: `load_cookies` sets a file aside only when its first line starts with `# meowrust cookies ` and
`cookies.tsv.bak` does not exist; an existing backup is never replaced. `Store::restore` computes the
row count and byte size after inserting and refuses without writing when the result would exceed
`BOOKMARKS_MAX` rows or `BOOKMARKS_MAX_BYTES`, so no saved bookmark is dropped. `Store::unbookmark` and
`Store::is_bookmarked` pass the URL through `cell` before parsing and matching. The `!important`
regular expression in `stylePut` allows trailing whitespace. No cap moved, no policy loosened.

Verify: `crates/meow-shell/tests/bookmarks.rs::an_unparseable_record_with_a_tab_is_found_after_its_cells_are_normalised`
and `restore_into_a_full_file_keeps_every_saved_bookmark` were RED first and GREEN after;
`crates/meow-net/tests/cookie_persist.rs::an_empty_cookie_file_does_not_replace_an_existing_backup`
and `a_second_unknown_header_file_keeps_the_first_backup` were RED first and GREEN after;
`crates/meow-js/tests/style_declaration.rs::a_trailing_important_with_space_after_it_is_split_before_blitz_parses_it`
was RED first and GREEN after; the three files stay green, with `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D530: An insecure page does not see CryptoKey, and a tab drag whose tabs changed drops nothing

Why: a review of the HMAC-key and tab-drag work found two followups. `CryptoKey` was a plain global
on every page, though the interface is [SecureContext] like `crypto.subtle`: a page on plain http saw
an interface other browsers hide, and a key did not name itself in `Object.prototype.toString`.
Separately, a tab drag remembered the strip's slots from the press: if a page opened or closed a tab
while the drag was under way, the drop moved and switched to the tab that had been in that slot at
press time, not the one under the pointer.

How: `CryptoKey` is an accessor on `window` that answers the class only when `isSecureContext` is
true, and its prototype carries `Symbol.toStringTag`; nothing else about the key path changes, and a
key is built from the closure's class whatever the global says. `TabDrag::drop_at` takes the model's
tab count at drop time and answers `None` unless it still equals the count the press saw, so a stale
index never reaches `Tabs::reorder` or `switch_tab`; the shell then does nothing on that release.

Verify: `crates/meow-shell/tests/subtle_digest.rs::crypto_key_is_a_secure_context_interface_with_its_own_tag`
was RED first (`typeof CryptoKey` was `"function"` on `http://example.com/` and a key's tag was not
`[object CryptoKey]`) and GREEN after;
`crates/meow-shell/tests/tab_strip.rs::a_drop_after_the_tab_count_changes_does_nothing` was RED first
(the test supplied the model's 3 tabs to a `drop_at` that took no count) and GREEN after; the rest of
both files stay green.
Date: 2026-12-22.

## D531: A second other-version cookie file is set aside, and a refused restore keeps the undo record

Why: two non-blocking review items were data loss. With `cookies.tsv.bak` already holding one
other-version cookie file, the next other-version file was only logged, so the save that followed
replaced it and that build's cookies were gone. Ctrl+Shift+B's undo took the removed record out of
its slot before `Store::restore` answered, so a restore refused because the bookmarks file was full
destroyed the only remaining copy of the bookmark and the key could not try again after a slot was
freed.

How: `free_backup` hands the next free slot — `cookies.tsv.bak`, then `cookies.tsv.bak.1` up to three
copies (D537) — so an occupied backup is never replaced and a run of other-version files cannot grow the
data home without bound; with every slot taken the file is still only logged. `Store::restore_removed`
restores through `Store::restore` and clears the undo slot only when the restore lands, and the
window asks it instead of taking the record first. No cap moved and no policy loosened.

Verify: `crates/meow-net/tests/cookie_persist.rs::a_second_other_version_file_is_set_aside_beside_the_first_backup`
was RED first (the save replaced the second file and no `.bak-1` existed) and GREEN after;
`crates/meow-shell/tests/bookmarks.rs::a_refused_restore_keeps_the_undo_record` was RED first (the
window took the slot before `restore`, and the restorer did not exist yet) and GREEN after; those
files (10 and 32 passed) stay green, with `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D532: A chosen file is read with a cap, and a cleared value clears its choice

Why: `encode_form` read every chosen file with `std::fs::read`, so a file that grew past
`MAX_CHOSEN_BYTES` after the pick — or a path swapped for an endless device — was read whole into the
form body, however large; the pick-time `usable` check is a snapshot, not a bound. And the shell's
chosen files were keyed only by the input, so `form.reset()` and `input.value = ""` left them in
place: the form kept sending a file its own value no longer showed as chosen, and a reset control's
files were still submitted.

How: `file_picker::chosen_bytes` opens the file and reads at most `MAX_CHOSEN_BYTES + 1` bytes; one
over the cap, or unreadable, sends its name with an empty body as before, and the read stops there.
The entry list keeps an input's chosen files only while its shown `value` still equals
`fake_path` of the first chosen file; `form.reset()` clears a file input's value (the shell learns the
choice is gone), and a submit that finds the value cleared drops the stored choice. No cap is raised,
bypassed or removed.

Verify: `crates/meow-shell/tests/file_fields.rs::a_file_that_grew_past_the_cap_is_not_read_whole` was
RED first (the body carried the whole 64 MiB file) and GREEN after;
`crates/meow-shell/tests/file_picker.rs::clearing_the_input_drops_the_files_it_would_send` was RED
first (a reset form still sent `photo.png`) and GREEN after; the rest of both files stay green.
Date: 2026-12-22.

## D533: A stored initiator drops its userinfo, and a page's text-style lengths are clamped

Why: a review of the history-initiator and huge-length work found two followups. A history entry kept
the initiator exactly as the load named it, credentials and all, while the entry's own URL drops its
userinfo because a credential must not sit in a stored URL. Only the same-site check reads the value
today, but one that could later be persisted or shown must not carry a password. Separately the huge
length clamp (Huge CSS lengths are clamped before layout) reached only the width given to parley's
line breaker: a page's `text-indent`, `font-size`, `letter-spacing`, `word-spacing` and absolute
`line-height` still went to parley unclamped, so an inline-block with `text-indent:1e308px` or
`letter-spacing:1e308px` came out `f32::MAX` (3.4e38) wide and `font-size:1e308px` about 1e34,
sizes the rest of the engine holds no arithmetic for.

How: `History::replace` and `History::push_reached` store the initiator through `stored_initiator`,
which parses it and drops the authority's userinfo — the entry's own URL rule — while a text that is
not a URL has no authority to strip and is kept as it was; the same-site check reads the same site
it read before. In the vendored blitz-dom, both places that hand parley a text indent and the style
conversion's font size, letter-spacing, word-spacing and absolute line-height pass through
`stylo_taffy::convert::layout_px` (+/-2^25 px, NaN to 0), the clamp every other length already
uses, so values inside the range are untouched and no cap moves.

Ceiling: nothing grows; both changes only narrow or drop what a page controls.

Verify: `crates/meow-nav/tests/history.rs::a_stored_initiator_never_keeps_userinfo` was RED first
(`https://user:***@a.test/start?x=1` was stored as given) and GREEN after;
`crates/meow-css-smoke/tests/layout.rs::a_pages_huge_text_lengths_stay_inside_the_layout_clamp` was
RED first (`text-indent: [0.0, 0.0, 3.4028235e38, 19.0]`) and GREEN after, and the smoke set stays
green; `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and the
`history`, `layout`, `corpus` and `navigation` test files are clean.
Date: 2026-12-22.

## D517: Clicked fragment links glide

Why: after D513 a fragment navigation the window routes glided, but a clicked `#fragment` link, and Enter
on a focused one (the same pointer click, through `PageDoc::activate`), still jumped: blitz-dom scrolls to
the fragment inside its own click handling, before the shell hears of it.

How: the smallest vendored change (`vendor/blitz-dom/VENDORED.md`, seventh change). blitz-dom's anchor arm
in `events/pointer.rs` records that its same-document fragment scroll found a target, and
`BaseDocument::take_fragment_click` hands that record out once. `PageDoc::handle_ui_event` notes the
viewport before each event and, when the event left that record, glides from there to where Blitz put
the page, through D513's `glide_from`: the jump is put back before anything has heard it and the same
distance is glided, ending with one `scrollend`. A click that moved nothing starts no glide, and a link to
another page is still a navigation.

Not covered, and recorded in KNOWN_ISSUES: the wheel, element scroll containers and CSS
`scroll-behavior`. A clicked fragment link still adds no history entry and fires no `hashchange`, as before.

Ceiling: one bool on the document and the one glide of D511.

Verify: `crates/meow-shell/tests/smooth_scroll.rs`: `a_clicked_fragment_link_glides` and
`enter_on_a_focused_fragment_link_glides` were RED first (the viewport jumped to the target in the click)
and GREEN after; `a_clicked_link_to_another_page_starts_no_glide` stays green.
Date: 2026-12-21.

## D534: Box scrolls glide

Why: after D511, D513 and D517 only the viewport glided. An element's own scroll box jumped for a scroll
key while focus was inside it, for `element.scrollTo`/`scrollBy` with `behavior: 'smooth'`, and for a
wheel over it, and `scrollIntoView` never moved the box around the element at all. A wheel turned in
lines (a mouse's notches) jumped the page too.

How: `PageDoc` keeps one glide per box beside the viewport's (`box_glides`, two D511 animators on one
clock), sampled in `advance_scroll` and asked for in `next_scroll_frame`; a glide whose box left the
document is dropped. Each target is held to the box's scroll range, read through a small vendored
accessor (`vendor/blitz-dom/VENDORED.md`, eighth change), with `overflow: hidden` counted only for a
script. Keys: `scroll_smooth` walks up from the focused element and glides the innermost box that can
still move the way the key points, counted from where its running glide is going, so a box at its end
hands the key to the box around it and then to the page. Scripts: `scrollElement` takes the behavior; a
smooth one is queued for the shell (`Js::take_box_scrolls`) and an instant one still moves the box at
once and is queued only to end that box's glide. `scrollIntoView` first moves the innermost box around
the element so the element sits in that box's padding box as `block` asks, then aims the viewport at
where the element will stand (`scroll_into_view_delta_shifted`), at once or gliding. Wheel: blitz-dom
handles the wheel as before, after the page's cancelable `wheel`; for a delta in lines the shell notes
the viewport and every scroll box from the hovered node up, puts back whatever blitz-dom moved, and
glides the same distance from where a running glide is going, so notches in a row add up. A delta in
pixels (a trackpad, already smooth) stays immediate.

Not covered, and recorded in KNOWN_ISSUES: an element's own `scroll` and `scrollend` events (not fired
before either), an element's smooth `scrollBy` counting from a running glide's target, and CSS
`scroll-behavior`.

Ceiling: one glide per box that is moving, dropped when it ends; no new queue beyond the element scrolls
of one tick.

Verify: `crates/meow-shell/tests/box_scroll.rs` (7 tests: a key inside a box, nested boxes handing the
key on, element `scrollTo` smooth and `scrollTop`, `scrollIntoView` at once and smooth and from a scrolled
box, line and pixel wheels over a box, a line wheel over the page and a cancelled one) was RED first, all
7, and GREEN after; `smooth_scroll.rs`, `wheel_event.rs`, `wheel_scroll.rs`, `find_scroll.rs` and
`input_probe.rs` stay green.
Date: 2026-12-21.

## D535: Scroll events reach the page

Why: after D534 an element's own scroll box glided, but the page heard nothing from it: no `scroll` and
no `scrollend` at the element, for a glide or an instant move. The viewport's instant moves (a script's
`scrollTo`, a wheel in pixels) fired `scroll` but never `scrollend`. And an element's
`scrollBy({ behavior: 'smooth' })` counted from where the box stood, so two in a row lost the first.

How: each box glide sample that moves its box fires one `scroll` at the element, and the sample that ends
the glide fires one `scrollend` there; neither bubbles nor is cancelable (`Js::dispatch` with the element
as the whole chain). An instant element scroll (`scrollTop`, `scrollLeft`, a plain `scrollTo`, an instant
`scrollIntoView`'s box) is queued with whether it moved, and the shell fires `scroll` and then `scrollend`
at the element for one that did. A wheel in pixels fires the same pair at each box it moved, and at the
document for the viewport. An instant script scroll of the viewport now follows its `scroll` with a
`scrollend`. An element's smooth `scrollBy` is queued as a distance (`scrollElementBy`), which the shell adds
to where the box's running glide is going.

Not covered, and recorded in KNOWN_ISSUES: the scroll keys' instant path (`PageDoc::scroll`, used by history
restore and find) and moves blitz-dom makes on its own still fire no `scrollend`; CSS `scroll-behavior` is
still not read (stylo 0.25 does not parse it for servo, so a vendored accessor would read only `auto`).

Ceiling: one `scroll` per moved box per frame and one `scrollend` per glide; for a script's scrolls, one of
each per box per tick (a box holds one pending scroll, and the shell starts them all on one clock).

Verify: `crates/meow-shell/tests/scroll_events.rs` (5 tests: a box glide's events, an instant box scroll, an
instant window scroll, a pixel wheel over a box and over the page, two smooth box `scrollBy`s adding up) was
RED first, all 5, and GREEN after; `smooth_scroll.rs`, `box_scroll.rs`, `wheel_event.rs`, `wheel_scroll.rs`,
`find_scroll.rs`, `js_events.rs` and `interaction.rs` stay green.
Date: 2026-12-21.

## D536: The bookmark undo keeps its record in the window, and only a restore that lands clears it

Why: the rule that a refused restore keeps Ctrl+Shift+B's undo record lived in `Store::restore_removed`,
which answered a bare `bool`; the only test of it had to be an integration test rebuilding a full
bookmarks file, away from the slot and the flash words the window actually owns. The decision belongs
with the window, where a unit test in the same file can drive it without a window.

How: `undo_removed` in `crates/meow-shell/src/main.rs` peeks the slot with `as_ref` and calls
`Store::restore`, clearing the slot only when the restore returns true and answering "No bookmark
removed", "Bookmark restored" or "Cannot restore bookmark". A refused restore (a full file, or a
rewrite that fails) leaves `(url, entry)` in the slot, so the next Ctrl+Shift+B retries once a slot is
freed; Ctrl+D still clears it. No cap moved and no policy loosened.

Verify: `a_refused_undo_keeps_the_record_until_a_restore_lands` and
`a_restore_that_lands_clears_the_undo_slot` in `crates/meow-shell/src/main.rs`'s test module were RED
first (no helper existed) and GREEN after, with `cargo test --workspace --bin meow-shell undo` (2
passed); `crates/meow-shell/tests/bookmarks.rs` stays green with `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D537: A cookie file from another version is set aside under numbered backups, capped at three

Why: a review of the cookie backup work ("Not covered") found the first unknown-header file was kept
only as `cookies.tsv.bak`, and once that slot was taken the next other-version file was left in place
for the next save to overwrite with no copy kept. Numbered slots fix the data loss; the agreed names
are `cookies.tsv.bak.1`, `.bak.2`, dotted onto the same base so the order is visible, and the tests
only covered the second slot: the third slot, the cap and a current-header load had none.

How: `free_backup` hands the next free of three fixed slots beside the live file — `cookies.tsv.bak`,
`cookies.tsv.bak.1`, `cookies.tsv.bak.2` — and never replaces or deletes an existing backup. With all
three taken, another other-version file is left where it is and one line is logged on stderr, so a run
of them cannot grow the data home without bound. A file with the current header is read normally and
writes no backup. No cap moved and no policy loosened.

Verify: `crates/meow-net/tests/cookie_persist.rs` — `a_second_other_version_file_is_set_aside_beside_the_first_backup`,
`a_third_other_version_file_is_set_aside_as_bak_2` and
`past_the_backup_cap_no_backup_is_replaced_or_removed_and_a_line_is_logged` were RED first (the
dotted slots did not exist and nothing was logged past the cap) and GREEN after;
`a_second_unknown_header_file_keeps_the_first_backup` and `a_current_header_load_creates_no_backup`
stay green, with `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D538: An `<iframe src>` document is held to the page's `frame-src`

Why: `ScriptPolicy::parse` ignored `frame-src` and a page under `frame-src 'none'` loaded its frame
anyway, to any origin or a `data:` document; the provider could not tell a frame request from another
sub-resource because Blitz fetched it with `stamped_request` and no `Accept`. Looser than the policy
the page sent, where the rules demand fail closed.

How: `frame-src` is parsed, falling back to `child-src` and then `default-src` as `worker-src` does,
and kept by `ScriptPolicy::parse`; a list left with no judgeable source is an empty source list and
refuses every frame. `vendor/blitz-dom`'s `frame_request` stamps an `<iframe>` document fetch with
`Accept: text/html,*/*;q=0.8` (VENDORED.md, ninth change), the provider reads that mark as a frame,
judges it before a thread or request is spent and judges every redirect hop through `Route::for_frame`
and the cached-copy check. No other kind changes: `img-src`, `style-src`, `font-src`, `worker-src` and
`form-action` judge what they judged before.

Ceiling: one header on each frame request; no cap, budget or timeout moves, and neither image, body
nor worker limits are touched.

Verify: `crates/meow-net/tests/it/csp_policy.rs::frame_src_restricts_frames_through_its_fallbacks`,
`crates/meow-net/tests/it/csp_kinds.rs` (iframe rows under `img-src 'self'`/`'none'`, `default-src
'self'`, `frame-src 'self'` and `frame-src 'none'`), `crates/meow-shell/tests/csp.rs::
frame_src_none_never_requests_the_frames_document` (RED on staging under `frame-src 'none'`) and
`a_frame_redirect_is_judged_again_on_each_hop`; the `csp` and `it` CSP/provider suites pass unchanged.
Date: 2026-12-22.

## D540: A box holds one pending scroll

Why: every element scroll a script made pushed an entry the shell took only at its next tick, with no bound
(review of 09d3a40): a loop of `el.scrollTop = 1` grew a `Vec` outside QuickJS's memory limit for as long as
its script budget ran, and every entry then cost the shell work and events of its own (review of 47f2fb7).

How: `queue_box_scroll` in `crates/meow-js/src/lib.rs` is the only way in. A box has one entry: a new offset
replaces it, a smooth `scrollBy` adds to it (from the box's own end when the waiting offset is past it, from
where the box stands when the waiting scroll was instant), and `moved` stays set once an instant scroll moved
the box. At most 64 boxes wait (`MAX_PENDING_BOX_SCROLLS`); past that a smooth scroll moves its box at once,
and an instant one has moved it already.

Ceiling: distances waiting together are added before the shell holds them to the box, so a step back at the
start and one forward cancel out where a browser would take the second alone. Boxes past the 64th in one tick
fire no scroll events, and a glide such a box has running is not ended.

Verify: `crates/meow-js/tests/box_scroll_queue.rs` (5 tests, all RED on the old queue: 2000 entries for one
box, 81 for 80); `box_scroll.rs`, `scroll_events.rs`, `smooth_scroll.rs` and `js_events.rs` stay green.
Date: 2026-12-22.

## D541: A form's file parts share one cap, and a text baseline shift is clamped

Why: the review of the chosen-file and huge-length work found two holes left in it. A multipart form
capped each file at `MAX_CHOSEN_BYTES`, but the picker bounds the chosen files together, and a page
may pick `MAX_CHOSEN_FILES` of them: several files that each fit the cap but grow after the pick
built a body of 64 × 64 MiB, 4 GiB of memory a page chose. Separately, two text lengths still crossed
into layout unclamped. `line-height: <number>` went to parley as a font-size multiple, so a clamped
2^25 px font size times `line-height:1e30` made the box 3.36e37 tall. A percentage `vertical-align`
resolved against an unclamped font size and was passed on unclamped, and `vertical-align:1e30%` with
`font-size:1e308px` tripped taffy's own rect assertion, a panic rather than a huge box.

How: `encode_form` keeps one budget of `MAX_CHOSEN_BYTES` for the multipart body's file parts, and
`file_picker::chosen_bytes` takes what the budget has left: a file that does not fit sends its name
with an empty body, the same way an unreadable one does, and the read stops at the budget, so a path
swapped for an endless device cannot grow it. In the vendored blitz-dom, `line-height: <number>`
multiplies the already clamped font size and passes the product through
`stylo_taffy::convert::layout_px` as an absolute length, and `vertical_align` clamps the font size,
the line height and the shift it resolves.

Ceiling: nothing raised. The body holds no more than it did before the file pick (the cap is the
picker's own), and both lengths now stop at the same 2^25 px clamp every other length uses.

Verify: `crates/meow-css-smoke/tests/layout.rs::a_pages_huge_text_lengths_stay_inside_the_layout_clamp`
was RED first on `line-height number: [0.0, 0.0, 13926400.0, 3.3554433e37]`, then on taffy's
`assertion failed: rect.left <= 0.0 ... rect.bottom >= 0.0` for the `vertical-align:1e30%` case, and
GREEN after; `crates/meow-shell/tests/file_fields.rs::files_over_the_cap_together_send_the_second_empty`
was RED first (both 40 MiB files in the body, 80 MiB for a 64 MiB cap) and GREEN after, and the other
4 tests in the file stay green.
Date: 2026-12-22.

## D539: Selected text finds inline box characters through a per-layout sorted index

Why: `get_selected_text` filtered every selected character through `TextLayout::is_inline_box_char`,
which scanned the whole `boxes` vector for each U+FFFC, so a page with tens of thousands of inline
boxes paid n² inside one native call the script deadline cannot interrupt: one `toString()` or Ctrl+C
over a big page took seconds.

What: `TextLayout` keeps a sorted `Vec<usize>` of the in-flow inline boxes' `text_index`, built once
per layout by `index_inline_boxes` right after the boxes are pushed in `build_inline_layout_into`;
`is_inline_box_char` binary-searches it. `boxes` and its order, `boxes_in_document_order`, the caps
and the returned text are unchanged.

Test first: `crates/meow-shell/tests/selection.rs::selected_text_over_many_inline_boxes_is_not_quadratic`
was RED first (40 000 inline boxes took 3.3 s against a 1 s bound) and GREEN after (56 ms), the
selected text equal to the small page's. The rest of `selection.rs` stays green.
Date: 2026-12-22.

## D542: Review fixes: the browser's own encoders, a failed module answer, and a damaged database file

Why: review of the module, storage and pixel tasks listed items that were not blocking the merge but
were a crash, a security hole or data loss. `installEncodingCrypto` put `TextEncoder`, `TextDecoder`
and `btoa` on the page-writable global, so a page that replaced one changed what the browser's own
`Blob`, form and WebSocket code wrote. A cross-origin module answer that allowed the page
(`Access-Control-Allow-Origin: *`) was run whatever its status, so a 404 or 500 body ran as code.
A damaged database file whose `keep_damaged` failed with "not found" re-queued the save for ever, and
a second tab renamed its file over the single `<file>.bad` copy of the damaged bytes. A file whose
body parsed but had the wrong shape threw inside the load loop without marking it damaged, so the
next save overwrote it with no copy kept.

How: the prelude keeps its own `TextEncoder`, `TextDecoder` and `btoa`, taken from the globals it has
just installed, inside the closure, so later page writes do not reach them. `fetch_cors_bytes` refuses
any status outside 200..300 and names the URL. `IdbDisk::flush` treats "not found" from `keep_damaged`
as nothing left to keep and saves; `keep_damaged` leaves an existing `<file>.bad` alone, so a second
tab's save does not destroy the first tab's kept copy. `idbLoad` parses and decodes in one `try`, and
any throw calls `idbLoaded(false)`, which keeps the file aside on the next save. No cap moved and no
policy loosened: a page's override still cannot change the browser's bytes, and a failed answer still
cannot run.

Verify: `base64_crypto.rs` (5 tests, including a page replacing `window.TextEncoder` and
`new Blob(["meow"]).size` still 4), `modules.rs` (25 tests, including a cross-origin 404 with CORS that
does not run and names its URL), `indexeddb_disk.rs` (8 tests, including a wrong-shape body kept as
`<file>.bad`) and the `idb_disk` unit tests (2 tests: a deleted damaged file does not block the save,
a second tab does not overwrite the kept damaged bytes) were RED first and GREEN after, with
`cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D543: A data: script body shares the fetched body budget, and a surface change restarts the failure count

Why: two leftovers from the reviews of the data: module script and the 180-frame present watch.
`collect` gave a `data:` module script its own `MAX_EXTERNAL_BYTES` allowance beside the fetched
scripts' budget, so a page could hold 32 MiB of fetched bodies and 32 MiB of decoded `data:` bodies,
though "A module script's data: src runs" says the bodies count together. And `PresentWatch` kept
its fast-failure count across `suspend`, `resume`, `complete_resume` and `set_size`: a resize or a
suspend and resume that recovers could still end the run on failures counted before it.

How: `collect` decodes a `data:` module script after the fetch batch has ended and starts its byte
count at what the batch spent (`ScriptFetch::wait` answers the bytes as well as the bodies and the
landing order), refusing a `data:` body once fetched plus decoded passes the budget. A page with no
fetched scripts still spends the full budget on `data:` bodies. `PresentWatch::reset` clears the
count, and the renderer calls it wherever the surface state changes: entering `Pending` on `resume`,
entering `Active` on `complete_resume`, entering `Suspended` on `suspend`, and `set_size`. The
`with_external_bytes` test seam sets the budget smaller for a test, as `with_batch_deadline` does.

Ceiling: unchanged. The budget is one `MAX_EXTERNAL_BYTES` total for fetched and `data:` bodies
together; the watch is still one `u32` and a reset.

Verify: `crates/meow-js/tests/script_budget.rs`'s new
`a_data_module_script_body_spends_the_same_body_budget_as_the_fetched_ones` was RED first (with a
45-byte budget, 40 fetched bytes and a 9-byte `data:` body ran and logged "data"; GREEN after: the
`data:` module is refused with "script bodies over", and the same page inside a 64-byte budget runs
it). `crates/meow-shell/tests/present_outcome.rs`'s new
`a_resize_or_resume_starts_the_fast_failure_count_over` was RED first (no `reset`) and GREEN after.
`present_outcome`, `data_module_script`, `script_fetch` and `data_modules` stay green.
Date: 2026-12-22.

## D545: The address-bar title windows a long address

Why: `UrlEntry::title` printed the whole `shown()` string, so an address up to `MAX_ENTRY_BYTES`
(8 KiB) put a page-length string in the window title and pushed the caret or selection marker out of
view. A long address must still show where the caret is and the text around it.

How: `windowed_shown` in `crates/meow-shell/src/nav.rs` shows at most `TITLE_WINDOW` (40) characters
either side of the caret or selection, clipping with `…` and, for a selected span longer than the
window, clipping inside the brackets. The title uses it; `shown()` stays full for its callers, and
`text`, `MAX_ENTRY_BYTES` and caret movement are untouched. An entry that fits comes out byte for
byte as `shown()` did. No cap moved and no policy loosened.

Verify: `crates/meow-shell/tests/address_caret.rs` — `a_long_address_at_the_caret_end_is_windowed_to_its_tail`,
`a_long_address_with_the_caret_at_the_start_shows_its_beginning`,
`a_long_address_with_the_caret_in_the_middle_shows_text_either_side`,
`a_selection_near_the_end_is_bracketed_inside_the_window` and `a_short_address_title_is_unchanged`
were RED first (the title printed all 4000 characters) and GREEN after; `address_caret`,
`address_select`, `address_accept` and `address_suggest` pass, with `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D550: A cookie file past the backup cap is not written over, and an older build's backup counts as a slot

Why: a review of the numbered cookie backups found two leftovers. With `cookies.tsv.bak`, `.bak.1`
and `.bak.2` all taken, another version's file was only logged and left in place, but the next save
— debounced or on exit — renamed the new file over it, so that build's cookies were lost; and the
`cookies.tsv.bak-1`/`.bak-2` files an earlier build wrote were ignored, so one profile could hold
five backups beside the three kept.

How: `load_cookies` reports whether it left another version's file in place past the cap, and
`set_cookie_dir` keeps that in the persist state; `save_cookies_now` then writes nothing for the rest
of the run, so the file survives for recovery. `free_backup` counts a `cookies.tsv.bak-<n>` beside
the dotted slot of the same generation as taken, so backups from both builds stay within
`KEPT_BACKUPS`.

Ceiling: nothing raised. The save is skipped rather than allowed to overwrite, the profile holds no
more backups than before, and the file that would have been replaced stays as it was.

Verify: `crates/meow-net/tests/cookie_persist.rs::past_the_backup_cap_no_backup_is_replaced_or_removed_and_a_line_is_logged`
now saves in its child before closing and was RED first (the live file became `# meowrust cookies 2`)
and GREEN after; `a_backup_named_by_an_older_build_counts_as_a_slot` was RED first (`.bak.1` was
written beside `.bak-1`) and GREEN after. The rest of the file stays green.
Date: 2026-12-22.

## D547: A file input's value takes only the empty string from a script

Why: A page that wrote any non-empty string to an `<input type=file>`'s `value` reached the shell, and
the form data set then saw a shown value that no longer named the chosen file, so it dropped the files
the user picked without a word. A browser throws `InvalidStateError` on the same assignment and keeps
the files.

What: The prelude's `value` setter stringifies the write, and for a file input whose string is not
`""` throws its `DOMException` with name `InvalidStateError` before the attribute is written, so the
attribute and the shell's chosen list stay as they were. The `""` write still clears the selection,
and the other default-mode types (hidden, checkbox, radio, submit, image, reset, button) still set
their attribute as before.

Ceiling: nothing raised. The write is refused, not bounded, so a page gains no path to the files and
cannot grow the chosen list.

Test first: `crates/meow-js/tests/form_state.rs::a_nonempty_write_to_a_file_inputs_value_throws_and_keeps_its_value`
was RED first (`ok,x,x,...` where the throw and the kept path were expected) and GREEN after;
`crates/meow-shell/tests/file_fields.rs::a_script_write_to_a_chosen_file_input_keeps_the_file`
was RED first (the submitted part was `filename=""` with no bytes) and GREEN after (the chosen
`keep.txt` and its bytes). The other tests in both files and in `file_picker.rs` stay green.
Date: 2026-12-22.

## D548: The module error names a short specifier and the reason

Why: `PageResolver::resolve` and `PageLoader::load` passed the full specifier or URL to every
`Error::new_resolving_message` and `Error::new_loading_message` call. QuickJS builds those errors in
`char buf[256]`, so a 13 kB `data:text/javascript,` specifier filled the buffer and the reason after
it was cut away (the compat survey's old-reddit lines could be read as neither a refusal nor a bug).

How: `message_name` in `crates/meow-js/src/modules.rs` leaves a name of at most `MESSAGE_NAME_BYTES`
(64) bytes alone and otherwise returns that many bytes on a character boundary, `…` and the full byte
count; every resolve and load error arm passes both names through it (the importing name too, so the
reason survives with two long names). With 64 bytes a prefix plus count is 81 bytes, leaving the
reason inside the 255-byte cut for both names. `Module::declare` still gets the full name, `shown`
style display and every refusal are unchanged, and no cap moved. The old-reddit survey line is the
page's own `script-src` refusing `data:` modules, recorded in `docs/KNOWN_ISSUES.md`.

Verify: `crates/meow-js/tests/modules.rs` —
`a_long_refused_specifier_shows_its_reason_inside_the_error_cut`,
`a_long_specifier_the_loader_refuses_shows_its_reason` and
`a_short_refused_specifier_keeps_its_full_url` were RED first (the error cut inside the specifier and
lost the reason) and GREEN after; the whole `modules` test file passes, with `cargo fmt --all --check`
and `cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D549: a window is its own frames, so a CMP's frame walk ends at the page

Why: the bbc-news row of the newest compatibility survey logged
`meow-js: added #1:1: Error: cannot read property '__tcfapiLocator' of undefined`. The page's CMP
walks the window's frame chain (`window.frames.__tcfapiLocator`) and this build defined `parent`,
`top`, `opener`, `frameElement`, `closed` and `length` but not `frames`, so the first step was
`undefined`.

How: the prelude defines `frames` beside them as the same replaceable self-reference
(`window.frames === window`, the standard's WindowProxy alias). A window here holds no child
frames, so `window.frames.length` is 0 and `window.frames[0]` is undefined through the existing
`length` accessor and property lookup; reading a missing member (`__tcfapiLocator`) is undefined
instead of throwing, and a strict-mode script that assigns `window.frames` replaces the accessor as
one that assigns `window.top` does.

Ceiling: unchanged. One property on the global object; no loop, cap, budget or timeout moves.

Verify: `crates/meow-js/tests/window_identity.rs`:
`a_window_is_its_own_frames_and_a_missing_child_reads_undefined` was RED first (the same
`cannot read property '__tcfapiLocator' of undefined` error) and GREEN after;
`a_strict_page_may_assign_frames` passes both ways and guards the replaceable setter; the existing
`parent`/`top`/`opener`/`length` assertions stay green.
Date: 2026-12-22.

## D551: The crash hunt leaves no case file and crosses the clamp

Why: `run_page` wrote each fuzz case to the pid-named `page_file()` under `CARGO_TARGET_TMPDIR` and
never removed it, so every run added one file to `target/tmp`. And the grammar kept its numbers
within +-1e8, so the clamped huge-length path ("Huge CSS lengths are clamped before layout") was
never exercised by the hunt; the text-length family (text-indent, letter-spacing, word-spacing,
font-size, line-height) was guarded only by the two hand-written clamp pages.

How: `run_page_exclusive` removes the case file when the case passed and keeps it when it failed or
crashed so the page can be pasted; `failure` holds the pass criteria once for both the property
check and that cleanup. `stylesheet` and `layout_mix` draw the five clamp extremes (`1e308px`,
`-1e308px`, `1e39px`, `1e300%`, `calc(1e308px)`) onto width, height, margin, font-size, line-height,
text-indent, letter-spacing, word-spacing and grid-row, and every generated page carries a fixed
piece with each extreme on each property, so the clamp is hit on every gate run. `corpus.rs` gains
fixed generated pages for huge text-indent, letter-spacing, word-spacing, font-size and line-height.
No cap moved and the clamp itself is unchanged; the widened hunt found no crash.

Verify: `fuzz_pages.rs::a_passing_case_leaves_no_case_file_behind` was RED first (the passing case
left `fuzz_pages_case.<pid>.html` behind) and GREEN after; `fuzz_pages.rs` stays green with the
default 12-case run, and `corpus.rs::huge_text_indent_is_clamped`,
`huge_letter_spacing_is_clamped`, `huge_word_spacing_is_clamped`, `huge_font_size_is_clamped` and
`huge_line_height_is_clamped` pass with `cargo fmt --all --check` and `cargo clippy --workspace
--all-targets -- -D warnings`.
Date: 2026-12-22.

## D553: The document's members live on `Document.prototype`

Why: the document was a plain object whose members were its own properties, so a page that patched
`Document.prototype.x` — frameworks wrapping `getElementById`, `querySelector`,
`addEventListener` — never reached `document.x` (KNOWN_ISSUES). `Document.prototype` was in the
chain since the interface objects exist, but every member shadowed it.

How: the document's member table moves from the instance literal to `Document.prototype` through
`Object.getOwnPropertyDescriptors`, so the methods and the `cookie`/`location`/`referrer`
accessors keep their descriptors, and the instance owns only its listener table (`_l`).
`Object.assign(document, ET)` goes: the listeners come from `EventTarget.prototype` through
`Document.prototype`, as on every other target, so an `EventTarget.prototype.addEventListener`
patch reaches the document too. The chain is unchanged — `HTMLDocument.prototype` on
`Document.prototype` on `EventTarget.prototype`, not `Node`, because the document has no node id —
and the debug watch proxy's `prop in target` test sees the inherited members, so none is
reported missing. No cap, budget or trust rule moved.

Verify: `crates/meow-js/tests/interfaces.rs`'s
`the_documents_members_live_on_its_prototype` was RED first (`document.getElementById` returned
the real element and `hasOwnProperty` was true) and GREEN after: a probe assigned to
`Document.prototype.getElementById` is what `document.getElementById` returns, a member added
to `Document.prototype` reads through `document`,
`Object.prototype.hasOwnProperty.call(document, 'getElementById')` is false, `instanceof`
`HTMLDocument`/`Document`/`EventTarget` stay true, and `document.cookie`, `document.referrer`
and `document.location` still read. `interfaces` (7 tests), `document_cookie`,
`document_collections`, `document_metadata`, `document_write`, `document_fragment`, `events`,
`compat_interfaces`, `compat_globals`, `window_identity`, `prelude_apis`, `wrappers`, `dom`,
`dom_members`, `history_api` and `js_events` (166 tests) pass, with `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D554: document.URL and document.documentURI follow the current history entry

Why: `history.pushState`/`replaceState`/`popstate` moved `location` but `document.URL` and
`document.documentURI` kept returning the loaded address (`n.getHref`), so a page that read its own
URL after pushing — printing, sharing, relative-URL code — saw the old one. KNOWN_ISSUES listed it.

How: both getters return `hrefNow()`, the same cached entry URL `location.href` reads, so they follow
a same-document push, replace or traversal and agree with `location.href`. The pushed value is the
one `entryHref` already checked as same-origin; `document.baseURI`, relative links and the shell's
origin, cookie, storage and policy decisions still read the loaded address (`n.getHref`/`getBaseHref`).

Ceiling: nothing raised. No request, navigation, policy, cookie or storage decision reads the pushed
value; a cross-origin push still throws `SecurityError` and leaves `document.URL` alone; relative
URLs keep the loaded address.

Verify: `crates/meow-js/tests/history_api.rs::a_pushed_entry_moves_document_url_and_document_uri`
was RED first (`document.URL` and `documentURI` stayed `.../dir/page.html` after `pushState`) and
GREEN after: they end in `/a/b`, equal `location.href`, return the loaded URL after `back()`,
`document.baseURI` and a fresh relative `a.href` still resolve against the loaded address; the
cross-origin test now also checks `document.URL` is unchanged. `history_api`, `document_metadata` and
`base_url` are clean with `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D557: A version change waits for the database's other connections

Why: `indexedDB.open(name, higher)` upgraded at once while other connections of the same database
were still open. They heard `versionchange`, but the new version and schema landed over a live
connection and the opening request never heard `blocked` (KNOWN_ISSUES), so a page holding a
connection could not learn it had to close it first.

How: the open's timer body is an `attempt` closure. When the wanted version is above the stored
one it fires `versionchange` on every other open connection; if any is still open it fires
`blocked` on the request, queues `attempt` on the record's `waiting` list and returns with the
request pending. `IDBDatabase.close()` calls `idbResume`, which schedules the first queued attempt
on a timer once the connection set is empty, and a close inside a `versionchange` or `blocked`
handler leaves no connection, so that attempt runs the upgrade at once with no second `blocked`.
The new connection joins `conns` only when the upgrade starts, so a blocked request cannot block
itself, and the version, schema and rollback path are unchanged. Nothing spins while blocked: one
queued closure per blocked request, bounded by the page's heap, the request stays pending, and
`indexedDB.deleteDatabase` drops the queue with the record. The per-site 16 MiB and all-site
64 MiB quotas and the one-second save batching are untouched, and an open at the current version
or on a database with no other connection behaves as before.

Verify: `crates/meow-js/tests/indexeddb.rs` — `a_version_change_waits_for_another_connection_to_close`
was RED first (the log had no `blocked`: `vc 1->2 1 | upgrade 1->2 | success 2 one+two`) and GREEN
after; `a_lone_open_at_a_higher_version_hears_no_blocked`,
`closing_inside_versionchange_lets_the_upgrade_run` and `a_blocked_open_leaves_the_tick_running`
(blocked request stays pending, the next timer tick still runs, the version is still 1) pass, with
the six existing tests (10 tests in the file), `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D565: The decisions log checks the date line of entries from D500 on

Why: merges keep misplacing the end of an entry. D529 had lost its `Date:` line and ran straight
into the next heading, and `scripts/decisions_check.sh` only checked headings, numbers and bodies,
so the gate accepted it.

How: the checker requires every entry from D500 on (older entries predate the rule and stay exempt)
to end, before the next heading or the end of the file, with a `Date: YYYY-MM-DD.` line and a blank
line before the next heading, and its report names the offending decision. The entries already in
the log that broke the rule were given their date line (the date of the commit that added the entry)
and the missing blank separator. No entry's text changed.

Verify: `scripts/tests/decisions_check_selftest.sh` gained a copy with the first dated entry's
`Date:` line removed (RED first: accepted) and a copy with its blank separator removed (RED first:
accepted), both refused naming that entry and GREEN after; the tree's own log passes with the new
rule.
Date: 2026-12-22.

## D556: The viewport glide carries both axes

Why: `PageDoc`'s glide (`glide_to`, `glide_from`, `glide_to_fragment`, `advance_scroll`,
`next_scroll_frame`, `scroll_to`, `max_scroll`) held one `ScrollAnimator` for y and read and wrote only
`viewport_scroll().y`, so a fragment link or `scrollIntoView` that moved the page sideways jumped x at
once while y glided, and a horizontal-only fragment link did not glide at all.

How: `PageDoc::glide` is a `Glide` — the pair of animators `BoxGlide` already was, renamed and shared
by the viewport and the boxes: one `ScrollAnimator` per axis on one clock. `advance_scroll` samples
both axes, `next_scroll_frame` takes the minimum over both axes of the viewport and every box,
`glide_to`, `glide_from`, `scroll_to` and `scroll_to_xy` take and return `(x, y)`, and `max_scroll`
returns an x/y pair asking Blitz's own clamp for each axis (`scroll_viewport_by(-MAX_SCROLL_OFFSET,
0.0)` for x). `meow_js::ScrollRequest` carries `(x, y)`, so `scrollTo`, `scrollBy` and a smooth
`scrollIntoView` move both axes through the same one-entry queue, and `scroll_into_view` aims x in the
nearest alignment (`inline` is not read). `scroll_reported` and `scrolled` compare both axes, so a
sideways-only move fires its `scroll` and a page that cannot scroll x fires none. No clamp, cap, loop
or event ceiling changed: the same `MAX_SCROLL_OFFSET`, the same one sample per frame, the same one
`scroll` per move and one `scrollend` per glide.

Verify: `crates/meow-shell/tests/smooth_scroll.rs` — `a_fragment_navigation_glides_x_over_frames`,
`a_smooth_scroll_into_view_glides_x_too` and `a_page_that_cannot_scroll_x_hears_no_x_move` were RED
first (the fragment and the smooth `scrollIntoView` moved x at once) and GREEN after; the 13 tests
already there stay green, as do `box_scroll`, `scroll_events`, `wheel_scroll`, `wheel_event`,
`js_events`, `find_scroll`, `interaction`, `box_scroll_queue`, `viewport` and `prelude_apis`, with
`cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
Date: 2026-12-22.

## D567: A module knows its own address

Why: `import.meta` was empty. Vite, and what builds on it (SvelteKit, Astro, Nuxt), finds every chunk with
`new URL('../chunks/x.js', import.meta.url)`, so the first dynamic import threw `Invalid URL` and the page
stayed blank: https://crates.io/ showed nothing.

How: `modules::declare` in `crates/meow-js/src/modules.rs` is where every module is declared, a script's and an
import's alike, and it sets `import.meta.url` to the module's name, which is the URL it was asked for. An inline
module's name carries a fragment that only tells the page's inline modules apart; its address is the page's.

Ceiling: a module redirected by its server keeps the URL that was asked for, and `import.meta.resolve` is absent.

Verify: `crates/meow-js/tests/modules.rs` (`import_meta_url_is_the_modules_own_address`), RED first.
Date: 2026-12-22.

## D563: One test program for each big crate

Why: Cargo makes a program of every file in `tests/`, and each held the whole engine: 233 programs of about
180 MB to link, write and load. A gate after one changed line linked two hundred of them. Measured on the same
laptop, before and after:

| | before | after |
|---|---|---|
| build every test, nothing built yet | 250 s, 44.6 GB | 229 s, 3.5 GB |
| build every test after a line in meow-js | 159 s, 521 CPU s | 4 s, 18 CPU s |
| the same after a line in meow-net / meow-shell | 162 s / 83 s | 6 s / 4 s |
| the gate | 295 s median of three days | 110 to 115 s |

How: meow-js and meow-shell set `autotests = false` and name one test, `tests/all.rs`, whose modules are the
files beside it; no test file changed but one that starts itself by name. `scripts/test_modules.sh` writes the
list and the gate fails on a file that is not on it; `.gitattributes` joins the lists of two branches. The gate
runs each file's tests in a process of its own, as when each was a program, so a test may still set the
environment or a process-wide switch. The crates we did not write are now compiled for tests at `opt-level = 1`
without debug info: they are compiled once and run by every test. (`meow-net` did the first half for sixteen
files before.)

Not covered: `cargo test --test shell` without the gate runs the files' tests in one process. A backtrace names a
dependency's functions but not their lines.

Verify: the same 2054 tests pass, and `cargo test --test js -- --list` with `--test shell` names 1413, the number
of `#[test]` in those files. `scripts/tests/workflow_selftest.sh` covers the gate's runner.
Date: 2026-12-22.

## D561: The page cache outlives the run

Why: D40 kept the HTTP cache in memory alone, so every launch downloaded again what the servers had said was
reusable. Ten real sites, each opened twice by a new process: the second visits
downloaded 26.0 MB in 562 requests before this and 6.2 MB in 186 after (bytes counted after decompression).

How: `crates/meow-net/src/disk_cache.rs` is a second level under `cache.rs`. What the memory cache stores,
confirms or drops is written, rewritten or deleted as one file, and a lookup that misses in memory reads the
file and puts it back as old as it is, so freshness, the per-site and per-cookie-jar key, `no-store` and the
policy a stored page runs under are decided where they were. The shell gives it `$XDG_CACHE_HOME/meowrust/http`
(or `~/.cache/...`), for the session's owner alone, as it does the cookie file.

`Vary` no longer keeps most of the web out of the cache. It names the request headers an answer depends on, and
all but three are the same on every request here or never sent (`User-Agent`, `Origin`, `Authorization`), so such
a response is one copy. One that varies on `Cookie` is kept only with an `ETag` and asked about every time; one
on `Accept`, `Referer` or `*` is still not kept.

Private: files are 0600 in a 0700 folder, named by hashes, so a listing names no site; the address is inside.
`no-store` never reaches the disk, and neither does what a server under an accepted certificate
sent, for the rest of the run, even after HSTS dropped the exception: that acceptance is for one run. Rejected: SQLite or one packed file (a crash or a full disk can take every
entry with it), and a writer thread (a write queued behind an invalidation would bring the old copy back).

Ceiling: 256 MiB and 16,384 files, the longest unused deleted down to nine tenths; one file at most 16 MiB of
body and 1 MiB of strings. A file cut short, damaged, from another version or under another address's name is
deleted and the server asked. Two browsers at once each count the folder for themselves; only the owner writes.

Verify: `crates/meow-net/tests/disk_cache.rs`, each "run" a process of its own: a fresh page is not asked for
again, a stale one is confirmed with a `304`, `no-store` leaves no file, and a damaged or misplaced file is a miss.
Date: 2026-12-22.

## D572: A form POST's answer is shown by its type, as a GET's is

Why: `post_http` decoded every answer to a form POST and built it as an HTML page. A form may post to
any site, so a hostile page could send markup to an API that repeats it in JSON or plain text and have
it parsed, with its scripts, in that site's origin. A GET has had the rule against that since T9
(`view::kind`); the POST path never got it. It also showed an attachment (an "Export" form's file) as
a page instead of saving it.

How: `post_http` asks the same two questions as `load_http`: an attachment goes through the new shared
`attachment_html` (saved for the user's own submit, named and not saved for a script's, nothing written
after Esc or without a downloads directory), and anything else through `page_html`, which parses only
HTML and XHTML and shows the rest as text or an image. As for a GET, a type that is neither text nor an
image (`application/json`) counts as an attachment. The submit carries the request's `Download`
mark and the stop flag, as a GET does. The document's type is read from the answer's own URL, not the
form's action. An attachment that answers a POST is read whole under the page cap (32 MiB) before it is
written, where a GET's is streamed.

Verify: `crates/meow-shell/tests/post_forms.rs`: `a_posted_answer_that_is_not_html_is_never_parsed_as_html`
(RED first: the answer's `<script>` was in the page as sent),
`a_posted_answer_that_is_an_attachment_is_saved` and `a_scripts_posted_attachment_is_not_saved` (RED
first: the file's bytes were the page), GREEN after, with the existing form, download and top-level
tests.
Date: 2026-12-22.

## D562: A launch does its waiting at once

Why: a launch waited for the page's server, then for the graphics stack, then for the desktop's colour scheme,
one after another, and started the graphics stack twice (once to ask which adapter there is, once to draw).
Vello compiled the shaders of all three anti-aliasing methods though a frame only ever uses one. And Vulkan's
loader opened every driver installed, seven on the laptop, one of them a software renderer with a compiler of its
own. The same page on the same laptop, old and new binaries in turn:

| | before | after |
|---|---|---|
| launch to first frame, median | 440 ms, 0.38 s of CPU | 320 ms, 0.28 s |
| the first launch ever (no shader cache) | 2.1 s, 5.7 s of CPU | 1.2 to 1.4 s, 2.6 s |
| resident, a small page | 121 MB | 57 MB |
| resident, a long Wikipedia article / BBC News | 262 / 250 MB | 169 / 129 MB |

How: `start_graphics` runs on a thread from the first moment. It makes the window's renderer, asks that
renderer's own instance for the adapter, and has it make the device and compile the shaders of the method it
draws with (`warm_up` in the vendored anyrender_vello). `resume` takes both when that adapter can draw in the
window, and makes its own otherwise. The colour scheme is asked for on a second thread. What fails and what it
says are unchanged: a missing adapter is still named before any window, after an unreadable target is.

`gpu.rs` reads which GPUs the kernel has and tells the loader to open their drivers alone, and wgpu to start
Vulkan alone. A user's or a test's own setting is left as it is, and so is a machine with a GPU this does not
know or none. An X11 launch loads every driver too: a GPU cannot draw on an X server without DRI3 (Xvfb, VNC,
`ssh -X`), and only the software renderer can. When the chosen driver gives no adapter, the program starts itself again once with every driver
and interface allowed. The C allocator gets two arenas instead of one for each thread, each 64 MiB with free
pages no other thread can use: a quarter of what a page's memory grew to. Tried and dropped: collecting a page's
garbage once it is idle, which gave back about 1 MB of Wikipedia's 40 MB of live JavaScript objects.

Ceiling: two threads, both joined before the window opens. With two adapters, one of which cannot draw in the
window, the early device is thrown away.

Verify: `tests/gpu_drivers.rs` for the choice; by hand, a sandbox with the GPU listed and its device absent, where
the restart draws with the software renderer as before; the window proof, `tests/failure_paths.rs` (no adapter, no compositor) and `tests/window_path.rs`.
Date: 2026-12-22.

## D573: A cookie file or a site's databases that cannot be read are kept aside, not written over

Why: a cookie file with one damaged byte, a damaged header, no read rights or a size over the limit was
logged and then replaced by the next save, so every saved login in it was gone with no copy left; a
test asked for exactly that. `indexedDB` had the same hole one step earlier than its `.bad` rule: a file
that was not UTF-8, could not be opened or named another origin read as "no databases", was never
marked as damaged, and the site's next write replaced it.

How: `load_cookies` sends every file it cannot use, except an empty one, through one `set_aside`, which
uses the three backup slots that were there for files of another version. When no slot is free, or the
rename fails, the file stays and this run saves no cookies, as it already did for another version's
file. This replaces the part of D529 that kept a non-cookie file out of the backup slots: there was one
slot then, and an existing backup is still never replaced. The native `idbLoad` marks a file that holds
something but gives no text for this origin, so the next save renames it to `.bad`.

Not covered: `indexedDB` keeps one `.bad` file for each site, so a second damaged file is still written
over while the first `.bad` is there. The damaged file is kept for a person; nothing repairs it.

Verify: `crates/meow-net/tests/cookie_persist.rs::a_corrupt_file_starts_an_empty_jar_and_is_set_aside`
and `a_file_with_a_damaged_header_or_over_the_limit_is_set_aside`, and
`crates/meow-js/tests/indexeddb_disk.rs::a_file_that_cannot_be_read_as_the_sites_text_is_kept`. A file
without read rights and a rename that fails have no test.
Date: 2026-12-22.

## D575: A tag may carry 1024 attributes, and the scan ends a tag where the parser does

Why: html5ever compares each attribute with every earlier one of its tag, so 100 000 different names in one
tag held the page's thread for 5.5 s, and the cost grows with the square: a 4 MiB page of one tag had no end in
sight. An end tag's attributes cost the same, though they are thrown away. `<html>` tags add up another way:
each repeated one is merged into the first, which reads all the attributes gathered so far, so 8000 of them
with 50 names each hung as well. The test for this repeated one name, which matches at the first compare.

How: `depth::scan` counts a tag's attributes and refuses the page past `MAX_ATTRIBUTES`; a repeated `<html>` or
`<body>` pays in the element bound for what it is merged into. To count them the scan reads a tag as the
tokenizer does. Before, a tag ended at its first `>`, even in a quoted value, so `<a x="><plaintext>">` hid the
rest of a page from the scan, and markup kept in an attribute counted as elements. `Scan::refusal` is the one
rule for the page and its frames. Pages are refused rather than cut: no page writes near the limit.

Ceiling: 32 MiB of tags at the limit is some 3 billion compares, seconds rather than hours. `innerHTML` needs
none of this: it is parsed in pieces, with the script deadline checked before each. `meow-cli` has its own
guard, which counts no attributes. The scan still loses step with the parser after `</titlex` in a `<title>`,
in a `<![CDATA[` section and in a script that holds `<!--<script>`; the tree is measured after the parse for that.

Verify: `crates/meow-shell/tests/bad_pages.rs` (no answer in 10 s before, 0.1 s after) and `depth.rs`'s own
`a_tag_ends_and_counts_its_attributes_where_the_parser_does` and `a_tag_with_too_many_attributes_is_refused`.
Date: 2026-12-22.

## D574: Every request a page makes follows its `Referrer-Policy`, from the cache too

Why: only the next navigation followed the policy. Images, sheets, fonts, frames, scripts, modules, workers and
`fetch()` used the default whatever the page said, so a page with `no-referrer` still named itself to every host it
used. The `OPTIONS` before a cross-origin `fetch()` was worse: it sent the page's whole address, query included, to
the other origin under any policy. A page from the HTTP cache, in memory or on disk, had lost its policy altogether.

How: `ScriptPolicy`, which already goes from the response to everything that asks for something, also carries the
`ReferrerPolicy`, so no request needed a new way to learn it. `PageRequest` names it for `fetch()` and its preflight,
which now go through `referer_for` like every other request. The cache keeps it beside the CSP; the files on disk
have one field more, so their version is 2 and older ones are not read.

Not covered: `<meta name=referrer>`, `referrerpolicy=` and `rel=noreferrer` are not read; `no-referrer-when-downgrade`
and `unsafe-url` still count as the default, which says less than they allow. A worker's own `fetch()` names the
worker's script, to its own origin only. A page from the cache still loses its `Refresh` header.

Verify: `crates/meow-shell/tests/referrer_policy.rs` (every kind of request, four policies, from the network and from
the cache) and `crates/meow-net/tests/disk_cache.rs::a_page_from_the_next_run_keeps_its_referrer_policy`.
Date: 2026-12-22.

## D576: A form whose files cannot all be sent is not sent, and the window says so

Why: files past the form's 64 MiB, and a file moved or made unreadable after it was chosen, went out as an empty
part under their own names. The server stored the empty file as the upload and answered that all was well. The
only sign was a line on stderr. A file the picker leaves out for its size was just as silent.

How: `encode_form` answers an error instead, so `LinkNav` queues nothing: the page stays, with everything typed
in it. The reason goes to `file_picker::notify`, which the window shows as its title, as it does for the tab
limit and a saved download; the picker's refusals go the same way. This replaces what D541 did with a file that
does not fit; its shared budget and the read that stops there are unchanged.

Not covered: the limit is still 64 MiB, since the body is built in memory. A page's own `fetch()` upload does not
come through here.

Verify: `crates/meow-shell/tests/file_fields.rs::a_form_whose_files_cannot_all_be_sent_is_refused`.
Date: 2026-12-22.

## D577: Servo becomes the engine; the shell starts from servoshell

Why: the goal is a browser the owner can use every day. Of 52 sites 25 look right on our engine and 38 on Servo 0.9.0 under
an honest name (F020). What we lack is mostly the DOM itself: 281 names Brave has on every element, Shadow DOM, frames,
video. Writing those takes far longer than building a shell, and Servo is the one other whole engine in Rust.

How: a second workspace, `browser/`, with its own lock file and target folder, since both engines use stylo and one
workspace would make them share its features. It starts from servoshell's desktop code (MPL-2.0; each copied file keeps
its header, and `VENDORED.md` names the version and our changes), then gets what we have: the address rules, history,
bookmarks, session, settings. Today's browser stays as it is and stays the one to use until the new one is better at
everything on the site list; then the old engine's crates go, in one change that can be reverted.

The name sent is ours and Servo's, never Firefox's, which is Servo's default.

Rejected: finishing our own engine; Servo's script engine or page code inside Blitz (each is tied to the other); a shell
from nothing (servoshell has the dialogs, menus and pickers); WebKitGTK (C++, kept as the way out).

Ceiling: ours to write or live with: downloads, cookies lost on a kill, `MediaSource` for YouTube, Discord. A page takes two
to three times the memory. The limits we put on hostile pages (attributes, depth, time) do not carry over: Servo has its
own or none, and each is to be tried again there. Servo's version is pinned and raised by hand.

Verify: `docs/findings/020-engine-check.md`; the site list is run again on `browser/` at each step.
Date: 2026-12-22.

## D578: A file that breaks off is an error in the browser on Servo

Why: Servo takes what arrived before the connection broke for the whole file. Half a script ran and its `onload`
fired, `fetch()` handed over the half, and the half came back from the cache for as long as the server allows.

How: `servo-net` is carried in `browser/vendor`, as it is on crates.io plus this change. The body ends with an error,
marked as one that failed to decompress: `fetch()` in `servo-script` passes on no other kind, and carrying that
crate too would mean 868 files for one line. The response is marked as aborted, which keeps it out of the cache.
On HTTP/1 a body without a length still ends when the server hangs up; HTTP/2 marks the end itself.

A live stream (`EventSource`) has no whole and mostly ends by breaking off: a server restart, the laptop asleep. Servo
connects again only after an end without an error, so since this change such a stream stayed silent until the page was
loaded again. It takes this one error for an end now (`dom/eventsource.rs` in `servo-script`).

Not covered: a page that breaks off shows what arrived, as other browsers do, but says nothing about it. HTTP/2 has
no test of its own. The error a developer sees names decompression, not the connection.

Verify: `browser/tests/headless.rs`: `a_script_that_breaks_off_does_not_run_and_is_not_kept`,
`an_event_stream_that_breaks_off_connects_again`.
Date: 2026-12-22.

## D579: The browser on Servo saves its logins while it runs

Why: Servo writes its cookies only when it closes in good order, so a crash or a kill signed the user out everywhere.
It wrote them straight over the old file, so a full disk or a kill at that moment lost them all. The passwords typed
into a server's own login box (HTTP authentication) went into a file too, in the clear.

How: in the vendored `servo-net` a thread looks every 5 seconds whether the cookies or the list of HTTPS-only sites
changed, and writes them to a new file (0600, synced) that then takes the old one's place. Closing does the same once
more. As D441 has it for the older browser, a cookie without a date ends with the browser. HTTP passwords stay in memory.
A private window's cookies are never written.

Not covered: what a page set in the last 5 seconds before a kill. Two browsers on one profile still write over each
other's cookies. Cookies are not encrypted; the folder is the user's alone (0700).

Verify: `browser/tests/headless.rs::a_login_outlives_a_kill_and_a_session_does_not`.
Date: 2026-12-22.

## D580: The last run's tabs come back unloaded, in the browser on Servo

Why: a browser that forgets its tabs at every restart is not one to use every day. Loading them all at the start costs a
page's memory each, two to three times what our own engine took, and a page that ended the last run would end this one too.

How: the tabs are kept in the file the older browser uses (`meow-profile`), with one line more that says which was in
front; the older browser skips that line. At the start only that tab loads. The others stand in the row as an address, and
load when they are first looked at. After a run that did not end well none loads and a start page is in front: so nothing has
to be asked, no tab is lost, and the page that broke the browser is not opened again by itself. An address given at the
start opens in front, beside them. The file is written when the tabs change, not only at the end.

Not covered: a tab's own history, its place on the page and what was typed there; its title and icon show once it loads. The
tabs of several windows come back in one. A second browser on the same profile neither opens nor saves tabs. A page
that was the answer to a form is asked for again as an address.

Rejected: a bar that asks whether to reopen the tabs (one more thing to answer, and "no" loses them); a hidden empty page
for each tab (its own script engine and threads, and a blank page in its history).

Verify: `browser/tests/headless.rs::the_tabs_come_back_and_only_the_one_in_front_loads`.
Date: 2026-12-22.

## D581: History and bookmarks in the browser on Servo, on pages of their own scheme

Why: `meow-profile` has the files and the pages, and the new browser used neither. servoshell's own pages are under
`servo:`, which any site without encryption may `fetch()` and read (tried; an encrypted one is refused, as mixed
content). A history page there would hand every visited address to such a site, or to whoever sits on its line.

How: `meow://start`, `meow://bookmarks` and `meow://history` answer only when they are the page of a tab, not to `fetch()`, a
frame, a script or a picture. The new tab moved there because it shows the newest bookmarks. A visit is an address that
stayed for a second: the title comes after the address and over another channel, and a page that only sends on to the next
one is no visit. This also covers sites that change their address without a load. A visit counts as typed, which lets the
address row complete it by itself, only when the site typed is the site reached.
A star in the toolbar and Ctrl+D add or remove a bookmark, Ctrl+H and Ctrl+Shift+O open the pages. Ctrl+B is not used: it
makes text bold in chats and documents, and the browser takes its keys before the page does.
Runs driven by a program, or that only take a picture, write no history.
The browser's own keys are looked at before the toolbar sees them. The toolbar took every key while the address row had the
keyboard, as it has in each new tab, so none of them worked there. The page is still told when Ctrl, Alt or Meta is let go:
otherwise the click after Ctrl+T counted as a Ctrl+click.

Not covered: what was typed in the address row is not completed yet. A visit in the last second before the end is lost. The
page of a failed load is written down like any other. No way yet to delete history from the page.

Verify: `browser/tests/headless.rs::a_website_cannot_read_the_browsers_own_pages`,
`browser/tests/headless.rs::the_places_a_user_was_at_are_written_down_with_their_titles`.
Date: 2026-12-22.

## D582: One browser on a profile; a second start hands its address over

Why: a second browser on the same profile kept no tabs, and at its end it wrote its own cookies over those of the first:
logins made there since were gone.

How: the first browser holds a lock in the profile's folder and listens on a Unix socket beside it. A second start sends its
address there and ends once the first has taken it; the address opens in a tab of the window last used, and a start without
one opens a new window. The lock decides and not the socket, which stays behind after a kill. While the first is still
starting or already ending nobody answers, so the second tries both again for five seconds, then says so and ends. A run
driven by a program, or one that only takes a picture, has to run itself: beside a running browser it gets an empty profile
that is gone afterwards.

Rejected: a second browser that reads the profile and does not write it (a login made there would be lost in silence).

Not covered: a browser that hangs is not noticed, since the part that listens goes on. "Does not answer" is only written to the
terminal. Wayland lets no window come to the front by itself, there the desktop can only show that it asks for attention.

Verify: `browser/tests/headless.rs::a_second_start_leaves_the_profile_to_the_browser_that_runs`.
Date: 2026-12-22.

## D583: The browser on Servo lists matches under the address row, and Enter opens what was typed

Why: the older browser lists matches from the history and the bookmarks while someone types; the new one has the same files since
D581 and showed nothing.

How: up to six matches from `Store::suggestions`, read from the user's own files at each change of the text; nothing typed is
sent anywhere. Down and Up pick one, and between the list's ends lies what was typed. Enter opens what was typed unless one
was picked, since sites choose their titles and addresses. The address stands before the title, so that a title cannot pass
for one. The list hangs over the page, so clicks inside its edge go to it and not to the page.

Rejected: completing the address inside the row, as Firefox does for typed and bookmarked ones. Enter then opens something that
was not typed.

Verify: `browser/src/desktop/suggestions.rs::enter_opens_what_was_typed_unless_a_match_was_picked`.
Date: 2026-12-22.

## D584: An address opens although the tab still waits for another site

Why: a site that takes the call and says nothing held its tab. The row showed each address typed after it, and none was asked
for, until the silent site hung up.

How: `servo-constellation` is carried in `browser/vendor`, as it is on crates.io plus this change. It drops a new load of a tab
while another waits for its answer. Now the waiting one is closed first, as the engine does it for frames; also when it was
the first page of a new tab. Only for loads the browser asks for (address row, bookmarks), not for those of a page's own
scripts, where the first one still wins, and not for Reload, which goes through the page.

A load that the history has already moved to is not dropped, the new one takes its place there: Back to a page that has to be
fetched again, or the page shown after a crash. Dropped, the history named a page that was closed, and after the next Back
the tab took no address any more.

Rejected: opening the address in a new tab in the old one's place (its history would be gone).

Not covered: the toolbar's X still stops nothing.

Verify: `browser/tests/engine.rs::a_silent_site_does_not_hold_its_tab`.
Date: 2026-12-22.

## D585: The stop button and Escape end a page's load

Why: the toolbar showed an X while a page loads, and it only wrote a warning to the log.

How: it runs `window.stop()` in the page, the one way the engine offers; Escape does the same when the page has no use of its
own for the key. On a page that is done nothing happens, since it would break off what the page asks for later.

Not covered: a page that puts a function of its own in the place of `window.stop`. A site that has not answered yet shows no
X, since the engine tells of a load only then; another address can be opened meanwhile (D584).

Verify: `browser/src/window.rs::stop`, by hand with `~/orch/lab/window/site/slow.html`.
Date: 2026-12-22.

## D586: Files are saved, and a site asks before it sends one by itself

Why: Servo has no downloads. An answer it cannot show became a page "Unknown content type", and `Content-Disposition` was not
looked at.

How: `servo-net` is carried in `browser/vendor` already. Where an answer's headers are in and its body is not, it now asks the
browser whether this is a file. If so the body goes to the browser part by part, over a channel with few places, so that a slow
disk slows down the site and does not fill the memory. The tab gets an answer 204 that is not kept, which leaves it on its page.
The transfer belongs to no tab: closing the tab or opening another address does not end it.

- A file is what the site calls one (`attachment`), and in a tab also what the engine has no way to show, by the engine's own
  list. A document inside a frame is not saved by itself.
- Saving is the old browser's `save_stream`: a hidden name until the file is whole, a name of its own beside an older file, no
  folders or leading dots in a name from the site. An unfinished file of a browser that is gone is removed at the next start.
- A click, Enter or Space lets one file through in the next 30 seconds, up to three saved up, and none when it was on the row
  of files, so a page that starts its file some seconds after the
  click works. Any other file waits in the row under the tabs for "Save", and nothing of it is on the disk until then. Ten
  wait at the most; more are dropped. Files the user clicked for do not count, so a page cannot fill the row against them.
- A tab that was opened for a file has no page and closes, unless it is the last one of its window. In any other the address
  row goes back to the page's address: it must not name the file above a page that is not it.

Rejected: writing in `main_fetch` from the channel that also fills the page (the whole file would be in memory, and closing the
tab would cut it off). Asking about every file (nobody reads the tenth question).

Not covered: `<a download>`, and files a page makes itself (`blob:`, `data:`), which open like any link. Going on after a break.
A text file sent as `text/plain` that is none. An answer without a type. A download still running when the browser is closed is
lost, without a question.

Verify: `browser/tests/downloads.rs`; the row by hand with `~/orch/lab/window/site/files.html`.
Date: 2026-12-22.

## D587: A link marked `download`, and files a page makes itself

Why: "Export" in a web app makes the file in the page and clicks a link `<a download="name" href="blob:...">` that is not even on
the page. Servo followed it like any other link, so the page was gone and the file with it. The property `a.download` did not
exist, so the name never arrived either.

How: `servo-script` and `servo-script-bindings` 0.9.0 are now in `browser/vendor`, 13 and 5 MB, each unchanged in a commit of its
own. Pages get `download` on `<a>` and `<area>`. A click on such a link sends a request of its own, marked with the engine's
unused `Initiator::Download`, whose answer the page never sees. From there on it is a file as in "Files are saved, and a site
asks before it sends one by itself": same row, same click rule, same folder.

- Only for the page's own site, `blob:` and `data:`. A link to another site opens as before, as in Chrome: otherwise a page could
  name another site's page as it likes and have it saved.
- The name from the link travels in a header of the request that `servo-net` takes off before anything is sent. A name from the
  site itself goes before it.
- `blob:` and `data:` do not come over HTTP, so there is a second place at the end of `main_fetch`. There also a blob that the
  engine cannot show, opened without any link, becomes a file.
- A download link to nothing (404, no connection) shows in the row that it failed. A link that does nothing at all looks broken.
- A page's own policy (`Content-Security-Policy`) does not limit it. The engine would take `connect-src`, which is about what a
  page may read. It reads nothing here, and it may open the same address as a link anyway.
- A frame with `sandbox` and without `allow-downloads` cannot do it.
- A file that comes without any name gets its ending from its type: a PDF that a page made and opened is `download.pdf`.

Rejected: a script of ours put into every page. It does not see a click on a link outside the page unless it replaces the page's
own functions, and a page can take it apart.

Cost: a build of `servo-script` takes about 160 seconds, each time one of its files is new. `scripts/browser_gate.sh` therefore
no longer makes every file new after another checkout's turn, only the crates whose content differs from what was built last.

Not covered: letters outside ASCII in a name become `_`.

Verify: `browser/tests/downloads.rs`; by hand with `~/orch/lab/window/site/made.html`.
Date: 2026-12-22.

## D588: Closing the browser waits once for a file on its way

Why: closing the last window, or its last tab, ended a running download without a word, and there is no going on after a break.

How: the first time nothing closes and the row of files says why. Closing again within ten seconds does it. No window of its own
for the question: it would need an answer also from whoever only wants the browser gone, and the second press is the same move.

- It asks only when the browser would end: with another window open the file goes on by itself.
- Files that wait for "Save" do not count, as nothing of them is on the disk. Nor does a file that is saved or failed.
- Ctrl+Q, Ctrl+W, a tab's X and the window's X all ask. A page that closes itself, and a kill, do not.

Verify: `closing_waits_once_for_a_file_on_its_way`; by hand with `~/orch/lab/window/site/files.html`.
Date: 2026-12-22.

## D589: Files the user gives to a page, and text pages that were taken for files

Uploads worked for the site: a form, `fetch` with `FormData` and a file as the body arrive byte for byte. Three things
around them were broken:

- The input went on saying "No file chosen". The engine kept the choice and never drew it. A script that sets `input.files`
  had the same fault.
- "Cancel" said nothing to the page, and one of the choosers behind `rfd` answers it with an empty list, which the engine took
  for a new choice: it told the page of a change and dropped the files chosen before. Now an empty list is a cancel, and the
  page gets the event `cancel`.
- The engine held the input's type borrowed while the page's `change` handler ran. A handler that sets `input.type`, which is
  how pages forget a choice, crashed the page ("RefCell already borrowed").

A mistake of D586, corrected here: a page of type `text/plain; charset=utf-8` was saved and not shown. The engine's list of
what it can show compares the whole type, parameters included. It now gets the type without them, in our rule and in the
engine's own place, so plain text in other charsets is shown for the first time too.

A file dropped on the window opens in a new tab, no longer in place of the page: the engine has no `drop` event for pages, and
what was typed into the page would be gone.

Not covered: dropping a file into a page (Discord, mail). It needs drag events in the engine.

Verify: `browser/tests/uploads.rs`, `browser/tests/downloads.rs`; by hand with `~/orch/lab/window/site/uploads.html` and
`~/orch/lab/window/drop.py`.
Date: 2026-12-22.

## D590: Dialogs take the keyboard, menus open, editable boxes and copy buttons work

Seen in a real window, on pages of our own:

- With a dialog open, keys still went to the page: Enter pressed the button behind an alert again, and a new alert came up
  each time. Now an open dialog has the keyboard as it already had the mouse. The browser's own keys (Ctrl+W, Ctrl+T) go
  first, so a page that asks without end cannot hold its tab. Enter still held down from opening a dialog does not answer it.
- Enter alone no longer allows a permission or picks a device. A page can ask at the moment the user presses Enter. The button
  has to be clicked, or reached with Tab. In the sign-in dialog, Enter on "Cancel" cancels.
- A `<select>` menu closed again at the first click: Servo 0.9.0 hides it on every focus event but `blur`, and means the
  opposite. It also was drawn only when the mouse moved next. It opens by Space and the arrows too, and inside it the arrows,
  Page Up and Down, Home, End, first letters, Enter and Escape work.
- Boxes that a page makes editable (`contenteditable`, the message field of most chats) took no text. The engine has the code
  behind `dom_exec_command_enabled`, now on. Paste, cut and "select all" in them were missing and are ours.
- "Copy" buttons use `navigator.clipboard`, now on. Writing needs a click or a key shortly before. **No page can read the
  clipboard**: the engine would have given it to any page without a question, and there is no question to the user yet. Ctrl+V
  is not affected.

Also here, because it changes the same crate: a live stream (`EventSource`) whose connection breaks off connects again. Since
D578 a body that broke off is an error, and the engine took an error for the end of the stream.

Limits: pasted text comes in as plain text. In an editable box the arrow keys, Home and End do not move the cursor yet. No undo in fields, no zoom, no find in page yet.

Verify: `browser/tests/controls.rs`, `an_event_stream_that_breaks_off_connects_again` in `browser/tests/headless.rs`,
`a_key_leads_to_an_entry_of_a_menu`; by hand with `~/orch/lab/window/site/controls.html`.
Date: 2026-12-22.

## D591: What kept Discord's sign-in page blank

Found by printing what Discord's WebAssembly module asked of the browser last (`~/orch/lab/servo/trace/wasm.js`):

- The page stores files with the Cache API, and its module stops when `caches.open()` gives something that is no `Cache`. Servo
  0.9.0 has `caches` behind the switch for service workers, and nothing can be stored in it. Now `caches` is there without the
  switch, with `match`, `matchAll`, `put`, `delete` and `keys`. **What is stored lives in the page and ends with it.** A page has
  to expect that a browser empties a cache, so it loads the files again. Servo is building its own; take that when it can store
  a response.
- The QR code was made and not drawn. Servo hands an inline `<svg>` to its painter as XML and writes `xmlns` itself, so a
  drawing that names it too had it twice, which is not XML, and nothing was drawn. The same goes for names XML does not know,
  like `@click`. Such attributes are left out of the copy now. Many icons on the web are written this way.
- A change inside a drawing (a colour, a path) was not shown until the outer element changed. Now it is.
- The browser did not end after Discord's page. SpiderMonkey works on WebAssembly in other threads and, when a page's engine
  ends, waits until it has each of those tasks back. Servo put the finished ones into a queue that nobody read any more by
  then, and a module that never arrived in full was never finished. Now the waiting ones are run as cancelled, the unfinished
  modules are ended, and later ones go straight back. The function for that is not in Servo's glue code, so it is bound by its
  C++ name: a SpiderMonkey without it does not link.

Limits: no `cache.add()` and `addAll()`, no `Vary`, no sharing between a page and its workers. A drawing is painted anew at each
change, so an animated one costs more than in other browsers.

Verify: `browser/tests/controls.rs`, `a_module_that_never_arrives_does_not_hold_the_browser` in `browser/tests/headless.rs`; by
hand with `~/orch/lab/window/site/svg.html`, `svg2.html` and https://discord.com/login.
Date: 2026-12-22.

## D592: Icons take their colours from the page

An inline `<svg>` goes to a painter that gets it as a file of its own, so nothing of the page reached it: `currentColor`,
`var(--x)` and `fill` or `stroke` from a style sheet all came out black. Most sites draw their icons this way, and on a dark
page they could not be seen.

- Each element's style is written into the copy the painter gets, after servo PR 50891 (open). Colours are written the old
  way (`rgb()`), as the painter reads no other.
- A colour that changes from outside (the mouse over a button, a class on a parent) draws the icon again. Servo's change does
  not have this. The styles are compared after each layout; only a drawing whose text really changed is painted anew.
- **Icons that look the same share one picture.** When one of them changed, Servo threw the picture away: with the mouse over
  one icon, all others like it were gone. And an icon that changed while it was being drawn left the page waiting for a picture
  that never came (GitHub, one time in two). Both have been possible since D591 lets drawings change. Now a picture goes with
  the last icon that shows it, and whoever waits for it is told.
- `fill="var(--x)"` and `fill="inherit"` as attributes were thrown away, because each attribute went to its property's own
  parser, which knows neither. What that one refuses goes to the parser of style sheets now.

Limits: what lies deeper than one level below `<svg>` keeps its attributes only, because Servo's own style sheet hides the
children of a drawing and so gives what is inside them no style (servo PR 50672, a draft in another crate). Masks and HTML inside
a drawing (`foreignObject`) are not drawn. Every inline drawing is looked at after each layout.

Verify: `browser/tests/controls.rs`, the two tests `an_icon_that_changes_...` in `browser/tests/headless.rs`; by hand with
`~/orch/lab/window/site/svg3.html`, `twins.html` and https://github.com/servo/servo.
Date: 2026-12-22.

## D593: Pages can hand over video themselves (`MediaSource`)

YouTube, and nearly every site with long videos, does not give the browser an address. Its script fetches pieces of picture and
sound and hands them over. Servo has no `MediaSource`, so YouTube showed its page and an error in place of the video.

The page's side is after servo PR 47269 (closed, not merged), with more than one buffer. The player's side is ours. Two other ways were tried
first: the PR gives the bytes to the player as they come, and then WebM cannot be sought in; GStreamer's own library for this
(`gstmse`) locks up with two buffers.

- What a page appends is cut into frames by GStreamer's own readers of mp4 and WebM, and kept by time. So pieces can come in any
  order, replace others (another quality in the middle of a video) and be taken away.
- The player gets one input for each track and at most a second ahead, so a new quality is seen soon.
- Where the data ends the player is held, and goes on by itself. `waiting`, `readyState` and `buffered` say so to the page.
- 150 MB of picture and 12 MB of sound are kept for each buffer. Then what was played is let go, and when that is not enough the
  page is told that it is full. Each frame counts for 512 bytes more than it has, for a file can hold millions of empty ones.
- A page or a file can name any time. Frames further than 73 years from 0 are not kept, and none that lasts more than 4 years: sums
  of larger ones ran over the largest number, and that ended the whole browser. Live streams count their time from 1970, so a
  smaller limit (it was 18 years) loses all they show; this one holds until 2043. A jump goes no further than the player can count.
- H.264 is decoded on one thread. With more, FFmpeg holds back a picture for each: the picture stopped before the sound did, and a
  jump to near the end of the data never ended. One thread does 1080p at 200 pictures a second and takes half the power.
- A jump while the player has nothing left could hang: `GstPlay` pauses before it seeks, and is only paused once it has a next
  picture. After 300 ms it gets one from the new place.

Found on the way, for every video: it went back to the first picture when it had ended, `play()` on one that plays paused it, and
`waiting` never came. All three are repaired.

Limits: no `MediaSource` in workers or as `srcObject`, no lists of tracks, no copy protection (EME). `currentTime` moves
every half second, as it does for all videos. AV1 at 1080p and 60 pictures a second takes two processors.

Verify: `browser/tests/media_source.rs`; by hand https://www.youtube.com/watch?v=aqz-KE-bpKQ: play, pause, jump, 1080p, full screen,
another video.
Date: 2026-12-22.

## D594: A file can be uploaded, whole or in pieces (`blob.slice()`)

A page that sent a file the user had chosen, as the body of a request (`fetch(address, { body: file })`, `xhr.send(file)`),
broke: its script thread ended with "entered unreachable code". Servo took a reader only for a stream the page had made
itself, and a file on the disk is sent as a stream too. Files in a form, and files the page had read into memory before, were
sent another way and arrived.

Pages cut a file into pieces to upload it in parts, and give a blob another type with `slice(0, size, type)`. Servo, its
current version too, got most of this wrong:

- Reading a piece of a file on the disk with `text()` went on to the end of the file.
- `arrayBuffer()`, `stream()` and a piece as the body of a request took the whole file. A site that uploads in parts would
  have got the whole file each time, without the fault above.
- The address of a piece (`URL.createObjectURL`) never loaded, for a picture, a video or a download: the file manager asked
  whether the whole file has an address.
- After the first reading the piece told a smaller `size`, and a piece of that piece had the wrong bytes.
- A range asked of a piece was not looked at.

Now the file manager finds the file behind a piece and which of its bytes are meant in one place (`get_bytes_of`), for
reading and for loading. The permission to load belongs to the piece itself, so taking back its address holds. A piece of
something in memory gets its own copy when it gets an address, and so its own type.

Limits: a file that is sent to an address which redirects (307, 308) is not sent again, as before. A piece of a file on the
disk is loaded with the type of the file's name, not with the one the page gave. A page opened from the disk may not fetch
any `blob:` address (it did not before either).

Verify: `browser/tests/uploads.rs`.
Date: 2026-12-22.

## D595: The tab in front can be seen

With more tabs than fit, the row began at the first one, and the tab in front was outside it: after a start with the tabs of the
last time, after Ctrl+T, and after changing tabs by key.

The row goes to the tab in front when that tab changes its place or width, or the window its width. It stays where the user
scrolled it. The last tab takes the two buttons beside it along, so that `+` can be pressed again.

Verify: by hand, with a dozen tabs: start again, Ctrl+T, Ctrl+Page Down, scroll the row sideways, close a tab. There is no test: the
toolbar needs a real window.
Date: 2026-12-22.

## D596: The time of a video moves 25 times a second

The player told its time every 500 ms, and `currentTime` is only what it told last: progress bars and subtitles moved in jumps of
half a second. It tells it every 40 ms now. The page's `timeupdate` stays at four a second, as the standard asks.

Each report also looks at what is buffered. `media_source.rs` sorted all frames of a track for that; it remembers the result until
the frames change.

Measured with 30 minutes of video from a `MediaSource` (54,000 frames), processor time of the browser, two runs each: 10 to 11 % of
a core before, 15 to 16 % with the shorter step alone, 10 % with both. Largest jump of the time 0.50 s before, 0.04 s now.

Verify: `browser/tests/media_source.rs` asks for the time during one second and wants ten different ones; it got two before.
Date: 2026-12-22.

## D597: A jump in a video ends, whatever happens to it

Faults of the player, each seen on ordinary pages that load a file:

- The length was missing at `loadedmetadata` in 30 of 80 videos that loaded 16 at once, and a jump made there was lost in 5.
  `GstPlay` tells what it knows first and asks for the length after it. We ask at once.
- A page that takes a video away while it jumps froze for good, after 5 to 52 rounds of 16 videos. A demuxer that looks for its
  index jumps on its own thread, and the end of that jump (flush-stop) opened queues again that the player was closing. It does not
  get through any more once the player is stopped. 368 rounds without a freeze.
- In Ogg a jump never ended. The page wants to hear a time within half a second of the one it asked for, and Ogg lands where a
  page of the file begins. The player now tells the time that was asked for.
- A jump, or another speed, that a page asked for just as the jump before it ended froze the page (found in review, 12-23): the
  player held its lock and waited for ours, the page the other way round. Where a jump goes has a lock of its own now.
- `ended` did not come now and then on a busy computer (12-23). The player tells its position some milliseconds before it says that
  this was the end; the page then paused it, and one that is paused never says it. It is now paused after it has said so.
  A jump to the very end while it plays showed it at once.

Left: after such a landing `currentTime` says the time that was asked for until it plays on. GStreamer cannot jump in MP4 that is
stored in pieces (`moof`): that is an error, and ends the video.

Verify: `browser/tests/media_source.rs`. By hand: `lab/window/site/gone.html` (rounds) and `meta.html` in the orchestrator's folder.
Date: 2026-12-22.

## D598: A file is sent again after a redirect

A site can answer an upload with 307 or 308: send it to this other address. Bytes in memory went there; a file from the disk, or a
piece of one, did not, and the page waited for ever. The script now makes a new stream of the same file and sends it like the first
time. The second way of sending, for redirects only, is gone.

When the page of the file is gone before that, nobody sends it. The request ends with an error then. Servo asked for the next piece
again and again, and kept a thread of the network busy until the browser was closed (measured: one at full load, one at half).

Not covered: a page that goes away in the middle of sending. Its request waits, without work, until the browser is closed.
A stream the page made itself. The standard forbids sending that twice, and the request fails.

Verify: `browser/tests/uploads.rs` sends a file and a piece of one to an address that redirects, once and twice, and stops
the frame of a file before it is sent again.
Date: 2026-12-22.

## D599: An MP4 in pieces is kept on the disk while it plays

GStreamer cannot jump in an MP4 stored in pieces (`moof`) that is pushed to it: a jump was an error and ended the video. It can when
it keeps the file (its download mode, used before for `preload="auto"` only). When the first bytes of a file say that it is such
an MP4 (`mvex`), a player in that mode takes the place of the first one, before that got any data, and the same download goes on.

The kept file loses its name as soon as it is open, in this mode in general. It lay in `~/.cache` under its own name before, and
stayed there after a crash.

The cost: such a video is written to the disk as it arrives. Other videos are not touched, and neither is MediaSource.

Not covered: a `moov` that is not in the first bytes that arrive. Such a file plays, and a jump ends it as before.

Verify: `browser/tests/media_source.rs` jumps in `video.mp4` and looks for files left in the cache folder.
Date: 2026-12-23.

## D600: Boxes are cut out by a picture (`mask-image`)

Many sites draw an icon as a coloured box that a picture cuts out (`background: currentColor; mask: url(icon.svg) center/contain
no-repeat`). Servo's layout did nothing with the property, so each of these icons was a full square.

- `servo-layout` 0.9.0 is carried in `browser/vendor` for this, in a commit of its own as it is on crates.io. New in it is
  `display_list/mask.rs`: a box with a mask, and all that is in it, is painted through the painter's image mask. Where the
  picture goes is worked out by the code for background pictures.
- `webrender` 0.70.1, the painter, is carried too, for four lines in one shader. It took a mask's red for its strength, as
  Firefox hands it grey pictures only. So a white icon worked and a black one hid the whole box. What counts now is how opaque
  the picture is, as pages mean it. The other way was a grey copy of every mask picture, with rules for when to drop it.
- A picture that is missing or still on its way hides the box, as the standard has it. So no icon shows up as a square first.
- The style engine has the property behind a switch, `layout.css.masking.enabled`. It is on for every page.

Limits: only the first layer counts, and only a picture that is not repeated over the box. A gradient, a repeated picture,
`mask-clip`, `mask-mode` and a `<mask>` of the page (`url(#name)`) leave the box whole, as before, though `@supports` says yes
to them now. A drawing that gives no size of its own counts as large as its `viewBox`, as it does for background pictures.

Verify: `browser/tests/controls.rs`; by hand with `~/orch/lab/window/site/mask.html` and
https://en.wikipedia.org (its icons are masks).
Date: 2026-12-23.

## D601: HTML inside a drawing (`<foreignObject>`) is laid over it

Discord draws every avatar, server icon and the dots of someone typing as a picture or box in a `<foreignObject>` of an inline
`<svg>`, cut round by a `<mask>` that often stands in another `<svg>` of the page. Servo hands inline drawings to a painter that
knows no HTML, so all of these were blank.

- The HTML is laid out by the page's own layout, as a box over the drawing, like the buttons of a video. It can be clicked,
  selected and changed as any other. The painter gets the drawing without it.
- What the `mask` attribute names becomes a small picture of its own and cuts the box out by the way of D600.
  It holds the mask, what the mask uses and the drawing's own style sheets, not the whole drawing: a change beside the mask, such
  as the dot of an avatar, made another picture each time, and all of them stayed in memory until the page was closed (12-23).
- A mask, or a part for `<use>`, that the page does not have yet is looked for again after each layout: Discord adds its masks after
  the avatars.
- What is placed inside a drawing or a video is measured from that drawing or video, and has its turn with the other placed boxes
  when the page is painted. It was painted a second time, without its mask, when nothing of the kind could be there.

Limits: one unit of the drawing has to be one pixel, as with Discord. Only children of the `<svg>` itself are shown, not deeper
ones. A mask does not get what a group around it would hand down. One that changes itself still leaves its old picture behind.
The HTML lies above all of the drawing, also above shapes that come after it. Its `x` and `y` are plain numbers, and a mask
needs a `width` and `height` in plain numbers.

Verify: `browser/tests/controls.rs`; by hand with `~/orch/lab/window/site/svg3.html`, box 12.
Date: 2026-12-23.

## D602: Whoever waits for a stopped load asks again

When two parts of a page ask for the same file, or a page is reloaded while it still loads, the second one waits for the first
one's download and takes it from the cache. When the first was stopped, or its connection broke, the second got an empty file and no
error: a reloaded page stayed half broken. With a site that had gone silent it waited for ever, for a stopped load was only
noticed when its next piece came.

- A stopped load now ends at once and closes its connection.
- Those who waited for it, or for one that broke off, are told so, and each asks the site itself.
- They ask in a loop. At first each try stood inside the one before: a page that stops load after load filled the stack of a
  network thread, and the browser ended with all its tabs. One that was stopped itself asks no more.
- The next load of the same file takes a stopped one out of the cache, with the list of those who wait for it. Came that before the
  word to them, they waited for ever, about once in 8000 stops. Now they notice that nobody is left to tell them, and ask again.

The cost: several who waited for one stopped load ask several times, as Servo planned it. The first one still gets the error of its
own connection.

Verify: `browser/tests/stopped_loads.rs`; by hand with `~/orch/lab/window/reload.sh`.
Date: 2026-12-23.

## D603: Undo in text fields

Ctrl+Z did nothing. Servo has no undo.

- Ctrl+Z goes one step back in an `<input>` or `<textarea>`, Ctrl+Shift+Z and Ctrl+Y go forward again. The selection comes back too.
- A step is a word that was typed with the space or line break before it, a run of single deleted letters, a paste, a cut, or what an
  input method wrote. Typing somewhere else begins the next step.
- The page hears of it as of any other change: `beforeinput`, which can stop it, and `input`, with `historyUndo` and `historyRedo`. A
  page that takes Ctrl+Z for itself in `keydown` keeps it.
- When a page gives a field another text, its steps are forgotten, for they no longer fit the text.

Each step keeps the whole text of the field: 200 steps or 4 MB at most, whichever comes first, and it goes with the field.

Not covered: editable boxes (`contenteditable`), as Discord's message box is one; `document.execCommand('undo')`; an entry in a menu.

Verify: `browser/tests/controls.rs`; with real keys `~/orch/lab/window/undo.sh`.
Date: 2026-12-23.

## D604: A range over text says where it is

`getClientRects()` and `getBoundingClientRect()` of a `Range` are how a page puts a menu, a comment or a cursor beside selected text,
and how it scrolls to a word. Servo gave no box at all for text. A range that began and ended in one node gave the boxes of
everything after it on the page instead.

- Each line of the selected part of a text gives one box, as wide as its letters: the same sum the painter uses for a selection.
- A place between two letters gives one box without width.
- An element that lies in the range as a whole gives its own boxes, and what is in it is not counted again, as in other browsers.

This needs one more question to the layout, so `servo-layout-api`, the 2000 lines between page and layout, is now carried too.

Limits, the painter's too: in text from right to left or from top to bottom the line is right, the place in it is not.

Verify: `browser/tests/controls.rs`.
Date: 2026-12-23.

## D605: Find in page

Ctrl+F opens a row under the tabs. The match is selected in the page and brought into view, also in boxes that scroll by
themselves. Enter goes on, Shift+Enter back, round at the ends; Escape closes the row and leaves the match selected.

- Upper and lower case are the same, and so are one space and many. "Hello **world**" is found across the bold part, but not from one
  paragraph or line into the next. What is hidden is not found.
- It starts at what is selected, else at the top of the window. At most 10 000 matches are counted.
  A search takes 0.1 s on a page of 17 000 elements (Wikipedia, "World War II").
- A page that takes Ctrl+F for itself keeps it, as in other browsers: chats and editors have a search of their own.
- The search is a script run in the page (`src/find.js`), which selects as a person would. So a page that wants to can see what is
  looked for. Its answer is read as two numbers and nothing else, for it stands in the browser's own row.

Not covered: frames, text in form fields, parts that a site builds with shadow roots. Only the match in front is marked, not all of
them.

Verify: `browser/tests/find.rs`; with real keys `~/orch/lab/window/find.sh`.
Date: 2026-12-23.

## D606: An editable box tells the page what is typed

Editors such as the one in Discord's message box write the text themselves: they cancel `beforeinput` and put in what the event says
was typed. In Servo the event said nothing (`data` was always null), so nothing would have appeared in such a box.

- `beforeinput` and `input` in a `contenteditable` box carry the typed text in `data`. A paste is `insertFromPaste` with its text in
  `dataTransfer`, or in `data` where the box takes only plain text; a cut is `deleteByCut`.
- A command that a script runs (`document.execCommand`) sends `input` and no `beforeinput`, unlike the draft of the standard. A page
  that answers `beforeinput` with such a command would never come to an end.
- Backspace works where scripts like to put the cursor, behind the last child of the box. At the start of a box, where there is
  nothing to delete, the page is still told of the key.
- A key that a page took for itself is spent. Before, a cancelled space scrolled the page, in form fields too.

All of this is what Brave does (tried with the same page, `~/orch/lab/brave-keys.py`).

Not covered: `getTargetRanges()` stays empty; a paste has only its plain text; an input method does not open for editable boxes.

Verify: `browser/tests/controls.rs`; with real keys `~/orch/lab/window/typed.sh`.
Date: 2026-12-23.

## D607: What is copied keeps its lines, and what is typed over text keeps its size

Two paragraphs copied from a page came out as one line, words of different paragraphs run together, and a table lost its columns.
Servo set the texts of a selection one after the other. And letters typed over selected text in an editable box, or pasted after a
cut, were as large as they can be.

- The text of a selection, for the clipboard and for `getSelection().toString()`, has a new line for each block and each `<br>`, an
  empty line after a paragraph, and a tab between the cells of a table. What floats or is placed somewhere else does not break the
  line. This is what Brave does (`~/orch/lab/window/site/copy.html`), but for the line break it sets before and after a table.
- White space that is not shown at the start or the end of a line is left out; `white-space: pre` and `break-spaces` keep it. A
  selection that begins in the middle of a text keeps its first space: cut and pasted, words ran together without it.
- An element with `display: contents`, as every `<slot>` is, does not break the line.
- `innerText` puts list items, flex and grid boxes on lines of their own; Servo did so for `display: block` alone.
- In an editable box the size of the text that was there is compared with the new one before it is set again, and "14px" is read as
  a size. Upstream took both for unknown and set size 7. A size that is no whole number (`<font size=".5">`) is not set again; it
  ended the tab.

Not covered: only plain text is copied, without bold, links or pictures; the text on a `<button>` is left out, Brave copies it.

Verify: `browser/tests/controls.rs`.
Date: 2026-12-23.

## D608: Arrow keys, Home and End in editable boxes

In a box that a page made editable the arrow keys scrolled the page and the cursor stayed. Servo gives these keys back undone.

- Left and Right go by letters, with Ctrl by words; Up and Down to the line above or below, in the column they began in, also past
  shorter lines; Home and End to the ends of the line one sees. With Shift all of them select.
- The cursor stops once at each place that looks different: not on both sides of the seam between bold and plain text, nor in white
  space that is not shown. It goes round parts that cannot be edited.
- The places are asked of the layout (D604), so a line is what is one on the screen, wherever its text stands in the page.
- A text that is not shown, as in a `<style>`, is passed over whole. Letter by letter, a long one held the tab for minutes.
- A cursor between two paragraphs counts as at the start of the next one, behind the last one as at its end.
- The box and the page scroll just as far as it takes to see the cursor, also after typing, pasting and undo.
- When the focus went to something else after the cursor was put in the box, as to a link with Tab, keys do nothing in the box. A page that
  puts the cursor in a box later than that means the box.
- `range.getBoundingClientRect()` tells a page where the cursor is, as editors need for their lists of names. It answered zeros.

All steps of the test end where Brave's do (`~/orch/lab/brave-keys.py` with `site/arrows.html`).

Not covered: text from right to left (Left goes back in the text, and Up and Down can be a letter off); Page Up and Page Down scroll
the page; Ctrl+Home, Ctrl+End; Ctrl+Backspace deletes a letter, not a word.

Verify: `browser/tests/controls.rs`.
Date: 2026-12-23.

## D609: The steps a page made within itself never pass to another site's page

Why: `pushState` and `#` add steps to the history that belong to a page. When another page took that page's place, the engine gave
it these steps, and Back then put their address on it. Seen in a window: a page added a step and called `location.replace` for
another site; after Back the other site's page stood under the first one's address, read the first one's cookies in
`document.cookie`, and had it as the base of its links and forms. The same when a server sends Back elsewhere, and for an address
typed over a slow Back.

How: when a page takes another's place, the old page's own steps are taken out, unless they are of the new page's site (scheme,
host and port); for a typed address always. A page that comes back has its steps as before.

An address typed over a slow Back is dropped when Back or Forward is pressed before it came, and Forward to the page still on
screen leaves that page alone. Only a press after the address counts: steps that still waited are forgotten when it is typed, and
those of the page's own script do nothing until it is there, or a page that goes back in a loop could keep its tab for good. The history named another page than the one on screen, and the tab could stop taking addresses.

Not covered: after `location.replace` to another site Back goes to what was before the old page, not to its own earlier steps.
Within one site the steps still pass on, so Back can show an address the page there was not loaded from.

Verify: `browser/tests/engine.rs`; in a window `~/orch/lab/window/steps.sh`.
Date: 2026-12-23.

## D610: Undo and redo in editable boxes

In a box that a page made editable Ctrl+Z did nothing, and `execCommand("undo")` neither. Servo has no undo there.

- While a command runs, each change of the DOM is written down, from the same words that `MutationObserver` gets. Undo takes them
  back, the last one first; what that changes is the step forward again. So every command can be undone, not only typing.
- Typing goes back word by word, as in fields (D603), each other command in one step. The cursor or selection goes along.
- What is taken away goes back together, up to and with the place where two paragraphs were joined.
- After Enter and after a deletion the cursor stands in the text beside it, not between two nodes: pages read the place from the
  selection. Never in a link, for what is typed next would be part of it.
- One history for all boxes of a page. The step is taken back in its own box, which gets the focus. 200 steps and 4 MB of text.
- The page is asked first (`beforeinput` with `historyUndo`), and is asked and told nothing when there is nothing to undo.
- Text and nodes are taken back only where they still stand as the step left them. What the page has put in beside them stays. If
  one of them cannot be, the whole step stays as it is and the history is forgotten: other browsers then mix old and new.

Not covered: a page that writes the whole box anew after each letter has no undo, as in other browsers; editors like that keep a
history of their own. Brave takes back all that was typed in one go, we go word by word. `execCommand("undo")` does not reach
fields. Letters of an input method (there is none in boxes yet).

Verify: `browser/tests/controls.rs`; the values were asked of Brave with `~/orch/lab/brave-keys.py` and `site/boxundo.html`.
Date: 2026-12-23.

## D612: A packed file is read to its end

About every third start of Discord's sign-in page stayed white. Its server closed the one connection in the middle of the 1600 files
that the page loads, and about 300 of them failed. curl, which loads the same files over one connection, was never cut off. The
browser had told the server "cancelled" for nearly every file: a gzip or brotli file is whole before the server says that this was
all, and Servo stopped listening there. Servers take many such messages in a short time for an attack.

- After the last unpacked byte the loader reads on until the server ends the answer. What still comes is not used, and an error there
  is none: the file is whole.
- With HTTP/1.1 the connection can be used again now. Before, each packed file sent in chunks could cost one.

Not covered: a connection that breaks for another reason. Chrome then asks again for what had no answer yet, we do not.

Verify: `browser/tests/headless.rs::a_packed_file_is_read_to_its_end`; by hand with `~/orch/lab/window/wl.sh`.
Date: 2026-12-23.
