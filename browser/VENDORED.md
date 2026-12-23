# The browser on Servo

Decided in `docs/DECISIONS.md`, "Servo becomes the engine". This folder is a Cargo workspace of its own:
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

## vendor/

- `servo-layout` 0.9.0 from crates.io (MPL-2.0; its commit is "servo-layout 0.9.0 as it is on crates.io"). Changed:
  `mask-image` with a picture (D600): `display_list/mask.rs`, all ours, its call in `display_list/mod.rs`, `layout_layer` cut in
  two in `display_list/background.rs`, `style_ext.rs`, and the switch in `layout_impl.rs`. Upstream has no masks (issue
  41579). Also HTML inside a drawing (D601): `formatting_contexts.rs`, `style_ext.rs`, `stylesheets/servo.css`,
  `display_list/paint_traversal.rs`; the script's side is in `dom/svg` of `servo-script`. Upstream has none of it (issue 50653).
  Test: `tests/controls.rs`.
  Also where a part of a text stands (D604): `query.rs`, `layout_impl.rs`, and `advances_of` in `fragment_tree/fragment.rs`, which
  was a part of `display_list/mod.rs`. And `innerText` gives list items, flex and grid boxes their own line (D607, `query.rs`).
- `servo-layout-api` 0.9.0 from crates.io (MPL-2.0; its commit is "servo-layout-api 0.9.0 as it is on crates.io"). Changed: one
  question more, `query_text_boxes` (D604). It is asked in `dom/range/range.rs` and `dom/window/window.rs` of `servo-script`.
  Test: `tests/controls.rs`.
- `webrender` 0.70.1 from crates.io (MPL-2.0; its commit is "webrender 0.70.1 as it is on crates.io"). Changed: four lines in
  `res/ps_quad_textured.glsl`, so a mask counts by how opaque it is and not by its red (D600).
- `servo-constellation` 0.9.0 from crates.io (MPL-2.0). Changed, marked `meowrust`: an address opens although the tab still waits for
  another site (D584), and the steps a page made within itself do not pass to another site's page (D609, also in
  `session_history.rs`). Upstream has both faults. Test: `tests/engine.rs`.
