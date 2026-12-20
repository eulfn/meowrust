# F008: the Blitz window backend — crate versions, the resolved window tree, and the blitz-shell API

Source: T27 Researcher result, copied by the Orchestrator on 2026-12-10 from
`.team/out/27-researcher-window-backend.md` (verbatim; its `STATUS: done` line is dropped). F003 is the
render-path crate audit and F007 the spike; this is the window path R26/R27 pin. The Orchestrator re-ran the
check command and `cargo tree --features window -i wgpu` (one wgpu, 30.0.2) on the committed tree before copying.

SUMMARY:
The window path (blitz-shell 0.3.0-beta.7 + anyrender_vello 0.17.0) resolves to exactly one wgpu
(30.0.2), vello 0.12.1, winit 0.31.0-beta.5, naga 30.0.2, +94 crates over the always-on set, and adds
no copyleft the render path did not already have. Every failure on this path (no compositor, no adapter,
no window) is a panic, not a Result — T22 must wrap it and add its own `--frames N` counter, because
blitz-shell 0.3.0-beta.7 exposes no post-frame hook. This laptop supplies a Vulkan adapter with no display
(Intel Iris Xe, verified); whether a full window opens under `weston --backend=headless-backend.so` is not
decided here.

FINDINGS:

## 0. Scope, method, and the one trap

- Re-checked F007's numbers myself; the ones that matter (wgpu 30.0.2, winit 0.31.0-beta.5, vello 0.12.1,
  naga 30.0.2, +94 crates) are reproduced below from fresh commands, with the trap F007 could hide.
- The trap, stated explicitly: `cargo info <crate>` prints the newest *published* version (that is what
  `cargo info` is defined to show), which is NOT the version a build resolves. For four of the five crates
  the two coincide; for **wgpu they do not** (`cargo info` says 31.0.1, the tree resolves 30.0.2).
  Per R27 the pin must be the **resolved** number, i.e. **wgpu 30.0.2**.
- `cargo info` accepts one crate per invocation; the task's check command chains five with `&&`. I ran each
  separately (`for c in ...; do echo "===== cargo info $c ====="; cargo info "$c"; done`), outputs quoted below.
- Everything under `ref/` is gitignored. I wrote scratch there only (`ref/t27-probe/`). `git status --short`
  prints nothing; the tracked tree is untouched (confirmed at the end of this run).

## 1. The five crates — `cargo info` (newest published) vs crates.io API vs resolved pin

`cargo info` output (each run separately, from /home/eulfen/meowrust):

```
===== cargo info blitz-shell =====
blitz-shell
Blitz application shell
version: 0.3.0-beta.7
license: MIT OR Apache-2.0
rust-version: 1.96.0
documentation: https://docs.rs/blitz-shell
repository: https://github.com/dioxuslabs/blitz
crates.io: https://crates.io/crates/blitz-shell/0.3.0-beta.7

===== cargo info anyrender_vello =====
anyrender_vello
Vello backend for anyrender
version: 0.17.0
license: MIT OR Apache-2.0
rust-version: unknown
repository: https://github.com/dioxuslabs/anyrender
crates.io: https://crates.io/crates/anyrender_vello/0.17.0

===== cargo info vello =====
vello #2d #vector-graphics
A GPU compute-centric 2D renderer.
version: 0.12.1
license: Apache-2.0 OR MIT
rust-version: 1.89
crates.io: https://crates.io/crates/vello/0.12.1

===== cargo info wgpu =====
wgpu #graphics
Cross-platform, safe, pure-rust graphics API
version: 31.0.1
license: MIT OR Apache-2.0
rust-version: 1.87.0
crates.io: https://crates.io/crates/wgpu/31.0.1

===== cargo info winit =====
winit #windowing
Cross-platform window creation library.
version: 0.31.0-beta.5
license: Apache-2.0
rust-version: 1.88
crates.io: https://crates.io/crates/winit/0.31.0-beta.5
```

Release date from the crates.io versions API, field `versions[0].created_at`
(`curl -sA 'meowrust-research/0.1' https://crates.io/api/v1/crates/<name> | python3 -c '...versions[0]...'`;
crates.io returns 403 without a User-Agent, so the `-A` is required):

