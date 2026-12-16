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

## Moved 2026-12-15 (docs refresh; each entry verbatim, with why it left)

<!-- the retired M0 workflow -->
- The plan asks for 2 Developers in parallel in M0, but `crates/meow-cli` path-depends on `crates/meow-net`,
  so T3 and T4 run in sequence. Parallel batching only pays off for tasks with no build edge between them.
  | minor | Orchestrator, Phase 0 | to confirm during M0, then fold into the WORKFLOW_LOG changes
<!-- superseded: R10 judges peak RSS only, and the wall-clock rule is being rewritten -->
- The 10% perf tolerance in R10 is untested against the noise of this laptop. The first real regression check
  happens at M1; if it flaps, the fix is more repetitions, not a looser threshold. | minor | Orchestrator,
  Phase 0 | open
<!-- moot: wall_ms is not judged by the gate -->
- `parse/medium` was flagged as too short to measure reliably. Moot for the gate now that `wall_ms` is not
  judged, but it still matters for M8's real performance work, where the answer is A/B inside one process
  rather than two independent runs. | minor | T8 | recorded for M8
<!-- fixed: the workspace Cargo.toml carries license = "MIT OR Apache-2.0" and every crate inherits it -->
- `docs/LICENSE` (since 74f1ac2) dual-licenses the project MIT OR Apache-2.0, but no `Cargo.toml` carries a
  `license` field, so `cargo metadata` and crates.io still see no licence; filling that in is
  02-audit-scripts-hygiene's job. | minor | T17 Researcher | open, `Cargo.toml` license field pending
<!-- resolved by the workflow: each checkout builds into its own ./target and workers never set CARGO_TARGET_DIR -->
- **`target/` on this machine is shared with other worktrees, so a stale test binary can fail the gate for no
  source reason.** T24's first `cargo test --workspace` failed 3/3 in `crates/meow-cli/tests/bench_pages.rs`
  (`dump … exit: 1`) although the same test passed in isolation and `meow dump <path>` worked by hand: the binary
  `target/debug/deps/bench_pages-*` had `CARGO_MANIFEST_DIR` baked in as a path inside a since-deleted git
  worktree under `/tmp` that shared this `target/`, so it read a fixture that is not here. ~16 such stale binaries
  were present. `cargo clean -p meow-cli -p meow-net -p
  meow-shell` cleared it and the suite then passed 75/75. A gate run taken before such a clean is untrustworthy,
  and the hazard returns whenever another worktree builds into this `target/`. The same hazard also breaks a branch
  that changes a *cross-crate* API: cargo's metadata hash for a workspace member does not include the worktree path,
  so two worktrees sharing this directory write the same rlib name and whichever built last wins — `hermes/downloads`
  (which adds `Loaded.content_type` in meow-net, `LoadError::Download` and `pub mod download` in meow-nav, and
  `Navigator::with_downloads` in meow-shell) failed `cargo test --workspace` and `cargo clippy --all-targets` with
  `E0432 no download in the root`, `E0599 no with_downloads` and `E0425 cannot find function`, because the linked
  `libmeow_nav-4fea79ddafb0f2cf.rlib` had `/home/eulfen/meowrust-wt-oc/crates/meow-nav` embedded in it: it came from
  the `hermes/mouse-nav` worktree, which has none of those items. `cargo clean -p meow-net -p meow-nav -p meow-shell`
  then a rebuild made both green; the source was never wrong (a build with only `meow-shell` cleaned just shifts the
  error to the next stale dependency). | minor | T24 Developer, confirmed
  by the Orchestrator's green `scripts/gate.sh --perf` afterwards; rlib case by the hermes/downloads task | environmental:
  use a per-worktree `CARGO_TARGET_DIR`, or `cargo clean -p …` (all workspace members that path-depend on an edited
  crate) when a test fails only inside the workspace run
