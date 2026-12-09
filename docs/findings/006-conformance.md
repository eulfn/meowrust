# F006: Conformance targets — html5lib-tests, WPT tree-construction, and an offline `.dat` runner

Source: T18 Researcher result, copied by the Orchestrator on 2026-12-10 from
`.team/out/18-researcher-conformance.md` (verbatim; its `STATUS: done` line is dropped; edited after review #4).

SUMMARY: html5lib-tests at HEAD no longer contains tree-construction (its README says that suite moved to WPT `html/syntax/parsing/resources/`); tokenizer (6824 JSON cases) and serializer remain. Tree-construction is 1973 `.dat` cases in WPT; one case was run through html5ever offline and matched, exit 0, including under `unshare -rn`. WPT itself is a ~2.98 GB browser suite that cannot run under `unshare -rn` here without downloading a webdriver, so the first M2 harness should be an in-process `.dat` runner, not `wpt run`.

FINDINGS:

## Toolchain (this machine)
- `git --version` -> `git version 2.47.3`; `cargo --version` -> `cargo 1.99.0 (5f94df478 2026-08-27)`; `rustc --version` -> `rustc 1.99.0 (b940084d7 2026-09-28)`; `python3 --version` -> `Python 3.13.5`.
- `unshare -rn true` -> exit 0, no output; `unshare -rn sh -c 'ip link set lo up && echo unshare ok'` -> prints `unshare ok` (exit 0), so the R19 (`docs/REQUIREMENTS.md:52-53`) namespace proof is available here.
- Browsers/drivers on PATH: `firefox` and `firefox-esr` are present (`/usr/bin/firefox`); `chromium`, `google-chrome`, `chromedriver`, `geckodriver`, and `wpt` are all MISSING (checked with `command -v`). This decides the WPT answer below.

## html5lib-tests clone
- Command: `git clone --depth 1 https://github.com/html5lib/html5lib-tests.git ref/html5lib-tests`.
- Size on disk: `du -sh ref/html5lib-tests` -> `2.1M`; `du -sh --exclude=.git` -> `1.9M`; `du -sh ref/html5lib-tests/.git` -> `240K`; `du -sb` -> `1963828` bytes.
- Pinned commit: `git -C ref/html5lib-tests rev-parse HEAD` -> `c5495c539ca8a79c3c5107f5f14010bcff9a35d5`; `git log -1` -> `c5495c5 2026-11-05 05:20:07 +0100 Fix incorrect error order and remove obsolete tests`.
- Top-level layout (`ls`): `AUTHORS.rst  LICENSE  README.md  encoding  lint  lint_lib  pyproject.toml  serializer  tokenizer  .gitattributes  .github  .gitignore`.
  - `tokenizer/` — 14 files, all `.test`, content is JSON (see format below). README: `tokenizer/README.md`.
  - `serializer/` — 5 `.test` files (`core`, `injectmeta`, `optionaltags`, `options`, `whitespace`), JSON.
  - `encoding/` — `tests1.dat`, `tests2.dat`, `test-yahoo-jp.dat` plus `chardet/` and `scripted/`; these are Encoding Standard test data, a different (HTML-based) format.
  - `lint/` (a shell wrapper) and `lint_lib/` (Python test-file linter) — tooling, not cases.
  - `.github/workflows/` — `downstream.yml`, `lint.yml`.
- **No `tree-construction/` directory exists at HEAD.** `git ls-tree -r --name-only HEAD | grep -i tree-construction` -> `NONE in HEAD`. The top-level `README.md` (entire file) says: "The HTML parser tree construction tests are now solely maintained on web-platform-tests: https://github.com/web-platform-tests/wpt/tree/master/html/syntax/parsing". The plan brief's premise that html5lib-tests holds tree-construction is stale; only tokenizer/serializer/encoding remain.

## Test-file formats
- Tokenizer/serializer `.test` files are JSON despite the extension: `{"tests": [ {"description":..., "input":..., "output":[...], "initialStates":[...], "lastStartTag":..., "errors":[...]} ]}` (source: `ref/html5lib-tests/tokenizer/README.md`). No `.json` files exist anywhere in the clone (`find ... -name '*.json'` -> empty).
- Verbatim tokenizer case, path `ref/html5lib-tests/tokenizer/test1.test` lines 3-5:
  ```
  {"description":"Correct Doctype lowercase",
  "input":"<!DOCTYPE html>",
  "output":[["DOCTYPE", "html", null, null, true]]},
  ```
- Tree-construction `.dat` format (source: `ref/wpt/html/syntax/parsing/resources/README.md`): each test is separated by a blank line and begins with optional `#description`, then `#data` (the input bytes), then `#errors` (one line per parse error; only the count matters), optional `#new-errors`, optional `#document-fragment` (context element), optional `#script-on`/`#script-off`, then `#document` (the tree dump). Tree lines start with `| ` plus two spaces per ancestor.
- Verbatim tree-construction case, path `ref/wpt/html/syntax/parsing/resources/inbody01.dat` (first test):
  ```
  #data
  <button>1</foo>
  #errors
  (1,8): expected-doctype-but-got-start-tag
  (1,15): unexpected-end-tag
  (1,15): expected-closing-tag-but-got-eof
  #document
  | <html>
  |   <head>
  |   <body>
  |     <button>
  |       "1"
  ```

## Case counts (exact commands)
- **Tokenizer: 6824 cases, 14 files.** `grep -rho '"input"' tokenizer/*.test | grep -c '"input"'` -> `6824`. Cross-check with Python `json.load` over `tokenizer/*.test`, summing `len(tests)` -> `files=14 test_cases=6824`; summing `len(initialStates)` per case (default `["Data state"]`) -> `runs_with_initialStates=7050` (a test with N initial states runs N times). Largest file: `tokenizer/namedEntities.test` alone has 4210 cases (`grep -c '"input"'` = 4210).
- **Tree-construction: 1973 cases, 62 `.dat` files** in `ref/wpt/html/syntax/parsing/resources/`. Command: `for f in *.dat; do ... grep -c '^#data'; done`, then `grep -ch '^#data' *.dat | paste -sd+ | bc` -> `1973`. Each case has exactly one `#errors` (`grep -ch '^#errors' *.dat` -> `1973`) and either a `#document` or `#document-fragment`: `grep -chx '#document' *.dat` -> `1973`, `grep -ch '^#document-fragment' *.dat` -> `206` (206 fragment cases). Script flags: `grep -chx '#script-on'` -> `14`, `grep -chx '#script-off'` -> `28`; the README says unflagged tests run in both script modes, so effective runs ≈ 1931*2 + 42 = 3904, but the *case* count is 1973.
- Serializer: 5 files, 230 cases total (`grep -c '"description"'`: core 23, injectmeta 9, optionaltags 181, options 9, whitespace 8).

## WPT subset without a network
- Full WPT repo: GitHub API `repos/web-platform-tests/wpt` -> `size=2979173` (KB), i.e. ~2.98 GB; default branch `master`.
- The tree-construction data (the part that matters for this project) is a small slice of that. Command: `git clone --depth 1 --filter=blob:none --sparse https://github.com/web-platform-tests/wpt.git ref/wpt` then `git sparse-checkout set html/syntax/parsing`:
  - `du -sh ref/wpt` -> `30M`; `du -sh ref/wpt/.git` -> `29M`; `du -sh ref/wpt/html/syntax/parsing` -> `1.3M`; pinned commit `0f9391c 2026-12-09 08:08:18 -0800`.
  - So a sparse partial clone of just `html/syntax/parsing` is ~30 MB, of which the working tree is 1.3 MB. That is the realistic vendored subset.
- What runs WPT: the runner is `./wpt run <browser> <path>` (entry `tools/wpt/run.py`, 39 KB). Its deps are `tools/wpt/requirements.txt` = `requests`, `types-requests`, `pyyaml`, `types-pyyaml`. `tools/wpt/install.py` installs browsers by release channel (`chrome`, `chromium`, `firefox`, `servo`, ...), and `tools/wpt/browser.py` (114 KB) downloads the matching WebDriver. `wptserve` is a local HTTP server on loopback (compatible with a network namespace), but the browser and its WebDriver must already exist.
- Consequently: **WPT cannot run under `unshare -rn` on this machine as-is** — `wpt` is not installed and neither `chromedriver` nor `geckodriver` is present, while only Firefox (no driver) is. `wpt run` would need network to fetch the driver (and a browser, depending on channel). Even with those preinstalled, WPT is a browser-harness, not an in-process Rust test.
- The practical offline substitute is to read the `.dat` files directly (they are the same data the `html5lib_*.html` wrappers feed to browsers): wrapper README at `ref/wpt/html/syntax/parsing/README` says "The html5lib_*.html files in this directory wrap the tree-construction .dat files in resources/".

## Offline run proof (part 2, actually done)
- Scratch crate under `ref/tc-runner/` (untracked directory `ref/`, deps `html5ever = "0.40.1"`, `markup5ever_rcdom = "0.40.1"`; `CARGO_TARGET_DIR=ref/tc-runner/target`). `cargo build -q` -> exit 0.
- Case: the first test of `inbody01.dat` above, input `<button>1</foo>`. Runner output (verbatim):
  ```
  | <html>
  |   <head>
  |   <body>
  |     <button>
  |       "1"
  ```
- Compared to the `#document` block with `diff`: `DIFF_CLEAN`; the runner's own compare prints `MATCH` and exits 0. (First two attempts were wrong — an indentation bug and a `String`/`io::Write` mismatch — fixed before the recorded run; only the final run is claimed.)
- Offline proof: `unshare -rn sh -c 'ip link set lo up && ./target/debug/tc-runner "<button>1</foo>"'` -> same tree, `RUN_EXIT=0`; and `touch src/main.rs && unshare -rn sh -c 'ip link set lo up && cargo build --offline -q'` -> `BUILD_OFFLINE_EXIT=0`. So both building and running one tree-construction case work with no network.

## Parse errors are checkable too
- `markup5ever_rcdom` stores errors: `pub errors: RefCell<Vec<Cow<'static, str>>>` at `lib.rs:353-354`, filled by `fn parse_error` at `lib.rs:373-374`.
- `html5ever` exposes `TreeBuilderOpts::exact_errors: bool` (`html5ever-0.40.1/src/tree_builder/mod.rs:48-50`, default `false` at `:74`) that controls whether all spec parse errors are reported. Since the `.dat` `#errors` section only requires the right *count*, the `#errors` count is checkable via `RcDom.errors` with `exact_errors: true`.

## The gate line (part 4)
- `scripts/gate.sh` prints `FMT ok` (line 68), `CLIPPY ok` (73), `TEST ok $counts` (99), the perf block (101-122), and the final line `echo "GATE ok tests=$counts perf=$perf"` (line 124).
- `$counts` is computed at lines 80-91 by a Python regex over `cargo test` output: `test result: ok\. (\d+) passed; (\d+) failed`, summed across every suite, printed as `<passed>/<passed+failed>`. A run it cannot parse is a hard failure (lines 92-98).
- R8 (`docs/REQUIREMENTS.md:20-21`) fixes the final line's grammar exactly to `GATE ok tests=<passed>/<total> perf=<ok|skipped|regressed>`. R10 (lines 23-29) governs `perf`.
- **Tension:** M2's exit text (`docs/MILESTONES.md:36`) wants "the html5lib pass count in the gate line", but R8 does not allow a new `html5lib=` field on the final `GATE ok` line. Two R8-compatible options: (a) fold the conformance suite into `cargo test` so its cases are already inside `tests=<passed>/<total>`, and additionally print a step line `CONFORMANCE ok html5lib=<passed>/<total>` before the final line (R8 says "one line per step" — this is a step, not the final line); or (b) amend R8 in T20 to add the field. Option (a) needs no requirement change.

## The smallest first harness (part 5)
- Adopt the **tree-construction `.dat` runner** first: it drives the exact `parse_document(RcDom::default(), ParseOpts::default())` path M0 already uses (`crates/meow-cli/src/lib.rs:9` import, `:36` call), needs no browser and no server, and was proven offline above.
- Minimum that proves something: read every `#data` in the 62 `.dat` files, parse, serialize the DOM to the `| <name ...>` / `"text"` format, compare byte-for-byte with `#document` (and optionally compare `| errors |` count with `#errors`), then report one `html5lib=<passed>/<total>` where total is 1973. One suite, one count.
- Data source: because html5lib-tests HEAD has no tree-construction, M2 must vendor the `.dat` files from WPT `html/syntax/parsing/resources/` (or pin a historical html5lib-tests commit that still had `tree-construction/`). Vendoring the 62 `.dat` files is ~1.3 MB.
- The tokenizer suite (6824 JSON cases) is a later, harder second harness: html5ever's public API is tree-level, so token-level output needs either a custom `TreeSink`/tokenizer hook or a separate tokenizer crate; it should not be the first harness.
- Skills for the M2 builders: none in the index targets html5lib/WPT specifically. Use the project's own `test-driven-development` and `anti-slop-coding` when writing the harness; no research-domain skill is needed at build time (this finding used `grounded-citations`).

OPEN QUESTIONS:
- Which commit to pin as the vendored data source: WPT `0f9391c` (2026-12-09, cloned here) vs a historical html5lib-tests commit that still carries `tree-construction/`. I did not check whether any historical html5lib-tests ref still has it.
- Whether the conformance count belongs on the `GATE ok` final line (needs an R8 edit in T20) or on a `CONFORMANCE ok` step line (works under R8 as written). T20/Architect should decide.
- Whether M2's own DOM serializes to the html5lib `| ` format byte-for-byte, or needs a test-only serializer; only one element/text case was exercised here, so attribute ordering, doctype, comment, and `<template>` contents are untested.
- Whether `exact_errors: true` reproduces the `#errors` count for every case (grounded in the source, not run).

REQUIREMENT CANDIDATES:
- The M2 conformance harness reads the 62 tree-construction `.dat` files and asserts a serialized-DOM match for each of the 1973 `#data` cases, reporting `html5lib=<passed>/1973`.
- `scripts/gate.sh` exits non-zero when any tree-construction case's serialized DOM differs from its `#document` block (a failing case fails the gate, not only the harness's own exit).
- `unshare -rn sh -c 'ip link set lo up && cargo test --workspace'` exits 0 with the conformance harness included, proving it needs no network (satisfies R19 for the new suite).
- The final gate line still matches R8's grammar `GATE ok tests=<passed>/<total> perf=<ok|skipped|regressed>`, with the conformance cases counted inside `tests=<passed>/<total>` and a preceding `CONFORMANCE ok html5lib=<passed>/<total>` step line.
- The conformance data source commit (WPT or html5lib-tests) is recorded next to the vendored `.dat` files, so the 1973 total is reproducible.
- The tokenizer suite is either runnable (6824 cases) and counted, or explicitly out of scope for M2 with the reason in DECISIONS.md.

