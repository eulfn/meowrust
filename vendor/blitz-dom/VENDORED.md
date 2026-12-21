# Vendored blitz-dom

- Origin: crates.io `blitz-dom` 0.3.0-beta.7 (https://github.com/DioxusLabs/blitz, `blitz-dom/`), source
  copied from the registry tarball on 2026-12-16; `.cargo-ok` and `.cargo_vcs_info.json` dropped.
  LICENSE-APACHE and LICENSE-MIT are unchanged.
- Used through `[patch.crates-io] blitz-dom = { path = "vendor/blitz-dom" }` in the root `Cargo.toml`.
- Why: `handle_click`'s label arm hands a label's click to the input the label is bound to, and the walk
  from that input goes up to a label and hands the click over again — `handle_click` calls itself with a
  new target each time, and a page can make that cycle never end. Two shapes took the browser down from
  one click: a label wrapping its own control (`<label><input type=submit></label>`, or `<label>x
  <input type=range></label>`, whose control has no arm that `break`s its walk) handed the click back to
  the same input, and two labels bound to each other's control (`<label for=b>A <input id=a
  type=range></label><label for=a>B <input id=b type=range></label>`) hopped a → b → a → b … until the
  stack ran out. The HTML rules are that a label does nothing when the activation target is its labeled
  control or inside it, and that a label ignores the synthetic click a label itself sent; with both,
  one click crosses at most one label and the walk continues above it instead of recursing.
- The change, in `handle_click` (`src/events/pointer.rs`): the body became `handle_click_inner(doc,
  target, event, timestamp, from_label)`, with `handle_click` a wrapper passing `from_label = false`.
  The `label` arm skips the hop when `from_label` is set and recurses with `from_label = true`, and it
  also skips the hop when the bound input is the click's target or an ancestor of it. Plus
  `use crate::traversal::AncestorTraverser;` in that file's `use crate::{…}` list.

```diff
@@ -20,6 +20,7 @@
     BaseDocument,
     node::{ScrollbarRef, SpecialElementData},
     scrolling::{FlingState, ScrollAnimationState},
+    traversal::AncestorTraverser,
 };