<!-- fixed by D94; the missing progress control is now part of the address-bar entry -->
- **Navigation loads on the UI thread.** A slow server used to freeze the window up to the 30 s fetch timeout;
  D94 moved the fetch to a worker thread and Esc stops it, proved by `crates/meow-shell/tests/loading.rs`
  (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`,
  `a_stopped_history_move_leaves_the_position_where_it_was`). Still open: no drawn progress or cancel control.
  | minor | M3 A2 | fixed by D94; progress UI open
<!-- a duplicate of the D118 entry, which stays -->
- **`file://` pages no longer share one storage origin (D116), so any `localStorage` a local page saved under the old
  shared `file` origin is orphaned.** One-time loss, deliberate: per-file origins stop one local page (a downloaded
  attachment) reading another's storage. The old `file.json` stays on disk, read by nobody. | minor | staging f616912
  review | open, by design
<!-- fixed (markup 2026-12-10, script-built DOM D102/D107); the scan's one open caveat stays as its own entry -->
- **(Fixed by D102 for scripts: the tree is measured again after scripts, timers and events; and by D107 inside the DOM natives.) Deeply nested *markup* is refused at parse time; a *script*-built deep DOM still overflowed the stack.**
  The 256 MiB worker stack (below) moved the abort from about 450 levels on an 8 MiB stack into the tens of
  thousands but not out of reach: re-measured by the batch 3 security review (S10) on that stack in a debug
  build, 20 000 nested `<div>` (about 100 KB of HTML) end in `has overflowed its stack`, SIGABRT, and 12 000
  complete but take 108 s. The recursion is per level and lives in blitz/stylo/parley, not in our code, so `meow_shell::build_page`
  now measures the tree the parser built — `depth::measure`, an iterative walk of the DOM right after the
  parse and before any style or layout pass — and replaces a page past `depth::MAX_DEPTH` (8192, between the
  two measurements with room on both sides) or `depth::MAX_NODES` (1 000 000) with a page naming the limit.
  Measuring instead of predicting is the fix for T2: three markup-only models in a row were bypassed by a
  pattern nobody had modelled, `<div/>`, then the table levels the parser inserts (R3), then active-formatting
  reconstruction (`<div><b>…</div>` repeated reopens every `<b>` the list still holds, 24 000 levels from
  300 KB of markup). The markup scan survives as the *early exit*: it still keeps the open-element stack,
  skips raw text, counts the `<tbody><tr>` a cell implies, stops at the first level past the cap, keeps the
  stack position of every open name so a matched or ignored end tag costs one lookup (R2) and the position of
  every open `<table>` so an end tag ignored behind one costs a comparison (T1), and it now also bounds the
  elements the parse can create — one per start tag plus one per element a formatting tag would reopen — so
  a reconstruction is refused *before* the parser spends the memory (the same input bounds to 40 504 504
  elements from 100 KB).
  Proof, and the reviewers' own probes: `cargo test -p meow-shell --test deep_pages` builds the 20 000-deep
  page on a 256 MiB thread, which aborted the test process (signal 6) before the cap and now passes in
  0.1 s; `--test depth_scan` holds `<div/>`, `<div></i>`, `<div></>`, `<div><xmp></div></xmp>`, `<b><div></b>`
  and 2 000 nested tables against the tree the parser builds, and scans 1 MiB in about 100 ms and 1 MiB of
  unmatched end tags in 13 ms; `--test depth_reconstruction` is T1 and T2 (`--ignored` for the end-to-end
  one: 4 × 8 000 formatting elements, which aborted the test process before the fix) and the walk test
  measures a 10 000-level tree; `--test depth_abort --ignored` refuses 20 000 self-closing divs and 4 096
  nested tables; `--test depth_html5lib` asserts `nesting_depth + 3 >= the built nesting depth` over all
  1 973 html5lib tree-construction cases (it skips when the gitignored `ref/wpt` clone is absent).
  Still open: the scan is a *model* of the parser, not a port of it, so an end tag that the parser's generic
  rule would stop at a special element other than a table is still honoured here (html5lib shows no such
  case, and over-counting implied end tags and foreign content is the safe direction). A *script*-built deep
  DOM is capped since D102/D107: `j5_2000_deep_js_nesting_does_not_crash` (`crates/meow-corpus/tests/js_corpus.rs`)
  is no longer `#[ignore]`d and `j5_8000…`/`j5_9000…` hold the limit from both sides; the markup cases are unchanged and still pass,
  since the cap is above their 5 000 levels (`cargo test -p meow-corpus -- --ignored known_issue`). | major |
  B2, S10, B3, N2, R2, R3 | markup: fixed 2026-12-10 with `tests/deep_pages.rs`, `tests/depth_scan.rs`,
  `tests/depth_html5lib.rs`; script-built DOM: fixed in D102 (`meow-shell/tests/script_depth.rs`) and D107
  (`meow-js/tests/tree_depth.rs`)
<!-- an older copy of the next entry (which adds D209) -->
- A cookie filed under a directory this request's path does not name is not in the pre-request snapshot, so a host-only `SameSite=Strict` cookie there is not withheld on a cross-site hop, and a `Domain=` cookie from this host would not have it restored. The old scan had the same hole for a cookie no other cookie named; the snapshot now probes only the request's default paths and a cookie's own `Path`, so the hole is explicit and the scan is bounded (033ffbc review 2). | minor | hermes/cookie-snapshot-cost | open, by design
<!-- fixed 2026-12-14 (D213, streamed, MAX_DOWNLOAD_BYTES 256 MiB) -->
- A download over 32 MiB was refused like a page, and any download was held in memory whole: `download.rs`
  took its bytes from `meow_net::load_document`, whose body cap is `MAX_BODY_BYTES` (32 MiB, counted after gzip
  decoding), and `download::save` wrote the one in-memory `bytes` slice. A download now streams from
  `meow_net::document_download_from` into the temporary file `download::save_stream` writes beside the target
  and renames into place, so its cap is `MAX_DOWNLOAD_BYTES` (256 MiB), no body is held in memory, and the
  request runs without the agent's 30 s `timeout_global` under `DOWNLOAD_BODY_TIMEOUT` (D213).
  | minor | audit-download | fixed 2026-12-14
<!-- stale copy of the entry above, fixed by D213 -->
- A download over 32 MiB cannot be saved, and a download of any size is held in memory whole: `download.rs`
  takes its bytes from `meow_net::load_document`, whose body cap is `MAX_BODY_BYTES` (32 MiB, counted after gzip
  decoding), and `download::save` writes the one in-memory `bytes` slice. Saving a larger file needs a streaming
  fetch-to-file path. | minor | audit-download | open, needs streaming fetch-to-file
<!-- fixed 2026-12-14 in D193 -->
- A cross-site form POST sends no cookie at all (D60), the plain equivalent of the Lax default browsers
  apply, so a login flow that needs one *on that POST* — an OIDC `state` or correlation cookie filed
  `SameSite=None`, a SAML relay state — was not served: the response's `Set-Cookie` is kept (D177), and
  the POST now carries the destination's `SameSite=None` cookies and only those (D193), so `Lax` and
  `Strict` still stay behind and a site that files `None` without a CSRF token is exposed to login CSRF
  as in any browser. | minor | hermes/cross-site-post-cookies | fixed 2026-12-14 in D193
- The session file had no size cap: `Session::load` read the whole file and kept every URL, and a launch
  saved back the tabs it did not re-open, so a page that navigated tabs to long URLs could make the file —
  and every launch's read of it — grow without bound (a tab's URL may be `MAX_URL_BYTES`, 2 MiB, and a
  window holds 64 of them). | minor | review of a45dff9 | fixed 2026-12-15 in `session.rs`:
  `SESSION_MAX_BYTES` = 512 KiB and `SESSION_URL_MAX_BYTES` = 8 KiB, so `save` skips a URL at either
  limit and keeps the rest in order, `load` reads no more than the cap and stops on a line boundary;
  proven by
  `tests/session.rs::a_session_over_the_cap_writes_no_more_than_the_cap`,
  `::a_long_url_loses_only_its_own_tab` and
  `::a_session_file_over_the_cap_is_not_read_whole` (each RED first)
