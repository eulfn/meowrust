# Requirements

Ids are stable; quote them exactly. Each line is testable by a command or by reading one file. Checked
against the tree on 2026-12-15; a milestone-scoped requirement that is done says "Met" with its proof. Files
the milestones wrote to (MILESTONES, PROGRESS) are in docs/archive/ now.

## Functional — the M0 CLI
R1. `meow dump <path>` on a local HTML file prints the document's DOM tree and its `<title>` text to stdout and exits 0.
R2. `meow dump <url>` for an `http://` or `https://` URL prints the same and exits 0.
R3. `meow dump` with no argument prints a one-line usage message to stderr and exits non-zero.
R4. When the target cannot be read (missing local file, DNS failure, non-2xx HTTP status), `meow` prints an
    error naming the target to stderr, prints no DOM tree to stdout, exits non-zero, and does not panic.
R5. The DOM that is printed is produced by html5ever (its tree sink), not by a hand-written parser.
R6. The tree is printed in document order, one node per line: elements as `<name>` with attributes as
    `name="value"` after the tag name, text as a quoted string, two spaces of indent per depth level. The
    title is printed after the tree on its own line as `title: <text>`, or `title: (none)` when the document
    has no `<title>`.

## Workflow — the gate and the bench
R7. `scripts/gate.sh` runs, in order: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
    `cargo test --workspace` (plus the vendored fontique's own tests), then the checks added since M0: DOCS
    (`scripts/docs_check.sh docs/ALPHA.md`), CONFORMANCE (the html5lib tree-construction and tokenizer suites),
    the test-name drift check (`scripts/check_doc_tests.sh`), SEAM (no test seam that raises a limit called from
    `src/`), TMPDIR (no test or `src/` file builds a temp dir from `env::temp_dir`, the `TMPDIR` variable
    or the `tempfile` crate; a test dir goes through `common::TmpDir` under `target/tmp`, or
    `CARGO_TARGET_TMPDIR` for a crate with no `tests/common`), BOUNDED (every Map, Set or array the prelude
    builds at its top indent — `new Map()`, `new Map(iter)`, `= [..]`, under `const`, `let` or `var` —
    says under `// bounded:`, on its line or the one above, what caps it: a cap constant, where an entry
    leaves, or the limit that stops a page), DECREF (no line a branch adds to a crate's `src/` names a
    decision by its `D`-number) and HERMES (no path a branch adds lies under `.hermes/`, this machine's
    planning space); with
    `--perf`, the bench. It stops at the first failing step and exits non-zero.
R8. On success `scripts/gate.sh` prints one line per step and exactly one final line
    `GATE ok tests=<passed>/<total> perf=<ok|skipped|regressed>`, then exits 0.
R9. `scripts/gate.sh -p <crate>` applies the three checks to that crate only.
R10. `scripts/gate.sh --perf` runs `scripts/bench.sh` after the tests and judges **`peak_kib` for `parse/large`**
     and **`wall_ms` for `text/medium`, `text/large`, `style/large` and `layout/large`**: it exits 1 when
     `parse/large` is more than 10% worse than `bench/baseline.json`, or when a judged wall time is over
     `max(3 × baseline, baseline + 20 ms)`, and `perf=regressed` names the offending key and metric. The other
     peak keys sit at the process's start-up RSS, which moves by ~2 MiB with the toolchain build itself (identical
     code reads 11.9 MB on one build and 14.2 MB under nixpkgs rustc 1.99 — D10), and the M1 review measured
     `load/*` and `parse/small|medium` at +17.7-19.4% (~+2.1 MiB) on a different toolchain build while
     `parse/large` passed; judging those keys would fail the gate on the machine, not on the code. The wall keys
     are the ones a big slowdown shows on: wall clock on this machine swings 1.2-1.9× between runs of identical
     code (docs/WORKFLOW_LOG.md), so a key is judged at 3× rather than at 10%, and the +20 ms floor keeps a
     sub-millisecond baseline off absolute noise; the slowdown the rule exists for is the 17× fontique-class one
     (`text/large` 5100 ms before the vendored fix, 296 ms after). A baseline key the current run did not measure
     is still a failure (`stage missing`), and asking for `--perf` with no baseline is `GATE fail no baseline`,
     not a silent pass. Without `--perf` the summary line says `perf=skipped`.
