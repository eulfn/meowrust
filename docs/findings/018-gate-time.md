# F018: where the gate's ~400 s go

Measured 2026-12-16 on a clean `origin/staging` (`2212190`) in `/home/eulfen/meowrust-wt-lith`,
one `bash ~/orch/build-lock.sh` acquisition for the whole run. i5-1135G7 (8 threads), Debian 13,
rustc 1.99.0, `~/.cargo/config.toml` sets `[build] jobs = 8` and `RUST_TEST_THREADS = "8"`.

## The steps

First one full `bash scripts/gate.sh` on the freshly checked-out tree (the warm run a worker pays when
its target directory is stale by a branch), then `touch crates/meow-js/src/lib.rs` and every step in
gate order, timed on its own:

| step | command | seconds |
| --- | --- | ---: |
| warm gate (clean tree, unmeasured split) | `bash scripts/gate.sh` | 440.77 |
| fmt | `cargo fmt --all --check` | 0.54 |
| clippy | `cargo clippy --locked --workspace --all-targets -- -D warnings` | 3.29 |
| build | `cargo test --locked --workspace --no-run` | 123.96 |
| **run** | `cargo test --locked --workspace` (already built) | **226.89** |
| vendored fontique | `cargo test --locked -p fontique --lib` | 1.67 |
| conformance | `cargo run -q --locked --bin meow-conformance` | 1.00 |
| docs | `bash scripts/docs_check.sh docs/ALPHA.md` | 0.25 |
| doc tests exist | `bash scripts/check_doc_tests.sh` | 0.01 |

Staged total 357.6 s. The warm 440.77 s is 83 s more than the staged sum; the warm run also builds,
and I could not split its build from its run (that is the one number this measurement does not carry).

So after one crate is touched, a gate is **35 % build and 63 % running built test binaries** — clippy,
fmt, conformance, fontique and the text checks together are 6.8 s. The suspicion from
`hermes/it-one-binary-net` holds: running is the cost, not linking.

## The run, binary by binary

`cargo test --workspace` runs **163 test binaries one after another** (152 integration, 11 unit), every
line stamped with `date +%s.%N`, each binary's time being its `Running …` line to its `test result:`
line. Sum of the binaries 223.8 s; cargo's own overhead 3.0 s.

The 20 slowest binaries, with the tests inside the first five timed one thread at a time:

| # | binary | s |
| --- | --- | ---: |
| 1 | `meow-js` `tests/page_refill_hidden.rs` | 33.09 |
| 2 | `meow-corpus` `tests/corpus.rs` | 25.09 |
| 3 | `meow-corpus` `tests/js_corpus.rs` | 23.04 |
| 4 | `meow-js` `tests/script_budget.rs` | 20.29 |
| 5 | `meow-js` `tests/page_refill.rs` | 14.15 |
| 6 | `meow-js` `tests/events.rs` | 11.26 |
| 7 | `meow-shell` `tests/form_snapshot_cost.rs` | 7.18 |
| 8 | `meow-shell` `tests/depth_reconstruction.rs` | 7.06 |
| 9 | `meow-js` `tests/tree_walker.rs` | 6.05 |
| 10 | `meow-js` `tests/dom.rs` | 5.23 |
| 11 | `meow-shell` `tests/fuzz_build.rs` | 5.14 |
| 12 | `meow-net` `tests/cookies.rs` | 5.13 |
| 13 | `meow-shell` `tests/window_path.rs` | 5.02 |
| 14 | `meow-shell` `tests/script_depth.rs` | 4.52 |
| 15 | `meow-shell` `tests/depth_scan.rs` | 3.22 |
| 16 | `meow-shell` `tests/bad_pages.rs` | 2.78 |
| 17 | `meow-net` unittests `src/lib.rs` | 2.39 |
| 18 | `meow-shell` `tests/subresource_urls.rs` | 2.13 |
| 19 | `meow-shell` `tests/deep_pages.rs` | 2.07 |
| 20 | `meow-css-smoke` `tests/layout.rs` | 1.97 |

Top 20 = 186.8 s = **83 % of the run**. The other 143 binaries total 37.0 s, median 0.14 s, mean 0.26 s.

Inside the first five, one thread, seconds between consecutive `test … ok` lines:

