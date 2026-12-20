# F004: the assembled stack — crates, pin graph, stylo vs lightningcss, the work we would own

Source: T16 Researcher result, copied by the Orchestrator on 2026-12-10 from
`.team/out/16-researcher-own-stack.md` (verbatim; its `STATUS: done` line is dropped). The Blitz
alternative is F003.

SUMMARY:
Assembled-stack facts for F004: every crate in the brief resolves and is recorded below with `cargo info` output, release dates and last-12-month release counts; `stylo` is on crates.io at 0.25.0 (the brief's fallback name `style` is a different, unrelated 0.1.0 placeholder, so never use it). A real resolver run in scratch crates under `ref/` gives the pin graph: html5ever + stylo + taffy + parley + vello coexist with only 5 real duplicate versions, adding lightningcss duplicates `cssparser` (0.37 next to 0.38) and adding wgpu 31 next to vello duplicates the entire wgpu family. stylo is drivable from an html5ever DOM only by implementing 57 required DOM trait methods (no non-Gecko implementation is published outside Blitz), so the own-stack route still leaves the DOM type, the style-tree glue, the text bridge and the paint list to us.

FINDINGS:

Scope and method. Everything below was run on 2026-12-10 in /home/eulfen/meowrust with rustc/cargo 1.99.0. Crate facts come from `cargo info <crate>` (the command R17/CONTRIBUTING.md requires), release dates and per-crate dependency lists from the crates.io API (`https://crates.io/api/v1/crates/<name>/versions` and `.../<name>/<version>/dependencies`), and the pin graph from real `cargo tree -d` runs in four scratch crates under `ref/` (gitignored, no tracked file touched). No engine crate was built — `cargo tree` resolves only.

## 1. Each crate's facts

`cargo info` output, run for every crate the brief names (verbatim, the fields that matter):

    html5ever: version: 0.40.1 / license: MIT OR Apache-2.0 / rust-version: 1.85
    stylo:     version: 0.25.0 / license: MPL-2.0 / rust-version: unknown
    style:     version: 0.1.0  / license: MIT/Apache-2.0 / rust-version: unknown
    lightningcss: version: 1.0.0-alpha.72 / license: MPL-2.0 / rust-version: unknown
    taffy:     version: 0.16.1 / license: MIT / rust-version: 1.85
    parley:    version: 0.14.0 / license: Apache-2.0 OR MIT / rust-version: 1.96
    vello:     version: 0.12.1 / license: Apache-2.0 OR MIT / rust-version: 1.89
    wgpu:      version: 31.0.1 / license: MIT OR Apache-2.0 / rust-version: 1.87.0
    winit:     version: 0.31.0-beta.5 / license: Apache-2.0 / rust-version: 1.88

`cargo info winit@0.30.13` prints `version: 0.30.13 (latest 0.31.0-beta.5)` / `license: Apache-2.0` / `rust-version: 1.70.0`. So `cargo info winit` reports a **beta**, and 0.30.13 (2026-03-02) is the newest stable release. `cargo add winit --dry-run` in a scratch crate prints `Adding winit v0.30.13 to dependencies`: cargo itself will not pick the beta, so this is a display trap in the plan's own check command, not a resolution trap.

The brief's instruction on the style crate: `stylo` **is** on crates.io (0.25.0, the crate the brief was pointing at), so the fallback name is not needed. The published `style` 0.1.0 is a different, unrelated crate: `cargo info style` prints `Will be a lib for processing css styles`, `license: MIT/Apache-2.0`, `rust-version: unknown`, and it has no repository field. Do not use the name `style` in the decision. (The stylo *crate's lib target is* named `style`: ref/stylo/style/Cargo.toml:17 `name = "style"`, package `stylo`.)

Release date and churn, from `https://crates.io/api/v1/crates/<name>/versions` (script counted non-yanked releases in the window 2025-12-10 .. 2026-12-10):

