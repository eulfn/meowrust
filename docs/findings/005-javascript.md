# F005: JavaScript engines for meowrust — boa, rquickjs, v8/deno_core, mozjs

Source: T17 Researcher result, copied by the Orchestrator on 2026-12-10 from
`.team/out/17-researcher-javascript.md` (verbatim; its `STATUS: done` line is dropped).

SUMMARY:
Boa 0.22.0 embeds in-process as pure Rust (no C toolchain, no build.rs) and its own published Test262 data puts the latest nightly at 51,465/53,578 = 96.06% (2026-12-09) and the 0.22.0 release at 95.61%. rquickjs 0.15.0 is MIT, wraps QuickJS-NG 0.18.0 (built with `cc`, no CMake), and is the only candidate that exposes a real memory limit (`Runtime::set_memory_limit`) plus an interrupt handler, so OOM surfaces as a catchable `InternalError` instead of a process abort. Both engines require the host to pump the promise/microtask queue explicitly; DOM binding is per-type class registration in both (Boa `Class`/`ClassBuilder`, rquickjs `#[rquickjs::class]`).

FINDINGS:

Scope and method. All commands run 2026-12-10 in /home/eulfen/meowrust with rustc/cargo 1.99.0. Crate facts from `cargo info <crate>` (the R17/CONTRIBUTING.md-required command); release dates and dependency lists from the crates.io API (`.../crates/<name>/versions` and `.../<name>/<version>/dependencies`); API facts from source read in `ref/boa` (git commit 4c56bfec, cloned this session) and `ref/rquickjs` plus the published crate in the cargo registry; crate counts from `cargo tree` in scratch crates under `ref/` (gitignored; no tracked file touched). No engine was built — resolution and source reads only.

1. BOA

`cargo info boa_engine` (verbatim fields):
    boa_engine
    Boa is a Javascript lexer, parser and compiler written in Rust. ...
    version: 0.22.0
    license: Unlicense OR MIT
    rust-version: 1.91.0
    documentation: https://docs.rs/boa_engine/0.22.0
    repository: https://github.com/boa-dev/boa
Release date 0.22.0 = 2026-08-28T17:17:57Z (crates.io versions API). [1][15]