```
blitz-shell       0.3.0-beta.7  | 2026-12-09T14:25:19.470712Z | MIT OR Apache-2.0 | 1.96.0
anyrender_vello   0.17.0        | 2026-12-08T13:31:42.252015Z | MIT OR Apache-2.0 | None
vello             0.12.1        | 2026-12-07T08:04:06.262102Z | Apache-2.0 OR MIT | 1.89
wgpu              31.0.1        | 2026-12-05T00:34:04.820197Z | MIT OR Apache-2.0 | 1.87.0
winit             0.31.0-beta.5 | 2026-12-08T16:08:48.991593Z | Apache-2.0        | 1.88
```
And the resolved wgpu specifically (`https://crates.io/api/v1/crates/wgpu/30.0.2`):
```
30.0.2 | 2026-11-12T18:39:07.662878Z | MIT OR Apache-2.0 | 1.87.0
```

Which is which:

| crate            | `cargo info` prints (newest published) | resolved in the window tree (Q2) | same? |
|------------------|----------------------------------------|----------------------------------|-------|
| blitz-shell      | 0.3.0-beta.7                           | 0.3.0-beta.7                     | yes   |
| anyrender_vello  | 0.17.0                                 | 0.17.0                           | yes   |
| vello            | 0.12.1                                 | 0.12.1                           | yes   |
| wgpu             | 31.0.1                                 | **30.0.2**                       | **no**|
| winit            | 0.31.0-beta.5                          | 0.31.0-beta.5                    | yes   |

The version `cargo info` printed for `blitz-shell` has `rust-version: 1.96.0`; the workspace is on rustc
1.99.0 (F007 item 1), so the MSRV is satisfied. `anyrender_vello` declares no `rust-version`.

## 2. The resolved window tree

Directory `ref/spike-blitz/` (its `Cargo.toml` lines 23-27 declare `window = [dep:blitz-shell,
dep:anyrender_vello]`; `blitz-shell = "0.3.0-beta.7"` with default features on, `anyrender_vello = "0.17.0"`).
Commands run in that directory (its `Cargo.lock`, mtime 2026-12-10 01:12:51, was not rewritten by any of them):

Resolved versions, from `cargo tree --features window -e normal --prefix none --no-dedupe -i <crate>`:

```
blitz-shell      v0.3.0-beta.7
anyrender        v0.16.0
anyrender_vello  v0.17.0
vello            v0.12.1
wgpu             v30.0.2
winit            v0.31.0-beta.5
naga             v30.0.2
```
For context, the rest of the wgpu/vello family also appears once each: `wgpu_context v0.11.0`,
`wgpu-hal/wgpu-core/wgpu-types v30.0.2`, `vello_shaders/vello_encoding v0.12.1`, `kurbo v0.13.1`,
`peniko v0.6.1`.

Package count added by the window feature over the always-on set (unique `name vX` lines, `sort -u`):
```
cargo tree -e normal --prefix none --no-dedupe                                   -> 204
cargo tree --features window -e normal --prefix none --no-dedupe                 -> 298
comm -13 <(default) <(window)                                                    -> 94 added
```
(Reproduces F007 item 7's "+94". For reference the spike's `render` feature resolves 223 unique lines.)
The +94 is measured with blitz-shell's **default** features on, i.e. `default = [accessibility,
file-dialog]` (`ref/blitz/packages/blitz-shell/Cargo.toml` lines 12-17) — so it includes `accesskit`,
`accesskit_xplat` and `rfd`. A `meow-shell` that sets `default-features = false` would resolve fewer.

Distinct `wgpu` versions in the graph (R27 needs exactly one):
```
cargo tree --features window -i wgpu   |  grep -cE '^wgpu '     ->  1
cargo tree --features window -e normal --prefix none --no-dedupe | grep -E '^wgpu ' | sort | uniq -c
  3 wgpu v30.0.2        (the 3 are the three tree branches that reach it — one version)
