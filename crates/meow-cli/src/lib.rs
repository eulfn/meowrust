//! The parse behind `meow`: bytes in, printed DOM tree and page title out.
//!
//! Kept apart from the binary so tests can call it without spawning a process.

use std::borrow::Cow;
use std::io::{self, Write};

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

mod encoding;

/// Decodes `bytes` with the document's own encoding (R22), parses the text as an HTML document
/// (html5ever repairs broken markup) and returns the document's tree, one node per line in document
/// order, plus the `<title>` text, trimmed.
///
/// The document node is depth 0 and prints nothing, so its children — the doctype and the root
/// element — carry one level of indent. Comments and processing instructions are skipped.
pub fn tree(bytes: &[u8]) -> (String, Option<String>) {
    let mut out = Vec::new();
    let title = dump(bytes, None, &mut out).expect("writing to a Vec cannot fail");
    let out = String::from_utf8(out).expect("the tree is built from str, so it is UTF-8");
    (out, title)
}

/// [`tree`], streamed into `out`, with `charset` the label from the HTTP `Content-Type` header (it
/// outranks a `<meta>`; `None` for a file). The printed tree grows with the square of the nesting depth (two
/// spaces per level per line), so a small but deeply nested page must not be buffered whole.
pub fn dump(
    bytes: &[u8],
    charset: Option<&str>,
    out: &mut impl Write,
) -> io::Result<Option<String>> {
    let (text, _) = encoding::decode(bytes, charset);
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(text);

    render(&dom.document, out)?;
    Ok(title(&dom.document))
}

/// `s` with its control characters escaped (`\u{1b}`, `\n`), for page text printed unquoted. Raw, an
/// ESC from the page would reach the terminal as an escape sequence, and a newline would break the
/// one-node-per-line layout.
pub fn escape_controls(s: &str) -> Cow<'_, str> {
    if !s.contains(char::is_control) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// Walks with an explicit stack, not recursion: a page can nest deeper than the thread stack holds.
fn render(document: &Handle, out: &mut impl Write) -> io::Result<()> {
    let mut stack = vec![(document.clone(), 0)];
    while let Some((node, depth)) = stack.pop() {
        match &node.data {
            NodeData::Document => {}
            NodeData::Doctype { name, .. } => {
                pad(out, depth)?;
                writeln!(out, "!doctype {}", escape_controls(name))?;
            }
            NodeData::Element { name, attrs, .. } => {
                pad(out, depth)?;
                write!(out, "<{}", escape_controls(&name.local))?;
                for attr in attrs.borrow().iter() {
                    // `{:?}` quotes the value and escapes `"`, `\` and control characters.
                    let value: &str = &attr.value;
                    write!(out, " {}={value:?}", escape_controls(&attr.name.local))?;
                }
                writeln!(out, ">")?;
            }
            NodeData::Text { contents } => {
                let text = contents.borrow();
                let text = text.trim();
                if !text.is_empty() {
                    pad(out, depth)?;
                    writeln!(out, "{text:?}")?;
                }
            }
            NodeData::Comment { .. } | NodeData::ProcessingInstruction { .. } => {}
        }

        // Reversed, so the first child is popped first and the output stays in document order.
        let children = node.children.borrow();
        stack.extend(
            children
                .iter()
                .rev()
                .map(|child| (child.clone(), depth + 1)),
        );
    }
    Ok(())
}

fn pad(out: &mut impl Write, depth: usize) -> io::Result<()> {
    const SPACES: [u8; 256] = [b' '; 256];
    let mut left = depth * 2;
    while left > 0 {
        let n = left.min(SPACES.len());
        out.write_all(&SPACES[..n])?;
        left -= n;
    }
    Ok(())
}

/// The text of the first `<title>` element in document order, or `None` when the document has none.
fn title(document: &Handle) -> Option<String> {
    let mut stack = vec![document.clone()];
    while let Some(node) = stack.pop() {
        if is_tag(&node, "title") {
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
        stack.extend(node.children.borrow().iter().rev().cloned());
    }
    None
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
    fn control_characters_never_reach_the_output_raw() {
        let (out, _) = tree(b"<p class=\"a\x1b[31m\">x\x1b]0;pwned\x07y</p><b\x1b[2J>z</b\x1b[2J>");
        assert!(
            !out.contains(['\x1b', '\x07']),
            "raw control character in:\n{out:?}"
        );
        assert!(out.contains(" class=\"a\\u{1b}[31m\">\n"), "{out}");
        assert!(out.contains("\"x\\u{1b}]0;pwned\\u{7}y\"\n"), "{out}");
    }

    #[test]
    fn newline_quote_and_backslash_in_text_stay_on_one_line() {
        let (out, _) = tree(b"<p>a\nb \"c\" d\\e</p>");
        assert!(out.contains("\"a\\nb \\\"c\\\" d\\\\e\"\n"), "{out}");
    }

    #[test]
    fn deep_nesting_does_not_overflow_the_stack() {
        // <span> because nested <div>s make html5ever itself quadratic (a scope scan per start tag).
        // The title sits at the bottom so the title search walks the whole depth too.
        let mut page = b"<span>".repeat(100_000);
        page.extend_from_slice(b"<title>deep</title>");
        let title = super::dump(&page, None, &mut std::io::sink()).unwrap();
        assert_eq!(title.as_deref(), Some("deep"));
    }

    #[test]
    fn broken_utf8_printing_a_tree_instead_of_failing() {
        let (out, _) = tree(b"<html><body>hi \xff</body></html>");
        assert!(out.contains("\"hi \u{fffd}\"\n"));
    }
}
