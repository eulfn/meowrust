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
}

/// The find step from `from_scroll` (the document's current `viewport_scroll().y`). An empty needle
/// has no step at all; a needle with no match has a step with no index and a `0/0` status.
pub fn find_step(doc: &BaseDocument, needle: &str, from_scroll: f64) -> Option<FindStep> {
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
    let Some(i) = next_index(&ys, from_scroll) else {
        return Some(FindStep {
            index: None,
            total_label,
            scroll_delta: 0.0,
        });
    };
    Some(FindStep {
        index: Some(i + 1),
        total_label,
        // Blitz negates the argument to `scroll_viewport_by`, so scrolling down to `ys[i]` is a
        // negative argument.
        scroll_delta: from_scroll - ys[i],
    })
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
