# Vendored blitz-dom

- Origin: crates.io `blitz-dom` 0.3.0-beta.7 (https://github.com/DioxusLabs/blitz, `blitz-dom/`), source
  copied from the registry tarball on 2026-12-16; `.cargo-ok` and `.cargo_vcs_info.json` dropped.
  LICENSE-APACHE and LICENSE-MIT are unchanged.
- Used through `[patch.crates-io] blitz-dom = { path = "vendor/blitz-dom" }` in the root `Cargo.toml`.
- Why: `handle_click`'s label arm hands a label's click to the input the label is bound to, and the walk
  from that input goes up to the same label and hands it back — `handle_click` calls itself until the
  stack runs out. One click on `<label><input type=submit></label>` (or `<label>x <input type=range>
  </label>`, or any control whose arm does not `break` its walk) took the whole browser down. The HTML
  rule is that a label does nothing when the activation target is its labeled control or inside it;
  with that guard the hop happens once and the walk continues above the label instead of recursing.
- The change, in the `local_name!("label")` arm of `handle_click` (`src/events/pointer.rs`): recurse only
  when the bound input is neither the click's target nor an ancestor of it. Plus
  `use crate::traversal::AncestorTraverser;` in that file's `use crate::{…}` list. Nothing else upstream
  changed.

```diff
                     if let Some(target_node_id) =
                         doc.label_bound_input_element(node_id).map(|n| n.id)
+                        // A label does nothing when the activation target is its labeled control
+                        // or inside it (HTML: "run synthetic click activation steps"). Handing the
+                        // click back to that control from its own walk made handle_click call
+                        // itself with the same input until the stack ran out -- one click on
+                        // `<label><input type=submit></label>` took the whole browser down. Fall
+                        // through to the parent walk instead.
+                        && target_node_id != target
+                        && !std::iter::once(target)
+                            .chain(AncestorTraverser::new(doc, target))
+                            .skip(1)
+                            .any(|id| id == target_node_id)
                     {
```
