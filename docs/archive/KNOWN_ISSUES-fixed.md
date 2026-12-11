# Fixed known issues, moved out of docs/KNOWN_ISSUES.md

- clippy was not installed on this machine; the gate needs it. Installed with `rustup component add clippy`
  (0.1.99) during Phase 0. A fresh machine or a new toolchain needs that component before `scripts/gate.sh`
  can pass. | minor | Orchestrator, Phase 0 | fixed locally, gate now depends on it
- `scripts/gate.sh --bootstrap` lets the gate pass a tree with no workspace manifest (needed once, for T1's
  selftest). It must never be used once Cargo.toml exists; nothing enforces that yet. | minor | Orchestrator,
  Phase 0 | fixed: the flag and its selftest case are removed, a tree with no manifest always exits 2
- `meow_net::fetch` reads the body with ureq's `read_to_vec()`, whose default cap is 10 MiB. Real pages above
  that will fail as a `Transport` error rather than being fetched. | minor | T3 Developer | fixed in T14
  (2026-12-10): `MAX_BODY_BYTES` = 32 MiB, and a body over it returns `NetError::BodyTooLarge` naming the URL
  and the limit
- T3's first run ended `ok:false` on a file-rule violation: it created `Cargo.lock`, which the plan line did
  not list. The lockfile is legitimate (a workspace with binaries commits it) and the brief had asked for it,
  so the fix was to add `Cargo.lock` to T3's `files:` and keep the tree, not to revert it. | minor |
  Orchestrator, T3 | fixed in the plan line, recorded in docs/WORKFLOW_LOG.md
- **Resolved 2026-12-09 by decision (R10 option a):** the `--perf` comparison used to judge wall clock, which
  is not reproducible on this machine (identical binaries: 73-90 ms within one burst, 58-111 ms across runs, at
  load 3.5-6.8 on 8 CPUs) while `peak_kib` stays inside ±2%. The gate now judges `peak_kib` only and records
  `wall_ms` as history, so the flapping is gone at the cost of not catching a wall-clock-only regression. |
  resolved | T5, T8, T9, user | decided
- `gate.sh --perf` with no baseline used to pass silently; it now exits 1 with `GATE fail no baseline`
  (R10). | — | Reviewer (T6) | fixed in T9
- The two timeout tests drive `fetch_with_timeout`, so the default `CONNECT_TIMEOUT`/`TOTAL_TIMEOUT` constants
  were asserted by no test. | minor | Reviewer (T13) | fixed: `shared_timeouts()` is what the shared agent is built
  with, `the_shared_agent_is_built_with_the_policy_timeouts` holds 10 s and 30 s, and the two tests run the fetch
  under a thread watchdog (`within` in `tests/net.rs`), so a missing timeout fails with a message and does not hang
- A text node containing a newline or a `"` breaks R6's "one node per line": `printf '<p>a\nb</p>' | meow dump -`
  prints `"a` then an unindented `b"`, and quotes are not escaped. Fix: escape `\n`, `"` and `\` inside the
  quoted text, plus a test for each. Ten tests pass because none covers it. | minor | Reviewer (T6) | fixed:
  text and attribute values print with `{:?}`, names and the title through `escape_controls`. The same gap let
  a page send raw ESC sequences to the terminal (e.g. `<title>\x1b]0;…\x07`), which is why it was not left for M2
- `gate.sh --perf` with no `bench/baseline.json` runs the bench, reports `perf=skipped` and exits 0, so a
  deleted or missing baseline passes silently. Worth a `GATE fail no baseline` when `--perf` was asked for.
  | minor | Reviewer (T6) | fixed in T9 (`GATE fail no baseline`, exit 1)
- Published `boa_engine` 0.22.0 and `parley` 0.14.0 cannot share a dependency graph: `parley_engine` needs
  `icu_normalizer ^2.4.0` while `boa_engine 0.22.0` selects `~2.3.0`, so a crate depending on both fails
  `cargo generate-lockfile` (`failed to select a version for icu_normalizer`). Blitz (F003) and the assembled
  stack (F004) both build on Parley 0.14, so choosing Boa today means the DioxusLabs Boa git fork, an older
  Parley, or waiting for a Boa release on ICU4X 2.4. | major | review of #4 (lith's Claude), reproduced by the
  Orchestrator | resolved by D13 (rquickjs 0.15.0 chosen; Boa rejected for this conflict)
- `scripts/gate.sh --perf` is not portable across toolchains: on the M1 reviewer's laptop (nixpkgs rustc
  1.99.0, a different build) it reports `GATE fail tests=56/56 perf=regressed`, with `load/*` and
  `parse/small|medium` each at +17.7-19.4% (~+2.1 MiB) while `parse/large` passes (M1 review, issue #5, finding
  7). Those keys sit at process start-up RSS, which moves ~2 MiB with the toolchain build itself (the same
  code reads 11.9 MB on one build and 14.2 MB on nixpkgs rustc 1.99 — D10), not with M1 code. Amended R10
  (2026-12-10): `--perf` judges `parse/large` only; every other key stays measured and reported. The code fix
  is `scripts/perf_compare.py` (judge one key instead of all), carried by T32. | minor | M1 review, issue #5
  (finding 7) | fixed by the R10 amendment; code in T32
- **`<img>` decodes PNG only.** meow-shell enabled just the `image` crate's `png` feature (D19), so jpeg, gif and
  webp images fail to decode and render as nothing. | minor | batch-2 review | fixed: D124 names all four
  features, pins the resolved decoders and closes the WebP `VP8L`/`VP8` declared-size gap; 2x2 JPEG/GIF/WebP
  fixtures now lay out at their natural size in `meow-shell/tests/image_formats.rs`. The GIF declared-size
  gap is closed too: `oversized_image` now walks the GIF blocks and holds a frame's own width and height to
  `MAX_IMAGE_PIXELS`, since a frame larger than the logical screen is decoded into a `frame.width *
  frame.height * 4` buffer (`image-0.25.10` `codecs/gif.rs:164-176`) with `Limits::no_limits`, so a tiny file
  could otherwise ask for gigabytes | minor | staging f616912 review | fixed in `meow-net`
- **Navigation loaded on the UI thread.** A slow server froze the window up to the 30 s fetch timeout. | minor | M3 A2 |
  fixed in D94: every navigation fetches on a worker, the title shows a loading state and Esc stops it
  (`tests/loading.rs`: `a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`)
- The S3 cookie fix rejects a `Set-Cookie` whose `Domain` is a public suffix when `send` sees the final response (F012). Two gaps were open: `Set-Cookie` on a redirect hop was stored by ureq before the final response, and `site.rs` used a last-two-labels `same_site` heuristic (`attacker.github.io` and `victim.github.io` one site). | minor | batch3 S3 review | fixed in D73: every agent has `max_redirects(0)` and `send` follows redirects itself, dropping a public-suffix cookie after each hop (`tests/redirect_proxy.rs` `s3_hop_a_redirect_cannot_toss_a_public_suffix_cookie`), and `site_key` is `psl::domain_str`'s registrable domain