```
So `cargo tree -i wgpu` matches exactly one `wgpu` version: **30.0.2**. The single version is forced because
both `vello 0.12.1` (`Cargo.toml` line 106: `wgpu = "30.0.0"`) and `anyrender_vello 0.17.0`
(`Cargo.toml`: `wgpu = "30"`) require `^30`, which resolves 30.0.2.

No M0 pin changes: the M0 workspace (`Cargo.toml` lines 9-12, `Cargo.lock`) declares `ureq 3.6.0`,
`html5ever 0.40.1`, `markup5ever_rcdom 0.40.1`, `encoding_rs 0.8.44`. In the window tree `html5ever`
resolves to `0.40.1` and `encoding_rs` to `0.8.44` — identical, one version each, no duplicate. The brief
lists `parley`, `stylo`, `taffy` as "crates the M0 workspace already uses"; that premise is **wrong** —
grep of the workspace `Cargo.lock` finds none of the three (they appear only inside Blitz: `parley 0.14.0`,
`stylo 0.25.0`, `taffy 0.16.1`, each a single version). `ureq` is not in the spike's graph at all.

## 3. Licences

From `cargo info` (above): blitz-shell `MIT OR Apache-2.0`; anyrender_vello `MIT OR Apache-2.0`;
vello `Apache-2.0 OR MIT`; wgpu `MIT OR Apache-2.0`; winit `Apache-2.0`. All permissive; none copyleft.

Copyleft pulled in by the window feature that the render-only path did not have — none. I enumerated every
package's `license` from `cargo metadata` for both graphs and filtered for `MPL|GPL|LGPL|AGPL|CC-BY-SA|
EUPL|CDDL|EPL`:

```
=== copyleft in ADDED (window-only, all target platforms) ===
  r-efi 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later
