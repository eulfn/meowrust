# Architecture: history (archived 2026-12-15)

The full ARCHITECTURE.md as it stood before the 2026-12-15 rewrite: the M1 stack decision record, the
large.html layout-cost investigation (F007, F009) and file:line references that had drifted.

## Architecture

This file describes the code on `origin/main` as of D35's neighbourhood (the commit it was written against is named in
the decision entry at the end of docs/DECISIONS.md): what each crate does, how a typed address becomes pixels, which thread
runs what, and where every security boundary is enforced (`file:line`). The stack choice (M1) and the dependency table are
kept below as the record they are. Requirements are in docs/REQUIREMENTS.md, milestones and their exit commands in
docs/MILESTONES.md, decisions in docs/DECISIONS.md. Line numbers drift; when one is wrong, search for the named function.

### The chosen stack: Blitz (D12)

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

### Crates

The workspace is `crates/*` (`Cargo.toml:2`); `vendor/` is excluded from it (`Cargo.toml:3`).

| crate | job | depends on (workspace) |
|---|---|---|
| `meow-net` | The only code that touches the network or the disk for page bytes: `load`/`load_document`/`fetch`/`post` over a shared `ureq` agent (cookie jar, DNS and timeout wording), `read_file`, decode by declared encoding (`encoding.rs`), the `NetError` enum, and `MeowNetProvider`, Blitz's sub-resource loader (`provider.rs`). No HTML, no stdout. | - |
| `meow-nav` | Window-free navigation vocabulary: `parse_entry` (what a typed address means), `History` (back/forward/reload stack), `LoadError` (what went wrong, worded for the error page). | `meow-net` |
| `meow-js` | The JavaScript host: one rquickjs runtime per document, a small DOM over `blitz-dom` node ids (`prelude.js` + natives), events, timers, `localStorage`, the budgets of D32. | `meow-net` |
| `meow-shell` | The browser. `lib.rs` builds a page (`build_page`); `nav.rs` is the window-free navigation controller (`Navigator`, `Tabs`, `key_action`, error pages); `interact.rs` link clicks and scrolling; `page.rs` feeds Blitz's events and timers to the page's JS (`PageDoc`); `find.rs` find-in-page; `store.rs` bookmarks and visit history as TSV files plus the generated `meow://bookmarks` and `meow://history` pages; `main.rs` is the winit event loop (`meow-shell` binary). | `meow-net`, `meow-nav`, `meow-js` |
| `meow-cli` | The `meow` binary: `meow dump <url|file>` prints the html5ever tree and `<title>`. Not the browser; a debug tool that shares `meow-net`. | `meow-net` |
| `meow-conformance` | Two html5lib suites: the tree-construction runner over the browser's own parser (`blitz_html`) with its checked-in `expected-failures.txt` (D28, D31), and the tokenizer suite over html5ever's own `Tokenizer` with `tokenizer-expected-failures.txt` (D51); flags `--baseline`, `--causes`, `--show`, `--tokenizer-baseline`, `--tokenizer-show`. Run by `scripts/gate.sh` as the `CONFORMANCE` step, which requires a line per suite. | - |
| `meow-corpus` | Tests only: hostile pages through parse and layout (`tests/corpus.rs`, files in `tests/corpus/`) and the hostile-script probes J1-J5 through the real `build_page`, one child process each (`tests/js_corpus.rs`, D33). | `meow-net`, `meow-shell` |
| `meow-css-smoke` | Tests only: hand-derived layout boxes for small CSS cases (`tests/layout.rs`). | - |
| `vendor/fontique` | fontique 0.14.0 with a six-line fallback-cache fix, patched in through `[patch.crates-io]` (`Cargo.toml:32-33`, D26, `vendor/fontique/VENDORED.md`). | - |

`meow-net` stays the one place bytes enter. meowrust does **not** use `blitz-net` for fetching: reusing `meow-net` keeps R22's
decode and R23's body cap in one place (D15). With `DocumentConfig.net_provider` unset, blitz-dom 0.3.0-beta.7 would use
`DummyNetProvider` and drop every sub-resource, so `build_page` installs `MeowNetProvider` (`meow-shell/src/lib.rs:55`).