NOT VERIFIED:
- The full-suite pass rate of html5ever (or M2's future DOM) on all 1973 tree-construction cases and all 6824 tokenizer cases — exactly one case was run (it matched, exit 0).
- That the rcdom serializer reproduces html5lib's `.dat` format for doctypes, comments, attributes (ordering/escaping), and `<template>` contents — only one `<button>"1"` case was exercised.
- Whether `wpt run` works under `unshare -rn` here with a preinstalled Firefox + geckodriver; not attempted (no driver present), and WPT was not installed.
- Whether any historical html5lib-tests ref still contains `tree-construction/`.
- The exact `#errors`-count match under `exact_errors: true` — grounded in the source (`RcDom.errors`, `TreeBuilderOpts::exact_errors`) but not executed.
- The effective-run count of 3904 (1931 unflagged cases × 2 script modes + 42 flagged) is arithmetic from the README rule, not a count I ran.

## Sources

[1] https://github.com/html5lib/html5lib-tests — html5lib-tests (cloned to ref/html5lib-tests, HEAD c5495c5, 2026-11-05)
[2] ref/html5lib-tests/README.md — "tree construction tests are now solely maintained on web-platform-tests"
[3] https://github.com/web-platform-tests/wpt — WPT (sparse partial clone of html/syntax/parsing to ref/wpt, HEAD 0f9391c, 2026-12-09)
[4] https://github.com/web-platform-tests/wpt/tree/master/html/syntax/parsing/resources — the tree-construction `.dat` files and their README
[5] https://api.github.com/repos/web-platform-tests/wpt — repo size (2.98 GB) and default branch (master)
[6] ref/html5lib-tests/tokenizer/README.md — the tokenizer `.test` JSON format
[7] html5ever 0.40.1 — `TreeBuilderOpts::exact_errors` (src/tree_builder/mod.rs:48-50,74)
[8] markup5ever_rcdom 0.40.1 — `RcDom.errors` and `parse_error` (src/lib.rs:353-354,373-374)
[9] scripts/gate.sh — the gate steps and the final line (68, 73, 80-99, 101-122, 124)
[10] docs/REQUIREMENTS.md — R8 (20-21), R10 (23-29), R19 (52-53)
[11] docs/MILESTONES.md — M2 exit text (36)