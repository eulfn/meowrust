# Known issues

`- <issue> | <severity> | found by (role/task) | <status>`

- File inputs cannot choose a file: blitz-dom's `file-input` feature is off (D162), so `<input type=file>` opens no
  picker and never exposes a local path in its value. Since D355 a submit still sends the field as a browser
  does with nothing chosen: a multipart part with `filename=""` and an empty body, or `name=` in the other
  encodings. | minor | audit-file-input-crash | open (by design)
- Decoded images now share a per-document pixel budget (D163): 128 Mpx / 512 MiB RGBA, charged from
  the declared header size. An image whose header gives no size keeps the old path, bounded by the
  body cap and the decoder's own limits. | minor | audit-image-budget | recorded
- JS error and console lines are cut to 4 KiB and only the newest 64 errors are kept (D166), so a page
  can still fill stderr with 64 bounded error lines from one burst; the old unbounded growth is gone.
  | minor | audit-js-error-log | open (bounded by design)
- `meow dump` matches `<title>` by local name only, so an `<svg><title>` that appears earlier in the document
  would be reported as the page title. Nothing in `bench/pages/` does this. | minor | T4 | open, revisit when
  the DOM gets its own type in M2
- html5ever 0.40.1's tree builder is quadratic in nesting depth for `<div>`, `<ul><li>` and the like: each start
  tag scans the stack of open elements ("has a p element in button scope"). Upstream measured 64k nested `<div>`
  (704 KB) at 7.5 s; `meow dump` took 101 s on 60 000 nested `<div>` in a debug build before it began refusing
  markup past the window's depth (the same 8192 `depth.rs` refuses at), counted on the parse's own tokenizer.
  `<span>` does not trigger it, which is why the depth test uses it. Fixed upstream by servo/html5ever#811 (a
  nesting limit of 512, as browsers have; 64k `<div>` then take 135 ms), merged 2026-11-03 but not released
  yet: crates.io's newest is 0.40.1
  (2026-09-14). Other quadratic inputs stay open in servo/html5ever#812. | minor | review after M0 (#1) | open,
  upstream: bump html5ever and markup5ever_rcdom once the release after 0.40.1 ships; trees deeper than 512 are
  then reshaped, so recheck `deep_nesting_does_not_overflow_the_stack`
- ureq 3.6.0's `Body::charset()` only matches a lowercase, unquoted `charset=`: `Content-Type: text/html;
  Charset=iso-8859-2` yields `None`, so R22 falls through to the `<meta>` prescan, and `charset="utf-8"` keeps
  its quotes, which `meow-net` strips itself (`trim_matches` in `get`). Upstream fix: algesten/ureq#1250, open
  since 2026-12-09. | minor | review after M0 (#1) | open, upstream: once released, bump ureq and drop the
  `trim_matches`
- Blitz window creation and renderer setup still contain panic sites (F008 §5). The shell builds
  its own event loop and probes the adapter before opening a window. During a run, the vendored
  Vello renderer skips a frame when the surface hands out no texture (occlusion; a resize; a fast
  Outdated/Lost surface), and 180 fast failures in a row end the run with a named error, so a surface
  that never comes back cannot leave a blank window that only Ctrl+C closes; a failed draw into that
  texture or a lost device still ends the run through the same exit path as compositor loss. Wayland
  reports no occlusion, so a hidden window keeps rendering and each acquire times out after wgpu's 1 s
  wait; that slow failure is not counted, so a hidden animating page does not end the run. | major |
  F008
  §5/§8, M1 review issue #5 | partially resolved
- When the compositor dies mid-run, winit's own backend prints unprefixed lines to stderr before `meow-shell`'s
  error: killing weston under `--frames 1000000` gives `Io error: Broken pipe (os error 32)` twice, then
  an event-loop error (now reported as `meow-shell: compositor lost: Exit Failure: 1`), exit 1. R28 is met (a named error, non-zero exit, no panic, no abort) but the
  output is noisier than the contract needs; suppressing winit's own stderr logging would mean a second hook on
  its `log`/`eprintln` path, which is not worth the coupling unless a caller parses our stderr. | minor |
  Orchestrator (T35 verification) | open, recorded
- **R31's per-stage peak RSS is only separable for `parse`.** `style`, `text` and `layout` are computed inside one
  `resolve_at_time_origin` call in blitz-dom 0.3.0-beta.7, so the bench reports the same first-resolve peak for
  all three and only their wall times differ (the numbers stay honest; the RSS column does not separate them).
  Splitting it needs a blitz-dom API that does not exist at this version. | minor | T24 Developer (documented in
  `scripts/bench.sh` and docs/PROGRESS.md) | open, M8 may want it
- **Smooth scrolling covers the viewport's scroll keys only (D511).** The arrows, PageUp/PageDown, Space and
  Shift+Space and Home/End glide on the loop's frame clock, retarget mid-way and end with one `scrollend`
  (`crates/meow-shell/tests/smooth_scroll.rs`). Still immediate: `window.scrollTo`/`scrollBy` with
  `behavior: 'smooth'`, which `window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move` in
  `crates/meow-shell/tests/js_events.rs` pins as an instant move (a script's move ends a running glide where it
  lands); the wheel (line and pixel deltas alike, blitz-shell's); a clicked `#fragment` link; `scrollIntoView`
  with `behavior: 'smooth'`; and an element's own scroll container, which has no animator of its own. CSS
  `scroll-behavior: smooth` is not read: stylo 0.25 does not parse it for servo. An instant scroll fires no
  `scrollend`.