Conformance — the project's own figure, from its own data repository. The README says only "more than 90% of the latest ECMAScript specification" and points to https://boajs.dev/conformance for the detail. [3][7] That page is a Docusaurus/JS widget; its results script fetches `./refs/tags/<tag>/latest.json` from the repo `boa-dev/data` and computes the pass rate as `Math.round((10000 * r.a.o) / r.a.t) / 100`, where `r.a` is `{t, o, i, p}` (total, passed, ?, ?). Reading those same data files: [4][7]
- main (nightly run; the file's last data-repo commit is 2026-12-09T00:10:50Z, Boa commit c=4c56bfec...): r.a = {t: 53578, o: 51465, i: 1629, p: 0} -> 51465/53578 = 96.06%. [5]
- v0.22 tag (the published 0.22.0 line; data commit 2026-08-28T17:26:14Z): r.a = {t: 53578, o: 51225, i: 1781, p: 0} -> 51225/53578 = 95.61%. [6]
Both files also carry per-es-version breakdowns under `r.av` (es5..es17). I did not render the live page; I reproduced its own formula against its own data.

Published crates around it (from the README, all "Unlicense OR MIT", all 0.22.0 for the three I checked with `cargo info`): boa_ast, boa_cli, boa_engine, boa_gc, boa_interner, boa_parser, boa_icu_provider, boa_runtime, boa_string, tag_ptr (and boa_unicode, deprecated). `cargo info boa_gc` -> 0.22.0 / Unlicense OR MIT / rust-version 1.91.0; same block for boa_runtime and boa_parser. [1][3] Since 0.22 the repo stores these under `core/*` (`core/engine`, `core/gc`, `core/runtime`, ...). [2]

Host API for exposing objects to scripts (real names, read in the source at commit 4c56bfec): [2]
- `Context` (core/engine/src/context/mod.rs).
- `Context::register_global_property(key, value, Attribute)` — context/mod.rs:253.
- `Context::register_global_callable(name, length, NativeFunction)` (callable+constructable) — context/mod.rs:287.
- `Context::register_global_builtin_callable(name, length, NativeFunction)` (callable, NOT constructable) — context/mod.rs:320. NOTE: there is no `register_global_builtin`; the brief's guess is named `..._builtin_callable`.
- `Context::register_global_class::<C: Class>()` — context/mod.rs:359.
- `NativeFunction` (native_function/mod.rs:139): `NativeFunction::from_fn_ptr` (:168), `from_copy_closure`, `from_async_fn` (returns a fresh `Promise`).
- `Class` trait (class.rs:118, `Class: NativeObject + Sized`) with `ClassBuilder` (`build`, `method` :270, `property` :297, `accessor` :321, `property_descriptor`, static variants). `NativeObject` (object/mod.rs:68) is a marker trait auto-implemented for any `Any + Trace + JsData` type; host types derive `Trace`/`Finalize` from boa_gc.
- Value types: `JsValue`, `JsObject`, `JsResult`, `JsString`.

2. ALTERNATIVES WITH A REAL RUST EMBEDDING STORY (facts only)

- rquickjs 0.15.0: `cargo info` -> license MIT, rust-version 1.87; released 2026-11-27T21:04Z. [8][15] C dependency: `rquickjs-sys` compiles a vendored C engine with `cc ^1` (build-dependency; `bindgen 0.72` optional). The vendored engine is QuickJS-NG: the repo's `.gitmodules` points `rquickjs-sys/quickjs` at https://github.com/quickjs-ng/quickjs, and the published `rquickjs-sys` 0.15.0 ships that source with `QJS_VERSION_MAJOR 0 / QJS_VERSION_MINOR 18 / QJS_VERSION_PATCH 0` in `quickjs/quickjs.h` (QuickJS-NG 0.18.0). [9] FFI cost: the engine is C compiled to a static lib (`builder.compile("libquickjs.a")` in sys/build.rs), so it needs a C compiler in the build and links across the C ABI; the safe layer is `rquickjs-core` over the raw `rquickjs-sys` bindings.
- v8 158.1.0 (rusty_v8): `cargo info` -> license MIT, rust-version unknown; released 2026-12-08T14:02Z. [10][15] Native dependency size: the crate is V8 15.8.62.23 (README); the default "binary build" downloads a prebuilt static lib from GitHub releases — for this host the release asset is `librusty_v8_release_x86_64-unknown-linux-gnu.a.gz` at 41.7 MB compressed (debug variant 85.7 MB). Build-dependencies include `bindgen 0.72`; building from source instead (`V8_FROM_SOURCE=1`) needs Chromium's gn+ninja and "over 600,000 lines of C++ ... often takes 30 minutes". [11]
- deno_core 0.414.0: `cargo info` -> license MIT, rust-version unknown; released 2026-12-07T15:31Z. Description: "A modern JavaScript/TypeScript runtime built with V8, Rust, and Tokio"; default features pull `v8` and `reactor-tokio`. It is a layer over the same rusty_v8 native dependency, so it carries V8's binary/compile cost plus a tokio runtime. [12][15]
- SpiderMonkey: a usable crates.io binding DOES exist — `mozjs` 0.29.0, MPL-2.0, released 2026-12-03T22:20Z (repo https://github.com/servo/mozjs). [13][14][15] It wraps `mozjs_sys` 153.8.0-1 ("System crate for the Mozilla SpiderMonkey JavaScript engine", `links = "mozjs"`), whose `build.rs` requires `PYTHON`, `clang`/`clang++` (sets `TARGET_CC` to clang), `make`/`gmake`, and libclang (bindgen); the published `mozjs_sys` 153.8.0-1 vendors 170 MB of SpiderMonkey source in the registry. So SpiderMonkey is available but is the heaviest build of the four.
- From a Rust browser project: F003 records that Blitz's `blitz-vibey-script` drives a Dioxus fork of Boa (`boa_engine git = DioxusLabs/boa`, pinned rev, "Temporary until upstream Boa supports ICU4X 2.4") and is NOT published on crates.io. [16]
- **Published Boa 0.22.0 will not resolve alongside Parley 0.14 — and both F003 (Blitz) and F004 (assembled) build on Parley 0.14.** `parley_engine` needs `icu_normalizer ^2.4.0`, while `boa_engine 0.22.0` selects `icu_normalizer ~2.3.0`. A scratch crate with `boa_engine = "=0.22.0"` and `parley = "=0.14.0"` fails `cargo generate-lockfile`: `failed to select a version for icu_normalizer ... previously selected icu_normalizer v2.3.0 (boa_engine: ~2.3.0)`. So choosing Boa today means one of: the DioxusLabs Boa git fork (what F003 records Blitz using), an older Parley, or waiting for a Boa release on ICU4X 2.4. rquickjs carries no such conflict (it does not depend on ICU4X). Reproduced 2026-12-10.

3. DOM BINDING COST (what the host must implement)

- Boa. Property get/set and method calls are per host type, registered through `Class`: implement `Class` for each DOM node type (with `Trace`/`Finalize` derives), adding methods with `ClassBuilder::method`, data properties with `ClassBuilder::property`, and JS-visible attributes with `ClassBuilder::accessor(key, get: Option<JsFunction>, set: Option<JsFunction>, attribute)` (class.rs:321) — the get/set are host `JsFunction`s, i.e. the hook a DOM property needs. The promise/microtask queue is pumped by the host calling `Context::run_jobs()` (context/mod.rs:500) after evaluation; `Context::enqueue_job` (:494) is the enqueue side. A crate already supplies the WebAPI periphery but NOT the DOM: `boa_runtime::register` installs `Base64Extension`, `TimeoutExtension` (setTimeout/setInterval via boa_wintertc::timers), `EncodingExtension` (TextEncoder/TextDecoder), `MicrotaskExtension` (queueMicrotask), `StructuredCloneExtension`, `UrlExtension`, `ProcessExtension`, `AbortControllerExtension`, `FetchExtension`, `PostMessageExtension`, `ConsoleExtension` (core/runtime/src/extensions.rs and lib.rs:171-195). The DOM object model, node classes, and event delivery remain ours.
- rquickjs. Binding is attribute-macro driven: `#[rquickjs::class]` on the Rust struct plus `#[derive(Trace, JsLifetime)]`, and an `#[rquickjs::methods]` impl whose functions carry `#[qjs(get)]` / `#[qjs(set)]` (accessors), `#[qjs(constructor)]`, `#[qjs(static)]`, `#[qjs(rename = ...)]` (macro/src/lib.rs, macro/src/methods.rs, macro/src/methods/accessor.rs). The promise/microtask queue is pumped by `Ctx::drain_jobs()` — "Run pending jobs until the queue is empty" (core/src/context/ctx.rs); async work runs on `AsyncRuntime`/`AsyncContext` with `Ctx::promise()`. The DOM model is still ours; rquickjs only provides the class/trace plumbing.

4. BUILD AND BINARY COST (scratch crates under `ref/`, `cargo tree`, this session)

- boa_engine 0.22.0 alone (default features float16, xsum, temporal): 144 unique crates. boa_engine + boa_runtime (default fetch+url): 165 unique crates. boa_engine 0.22.0 has NO build.rs (registry) and 70 normal dependencies listed on crates.io — pure Rust, no C compiler, no CMake needed.
- rquickjs 0.15.0: 8 unique crates (rquickjs, rquickjs-core, rquickjs-sys, allocator-api2, equivalent, foldhash, hashbrown + the scratch root) — but it needs a C compiler (`cc`) to build the vendored QuickJS-NG static lib. No CMake: rquickjs-sys builds via `cc::Build` (the vendored tree has an upstream CMakeLists.txt, unused by rquickjs-sys).
- v8 158.1.0: 60 unique crates; downloads a 41.7 MB (.gz) prebuilt static lib; build-dependency `bindgen 0.72`.
- deno_core 0.414.0: 169 unique crates (v8 + tokio reactor).
- mozjs 0.29.0: 174 unique crates; mozjs_sys vendors 170 MB of source and needs python3, clang, make, libclang.

5. LICENCE vs THIS REPO

- boa_engine / boa_runtime / boa_gc / boa_parser: "Unlicense OR MIT" (`cargo info`). The Unlicense is a public-domain-style dedication; MIT-compatible, permissive. [1]
- rquickjs: MIT. v8: MIT. deno_core: MIT. [8][10][12]
- mozjs / mozjs_sys: MPL-2.0 — file-level copyleft, the same category as the stylo/selectors/cssparser crates F004 analysed (permissive for our own separate files; modified MPL files must be published under MPL-2.0). [13][14]
- Caveat on the premise: the brief calls this repo "MIT/Apache-2.0", but I found NO license field in the root or crate `Cargo.toml` files and NO LICENSE/COPYING file anywhere in the tracked tree (`find` and `grep` both empty). CONTRIBUTING.md does not state a project licence either. So the "our MIT/Apache-2.0" half of the comparison is not something I could confirm on disk; every candidate above is at least as permissive as MIT.

THE TWO FAILURE MODES, STATED EXPLICITLY

- Unpumped promise/microtask queue -> scripts that never settle. Boa settles promises only when the host runs `Context::run_jobs()` over the job queue (context/mod.rs:498-502); registering `MicrotaskExtension` adds `queueMicrotask` but does not itself pump. rquickjs settles them only when the host calls `Ctx::drain_jobs()` (or the `AsyncRuntime` future driver runs); a job that throws is returned as a `JobError` and later jobs wait. Both engines therefore require the embedder to pump the queue after evaluation; forget it and async scripts never resolve.
- OOM: abort vs catchable error. Boa exposes NO memory limit. `RuntimeLimits` (vm/runtime_limits.rs) bounds only loop_iteration, stack_size (VM value stack), backtrace and recursion — there is no memory field, and `boa_gc`'s `GcConfig.threshold` is internal ("TODO: Add a configure later", gc/src/lib.rs:74). An allocation failure therefore reaches Rust's global allocator (abort) or the OS OOM killer — the process dies, it is not a catchable JS error. rquickjs DOES expose a limit: `Runtime::set_memory_limit(limit: usize)` -> `JS_SetMemoryLimit` -> QuickJS's `malloc_limit` (runtime/base.rs:158, runtime/raw.rs:286; quickjs.c). Exceeding it calls `JS_ThrowOutOfMemory`, which `JS_ThrowInternalError(ctx, "out of memory")` — an ordinary JS exception, not a process abort. rquickjs also offers `set_max_stack_size` and `set_interrupt_handler` (to stop runaway loops on a timer).

OPINION (clearly labelled, not a ranking): reading the evidence above, rquickjs is the lower-risk embedding surface for M7 specifically — it is the only candidate whose host API already lets us cap memory and interrupt a runaway script, so an OOM or an infinite loop becomes a JS error we can catch instead of a dead process, which is exactly the failure mode the brief flags. Boa is the lower-friction build (pure Rust, no C toolchain, no 170 MB vendored source, and it is the engine the rest of the Rust-browser ecosystem, including Blitz, already drives), but it gives the host no memory ceiling and no built-in interrupt, and published Boa 0.22.0 does not even resolve next to Parley 0.14 (see section 2), so "lower friction" applies to the build, not to the dependency graph. This is my read of the evidence, not a decision; the Architect owns the choice (R24).

OPEN QUESTIONS:
- Does boa_engine 0.22.0 (MSRV 1.91.0, pure Rust) actually build and run on this 1.99.0 toolchain, and does the git main line (which now declares rust-version 1.100.0, above our 1.99.0) matter if we pin the published crate? Not attempted (brief was resolution-only); settled by a one-file spike that evaluates a script and runs `run_jobs`.
- Can Boa be given a memory ceiling at all from the host side (e.g. a capping global allocator around the whole process)? Boa itself offers none; settled by a spike installing a custom `#[global_allocator]`.
- The exact number rendered on https://boajs.dev/conformance today. I reproduced its formula against its own data files; I did not execute its JS. Settled by loading the page.
- rquickjs health beyond crates.io (0.15.0 -> 0.14.0 within ~2 months). Settled by `git log` on the repo.
- Whether `mozjs` builds here (heavy; not attempted).

REQUIREMENT CANDIDATES:
- `cargo info boa_engine` prints version 0.22.0, license "Unlicense OR MIT", rust-version 1.91.0.
- The JS-engine entry in docs/DECISIONS.md cites a Test262 conformance percentage together with its date and the data source (e.g. "Boa main nightly 96.06%, 51,465/53,578, 2026-12-09, boa-dev/data"), or states why no figure is cited.
- The chosen engine's microtask pump is exercised: a test evaluates a script containing a promise whose `.then` sets a value, calls the engine's job pump (`Context::run_jobs()` for Boa, `Ctx::drain_jobs()` for rquickjs), and asserts the value was set.
- If Boa is chosen, docs/DECISIONS.md records that Boa has no memory limit and states how the host bounds memory (e.g. a capping global allocator); if rquickjs is chosen, it records `Runtime::set_memory_limit(N)`.
- Every engine crate version pinned is cited from a `docs/findings/NNN-*.md` file and re-running its `cargo info` prints the same version (R24).

NOT VERIFIED:
- That any candidate engine builds or links on this machine — no build was run (brief said resolve/read only).
- The live rendering of boajs.dev/conformance (I used the data files it fetches and its own formula).
- Whether Boa's per-es-version sub-totals are the intended headline; I quoted the aggregate `r.a`.
- A full transitive licence audit (checked only the named crates and the build-dependencies in the brief).
- The uncompressed sizes of the v8 static lib and the mozjs build output (only the 41.7 MB .gz asset and 170 MB vendored source are measured).

## Sources

[1] https://crates.io/crates/boa_engine — boa_engine on crates.io
[2] https://github.com/boa-dev/boa — Boa repository (cloned to ref/boa, commit 4c56bfec)
[3] https://raw.githubusercontent.com/boa-dev/boa/main/README.md — Boa README
[4] https://github.com/boa-dev/data — Boa's own nightly Test262 data repository
[5] https://raw.githubusercontent.com/boa-dev/data/main/test262/refs/heads/main/latest.json — Boa main nightly result
[6] https://raw.githubusercontent.com/boa-dev/data/main/test262/refs/tags/v0.22/latest.json — Boa v0.22 result
[7] https://boajs.dev/conformance — Boa conformance page (fetches the above via refs/tags/<tag>/latest.json)
[8] https://crates.io/crates/rquickjs — rquickjs on crates.io
[9] https://github.com/DelSkayn/rquickjs — rquickjs repository (.gitmodules -> quickjs-ng/quickjs; vendored QJS_VERSION 0.18.0)
[10] https://crates.io/crates/v8 — v8 (rusty_v8) on crates.io
[11] https://github.com/denoland/rusty_v8 — rusty_v8 repo and release assets (V8 15.8.62.23; prebuilt static libs)
[12] https://crates.io/crates/deno_core — deno_core on crates.io
[13] https://crates.io/crates/mozjs — mozjs (SpiderMonkey) on crates.io
[14] https://github.com/servo/mozjs — servo/mozjs repository
[15] https://crates.io/api/v1/crates/<name>/versions — crates.io versions API (release dates/licences)
[16] docs/findings/003-blitz.md — F003 (blitz-vibey-script drives a Dioxus fork of Boa; not on crates.io)
