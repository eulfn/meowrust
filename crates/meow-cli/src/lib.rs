//! The parse behind `meow`: bytes in, printed DOM tree and page title out.
//!
//! Kept apart from the binary so tests can call it without spawning a process.

use std::fmt::Write as _;

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Parses `bytes` as an HTML document (html5ever repairs broken markup) and returns the document's
/// tree, one node per line in document order, plus the `<title>` text, trimmed.
///
/// The document node is depth 0 and prints nothing, so its children — the doctype and the root
/// element — carry one level of indent. Comments and processing instructions are skipped.
pub fn tree(bytes: &[u8]) -> (String, Option<String>) {
    let mut input = bytes;
    let dom = parse_document(RcDom::default(), ParseOpts::default())
        .from_utf8()
        .read_from(&mut input)
        .expect("reading from a byte slice cannot fail");

    let mut out = String::new();
    render(&dom.document, 0, &mut out);
    (out, title(&dom.document))
}

fn render(node: &Handle, depth: usize, out: &mut String) {
    // Writing to a String cannot fail, so the Results of these macros carry no information.
    match &node.data {
        NodeData::Document => {}
        NodeData::Doctype { name, .. } => {
            pad(out, depth);
            let _ = writeln!(out, "!doctype {name}");
        }
        NodeData::Element { name, attrs, .. } => {
            pad(out, depth);
            let _ = write!(out, "<{}", name.local);
            for attr in attrs.borrow().iter() {
                let _ = write!(out, " {}=\"{}\"", attr.name.local, attr.value);
            }
            let _ = writeln!(out, ">");
        }
        NodeData::Text { contents } => {
            let text = contents.borrow();
            let text = text.trim();
            if !text.is_empty() {
                pad(out, depth);
                let _ = writeln!(out, "\"{text}\"");
            }
        }
        NodeData::Comment { .. } | NodeData::ProcessingInstruction { .. } => {}
    }

    for child in node.children.borrow().iter() {
        render(child, depth + 1, out);
    }
}

fn pad(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// The text of the first `<title>` element, or `None` when the document has none.
fn title(node: &Handle) -> Option<String> {
    if is_tag(node, "title") {
        let text: String = node
            .children
            .borrow()
            .iter()
            .filter_map(|child| match &child.data {
                NodeData::Text { contents } => Some(contents.borrow().to_string()),
                _ => None,
            })
            .collect();
        return Some(text.trim().to_owned());
    }

    node.children.borrow().iter().find_map(title)
}

/// Tag names come back as interned atoms; borrowing one as `&str` is what makes it comparable.
fn is_tag(node: &Handle, tag: &str) -> bool {
    match &node.data {
        NodeData::Element { name, .. } => {
            let local: &str = &name.local;
            local == tag
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::tree;

    const DOC: &str = concat!(
        "<!doctype html><html lang=\"en\"><head><title>meow</title></head>",
        "<body><p class=\"a\" id=\"b\">hi <b>there</b></p></body></html>"
    );

    #[test]
    fn renders_the_tree_in_document_order() {
        let (out, title) = tree(DOC.as_bytes());
        let expected = concat!(
            "  !doctype html\n",
            "  <html lang=\"en\">\n",
            "    <head>\n",
            "      <title>\n",
            "        \"meow\"\n",
            "    <body>\n",
            "      <p class=\"a\" id=\"b\">\n",
            "        \"hi\"\n",
            "        <b>\n",
            "          \"there\"\n",
        );
        assert_eq!(out, expected);
        assert_eq!(title.as_deref(), Some("meow"));
    }

    #[test]
    fn no_title_yields_none() {
        let (out, title) = tree(b"<html><body><p>hi</p></body></html>");
        assert!(out.contains("<body>\n"));
        assert_eq!(title, None);
    }

    #[test]
    fn attributes_keep_source_order_and_blank_text_is_skipped() {
        let (out, _) =
            tree(b"<html><body>\n  <p id=\"one\" class=\"two\">  x  </p>\n</body></html>");
        assert!(out.contains("      <p id=\"one\" class=\"two\">\n"));
        assert!(out.contains("        \"x\"\n"));
        assert!(
            !out.contains("\"\"\n"),
            "whitespace-only text nodes are noise:\n{out}"
        );
    }

    #[test]
    fn title_is_extracted_once_and_not_appended_to_the_tree() {
        let (out, title) = tree(DOC.as_bytes());
        assert_eq!(title.as_deref(), Some("meow"));
        assert!(!out.contains("title:"));
    }

    #[test]
    fn malformed_markup_still_parses() {
        let (out, title) = tree(b"<html><body><p>hi");
        assert!(out.contains("<body>\n"));
        assert!(out.contains("        \"hi\"\n"));
        assert_eq!(title, None);
    }

    #[test]
    fn broken_utf8_printing_a_tree_instead_of_failing() {
        let (out, _) = tree(b"<html><body>hi \xff</body></html>");
        assert!(out.contains("\"hi \u{fffd}\"\n"));
    }
}
