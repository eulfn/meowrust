# Project overview (archived 2026-12-15)

The M1-era overview (scope of the M1 research run). It is no longer maintained: what meowrust is now is in README.md, its state in docs/ALPHA.md.


## What it is
`meowrust` is a web browser written in Rust on top of existing engine crates rather than new engine code of
its own: html5ever for parsing, and later stylo/lightningcss for style, taffy for layout, parley for text,
vello or wgpu for paint, winit for the window, boa for JS. Functionality and performance come first; visual
polish is not a goal.

## Who uses it
One user (eulfen) on Linux, CLI first. The GUI shell arrives at M6.

## Scope of this run
M1 — research and architecture. No engine code in `src/` beyond one fix to `meow-net`. The run:
- Decides the stack for everything after M0: build on Blitz (blitz-dom/blitz-html) or assemble our own from
  html5ever, stylo/lightningcss, taffy, parley, vello/wgpu and winit. Picks the JS engine and the conformance
  targets.
- Records crate facts (version, release date, licence, MSRV) in `docs/findings/`, with `cargo info` as the source.
- Builds a throwaway Blitz spike under `ref/` (gitignored) and records build time, peak RSS, parse+layout time and
  whether it renders on this laptop.
- Writes docs/ARCHITECTURE.md and the stack decision in docs/DECISIONS.md, and rewrites M2–M5 for the chosen route.
- Closes the `meow_net` 10 MiB body-limit known issue with a named cap and a clear error (R23).

## Non-goals for M1
Any engine code (own DOM, style, layout, paint, window, JS). Those start at M2, sized by this run's decision.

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