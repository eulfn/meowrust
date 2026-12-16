# F019: the first frame waits for every script — a design for painting before them

Date: 2026-12-16. Machine: Intel i5-1135G7 (8 threads, 4.2 GHz), Iris Xe Graphics (TGL GT2, Vulkan).
Tree: `origin/staging` at the commit this design was written on. A design, not a measurement: every
number here is F014's (`docs/findings/014-load-speed.md`, release build, 2026-12-11), read back on the
current code. Nothing in this document is implemented.

Why: F014 measured `bbc.com/news` at 6.4 s of script fetching (after the six-at-a-time fix) with a
41 ms parse and a 108 ms first resolve, and the shell's own temporary timing put `build_page` at 7 866
of 8 225 ms of the whole run. A person on that page waits 6–9 s for the first frame, and the wait is
one phase — scripts — that happens before the window is ever given the document.

## 1. Every path that builds a page, and where scripts run in it

There is one build function, `build_page_with_policy_and_budget`
(`crates/meow-shell/src/lib.rs:518`), and one place in it where JavaScript runs:
`meow_js::start_with_policy_and_name` at `crates/meow-shell/src/lib.rs:626`, whose comment at
`lib.rs:604` states the rule ("the one place JavaScript runs: after parse, before the first paint").
That call collects every classic `<script>` and runs them in document order
(`crates/meow-js/src/lib.rs:4010` `collect`, `lib.rs:4412` `start_with_policy_and_name`), then fires
`DOMContentLoaded` and `load` (`crates/meow-js/src/lib.rs:4483`, `:4485`) — all before the build
returns. Every path that shows a document reaches that call:

| path | build site |
|---|---|
| the first page, built before the window exists | `main.rs:286` `build_page_named` (its body `lib.rs:445` → `lib.rs:455` → the build); its body was fetched by `fetch_page` (`crates/meow-shell/src/nav.rs:348`) synchronously at `main.rs:188`, before the window exists — a restored tab's is fetched off the UI thread |
| a navigation of the active tab — typed, a link, a form, a redirect, a meta refresh, a script's own | `main.rs:739` `show` → `main.rs:842` `make_doc` (which calls `lib.rs:471` `build_page_with_referrer`) → the build |
| a history move (back/forward) | the same `show` → `make_doc`, on the `Page` the navigator kept for that entry |
| a restored tab | the restore path fetches with `fetch_page` and builds a `Page` (`main.rs:1090`-odd), and `main.rs:1156` `open_named` shows it through `make_doc` |
| a background tab (`target=_blank`, middle click) | `main.rs:985` and `main.rs:1294` `open_background`, both through `make_doc` |
| a new tab's start page | `main.rs:1174` `new_tab` → `make_doc` on a generated `Page` |
| the window-free helpers the tests use | `lib.rs:410` `build_page`, `lib.rs:54` `build_document` |

Two consequences worth stating: the window is handed a document that has already run every script, so
the first paint shows the scripted tree; and the refusal swap of the depth guard
(`lib.rs:636`-`646`) also happens inside the build, so a page a script deepens is replaced before the
window sees it.

## 2. Rules and tests that depend on scripts running before the first paint

- **The one-entry-point rule** (`lib.rs:604`, M6/D25): every script, timer and event after load is
  funnelled through `with_js`. The rule itself does not require "before the first paint"; the comment
  and the call site do. Its tests are the five entry points in
  `crates/meow-shell/tests/js_entry_points.rs:45`-`93`.
- **The depth re-measure after scripts** (`lib.rs:636`, F1): the tree is measured again after the
  engine has run and a page past `depth::MAX_DEPTH` is replaced by the refusal page.
  `crates/meow-shell/tests/script_depth.rs:15` (`a_script_built_tree_is_held_to_the_markup_depth_limit`),
  `:27` (`a_timer_built_tree_is_refused_before_the_next_style_pass`), `:41`, `:47`.
- **CSP from a `<meta http-equiv>`** (`lib.rs:606`-`615`, S13): the document's own policy is read from
  the DOM and intersected with the header *before the first script runs*, so a page can only tighten
  what the response set. `crates/meow-shell/tests/csp.rs:461`
  (`a_meta_only_policy_refuses_inline_and_never_fetches_the_external_script`), `:484`, `:505`.
- **Inline style refusal** (`lib.rs:618`, S13): `<style>` and `style=` are refused before the first
  style pass, which is also the first paint's pass.
- **A load-time script's navigation is queued with the page** (`lib.rs:620`-`635`, S11/B2/D203): the
  build installs a temporary `LinkNav` so a script's `location.href` lands somewhere, and `PageDoc`
  hands the queue to the window. `crates/meow-shell/tests/js_events.rs:514`
  (`a_load_time_location_href_reaches_the_page_queue`), `crates/meow-shell/tests/navigation.rs:642`, `:665`.