```
`r-efi` is not in the host (Linux) graph at all — `cargo tree --features window -i r-efi` prints
"nothing to print"; it is a Windows/UEFI-target dep that only `cargo metadata` (all platforms) surfaces, and
it is triple-licensed with LGPL as an option, not an obligation. The MPL-2.0 family the window graph contains
(`stylo 0.25.0`, `cssparser 0.38.0`, `selectors 0.43.0`, `app_units 0.7.8`, `dtoa-short`, `to_shmem`,
`uluru`, ...) is **already in the render-only graph** (stylo is a `blitz-dom` dep), so the window feature adds
no new copyleft. (F003 item 6 is the recorded licence audit for the render path.)

## 4. blitz-shell 0.3.0-beta.7 — the window API, as it actually is

Source of truth: the `ref/blitz` clone, commit `ac3527439a639a3663edc5d456d4c335951811fe` ("Bump version for
0.3.0-beta.7 release", workspace version `0.3.0-beta.7` at `Cargo.toml:36`). Cross-checked against the
published `blitz-shell-0.3.0-beta.7` in the cargo registry cache: same features, same
`create_default_event_loop`, `anyrender = "0.16.0"`.

**Creating a window / choosing a renderer.** The renderer is a value passed to the window config; blitz-shell
is renderer-agnostic and does not depend on any vello crate.

- `blitz_shell::WindowConfig<Rend: anyrender::WindowRenderer>` — `window.rs:57`; constructor
  `WindowConfig::new(doc: Box<dyn Document>, renderer: Rend)` at `window.rs:64` (and `with_attributes` at
  `window.rs:68`). The `doc` is a `blitz_dom::Document` (in practice `blitz_html::HtmlDocument`, built by
  `HtmlDocument::from_html(html: &str, config: DocumentConfig)` — `blitz-html/src/html_document.rs:45`).
- The renderer type T22 passes is `anyrender_vello::VelloWindowRenderer` (the crate's own high-level `blitz`
  crate does exactly this: `ref/blitz/packages/blitz/src/lib.rs:16` `use anyrender_vello::VelloWindowRenderer
  as WindowRenderer;`, then `WindowConfig::new(Box::new(doc) as _, renderer)` at `lib.rs:129`). Construct it
  with `VelloWindowRenderer::new()` or `VelloWindowRenderer::with_options(VelloRendererOptions::default())`
  (`anyrender_vello-0.17.0/src/window_renderer.rs:174,178`). `VelloRendererOptions` (`window_renderer.rs:61`)
  fields: `features: Option<wgpu::Features>`, `limits: Option<wgpu::Limits>`, `base_color: peniko::Color`,
  `antialiasing_method: vello::AaConfig`, `composite_alpha_mode: anyrender::CompositeAlphaMode`,
  `pipeline_cache: Option<wgpu::PipelineCache>`, `desired_maximum_frame_latency: u32`.

**Event-loop entry point / supplying the winit handler.** `blitz_shell::create_default_event_loop() ->
winit::event_loop::EventLoop` (`lib.rs:58`; it sets `ControlFlow::Wait` at `lib.rs:67`). The winit
`ApplicationHandler` is supplied as `Box<dyn ApplicationHandler>` to `winit::event_loop::EventLoop::run_app`
(`winit-0.31.0-beta.5/src/event_loop.rs:278`: `pub fn run_app(self, app: Box<dyn ApplicationHandler>) ->
Result<(), EventLoopError>`). The handler is `blitz_shell::BlitzApplication<Rend: WindowRenderer>`
(`application.rs:22`), built with `BlitzApplication::new(proxy: BlitzShellProxy, event_queue:
std::sync::mpsc::Receiver<BlitzShellEvent>)` (`application.rs:46`); the proxy/receiver pair comes from
`BlitzShellProxy::new(event_loop.create_proxy())` (`event.rs:94`). Add windows with
`application.add_window(window_config)` (`application.rs:64`) and run
`event_loop.run_app(Box::new(application)).unwrap()`.

The canonical minimal recipe, verbatim from the repo's own example `ref/blitz/examples/inner_html.rs:25-33`:
```
let event_loop = create_default_event_loop();
let (proxy, reciever) = BlitzShellProxy::new(event_loop.create_proxy());
let mut application = BlitzApplication::new(proxy, reciever);
let renderer = VelloWindowRenderer::new();
let window = WindowConfig::new(Box::new(doc), renderer);
application.add_window(window);
event_loop.run_app(Box::new(application)).unwrap()
```

**Where anyrender_vello plugs in.** `BlitzApplication<Rend>` is generic over the renderer; `View<Rend>`
(`window.rs:81`) stores it and calls the `anyrender::WindowRenderer` trait (`anyrender-0.16.0/src/lib.rs:120`)
methods: `resume`, `complete_resume`, `suspend`, `is_active`, `is_pending`, `set_size`,
`render<F>(&mut self, draw_fn: F)`. The trait's `resume` returns `()` — there is no error channel.

**The `--frames N` hook (R26).** There is **none** in blitz-shell 0.3.0-beta.7. Frames are produced in two
places, and neither calls back into the embedder:
- the first paint: `View::complete_resume()` → `self.renderer.render(|scene| paint_scene(...))`
  (`window.rs:386-396`), driven by `BlitzShellEvent::ResumeReady` (`event.rs:26`, handled at
  `application.rs:110-118`);
- later paints: `View::redraw()` → `renderer.render(|scene| paint_scene(...))` (`window.rs:429`, render at
  `window.rs:472-482`), driven by `WindowEvent::RedrawRequested` (`window.rs:685-687`).
The event the embedder *can* see is `WindowEvent::RedrawRequested`, in its own `ApplicationHandler::
window_event`. The precedent for counting/acting on it is `ref/blitz/apps/readme/src/readme_application.rs`:
it wraps `BlitzApplication<WindowRenderer>` in its own `ApplicationHandler` (`:24-27`), forwards every
callback (`:134-215`), and inspects events in `window_event` before delegating. T22 should follow that shape
and call `event_loop.exit()` after N frames. `event_loop.exit()` is the exit call blitz-shell itself uses
(`application.rs:107` on `CloseWindow`, `application.rs:238` on `WindowEvent::CloseRequested`); a clean
`exit()` makes `run_app` return `Ok(())` — but note the process exit code is T22's to set, since `run_app`'s
`Result` is what it consumes. **caveat for T22**: the first paint happens inside `complete_resume`, not via
`RedrawRequested`, so a counter that only watches `RedrawRequested` under-counts by one; and `View::redraw`
re-arms `request_redraw()` while a document is animating (`window.rs:487-489`), so the counter must be the
thing that stops the loop, not a target the loop reaches on its own.

**Types T22 needs that blitz-shell does NOT re-export.** blitz-shell re-exports only `winit::event_loop::
{ControlFlow, EventLoop, EventLoopProxy}` and `winit::window::Window` (`lib.rs:47-48`). To write the
wrapper it must depend on `winit` directly (`ApplicationHandler`, `WindowEvent`, `ActiveEventLoop`,
`WindowId`, `EventLoopError`). blitz-shell pins `winit = "=0.31.0-beta.5"` (published Cargo.toml line 125),
so meow-shell must name that exact prerelease too — a bare `winit = "0.31"` will **not** match a prerelease
under cargo's rules.

## 5. No adapter / no compositor (R28) — every path is a panic, and I have the message

There is no error value to inspect: `anyrender::WindowRenderer::resume` returns `()`, and blitz-shell wires it
in without a fallible step. The concrete failure sites:

- **No compositor — event loop.** `blitz_shell::create_default_event_loop()` does
  `EventLoop::builder().build().unwrap()` (`ref/blitz/packages/blitz-shell/src/lib.rs:66`). Empirically
  (probe below), with neither `WAYLAND_DISPLAY` nor `WAYLAND_SOCKET` nor `DISPLAY` set, winit returns
  `Err(EventLoopError::NotSupported(NotSupportedError))` whose message is exactly:
  `neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set.`
  so the `.unwrap()` **panics**. `EventLoopError` is `winit-core-0.31.0-beta.5/src/error.rs:10`
  (`Os(OsError)` at `:16`, `NotSupported(NotSupportedError)` at `:18`).
- **No compositor — window.** `View::init` does `event_loop.create_window(attrs).unwrap()`
  (`ref/blitz/packages/blitz-shell/src/window.rs:170`) — panic if the window cannot be created.
- **No adapter.** In `anyrender_vello-0.17.0/src/window_renderer.rs`, `resume` runs
  `DeviceHandle::new_from_compatible_surface(...).expect("Error creating DeviceHandle")`
  (`:311-318`) — panic when no adapter. The underlying value is `wgpu_context::WgpuContextError`
  (`wgpu_context-0.11.0/src/error.rs:9`), variant `RequestAdapterError(RequestAdapterError)` (`:22`) or
  `NoCompatibleDevice` (`:10`), from `initialize_adapter_from_env_or_default` (`wgpu_context/src/lib.rs:39-41`).
- Other panic sites on the same path: `.create_surface(...).expect("Error creating surface")` (`:279-282`),
  `.expect("Error creating SurfaceRenderer")` (`:383`), `VelloRenderer::new(...).unwrap()` (`:394`),
  `.expect("failed to render to texture")` (`:488`), `device().poll(...).unwrap()` (`:501`).
- Note the one place that is *not* a panic and not an error either: a failed present is swallowed —
  `if render_surface.maybe_blit_and_present().is_err() { self.scene.reset(); return; }` (`:493-496`), and a
  failed `target_texture_view()` skips the frame the same way (`:463-468`). So a lost surface is a silent
  skipped frame, not a returned error.

Implication for R28: "an error naming the cause, exit non-zero, no window" cannot come from the Blitz API — it
must be manufactured by meow-shell (e.g. build the event loop itself and map `EventLoopError` to a message
before ever constructing a `BlitzApplication`, or `catch_unwind` around the renderer's first paint). T22 owns
that decision; I only report that no `Result` exists to propagate.

## 6. Renderer features — the single decision, and the contradiction with R26

`ref/blitz/packages/blitz-shell/Cargo.toml` (identical in the published crate) has **no renderer feature and
no display/GPU feature**:
```
[features]
default = ["accessibility", "file-dialog"]
accessibility = ["dep:accesskit", "dep:accesskit_xplat", "blitz-dom/accessibility"]
tracing = ["dep:tracing", "blitz-dom/tracing"]
file-dialog = ["dep:rfd"]
data-uri = ["dep:data-url"]
devtools = ["dep:blitz-vibey-cdp-server", "dep:webbrowser"]
embedded-devtools-frontend = ["devtools", "blitz-vibey-cdp-server/embedded-frontend"]
custom-widget = ["blitz-dom/custom-widget"]
```
The renderer is selected **by the concrete type the app passes to `WindowConfig`**, not by a blitz-shell
feature. The window renderers available in the repo (versions from the repo's own workspace pins,
`ref/blitz/Cargo.toml:122-127`, and crates.io):

| renderer type | crate (version) | backend | needs display | needs GPU |
|---|---|---|---|---|
| `VelloWindowRenderer` | `anyrender_vello` (0.17.0) | vello on wgpu | yes | yes |
| `VelloGpuWindowRenderer` | `anyrender_vello_gpu` (0.13.0) | vello on wgpu | yes | yes |
| `VelloGpuWebGlWindowRenderer` | `anyrender_vello_gpu` (0.13.0) | WebGL2, wasm32 only | yes (browser) | no |
| `VelloCpuWindowRenderer` | `anyrender_vello_cpu` (0.20.0) | CPU (pixels / softbuffer) | yes | no |
| `VelloCpuImageRenderer` / `VelloImageRenderer` | `anyrender_vello_cpu` (0.20.0) / `anyrender_vello` | offscreen image | no | no |

The CPU window renderer is a **different crate** whose renderer is chosen by *its* feature
(`pixels_window_renderer` vs `softbuffer_window_renderer` — see `ref/blitz/apps/readme/Cargo.toml:21-22`), not
by a blitz-shell feature.

**Contradiction with R26, flagged.** `ref/blitz/CONTRIBUTING.md:20` says: "Headless machines: the default GPU
renderer has no adapter. Prefer rendering to an image ...; for a window use the softbuffer CPU renderer
(`--no-default-features --features cpu-softbuffer`; the `cpu` just recipes use `cpu-pixels`, which still
requires wgpu)." Two problems for T22: (a) `--features cpu-softbuffer` is an **app-level** feature of
`apps/browser` / `apps/readme` (`ref/blitz/apps/browser/Cargo.toml:26`), not a blitz-shell feature — it does
not exist on `blitz-shell`; (b) R26 requires "a vello/wgpu renderer", and R27 pins `wgpu`, so the CPU
renderer is not the one R26 asks for. Resolution: on a machine with **no** adapter, `anyrender_vello::
VelloWindowRenderer` panics (Q5) and the only way to open a window there is the CPU crate — which contradicts
R26/R27. On **this** laptop an adapter exists without a display (Q7), so the wgpu/vello renderer is expected
to work under a compositor; T23's run is what proves it. If it does not, R26 and the CPU route must be
reconciled by the Orchestrator, not silently swapped. Whether a headless run works with the wgpu/vello
renderer: **expected yes on this laptop, not yet proven** (needs the T23 run).

## 7. Can this laptop supply an adapter with no display?

Environment facts (all commands run in this shell, no display present — `XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`
and `DISPLAY` are all empty):

- `ls -l /dev/dri` → `card0` (226,0) and `renderD128` (226,128); `by-path` dir. DRM render node present.
- `/usr/share/vulkan/icd.d/` holds `intel_icd.json` (`libvulkan_intel.so`, api 1.4.305), `intel_hasvk_icd.json`,
  `lvp_icd.json` (lavapipe/llvmpipe **software** Vulkan, api 1.4.305), plus nouveau/radeon/virtio/gfxstream.
- `/usr/share/glvnd/egl_vendor.d/50_mesa.json` → `libEGL_mesa.so.0`.
- `command -v vulkaninfo` → `/usr/bin/vulkaninfo`; `eglinfo` → `/usr/bin/eglinfo`; `weston` → `/usr/bin/weston`.
- `vulkaninfo --summary` ("'DISPLAY' environment variable not set... skipping surface info") enumerates:
  `GPU0 ... Intel(R) Iris(R) Xe Graphics (TGL GT2)`, `deviceType INTEGRATED_GPU`, Mesa 25.0.7; and
  `GPU1 ... llvmpipe (LLVM 19.1.7, 256 bits)`, `deviceType CPU`. Instance extensions include
  `VK_KHR_wayland_surface` and `VK_EXT_headless_surface`.

Decided empirically: a wgpu Vulkan **adapter is reachable with no display**. I built a scratch probe
(`ref/t27-probe/`, gitignored, `winit = "=0.31.0-beta.5"`, `wgpu = "30.0.2"`) and ran it with no display set:
```
$ ./target/debug/t27-probe
eventloop: Err(NotSupported(NotSupportedError { reason: "neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set." })) | display="Operation is not supported: neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set."
adapter: Ok(name="Intel(R) Iris(R) Xe Graphics (TGL GT2)" backend=Vulkan type=IntegratedGpu device=0x9a49)
run exit=0
```
So instance creation + `request_adapter` succeed on the Intel GPU with `InstanceDescriptor::
new_without_display_handle()` and `RequestAdapterOptions::default()`.

**Not decided here:** whether a full window opens under `weston --backend=headless-backend.so`. That needs
(1) `EventLoop::builder().build()` with `WAYLAND_DISPLAY` pointing at the headless compositor — the probe
shows the no-display branch fails only for the *missing* socket, so a present socket should build; and (2)
`wgpu_context.create_surface(wl_surface)` + `request_adapter(Some(&surface))` on that compositor, which I did
not run. The presence of `VK_KHR_wayland_surface` is necessary but not sufficient. **T23 runs it.**

## 8. `--frames` and the exit code

Nothing in blitz-shell 0.3.0-beta.7 makes a bounded run *hard* on its own, but nothing supports it either:
- the loop runs until `event_loop.exit()` (called at `application.rs:107` and `:238`); control flow is
  `ControlFlow::Wait` (`lib.rs:67`) with `WaitUntil` re-armed only when a document has a wakeup deadline
  (`application.rs:287-288`). No refusal to stop.
- there is **no** required first-paint callback and no "frame presented" event; the nearest observable is
  `WindowEvent::RedrawRequested` (Q4). The first paint is inside `complete_resume` (`window.rs:386-396`), so it
  is not a `RedrawRequested`.
- an animating document re-arms `request_redraw()` every frame (`window.rs:487-489`), so the loop will not go
  idle by itself for such a page — the `--frames` counter must be what stops it.
- `View`'s `Drop` calls `self.renderer.suspend()` with a comment that dropping the GPU surface after the
  event loop has shut down segfaults on Wayland (`window.rs:144-153`); the normal `BlitzApplication` teardown
  (drop the window before `event_loop.exit()`) already observes this. A wrapper must let `BlitzApplication`
  drop its `View` before the loop ends.
- a compositor going away mid-run: I found no handling for it in blitz-shell or anyrender_vello; a failed
  present is silently skipped (`window_renderer.rs:493-496`). What winit's Wayland backend does when the
  socket dies is **not verified** (see below).

The 8 probe/environment probes and every command above were run in this session; `git status --short` in
/home/eulfen/meowrust prints nothing after all work (the tracked tree is untouched; all scratch is under
`ref/`, which is gitignored).

## Exact lines T22 will need

Workspace `Cargo.toml` `[workspace.dependencies]` (R27 — pin the **resolved** numbers; note the `=`
prerelease pins, a bare `"0.3"`/`"0.31"` will not match a prerelease):
```
blitz-dom         = "=0.3.0-beta.7"
blitz-html        = "=0.3.0-beta.7"
blitz-shell       = "=0.3.0-beta.7"
anyrender_vello   = "0.17.0"          # pulls and re-exports wgpu 30.0.2 (anyrender_vello::wgpu)
winit             = "=0.31.0-beta.5"  # must match blitz-shell's exact pin, to write the ApplicationHandler wrapper
# no `wgpu = ...` line — R27: anyrender_vello re-exports it (anyrender_vello/src/lib.rs:14 `pub use wgpu;`);
#                             vello 0.12.1 also re-exports it under its `wgpu` feature (vello/src/lib.rs:145)
```
`anyrender_vello` is required, not optional: it is the crate that carries `VelloWindowRenderer`. The
`blitz-shell` default features (`accessibility`, `file-dialog`) are optional; `--no-default-features` resolves
fewer crates if T22 does not want accesskit/rfd.

OPEN QUESTIONS:
- Does a real window open and present under `weston --backend=headless-backend.so`? Adapter reachability is
  proven (Q7) but surface creation + present on the headless compositor is not. Settled by T23.
- Does `wgpu_context`'s `WgpuContext` (used inside `VelloWindowRenderer`) construct its `Instance` with a
  display handle or without one, and does that change the headless result? I probed
  `new_without_display_handle()`; I did not read `wgpu_context::WGPUContext`'s construction path.
- `anyrender_vello::VelloWindowRenderer` (0.17.0) vs `anyrender_vello_gpu::VelloGpuWindowRenderer` (0.13.0):
  both are vello-on-wgpu window renderers; the repo's `apps/readme` now defaults to the `_gpu` one
  (`ref/blitz/apps/readme/Cargo.toml:10` `default = ["vello-gpu", ...]`) while the high-level `blitz` crate
  still uses `anyrender_vello::VelloWindowRenderer`. The brief and F007 name `anyrender_vello`, so that is what
  I grounded; whether T22 should prefer `anyrender_vello_gpu` is the Orchestrator's call. Settled by reading
  the anyrender release notes / diffing the two crates.
- What does winit's Wayland backend do, and what does the process do, when the compositor disappears mid-run?
  Not probed. Settled by a run that kills weston under a live meow-shell.

REQUIREMENT CANDIDATES:
- "`meow-shell`'s workspace `Cargo.toml` names `blitz-shell = \"=0.3.0-beta.7\"`, `anyrender_vello = \"0.17.0\"`
  and `winit = \"=0.31.0-beta.5\"`, and contains no `wgpu` dependency line."
