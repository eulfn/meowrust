# meowrust

A web browser in Rust built on existing engine crates; functionality and performance first.

## Commands
- Build: `cargo build --workspace`
- Test: `scripts/gate.sh`
- Run: `cargo run -q -p meow-cli -- dump <url|file>`
- Run the window: `cargo run -p meow-shell -- <url|file> [--frames N]`; headless proof: `scripts/headless_window.sh`
- Gate: `scripts/gate.sh` (fmt, clippy -D warnings, test); `scripts/gate.sh -p <crate>`, `--perf`
- Bench: `scripts/bench.sh` (print), `scripts/bench.sh --save` (write bench/baseline.json)

## Layout
- `crates/meow-net` — fetch a URL or read a local file, and decode those bytes to text with the document's
  declared encoding. No HTML parsing, no stdout.
- `crates/meow-cli` — the `meow` binary: argv, html5ever parse, DOM tree print, title.
- `crates/meow-shell` — the browser window: a Blitz window (blitz-shell + anyrender_vello on winit/wgpu) that
  loads a page through `meow-net`; `--frames N` makes it runnable with no interactive session.
- `scripts/` — gate, bench, the headless window proof, page generators, workflow selftest. `bench/` — fixture
  pages and baseline; `bench/out/` is generated and gitignored.
- `docs/` — requirements, plan, architecture, decisions, milestones, findings, progress, known issues.
- `ref/` — reference source clones, gitignored, never inside `src/`.

## Conventions
- Rust 1.99.0 stable, edition 2024, one workspace with `members = ["crates/*"]`.
- rustfmt defaults; clippy must be clean under `-D warnings` (the gate enforces both).
- Errors are `Result` with one error enum per crate; user input never panics. Exit codes: 0 ok, 1 target
  unreadable (for `meow-shell`, also the window cannot start), 2 usage.
- No `unsafe` unless the task says so. No dependency without a finding and a DECISIONS.md entry.

## Working agreement
- One milestone = one `/team` cycle with **at most 8 tasks**. Each new milestone starts in a **fresh Hermes
  session** (`/team continue`). Never carry a milestone across a compaction.
- One task = one crate or module, roughly under 300 changed lines, one check command.
- **No claim without gate output.** A task is accepted only when the Orchestrator ran `scripts/gate.sh` itself
  with exit 0. The commit message ends with the `GATE ok ...` line.
- At most **2 Developers in parallel** (`T batch --parallel 2`), and only on different crates, and only when
  no build edge (path dependency) runs between them.
- New dependencies only through a Researcher finding: version checked with `cargo info`, last release date,
  and license. Pin it in the workspace `Cargo.toml` and record it in `docs/DECISIONS.md`.
- Reference source code is cloned into `ref/` (gitignored) and never into `src/`.
- Read `docs/ARCHITECTURE.md` and `docs/IMPLEMENTATION_PLAN.md` before changing code. Every change is covered
  by a test that exits 0; never edit a test to make it pass.
- Log design choices in `docs/DECISIONS.md` and open problems in `docs/KNOWN_ISSUES.md`.