R11. `scripts/gate.sh` fails loudly: a failing test in the workspace makes it exit non-zero, and a missing
     workspace manifest makes it exit 2.
R12. `scripts/tests/workflow_selftest.sh` proves R7–R11 in temporary directories: a passing crate exits 0, a
     crate with one failing test exits non-zero, a directory with no manifest exits 2; the selftest exits 0.
R13. `scripts/bench.sh` measures wall time (ms) and peak RSS (KiB) for each stage that exists (M0: `load`,
     `parse`) over `bench/pages/small.html`, `medium.html`, `large.html`, prints one line per metric, and with
     `--save` writes `bench/baseline.json`.
R14. `scripts/bench.sh` needs nothing that is not installed on this machine: no GNU `time`, no `hyperfine`
     (peak RSS comes from `python3` `resource.getrusage`).
R15. `bench/pages/` holds `small.html` (<16 KiB), `medium.html` (about 100 KiB) and `large.html` (about 1 MiB),
     each with a distinct `<title>`, generated by a committed script.

## Workflow — the project's own documents
R16. docs/ALPHA.md lists the alpha checklist with the test behind each line (the gate's DOCS step checks every
     named test exists); docs/FINDINGS.md indexes every finding. (Until 2026-12-15 this named docs/MILESTONES.md
     and docs/PROGRESS.md; both are archived with the retired milestone workflow, in docs/archive/.)
R17. Every new dependency is pinned in the workspace `Cargo.toml` and recorded in docs/DECISIONS.md with its
     version, last release date and license, taken from `cargo info` and the crates.io API.
R18. Met (M0, 2026-12-09). docs/WORKFLOW_LOG.md records the M0 workflow check: wall time per role, fix rounds per task, `ok:false`
     runs and why, result files that claimed `done` while the gate failed, the failing-test proof, and at most
     3 workflow changes to apply before M1.

## Non-functional
R19. The test suite passes with no outbound network: `unshare -rn sh -c 'ip link set lo up && cargo test --workspace'`
     exits 0.
R20. Met (M0). M0 exit: `scripts/gate.sh` exits 0 on the M0 tree and the first `bench/baseline.json` is committed.
R21. Every fetch has a connect timeout and an overall timeout (defaults: 10 s to connect, 30 s total). A
     server that accepts the connection and never answers makes `meow dump` print an error naming the URL and
     exit 1 within the timeout, instead of hanging. A test proves it with a silent loopback socket.
R22. Text is decoded with the document's own encoding: a byte order mark wins, otherwise the `charset` of an
     HTTP response's `Content-Type` header, otherwise a `<meta charset=...>`
     (or `<meta http-equiv="content-type">`) in the first 1024 bytes decides, otherwise UTF-8. A
     `windows-1252` page containing the bytes for `café` prints `café`, and a UTF-16 BOM is honoured.

## M1 — the stack decision
R23. A fetched body is capped at a named constant (`MAX_BODY_BYTES`, a value between 16 and 64 MiB, recorded in
     docs/DECISIONS.md). A response body larger than the cap makes `meow_net::load`/`fetch` return an error naming
     the URL and the cap, not a silent truncation and not an unnamed transport error. A loopback test proves it: a
     server that sends more than the cap yields the named error, and the test asserts the call returned within a
     wall-clock bound, so removing the cap shows up as a failed assertion rather than a hung run.
R24. docs/DECISIONS.md holds the stack decision: Blitz or an assembled stack, the JS engine, and the conformance
     targets, each with the rejected alternatives named. Every crate version, release date and licence in the
     decision is cited from a `docs/findings/NNN-*.md` file, and re-running the `cargo info` command that file
     quotes prints the same version. docs/ARCHITECTURE.md describes the chosen crate layout and the data flow.
