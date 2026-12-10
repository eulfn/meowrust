# F009: where `medium.html`'s first resolve goes — one fontconfig match per shaped block

Source: T30 Developer result, copied by the Orchestrator on 2026-12-10 from
`.team/out/30-developer-first-load-probe.md` (verbatim; its `STATUS: done` line is dropped). The Orchestrator
re-ran the committed probe on a quiet machine (513.76/518.11/525.82 ms for `medium.html`, matching the 513 ms
below; the same command read 1.05-1.24 s while the gate's own processes were still winding down) and reproduced the
headline control by deleting `lang="en"` from a copy of the fixture (first resolve 35.6/36.2/38.7 ms). F007 and
F008 cover the spike and the window path; this is the first-load cost R33 asks for and M8 targets.

SUMMARY:
First resolve of `bench/pages/medium.html` on this laptop (i5-1135G7, Iris Xe, 728 fonts) is **513 ms**, of which
**500 ms (97.4 %) is `pconstruct`** (Parley inline-text construction), style 2.9 ms, box layout 8.0 ms: the M1
review's shape reproduced at ~2.7x less wall time. `large.html` is 5,215 ms (pconstruct 5.1 s = 97.8 %), a second
resolve with nothing changed is 0.32 ms and a resize relayout 2.5 ms.
Mechanism measured, not guessed: **one fontconfig `FcFontMatch` per shaped block** (1,910 for `medium.html`) because
a Latin document **with a `lang` attribute** can never cache its fallback in fontique 0.14.0; removing that one
attribute drops the count 1,910 -> 2 and the first resolve 513 ms -> 36 ms.
A shared/pre-built `FontContext` changes nothing (506.7/500.8 ms vs 511.7 ms) — the fix is upstream in
fontique/parley, not in `meow-shell`.

FILES CHANGED:
- crates/meow-shell/Cargo.toml — new opt-in feature `phase-times = ["blitz-dom/log-phase-times"]`, off by default
  so the shipped binary is unchanged.
- crates/meow-shell/examples/phase_times.rs — new probe: `phase_times <page> [WxH]`; times `parse` (`from_html`)
  and the first/second/resize resolves through the window's own calls, timeout-free, exit 0/1/2 as `meow`.
- docs/PROGRESS.md — new section `## M2 first-load measurement (T30, 2026-12-10)` (command, phase table, dominant
  phase, cheap-fix verdict).

VERIFIED:

**1. The committed command (what T24 should drive)**
`cargo run -p meow-shell --release --example phase_times --features phase-times -- bench/pages/medium.html`
builds and runs (exit 0). It times `parse` itself and lets blitz-dom print the split; one resolve prints one line:

    page: bench/pages/medium.html
    bytes: 102663
    viewport: 1200x800
    parse_ms: 23.90
    # first resolve
    Resolve(1): 513ms (style: 2.9ms, damage: 149us, construct: 1.5ms, pconstruct: 500ms, layout: 8.0ms, transform: 194us, paint_tree: 148us, c_damage: 121us, subdocs: 654ns)
    first_resolve_ms: 513.03
    # second resolve, nothing changed
    Resolve(1): 317us (style: 3.3us, damage: 365ns, construct: 41us, pconstruct: 427ns, layout: 271us, transform: 105ns, paint_tree: 58ns, c_damage: 147ns, subdocs: 290ns)
    second_resolve_ms: 0.32
    # resize relayout, 1200x800 -> 600x800
    Resolve(1): 2.5ms (style: 8.8us, damage: 105ns, construct: 66us, pconstruct: 85ns, layout: 2.4ms, transform: 177ns, paint_tree: 135ns, c_damage: 152ns, subdocs: 625ns)
    resize_resolve_ms: 2.50

The example prints a `# first resolve` / `# second resolve, nothing changed` / `# resize relayout, WxH -> WxH`
marker immediately *before* each resolve, so a `Resolve(1):` line always follows the marker it belongs to (all
three lines carry id 1 — same document). **T24 must parse the units**: `debug_timer` prints `ns`/`us`/`ms`/`s`
(`debug_timer-0.1.3/src/lib.rs`). R31's four stages map to: `parse` = the example's `parse_ms`;
`style` / `text` / `layout` = `style` / `pconstruct` / `layout` in the `Resolve(N):` line. Without
`--features phase-times` the example still runs and prints the totals, and says so on stderr.

**2. Phase numbers, minimum of 3 runs each, this machine (i5-1135G7, 8 threads, 728 fonts via `fc-list | wc -l`,
Iris Xe/TigerLake, rustc 1.99.0), viewport 1200x800, release, D18's features**

| page | parse (ms) | first resolve (ms) | style (ms) | **pconstruct / text (ms)** | layout (ms) | 2nd resolve (ms) | resize relayout (ms) |
|---|---|---|---|---|---|---|---|
| `bench/pages/medium.html` (102,663 B) | 23.47 | 513.03 | 2.9 | **500 (97.4 %)** | 8.0 | 0.32 | 2.50 |
| `bench/pages/large.html` (1,049,185 B) | 64.49 | 5,215.54 | 29 | **5,100 (97.8 %)** | 86 | 6.17 | 30.48 |
| `bench/pages/small.html` (831 B) | 18.64 | 4.17 | 0.24 | **3.8 (91 %)** | 0.09 | 0.01 | 0.05 |

Raw `Resolve(1):` lines for the minimum runs (fields quoted verbatim, truncated after `layout`):

    medium  Resolve(1): 513ms (style: 2.9ms, damage: 149us, construct: 1.5ms, pconstruct: 500ms, layout: 8.0ms, ...)
    large   Resolve(1): 5.2s (style: 29ms, damage: 2.3ms, construct: 20ms, pconstruct: 5.1s, layout: 86ms, ...)
    small   Resolve(1): 4.2ms (style: 256us, damage: 1.3us, construct: 23us, pconstruct: 3.8ms, layout: 96us, ...)

Command: `for i in 1 2 3; do ./target/release/examples/phase_times bench/pages/<page>.html; done` (exit 0 each).
**The dominant phase is text construction.** This laptop reproduces the review's shape (their 1.35-1.41 s and
~14.0 s are ~2.6-2.7x these, matching their stated "~2.7x slower" machine), and it is `pconstruct` — not style,
not box layout. Interaction is cheap: 0.32 ms no-op, 2.5 ms resize on `medium.html`.

