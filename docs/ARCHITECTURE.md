# Architecture

How a typed address becomes pixels, which thread runs what, and where each security limit is enforced.
Checked against `origin/staging` `ad364fd` on 2026-12-15. Code is named by function, not by line (lines
drift). The M1 stack decision and the first-load investigation are in docs/archive/ARCHITECTURE-history.md
and docs/findings/ (003, 004, 007, 009).

## The stack

meowrust writes no engine. It glues:

- **Blitz** 0.3.0-beta.7 (`blitz-dom`, `blitz-html`, `blitz-paint`, `blitz-shell`): DOM, style (stylo),
  layout (taffy), text (parley) and paint; html5ever parses. Chosen over assembling those crates ourselves
  because Blitz already implements the glue between them (decision "Build on Blitz", findings 003-004).
- **anyrender_vello** on wgpu and **winit** `=0.31.0-beta.5` (a pinned beta) for the window.
- **QuickJS** through `rquickjs` 0.15 for JavaScript.
- **ureq** 3.6 with **rustls** and Mozilla's roots compiled in (`webpki-roots`) for HTTP(S).
- **fontique** from `vendor/fontique`, patched so a Latin page with a `lang` attribute caches its font
  fallback (vendor/fontique/VENDORED.md: the first style resolve of `bench/pages/medium.html` went from 1.38 s to
  ~70 ms on the i5-4300U).

Exact versions are pinned in the workspace `Cargo.toml`; why each was chosen is in docs/DECISIONS.md.

## Crates