- "`cargo tree -i wgpu` in the meow-shell tree lists exactly one `wgpu` version, and its number is 30.0.2."
- "`meow-shell --frames N <target>` renders and exits 0 without an interactive session when the event loop
  builds (exit 0, not 101), and the frame counter is decremented on a callback the embedder controls, not on
  an event blitz-shell emits (blitz-shell 0.3.0-beta.7 emits none)."
- "With `WAYLAND_DISPLAY` and `DISPLAY` unset, `meow-shell <target>` exits non-zero with a stderr line naming
  the cause and opens no window (the cause string winit produces is `neither WAYLAND_DISPLAY nor
  WAYLAND_SOCKET nor DISPLAY is set.`); the process does not exit 0."
- "With no usable wgpu adapter, `meow-shell <target>` exits non-zero with a stderr line naming the cause and
  opens no window; the process does not exit 0 and does not rely on interpreting a panic as the contract."
- "`meow-shell` builds against `blitz-shell 0.3.0-beta.7` with only the renderers reachable from
  `anyrender_vello 0.17.0`, and its resolved `winit` is 0.31.0-beta.5 — identical to the version in
  `blitz-shell 0.3.0-beta.7`'s own pin, so no two winit versions are in the graph."

NOT VERIFIED:
- The window path was not built or run end to end; no frame was ever presented. Everything in Q4/Q5/Q6 comes
  from reading `ref/blitz` source and the cargo registry copies of `blitz-shell 0.3.0-beta.7`,
  `anyrender_vello 0.17.0` and `wgpu_context 0.11.0`, plus the two probe lines in Q7.
- That `anyrender_vello::VelloWindowRenderer` compiles and links on this machine at these versions (its
  crate deps resolve; I did not build it).
- The assumed `blitz-dom`/`blitz-html` versions in the spike are `=0.3.0-beta.7` per the published
  `blitz-shell` pins (`blitz-dom`, `blitz-paint`, `blitz-traits` at `=0.3.0-beta.7`), but I did not build the
  window feature, only resolve it.
- The claim that `weston --backend=headless-backend.so` yields a usable `VK_KHR_wayland_surface` surface:
  the extension is advertised by the Intel ICD (Q7), but no surface was created on the headless compositor.
- The exact winit/adapter behaviour under a *present* but broken compositor socket (Q8 last bullet).
- `anyrender_vello_gpu`'s contents: not downloaded; its version (0.13.0, 2026-12-08) is from the crates.io
  API only, and I did not read its API.
