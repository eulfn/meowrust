# Project overview

## What it is
`meowrust` is a web browser written in Rust on top of existing engine crates rather than new engine code of
its own: html5ever for parsing, and later stylo/lightningcss for style, taffy for layout, parley for text,
vello or wgpu for paint, winit for the window, boa for JS. Functionality and performance come first; visual
polish is not a goal.

## Who uses it
One user (eulfen) on Linux, CLI first. The GUI shell arrives at M6.

## Scope of this run
Phase 0 (the workflow that will carry months of work) and the M0 pilot:
- `scripts/gate.sh`, `scripts/bench.sh`, bench pages, docs, AGENTS.md working agreement.
- A Cargo workspace with two crates: `meow-net` (fetch a URL or read a local file, return bytes) and
  `meow-cli` (`meow dump <url|file>` prints the DOM tree and the `<title>`).
- The first `bench/baseline.json`.

## Non-goals for M0
CSS, style resolution, layout, text shaping, paint, windowing, tabs, history, JS, and conformance suites.
Those start at M1 and are listed in docs/MILESTONES.md.

## Constraints
- Rust 1.99.0 stable, edition 2024. One workspace, `crates/*`.
- Dependencies only through a Researcher finding (version, release date, license), pinned in the workspace
  `Cargo.toml` and recorded in docs/DECISIONS.md.
- The machine has rustfmt and clippy (clippy installed by hand this session) but no GNU `time` and no
  `hyperfine`; the bench must not need them.
- The test suite must pass with no outbound network (`unshare -rn`).
- Reference source code is cloned into `ref/` (gitignored) and never into `src/`.

## Success criteria
- `scripts/gate.sh` exits 0 on the M0 tree.
- `meow dump bench/pages/small.html` prints the tree and the page's title.
- The first `bench/baseline.json` is committed.
- docs/WORKFLOW_LOG.md measures the pilot and lists at most 3 workflow changes before M1.