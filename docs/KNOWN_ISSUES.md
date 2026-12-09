# Known issues

`- <issue> | <severity> | found by (role/task) | <status>`

- clippy was not installed on this machine; the gate needs it. Installed with `rustup component add clippy`
  (0.1.99) during Phase 0. A fresh machine or a new toolchain needs that component before `scripts/gate.sh`
  can pass. | minor | Orchestrator, Phase 0 | fixed locally, gate now depends on it
- `scripts/gate.sh --bootstrap` lets the gate pass a tree with no workspace manifest (needed once, for T1's
  selftest). It must never be used once Cargo.toml exists; nothing enforces that yet. | minor | Orchestrator,
  Phase 0 | open
- The plan asks for 2 Developers in parallel in M0, but `crates/meow-cli` path-depends on `crates/meow-net`,
  so T3 and T4 run in sequence. Parallel batching only pays off for tasks with no build edge between them.
  | minor | Orchestrator, Phase 0 | to confirm during M0, then fold into the WORKFLOW_LOG changes
- The 10% perf tolerance in R10 is untested against the noise of this laptop. The first real regression check
  happens at M1; if it flaps, the fix is more repetitions, not a looser threshold. | minor | Orchestrator,
  Phase 0 | open
- `meow_net::fetch` reads the body with ureq's `read_to_vec()`, whose default cap is 10 MiB. Real pages above
  that will fail as a `Transport` error rather than being fetched. | minor | T3 Developer | open, revisit
  before M1 fetches live sites
- T3's first run ended `ok:false` on a file-rule violation: it created `Cargo.lock`, which the plan line did
  not list. The lockfile is legitimate (a workspace with binaries commits it) and the brief had asked for it,
  so the fix was to add `Cargo.lock` to T3's `files:` and keep the tree, not to revert it. | minor |
  Orchestrator, T3 | fixed in the plan line, recorded in docs/WORKFLOW_LOG.md
- **The `--perf` comparison is not reproducible on this machine.** Same binary, `parse/large`: 73-90 ms
  within one burst of 8 runs, 58-111 ms across three `bench.sh` runs minutes apart, at load 3.5-6.8 on 8 CPUs.
  `peak_kib` is stable (±2%). So a 10% wall-clock rule fails on noise, and the committed baseline
  (`parse/large 47.49 ms`, a quiet moment) will look regressed most of the time. Options are in
  docs/WORKFLOW_LOG.md; it changes what R10 means, so it waits for the user. | major | T5, T8, Orchestrator |
  open, decide before M1
- `parse/medium` is ~5-8 ms, short enough that scheduler jitter dominates even with min-of-5. Judging that
  key will stay flaky until either the page grows or the benchmark measures A/B inside one process. |
  minor | T8 | open, fold into the M8 methodology
- `meow dump` matches `<title>` by local name only, so an `<svg><title>` that appears earlier in the document
  would be reported as the page title. Nothing in `bench/pages/` does this. | minor | T4 | open, revisit when
  the DOM gets its own type in M2
- A text node containing a newline or a `"` breaks R6's "one node per line": `printf '<p>a\nb</p>' | meow dump -`
  prints `"a` then an unindented `b"`, and quotes are not escaped. Fix: escape `\n`, `"` and `\` inside the
  quoted text, plus a test for each. Ten tests pass because none covers it. | minor | Reviewer (T6) | open,
  M2 replaces `markup5ever_rcdom` with our own DOM, fix it there
- `scripts/bench.sh:3` says "minimum of 5 runs minus the warm-up" while the code takes the minimum of the four
  runs after the warm-up (`walls[1:]`). The docs state it correctly. | minor | Reviewer (T6) | open, comment
  only
- `gate.sh --perf` with no `bench/baseline.json` runs the bench, reports `perf=skipped` and exits 0, so a
  deleted or missing baseline passes silently. Worth a `GATE fail no baseline` when `--perf` was asked for.
  | minor | Reviewer (T6) | open, decide together with R10