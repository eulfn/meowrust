# 015 — JPEG, GIF and WebP for `<img>` (alpha gap 1)

Question: what does enabling the `image` crate's `jpeg`, `gif` and `webp` features cost, and does the
decode path bound what a tiny hostile file can allocate?

Method and evidence (2026-12-11, this checkout):

| package | version in `Cargo.lock` | feature that pulls it | licence (`cargo info`) | `rust-version` | last release (crates.io API `created_at`) |
|---|---|---|---|---|---|
| `image` | 0.25.10 | the pinned 0.25 line itself | MIT OR Apache-2.0 | 1.88.0 | 2026-03-10 |
| `zune-jpeg` | 0.5.15 | `jpeg = [dep:zune-core, dep:zune-jpeg]` | MIT OR Apache-2.0 OR Zlib | 1.75.0 | 2026-03-26 |
| `gif` | 0.14.2 | `gif = [dep:gif, dep:color_quant]` | MIT OR Apache-2.0 | 1.62 | 2026-04-09 |
| `image-webp` | 0.2.5 | `webp = [dep:image-webp]` | MIT OR Apache-2.0 | 1.80.1 | 2026-12-02 |

`cargo info` printed the versions, licences and `rust-version` above; the dates are from
`https://crates.io/api/v1/crates/<name>/<version>` (a plain request gets 403; a User-Agent is
needed). The three decoders are exactly the ones `image` resolves today, so the workspace pins
`=0.25.10`, `=0.5.15`, `=0.14.2` and `=0.2.5`. All are permissive; none introduces copyleft.

Size of the added build: **no added package, no added decoder bytes.** Before the feature change
`cargo tree -p meow-shell -e normal --prefix none | sort -u` was 450 lines; after it, still 450.
The shipped debug binary went from 666,991,944 to 666,995,176 bytes (+3,232, 0.0005%), which is the
new header-check code in `meow-net`, not a decoder. Reason: `blitz-paint`'s default `svg` feature
enables `anyrender_svg`'s `image_format_{png,gif,jpeg,webp}`, which already turn on all four `image`
features through Cargo's normal-dependency feature unification. The PNG-only line in
`meow-shell/Cargo.toml` was therefore a misleading declaration, not the reason photographs were
absent at runtime. Naming all four explicitly makes the shipped binary independent of
`anyrender_svg`'s feature choices (and of future changes to them).

Decode path and the allocation limit: `blitz-dom-0.3.0-beta.7/src/net.rs:578` decodes with
`image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().decode()` and never calls
`.limits()`. It therefore gets `image`'s default `Limits` — `max_alloc: Some(512 * 1024 * 1024)`
(`image-0.25.10/src/io/limits.rs:42,54`). A tiny file cannot allocate gigabytes through that path;
it can still ask for 512 MiB. The tighter project cap is `meow-net`'s declared-size refusal
(D105): `oversized_image` reads the header before handing bytes to Blitz and refuses anything over
4096 x 4096 pixels, which bounds a decoded RGBA image to 64 MiB. That check covered PNG IHDR, GIF
logical screen, the first JPEG SOF and WebP `VP8X` only. Lossless WebP (`VP8L`) and lossy WebP
(`VP8`) could declare 16,384 x 16,384 in a 25/30-byte file and reach the decoder's 512 MiB limit;
`image_size` now reads both headers (fields confirmed against
`image-webp-0.2.5/src/decoder.rs:389-427`). No vendored Blitz or global `Limits` hook is needed.

Conclusion: enable `jpeg`, `gif` and `webp` explicitly in `meow-shell`, pin the four resolved
versions in the workspace, and close the WebP header gap. `scripts/gate.sh -p meow-shell` and
`scripts/bench.sh` are the checks; parse numbers must not move.
