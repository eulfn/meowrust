# F010: where first load goes after the fontique fix — the M8 starting measurement

Date: 2026-12-10. Machine: Intel i5-4300U (2 cores / 4 threads, 1.9 GHz), 1,327 installed fonts (`fc-list | wc -l`), rustc 1.99.0,
**release** build, nothing else running (`pgrep cargo rustc` empty), viewport 1200x800 (the probe's default). Tree: `origin/main`
with `vendor/fontique` (D26) in place, no source changes made for this finding.

Command (the script is `bench/m8_phase_medians.py`; it only runs the existing probe):

    cargo build --release -p meow-shell --example phase_times --features phase-times     # 6m33s cold here
    python3 bench/m8_phase_medians.py 5

Each number is the **median of 5 runs** of `phase_times bench/pages/<page>.html`. The phase columns are blitz-dom's own
`Resolve(1)` line of the first resolve; `parse` is the probe's `from_html` time; "load" below is `parse + first resolve`.

## Result

All times in ms.

| page | parse | first resolve | style | construct | **pconstruct** (text) | **layout** | paint_tree | 2nd resolve | resize relayout |
|---|---|---|---|---|---|---|---|---|---|
| `small.html` (831 B) | 47.1 | 4.6 | 0.34 | 0.03 | **4.0** | 0.15 | 0.01 | 0.02 | 0.07 |
| `medium.html` (103 KB) | 54.2 | 66.3 | 5.3 | 3.1 | **42.0** | **15.0** | 0.5 | 0.7 | 5.2 |
| `large.html` (1.05 MB) | 129.7 | 638.1 | 55.0 | 32.0 | **367.0** | **159.0** | 6.1 | 10.0 | 57.2 |

First-resolve runs, to show the spread (ms): small 4.63 4.99 4.42 5.09 4.20; medium 73.43 63.17 66.31 69.86 63.25;
large 641.5 638.05 632.46 633.98 678.21. The phase columns add up to the first resolve within 1 % (small 4.5, medium 67.0, large 632.8).

Share of the load (`parse + first resolve`: small 51.7 ms, medium 120.5 ms, large 767.7 ms):

| phase | small | medium | large |
|---|---|---|---|
| parse (document setup + HTML) | 91 % | 45 % | 17 % |
| text construction (`pconstruct`) | 8 % | 35 % | 48 % |
| layout | 0.3 % | 12 % | 21 % |
| style | 0.7 % | 4 % | 7 % |
| construct (box tree) | 0.1 % | 3 % | 4 % |
| paint_tree | 0.0 % | 0.4 % | 0.8 % |

Against before the fix, same laptop: `medium.html` first resolve 1,381 ms (L2, 2026-12-10) -> 66 ms; `large.html` 14.0 s (the M1
review's measurement on this i5-4300U) -> 638 ms. About 21x on both.

**Paint is not measured here.** `paint_tree` above is blitz-dom's paint-tree preparation, not rasterization; drawing a frame needs a
wgpu adapter and this laptop has none usable (llvmpipe only, BUILD.md), so a real per-frame time must come from a machine with a GPU
(`meow-shell --frames N` there). Interaction after load is cheap by these numbers: a second resolve is 0.02 / 0.7 / 10 ms, a resize
relayout 0.07 / 5.2 / 57 ms.

## The top three cost centres

Ranked by milliseconds summed over the three pages (text construction 413, document setup + parse 231, layout 174; style is 60,
box construction 35, paint_tree 7).

### 1. Text construction (`pconstruct`): 4.0 / 42.0 / 367.0 ms, 58 % of the large page's first resolve

Parley builds one inline layout per shaped block (F009: 1,910 blocks in `medium.html`, 19,370 in `large.html`), so the cost is about
**22 µs per block on medium and 19 µs on large**, i.e. it grows linearly with the number of text blocks. The fontconfig matching that
used to dominate it is gone (D26); what remains is shaping and layout building. Not profiled further: neither `perf` nor `gdb` is
installed here, so this finding does not say whether shaping or the builder dominates.
Proposed fixes, in the order I would try them:
- **Profile first** on a machine that has `perf` or `samply` (one run of `phase_times large.html`), to split shaping from layout
  building. Without that, any fix below is a guess.
- **Viewport-first text construction**: build inline layouts only for blocks near the viewport and the rest on demand. A first
  screen of `large.html` is a few dozen of its 19,370 blocks, so this is the only option here that can cut the cost by an order of
  magnitude. It needs a change inside blitz-dom's `resolve_deferred_tasks`, so it is a vendored-patch or upstream job, and it
  interacts with find-in-page and layout height (an unbuilt block has no height). Spike before committing to it.
- **Parallel construction** across blocks: at most about 2x on this 2-core laptop, and it needs one Parley context per thread.
- A shaping cache for repeated (text, style) pairs would help the generated bench pages a lot and real pages little; do not tune
  for the fixtures.

### 2. Document setup and parse: 47.1 / 54.2 / 129.7 ms, of which about 40 ms is a fixed font-system cost per document

The 831-byte page takes 47 ms to parse, so the HTML is not the cost. Experiment (same binary, `small.html`, 5 runs each):
`parse_ms` is 44.9-53.9 with this machine's 1,327 fonts and **7.1-9.6 with a fontconfig file listing one font** (the first of those
runs, 31 ms, rebuilt fontconfig's cache; `first_resolve_ms` also falls from 4.6 to 1.25). So building a document enumerates the
system fonts (fontique's collection is created with `DocumentConfig::default()`), and the price scales with installed fonts.
The rest of `parse` is real HTML work: `large.html` 129.7 - 40 = about 90 ms for 1 MB, about 11 MB/s.
That fixed cost is paid **on every document built**: each navigation, each new tab, and, by reading `swap_doc` (`main.rs`), the
empty stand-in document built on every tab switch (`build_document("", "", None)`), which is not measured here.
Proposed fix: create one `FontContext` for the process and hand it to every document through `DocumentConfig.font_ctx` in
`build_page` and the stand-in (the field exists; `meow-conformance` already sets it). Expected saving: about 40 ms per document on
this machine, 45 ms of the 120 ms `medium` load; a one-time scan of the same size remains at startup. F009 found a shared context
did not help the first resolve; it never measured `parse`, which is where it helps. Smallest first step and easy to verify.

### 3. Layout (taffy): 0.15 / 15.0 / 159.0 ms, 25 % of the large page's first resolve (style adds 55 ms, box construction 32 ms)

Layout is 12 % of the medium load and 21 % of the large one, and it is linear in page size (earlier scale pages, F007). There is no
cheap in-tree fix: incremental layout is already on (a resize relayout is 5 ms medium / 57 ms large), and the M1 review found parallel
style saves about half of style, i.e. under 30 ms here. Options: the same viewport-first idea (skip layout of subtrees far below the
fold, upstream `content-visibility` style), or leave it: only pages of `large.html`'s size feel it.
Recommendation: do 2, then profile for 1; leave 3 until a realistic page shows it.

## What this does not say

- One machine, one build, 5 runs; spread within a page is under 10 % except one large run (678 ms).
- The per-block costs divide this run's `pconstruct` by F009's block counts; they were not re-counted here.
- Peak memory was not measured (the existing `scripts/bench.sh --save` does that).
- No real frame was drawn, so there is no GPU or rasterization number.
