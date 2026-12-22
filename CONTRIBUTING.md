# meowrust

A web browser in Rust, built on existing engine crates (Blitz for style, layout and paint; html5ever; QuickJS
through rquickjs; ureq + rustls). Functionality and performance first; visual polish is not a goal.

## Crates
- `meow-net` — every byte that enters: HTTP(S) and local files, decoding by declared encoding, cookies, the
  HTTP cache, HSTS, the sub-resource provider Blitz calls. No HTML, no stdout.
- `meow-nav` — window-free navigation: what a typed address means, history, load errors and error pages,
  view kinds (page, text, image), the download decision.
- `meow-js` — JavaScript per document: QuickJS, the DOM bindings and prelude, events, timers, fetch,
  storage, the script budgets.
- `meow-shell` — the browser window (blitz-shell + anyrender_vello on winit/wgpu): tabs, address entry,
  find, zoom, session, bookmarks, history. `--frames N` runs it with no interactive session.
- `meow-cli` — the `meow dump <url|file>` debug tool: html5ever tree and title.
- `meow-corpus`, `meow-conformance`, `meow-css-smoke` — tests only: hostile pages, the html5lib suites,
  CSS layout boxes.
- `vendor/fontique` — fontique with a fallback-cache fix (`vendor/fontique/VENDORED.md`), outside the workspace.

## Commands
- Done = `scripts/gate.sh` prints `GATE ok ...` (fmt, clippy `-D warnings`, tests, docs and conformance
  checks) and `bash scripts/headless_window.sh` prints `PROVED`.
- Conformance data: the gate fetches it into the gitignored `ref/` when it is missing (D512); to fetch it ahead,
  run `bash scripts/fetch-conformance-ref.sh` once with network access (`--replace` moves a copy at another
  commit aside). Offline, `MEOW_ALLOW_SKIP=1` skips the conformance step.
- One test file: `cargo test --workspace --test shell -- <file>::` (`--test js` for meow-js; the other crates' files are
  programs of their own: `--test <file>`). Not `-p`: it builds every crate again. A new file in meow-js's or
  meow-shell's `tests/` goes on the list in `tests/all.rs`: `scripts/test_modules.sh` writes it.
- Bench: `scripts/bench.sh`; `scripts/gate.sh --perf` compares it with `bench/baseline.json`.
- Run: `cargo run -p meow-shell -- <url|file>`; `cargo run -q -p meow-cli -- dump <url|file>`.

## Conventions
- Rust 1.99, edition 2024, one workspace (`crates/*`); rustfmt defaults; clippy clean under `-D warnings`.
- One error enum per crate; user input and page content never panic. Exit codes: 0 ok, 1 target unreadable
  or the window cannot start, 2 usage.
- No `unsafe` unless the task says so. A new dependency needs a version, release date and licence checked with
  `cargo info`, a pin in the workspace `Cargo.toml`, and a `docs/DECISIONS.md` entry.
- Anything a page can trigger is bounded: loops, retries, recursion, growth. Existing caps (body size, DOM
  nodes, depth, script budgets, timeouts) are never raised or bypassed; cookies, storage and certificate trust
  stay with their own site. A test proves a hostile page cannot do it.
- Design choices go in `docs/DECISIONS.md` (one titled entry, appended); open problems in
  `docs/KNOWN_ISSUES.md`. In code comments name a decision by its title, not its number.
- Reference sources live in `ref/` (gitignored), never in `src/`.

## Working agreement (the Rules typed with each task win over this file)
- One task = one crate or module, under ~300 changed lines, a failing test first, then the fix. Never edit a
  test to make it pass.
- Branch from `origin/staging` in your own checkout. Heavy commands (gate, headless, full `cargo test`) run
  through the laptop's build lock; never set `CARGO_BUILD_JOBS`, `-j` or `CARGO_TARGET_DIR`.
- Commit with a `users.noreply.github.com` email, the `GATE ok ...` line last, no attribution trailers. Never push
  or merge.
- automerge gates finished branches and merges them into `staging`; a reviewer reviews each merge; `main`
  moves only to reviewed merges. Nothing reaches `main` by hand.
