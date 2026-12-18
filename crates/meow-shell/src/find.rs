//! Window-free find-in-page: text matches in DOM order and which one is next after a scroll offset.
//! `main.rs` only turns a match into a viewport scroll and a title.
//!
//! One text node per match, case-insensitive (Unicode when either side is non-ASCII), non-overlapping;
//! Enter cycles from the viewport top and wraps to the first match, so no extra find bar or selection
//! state is needed.

use blitz_dom::{BaseDocument, NodeData, NodeId};

/// One match inside a single text node. `offset` is a byte offset into that node's original text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMatch {
    pub node: NodeId,
    pub offset: usize,
}

/// The most matches [`find_matches`] returns (P2-10): each one costs a layout lookup in `match_y`, so a
/// one-letter search of a multi-megabyte page would stall the window and allocate tens of megabytes.
pub const MAX_MATCHES: usize = 10_000;

/// How the title counts `n` matches: the number, or `10000+` once [`find_matches`] stopped at its cap.
pub fn count_label(n: usize) -> String {
    if n >= MAX_MATCHES {
        format!("{MAX_MATCHES}+")
    } else {
        n.to_string()
    }
}

/// Case-insensitive, non-overlapping matches of `needle`, in document order, at most [`MAX_MATCHES`].
///
/// Head, script, style and template text is not page content, so it is skipped. A match cannot span
/// two text nodes (`Hello <b>world</b>` does not contain `Hello world`): the smallest useful search
/// is per text node.
pub fn find_matches(doc: &BaseDocument, needle: &str) -> Vec<TextMatch> {
    if needle.is_empty() {
        return Vec::new();
    }
    // A document can have no root element at all: a page whose whole body is an XML processing
    // instruction or a DOCTYPE builds one (the html5lib corpus has five such cases). `root_element`
    // unwraps a `None` there, so Ctrl+F on such a page took the window down; there is nothing to search.
    let Some(root) = doc.try_root_element() else {
        return Vec::new();
    };
    let needle = fold_lower(needle);
    let mut out = Vec::new();
    let mut stack = vec![root.id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        if node.element_data().is_some_and(|el| {
            matches!(
                &*el.name.local,
                "head" | "script" | "style" | "noscript" | "template"
            )
        }) {
            continue;
        }
        if let NodeData::Text(text) = &node.data {
            if text.content.is_ascii() {
                // The ASCII fast path: every ASCII character folds to its ASCII lowercase and keeps
                // its byte offset, so no per-character table is needed.
                let hay = text.content.to_ascii_lowercase();
                for (offset, _) in hay.match_indices(&needle) {
                    if out.len() >= MAX_MATCHES {
                        return out;
                    }
                    out.push(TextMatch { node: id, offset });
                }
            } else {
                // Either side is non-ASCII: fold both through Unicode, and map the folded start back
                // to the character it came from (a lowercase can be several chars, all one source).
                let (hay, orig) = fold_with_offsets(&text.content);
                let mut char_at = 0;
                let mut byte_at = 0;
                for (offset, _) in hay.match_indices(&needle) {
                    while byte_at < offset {
                        byte_at += hay[byte_at..].chars().next().map_or(0, char::len_utf8);
                        char_at += 1;
                    }
                    if out.len() >= MAX_MATCHES {
                        return out;
                    }
                    out.push(TextMatch {
                        node: id,
                        offset: orig[char_at],
                    });
                }
            }
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

/// `s` lowercased by Unicode character (`char::to_lowercase`).
fn fold_lower(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// `s` folded with [`char::to_lowercase`], and for each folded character the byte offset in `s` of the
/// character it came from. A character whose lowercase is several characters maps all of them to the
/// same offset, so the table is per character, not per byte.
fn fold_with_offsets(s: &str) -> (String, Vec<usize>) {
    let mut folded = String::with_capacity(s.len());
    let mut orig = Vec::with_capacity(s.len());
    for (offset, ch) in s.char_indices() {
        for lower in ch.to_lowercase() {
            folded.push(lower);
            orig.push(offset);
        }
    }
    (folded, orig)
}

/// Document-space `y` of the box containing a match: client rect plus the current page scroll.
pub fn match_y(doc: &BaseDocument, found: &TextMatch) -> f64 {
    let scroll = doc.viewport_scroll().y;
    let mut id = doc.get_node(found.node).and_then(|node| node.parent);
    while let Some(node) = id {
        id = doc.get_node(node).and_then(|node| node.parent);
        // A node whose cached layout links a script has invalidated is skipped rather than handed to
        // Blitz's panicking geometry walk.
        if !meow_js::layout_links_live(doc, node) {
            continue;
        }
        // A non-atomic inline has no box: Blitz unions its fragments from the inline root's cached
        // text layout, whose span ids a script can free inside the same paragraph (a panicking
        // unwrap). Measure the inline root's own box instead, as `scrollIntoView` does.
        let target = match doc.get_node(node) {
            Some(n) if n.is_non_atomic_inline() => {
                n.inline_root_ancestor().map_or(node, |root| root.id)
            }
            _ => node,
        };
        if let Some(rect) = doc.get_client_bounding_rect(target) {
            return rect.y + scroll;
        }
    }
    scroll
}

/// First match strictly below `after` (one pixel of slop), or the first match when none is below:
/// that wrap is what makes repeated Enter cycle through the page.
pub fn next_index(ys: &[f64], after: f64) -> Option<usize> {
    if ys.is_empty() {
        return None;
    }
    Some(ys.iter().position(|&y| y > after + 1.0).unwrap_or(0))
}

/// One Enter in find mode, with no window involved: the match number to show and the scroll that
/// puts it 24 px below the viewport top. `Shell::run_find` applies `scroll_delta` and nothing else,
/// so the count and the scroll cannot drift apart.
#[derive(Debug, Clone, PartialEq)]
pub struct FindStep {
    /// 1-based match number for the status; `None` when there is nothing to find, which leaves the
    /// status at `0/{total_label}`.
    pub index: Option<usize>,
    pub total_label: String,
    /// The argument for `scroll_viewport_by` that puts the match 24 px below the viewport top.
    /// Blitz negates that argument, so this is the current scroll minus the target; zero when there
    /// is no match to scroll to.
    pub scroll_delta: f64,
    /// The match the step moved to, for [`select_match`] to highlight; `None` when nothing matched.
    pub found: Option<TextMatch>,
}

/// The find step from `from_scroll` (the document's current `viewport_scroll().y`). An empty needle
/// has no step at all; a needle with no match has a step with no index and a `0/0` status.
pub fn find_step(doc: &BaseDocument, needle: &str, from_scroll: f64) -> Option<FindStep> {
    step_by(doc, needle, from_scroll, |ys| next_index(ys, from_scroll))
}

/// The step Enter plays in the window. After a match (`current`, zero-based) it is the next match in
/// document order, wrapping to the first; the first Enter of a search takes the first match at or
/// below the viewport top. Stepping by index is what lets matches on one line, or on a page too short
/// to scroll, cycle: by scroll alone every Enter there lands on the same one, and the first match of a
/// page that starts at its top was skipped.
pub fn find_after(
    doc: &BaseDocument,
    needle: &str,
    from_scroll: f64,
    current: Option<usize>,
) -> Option<FindStep> {
    step_by(doc, needle, from_scroll, |ys| match current {
        Some(i) if !ys.is_empty() => Some((i + 1) % ys.len()),
        _ => ys
            .iter()
            .position(|&y| y >= from_scroll - 1.0)
            .or_else(|| next_index(ys, from_scroll)),
    })
}

/// A step to the match `pick` chooses from the targets (the scroll that puts each match 24 px below
/// the viewport top).
fn step_by(
    doc: &BaseDocument,
    needle: &str,
    from_scroll: f64,
    pick: impl FnOnce(&[f64]) -> Option<usize>,
) -> Option<FindStep> {
    if needle.is_empty() {
        return None;
    }
    let matches = find_matches(doc, needle);
    // The scroll that puts each match 24 px below the viewport top. Comparing these positions (not
    // the raw match tops) is what makes the next Enter advance: once a match is at 24 px, its target
    // is the current scroll, so `next_index` moves on instead of picking it again.
    let ys = matches
        .iter()
        .map(|m| (match_y(doc, m) - 24.0).max(0.0))
        .collect::<Vec<_>>();
    let total_label = count_label(matches.len());
    let Some(i) = pick(&ys) else {
        return Some(FindStep {
            index: None,
            total_label,
            scroll_delta: 0.0,
            found: None,
        });
    };
    Some(FindStep {
        index: Some(i + 1),
        total_label,
        // Blitz negates the argument to `scroll_viewport_by`, so scrolling down to `ys[i]` is a
        // negative argument.
        scroll_delta: from_scroll - ys[i],
        found: Some(matches[i]),
    })
}

/// Highlight `found` (a match of `needle`) as the page's text selection, which blitz-dom paints and
/// Ctrl+C copies; `None` clears the selection. Answers whether a match is now selected.
///
/// A selection counts bytes into the inline root's layout text, which is the text nodes' text with
/// white space collapsed, so the match is mapped there: the root's text nodes are laid against that
/// text in order, and the match's offsets follow its node's collapsed text. When the layout text does
/// not hold the node's text (a script changed the tree since the last layout, or a `text-transform`
/// changed its length) nothing is selected rather than the wrong text.
pub fn select_match(doc: &mut BaseDocument, found: Option<&TextMatch>, needle: &str) -> bool {
    match found.and_then(|found| layout_range(doc, found, needle)) {
        Some((root, start, end)) => {
            doc.set_text_selection(root, start, root, end);
            true
        }
        None => {
            doc.clear_text_selection();
            false
        }
    }
}

/// The inline root of `found` and the match's byte range in that root's layout text.
fn layout_range(
    doc: &BaseDocument,
    found: &TextMatch,
    needle: &str,
) -> Option<(NodeId, usize, usize)> {
    let content = &doc.get_node(found.node)?.text_data()?.content;
    let end = match_end(content, found.offset, needle)?;
    let root = inline_root(doc, found.node)?;
    let layout = &doc
        .get_node(root)?
        .element_data()?
        .inline_layout_data
        .as_ref()?
        .text;
    let mut cursor = 0;
    for id in root_texts(doc, root) {
        let Some(text) = doc.get_node(id).and_then(|node| node.text_data()) else {
            continue;
        };
        let (collapsed, map) = collapse(&text.content);
        let trimmed = collapsed.trim_matches(' ');
        if trimmed.is_empty() {
            continue;
        }
        let lead = collapsed.len() - collapsed.trim_start_matches(' ').len();
        let at = cursor + layout.get(cursor..)?.find(trimmed)?;
        cursor = at + trimmed.len();
        if id == found.node {
            let place = |source: usize| (at + map[source]).checked_sub(lead);
            let (start, end) = (place(found.offset)?, place(end)?.min(cursor));
            let usable =
                start < end && layout.is_char_boundary(start) && layout.is_char_boundary(end);
            return usable.then_some((root, start, end));
        }
    }
    None
}

/// The byte just after the match of `needle` that starts at `offset` in `content`: as many source
/// characters as fold to the needle's folded length.
fn match_end(content: &str, offset: usize, needle: &str) -> Option<usize> {
    let want = fold_lower(needle).len();
    let mut folded = 0;
    for (i, ch) in content.get(offset..)?.char_indices() {
        folded += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if folded >= want {
            return Some(offset + i + ch.len_utf8());
        }
    }
    None
}

/// The inline root a node is laid out in, walking layout parents through the document's own lookup
/// (a freed id ends the walk instead of panicking).
fn inline_root(doc: &BaseDocument, mut id: NodeId) -> Option<NodeId> {
    loop {
        let node = doc.get_node(id)?;
        if node.flags.is_inline_root() {
            return Some(id);
        }
        id = node.layout_parent.get()?;
    }
}

/// The text nodes laid out in `root`'s own text, in order: its layout subtree without the inline
/// roots nested in it (an inline-block's text is that block's, a single box character here).
fn root_texts(doc: &BaseDocument, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        if id != root && node.flags.is_inline_root() {
            continue;
        }
        if node.text_data().is_some() {
            out.push(id);
            continue;
        }
        // An inline root keeps its inline content in `children` (its layout list is empty); an
        // anonymous block has no DOM children and holds the content it wraps in its layout list.
        let laid = node.layout_children.borrow();
        let kids = laid.as_deref().filter(|kids| !kids.is_empty());
        stack.extend(kids.unwrap_or(&node.children).iter().rev());
    }
    out
}

/// `s` with each run of white space as one space, and for every byte offset of `s` (and its end) the
/// offset it lands at in the collapsed text, as CSS's default `white-space` lays it out.
fn collapse(s: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(s.len());
    let mut map = vec![0; s.len() + 1];
    let mut space = false;
    for (i, ch) in s.char_indices() {
        map[i..i + ch.len_utf8()].fill(out.len());
        if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0c') {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(ch);
            space = false;
        }
    }
    map[s.len()] = out.len();
    (out, map)
}

#[cfg(test)]
mod tests {
    use blitz_dom::Document;

    use super::*;
    use crate::build_document;

    fn texts(html: &str, needle: &str) -> Vec<String> {
        let doc = build_document(html, "", None);
        let doc = doc.inner();
        find_matches(&doc, needle)
            .into_iter()
            .map(|m| {
                let text = &doc.get_node(m.node).unwrap().text_data().unwrap().content;
                text[m.offset..m.offset + needle.len()].to_owned()
            })
            .collect()
    }

    #[test]
    fn finds_matches_in_document_order_and_ignores_non_content() {
        let html = "<html><head><title>needle head</title><style>.needle{}</style></head>\
                    <body><p>Needle one</p><p>needle two</p><script>/* needle */</script></body></html>";
        assert_eq!(texts(html, "needle"), ["Needle", "needle"]);
    }

    #[test]
    fn finds_repeated_matches_in_one_text_node() {
        assert_eq!(
            texts("<p>needle, NEEDLE</p>", "needle"),
            ["needle", "NEEDLE"]
        );
    }

    #[test]
    fn empty_needle_finds_nothing() {
        assert!(texts("<p>anything</p>", "").is_empty());
    }

    #[test]
    fn a_document_with_no_root_element_has_nothing_to_find() {
        // batch-6 fuzz: `<?xml version="1.0">` alone builds a document with no `html` element (the
        // html5lib corpus has five such cases), and Ctrl+F used to unwrap the missing root and panic.
        for html in [
            "<?xml version=\"1.0\">",
            "<?xml version",
            "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\">",
        ] {
            let doc = build_document(html, "", None);
            let doc = doc.inner();
            assert!(doc.try_root_element().is_none(), "{html:?} has a root");
            assert!(find_matches(&doc, "needle").is_empty(), "{html:?}");
        }
    }

    #[test]
    fn match_offsets_point_into_the_text_node() {
        let doc = build_document("<p>xy needle</p>", "", None);
        let doc = doc.inner();
        let found = find_matches(&doc, "needle");
        assert_eq!(found.len(), 1);
        let text = &doc
            .get_node(found[0].node)
            .unwrap()
            .text_data()
            .unwrap()
            .content;
        assert_eq!(&text[found[0].offset..], "needle");
    }

    #[test]
    fn next_selects_below_and_wraps() {
        let ys = [100.0, 200.0, 300.0];
        assert_eq!(next_index(&ys, 0.0), Some(0));
        assert_eq!(next_index(&ys, 150.0), Some(1));
        assert_eq!(next_index(&ys, 250.0), Some(2));
        assert_eq!(next_index(&ys, 400.0), Some(0));
        assert_eq!(next_index(&[], 0.0), None);
    }
}
