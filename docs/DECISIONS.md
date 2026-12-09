# Decisions

## D1: One Cargo workspace, crates in `crates/*`, edition 2024
Alternatives rejected: one crate with modules (hides the boundary between fetching and rendering, which M1
needs); separate repos per crate (no shared lockfile, slow).
Why: a workspace pins every dependency once, `cargo fmt/clippy/test --workspace` cover everything in one
gate, and `members = ["crates/*"]` means a new crate needs no edit to the root manifest.
Date: 2026-12-09.

## D2: `scripts/gate.sh` is the only definition of done
Alternatives rejected: cargo commands in AGENTS.md the reader has to remember; a Makefile (another tool
without adding anything).
Why: one command that fails loudly beats a documented convention nobody runs. Every plan line from T3 on
uses it as `check:`. T1 and T2 deviate on purpose: T1 writes the gate, so it is checked by
`scripts/tests/workflow_selftest.sh` (which drives the gate in temporary directories), and T2's check is
`cargo info` because it is research, not code.
Date: 2026-12-09.

## D3: Peak RSS measured with `python3 resource.getrusage`, not `/usr/bin/time -v`
Alternatives rejected: GNU `time` (not installed: `/usr/bin/time` is absent), `hyperfine` (not installed),
bash's `time` keyword (no RSS, no `-v`).
Why: the plan says use only what is installed. `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss` after waiting
for one child is that child's peak RSS in KiB, and python3 is present.
Date: 2026-12-09.