@@ -616,6 +617,19 @@
     event: &BlitzPointerEvent,
     timestamp: Timestamp,
 ) {
+    handle_click_inner(doc, target, event, timestamp, false);
+}
+
+/// [`handle_click`] for the click a label's arm sends its bound control. `from_label` marks it: a
+/// label ignores that one, so a click crosses at most one label — two labels bound to each other's
+/// control used to hop back and forth until the stack ran out.
+fn handle_click_inner(
+    doc: &mut BaseDocument,
+    target: NodeId,
+    event: &BlitzPointerEvent,
+    timestamp: Timestamp,
+    from_label: bool,
+) {
     let double_click_event = event.clone();

@@ -705,8 +719,21 @@
                 }
                 // Clicking labels triggers click, and possibly input event, of associated input
                 local_name!("label") => {
-                    if let Some(target_node_id) =
-                        doc.label_bound_input_element(node_id).map(|n| n.id)
+                    if !from_label
+                        // A label ignores the synthetic click a label sent it, so one click crosses
+                        // at most one label: two labels bound to each other's control used to hop
+                        // back and forth until the stack ran out. The guard below is the same rule
+                        // from the first walk -- a label does nothing when the activation target is
+                        // its labeled control or inside it (HTML: "run synthetic click activation
+                        // steps"), so `<label><input type=submit></label>` hands the click back to
+                        // itself no longer. Fall through to the parent walk instead.
+                        && let Some(target_node_id) =
+                            doc.label_bound_input_element(node_id).map(|n| n.id)
+                        && target_node_id != target
+                        && !std::iter::once(target)
+                            .chain(AncestorTraverser::new(doc, target))
+                            .skip(1)
+                            .any(|id| id == target_node_id)
                     {
                         // Apply default click event action for target node
                         let target_node = doc.get_node_mut(target_node_id).unwrap();
@@ -714,7 +741,7 @@
                             .element_data()
                             .is_some_and(|el| el.has_attr(local_name!("disabled")));
                         let syn_event = target_node.synthetic_click_event_data(event.mods);
-                        handle_click(doc, target_node_id, &syn_event, timestamp);
+                        handle_click_inner(doc, target_node_id, &syn_event, timestamp, true);
                         if !disabled {
                             doc.set_focus_to_at(target_node_id, timestamp);
                         }
```

## Second change: moving many children is linear (`src/mutator.rs`)

- Why: `add_children_to_parent` took each moved child out of its old parent with `index_of_child`
  and `children.retain`, one scan of the old parent's list per child. blitz-html's
  `parse_inner_html_into_mutator` ends by moving the whole fragment from its temporary root to the
  element, so one `innerHTML` of n siblings cost n²: 8 000 `<b></b>` took over a second in a debug build.
- The change: the detach loop now only takes each child's parent link and records
  `(old parent, child, was in document)`; the new `detach_from_old_parents` groups those by old
  parent and takes each group out of its parent's list in one pass, recording where each child stood
  once the leaving children before it had gone. The restyle for the removals is asked once at the
  lowest and once at the highest of those indexes, which covers every later sibling and both edge
  children that one call per child hinted. Devtools records and `maybe_record_node` are kept.
- Verify: `crates/meow-shell/tests/inner_html_scale.rs`.

## Third change: image requests are marked as images (`src/net.rs`, `src/document.rs`, `src/layout/damage.rs`)

- Why: the requests an `<img>` and a CSS image make went out with no `Accept`, the same as a font's or
  an iframe's, so the net provider could only guess which were images from the URL. A `data:` URL that
  named some other media type, `data:text/plain,…` say, was never judged by the page's `img-src`.
- The change: a new `net::image_request` sets `Accept: image/*,*/*;q=0.8` (the value meowrust's provider
  already sent for an image-looking URL, so a server sees no change for those), and the two image
  fetches, `load_image` in `document.rs` and the CSS image fetch in `layout/damage.rs`, wrap their request
  in it, as a linked stylesheet's request is wrapped in `stylesheet_request`.
- Verify: `crates/meow-shell/tests/image_request_kind.rs`.

## Fourth change: a removed node's flush recordings go with it (`src/mutator.rs`)

- Why: the mutator records `<title>` in `title_node`, `<style>` in `style_nodes` and
  `button/input/select/textarea/fieldset/object/output` in `form_nodes` while nodes enter the tree, and
  `flush()` consumes those recordings when the mutator drops. A cut `innerHTML` parse drops its half-built
  fragment inside the same mutator, and `process_removed_subtree` left the recordings behind, so `flush()`
  indexed a removed SlotMap key and panicked — one hostile `el.innerHTML = '<style>p{}</style>' + heavy`
  took the whole browser down.
- The change: in `process_removed_subtree`, for every removed node, take it out of `style_nodes` and
  `form_nodes`, and clear `title_node` / `node_to_autofocus` when they name it. The entry is removed where
  the node is, not hidden behind a `get_node` guard in `flush()`.
- Verify: `crates/meow-js/tests/inner_html_budget.rs::a_cut_parse_with_recorded_nodes_leaves_nothing_stale`.

## Fifth change: line-break widths are clamped (`src/layout/inline/layout.rs`, `src/layout/list.rs`)

- Why: a CSS length far past what layout holds (`padding:1e308px`) reached parley 0.14.0's line breaker
  as an infinite or overflowing max advance, which trips its `layout_max_advance` debug assert and
  breaks lines at garbage widths in release.
- The change: the width handed to parley's line breaker (`device_width` in inline layout, and an
  outside list marker's width) passes through `stylo_taffy::convert::layout_px`, the clamp the
  vendored stylo_taffy applies to every length it hands taffy (`vendor/stylo_taffy/VENDORED.md`).
- Verify: `huge_padding_text` and `huge_offsets_grid` in `crates/meow-corpus/tests/corpus.rs`.

## Sixth change: the text style's own lengths are clamped (`src/layout/inline/layout.rs`, `src/text/parley/stylo_to_parley.rs`)

- Why: the fifth change clamped the width the line breaker is given, but the text indent handed to
  parley and a `TextStyle`'s font size, letter-spacing, word-spacing and absolute line-height went
  through as computed. A page's `text-indent:1e308px` or `letter-spacing:1e308px` gave an
  inline-block a `f32::MAX` box and `font-size:1e308px` about 1e34, where every other length is held
  to +/-2^25 px.
- The change: the resolved text indent (the sizing pass and the layout pass) and those four style
  lengths pass through `stylo_taffy::convert::layout_px`, the same clamp.
- Verify: `crates/meow-css-smoke/tests/layout.rs::a_pages_huge_text_lengths_stay_inside_the_layout_clamp`.

## Seventh change: a clicked fragment link's scroll is recorded (`src/events/pointer.rs`, `src/document.rs`)

- Why: a clicked same-document `#fragment` link is scrolled to inside the anchor arm of the click
  handler, so the shell cannot tell that move from any other and the page jumped where the shell glides
  every other fragment move (D517).
- The change: when that arm's `scroll_to_fragment` finds a target it sets `fragment_clicked` on the
  document, and `BaseDocument::take_fragment_click` returns and clears it. Nothing else in the click
  changes: the scroll still happens there, and a link elsewhere is still a navigation.
- Verify: `crates/meow-shell/tests/smooth_scroll.rs::a_clicked_fragment_link_glides`.

## Eighth change: a box's scroll range can be read (`src/scrolling.rs`)

- Why: the shell glides an element's own scroll box (D534) and has to hold each glide to what the box
  can scroll, as Blitz holds its own scrolls, but the range (`node_scroll_range`, `overflow: hidden`
  counted only for a script's scroll) was crate-private.
- The change: `BaseDocument::node_scroll_bounds(node, include_hidden)` returns that range. Nothing
  else changes.
- Verify: `crates/meow-shell/tests/box_scroll.rs`.

## Ninth change: iframe requests are marked as frames (`src/net.rs`, `src/iframe.rs`)

- Why: an `<iframe src>` document was fetched with `stamped_request` and no `Accept`, so the net
  provider could not tell it from any other sub-resource and never judged it by the page's
  `frame-src` — a frame loaded under `frame-src 'none'`, to any origin or a `data:` document.
- The change: a new `net::frame_request` sets `Accept: text/html,*/*;q=0.8`, and `start_iframe_load`
  in `src/iframe.rs` wraps its request in it. Nothing else upstream changed.
- Verify: `crates/meow-net/tests/it/csp_kinds.rs`, `crates/meow-shell/tests/csp.rs`.

## Tenth change: the selected-text inline-box check is a lookup (`src/text/parley/inline.rs`, `src/layout/inline/build.rs`)

- Why: `get_selected_text` filtered every selected character through `TextLayout::is_inline_box_char`,
  which scanned the whole `boxes` vector for each U+FFFC, so a page with tens of thousands of inline
  boxes paid n² inside one native call the script deadline cannot interrupt (`toString` or Ctrl+C).
- The change: `TextLayout` keeps a sorted `Vec<usize>` of the in-flow inline boxes' `text_index`,
  built once per layout by `index_inline_boxes` right after the boxes are pushed in
  `build_inline_layout_into`, and `is_inline_box_char` binary-searches it. `boxes` and its order and
  the returned text are unchanged.
- Verify: `crates/meow-shell/tests/selection.rs::selected_text_over_many_inline_boxes_is_not_quadratic`.

Nothing else upstream changed.