- **The title is read straight after the build**: `page_label` (`lib.rs:692`) turns the document's
  `<title>` into the tab label at `main.rs:757`, `:986`, `:1157`, `:1295`. Today that title is the
  script's; after a split it would be the markup's unless the label is recomputed.
- **`<noscript>`** (`lib.rs:592`-`594`, D218): the content becomes text before the parse, so script
  timing does not touch it — but the sentence in the comment names "the scripts run" as a step in the
  same breath and would need rewording.
- **`document.readyState`** is hardcoded `"complete"` in the prelude
  (`crates/meow-js/src/prelude.js:1438`). It is already a simplification; a split makes it a lie in
  the other direction (a page that reads it before its scripts ran would be told `complete`).
- **The budgets** start when the engine is made (the script budget and the 5 s page budget in
  `Js::named`), not when scripts run, so moving scripts later spends the same budget from a later
  start and a page could get *more* wall time for its scripts than today.
- **The unload of the page on screen** (`main.rs:751`) happens before the new document is built; with
  the split the old document's engine is dropped before the new one's scripts have run, which is the
  order a browser has too.

## 3. The proposed split

**meow-js.** Split `start_with_policy_and_name` (`meow-js/src/lib.rs:4412`) into two calls that share
one engine:

1. `prepare(doc, base, policy, window_name, referrer, charset, content_type, last_modified) -> Js`:
   creates the runtime, installs the prelude and the natives, scans for inline attribute handlers —
   everything `start_with_policy_and_name` does today *except* `collect` and running the scripts.
   `document.readyState` reads `"loading"`.
2. `Js::run_scripts(&mut self, doc)`: what `collect` + the run loop + `lifecycle("DOMContentLoaded")`
   + `lifecycle("load")` do today, on the same engine.

**meow-shell.** `build_page_with_policy_and_budget` (`lib.rs:518`) calls `prepare` instead of
`start_with_policy_and_name`, keeps the temporary `LinkNav` and the effective policy on the `PageDoc`
(a `PageDoc` field: "scripts not yet run"), and the depth re-measure moves with the scripts. `main.rs`
runs them on the next loop turn — the first `about_to_wait` after the document was swapped in, which is
after the first `RedrawRequested` — through the same `with_js` funnel every other entry point uses.

**What changes for each item in 2.**

- *The one-entry-point rule*: unchanged; `run_scripts` is a new entry point and goes through `with_js`
  like the rest.
- *The depth re-measure*: moves from the end of the build to the end of `run_scripts`. A page a script
  deepens is refused one frame later than today: the first frame can show the deepened tree. The tree
  cap itself is unchanged — `append`/`insertBefore` refuse past `MAX_TREE_DEPTH` as they do now — so
  this is a window of one frame, not a hole.
- *Meta CSP*: must stay in the build, before `prepare` returns (it is read from the DOM, not from
  scripts), so nothing changes. It is the reason `prepare` cannot be made lazy on the policy.
- *Inline style refusal*: unchanged; it is a build step.
- *A load-time script's navigation*: the queue is already carried on the `PageDoc` and delivered when
  the window installs its own; with the split the delivery must happen *before* `run_scripts`, so a
  script's `location.href` finds a real queue. `PageDoc::deliver_pending_navigation` stays the seam.
- *The title → tab label*: `main.rs` must recompute the label after `run_scripts` (one call to
  `page_label` again, and a title the window's title bar already showed is corrected a frame later).
- *`<noscript>`*: unchanged; the comment at `lib.rs:594` is reworded.
- *`readyState`*: becomes `"loading"` before `run_scripts`, `"interactive"` at `DOMContentLoaded` on
  the document, `"complete"` at `load` — the order a browser has, and the prelude stops lying.
- *Budgets*: measured from `prepare`, i.e. the clock starts earlier, not later; the 5 s a page may
  spend in scripts is unchanged and cannot be raised by the split.
- *Unload*: unchanged; the old document still says goodbye before the new one is built.

**What the page sees.** Before its first script: `document.readyState === "loading"`, the parsed tree,
the parsed CSS applied, and no script side effects. Then `DOMContentLoaded` and `load` fire, in that
order, after the last classic script has run — the same order and the same single-turn firing as today,
just later than the first frame. A page that reads `document.body` at the top of a classic script sees
the entire parsed document, as it does now.

## 4. Expected first-frame saving, and the risks

From F014's phase table (`014-load-speed.md`, "Where the time goes"), first frame today costs
fetch + parse and sub-resources + scripts + first resolve; after the split it costs the first four
without the scripts:

| page | fetch ms | parse+subs ms | scripts ms | first resolve ms | first frame now | first frame after | saving |
|---|---|---|---|---|---|---|---|
| bbc.com/news | 221 | 41 | 6 361 | 108 | ≈ 6.73 s | ≈ 0.37 s | **≈ 6.4 s** |
| craigslist.org | 1 662 | 45 | 1 230 | 50 | ≈ 2.99 s | ≈ 1.76 s | ≈ 1.2 s |
| arch-wiki | 1 079 | 45 | 1 284 | 28 | ≈ 2.44 s | ≈ 1.15 s | ≈ 1.3 s |
| lwn | — | — | — | — | unknown | unknown | unknown |

The bbc row is the whole finding: what a person waits for drops by about 6.4 s, from 6.7 s to under
half a second, and matches the 6–9 s F014's author felt. craigslist and arch-wiki gain about a second
each because their time is in the document fetch, not the scripts — their first frame is already close
to their fetch. **lwn is not in F014's phase table** (only F013's 2 271 ms wall), and this design will
not invent a number for it: `crates/meow-shell/examples/load_phases.rs` measures it before anyone quotes
a saving.