## D4: Fetch with ureq 3.6.0 (decided in T2)
Alternatives rejected: `reqwest` 0.13.5 (blocking reqwest still runs tokio internally, and its defaults pull
hyper/h2/tower-http: 137 crates against ureq's 38); `minreq` 3.0.0 and `attohttpc` 0.32.0 (lighter but no
reason to prefer them for a browser's fetch path).
Why: three reasons that matter to this project. It is blocking with no async runtime (M0 is a one-page CLI).
It is ~100 crates lighter, which matters because M1 adds stylo/taffy/parley/vello to the same workspace. And
it reports 4xx/5xx as `Err` by default (`http_status_as_error` defaults to true), which is exactly what R4
requires — reqwest returns `Ok` for a 404, so a later edit can silently drop the `error_for_status()` call
that R4 depends on. Its default TLS is rustls with the aws-lc-rs provider (a C dependency; cmake and gcc are
present on this machine and it built).
Fallback if 3.6.0 misbehaves: 3.5.2 (2026-11-12).
Version 3.6.0, released 2026-12-05, MIT OR Apache-2.0, MSRV 1.85 (`cargo info` + crates.io versions API).
Full evidence: docs/findings/001-fetch-and-parse-crates.md.
Date: 2026-12-09.

## D5: Parse with html5ever plus markup5ever_rcdom
Alternatives rejected: a hand-written parser (not browser-grade, wasted months); `scraper` (wraps html5ever
with a selector API we do not need yet); `tl` (faster but not the html5 spec parser).
Why: html5ever is the Servo parser behind real browsers and the M1 stack will need its tree anyway. Probed
working on this machine before planning (docs/findings/000-environment.md): `parse_document(RcDom::default(),
Default::default()).from_utf8().read_from(&mut bytes)` then walking `NodeData`. `markup5ever_rcdom` calls
itself "basic, unsupported" — acceptable for a CLI tree dump, revisit when the DOM gets a real owner in M2.
Versions: html5ever 0.40.1, released 2026-09-14, MIT OR Apache-2.0, MSRV 1.85; markup5ever_rcdom
0.40.1+unofficial, released 2026-11-05, MIT OR Apache-2.0, MSRV 1.85 (`cargo info` plus the crates.io
versions API; evidence in docs/findings/001-fetch-and-parse-crates.md).
Date: 2026-12-09.

## D6: Hand-rolled argv parsing in M0, no `clap`
Alternatives rejected: `clap` (one dependency for two positional tokens; it earns its place when the shell
arrives at M6).
Why: `meow dump <target>` plus a usage line is 20 lines of `std::env::args`.
Date: 2026-12-09.

## D7: The offline proof is a network namespace, not a proxy setting
Alternatives rejected: `cargo test --offline` (proves the crate cache, not that the tests avoid the
network); an unroutable `http_proxy` (only covers what honours it).
Why: `unshare -rn sh -c 'ip link set lo up && cargo test --workspace'` was verified this session to block
outbound traffic while leaving loopback working, which is exactly R19.
Date: 2026-12-09.

## D8: Reference source lives in `ref/`, gitignored
Alternatives rejected: vendoring reference sources into `src/` (licence soup, and cargo would try to build
them).
Why: reading a real implementation is the fastest way to get parsing/layout right; keeping it out of the
tree keeps the repository ours.
Date: 2026-12-09.

## D9: Decode with `encoding_rs` 0.8.44 before html5ever sees the bytes
Alternatives rejected: html5ever's own tokenizer emitting `EncodingIndicator` (the public `Parser` discards it,
so it would mean a lossy first pass, a re-decode and a second parse); `chardetng` statistical detection
(contradicts R22's deterministic order); leaving it broken until M2 (a `windows-1252` page is not an edge case
on the web).
Why: html5ever 0.40.1 has no byte entry point except `from_utf8`, which is lossy by design, and its
`extract_a_character_encoding_from_a_meta_element` is `pub(crate)`. `encoding_rs` is the crate the Encoding
Standard is written from: BOM via `for_bom`, label lookup via `for_label` (unknown label -> `None`), decode via
`decode` with U+FFFD on malformed input. Order: BOM, then the HTTP `Content-Type` charset (added after M0, read
with ureq's `Body::charset()`), then a prescan of the first 1024 bytes for `<meta
charset>`/`http-equiv=content-type`, else UTF-8. Full evidence: docs/findings/002-encoding.md.
Version 0.8.44, released 2026-10-30, licence `(Apache-2.0 OR MIT) AND BSD-3-Clause`, MSRV 1.88 — so the
project's effective MSRV rises from 1.85 to 1.88. Adds 5 crates to the lock (`encoding_rs`, `core_detect`,
`multiversion_no_op`, `rustversion`, `simdutf8`); no C dependency and `simd-accel` stays off.
Date: 2026-12-09.
## D10: The `fetch` bench stage is renamed `load`, and only `parse/large` judges memory
Alternatives rejected: pointing the stage at a loopback HTTP server (it would measure the HTTP path, but the
committed numbers would have to be re-recorded, and a baseline recorded on another toolchain moves every key
by about 2 MB: the small stages read 11.9 MB on the original machine and 14.2 MB under nixpkgs rustc 1.99, on
identical code).
Why: the stage only ever read the page file through `meow_net::load`, so its old name promised a network
measurement it never made. And five of the six keys sit at the process's start-up RSS (about 12 MB), so a 10 %
tolerance lets roughly 1.2 MB of new allocation through on them unnoticed. `parse/large` (about 23 MB, a 1 MiB
page) is the one key where the parse itself shows. The key rename keeps the recorded values.
Date: 2026-12-10.

## D11: A fetched body is capped at `MAX_BODY_BYTES` = 32 MiB, and the cap error names the URL
Alternatives rejected: keeping ureq's `read_to_vec()` default cap (10 MiB, below real pages, and it is ureq's
limit, not ours — the old error was not silent: ureq applied its own `MAX_BODY_SIZE` = 10 MiB through a
`LimitReader` and returned `ureq::Error::BodyExceedsLimit`, whose `Display` is "the response body is larger than
request limit: 10485760", which `NetError::Transport` then prefixed with the URL); no cap at all (a hostile or
broken server could make `meow` allocate until the process is killed); a caller-tunable cap (fetch policy
belongs in the crate, next to `CONNECT_TIMEOUT` and `TOTAL_TIMEOUT`).
Why: the gain over ureq's default is a larger cap (32 MiB rather than 10) and a cap error that is ours and typed.
Exceeding it returns `NetError::BodyTooLarge { url, limit }` whose `Display` names both the URL and the limit;
before, the same over-limit response surfaced as `NetError::Transport` wrapping ureq's `BodyExceedsLimit`, which
carried the limit and the URL but read as a transport failure. The cap is one named constant read in one place.
Versions: `cargo info ureq` -> 3.6.0, MIT OR Apache-2.0; the body limit API is `Body::with_config().limit(u64)`
with overflow reported as `ureq::Error::BodyExceedsLimit` (vendored source `ureq-3.6.0/src/body/mod.rs:30`
`MAX_BODY_SIZE`, `:329`; `src/body/limit.rs:30,41`; `src/error.rs:244-245`).
Tests: `crates/meow-net/tests/net.rs` proves both sides against a loopback server at a 1 KiB / 4 KiB cap through
`fetch_with_limit`, and each test asserts the call returned within 10 s — so removing the cap fails an assertion
instead of hanging (`cargo test` has no default timeout). R23. Date: 2026-12-10.