**3. Why fontique hits fontconfig — measured**
`gdb` breakpoint counts on the release probe (8 `gdb` samples was the review's method; this is a count, breakpoints
on `FcFontMatch`/`FcFontSort`, `-batch` script in my scratch dir):

    small.html   COUNTS FcFontMatch=11   FcFontSort=9  FcConfigSubstitute=20
    medium.html  COUNTS FcFontMatch=1910 FcFontSort=9  FcConfigSubstitute=1919
    large.html   COUNTS FcFontMatch=19370 FcFontSort=9 FcConfigSubstitute=19379

`large.html` under gdb ran 24.8 s of wall time (vs 5.2 s native) — that is the count's cost, not a measurement.
The count is **one per inline-layout construction (a block whose text is shaped), plus one once-off Han lookup**,
not one per text node or per text segment. Controlled synthetic pages (in my scratch dir, `<html lang="en">`
unless stated), each a single probe run under gdb:

    LA_10p         10 x <p>            FcFontMatch=11   (10 blocks + 1)
    LB_1p_10span   1 <p>, 10 <span>    FcFontMatch=2    (1 block  + 1: a block with 10 text nodes is still one)
    LC_1p_1text    1 <p>, one text     FcFontMatch=2
    LD_10td        10 x <td>           FcFontMatch=11
    LE_1p          1 <p>               FcFontMatch=2
    G1_caption     <caption> only      FcFontMatch=0    (a table caption is not shaped)
    G2_td/G3_h1/G4_th  one cell/heading  FcFontMatch=2
    A_10p          10 x <p>, **no lang**  FcFontMatch=2
    segments.html  3 <p>/5 text nodes, no lang  FcFontMatch=2
    medium.html with `lang="en"` deleted   FcFontMatch=2

