# F003: the Blitz stack — crates, pins, MSRV, API, gaps, licence, weight

Source: T15 Researcher result, copied by the Orchestrator on 2026-12-10 from
`.team/out/15-researcher-blitz.md` (verbatim; its `STATUS: done` line is dropped). The assembled-stack
alternative is F004.

SUMMARY:
Blitz is real and published (all five crate names exist on crates.io at 0.3.0-beta.7, 2026-12-09, MIT OR
Apache-2.0, MSRV 1.96.0 — our 1.99.0 clears it). But the brief's premise is only half true: blitz-dom/blitz-html
pull in stylo, taffy and parley, NOT vello — painting goes through the anyrender abstraction, and a vello/wgpu
backend is a separate opt-in crate. Blitz is dual Apache-2.0/MIT (not MPL-2.0); the only copyleft is
MPL-2.0 in stylo/selectors/cssparser. JS and devtools exist in the git repo (blitz-vibey-script, Boa; CDP
server) but blitz-vibey-script is NOT on crates.io; tabs/history/URL bar live only in the `apps/browser` demo.

FINDINGS:

1. THE CRATES — all five names exist; all at 0.3.0-beta.7, 2026-12-09, MIT OR Apache-2.0, MSRV 1.96.0.
Source: required check command (exit 0 for both) and `cargo info` for each:

    $ cargo info blitz-dom && cargo info blitz-html        # exit 0
    blitz-dom
    Blitz DOM implementation
    version: 0.3.0-beta.7
    license: MIT OR Apache-2.0
    rust-version: 1.96.0
    repository: https://github.com/dioxuslabs/blitz
    crates.io: https://crates.io/crates/blitz-dom/0.3.0-beta.7

    blitz-html
    Blitz HTML parser
    version: 0.3.0-beta.7
    license: MIT OR Apache-2.0
    rust-version: 1.96.0
    repository: https://github.com/dioxuslabs/blitz
    crates.io: https://crates.io/crates/blitz-html/0.3.0-beta.7

