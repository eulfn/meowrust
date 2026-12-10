# fontique: a `lang`-tagged Latin run never caches its font fallback

- Project: `fontique` (part of [linebender/parley](https://github.com/linebender/parley), `fontique/`)
- Version: 0.14.0 (crates.io), vendored at `vendor/fontique`
- Our decision: D26; measurement: F009 (`docs/findings/009-first-load.md`)
- Status: **open upstream, patched in our vendor copy**; no issue filed

## Minimal reproduction

1. With a Latin page that carries a `lang` attribute, time the first resolve:

   ```
   cargo run -p meow-shell --release --example phase_times --features phase-times -- bench/pages/medium.html
   ```

   First resolve is 513 ms on this laptop, of which `pconstruct` (Parley inline-text construction) is
   500 ms. Under `gdb` the same run makes **1,910 `FcFontMatch` calls** (one per shaped block).
2. Delete `lang="en"` from a copy of the fixture and run the same command: first resolve drops to about
   36 ms and the count to **2**. (F009, T30; the same control re-run by the Orchestrator.)

A standalone reproduction needs only Parley/fontique 0.14.0 and a document with `lang="en"` and ordinary
Latin text: the `lang` attribute is the trigger; no meowrust code is involved.

## Expected vs actual

- Expected: the fallback for (script = Latin, locale = en) is looked up once and cached, as it is for a
  run with no `lang`. One fontconfig match per script, not per shaped block.
- Actual: one `FcFontMatch` per shaped block (1,910 for a 100 KB fixture), 97 % of the first resolve.

Cause, from the 0.14.0 source: `canonical_locale` (`src/fallback.rs:214`) tracks only
Arab/Beng/Deva/Ethi/Hani/Hebr/Tibt, so (Latin, "en") and (Common, "en") produce an untracked
`FallbackKey`; `FallbackMap::set_or_append` (`src/fallback.rs:78`) refuses to store an untracked key;
`Inner::fallback_families` (`src/collection/mod.rs:447`) therefore goes to `SystemFonts::fallback`
(`src/backend/fontconfig.rs:741`, `FcFontMatch`) and keeps only the single-slot `fallback_cache`
(`src/collection/mod.rs:651`), which is reset whenever the script changes (Latin letters alternate with
Common spaces and punctuation). Without `lang`, the key is the script's tracked default and is stored.

## Our patch

`vendor/fontique` is the crates.io 0.14.0 source plus one 6-line change in `fallback_families`
(`src/collection/mod.rs`): an untracked key is normalised to the script's default key before the lookup
(its locale was already dropped, so the system query is identical). The exact diff is in
`vendor/fontique/VENDORED.md`; a unit test (`fallback_key_tests`, appended to the same file) fails without
the change. The root `Cargo.toml` selects it through `[patch.crates-io] fontique = { path = ... }` and
excludes `vendor` from the workspace; `scripts/gate.sh` runs `cargo test -p fontique --lib` (D26, D58).
On the i5-4300U, `medium.html` first resolve went from 1,381 ms to 67–76 ms.

Drop the vendor copy when a released parley/fontique carries the fix.

## Ready-to-file issue

> **Title:** fontique: a `lang`-tagged Latin run is never cached, so every shaped block re-runs `FcFontMatch`
>
> **Body:**
>
> With fontique 0.14.0, a page whose text carries a `lang` attribute (e.g. `<html lang="en">` with
> ordinary Latin text) makes one fontconfig `FcFontMatch` per shaped block instead of one per script. On a
> 100 KB fixture (159 `h2`, 159 `p`, 318 `th`): 1,910 matches and 500 of 513 ms in Parley text
> construction; deleting `lang` drops it to 2 matches and about 36 ms. A shared `FontContext` changes
> nothing.
>
> Cause, from the source: `canonical_locale` (`src/fallback.rs:214`) only tracks Arab/Beng/Deva/Ethi/
> Hani/Hebr/Tibt, so (Latin, "en") and (Common, "en") are untracked keys; `FallbackMap::set_or_append`
> (`src/fallback.rs:78`) refuses untracked keys; `fallback_families` (`src/collection/mod.rs:447`) then
> falls back to `SystemFonts::fallback` every time, and the one-entry `fallback_cache`
> (`src/collection/mod.rs:651`) is reset whenever the script changes (Latin letters alternate with Common
> spaces and punctuation).
>
> Suggested fixes: (1) track the fallback map on script+locale generally, not only the listed scripts
> (the locale is already dropped from the system query, so the key can be the script's default); and
> (2) do not leave the single-slot cache pointing at the appended Han families after a query.
>
> We carry a 6-line local normalisation in a vendored 0.14.0 (untracked key → `FallbackKey::new(script,
> None)`), which takes the fixture from 1,381 ms to 67 ms on an older laptop. Happy to send it as a PR
> if the direction is right.