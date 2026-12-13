//! The parse behind `meow`: bytes in, printed DOM tree and page title out.
//!
//! Kept apart from the binary so tests can call it without spawning a process.

use std::borrow::Cow;
use std::io::{self, Write};

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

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
/// outranks a `<meta>`; `None` for a file). The output is linear in the node count — the indent stops at
/// 100 levels and a deeper line carries `[depth N]` — so a hostile page cannot fill the disk.
pub fn dump(
    bytes: &[u8],
    charset: Option<&str>,
    out: &mut impl Write,
) -> io::Result<Option<String>> {
    let (text, _) = meow_net::decode(bytes, charset);
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(text);

    render(&dom.document, out)?;
    Ok(title(&dom.document))
}

/// `s` with its control characters escaped (`\u{1b}`, `\n`), for page text printed unquoted. Raw, an
/// ESC from the page would reach the terminal as an escape sequence, and a newline would break the
/// one-node-per-line layout. The bidi embeddings, overrides and isolates (U+202A-202E, U+2066-2069) are
/// escaped too: they are not `is_control`, yet they reorder what the terminal shows after them — the
/// class `meow_js::sanitize` already escapes.
pub fn escape_controls(s: &str) -> Cow<'_, str> {
    let needs_escape =
        |c: char| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    if !s.contains(needs_escape) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if needs_escape(c) {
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

/// The most levels a line is indented for. Two spaces per level is quadratic in the node count — a
/// 100 000-level page would print about 10 GB — so a deeper line stops here and then carries
/// `[depth N]`, which keeps the output linear and the depth readable.
const MAX_INDENT: usize = 100;

fn pad(out: &mut impl Write, depth: usize) -> io::Result<()> {
    const SPACES: [u8; 256] = [b' '; 256];
    let mut left = depth.min(MAX_INDENT) * 2;
    while left > 0 {
        let n = left.min(SPACES.len());
        out.write_all(&SPACES[..n])?;
        left -= n;
    }
    if depth > MAX_INDENT {
        write!(out, "[depth {depth}] ")?;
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

    /// (1) The indent is 2 spaces per level, which makes the dump quadratic: 10 000 nested spans print
    /// about 100 MB (100 000 print about 10 GB). The indent stops at `MAX_INDENT` levels and a deeper
    /// line carries its depth, so the output is linear in the node count.
    #[test]
    fn a_deeply_nested_page_prints_linearly_and_names_the_depth() {
        // <span> for the same reason as the overflow test: nested <div>s make html5ever quadratic.
        let page = "<span>".repeat(10_000);
        let (out, _) = tree(page.as_bytes());
        assert!(
            out.len() < 4 << 20,
            "10 000 nested spans printed {} bytes",
            out.len()
        );
        let last = out.lines().last().expect("at least one line");
        assert!(
            last.contains("[depth ") && last.contains("<span>"),
            "the deepest line names its depth: {last:?}"
        );
    }

    /// (2) `escape_controls` escaped only Cc, so a bidi override in the title reached the terminal
    /// through `main.rs`'s `title: {…}` line and reordered the text after it.
    #[test]
    fn a_bidi_override_in_the_title_is_escaped_in_the_title_line() {
        let (_, title) = tree("<title>a\u{202e}b</title>".as_bytes());
        let line = format!(
            "title: {}",
            super::escape_controls(title.as_deref().unwrap())
        );
        assert!(!line.contains('\u{202e}'), "raw override in {line:?}");
        assert!(line.contains("\\u{202e}"), "{line:?}");
    }

    /// The same class in a tag, an attribute or a doctype name: `escape_controls` prints those too, and
    /// a raw isolate there reorders the line in the terminal.
    #[test]
    fn bidi_overrides_in_names_are_escaped() {
        let (out, _) = tree("<!doctype h\u{202e}tml><p\u{202e} q\u{2066}r=\"v\">x</p>".as_bytes());
        assert!(
            !out.contains(['\u{202a}', '\u{202e}', '\u{2066}']),
            "raw bidi control in:\n{out:?}"
        );
        assert!(out.contains("\\u{202e}"), "{out:?}");
        assert!(out.contains("\\u{2066}"), "{out:?}");
    }
}
