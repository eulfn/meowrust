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