- **The address bar is a drawn field (D20, D445, D496).** Ctrl+L or a click focuses it. Shift with the
  caret keys and mouse dragging select text, and double-click selects a word. Typing and pasting replace
  the selection. The dropdown shows up to six matches from local history and bookmarks. Up and Down move
  the highlight, Enter opens the highlighted match or the typed address, and a click opens a match.
  Escape dismisses the dropdown before leaving the field. Clipboard operations and real-window input
  still need a window to verify. Long addresses do not scroll to keep the caret in view. While a page
  loads, a thin bar grows along the top (D357), and the stop button at the right end of the address row
  stops the load (D453).
- **Smooth scrolling covers the viewport's keys, scripts and fragment navigations (D511, D513).** The scroll keys,
  `window.scrollTo`/`scrollBy` and `element.scrollIntoView` with `behavior: 'smooth'`, and a fragment navigation
  the window routes (a script's `location.hash`, or the page's address with another fragment) glide on the loop's
  frame clock, retarget mid-way and end with one `scrollend` (`crates/meow-shell/tests/smooth_scroll.rs`);
  `'instant'`, `'auto'` and the two-number form jump. Still immediate: a clicked `#fragment` link, which
  blitz-dom scrolls itself while it handles the click; the wheel (line and pixel deltas alike, blitz-shell's);
  and an element's own scroll container, which has no animator of its own (`scrollIntoView` glides only the
  viewport). CSS `scroll-behavior: smooth` is not read: stylo 0.25 does not parse it for servo. An instant
  scroll fires no `scrollend`.
- **The address bar is a plain drawn field (D20, D445).** A row under the tab strip shows the tab's address, and
  Ctrl+L or a click in it opens the entry, with the caret at the clicked character; a click on the page closes it
  (`crates/meow-shell/tests/address_field.rs`; the click path itself needs a window and is untested headless). The
  completion still lives only in the window title, which also shows the typed text with the caret as `_` at the end or
  `│` inside (the arrows, Ctrl+arrows by word, Home/End, Delete and Ctrl+Backspace edit at it, window-free in
  `crates/meow-shell/tests/address_caret.rs`). Shift with those keys selects a part, shown in brackets, which
  typing, a paste, Backspace or Delete replaces (D385, `crates/meow-shell/tests/address_select.rs`); Ctrl+C or
  Ctrl+Insert copies a selection and Ctrl+X or Shift+Delete cuts it (D386, `crates/meow-shell/tests/address_copy.rs`;
  the clipboard write itself needs a window and is untested headless). There is no mouse selection. Ctrl+V and Shift+Insert paste the
  clipboard's first non-blank line at the end (control and bidi-override characters dropped, the entry capped at
  `MAX_ENTRY_BYTES`, 8 KiB); `UrlEntry::paste` is tested window-free, the clipboard read itself needs a window. The key paths are unit-tested, and
  `scripts/headless_input.sh` presses Ctrl+L, types an address onto the page's own and Enter through the window and checks the URL it loads (D492). It completes from history and bookmarks (D84) with one
  best match, shown in the title; there is no list to cycle through (no widget to draw it in), no frecency beyond
  recency, and the completion is never spliced into the text. While a page loads the title says so, a thin bar grows along the top of the window (D357), and Esc or the stop button at the right end of the address row stops it (D453).
  | minor | M3 A2 | open
- **Links and forms: `target=_blank` — and any form target that names a window — opens a background tab.** Blitz ignores `target`, so a press on a
  `target=_blank` link (or Enter on it) sends the page's synthetic click first: its listeners run, and the
  background tab, the Ctrl-click path, is the navigation that click queues, so a listener calling
  `preventDefault` leaves the tab count alone. A link's named target still navigates in place. A form with
  `target=_blank` on the form (or `formtarget` on its submit control) takes the same path (D159): the shell carries
  the target on the queued submit, and the result's history starts in the new tab while this tab keeps its document.
  A form target that is not `_self` or `_top` does the same, because this browser has no named windows to reuse;
  `_self`, `_top` and an empty target submit in place. Keyboard scrolling
  yields only to a focused text field; wheel scrolling is blitz-shell's, and the page hears it as a `scroll` (D354). A link click now goes through the same
  worker-backed navigation as the address bar (D94), so it no longer blocks the window. | minor | M4 | open
