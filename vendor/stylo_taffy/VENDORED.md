# Vendored stylo_taffy

- Origin: crates.io `stylo_taffy` 0.3.0-beta.7, source copied from the registry tarball on 2026-12-21;
  `.cargo-ok`, `.cargo_vcs_info.json` and `Cargo.lock` dropped. Licence unchanged (MIT OR Apache-2.0 OR MPL-2.0,
  per its `Cargo.toml`).
- Used through `[patch.crates-io] stylo_taffy = { path = "vendor/stylo_taffy" }` in the root `Cargo.toml`.
- Why: a computed length far outside what layout holds stops a debug build in a third-party debug
  assert: `padding:1e308px` trips parley 0.14.0's line-break assert, and a grid or absolute page with a
  huge offset or a `1000000%` margin trips taffy 0.16.1's `ScrollableOverflow` assert. A release build
  lays out garbage for the same pages. Every such value crosses into layout here, in the
  stylo-to-taffy conversion.
- The change, all in `src/convert.rs` except one call in `src/wrapper.rs`: one shared clamp,
  `layout_px` (lengths to +/-2^25 px, NaN to 0) and `layout_fraction` (percentages to +/-1,000,000%).
  Module-local `length` and `percent` wrappers shadow `taffy::style_helpers::{length, percent}` from
  the glob import, so every length and percentage the conversion builds is clamped, including
  borders. The `fit-content()` argument, a resolved `calc()` (and the basis it resolves against) and
  the padding a percent basis resolves in `wrapper.rs` go through the same clamp. blitz-dom uses
  `layout_px` for the widths it hands parley's line breaker (`vendor/blitz-dom/VENDORED.md`).
- Verify: `huge_padding_text` and `huge_offsets_grid` in `crates/meow-corpus/tests/corpus.rs`, which fail
  in a debug build without the change.

Nothing else upstream changed.
