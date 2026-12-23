# meowrust

> **Development stopped in December 2026.** This repository is kept to be read. Nothing will be fixed any more, security holes
> included, so please do not use it for everyday browsing.
>
> There are two browsers in it. The newer one is in `browser/` and is built on [Servo](https://servo.org):
> `cd browser && cargo build --release`, then `./target/release/meowrust`. The rest of this page is about the older one, `meow-shell`.

A web browser in Rust, built on existing engine crates (Blitz for style, layout and painting, html5ever for
parsing, QuickJS for scripts) rather than new engine code. It opens a window, loads `http(s)` addresses and
local files, and has the things a browser needs to be usable: tabs, back/forward/reload, page find, page
zoom, bookmarks, a history page, downloads, forms, cookies per site, a certificate page you can overrule, and
a working subset of JavaScript. `meow dump` prints a page's parsed tree without a window.

It is an alpha: functionality and performance first, visual polish not a goal. Expect pages that look wrong
and features that are missing.

**Using it — build, start, every shortcut, what does not work: [docs/USER_GUIDE.md](docs/USER_GUIDE.md).**
It is written for someone who is not a programmer.

**Where it stands: [docs/ALPHA.md](docs/ALPHA.md)** — what alpha means, the feature checklist with the test
behind each line, and what is left before an alpha 1 tag. Open problems are in
[docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md); what is left before a tag is at the end of docs/ALPHA.md.

## Start the browser

```sh
cargo build --release                 # once; the first build takes a while
./target/release/meow-shell           # the start page, and the tabs of your last run
./target/release/meow-shell example.com
./target/release/meow-shell ~/notes/page.html
```

The window needs a display server (Wayland or X11) and a graphics adapter wgpu can use. With neither, the
program prints one `meow-shell: …` line saying why and exits 1. The address bar is the window title: Ctrl+L,
type, Enter. The full keyboard list is in the user guide.

## Build, test, run

```sh
cargo build --workspace
scripts/gate.sh                    # the definition of done: fmt, clippy -D warnings, tests
scripts/gate.sh -p meow-shell      # the same, one crate
scripts/gate.sh --perf             # adds the bench and the regression check
bash scripts/headless_window.sh    # proves the window renders with no screen: starts its own weston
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
$ scripts/bench.sh             # an example run; every number varies with the machine and its load
stage=load page=small wall_ms=0.95 peak_kib=11816 runs=5
stage=load page=medium wall_ms=0.91 peak_kib=12116 runs=5
stage=load page=large wall_ms=1.38 peak_kib=12012 runs=5
stage=parse page=small wall_ms=1.03 peak_kib=11772 runs=5
stage=parse page=medium wall_ms=5.35 peak_kib=11944 runs=5
stage=parse page=large wall_ms=56.98 peak_kib=22832 runs=5

$ scripts/bench.sh --save     # record bench/baseline.json
```

`load` is `meow-net` alone, reading the page file (no network); `parse` is the whole `meow dump` over a 1 MiB
page. `wall_ms` is the minimum of four runs after a warm-up, `peak_kib` the peak RSS. `scripts/gate.sh --perf`
judges `parse/large` peak RSS at 10 % and the `wall_ms` of `text/medium`, `text/large`, `style/large` and
`layout/large` at 3× (or +20 ms, whichever is larger), because wall clock on this laptop swings 1.2–1.9×
between runs (docs/WORKFLOW_LOG.md); the other numbers are recorded, not judged.

## Layout

```
crates/meow-net          fetch a URL or read a local file, decode it to text, cookies, the HTTP cache,
                         the public suffix list; no HTML, no stdout
crates/meow-nav          URLs and the address parser, history, view kinds (page/text/image), the
                         one-renderer error and certificate pages, the download decision
crates/meow-shell        the window: Blitz + anyrender_vello on winit/wgpu, tabs, the address entry,
                         find, zoom, the colour scheme, the session, the bookmarks and history store
crates/meow-js           QuickJS behind the page: the DOM bindings, the prelude, timers, fetch,
                         storage, the script budget
crates/meow-cli          the `meow` binary: argv, html5ever parse, tree print, title
crates/meow-corpus       the bad-page corpus and its tests
crates/meow-conformance  the html5lib tree-construction and tokenizer suites
crates/meow-css-smoke    a CSS smoke test over the style path
scripts/                 gate.sh, bench.sh, perf_compare.py, headless_window.sh, compat_survey.sh
                         (25 real sites), exit_loop.sh, release.sh, docs_check.sh, check_doc_tests.sh,
                         gen_pages.py, gen_scale_pages.py, gen_bench_variants.py, tests/workflow_selftest.sh
bench/                   pages/{small,medium,large}.html fixtures, baseline.json
docs/                    requirements, architecture, decisions, milestones, findings, known issues
ref/                     reference source clones, gitignored, never inside src/
```

## Docs

- docs/USER_GUIDE.md — build, start, every shortcut, what works, what does not.
- docs/REQUIREMENTS.md — the contract, R1–R33.
- docs/INSTALL.md — installing a release tarball for one user, without root.
- docs/ARCHITECTURE.md — the crates, the data flow, the failure modes.
- docs/DECISIONS.md — why each engine, and why the gate works the way it does.
- docs/KNOWN_ISSUES.md — the open defects, with what a user sees and what a fix would touch.
- docs/findings/ — measurements on real pages and on the engines (F000–F015).
- docs/WORKFLOW_LOG.md — the M0 pilot's record (2026-12-09), kept for its wall-clock noise numbers.
- docs/archive/ — retired docs and the history moved out of the docs above.
- docs/ALPHA.md — alpha exit criteria, feature status with tests, what is left before a tag.
- CONTRIBUTING.md — conventions and the working agreement for anyone changing code here.