# Vendored fontique

- Origin: crates.io `fontique` 0.14.0 (https://github.com/linebender/parley, `fontique/`), source copied from the
  registry tarball on 2026-12-10; `.cargo-ok` dropped. LICENSE-APACHE and LICENSE-MIT are unchanged.
- Used through `[patch.crates-io] fontique = { path = "vendor/fontique" }` in the root `Cargo.toml` (D26).
- Why: with a `lang` attribute on a Latin page (`lang="en"`), fontique 0.14.0 never caches the font fallback, so every
  script change in the text re-runs a fontconfig `FcFontMatch`: 1,910 calls and 513 ms (1.38 s on the i5-4300U) for the
  first resolve of `bench/pages/medium.html`. With the fix: ~70 ms on the same laptop (F009).
  Cause: `canonical_locale` (`src/fallback.rs`) does not list Latin or Common, so the key is untracked and
  `FallbackMap::set` refuses to store it; the one-entry `fallback_cache` then thrashes between scripts.
- The change, in `fallback_families` (`src/collection/mod.rs`): an untracked key becomes the script's default key
  (it already carried no locale, so the system lookup is unchanged). Plus a unit test, `fallback_key_tests`, appended
  to the same file.

```diff
-        let selector = key.into();
+        let mut selector: FallbackKey = key.into();
+        // An untracked (script, locale) pair, such as Latin + "en", is never stored in
+        // `data.fallbacks`, so it re-asked the system on every script change. Its locale is already
+        // dropped (`locale()` is `None`), so the script's default key is the same lookup, and cacheable.
+        if !selector.is_tracked() {
+            selector = FallbackKey::new(selector.script(), None);
+        }
         let script = selector.script();
```

- Two upstream test modules (`src/font.rs`, `src/collection/query.rs`) `include_bytes!` Roboto files from
  `parley_dev/`, which the crates.io tarball does not ship, so the crate's tests could not compile. Their
  `#[cfg(test)]` became `#[cfg(all(test, feature = "upstream_test_assets"))]` and the feature
  `upstream_test_assets = []` was added to `Cargo.toml` (never enabled here). Nothing else upstream changed.
- Drop this vendor copy when upstream parley/fontique carries the same fix (not yet reported upstream).
- The crate sits outside the workspace (`exclude = ["vendor"]`), so `cargo fmt --all` and clippy do not touch it. Its
  test runs from the gate (`scripts/gate.sh`, step TEST).
