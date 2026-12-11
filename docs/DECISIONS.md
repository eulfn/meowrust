# Decisions

## D1: One Cargo workspace, crates in `crates/*`, edition 2024
Alternatives rejected: one crate with modules (hides the boundary between fetching and rendering, which M1
needs); separate repos per crate (no shared lockfile, slow).
Why: a workspace pins every dependency once, `cargo fmt/clippy/test --workspace` cover everything in one
gate, and `members = ["crates/*"]` means a new crate needs no edit to the root manifest.
Date: 2026-12-09.

## D2: `scripts/gate.sh` is the only definition of done
Alternatives rejected: cargo commands in AGENTS.md the reader has to remember; a Makefile (another tool
without adding anything).
Why: one command that fails loudly beats a documented convention nobody runs. Every plan line from T3 on
uses it as `check:`. T1 and T2 deviate on purpose: T1 writes the gate, so it is checked by
`scripts/tests/workflow_selftest.sh` (which drives the gate in temporary directories), and T2's check is
`cargo info` because it is research, not code.
Date: 2026-12-09.

## D3: Peak RSS measured with `python3 resource.getrusage`, not `/usr/bin/time -v`
Alternatives rejected: GNU `time` (not installed: `/usr/bin/time` is absent), `hyperfine` (not installed),
bash's `time` keyword (no RSS, no `-v`).
Why: the plan says use only what is installed. `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss` after waiting
for one child is that child's peak RSS in KiB, and python3 is present.
Date: 2026-12-09.