| crate | job |
|---|---|
| `meow-net` | The only place bytes enter: HTTP(S) through one shared `ureq` agent (cookies, timeouts, redirects, HSTS, referrer policy), local files, the in-memory HTTP cache (`cache.rs`), decoding by declared encoding (`encoding.rs`), the public suffix list (`site.rs`), and `MeowNetProvider` (`provider.rs`), the sub-resource loader Blitz calls. No HTML, no stdout. |
| `meow-nav` | Window-free navigation: `parse_entry` (what a typed address means), `History`, load errors worded for the error and certificate pages, view kinds (page, text, image), the download decision. |
| `meow-profile` | What the browser keeps for its user, as files, with no window and no engine: `store.rs` (bookmarks, history and the pages that list them), `session.rs` (the last run's tabs), `settings.rs`. Shared with the browser in `browser/`. |
| `meow-js` | One QuickJS runtime per document: the DOM bindings over blitz-dom node ids (`prelude.js` + natives), events, timers, fetch/XHR, storage, the budgets. |
| `meow-shell` | The browser. `lib.rs` builds a page (`build_page`); `nav.rs` the navigation controller (`Navigator`, `Tabs`, `key_action`); `loading.rs` the off-thread navigation fetch; `interact.rs` links, forms and scrolling; `page.rs` Blitz events to the page's JS (`PageDoc`); `depth.rs` the depth and node caps; `store.rs` hands the profile's folders to the network and script crates; `main.rs` the winit event loop. |
| `meow-cli` | `meow dump`: the html5ever tree and title of a page. A debug tool, not the browser. |
| `meow-corpus`, `meow-conformance`, `meow-css-smoke` | Tests only: hostile pages and scripts, the html5lib suites, CSS layout boxes. |

The browser on Servo that will replace `meow-shell` and its engine is in `browser/`, a workspace of its own, not a crate of this one: `browser/VENDORED.md` says what is copied and what is ours, `scripts/browser_gate.sh` checks it.

## A typed address to pixels

1. Ctrl+L opens the address entry (`key_action`); Enter calls `Navigator::enter`, which runs `parse_entry`:
   a URL, an existing file, a host, or a web search.
2. The fetch runs off the window thread (`loading.rs`, `Loading`): `meow_net::load_document` follows
   redirects and returns the body, final URL, charset and headers. Esc abandons it.
3. `build_page` decodes the text, builds the document with `HtmlDocument::from_html` and a `MeowNetProvider`
   for its sub-resources, checks the depth and node caps, then prepares the page's scripts
   (`meow_js::prepare`): external scripts are fetched six at a time and run in document order — but not yet.
   A window-free caller runs them before it returns.
4. `view.replace_document` hands it to blitz-shell. On `RedrawRequested` blitz-dom resolves style, layout and
   text, blitz-paint paints, and vello draws on the wgpu surface. The first frame is the parsed page.
5. On the next turn (`Shell::run_due_scripts` in `about_to_wait`) the shell runs the page's due scripts and
   takes the label and history title they leave; the frame after that shows what they changed (F019).
6. Sub-resources (stylesheets, images, fonts) arrive on fetch threads and request a redraw.

The first page of a run is loaded before the window exists, so an unreadable target is a one-line error and
no window. A link click, form submit or middle-click goes through `LinkNav::navigate_to`, which only queues the
request and wakes the loop; the loop then calls `Navigator::go`, `Navigator::submit` or `Navigator::open_link`
(a background tab). Any failure becomes the built-in error page naming the target and reason, never a panic.

## Threads

| thread | runs |
|---|---|
| main | starts the worker and waits for it; exits 1 if it did not return |
| worker (256 MiB stack) | everything else: the event loop, `build_page` (parse and all page JavaScript), input, style, layout, paint. The big stack is for Blitz's recursion on deep pages. |
| navigation fetch | one thread per navigation (`loading.rs`) |
| script fetches | up to six while a page's scripts are collected |
| sub-resource fetches | one thread per request (`MeowNetProvider::fetch`) |
| page `fetch`/XHR | one thread per request, results collected on the worker's next turn |

JavaScript is single-threaded: the engine swaps the document in and out around each call. Only the active
tab's timers run. A panic on the worker prints one `meow-shell:` line, writes a crash report under
`$XDG_STATE_HOME/meowrust/crashes/` and exits 1.

## Security boundaries

| boundary | rule | where |
|---|---|---|
| Response size | 32 MiB per response (`MAX_BODY_BYTES`); over it is an error, never a truncated page | `meow-net` |
| Timeouts | 10 s to connect, 30 s end to end | `meow-net` `CONNECT_TIMEOUT`, `TOTAL_TIMEOUT` |
| Local files | regular files only, read up to the cap, so `/dev/zero` or a FIFO cannot hang it | `read_file_limited` |
| `file://` from the web | a web page's sub-resources, links, forms and scripts cannot read local files; only a local page may | `MeowNetProvider::new_for`, `Navigator::go`, `meow-js` script fetch |
| Typed addresses | http(s), `file://`, an existing path, a host, `about:blank`, `view-source:`; anything else is a search or an error | `parse_entry` |
| Schemes in pages | sub-resources: http, https, `data:` (decoded in process, capped) and `file:` from local pages; links: no `javascript:`, `mailto:` or unknown schemes | `provider.rs`, `Navigator::go` |
| Certificates | rustls with the compiled-in Mozilla roots; a bad certificate is a page with "Continue anyway", which trusts that host for the run only | `meow-net`, `cert_control` |
| Cookies | one jar for the run, nothing on disk; a request to another site (by the public suffix list) gets no cookies; SameSite rules on hops | `agent_for`, `site.rs` |
| Mixed content and HSTS | an https page does not load http sub-resources; HSTS hosts are upgraded | `mixed_content`, `hsts.rs` |
| Content-Security-Policy | the header and `<meta http-equiv>` policies hold every script, including ones added later | `ScriptPolicy` |
| JS heap and time | 64 MiB per document; 2 s per script or callback, 5 s per page, checked between instructions and at every native call | `MEMORY_LIMIT`, `SCRIPT_BUDGET`, `PAGE_BUDGET` |
| JS into the DOM | at most 1 MiB per string, 64 MiB of text and 200,000 nodes per document | `MAX_STRING_BYTES`, `DOM_TEXT_BYTES`, `DOM_NODES` |
| Timers | at most 100 callbacks per tick; repeating timers clamped to 4 ms | `MAX_TIMERS_PER_TICK` |
| Depth and size | markup deeper than 8,192 or larger than 1,000,000 nodes is refused with a page saying so; a script-built tree is measured again after scripts, timers and events | `depth.rs` `MAX_DEPTH`, `MAX_NODES` |
| Storage | `localStorage` per origin, 5 MiB, files under `$XDG_DATA_HOME/meowrust/storage`; each `file://` page is its own origin | `STORAGE_QUOTA`, `storage_dir` |
| Profile files | history capped at 512 KiB, bookmarks at 1 MiB, the session file at 512 KiB with no URL over 8 KiB kept (`SESSION_MAX_BYTES`, `SESSION_URL_MAX_BYTES`; a launch fetches at most 16 of its tabs, `session::MAX_TABS`, and a window holds at most 64, `session::MAX_OPEN_TABS`); generated pages escape titles | `store.rs`, `session.rs` |
| Terminal | page text reaching stderr (console, errors, tab titles) has control characters escaped, so a page cannot drive the terminal | `sanitize` in `meow-js`, `Tabs::list` |
| Downloads | a file a page starts by itself is never saved; a user's click saves under `~/Downloads`, never overwriting | `meow-nav` `should_download` |

## Failure modes

| failure | what the user gets |
|---|---|
| unreadable target at start | one `meow-shell:` line naming it, exit 1, no window |
| no compositor or no wgpu adapter | one `meow-shell:` line naming the cause, exit 1 |
| a page that fails to load later | the error page (or certificate page) naming the target and reason; history unchanged |
| HTTP 4xx/5xx with an HTML body | the server's page, `HTTP <status>` before its title |
| a script that throws, loops or overspends | one escaped `meow-js:` line; the page still shows |
| a panic | one line, a crash report file, exit 1 |
