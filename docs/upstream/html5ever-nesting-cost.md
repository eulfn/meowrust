# html5ever: the tree builder is quadratic in nesting depth (fixed on main, unreleased)

- Project: [servo/html5ever](https://github.com/servo/html5ever) (`html5ever` + `markup5ever_rcdom`)
- Version: `html5ever` 0.40.1 (released 2026-09-14), `markup5ever_rcdom` 0.40.1+unofficial —
  crates.io's newest at the time of writing
- Our decision: D64 (the depth pre-scan that also covers this) and D324 (the dump-side count); recorded in
  `docs/KNOWN_ISSUES.md`
- Status: **fixed upstream in servo/html5ever#811 (merged 2026-11-03), not released; #812 still open**

## Minimal reproduction

```
python3 -c 'print("<div></div>" * 64000)' > /tmp/deep.html        # about 704 KB
cargo run -q -p meow-cli -- dump /tmp/deep.html > /dev/null       # html5ever 0.40.1 via the RC DOM
```

The same input through html5ever directly is the upstream reproduction. A single start tag is enough:
`"<div>".repeat(64_000)` also shows the growth, because the cost is in the per-start-tag scan of the
stack of open elements.

## Expected vs actual

- Expected: time roughly linear in the input, as the tree builder is supposed to be (and as browsers
  behave: they stop nested markup at 512).
- Actual: quadratic in the nesting depth. The upstream report measured **64k nested `<div>` (704 KB) at
  7.5 s**; each start tag runs "has a p element in button scope" over the whole stack of open elements.
  `<span>` does not trigger it, which is why the regression test in our corpus uses it. Other quadratic
  inputs (e.g. the same shape with `<ul><li>`) are tracked separately in #812.

Upstream fix: servo/html5ever#811 adds a nesting limit of 512, as browsers have; with it the 64k case
takes about 135 ms. It was merged 2026-11-03 but is not in a released crate yet, so every consumer of
0.40.1 carries the cost.

## Our workaround

- The window path never hands deep markup to the parser: `crates/meow-shell/src/depth.rs` scans the
  markup first and `build_page` refuses anything deeper than `depth::MAX_DEPTH` (8192) with a generated
  page that names the limit (D64, D74). The scan itself is linear: `cargo test -p meow-shell --test
  depth_scan` scans 1 MiB in about 100 ms.
- `meow dump` (`meow-cli`) counts the markup's open levels on html5ever's own tokenizer and refuses a page
  past the same 8192 before the parse, so the nested-element shape is one linear pass instead of the
  quadratic parse. The count is a markup model: it cannot see levels the tree builder inserts itself (the
  adoption agency, table sections), which `depth.rs`'s module doc records as where a pre-parse count is
  bypassed.
- When the release after 0.40.1 ships, bump `html5ever`/`markup5ever_rcdom`, drop the workaround where it
  is no longer needed, and re-run `deep_nesting_does_not_overflow_the_stack` — trees deeper than 512 are
  then reshaped by the parser.

## Ready-to-file issue

> **Title:** Tree builder is quadratic in nesting depth (`<div>`, `<ul><li>`); nesting limit on main is
> unreleased
>
> **Body:**
>
> On html5ever 0.40.1, parsing 64,000 nested `<div></div>` (about 704 KB) takes about 7.5 s. Each start
> tag scans the stack of open elements ("has a p element in button scope"), so the cost is quadratic in
> depth; `<span>` does not trigger it.
>
> servo/html5ever#811 adds a 512-level nesting limit (as browsers have) and takes the same input to about
> 135 ms. It is merged on main but not in a crates.io release; 0.40.1 (2026-09-14) is still the newest.
> #812 covers the remaining quadratic inputs.
>
> Request: cut a release containing #811, and confirm the depth limit is configurable/observable enough
> for an embedder that wants to refuse the page rather than see it reshaped. We currently refuse markup
> deeper than 8192 levels before the parser on the window path, so the limit on main is compatible with
> that.