# meowrust

A web browser in Rust, built on existing engine crates (Blitz for layout and painting, html5ever, QuickJS for
scripts) rather than new engine code. It has a window, links, history, tabs, simple forms and basic JavaScript;
`meow dump` prints a page's parsed tree without a window.

**Using it: [docs/USER_GUIDE.md](docs/USER_GUIDE.md)** (build, keyboard shortcuts, what works, what does not, how
to report a bug).

**Where it stands: [docs/ALPHA.md](docs/ALPHA.md)** (what alpha means, the feature checklist with the test behind each
line, and what is left before an alpha 1 tag).

Functionality and performance first; visual polish is not a goal. The roadmap is docs/MILESTONES.md and the open
problems are in docs/KNOWN_ISSUES.md.

## Build, test, run

```sh
cargo build --workspace
scripts/gate.sh                    # the definition of done: fmt, clippy -D warnings, tests
scripts/gate.sh -p meow-cli        # the same, one crate
scripts/gate.sh --perf             # adds the bench and the regression check
```

`cargo run -q -p meow-cli -- dump <url|file>` prints the tree of a local file or an http(s) URL. Exit codes:
0 ok, 1 the target could not be read, 2 usage.

```sh
$ ./target/release/meow dump bench/pages/small.html
  !doctype html
  <html lang="en">
    <head>
      <meta charset="utf-8">
      <title>
        "meowrust bench: small"
      ...
title: meowrust bench: small

$ ./target/release/meow dump https://example.com/
  !doctype html
  <html lang="en">
    <head>
      <meta charset="utf-8">
      ...
title: Example Domain
```

## Bench

```sh
$ scripts/bench.sh
stage=load page=small wall_ms=0.95 peak_kib=11816 runs=5
stage=load page=medium wall_ms=0.91 peak_kib=12116 runs=5
stage=load page=large wall_ms=1.38 peak_kib=12012 runs=5
stage=parse page=small wall_ms=1.03 peak_kib=11772 runs=5
stage=parse page=medium wall_ms=5.35 peak_kib=11944 runs=5
stage=parse page=large wall_ms=56.98 peak_kib=22832 runs=5

$ scripts/bench.sh --save     # record bench/baseline.json
```

`load` is `meow-net` alone, reading the page file (no network); `parse` is the whole `meow dump` over a 1 MiB
page. `wall_ms` is the minimum of four runs after a warm-up, `peak_kib` the peak RSS. Read docs/WORKFLOW_LOG.md before trusting the comparison:
wall clock on this laptop swings 1.2–1.9× between runs, so the 10 % rule can fire on noise.

## Layout

```
crates/meow-net   fetch a URL or read a local file, return bytes; no HTML, no stdout
crates/meow-cli   the `meow` binary: argv, html5ever parse, tree print, title
scripts/          gate.sh, bench.sh, release.sh, perf_compare.py, gen_pages.py, tests/workflow_selftest.sh
bench/            pages/{small,medium,large}.html fixtures, baseline.json
docs/             requirements, architecture, decisions, milestones, progress, findings, workflow log
ref/              reference source clones, gitignored, never inside src/
```

## Docs

- docs/REQUIREMENTS.md — the contract, R1–R22.
- docs/INSTALL.md — installing a release tarball for one user, without root.
- docs/ARCHITECTURE.md — the two crates, the data flow, the failure modes.
- docs/DECISIONS.md — why ureq, why html5ever, why the gate works the way it does.
- docs/WORKFLOW_LOG.md — what the pilot cost and what it got wrong.
- docs/ALPHA.md — alpha exit criteria, feature status with tests, what is left before a tag.
- AGENTS.md — conventions and the working agreement for anyone (or anything) changing code here.