| binary | test | s |
| --- | --- | ---: |
| `page_refill_hidden` | `the_idle_refill_stops_while_hidden_and_comes_back_when_visible` (the only test) | 33.23 |
| `corpus` | `generated_nesting_at_max_depth` | 31.65 |
| `corpus` | `generated_deep_list_nesting` | 22.30 |
| `corpus` | `generated_text_1mb` | 9.31 |
| `corpus` | `generated_deep_div_nesting` | 4.91 |
| `corpus` | `generated_deep_inline_nesting` | 3.33 |
| `js_corpus` | `j5_8000_js_nesting_just_under_the_limit_does_not_crash` | 8.12 |
| `js_corpus` | `j5_9000_js_nesting_over_the_limit_is_refused_and_does_not_crash` | 7.66 |
| `js_corpus` | `j4_ten_endless_scripts_end_within_the_limit` | 5.11 |
| `script_budget` | `a_stalled_script_batch_gives_up_at_its_deadline` | 20.12 |
| `page_refill` | `switching_a_hidden_page_visible_brings_its_refill_back` | 14.17 |
| `page_refill` | `a_page_that_used_its_budget_answers_again_after_idling` | 10.08 |
| `page_refill` | `a_page_hidden_with_budget_banked_still_runs_its_slice` | 2.10 |

The first, fourth and fifth binaries are **waiting on the wall clock**, not computing: the refill tests
`std::thread::sleep(Duration::from_secs(8))` three times (`crates/meow-js/tests/page_refill_hidden.rs:31`,
`crates/meow-js/tests/page_refill.rs:31`) and accept whatever the earn is past a 500 ms threshold, and
the script-budget test holds a fetch for 20 s against a 15 s deadline (`crates/meow-js/tests/script_budget.rs:197`).
The corpus binaries are CPU-bound and already parallel inside their own process (26 tests, 25.09 s wall
while the two slowest alone are 31.65 + 22.30 s one-threaded).

Suspects checked and their measured weight: `RUST_TEST_THREADS = "8"` is already set in
`~/.cargo/config.toml`, so each binary's tests run in parallel; `window_path.rs` is the one test that
starts a headless weston and it costs 5.02 s; `cargo test` starts every binary itself — 163 process
startups at 0.26 s mean are already inside the 37.0 s of the small binaries.

## The three changes with the biggest expected gain

Estimated from the numbers above; each needs its own measurement after it lands.

1. **Merge the three wall-clock `meow-js` binaries into one.** `page_refill_hidden` (33.09 s),
   `page_refill` (14.15 s) and `script_budget` (20.29 s) are three processes whose tests mostly
   sleep; in one harness the eight threads overlap them and the wall time is the longest test, about
   33 s — **expected save ≈ 35 s per gate**. This is the `it` pattern `hermes/it-one-binary-net`
   proved (17 meow-net files → one binary, no test changed).
2. **Cut the 8 s idles.** Each `sleep(8)` buys a refill that is then checked against 500 ms (visible)
   or 100 ms (hidden); 4 s of idle still earns about 1 s of JS, twice the threshold, and the hidden
   check only needs zero — the thresholds stay, the wait halves. Three sleeps in
   `page_refill_hidden`, two tests × several sleeps in `page_refill` — **expected save ≈ 20–25 s**.
   Half the gain of 1 is had without 2, so do both; under load the margin must be re-checked, since
   the earn is wall-clock based.
3. **One `it` binary per crate for the small files.** 152 integration binaries, median 0.14 s, 37.0 s
   for the 143 outside the top 20 — nearly all of it process startup around a few tests. Bound them as
   `tests/it/main.rs` with one `mod` per file (the meow-net branch already does this for its 17):
   one startup per crate, all its small tests parallel — **expected save ≈ 20–25 s per gate**, plus
   the link side the other finding measured.

Together ≈ 75–85 s off a 227 s run, i.e. the worker's gate sheet from ~440 s to ~360 s, and every one
of those seconds is a second off the queue for the other four workers. Piping the 57 meow-js files and
66 meow-shell files through one binary each is also the change that keeps the count from growing.

Not split: the warm run's 83 s beyond the staged sum (build vs run inside `gate.sh`'s own test step).
No code changed in this task.
