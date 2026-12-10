# Blitz: deeply nested markup overflows the stack (and is very slow) in parse, style and layout

- Project: [dioxuslabs/blitz](https://github.com/dioxuslabs/blitz) — `blitz-dom` / `blitz-html` /
  `blitz-shell`, with `stylo` 0.25.0, `taffy` 0.16.1 and `parley` 0.14.0
- Version: `blitz-dom` 0.3.0-beta.7, `blitz-html` 0.3.0-beta.7 (crates.io)
- Our decision: D64, D74; the measured history is in `docs/KNOWN_ISSUES.md` under "Deeply nested markup"
- Status: **open upstream; we refuse such pages before the parser**

## Minimal reproduction

The committed probe (`crates/meow-shell/tests/deep_pages.rs`) builds the window path's work on a thread
with the window's own 256 MiB stack. With our depth cap bypassed, the same code is the upstream
reproduction:

```rust
// 20 000 nested <div>: about 100 KB of HTML
let html = "<div>".repeat(20_000);
std::thread::Builder::new()
    .stack_size(256 << 20)
    .spawn(move || {
        let mut doc = blitz_html::HtmlDocument::from_html(&html, config()).into_inner();
        let mut viewport = doc.viewport().clone();
        viewport.window_size = (800, 600);
        doc.set_viewport(viewport);
        doc.resolve_at_time_origin();
        doc.resolve_at_frame_time();
    })
    .unwrap()
    .join()
    .unwrap();
```

`cargo test -p meow-shell --test deep_pages` runs exactly this shape; before our cap it aborted the test
process (`thread '<unknown>' has overflowed its stack`, SIGABRT). `config()` is the `DocumentConfig`
with `html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider))`, as in the test.

## Expected vs actual

- Expected: a browser-shaped depth limit (browsers stop nested markup at 512) or an iterative resolve;
  a document that builds, styles and lays out without aborting the process.
- Actual, on a debug build with a 256 MiB stack (measured by the S10 review and re-run in D64):
  - 20 000 nested `<div>` (~100 KB) → stack overflow, SIGABRT.
  - 12 000 nested `<div>` → completes, but takes about 108 s.
  - On Rust's default 8 MiB stack the abort arrives at roughly 450 levels.
- The recursion is per level and lives in Blitz, Stylo, Taffy and Parley, not in our code, so a larger
  stack only buys a constant factor; the cost is also superlinear in the depth.

## Our workaround

1. `crates/meow-shell/src/depth.rs` scans the markup before the parser sees it and `build_page` replaces
   a page whose upper-bound depth exceeds `MAX_DEPTH` (8192) with a flat page that names the limit. 8192
   sits between the two measured points; the corpus's 5 000-level guards are unchanged.
2. The window's worker thread runs on a 256 MiB stack (`main.rs`, `STACK`) instead of 8 MiB, which moves
   the abort from ~450 levels to the tens of thousands and keeps legitimate pages safe.
3. Tests: `crates/meow-shell/tests/deep_pages.rs` (the 20 000-deep page is refused, not aborted) and
   `crates/meow-shell/tests/depth_scan.rs` (the scan models the parser's stack of open elements, D74).

Still open on our side: a page whose *script* builds a deep DOM (`innerHTML`/`createElement` in a loop) is
not capped; `crates/meow-corpus/tests/js_corpus.rs::j5_2000_deep_js_nesting_does_not_crash` stays
`#[ignore]`d.

## Ready-to-file issue

> **Title:** Deeply nested markup aborts the process with a stack overflow, and nested inputs are
> superlinear in build/style/layout
>
> **Body:**
>
> On blitz-dom/blitz-html 0.3.0-beta.7, parsing, styling and laying out a deeply nested document recurses
> per level and overflows the stack. On a 256 MiB thread (a debug build), 20 000 nested `<div>` — about
> 100 KB of HTML — end in `has overflowed its stack` / SIGABRT; 12 000 complete but take about 108 s. On
> an 8 MiB stack the abort comes at roughly 450 levels.
>
> Reproduction: build `"<div>".repeat(20_000)` with `HtmlDocument::from_html` (with the `HtmlProvider`
> parser), set an 800x600 viewport, then `resolve_at_time_origin()` and `resolve_at_frame_time()` on a
> 256 MiB thread.
>
> Request: a depth limit in the tree builder (browsers cap nested markup at 512), or a resolve path that
> does not recurse per level, so a hostile page cannot abort the process. A per-call time bound would help
> too: the superlinear cost at 12 000 levels is the same class of problem.
>
> We currently refuse markup deeper than 8192 levels before the parser runs, and run the window on a
> 256 MiB stack, which is a workaround rather than a fix.