- **M5 (tabs, forms): form submits need http(s), and a few form rules are missing.** A form is sent only when its action
  resolves to http or https (GET with the query the shell builds, POST through `meow_net::post` with the jar, D44); a form
  on a `file://` page with a `file:` action GETs that file with its query (Blitz drops it, the shell queues it: `queue_file_form`,
  `tests/file_forms.rs`) and a POST to `file:` is refused with a page, a `put`, `delete` or unknown `method` is sent as GET as a browser does (D450,
  `tests/form_methods.rs`), and a file input sends the empty file a
  browser sends with nothing chosen (D355) until the user picks files through its picker (D451, `tests/file_picker.rs`). The data set itself is the shell's (D70), so `<select>`, `<textarea>`,
  hidden inputs, a control that names the form with `form=`,
  the clicked submit control — a `<button>`'s value is its `value` attribute or empty, and only an `<input type=submit>`
  falls back to `Submit` — and a clicked `<input type=image>`'s coordinates are sent, and a click on a `<label>` submits
  the form of the control the label stands for (D82). An `<object>` is never sent (it is listed but not submittable, as
  in the HTML standard and Blink/Gecko). A control inside a disabled `<fieldset>`
  (outside its first legend) is not sent, and POST bodies (urlencoded and multipart) normalise line breaks to CRLF. blitz-dom tracks no `<select>` selectedness, so the `selected` attribute is what the shell
  reads.
  Tabs: with two or more, a drawn strip over the top 22 px of the page shows them and a click switches (D358); it covers that strip of the page rather than moving it down, and has no close buttons or drag. Background tabs load on a worker like any navigation (D94), and a closed tab's document
  is simply dropped. The Ctrl/middle-click and tab swap paths run only in a real window and are not covered headless.
  | minor | M5 lane A |
  open