The risks, each of which the tasks below must answer with a test:

- **A flash of unscripted content (FOUC).** A page whose CSS is loaded by a script, or whose layout is
  built by one, paints unstyled for one frame. bbc's CSS is in `<link>` tags, so it is styled; a page
  that hides a `<noscript>`-only fallback or depends on a script's class would show it.
- **A script that hides content** (tabs, modals, cookie walls) now paints the content before hiding
  it — a visible flicker where today the hiding happens before the first frame.
- **Layout twice.** The document lays out and paints, then a script changes the tree and the next frame
  lays out again. F014's numbers say the first resolve is 108 ms on bbc and 28–50 ms on the others, so
  a second resolve costs that much again — an order of magnitude less than the script phase it buys
  back, but not zero.
- **The depth refusal arrives a frame late** (item 2), so a hostile page gets one painted frame of a
  tree a script deepened before the refusal replaces it. The cap still holds; the frame leaks nothing
  that was not already capped at append.
- **The tab label is wrong for a frame** if it is not recomputed, and the history entry's title with
  it.
- **A script's navigation is queued later**, so a page that navigates itself during load takes one
  frame longer to do it.

## 5. The tasks, in order, each with its failing test

1. **meow-js: split the engine from the scripts** (`crates/meow-js/src/lib.rs`). `prepare` +
   `Js::run_scripts`; `start_with_policy_and_name` becomes `prepare` followed by `run_scripts`, so no
   caller has to change yet. Failing test, in `crates/meow-js/tests/dom.rs` or a new
   `crates/meow-js/tests/prepared.rs`: a page whose `<script>` writes the title and a `<p id=log>`;
   after `prepare` the title is the markup's and the log is empty, after `run_scripts` both are the
   script's.
2. **meow-shell: build unscripted, run later** (`crates/meow-shell/src/lib.rs`,
   `crates/meow-shell/src/page.rs`). The build calls `prepare`; `PageDoc` gains "scripts are due" and
   `run_scripts`; the depth re-measure moves there. Failing test, in
   `crates/meow-shell/tests/script_depth.rs`: a page whose script deepens the tree is refused when
   `run_scripts` has run, not at build time, and the refusal keeps the base and viewport.
3. **the window runs them on the next turn** (`crates/meow-shell/src/main.rs`). After `show`/the
   startup build, the first `about_to_wait` runs `run_scripts` on every page whose scripts are due,
   before any input is handled. Failing test, in `crates/meow-shell/tests/window_path.rs`: a page with
   a script a loopback server holds for a second paints its first frame before that script's title
   appears, read from the `rendered` / `first frame` lines `main.rs:373` prints.
4. **the label after the scripts** (`crates/meow-shell/src/main.rs`). Recompute the tab label (and the
   history entry it was recorded under) once `run_scripts` has run. Failing test, in
   `crates/meow-shell/tests/tabs_forms.rs`: a script that sets the title becomes the tab's label after
   the first paint.
5. **readyState and the lifecycle** (`crates/meow-js/src/prelude.js`,
   `crates/meow-js/src/lib.rs`). `"loading"` → `"interactive"` → `"complete"` around `run_scripts`.
   Failing test, in `crates/meow-js/tests/events.rs`: a document's own `DOMContentLoaded` listener
   reads `readyState === "interactive"`, a window `load` listener reads `"complete"`, and a script
   before either reads `"loading"`.
6. **measure it** (`crates/meow-shell/examples/load_phases.rs`, docs). Add the first-frame column for
   bbc, craigslist, lwn and arch-wiki and record the run as a finding. Failing test: none — this is
   the measurement F014 lacked for lwn; the check is the recorded table and `--frames 2`'s
   `first frame <ms> ms` line on the same four pages.

Each of 1–5 is under 300 changed lines; 6 is a probe and a document.

## Not covered

- No change to fetching, the six-at-a-time burst cap, script execution order or the budgets. A page
  whose scripts take 6 s still takes 6 s; it just paints before them.
- `async`/`defer` are still not modelled (KNOWN_ISSUES): this design runs classic scripts in document
  order, one turn later.
- No network or paint measurement here: every number is F014's, and the machine was not re-measured
  for this document.