### Data flow: a typed address to pixels

    Ctrl+L                       key_action -> Action::Focus            nav.rs:239, 264;  main.rs:490
    type, Enter                  UrlEntry -> Action::Submit             nav.rs:297;       main.rs:566
      -> Navigator::enter        parse_entry: what the text means       nav.rs:83;  meow-nav/src/lib.rs:33
      -> load(&Url)              file:  meow_net::load -> read_file_limited      nav.rs:152-176
                                 http(s): load_http -> meow_net::load_document   nav.rs:14;  meow-net/src/lib.rs:132
      -> Page { html, url, target }   decoded text or a generated image/text page, final URL after redirects   nav.rs:23, 34
      -> Shell::show / make_doc  main.rs:328, 327
      -> build_page              lib.rs:45: HtmlDocument::from_html(text, DocumentConfig {
                                   net_provider: MeowNetProvider::new_for(base), base_url, shell_provider,
                                   html_parser_provider })   then meow_js::start(..)  lib.rs:67
      -> PageDoc                 the document plus its JS engine         page.rs:16
      -> view.replace_document   blitz-shell's View takes it             main.rs:336
      -> on RedrawRequested      blitz-dom resolves: style (stylo) -> layout (taffy) -> text (parley);
                                 blitz-paint paints into anyrender; VelloWindowRenderer draws on a wgpu surface
      sub-resources              Blitz calls NetProvider::fetch during parse/resolve; each arrives on a fetch
                                 thread, then EarlyRedraw requests a redraw (lib.rs:75-101)

The first page of a run takes a shorter road: `main.rs:96-103` calls `meow_net::load` + `meow_net::decode` (with the response's
`charset`) before any window exists, so an unreadable target is an error naming it and no window opens (R29); the same
`build_page` then builds the document (`main.rs:134`).

Link clicks, form submits and middle/Ctrl-clicks do not start from the address bar: Blitz's click handler calls
`LinkNav::navigate_to` (`interact.rs:59`), which only queues the request and wakes the loop — a GET as its URL, a POST
with the body `encode_form` builds (`interact.rs:99`); any other method is logged and dropped (`interact.rs:75`);
`proxy_wake_up` then calls `Navigator::go` for a GET or `Navigator::submit` for a POST (`main.rs:677-689`), whose scheme
rules are in "Security boundaries". A background tab goes through `Navigator::open_link` (`nav.rs:147`). Any failure along
the way becomes the built-in "Cannot load this page" page naming the target and the reason (`nav.rs:310, 314`), never a
panic (R29).

Find-in-page (Ctrl+F) reads text nodes of the current document and scrolls the viewport (`find.rs`, `main.rs:379`); it makes no
request.

### Threads

| thread | what runs on it | where |
|---|---|---|
| process main thread | spawns the worker and `join`s it; exits `FAILURE` if the worker did not return | `main.rs:39-54` |
| **`meow-shell` worker** (256 MiB stack, Linux) | everything else that is not a fetch: the adapter probe, the winit event loop, `build_page` (parse, **all page JavaScript**), key and mouse handling, `Navigator` calls, style/layout/text/paint driven from `RedrawRequested`, JS events and timer ticks | `main.rs:35` (`STACK`), `main.rs:44-47`, `main.rs:64` (`run`) |
| `meow-net` fetch threads | one OS thread per sub-resource request, created before the handler is sent over a channel so a failed spawn still calls `handler.error()`; `bytes`/`error` are called from this thread | `provider.rs:70-92` |
| the page-navigation fetch | a direct `meow_net::load_document` call on the worker thread (no provider thread, no channel), so a slow server stalls the window for up to the 30 s total timeout | `nav.rs:14-21`, `lib.rs:21` |

The 256 MiB stack exists because Blitz's style and layout recursion overflows the 8 MiB main-thread stack on deeply nested pages
(`main.rs:32-35`); winit refuses an event loop off the main thread unless `with_any_thread` is set (`main.rs:213-223`). Not
measured: how deep a page may nest on 256 MiB (the J5 probes in `meow-corpus` use 8 MiB and abort at about 450 nested blocks).