blitz-net ("Blitz networking", features: cache/cookies/http2/multipart), blitz-paint ("Paint a Blitz Document
using anyrender"), blitz-shell ("Blitz application shell") each print the identical version/license/rust-version
block from `cargo info` (verified this session). [6][7][8]
- Release date 0.3.0-beta.7 = 2026-12-09T14:25Z for all six published crates (blitz-dom/-html/-net/-paint/
  -shell/-traits), from the crates.io versions API `versions[0].created_at`. [4][5][6][7][8]
- These are PRERELEASES. The newest STABLE on each line (crates.io `max_stable_version`) is lower:
  blitz-dom 0.2.4, blitz-html 0.2.0, blitz-net 0.2.1, blitz-paint 0.2.1, blitz-shell 0.2.3. [4][5][6][7][8]
- Patch cadence (crates.io versions API, all unpublished-between): beta.3 2026-10-12, beta.4 2026-10-16,
  beta.5 2026-11-24, beta.6 2026-11-27, beta.7 2026-12-09. MSRV rose 1.91.0 -> 1.96.0 exactly at beta.7.
- Also published and real: blitz, blitz-traits, stylo_taffy, blitz-vibey-cdp-server (all 0.3.0-beta.7).
  verifiable `cargo info` this session.
- NOT on crates.io: `blitz-vibey-script` (crates.io API returns "crate `blitz-vibey-script` does not exist")
  and `blitz-test-harness`. They exist only in the git repo (see item 5). [9]
- git vs crates.io: HEAD of https://github.com/dioxuslabs/blitz is commit ac3527439a639a3663edc5d456d4c335951811fe,
  2026-12-09, message "Bump version for 0.3.0-beta.7 release" — the published beta.7 and git HEAD agree. Its
  workspace Cargo.toml `[workspace.package] version = "0.3.0-beta.7"`, `license = "MIT OR Apache-2.0"`,
  `edition = "2024"`, `rust-version = "1.96.0"`. [9]

2. PINS — stylo, taffy, parley are direct deps; vello/wgpu/winit are NOT pulled by blitz-dom/blitz-html.
Source: crates.io dependencies API `https://crates.io/api/v1/crates/<crate>/0.3.0-beta.7/dependencies`.
- blitz-dom (normal, non-optional): stylo ^0.25.0, stylo_dom ^0.25.0, stylo_static_prefs ^0.25.0,
  stylo_traits ^0.25.0, stylo_taffy ==0.3.0-beta.7, selectors ^0.43.0, cssparser ^0.38.0, taffy ^0.16.1,
  parley ^0.14, parley_web ^0.1.0, markup5ever ^0.40.0, kurbo ^0.13.1, skrifa ^0.50, image ^0.25.6,
  url ^2.5.0. NO vello, NO wgpu, NO winit. [4]
- blitz-html: blitz-dom ==0.3.0-beta.7, blitz-traits ==0.3.0-beta.7, html5ever ^0.40.1, xml5ever ^0.40.0. [5]
- blitz-paint: anyrender ^0.16.0, parley ^0.14, peniko ^0.6.0, kurbo ^0.13.1, stylo ^0.25.0, taffy ^0.16.1. [7]
- blitz-shell: anyrender ^0.16.0, winit ==0.31.0-beta.5. [8]
- vello sits behind the anyrender backend crates, not in blitz-dom/-html: anyrender_vello (vello ^0.12.1,
  wgpu ^30), anyrender_vello_cpu (vello_cpu ^0.5, vello_common ^0.5, glifo ^0.6 — no wgpu), anyrender_vello_gpu
  (vello_gpu ^0.5, wgpu ^30). [13][14][16] The `blitz` umbrella crate selects the window renderer as
  `anyrender_vello::VelloWindowRenderer` (repo packages/blitz/src/lib.rs:16,128). [9]
- REFUTATION: the brief says blitz-dom + blitz-html "already combine stylo, taffy, parley and vello". True for
  stylo/taffy/parley; FALSE for vello — vello is not a dependency of either; it is the chosen paint backend one
  layer up (anyrender_vello / anyrender_vello_gpu).
- Duplicate-crate risk: current crates.io versions are taffy 0.16.1, parley 0.14.0, vello 0.12.1, wgpu 31.0.1,
  winit 0.31.0-beta.5, stylo 0.25.0 (cargo info, this session). [10][11][12][13][14][15] Our workspace today
  (Cargo.toml) pins only ureq/html5ever/markup5ever_rcdom/encoding_rs, so nothing collides yet. html5ever
  unifies: Blitz's `html5ever ^0.40.1` == our `html5ever = "0.40.1"`, and markup5ever ^0.40.0 unifies with
  `markup5ever_rcdom 0.40.1`. A future assembled stack must match Blitz's taffy 0.16.1 / parley 0.14 to avoid a
  second copy.

3. MSRV — floor is 1.96.0, set by the Blitz crates themselves (and parley 0.14). We are on 1.99.0, clear.
Source: `cargo info` (rust-version field) this session.
- Every Blitz crate: rust-version 1.96.0 (blitz-dom/-html/-net/-paint/-shell). [4][5][6][7][8]
- Engine deps: parley 1.96, taffy 1.85, vello 1.89, wgpu 1.87.0, winit 1.88, stylo "unknown" (printed by
  `cargo info stylo`). [10][11][12][13][14][15]
- Highest declared floor = 1.96.0, named by: the Blitz crates (`[workspace.package] rust-version = "1.96.0"`)
  and parley 0.14. Our toolchain: `rustc 1.99.0 (b940084d7 2026-09-28)`, `cargo 1.99.0` (ran this session).
  1.99.0 >= 1.96.0, so Blitz's declared MSRV is satisfied. (Whether the whole tree truly compiles on 1.96.0 is
  not verified — see NOT VERIFIED.)