- `servo-media-gstreamer` 0.9.0 from crates.io (MPL-2.0; its commit is "servo-media-gstreamer 0.9.0 as it is on
  crates.io"). Changed: a page's mute and volume are set on a `volume` element of the player, not on the player's own
  properties. Those belong to the sound server, which remembers them for the whole program, and upstream never sets a
  value it takes for the default: after one muted video every later one was silent. Check: `sound.py` in the
  orchestrator's lab, since it needs a sound server.
  Also `media_source.rs`, all ours: what a page hands over with `MediaSource` is cut into frames here and given to the player
  by time (D593). And a video stays at its end: `GstPlay` goes back to the first picture when it is paused there, and pages
  do that. The player tells its time every 40 ms, not every 500 (D596). A jump ends, also
  in Ogg and when the video is taken away, and the length is known from the start (D597); jumps in MP4 in pieces, whose kept file has no name (D599). Test: `tests/media_source.rs`.
- `servo-media-player` 0.9.0 from crates.io (MPL-2.0; its commit is "servo-media-player 0.9.0 as it is on crates.io").
  Changed: `source_buffer.rs` and three methods of `Player`, the calls between a page's `MediaSource` and the player.
- `servo-net` 0.9.0 from crates.io (MPL-2.0; its commit is "servo-net 0.9.0 as it is on crates.io"). Changed, each place
  marked `meowrust:`: a body that breaks off is an error and is not kept. Upstream takes what arrived for the whole file:
  half a script ran, `onload` fired, `fetch()` gave the half, and it could come back from the cache. A body without a
  length on HTTP/1 still ends with its connection. A page that breaks off still shows what arrived. Test:
  `a_script_that_breaks_off_does_not_run_and_is_not_kept`.
  Also changed there: the cookies and the list of HTTPS-only sites are written every 5 seconds when they changed, not only
  when the browser closes in good order; cookies without a date and the passwords of a server's own login box are not
  written at all. Test: `a_login_outlives_a_kill_and_a_session_does_not`.
  A load that is stopped ends at once, and whoever waited for the same file asks for it again (D602): `CancellationListener` in
  `fetch/methods.rs`, `http_loader.rs`, `http_cache.rs`. Test: `tests/stopped_loads.rs`.
  And `download.rs`, with its two calls in `http_loader.rs`: an answer that is a file goes to the browser, which saves it. Test:
  `tests/downloads.rs`.
  Download links use the same file: their marked request, and what does not come over HTTP (`blob:`, `data:`), in
  `fetch/methods.rs`.
  And `image_cache.rs`: the picture of an inline SVG goes with the last one that shows it, and whoever waits for it is told
  (`let_go_of_drawing`). Tests: `an_icon_that_changes_...` in `tests/headless.rs`.
  And `filemanager_thread.rs`: a piece of a file (`blob.slice()`) is read and loaded as that piece, with its own permission and
  ranges (`get_bytes_of`, D594). Upstream has the same faults. Test: `tests/uploads.rs`.
- `servo-script` and `servo-script-bindings` 0.9.0 from crates.io (MPL-2.0; each has a commit "... 0.9.0 as it is on
  crates.io"). Changed, marked `meowrust`: `a.download` and `area.download` exist, and a click on such a link makes a file
  instead of opening it (`dom/html/links/download.rs`). Test: `tests/downloads.rs`. A build of `servo-script` takes about
  160 seconds, so change it seldom and all at once.
  Also changed there: a file input shows the name of its file and says when the choice was cancelled
  (`dom/html/form_controls/htmlinputelement.rs`), and plain text with a `charset` is a page (`dom/servoparser/mod.rs`). Tests:
  `tests/uploads.rs`, `tests/downloads.rs`.
  Also: a `<select>` menu stays open at the first click and opens by key (`dom/html/form_controls/htmlselectelement.rs`), paste,
  cut and "select all" in editable boxes (`dom/document/editing.rs`), what is typed in the events a page gets
  (D606, `dom/execcommand/execcommands.rs`, `dom/event/inputevent.rs`), the lines of copied text (D607, `dom/selection.rs`,
  `dom/element/element.rs`) and the size of text typed over other text (`dom/execcommand/contenteditable/range.rs`), pages write the clipboard only after a click and never
  read it (`dom/clipboard/clipboard.rs`), an event stream that breaks off connects again (`dom/eventsource.rs`), undo in text
  fields (D603, `dom/html/form_controls/text_input.rs` and `text_control.rs`, `dom/document/editing.rs`),
  arrow keys, Home and End in editable boxes (D608, `dom/document/cursor.rs`, called from `editing.rs` beside it),
  undo and redo there (D610, `dom/execcommand/undo.rs`, told of changes by `dom/mutationobserver/mutationobserver.rs`) and the
  cursor after Enter (`dom/execcommand/commands/insertparagraph.rs`). Tests:
  `tests/controls.rs`, `tests/headless.rs`.
  Also: the Cache API, in the page's memory (`dom/serviceworker/cache.rs`, `cachestorage.rs`, their files in
  `servo-script-bindings/webidls`, and `codegen/codegen.py` for a method named `match`); inline SVG with `xmlns` or with a later
  change, and with the page's colours (the same two files, and the list `drawings` in `dom/window/window.rs`; after servo PR
  50891), and parts of other drawings are brought in once each and drawn only where they are used
  (`dom/svg/svgsvgelement.rs`, `svgelement.rs`); WebAssembly modules that never arrive end with their page
  (`runtime/script_runtime.rs`). Tests: the same two files.
  Also: a file as the body of a request (`fetch/body.rs`) and pieces of blobs, the page's side of D594; such a file is sent again after a redirect (D598; `http_loader.rs` in `servo-net` ends the request when nobody sends it)
  (`dom/globalscope/globalscope.rs`, `dom/file/blob.rs`). Upstream has the same faults. Test: `tests/uploads.rs`.
  Also: `MediaSource`, `SourceBuffer` and `SourceBufferList` (`dom/media/mediasource.rs`, `sourcebuffer.rs`,
  `sourcebufferlist.rs`, their files in `servo-script-bindings/webidls`), after servo PR 47269, with the calls in
  `dom/html/embedded_content/htmlmediaelement.rs`, `dom/url/url.rs`, `dom/globalscope/globalscope.rs` and `dom/timeranges.rs`. In
  `htmlmediaelement.rs` two faults of upstream as well: `play()` on a video that plays paused it, and `waiting` was only sent
  after an error. Test: `tests/media_source.rs`.
