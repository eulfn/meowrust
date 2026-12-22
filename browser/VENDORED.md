# The browser on Servo

Decided in `docs/DECISIONS.md`, "The new browser is built on Servo". This folder is a Cargo workspace of its own:
`../crates` uses the same style crate (`stylo`) with other features, and one workspace would mix them.

- Engine: the `servo` crate 0.9.0 from crates.io, pinned.
- Window: `src/` is `ports/servoshell` of https://github.com/servo/servo, tag v0.9.0, commit
  d3c09dcb1e33f1106af961a2bb2e9db953b1edf8, copied on 2026-12-22. MPL-2.0: each file keeps its notice, the text is in
  `LICENSE-MPL-2.0`, and this package has the same licence. Not copied: `egl/` and `platform/` (Android, OpenHarmony,
  Windows). Those systems' lines inside the copied files are left alone, to keep the next update small.
- The commit "browser: servoshell v0.9.0 as it is" has the files unchanged. What we changed since:
  `git log -p <that commit>.. -- browser`.

Build: `cd browser && cargo build --release`. The first build takes about 11 minutes and 9 GB of memory on the
owner's laptop, later ones seconds. `scripts/gate.sh` checks this folder when a branch changes it.
