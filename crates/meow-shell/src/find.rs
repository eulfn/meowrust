//! Window-free find-in-page: text matches in DOM order and which one is next after a scroll offset.
//! `main.rs` only turns a match into a viewport scroll and a title.
//!
//! D29: one text node per match, ASCII-case-insensitive, non-overlapping; Enter cycles from the
//! viewport top and wraps to the first match, so no extra find bar or selection state is needed.

use blitz_dom::{BaseDocument, NodeData, NodeId};

/// One match inside a single text node. `offset` is a byte offset into that node's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMatch {
    pub node: NodeId,
    pub offset: usize,
}

/// Case-insensitive, non-overlapping matches of `needle`, in document order.
///
/// Head, script, style and template text is not page content, so it is skipped. A match cannot span
/// two text nodes (`Hello <b>world</b>` does not contain `Hello world`): the smallest useful search
/// is per text node.
pub fn find_matches(doc: &BaseDocument, needle: &str) -> Vec<TextMatch> {
    if needle.is_empty() {
        return Vec::new();
    }
    let needle = needle.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut stack = vec![doc.root_element().id];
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
            let hay = text.content.to_ascii_lowercase();
            for (offset, _) in hay.match_indices(&needle) {
                out.push(TextMatch { node: id, offset });
            }
        }
        for &child in node.children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

/// Document-space `y` of the box containing a match: client rect plus the current page scroll.
pub fn match_y(doc: &BaseDocument, found: &TextMatch) -> f64 {
    let scroll = doc.viewport_scroll().y;
    let mut id = doc.get_node(found.node).and_then(|node| node.parent);
    while let Some(node) = id {
        if let Some(rect) = doc.get_client_bounding_rect(node) {
            return rect.y + scroll;
        }
        id = doc.get_node(node).and_then(|node| node.parent);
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