R25. Met (docs/findings/007-blitz-spike.md). The Blitz spike's numbers are recorded: clean build time, peak RSS, parse+layout wall time on
     `bench/pages/large.html`, and whether a window or screenshot renders on this laptop (Intel Iris Xe, Wayland) —
     or the exact build error if it does not build.

## M2 — a real window with a page
R26. A `meow-shell` binary opens a Blitz window (blitz-shell + a vello/wgpu renderer on winit) and loads the
     target named on its command line (a local file or an `http(s)` URL) through `meow-net`. With `--frames <N>`
     it renders N frames, then exits 0, so the window can be opened with no interactive session: under
     `weston --backend=headless-backend.so` the process opens a real Wayland window and exits 0.
R27. The window path pins the Blitz window crates and their vello/wgpu/winit versions to numbers cited from a
     `docs/findings/NNN-*.md` file (R24); the workspace names no `wgpu` version of its own (vello re-exports the
     pin it needs), and `cargo tree -i wgpu` matches exactly one `wgpu` version.
R28. When the window cannot start — no compositor, or no usable wgpu adapter — `meow-shell` prints an error
     naming the cause and exits non-zero (not 0, not a panic, not an abort), and opens no window.
R29. A page that cannot be loaded in the window (missing file, DNS failure, non-2xx status, body over
     `MAX_BODY_BYTES`) prints an error naming the target and either leaves the window usable or exits non-zero;
     the process does not crash and does not present a blank window as if the load had succeeded.
R30. Met (docs/archive/PROGRESS-history.md). The window path is proven on this laptop (Intel Iris Xe, Wayland): the
     progress record holds (a) the exit code
     of `scripts/headless_window.sh` and the frame count it rendered, and (b) the result of one explicit human
     step — `cargo run -p meow-shell -- bench/pages/medium.html` on the real desktop session shows the page.
R31. `scripts/bench.sh` measures a `parse`, a `style`, a `text` and a `layout` stage for each fixture page
     (minimum-of-N wall time and peak RSS), so a style-, text- or layout-cost change is visible as a number.
     `text` is Parley inline-text construction (blitz-dom's `pconstruct` / `resolve_deferred_tasks`,
     `blitz-dom/src/resolve.rs:385`), the phase the M1 review found to be ~99% of `large.html`'s first resolve,
     and `layout` covers box/taffy layout only — the stages are not folded together, or the bench mislabels the
     cost. The `--perf` gate judges `peak_kib` for `parse/large` and `wall_ms` for `text/medium`, `text/large`,
     `style/large` and `layout/large` (R10); the other wall times are reported, not judged.
R32. External sub-resources load: `<link rel=stylesheet>`, `<img>` and `@font-face` in a loaded page are
     fetched through a `blitz_traits::net::NetProvider` implemented on `meow-net` — a GET through the same
     `MAX_BODY_BYTES` cap and the same error naming as a top-level load (R22, R23) — and `base_url` is set on the
     document so relative URLs resolve. Without one, blitz-dom 0.3.0-beta.7 falls back to `DummyNetProvider`,
     which drops every request, so a page's external CSS, images and fonts never load. Proven by a fixture page
     with an external stylesheet and an image whose applied styles and loaded image are asserted. Delivered in
     M3, not M2. Met (`crates/meow-shell/tests/subresources.rs`).
R33. Met (docs/findings/009-first-load.md; the vendored fontique fix followed from it). M2 measures where
     `medium.html`'s first resolve goes, phase by phase, and records the numbers and the dominant phase in the
     progress record (docs/archive/PROGRESS-history.md) — at minimum the `parse`, `style`, `text` and `layout` stages of R31, or
     blitz-dom's own `log-phase-times` breakdown, taken on this machine. The M1 review found `pconstruct`
     (Parley inline-text construction) to dominate the first load of every page, so this is the number M8
     targets; recording it is what makes "the first load is text/font work" a measured fact and not an
     assertion.