For `medium.html`: 1,909 body text nodes, each fixture block holding exactly one (159 `h2` + 159 `p` + 318 `th` +
1,272 `td` + 1 `h1`; per-parent counts from Python's `html.parser`), so 1,909 shaped blocks + 1 = 1,910. Same for
`large.html`: 19,369 + 1 = 19,370. `small.html`: 10 blocks (h1, 2 `th`, 6 `td`, 1 `p`; the `<caption>` does not
count, G1) + 1 = 11.

**4. The mechanism in the sources (read in `~/.cargo/registry/src/index.crates.io-*/`)**
- parley 0.14.0 `src/shape/mod.rs:64` makes a fresh `fcx.collection.query(...)` per `shape_text` call (one per
  inline-layout build, `src/builder.rs:669`), and `FontSelector::begin_segment` (`:266-276`) calls
  `query.set_fallbacks(FallbackKey::new(segment.script, options.language.as_ref()))` per segment.
- fontique 0.14.0 `src/collection/query.rs:96-115`: `Query::set_fallbacks` only re-queries when the key changed,
  and after the real key it **appends the Han fallback families** (the `HACK` at `:105-112`) — and `Inner`'s
  `FallbackCache` (`src/collection/mod.rs:650-669`) is a **single** `<script, language>` slot, so it is left
  pointing at Hani. Every following block therefore takes the `script != Some(script)` branch in
  `Inner::fallback_families` (`:442-468`) and re-consults `self.data.fallbacks`.
- The map can never answer for this document: `FallbackKey::new` -> `canonical_locale`
  (`src/fallback.rs:200-288`) lists only Arab/Beng/Deva/Ethi/Hani/Hebr/Tibt, so for **any other script with a
  locale present** it returns `None` -> `is_tracked = false` -> `FallbackMap::set_or_append` (`:62-106`,
  `is_tracked()` guard at `:70`) **refuses to store it**. `FallbackMap::get` (`:21-34`) then misses, and
  `Inner::fallback_families` falls through to `SystemFonts::fallback` -> `config.font_match` ->
  `FcFontMatch` (`src/backend/fontconfig.rs:741-768`, breakpoint line `:507`). With **no** locale,
  `canonical_locale` returns `Some((true, None))` at `:200-203`, the key is tracked, stored, and cached — hence
  the 2-vs-11 control above, and the 1,910-vs-2 result on the real fixture.
- blitz-dom 0.3.0-beta.7 builds **one** `FontContext` per document and shares it (`src/document.rs:490-514`,
  `font_ctx: Arc<Mutex<FontContext>>` at `:318`); `build_inline_layout_into` passes that shared context down
  (`src/layout/inline/build.rs:27-35`, `resolve.rs:385-435`). So the fallback state itself is per document;
  nothing here is per-segment allocation of collections.

**5. The per-call cost scales with installed fonts**
Same 1,910 calls, different font count: `FONTCONFIG_FILE` pointed at a minimal config exposing
`/usr/share/fonts/truetype/dejavu` (`fc-list | wc -l` = 22 instead of 728):

    medium.html, 728 fonts:  Resolve(1): 499ms (… pconstruct: 486ms …)   first_resolve_ms: 498.96
    medium.html,  22 fonts:  Resolve(1):  46ms (… pconstruct:  32ms …)   first_resolve_ms: 46.23
    medium.html,  22 fonts:  Resolve(1):  41ms (… pconstruct:  28ms …)   first_resolve_ms: 41.29
    FcFontMatch count unchanged at 1,910

So the *number* of fontconfig queries is a property of the document, and the *cost* of each is a property of the
font installation: ~0.26 ms per call at 728 fonts, ~0.016 ms at 22.

**6. The cheap fix: tried and ruled out**
Linked `DocumentConfig.font_ctx` with one `FontContext` whose `collection`/`source_cache` were `make_shared()`,
warmed on one throwaway document, then reused for two more (temporary example, since deleted):

    warm_first_ms: 503.54   shared_first_ms: 506.67   shared_again_first_ms: 500.84   fresh_first_ms: 511.68

All within ~2 % noise — sharing a font context does not change the number. It cannot: the uncacheable fallback
is per (script, locale) and recurs per shaped block whether the collection is shared or not, and even the public
`Collection::set_fallbacks` cannot store an untracked Latin+`lang` key (`FallbackMap::set_or_append` returns
`false`, `src/fallback.rs:103-105`). **The fix is upstream**, and should be recorded as an upstream fontique item:
(i) store a fallback for a script+locale even when `canonical_locale` does not list it (or key the fallback map on
script+locale generally), and (ii) stop `Query::set_fallbacks` from leaving the one-slot `FallbackCache` pointing
at the appended Han families (or make the cache a real map). No vendored code was patched and no dependency added.

**7. Checks**
- `scripts/gate.sh` -> `FMT ok` / `CLIPPY ok` / `TEST ok 75/75` / **`GATE ok tests=75/75 perf=skipped`**, exit 0.
- `cargo build --workspace` -> exit 0.
- `cargo fmt -p meow-shell --check` -> exit 0 (fmt of the new example/Cargo.toml).
- `cargo clippy -q -p meow-shell --all-targets -- -D warnings` -> exit 0.
- `cargo test -q -p meow-shell --example phase_times` -> `5 passed; 0 failed` (the example's unit tests; note the
  gate's `cargo test --workspace` builds examples but does not run their tests, so the gate count is unchanged).
- Bad inputs on the release example: no args -> usage, exit 2; missing file -> `phase_times: failed to read
  …: No such file or directory (os error 2)`, exit 1; `bogus`/extra argument -> usage, exit 2.
- Default build unchanged: `target/debug/examples/phase_times` (built by the gate with default features) prints
  no `Resolve(N):` line and writes the "built without `--features phase-times`" note to stderr, exit 0.
- `Cargo.lock` and the workspace `Cargo.toml` are **unmodified** (`git status` lists only `Cargo.toml`,
  `examples/`, `docs/PROGRESS.md` under `crates/meow-shell/`), because `log-phase-times` only flips
  `debug_timer/enable` on `blitz-dom`, whose packages are already in the lock.

NOT VERIFIED:
- `perf` is not permitted here and `ltrace`/`valgrind` are not installed; the `FcFontMatch` counts come from `gdb`
  breakpoints (one probe run each), not from a profiler. What would settle it further: the same count from a
  sampler.
- The reviewer's 1327-font machine was not available, so "cost per `FcFontMatch` grows with the font count" is
  supported only by the 728-vs-22 comparison above (16x cheaper at 33x fewer fonts), not by a font-count sweep.
  Settling it would need `FONTCONFIG_FILE` configs exposing a few intermediate font counts.
- Only 3 runs per page here (the brief's minimum); the 2nd-resolve and resize numbers on `large.html` (6.17 ms,
  30.48 ms) are single-digit-millisecond and run-to-run noisier than the first resolve.
- No debug/release comparison: all numbers above are the release build (as F007 and the review used); the debug
  build was only used to show the feature-off output path.
- No `--perf` gate run (wall time is out of the gate by R10), and I did not touch `scripts/`, so T24 still has to
  wire the probe in.

BLOCKERS:
1. **Wording correction for ARCHITECTURE/T30/M8.** The review says font-fallback matching happens "per text
   segment". Measured, it is one fontconfig query **per shaped block (inline-layout construction)**, not per text
   node and not per style segment: `LB_1p_10span` (10 spans in one paragraph) costs the same one call as a
   one-word paragraph. If F009/ARCHITECTURE keep "per segment", the M8 estimate is off by the text-nodes-per-block
   factor. ARCHITECTURE.md is yours, so I left it alone.
2. **T24's build cost.** `--features phase-times` changes `blitz-dom`'s feature set, so the bench's release build
   compiles `blitz-dom` (and its dependents) a second time in a separate artifact from the shipped binary: the
   first release build of `target/release/examples/phase_times --features phase-times` here took **2m40s**
   (cargo: `Finished 'release' profile in 2m 40s`; whole release graph, wgpu/vello included). If T24
   prefers one artifact, it could instead make the probe a small bin target that always enables the feature — say
   which you want and I can do it in a follow-up; R31's four stages are available either way from the command above.
3. **Upstream item.** The fix is in fontique/parley (points (i)/(ii) above). It needs a DECISIONS/finding entry and
   a docs/KNOWN_ISSUES.md line, both of which are outside my rights — the Orchestrator should record it.
4. `docs/findings/` is outside my rights, so this section is only in `docs/PROGRESS.md` as instructed; copy the
   detail above into `docs/findings/009-first-load.md` and index it as F009.

## Cause and fix (L2/L3, 2026-12-10)

Cause, from the fontique 0.14.0 source: `canonical_locale` (`src/fallback.rs:214`) tracks only a few scripts, so a Latin or Common
run with `lang="en"` has an untracked `FallbackKey` (`is_tracked == false`, locale dropped). `FallbackMap::set_or_append`
(`fallback.rs:78`) refuses to store it, so `Inner::fallback_families` (`src/collection/mod.rs:447`) goes to
`SystemFonts::fallback` (`backend/fontconfig.rs:741`, `FcFontMatch`) and keeps only the one-entry `fallback_cache`
(`mod.rs:651`), which is reset each time the script changes (Latin letters alternate with Common spaces and punctuation).
Without `lang` the key is the script's tracked default and lands in the map, so one match per script. The script-alternation
part is inferred from the code and the counts above, not traced.
Fix: normalise an untracked key to `FallbackKey::new(script, None)` in `fallback_families` (6 lines; D26, `vendor/fontique`).
Before/after on the i5-4300U, `medium.html`, release `phase_times`: first resolve 1381 ms -> 67 and 76 ms. The `FcFontMatch`
count was not re-measured there (no gdb); the 1,910 above is from the original probe. Guard: `fallback_key_tests` in the vendored
crate fails without the fix and runs in `scripts/gate.sh`.