- JavaScript (M6, D25/D26) gaps: `TextDecoder` is utf-8 only, `structuredClone` copies plain data,
  `Date`, `RegExp`, `ArrayBuffer` and views, `Map`, `Set`, `Error`, `Blob` and `File` (no
  `ImageData`/transfer), `FormData` reads a form by its markup (`checked`/`selected` attributes, no
  files) and holds strings plus `Blob`/`File` values: `fetch` (and XHR, which hands its body to
  fetch) sends it as multipart with one binary part per Blob (the File's name else `blob`, its type
  else `application/octet-stream`), while `sendBeacon` still sends the URL-encoded pairs and a Blob
  there is its string form;
  `XMLHttpRequest` is asynchronous (D125); its `responseType` takes `arraybuffer`, `blob` and
  `json` besides text, and `document` reads as text; a fetched body's bytes reach `arrayBuffer()`/`blob()`
  as sent, though `Blob` keeps its 1 MiB cap (D363); `indexedDB` is covered below (D375, D378); modules (D372) load
  from the page's own origin, from another origin only when its CORS answer allows the page (D499),
  or from a `data:` URL carried in the import, which must name a JavaScript type and is judged by `script-src`
  as a classic `data:` script is; one inline import map before the first module script can resolve
  specifiers through `imports` and `scopes`, and unmapped bare specifiers fail. A static import the
  prefetch scan misses and every `import()` are fetched on
  the page's thread when QuickJS asks, `import.meta` carries no `url`, and a script element's `async`
  reads its attribute (a created script's is not `true` by default); classic scripts honour `async` and `defer` (D185), and every parsed script still runs — after
  the first paint now (F019), and `readyState` follows the page: `loading` while its scripts run,
  `interactive` before `DOMContentLoaded`, `complete` before `load` (D326). The DOM
  matches `prelude.js` today: the document has
  `getElementById`, `querySelector`/`querySelectorAll`, `getElementsByTagName`/`getElementsByClassName`,
  `getElementsByName`, `createElement`, `createTextNode`, `body`/`head`/`documentElement`, `title`,
  `scripts`/`currentScript`, `links`/`anchors`/`images`, `readyState`, `hidden`/`visibilityState` (the tab on screen or not), `fonts`, `hasFocus`,
  `characterSet`/`contentType` (the response's encoding label, uppercased, and MIME type),
  `activeElement` (the focused element, else the body), `baseURI` (the document's `<base href>`
  resolved, or its own address),
  `createEvent` and `location` (`cookie` reads and writes the page's own jar, less `HttpOnly` cookies;
  `referrer` is the initiating page's URL, empty for a typed address, a bookmark, a history
  move or a restored tab); a node has `parentNode`/`parentElement`, `childNodes`/`children`, `firstChild`/`lastChild`,
  `firstElementChild`/`lastElementChild`, `nextSibling`/`previousSibling`/`nextElementSibling`/
  `previousElementSibling`, `nodeType`/`nodeName`/`tagName`, `textContent`/`innerText`/`innerHTML`, `cloneNode`
  (a deep clone copies the children in document order, and a cloned `<script>` never runs), and
  `data`/`nodeValue` on text nodes; an element has `id`, `className`, `classList`, `style` (property reads and
  writes, `setProperty`, `removeProperty`, `getPropertyValue`, `cssText`, and since D356 `length`, `[i]`,
  `item`, `in` and `for…in` over a fixed list of standard property names; `getPropertyPriority` is always `""`;
  a write through `style` is not copied into the `style` attribute, so `getAttribute('style')` and `outerHTML` miss it,
  and a later write to that attribute replaces it, as the reads then show: D361), `dataset`, `getAttribute`/
  `setAttribute`/`hasAttribute`/`removeAttribute`/`getAttributeNames`/`hasAttributes`,
  `getElementsByTagName`/`getElementsByClassName` (the element's descendants, in tree order, never the
  element itself), `appendChild`/`insertBefore`/
  `removeChild`, `prepend`/`append`/`before`/`after`/`replaceWith`/`remove()`, `matches`/`closest`,
  `insertAdjacentHTML`, `focus`/`blur` (blitz's own focus state: only a focusable element — a Tab stop,
  or any element with a `tabindex`, `-1` included — takes the focus, and a `disabled` control, one
  inside a `disabled` `<fieldset>`, and a detached node are refused; `blur()` clears it), and
  URL-valued `href`/`src` on the tags that have them;
  `scrollIntoView` aligns the element to the viewport with `block: "start"` (default), `"center"`,
  `"end"` (also selected by `false`), or `"nearest"`. It ignores `inline`, scrolls immediately
  with `behavior: "smooth"` in an element's own scroll container (the viewport glides, D513), and skips
  elements without a box. An element's own
  `scrollTop`/`scrollLeft`/`scrollTo`/`scrollBy` read and move its box's offset from the last layout,
  clamped to what it can scroll, at once and with no `scroll` event (the document element's are the
  window's); `document.elementFromPoint`/`elementsFromPoint` hit-test the last layout, so after a DOM
  change they answer for the previous frame, and before the first frame they find nothing; form state is `value` (input,
  textarea, select, option), `checked`/`defaultChecked`/`disabled`, and a select's `options`/`selectedOptions`/
  `selectedIndex` with an option's `selected`/`value` (`form_state.rs`; a change by script fires no event and a
  radio is exclusive within its form); globally there is `getComputedStyle` (D337: the inline style's own
  string, then the document's resolved style from the pass the first frame runs — a `display: none`
  subtree resolved on demand — and the initial `display`/`visibility` for a detached node or before the
  first frame, `""` for the rest), and there is no restyle before a read, so after a DOM change the
  value is the previous frame's until the next frame (width, height and margins read the last layout),
  element geometry (`getBoundingClientRect`, `getClientRects` with one rect per element rather than per
  line, `offset*`, `client*` and `scroll*`: the box of the last layout, so the same frame lag as
  `getComputedStyle`, and zero before the first frame, outside the document or under `display: none`),
  `getSelection` (D49: `toString` reads the text Ctrl+C copies, `rangeCount`/`isCollapsed` count the
  selection's ranges without building it — a selection made only of inline boxes is still a range — and
  `removeAllRanges` clears it; no `anchorNode`/`focusNode`/`getRangeAt`), `document.createRange`/`Range`
  (D369: boundaries, `toString`, compare, `insertNode`, `surroundContents`, `createContextualFragment`
  — parsed as `innerHTML` is, so its scripts do not run — and contents operations that keep text cut
  at either end but copy or remove a partly selected element in the middle whole; a range does not
  follow later tree changes, and its rects are zero) and
  `customElements` (the class's constructor runs once per element; `connectedCallback` when the
  element is connected, `attributeChangedCallback` for the names `observedAttributes` lists, and
  `disconnectedCallback` when an upgraded element leaves the document), and the interface objects
  exist for `instanceof` and `.prototype` reads (D346): `EventTarget` (the root of every node's chain,
  and a standalone emitter), `CharacterData`, `Comment`, `Document`/`HTMLDocument`, `Window`, and a
  per-tag `HTMLElement` subclass for about forty tags (`HTMLInputElement`, `HTMLAnchorElement`, …).
  The document is still a plain object, not a `Node`: `Document.prototype` sits on `EventTarget`, and
  the document's members are its own, so a page that patches `Document.prototype.x` does not reach
  `document.x`. The tag alone picks the class, so an SVG `<a>` is an `HTMLAnchorElement` and there is
  no `SVGElement`; a `div` stays a plain `HTMLElement` because `tests/interfaces.rs` pins its
  prototype. `DOMParser` parses `text/html`
  into a fragment-backed object whose `documentElement` is its body (no `head`, `createElement` or
  `importNode`), and one parse is held to the same 16 KiB `innerHTML` cap, so a whole fetched page
  cannot be parsed through it. `document.write`/`writeln` insert markup after the running script
  element (or at the end of `body` outside one) through that same 16 KiB parse, without opening the
  document, and a written `<script>` runs like an appended one under `MAX_ADDED_SCRIPTS`. Absent: a
  rendered shadow tree —
  `attachShadow`/`shadowRoot` exist so a component's `connectedCallback` runs and can fill its root,
  but nothing in that root is styled or laid out. blitz-dom's selected-text read stays
  quadratic in one hostile shape: it scans every inline box of a root for each object-replacement
  character the selection covers, inside one native call the script deadline cannot interrupt, so one
  `toString()` or Ctrl+C over a big page with many inline boxes pays it; `rangeCount`/`isCollapsed` no
  longer reach that path.
  Events: `click dblclick mousedown mouseup keydown keyup input focus blur change submit`, `pointerdown`/`pointerup`
  (a `PointerEvent` for the one mouse pointer, fired before `mousedown`/`mouseup`; cancelling `pointerdown`
  holds back the press's `mousedown` and `mouseup` but not its `click`; no `pointerover`,
  pointer capture or touch pointers), `pointermove` then `mousemove` for a pointer move (D383: at most
  one pair each 16 ms, a move in between is dropped rather than delivered late, and a cancelled
  `pointerdown` holds back `mousemove` until its `pointerup`), `DOMContentLoaded`, `load`,
  `beforeunload`, `pagehide`, `unload`, `pageshow` (after `load`; `persisted` is always false, there
  is no back-forward cache), `visibilitychange` (a tab switch, and once when a visible page unloads), `message`;
  `CustomEvent` carries `detail`, `document.createEvent` builds the interface its
  name picks from the DOM's legacy table (`Event`/`Events`/`HTMLEvents`, `UIEvent(s)`, `MouseEvent(s)`, `KeyboardEvent`,
  `FocusEvent`, `CustomEvent`, `MessageEvent`, `StorageEvent`; any other name throws `NotSupportedError`) with
  `initCustomEvent`, `initUIEvent` and `initMouseEvent` (D347; no `initKeyboardEvent`, and an `init*` call during a
  dispatch is not ignored as the spec asks), and `window.postMessage(data, targetOrigin)` delivers a `MessageEvent`
  (`data`, the page's own `origin`, the window as `source`) on a zero-delay timer, dropping a foreign `targetOrigin`
  silently. Dispatch runs the capture, target and bubble phases (D348): `eventPhase`, `composedPath()`, `capture`
  (boolean or option, part of a listener's identity), `passive` and `signal` work, and an element's path ends at the window;
  there is no shadow DOM, so `composed` changes nothing. A wheel turn fires `wheel` (a `WheelEvent` in pixels at the
  element under the pointer, before the page scrolls; cancelling it keeps the page still; listeners are not passive by
  default, so a page that never cancels still runs before each scroll: D384), `resize` fires at the window
  at most once a tick when the viewport's CSS size changed (D359), and `mouseover`/`mouseout`/`mouseenter`/`mouseleave`
  fire as the pointer crosses elements, with no `relatedTarget` (D360). There is no touch,
  `change` for a text field on blur and for the checkbox or radio an activation actually flips, `submit` is synthesized from a click on a submit button or Enter in a text
  field (the form the field names with `form=`, else its nearest `<form>` ancestor; a form with no submit button and more than one text-like
  field refuses the implicit submission, as a browser's does). `scroll` fires once
  per viewport move through the shell's own scroll (a key, Home/End, a restored offset), at the document and window with
  `scrollY`, and once per wheel step or animated frame that moved the viewport (D354); a wheel's own `wheel` event is not dispatched. Timers: a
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
  relative `fetch` or `sendBeacon` input see a pushed URL (`document.URL` and links keep the loaded address) and `go(0)` does nothing
  (`meow-js/tests/history_api.rs`); `window.open` opens a background tab only
  while the user's own click or key press is being handled, one per press, and answers `null` (no handle to
  the new page, no `about:blank` popup to write into); `_self`/`_top`/`_parent` navigate in place (D362). A same-origin `<base href>` installs as
  blitz's document URL, which is what `document.baseURI` reads; `document.URL` and `location` keep the
  loaded address. A cross-origin (CDN) base is ignored — blitz keeps one URL for the page and its base,
  and that URL is the origin storage, cookies, `window.name` and `fetch` hang off, so taking it would hand
  a page another site's identity. A `<base>` a script adds or changes after the parse is ignored too.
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
  both tabs write is last-writer-wins; a page that adds a `storage` listener hears another tab's writes — the engine
  polls the origin file at most twice a second, reading it only when its size or modification time may have moved (D387,
  so another tab's write can take up to half a second to arrive), and dispatches one non-bubbling `storage` event per changed key on the
  window, while a tab's own writes never fire on it; a document with an opaque origin (`about:`,
  `blob:`, or one built with no address of its own) keeps a store of its own in memory — never shared with
  another document and never written — and a file that does not parse is treated as empty. Since D118 a `file://` page
  owns `file://<path>` as its own origin instead of sharing one `file` store, and an escaped origin over 200
  bytes gets a hashed file name (`crates/meow-js/tests/storage_disk.rs`).
  | minor | M6 | open
- **Local pages lost the old shared `file` localStorage (D118), so what a `file://` page stored before that
  change is no longer read.** Since D118 a `file://` page's origin is `file://<path>`, so each local page has its
  own store and the old shared `file` store is neither read nor migrated. Data loss, deliberate: the shared store
  let one local page read (and overwrite) another's data, and the browser refuses that over keeping a one-time
  orphan. The old store file stays in the data directory under origin `file` and can be read or copied by hand.
  | data loss | D118 | open, deliberate; the old `file` store is not migrated
- The M7 conformance runner (D28) measures the **tree**, not parse errors or quirks mode. Blitz ignores doctypes
  (`append_doctype_to_document` is a no-op), maps processing instructions to empty comments, parses with
  `scripting_enabled: false`, and does not expose quirks mode in the DOM, so all 694 doctype cases, 84 PI cases, the
  scripted cases and several foster-parenting cases are listed in `crates/meow-conformance/expected-failures.txt`
  with their reason. 812/1973 are expected failures; 1161/1973 pass (cause table: `cargo run -q -p meow-conformance -- --causes`; D31) and the step fails only on a change in either
  direction. Fragment cases use `innerHTML` on a synthetic context element rather than html5ever's native fragment
  parser, and one case with invalid UTF-8 in the `.dat` file differs by a U+FFFD. | minor | M7 conformance | open
- The conformance `.dat` files live in the gitignored `ref/wpt` clone (pinned at `0f9391c`), not in git. Since D512
  `scripts/gate.sh` fetches the pinned commits itself when the data is missing, so only an offline fresh checkout
  still stops there, with a line that names `scripts/fetch-conformance-ref.sh` and `MEOW_ALLOW_SKIP=1` (D119). Set
  `MEOW_HTML5LIB_DIR` / `MEOW_HTML5LIB_TOKENIZER_DIR` to use it from elsewhere. | minor | M7 conformance | data
  fetched on demand, not vendored
- **A single `setText` or `setAttr` call cannot be interrupted by the JS budget (J2, partly open).** Each caps its
  input at 1 MiB and checks the deadline at its entry, but a native call runs to its end once started (QuickJS's
  handler only fires between JS instructions). `innerHTML` no longer has this gap **since D443**: its parse is fed
  to html5ever 512 bytes at a time with the script deadline checked before each piece, and a cut parse throws and
  leaves the element exactly as it was, so the overrun is one piece's work (about 13 ms in a debug build for the
  heaviest markup the node budget admits). The D66 16 KiB input cap, the D200 node-budget refusal and the
  D353 linear move still stand. | minor | J2 review, js-budgets Developer | mitigated, `setText`/`setAttr` only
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
- **`Intl` formats in US English only.** QuickJS has no `Intl`; the prelude's (D366) has `NumberFormat`
  (decimal, percent, currency with a fixed symbol table, scientific and engineering notation,
  compact K/M/B/T, significant digits),
  `DateTimeFormat` (the field options, `dateStyle`/`timeStyle`, `formatToParts`), `PluralRules`
  (English cardinal and ordinal), `Collator` (accents and case after the letters, `numeric`),
  `RelativeTimeFormat` and `ListFormat`, and `toLocaleString`/`localeCompare` answer through them.
  Every locale resolves to `en-US` and formats as it; there is no `Segmenter`, `DisplayNames`,
  `Locale` or unit names. A named time zone other than
  UTC or `Etc/GMT±N` keeps the local clock's offset, so a page that asks for `America/New_York` on a
  machine set to UTC gets UTC times. | minor | D366 | open
- **`crypto.subtle` only supports digests and raw HMAC keys.** In secure contexts, SHA-1, SHA-256,
  SHA-384 and SHA-512 work for digests and HMAC signing and verification. Other algorithms, non-raw
  imports, key generation and export still reject with `NotSupportedError`. | minor | D370, D436 | open
- **`WebSocket` offers no extensions.** There is no `permessage-deflate`; a page cannot send a message over 1 MiB, and one that large from the server
  closes the socket with 1009; a send that would leave more than 16 MiB unsent fails the socket (an error and an
  unclean 1006 close, D388); at most 16 sockets a page; only an HTTP `CONNECT` proxy from the environment is used (no
  SOCKS); a background tab's socket events wait until the tab is active again, and the event loop
  polls every 5 ms while a socket is open. A public page cannot open a socket to this machine or the
  local network, which a page that drives a local app over a socket would need. | minor | D371 | open
- **A page's top-level navigation is judged by where its host answers.** A public page's requests
  connect to no address on this machine or the local network (D401, D418), and a top-level navigation
  the page starts (`location`, `window.open`, a link, a meta refresh) is held to the same rule now
  (D431): after the page's own name is rebound to 127.0.0.1, opening it again is refused by the address
  the name answers from, on every hop and before the jar a hop would use is chosen, so a proxied hop
  and a host the user accepted a certificate for no longer skip the check; the tab shows the named
  refusal page. One intended consequence: a public page linking to a LAN device whose certificate the
  user accepted (a router on 192.168.x) is now refused; typing that address still loads it. Two
  boundaries stay: behind a proxy the browser resolves the hop's name for this check and the proxy
  resolves it again for the connect, so a name that answers public to the browser and local to the
  proxy (DNS rebinding between the two) still gets through; and a cached copy of a URL the user
  fetched themselves can be shown without a lookup (no connect is made). | minor | D418, D431, D470 | recorded
- **Blitz's `is_focussable` reads `disabled` through `attr_parsed::<bool>`**, which the bare attribute the parser writes
  for `<input disabled>` does not satisfy (D61). The Tab order no longer trusts it: `interact::focusables` drops any node
  carrying the `disabled` attribute before it asks, so a disabled field or button is skipped in both directions, and
  `tests/tab_focus.rs` pins that with `tests/fixtures/focus.html` (the enabled twin with the same markup still focuses).
  Blitz's own focus APIs (`focus_next_node`/`focus_prev_node`) still see such a control as focusable; the shell does not
  call them. | minor | D61, blitz-dom | open upstream, fixed in the shell's walk
- Text fields: Tab inside a `<textarea>` moves focus instead of typing a tab (D108), and the clipboard side of Ctrl+C/X/V
  is only exercised in a real window; the window-free tests cannot read it back. | minor | D108 | open, needs a
  clipboard-aware shell provider in the tests
- Content-Security-Policy is enforced for `<script>` elements (`script-src`, falling back to
  `default-src`), `<style>` blocks and linked stylesheets (`style-src-elem`), `style=` attributes
  (`style-src-attr`), each style list falling back to `style-src` then `default-src`, images
  (`img-src`), fonts (`font-src`, falling back to `default-src`), form actions
  (`form-action`), a worker's script (`worker-src`, falling back to `child-src` then `default-src`)
  and fetch, XHR and
  beacon (`connect-src`). A directive naming only tokens the parser rejects (a path,
  `'report-sample'`) is an empty source list and restricts everything, as CSP3's is; `*.example.com`
  also matches `example.com`, a `<meta http-equiv="Content-Security-Policy">` policy is read and
  intersected with the header before the first script (D184), and a
  handler assigned from script (`el.onclick = fn`) is not treated as inline script while an `on…=` attribute is
  (it needs `'unsafe-inline'`). `'strict-dynamic'` ignores host, scheme, `'self'` and `'unsafe-inline'`
  (D163) and admits a script the page's own script adds, without its own nonce (CSP3,
  `allows_added_external`); a parser-inserted script still needs the nonce — a `<script src>` that
  `document.write` wrote included — and hash sources are never
  verified. A style or image list naming only `'unsafe-inline'` or a nonce keeps those tokens and so
  refuses every URL of that kind, while a form list drops them and so refuses every submit.
  `Content-Security-Policy-Report-Only` is ignored, as browsers ignore its enforcing half.
  `connect-src` is fail-closed as a browser is: a list naming no fetchable source
  refuses every fetch. A font list naming only `'unsafe-inline'` or a nonce refuses every font, as an
  image list does. Frames and media are not held to the policy, and a linked stylesheet
  cannot present its element's nonce to the provider, which sees only the URL, so `style-src
  'nonce-…'` refuses it (fail-closed, CSP3 would admit it). CSP here is not a security boundary yet.
  | minor | followups-6079b2b (S13 review 3), audit-csp-parse (D159) | open, one line
  each until a task closes them
- The cookie-overwrite fix (D159) restores the cookie a `Domain=` header replaced only when it can name
  that cookie's key: a host-only cookie and a `Domain=` cookie of the same name over the site's own host
  cannot both be held by `cookie_store`, so the host-only one cannot always be put back. ureq's
  own store drops `HttpOnly`, `Secure` and `SameSite` when it files a response cookie; all three are
  re-filed (D159, D167, Script cookies use the real jar) so the Secure rule, the cross-site Strict
  withholding and `document.cookie`'s `HttpOnly` rule have the flag to read. | minor | audit-cookie-overwrite (D159) | open, one line
  until `cookie_store` keys on the host-only flag
- No certificate revocation is checked: rustls-webpki verifies the chain against the bundled roots and stops
  there, so no OCSP or CRL is consulted for a server or its chain, and a certificate revoked after it was
  issued keeps being accepted until the root list moves (D166). Local CAs are refused for the same reason —
  the certificate interstitial (D81) is the only way past a failure. | minor | audit-root-store | open,
  recorded in D166; `rustls-platform-verifier` and any revocation check are separate decisions
- The cross-site `SameSite=Strict` withholding (D167) names every cookie the jar would send (D184
  probes each directory of the request path) and sends the hop from a jar of its own carrying all of
  them but the Strict ones, so the shared jar is never mutated. `SameSite=Lax` and `SameSite=None`
  are sent on every
  top-level navigation, as a browser sends `Lax` for a top-level GET. | minor |
  audit-samesite-strict (D167) | open, one line until the jar scopes cookies to a request
- A cookie filed under a directory this request's path does not name is not in the pre-request snapshot, so a host-only `SameSite=Strict` cookie there is not withheld on a cross-site hop, and a `Domain=` cookie from this host would not have it restored. The old scan had the same hole for a cookie no other cookie named; the snapshot now probes only the request's default paths and a cookie's own `Path`, so the hole is explicit and the scan is bounded (033ffbc review 2), and since D209 it walks the jar's own acceptance order rather than every cookie — so a cookie another thread files into the shared jar between that order and the jar read is not in the snapshot either. | minor | cookie-snapshot-cost | open, by design
- A cookie filed under a directory this request's path does not name is not in the pre-request snapshot, so a `Domain=` cookie from this host would not have it restored. (A cross-site hop sends from a jar of its own built from that snapshot less the `SameSite=Strict` cookies, so a missed cookie is one the hop does not send, never a Strict one it sends: `crates/meow-net/tests/it/strict_snapshot.rs`.) The old scan had the same hole for a cookie no other cookie named; the snapshot now probes only the request's default paths and a cookie's own `Path`, so the hole is explicit and the scan is bounded (033ffbc review 2), and since D209 it walks the jar's own acceptance order rather than every cookie — so a cookie another thread files into the shared jar between that order and the jar read is not in the snapshot either. | minor | cookie-snapshot-cost | open, by design
- `document.cookie` is a stub: the prelude's getter always returns `""` and its setter drops the write, so a
  page's cookie-based login (double-submit CSRF), consent banner or session check reads an empty jar and can
  never set one. A parked task covers it (`held/lith-03-document-cookie`). | minor | audit-document-cookie |
  open, parked
- **Cross-origin `fetch()` and XHR (CORS, D373)**: another origin answers the page only when its
  `Access-Control-Allow-Origin` is `*` or the page's origin, and a request that is not a simple one is
  preflighted with `OPTIONS` first. No credentials ever go cross-origin: no cookies on any hop,
  `credentials: "include"` and `withCredentials` are ignored, and a `Set-Cookie` in the answer is
  dropped. Only `GET` and `POST`, as for same-origin fetch; `mode` (`no-cors`, `same-origin`) is not
  read, so a `no-cors` request is checked like any other and cannot give an opaque response; `Response.type`
  does not exist. The CORS check is made on the answer the redirect chain lands on, not on each hop.
  A cross-origin failure reaches the page as `Failed to fetch`; the reason goes to stderr. A public page
  cannot reach loopback, private, link-local or carrier-grade NAT addresses, by the host or by the
  address it connects to (D400, D401, D418, D420). A site is a public page unless a top-level load found
  its host only on this machine or the local network and no lookup ever found it outside; that record
  lives for the session, holds 4096 hosts, and a page that fills it with public names pushes out the
  LAN names, whose pages are then judged as public again until restart. A page-started top-level
  navigation to its own rebound name still loads from the local address (a top-level load is never
  judged). `sendBeacon` stays same-origin; a module script on another origin follows the same CORS
  answer (D499).
- **Dedicated workers (D374)**: `new Worker(url)` runs a same-origin, JavaScript-typed script on its own
  thread with its own 32 MiB heap and no DOM; each task (the script, one message, one timer) is cut off
  after 2 s. A page runs at most 8 workers at once. Messages cross as JSON text, so a `Map`, `Date`,
  `Blob`, typed array or cycle does not survive (a cycle throws), and the transfer list is ignored. The
  worker's global has `postMessage`, `onmessage`/message listeners, `close`, `importScripts` (same
  origin only, fetched synchronously), timers, `queueMicrotask`, `console`, `location.href` and
  `navigator`, plus `fetch` and XHR (D379: the worker's own origin only, GET or POST, the page's
  header checks, text bodies, no `AbortSignal`, and the worker's own `Content-Security-Policy` is not
  read); it has no `WebSocket`, `crypto.subtle`, `Blob` or `self.onerror`.
  `type: "module"` throws `NotSupportedError`; `SharedWorker`, service workers, `blob:` and `data:`
  worker URLs are not implemented. A worker error reaches the page as an `error` event with the
  message only (line 0).
- **`indexedDB` (D375, D378)**: each site's databases are saved in one file of its own under the
  profile's storage directory (`indexeddb/`), read once when a page first uses `indexedDB`, and
  written at most once a second and when the page goes. A site may keep 16 MiB of databases (as
  serialised text) and all sites 64 MiB together; a write past either aborts its transaction with a
  `QuotaExceededError`. A file whose body cannot be parsed is read as empty, and the next save renames
  it to `<file>.bad` before writing (one `meow-js: indexedDB:` line on stderr), so a damaged file is
  not destroyed without a copy; a `.bad` file is never read again and is not counted against the
  quotas. Two tabs of one site do not see each other's changes until a page is opened
  after the other saved, and the one that saves last wins. A page with no address of its own or an
  opaque origin keeps its databases in memory only. Every committed write serialises the whole site,
  so a site with large databases writes more slowly. Transactions are not isolated from one another
  (two readwrite transactions on one store interleave their requests), a request made after its
  transaction committed throws `TransactionInactiveError` but one made late in a promise chain is
  still accepted, a version change does not wait for other connections to close (no `blocked`), an
  index is rebuilt from the records on each read, and a success handler that throws does not abort
  its transaction.
- **`<canvas>` 2D drawing is partial (D376)**: shapes, paths (with Path2D and SVG path data), arcs,
  transforms, clips, solid colours, linear, radial and conic gradients, `globalAlpha`, composite modes, line
  styles and dashes, `drawImage` from a canvas or a loaded `<img>`, `getImageData`/`putImageData` and
  PNG `toDataURL`/`toBlob` work, and so does text (D377, below). Patterns (D380: `repeat-x` and `repeat-y` tile
  both ways, like `repeat`) and hit testing work too. Shadows are drawn too (D381: the blur is three box
  passes close to the spec's Gaussian, and the shadow is laid with `source-over` whatever the
  composite mode). `filter` is not drawn.
  A stroke whose transform changed after its points were added is drawn with the stroke-time
  transform for the whole path. One canvas holds at most 8,388,608 pixels and a page's canvases 64 MiB
  together (at most 256 canvases); past that a canvas draws nothing. WebGL and `OffscreenCanvas` are
  not implemented (`getContext("webgl")` answers null). The whole bitmap is copied to the element after
  each call into JS that drew on it, so a large canvas animated every frame is slow.
- **Canvas text (D377)**: `fillText`, `strokeText` and `measureText` use the page's own fonts through the
  same text engine as the page, one line, left to right only (`direction` is not read, so `start`
  and `end` act as `left` and `right`); `letterSpacing`, `wordSpacing`, `fontKerning`, `font-stretch`
  and small caps in `font` are accepted and not applied; `em` and `%` sizes count from 10px, not the
  canvas element's own font size. The `hanging` baseline is placed at 80% of the ascent. Text past
  4096 characters is cut, and a font size past 2048px is drawn at 2048px.

- `Ctrl+Shift+B` removes the current page's bookmark here, where Firefox and Chrome reserve it for the
  bookmarks toolbar/library: a user's habit silently deletes the bookmark with no undo (the title says
  "Bookmark removed" for `TITLE_HOLD` only). `Ctrl+D` re-adds it but loses the original time; an undo or a
  less habitual key is a follow-up. | minor | 02-later-9c8b011-75fc529 review | open, needs an undo or a key
- An open `meow://bookmarks` tab keeps the list it was generated with: a bookmark removed in another tab
  leaves that page stale until it is reloaded. | minor | 02-later-9c8b011-75fc529 review | open, needs the
  open tab regenerated
- An `el.click()` a page makes inside the user's own click handler is played after that handler returns, so
  it no longer carries the user's activation and cannot open a tab; a browser would allow one there. The
  stricter rule is accepted so a script-made click can never open a tab without a press of its own.
  | minor | script-click-activation | open (by design)
