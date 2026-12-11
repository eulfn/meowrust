# Milestones

One milestone = one `/team` cycle, at most 8 tasks, in a fresh Hermes session. Never carry a milestone across
a compaction. Every milestone reports its numbers in docs/PROGRESS.md and its pass counts in the gate line.

Each milestone's full body and exit criteria are kept verbatim in
docs/archive/MILESTONES-history.md; the current state of each milestone is in docs/ALPHA.md.

## Alpha checklist -> milestone -> check

| alpha item (docs/HANDOFF.md) | milestone | how it is checked |
|---|---|---|
| type a URL and load it (http/https) | M3 | human step in docs/PROGRESS.md + `cargo test -p meow-nav --test history` + `cargo test -p meow-shell --test navigation` |
| render HTML + CSS readably | M2 | `scripts/headless_window.sh` renders a page; human step shows it |
| click links | M4 | `cargo test -p meow-shell --test interaction` + human step |
| back/forward/reload | M3 | `cargo test -p meow-nav --test history` + `cargo test -p meow-shell --test navigation` + human step |
| scroll | M4 | `cargo test -p meow-shell --test interaction` + human step |
| several tabs | M5 | `cargo test -p meow-shell --test tabs_forms` + human step |
| text input and simple forms | M5 | `cargo test -p meow-shell --test tabs_forms` + `cargo test -p meow-shell --test post_forms` + human step |
| basic JavaScript | M6 | `cargo test -p meow-js` + human step |
| does not crash on bad pages | M7 (first cut in M3) | the bad-page corpus test (`cargo test -p meow-shell --test bad_pages`); the `CONFORMANCE ok html5lib=<passed>/<total>` count is a parser regression guard, not the crash check |

Every alpha item is delivered by a milestone above and each names a command plus, where the item is visual
(windows, clicks, tabs), one explicit human step recorded in docs/PROGRESS.md — because the shell the roles run
in has no display (F007 §1).