<!-- fixed 2026-12-15 by the vendored fontique fallback-cache fix (vendor/fontique, D26); re-measured -->
- **First load paid one fontconfig `FcFontMatch` per shaped block, and fontique 0.14.0 could not cache it**: for a
  document that carries a `lang` attribute, `canonical_locale` (`fontique/src/fallback.rs:200-288`) listed only
  Arab/Beng/Deva/Ethi/Hani/Hebr/Tibt, so `FallbackMap::set_or_append` refused the Latin+locale key, the
  single-slot `FallbackCache` (`collection/mod.rs:650`) stayed pointed at the appended Han families, and every
  inline-layout construction re-queried the system. Measured (F009, T30) on the unfixed tree: `medium.html` made
  1,910 calls and spent 500 of its 513 ms first resolve there; `large.html` 19,370 calls / 5.1 s; deleting the
  fixture's `lang="en"` dropped the count to 2 and the first resolve to ~36 ms. With the vendored fix the same
  stages read `text/large` 5100 -> 296 ms and `text/medium` 496 -> 29 ms in `scripts/bench.sh` (min of 5, on the
  laptop), and R10 now judges those two wall times, so the 17x cannot come back unnoticed. | major | T30
  Developer (F009), Orchestrator re-run | fixed 2026-12-15 by the vendored fix, guarded by R10's wall rule
<!-- fixed by the decision "the session file is capped at 512 KiB and a load never reads past it" (D292), with an 8 KiB per-URL cap -->
- The session file has no size cap: `Session::load` (`crates/meow-shell/src/session.rs`) reads the whole file and
  keeps every URL, and a launch saves back the tabs it did not reopen, so the file can grow past the 64 tabs a
  window holds. A launch fetches only the first 16 (`session::MAX_TABS`). Cap it by bytes like `HISTORY_MAX_BYTES`.
  | minor | review of a45dff9 | open
- The markup depth scan (`depth.rs`) is a model of the parser, not a port: an end tag the parser's generic rule
  would stop at a special element other than a table was still honoured by the scan. | minor | B2, S10 |
  fixed: the scan now stops at html5ever's whole special set, so `<kbd><div></kbd>` counts the levels the
  parser builds (the decision entry "the depth scan's generic end tag stops at a special element")
