# F012: a public-suffix list for cookies (S3)

Need: ureq 3.6's `cookies` feature uses `cookie_store` 0.22.1 with `default-features = false`,
so it has no public-suffix list. A response from `evil.co.uk` can therefore set
`Domain=co.uk`, which `bank.co.uk` then receives; likewise `attacker.github.io` can set
`Domain=github.io` for `victim.github.io` (cookie tossing and session fixation). D30's
`site.rs` is a two-label heuristic and does not know private suffixes such as `github.io`.

Candidate: `psl` 2.1.276 — a static, generated Mozilla Public Suffix List compiled into the
crate, with `psl::suffix_str` for the lookup. The alternative `publicsuffix` 2.3.0 takes a
list from a byte slice at runtime (its own crate ships only a test copy of the list) and
would mean vendoring a ~200 KB data file; turning on `cookie_store`'s `public_suffix`
feature does not help by itself, because ureq builds its jar with `from_cookies`, which
leaves the store's list as `None` and offers no way to set one. `psl` needs no runtime file
and so works under R19's offline rule.

Checks (`cargo info psl`, crates.io versions API with a User-Agent, 2026-12-10):
- version 2.1.276, released 2026-12-09T10:37:28Z, licence `MIT/Apache-2.0`
  (crate metadata: `MIT/Apache-2.0`; the two upstream licence files are MIT and Apache-2.0).
- no `unsafe`; `#![no_std]`, `forbid(unsafe_code)`; default feature `helpers` supplies
  `suffix_str`.
- one new package, `psl` 2.1.276, plus its dependency `psl-types` 2.0.11 (released
  2022-08-10, `MIT/Apache-2.0`). Neither was in `Cargo.lock` before; no existing version
  moves. The generated list is a 2.6 MB source file in the crate, not a download at build
  or run time.

Use: pin `psl = "=2.1.276"` in the workspace, depend on it in `meow-net`, and reject a
`Set-Cookie` whose `Domain` attribute is a public suffix by removing it from ureq's jar
before the next request. The check is applied in `send`, where every request's response
passes; the jar's own automatic insertion cannot be configured from here.