| crate | latest | released | ledger | license | rust-version | pre-1.0? | releases in 12 mo (stable/prerelease) |
|---|---|---|---|---|---|---|---|
| html5ever | 0.40.1 | 2026-09-14 | cargo info | MIT OR Apache-2.0 | 1.85 | yes (0.x) | 6 (6/0) |
| stylo | 0.25.0 | 2026-11-30 | cargo info | MPL-2.0 | unknown | yes (0.x) | 17 (16/1) |
| lightningcss | 1.0.0-alpha.72 | 2026-07-20 | cargo info | MPL-2.0 | unknown | yes (alpha line) | 4 (0/4) |
| taffy | 0.16.1 | 2026-11-30 | cargo info | MIT | 1.85 | yes (0.x) | 15 (12/3) |
| parley | 0.14.0 | 2026-12-02 | cargo info | Apache-2.0 OR MIT | 1.96 | yes (0.x) | 8 (8/0) |
| vello | 0.12.1 | 2026-12-07 | cargo info | Apache-2.0 OR MIT | 1.89 | yes (0.x) | 7 (7/0) |
| wgpu | 31.0.1 | 2026-12-05 | cargo info | MIT OR Apache-2.0 | 1.87.0 | no (31.x) | 11 (11/0) |
| winit | 0.31.0-beta.5 (stable 0.30.13) | 2026-12-08 (0.30.13: 2026-03-02) | cargo info | Apache-2.0 | 1.88 (0.30.13: 1.70.0) | yes (0.x) | 6 (1/5) |
| harfrust (via parley) | 0.16.2 | 2026-11-27 | cargo info | MIT | 1.85 | yes (0.x) | 24 (24/0) |
| fontique (via parley) | 0.14.0 | 2026-12-02 | cargo info | Apache-2.0 OR MIT | 1.96 | yes (0.x) | 8 (8/0) |
| skrifa (via vello) | 0.50.0 | 2026-11-10 | cargo info | MIT OR Apache-2.0 | 1.85 | yes (0.x) | 16 (16/0) |
| selectors (via stylo) | 0.43.0 | 2026-11-11 | cargo info | **MPL-2.0** | unknown | yes (0.x) | 11 (11/0) |
| cssparser (via stylo/taffy) | 0.38.0 | 2026-09-07 | cargo info | **MPL-2.0** | 1.85 | yes (0.x) | 2 (2/0) |
| markup5ever | 0.40.0 | 2026-09-11 | cargo info | MIT OR Apache-2.0 | 1.85 | yes (0.x) | 5 (5/0) |
| fontdb | 0.24.0 | 2026-07-29 | cargo info | MIT | 1.71 | yes (0.x) | 1 (1/0) |

Churn signal the decision needs, stated plainly:
- **stylo is the fastest-moving crate in the set: 17 releases in 12 months**, roughly one per month, and its minor version has no compatibility promise (0.19 -> 0.25 since 2025-12). Every 0.x minor in the stylo family moves `stylo`, `stylo_dom`, `stylo_traits`, `stylo_malloc_size_of`, `stylo_atoms`, `stylo_static_prefs` and `stylo_derive` together.
- **taffy 15, wgpu 11 majors, parley 8, vello 7, harfrust 24** — all superset-of-MSRV churn. wgpu is past 1.0 but uses major bumps as breaking releases (28 -> 31.0.1 in 12 months), so its churn is 0.x-shaped.
- **lightningcss is the quietest: 4 releases, and none since 2026-07-20** (~4.7 months before today). Every published release of it is a `1.0.0-alpha.N` prerelease; there is no stable line to pin. That reads as a stalled project, but see OPEN QUESTIONS — I only checked crates.io, not the repo.
- **winit's newest published version is a beta and its only stable release in 12 months is 0.30.13 (2026-03-02).** The 0.31 line has been in beta since 2025-11-16.

`rust-version` is **undeclared** for stylo and lightningcss in both the published Cargo.toml and the repos I read (searched ref/stylo and the registry copies for a `rust-version` field: absent). stylo's published manifest says `edition = "2024"` (ref/stylo/style/Cargo.toml:7, registry copy line 13), which implies Rust >= 1.85 in practice, and its CI uses `dtolnay/rust-toolchain@stable` (ref/stylo/.github/workflows/main.yml:18,32,44,58,72). lightningcss is `edition = "2021"`.

## 2. The pin graph

