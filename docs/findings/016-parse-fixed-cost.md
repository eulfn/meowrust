# F016: the ~18 ms fixed cost in `HtmlDocument::from_html` is the font collection, paid per document

Date: 2026-12-16. Machine: TravelMate P214, Intel i5-1135G7 (4 cores / 8 threads), 732 installed fonts
(`fc-list | wc -l`), Debian 13, rustc 1.99.0, **release** build, `blitz-dom` 0.3.0-beta.7 with `vendor/fontique`
(the vendored fontique fallback-cache fix). Tree: `origin/staging` plus the `--split` flag the measurement needed;
no shipped code was changed for this finding. The laptop was in use during the run (an interactive session), so the fastest-of-five rows are
the meaningful ones and the first-build rows carry the noise.

The bench records `parse/small` at 18.4 ms for an 831-byte page while `meow dump` of the same page is 0.87 ms
for the whole process (`meow-cli` parses with html5ever only and never builds a Blitz document), and
`parse/medium` 23 ms, `parse/large` 67 ms. So most of `parse/small` is not parsing.

## Command

    bash ~/orch/build-lock.sh cargo build -q --locked --release -p meow-shell --example phase_times --features phase-times
    target/release/examples/phase_times bench/pages/small.html  --split
    target/release/examples/phase_times bench/pages/medium.html --split
    target/release/examples/phase_times bench/pages/large.html  --split

`--split` builds, in one process: an empty `""` document (default config) first and five times, the page the
same way, the page through the shell's own `build_page` (which is the only public call that reaches the
private `page_config`), `FontContext::default` five times, and the page with one `FontContext` reused across
all builds. `*_first` is the first build; the other rows are the fastest of five.

## Result (ms)

| page | empty first | empty | page first | page again | shell first | shell again | font_ctx | shared-font first | shared-font |
|---|---|---|---|---|---|---|---|---|---|
| `small.html` (831 B) | 20.14 | 19.33 | 20.02 | **18.66** | 19.29 | 19.73 | 18.78 | 0.18 | **0.04** |
| `medium.html` (103 KB) | 19.14 | 18.71 | 25.75 | **24.27** | 27.02 | 26.39 | 19.86 | 5.60 | **4.85** |
| `large.html` (1.05 MB) | 26.59 | 20.77 | 74.76 | **71.09** | 104.44 | 100.63 | 22.36 | 57.60 | **46.01** |

A first run the same afternoon (same command) read page again/shared-font 20.15/0.05, 23.96/4.21 and
69.01/43.03, so the spread is a few percent. The bench's own `parse/*` rows (18.4 / 23 / 67) match the
`page again` column, which is the same `from_html` the bench times.

## Where the ~18 ms goes

`BaseDocument::new` (`blitz-dom-0.3.0-beta.7/src/document.rs:483-514`) builds a font context for every document
whose config carries none: `fontique::Collection::new(CollectionOptions { system_fonts: true, shared: false })`
(`vendor/fontique/src/collection/mod.rs:266-267`), and `SystemFonts::new()` (`vendor/fontique/src/backend/fontconfig.rs:603-673`)
runs `FcInitLoadConfig` + `FcConfigBuildFonts` — fontconfig builds the font set of every installed font — then walks
every pattern for its family names and sorts the ten generic families through `FcFontSort`. That single
construction is the `font_ctx` row: 18.8 / 19.9 / 22.4 ms. `page_config` (`crates/meow-shell/src/lib.rs:361-381`)
never sets `DocumentConfig.font_ctx`, so each build pays it.

Everything else in `from_html` — stylo's `Stylist::new`, the UA stylesheet parse (one default sheet in this
row; the shell's config adds a second), html5ever, and building the tree — is the `shared-font` row: 0.04 ms
for 831 bytes, 4.85 ms for 103 KB, 46 ms for 1.05 MB. The empty document costs the same as the small page
(18.7 vs 18.66 ms), which is the same statement from the other side: the cost does not scale with bytes.

So of `parse/small`'s ~18.5 ms, ~18.6 is the font collection and ~0.04 is the page; of `parse/large`'s ~71 ms,
~25 is the font collection and ~46 is the page (the fixed part is a little larger on the big page, probably
allocator state, not fonts).

**Could not be split:** inside `from_html` there is no public seam between stylo init, the UA stylesheet
parse and html5ever, so those three are priced together as `shared-font`; blitz-dom's `log-phase-times`
splits `resolve`, not `from_html`. The font scan is priced directly only because `DocumentConfig::font_ctx`
and `FontContext::default` are public, and it is the only piece large enough to matter.

## Per page, per tab, or once

**Per document.** Five consecutive `from_html` calls in one process cost 18.66-20.02 ms each on the small
page (`page again` stays high across the run), and the same call with a reused `FontContext` costs 0.04 ms.
A person pays it on every navigation (`build_page` builds a document per load), on every restored tab
(`main.rs` builds each restored page), and on every `<iframe>` (`GuardedHtmlProvider::parse_html` →
`build_document` → `from_html` with the same `page_config`). It is not once per process, and it is not per
tab either: a tab that navigates twice pays twice. `meow dump` does not pay it at all, which is why it is
0.87 ms.

## Proposed fix (one)

Give `page_config` a `FontContext` and put it in `DocumentConfig.font_ctx`: build it once (a `OnceLock` at
the process level, or one per window when the window starts) and clone it into each config. `BaseDocument::new`
then skips the collection construction and only calls `source_cache.make_shared()`, which is the branch blitz
already supports. Expected saving per navigation, from the table: **~18.6 ms on `small`, ~19.4 ms on
`medium`, ~25 ms on `large`** — 99.8 % / 80 % / 35 % of each page's `from_html`; the first page of a process
or window saves nothing if the context is built lazily with it.

Caveats a decision must weigh: blitz calls `source_cache.make_shared()` but leaves `collection.make_shared()`
commented out (`document.rs:493-494`), so a context shared across document threads keeps a non-shared
`Collection` whose query caches are `&mut self` state — the safe shape is one context per window's thread
(still one per window, so the first navigation still pays it unless it is built at window start), and F009's
"a shared `FontContext` changes nothing" stays true for shaping; this saving is the construction, not shaping.
No cap, budget, cookie or certificate path is involved, and no test is added: the change is in a benchmark
example and a finding, not shipped code.