JavaScript is single-threaded by construction: the engine's document handle is an `Rc<RefCell<BaseDocument>>` swapped in and out
around each call (`meow-js/src/lib.rs:211`, `Js::enter`). It runs scripts in `build_page` (`lib.rs:67`), listeners from
`PageDoc::handle_ui_event` (`page.rs:79`, through Blitz's `EventDriver`, `page.rs:47`), and due timers from `about_to_wait`
(`main.rs:732-753`; `PageDoc::tick`, `page.rs:32`). Only the active tab's timers run. The cookie jar is the one piece of state
shared across threads (a mutex inside `ureq`'s agent).

A panic anywhere on the worker prints `meow-shell: <message> at <location>` and exits 1 (`main.rs:75-97`), so a window-path
failure never exits 101 (R28). The same hook writes one crash report — message, location, backtrace, every tab's URL and
the version — to `$XDG_STATE_HOME/meowrust/crashes/<UTC time>.txt` and prints its path (`crash::record`, `crash.rs:177`;
call `main.rs:92`), because a field report otherwise loses the backtrace. The tab URLs come from `Tabs::urls` (`nav.rs:659`),
republished on every title refresh (`main.rs:415`) and once before the adapter probe (`main.rs:136`); a panic inside that
update reports "unavailable" rather than deadlocking the hook, and a report that cannot be written costs the report only
(D53).

### Security boundaries

What a page, a link or a server can make the browser do, and where each limit is enforced.

| boundary | rule | enforced at |
|---|---|---|
| **Response body size** | 32 MiB per response; over it is `NetError::BodyTooLarge`, never a truncated page | const `meow-net/src/lib.rs:27` (R23 range checked at compile time `:31`); read with `.limit(..)` `:208`; applies to `load`, `fetch`, `post_for`, `fetch_for`, sub-resources, `<script src>` |
| **Request body size** | a POST body over the same cap is refused before anything is sent | `post_for_with_limit`, `meow-net/src/lib.rs:925` |
| **Timeouts** | 10 s to connect, 30 s end to end including the body | `lib.rs:18`, `:21`, `build_agent` `:61` |
| **Local files** | only regular files are read: `metadata().is_file()` before opening and again on the handle, then a read of at most `limit + 1` bytes, so `/dev/zero`, FIFOs and `/proc` entries cannot hang or exhaust memory | `read_file_limited`, `lib.rs:229-254` (shared by `read_file`) |
| **`file://` sub-resources** | served only when the document itself is `file://`; a web page naming `file:///etc/passwd` gets an error | `MeowNetProvider::new_for`, `provider.rs:26-31`; check `provider.rs:131-141` |
| **`file://` links** | a link or form may open `http(s)`, and `file://` only from a page that is itself a file; anything else is refused with no request (`javascript:`, `mailto:`, `data:` ...) | `Navigator::go_from`, `nav.rs:156-163`; background tabs judge against the opener, `nav.rs:147` |
| **`file://` scripts** | `<script src>` reads a local file only from a local page, `http(s)` through `fetch_for`, any other scheme is an error | `meow-js/src/lib.rs:838-850` |
| **Typed addresses** | the user may type `http(s)://`, `file://`, an existing path, or a host (https; http for `localhost` and IPs); there is no search fallback and no other scheme | `parse_entry`, `meow-nav/src/lib.rs:33-66` |
| **Sub-resource schemes and methods** | only GET, over `http`, `https`, `file` (above) and `data:` (decoded in process, capped); anything else is `unsupported scheme` | `provider.rs:118`, `:142-143`, `decode_data_url` `:149` |
| **Cookies** | one in-memory jar for the run, nothing on disk; a sub-resource on another site (different registrable domain, or a `file://` document) gets a fresh agent: no cookies sent, none kept | `agent_for`, `meow-net/src/lib.rs:45`; `same_site`, `site.rs:34` (the registrable domain is a last-two-labels heuristic, `site.rs:8`); used at `provider.rs:127`, `lib.rs:55` (scripts) |
| **HTTPS certificates** | verified by `ureq`'s rustls with its default roots (nothing overrides them); a bad certificate fails the load, and on this commit it surfaces as a generic `NetError::Transport` ("could not connect" on the error page), not as a certificate error | `build_agent`, `lib.rs:61`; mapping `meow-nav/src/lib.rs:165-186` |
| **JavaScript: heap** | 64 MiB per document runtime | `MEMORY_LIMIT` `meow-js/src/lib.rs:18`, set `:173` |
| **JavaScript: time** | 2 s per script or callback and 5 s per page in total, enforced by QuickJS's interrupt handler between instructions and, for native calls, by a deadline check at the top of every native | `SCRIPT_BUDGET` `:20`, `PAGE_BUDGET` `:23`, handler `:176`, natives `:457-497` |
| **JavaScript: native memory** | one string handed to Blitz is at most 1 MiB, a document's scripts hand over at most 64 MiB of text and create at most 200,000 nodes; past that the binding throws `DOM budget exceeded` | `MAX_STRING_BYTES` `:28`, `DOM_TEXT_BYTES` `:31`, `DOM_NODES` `:33`, `DomBudget` `:95-127` |
| **JavaScript: timers** | at most 100 callbacks per tick, repeating timers clamped to 4 ms, an absurd delay is "never due" rather than a panic | `MAX_TIMERS_PER_TICK` `:141`; `next_due` `:311` |
| **JavaScript: what runs** | classic scripts only (modules and data blocks are skipped); the prelude defines no `fetch` or `XMLHttpRequest`; a navigation a script asks for before the first paint is ignored, because the navigation provider is installed after `build_page` | `collect` `:801-835`; `prelude.js`; `main.rs:134-140`, `:341-347` |
| **`localStorage`** | per origin, 5 MiB quota, files named by the percent-encoded origin (a prefix and a hash past 200 bytes) under `$XDG_DATA_HOME/meowrust/storage` (or `~/.local/share/...`); each `file://` page is its own origin (D116) | `STORAGE_QUOTA` `:38`, `storage_dir` `:54`, `storage_origin` `:74`, `storeSave` `:746` |
| **Bookmarks and history** | plain-text TSV files under `$XDG_DATA_HOME/meowrust` (`bookmarks.tsv`, `history.tsv`), appended with tabs and newlines in a title replaced by spaces; every successful page load that is not a `meow://` page is logged (URL, title, time) with no size limit and no private mode; the generated pages escape `&`, `<`, `>` and quotes, and list the 500 newest visits | `meow-shell/src/store.rs:53-68` (append), `:141-162` (cleaning and escaping), `main.rs:146` and `:328-336` (what is recorded) |
| **Terminal output** | page text that reaches stderr from JS (`console.*`, exceptions, script labels) has control characters escaped, so a page cannot drive the user's terminal (OSC 52 clipboard writes, screen clears) | `sanitize`, `meow-js/src/lib.rs:347`, used `:365` |
| **Process-level** | a deep page cannot overflow the 8 MiB main stack (256 MiB worker); a panic exits 1 with one line | `main.rs:35-47`, `:71-85` |

### Known gaps (found while checking the claims above, open at the time of writing)

These are facts about the code, listed so nobody assumes the opposite from the table.

1. **Top-level navigations reach the cookie jar (fixed in D46).** `load_http` now goes through `meow_net::load_document`, whose
   shared agent carries the jar (`nav.rs:14`); it used to build a provider with no document URL
   (`MeowNetProvider::new()`, since removed), and
   `agent_for(None, ..)` treated that as third-party (`meow-net/src/lib.rs:45`, `site.rs:34`), so a cookie set by a page reached by
   link click, back, forward or the address bar was not stored and none was sent. The old measurement: a loopback `/login` set a
   cookie and the next `Navigator::go` to `/me` sent none.
2. **A page's `<title>` reaches stderr unescaped.** `Shell::report_tabs` prints `Tabs::list` (`main.rs:351`, `nav.rs:459`) whose
   labels are page titles cut to 24 characters (`nav.rs:477`), with no `sanitize`. `\x1b]52;c;aGk=\x07` fits in 24 characters, so
   opening or switching tabs can write the clipboard or clear the screen of the terminal the browser runs from. `meow-js`'s
   `sanitize` covers console output only.
3. **A navigation honours the response's `charset` (fixed in D46).** `page_html` decodes with `meow_net::decode(&bytes,
   loaded.charset.as_deref())` (`nav.rs:23`); `load_http` used to decode with `None`, because the sub-resource provider returned
   bytes without headers.
4. **The window thread waits for navigation fetches** (`nav.rs:15`): up to 30 s of frozen window on a slow server.
5. **Deep nesting still aborts the process** at some depth; the 256 MiB stack only moves the limit (docs/KNOWN_ISSUES.md).

### External dependencies (post-M1)

Versions below are quoted only from a finding file (R24); a row that names a decision (D4, D9) carries the same
fact, with the finding it rests on named too. A dash means the version is not yet in a finding and must be
recorded before the dependency enters `Cargo.toml` (R17, CONTRIBUTING.md).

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

### The `large.html` layout cost (F007, T20 and the M1 review's phase breakdown)

**Status note (D26, F009):** the finding below is the M1 record. Its cause was fontique caching no fallback for a Latin page with a
`lang` attribute (`canonical_locale` does not list Latin, so the key is never stored); `vendor/fontique` fixes it with six lines
(`vendor/fontique/VENDORED.md`). On the i5-4300U, `medium.html`'s first resolve went from 1381 ms to 67 and 76 ms with the fix.

F007 measured 5.17-5.30 s of style+layout on `bench/pages/large.html` (1 MiB), 8.15x M0's peak RSS. The
question the decision had to settle was whether that page is pathological. Two measurements say it is
**not** — the page scales linearly — and a third says the cost is not where M1 first put it.

- **Linear, not superlinear.** The same page generator at 200/400/800/1614 articles: layout 636 / 1268 /
  2534 / 5157 ms — a flat ~3.18 ms per article (1.00x, 0.99x, 1.00x, 1.01x per article), so there is no
  quadratic term. `large.html` is a synthetic stress page, not an algorithmic cliff.
- **Not tables.** An equivalent page with the same box count and text but every `<table>`/`<th>`/`<td>`
  replaced by a plain `<div>` lays out just as slowly (5.11-5.13 s, same as large.html's 5.08-5.42 s). So
  table layout is *not* the specific culprit. (The brief's "table layout is the expensive path" is a
  plausible hypothesis the measurement refutes.)

M1 attributed the time to "per-box style+layout". **That cause is wrong.** The M1 review measured the
opposite (the M1 review, issue #5 — blitz-dom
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

### Failure modes

| failure | behaviour |
|---|---|
| missing local file / DNS / TLS error / HTTP >= 400 (`meow dump`) | error names the target, exit 1, no tree on stdout (R4) |
| HTTP 4xx/5xx with an HTML body in the window (D63) | the server's own document is rendered, `HTTP <status>` prefixed to its `<title>`; a non-HTML body or attachment still gets the error page |
| body over `MAX_BODY_BYTES` | `NetError::BodyTooLarge` names the URL and the cap (R23); in the window, an error page |
| non-regular local file (FIFO, device, directory) | refused as "not a regular file" before it is opened (`meow-net/src/lib.rs:236`) |
| no compositor, or no wgpu adapter (window) | `meow-shell: ...` line naming the cause, exit 1, no panic (R28; probe `main.rs:236`, loop `main.rs:215`) |
| a panic anywhere on the window thread | one `meow-shell: <message> at <location>` line, exit 1 (`main.rs:72-86`) |
| a page that fails to load in the window | the built-in "Cannot load this page" page naming the target and reason, history unchanged (`nav.rs:310, 314`, R29) |
| a script that throws, loops or overspends | one `meow-js: ...` line (escaped), the page still shows; the engine for that document stops at its budgets |
| a failed thread spawn for a sub-resource | `handler.error()` is still called, so Blitz does not wait forever (`provider.rs:85-92`) |
| a link or form with an unsupported scheme | message page, no request (`nav.rs:156-163`) |
| document has no `<title>` (`meow dump`) | the tree prints; title line reads `title: (none)` (R6) |

### Boundaries

What is deliberately not here: a search provider, bookmarks, downloads, a drawn address bar, cookie persistence, a visible
certificate-exception flow, a worker pool for fetches (one thread per request, marked `shortcut:` at `provider.rs:73`), and a
real Public Suffix List (`site.rs:8`). docs/MILESTONES.md has the milestone list and exit commands; docs/KNOWN_ISSUES.md
the open problems; docs/DECISIONS.md the why.