I did not guess this. Four scratch crates under `ref/` (gitignored, `[workspace]` empty so they stay out of the repo's workspace), resolved with `cargo tree -d`:

- `ref/pingraph` = html5ever 0.40.1 + markup5ever_rcdom 0.40.1 + encoding_rs 0.8.44 + stylo 0.25.0 + taffy 0.16.1 + parley 0.14.0 + vello 0.12.1 (the own-stack set, no wgpu/winit/lightningcss)
- `ref/pingraph3` = the same + wgpu 31.0.1 + winit 0.30.13
- `ref/pingraph4` = the same + winit 0.30.13
- `ref/pingraph2` = the same + wgpu 31.0.1 + winit 0.30.13 + lightningcss 1.0.0-alpha.72 (everything at once)

Package counts (`cargo tree --prefix none --format '{p}' | sort -u | wc -l`): **pingraph 290**, pingraph3 380, **pingraph2 432**. So the own-stack set is already a ~290-package graph before lightningcss (+52 packages) and before any of the M2-M5 code.

**Answer to the brief's question: adding stylo + taffy + parley + vello next to html5ever does NOT duplicate `cssparser`, `selectors`, `markup5ever` or `web_atoms`.** Verified with `cargo tree -i` in `ref/pingraph`: `cssparser` matches only `cssparser v0.38.0`, `selectors` only `0.43.0`, `markup5ever` only `0.40.0`, `web_atoms` only `0.3.0` (shared by `markup5ever` 0.40.0 and `stylo` 0.25.0 — both ask for `^0.3.0`, so they unify), `harfrust` only `0.16.2`, `fontique` only `0.14.0`, `skrifa` only `0.50.0`. **`fontdb` is absent from the whole tree**: `cargo tree -i fontdb` prints `error: package ID specification 'fontdb' did not match any packages`. The Linebender stack uses `fontique` (its own Collection/SourceCache) as the font database, not `fontdb` — so a plan that assumes fontdb is in the own stack is wrong. stylo's dependency list (`.../crates/stylo/0.25.0/dependencies`) shows no `markup5ever` at all: it is DOM-agnostic by trait, not by depending on a DOM crate.

Real duplicate **versions** in the own-stack set (pingraph), each with its cause:

    hashbrown 0.16.1 (gpu-allocator -> wgpu-hal)  vs  0.17.2 (fontique, indexmap, selectors, stylo, vello_encoding, wgpu)
    miniz_oxide 0.8.9 (png)                       vs  0.9.1 (flate2 -> png)
    rustc-hash 1.1.0 (naga, wgpu-core)            vs  2.1.4 (selectors, stylo, taffy)
    syn 2.0.119                                   vs  3.0.10 (bytemuck_derive, ...)
    synstructure 0.13.2                           vs  0.14.0 (zerofrom/zerovec derive)

`cargo tree -d` also lists these a second time *at the same version*, which is feature-set duplication inside cargo, not two copies of a crate: `arrayvec 0.7.9`, `indexmap 2.14.2`, `naga 30.0.2`, `naga-types 30.0.2`, `num-traits 0.2.19`, `once_cell 1.21.4`, `serde_core 1.0.230`. None of them is a correctness problem for us.

What each extra crate adds, measured by isolate-and-diff (pingraph4 vs pingraph, pingraph3 vs pingraph4, pingraph2 vs pingraph3):

- **lightningcss 1.0.0-alpha.72 (+52 packages) duplicates `cssparser`** — `cssparser v0.37.0` (lightningcss, `^0.37.0`) next to `cssparser v0.38.0` (stylo, `^0.38`; taffy, `^0.38.0`). It also drags its own second copy of `ahash` (0.7.9/0.8.16), `getrandom` (0.2.17/0.4.4), `hashbrown` (0.12.3/0.14.5 on top of the two above), `itertools` (0.10.5/0.14.0), `pastey` (0.1.1/0.2.3), `phf`/`phf_codegen`/`phf_generator`/`phf_shared`/`phf_macros` (0.11.3/0.13.1/0.14.0) and a third `syn` (1.0.109). Note `lightningcss` pins its own derive crate exactly: `lightningcss-derive =1.0.0-alpha.43`.
- **wgpu 31.0.1 next to vello's requirement duplicates the whole wgpu family.** vello 0.12.1's published manifest says `[dependencies.wgpu] version = "30.0.0"` (registry copy of vello-0.12.1/Cargo.toml:105-106), and the crates.io dependencies API agrees (`wgpu ^30.0.0`). With `wgpu = "31.0.1"` also in the manifest, `cargo tree -d` shows **`wgpu 30.0.2` and `wgpu 31.0.1`, `wgpu-core`/`wgpu-hal`/`wgpu-types`/`naga`/`naga-types`/`wgpu-naga-bridge` at both 30.0.2 and 31.0.1**, plus `bit-set` 0.10.0/0.11.1, `bit-vec` 0.9.1/0.10.2, `glow` 0.17.0/0.18.0. **Avoidable:** vello re-exports wgpu (`pub use wgpu;` at vello-0.12.1/src/lib.rs:145) and peniko/kurbo (`:138`, `:140`), so the pin should be vello's, i.e. wgpu 30.0.2 via `vello::wgpu`, and meowrust should not name a wgpu version of its own.
- **winit 0.30.13 adds** `rustix` 0.38.44/1.1.6, `linux-raw-sys` 0.4.15/0.12.1, `thiserror` 1.0.69/2.0.21 (and a second `bitflags 2.13.2` feature context). Unavoidable with winit, independent of the wgpu pin.
- **Good news for M5:** `cargo tree -i raw-window-handle` in both `ref/pingraph4` and `ref/pingraph2` prints exactly one `raw-window-handle v0.6.2`, shared by winit 0.30.13, wgpu 30.0.2 and wgpu 31.0.1. The window-surface seam is version-compatible even in the duplicated-wgpu case.

## 3. The two style options

Both are MPL-2.0. They are not alternatives that do the same thing.

**stylo 0.25.0** is the real browser style engine (Servo's, downstream of mozilla-central; ref/stylo/README.md:11 "a high-performance, browser-grade CSS style engine ... powers Servo and Firefox ... This repo contains Servo's downstream version of Stylo"). Parsing CSS is not the obstacle — driving it is:

- It is generic over the DOM through traits it expects **you** to implement: `pub trait TDocument` (ref/stylo/style/dom.rs:119), `pub trait TNode` (`:153`), `pub trait TElement` (`:409`). In that one file there are 126 trait-level method declarations, **57 of which have no default body** (counted with a search for `^    fn ...;` in style/dom.rs) — `parent_node`, `first_child`, `prev_sibling`, `next_sibling`, `opaque`, `as_element`, `traversal_parent`, `style`, etc. `TNode` requires `NodeInfo` and `PartialEq`; `TDocument` requires `shared_lock() -> &SharedRwLock`.
- The node shape it assumes is Servo's, not markup5ever_rcdom's: opaque node identity (`fn opaque(&self) -> OpaqueNode`), atom-based names (`web_atoms`/`stylo_atoms`), `ServoArc`, `to_shmem` serialization, and a per-node style cell behind `SharedRwLock`.
- Parsing entry point is Servo-typed and 9-argument: `StylesheetContents::from_str(css, url_data: UrlExtraData, origin: Origin, shared_lock: &SharedRwLock, stylesheet_loader: Option<&dyn StylesheetLoader>, error_reporter: Option<&dyn ParseErrorReporter>, quirks_mode: QuirksMode, allow_import_rules: AllowImportRules, sanitization_data: Option<&mut SanitizationData>)` (ref/stylo/style/stylesheets/stylesheet.rs:73-83).
- Driving the computation needs a traversal implementation: `pub fn traverse_dom<E, D>(traversal: &D, token: PreTraverseToken<E>, pool: Option<&rayon::ThreadPool>) -> E where E: TElement, D: DomTraversal<E>` (ref/stylo/style/driver.rs:88-96), or per-element `StyleResolver::resolve_style` (ref/stylo/style/style_resolver.rs:293). `Stylist` (style/stylist.rs:638) owns the stylesheet set and cascade data.
- **No non-Gecko DOM implementation ships in the crate or the repo.** The only `impl ... TNode for` in the whole clone is `impl<'ln> TNode for GeckoNode` (ref/stylo/style/gecko/wrapper.rs:476) — Firefox's, 2207 lines in that file alone, and it is Gecko-bound (Gecko FFI). Servo's own implementation lives in servo's `script` crate, a sibling repo, not here.
- Build-time obstacle: stylo's `build.rs` locates `PYTHON3` or `python3` and **panics if neither exists** (ref/stylo/style/build.rs:19-41), then runs `python3 properties/build.py servo style-crate` to code-generate the CSS properties (build.rs:58-69, called from `fn main` at `:89`). The published crate does ship that tree (registry copy of stylo-0.25.0 has `properties/build.py` and a 5.7 MB source tree). python3 3.13.5 is present on this machine, so the gate can build it — but "`cargo build` needs python3" is a build requirement the plan does not currently record.
- Second build constraint: `links = "servo_style_crate"` (ref/stylo/style/Cargo.toml:14), so **a Cargo graph can contain only one copy of stylo ever** — the standard servo `[patch]` workflow (ref/stylo/README.md:74-80) exists because of this. If any crate we add (or Blitz) depends on a different stylo minor, it is a hard build error, not a duplicate.

**lightningcss 1.0.0-alpha.72** is a CSS parser/transformer/minifier (cargo info description: "A CSS parser, transformer, and minifier"). It never touches a DOM. Its normal deps are `cssparser ^0.37.0`, `parcel_selectors ^0.28.3`, `lightningcss-derive =1.0.0-alpha.43`, `data-encoding`, `cssparser-color`, `const-str`, `pastey`, `bitflags`, `ahash`, `itertools`, `indexmap`, `lazy_static`, `smallvec`, `pathdiff` — with default features it adds `bundler`/`nodejs`/`sourcemap` (rayon, dashmap, parcel_sourcemap, serde), which a browser has no use for and would have to be turned off. It gives typed rule and property values; `parcel_selectors` can match selectors; **cascading, inheritance, computed values and the style tree are ours either way.**

**Which one can be driven from an html5ever-produced DOM?** Both can be *called* with a DOM we already have, but the sentence "drive stylo from an html5ever DOM" hides the work: html5ever's output is an Rc tree with NodeData; stylo wants a type that implements `TElement`/`TNode`/`TDocument` and a `DomTraversal`. That is not a wrapper over `markup5ever_rcdom` — rcdom has no parent links, no opaque node ids, no per-node style cell, and its names are `LocalName` atoms from `markup5ever`, while stylo speaks its own atom crates. So the honest comparison is: **lightningcss gives us M3's parsing half with no DOM contract; stylo gives the whole engine, and buys it with the DOM contract plus the build-time codegen.** If stylo is chosen, the DOM work and the style-tree glue are the same work the Blitz route outsources — see below.

**The one published implementation of the stylo DOM glue is Blitz.** `https://crates.io/api/v1/crates/blitz-dom/0.3.0-beta.7/dependencies` lists (normal deps, engine ones only): `stylo ^0.25.0`, `stylo_dom ^0.25.0`, `stylo_traits ^0.25.0`, `stylo_static_prefs ^0.25.0`, `stylo_taffy =0.3.0-beta.7`, `taffy ^0.16.1`, `parley ^0.14`, `parley_web ^0.1.0`, `cssparser ^0.38.0`, `selectors ^0.43.0`, `markup5ever ^0.40.0`; `blitz-dom` 0.3.0-beta.7 itself is MIT OR Apache-2.0 with `rust-version: 1.96.0`. In other words: Blitz implements exactly the layers listed in section 4, on exactly the versions we would pin, plus its own `stylo_taffy` crate for the computed-style -> taffy-style mapping. T15/F003 is the finding that judges Blitz; this is the fact that says the own-stack route does not avoid writing those layers.

## 4. What we would still write ourselves

Listed as components, with a size signal and what an existing crate already covers.

1. **The DOM type (replacing `markup5ever_rcdom`).** Ours. html5ever gives the parser and a `TreeSink` trait to implement: `pub trait TreeSink` in registry `markup5ever-0.40.0/interface/tree_builder.rs` has **17 required method signatures** (32 `fn` occurrences in the file). The reference implementation is `markup5ever_rcdom`'s single `lib.rs`, **683 lines** including `impl TreeSink for RcDom` at line 360 — that is the floor for a tree sink, before adding parent/sibling links, an element index and the per-node style cell stylo wants. Size: ~500-800 lines for the sink; more once stylo's node contract is layered on. Existing coverage: html5ever (parsing), markup5ever_rcdom (reference, but D5 already records it calls itself "basic, unsupported").
2. **The style-tree glue.** Ours, and it is the largest single item. Two halves: (a) the `TDocument`/`TNode`/`TElement`/`NodeInfo` impls — 57 required methods, section 3; (b) the driver that builds a `Stylist`, adds the parsed stylesheets and runs the traversal/`StyleResolver`, plus the computed-style -> taffy `Style` mapping (Blitz has a crate for this half, `stylo_taffy`; nothing else does). Existing coverage: stylo itself, and nothing else published except Blitz. Size: the closest reference for one of these impls is Gecko's, 2207 lines in ref/stylo/style/gecko/wrapper.rs (Gecko-bound, so a size signal, not an estimate).
3. **The text pipeline.** Mostly covered, with a small glue layer. `parley::FontContext` is `fontique::Collection` + `SourceCache` (registry parley-0.14.0/src/font.rs:11-15) and `FontContext::new()` "discover[s] system fonts if available" (font.rs:19) — **font resolution is fontique's job, not ours**: family lookup (`Collection::family_id`, collection/mod.rs:124), generic families (:145), fallback families (:173), and `Collection::register_fonts` (:217) for fonts we download. Shaping is `parley_engine` -> `harfrust ^0.16.1` (parley_engine 0.14.0 deps). parley's default feature `system` turns on `fontique/system`, which on Linux pulls `yeslogic-fontconfig-sys` (fontique-0.14.0/Cargo.toml:44,59,98) — a system fontconfig 2.15.0 is present here, so it resolves. Ours: the DOM-text -> `RangedBuilder` style-run mapping (`RangedBuilder`/`push_style_run`/`build` -> `Layout`, parley-0.14.0/src/builder.rs:146,285,555), line widths fed back from taffy, and `@font-face`/webfont fetching. Size: a few hundred lines. No glue crate needed for brushes — `parley::style::Brush` has a blanket impl, `impl<T: Clone + PartialEq + Default + Debug> Brush for T {}` (parley-0.14.0/src/style/brush.rs:5-7).
4. **The paint list handed to vello.** Ours. `vello::Scene` *is* the display list (`pub use scene::{DrawGlyphs, Scene}` vello-0.12.1/src/lib.rs:147; `Scene::fill` scene.rs:317, `stroke` :344, `draw_image` :440, `push_layer` :101, `draw_glyphs(&FontData) -> DrawGlyphs` :452 with `.transform()`, `.font_size()`, `.normalized_coords()`, `.brush()`, `.draw(style, glyphs)`). Ours is the walk that turns styled boxes + shaped runs into those calls (backgrounds, borders, rounded/clipped rects, glyph runs, images). **There is no published bridge crate: `cargo info vello_text` prints `error: could not find vello_text in registry`** (tried because the seam is the obvious one). Size: an MVP (rect + text + image) is a few hundred lines; it is also the component that grows with feature count, so treat it as open-ended. Existing coverage: vello (all drawing primitives), peniko/kurbo re-exported by vello (`lib.rs:138,140`) for geometry.
5. **The window and event loop on winit.** Mostly covered. winit 0.30.13 gives window + event loop (Wayland/X11 features are defaults: `+default = [x11, wayland, wayland-dlopen, wayland-csd-adwaita]`), and vello ships the wgpu plumbing: `vello::util::RenderContext` with `new()`, `resize_surface`, `set_present_mode`, `configure_surface`, `adapter` (vello-0.12.1/src/util.rs:16,32,119,130,139,222) plus `RenderSurface` (:228) and `block_on_wgpu` (:256) — note `RenderContext::new()` here is a plain `fn`, not async. Ours: the winit -> wgpu surface/device wiring and the per-frame render call. Size: ~200 lines, and vello's own examples are the template. Existing coverage: good — this is the component the crates actually save us.

Net: of the five components, (1), (2) and (4) are ours with almost no crate help (only Blitz has them today), (3) is ours but small, and (5) is largely already written by vello/winit.

## 5. MSRV and licence of the whole set

**MSRV.** Declared `rust-version` values: html5ever 1.85, taffy 1.85, harfrust 1.85, markup5ever 1.85, skrifa 1.85, cssparser 1.85, fontdb 1.71, winit 0.30.13 1.70.0 (0.31.0-beta.5: 1.88), wgpu 31.0.1 1.87.0, vello 1.89, **parley 1.96, fontique 1.96**, blitz-dom 0.3.0-beta.7 1.96.0. stylo, selectors and lightningcss declare none. So the declared floor of the assembled set is **1.96, set by parley (and its fontique dependency)** (up from the project's current effective 1.88 recorded in DECISIONS.md D9), and the true floor is *unknown at or above that*, because stylo declares no MSRV and is edition 2024. Local toolchain is rustc 1.99.0, above all of them.

**Licence.** Per `cargo info`: html5ever, markup5ever, wgpu, skrifa MIT OR Apache-2.0; taffy, harfrust MIT; parley, vello, fontique Apache-2.0 OR MIT; winit Apache-2.0; fontdb MIT. **MPL-2.0 — a bigger set than just the style engine, and not the whole stylo family:** `stylo` 0.25.0, `stylo_dom` 0.25.0, `stylo_traits` 0.25.0, `stylo_atoms` 0.25.0, `stylo_derive` 0.25.0, `stylo_static_prefs` 0.25.0, `to_shmem` 0.8.0, `to_shmem_derive` 0.3.0, `selectors` 0.43.0, `cssparser` 0.38.0, `lightningcss` 1.0.0-alpha.72. The two stylo-family crates that are **not** MPL: `stylo_malloc_size_of` 0.25.0 and `servo_arc` 0.6.0, both `MIT OR Apache-2.0` (all from `cargo info`, run crate by crate). The stylo repo's manifest agrees (`license = "MPL-2.0"`, ref/stylo/style/Cargo.toml:5), as does the crates.io versions API (`MPL-2.0` on every published version of stylo and lightningcss). Note that the MPL footprint is *bigger than the brief assumed*: `cssparser` is a dependency of stylo and of taffy's optional `parse` feature, so MPL code is in the tree whether or not lightningcss is chosen, and it is 11 crates rather than one.

What MPL-2.0 means for distributing meowrust, read from the licence text (fetched from `https://www.mozilla.org/media/MPL/2.0/index.815ca599c9df.txt`, canonical page `https://www.mozilla.org/en-US/MPL/2.0/`), quoted:
- §1.7: `1.7. "Larger Work" means a work that combines Covered Software with other material, in a separate file or files, that is not Covered Software.`
- §3.3: `You may create and distribute a Larger Work under terms of Your choice, provided that You also comply with the requirements of this License for the Covered Software.`
- §3.1: `All distribution of Covered Software in Source Code Form, including any Modifications that You create or to which You contribute, must be under the terms of this License.`
- §3.2(a): distributing the Covered Software as an executable requires making the Covered Software's Source Code Form available to recipients.

Read plainly: meowrust is a Larger Work (our files are separate files), so **our own files stay MIT/Apache-2.0 and we do not have to relicense the repo**; MPL-2.0 is file-level, not project-level, copyleft. Two obligations follow, and both are cheap: (a) if we ever *patch* an MPL file (a stylo, selectors, cssparser or lightningcss fork, or a `[patch]` with our own edits), those modified files must be published under MPL-2.0; leaving them unmodified keeps it a pure dependency. (b) When we ship a binary, a recipient must be able to get the MPL'd source — the standard `cargo vendor`/source-offer route satisfies it. Nothing here conflicts with MIT/Apache-2.0 dependencies coexisting. This is a reading of the licence text, not legal advice.

One shipping consideration the Architect may want to weigh: because `cssparser`, `selectors`, the `stylo_*` crates and `servo_arc` are all MPL-2.0 and are on the path of *any* stylo-based route, the MPL surface of the own-stack route and of the Blitz route are the same, so the licence is not a tie-breaker between them — it is a fixed cost of using servo's style machinery at all.

## 6. The honest risk line

Opinion, labelled as mine, from the evidence above:

The hardest of these crates to embed is **stylo**, and it is not close. Every other crate in the list has a small, self-contained API you call; stylo has an interface you *become*. The first thing that breaks is not layout or paint — it is the DOM trait impl: you cannot compute a single style until `TElement`/`TNode`/`TDocument` exist (57 required methods) and `ServoArc`/atom/`SharedRwLock`/`OpaqueNode` identity is wired through a DOM that html5ever's sink does not hand you. The second thing that breaks is the build: `properties/build.py` under python3, 5.7 MB of generated-and-checked-in source, `links = "servo_style_crate"` forbidding a second copy, and a 17-releases-a-year minor cadence with no stability promise.

Second-hardest, and easy to underestimate: **the taffy seam.** Nobody publishes a computed-style -> taffy `Style` mapping except Blitz (its `stylo_taffy`), so M4 starts from zero on that conversion, and taffy's own feature list (`flexbox`, `grid`, `block_layout`, `float_layout`, `calc`, `content_size` — from `cargo info taffy`) names no table layout: CSS tables and inline formatting would be ours.

Third: **the wgpu pin**. vello 0.12.1 is welded to wgpu 30 today; a `wgpu = "31"` in our manifest silently doubles the entire wgpu stack. If someone writes wgpu 31 into the manifest because `cargo info wgpu` shows 31.0.1, that is a 100-package mistake that compiles.

What I would test first, if I expected something to break in an interactive window: winit 0.30.13 + wgpu 30.0.2 + vello 0.12.1 on Wayland (Intel Iris Xe) — the versions all agree on `raw-window-handle 0.6.2` (verified above), so I rate this more likely to work than R25's Blitz window test, but I did not build or run it, and Blitz uses the same four crates anyway.

Sources (fetched 2026-12-10):
- `https://crates.io/api/v1/crates/<name>/versions` and `https://crates.io/api/v1/crates/<name>/<version>/dependencies` for html5ever, stylo, style, lightningcss, taffy, parley, parley_engine, vello, wgpu, winit, harfrust, fontique, skrifa, selectors, cssparser, markup5ever, fontdb, stylo_dom, stylo_traits, blitz-dom
- `https://crates.io/crates/stylo/0.25.0`, `https://crates.io/crates/lightningcss/1.0.0-alpha.72`, `https://crates.io/crates/winit/0.30.13`
- `https://github.com/servo/stylo` (cloned to ref/stylo, `git clone --depth 1`)
- `https://www.mozilla.org/media/MPL/2.0/index.815ca599c9df.txt` (MPL 2.0 text; canonical page `https://www.mozilla.org/en-US/MPL/2.0/`)

OPEN QUESTIONS:
- **Which DOM do we want?** stylo requires a Servo-shaped DOM (opaque ids, atoms, style cell, sibling links); lightningcss requires no DOM at all. This single choice decides whether item 2 of section 4 is 200 lines or most of M2. Settled by the Architect picking a route, then by a spike that implements `TreeSink` + `TElement` for one element type.
- **Is lightningcss alive?** Its last release is 2026-07-20 (~4.7 months) and every release is an `1.0.0-alpha.N` prerelease. Settled by `git log` on `https://github.com/parcel-bundler/lightningcss` (network + git are available here; I only used crates.io, so I did not check the repo).
- **stylo's real MSRV.** No `rust-version` field anywhere I read, CI on `stable` only. Settled by building stylo 0.25.0 with an older toolchain, or by asking upstream; M2's build holds the answer.
- **How much of CSS layout does taffy actually cover?** Its feature list names flex, grid, block, float and no tables; I did not read its docs to confirm what "block_layout" includes (inline formatting contexts, absolutely positioned boxes). Settled by reading taffy's docs.rs or by an M4 spike with a real page from bench/pages/medium.html.
- **Does stylo 0.25.0 build at all on this machine with `servo` (no `gecko`)?** Not attempted — the brief forbids building the engine stack, and that build is M2's problem.
- **Does the python3 codegen step make the gate fragile?** It runs on every clean build of stylo; `scripts/gate.sh` would need python3 on PATH. No test exists today that would catch its absence, because stylo is not in the tree yet.

REQUIREMENT CANDIDATES:
1. `cargo info stylo` prints `version: 0.25.0`, and docs/findings/004-own-stack.md records 0.25.0 as the version for the package named `stylo` (not `style`).
2. The workspace `Cargo.toml` names no wgpu version of its own; a wgpu pin, if present, is the one vello requires, and `cargo tree -d` in the workspace prints no two `wgpu` versions.
3. `cargo tree -i fontdb` in the workspace matches no package (font resolution goes through `fontique`).
4. Once parley is a dependency, the workspace declares `rust-version` at 1.96 or higher, and docs/DECISIONS.md names parley as the crate that set the floor.
5. The workspace depends on at most one `cssparser` version, and `cargo tree -i cssparser` prints exactly one line.
6. docs/DECISIONS.md names every MPL-2.0 crate in the chosen stack and states, in one sentence, that modified MPL files must be published under MPL-2.0 while meowrust's own files stay MIT/Apache-2.0.
7. A build of the chosen stack after `scripts/gate.sh` leaves the tree unchanged: no vendored editor of an MPL crate exists in the repository (grep finds no `[patch]` entry pointing at a local modified stylo/lightningcss).
8. If the own-stack route is chosen, docs/DECISIONS.md names the four components of section 4 that meowrust must write (DOM type, style-tree glue, text bridge, paint list) and the crate, if any, that covers each of them.
9. If `winit` is chosen, the pin is `0.30.13` or lower and `cargo tree -i winit` prints exactly one line whose version is not a prerelease.

NOT VERIFIED:
- Whether stylo 0.25.0 compiles on this machine with `--features servo` (never built: the brief forbids it). Its build.rs requiring python3 is read, not exercised.
- stylo's and lightningcss's true MSRV (undeclared in both manifests).
- Whether `cargo tree -d`'s same-version repeats (arrayvec, indexmap, naga, naga-types, num-traits, once_cell, serde_core, bitflags) are exactly feature-set duplication — that is what the output shape implies, but I did not run `cargo tree -e features` to prove each one.
- Whether lightningcss is actively maintained (I checked crates.io only, not the repository's commit history).
- Runtime behaviour of winit 0.30.13 + wgpu 30.0.2 + vello 0.12.1 on Wayland/Intel Iris Xe. Version agreement on raw-window-handle 0.6.2 is verified; a rendered frame is not.
- Whether Blitz's `stylo_taffy`/`blitz-dom` could be used as a library *by* the own-stack route without taking Blitz's whole shell (that is F003's question).
- Exact licence of every transitive crate in the tree (I ran `cargo info` on the named crates, the stylo family, selectors, cssparser, markup5ever, harfrust, fontique, skrifa, fontdb — not on the full 290). A licence audit over `cargo metadata` is still owed before release.