## D4: Fetch with ureq 3.6.0 (decided in T2)
Alternatives rejected: `reqwest` 0.13.5 (blocking reqwest still runs tokio internally, and its defaults pull
hyper/h2/tower-http: 137 crates against ureq's 38); `minreq` 3.0.0 and `attohttpc` 0.32.0 (lighter but no
reason to prefer them for a browser's fetch path).
Why: three reasons that matter to this project. It is blocking with no async runtime (M0 is a one-page CLI).
It is ~100 crates lighter, which matters because M1 adds stylo/taffy/parley/vello to the same workspace. And
it reports 4xx/5xx as `Err` by default (`http_status_as_error` defaults to true), which is exactly what R4
requires — reqwest returns `Ok` for a 404, so a later edit can silently drop the `error_for_status()` call
that R4 depends on. Its default TLS is rustls with the aws-lc-rs provider (a C dependency; cmake and gcc are
present on this machine and it built).
Fallback if 3.6.0 misbehaves: 3.5.2 (2026-11-12).
Version 3.6.0, released 2026-12-05, MIT OR Apache-2.0, MSRV 1.85 (`cargo info` + crates.io versions API).
Full evidence: docs/findings/001-fetch-and-parse-crates.md.
Date: 2026-12-09.

## D5: Parse with html5ever plus markup5ever_rcdom
Alternatives rejected: a hand-written parser (not browser-grade, wasted months); `scraper` (wraps html5ever
with a selector API we do not need yet); `tl` (faster but not the html5 spec parser).
Why: html5ever is the Servo parser behind real browsers and the M1 stack will need its tree anyway. Probed
working on this machine before planning (docs/findings/000-environment.md): `parse_document(RcDom::default(),
Default::default()).from_utf8().read_from(&mut bytes)` then walking `NodeData`. `markup5ever_rcdom` calls
itself "basic, unsupported" — acceptable for a CLI tree dump, revisit when the DOM gets a real owner in M2.
Versions: html5ever 0.40.1, released 2026-09-14, MIT OR Apache-2.0, MSRV 1.85; markup5ever_rcdom
0.40.1+unofficial, released 2026-11-05, MIT OR Apache-2.0, MSRV 1.85 (`cargo info` plus the crates.io
versions API; evidence in docs/findings/001-fetch-and-parse-crates.md).
Date: 2026-12-09.

## D6: Hand-rolled argv parsing in M0, no `clap`
Alternatives rejected: `clap` (one dependency for two positional tokens; it earns its place when the shell
arrives at M6).
Why: `meow dump <target>` plus a usage line is 20 lines of `std::env::args`.
Date: 2026-12-09.

## D7: The offline proof is a network namespace, not a proxy setting
Alternatives rejected: `cargo test --offline` (proves the crate cache, not that the tests avoid the
network); an unroutable `http_proxy` (only covers what honours it).
Why: `unshare -rn sh -c 'ip link set lo up && cargo test --workspace'` was verified this session to block
outbound traffic while leaving loopback working, which is exactly R19.
Date: 2026-12-09.

## D8: Reference source lives in `ref/`, gitignored
Alternatives rejected: vendoring reference sources into `src/` (licence soup, and cargo would try to build
them).
Why: reading a real implementation is the fastest way to get parsing/layout right; keeping it out of the
tree keeps the repository ours.
Date: 2026-12-09.

## D9: Decode with `encoding_rs` 0.8.44 before html5ever sees the bytes
Alternatives rejected: html5ever's own tokenizer emitting `EncodingIndicator` (the public `Parser` discards it,
so it would mean a lossy first pass, a re-decode and a second parse); `chardetng` statistical detection
(contradicts R22's deterministic order); leaving it broken until M2 (a `windows-1252` page is not an edge case
on the web).
Why: html5ever 0.40.1 has no byte entry point except `from_utf8`, which is lossy by design, and its
`extract_a_character_encoding_from_a_meta_element` is `pub(crate)`. `encoding_rs` is the crate the Encoding
Standard is written from: BOM via `for_bom`, label lookup via `for_label` (unknown label -> `None`), decode via
`decode` with U+FFFD on malformed input. Order: BOM, then the HTTP `Content-Type` charset (added after M0, read
with ureq's `Body::charset()`), then a prescan of the first 1024 bytes for `<meta
charset>`/`http-equiv=content-type`, else UTF-8. Full evidence: docs/findings/002-encoding.md.
Version 0.8.44, released 2026-10-30, licence `(Apache-2.0 OR MIT) AND BSD-3-Clause`, MSRV 1.88 — so the
project's effective MSRV rises from 1.85 to 1.88. Adds 5 crates to the lock (`encoding_rs`, `core_detect`,
`multiversion_no_op`, `rustversion`, `simdutf8`); no C dependency and `simd-accel` stays off.
Date: 2026-12-09.
## D10: The `fetch` bench stage is renamed `load`, and only `parse/large` judges memory
Alternatives rejected: pointing the stage at a loopback HTTP server (it would measure the HTTP path, but the
committed numbers would have to be re-recorded, and a baseline recorded on another toolchain moves every key
by about 2 MB: the small stages read 11.9 MB on the original machine and 14.2 MB under nixpkgs rustc 1.99, on
identical code).
Why: the stage only ever read the page file through `meow_net::load`, so its old name promised a network
measurement it never made. And five of the six keys sit at the process's start-up RSS (about 12 MB), so a 10 %
tolerance lets roughly 1.2 MB of new allocation through on them unnoticed. `parse/large` (about 23 MB, a 1 MiB
page) is the one key where the parse itself shows. The key rename keeps the recorded values.
Date: 2026-12-10.

## D11: A fetched body is capped at `MAX_BODY_BYTES` = 32 MiB, and the cap error names the URL
Alternatives rejected: keeping ureq's `read_to_vec()` default cap (10 MiB, below real pages, and it is ureq's
limit, not ours — the old error was not silent: ureq applied its own `MAX_BODY_SIZE` = 10 MiB through a
`LimitReader` and returned `ureq::Error::BodyExceedsLimit`, whose `Display` is "the response body is larger than
request limit: 10485760", which `NetError::Transport` then prefixed with the URL); no cap at all (a hostile or
broken server could make `meow` allocate until the process is killed); a caller-tunable cap (fetch policy
belongs in the crate, next to `CONNECT_TIMEOUT` and `TOTAL_TIMEOUT`).
Why: the gain over ureq's default is a larger cap (32 MiB rather than 10) and a cap error that is ours and typed.
Exceeding it returns `NetError::BodyTooLarge { url, limit }` whose `Display` names both the URL and the limit;
before, the same over-limit response surfaced as `NetError::Transport` wrapping ureq's `BodyExceedsLimit`, which
carried the limit and the URL but read as a transport failure. The cap is one named constant read in one place.
Versions: `cargo info ureq` -> 3.6.0, MIT OR Apache-2.0; the body limit API is `Body::with_config().limit(u64)`
with overflow reported as `ureq::Error::BodyExceedsLimit` (vendored source `ureq-3.6.0/src/body/mod.rs:30`
`MAX_BODY_SIZE`, `:329`; `src/body/limit.rs:30,41`; `src/error.rs:244-245`).
Tests: `crates/meow-net/tests/net.rs` proves both sides against a loopback server at a 1 KiB / 4 KiB cap through
`fetch_with_limit`, and each test asserts the call returned within 10 s — so removing the cap fails an assertion
instead of hanging (`cargo test` has no default timeout). R23. Date: 2026-12-10.

## D12: Build on Blitz — the stack for everything after M0
Alternatives rejected:
- **Assemble the stack ourselves** (html5ever + stylo + taffy + parley + vello/wgpu + winit). F004 §4: this route
  still leaves the DOM type, the stylo->taffy style-tree glue (57 required stylo trait methods plus a
  `DomTraversal`), the text bridge and the paint list to us; three of the five components get almost no crate
  help, and the only published implementation of the stylo DOM contract is Blitz itself (F004 §3). It would
  reimplement Blitz's job on the same engine versions for no gain, and its graph is ~290 packages before any code
  (F004 §2).
- **Build on Blitz's older stable line** (0.2.x) instead of the prerelease. F003 §1: the whole published line is
  `0.3.0-beta.7` (2026-12-09), the newest *stable* is 0.2.4/0.2.0 and its API differs; the spike (F007) built and
  rendered the 0.3.0-beta.7 API, so that is the version with evidence.

Why Blitz: it is the only published crate set that already ships parse + DOM + style (stylo) + layout (taffy) +
text (parley) + paint + window, and the spike proved it builds and renders headlessly on this laptop (F007:
cold release+render build 112.6 s / 234 crates; `medium.html` -> a real 2400x8000 PNG). The parts Blitz lacks —
the application shell (URL bar, tabs, history, forms) and JavaScript — are what we would write on either route
(F003 §5). Blitz is MIT OR Apache-2.0 (MSRV 1.96.0, our 1.99.0 clears it); the MPL-2.0 in the tree is the Servo
style crates and is the same fixed cost on both routes (F003 §6, F004 §5).
Versions (F003 §1): `blitz-dom`, `blitz-html`, `blitz-net`, `blitz-paint`, `blitz-shell` all 0.3.0-beta.7,
released 2026-12-09, MIT OR Apache-2.0, rust-version 1.96.0. Engine pins it brings (F003 §2): stylo ^0.25.0,
taffy ^0.16.1, parley ^0.14. The window path pins `anyrender_vello` 0.17.0 (2026-12-08, MIT OR Apache-2.0) and
resolves wgpu 30.0.2, vello 0.12.1, winit 0.31.0-beta.5 (F008 §1–§2); `anyrender_vello_cpu` 0.20.0
(2026-12-08, MIT OR Apache-2.0) is the headless CPU renderer (F008 §6). The **feature set** for
`blitz-dom`/`blitz-html` is a separate choice the version pin does not carry — see D18.
Risk accepted: the pinned 0.3.0-beta.7 is a prerelease with a ~weekly cadence and no stability promise (F003 §1);
mitigated by pinning the exact version and by keeping our code behind our own crate boundaries (`meow-shell`,
`meow-js`) so a future Blitz bump is contained. Date: 2026-12-10.

## D13: JavaScript engine — rquickjs 0.15.0
Alternatives rejected:
- **`boa_engine` 0.22.0** — the obvious pure-Rust choice (96.06% of Test262, 2026-12-09, F005 §1) — **cannot
  enter this graph**: it selects `icu_normalizer ~2.3.0` while `parley` 0.14 needs `^2.4.0`, so
  `cargo generate-lockfile` fails (reproduced, F005 §2, docs/KNOWN_ISSUES.md). The chosen stack (D12) is built on
  parley 0.14, so the conflict is not avoidable by version choice. Boa additionally exposes **no** host memory
  ceiling (F005 §"two failure modes"): an over-allocating script reaches the global allocator and the process
  aborts — exactly the "does not crash on bad pages" failure the alpha must not have.
- **The DioxusLabs Boa git fork** (what Blitz's unpublished `blitz-vibey-script` pins) — not on crates.io
  (F003 §5); a moving fork with no release, which the "no dependency without a finding and a DECISIONS entry"
  rule (AGENTS.md) does not admit.
- **v8 / deno_core** — a 41.7 MB cost: the default build downloads a prebuilt static lib (for this host,
  `librusty_v8_release_x86_64-unknown-linux-gnu.a.gz`, 41.7 MB compressed) with a `bindgen 0.72`
  build-dependency; a C++ toolchain (Chromium's gn+ninja, "over 600,000 lines of C++ … often 30 minutes") is
  only needed with `V8_FROM_SOURCE=1`, and deno_core additionally pulls a tokio runtime (F005 §2).
- **mozjs (SpiderMonkey)** — the heaviest build (170 MB vendored source, python3 + clang + make + libclang) and
  MPL-2.0 (F005 §2, §5).

Why rquickjs 0.15.0: it carries no ICU4X dependency, so it resolves next to parley 0.14 (F005 §2); it is MIT and
adds 7 crates (8 including F005's scratch probe root); and it is the only candidate whose host API exposes a **real memory limit**
(`Runtime::set_memory_limit`) and an **interrupt handler** (`set_interrupt_handler`), so an out-of-memory or a
runaway loop surfaces as a catchable JS error instead of a dead process (F005 §"two failure modes") — the direct
serving of the alpha's "does not crash on bad pages". It wraps QuickJS-NG 0.18.0 compiled with `cc` (no CMake;
F005 §2, §4), so the build needs a C compiler, which this machine has.
Versions (F005 §2, §5): rquickjs 0.15.0, released 2026-11-27T21:04Z, licence MIT, rust-version 1.87.
Revisit point: M6 spikes the chosen engine (evaluates a script, pumps `Ctx::drain_jobs()`, asserts a promise
settled) before the full DOM binding is written. Date: 2026-12-10.

## D14: Conformance targets — the WPT tree-construction `.dat` runner, not `wpt run`
Alternatives rejected:
- **Running full WPT** (`./wpt run <browser>`) — the suite is ~2.98 GB and needs a browser plus its WebDriver;
  neither `chromedriver` nor `geckodriver` nor `wpt` is installed here, so it cannot run under `unshare -rn`
  (F006 "WPT subset without a network").
- **The html5lib-tests tree-construction suite** — it no longer exists at HEAD; that data moved to WPT
  `html/syntax/parsing/resources/` (F006; html5lib-tests HEAD c5495c5). Only its tokenizer (6824 JSON cases) and
  serializer (230) remain.
- **The tokenizer suite first** — html5ever's public API is tree-level, so token output needs a custom sink or a
  separate tokenizer; F006 recommends it second.

Why the tree-construction `.dat` runner: it is 1973 cases in 62 `.dat` files (F006), ~1.3 MB vendored from a WPT
sparse clone pinned at commit `0f9391c` (2026-12-09, F006), needs no browser and no server, and reports one count,
`html5lib=<passed>/1973`.
Gate line: the harness's cases are folded into `cargo test` so they land in `tests=<passed>/<total>`, and the gate
prints a preceding step line `CONFORMANCE ok html5lib=<passed>/<total>` — R8 is unchanged (F006's option (a)).
Date: 2026-12-10.

**Amended 2026-12-10 (M1 review, issue #5, finding 3): the runner drives the browser's parser path, not
`meow-cli`'s.** `meow-cli` parses with html5ever + `markup5ever_rcdom`, but the browser's DOM is built by
blitz-html's own `TreeSink`, `DocumentHtmlParser` (`blitz-html/src/html_sink.rs:170`). html5ever already runs
these `.dat` cases upstream, so `html5lib=<n>/1973` measured against `markup5ever_rcdom` would say almost
nothing about meowrust. The harness therefore feeds every `.dat` case through `blitz_html::HtmlDocument` (the
same call the window uses) and serializes the **blitz-dom** tree to the html5lib `| ` format, so the count is a
regression guard on the parser layer meowrust actually ships. Writing a blitz-dom serializer is new work in M7;
`meow-cli`'s rcdom dump is unchanged.

**Crash check (moved off the conformance count):** a **bad-page corpus** — truncated markup, a page far over the
body cap, hostile nesting, and one case that makes Blitz panic internally — is driven through the window (the
blitz path) and must not crash the process. **Policy for panics inside Blitz:** blitz-shell 0.3.0-beta.7 and
anyrender_vello 0.17.0 turn every window-path failure into a panic, not a `Result` (F008 §5), and Blitz is a beta
crate, so `meow-shell` catches a panic at the Blitz parse/resolve/render boundary (`catch_unwind` where the
closure is `UnwindSafe`, otherwise by running the case as a child `meow-shell` process) and reports it as an error
naming the target with a non-zero exit (R29) — not an abort and not a blank "success". The Blitz-panic case is one
of the corpus's cases, so the policy is exercised, not only stated; any panic that cannot be caught is recorded
in docs/KNOWN_ISSUES.md with its case. This is the home of the alpha's "does not crash on bad pages".

## D15: Fetch and decode with `meow-net`, not `blitz-net`
Alternatives rejected:
- **`blitz-net` / `blitz::launch_url(url)`** — would fetch inside Blitz and bypass the fetch policy meowrust
  already owns: `MAX_BODY_BYTES` = 32 MiB with `NetError::BodyTooLarge` (R23, D11) and decode by declared
  encoding (R22, D9).
- **A second fetch policy just for the browser** — two caps and two decoders drift.

Why: the window path loads a page with `blitz_html::HtmlDocument::from_html(&str, DocumentConfig)` (the same call
the spike used, F007), so the flow is `meow-net::load` -> decode -> `from_html(&str)`. `meow-net` stays the one
place that touches the network or the filesystem, and R22/R23 stay enforced in one place.
Date: 2026-12-10.

**Amended 2026-12-10 (M1 review, issue #5, finding 1): rejecting `blitz-net` left a hole — nothing was named as
Blitz's sub-resource fetcher.** With `DocumentConfig.net_provider` unset, blitz-dom 0.3.0-beta.7 uses
`DummyNetProvider` (`blitz-dom/src/document.rs:530-532`), which drops every request
(`blitz-traits/src/net.rs:170-175`), so `<link rel=stylesheet>`, `<img>` and `@font-face` never load and most
ordinary sites would render unstyled — and M2's `medium.html` check cannot catch it (that page has no external
resources). The fix is named here and delivered in **M3**: `meow-net` implements `blitz_traits::net::NetProvider`
(a GET through the same `MAX_BODY_BYTES` cap, the same `NetError` naming, and `base_url` set on the document so
relative URLs resolve), and `meow-shell` installs it on `DocumentConfig.net_provider` (R32; listed in M3's exit
criteria with a fixture page that has an external stylesheet and an image). One related gap is recorded so it
cannot be lost: **M5's form submit needs POST through a `NavigationProvider`, and `meow-net` is GET-only
(`agent.get`)** — that is M5's work (M5's exit criteria list it), not M3's.

## D16: The first milestone after M1 opens a window (M2), before any styling work
Alternatives rejected:
- **Keep the old order** (M2 parse+DOM, M3 style, M4 layout, M5 paint/window) — it would reach the window only
  after four milestones, leaving the one unproven piece of the chosen stack (the wgpu/winit window on Intel Iris
  Xe/Wayland) untested until late.
- **Prove the window inside M1** — out of scope for a research/architecture run, and the shell roles have no
  display to open it on (F007 §1).

Why: F007 skipped the window path entirely (no `WAYLAND_DISPLAY`/`DISPLAY`), so "does it build and present a
frame on this laptop" is the single largest unknown in D12; proving it first de-risks every later milestone that
renders through it, and gives the earliest possible real window with a page (docs/MILESTONES.md M2). The check
does not need an interactive session: weston supplies a real Wayland compositor, so M2's exit criterion is a
script that opens a window under it and exits 0 (R26, R30), plus one explicit human step on the real desktop.

**Amended 2026-12-10 (M1 review, issue #5, finding 4) — the compositor is quoted, not asserted, and the renderer
matters.** On this machine `weston --version` prints `weston 14.0.2` (`command -v weston` ->
`/usr/bin/weston`), and the headless backend is present:
`/usr/lib/x86_64-linux-gnu/libweston-14/headless-backend.so` (59,472 bytes). Running it under
`--backend=headless` with each renderer and reading `wayland-info` reproduces the review's finding here (weston
14.0.2, not the reviewer's 16.0.0):

| `--renderer` | interfaces advertised |
|---|---|
| `auto` (default) | `wl_shm` only — its log reads "no-op renderer SHM seed: 14" |
| `pixman` | `wl_shm` only |
| `gl` | `wl_shm`, `wl_drm`, **`zwp_linux_dmabuf_v1`** (log: loads `gl-renderer.so`, EGL 1.5, "Mesa Project") |

A GPU wgpu client on Mesa presents through `zwp_linux_dmabuf_v1`, so only `--renderer=gl` gives R26's proof a
real GPU path; under the default or pixman renderer the window either fails or passes on a software adapter and
proves nothing about the Intel GPU. **M2's exit criteria therefore name `--renderer=gl`**, and
`scripts/headless_window.sh` (T23) also prints the wgpu `AdapterInfo` and fails when the adapter is
`DeviceType::Cpu`. Date: 2026-12-10.

**Corrected 2026-12-10 (M2 code review of `b3a990c`, its correction to M1 finding 4).** The sentence above
overstates the dmabuf requirement: the reviewer watched a real client on their laptop (Haswell, Mesa hasvk) under
weston headless with `WAYLAND_DEBUG=client` and saw wgpu/Vulkan present through **`wl_shm`** with *both* renderers
— no dmabuf buffer appeared even when `--renderer=gl` offered `zwp_linux_dmabuf_v1`. So "no dmabuf means it
cannot present" does not hold in general; the renderer table above is still what weston offers on this machine,
and what anv does on the Iris Xe is not verified. What stands, and stays: with the default (`auto`) renderer
weston composites nothing, so a pass proves only that buffers were attached — hence `--renderer=gl` stays in
`scripts/headless_window.sh` — and the script fails on a `DeviceType::Cpu` adapter (M2 code review finding 3).

## D17: the window path's pins and its failure contract (M2)
Alternatives rejected:
- **Naming a `wgpu` version in the workspace** — R27 forbids it, and it would be a second, driftable pin:
  `anyrender_vello` 0.17.0 pulls wgpu 30.0.2 and re-exports it as `anyrender_vello::wgpu`, so meow-shell reaches
  wgpu types (for the adapter probe) without a line of our own.
- **Using `blitz_shell::create_default_event_loop()`** — it is `EventLoop::builder().build().unwrap()`
  (`blitz-shell/src/lib.rs:66`), which panics when there is no compositor, so R28's "error naming the cause,
  exit non-zero" could not be met from it.
- **Waiting for a blitz-shell post-frame callback for `--frames N`** — 0.3.0-beta.7 has none (F008 §4/§8);
  meow-shell wraps `BlitzApplication` in its own `ApplicationHandler` and counts the only event an embedder sees.
- **Falling back to the CPU/softbuffer renderer when no adapter exists** — R26 asks for a vello/wgpu renderer and
  R27 pins wgpu; the repo's `cpu-softbuffer` advice is a feature of Blitz's own `apps/`, not of `blitz-shell`
  (F008 §6), so a missing adapter is an error, not a silent downgrade.

Why (versions from F008, `cargo info` plus the crates.io versions API): `blitz-dom`/`blitz-html`/`blitz-shell`
0.3.0-beta.7 (2026-12-09, MIT OR Apache-2.0, MSRV 1.96.0), `anyrender_vello` 0.17.0 (2026-12-08, MIT OR
Apache-2.0), `vello` 0.12.1 (2026-12-07, Apache-2.0 OR MIT), **`wgpu` 30.0.2 as resolved** (2026-11-12, MIT OR
Apache-2.0 — note `cargo info wgpu` prints 31.0.1, the newest published, which is *not* what the tree resolves),
`winit` 0.31.0-beta.5 (2026-12-08, Apache-2.0). On the committed tree `cargo tree -i wgpu` matches exactly one
`wgpu` (30.0.2) and one `winit` (0.31.0-beta.5). The `=0.3.0-beta.7` and `=0.31.0-beta.5` pins are exact because
both are prereleases on a weekly cadence: `"0.3.0-beta.7"` would admit a later beta, and a bare `"0.31"` does not
match a prerelease at all.

Failure contract (R28/R29, F008 §5): every failure inside blitz-shell/anyrender_vello is a panic and not a
`Result` — no compositor: `create_default_event_loop`'s unwrap; no adapter: `expect("Error creating DeviceHandle")`
in the renderer's `resume`. `meow-shell` therefore builds its own `EventLoop` (mapping `EventLoopError` to a
message and exit 1, and setting `ControlFlow::Wait` as that helper did), probes for an adapter through
`anyrender_vello::wgpu` before any window exists, and loads and decodes the page first as well, so an unreadable
target exits 1 naming it and no window is opened. Exit codes: 0 ok, 1 target unreadable or the window cannot
start, 2 usage.

Amended 2026-12-10 (T34): that probe runs **before** the event-loop build, because building the loop fails
without a compositor and so masked the missing adapter on a headless machine, and it takes its backend list from
the environment (`wgpu::InstanceDescriptor::new_without_display_handle_from_env()`, i.e. `WGPU_BACKEND` — the same
variable the renderer's own `initialize_adapter_from_env_or_default` reads). That makes the no-adapter branch
deterministic and offline to exercise: `WGPU_BACKEND=metal` on Linux finds no adapter, so
`crates/meow-shell/tests/failure_paths.rs` pins R28's second half with an exit-1-plus-message test. The
no-compositor case (adapter present, no display) still reports winit's line, since the probe returns `Ok` first.

Amended again 2026-12-10 (T35, M2 code review findings 1 and 2): the probe now **selects** its adapter with the
renderer's own call — `wgpu::util::initialize_adapter_from_env_or_default(&instance, None)`
(`wgpu_context::DeviceHandle::new_from_compatible_surface` passes `Some(&surface)`) — so the probe cannot pass
while the renderer panics on adapter choice; the env-filtered instance descriptor stays. That call itself panics
when `WGPU_ADAPTER_NAME` matches nothing, and a compositor lost mid-run panics inside wgpu's validation, so the
same task installed a process-wide `std::panic::set_hook` as the first thing `main` does: it prints
`meow-shell: <payload>` and calls `std::process::exit(1)`, which makes R28's "not a panic, not an abort" hold for
F008 §5's six other `expect`/`unwrap` sites too (exiting from the hook also skips unwinding, avoiding the
View-drop-after-loop segfault of F008 §8). The probe and event-loop checks stay ahead of it for better messages.
Bounds, verified by the Orchestrator: `WGPU_ADAPTER_NAME=nope` (no display) exits 1 with
`meow-shell: WGPU_ADAPTER_NAME set but no matching adapter found!`, and killing weston under a live
`--frames 1000000` run exits 1 with `meow-shell: Exit Failure: 1` — neither is 101.

`--frames N` counts N `WindowEvent::RedrawRequested` events — the first painted frame included: `View::resume`
requests a redraw while the renderer is `Pending`, and that redraw enters `View::redraw` → `complete_resume`
(an earlier version of this entry said the first paint emits no event and is not counted; the M2 code review
corrected that reading). The wrapper asks for the next redraw from `about_to_wait` because a static document
queues only one, and a run that ends before N frames — a compositor `CloseRequested` makes blitz-shell remove the
window and exit the loop — is now a failure, not a success: exit 1 with `meow-shell: rendered <k> of <n> frames`.
It drops the `View` before `event_loop.exit()`
(F008 §8: dropping the GPU surface after the loop has shut down segfaults on Wayland), then prints
`rendered <N> frames` and exits 0. Date: 2026-12-10.

## D18: the Blitz feature set — `default` plus `floats` and `complex-scripts` (amends D12/R27)
Alternatives rejected:
- **Default features only** — blitz-dom 0.3.0-beta.7's `default` set is
  `[svg, woff, accessibility, system-fonts, file-input, custom-widget, text-transform-icu]`, which **excludes
  `floats`** (`= [taffy/float_layout, stylo_taffy/floats]`) and **`complex-scripts`**
  (`= [parley/complex-scripts]`). Without `floats`, taffy's float layout is off and much ordinary CSS lays out
  wrong; without `complex-scripts`, parley does not do complex-script text shaping (M1 review, issue #5, finding
  5).
- **`default-features = false` with a hand-picked set** — would drop `system-fonts` (`parley/system`), `svg`,
  `woff`, `accessibility`, `file-input`, `custom-widget` and `text-transform-icu`, all of which a browser wants,
  for no measured gain.

Why: a browser must lay out float-based CSS and shape complex scripts, so the two features `default` omits are
switched on. The chosen set is `default` + `floats` + `complex-scripts`. Because `floats`/`complex-scripts` live on
**blitz-dom** (blitz-html's own features are only `accessibility` and `tracing`), one dependency line carries them
for the whole graph under Cargo's feature unification:

    blitz-dom  = { version = "=0.3.0-beta.7", features = ["floats", "complex-scripts"] }
    blitz-html = "=0.3.0-beta.7"

Evidence (this machine, `cargo info blitz-dom`; version/licence match F003 §1): version 0.3.0-beta.7, license
`MIT OR Apache-2.0`, rust-version 1.96.0, and the feature table — `+default = [svg, woff, accessibility,
system-fonts, file-input, custom-widget, text-transform-icu]`, `floats = [taffy/float_layout, stylo_taffy/floats]`,
`complex-scripts = [parley/complex-scripts]`. `cargo info blitz-html` lists only `accessibility` and `tracing`. The
crates.io `Cargo.toml` agrees. D12/R27 pin the **version**; this entry pins the **features**, so the pin is
version + features.

Cost/risk: `complex-scripts` pulls `parley/complex-scripts` (ICU-based shaping) and `floats` pulls
`taffy/float_layout` + `stylo_taffy/floats`. Neither was built here (T29 is a docs task); that the fuller graph
still builds is not verified. The per-stage bench (R31, T24) **must** use the same set, or its numbers measure a
different layout engine. Carried by T31 (the `Cargo.toml`/`Cargo.lock` edit); T22 already pinned the versions.
Date: 2026-12-10.

Amended 2026-12-10 (T31): the fuller graph builds, and at zero lock cost. The line above is now
`blitz-dom = { version = "=0.3.0-beta.7", features = ["floats", "complex-scripts"] }` and `cargo build
--workspace` exits 0 (the change recompiles `taffy`, `stylo_taffy`, `parley`, `parley_engine`, `blitz-dom` and
its dependents). The two features add **no** package: `cargo tree --no-dedupe | sort -u | wc -l` is 13553 before
and after, and `Cargo.lock` is unchanged (git reports no modification; 4884 lines before and after), because
`floats`/`complex-scripts` only switch on features of `taffy`/`stylo_taffy`/`parley` that are already in the
graph. The resolved features confirm it: `taffy … float_layout`, `stylo_taffy … floats`, and
`parley`/`parley_engine` … `complex-scripts`. R27 holds: `cargo tree -i wgpu` still matches exactly one
`wgpu v30.0.2` and no `wgpu` line names a version. `scripts/headless_window.sh` exits 0 on the Iris Xe
(`rendered 2 frames`), and `scripts/gate.sh` exits 0 (`GATE ok tests=71/71 perf=skipped`); the R19 run
(`unshare -rn sh -c 'ip link set lo up && cargo test --workspace'`) also passes. D18's choice is confirmed,
not contradicted. The M1-review's "not verified" for this feature set is closed.

## D19: `image` 0.25 with only the `png` feature in meow-shell

Why: blitz-dom depends on `image` with no decoders, so every `<img>` failed to decode, silently. meow-shell now
names `image = { version = "0.25", default-features = false, features = ["png"] }` (never used in code) so cargo
unifies the `png` decoder into blitz-dom's copy; no new package beyond `png` and its small dependencies.
Alternatives: all formats (default features) would add the jpeg, gif and webp decoders and their dependencies for
pages the milestone does not need yet; a decoder shim in meow-shell was rejected as more code than a feature flag.
Gap: jpeg, gif and webp still do not decode (see KNOWN_ISSUES). Enable the matching `image` feature when a page needs it.
Date: 2026-12-10.

## D20: the address bar is a title-bar entry mode (Ctrl+L), not a drawn field (M3 A2)

Why: blitz-shell 0.3.0-beta.7 gives a `View` exactly one `Document` (`View::doc`, `replace_document`) and one window per
view, so (b) a second chrome view above the page is not possible without a second window. (a) an `<input>` injected
into each page either overlays page content (`position: fixed`) or shifts its layout, and its focus and key handling
would compete with the page's own. (c) is the smallest that works: `Shell::window_event` (main.rs) intercepts key
presses before blitz-shell sees them. Ctrl+L starts an entry seeded with the current URL, typed text, Backspace, Enter
(load) and Esc (cancel) edit it, and the window title shows `Go to: <text>_`. The rest of the time the title shows the
page URL. Keys: Alt+Left/Right back/forward, F5 and Ctrl+R reload. Entry -> `meow_nav::parse_entry` -> `meow_net::load`
-> `build_document` -> `View::replace_document`, with `History` in `meow-nav` (window-free logic in `meow-shell::nav`).
A failed load shows a built-in HTML error page naming the target and the reason; the window stays usable.
Gap (KNOWN_ISSUES): no visible field, no click-to-focus, no caret movement, paste or selection. Upgrade path: a
chrome strip in the page document once a view can hold two documents.
Date: 2026-12-10.

## D21: meow-nav depends on `url` 2.5.9

Why: `parse_entry` and `History` hold parsed `Url`s; hand-rolled URL parsing for `file://`, ports and IPv6 hosts would
be more code and more bugs than the crate every other Rust HTTP stack already pulls in (it was already in the graph).
Date: 2026-12-10.

## D22: meow-nav depends on `ureq` 3.6.0 (the version meow-net pins)

Why: only to name `ureq::Error::{HostNotFound, BadUri}` inside `NetError::Transport` when mapping to `LoadError`, so
the error page can say "DNS lookup failed" instead of a raw transport string. No new package: meow-net already uses it.
Date: 2026-12-10.

## D23: link clicks are queued by a `NavigationProvider` and loaded on the event loop (M4)

Why: Blitz calls `NavigationProvider::navigate_to` from inside pointer-event dispatch (it already resolves the href against
the document URL and scrolls `#fragment` links itself), where replacing the document would drop the document that is
mid-dispatch. `meow_shell::interact::LinkNav` therefore only pushes the URL on a shared queue and wakes the loop
(`BlitzShellProxy::wake_up`); `Shell::proxy_wake_up` drains it and runs `Navigator::enter` + `show`, the same path as the
address bar, so history and the error page come free. blitz-shell's `Navigate` event is dropped by `BlitzApplication`, so a
custom queue was the smaller route. The provider is installed with `set_navigation_provider` after `build_document`.
Keys: arrows 40px, PageUp/PageDown/Space about 0.9 viewport, Home/End, taken after D20's keys and only with no
Ctrl/Alt/Meta and no focused text field (`get_focussed_node_id` is the body or an anchor otherwise).
Date: 2026-12-10.

## D24: tabs are Navigators whose documents are swapped in and out of the one View (M5)

Why: D20 (one Document per View, one View per window) rules out several views, so each tab is `nav::Tab { nav: Navigator,
doc: Option<Box<dyn Document>>, label }` in `nav::Tabs` (window-free, generic over the document type so tests need no window).
The active tab's document is the one in the `View` (`doc` is `None`); switching `take`s the target tab's document and puts it in
the view, the replaced document is stored in the tab being left, so nothing reloads and each document keeps its own scroll
position and focus. `View::replace_document` drops the document it replaces, so `main.rs::swap_doc` first moves the old
one out (`mem::replace`) and leaves a throwaway document carrying the viewport and shell provider for it to copy.
Closing the active tab shows its neighbour (same index, or the new last); closing the last tab quits. Keys (D20 rules,
not while a URL is being typed): Ctrl+T new tab (blank page, then URL entry), Ctrl+W, Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+1..9.
Middle-click, or Ctrl+click, on a link loads it into a new background tab (appended; the press is swallowed, found by
walking up from the hovered node to an `<a href>`, and so is the matching release). Title: `[2/3] <page title or URL> - meow`.
Text fields need no shell code: blitz-dom focuses an `<input>`/`<textarea>` on click and edits it itself (typing,
Backspace, arrows, Enter); D23's `page_wants_keys` already keeps our scroll keys off a focused field and no single-letter
key is ours. GET forms: blitz-dom builds `action?name=value` and calls the `NavigationProvider`, so `LinkNav` queues it like a
link. Gaps: tab navigators share the one `LinkNav` queue (only the active document gets events, so a click is always
the active tab's); background tabs load synchronously; no visible tab strip.
Date: 2026-12-10.

## D25: meow-js — rquickjs host, a thin DOM over blitz-dom node ids (M6)

Why: D13 chose rquickjs 0.15.0 (pinned `=0.15.0`, default features: bundled QuickJS built by the C toolchain, one
`Cargo.lock` addition of 4 packages). `meow_js::run_document_scripts(&mut BaseDocument, base)` is the whole entry point and
`meow-shell::build_document` is its only caller, after parse and before the document is returned, so every navigation and
tab gets a fresh Runtime+Context that is dropped when the scripts have run (timers and events will keep a `Js` alive instead).
Binding design: Rust exposes about 15 plain functions taking and returning blitz `NodeId`s (as `f64` of `NodeId::as_u64`,
exact below 2^53) and `src/prelude.js` builds `document`, `Element`, `console` on top; wrappers are cached per id so handles
compare `===`. `NodeId` is versioned, so a dropped node never resolves and every native call on it throws
`stale or invalid node handle` as a JS exception (no panic path: ids are checked with `get_node` before any indexing).
Reads use `BaseDocument` (`get_element_by_id`, `query_selector[_all]`, `text_content`, `attr`); writes use `DocumentMutator`
(`set_attribute`, `set_style_property`, `append_children`, `remove_node`, `remove_and_drop_all_children`, `set_inner_html`),
which flushes and requests a redraw on drop. `innerHTML` needs `html_parser_provider = blitz_html::HtmlProvider`, which
`build_document` now sets (the default is a dummy). The bindings need the document for the engine's life, and a `&mut`
cannot be `'static`, so the document is moved into an `Rc<RefCell<_>>` for the run and swapped back, leaving a placeholder
`BaseDocument::new` only while scripts run (skipped when the page has no runnable script).
Limits: `Runtime::set_memory_limit` 64 MiB; an interrupt handler with a 2 s wall-clock budget per script plus its
microtasks (`Ctx::drain_jobs`), so `while(true){}` is an error and the next script still runs; scripts evaluate as sloppy
global code, not modules; type must be empty, `text/javascript` or `application/javascript`; `<script src>` goes through
`meow_net::fetch` (same body cap), or `read_file` only when the page itself is `file://`. Every failure is logged as
`meow-js: <file or inline #n>:<line>: <message>` on stderr and returned to the caller, `console.*` as `meow-js console: <level>: ...`.
Gaps are in KNOWN_ISSUES. Date: 2026-12-10.

## D26: fontique 0.14.0 is vendored with a 6-line fallback-cache fix (R33, F009)

Why: with `lang="en"` on a Latin page, fontique 0.14.0 re-runs a fontconfig `FcFontMatch` for every script change in the text:
`canonical_locale` (`src/fallback.rs:214`) lists only Arab/Beng/Deva/Ethi/Hani/Hebr/Tibt, so (Latin, "en") and (Common, "en") are
"untracked"; `FallbackMap::set_or_append` refuses to store an untracked key, and `Inner::fallback_families`
(`src/collection/mod.rs`) is left with its one-entry `fallback_cache`, which resets whenever the script changes (Latin letters
alternate with Common spaces and punctuation). It cannot be fixed from our code: a shared `FontContext` changes nothing (F009)
and stripping `lang` breaks CJK and hyphenation selection. The fix turns an untracked key into the script's default key before the
lookup (its locale was already dropped, so the system query is identical). Measured on the i5-4300U, `medium.html` first resolve,
release `phase_times`: 1381 ms before, 67 and 76 ms after (about 20x); F009 counted 1,910 `FcFontMatch` calls before.
How: `vendor/fontique` is the crates.io 0.14.0 source (licences kept) plus the fix, a unit test that fails without it, and two
upstream test modules switched off behind a never-enabled `upstream_test_assets` feature because the tarball lacks their font
files; `VENDORED.md` there has the exact diff. The root `Cargo.toml` has `[patch.crates-io] fontique = { path = ... }` and
`exclude = ["vendor"]`, so `cargo fmt --all` and clippy leave it alone; `scripts/gate.sh` runs `cargo test -p fontique --lib`
in the full gate. Drop the copy when upstream parley/fontique carries the fix (not yet reported).
Date: 2026-12-10.

## D27: events and timers — the engine outlives the scripts, `PageDoc` feeds it from Blitz's own dispatch (M6 part 2)

Why: pages need listeners, timers and a bigger DOM; D25 dropped the engine after the scripts ran. Now `meow_js::start`
returns the `Js` and `meow-shell::page::PageDoc { html: HtmlDocument, js: Option<Js> }` owns it for the document's
life (so per tab: tabs hold `Box<dyn Document>`, a swapped-out tab keeps its engine). `build_page` returns it;
`build_document` is `build_page(..).into_html()` for callers that only want the scripts' effect.
Events: `PageDoc` implements `Document` by delegation but overrides `handle_ui_event` (and `poll`) to run blitz-dom's
`EventDriver` with a `JsHandler` instead of the no-op handler, so every pointer/key event, the click Blitz derives from
a pointer-up, and the `input`/`focus`/`blur` events it queues all pass through `EventHandler::handle_event` before
Blitz runs the default action. The handler maps the `DomEventData` to a DOM event name plus init data and calls
`Js::dispatch(type, bubbles, chain, init)`; `chain` is Blitz's node chain (target first, ancestors), JS walks it, then
`document`, then `window`, and returns two bits: default prevented, propagation stopped. A prevented event calls
`EventState::prevent_default`, which makes Blitz skip the default action: that is all `preventDefault()` on a link
click needs. Blitz has no `submit` DOM event (its own TODO), so the handler synthesizes one on the form after a click
on a submit button or Enter in a text field and prevents the click/keydown when a listener cancels it. `on<type>`
properties (`el.onclick = fn`, `return false` cancels) and inline `onclick="..."` attributes (compiled once per
element and source with `new Function("event", src)`) run before `addEventListener` listeners.
Document access: the natives read the document through the `Rc<RefCell<BaseDocument>>` they were built with, but the
window owns the real `BaseDocument`. `Js::enter(&mut BaseDocument, f)` swaps the two for the duration of one call
(events, timer tick) and swaps back; `Rc<RefCell<BaseDocument>>` already implements `Document`, so the `EventDriver`
runs on it directly and handlers can call natives re-entrantly (the driver holds no borrow while calling the handler).
Timers: kept in JS (`setTimeout/Interval`, `clear*`, `requestAnimationFrame` as a 16 ms timer, `queueMicrotask` on
QuickJS promises). The shell's `about_to_wait` calls `PageDoc::tick(now)` on the active page, requests a redraw if a
callback ran, then merges `PageDoc::next_timer()` into the control flow as `WaitUntil` next to the deadline
blitz-shell set: no busy loop, no thread. A tick runs the timers due at its start, each at most once (so a 0 ms
interval, clamped to 4 ms, runs once per tick) and at most `MAX_TIMERS_PER_TICK` = 100 callbacks. Every handler and
timer callback gets its own 2 s interrupt budget (`n.budget()`), exceptions are caught in JS and logged as
`meow-js: click handler: <message>` / `timer callback` / `microtask` (kept for `Js::take_errors`; an interrupt is not
catchable, it aborts the whole call and is logged by the host). Microtasks drain after every host call.
DOM redraws: natives mutate through `DocumentMutator`, which asks the shell provider for a redraw (D25). Tests drive
`PageDoc::tick(Instant)` with future instants, no sleeping. Gaps are in KNOWN_ISSUES. Date: 2026-12-10.

## D28: conformance is an in-process `.dat` runner over `blitz_html::HtmlDocument` (M7, F006)

Why: the tree-construction cases moved out of html5lib-tests into WPT, and the only parser worth certifying is the one the
window uses. `crates/meow-conformance` reads the 1973 `#data` cases in the 62 `html/syntax/parsing/resources/*.dat` files
of the sparse WPT clone pinned at `0f9391c` (D14), parses each through `HtmlDocument::from_html` — or through
`HtmlProvider::parse_inner_html` for the 206 `#document-fragment` cases — and serializes the resulting blitz-dom tree in
html5lib's `#document` format (two spaces per level, `<prefix local>` for foreign elements, `content` for templates).
This deliberately does **not** use `meow-cli`'s `markup5ever_rcdom`, which is only a debug dump (M1 finding).

How: the WPT clone is gitignored (`ref/`) and offline (R19), so the directory comes from `MEOW_HTML5LIB_DIR`, defaulting
to `~/meowrust/ref/wpt/html/syntax/parsing/resources`; absent data prints a visible `SKIP` line and the test passes.
The harness is a workspace member, its test folds into `cargo test --workspace` and therefore into the gate's `tests=`,
and `scripts/gate.sh` surfaces the `CONFORMANCE ok html5lib=<passed>/<total>` step line before `GATE ok`. Blitz
0.3.0-beta.7 drops doctypes and processing instructions and disables scripting, so a checked-in
`expected-failures.txt` (id|reason) records the 816 cases that cannot pass today; the step fails only on a regression
or an expected failure that starts passing, so the count can only go up. First run: 1157/1973 passing, ~0.6 s.
Date: 2026-12-10.

## D29: page text printed to stderr is escaped, so a page's `console.*` cannot drive the terminal

Why: the JS host printed page text to stderr raw — `console.log/info/warn/error`, script exception
messages, event-type names, and the script labels (the `src` URLs). A page could therefore emit terminal
escape sequences: OSC 52 sets the terminal's clipboard (kitty and others), OSC 8 makes a hyperlink, and
`\u{1b}[2J`/cursor moves clear or move the screen. `meow-cli` already escaped page text in its tree dump
(M1); the JS side did not.

How: `meow_js::sanitize` replaces every control character except `\n` and `\t` with its visible
`char::escape_default` form (`\u{1b}`, `\u{7}`), mirroring `meow_cli::escape_controls` but keeping the
newline and tab. Every stderr line meow-js writes goes through `write_line` (print, escaped) and
`to_stderr` (that, to `stderr`): the `log` and `err` natives, `Js::log_error` (handler/timer/microtask
exceptions) and the post-`start` error dump. So every page-controlled string — console message, exception
text, event type, script URL — is escaped before it reaches the terminal. The test calls `write_line` with
a `Vec` and asserts the printed bytes carry no raw `0x1b`. The `Vec<String>` returned to callers is
unchanged: escaping belongs to the printing site, and the one caller (`meow-shell/tests/js_events.rs`,
which asserts on the text) does not print it to a terminal.
Date: 2026-12-10.

## D31: conformance 1157 -> 1161: four runner faults fixed, the other 812 are in blitz-html/html5ever (M7)

Why: the baseline lumped every failure under the first differing line, so it could not say which failures are ours. The runner
now names a cause per case (`--causes`; `--show <id>` prints one case's input, expectation and result) and four causes turned out
to be the runner's own: (1) `.dat` parsing dropped every trailing blank line, but html5lib keeps the blank line before `#errors` as a
newline of the input (tests26.dat#10); (2) an `svg foreignObject` fragment context was lowercased to `foreignobject`, so it was
no HTML integration point (foreign-fragment.dat#44); (3) attributes in a namespace print as `prefix name` (`xml lang`,
`xlink href`) and the serializer printed the local name (webkit02.dat#23, #24); (4) attributes were sorted by the whole
`name="value"` line instead of by displayed name (`a1` before `a`; no case changed, a unit test guards it).
What stays, by cause: 682 doctype (blitz-html's `append_doctype_to_document` is a no-op and the rest of each tree matches), 81
processing instructions (the sink makes comments of them), 26 tree differences (form pointer in templates, `<select>` and
`selectedcontent` handling newer than html5ever 0.40, `<?xml` making blitz-html sniff an XHTML document, 4 `annotation-xml`
integration-point cases), 14 that need scripting (`#script-on` or `scripted_*`; blitz-html fixes `scripting_enabled: false`), 9 tree
differences that also lack the doctype (quirks mode: blitz-html forces `NoQuirks`, so `quirks01` and `search-element` cannot match).
None of them can be fixed from `meow-conformance`; the doctype and quirks ones need blitz-html to keep the doctype and quirks mode.
Date: 2026-12-10.

## D32: a native call checks the document deadline, and each document has a DOM budget (M6 review J2/J3)

Why: QuickJS's interrupt handler only fires between JS instructions, never inside a native. So one call runs
unbounded: J2's probe `d.innerHTML = '<b>x</b>'.repeat(2e6)` was still running after 120 s at 1.6 GB RSS, and
`setText`/`setAttr` with huge strings behave the same. J3: the 64 MiB limit is the *JS heap* only; text handed to
Blitz is copied into native memory with no limit at all — 29 x 16 MB text nodes put 464 MB into the DOM in 2 s with
no error, reaching GBs and the OOM killer with more scripts or a longer budget.

How: two guards in `meow-js`'s bindings. (a) Every `native!` closure checks `Instant::now() > deadline` (the same
per-document `Rc<Cell<Instant>>` the interrupt uses) before touching the document and throws `script budget exceeded`
once it has passed, so a page cannot call natives after its time is up. (b) `native_write!` (the same macro plus
`DomBudget`) charges the write before Blitz copies anything: `MAX_STRING_BYTES` = 1 MiB per `innerHTML`/`textContent`/
`setAttribute`/`style` input, throwing a `RangeError` past it (J2); `DOM_TEXT_BYTES` = 64 MiB of text and
`DOM_NODES` = 200 000 nodes per document, throwing `DOM budget exceeded` past either (J3). Text is charged by
`setText`, `setHtml`, `createTextNode`, `setValue`, `setTitle` and `setAttr`/`setStyle` values; nodes by `create`,
`createTextNode`, `setTitle`, a `setValue` that builds a text node, and `setHtml`/`setInnerHTML`, where the count is
the real `tree().len()` delta around the parse (accurate rather than a guess). The budget lives in `install`'s
closure set, so it is one per document (per tab) and resets with the page. The tests are the review's two probes:
each is refused in well under 3 s with the error the page sees (a `RangeError`, and `DOM budget exceeded`) — with the
caps disabled the first hangs (45 s timeout) and the second fails. The node half is unit-tested: 200 000 nodes cannot
be created inside the 2 s script budget in a debug build, and blitz's `innerHTML` parse is superlinear (see
KNOWN_ISSUES), so there is no 3 s end-to-end node probe.
Date: 2026-12-10.

## D33: hostile-script probes J1-J5 run as child-process corpus cases (M6/M7)

Why: the M6 review's probes end in outcomes a thread cannot survive (a native stack overflow aborts the process, a native call
that never returns cannot be cancelled), so `crates/meow-corpus/tests/js_corpus.rs` re-executes its own test binary per probe with
`MEOW_JS_CASE`, builds the page with the real `meow_shell::build_page` plus one 800x600 layout, kills the child at a deadline (15 s as first measured; D124 raises and serialises it) and
checks exit status, stderr and peak RSS. Measured (debug build, i5-4300U) after D29 and D32: J1 console/exception/label escapes
no raw ESC or BEL on stderr; J2 16 MB `innerHTML` 0.3 s; J3 the DOM budget stops 30 x 16 MB text nodes in 0.7 s ("DOM budget
exceeded", RSS ~250 MB); J4 ten endless scripts 5.2 s; J5 300 JS-built nested divs survive.
Still failing, `#[ignore]`d with the measurement so the fix un-ignores them: J3 layout (the text that fit the budget does not
lay out within 60 s in a debug build: the budget bounds memory, not layout time) and J5 at 2000 nested divs (SIGABRT, stack
overflow in taffy's block layout; KNOWN_ISSUES). Run them with `cargo test -p meow-corpus --test js_corpus -- --ignored`.
Date: 2026-12-10.

## D34: `window.localStorage` and `window.sessionStorage` (M6)

Why: pages had nowhere to keep state — every navigation started from nothing. These are the two stores the
platform hands out, and the first has to survive the process.

How: the object surface is the prelude's, one pair per document. `getItem`, `setItem`, `removeItem`, `clear`,
`key(i)` and a `length` getter, strings only, insertion order like the spec's; `window` is the global, so a page
reaches them through `window.localStorage`/`window.sessionStorage` or bare. The host owns what must be durable
and correct: `storage_origin` turns the document URL into `scheme://host[:port]`, with every `file://` page
sharing one `file` origin (the requirement) and an opaque origin (the default document URL) becoming `null`;
`origin_hash` names the file with FNV-1a 64 as 16 hex digits, because `DefaultHasher` is seeded per process and
could not name a file the next run has to find again; `storeLoad` reads
`$XDG_DATA_HOME/meowrust/storage/<hash>.json` (or `~/.local/share/meowrust/storage`; with neither variable set,
storage is a no-op) and `storeSave` writes it, creating the directory, after refusing any payload over
`STORAGE_QUOTA`. That quota is 5 MiB of key plus value text per origin, checked in the prelude through
`storeBytes` (the exact UTF-8 byte count, which JS cannot measure itself): `setItem` rolls its change back and
throws an `Error` named `QuotaExceededError` — QuickJS has no `DOMException`, and rquickjs prints every caught
exception as `Error: ...`, so `e.name` is what a page and a test check. `sessionStorage` is the same object with
`persistent` false: it never touches the disk and dies with the document, which is the tab. The store is loaded
on first use, so two live tabs of one origin are last-writer-wins rather than synchronised (KNOWN_ISSUES).
Tests: five in `crates/meow-js/tests/localstorage.rs` (persistence across documents plus the whole API, two
origins — including http vs https — isolated with one file each, `sessionStorage` per document and nothing on
disk, the quota rollback, and the shared `file` origin); each runs against its own directory through
`set_storage_dir`, so no test touches the real data directory. Both halves were falsified: a no-op quota fails
exactly the quota test, and a non-persistent `localStorage` fails all five.
## D30: cookies are one in-memory jar, first-party only (alpha)

Why: login-style pages need `Set-Cookie` honoured and sent back, including on redirect hops and form POSTs, but a browser that sends
every cookie to every embedded resource is a tracker. ureq 3.6's own `cookies` feature fits: it adds `cookie_store` 0.22.1
(MIT OR Apache-2.0, released 2026-02-16, `default-features = false` so no public-suffix list) and keeps one jar per `Agent`, applying
RFC 6265 domain, path, `Secure` and expiry rules on every hop, including cookies set by a 302. The workspace line is
`ureq = { version = "3.6.0", features = ["cookies"] }`.
How: the shared agent in `meow-net` owns the jar, so `load`, `fetch` and `post` (top-level navigations and form submits) use it
for the whole run; nothing is written to disk. A sub-resource is first-party when its host shares the document's registrable
domain (`site::same_site`); the provider and `fetch_for` (used for `<script src>`) give any other request a fresh agent with its
own empty jar, so it sends no cookies and its `Set-Cookie` is dropped. A `file://` or unknown document has no site, so its remote
sub-resources get no cookies. Tests: a loopback server sets a cookie on `/login` and checks it on `/me`, on a 302 hop, on a POST,
path scope and `Max-Age=0`, plus the cross-site cases.
Gaps: the registrable domain is "last two labels (three under a country code with co/com/...)", not the Public Suffix List
(`*.github.io` sites count as one); no `SameSite` handling beyond what cookie_store does; no persistence, no way for a user to
see or clear cookies; a third-party request builds a new agent (no connection reuse).
Date: 2026-12-10.

## D35: the CSS layout smoke set is 60 hand-derived boxes; an unlisted failure is a regression (M7)

Why: `crates/meow-css-smoke` (30 cases) was extended by 30 more: CSS grid (fixed and `fr` columns, row/column gap, column and row
span, explicit placement, `align-items`), flex wrap with gap, `align-items: flex-end`, `align-self`, equal shrink and `flex-basis`,
floats (right, `clear`, side by side, a float not moving a following block box, `overflow: hidden` containing a float), text
wrapping in a 1 px box (one line per word, `nowrap`, a short text on one line), `min`/`max` width and height, `box-sizing` with a
percentage width, vertical margins in flex (items and container do not collapse), and `position: fixed` / `sticky` at scroll 0.
Every expected box was worked out from CSS 2.1, Flexbox and Grid by hand before the first run, with fixed line heights so no
font metric enters; a run showed all 60 equal, and flipping one value made the test fail, so the check is live. `EXPECTED_FAILURES`
(name, reason) stays the place for a case the engine gets wrong: the test fails on any unlisted failure and prints a case that
starts passing. Not covered: text that depends on font widths, painting, writing modes, `position: sticky` once the page has scrolled
(the window-free probe never scrolls), subgrid, and anything the 800x600 viewport does not exercise.
## D36: bookmarks and visits are TSV files under $XDG_DATA_HOME, listed by generated internal pages

Why: a browser needs to get back to a page it marked or visited. Persisting plain TSV files keeps the
format greppable and needs no dependency or database; the listing pages must not be fetched from the
network, since they are built from data the user already has.

How: `$XDG_DATA_HOME/meowrust` (or `~/.local/share/meowrust`) holds `bookmarks.tsv` and `history.tsv`,
one `url<TAB>title<TAB>unix-seconds` record per line; tabs and newlines in page-controlled text become
spaces. Ctrl+D appends the active tab's URL and label to bookmarks; every successful top-level load
(including the initial page, link clicks, address entry, Back/Forward and Reload) appends to history.
Ctrl+B and Ctrl+H show self-contained HTML built in-process at the internal URLs `meow://bookmarks` and
`meow://history`; those pages carry only absolute links, no sub-resources, and are never fetched. History
shows the last 500 visits, newest first. Tests use a temporary data home through `Store::for_data_home`,
so no environment variable or ambient file is touched.
Date: 2026-12-10.

## D37: docs/ARCHITECTURE.md is checked against the code, and says where each boundary is enforced

Why: the architecture file still described M0-M2 (three crates, "no URL bar, tabs, forms or JS yet") while the code has eight
crates, tabs, forms, cookies, JavaScript with budgets, and a 256 MiB window thread. It now lists every crate and its job, the road
from a typed address to pixels, the threads (process main thread, the `meow-shell` worker that also runs all page JavaScript,
one `meow-net` thread per sub-resource), and a security table whose every row names the `file:line` that enforces it. Each
citation was checked by reading the line it names (44 in the files that changed while this was written). The M1 research
sections (stack choice, dependency table, layout cost) are kept as the record they are, with a status note where D26 changed the
picture.
Writing it found five things true of the code that the docs did not say (listed in the file's "Known gaps"): top-level navigations
bypass the cookie jar (`nav.rs:29`, measured with a loopback server), a page `<title>` is printed to stderr unescaped by the tab
list (`main.rs:351`), navigations ignore the response charset (`nav.rs:31`), the window thread waits for navigation fetches, and
deep nesting still aborts at some depth. They are recorded, not fixed here (this change touches only the two doc files).
Date: 2026-12-10.

## D38: the mouse side buttons are Back/Forward, Alt+Home is the start page, F5 reloads, Escape is inert

Why: the window had no mouse history navigation, and no key that returned to the page it opened with, so a
five-button mouse or a Home key could not reach either.

How: `nav::mouse_action` maps `MouseButton::Back`/`Forward` to `Action::Back`/`Forward`, and `main` acts on
the button press in `PointerButton` (the release falls through like any other unhandled event). `Alt+Home`
maps to a new `Action::Home`, which loads the page the window opened with again as a new history entry:
`Navigator` keeps that start URL from `start()`, and does nothing when the start target was not parseable.
F5 was already `Reload`, the same action as Ctrl+R. Escape is not special while not editing: it stays the
page's key (`Pass`, which scrolls nowhere), so a keypress during the synchronous top-level load does nothing.
The key/button mapping is covered window-free in `tests/navigation.rs` (the mapping is the testable unit);
the `main.rs` event wiring itself is not unit-tested.
## D39: a release is one tarball built by `scripts/release.sh`, and the user installs it without root

Alternatives rejected: a distro package (needs root and one recipe per distro, and nothing here is
worth packaging twice); an installer script inside the tarball (a release artifact that writes to the
user's disk is another thing to audit, and `install` already does the two copies); `cargo install`
(rebuilds the workspace, so it needs the toolchain on the installing machine, and it cannot ship the
`.desktop` file).

Why: the release is a stripped `meow-shell`, and the desktop entry is the part a user cannot easily
write themselves.

How: the script runs `cargo build --release -p meow-shell`, copies the binary into a staging directory,
strips that copy (the cargo artifact under `target/` is never modified) and packs `meow-shell`,
`README.md`, `LICENSE` and `meowrust.desktop` into
`dist/meowrust-<git describe --always --dirty>-linux-x86_64.tar.gz`. `--dirty` plus a name that keeps
only `[A-Za-z0-9._-]` means a modified tree cannot pass as a release and the name is safe in a shell.
`dist/` is gitignored. The entry declares `Exec=meow-shell %u` and `text/html` with
`x-scheme-handler/http(s)`, so `docs/INSTALL.md` installs with two `install` calls under `$HOME/.local`
and `xdg-mime default` registers it. No x86_64-only claim beyond the name: the binary is whatever the
building host produced.
Date: 2026-12-10.

## D41: Ctrl+= / Ctrl+- / Ctrl+0 zoom the page, and the zoom belongs to the tab

Why: the window had no way to make a page bigger or smaller. blitz-shell has its own Ctrl+= shortcut, but
it zooms the document currently in the window, so with tabs the zoom would follow a tab switch instead of
staying on the tab the user zoomed.

How: `key_action` maps Ctrl+`=`, Ctrl+`-` and Ctrl+0 to `ZoomIn`, `ZoomOut` and `ZoomReset`, which
`nav::Tabs` applies to the active tab's `zoom` field (1.0 is 100%). `zoom_after` steps by 0.1, the same
step blitz-shell uses, keeps the value on the tenth grid so repeated steps do not drift (1.0 - 0.1 - 0.1
is 0.8, not 0.79999995), and clamps it to 0.25-5.0 so a stuck key cannot blank or explode the page. The
value lives in the tab, not in the document, so a navigation in that tab keeps it. The window puts it on
the document's viewport (`Document::viewport_mut().set_zoom`) not only after a zoom key but after every
document swap — navigation, tab switch and tab close — because `View::replace_document` hands the new
document the viewport of the one it replaced. Covered window-free in `tests/navigation.rs` (key mapping)
and `tests/tabs_forms.rs` (per-tab state, stepping, clamping, survival across a document swap). Not
covered: the `main.rs` event wiring, and the numpad `+`/`-` keys, which are not shell shortcuts (only
`Equal`/`Minus` zoom, the set blitz-shell handles).
Date: 2026-12-10.

## D42: typed text that is not a URL is a web search (DuckDuckGo's HTML page)

Why: the address bar returned `BadUrl` for anything it could not make a host of (`rust lang`, `hello`), made `https://mailto:a@b.com/`
of `mailto:a@b.com`, and had no `about:blank`. `meow_nav::parse_entry` now decides in this order: explicit `http(s)://` and `file://`
are taken as written; `about:blank` is itself; a path that exists is a `file://` URL; `scheme:rest` for any other scheme is a search
(`mailto:`, `javascript:`, `about:config`) except `scheme://` of an unknown scheme, which stays a `BadUrl` because nothing would load
it; text with whitespace or an `@` is a search; otherwise it is a host (`https`, or `http` for `localhost` and IPs, including
`localhost:8000` and `127.0.0.1:8000/x`), and a host with no dot is a search. A search is
`https://html.duckduckgo.com/html/?q=<form-urlencoded text>`: DuckDuckGo's HTML-only page works without JavaScript, and the query
goes through `url`'s `query_pairs_mut`, so `&`, `+`, `?` and non-ASCII are encoded. The shell shows `BLANK_PAGE` for `about:blank`
(one branch in `Navigator`'s `load`, `meow-shell/src/nav.rs`), and it enters history like any page.
What it costs: typing text to a search engine sends that text to DuckDuckGo (nothing is sent for a URL, a host, an existing path or
`about:blank`); there is no top-level-domain check (`node.js` is a host, `intranet` a search: type `http://intranet/`); the engine is
a constant, not a setting. The old test that expected `a b c` to be a `BadUrl` was changed on purpose: that input is a search now.
Table-driven tests: `meow-nav/tests/history.rs` (`entry_table`, `entry_rejections`, `an_existing_path_beats_a_search`) and
`meow-shell/tests/navigation.rs` (`about_blank_...`).
## D40: an in-memory HTTP cache, 64 MiB, least recently used, for GETs on the shared agent

Why: every navigation and every sub-resource re-downloaded what a server had said was reusable (a site's stylesheet on every
page). `meow-net/src/cache.rs` stores `200` GET responses for one browser run, nothing on disk. Freshness is `Cache-Control:
max-age`, else `Expires` minus `Date` (an unparseable `Expires` is already stale); `no-store` is never stored; `no-cache` is stored
and always revalidated; a stale entry with an `ETag` or `Last-Modified` is revalidated with `If-None-Match` / `If-Modified-Since`
and a `304` serves the stored body again (headers on the `304` replace the stored ones; `no-store` on it drops the entry); a
response with no lifetime and no validator, or with `Vary` other than `Accept-Encoding`, or over 16 MiB, is not stored; an error
status drops the stored copy; a POST to a URL drops its copies. The total is 64 MiB of body (plus small per-entry overhead), and
past it the least recently used entries are evicted.
Cookies: the key is the URL plus whether the request used the cookie jar (D30), so a response fetched cookie-less for a third-party
embed is never handed to a first-party request, or the other way round. Cached bodies are still held to the caller's size limit.
It applies to `load`, `fetch`, `fetch_for` and the sub-resource provider; `post` and the test agents with their own timeouts
bypass it. A conditional request turns off ureq's "4xx/5xx is an error" for that one request, and `send` still turns every
non-2xx status except the awaited `304` into `NetError::Status`.
Not done (marked `shortcut:` in `cache.rs`): heuristic freshness from `Last-Modified`, `stale-while-revalidate`/`stale-if-error`,
`s-maxage`, `Pragma`, a copy per `Vary` variant, persistence, and a linear scan for the LRU victim. The shell's page navigations
(`nav.rs` `load_http`) build `MeowNetProvider::new()`, which has no document and so counts as third-party: they use neither the
cookie jar nor the first-party cache partition, only a cookie-less one. Giving them a document-aware provider fixes both.
Status: fixed — `load_http` now goes through `meow_net::load_with_final_url`, so a page navigation uses the shared agent and both
apply (the cookie jar and the first-party cache partition); the document-aware provider this note asked for was not needed (D45, D46).
Tests: unit tests of dates, lifetimes, revalidation and LRU order in `cache.rs`; loopback tests in `tests/http_cache.rs`.

## D43: M8 order of work, from the first measurement after the fontique fix (F010)

Why: with the fontique fix (D26) the first load of `medium.html` is 66 ms and `large.html` 638 ms on the i5-4300U (from 1,381 ms and
14 s). F010 splits what is left: text construction is about 20 us per shaped block and 58 % of the large page's first resolve;
document setup costs about 40 ms on every document built because each one enumerates the 1,327 installed fonts (a one-font
fontconfig drops the 831-byte page's `parse` from 47 ms to 7-9 ms); layout is 25 % of the large first resolve and 23 % of the medium.
Decision, M8 proceeds in this order: (1) one process-wide `FontContext` passed through `DocumentConfig.font_ctx` to every document
(navigation, new tab, the tab-switch stand-in) — about 40 ms per document, trivial to verify with `bench/m8_phase_medians.py`;
(2) profile text construction with a real profiler (none on the build laptop) before changing it, then spike viewport-first text
construction in a vendored blitz-dom, the only candidate with an order-of-magnitude effect on long pages; (3) leave layout and
style alone until a realistic page shows them. Paint/rasterization time is still unmeasured and needs a machine with a GPU.
Date: 2026-12-10.

## D44: one renderer for every error page, in `meow-nav`

Why: the shell built its error page from `error.to_string()` in one function and a second, separate function for refused links, each
with its own wording and the same cryptic technical sentence ("could not connect to X: io: ..."). `meow_nav::error_page_html` now
renders every `LoadError` kind: the title `Cannot load page`, the heading `Cannot load this page`, one plain sentence saying what
happened, the address, the technical detail (small, "Details: ..."), a hint when one helps (DNS errors and bad addresses say to
check for typos), a "Try again" link, and the key reminder. "Try again" is an ordinary link to the same address: clicking it goes
through `Navigator::go`, which loads it afresh and, if it now succeeds, adds it to history like any link (a failed load
adds nothing, so the error page itself is never an entry). It is offered only for `http(s)` and `file` addresses and never for `BadUrl` or a refused link, so it cannot be
turned into `javascript:` or the like. All text and the `href` are escaped (`& < > " '`). A new `LoadError::Refused { url, reason }`
carries what used to be the shell's ad-hoc "unsupported link scheme" page, so refusals look like every other error; the shell's
`error_page` is now a thin wrapper and its old `message_page`/`escape` are gone.
Limits: a failed `file://` address retried from a web page is refused again by the scheme rule (`go_from`: "a web page cannot open a
local file"), because the page the link sits on is the error page and the document before it decides; the retry works from the
address bar. HTTP status wording covers the common codes only (400, 401, 403, 404, 410, 429, 500, 502, 503, 504).
Tests: `meow-nav/tests/error_page.rs` (a table over every variant, escaping with `<script>`, quotes and `&` in every position,
retry-link rules).
Date: 2026-12-10.

## D46: an image or a text response gets a page this browser generates (M6)

Why: opening `http://host/photo.png` or a `.png` file directly went through the HTML parser, which showed the
raw bytes as text — nothing like the browsers this project compares itself to. The two things a browser shows
instead of downloading are an image and plain text.

How: `meow_nav::view::kind(url, content_type)` answers `Page`, `Image` or `Text`. The response's
`Content-Type` essence decides: `text/html` and `application/xhtml+xml` are pages, `image/png|jpeg|gif|webp`
are images, any other `text/*` is text. Without a header (a file read from disk has none) the name's
extension stands in — `png|jpg|jpeg|gif|webp` are images, `txt|text|md` are text — and anything else stays a
page, which is what parsing it as HTML did before. `view::image_page` builds a tiny wrapper: a grey `#3b3b3b`
body, flex-centred, one `<img src>` pointing at the URL the body came from, title and alt the file name, all
escaped; `view::text_page` puts the decoded body, escaped, in a `<pre>` that wraps. Both are pure string work,
so they live in `meow-nav` (unit-tested there), and `meow-shell/src/nav.rs` only picks between them in
`page_html`. meow-net gained the plumbing the choice needs: `Loaded.content_type` (the response header, `None`
for a file) and `load_with_final_url` (body, URL after redirects and header in one request). The top-level
fetch therefore goes through meow-net rather than Blitz's `NetProvider` plus a channel, which cannot see
headers at all; that is the same shape the unmerged `hermes/downloads` branch adds, so the two converge
instead of duplicating when they meet. Tests: five unit tests in `view` (classification by type and by name,
header outranks name, the wrapper's shape, URL and body escaping) and five window-free integration tests in
`crates/meow-shell/tests/image_docs.rs` — a PNG response and a `text/plain` response over loopback, a `.png`
and a `.txt` file, and a `.png` URL served as HTML that must still be parsed as a page. Making `kind` always
return `Page` fails four of the five integration tests and two of the unit tests. Only PNG decodes: meow-shell
still enables the `image` crate's `png` feature alone (D19), so a jpeg/gif/webp page is grey until that
changes (KNOWN_ISSUES).
Date: 2026-12-10.

## D45: a top-level response that is not a page is saved as a download (M5/M6)

Why: a link to a PDF, a zip, or any `Content-Disposition: attachment` response was fed to the HTML parser, which showed the binary
bytes as text. Browsers save it instead and show where it went.

How: `meow_nav::download` decides and does the file work, window-free. `should_download` reads the response's
`Content-Type`/`Content-Disposition`: an attachment, or a media type that is neither HTML nor `text/*` nor `image/*` (a missing type
stays renderable, or header-less loopback pages would become files). `file_name` takes `filename`/`filename*` from the header and
otherwise the last URL segment, sanitised to ASCII letters, digits, space, `.`, `-`, `_`, `(`, `)` and stripped of leading dots, so a
header cannot name a path or a dotfile. `downloads_dir` is `~/Downloads` (`HOME` unset falls back to `.`), and `save` writes with
`create_new`, so a repeat download gets `name (1).ext` instead of overwriting and a racing writer can never be clobbered.
`meow-shell/src/nav.rs` keeps the directory on the `Navigator` (`with_downloads` for tests; `sibling` carries it to a new tab) and
`load_http` saves the body, then returns a small "downloaded to <path>" page as the document.

meow-net carries the headers the decision needs: `Loaded.content_type`/`content_disposition`, and `load_with_final_url` (body, final
URL and headers in one request, first-party so the shared agent's cookie jar and HTTP cache apply — the same request `load` makes).
The HTTP cache stores both headers in its `Hit`, so a cache hit answers exactly like the response it replaces; without that, a cached
PDF would render as a page.

Merged on top of the redirect-base-URL, mouse-side-buttons, address-search, http-cache, error-page and image/text-page
work: `load` keeps `about:blank`, the `Navigator` keeps Alt+Home's `home` field beside the download directory, every `load` call site
passes the navigator's downloads, a failed load is still rendered by `meow_nav::error_page_html` (D44), and a response that is not being
downloaded still goes through `page_html` (D46), so an image or a text response is unaffected. The shell's own `escape` comes back with
the download page only, for the path in it; D44 had removed the copy the error page used.
The branch's original message cites D30, but D30 had meanwhile gone to cookies; this entry is that decision, numbered at merge time
(main took D40 for the HTTP cache, D43 for the M8 measurement, D44 for the error page and D46 for the image/text pages; this branch
keeps its `content_type` field and its own `load_with_final_url`, which D46 also added, so the two converge here rather than duplicating).

Tests: three over loopback with a temp download directory — a PDF saved and replaced by the status page, HTML still rendered with an
attachment winning over its type, and a repeat download numbered rather than overwritten; the `meow-nav` unit tests cover
`should_download`'s matrix, header/URL naming, `filename*` decoding and the numbering.
Date: 2026-12-10.

## D47: a page's `fetch()` runs on its own thread and settles on the event loop

Alternatives rejected: doing the request inside the native (the UI thread would wait on the network, which
is the one thing this must not do); a `XMLHttpRequest`-style poll owned by the page with `setTimeout` (the
page would decide when the result is looked at, and a pending request would be invisible to the loop);
streaming the body as it arrives (nothing reads a partial body yet, so a `Response` holds the whole thing);
letting `fetch()` see cross-origin responses (CORS would have to be implemented on the same day: as it is,
one rule — same origin — is the whole policy).

Why: pages use `fetch()` for everything from a comment box to a game, and a browser without it is the
static half of the web. The request must not block the window, and the promise must settle where the page
can safely touch the DOM — the event loop.

How: `meow-js` installs a `fetchStart` native; the prelude's `window.fetch` validates the call, hands the
URL, method, headers and body to it and keeps the promise's `resolve`/`reject` in a map keyed by a request
id. The native refuses what the page cannot have — an invalid URL, a method other than GET or POST, a GET
with a body, a header whose name is not an HTTP token or whose value carries CR, LF or NUL (so a page
cannot smuggle a header into the request) — by *returning a message*, which the prelude turns into a
rejected `TypeError`, rather than throwing. Anything else runs on a `meow-fetch` thread through
`meow_net::fetch_page`: the agent for the page's own site, so the same cookies (D30), the same timeouts and
`MAX_BODY_BYTES` cap as a document, and — new here — the response even when its status is not 2xx, with its
status and headers. That last part is why `send` turns ureq's status-as-error off for that request (as the
conditional requests of D40 already did for theirs) and the status is judged here instead: `Raw::success`
keeps R4 for `load`/`fetch`/`post` (a non-2xx is still an error there), while a page's `fetch()` sees
`status` and `ok`, with a 404's headers and body intact. Only
same-origin http(s) targets are allowed: `same_origin` compares scheme, host and port with the document's
URL, so a `file://` page (opaque origin) can fetch nothing. The event loop collects results in
`PageDoc::tick`, which polls `Js::poll_fetches` before running timers; each settled fetch resolves or
rejects its promise and drains the microtasks in one `Js::host` call, so a `.then` chain is complete before
`tick` returns, and `tick`'s `true` is what makes the window redraw. While a request is in flight
`PageDoc::next_timer` reports `FETCH_POLL` (5 ms) ahead, because the fetch thread cannot wake the loop
itself.

Covered window-free: `crates/meow-js/tests/fetch.rs` runs a loopback server and asserts the request line,
method, headers and body on the wire, a 200 with its `status`/`ok`/`Content-Type`/`text()`, `json()`, a 404
with its body (the case the status-as-error config would have swallowed), a cross-origin refusal with the
exact `TypeError` text, and three synchronous refusals that must send nothing.
`crates/meow-shell/tests/js_fetch.rs` proves the driver: `tick` settles the promise and reports work, and
`next_timer` is `Some` while the fetch is in flight and `None` after. Shortcuts, each a thing to revisit:
the loop polls a pending fetch every 5 ms instead of being woken by it; the body is copied into one JS
string (a 32 MiB response costs that much of the engine's 64 MiB heap, and there is no streaming); a page's
`fetch()` bypasses the HTTP cache of D40 (a stored entry has no status or headers to report); only a
string body is accepted (no `FormData`, `Blob` or `ReadableStream`); no `AbortSignal`, no `credentials` /
`mode` / `redirect` options; `Headers` is one-shot for `get`/`has`/`forEach`, not iterable as a spec
`Headers` is; and there is no forbidden-header list, so a page can name `Host` or `Content-Length` and have
it sent as the page gave it.

Date: 2026-12-10.

## D48: a form POST goes through `meow_net::post`, and its history entry never re-sends it

Why: a POST form was logged and dropped, so every login form was a dead end. `meow_net::post` already existed;
what was missing was the encoded body, a page built from the answer, and a history entry that does not replay the
request.

How: blitz-dom hands the submit to `NavigationProvider::navigate_to` as a `NavigationOptions` carrying
`method = POST`, the form's `enctype` and `Body::Form(entries)`. `interact::encode_form` turns the entries into
the request body: `application/x-www-form-urlencoded` (space as `+`, via `url::form_urlencoded`), or
`multipart/form-data` with a boundary per request when the enctype says so. Text fields only: a file entry would
need the file's bytes, so it is left out. `LinkNav` queues the request with its body, and `Navigator::submit`
sends it with `meow_net::post` — the shared agent, so the site's cookies go out with the request and the
response's `Set-Cookie` comes back into the jar — then shows the response as the page, named by the final URL
after redirects. History entries now record `meow_nav::Reached::Post`, and Back/Forward/Reload onto one show a
built-in "This page was the result of a form submit" page instead of sending the form again (browsers ask first;
there is no dialog here). The same URL reached once by a GET and once by a POST is two entries.

A POST was the one top-level request that used the jar while page navigation did not, which made the flow
useless: the next page load dropped the session cookie. In the merged code that is fixed where page navigation
itself was fixed (D45, D46): `load_http` goes through `meow_net::load_with_final_url` on the shared agent, so a
top-level load always uses the cookie jar and the first-party cache partition, and the cookie a POST set rides the
next GET. The branch's own shape for this — handing the page a navigation started from to
`MeowNetProvider::new_for`, so that only a same-site load was first-party — was dropped in the merge, because the
shared agent is first-party for every top-level navigation. Covered window-free: `tests/post_forms.rs` (loopback login:
the body arrives, the answer becomes the page, the cookie rides the next GET, and back/forward/reload send the
form exactly once), `tests/tabs_forms.rs` (urlencoded and multipart bodies queued from a real submit) and
`tests/interaction.rs` (a POST is queued with a body, PUT is still dropped). Not covered: the `main.rs` event
wiring, file inputs, forms on `file://` pages, and a POST whose answer is a redirect (ureq follows it as a GET).

## D51: the html5lib tokenizer suite runs through html5ever's own tokenizer, offline, with its own count

Why: the tree-construction suite measures the tree the browser builds, but the first stage of the pipeline —
the tokenizer — had no conformance count of its own, and its corpus (6824 JSON cases) has been sitting in the
`ref/` clone since D14 counted it.

How: `crates/meow-conformance/src/tokenizer.rs` reads `ref/html5lib-tests/tokenizer/*.test` (the clone pinned at
c5495c5; `MEOW_HTML5LIB_TOKENIZER_DIR` overrides the path, and the default points into the main tree's `ref/`
exactly as the tree suite's default does). Each case feeds its `input` to `html5ever::tokenizer::Tokenizer` in
every state its `initialStates` names (`Data` when it names none) with the case's `lastStartTag` set, and compares
the token list with the case's `output`. Three shortcuts, all of them visible in the results rather than hidden:
parse errors are not compared (the corpus writes them as `code`/`line`/`col`, the tokenizer reports `ParseError`
tokens with wording of its own, and a mapping table would be larger than it is worth); the tree builder is not
emulated (the corpus states each raw-text case's initial state; measured with `TokenSinkResult::RawData`/
`Plaintext` emulated and without, the same 31 cases fail); a lone surrogate in a JSON string becomes U+FFFD,
because a Rust `String` cannot hold one. The JSON is read by a strict ~150-line reader inside the module: this
corpus is the only JSON the crate ever reads, and a parser dependency would need a finding of its own. A leading
U+FEFF is data, not a byte order mark (`discard_bom: false`), which is what the corpus expects.

`main.rs` prints a second line, `CONFORMANCE ok html5lib-tokenizer=<passed>/<total>`, and `scripts/gate.sh` now
requires a line per suite — the `ok` form or the visible `SKIP CONFORMANCE html5lib-tokenizer=` when the vendored
files are absent — so a suite that stops reporting fails the step instead of quietly shrinking the output. At this
revision the suite passes 6793/6824. The 31 failures are listed in `tokenizer-expected-failures.txt` and are all
the corpus's xml-violation expectations: `<?...>` as a ProcessingInstruction (test2/test3, 28 cases) and the
U+FFFF/U+000C/comment replacements in xmlViolation.test — a mode html5ever's tokenizer does not have. The list
behaves like the tree suite's: a listed case that passes, or an unlisted case that fails, fails the check, so the
count can only go up deliberately.

## D52: every request says what this build is and what it can use

Alternatives rejected: keeping ureq's default `User-Agent` (`ureq/<version>`), a per-request
`user-agent` header instead of the agent setting, and spelling `Accept-Encoding` out by hand.

Why: a server that sniffs for a browser — or merely for something that is not a script — serves a
degraded page or a 403 to a bare `ureq/3.6.0`, and a log line naming ureq cannot tell two builds of
this browser apart. `Accept` is the same story from the other side: a document, an image and a
stylesheet want different bytes, and a server that content-negotiates picks on it. Asking for a
language the UI does not have, or for an encoding we cannot decode, is worse than asking for nothing.
`Accept-Encoding` is left to ureq, which builds the value from its own compiled features (`gzip`;
the `brotli` feature is off) and decodes exactly what it advertises, so hard-coding the value would
be one more thing to forget if the feature set changes; the test pins the invariant instead.

How: `USER_AGENT` is `Mozilla/5.0 (X11; Linux x86_64) meowrust/<CARGO_PKG_VERSION>`, set in
`build_agent`, so the shared agent and the per-site third-party agent (D30) both carry it, and ureq
also sends it on a proxy `CONNECT`, where a per-request header cannot reach. `accept` and
`accept-language: en` are set per request in `send` through one generic helper, which also carries a
page's own `fetch()` headers (D47) after ours, so a name the caller repeats is sent as it gave it. A document (`load`, `fetch`, `fetch_with_timeout`, `fetch_with_limit`, `post`)
asks for `text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8`. A sub-resource keeps the
`Accept` its caller already set — blitz-dom's `stylesheet_request` marks stylesheets with
`text/css,*/*;q=0.1`, and that value says what the caller will do with the bytes — and otherwise
takes one from its URL: image extensions get `image/*,*/*;q=0.8`, `.css` gets `text/css,*/*;q=0.8`,
anything else `*/*`. Blitz's `Request` has no destination field (blitz-traits 0.3.0-beta.7,
`src/net.rs`), so the extension is the only signal a `NetProvider` gets; revisit if Blitz grows a
destination. Tests: `crates/meow-net/tests/headers.rs` runs seven kinds against a loopback server that
keeps each request head (document, form post, image, stylesheet with and without the caller's
`Accept`, a script, and a cache revalidation) and asserts the `User-Agent`, `Accept-Language` and `Accept`
on the wire,
plus that every `Accept-Encoding` token offered is one ureq decodes, and that the conditional request the
HTTP cache (D40) makes when it revalidates a stored copy carries the same headers — the cache path builds
its request through the same `with_headers` call, so a cache hit sends nothing and a revalidation
sends what any other request does.
Date: 2026-12-10.

## D49: text selection is blitz-dom's, the clipboard is winit's, and only select-all is ours

Alternatives rejected: a selection model and hit test of our own over `TextLayout` (blitz-dom already has
both, including the anonymous-inline-root handling we would have had to re-derive: `find_text_position`,
`set_text_selection`, `extend_text_selection_to_point`, `get_selected_text`); painting the highlight
ourselves (blitz-paint draws it from `get_text_selection_ranges`, and the text-input selection from the
editor's own geometry); an `arboard` dependency for the clipboard (the text already goes to the document's
shell provider, and a document in a window has blitz-shell's, which hands it to winit's own clipboard API —
`winit_core`'s `data_transfer` — so no crate was added); and letting the shell swallow Ctrl+A whenever it is
pressed (a focused text field selects its own text, and only the page can do that).

Why: a browser that cannot select text is not usable for reading, and nothing can be copied without a
selection. A drag, Ctrl+C, and a field's own Ctrl+C/X/V and Ctrl+A already existed in the libraries; what the
shell owed them was the events, because it is the shell that decides which keys and pointer moves are its own.

How: `main.rs` already forwards every event it does not handle to blitz-shell (`self.inner.window_event`),
which turns winit's `PointerMoved` into `UiEventData::PointerMove` and a key into a `BlitzKeyEvent`, and
`PageDoc::handle_ui_event` routes both through blitz-dom's `EventDriver`. So a drag selects (the anchor is set
on pointerdown, the focus extended on pointermove past a 2px threshold) and requests its own redraw; Ctrl+C
on a page is `Action::Pass` in `key_action`, so the shell never takes it (while its own entry is being edited
it swallows it, like every key it does not type), and blitz-dom copies a page selection through
`doc.shell_provider.set_clipboard_text`. That provider is `BlitzShellProvider` for a document in a window
(installed when the window is created, carried to the next document by `View::replace_document`, which is how
a tab switch keeps it), and it becomes `BlitzShellEvent::SetClipboardText` for the event loop and winit. A
focused text field is copied by its own editor: `apply_keypress_event` sends Ctrl+C/Ctrl+X to the clipboard,
requests it for Ctrl+V, and selects all on Ctrl+A.
New here: `Action::SelectAllPage` — Ctrl+A with no alt, while the shell's own entry does not have the
keyboard — and `interact::select_all_text`, which selects from the start of the page's first laid-out inline
root to the end of its last (`TreeTraverser` plus `set_text_selection`, the endpoints a drag makes), and asks
for a redraw when it selected anything. main.rs checks `interact::page_wants_keys` first — the same predicate
keyboard scrolling uses — and hands Ctrl+A to the page when a text field has focus, so the field selects its
own text instead.

Covered window-free: `tests/selection.rs` drives a real drag through `PageDoc::handle_ui_event` (down, move,
up at points the document's own `find_text_position` maps to the wanted offsets, so no glyph position is
guessed) and reads the text back with `get_selected_text`: the whole two-paragraph page, and `"alpha"` alone
for a drag inside one paragraph. `select_all_text` selects the whole page, and selects nothing on a page with
no text. A click into an `<input>` turns `page_wants_keys` on, which is what makes the shell leave Ctrl+A (and
Ctrl+C) to the page. `tests/navigation.rs` pins the key mapping: Ctrl+A is `SelectAllPage` on a page and
`SelectAll` while editing, and Ctrl+C is `Pass` on a page.
Not covered: the `main.rs` wiring itself (it needs a window), and the copy to the clipboard — pressing Ctrl+C
in a test needs a `BlitzKeyEvent` carrying the CONTROL bit, whose type (`keyboard_types`) blitz-traits does not
re-export, so it would need a dev-dependency on that crate; the copy is upstream code read, not exercised
here. Double-click word and triple-click line selection: blitz-dom's pointer handling has double-click
detection and word/line selection for text inputs; whether the same is wired for page text is not verified.

Date: 2026-12-10.

## D50: a new tab and a launch without a target show a generated start page

Why: a new tab showed a blank page, and `meow-shell` with no target was a usage error, so the two places a browser
usually offers a way in were dead ends.

How: `store::start_page` — the module that already generates `meow://bookmarks` and `meow://history` — builds a
self-contained page: a search box, a GET form to `meow_nav::SEARCH_URL` (since D99, the configured engine; the DuckDuckGo HTML endpoint the address
bar's search already uses, so submitting the form is the same query the browser would run), and the
`START_BOOKMARKS` (8) most recent bookmarks from `bookmarks.tsv` as links, newest first. Both the form action and
the titles and hrefs go through the existing `text`/`attr` escapers. The page has no sub-resources at all — no
script, image, stylesheet or iframe — so showing it cannot make a request; it is generated from memory and never
fetched, and `meow://start` is deliberately not pushed into history or made Alt+Home's target, so nothing later
tries to load it.

Wiring: `main.rs` shows it for `Action::NewTab` (instead of `BLANK_PAGE`) and for a launch with no target.
`parse_args` now answers `Some((None, frames))` for "flags but no target", which is no longer a usage error, and
`USAGE` reads `[<target>] [--frames N]`; a target the user did give still goes through `meow-net` before any window
exists, so an unreadable target is still an error naming it with no window (R29/D15). Exit code 2 is unchanged for
real usage errors (unknown flag, bad frame count, two targets), and a launch without a target makes no request.

Tests: `crates/meow-shell/tests/start_page.rs`, six window-free tests over a temporary data home — the GET form and
its `q` field, the eight most recent bookmarks newest first (of ten, the two oldest left off), no bookmarks meaning
the form alone, no sub-resources and no `https://` beyond the form action and the links, escaping of a URL with `&`
and a title with `<script>`/quotes, and the data-home seam itself — plus `parse_args`'s own test for the no-target
case. Forcing the bookmark list to keep append order fails the newest-first test.

Limits: no bookmark management from the page, and no ordering but append order (no frecency, no thumbnails).
`docs/ARCHITECTURE.md` and `docs/USER_GUIDE.md` still need a line each for the page and for a launch without a
target no longer being a usage error; both are the Orchestrator's files.
Date: 2026-12-10.


## D56: (the same decision as D52, recorded twice by a merge — this number is kept only to say so)

A merge wrote that decision twice, once as D52 and once as D56, and the copies then drifted: the one that was
kept up to date is D52 (it has the page's own `Accept` winning over ours, and the `with_headers` call the
cache revalidation goes through), while this copy still said `with_common_headers` and the older wording. The
batch 4 review flagged the two identical titles (N4/D78). D52 is the live entry and the one the code cites;
nothing cites D56.

## D53: page title cleaning and meta refresh live in meow-nav as pure functions
`meow_nav::display_title(raw, url)` collapses whitespace and control characters, trims, cuts at 80 characters with `…`,
and falls back to the URL's host (else the URL). `meow_nav::parse_refresh(content, base)` reads `N; url=...`: `N` whole
seconds clamped to 0..3600, `;` or `,`, `url=` case-insensitive with optional quotes, resolved against the page URL. A bare
`N` (reload) and any malformed value are ignored, and the title is text only, so markup in it stays literal characters.
The shell only extracts the title text and the meta from the document (`page_label`, `page_refresh`) and, when the delay
is due, follows the URL with `Navigator::go` like a clicked link (same scheme rules, same tab). A refresh to the page's
own URL is dropped, and a tab switch, close or any other page swap cancels a pending one.
Why: both rules are string logic, so they are testable without a window; the shell keeps only the timing. A reload-style
`N` alone is skipped because `0` would be a fetch loop and nothing needs it.
Test: `crates/meow-nav/tests/page_meta.rs` (cleaning, truncation, fallbacks, every refresh form, cap, rejects) and
`title_and_refresh_come_from_the_document` in meow-shell. The timing in `about_to_wait` and the window title are not
covered window-free.
Date: 2026-12-10.
## D54: a panic writes one crash report with the backtrace and every tab's URL, and prints its path

Why: the hook from R28 prints the payload and exits 1, which is all a *console* needs and not what a bug
report needs. Everything that made the panic a mystery — the backtrace, which tabs were open and where —
was gone the moment the process exited, and the shell is exactly the kind of program whose failures are
panics deep inside the renderer (F008 §5).

How: `crates/meow-shell/src/crash.rs` owns the whole thing; the hook keeps printing the payload and gains one call to `record`. The report is one
text file at `$XDG_STATE_HOME/meowrust/crashes/<UTC time>.txt` (the `~/.local/state` fallback of the XDG
spec when the variable is unset; a relative `XDG_STATE_HOME` is ignored rather than written into), holding
the version, the time, the panic's location, its message, every tab's current URL in the same `[2*] <url>`
shape as the tab list, and the backtrace from `Backtrace::force_capture()`. The UTC stamp is computed in
`utc_stamp` (a dozen lines of civil-from-days arithmetic) rather than by adding a date crate: `AGENTS.md`
wants a finding for every new dependency and this needs one function. Two crashes in the same second do not
overwrite each other — the second report gets `-<pid>` appended.

Panic safety, which is most of the design: nothing in the write path can panic (`catch_unwind` around it,
`let _ =` on every write, no `unwrap`/`expect`), so a failed report costs the report and not the exit; the
tab list sits behind a `Mutex` read with `try_lock`, so a panic *inside* a tab update reports "unavailable"
instead of deadlocking the hook on a lock that thread already holds; and a panic caused by memory exhaustion
may fail to write the report at all, which is accepted — the backtrace is still captured with
`force_capture`, and nothing here claims to be an out-of-memory path.

The tab URLs are a snapshot, not a live view: a panic hook cannot borrow the window. `Tabs::urls` (nav.rs)
formats them, `Shell::refresh_title` republishes them (the title already follows every tab and navigation
change, so this is one call site instead of one per action), and `run` publishes the first page's URL before
the adapter probe so even a panic during startup names something.

The trigger in the test is a `MEOW_SHELL_PANIC` environment variable, read once in `run` between the first
URL publish and the adapter probe; nothing sets it in a normal run, and it exists so the whole path is
exercised in a real child process with no GPU and no compositor.

Covered: `crash.rs`'s unit tests (the stamp against known epochs including a leap day, the report's fields,
the two empty-tab-list cases told apart, the file name and the no-overwrite rule) and
`tests/crash_report.rs`, which spawns the binary with `XDG_STATE_HOME` pointed at a temporary directory and
asserts exit 1, the printed path, exactly one report, and that the report names the fixture's `file://` URL,
the location and the version — plus a second case with no `XDG_STATE_HOME` and no `HOME`, where the payload
and exit code must survive the missing directory. Both mutations were checked by hand: with `remember` a
no-op the URL assertion fails, and with the report written twice the "exactly one" assertion fails.
Date: 2026-12-10.


## D55: alpha is defined by docs/ALPHA.md, and a status line needs a file or a test behind it
`docs/ALPHA.md` holds the alpha definition (the owner's nine items in docs/HANDOFF.md), the M0-M8 exit criteria as they
stand, a per-feature status (done / partial / missing) and what is left before an "alpha 1" tag. A status line is only
written when a test file or a doc section backs it; "done (logic)" means window-free tests only, because no GPU run is
possible on the checking machine. Why: the milestone text had drifted from the tests (`--test history`, `--test
forms_post`), so a checklist that cites tests is the cheap way to notice drift. No code changed.
Date: 2026-12-10.

## D57: Ctrl+Shift+S paints the frame through the window's own painter and writes a PNG

Alternatives rejected: reading the window surface back (a swapchain readback needs the surface or the
renderer, and blitz-shell owns both without exposing either, so it would mean an upstream API — or a second
renderer writing to a texture the shell never hands out); a CPU painter (`anyrender_vello_cpu` paints the
same scene without a GPU, but the file would then not be the frame on screen — a different rasterizer,
different text and antialiasing); shelling out to a screenshot tool (`weston-screenshooter`, `spectacle`,
`gnome-screenshot`: it grabs a rectangle of the compositor's output, which catches other windows too, and
none of them is on every system); a date-formatting dependency (`chrono`, `time`: the civil-date conversion
is fifteen lines and exact for every day a `SystemTime` holds).

Why: a browser needs to say "this, here" without a second program, and the honest output is the frame the
painter produced, at the viewport's size, with the page's own fonts, CSS, scroll position and selection.

How: `screenshot::png` renders through `blitz_paint::paint_scene` into anyrender_vello's
`VelloImageRenderer` (through the `anyrender::render_to_buffer` helper), which is the same painter, with the
same arguments, that blitz-shell feeds the window surface with (`blitz_shell::window`'s two `paint_scene`
calls: the viewport size, `scale_f64()`, and the safe-area offsets, which are zero for a window without a
safe area). The buffer comes back RGBA8 with straight alpha — anyrender's `ImageRenderer` contract for the
vello backend, whose `base_color` is transparent — so every pixel is composited over white before encoding:
a page that paints no background is a white page rather than a transparent one. `image`'s PNG encoder (a
dependency already, with the `png` feature) writes the file; `screenshot::path_for` names it
`meowrust-<YYYYMMDDTHHMMSSZ>.png` under `$HOME/Pictures` (created if missing), and the shell shows
`Saved <path>` in the title for three seconds (`TITLE_HOLD`), waking the event loop at that deadline so an
otherwise idle window still reverts to the tab's title. Ctrl+Shift+S maps to `Action::Screenshot`; plain
Ctrl+S stays the page's, and while the shell's own entry has the keyboard the key is swallowed like every
other shell shortcut.
Two dependencies are added, both already in the tree at the same versions through blitz-shell:
`blitz-paint` 0.3.0-beta.7 (the painter) and `anyrender` 0.16.0 (the offscreen render helper and its
`ImageRenderer` contract). Nothing was patched upstream.

Covered window-free: `tests/screenshot.rs` pins the name at fixed instants — the epoch, a leap day, the
second before and after a new year, and February 2100 (a century that is not a leap year) — and the path
shape; encodes a 2x2 RGBA buffer of transparent, half-transparent red, opaque blue and opaque white pixels,
decodes it and checks the size and each pixel, so the over-white compositing is asserted rather than
assumed, and rejects a buffer of the wrong size; and saves a real page (built with `build_page`, laid out at
320x200) into a temp directory, reads the file back and checks the PNG signature, that the image is the
viewport's size rather than the page's full height, and that at least one pixel is not white. That last test
renders through anyrender_vello's image renderer, so it needs a Vulkan adapter — it creates its own device
and no surface — and it is not skipped anywhere: it fails where no GPU can be had, which is the same demand
the `--frames` headless proof makes. `tests/navigation.rs` pins the key: Ctrl+Shift+S is `Screenshot`,
Ctrl+S and Alt+Shift+S stay `Pass`.
Not covered: the `main.rs` wiring itself (a key press cannot be synthesised without an interactive session,
so the title's three seconds and the key's arrival in a real window are read, not exercised), and a
repeated key press builds a fresh device each time (no caching: a screenshot is rare, and a cached device is
a resource to manage and free).
Date: 2026-12-10.


## D58: the gate's test count includes the vendored fontique run and names the ignored tests
Why: `cargo test --workspace` does not see `vendor/fontique` (D26), so the gate ran its 9 tests in a separate step and left
them out of `tests=`. The gate now sums both logs, so `tests=` is every test the gate ran, and the TEST line adds
`ignored=N` for `#[ignore]`d tests (they were never in the figure; now a growing pile shows). Checked on 148c071 (the
reviewed tree): `cargo test --workspace` and the gate both give 326 there, so the gate drops no workspace test; the "316"
that was reported for it could not be reproduced and is not a figure this script prints for that tree. The fontique step
also only runs when `vendor/fontique` exists, because it made `scripts/tests/workflow_selftest.sh` fail on its throwaway
projects ("package ID specification `fontique` did not match").
`failure_paths::no_target_reaches_the_window_instead_of_a_usage_error` now looks for the `meow-shell:` line anywhere in
stderr (a Mesa driver warning may come first), with a test of that helper. The reviewer's S1-S13 are separate work; this
branch fixes none of them.
## D59: the compatibility survey is a script outside the gate, and it goes before the next round of page fixes

Alternatives rejected: a test in the suite (R19 keeps the whole suite offline — this one needs 25 live sites,
and their answers change under us, so a green run would say nothing about the next one); folding it into
`scripts/bench.sh` (that measures this tree's own fixture pages, where nothing can fail for the right
reason); running the survey by hand and pasting the numbers into a finding (then nobody can re-take it, and
"which build, which machine, how loaded" is exactly what one needs to read the numbers); reporting only the
load failures (a page that draws its frames and throws 34 script errors is not a page that works).

Why: every requirement so far has been checked against pages we wrote. Real pages are the only measure of
compatibility, and the survey is the cheapest instrument that tells the loader, the style/layout path, the
JavaScript surface and the network apart — per site, in one table.

How: `scripts/compat_survey.sh` loads 25 named, mostly-static pages one at a time with the release
`meow-shell --frames 2`, under one private `weston --backend=headless --renderer=gl` (the compositor
`scripts/headless_window.sh` already proves, started once for the whole survey rather than per page), and
records per site the load result (ok / error / crash / timeout), the frames drawn, the wall time of the run,
the number of `meow-js:` errors, the number of `meow-net: dropped` sub-resource failures, the `console.*`
lines and, for a run that did not render, the shell's own first error line. It keeps every run's stdout and
stderr under `--out` (a temp dir by default), writes the markdown table and a summary, and exits 0 whatever
the pages did: the script is an instrument, not a test, so nothing here can be gamed. It records the load
average with the timings, because a laptop compiling other work turns a 1 s page into a 30 s one. It takes
no screenshot (the offscreen render exists, D57, but the headless path has no trigger that is not a key
press), and it does not wait for sub-resources: both are named as gaps in F011, each with a proposed task.

One run is recorded in `docs/findings/011-compat-survey.md` (23 of 25 pages rendered, 13 logged JavaScript
errors, two never loaded; the five failure causes, each with the fix task it implies). The next round of work
takes those five in that order: the exit under live fetch threads, the certificate error with no way through,
the 4xx/5xx body that is thrown away, `self` and `navigator` missing from the JavaScript prelude, and the "not
a function" surface the bindings do not have. Re-running the survey is the check that a fix helped, and its
numbers are the only thing that says so.
## D60: a cross-site form POST carries no cookies and names the submitting document (S4)

Why: the batch 3 security review's S4 — a form on a hostile page posting to the victim's own site went out
through the shared agent, so the site's `SameSite=Strict` session cookie rode along and no `Origin` said
where the request came from. One click on a button is CSRF, and every other browser's Lax default prevents
exactly this. Reproduced before it was fixed, as a failing test:
`a_cross_site_form_post_sends_no_cookies_and_names_the_submitting_origin` in
`crates/meow-shell/tests/post_forms.rs` — a page on 127.0.0.1 (127.0.0.2 counts as another site to
`meow_net::site::same_site`) posts to the site that had set `sid=abc123; SameSite=Strict`, and the request
head the second server recorded showed `cookie: ***` and no `origin:`.

How: `Navigator::submit` now takes the submitting document's URL (`main.rs` passes the active tab's page,
which is the document the form was clicked in), and `meow_net::post_for(doc_url, url, content_type, body)`
picks the agent per *site*: the shared one (with the cookie jar) only when `site::same_site(doc_url, url)`,
otherwise a fresh cookie-less agent whose jar is dropped with the response. So a cross-site POST sends none
of the target's cookies — the plain equivalent of the Lax default, since the jar has no `SameSite` semantics
of its own — and keeps none from a `Set-Cookie`. Either way the request carries
`Origin: <scheme>://<host>[:port]` for the submitting document (`site::origin`, a default port left out), so
the target can tell a request a page of its own made from one that was forged. `meow_net::post` stays as the
document-less POST for callers with no document and for its own tests; the shell no longer uses it.

The test pins both halves, so the fix cannot decay into "stop sending cookies on POSTs": a same-site POST
still carries that site's cookie and still names its own origin.

Not covered: the jar ignores the `SameSite` attribute entirely (Lax and Strict cookies behave alike here;
this removes only the cross-site case), a page's `fetch()` POST sends no `Origin` yet (its own path, where
D30 picks the agent per site), and S1/S2/S3/S5 of the same review are not touched.
projects ("package ID specification `fontique` did not match"); the conformance step got the same guard for the same reason,
and the selftest passes again (20 checks).
`failure_paths::no_target_reaches_the_window_instead_of_a_usage_error` now looks for the `meow-shell:` line anywhere in
stderr (a Mesa driver warning may come first), with a test of that helper. The reviewer's S1-S13 are separate work; this
branch fixes none of them.
## D61: Tab walks the page's focusable elements, and Enter or Space activates them

Why: the key handling stopped at Ctrl+Tab (a tab switch) and left plain Tab to the page, so no link, button or form
field could be reached without the mouse, and a focused `<a>` or `<button>` could only be activated by clicking it.

How: three pieces, each where it is testable without a window. `interact::focusables` lists the elements Tab walks,
in document order, from Blitz's own `ElementData::is_focussable` (an `<a>`/`<area>` with an `href`, `<button>`,
`<input>`, `<select>`, `<textarea>`, `<summary>`, a sub-document, or anything with a non-negative `tabindex`), so the
order is the document's, not a list this browser keeps. `interact::focus_step(doc, back)` moves the focus along that
list with `BaseDocument::set_focus_to` — the same state change as Blitz's `focus_next_node`, which sets
`:focus`/`:focusring` and marks the ancestors dirty, so `:focus` and `:focus-within` restyle — and answers the node
it focused, or `None` at either end. Blitz's own walk wraps around the document instead of stopping, so this walks
its own list; `get_focussed_node_id` also reports the root element while nothing is focused, so a current focus that
is not in the list means "start at the end this direction starts at" (Tab: the first element, Shift+Tab: the last).
`interact::activate(doc, space)` says what Enter, or Space, does to the focused element: `Activation::Link(url)` when
Enter is on a link (Space on a link is left to the page, which scrolls it, as in other browsers),
`Activation::Clicked` when the focused element is a button (`<button>`, or an `<input>` of type
`submit`/`button`/`reset`/`image`), whose click is dispatched as the same pointer down/up pair a mouse click sends,
so Blitz's own activation runs — a submit button's form reaches the navigation provider, POST body and all (D48) —
and `Activation::None` otherwise.

Wiring: `nav.rs` maps plain Tab/Shift+Tab (no ctrl/alt) to the new `Action::FocusNext`/`Action::FocusPrev`; the
Ctrl+Tab arms above it still switch tabs, and `main.rs` moves the focus and asks for a redraw. Enter and Space stay
`Action::Pass` on purpose: what they do depends on what has the focus, so main.rs's `Pass` arm asks
`interact::activate` first and falls through to the old `scroll_key` when there is nothing to activate — which is what
leaves Space's scrolling, a textarea's newline and Enter inside a text field (Blitz's implicit submission) exactly as
they were.

Covered window-free: `crates/meow-shell/tests/tab_focus.rs`, eight tests over `tests/fixtures/focus.html` (two links,
a `<button type=button>`, a GET form with a text field and a submit button, an `<a>` with no href, a `disabled`
input): the walk forwards and backwards in document order, the ends (no wrap, and only ever one element holding
`:focus`), `:focus`/`:focus-within` on the focused node and on its form, Enter following a link's resolved URL with
nothing queued for the shell, Space on a link staying a scroll, the submit button's click queueing the form's
`results.html?q=meow` with no POST, a plain button clicking with nothing queued, and nothing focused — or a focused
text field — activating nothing. The fixture is loaded as `http://example.com/focus.html`, because Blitz submits a
form only when its action's scheme is http(s) (`data:` for GET) and returns early otherwise: on a `file:` page the
same click from a mouse does nothing either, so there would be no submit to observe.

Not covered: the `main.rs` wiring itself (it needs a window; the headless run exercises it), a checkbox or radio
focused by Tab not toggling on Space/Enter (KNOWN_ISSUES), and a fragment-only link: `Navigator::go` re-fetches the
page instead of scrolling to the fragment, which is what Blitz's own click does.
Date: 2026-12-10.

## D64: markup deeper than 8192 levels is refused at parse time instead of aborting the window (S10)

Why: the batch 3 security review's S10. The window thread already runs on a 256 MiB stack (`main.rs`,
`STACK`), which moved the deep-nesting abort from roughly 450 levels (an 8 MiB stack) into the tens of
thousands but not out of reach: measured on that stack in a debug build, 12 000 nested `<div>` complete in
about 108 s and 20 000 (about 100 KB of HTML) end in `has overflowed its stack`, SIGABRT. The recursion is
per level and lives in blitz, stylo and taffy, so a larger stack only buys a constant factor. Reproduced
first: `cargo test -p meow-shell --test deep_pages` builds the 20 000-deep page (parse, style, layout and two
resolves) on a thread with the window's own stack; before the cap the test process aborted — `thread
'<unknown>' has overflowed its stack`, signal 6 — and the same case now passes in 0.1 s.

How: `crates/meow-shell/src/depth.rs` scans the markup before the parser sees it: a running count of start
tags, one less per end tag, nothing counted inside a comment, a doctype or a raw-text element (`script`,
`style`, `textarea`, `title`, `plaintext`), and void or self-closing elements skipped. `build_page` — and so
`build_document`, and so every navigation, every tab and the first page — replaces a page whose upper-bound
depth exceeds `depth::MAX_DEPTH` (8192) with a generated page that names the limit, instead of handing it to
the parser. The scan is an upper bound and can over-count (`<p><p><p>` counts 3 and builds a flat tree),
which is the safe direction: it must never let a deeper tree through than it measured. The refusal page is
flat and carries an `id="reason"` paragraph, which the test reads instead of trusting a title.

Refusing rather than reshaping is the deliberate trade: reshaping needs a rewriter over the token stream and
changes the DOM the page and its scripts see, while a page nested 8192 levels deep has no legitimate use
(browsers stop nested markup at 512). 8192 sits between the two measurements with room on both sides, and it
is above the corpus's 5 000-level markup regression guards, which still pass unchanged
(`cargo test -p meow-corpus -- --ignored known_issue`: three cases, 23.4 s in debug).

Not covered: a script that builds a deep DOM (`innerHTML` or `createElement` in a loop) is not capped, so
`j5_2000_deep_js_nesting_does_not_crash` stays `#[ignore]`d and KNOWN_ISSUES keeps that half open; `meow-cli`
parses with markup5ever_rcdom rather than `build_page` and has no guard; and below the cap the html5ever tree
builder is still quadratic in nesting depth (the upstream item in KNOWN_ISSUES).

## D62: a download is the user's, never a page's, and never a history entry

Alternatives rejected: deciding in `meow-net` (it sees the bytes but not who asked, and the same response is a
page's sub-resource in another context); a confirmation dialog ("Save this file?", the reviewer's "ideally") —
the shell has no dialog surface at all, only the title bar, and a prompt on every link would be worse than not
saving a file nobody asked for; recording a download as a marker entry like a POST (D48) — it would keep Back
and Forward tidy, but a download is not a page anyone navigates to, and the status page is the whole UI for it;
refusing the response entirely (a blank window instead of the file's name and a link).

Why: S11. Any page could write a file of up to 32 MiB, with any extension, into `~/Downloads` by navigating to
it — no click, no gesture — and the download URL then became a history entry, so Back, Forward and Reload
fetched it again (`run (1).desktop`, `run (2).desktop` in the reviewer's probe). S12: a 300-character
`filename=` made the save fail with ENAMETOOLONG, so a server could name a file unsaveable.

How, who asked: Blitz hands a click on a link and a script's `location.href = …` the same
`NavigationOptions`, so the JavaScript side marks the difference — meow-js's `navigate` native sets a
thread-local mark before it calls the navigation provider (`meow_js::take_script_navigation`), and
`Navigator::go`, the one navigation the shell makes per queued request, takes it and passes `Download::Refuse`
down through `load`/`load_http`. A refused download writes nothing; it returns a page that says a script asked
for a file, names it and links it, and a click on that link is the user's own navigation, so it saves. Every
other path — a typed address, a clicked link, a form, a history move, Alt+Home — passes `Download::Allow`.
How, history: `Page` gained `downloaded`, and `Navigator::record` skips such a page, so a saved file is not a
history entry and no history move can fetch it again. How, the name: `download::file_name` cuts to 200 bytes
keeping the extension (the last dot within 16 bytes of the end), which leaves room for `save`'s ` (n)` for a
repeat download and for a filesystem stricter than Linux's 255-byte name.

Covered window-free: `crates/meow-shell/tests/downloads.rs` holds the reviewer's probes as tests, written
before the fix and failing on it — a click handler that sets `location.href` to an attachment queues the
request through `LinkNav` and no file is written (and the page names the script and the file); a download is
not a history entry (after Back, Forward, Reload and Back exactly one file exists, where the probe produced
three); a 300-character `filename=` is saved truncated to 200 bytes and still ends `.desktop` (before: "The
download could not be saved. … File name too long (os error 36)"). `meow-nav`'s unit tests pin `file_name`'s
cut: the extension is kept, no extension means a plain cut, a name that fits is untouched, and the name taken
from the URL is cut too.

Not covered: the mark is thread-local and taken by the next `go` on that thread, so a script's request that is
queued and never followed (the window closes mid-batch) leaves it set, and the next navigation is then treated
as a script's — a download the user asked for is *refused*, never the reverse, which is the safe direction but
not free; a user's own download still saves without asking (no dialog surface exists); a middle-click on an
attachment link opens it in a new tab (`open_link` is a user gesture, so it allows the save); and a *POST*
whose response is an attachment is still decoded and rendered as text rather than saved, which S11/S12 did not
name and is unchanged here.
Date: 2026-12-10.

## D65: an https document does not load http sub-resources (S5)

Why: the batch 3 security review's S5 — a page at `https://…` with `<script src="http://…/app.js">` ran the
script, and the page ended with the text "injected over http". Any network attacker can put script into a
secure page that way, and a stylesheet or an image is the same mix at lower stakes. Reproduced first, as
failing tests, at both levels: `crates/meow-net/tests/mixed_content.rs` (the stylesheet through the provider
Blitz uses, the script through `fetch_for`, and a page's own `fetch()`) and
`crates/meow-shell/tests/mixed_content.rs` (an https document with the http script tag, where the heading
became "injected over http" before the fix — the reviewer's own probe, window-free). Every case also asserts
that the loopback server the refused URL names saw no request at all: the refusal is a decision made before
a connection, not a dropped response. Both files keep a control case — the same stylesheet, script and page
on an http document — so the rule cannot decay into "no sub-resources at all".

How: `meow_net::site::mixed_content(doc_url, url)` is the rule (https document, http sub-resource, both
parsed), and one constructor, `mixed_content_refusal`, is used by every path a sub-resource can take: the
provider Blitz asks for stylesheets, images, fonts and iframes (`MeowNetProvider::fetch_one`), the scripts
`meow-js` loads (`meow_net::fetch_for`), and a page's own `fetch()` (`fetch_page`). The refusal is a
`NetError` naming the mix, so Blitz and the JS engine report it the way they report any failed sub-resource
and the page still renders. A missing or unparseable document URL is not https, so nothing is refused for a
page whose scheme we do not know (`file:`, `data:`), and an https sub-resource on an https page is not a mix.

Not covered: a top-level navigation from an https page to an http page is a navigation, not mixed content,
and stays allowed (the review lists it as unprobed, not as a finding); an https sub-resource that *redirects*
to http belongs to S1/S2, since this rule sees the requested URL only; and a form POSTing to http from an
https page is the S4 path (`post_for`), not this one.
## D63: a 4xx/5xx HTML body is the page; only transport and non-HTML errors stay errors

Alternatives rejected: make `Raw::success` return the body alongside the error — that changes `load`/`fetch`'s R4
contract for every caller, including the CLI and sub-resources; let `meow-net` decide HTML-ness — it has no HTML
parser by design, and `meow-nav::view::kind` already owns the `Content-Type`/name rule; wrap the body in a
generated error page — the server's own document is what a browser shows, and a rewrite changes the DOM its
scripts see.

Why: F011/3. `text.npr.org` answered 403 and the shell stopped at `meow-shell: HTTP status 403 for …`, throwing
away an ordinary HTML document. R4's "cannot be read" was about an unreadable target, not a server that answered;
a browser renders the server's own 403 page.

How: `meow_net::load_document` returns a top-level GET's body, final URL and status without discarding a 4xx/5xx
body. `Raw::success` and `load`/`fetch` are untouched, so R4 still holds for `meow dump` and sub-resources. Both
document paths — the first-page load in `main.rs` and `Navigator::load_http` — use the new path. A status in
400..=599 whose `view::kind` is `Page` and which is not an attachment becomes the page; `nav::status_title`
prefixes `HTTP <status>` to its `<title>` (or adds one) so the tab and window name it, and the startup path keeps
a stderr line naming the status. Transport failures still return from `load_document` as errors; a non-HTML
body, an attachment and every other non-2xx keep today's error page / exit 1.

Covered window-free: `crates/meow-shell/tests/http_error_body.rs` was written first and failed in three of its
four cases on the old tree; it drives loopback 403/500 responses through `Navigator::enter` and checks the body
survives with `403`/`500` in `page_label`, that a 403 without a `<title>` gets one, that a `text/plain` 403 is
still an error page, and that the startup binary gets past a 403 HTML response into the adapter probe.
`crates/meow-net/tests/net.rs` checks `load_document` keeps the body and status while `load` still refuses the
same response.

Not covered: `view::kind` treats an unknown or missing `Content-Type` as a page, so a 4xx/5xx carrying
`application/json` or no header is rendered as HTML rather than refused; a `<title` inside a comment or a script
string can be mistaken for the real element; POST responses keep `Raw::success` and still error on 4xx/5xx.
Date: 2026-12-10.

## D68: cookies may never be scoped to a public suffix

Alternatives rejected: turning on `cookie_store`'s `public_suffix` feature alone — ureq 3.6 builds its jar
with `from_cookies`, which leaves the store's suffix list as `None`, and exposes no way to install one;
vendoring the PSL text and parsing it at run time (`publicsuffix 2.3.0`, F012) — a ~200 KB data file and a
startup lookup for the same answer a compiled-in list gives; and extending `site.rs`'s two-label
`registrable_domain` shortcut to private suffixes — that only classifies sub-resources, while the jar
that actually stores the cookie would still accept `Domain=co.uk`.

Why: S3 (blocker, batch3 review). With ureq's `cookies` feature and no suffix list, a response from
`evil.co.uk` can set `Domain=co.uk` and the next request to `bank.co.uk` carries that cookie; likewise
`attacker.github.io` can set `Domain=github.io` for `victim.github.io`. This is cookie tossing/session
fixation across unrelated sites, and the existing first-party check in `site.rs` does not help because
both hosts share a registrable domain under the two-label heuristic.

How: pin `psl = "=2.1.276"` in the workspace and depend on it in `meow-net` (F012: checked version,
2026-12-09 release, MIT/Apache-2.0, two new lockfile packages, no `unsafe`, no runtime data file).
`psl::suffix_str` with the list compiled in answers whether a `Domain` attribute is a public suffix;
`send` removes just-stored entries from the agent's jar whose domain, path and name match such a
`Set-Cookie`, using the same three strings `cookie_store` keys on. Host-only cookies are left alone:
their domain is the request host, not an attribute naming a shared suffix. One check at `send` covers
pages, scripts and sub-resources, because every HTTP request goes through it.

Covered: `crates/meow-net/src/lib.rs`'s `a_cookie_naming_a_public_suffix_is_not_sent_to_a_sibling_site`
uses a loopback HTTP proxy with fake `evil.co.uk`/`bank.co.uk` and `attacker.github.io`/`victim.github.io`
hosts; written before the fix, it failed with "a cookie set for co.uk reached bank.co.uk" and passes now.
Unit tests pin `psl`'s answer for shared suffixes vs registrable domains and the jar's domain/path/name
key, including RFC 6265's default path.

Not covered: `Set-Cookie` on an intermediate redirect hop is stored by ureq before `send` sees the final
response, and `site.rs` keeps its two-label heuristic for sub-resource isolation. Both are recorded in
KNOWN_ISSUES rather than folded into a cookie fix. Date: 2026-12-10.
## D66: the page JS budget counts time spent in JS; `innerHTML` input is capped at 16 KiB; over-budget node charges stick
From the batch-3 review (S6-S9), each reproduced by a test that failed first and is kept.
- S6: `PAGE_BUDGET` (5 s) was wall-clock since the engine started, so a click or timer 5 s after load was refused on
  an idle page. `Js` now sums the time of each Rust-to-JS call (`host`, `eval`) into `spent`; a call gets
  `min(SCRIPT_BUDGET, PAGE_BUDGET - spent)`, and callbacks inside one call are capped by that call's end. The unit test
  `a_callback_budget_never_passes_...` was changed on purpose (the spec moved from "since load" to "time in JS"). Test:
  `events.rs::a_timer_firing_long_after_load_still_runs` (sleeps 5.3 s).
- S7: one `setHtml` input is capped at `MAX_HTML_BYTES` = 16 KiB with a `RangeError`; the other setters keep 1 MiB.
  Test: `budgets.rs::one_inner_html_call_is_capped_...`.
- S8: `DomBudget::nodes` records the charge before it checks, so an over-budget `setHtml` leaves the budget exhausted.
  The nodes it added stay in the DOM; later calls all throw.
- S9: tab labels printed by `Tabs::list` go through `meow_js::sanitize` and lose any newline or tab. Page titles were
  already cleaned by `display_title` (D53); this covers every other label. `console.log` can still print a newline
  (the review's minor note), not changed.
Limits: wall-clock is still the interrupt's clock, so a page that is descheduled counts the stall; a 16 KiB cap rejects
big legitimate `innerHTML` strings; S7's real cause (Blitz's superlinear parse) is untouched.
Date: 2026-12-10.

## D69: A bounded wait on a process-wide in-flight count before the shell exits (F011 failure 1)
Alternatives rejected: join every fetch thread at exit — ureq's blocking calls have no cancel, so a request
stuck against its 30 s timeout would hang a window close, and a thread that has not entered a request yet is
not reachable from the exit path; do nothing and accept a one-in-100 SIGABRT — a lost session that the D54
crash report cannot see because it is a signal, not a panic; shorten `TOTAL_TIMEOUT` — harmless but it does
not make teardown safe.
Why: the survey's first `https://www.gnu.org/` run printed `rendered 2 frames` and died with SIGABRT, exit
134, core dumped. The main thread was in `__run_exit_handlers` → `_dl_fini` → libEGL's finaliser while a
worker thread was in `rustls::client::hs::ClientHelloInput::new` → `aws_lc_rs::rand::fill`, aws-lc-rs
aborting while installing its entropy source during teardown. The unsafe window is exactly a request inside
the network — DNS, handshake or body — so making those requests visible and letting them drain is the
smallest change that closes it.
How: `crates/meow-net/src/inflight.rs` keeps one process-wide count behind a `Mutex` plus a `Condvar` and
hands out a RAII `InFlight` guard. `send` takes one guard for the whole request (the TLS handshake included)
and `build_agent` one while the crypto provider is first configured, so a request is counted exactly once
while it can abort. `wait_until_quiet(Duration)` waits on the condvar until the count reaches zero or a
deadline passes. `meow-shell`'s `exit::quiet_before_exit` uses a 2 s bound after `run_app` returns and before
the process leaves, reporting the number still in flight when the bound wins. Two seconds is well under the
30 s request timeout but longer than a healthy handshake; the caller keeps the decision about what to do
with a request that outlives it.
Covered window-free: `crates/meow-net/tests/inflight.rs` and `crates/meow-shell/tests/exit_wait.rs` fail to
compile against the pre-fix tree (the API did not exist) and pass here; they prove an idle exit does not
sleep, a request in flight is counted and waited for, and the wait gives up at its deadline leaving the
count intact. `scripts/exit_loop.sh` runs `meow-shell --frames 2 <page>` 50 times under one headless weston
and fails on any exit code ≥ 128, a timeout or any other non-zero exit. A run whose fetch failed never
reached the network and so cannot test the exit path; only that case is retried (up to four times), never
a signal, timeout or other failure.
Not covered: the wait is bounded, not a join, so a request that outlives 2 s still leaves with the process —
the shell reports it, but a signal in that window is still possible; a `fetch()` thread spawned by meow-js
after the wait has observed zero is not waited on; and the counter is process-wide and shared by every test
in one process, so the tests serialize on a lock rather than rely on isolation.
Date: 2026-12-10.

## D67: the desktop colour scheme is honoured, and Ctrl+Shift+D flips it

Alternatives rejected: reading only `GTK_THEME` — it is unset on a KDE session (and on most sessions
that are not GTK), so the browser would stay light on the very desktop where the portal does answer;
adding a D-Bus crate (`zbus`, `ashpd`) just to read one setting — a whole async stack for a value the
session already exposes, and a dependency this project would have to find and pin (R17/AGENTS.md);
reading a "portal settings file" — xdg-desktop-portal keeps no portable file for this (nothing under
`~/.config/xdg-desktop-portal` on the reference machine); and letting blitz-shell's winit `theme()`
carry it — that is `Light` whenever the backend reports no theme (`window.rs:202`, `.unwrap_or(Theme::Light)`),
which is exactly the case the task is about.

Why: on a dark desktop a browser that renders every page with `prefers-color-scheme: light` and shows
white built-in pages next to the user's dark session is visibly wrong, and pages that ship a dark
theme never get to use it.

How: `crates/meow-shell/src/scheme.rs` reads `org.freedesktop.appearance color-scheme` over the session
bus with `gdbus` (the freedesktop portal's own read method; the crate stays dependency-free and the
value is parsed from its `(<<uint32 N>>,)` output — 1 dark, 2 light, 0 no preference), then
`GTK_THEME`'s `:dark`/`:light` variant, then defaults to light. `main.rs` detects once at startup and
keeps the answer on `Shell`; `sync_viewport` writes it onto every document's `Viewport::color_scheme`
after the window is built and after every document swap (`replace_document` carries the old viewport, so
this runs on all of them, exactly where zoom already does). Blitz maps that viewport field to stylo's
`prefers_color_scheme` (`stylo/device.rs:100`), so a page's `@media (prefers-color-scheme: dark)` rule
resolves against it. Built-in pages (start page, errors, downloads, bookmarks/history, image and text
pages) carry `meow_nav::view::BUILT_IN_STYLE`, one inline `<style>` with an `@media (prefers-color-scheme:
dark)` block; its declarations are `!important` because those pages set their colours as inline `style`
attributes, which an author sheet otherwise loses to. Ctrl+Shift+D is a new `Action::ToggleDark` that
flips `Shell::scheme` and re-syncs (Ctrl+D stays the bookmark: the `ctrl+shift` arm is matched first);
the title shows "Dark mode: on/off" for `TITLE_HOLD`, the same transient-status mechanism as
Ctrl+Shift+S. A `winit` `ThemeChanged` still lands from blitz-shell afterwards and is left to win — a
desktop theme change is fresh information, and no requirement here asks the toggle to outlive it.

Covered window-free: `crates/meow-shell/tests/dark_mode.rs` resolves a page with a
`@media (prefers-color-scheme: dark)` rule twice — `resolved_style_value(#probe, "color")` is
`rgb(10, 20, 30)` with `ColorScheme::Light` and `rgb(200, 210, 220)` with `ColorScheme::Dark`, so the
dark rule is shown to be *evaluated*, not merely present. It also resolves the generated start page with
the dark scheme and checks its body `background-color`/`color` are the dark values, and pins that
Ctrl+Shift+D maps to `Action::ToggleDark` while plain Ctrl+D stays `Action::Bookmark`.
`scheme.rs`'s unit tests pin the portal and `GTK_THEME` parsing and the toggle.

Not covered: the `gdbus` read has no timeout — a session bus that accepts the connection but never
answers the portal method would delay startup (gdbus exits in a few milliseconds with no bus, which is
the headless-proof case, and the portal answers from its own cache in practice); the built-in dark
colours are fixed rather than drawn from the desktop's palette; and pages that set no dark rule of their
own stay light, because exposing the media feature is not the same as forcing a background on them.
Date: 2026-12-10.

## D70: a form submit sends the data set the shell walks, not the entry list blitz-dom builds

Alternatives rejected: patching `construct_entry_list` in a vendored blitz-dom — the crate is a pinned
crates.io dependency (0.3.0-beta.7) and a vendored copy is a maintenance cost two missing branches do not
justify; walking the form inside `LinkNav::navigate_to` — the navigation provider is handed a URL whose
query blitz-dom already built from its own entry list, plus an entry list for a POST, but no document, so
it cannot read a `<select>`'s options at all; keeping Blitz's list and appending the missing controls —
the entries would then leave tree order and a repeated name or `_charset_` would be doubled.

Why: a browser sends every successful control. blitz-dom's `construct_entry_list` has exactly two gaps
where that matters: a `<select>` contributes nothing (no option is ever read), and `<input
type=submit|button>` is skipped outright, so the clicked submit control's `name=value` is lost even
though `submit_form` was told which node the submitter is. The rules the shell needs are already right
there — disabled controls, datalist descendants, unchecked checkboxes and radios, `_charset_`, the
value-or-`"on"` default — so only the walk itself moves into the shell.

How: `interact::form_entries` walks the document once per submit and builds the entries in tree order:
nameless, disabled and datalist controls are skipped; a `<select>` contributes the selected option values
(every one for `multiple`, the last marked one for a single select, and the first option when none is
marked, because blitz-dom tracks no selectedness and the `selected` attribute is the only state there
is); `<textarea>` and text inputs take their editor text and fall back to the `value` attribute; hidden
inputs are ordinary fields and `_charset_` is `UTF-8`; the clicked submit control — the event's own node —
contributes its value. The shell does not toggle a checkbox or radio itself: blitz-dom already toggles
both on the click, and a second toggle would send the opposite of what the window shows.

The entries reach `navigate_to` through a thread-local snapshot, the one point the event loop and the
navigation provider share. `PageDoc::handle_ui_event` takes it for the only two events that can submit:
`PointerUp`, on which blitz-dom dispatches the click (the `PointerDown` before it has put the pointer's
node in hover, and a synthetic click sends both), and Enter, which submits the focused field's form.
`interact::activate` takes it for the click it synthesizes on a focused submit button, because it is
handed the plain document and so does not pass through the wrapper. `navigate_to` always consumes the
snapshot, and replaces a GET query only when the options carry a form `enctype` — which a link or a
script navigation never does — so a leftover snapshot cannot turn a link into a form.

Covered: `crates/meow-shell/tests/form_controls.rs` drives `PageDoc`, the document the window shows, with
Blitz's own pointer and key events: an exact POST body and GET query string in tree order (hidden input,
text input, checked checkbox, checked radio, multiple select with a selected-but-disabled option, single
select with a `selected` option and one without, textarea, the clicked `<button>`), the clicked
`<input type=submit>` sent instead of the untouched `<button>`, Enter in a text field submitting the
whole form, and a click on an unchecked checkbox, a checked one and a radio toggling them in Blitz while
submitting nothing.

Not covered: a click on a `<label>` bound to a submit control submits through blitz-dom's own entry list
(the snapshot is taken for the click's node, the label); `<input type=image>` sends no `.x`/`.y`; a submit
control without a `value` sends `""` where a browser sends its label; a control inside a disabled
`<fieldset>`, an `<object>`, and a file input's bytes are not sent; POST bodies keep their own line
endings rather than CRLF. Recorded in KNOWN_ISSUES. Date: 2026-12-10.

## D71: the address bar and the history stack have properties, and the properties were shown to bite

Why: `parse_entry` and `History` are the two meow-nav pieces a window cannot be asked about — a misreading of
either shows up as the wrong page, as a page that never loads, or as a Back that lands somewhere else. The
examples in `tests/history.rs` cover one case per rule; what was missing are the ranges: input nobody types by
hand (control characters, an IDN, a paste-bomb) and operation sequences nobody enumerates by hand (Back, push,
Forward, the same URL reached two ways).

How: `proptest` is a dev-dependency of `meow-nav` only, pinned `=1.12.0` in `[workspace.dependencies]` and taken
with `default-features = false, features = ["std"]` — `fork` (a process per case) and `timeout` are off, so
rusty-fork, tempfile and libc stay out of the tree, and neither is missed because nothing in `parse_entry` or
`History` blocks. Checked before pinning: `cargo info proptest` reports 1.12.0, rust-version 1.88, MIT OR
Apache-2.0; crates.io dates 1.12.0 at 2026-10-10; the lockfile grows by 8 packages (chacha20, cpufeatures,
proptest, rand, rand_core, rand_xorshift, regex-syntax, unarray). The check is this paragraph, not a finding file.

`crates/meow-nav/tests/properties.rs` holds 8 properties, four of them `parse_entry`'s: no string makes it panic
and its answer is always `Ok` or `Empty`/`BadUrl` with the trimmed input (`parse_entry_answers_every_string`,
generating arbitrary Unicode and control characters, long repeats of one shape, and the awkward cases it used to
misread); a returned URL always has scheme `http`, `https`, `file` or `about:blank`, and anything on the search
host is exactly `search_url(input.trim())` (`a_parsed_entry_is_a_url_the_shell_can_load`); a typed `http(s)` URL
round-trips, white space around it and all (`a_typed_http_url_round_trips`); and a name that is a file in `cwd`
wins over its scheme, host and search readings (`an_existing_file_in_cwd_becomes_a_file_url`). Three are
`History`'s: over any sequence of pushes, Backs, Forwards and Reloads the stack holds exactly what a model written
from the documented rules holds and the position stays inside the list (`history_over_random_steps`); Back and
Forward land one entry up and down that list, name the end they are at, undo each other, and Reload never moves
(`back_forward_and_reload_move_exactly_as_far_as_they_say`); and a push of the entry the position is on, reached
the same way, is not a second entry (while the same URL reached the other way is one)
(`pushing_the_entry_the_position_is_on_is_not_a_second_entry`). The eighth is a floor rather than a property: a
megabyte of one repeated shape (`a`, `http://`, `é`, NUL, `[`, `%`) answers instead of hanging or panicking
(`parse_entry_survives_megabyte_inputs`). The only view of the stack the public API offers is a walk, so the
properties read it through `snapshot`, which collects every entry with its index and leaves the position where it
found it.

No bug: nothing in this tree fails these properties, so nothing was fixed and no regression test was added. 20 000
cases per property pass. The properties were shown to bite instead: three mutations of `src/lib.rs`, each reverted
afterwards and none left behind — the re-visit test moved above the truncate (2 History properties failed), a
`scheme:rest` entry returned as its own URL instead of a search (the loadable property failed on `mailto:a@b.com`),
and the trim removed (3 properties failed, among them the round trip and `Empty` for a lone space).

Not covered: the `cwd` handed to `parse_entry` is an empty temp directory, so the existing-path branch is covered
by the file-name property and by `tests/history.rs`; only the URL's scheme is pinned, not that `file://host/x` (a
file URL naming another machine) is treated as a local path; the search URL is pinned by equality with
`search_url`, so the engine itself and its query encoding are not; `meow-shell`'s own callers (`nav.rs`) are not
exercised; and with `fork` off a case that hangs would fail as the test runner's own timeout rather than as a
shrunk case, which cannot happen while neither function blocks. Date: 2026-12-10.
## D72: a title is rewritten only when it is a whole element, and its end tag is searched for after its `>`

Alternatives rejected: clamping the slice with `open.min(close)` — that turns the panic into a slice of the
wrong bytes and still leaves the question of what to do with a title whose end tag comes first; stripping or
escaping the offending markup before scanning — the browser shows the server's body, so nothing in it may be
rewritten; finding the title in the parsed document instead of the source — `status_title` runs on the source
before the page is built, and a second full parse per error response to prefix a title is not worth its cost.

Why: N1, batch 4 review. `status_title` read `open` as the first `>` after `<title` and `close` as the first
`</title` in that same suffix, as two independent lookups. A body that puts the end tag inside the opening tag
— `<title </title>`, or `<title x="</title>">` — makes `close` smaller than `open`, and `html[open..close]`
panics with "byte range starts at N but ends at M". Any server could do it with a 4xx/5xx `text/html` body,
through a typed address, a link, a reload, or a script's `location.href`, and the panic hook then exits the
whole browser: the response is enough, no user action beyond loading it.

How: `open` is found first and `</title` is searched for from `open` onwards, so `close >= open` always holds.
An occurrence of `<title` with no end tag after its `>` is skipped rather than taken, with the same
`from = after` step the loop already uses for a `<title` that is not an element, and the status goes into a
title of its own before `</head` — the path a body with no title already took.

Covered: `crates/meow-shell/tests/status_title.rs`, written as the review's probe P1 `n1_*` and failing before
this change with "byte range starts at 27 but ends at 19": `status_title("<title </title>", 404)` does not
panic, and a `Navigator::enter` of a loopback 404 serving that body returns the body's page instead of
unwinding it.

Not covered: the scan stays a substring search over the source text, so a `<title` inside a comment or a
script string can still be taken for the element, as D63 records; and when the end tag sits inside an
attribute value (`<title x="</title>">`) it is what the opening tag's `>` is taken from, so the status is not
spliced at the tag's real end — no panic, but the source rewrite is approximate there.
Date: 2026-12-10.

## D73: redirects are followed by hand, so each hop re-checks the jar, mixed content and the fetch origin; a site is its registrable domain from the PSL

Alternatives rejected: keeping ureq's own redirect following and re-running the checks only on the final
response — that is the hole (S3/B1): ureq stores every hop's `Set-Cookie` inside one `call()`, so a 302 can
set a public-suffix cookie no later check ever sees, and it collapses a cross-site hop into the same agent,
which is S1/S2; a per-hop `max_redirects(1)` loop — ureq would still drive redirects between calls and there
would be no single place the rules run; comparing hosts by two labels — B4: `*.github.io` and every other
private suffix in the PSL were one site; and adding a crate — `psl` is already in the tree from D68.

Why: B1 (high) and B4 (medium) in the batch-4 review, with S1 and S2 still unfixed. The public-suffix drop ran
once per `send()` on the final response only, so `evil.co.uk/r` answering a 302 with `Set-Cookie: …;
Domain=co.uk` left the cookie in the shared jar for `bank.co.uk`. That same one-`call()` following sent a
Strict session from a redirect target to a page's `fetch()` (S1) and to a sub-resource (S2). And `site.rs`'s
two-label `registrable_domain` treated `attacker.github.io` and `victim.github.io` as one site, so a
cross-site form POST carried the victim's cookies (S4).

How: `max_redirects(0)` on every agent (`build_agent`, and the proxy agent in the unit test) and `send` follows
redirects itself, at most `MAX_REDIRECTS` (20). Each hop is one `request`, and before the next: the
public-suffix drop runs on that hop's `Set-Cookie`; the agent is re-picked from a `Route` (the shared jar for a
top-level request, the document's own site's jar for a sub-resource and a fresh one otherwise, a fresh one
every hop when there is no document); mixed content is re-judged against the document; and, for a page's
`fetch()`, a `Location` off the request's origin is a network error. `303`, and a POST answered by a
`301`/`302`, become a GET; `307`/`308` keep the method and body; a relative `Location` resolves against the
URL that answered. `site.rs`'s `site_key` is `psl::domain_str`'s registrable domain, with an IP address or a
single-label host as its own site (the PSL would otherwise read `127.0.0.1` as `0.1`).

Covered: `crates/meow-net/tests/redirects.rs` (the review's probe P2) and `tests/redirect_proxy.rs` (probe P3),
written to assert the safe behaviour and failing on the pre-fix tree (P2's two, P3's S3-hop and S4; P3's
direct control passed). They drive the real `fetch_page`/`fetch_for`/`load_document`/`post_for` through
127.0.0.1 vs 127.0.0.2 and a loopback proxy. Unit tests pin `site_key` for `*.github.io` and `*.herokuapp.com`
and `same_site` across two `github.io` pages.

Not covered: only public-suffix cookies are dropped from a hop, not other `Set-Cookie`s; an `Origin` header
added for a same-site POST is kept on a redirect hop; the HTTP cache is keyed on the original URL, so a
redirect whose target changes re-follows until the stored copy expires; and `fetch()`'s rule is stricter than
Fetch's CORS redirect — any origin change, including a same-host http→https hop, is refused. Date: 2026-12-10.
## D74: the initiator travels on the navigation request, a meta refresh is the page's, and a refused download is not history

Alternatives rejected: keeping the thread-local mark and patching only the two bypasses — the mark is
consumed by whichever navigation asks next, so a refresh or an Enter-activated link that lands between a
script's `navigate()` and its queued request still inherits it (B2's low bullet), and the mark outlives a
load-time script's navigation, which is dropped before the window installs its provider; treating a meta
refresh as the user's because the user opened the page — the page chose both target and timing, and a
refresh needs no click, which is exactly what S11 forbids; keeping the answer only on the `Navigator` —
the request is queued during Blitz's event dispatch and followed on a later event-loop turn, so anything
kept on the navigator is shared by every navigation in between.

Why: B2, batch 4 review. Two ways a file was written without the user asking. (1) `<meta
http-equiv=refresh content="0;url=/run.desktop">`: `main.rs` followed a due refresh with
`Navigator::go`, which answered "may this download?" from the script mark — a refresh sets no mark, so the
attachment was saved. (2) The "Download not started" page was recorded in history under the attachment's
URL (`load_http` reported `downloaded: false` for it, and `record` skips only a failed or downloaded page),
so Ctrl+R, Back and Forward fetched the attachment again through `landed`, which always allows, and every
pass saved another `run (N).desktop`. The review's probe found both: `a meta refresh saved
["run.desktop"]`, and `history moves saved ["run.desktop", "run (1).desktop"]`.

How: `interact::NavRequest` carries `download: Download`, and `LinkNav::navigate_to` — the one place a
Blitz navigation becomes a shell request — takes `meow_js::take_script_navigation()` there, so a page
script's mark belongs to the request it was set for. `Navigator::go` takes that answer as an argument
instead of reading the mark; `main.rs`'s drain passes `request.download`; an Enter-activated link passes
`Download::Allow` (the user's key); and a due meta refresh goes through the new
`Navigator::follow_refresh`, which is `Download::Refuse`. The refusal page is reported as not a page, so
`record` leaves the attachment out of history and no history move can reach it. `build_page` discards a
mark a load-time script left behind: that script's navigation goes to a document with no `LinkNav` yet, so
the mark would otherwise be inherited by the user's next click.

Covered: `crates/meow-shell/tests/downloads.rs` —
`a_meta_refresh_to_an_attachment_writes_no_file`,
`a_refused_script_download_is_not_saved_by_reload_back_or_forward` and
`a_dropped_load_time_script_navigation_does_not_mark_the_users_next_one`; the first two are the review's
probe P1 `s11_*` and failed before this change with the two messages quoted above. The existing
`a_script_navigation_does_not_download` now follows its request the way `main.rs` does and asserts the
request's own answer.

Not covered: the refusal page is not a history entry, so Reload there reloads the page the user came from
rather than the attachment — a generated page is transient by design, as the "Downloaded" page already
was; a POST's response is always rendered, never saved (`post_http` has no download path), so it needs no
refusal; `Download` is public because `main.rs` is a separate crate and has to name both answers.
Date: 2026-12-10.

## D75: localStorage is capped in total across origins, each file names its origin, and a save is atomic

Alternatives rejected: capping only per origin (the old rule) — a page can name `a1.`, `a2.`, … and each
origin gets 5 MiB, so the total is unbounded and a script can fill the disk (S13); a cap enforced only in
the JS prelude — JS cannot see other origins' files, so the total has to be counted where the directory
is, in the native; trusting the file name (an FNV hash) as the origin — a hash is not an origin, so a
collision or a renamed/planted file would be read as this origin's data; and `fs::write` in place — a crash
mid-write truncates the map, losing what was there.

Why: S13 in the batch-3 review, still open in the batch-4 one (`storage_path` and `fs::write` unchanged).
Each origin was capped at 5 MiB but the number of origins was not, so the review's probe (6 origins at
2.4 MB each) wrote 14.4 MB with no refusal; the file was the bare JSON map, so nothing on load checked
which origin it belonged to; and the write was not atomic.

How: `STORAGE_TOTAL_QUOTA` (10 MiB) caps the on-disk total. `storeSave` counts every `*.json` in the
storage directory (minus the file it is replacing) and refuses a write that would grow past the cap, while
always allowing a shrink (so `clear`/`removeItem` cannot fail). `setItem` asks a new native `storeFits`
before saving and throws the same `QuotaExceededError` the per-origin cap throws, rolling the map back.
Each file's first line is now its origin; `read_storage` returns the map only when that line equals the
current origin, so a hash collision, a renamed file or a planted one is read as empty. `write_atomic`
writes a sibling `<hash>.tmp` and renames it over the target, so a crash or a failed write leaves the
previous file whole.

Covered: `crates/meow-js/tests/storage_hardening.rs` (no ready probe existed for S13, so it is written in
the review's style): three 4 MiB origins against the 10 MiB cap (the third throws `QuotaExceededError` and
writes no file, and the directory never passes the cap), a file relabelled to another origin is not read
back, and a save leaves one whole file and no `.tmp`. All three fail on the pre-fix tree.
`crates/meow-js/tests/localstorage.rs` keeps its per-origin, quota, `file://` and session tests, with its
file-reading helper updated to strip the origin line.

Not covered: `file://` pages still share one origin and every opaque origin is still `null` (unchanged, as
the review noted); the per-origin quota is counted in JS key+value bytes while the total is counted in file
bytes, so JSON overhead counts toward the total but not the per-origin number; the cap is scoped to one
storage directory (a second browser profile has its own); and a `.tmp` left by a crash is not cleaned up on
the next run. Date: 2026-12-10.
## D76: the depth scan keeps the markup's open elements, so `/>`, unmatched end tags and raw text cannot hide nesting — and it is linear in the page

Why: B3 and N2 of the batch 4 review. The guard added by D64 was itself bypassable four ways, and quadratic:
`<div/>` scanned as **0** because `/>` was treated as self-closing, though HTML ignores it and html5ever opens
the div (`"<div/>".repeat(20_000)` builds 20 000 levels — the batch 3 SIGABRT); every end tag lowered the
count including `</i>` with no `i` open and `</>`, which the tokenizer drops (`"<div></i>".repeat(20_000)`
scanned as 1); `xmp`, `iframe`, `noembed` and `noframes` are raw text to the tokenizer and were not skipped, so
a `</div>` inside them lowered the count; and `skip_raw_text` lowercased a copy of the rest of the document for
every raw-text element, so 1 MiB of `<title></title>` took 337 s to scan on the window thread before any parse
(146 KB 5.4 s, 292 KB 21 s, 585 KB 131 s).

How: `nesting_depth` keeps a stack of the element names it has seen opened, as byte slices borrowed from the
document — `tag_name` hands back `&[u8]` instead of an owned `String`, so a 20 000-tag page allocates nothing
per tag. A non-void start tag pushes, `/>` included (only foreign content honours the slash, and over-counting
there is the safe direction); an end tag closes the nearest open element of its name and is ignored when
nothing matches, so `</i>`, `</>` and `</div>` inside raw text cannot lower the count; the nine raw-text
elements (`script`, `style`, `textarea`, `title`, `xmp`, `iframe`, `noembed`, `noframes`, `plaintext`) are
skipped, and their end tag is found by an in-place ASCII-case-insensitive byte walk from the content start,
which is what makes the scan linear. One case the review did not name: an end tag for a formatting element
(`a`, `b`, `i`, `em`, …) that is not the innermost open element runs the parser's adoption agency, which
reinvents the element inside the one above it — the level comes straight back, and without that the guard is
still bypassable at double speed. Measured: `<b><div></b>` × 10 builds 13 levels and scanned 2 before this
change, 11 now.

Probes run before and after: the review's appendix P1 tests are `crates/meow-shell/tests/depth_scan.rs`
(renamed `the_depth_scan_is_an_upper_bound_on_the_built_tree` and `the_depth_scan_is_linear_in_the_page_size`).
Before the fix they failed — scan 0/1/1/2 against a built 3003 levels (3000 `<div/>` plus the document, `html`
and `body` the parser inserts), and a 1 MiB page scanned in 337 s; after, 3000/3000/3000/3001 and 1 MiB in
43–101 ms. The probe's assertion adds those three implied levels, because no markup-only scan can count nodes
the markup never mentions, so `scanned >= built` on the raw numbers is unpassable by any fix. P5 is
`crates/meow-shell/tests/depth_abort.rs`, `#[ignore]`d and run alone with `--ignored`: it aborted the test
process with "has overflowed its stack" before the fix and shows the refusal page in 0.06 s now. A third test
there, `the_scan_grows_with_the_formatting_reinvention`, holds the adoption-agency case against the built tree
at three sizes. Unit tests in `depth.rs` cover each rule by name (end tags, the four new raw-text elements,
`/>`, case folding, the reinvention, and a non-formatting end tag that must not keep its level).

One existing assertion changed because it pinned the bug: `nesting_depth("<div><custom/></div>")` was 1 with the
comment "self-closing elements open nothing", and is 2 now, which is the depth the parser builds.

Not covered: the reviewer's stronger cross-check — `nesting_depth(input) >= built depth` over every html5lib
tree-construction case — is not run, because the `.dat` files live in the gitignored `ref/wpt` clone and that
clone is absent here; the scan models the parser rather than simulating it, so implied end tags (`<p><p><p>`
counts 3) and foreign content (`<svg>`, where `/>` does self-close) are over-counted, which is the safe
direction and unchanged; a page whose *script* builds a deep DOM is still uncapped (`KNOWN_ISSUES`); and the
`</name` search ends raw text at that prefix without checking the character after the name, so `</scriptx>`
also ends it — over-counting what follows, again the safe direction. Date: 2026-12-10.

## D77: the prelude has `self` and a browser-shaped `navigator`, and `navigator.userAgent` is the wire's UA

Alternatives rejected: a hand-written UA in the prelude — it would drift from the one `meow-net` sends, so
a server could see a different string than the page reported; a full `Navigator` interface with the
feature-policy/plugins surface — nothing the survey's pages need, and each member is more to keep right;
`self` as a fresh object — a bundler checks `self === window`/`globalThis`, so it must be the global object
itself; and a per-document `navigator` — the UA is the build's, not the page's.

Why: F011 failure 4. 10 of the survey's 34 JavaScript errors were `self is not defined` (8, on bbc.com's
Next.js runtime and mozilla.org) and `navigator is not defined` (2), with another four reads of what
`navigator` would give (`cannot read property 'userAgent' of undefined`, and the
`navigator.userAgent.match(...)` idiom on wikipedia, arch-wiki and cnn-lite). Both are the first-line
feature-detection globals a bundler touches, so a missing one turns the bundle into a single error and the
page into a static picture.

How: `crates/meow-js/src/lib.rs` gains one native, `userAgent`, returning `meow_net::USER_AGENT` (now
`pub`), the exact string every request sends (D52) — one source, so the page and the wire cannot disagree.
The prelude sets `g.self = g` beside `g.window = g`, and `g.navigator` with `userAgent`, `appName:
"Netscape"`, `appVersion` (the UA without its `Mozilla/` prefix), `platform: "Linux x86_64"`, `language:
"en"`, `languages: ["en"]` frozen, `onLine: true`, `cookieEnabled: true`, and `doNotTrack: null` (not set).

Covered: `crates/meow-js/tests/compat_globals.rs` runs a page script that reads every field and asserts
`self === window`, `typeof navigator === "object"`, and `navigator.userAgent === meow_net::USER_AGENT`; on
the pre-fix tree it fails with `self is not defined`, and it passes here. It does not re-run the 25-page
survey (network and a release build), which is the finding's own follow-up.

Not covered: `navigator` is a plain object, so the `Navigator` prototype, `hardwareConcurrency`, `plugins`,
`mimeTypes`, `connection`, `serviceWorker` and `geolocation` are absent; `doNotTrack` is always `null` (no
preference mechanism); `languages` is fixed to `["en"]`; and `self === globalThis` is not separately
asserted, only `self === window`, which the prelude sets to the same object. Date: 2026-12-10.
## D78: the crash hook's guard is documented as it is, the panic trigger is debug-only, and the code cites the entries that decided what it claims

Why: N3 and N4 of the batch 4 review. `crash.rs` claimed `catch_unwind` around `record` turned a panic during
the write into "print and exit 1, not an abort" — false, and exactly the kind of claim this project's own rule
("a claim needs a source") exists to catch: `record` runs *from* the panic hook, and a panic raised while a hook
runs is "panicked while processing panic", which std turns into an abort before any `catch_unwind` can see it.
Separately, the `MEOW_SHELL_PANIC` trigger the crash-report tests drive had shipped in the release binary, so an
environment variable could kill the window. And the code cited decision numbers that no longer say what the
comment claims: S5/D62 (mixed content is D65), S4/D58 (the cross-site POST is D60), S10/D61 (the depth cap is
D64), D55 for the screenshot (D57), D53 in the root `Cargo.toml` for blitz-paint (D57), D26 for the JavaScript
engine and timers (D27), D49 for the per-caller `Accept` (D52), D48 for text selection (D49), D39 for zoom
(D41), D67 for the form data set (D67 is the colour scheme; the data set is D70), D71 for the title fix (D72),
and D29 for find-in-page, which no entry decided. In `DECISIONS.md`, D52 and D56 carried the same title. The
branches that merged while this one was open brought three more of the same: the depth entry citing itself as
D74 where it is D76 (four lines), the download/initiator comments as D73 where it is D74 (five lines, and the
`D68` a depth test named), and `localStorage`'s nine `S13/D74` where it is D75.

How: the crash module's doc now says what the wrapper does (it covers a caller outside a panic; nothing makes
the hook path safe) and why the write path may not panic at all; `record`'s doc repeats it in one line.
`MEOW_SHELL_PANIC` is read under `#[cfg(debug_assertions)]`, so a release binary has no such switch, and
`tests/crash_report.rs` is compiled out in a release test run with `#![cfg(debug_assertions)]`, because the
trigger it drives is not there; the gate runs debug, where both still work. Every citation in `crates/*/src`,
`crates/*/tests` and the two `Cargo.toml`s was checked one by one against the entry titles and the 47 that were
wrong are corrected at their site; find-in-page now states its rule without a citation. D56 keeps its number and
points at D52, which is the copy that was kept up to date — the two were one decision written twice by a merge,
and the stale copy still said `with_common_headers` where the code now calls `with_headers`.

Not covered: the module doc's accepted gap — a panic caused by memory exhaustion may fail to write a report at
all — is unchanged; the review's other N3 note (reports are 0644 and carry full URLs, query strings included, so
an OAuth code can sit in `~/.local/state/meowrust/crashes/`) was listed as "info" rather than a finding and is
left alone; and only the code's citations were swept, not the `D`-number cross-references inside `docs/`, which
are their own task if they have drifted. Date: 2026-12-10.

## D79: a public-suffix cookie is dropped by naming it the way the jar stored it

Alternatives rejected: walking the jar (`cookie_jar_lock().iter_any()`), which is what the batch-5
review prescribes — it is not reachable: ureq 3.6.0's public `CookieJar` exposes `get`, `remove`,
`insert`, `clear` and `iter` (name and value only, no domain and no path), keeps the `CookieStore`
itself `pub(crate)`, and its one dump, `save_json` behind the `json` feature, writes only *unexpired and
persistent* cookies, which leaves out the session cookies an attacker sets; trimming the attribute name
in the hand-written scan — one line, and it fixes the two reported spellings, but it leaves a second
parser, which is exactly how this drifted; clearing the jar on any `Set-Cookie` — it throws the site's
own cookies away with the attacker's.

Why: R1, batch-5 review (S3/B1, the third time). ureq's jar stores `Set-Cookie: ***; Domain =co.uk` as
a suffix cookie, because its parser trims the attribute name (cookie-0.18.3 `parse.rs`). `cookie_key`
split each attribute on `=` without trimming, read no `Domain` at all, took the cookie for host-only and
removed nothing, so one space before the `=` restored the cookie tossing the PSL check was added for.
The same mismatch on `Path =/x` left the suffix cookie in the jar under its real path while the drop
removed a path that was never stored.

How: `cookie_key` reads the header with `cookie::Cookie::parse` — the parser `cookie_store` calls when
ureq stores the response — and normalises the three strings the way `cookie_store` does: the domain
leading dot stripped and ASCII-lowercased, as `idna::domain_to_ascii` leaves it, and the path from the
attribute when it starts with `/`, else RFC 6265 5.1.4's default path from the URL. `jar.remove(domain,
path, name)` then names the entry that was stored, so one parser decides both what is kept and what is
dropped. `cookie` is a direct dependency for that parse (`cargo info cookie`: 0.18.3, MIT OR Apache-2.0,
already in the lock as ureq 3.6.0's own dependency; a release date was not verifiable offline). The drop
still runs after every hop, on the agent that made it, as before.

Also: `crates/meow-net/tests/redirects.rs` now asserts the safe behaviour instead of only asserting
inside `if let Ok`: S1 is `expect_err` and checks the error names "leaves the request's origin", S2 is
`expect` Ok with a body containing `[cookie: ]`, so a setup or redirect that stops working fails the
test rather than passing it.

Covered: `crates/meow-net/tests/redirect_proxy.rs`, on the same loopback proxy harness as S3/S4 —
`a_space_before_the_domain_equals_cannot_toss_a_public_suffix_cookie` and
`a_space_before_the_path_equals_cannot_keep_a_public_suffix_cookie`, the review's P6 probes. Both failed
before this change, with `bank.co.uk received: toss_ws=1` and `... toss_ws=1; toss_wsp=1`, and pass now.
The Path probe as printed carried no `Domain` attribute, which makes the cookie host-only and the test
vacuous; here it carries `Domain=co.uk`, the case its own comment describes.

Not covered: the drop still reads the `Set-Cookie` header rather than walking the store, so a spelling
the `cookie` crate rejects but `cookie_store` accepts would still be missed (they are the same parser, so
no such case is known); the cookie is visible to a concurrent request between ureq storing it inside
`call()` and the drop, a fraction of one hop, unchanged from before; and a cookie whose `Expires` has
passed is dropped by the jar itself, not by us. Date: 2026-12-10.

## D80: a read-watch names the members a page misses, the survey's list is implemented, and the DOM interfaces exist

Alternatives rejected: a hand-written list of "members a browser has" — a guess at the next page, not
what these 25 asked for; wrapping every native from Rust — the read is on the prelude's objects, not a
native call; a proxy in release builds — every property access pays for it and it is a survey tool, not a
feature; throwing on a missing member — a page that feature-detects (`typeof x.y`) must get `undefined`,
as a browser answers.

Why: F011 failure 5. The survey could count JavaScript errors but not say which member a page wanted:
10 of 34 errors were `not a function` (a call into a member the bindings leave undefined) and two were
`HTMLElement is not defined` / `HTMLLinkElement is not defined` (an `instanceof` feature check).

How: the prelude's `wrap` and the `document` object go through `watch(name, target)`, a `Proxy` whose
`get` prints `meow-js: missing <interface>.<member>` and returns `undefined` for a name not `in` the
target. It is on only when `n.debug()` is true — `cfg!(debug_assertions)` and `MEOW_JS_TRACE_MISSING=1`
— so a release run and the gate never wrap anything (a property-access proxy in every test moved the
5 s script-budget test at its boundary). Symbols and the engine's probes (`then`, `toJSON`, `$$typeof`,
`__esModule`) pass through. The prelude's own reads are not reported: `_l` is allocated on every node and
on `document`, and the `onX` handler read checks `hasOwnProperty` first.

The 25-page survey (debug shell, tracing on) printed 154 reads over 19 names, led by
`HTMLScriptElement.src` (58) and `Document.currentScript` (43); after implementing them the runs printed
7, then 1 (`nextElementSibling`), then 1 (`dataset`), then 0. The same day's bbc-news run fell from 115
JavaScript errors to 10.

Implemented: `HTMLElement`, `HTMLLinkElement` and `HTMLScriptElement` as subclasses of `Element`, with
`wrap` building the one the tag names so `instanceof` answers; `HTMLScriptElement.src` (the attribute
resolved against the page URL, the page URL for an inline script); `document.currentScript` (a
thread-local set around each script's eval); `document.readyState`/`hidden`/`cookie`/`all`/`fonts`/
`getElementsByTagName`/`getElementsByClassName`/`hasFocus`/`createEvent`; `Element.innerText`,
`offsetWidth`/`offsetHeight` (0: a script runs before layout), `insertBefore`, `insertAdjacentHTML`,
`getAttributeNames`, `firstElementChild`, `nextElementSibling`, `previousElementSibling`, `dataset`,
`canPlayType` (""), `getContext` (null) and `content` (the element itself).

Covered: `crates/meow-js/tests/compat_interfaces.rs` reads every one from a page script and asserts the
exact result string. The survey is the network run that named them; it is not in the gate.

Not covered: `document.cookie` is always empty and a set is ignored (no cookie store is exposed to
scripts); `offsetWidth`/`offsetHeight` are always 0 (scripts run before layout, and no layout native is
exposed); `getContext` is always null (no canvas backend); `content` is the template element, not a
DocumentFragment; `createEvent` only supports `initEvent` (no `initMouseEvent`); `document.all` is
`undefined`, not the falsy object; `dataset` has no `ownKeys`/`delete`; and `window` is not wrapped, so a
missing global is not reported. Date: 2026-12-11.
## D81: a certificate failure is the one error page the user may overrule — for that host, and for this run only

Alternatives rejected: a global "do not verify" switch or a flag on the command line — a browser-wide
hole for one site's problem; adding the certificate to the trust store — ureq's `RootCerts` is
process-wide, so that key would be trusted for every host; injecting a per-host verifier through ureq's
`TlsConfig` — 3.6.0 exposes only `disable_verification` and no custom `ClientConfig`, and writing our own
connector would mean writing our own root store too, a security-relevant copy of ureq's; leaving the page
unreachable — that is finding 011's failure 2, and `https://info.cern.ch/` (the first web page in
existence) is expired today.

Why: findings 011, failure 2. A server whose certificate is expired or self-signed was a wall: the shell
printed `failed to fetch https://info.cern.ch/: io: invalid peer certificate: certificate expired` and
the page could not be reached at all, while every browser offers a way through. A user can judge that
risk, but only on a page that names the host and the reason, so the certificate failure is the one error
with buttons — and they have to be safe: a page's script must not be able to take them, a link from
another page must not take them, another origin's certificate must gain nothing, and the grant must not
outlive the run.

How: `meow-net::certificate_failure` recognises the failure by downcasting rustls's `InvalidCertificate`
out of ureq's `Io` error — rustls is a direct dependency for that type only, and it is already in the
lock as ureq 3.6.0's own dependency (`cargo info rustls`: 0.23.48, Apache-2.0 OR ISC OR MIT; its release
date was not verifiable offline). `meow-nav` renders `LoadError::Certificate` as the usual error page plus
"Continue anyway" and "Go back", both plain links to this browser's scheme (`meow:cert-continue`,
`meow:cert-back`), which `cert_control` recognises. The shell acts on them only when the document on
screen is a certificate page carrying the host and address it is about (`PageDoc::certificate_page` —
the pending grant lives on the document, not beside it, so a tab switch or a history move cannot leave a
stale one): a page's own link or script reaches the same code with an ordinary document on screen and is
an ordinary navigation. "Continue anyway" is `Navigator::certificate_continue`:
`meow_net::accept_certificate` adds one host to an in-memory list and the address loads again. Nothing is
written down, so the exception dies with the process. meow-net picks the agent by the hop's own host: an
accepted host is fetched by the one agent whose `TlsConfig` turns verification off, and no other host is;
a third-party request to an accepted host keeps a fresh, cookie-less agent (D30) and only loses the
certificate check, and the first-party jar for accepted hosts is that agent's own — the price of not
splitting the shared one.

Covered: `crates/meow-shell/tests/certificate.rs` serves a page over TLS with a self-signed certificate
fixture (CN=meowrust test, SAN 127.0.0.1) and drives the whole path: a bad certificate gives the page with
the host, the reason and both controls — the first test, which failed before this change with the plain
"server did not accept the connection" page; the control is a real Blitz click that reaches the shell as
`meow:cert-continue`; accepting loads the host, puts it in history once and works for another navigator in
the same process; another origin serving the same certificate is still refused, for a navigation and for a
cross-origin sub-resource; a cross-site request to the accepted host still carries no cookie; and
`certificate_click` answers `None` for both controls while no certificate page is on screen.

Not covered: the accepted host's cookies live in that agent's jar, so a cookie set there is not shared with
a sibling host of the same site as the shared jar would share it; an accepted host stays accepted until the
process exits, with no way to revoke it from the UI — "this run only" is the whole lifetime meant here; a
certificate failure inside a sub-resource shows no page (a broken image stays a broken image), since only a
top-level load reaches `LoadError::Certificate`; and the reason text is rustls's own Display, which reads
like `UnknownIssuer` rather than a sentence. Date: 2026-12-10.

## D82: a response that came through a redirect is not stored in the HTTP cache

Alternatives rejected: keying the entry by the final URL plus the jar it used — the review's other half,
and it would file a response under a URL no caller asked for, so a later load of that URL would need the
same jar identity to hit it while the redirect is still not cached, which buys nothing (`cache::Key`
would grow a jar field for an entry nothing looks up); keying by the final URL alone — the jar matters,
`first_party` is already in the key because a third-party hop used a different agent and a different
cookie jar; caching the redirect itself and answering it without asking — a larger feature with its own
rules for status and `Location`, and not what R5 asks for.

Why: R5, batch-5 review. A top-level load of `A/r` that redirects to `V/data` stored V's body, fetched
with V's cookies and carrying V's `ETag`, under `(A/r, first_party = true)`. A later load of `A/r` was
then answered from V's copy without asking A at all, and a stale one was revalidated against A with V's
`ETag`. Nothing readable came of it (`fetch()` skips the cache and no sub-resource body is read), but it
is the wrong entry: the page shown for A's URL is another site's response.

How: `send` stores a `200` only when the request reached it without a redirect (`redirects == 0`). A
redirected `200` falls through to `cache::remove(key)`, so a direct copy this URL had from earlier is
dropped — the URL no longer answers for itself — and the request is made again next time. `validators`
was already cleared on a redirect, so a redirected response can never be revalidated into the first
URL's entry either.

Cost: a URL that redirects now costs one request per load instead of being answered from the cache under
the wrong key. That is what a private cache without redirect caching owes, and the final response is
cached under whatever URL is asked for it directly.

Covered: `crates/meow-net/tests/redirect_proxy.rs` ->
`a_redirected_response_is_not_cached_under_the_url_that_redirected`, on the loopback proxy harness its
P6 probes use: the first load of `svc.example/r` redirects to `cdn.example/data` (`max-age=60`, body
`V-SECRET`), and the second load must show `svc.example`'s own answer (`A-OWN`). Before the change the
second load returned `<p>V-SECRET</p>` with no request at all. The review shipped no probe for R5 (P6-P8
cover R1, R2/R3 and R4/S7), so this test is written here rather than copied.

Not covered: a `30x` is still never cached, so a redirect is re-followed on every load (unchanged, and
the cost above); `cache::Hit::final_url` now always equals the key URL for a stored entry but is left in
place; a copy stored by an earlier *direct* `200` is dropped when the URL's next response is processed,
not before that request is made, so one load may still be answered from it. Date: 2026-12-10.
## D83: a storage file is counted by its block, its total is checked in UTF-8 bytes, a failed save rolls back, and it is named by its origin

Alternatives rejected: capping the number of origin files (an LRU eviction would delete a live origin's
data and needs a recency record in every file); a cryptographic hash for the name (a new dependency, when
the escaped origin is already injective); keeping the FNV-1a name (64 bits can be made to collide, so a
crafted origin overwrites another's file); and checking the total only after the write (the in-memory map
would already hold a value the disk refused).

Why: R4 in the batch-5 review (S13's lower half). `storage_total` summed `metadata.len()`, so a one-item
origin file (~30 bytes) took a 4 KiB block and an inode but counted as 30 bytes: 10 MiB of logical size
allowed about 350 000 files, roughly 1.4 GiB on disk, and each `setItem` stats the whole directory. The
total pre-check was `storeFits(text.length)` — JS UTF-16 units — while `storeSave` checks UTF-8 bytes, so
a non-ASCII value passed the pre-check, the save threw, and `setItem` left the value in the map. And the
file name was FNV-1a 64, which a crafted origin can collide.

How: `STORAGE_FILE_FLOOR` (4096) — `storage_total` counts each `*.json` file as `max(len, floor)` and
`storage_fits` counts the file being written the same way, so the 10 MiB total is a disk bound and one-item
origins stop at 2 560 files. The prelude asks `storeFits(n.storeBytes(text))`, the UTF-8 byte length the
file takes, so the pre-check and `storeSave` agree; a `storeSave` that throws is caught, its `setItem`
rolled back, and the error rethrown. `origin_file` percent-encodes every byte outside `[A-Za-z0-9._-]`,
so the mapping is injective and no origin can name another's file; the origin line inside the file (D75)
stays as the second check.

Covered: `crates/meow-js/tests/storage_disk.rs` — a directory seeded to the cap refuses another origin
(the review's 10 MiB-of-tiny-files probe, seeded because its 2 700-document loop takes about 100 s in
debug); 3 000 × `é` near the cap is refused with `QuotaExceededError` and not kept; an unwritable storage
directory makes `setItem` throw and leaves `getItem` null; and a file is named
`https%3A%2F%2Fa.example.json`. All four failed on the pre-fix tree.

Not covered: files written before this change carry FNV-1a names and are no longer found (the origin line
could find them, but nothing scans); a host long enough that the escaped name passes 255 bytes cannot be
written at all, so its storage is a no-op; and `removeItem`/`clear` still change the map before a save
that can throw, so an I/O failure there is not rolled back. Date: 2026-12-11.
## D84: the dark-mode probe is bounded, a label submits its control's form, and the proxy test's `unsafe` is recorded

Alternatives rejected: moving the portal read off the startup path — the scheme has to be known before the first
frame, and a background probe would repaint every window once it answered; `dbus-send` or a crate — a second
dependency (a dependency needs a finding) for a preference that a timeout already fixes; keeping the
whole-document form walk and only dropping one of its two ancestor walks — `in_form` and `in_datalist` were both
per control, so half of an O(N × depth) click is still O(N × depth); collecting the form's controls once and
caching them — the DOM changes under the cache (a script, a checkbox) and blitz exposes no version to invalidate
on; and setting `http_proxy` from the gate only for `redirect_proxy.rs` — the gate runs one `cargo test` per
workspace, so a proxy in its environment would reach every other test's agent.

Why: R6, R7 and R8 of the batch 5 review. R6: `scheme::detect` ran `gdbus call` before the window opens with no
bound, and `gdbus` waits its default 25 s when the portal service exists but its backend hangs — the normal state
on a wlroots compositor with no portal backend — so a dark-mode preference could stall startup by half a minute.
R7: a click on a `<label for=…>` took the label's own form owner, so a label in one form that names a control in
another posted the wrong form's fields to the right form's action; and the data set walked the whole document with
two ancestor walks per named control, on every PointerUp inside a form and on every Enter.
R8: `meow-net/tests/redirect_proxy.rs` keeps `unsafe { set_var }` to point `http_proxy` at its fake proxy before
the process builds its first agent, against AGENTS.md's "no `unsafe` unless the task says so".

How: `crates/meow-shell/src/scheme.rs` passes `--timeout=1` in `PORTAL_ARGS`, so the probe answers in a second or
leaves the light default. `crates/meow-shell/src/interact.rs` resolves a `<label>` to its `for` target or its first
labelable descendant before taking the snapshot, and builds the data set from the form's own subtree plus the
controls that name the form with `form=` (one flat document pass, one attribute test per node, an ancestor walk
only for a control that names the form) with every `<datalist>` subtree collected in the same pass, so membership
is a slice lookup. `docs/DECISIONS.md`, this entry, is the recorded exception for that one `unsafe`: it is test-only,
runs once behind a `OnceLock` before the first request, and the alternative puts a proxy into every test binary.

Covered: `scheme.rs::the_portal_read_is_bounded_by_a_timeout` pins the flag (a mutation that drops it fails);
`form_controls.rs::a_label_click_submits_the_form_its_control_belongs_to` fails without the label resolution
(`which=from-a` instead of `which=from-b&go=b-go`), and
`form_controls.rs::a_control_that_names_the_form_from_outside_is_sent_in_tree_order` fails if the scoped walk drops
the `form=` pass (`early=1` goes missing); the six tests that were already there pass unchanged. Ten snapshots on
a 2 000-deep page with 200 named inputs took 346.6 ms before and 12.3 ms after.

Not covered: no end-to-end measurement of the gdbus stall (it needs a portal service whose backend hangs); the
flat pass is still O(document) per click — one attribute test per node, which is what blitz-dom's lack of a
form-owner index leaves, and the reason the click is no longer O(N × depth); the `<label>` resolution does not
consider a label inside another label's subtree or a `for` that names a non-labelable element, which falls back to
the label's own node; and the form ordering sort runs only when a `form=` control exists, since the subtree walk is
already in tree order. Date: 2026-12-11.

## D85: the compat survey runs twice — a release build for what a user sees, a debug build with the read-watch for what a page wanted

Alternatives rejected: one release pass, as F011 ran it — a release binary is what a user runs, but the
one diagnostic that turns a symptom into a name (D80's element read-watch) is compiled out of it, so the
survey could only repeat the symptoms F011 already had; one debug pass — a debug binary's frame counts
are not a user's, and F011's first rule was that the release build is the truth; a `--trace` flag on
`scripts/compat_survey.sh` — it would have to pick a build profile per run and pass `MEOW_JS_TRACE_MISSING`
through, and `MEOW_SHELL_BIN` already selects the binary and the environment is already inherited, so the
flag would be a second way to say the same thing.

Why: F013, the re-run of F011's 25 pages on the tree that carries its five fixes. The release pass shows
what a user gets — 24 of 25 pages drawing both frames, 14 JavaScript errors left on 7 of them — and says
nothing about *what* those 14 asked for. The debug pass with `MEOW_JS_TRACE_MISSING=1` named exactly one
member, `HTMLElement.prepend`; without it the finding could not say more than F011 did.

How: F013 quotes the release table as the result and the debug pass only for the names and the missing
lines; the script is unchanged. Consequences: the debug pass's `js errors` column counts `meow-js: missing
…` lines, so its counts are not comparable with the release run's and the finding says so; and the debug
run is slower, so its wall times are not quoted at all.

Not covered, and deliberately so: this task changed documentation only, so the six remaining failures in
F013 are proposals, not fixes. The read-watch still wraps elements and `document` only
(`crates/meow-js/src/prelude.js:274`) and reports only a property that is absent, so a missing global and
a member present with the value `undefined` stay invisible — F013's second and third tasks each widen it.
Date: 2026-12-11.

## D86: the open tabs' URLs are saved atomically on change and reopened when a launch has no target

Alternatives rejected: saving on exit (a crash is the case that matters, and an exit path misses it);
saving page content or a form's POST body (the state would grow without bound, keep what was typed, and
a replayed POST is not a page); a JSON/cookie store (one URL per line is readable and needs no
dependency); and restoring on any launch (an explicit target is the user's choice for this run).

Why: a restart or a crash lost every tab. The shell already keeps the crash report's tab snapshot on
every tab and navigation change (D54), so the same place can keep a saved session.

How: `crates/meow-shell/src/session.rs` writes `$XDG_DATA_HOME/meowrust/session` — one URL per line,
every tab saved — through a temp file renamed into place; an empty set removes the file. `Session::load`
re-checks every line as an `http`/`https` URL, so a hand-edited or corrupt file cannot open a local path
or an internal page. `Shell::refresh_title` saves on the same changes it already reports, and
`open_background` saves for a tab that does not change the active tab's title. `Tabs::restore_urls`
keeps only what `Navigator::restore_url` says a cold GET can reopen: an `http`/`https` URL whose current
history entry was reached by GET. A form POST's result (it would be re-requested as a GET), a local file
(its path and contents stay out of the file and off the next launch) and an internal `meow://` page are
skipped. A launch with no target loads the saved URLs in order; one that no longer loads is skipped (the
window still opens), the first that loads is the active tab, and the rest are opened behind it.

Covered: `crates/meow-shell/tests/session.rs` (round-trip in order with no temp left; missing, empty and
corrupt/garbage files are no session; saving an empty list removes the file) and
`nav::tests::only_a_get_web_page_is_restored` (a GET page is saved; a POST result and a `file://` URL
are not). The restore path itself (fetching the saved URLs and opening them) has no test: it needs a
window, and the headless proof passes an explicit target.

Not covered: at most 16 tabs are restored (`session::MAX_TABS`) though all are saved, so a launch with
more opens the first 16; a saved URL is fetched synchronously before the window, so a dead network can
delay startup by the per-request timeout for each saved tab; and the active tab is not saved, so
restoring always makes the first saved tab active. Date: 2026-12-11.

## D87: the address bar shows one completion from history and bookmarks, and Enter loads what it shows

Alternatives rejected: a dropdown of several matches — the window title is the only surface the address
bar has (there is no widget), so a list cannot be shown or chosen from; splicing the completion into the
text as ghost text under the cursor — a title that a match merely appears in (typing `hacker` for
`https://news.ycombinator.com/`) has no prefix to splice, and a spliced suffix is indistinguishable from
what the user typed when Backspace is pressed; completing only when the URL starts with the text — it
loses title matches, which are most of the reason to keep history; searching the web for anything that
does not match — that is a request the user did not ask for, and no-match now loads exactly what was
typed; asking the store on every keystroke through a cached index — the two TSV files are read whole and
the lists are small (`HISTORY_LIMIT`), and a cache has no invalidation hook (blitz exposes no document
version, a neighbouring window can edit the files); and a mouse-driven suggestion list — out of scope
until the address bar is a widget.

Why: the address bar could only load what was typed, so a visit meant retyping a URL from memory, and
history and bookmarks were only reachable through their generated pages. The two constraints are that
typing must never put anything on the network (a keystroke is not a request) and that Enter must never
load something the user was not shown (a completion accepted unseen is a navigation to an unknown page).

How: `crates/meow-shell/src/store.rs` gains `Store::complete`, ranking every record by where the typed
text matches — the URL starts with it, the title starts with it, the URL contains it, the title contains
it — then a bookmark before a history record, then the newer record; `match_rank` is that order and the
tie-break is `(rank, kind, Reverse(time))`. `crates/meow-shell/src/nav.rs`'s `UrlEntry` gains `hint`
(the winning entry), `refresh` (recompute it after each edit; nothing while the whole text is still
selected, nothing when the URL is already the text) and `accept` (the shown URL, else exactly the text).
`title` renders `Go to: <typed>_  → <url>  — <title>`, with both flattened by `flat` — every control
character to a space, runs collapsed, 120/60 characters with an ellipsis — because a page chooses its
title and the window title is not a place a newline or an escape sequence may reach (the S9 lesson).
`crates/meow-shell/src/main.rs` recomputes the hint in `edit_address` after every edit and takes
`accept()` on Submit, so the two cannot drift.

Covered: `crates/meow-shell/tests/address_suggest.rs` (7 tests) pins that the match is shown and is
exactly what Enter loads, that a seeded address shows no completion (nothing accepted unseen), that no
match means the typed text is loaded and nothing is displayed, that a URL prefix beats a substring and
the newer of two equals wins, that a title match is shown and matching ignores case, that typing records
no visit and that of the editing keys only Enter can load, and that a hostile title (a script tag, a
newline, an escape sequence) comes out flat in the title and escaped (`&lt;script&gt;`, `&#39;`) in the
bookmarks page. Mutations that remove the label — `accept` returning the typed text, and the title
printing the raw title — fail 3 and 1 tests respectively. No new dependency and no `unsafe`.

Not covered: one match only, on the title bar only — no list, no mouse, no cycling through matches, and
the completion is never inserted into the text, so it cannot be edited as if typed; ranking is by match
position and recency (no frecency, no visit count); the store is read in full on every keystroke, which
is what makes a keystroke unable to reach the network but also costs a file read per key; a URL holding
a control character is shown flattened while `accept` loads the record as stored — the display is the
smaller risk, and a record is the browser's own file, not a page's; and nothing suggests from the
current page's own links (a browser does; out of scope here). Date: 2026-12-11.
## D88: the depth scan stops at the cap, counts a name per lookup, and counts the levels a table inserts

Alternatives rejected: keeping the "match the name by walking the stack" close and only bounding it — the
unmatched case is O(stack) per end tag, so the fix has to be a count, not a bound; counting a `<td>` as two
levels and a `<tr>` as one — a `<tr>` directly in a `<table>` gets a `<tbody>` above it, so the level has to
be counted where it is inserted, not per tag name; reimplementing the parser's insertion modes for implied
end tags and foreign content — a model that over-counts is the safe direction (D74), and a port is a second
parser to keep right; and skipping the html5lib property test because the `.dat` files are gitignored — it is
the one check that covers patterns nobody thought of, and it skips cleanly without the clone.

Why: R2 and R3 of the batch 5 review. The scan is the guard in front of a parser whose recursion is per level
(D74), so an under-count is a stack overflow (SIGABRT) and an over-count refuses a legitimate page. R2: every
end tag walked the open stack from the top, and nothing stopped the stack at the cap, so 1 MiB of
`</xyz>` behind 9 000 divs costs the whole stack per tag — 52 s, against 13 ms now — and 200 000 of each is
4x10^10 comparisons. R3: two tags in table mode build four levels (`<table><td>` is table/tbody/tr/td), and a
table inside a cell nests the next table, so 4 096 `<table><td>` pairs build 16 387 levels while the scan says
8 192 — a page under the cap that aborts the parser.

How: `crates/meow-shell/src/depth.rs` returns `TOO_DEEP` as soon as the deepest level passes `MAX_DEPTH`,
instead of scanning the rest of the page (R2); keeps a count per open name beside the stack, so an unmatched
end tag is one hash lookup instead of a stack walk (R2); and counts what the parser inserts — a `<td>`/`<th>`
in table mode implies `tbody`+`tr` (3 levels), a `<tr>` implies `tbody` when no `tbody`/`thead`/`tfoot`/`tr`
is open (2), and a `<col>` implies the `colgroup` around it (R3). The property test found two more
under-counts and one amplification, all fixed here: `<svg><title>` is a foreign element, not raw text, so
raw-text skipping is off while `svg`/`math` is open; and a generic end tag (`</kbd>`, `</span>`) does not
close through an open `<table>`, because the parser's rule stops at a special element — honouring it lets
`<kbd><table></kbd>` repeat to nest without the count moving, the same amplification R3 was about.

Covered: `crates/meow-shell/tests/depth_html5lib.rs` asserts `nesting_depth + 3 >= the built nesting depth`
over all 1 973 tree-construction cases of the gitignored WPT clone (3 levels for the document, `html` and
`body`, and the deepest element that has an element inside it — a void leaf cannot nest), and skips with a
printed line when the clone is absent; it found `<col>`/`<colgroup>` (`tables01.dat#3`), the SVG `<title>`
(`webkit01.dat#43`) and the table end tag (`webkit01.dat#37`) against 0 cases left. `tests/depth_scan.rs`
holds the implied table levels against the built tree, 1 MiB of unmatched end tags under 1 s, and the
formerly-minutes 2.2 MB case at 0.01 s; `tests/depth_abort.rs` builds 4 096 nested tables and 20 000 `<div/>`
on the worker's 256 MiB stack and gets the refusal page, not a signal (`--ignored`, 0.23 s, both passing).

Not covered: the scan is still a model — an end tag the parser's generic rule would stop at a special element
other than a table is honoured here, over-counting inserted elements (implied end tags, `<html>`/`<body>`) is
the direction it errs, and no case in html5lib exercises a fragment context, so a fragment is scanned as a
document. The property test parses each case on a 256 MiB thread, four at a time, and takes about 40 s, which
is the largest single test in the gate. Date: 2026-12-10.
## D89: one note per upstream bug we carry — a reproduction, the numbers, our workaround and an issue text — and nothing filed

Alternatives rejected: filing the issues (the owner's order is not to, and an upstream tracker is not the
place to dump five drafts at once); one combined note (each has its own version, reproduction and issue
text, and a fix for one should not edit another); leaving it in `docs/KNOWN_ISSUES.md` (that file is a
live status list, with no room for a reproduction or a ready-to-paste body).

Why: the workarounds were spread across decisions, findings and KNOWN_ISSUES, so when a dependency is
bumped nobody can answer "is this still needed?" without re-deriving the bug. Five qualify today:
fontique's fallback cache (D26/F009), Blitz's stack overflow on deep markup (D64/D74), blitz-html's 812
html5lib failures (D28/D31), html5ever's quadratic tree builder (upstream #811 unreleased, #812 open) and
ureq's `Body::charset()` (upstream #1250); the last two are the ones marked "upstream" in KNOWN_ISSUES.

How: `docs/upstream/<project>-<topic>.md`, one per bug, each with Minimal reproduction, Expected vs
actual, the version, our patch/workaround and Ready-to-file issue (a title and a body).
`docs/upstream/README.md` indexes them with project, version and status and records the rules: numbers
come from a decision, a finding or a gate line, and a note is updated when a dependency bump drops its
workaround. No issue was filed.

Covered: the five notes exist and are indexed; every version is from `Cargo.lock` (fontique 0.14.0,
blitz-dom/blitz-html 0.3.0-beta.7, html5ever 0.40.1, ureq 3.6.0) and the numbers are from D26/F009, D64,
D31's cause table, D28 and KNOWN_ISSUES.

Not covered: the notes are prose, not a test, so nothing checks a claim when a dependency moves (the
README's convention is the only guard); and problems of our own (the script-built deep DOM, `meow dump`'s
direct html5ever path) stay in KNOWN_ISSUES rather than here. Date: 2026-12-11.

## D90: `URL`, `URLSearchParams` and `matchMedia` wrap the loader's own parser, and `createElement` takes the DOM's element names

Alternatives rejected: a second URL parser written in JavaScript — the prelude would then decide what a
URL *is* while the loader decides what it *fetches*, which is the drift D79 and D85 were about, so `URL`
is a thin wrapper over one native calling the `url` crate, and `URL.prototype.href` cannot show a URL the
shell would fetch differently; `URL` with read-only components — a page that writes
`url.searchParams.set(...)` and then reads `href` would be answered a stale string in silence, and each
setter is one branch of the same native (`Url::set_path`, `set_query`, `set_fragment`, …), so there is
still one parser; answering `prefers-color-scheme` from a constant — the shell already knows what the
desktop asked for (D67), so a fixed `light` would be a lie a page can act on; a media-query engine —
F013 asked for two preferences and a width query, and a feature this shell cannot know answers `false`,
which is what a browser answers for a feature it has no support for.

Why: F013, the re-run of F011's 25 pages. `URLSearchParams is not defined` killed `mozilla.org`'s sentry
bundle at its first line and `cannot read property 'replace' of undefined` hit its consent banner;
`window.matchMedia` did not exist at all, so no page could ask about motion or colour scheme.

How: one native returns a URL's components (`url_parts`) and one applies a component write (`urlSet`), so
`URL`, `URL.prototype.searchParams` and the component getters on `location` (`location.search` is what a
page feeds to `URLSearchParams`) are all views of that one parse. `URLSearchParams` serialises as a
browser does (`+` for a space, `!'()~` percent-encoded) and a query written through it is written back to
the `URL` it came from. `matchMedia(query)` returns a `MediaQueryList` whose `matches` asks the native
each read; the native answers `prefers-color-scheme` from `meow_js::set_prefers_dark`, which the shell
calls with the scheme it renders with (D67) at startup and on Ctrl+Shift+D, and answers
`prefers-reduced-motion` as "no preference" (motion allowed), since nothing sets one.

`createElement` was in the same survey and is here because it is what the survey's `allowsMotion` error is:
`mozilla.org`'s `lib.js` failed with `invalid tag name` at `document.createElement("_")` — Modernizr's
feature test, which every browser builds — so it never defined `window.Mozilla.Utils`, and the animation
bundle then read `Utils.allowsMotion` off `undefined`. The name rule is now the DOM's (the XML `Name`
production: a letter or `_`, then letters, digits, `_`, `.`, `-`; `:` is left out, this shell has no
namespaced creation for a page), not "letters and a dash".

Covered: `crates/meow-js/tests/url_and_media.rs` — the values are the ones a browser answers (checked
against what `new URL(...)` prints under the WHATWG algorithm), written first and failing with `URL is not
defined` and `matchMedia is not defined`; `compat_interfaces.rs::create_element_accepts_the_names_a_browser_accepts`;
and the survey re-run on this tree: 14 → 11 `meow-js:` errors, `mozilla.org` 5 → 4, `docs.rs` 2 → 1,
`blog.rust-lang.org` 1 → 0, with `URLSearchParams is not defined`, `'replace' of undefined`,
`'endsWith' of undefined` and `invalid tag name` gone.

Not covered: `customElements` and `DOMTokenList` are the next names `mozilla.org`'s lib.js stops at (it
now reports `DOMTokenList is not defined`), which is why its `allowsMotion` line survives this change —
that is F013's second and third tasks, not this one; a `MediaQueryList`'s listeners are stored and never
called (nothing dispatches `change` when the scheme flips); `URL`'s setters take what `url` accepts, and a
name or scheme it refuses throws where a browser might normalise instead; and the shell's own
`set_prefers_dark` call sites are covered only by the shell running, not by a test. Date: 2026-12-11.
## D91: a page's external scripts are fetched six at a time, then run in document order

Alternatives rejected: keeping the serial fetch and capping the total (a per-page fetch clock) — it would
stop the page *loading* its own scripts, so a page with 50 tags would half-render; one thread per script —
50 simultaneous connections to one host made bbc's CDN stall the set (one run of six took 14.5 s against a
5.5 s median, and an independent 50-thread fetch stalled past 40 s), so the burst itself had to be bounded;
fetching `async`/`defer`-style on demand while the page renders — there is no `async`/`defer` support to
hang it on (KNOWN_ISSUES) and it changes when scripts run relative to layout, which is a separate decision;
a shared connection pool in meow-js — ureq's agent already pools and is shared through meow-net, so a
second pool would be a second set of idle connections; and a crate (`rayon`, an async runtime) — a
dependency for six threads inside one function.

Why: F014. `bbc.com/news` is 50 `<script src>` tags and 3.0 MB, and `meow_js::collect` fetched every one of
them synchronously, in document order, before any of them ran, so 12 125 ms of a 13 365 ms load was 50
round-trips (fetching the same files one request at a time elsewhere takes 14.2 s). Parse is 41 ms and the
first resolve 108 ms on the same page, so the load was one phase.

How: `crates/meow-js/src/lib.rs`'s `collect` plans the scripts in document order (inline text kept as it
is, external ones as a `src`), then fetches the external ones on up to six scoped threads sharing a cursor
into a `Mutex`-guarded slot per script, and puts the results back in document order; `start` runs them in
that order, so only the waiting overlaps. A thread that cannot be spawned leaves its scripts to the serial
fallback after the scope, and a fetch error is still that script's `Err`, reported the way it was.

Covered: `crates/meow-js/tests/script_fetch.rs` serves six scripts from a loopback server that holds each
request 300 ms and counts the ones in flight: before the fix it failed with "max 1 in flight" after 1.95 s,
after it reports two or more and finishes in 0.43 s, and it asserts the scripts ran in document order
(`0;1;2;3;4;5;`). `crates/meow-shell/examples/load_phases.rs` is the probe the numbers came from: bbc's
script phase 12 125 ms (median of 3) → 6 361 ms (median of 6), and the released shell's `--frames 2` run
on that page 14 235 ms → 9 451 ms. The tests that were already there (`meow-js`'s local-file and inline
script paths, `meow-shell`'s events, storage and fetch suites) pass unchanged.

Not covered: execution is untouched — bbc still spends the 5 s page budget (D77/S6) in its bundles, which
is now most of what is left of the phase; six is a constant, with no per-host or global accounting and no
sharing with the connections the page's other sub-resources open; `<script type=module>` is still skipped
and `async`/`defer` still have no meaning; and the wall numbers are noisy on this laptop (a control page
with no scripts went from 658 ms to 1 707 ms across the session), so F014 quotes the phase split and treats
the wall column as indicative. Date: 2026-12-11.

## D92: Enter takes a completion only on a prefix of what was typed, from an address the user typed or bookmarked

Alternatives rejected: keeping today's rule and only marking the suggestion harder to read — the review
(T4 of batch 6) measured the problem as the *default action*, and a title that starts with the typed text
still ranked first, so nothing about the key changed; accepting only a URL prefix with no source check —
a page can navigate the tab to `https://bank.example.evil/`, which is a URL prefix of a typed
`https://bank.example`, so the look-alike is one script navigation away; refusing to *show* a title match
— the user loses the one signal that something is in history, and the review asks for it to be shown;
a cycling list of suggestions — more surface than the finding needs, and the first entry is the only one
this shell can rank.

Why: T4, batch-6 review. `Store::complete` ranks URL prefix, title prefix, URL substring, title substring,
and `UrlEntry::accept` loaded whichever one was shown, while every page the user lands on — script
navigations included — is recorded with the title the page chose. So a page navigated through its own
pages titled `bank.example` made Enter load `https://evil.example/login` for a user who typed
`bank.example`; the probe P11 failed with exactly that.

How: a history record now carries whether the user typed the address (`record_typed`, a fourth TSV cell;
a file written before it has three cells and every record in it reads as a page's visit, the safe
reading). `Store::complete` returns a `Suggestion` with its `Known` source — `Typed`, `Bookmarked` or
`Page` — and `UrlEntry::accept` loads the completion only when it is a prefix of the typed text (of the
URL, or of its host with or without `www.`, through the same `url` parser everything else uses) *and* the
source is not `Page`. A title or substring match is still shown, and the title says `(↓ accepts, Esc
cancels)` instead of `(Enter loads, Esc cancels)`; ↓ is the explicit accept and any edit clears it.
`main.rs` marks the navigation the address bar submitted as typed, consumed by the next `show`, so a
link, a redirect, a meta refresh or a restored tab can never be recorded as the user's own.

Covered: `crates/meow-shell/tests/address_accept.rs` — the review's P11 (it failed before the fix with
`Enter would load https://evil.example/login`), the look-alike URL prefix, the explicit accept key, the
accept cleared by an edit, a typed address surviving a restart, a bookmark, and a pre-fix three-cell
history file. `tests/address_suggest.rs`'s title-match test keeps "shown" and now asserts Enter does not
load it, as the finding asks.

Not covered: there is still one suggestion at a time (no list to cycle), so the accept key only ever
accepts the top-ranked match; a page can still *show* a suggestion, which the review accepts; and the
window's own `typed` flag is exercised by the tests through `Shell`'s field only indirectly, since a
window is not opened in a test. Date: 2026-12-11.

## D93: the depth guard measures the parsed tree, and the scan is only the early exit in front of it

Alternatives rejected: another round of modelling the markup — three markup-only models in a row were
bypassed by a pattern nobody had modelled (`<div/>`, then the levels the parser inserts for a table, then
active-formatting reconstruction), and a fourth would only be the fourth; measuring only the markup the page
arrives with — the reconstruction case builds 24 000 levels from 300 KB of markup, so size is not a proxy;
a recursive DOM walk — the recursion the guard exists to prevent would be in the guard; walking the DOM after
the scripts instead of after the parse — a script may build a deep tree too, but the guard is about what the
page asked for, JS has its own node budget, and refusing after scripts means paying for the scripts; and
dropping the scan entirely — it is what refuses a 20 000-deep page before the parser spends 108 s on it.

Why: T2 and T1 of the batch 6 review. T2: `</div>` pops `<b>` elements off the parser's stack but leaves them
in its list of active formatting elements, and the next `<b>` start tag reopens all of them, so
`<div><b id=0>…<b id=7999></div>` three times builds about 24 000 levels and 48 000 elements from 300 KB — past
the 20 000 the 256 MiB stack aborts at, and with one `<b>` per phase the same shape builds O(N²) elements from
O(N) bytes, which is an out-of-memory the markup scan cannot see. T1: `Open::close` walked the stack twice per
end tag — `rposition` for the match and then a scan for an open table above it — so `<kbd><table>` followed by
8 100 divs and 1 MiB of `</kbd>` cost 43.6 s, the shape of the two hangs already fixed.

How: `crates/meow-shell/src/lib.rs` calls `depth::measure` on the document immediately after the parse and
before any style or layout pass: an iterative walk of the DOM (an explicit stack, no recursion) that stops at
`MAX_DEPTH + 3` levels or `MAX_NODES` nodes and replaces the document with a refusal page. `crates/meow-shell/
src/depth.rs` keeps the markup scan as the early exit and gives it an element bound for the reconstruction
class: one element per start tag, plus one per element a formatting start tag would reopen, where the reopened
count is the scan's over-estimate of the parser's active-formatting list (it only grows on a formatting start
tag, shrinks on a matching end tag, and clears on a marker). `Open` now keeps the stack position of every open
name and of every open `<table>`, so an end tag costs one hash lookup and one comparison — matched, unmatched
or ignored behind a table — and the scan is linear again.

The node cap is enforced on both sides of the parse rather than inside its sink, and this is the one part of
the review's recommendation the tree cannot do as written: `blitz_html::HtmlDocument` exposes only
`from_html`/`from_xml` (its `parse_with` is private) and no `From<BaseDocument>`, so a document cannot be built
around a sink of ours, and `DocumentHtmlParser` — public, but constructed inside `parse_into_mutator` — cannot
be wrapped for the document parse. `build_page` therefore bounds the elements *before* the parse (which is what
stops the allocation) and counts them *after* it (which is what refuses the page). The sink itself does not
recurse: `create_element` is `DocumentMutator::create_node`, a `Vec` push, `append_children` is
`children.extend_from_slice`, and html5ever's tree builder keeps its open elements in a `Vec` — a 10 000-deep
document parses on an ordinary test thread (`depth_reconstruction.rs`).

Covered: `crates/meow-shell/tests/depth_reconstruction.rs` is the review's P9 — `end_tags_ignored_behind_a_
table_are_linear` (43.6 s before, 220 ms now), `reconstructed_formatting_elements_cannot_pass_the_cap` (built
9 003 levels for a page the guard let through before; the ten-phase bound now refuses the input before the
parser allocates), `reconstruction_is_refused_not_aborted_end_to_end` (`#[ignore]`d; aborted the process
before), plus `the_markup_bound_counts_reconstruction_pressure` (the bound reads 40 504 504 elements for
100 KB, and 2 000 closed `<b>` tags stay under 10 000) and `the_walk_measures_a_tree_the_markup_understates`
(`measure` reports a 10 000-level tree). The suites that were there pass unchanged: `depth_scan` (1.04 MiB of
unmatched end tags in 15 ms, 1 MiB in 168 ms, tables 8000/8003), `depth_abort --ignored` (20 000 self-closing
divs and 4 096 nested tables refused), `depth_html5lib` (the scan against the parser over all 1 973 cases) and
`deep_pages`. No new dependency and no `unsafe`.

Not covered: no cap inside the parse sink (see above) — the bound in front of the parse is sound but can be
eager, so a page with a thousand-plus unclosed formatting tags and a very large element count elsewhere may be
refused before its true size is known; `MAX_NODES` (1 000 000) is a judgement between bbc's 30 000 and the
200 000 the JS budget allows a page to create; the walk runs after the parse but before the scripts, so a DOM
a *script* builds is still uncapped (`KNOWN_ISSUES`); and the scan's own model is unchanged, so an end tag the
parser's generic rule would stop at a special element other than a table is still honoured there.
## D94: a navigation fetches on a worker thread, so a slow server cannot freeze the window; Esc stops it

Why: every fetch ran on the UI thread. A server that accepted the connection and then said nothing
blocked the event loop in the read: the window did not repaint, did not answer input, and there was no
way to give up short of killing the process. The address bar, a clicked link, a form POST, a history move,
a meta refresh and a new background tab were all on that path.

How: a navigation is now a value and its execution. `Navigator`'s navigation methods gained a `*_next`
form that returns `Next` — `Page(p)` for a page that needs no network (an error page, a resubmit notice,
an internal page), or `Load` for a request to run — beside the old synchronous forms, which now run the
`Load` on the calling thread. `Load::run` performs the GET (`meow-net`) or the POST (`post_http`) and
returns a `Completed`, touching no shared state. `Navigator::land(Completed)` applies it on the UI
thread: it records the page in history (as a GET, or as a POST for a form result) or moves the position,
per the `Step` the load carries, then hands back the `Page` to show. A history move is `peek`ed before
its request runs, not taken — so a move stopped with Esc leaves the position where it was; `History::peek`
was added for that.

`crates/meow-shell/src/loading.rs` runs the load: `Loading::start(load, wake)` spawns a named thread that
calls `Load::run` and then wakes the event loop (`wake` is the shell's own proxy) unless it was stopped;
`Loading::poll` yields the `Completed` once. The shell keeps at most one `Pending` per window, collects it
in `proxy_wake_up` and in `about_to_wait`, and lands it there. Esc while a load is pending (and while the
address bar and find are closed) stops it and puts the tab's own title back; a tab switch, a tab close and
any new navigation stop it too, so a late page can never land in the wrong tab. While a load is in flight
the title reads `Loading <url> …` — the URL with whitespace collapsed to spaces and control characters
escaped (`meow_js::sanitize`), capped like a tab label — so a page's own title cannot be a multi-line one,
and the tab's title returns when the load lands or is stopped.

Alternatives rejected: a per-request timeout (it hides a slow server instead of letting the user decide,
and the window still freezes until it fires); the fetch staying synchronous with a painting watchdog
thread (a second copy of the event loop's work); a cancellable socket read (needs a timeout or
non-blocking IO through `meow-net`, a wider change than the shell's threading); and aborting the request
for real on Esc (the blocking fetch has no cancel, so the thread is detached and its result dropped).

Covered: `crates/meow-shell/tests/loading.rs` — a loopback server that reads the request and then stalls
for two seconds: the load is in flight on another thread while the test thread runs on, history has not
moved, and after a stop nothing lands and the UI is never woken; a served page is collected off the thread
and recorded in history; a stopped history move leaves the position where it was; a forward onto a POST
entry moves at once with no request; the loading title is one sanitised line.
`crates/meow-nav/tests/history.rs` covers `History::peek`. The window path is proven in
`crates/meow-shell/tests/window_path.rs`: a real window under a private weston is sent by a meta refresh
to a loopback server that reads the request and then holds the connection for 60 s, and the shell still
renders its three frames and exits 0 (with the load run on the UI thread instead, the same page is killed
at the 30 s deadline — that comparison is how the test was shown to discriminate).

Not covered: a launch with an explicit target is still fetched synchronously before the window exists, so
a dead server delays the first frame rather than freezing a live window (the restored session no longer
does this — see D96); a
stopped load's thread is not joined — it ends when its socket read does, bounded by the fetch's own
timeouts; and only one navigation is in flight per window, since a second one stops the first.
Date: 2026-12-11.

## D95: the small batch-6 findings — a linear form snapshot, a bounded history file, text for non-HTML types, and findings cited instead of decision numbers

Why: T5-T10, R7 and N4 of the batch-6 review. Each is small on its own; they are one change because they
are one review's leftovers.

R7's cost: `form_controls` collected every `<datalist>` descendant into a `Vec` and tested each named
control against it, and paid one ancestor walk per `form=` control. The descendants are a `HashSet` now,
and a control that is both inside the form and named from outside it is added twice and removed by the
`dedup` that already sorts the list — cheaper than the walk that used to prevent it. The review's own P10
page (50 000 inputs, 50 000 options) does not parse on this tree at all: the depth scan counts each
`<option>` as a nesting level, so a `<datalist>` with more than 8 191 options is refused as "nests too
deeply" for a page whose real depth is about four. That is a new finding, recorded here and not fixed in
this change. The probe therefore runs at the largest size that parses — 30 000 controls against 8 000
options, 240 million comparisons on the old code — where it took 974 ms before the fix and 30 ms after.

T9: `view::kind` mapped any content type that was not HTML, XHTML or an image to `Kind::Page`, so
`application/json` and `application/xml` were parsed as HTML with scripts on. Every API that reflects a
parameter was an XSS. Such a type is `Kind::Text` now; a download is decided before the question is
asked, so an attachment is unaffected, and a page named `.html` or served `text/html` is unchanged.

T7: the address bar reads and parses the history file on every keystroke, and a page can add a record per
navigation. The file is capped at 512 KiB: past it, the newest `HISTORY_LIMIT` records are kept, written
beside the file and renamed over it.

T5, point 3: the accepted host's comment said "a page at another origin gets nothing from it". What
another origin does not get is this browser's cookies; the connection to the accepted host is unverified
for its sub-resources too, and a script from it runs in the including page's origin. The comment says that
now. T5's other two points — pinning the certificate, and binding the click to the source document and
`Download::Allow` — are not done: the review calls them low and could not show the ordering it worried
about, and pinning means a custom `ServerCertVerifier`, which is a task of its own.

T8 and T10: T10's missing P8 test (`a_16_kib_inner_html_stays_inside_the_script_budget`) is in
`budgets.rs`; T8's probe is in `dom.rs` and pins what a window-free test can see — a page can move
`<html>` under a detached element, and the engine survives the run. Style and layout on a root-less
document are the window's and stay untested.

N4: the code now cites finding tags, not decision numbers. The numbers drift on every merge — this batch
renumbered five entries that the review had already checked — and the finding tags do not. The `D` numbers
remain where the finding *is* the decision record and there is no finding tag to cite.

Not covered: T5's two hardening points, T6 (the public-suffix drop's window, unchanged and low), the
depth scan's `<option>` over-count, and the sort in `form_controls`, which the review did not name and
which a `form=`-heavy page with deep nesting can still make quadratic. Date: 2026-12-11.

## D96: a restored tab is shown by its Content-Type, and the session opens after the window (batch-6 T3)

Why: session restore re-read every saved URL with `meow-net` and handed the bytes to `build_page` as
HTML, whatever the response said. A tab that had shown `https://host/raw/user.txt` safely as text came
back, after a restart, as a document in `host`'s origin: its markup ran as script, `localStorage` was
that origin's and `fetch()` carried the site's cookies. The startup target had the same flaw. Two
smaller points from the same finding: the up-to-16 saved tabs were fetched one after another *before*
the window existed, so a dead network meant minutes with nothing on screen; and a tab whose page crashed
the window was saved before the crash, so every later launch crashed the same way, with no way out short
of an explicit target and nothing saying so.

How: `nav::fetch_page` is now the one place a top-level target is turned into a shown page — the startup
target and the restore both use it — and it picks the view exactly as in-window navigation does
(`view::kind`: `text/html` or XHTML is a page, `text/*` is escaped text in a `<pre>`, an image is the
image page; a file read from disk has no headers, so the URL's name decides). It also reports whether the
body is a page, which is what a 4xx/5xx body is shown for (F011/3). With no target the window now opens
on the start page immediately; the saved URLs go to a worker thread (`Shell::start_restore`), each page
that lands is opened by `poll_restore` (the first takes the start page's place in the active tab, the rest
open behind it), and a tab that no longer loads is skipped as before. `Shell::session_urls` appends the
URLs still queued, so a session saved while the restore runs still names them. `Session::after_crash`
compares the newest crash report's modification time with the session file's: if the report is newer, the
run that saved the session died, so the session is dropped (the report lists its tabs) and the launch
starts clean; a session saved after a crash is newer than every report and restores normally, so the rule
heals itself.

Alternatives rejected: keeping the fetch in `restore_page` and only passing its `Content-Type` along (a
second copy of the view choice, which is how the startup target and the restore drifted apart in the first
place); opening the window only after the *first* saved URL (still one full timeout with nothing on
screen); marking the crash with a separate "last run crashed" file (more state to keep consistent than a
timestamp comparison of two files that already exist); and asking the user whether to restore (the shell
has no dialog, and a window that opens with no page is worse than the start page).

Covered: `crates/meow-shell/tests/session.rs` — a restored `text/plain` body stays escaped text and its
markup stays inert, an image is the image page and its bytes are never parsed, `text/html` is a page, and
a `text/plain` 4xx body is classified as not a page. The three view tests fail if the choice is reverted
to the raw body (checked by making `fetch_page` return the decoded text). The `session.rs` unit test
holds the crash rule against explicit modification times (older than the save, newer than it, a non-`.txt`
file, a missing directory, no session at all).
`crates/meow-shell/tests/window_path.rs::a_stalled_saved_tab_does_not_hold_up_the_window` — a real window
under a private weston and a session naming a server that reads the request and then holds it for 60 s:
the shell renders its five frames, exits 0, and the request does reach the server. With one synchronous
`fetch_page` before the window put back, the same run is killed at the 30 s deadline, which is how the
test was shown to discriminate. Its neighbour,
`a_saved_session_reopens_its_tabs_after_the_window_exists`, serves two pages, seeds a session with both,
and checks the tab list the run prints: the first is the active tab and the second opened behind it.

Not covered: the saved tabs are fetched one at a time on a single worker, so 16 of them on a dead network
still take 16 timeouts before the last tab appears — the window is up and usable throughout, which is what
the finding asked for; a restored tab that is still loading cannot be stopped with Esc (the shell's Esc
stops the window's own navigation, a different mechanism); the crash rule compares two files' mtimes, so a
report deleted before the next launch loses the signal, and a clock that jumps backwards can mis-order
them; and the startup target still parses a `text/html` 4xx body exactly as before.
## D97: page build is fuzzed, and Ctrl+F survives a document with no root element

Why: nothing fed random or hostile input through page build — `bad_pages.rs` is a hand-written list — so a
seeded generator over tokens was worth one commit of its own. It found the crash below, and it also found
independently the two depth-guard holes the batch 6 review names T1 and T2, which D93 fixed; that work is
D93's and this branch keeps its tests, not a second implementation.

How: `crates/meow-shell/tests/fuzz_build.rs` — a deterministic xorshift64* PRNG (one seed, with
`MEOW_FUZZ_SEED` and `MEOW_FUZZ_CASES` to widen a run) over token pools of markup, CSS and JS, plus a second
test over decoded random bytes. Every case is parsed, scripted, styled, laid out, run through find, the tab
label and the meta refresh, and dropped on the window's 256 MiB stack inside a 5 s bound; a failure names
the seed, the case and the input. The crash: a document whose whole body is an XML processing instruction
or a DOCTYPE builds no root element at all (five html5lib cases), and `find_matches` reached for the missing
root with `root_element`, which unwraps — so Ctrl+F on such a page took the window down. It asks
`try_root_element` now and searches nothing.

Alternatives rejected: a fuzzing dependency (a PRNG and three token pools are a few dozen lines and need no
finding); only extending `bad_pages.rs` (a hand-written list is exactly what missed the no-root document); a
watchdog that kills a hung case (a blocked parse has no cancel, so the thread is left behind as
`bad_pages.rs` does, and the failure names it); and keeping a second copy of the depth guard from this
branch (D93's `measure` and node bound supersede it, and two guards would drift).

Covered: `fuzz_build.rs` (80 cases per gate run; seeds 1 and 2 at 200 cases each were also clean by hand),
and `find::tests::a_document_with_no_root_element_has_nothing_to_find` against the three no-root shapes the
corpus has — which panics on `root_element`'s unwrap without the fix.

Not covered: the token soup is broad but shallow — no long valid stylesheets or scripts — and one seed runs
per gate run, so breadth is what a longer `MEOW_FUZZ_CASES` run gives, not the gate; a script that builds a
deep DOM is still outside the depth guard (`KNOWN_ISSUES`); and the no-root shape was found through the
html5lib corpus rather than by the generator, which only ever builds documents with a root.
Date: 2026-12-11.

## D98: the typed mark travels with its load, and the depth scan models implied sibling end tags (U1, U3)

Why: the batch 7 review's two blockers. U1: `Shell::typed` was a shell-wide flag, so a page's meta refresh or script
navigation that cancelled the user's typed load landed with the mark and was recorded as typed (Enter could then
complete to it); Esc left the flag set for whatever page came next. U3: the depth scan pushed every start tag, so
`<p>x` (or `<li>`, `<option>`, `<dt>`/`<dd>`) repeated past 8 191 times was refused as "nests too deeply".

How, U1: `Pending` carries `typed`, set by `start_load` from the `apply_next` that Enter's `Submit` feeds (`typed` is
taken there, so it is never left set between events) and handed to `show` by `poll_load`; `stop_pending` drops it with
the load. A page-made navigation (a due meta refresh, a `LinkNav` request marked `Download::Refuse` by a script, a restored
tab landing) does nothing while a typed load is pending. A link click is indistinguishable from a script's only through
that mark, so a script that does not use `location` is not covered. Not compiled or run here (no cargo on this machine):
the logic is covered by `page_may_navigate`'s unit test only; the carrying itself is by construction.

How, U3: `push_start` pops the innermost element first when the start tag closes it in the parser: `p` after `p`, `li`
after `li`, `dt`/`dd` after either, `option`/`optgroup` after `option` (only outside `<svg>`/`<math>`, where they nest: V1), `optgroup`
after `optgroup` (only while a `<select>` is in the parser's default scope, so not behind a `<marquee>`, `<object>`,
`<applet>`, `<table>`, `<td>`, `<th>`, `<caption>`, `<template>` or `<html>` that opened after it: V1, V1b), and `p`
before `li`/`dt`/`dd`. Each is the top of the stack, so a pop, never a walk, and each is a close the parser performs,
so the scan stays an upper bound. Not modelled: a `p` closed through other open elements (`<p><b><p>` stays 3).
Date: 2026-12-11.

## D99: a settings file: search engine, home page, zoom and colour scheme

Why: all four were fixed in the code (DuckDuckGo's HTML page, no home page, 100% zoom, the desktop's scheme).

How: `crates/meow-shell/src/settings.rs` reads `$XDG_CONFIG_HOME/meowrust/settings` (else `~/.config/meowrust/settings`)
once, right after the arguments parse. `key = value` per line, `#` comment lines, no dependency (the parser is 30
lines; TOML would be a dependency for four keys). Keys: `search` (an https URL, the query is appended as `q`, set
once through `meow_nav::set_search_url`; the start page's form submits to it too, its query pairs as hidden inputs, since
a GET form drops its action's query), `home` (an http(s) URL, Alt+Home's target when the window opened without a
target: `Navigator::set_home`, which never overrides a start target the user gave), `zoom` (0.25 to 5.0:
`Tabs::set_base_zoom`, the zoom new tabs open at and Ctrl+0 returns to) and `scheme` (`light`, `dark` or `auto`;
`auto` or unset keeps `scheme::detect`, Ctrl+Shift+D still toggles at run time). A missing file is the defaults
silently; a bad line or value prints `meow-shell: settings: line N: ...` and that key keeps its default; the
rest of the file is still read.

Not done: `home` does not change what a bare launch shows (the start page and the restored tabs keep that), and the
search override is a process-wide `OnceLock` (marked `shortcut:` in meow-nav) because `search_url` is a free function
called from several entry paths. There is no settings page and no write path; the file is edited by hand. Not compiled
or run when written (no cargo on that machine): the parser is covered by three unit tests in `settings.rs`; the
wiring in `main.rs` is not covered window-free.
Date: 2026-12-11.

## D100: a minimal `customElements` in the JS prelude

Why: F013's `example.com` inline script died on `customElements is not defined`, which ends the whole script.

How: `prelude.js` keeps a registry (`name -> class`) and a list of `whenDefined` waiters. `define(name, class)` checks the
name (lowercase, with a hyphen), that the class extends `HTMLElement` and that the name is free, then gives every
element with that tag the class's prototype — those in the document now (a `querySelectorAll`), and later ones in `wrap`
as they are first wrapped — calls `connectedCallback` once on those already in the document, and resolves the waiters.
`get` answers the class or `undefined`; `whenDefined` a promise of it.

Not done, deliberately: the class's constructor never runs (an element here is a wrapper over a node, so a page's own
`new MyEl()` still fails), and `attributeChangedCallback`, `disconnectedCallback` and `connectedCallback` for elements
inserted later are never called, and there is no shadow DOM. A page that needs those still breaks, further in, and
the survey will name it. Test: `crates/meow-js/tests/custom_elements.rs`, written before the prelude change and not run
(no cargo on this machine). If another branch also took D100, renumber one at merge.

## D101: ParentNode/ChildNode members and `matches`/`closest` in the JS prelude

Why: F013's debug read-watch named `HTMLElement.prepend` on `example.com`, and 6 of the 14 remaining script errors
are "not a function" on members the survey could not name; a page calling `append`, `before`, `after`,
`replaceWith`, `remove`, `matches` or `closest` hit the same error. Only `prepend` is evidenced by name; the rest are
the members a script written for a browser calls next, added together so the survey does not need a round per name.

How: all in `prelude.js`, over the natives that exist (no Rust change). `Node` gets `before`/`after`/`replaceWith`/
`remove` (a text node has them too) and `Element` gets `prepend`/`append`/`matches`/`closest`; a string argument
becomes a text node. They reuse `insertBefore`/`appendChild`/`removeChild`, so the node budget and the batch-7 limits apply
unchanged. `matches` asks the parent's descendant query and looks for the element, which is O(page) per call and false
for an element that is not in a tree (marked `shortcut:`); `closest` walks `parentElement` calling it. Not done: the
viable-sibling rule when an argument is the element's own sibling, `DocumentFragment` arguments, and widening the read-watch
past elements and `document` (the finding's other half).

Tests: `crates/meow-js/tests/dom_members.rs`, written before the prelude change and not run (no cargo on this machine).
Date: 2026-12-11.

## D102: a script-built deep DOM is refused, and an unclean exit stops the session restore (F1)

Why: the full review's F1. `build_page` measured the tree before scripts ran, and the `append`/`insertBefore` natives
enforce only the node budget, so a ten-line loop built a 20 000-deep tree that style and layout overflowed (SIGSEGV).
A signal writes no crash report, so `Session::after_crash` saw nothing and the next launch restored the page and
crashed again, every time.

How, depth: `depth::over_limit(&Built)` is the one rule (depth past `MAX_DEPTH + IMPLIED`, or more than `MAX_NODES`) and
gives the refusal page. `build_page` applies it after the parse as before and again after `meow_js::start`, returning
the refusal page with no engine. `PageDoc::refuse_if_too_deep` applies it after `tick` when something ran and after
every event the page's handlers saw, replacing the document and dropping the engine. All of it before the next style
pass, with the iterative `measure`, so the check cannot overflow. Not covered: a deep tree built and styled inside a single
script run (a script that reads `getComputedStyle` of it), which the natives would have to bound; and the replaced
document gets a new document id, which only matters for redraw requests the old document's resources queued.

How, restart: `Session::mark_running` writes `$XDG_DATA_HOME/meowrust/running` right before the event loop starts and
`mark_clean` removes it when the loop returns; a launch that finds the file (`was_unclean`, read first) drops the saved
session like a crash report does, which covers SIGSEGV, SIGABRT and the OOM killer. shortcut: one marker for all
windows, so a second instance can hide the first one's kill (a pid per marker would fix it).

Tests: `crates/meow-shell/tests/script_depth.rs` (a script-built and a timer-built 12 000-deep tree), and
`a_run_marker_left_behind_means_the_last_run_did_not_exit_cleanly` in `session.rs`. Written before the fix and not
run (no cargo on this machine). D101 is held by the unmerged `lith/js-dom-members`, so this is D102.
## D103: a navigation request carries its source document, and a stale one is dropped (F2)

Why: the full review's F2. `proxy_wake_up` landed a finished load (`poll_load`) and then took the request the
replaced page had queued, judging it against whatever was on screen. A page that spammed `location = X` from a
`setInterval(…, 0)` timer got one request taken right after a typed load landed, when U1's pending-load check no
longer applied (a U1 bypass), and `location = 'meow:cert-continue'` was read as the certificate page's own
"Continue anyway" control (an interstitial bypass).

How: `NavRequest` gains `source`, the `NavigationOptions::source_document` Blitz or the `navigate` native set (the id of
the document that asked). `proxy_wake_up` drops any request whose source is not the id of the document in the window,
before the U1 and certificate checks, so the certificate controls can only act on a request the certificate page's own
document made. The review's other suggestion, calling `take_last()` before `poll_load()`, is not needed once the source is
checked. Not covered: the manual window repro (P18) needs the window; the drop itself is in `main.rs` and has no
window-free test, only that the source survives the queue (`a_queued_request_names_the_document_that_made_it`). A
document the page replaces itself (the F1 refusal swap) gets a new id, so a request queued before it is dropped too.
D101 and D102 are held by unmerged branches, so this is D103. Written without compiling or running.
Date: 2026-12-11.

## D104: the startup target and restored tabs live at their final URL, not the address asked for (F3)

Why: the full review's F3. `fetch_page` followed redirects but `Fetched` dropped the final URL, so `run` and
`poll_restore` built the document with the requested URL as `target`: the base URL, the script origin, the
localStorage file, the `fetch()` same-origin rule and the cookies the page's sub-resources carry. Through an open
redirect (`meow-shell 'https://victim.example/out?to=https://evil.example/p'`) the evil page's script ran as
`victim.example`; and after any path-changing redirect its relative links resolved against the wrong base.

How: `Fetched` gains `final_url` (`DocumentResponse::final_url`; for a file the path it was given). The startup target,
the history entry `navigator.start` records, and a restored tab's `Page.target` and `Page.url` all use it. The in-window
navigation path already did (`land` uses the response's final URL).

Test: `a_fetched_page_names_the_url_it_came_from_after_redirects` in `tests/session.rs`, a loopback 302 to a loopback
page, written before the change and not run (no cargo on this machine). The `main.rs` wiring has no window-free test.
D101 to D103 are held by branches not yet merged, so this is D104.
Date: 2026-12-11.

## D105: request caps — eight sub-resources, sixteen `fetch()`es, and no image over 4096 x 4096 pixels (F4)

Why: the full review's F4. Every sub-resource and every `fetch()` was its own thread holding up to `MAX_BODY_BYTES`
(32 MiB) until taken, so a page with a few hundred `<img>` tags, or a `fetch()` loop inside its script budget, aimed at
a server that sends big bodies went past 12 GB and the OOM killer ended the process (F1's crash loop). Separately blitz
decodes an image with the `image` crate's default 512 MiB allocation limit, and a few KB of PNG can declare 11 000 x
11 000.

How: in `meow-net` a per-document counting semaphore (`Slots`, `MAX_CONCURRENT` = 8) is acquired by the request's worker
thread before it fetches and held until the handler has the bytes, so at most eight bodies are in memory per document.
The threads still exist while they wait (the `shortcut:` note says so). Before handing bytes to Blitz,
`oversized_image` reads the declared size from the header — PNG IHDR, GIF logical screen, the first JPEG SOF, WebP VP8X —
and a page past 4096 x 4096 pixels is refused through the handler's `error`, as any failed fetch is. In `meow-js`,
`fetch()` rejects with "too many fetches in flight" once `MAX_PENDING_FETCHES` (16) are outstanding in the page.

Not covered: a total in-flight byte budget (the review's second cap), lossy and lossless WebP sizes (left to the
decoder's own limit), what wgpu does with a texture past 8192 px (still probe-needed), and images that reach blitz
through another path than the provider (`data:` URLs do pass through it). Tests: `provider.rs` units for the header
sizes and the ninth request waiting, `fetches_past_the_in_flight_cap_are_rejected` in `meow-js/tests/fetch.rs`; written
before the code and not run (no cargo on this machine). D101 to D104 are held by other branches, so this is D105.
## D106: mixed content is checked before the HTTP cache is asked (F5)

Why: the full review's F5. `send` looked the URL up in the HTTP cache before the hop loop where a document-scoped
request runs `mixed_content_refusal` (S5, D73). The cache key is (URL, first-party) and `same_site` ignores the scheme,
so `http://site/app.js` cached for an http page on the site was a fresh hit for an https page on it: an on-path
attacker who poisoned the entry with a long `max-age` during an http visit ran a script in any https page of that site
that still named the http URL — what S5 exists to stop.

How: in `send`, a `mixed` check (only for `Jar::ForDocument`, the document's own URL against the request) runs first and
refuses before the cache lookup; a fresh hit's own `final_url` is checked as well, since a cached response can be the
result of a redirect to an http URL. The hop loop's per-hop check stays for what the network returns. Top-level and
isolated requests are unaffected, as before.

Test: `crates/meow-net/tests/mixed_cache.rs` (the review's P20): an http document loads and caches a script, an https
document on the same site is then refused. Written before the fix and not run (no cargo on this machine). D101, D105
are held by unmerged branches, so this is D106.
Date: 2026-12-11.

## D107: the depth limit is enforced inside the DOM natives (P2-1)

Why: F1's re-measure (D102) runs only after JS returns, but several natives recurse over the subtree inside Blitz while the
script is still running: `setHtml` and `setText` drop children recursively, `append` and `insertBefore` call `remove_node`, and a
drop of a deep tree holds a large frame per level. `<q>` x 5 000 is 15 KB, under the `innerHTML` cap, and a few of them parsed
into the deepest node of the last give 150 000 levels inside the 200 000-node budget; `document.body.textContent = ''` then
overflows the stack.

How: `meow_js::MAX_TREE_DEPTH` (`depth::MAX_DEPTH + IMPLIED`, kept equal by a test in meow-shell, because meow-js sits below
meow-shell). `append` and `insertBefore` already walk up from the parent for the cycle check; the walk now counts the levels, and
`check_depth` adds the height of the child's subtree (an iterative walk that stops once past the limit) and throws a
`RangeError` past the limit, before anything moves. `setHtml` refuses before the parse, since Blitz parses straight into the
live tree: the target's depth plus 2 levels per start tag plus 2 must stay within the limit. Each start tag stacks at most one
element, and a `<td>` also its implied tbody and tr, but only under a `<table>` tag of its own, so `<table><td>` (4 levels for
2 tags) is the worst case; the +2 is a table context's first cell and the leaf at the bottom. The first precheck used 1.5
levels a tag, which `<table><td>` x 1400 under a 3 000-deep node passed by about 400 levels (c9941cf review,
`crates/meow-js/tests/sethtml_depth.rs`). A string of more than ~4 100 tags is now refused at any depth.
`depth.rs`'s module comment no longer says script depth is not covered.

Not covered: `createElement` plus `append` of a subtree that is already past the limit can only come from a parse, which is
already bounded; `getText`/`getHtml` still recurse over what exists, which is now at most the limit; `meow_shell`'s `measure`
stays as the backstop after scripts, timers and events. Tests: `crates/meow-js/tests/tree_depth.rs` (top-down append, joining two
detached chains, `innerHTML`) and `the_scripts_limit_is_the_markups_limit`; written before the fix and not run (no cargo on this
machine). D101 and D105/D106 are held by unmerged branches, so this is D107.
Date: 2026-12-11.

## D108: `parse_http_date` range-checks every field before it calculates (P2-2)

Why: the pass-2 review's P2-2. The year was parsed as an unbounded `i64` and multiplied into days and then seconds
(`era * 146_097`, `days * 86_400`) with no checks, so `Expires: Thu, 01 Jan 300000000000 00:00:00 GMT` (or the same in `Date`,
or in a 304) overflowed. A debug build panics there, `cache::storable` and `revalidated` reach it from any response, and
the shell's panic hook exits the whole process for a panic on any thread: one sub-resource ended the browser.

How: `parse_http_date` returns `None` unless the year is 1970 to 9999 and the hour, minute and second are in range (negatives
included). Nothing earlier than 1970 fits the `u64` result, so no valid date is lost, and with the year bounded the arithmetic
cannot overflow `i64`. A `None` already meant "already expired", as for any unparseable `Expires`.

Test: the extended `http_dates` in `cache.rs` (huge, `i64::MAX`, 10000, 1969 and negative years; negative hour; the last
representable second of 9999). Written before the fix and not run (no cargo on this machine). D101 and D105 to D107 are held
by unmerged branches, so this is D108.
## D109: forms are read after the page's listeners ran, and `location` is assignable (P2-4, P2-5)

Why: P2-4: `PageDoc::handle_ui_event` snapshots the form before `drive()` runs the page's `click`/`submit` listeners, and
`navigate_to` then replaces Blitz's own (later-built) entry list with that snapshot, so anything a handler wrote — a CSRF token
filled in on click, a hashed password, a normalised field — was not sent. P2-5: `g.location` was a plain data property, so
`location = '/next'` (the commonest script redirect) replaced the object with a string and navigated nowhere, breaking every
later `location.href`; `location.replace` and `location.reload` threw, and `document.location` had no setter.

How, P2-4: `JsHandler::handle_event` takes the snapshot again from the event's target (`chain[0]`) after `dispatch` and `submit`,
when the event was not prevented and can submit (a click, or Enter). The early snapshot stays for documents without JS, which
have no listeners to wait for. How, P2-5: `location` is an accessor on the global whose getter returns the one `location` object
and whose setter navigates; the object gains `replace` and `reload` (a navigation to the current address), and
`document.location` gets the same setter. shortcut: there is no history-replacing navigation, so `replace` adds an entry like
`assign`.

Tests, in `tests/js_events.rs`: `a_submit_carries_what_the_click_handler_wrote`, `assigning_location_navigates`,
`location_replace_reload_and_document_location_navigate`; written before the change and not run (no cargo on this machine). The
review's P18 repro should use `location.href = ...`, since the bare assignment did nothing before this. D101 and D105 to D108 are
held by unmerged branches, so this is D109.
## D111: batch-7 follow-ups: U2 (end tags that make elements), T7, U8, N4; the rest recorded as not done

What was done, each with a test written first and not run (no cargo on this machine):
- **U2, items 2 and 4.** The depth scan charges one node for a `</br>` and for a `</p>` with no `p` open (the parser
  answers each with an element), and a formatting end tag lowers the count of the parser's active-formatting list only
  when that name is listed (`listed` per name). `</p>` x 32 MiB and `<b>` x K followed by `</i>` x K no longer slip under
  the node cap or forget the list. Test: `end_tags_that_make_elements_are_charged_and_stray_ones_keep_the_list`.
- **T7.** A URL over 4 096 bytes is not recorded in the history or bookmarks, so 500 records cannot be tens of MB read twice
  per keystroke. Test: `a_huge_url_is_not_recorded_so_the_history_stays_cheap_to_read`.
- **U8.** `new URL(relative)` with no base and `url.href = relative` throw a `TypeError`, as does an unparseable input, and a
  `searchParams` object a page already holds follows `url.search` and `url.href`. Test: `tests/url_spec.rs`.
- **N4.** The wrong decision-number cites in tests, `meow-conformance` and `meow-shell/Cargo.toml` now name the finding
  (T4, T2, R3, R4, batch-6 T3). Comments only.

Not done, and why:
- **U2 items 1 and 3** (reconstruction triggered by text and by other start tags; the list returning after a marker closes):
  a per-trigger charge needs the entries that are off the stack, which the scan does not model, and charging `active` at
  every text run would refuse legitimate pages. The review's preferred fix is a counting `TreeSink` around blitz-html's
  parser, which needs the sink's API read and built against; it belongs with a machine that compiles.
- **U4** (`</p>` scope walk is O(depth)): probe-needed (P14); drop it if that probe finishes under 5 s.
- **U5**: closed by the run marker of F1 (a launch that finds the marker does not restore).
- **U6** (load threads unbounded), **U7** (one pending load per window; a double Back moves one step; Esc still saves a download),
  **T5** (certificate pinning and source binding) and **T6** (the cookie race): each needs a design the report does not settle.
D101 and D105 to D110 are held by unmerged branches, so this is D111.
Date: 2026-12-11.
## D112: the help page is generated from the key table, and a test feeds every row back through `key_action`

- **What.** F1 or `about:help` / `meow://help` in the address bar shows a generated page: `nav::bindings()` is the
  key table (keys, meaning, whether it applies while the address bar or find is open, and the `Action` the shell
  must answer), `help::FEATURES` lists what is not one key. `tests/help_page.rs` runs each row through the real
  `key_action` and checks the page names every row.
- **Limit.** The table is written by hand beside `key_action`. A listed key that is not handled fails the test; a
  handled key with no row does not. Deriving both from one table would close that.
- **Number.** D107 is claimed by the unmerged `lith/js-currentscript`; this takes D108 so the two do not collide.
## D113: URL-valued members read back as resolved strings — `link.href`, `a.href`, `img.src`, `document.scripts`

- **Why.** Compat survey 013 (item 3): `docs.rs` failed with `cannot read property 'endsWith' of undefined` and
  `man7.org`'s statcounter with `'record_pageview' of undefined`. The `src` getter of `HTMLScriptElement` and
  `document.currentScript` already existed (D78); the loaders read `href`/`src` of other elements, which were
  `undefined`.
- **What.** `HTMLElement` gets `href` (`a`, `area`, `link`, `base`) and `src` (`img`, `iframe`, `source`,
  `audio`, `video`, `embed`, `track`, `input`): the attribute resolved against the document, `""` when absent,
  `undefined` on any other tag. `document.scripts` is the document's `<script>` elements.
- **Not verified.** The survey does not name which member each page read, so this is the likeliest cause, not a
  proven one: re-run the 25 pages after merging. shortcut: `document.scripts` is a snapshot array, not live.

## D114: the HTTP cache is keyed by top-level site, and a 304 without its entry repeats the request (P2-13, P2-14)
Why: P2-14 — the key was `(url, first_party)`, so every document's third-party requests shared one copy of a CDN
resource, and site A could time it to learn that the user had visited site B. P2-13 — the entry can be evicted or
dropped (a `no-store` answer to a concurrent load) between `lookup` and the response; `revalidated` then returned
`None` and `send` fell through with status 304 and an empty body, which the document paths showed as an empty page.

How: `cache::Key` gains `site`, the top-level site that asked: the document's site for a sub-resource
(`Jar::ForDocument`), the URL's own site for a navigation (`Jar::TopLevel`), none for an isolated request. It is
`site::site_of`, the same registrable-domain notion `same_site` uses. Same-site documents still share their copies, so
the existing one-fetch-for-two-documents behaviour is unchanged. `invalidate` (after a POST) now drops every site's copy
of the URL (`Cache::remove_url`). A 304 whose entry is gone makes `send` call itself again with the same arguments: the
lookup now misses, so the second request carries no validators and cannot be a 304 for a body we hold.

Tests: `tests/http_cache.rs` `a_third_party_resource_is_cached_per_top_level_site` and
`a_304_whose_entry_is_gone_repeats_the_request_unconditionally` (a server that holds the conditional request while a
second load drops the entry), and the `cache.rs` unit test for per-site keys and `remove_url`. Written before the fix
and not run (no cargo on this machine).
## D115: Esc keeps a download from being saved, and a save is written under a temporary name first (FR5, FR9)

Why: the full review's two low items for `meow-shell`. FR5: `Loading::stop` only dropped the result, but the worker ran
`Load::run` to the end, so a download the user stopped with Esc was still written to `~/Downloads` (the docs said Esc stops it).
FR9: `download::save` created the final file (`create_new`) and then wrote into it, so a failed write (a full disk) left a partial
file under the final name.

How, FR5: `Job::Get` carries the stop flag, `Loading::start` hands its own flag to the load (`Load::with_stop`), and `load_http`
checks it right before `download::save`; a stopped load returns a download error, which is dropped with the result as before.
A load run synchronously (the tests, `Navigator::go`) has a flag nobody sets. The check is at the last moment the worker still
controls: the fetch itself cannot be cancelled (the existing note on `Loading`), so the body is still read.
How, FR9: `save` writes the bytes to `.meow-<pid>-<n>.part` in the same directory, then takes the final name as before
(`create_new`, numbered on a clash) and renames the temporary file onto it; any failure removes the temporary file, and a failed
write never reaches the final name.

Tests: `a_download_stopped_before_it_is_saved_writes_no_file` in `meow-shell/tests/downloads.rs`, and
`a_save_leaves_no_temporary_file_and_a_failed_one_leaves_nothing` in `meow-nav`. The second cannot provoke a half-written file
(that needs fault injection), so it pins the observable parts: no temporary file is left and a blocked directory writes nothing.
Both written before the change. The rename briefly replaces the empty file that reserves the final name; a crash in that window
leaves an empty file under it. D101, D105 to D113 are held by unmerged branches, so this is D114.


## D116: the refusal page a timer or event swaps in keeps the page's config and viewport (P2-12)

Why: the pass-2 review's P2-12. `PageDoc::refuse_if_too_deep` (the swap after a timer, a settled `fetch()` or an event, D102)
built the refusal document with `DocumentConfig::default()`: no base URL, no net or shell provider, no parser provider, and a default
viewport. The shell sets the zoom and colour scheme only when a document is swapped into the window, not when a page swaps its own
document, so the refusal page showed at 100% zoom, the default scheme and size until the next navigation.

How: `lib.rs::page_config` is the one place a page's `DocumentConfig` is made, and `build_page` gives the `PageDoc` a closure that
makes it again (`PageDoc::with_config`), over the same base and shell. The swap uses that config and carries the old document's
`Viewport` over (`set_viewport`). A `PageDoc` built by hand (a test) has no closure and falls back to the default config.
Not covered: the refusal document still gets a new document id (D102).

Test: `the_refusal_a_timer_causes_keeps_the_pages_base_and_viewport` in `tests/script_depth.rs`, written before the change.
D101 and D105 to D114 are held by other branches, so this is D115.

## D117: the page's JS budget refills while the page is idle (FR4)

Why: `PAGE_BUDGET` (5 s) was JS time for the whole life of a page, spent and never returned, so a page that had used it stopped
answering events and timers for good. A long-lived application hits that in ordinary use.

How: `Js` remembers when its last call into JS ended (`last`), and `reset_budget` gives back `PAGE_REFILL` (0.25) of the idle
time since then, to the most the page has spent. The budget is now a burst of 5 s that comes back at a quarter of a second of
JS per idle second. Runaway scripts stay bounded: one call is still capped at `SCRIPT_BUDGET` (2 s), scripts that run back to
back earn nothing between calls and hit the same 5 s cap (the existing `a_page_gets_at_most_five_seconds_of_script_time_in_total`
is unchanged), and a page that never idles is held to the burst. A page that is busy 20% of the time or less is never throttled;
one that spins in every timer tick runs at a quarter of the CPU, which is what the old rule killed it for.

Test: `idle_time_gives_a_spent_page_budget_back` (a unit test, setting `spent` and `last` directly), written before the change
and not run (no cargo on this machine). D113 and D114 are on staging; D115, D116 are held by other branches, so this is D117.
## D119: the conformance data is found relative to the checkout, and the gate fails on a skip (P2-6)

Why: the pass-2 review's P2-6. `DEFAULT_DIR` of both suites was `/home/eulfen/meowrust/ref/...`, so on any other machine without
the two environment variables both suites printed `SKIP CONFORMANCE`, `gate.sh` accepted that line, and the test and the unit tests
returned early and counted as passes: a `GATE ok` proved nothing about either suite.

How: both defaults are `concat!(env!("CARGO_MANIFEST_DIR"), "/../../ref/...")`, this checkout's gitignored `ref/`, so a machine
that clones `ref/` next to the sources needs no variable. `scripts/gate.sh` now fails the conformance step when the log has a
`SKIP CONFORMANCE` line, naming the line and the three ways out (clone `ref/`, set the two directory variables, or
`MEOW_ALLOW_SKIP=1`); with `MEOW_ALLOW_SKIP=1` it prints `GATE note: conformance skipped (MEOW_ALLOW_SKIP=1)` before `GATE ok`.
The review asked for the SKIP in the `GATE ok` line itself; that line's format is parsed (`workflow_selftest.sh`), so the note is the
line before it. A git worktree has no `ref/` of its own (it is gitignored), so `gate.sh` points both variables at the main checkout's `ref/`
when the worktree has none and the caller set neither; with no `ref/` anywhere it fails, unless `MEOW_ALLOW_SKIP=1`.

Not changed: the cargo tests still return early when the data is absent (the gate's own step is the check, and a
`cargo test` on a machine without `ref/` stays usable). Test: `the_default_data_paths_are_relative_to_this_checkout` in
`meow-conformance/tests/conformance.rs`; written before the change and not run (no cargo on this machine). D101 and D105 to
D109 are held by unmerged branches, so this is D119.
Date: 2026-12-11.

## D118: a `file://` page is its own storage origin, and a very long origin gets a hashed file name

- **Why.** Full review, meow-js low 3 and 6. Every local page shared the one `file` origin, so a downloaded
  `.html` read and wrote every other local page's `localStorage`; and an origin whose escaped name passed 255
  bytes could not be written (that page only). Two storage comments also described a hashed name that the code
  does not use.
- **What.** `storage_origin` gives a `file://` page `file://<path>` (query and fragment dropped). `origin_file`
  keeps the escaped name up to 200 bytes (`.json` included, room for `.tmp`); past that it is the first 120
  bytes, `~` (never in an escaped name) and a 128-bit FNV-1a hash. The comments now say so.
- **Test change.** `every_file_page_shares_one_origin` asserted the old behaviour; it is replaced by
  `each_file_page_is_its_own_origin`, because the behaviour is what this decision changes.
- **Not done.** Existing `file.json` storage is orphaned (no migration). A directory-wide origin was not
  chosen: it would still share between unrelated files in `~/Downloads`.
## D120: settings hardening (full review, meow-shell low 6: batch 9 S1-S3 and `home`)

- S1: with neither `XDG_CONFIG_HOME` nor `HOME` an absolute path, there is no settings file (`settings::path_from`
  returns `None`). It used to fall back to `./meowrust/settings`, so a browser started in a downloads folder read
  settings anyone could put there. A relative or empty value is ignored, as the XDG spec says.
- S2: `settings::read` reads only a regular file (a FIFO would block the start) and at most `MAX_BYTES` (64 KiB);
  more is an error, reported like any unreadable file, and the browser starts with the defaults.
- S3: `search` must be https; an http engine would send every typed search in the clear. `home` may still be http.
- `Navigator::sibling` copies `home`, so Alt+Home works in new and restored tabs, not only the first.
- Not done: `store::data_home` (history, session, crash reports) still falls back to the current directory without
  `HOME`; that is the same pattern in another module, left for its own task.

## D132: three c9941cf follow-ups — an upper bound on implied levels, a `__proto__` key, and failed restores

Review `20261211T022759Z-staging-c9941cf`, after-promotion items. Tests were written against staging first and
failed there; each fix makes its test pass.

- **P2-1 residual.** `setHtml` counted 1.5 levels per opening tag. `<table><td>` is two tags but four levels in
  Blitz's parse, so a parent a few thousand deep plus a 16 KiB string could build past `MAX_TREE_DEPTH` once.
  Count two levels per tag — an upper bound, and the smaller change; the alternative (measure the parsed subtree
  and drop it) would add a second depth walk to every `innerHTML`.
- **P2-15.** `localStorage`'s snapshot was a plain `{}`, so a key named `__proto__` changed the snapshot's
  prototype and was silently lost on the next save. Use `Object.create(null)`.
- **Offline restore.** `poll_restore` removed a saved URL from `restoring.urls` before it knew whether the fetch
  had landed. Keep it until a tab actually opens, so an offline launch does not erase its saved tabs on the next
  save. The other after-promotion items were either already on staging or not crash/security/data-loss (see the
  report).

## D122: the depth guard measures only after a native changes the tree (P2-8)

- **Why.** The pass-2 review's P2-8: `refuse_if_too_deep` walked every node after an event or tick that ran no
  native at all, so a pointer move on a page near `MAX_NODES` paid a full-tree walk for no possible depth change.
- **How.** Every native that may mutate the document goes through `native_write!`, which advances
  `Js::tree_changes`. `PageDoc` remembers the count it last measured at and skips the walk while it is unchanged.
  A document with no engine is still measured, so the refusal page keeps the base, providers and viewport of a
  hand-built page (P2-12, D116); the guard stays public for that caller.
- **Test.** `crates/meow-js/tests/tree_changes.rs` pins the count; the existing `script_depth.rs` refusal test
  covers the no-engine path. D121 is claimed by the rebased P2-7 branch, so this is D122.
## D123: text editing is Blitz's; the shell only keeps its keys out of a focused field, and Tab leaves a textarea
Why: the brief asked for browser-like text fields: caret moves, selection, Home/End, Ctrl+A/C/X/V. Checked
`blitz-dom` 0.3.0-beta.7 first (`node/text.rs::apply_keypress_event`): it already does arrows, Ctrl+arrows by word,
Shift selection, Home/End, Ctrl+Home/End, Delete/Backspace, Ctrl+A, Ctrl+X/C (to the window's clipboard) and Ctrl+V
(asks the window for the text), and Enter submits a single-line field or inserts a newline in a textarea. blitz-shell
carries the clipboard. The shell already hands Ctrl+A and the scroll keys back to a focused field
(`page_wants_keys`, D61-era). So no editing code is written.

Decision: add tests that pin each key (`crates/meow-shell/tests/text_editing.rs`) and that `key_action` leaves them to
the page. Tab inside a textarea moves focus to the next control (the shell's `FocusNext`, and Blitz's own handler does
the same) and never inserts a tab character, as in a browser with no tab-trapping script; a tab can be pasted.
Dependency: `keyboard-types` `=0.8.3` as a dev-dependency of meow-shell only, because the tests build key events with
`Modifiers`, which blitz-traits does not re-export. It is the version already in Cargo.lock through blitz-traits (checked
in the cargo registry), so nothing new is compiled; Cargo.lock gains only meow-shell's edge to it.
Not covered: what Ctrl+C/X put on the clipboard and what Ctrl+V pastes need a window's clipboard, so the tests only pin
that copy keeps the value, cut empties it, and paste is never inline. Written without cargo (not run); D107 is held by
the unmerged p2-1 branch, so this is D108.
## D124: all four photograph formats, and the WebP header gap (alpha gap 1)

Why: `docs/ALPHA.md`'s first daily-use gap. `meow-shell/Cargo.toml` named only `image`'s `png` feature (D19), but
`blitz-paint`'s default `svg` feature already enables `anyrender_svg`'s four `image_format_*` features, so Cargo's
feature unification had been compiling the JPEG/GIF/WebP decoders all along (finding 015). The declaration was
misleading and fragile, not the whole story.

How: name `png`, `jpeg`, `gif` and `webp` explicitly in `meow-shell`; pin `image =0.25.10` and its three
resolved decoders (`zune-jpeg =0.5.15`, `gif =0.14.2`, `image-webp =0.2.5`) in the workspace. No package or
binary-size cost: the tree stays at 450 unique normal-dependency lines and the debug binary grows 3,232 bytes
(the new header check). The real gap was D105's declared-size refusal: `image_size` read WebP `VP8X` only, so a
25-byte `VP8L` or 30-byte `VP8` file could declare 16,384 x 16,384 and reach Blitz's decoder, which calls
`decode()` with no `.limits()` and therefore uses `image`'s default 512 MiB `max_alloc`. Read both headers
before decode so the 4096 x 4096 (= 64 MiB RGBA) cap holds for every WebP kind. `oversized_image` is exported
from `meow-net` so a shell-side test can assert the cap directly. Tests: `tests/image_formats.rs` with 2x2
JPEG/GIF/WebP fixtures (690/46/52 bytes), a truncated JPEG, an oversized `VP8X` and a `VP8L` header built in
the test; written before the fix and failing until the header check landed.

D121 is held by another unmerged branch, so this is D122.
Date: 2026-12-11.

## D121: Enter and Space activate through the page's own document, so its JavaScript runs (P2-7)

Why: the pass-2 review's P2-7. `interact::activate` sent the synthetic click to the plain `BaseDocument`, so it did not pass
through `PageDoc::handle_ui_event` and `drive()` never ran: Enter or Space on a focused `<button onclick=…>` did nothing unless the
button was a form submit, and Enter on a focused link skipped the page's click handlers, `preventDefault` included. A keyboard-only
user could not use JS-driven controls.

How: `interact::plan_activation` decides what the key does (a link with its click, a button with its click, or nothing) without
sending anything, and `activate` (the window-free path the existing tests use) is now that decision plus the old direct clicks.
`PageDoc::activate` takes the decision and sends the same pointer-down and pointer-up pair through its own `handle_ui_event`, as a
mouse click does, so listeners run first, the form snapshot is taken (and retaken after them, D109) and a link's navigation arrives
through the `LinkNav` queue. A document without script keeps the direct path (a link is returned for `Navigator::go`).
`main.rs` hands the key to the `PageDoc` and only falls back to the plain document for a built-in page that is not one.

Not covered: a link activated this way now navigates through the `LinkNav` queue instead of `Navigator::go`, so the request
carries the click's usual `Download::Allow` and a source document (F2), and the window path itself has no window-free test.
Tests: three in `tests/js_events.rs`, written before the change and not run (no cargo on this machine). D101 and D105 to D111 are
held by unmerged branches, so this is D121.
Date: 2026-12-11.

## D125: Space toggles a focused checkbox or radio, Enter does not (KNOWN_ISSUES)

- **Decision per control kind.** Space on a Tab-focused checkbox or radio is a click through the same path as a
  pointer click (`plan_activation`, then `PageDoc::activate`), so Blitz's own default action flips the box or
  selects the radio and the page's `click` listeners run first and may `preventDefault`. Enter does nothing on
  them, as in other browsers; Space on a button or link and Space in a text field are unchanged (a text field
  never reaches `plan_activation` as a toggle, so the page types the space).
- **No `nav.rs` change.** `key_action` already hands Space to the page as `Pass`; the decision lives in
  `interact::plan_activation`, which is the one place that knows the focused element's kind.
- **Unchecked.** `change` events for a keyboard toggle come from Blitz's click default, as for the pointer; nothing here fires
  them separately. Tests in `tests/activate.rs`, written before the change and not run on this machine.
## D126: certificate exception binding (T5 points 1 and 2): the source rule already holds, pinning needs its own TLS connector

Why: T5 points 1 and 2 of the batch-7 review, deferred in D95. Checked against `origin/staging`, nothing built.

Point 2, binding the grant to the document and a user action: this already holds, and is tested. The only
caller of `meow_net::accept_certificate` is `Navigator::certificate_continue_next`, reached from
`main.rs` only for a `meow:cert-continue` click that (a) comes from the document on screen (`request.source`,
F2), (b) is not a script navigation (`Download::Refuse` is dropped, U1) and (c) happens while that
document is a certificate page (`showing_certificate`, read from the document itself, so a tab switch or a
swap leaves nothing behind). `certificate.rs::only_a_click_on_the_certificate_page_reaches_its_controls`
pins (c). A sub-resource or download cannot grant: only the shell calls it.

Point 1, pinning the exception to the certificate the user saw, is not done, and cannot be done inside
ureq 3.6.0: `TlsConfig` only offers `disable_verification` (its `DisabledVerifier` accepts everything), the
`RustlsConnector` builds its `ClientConfig` itself, and neither it nor the response exposes the peer's
certificate, so there is no place to read a leaf's SHA-256 or to compare one. A pin needs our own
`Connector` for `Agent::with_parts`, which `build_agent` already passes: a copy of ureq's `RustlsConnector`
(its `TransportAdapter` and `RustlsTransport` are private, so those come along) using a `ClientConfig` whose
`ServerCertVerifier` (1) on the verified path delegates to rustls and, on failure, records the leaf's
SHA-256 so `CertificateFailure` can carry it, and (2) on an accepted host checks `(host, port)` against the
stored fingerprint and nothing else. That is a few hundred lines of unversioned ureq API with no way to
build them on the machine this was written on, and it changes `accept_certificate`'s signature, which
`fr-cert-hostport` is changing at the same time; so it is left as its own task, to be done after that one.

Date: 2026-12-11.
## D127: a second Back or Forward steps from the entry the first is heading to (U7)
Why: one load is pending per window, so a second Back abandons the first's load; it then peeked `-1` from the entry still
shown, which is the same entry, and two quick presses moved one step.

How: `Navigator` keeps `heading`, the offset of the history move still loading (0 when none). `back_next` and
`forward_next` (`move_next`) peek at `heading ± 1` and record it; the load carries `Step::Move(offset)`, and `land` moves
the history by that offset (`History::go`) and resets `heading`. Anything else resets it: a typed or link load, a form
POST, a reload, a landed page, and Esc (`Navigator::forget_moves`, called by the shell's `stop_load`), so a Back during a
typed or link load steps from the entry that load replaces, and a Back after Esc steps from the page on screen. A POST
entry moves at once, as before. `Loading`'s stop flag and Esc handling are unchanged.
Test: `tests/navigation.rs` (a double Back lands two entries back and a Forward then returns one; each of the other cases
above). Written before the code and not run (no cargo on this machine). Date: 2026-12-11.
## D128: an accepted certificate is keyed by host and port (T5 points 1-2)
Why: "Continue anyway" on the certificate page accepted a host name, so the unverified agent also served every other
port of that host: accepting `https://dev.test:8443` made `https://dev.test` and any service on any port of the machine
skip certificate verification. The exception is for the server the user was shown.

How: `ACCEPTED_CERTIFICATES` holds `(host, port)`; `accept_certificate` and `certificate_accepted` take the port. The
port comes from the URL (the scheme's default when none is written), via `server_of`, in `accepted_host` and so in
every agent choice (`agent_for`, the top-level hop, the isolated hop). The shell reads it from the certificate page's
own address. Not done: pinning the certificate itself, and binding the click to the source document (T5 point 3 was
D-earlier; the other points stay open).
Test: `crates/meow-shell/tests/certificate.rs::an_accepted_certificate_does_not_cover_another_port_of_the_host`, two
TLS servers on one address; written before the fix and not run. Date: 2026-12-11.
## D129: each page's engine owns its node-handle table (review of fef01ea, B1)

- **Problem.** P2-11 (D-entry for node ids) kept the raw-id/handle table in one `thread_local`, shared by every
  document and tab on the window thread, and nothing ever removed an entry. A page that rebuilt nodes in a loop,
  or reloaded itself, grew the table until the process was killed, and the sequential handles let one page
  watch how many nodes another tab's scripts touched.
- **Decision.** The table is a field of `Js`. `fid` and `unfid` use whichever table is active; `Js` makes its own
  active around every call into JS (`host`, `eval`, and construction) and puts the previous one back after, so the
  table is freed with the page. A bare `fid` outside any engine uses the thread's own table (tests only).
  `setText` on an element now charges `DOM_NODES` for the text node it creates, so one document's table stays
  bounded by `DOM_NODES` plus its parsed nodes.
- **Checked.** `tests/node_handles.rs` has a second-document test. The `setText` charge has no test of its own:
  hitting 200 000 nodes through `textContent` inside the 2 s script budget is too slow in a debug build.
  Written and not run on this machine.
## D130: rebase of P2-15/P2-16 onto staging keeps both sides' meow-js tests; onload yields to a spent budget

Why: both sides added a test at the same `#[test]` slot at the end of `crates/meow-js/src/lib.rs` — staging's
FR4 idle-refill test and the branch's temp-name test — and both added a `use` to the test module. Taking
either side alone would drop the other's behaviour: the idle refill or the `.tmp` naming fix. The same
branch's new `<body onload>` support introduced a second, non-conflicting failure: its `load` lifecycle hook
called `n.query("body")` unconditionally, so a page whose four spinning scripts had spent the budget got a
fifth `script budget exceeded` error and broke staging's `a_page_gets_at_most_five_seconds_of_script_time_in_total`
(4 errors, unchanged).

How: the conflict keeps both tests and both imports (the branch's `Path`/`tmp_path` arriving in 8b84c21), so
the FR4 refill and the temp-name fix both stand. The onload lookup is wrapped in a `try`: a page with no budget
left cannot run the handler either, so the lookup is skipped quietly instead of logging a second error;
`<body onload>` still fires with time left (`prelude_apis.rs::body_onload_fires`, unchanged). No test was edited.
Number: D121 is claimed by the rebased P2-7 branch and D122/D123 are on staging, so this is D124.
Date: 2026-12-11.

## D131: style declarations share one proxy handler, so a deep page still fits the J5 deadline
Why: P2-15 added CSSStyleDeclaration reads by building `decls`, `live` and `put` closures in every
`Element` constructor. The J5 probe builds 8000 nested elements, so 24000 closures were made before
layout even began; the two J5 probes were killed at their 15 s limit both in the merged tree and in
isolation (21.6 s for one page in a quiet checkout, against about 10 s on staging). The closures were
allocation cost, not behaviour: the probe never reads a style.

How: `styleDecls`, `styleLive`, `stylePut` and one `styleHandler` are created once when the prelude
loads. `Element.style` is a getter that makes the `{ id, cur: null }` proxy on first read and caches it
as an own property, so a page that never reads style makes no proxy at all. `cssText`, `setProperty`,
`removeProperty`, `getPropertyValue` and the cached parse of the attribute behave exactly as before,
and the meow-js style tests still pass. The full gate ran green twice in a row; no test or deadline
was changed.
Number: D124 was the last entry on this branch, so this is D125. Date: 2026-12-11.

## D138: one retry flag for a 304 with no entry, and a named cache partition for hostless documents (fef01ea review items 4, 5)

- **Retry.** The P2-13 repeat of a 304 whose entry had gone called `send` again, so a thread that kept storing
  and evicting an entry could make it recurse for as long as the race lasted. `send` now calls `send_once` with
  `retry = true`, the repeat passes `false`, and a second 304 goes on as the response it is. Two requests at
  most per call, and no stack that grows with the race.
- **Partition.** P2-14's partition was `site_of(..)`, which is empty for a URL with no host, so every `file:` and
  `data:` document, and every request with no document, shared one partition. `site::partition_of` names them
  `file`, `data` and `none` (an isolated request is `none`), so one kind's cached copy is never another's hit.
- **Unchanged.** A `file:` page still shares its partition with other `file:` pages, as pages of one site do.
  Tests in `tests/http_cache.rs`, written before the change and not run on this machine; the retry test passes
  on the old code too, because the old repeat was unconditional and could not 304 twice without a third thread,
  so it pins the request count rather than proving a regression.

## D133: the crashes directory keeps 20 reports, and one report is bounded (crash-report-cap)

- **Problem.** `crash::write_into` added a file per panic and nothing removed one, so a crash loop filled the
  state directory, and `Session::after_crash` scans that directory at every start.
- **Decision.** After writing, `write_into` keeps the newest `KEEP_REPORTS` (20) regular `*.txt` files, the one
  just written always among them. Newest is by modified time, then by name (a name starts with its UTC
  stamp, and a filesystem clock can tie two crashes of one second). A symlink is never followed (it is not a
  regular file by `symlink_metadata`), other files are untouched and a failed delete is silent. A third crash
  in one second used to overwrite the second (`-<pid>` was tried once); it now gets `-<pid>-1`, and so on.
- **Size.** `report_text` cuts the message, location and each tab line to 2 KiB (a page controls tab URLs and
  can be quoted in a panic message), lists at most 100 tabs and keeps at most 64 KiB of backtrace, so one
  report is under about 300 KB.
- **Not covered.** The limit is by count, not bytes of the directory; 20 reports of 300 KB is 6 MB. Tests in
  `tests/crash_report.rs`, written before the change and not run on this machine.

## D134: a GET form on a `file:` page submits; a POST is refused with a page (alpha item 7)

- **Problem.** Blitz submits only http(s) actions, so a form on a `file://` page did nothing.
- **Decision.** After Blitz and the page's own listeners have had their say (`queue_file_form`, called from the
  script path in `JsHandler::handle_event` after the submit and from `PageDoc::handle_ui_event` for a page with
  no script), a GET form whose resolved action is a `file:` URL queues a navigation to that URL with the form
  snapshot as its query. A POST to `file:` is refused with a page instead of being dropped. A submit a script
  prevented queues nothing.
- **Rebase note.** Keyboard activation (P2-7, D121) reaches the same path as a pointer click through
  `PageDoc::handle_ui_event`, so Enter and Space on a focused submit button submit a `file:` form too.
- **Unchecked.** `tests/file_forms.rs` was written before the change and is not run on this machine.

## D135: the GIF size check reads the first frame as well as the screen (fef01ea review, item 1)

- **Problem.** The header check read only the logical screen. image 0.25's `GifDecoder` allocates by the first image
  descriptor's frame, so a 1x1 screen with a 65535x65535 frame passed the check and could cost hundreds of MiB
  per decode, with up to 8 decodes at once.
- **Decision.** `provider::gif_size` walks the blocks after the header (global colour table, extension blocks and
  their sub-blocks) to the first image descriptor and reports the larger, by area, of the screen and that frame.
  Every index is a `get`, so a truncated file ends the walk and leaves the screen size. An unknown block also ends
  it: the decoder will refuse such a file itself.
- **Not covered.** Later frames (the decoder allocates per frame, but the `image` limits apply to each) and
  animation memory over many frames. Tests in `tests/gif_size.rs`, written before the change and not run here.
## D136: `getComputedStyle` answers from the inline style and the initial values (M6)

- **Why a shortcut.** Scripts run before any style pass, so blitz-dom has no computed values on the nodes to
  read. A pass per call would be a layout inside the script budget, which the budget exists to prevent.
- **Decision.** `window.getComputedStyle(el)` returns a read-only object (`getPropertyValue`, and camelCase
  access): the element's inline `style` attribute first, then the initial `display` (inline for phrasing tags,
  block otherwise) and `visibility` (visible), and `""` for every other property. A non-element throws a
  `TypeError`; writes are ignored. Pure prelude JS over `getAttr` and `tag`; no new native.
- **Limits.** A stylesheet rule is not seen, so a page that hides an element with CSS reads `block`. Upgrade
  when a computed read is available after the first style pass. Tests in `tests/computed_style.rs`, written
  before the change and not run on this machine.
## D137: a minimal `XMLHttpRequest` on top of `fetch` (alpha item 8)
Why: older scripts call `new XMLHttpRequest()` and threw "XMLHttpRequest is not defined", so the rest of their script never ran.

How: a class in `prelude.js`, built on `g.fetch` so every rule is fetch's: same origin only, the forbidden-header filter,
GET and POST only, the in-flight cap, a refusal being a network error (`onerror`, status 0). Supported: `open`
(asynchronous only: a third argument of `false` throws `InvalidAccessError`), `setRequestHeader`, `send` with a string body,
`abort`, `readyState`, `status`, `statusText` (a table of common reasons), `responseText`/`response`, `getResponseHeader`,
`getAllResponseHeaders`, the `onreadystatechange`/`onload`/`onerror`/`onabort`/`onloadstart`/`onloadend` handlers and
`addEventListener`. Not done: `responseType` other than text, `upload`, `timeout`, `overrideMimeType` (a no-op),
`FormData` bodies, progress events. States 2 and 3 fire together with 4 because fetch hands the whole response over at
once; `abort` cannot cancel the request in flight, it ignores the result.
Test: `crates/meow-js/tests/xhr.rs`, loopback; written before the code and not run (no cargo on this machine).
Date: 2026-12-11.

## D139: a hidden tab refills its JS budget at a tenth of the visible rate

Why: FR4 (D117) hands back 0.25 s of JS per idle second, so a busy loop in a background tab wakes up
as soon as it is interrupted and keeps one quarter of a core busy indefinitely (full-review item 2 of
fef01ea).

How: `Js::set_visible(bool)` settles the idle time at the current rate and then switches the rate used
by the next refill: `PAGE_REFILL_HIDDEN = PAGE_REFILL / 10 = 0.025` when hidden, `PAGE_REFILL` when
visible. Settling on the switch matters: ten hidden seconds must not be credited at the visible rate
when the tab is shown again. The visible rate, the 2 s script budget and the 5 s page budget are
unchanged. `PageDoc::set_visible` forwards to the engine; `Tabs` gains a visibility callback that
marks an opened tab hidden and both sides of a switch (and the tab promoted by a close) accordingly,
and `main.rs` installs it with a `PageDoc` downcast. Test: `crates/meow-js/tests/page_refill_hidden.rs`
measures a full second after 4 idle seconds when visible, about a tenth when hidden, and a full second
again after showing the page; written first and red until `set_visible` existed. The tab wiring is
pinned by `nav.rs::tests::switching_tabs_tells_both_pages_whether_they_are_visible`.

D125-D128 are taken on staging, so this is D129. Date: 2026-12-11.
## D140: the observer constructors are prelude-level stubs, not layout observers

Why: a page that constructed `MutationObserver`, `IntersectionObserver` or `ResizeObserver` at load aborted the
rest of its inline script with a ReferenceError, because none of the three existed in `prelude.js`.

How: install all three at the end of the prelude IIFE. `MutationObserver` wraps the native-backed *prelude methods*
(`appendChild`, `removeChild`, `insertBefore`, `setAttribute`, `textContent`, `innerHTML`) rather than the natives,
so no Rust-side native was needed; each record carries type, target, addedNodes, removedNodes and attributeName,
and a microtask delivers the batch. There is no native that removes an attribute, so `removeAttribute` clears the
value to `""` with an explicit `shortcut:` comment. `IntersectionObserver` fires one synthetic visible record
(`isIntersecting: true`, `intersectionRatio: 1`) per observed element and `ResizeObserver` never fires; neither
reads layout, as marked by `shortcut:` comments. `disconnect()` stops later records but lets already queued ones
deliver. Tests: `crates/meow-js/tests/observers.rs` was written first and stayed red until the constructors landed;
the deliberate gaps are listed in `docs/KNOWN_ISSUES.md`.

D121 is held by another unmerged branch and D122-D124 are on staging, so this is D125.
## D141: the corpus probes get one child at a time and a deadline that fits a loaded machine

Why: the merged `hermes/find-scroll-proof` gate failed on j5_8000 and j5_9000 with `status None after 15.0s`,
while the same tests passed on the branch alone. The 15 s limit in `crates/meow-corpus/tests/js_corpus.rs`
is wall-clock, the deepest probes spend about 10 s of CPU laying out 8-9k nested nodes in a debug build,
and six probes in that binary run at once while cargo builds other crates. The failure was the harness's
guard flapping, not a page or find-code regression: the probe had built and was still laying out.

Decision: `LIMIT` is 60 s so the guard still bounds a lost child but tolerates a shared machine, and
`run()` holds a mutex so only one child probe runs at a time instead of five siblings competing for
CPU and memory. No assertion, case or page changed; `finished()` still requires exit 0 and `PROBE_DONE`,
and J3's layout probe stays `#[ignore]`d on its own measured 60 s result (D33).
Test: `scripts/gate.sh` runs the full workspace suite; j5_8000 and j5_9000 must finish in it.
A second gate run exposed the same class of flake in `crates/meow-js/tests/tree_depth.rs`: its join
test built two 5000-node chains with 10000 JS `appendChild` calls and could hit the 2 s `SCRIPT_BUDGET`
before the depth check ran (`script budget exceeded` instead of `nest too deeply`). It now builds each
detached chain with the native `innerHTML` parse and still joins at the deepest node with `appendChild`,
so the assertion about the join's depth check is unchanged and the setup no longer races a budget.
## D142: filter the link queue by source before taking the newest request

Why: the c9941cf F2 review found that `main.rs` took the newest queued navigation and only then dropped
it when its source document was no longer on screen. A late request from a replaced script could queue
after the user's click on the live page, so the valid click was discarded with the stale one.

Decision: `LinkNav::take_last_for(source)` retains only requests whose `source` is that document and
returns the newest of them, clearing every other request in the same call. `proxy_wake_up` passes the
id of the document on screen. The certificate-page controls and the typed-load rule run after the
filter exactly as before; `take_last` stays for callers that want the newest of any source.
Test: two cases in `crates/meow-shell/tests/interaction.rs` (A from source 1 then B from source 2:
`take_last_for(1)` is A and leaves nothing; `take_last_for(3)` is `None` and clears both) failed to
compile before the method existed and pass after it landed.
Date: 2026-12-11.

## D143: a GIF frame's declared size is read before decode (f616912 review, the open GIF item)

Why: `oversized_image` read only a GIF's logical screen size. `image-0.25.10`'s gif decoder is built with
`Limits::no_limits` (`codecs/gif.rs:65`), and `read_image` gives a frame that does not match the screen its own
`frame.width * frame.height * 4` buffer (`codecs/gif.rs:164-176`), so a 24-byte file can ask for gigabytes and
the kernel kills the browser by OOM. This is the fef01ea review's open GIF item and the only crash/security
item of the f616912 review not already fixed on staging. A first-frame-only check (D135) stopped the smallest
such file, but any later frame still reached the decoder.

How: `meow-net`'s `gif_size` walks the logical screen descriptor, the global colour table and each block
(image descriptors 0x2C, extensions 0x21, trailer 0x3B), skipping data sub-blocks by their length bytes, and
returns the largest frame or the screen, whichever holds more pixels, so every frame is read and D135's
first-frame answer is inside it; the screen stays the answer for a file the walk cannot follow.
`oversized_image` then holds that to `MAX_IMAGE_PIXELS` as it already does for PNG, JPEG and WebP. Tests in
`meow-net/src/provider.rs`, written first and red on the old code.
Number: D142 was the highest across all refs, so this is D143. Date: 2026-12-11.
## D144: a history entry remembers the scroll offset it was left at (back/forward scroll restore)

Why: Back and Forward rebuilt the page and showed it from the top, because a history entry held only its URL
(`meow-nav` `History`) and a document's scroll offset lives on the document, which a navigation replaces. A
reader who scrolled down a long page and pressed Back lost their place.

How: `History`'s entry is now `{ url, reached, scroll }`. `Navigator::set_scroll` records the viewport's `y`
on the entry being left; the shell calls it just before a navigation that pushes, moves or reloads history
(Back, Forward, Reload, Home, an address entry, a link or form navigation, a meta refresh, the certificate
controls) and when `Tabs::switch` moves a tab away. A push gives the new entry `0.0`, so an ordinary link
navigation still starts at the top and a fragment link at its fragment. `Navigator::land` arms
`take_restore()` for a landed Back/Forward/Reload only; `show()` holds it in `pending_scroll`, and the first
`RedrawRequested` after the new document is laid out scrolls it there with `interact::scroll_to`, which lets
Blitz clamp an offset larger than the page now is. The offset stays in memory: it is not written to the
session file (which stores URLs) and never reaches a request.
Number: D141 and D142 are held by an unmerged branch, so this is D143. Date: 2026-12-11.
## D145: rebasing dynamic `<script>` insertion onto staging keeps both sides and is clippy-clean

Why: the branch makes `<script>` elements the page creates with `createElement` run once inserted, an
external `src` fetched through the parsed scripts' loader, with `load`/`error`, `document.currentScript`
and a 256-script cap (M6). Staging had meanwhile given each page its own node-handle table (P2-11) and
`location.*`/`document.location` navigation (D109), so the rebase conflicted in `meow-js/src/lib.rs`
(the `Js` fields and `Js::new`) and in the KNOWN_ISSUES M6 bullet. The merged tree then failed the gate
on two clippy lints: `Url::parse(&doc.url().to_string())` was a pointless round-trip, and `install`'s
`rquickjs::Result<(Rc<Cell<u64>>, Rc<RefCell<Added>>)>` tripped `type_complexity`.

How: keep both sides. `Js` owns `handles` (P2-11) and `added`/`script_fetches` (M6) together; `install`
returns `rquickjs::Result<Installed>` with `Installed = (Rc<Cell<u64>>, Rc<RefCell<Added>>)`, so the
tree-change counter (P2-8) and the added-script queue reach `Js::new` in one value. The base for an added
external script is `doc.url().clone()`, not a `to_string`/`parse` round-trip. The KNOWN_ISSUES bullet
keeps staging's `location.*` facts (one copy of the timer sentence) and the branch's added-script
behaviour. No test was edited to pass.
Number: D143 and D144 are held by unmerged branches, so this is D145. Date: 2026-12-11.

## D146: rebasing target=_blank background tabs onto the scroll-restore staging keeps both sides (alpha item 3)

Why: the branch opens a `target=_blank` link in a background tab, the Ctrl-click path, by click and by Enter,
and leaves the current tab where it was. It had already been rebased once against the tab-cap staging
(recorded then as D144); staging then merged the history scroll restore as D144 and gained
`interact::scroll_to` plus `main.rs`'s `pending_scroll`. Replaying the branch conflicted in `interact.rs`
(`scroll_to` sat where the branch split out `anchor_at`), in `main.rs` (the `interact` import list) and in
`DECISIONS.md` (two entries appended at the same point).

How: both behaviours stand. `scroll_to` and the branch's `anchor_at`/`link_at`/`new_tab_link_at`/
`hovered_new_tab_link` all remain; `main.rs` imports `scroll_to` and `hovered_new_tab_link` together, so the
scroll restore and the background-tab open both work. The earlier resolution (staging's tab cap
`MAX_OPEN_TABS` and the KNOWN_ISSUES bullet keeping both sides) is unchanged. This entry is renumbered
because staging now holds D143 and D144 and `lith/js-dynamic-scripts` holds D145. No test was edited to pass.
Number: D145 is the highest across all refs, so this is D146. Date: 2026-12-11.

## D147: a session the next save would overwrite is set aside, and the rebase keeps the no-data-home guard

Why: `Session::load` kept only the lines that were http(s) URLs, so a file that held something but no
usable URL read as "no session", and the next `save` — written on every title change — replaced it with
just the tabs open then. The run marker and the crash report only cover a crash of this build, and the
temp-and-rename only protects our own write, so a hand-edited, truncated or foreign-cut file was
destroyed. The A1 branch renames such a file to `session.unclean` (the name `set_aside` already uses)
once, before anything can write over it, and prints the path. Staging meanwhile made the data home an
`Option` (a relative or absent `XDG_DATA_HOME`/`HOME` means an inert profile), so the rebase conflicted in
`load` and `keep_unreadable`, which both used `&self.path`.

How: keep both. `load` returns `[]` at once when there is no path; otherwise it keeps the A1 behaviour,
and `keep_unreadable` takes the same guard before it computes the `session.unclean` name. `set_aside`
already moves nothing in a read-only session (another instance owns it) and now also nothing when there is
no path, so a service or sandbox with no data home still writes nowhere. Tests first on the branch: the
text-garbage case failed before the fix and now pins the kept copy, the second-load no-op and the following
save writing a fresh session without touching the copy; the not-UTF-8 case is kept the same way;
`a_loadable_or_empty_session_is_not_set_aside` pins the untouched cases. The whole session suite (unit and
integration) stays green, and no test was edited to pass.
Number: D146 is the highest across all refs, so this is D147. Date: 2026-12-12.
## D148: an unparseable storage file is renamed aside rather than replaced

Why: `makeStorage`'s `load` parsed an origin's storage file with `JSON.parse` and treated a failure as an
empty store, so the page's next `setItem` wrote that empty map back and destroyed every key with no copy left
— a hand edit, a file cut short by a killed run and another program's clobber all ended that way.

How: on a parse failure `load` calls a new `storeAside` native before carrying on with the empty store. The
native renames the origin's file to a sibling `*.json.aside` in the same directory: the module reads and counts
only `*.json`, so the copy is never loaded again and does not count toward the total quota, and the next save
replaces a path that no longer exists, so a second write makes no second copy. It is best effort — a rename
that fails leaves the page working with the empty store, as before. The saved session gets the same treatment
(`Session::set_aside`, `session.unclean`), so both kinds of profile data survive a file this build cannot read.

Rebase: staging had meanwhile given each `data:` document a store of its own (two `data:` pages no longer
sharing the opaque `null` origin), adding three tests at the same end of `storage_disk.rs`. Both sides stand:
the `data:`-origin, same-URL and no-URL tests, and the aside test after them. No test was edited to pass.
Number: D146 is the highest across all refs, so this is D147. Date: 2026-12-11.
