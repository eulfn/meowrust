# F007: Blitz spike — build cost, parse/layout timing, headless render

Source: T19 Developer result, copied by the Orchestrator on 2026-12-10 from
`.team/out/19-developer-blitz-spike.md` (verbatim; its `STATUS: done` line is dropped). The spike itself, its raw
cargo logs and the PNGs live in `ref/spike-blitz/` (gitignored). Every headline number below was re-checked by the
Orchestrator (build check, PNG dimensions and hashes, and the rendered image itself).

SUMMARY:
Blitz 0.3.0-beta.7 (blitz-dom/-html/-traits + blitz-paint + anyrender_vello_cpu) builds and renders
headlessly on this laptop: cold debug build 62.3 s / 3.62 GiB sampled peak / 215 crates / 1.9 G target,
cold release+render 112.6 s / 3.81 GiB / 234 crates / 778 M target. On bench/pages/large.html Blitz parses
in 56.3-69.1 ms (1.31x M0's whole 42.9 ms dump) but style+layout adds 5.17-5.30 s, 121.7x M0's dump, at
8.15x the peak RSS (171.6 vs 21.1 MiB). The required PNG render works: bench/pages/medium.html ->
ref/spike-blitz/out/medium.png, 2400x8000, 369077 bytes, identical sha256 over three runs, 27-30 ms to
rasterise; the wgpu window path was skipped (94 extra crates, no display in this shell).

FILES CHANGED:
ref/spike-blitz/Cargo.toml      spike crate (own empty [workspace]); deps + features render/window. Gitignored.
ref/spike-blitz/src/main.rs     `bench` (from_html + resolve_at_time_origin + VmHWM) and `shot` (render_to_buffer + paint_scene + png).
ref/spike-blitz/measure.py      build wrapper: wall seconds, 50 ms-sampled process-tree RSS, count of `Compiling` lines.
ref/spike-blitz/README.md       spike write-up: setup, numbers, VALIDATED verdict.
ref/spike-blitz/out/medium*.png three identical renders of bench/pages/medium.html (369077 bytes each).
ref/spike-blitz/build-cold-default.log, build-cold-release-render.log   raw cargo output of the two cold builds.
ref/spike-blitz/target/         build artifacts, 2.6 G (debug 1.9 G + release 778 M); under ref/, gitignored.
(No tracked file was touched: `git status --short` prints nothing after all work.)

VERIFIED:
1. Environment: `rustc --version` -> rustc 1.99.0 (b940084d7 2026-09-28), `cargo --version` -> cargo 1.99.0
   (5f94df478 2026-08-27), exit 0. `nproc` -> 8, `free -h` total 15Gi. `lspci | grep -i vga` ->
   "Intel Corporation TigerLake-LP GT2 [Iris Xe Graphics] (rev 01)"; `ls /dev/dri/` -> card0 + renderD128;
   /usr/share/vulkan/icd.d/intel_icd.json present. `echo XDG_SESSION_TYPE=$XDG_SESSION_TYPE
   WAYLAND_DISPLAY=$WAYLAND_DISPLAY DISPLAY=$DISPLAY` -> all three empty (no display in this CLI session).
2. Cold build #1 (debug, parse+layout deps only), exit 0, from `rm -rf target`:
   `CARGO_TARGET_DIR=/home/eulfen/meowrust/ref/spike-blitz/target python3 measure.py cold-default cargo build --manifest-path Cargo.toml`
   -> {"exit": 0, "wall_s": 62.3, "peak_rss_mib": 3623.5, "crates_compiled": 215, "first_error": null};
   log ends "Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 02s".
   Exact dependency lines used (Cargo.toml): blitz-dom = "0.3.0-beta.7", blitz-html = "0.3.0-beta.7",
   blitz-traits = "0.3.0-beta.7". No version pin or feature flag was needed to make it build; the only
   non-default thing in the manifest is the empty `[workspace]` table. `du -sh target` -> 1.9G
   (target/debug/deps 1.7G, target/debug/spike-blitz 363093736 B).
3. Cold build #2 (release + render), exit 0, again from `rm -rf target`:
   `... python3 measure.py cold-release-render cargo build --release --features render --manifest-path Cargo.toml`
   -> {"exit": 0, "wall_s": 112.6, "peak_rss_mib": 3813.0, "crates_compiled": 234, "first_error": null};
   log ends "Finished `release` profile [optimized] target(s) in 1m 52s"; 237 `Compiling` lines, 234 unique
   crates. `du -sh target/release` -> 778M, `du -sh target` (after both builds) -> 2.6G.
   Method note: measure.py samples the whole process tree's summed RSS every 50 ms, so 3.62/3.81 GiB are
   lower bounds on the true peak; summed RSS also double-counts pages shared between rustc processes.
4. Parse+layout, `target/release/spike-blitz bench bench/pages/large.html 3`, run three times (9 samples),
   exit 0 each. page bytes=1049185 viewport=1200x800, layout_height=356497.0 px. Every run:
   parse_ms 68.80 59.55 56.39 | 67.03 56.32 56.74 | 69.06 57.58 56.43
   layout_ms 5299.73 5222.97 5182.89 | 5218.85 5166.19 5200.84 | 5274.60 5204.33 5234.46
   total_ms 5368.53 5282.52 5239.27 | 5285.88 5222.51 5257.58 | 5343.67 5261.91 5290.89
   peak_kib (VmHWM, per process) 175744 / 176008 / 175864.
   Same-session M0 comparison: `cargo build -q --release -p meow-cli` then 5x
   `target/release/meow dump bench/pages/large.html` -> runs_ms [42.90 43.85 43.62 43.57 44.07],
   min_wall_ms=42.90, peak_kib=21576. So the brief's "47-57 ms / ~23 MB" is confirmed as the right order of
   magnitude (measured 42.9-44.1 ms, 21.1 MiB today); scripts/bench.sh's stored `parse/large wall_ms=105.99
   peak_kib=23796` (bench/baseline.json, PROGRESS.md) was a loaded-machine run. VERDICT: Blitz is SLOWER.
   Its parse alone (best 56.32 ms vs 42.90 ms) is 1.31x M0's entire dump; parse+style+layout (best
   5222.51 ms) is 121.7x, and style+layout alone is 5166 ms. Peak RSS 175744 KiB vs 21576 KiB = 8.15x.
   Unlike-for-unlike caveat, stated plainly: M0's number is html5ever parse + tree print and does no CSS,
   no layout and no text shaping; Blitz's parse builds a style/layout-capable DOM, and the 5.2 s is the
   real new work. Both numbers are the same machine, same fixture, same hour.
5. `medium.html` (102663 B), release: parse 23.86/21.45/21.68 ms, layout 521.67/511.24/510.36 ms,
   peak_kib 32244, layout_height 35183 px.
6. Headless render (required deliverable), exit 0:
   `target/release/spike-blitz shot bench/pages/medium.html ref/spike-blitz/out/medium.png`
   -> buffer_bytes=76800000 render=2400x8000 scale=2 resolve_ms=544.40 render_ms=30.40 png_ms=165.79
      png_bytes=369077 peak_kib=110704
   twice more -> render_ms 27.07 / 27.52, png_ms 167.96 / 164.53, png_bytes 369077 both.
   `file ref/spike-blitz/out/medium.png` -> "PNG image data, 2400 x 8000, 8-bit/color RGBA, non-interlaced".
   sha256sum of the three PNGs identical: f811dc50c050050f19e27a7979556ecc28a3651a62ca630459a225faf1a2a610.
   Not blank: PIL says 145 distinct colours over a 240x800 downsample with 96.5% pure white; I loaded the
   top-left 1600x1200 crop with vision and read real page content ("meowrust bench: medium", "Entry 0/1/2",
   the filler paragraph, the cell/value tables).
   Bad input: `shot bench/pages/nope.html ...` -> panic "read page: Os { code: 2, kind: NotFound ... }",
   exit 101; no args -> usage on stderr, exit 2.
7. Window path (optional): NOT built. `cargo tree -e normal --prefix none --no-dedupe --features window`
   gives 298 unique name+version lines vs 204 for the default graph = +94 crates (wgpu 30.0.2, naga 30.0.2,
   vello 0.12.1, winit 0.31.0-beta.5), on top of the 234 the render build already compiles, and this shell
   has no WAYLAND_DISPLAY/DISPLAY. Skipped per the task's "if it adds a large amount to the build, say so
   and skip it". For reference, the render feature's resolution is 223 lines.
8. Check command: `cargo build --manifest-path ref/spike-blitz/Cargo.toml` from /home/eulfen/meowrust with
   CARGO_TARGET_DIR unset -> exit 0, "Finished `dev` profile [unoptimized + debuginfo] target(s) in 57.14s",
   215 crates compiled. `git status --short` -> no output (no tracked file changed).

NOT VERIFIED:
- The window/wgpu path: never built or run, so "does it build" is unanswered by measurement; only its
  dependency count is measured. On this laptop a real window also needs a display and an adapter, neither
  of which was exercised.
- Peak RSS for the builds is sampled every 50 ms and summed across the process tree, so it is a lower
  bound, not the kernel high-water mark (VmHWM is only available in-process; the spike's own numbers in
  item 4/6 are exact VmHWM).
- Whether the same numbers hold on rustc 1.96.0 (Blitz's declared MSRV); everything here ran on 1.99.0.
- No licence or `cargo deny` audit was run (F003 item 6 covers that; out of scope for T19).
- Network-fetching paths in Blitz (net provider, assets) were not touched: the fixture pages have no
  external resources and no net provider was configured.

BLOCKERS:
- None for T19. For the Architect: the spike answers R25's build/RSS/parse+layout/screenshot questions, but
  it does not say whether 5.2 s of style+layout on a 1 MiB page is acceptable for the M1 decision, and my
  document's R25 text is truncated at "parse+layout wall time on" — the Orchestrator should copy the full
  requirement into F007 if more was intended.