4. API — bytes -> document -> layout is one call pair; headless screenshot needs no window; window needs wgpu.
Source: repo files under ref/blitz (git commit above) [9] and anyrender 0.16.0 source in the cargo registry.
- Parse: blitz-html `HtmlDocument::from_html(html: &str, config: blitz_dom::DocumentConfig) -> HtmlDocument`
  (packages/blitz-html/src/html_document.rs:45); also `from_xml` (:50) and `into_inner() -> BaseDocument` (:67).
  NOTE it takes `&str`, not bytes — bytes must be decoded first (meow-net already decodes via encoding_rs per
  R22/D9).
- Style + layout: `document.resolve_at_time_origin()` (blitz-dom/src/resolve.rs:54); the incremental variant is
  `resolve_frame(now)` (:45). Layout geometry is read via `node.final_layout()` (used in the screenshot example).
- Headless screenshot — YES, without a window, and it returns a raw RGBA8 byte buffer:
  `anyrender::render_to_buffer::<R: ImageRenderer, F>(draw_fn: F, width: u32, height: u32) -> Vec<u8>`
  (anyrender-0.16.0/src/lib.rs:187-195). The draw_fn calls
  `blitz_paint::paint_scene(scene, &mut doc, scale, w, h, 0, 0)` (blitz-paint/src/lib.rs:45). The repo's
  examples/screenshot.rs drives exactly this with `VelloCpuImageRenderer` (a pure-CPU renderer, no window, no
  wgpu) and PNG-encodes the returned buffer with the `png` crate.
- Window: `blitz_shell::WindowConfig::new(doc: Box<dyn Document>, renderer)` (packages/blitz-shell/src/window.rs:64)
  + `BlitzApplication::add_window(...)` on a winit event loop; the renderer is `anyrender_vello::VelloWindowRenderer`
  i.e. wgpu (packages/blitz/src/lib.rs:128-136). Convenience wrappers: `blitz::launch_static_html(html)` and
  `blitz::launch_url(url)` (same file). So a window pulls wgpu; a headless screenshot does not.

5. WHAT BLITZ LACKS vs the roadmap's M5-M8 (docs/MILESTONES.md) — be precise:
- JavaScript — EXISTS but only from git, and it attaches at a separate layer, not in blitz-dom. The repo has
  `blitz-vibey-script` ("JavaScript execution on top of Blitz"): `ScriptDocument::from_html(html, DocumentConfig)`
  + `doc.execute_scripts()`, using the Boa engine, "capable of running real-world JavaScript frameworks such as
  Preact". It wraps `BaseDocument` and provides the `document`/element/event/timer DOM APIs. [9] Boa comes from a
  Dioxus fork: `boa_engine git = https://github.com/DioxusLabs/boa, rev = 781f6b13...` (workspace Cargo.toml
  comment: "Temporary until upstream Boa supports ICU4X 2.4, which Parley 0.14 requires"). [9]
  CRITICAL: `blitz-vibey-script` is NOT published — crates.io API: "crate `blitz-vibey-script` does not exist".
  Getting JS from Blitz today means vendoring from git. The attach point for a JS engine is blitz-vibey-script
  (ScriptDocument), not blitz-dom/blitz-html.
- Devtools — EXISTS. blitz-shell has a `devtools` feature = ["dep:blitz-vibey-cdp-server","dep:webbrowser"]
  (packages/blitz-shell/Cargo.toml:25) exposing `ShellProvider::open_devtools`, opening a Chrome DevTools Protocol
  server; `blitz-vibey-cdp-server` IS published (0.3.0-beta.7). [8][18][9]
- Tabs, history (back/forward/reload), URL bar — NOT in the blitz-shell library. grep of packages/blitz-shell/src
  and packages/blitz/src for history/back/forward/reload/url-bar found nothing. They ARE implemented as app code
  in `apps/browser` (src files: tab.rs, tab_strip.rs, history.rs, browser_history.rs, toolbar.rs, nav.rs,
  url_suggestions.rs), but apps/browser is `publish = false` — a demo to copy from, not a reusable crate. [9]
- Forms — PARTIAL. blitz-dom/src/form.rs exposes `submit_form(node_id, submitter_id)` and
  `reset_form_owner(node_id)` and a `RequestContentType` enum; blitz-paint has form_controls.rs; the README lists
  "HTML Form controls" as intended support. [9]
- Explicitly out of scope per README: webrtc, websockets, bluetooth, localstorage ("we don't want to support the
  entirety of browser features"). [9]
- Conformance signal: the repo drives Web Platform Tests (wpt/WPT_COMMIT pins 77889c948cfaee768a59a901275acebc3f0ff3fe);
  its own CONTRIBUTING.md says "WPT is the main correctness signal". [9]

6. LICENCE — Blitz is MIT OR Apache-2.0, NOT MPL-2.0. The only copyleft found is MPL-2.0 in Servo deps.
- README.md line 111: "This project is dual licensed under the Apache 2.0 and MIT licenses." (the `stylo_taffy`
  crate is "ADDITIONALLY licensed under MPL 2.0"); Cargo.toml `[workspace.package] license = "MIT OR Apache-2.0"`.
  `cargo info` agrees for every Blitz crate. [9][4][5][6][7][8]
- stylo_taffy: `cargo info` license "MIT OR Apache-2.0 OR MPL-2.0". [17]
- MPL-2.0 (file-level copyleft, NOT viral like GPL) dependencies of blitz-dom, per `cargo info`: stylo 0.25.0
  (MPL-2.0), selectors 0.43.0 (MPL-2.0), cssparser 0.38.0 (MPL-2.0). [10] These do not conflict with MIT/
  Apache-2.0 for use in a larger permissively-licensed work, but any modification to MPL-covered files must be
  published under MPL-2.0 — this is the "copyleft engine" item the Architect must see. Other deps checked are
  permissive: usvg/resvg "Apache-2.0 OR MIT", wuff MIT, accesskit "MIT OR Apache-2.0", parley/vello "Apache-2.0
  OR MIT", taffy MIT, winit Apache-2.0, wgpu "MIT OR Apache-2.0". No GPL/AGPL seen among the crates inspected.
- I did NOT licence-audit all ~200 transitives (the repo runs `cargo deny ... check licenses` for that).

7. WEIGHT — a blitz-dom + blitz-html build is ~203 external crates (no paint backend). `cargo info` prints no
   dependency count (confirmed on the full unfiltered output), so the count came from `cargo tree`.
- Scratch crate ref/blitz-weight (blitz-dom = "0.3.0-beta.7", blitz-html = "0.3.0-beta.7", default features):
  `cargo tree -e normal --prefix none` -> 204 unique name+version lines including the scratch root, i.e. 203
  external crates. Only three crates are compiled twice: syn (v2.0.119 + v3.0.10), miniz_oxide (v0.8.9 + v0.9.1),
  synstructure (v0.13.2 + v0.14.0). Exactly one each of stylo 0.25.0, taffy 0.16.1, parley 0.14.0, html5ever
  0.40.1, markup5ever 0.40.0. No vello/wgpu/winit in this tree.
- For scale, our current workspace `cargo tree` is 54 crates (ran this session). Blitz dom+html adds ~150.
- Headless paint adds anyrender_vello_cpu (vello_cpu 0.5, vello_common 0.5, glifo 0.6); a window adds
  anyrender_vello or anyrender_vello_gpu (vello + wgpu 30) plus winit blitz-shell. [9][16]

Skills the builders should load: `release-stability-research` (this session used its crates.io-versions-API
method — read `versions[]`, not a hand-picked tag) and `grounded-citations`. No other matched skill.

OPEN QUESTIONS:
- Which Blitz version to target: the whole published line is prerelease (0.3.0-beta.7) while the newest stable is
  0.2.x. The Architect must decide beta-now vs waiting; the API surface (HtmlDocument/ScriptDocument) differs
  across the 0.2/0.3 lines and I did not diff them.
- Does a real build of blitz-dom+blitz-html succeed on this laptop, and how long does it take? Not attempted per
  the brief (T19 owns it). This decides R25.
- JS: is vendoring `blitz-vibey-script` from git (pinned rev) acceptable under the "no dependency without a
  finding and a DECISIONS.md entry" rule (CONTRIBUTING.md), given it is unpublished? That is the Architect's call.
- Conformance numbers: what fraction of WPT Blitz passes today. The repo's status page (blitz.is/status/css) is
  the source; I could not fetch it to a number here.

REQUIREMENT CANDIDATES:
- The five crate names blitz-dom, blitz-html, blitz-net, blitz-paint, blitz-shell all resolve on crates.io and
  `cargo info <crate>` prints version 0.3.0-beta.7, license "MIT OR Apache-2.0", rust-version 1.96.0.
- `cargo info blitz-dom && cargo info blitz-html` exits 0.
- Our rustc version is >= 1.96.0 (the floor named by the Blitz crates and parley 0.14).
- blitz-html exposes a public `HtmlDocument::from_html(&str, DocumentConfig)`, and `resolve_at_time_origin()`
  on the result produces a styled, laid-out document.
- `anyrender::render_to_buffer` returns a `Vec<u8>` RGBA buffer produced without opening a window.
- No crate in the blitz-dom tree other than stylo, selectors and cssparser is licensed MPL-2.0 (i.e. if the
  Architect records "no copyleft beyond MPL-2.0 in the Servo style crates", a re-run of the licence check
  reproduces that set).
- The count of external crates in `cargo tree` for a blitz-dom + blitz-html build is recorded and does not
  exceed a number the Architect sets.

NOT VERIFIED:
- That blitz-dom + blitz-html actually COMPILE on this machine or on 1.96.0. I resolved and counted the tree
  (which downloaded crate sources) but never ran `cargo build` — T19 owns the build (R25).
- That anyrender_vello_cpu's screenshot path renders correctly on this laptop (Intel Iris Xe, Wayland). The
  example's code path is clear (pure CPU) but unrun here.
- A full licence audit of all ~203 transitive crates; I checked the engine crates named in the brief plus usvg/
  resvg/wuff/accesskit.
- The exact set of Blitz crates on crates.io beyond the five + blitz/blitz-traits/stylo_taffy/blitz-vibey-cdp-server;
  I probed those names but did not enumerate the whole crate list.
- The claim "Blitz is MPL-2.0" appears nowhere in the sources I read; if the brief's author has one, it is not
  in the README or the manifests. stylo (its style engine) is the MPL-2.0 piece.

## Sources

[4] https://crates.io/crates/blitz-dom — blitz-dom on crates.io
[5] https://crates.io/crates/blitz-html — blitz-html on crates.io
[6] https://crates.io/crates/blitz-net — blitz-net on crates.io
[7] https://crates.io/crates/blitz-paint — blitz-paint on crates.io
[8] https://crates.io/crates/blitz-shell — blitz-shell on crates.io
[9] https://github.com/dioxuslabs/blitz — Blitz repository
[10] https://crates.io/crates/stylo — stylo on crates.io
[11] https://crates.io/crates/taffy — taffy on crates.io
[12] https://crates.io/crates/parley — parley on crates.io
[13] https://crates.io/crates/vello — vello on crates.io
[14] https://crates.io/crates/wgpu — wgpu on crates.io
[15] https://crates.io/crates/winit — winit on crates.io
[16] https://crates.io/crates/anyrender_vello_cpu — anyrender_vello_cpu on crates.io
[17] https://crates.io/crates/stylo_taffy — stylo_taffy on crates.io
[18] https://crates.io/crates/blitz-vibey-cdp-server — blitz-vibey-cdp-server on crates.io
