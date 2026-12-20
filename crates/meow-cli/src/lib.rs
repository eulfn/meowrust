//! The parse behind `meow`: bytes in, printed DOM tree and page title out.
//!
//! Kept apart from the binary so tests can call it without spawning a process.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::io::{self, Write};

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::{LocalName, ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Decodes `bytes` with the document's own encoding (R22), parses the text as an HTML document
/// (html5ever repairs broken markup) and returns the document's tree, one node per line in document
/// order, plus the `<title>` text, trimmed. [`DumpError::TooDeep`] when the markup nests past
/// [`MAX_DEPTH`]: the parse that would print the tree is the cost the guard exists to avoid.
///
/// The document node is depth 0 and prints nothing, so its children — the doctype and the root
/// element — carry one level of indent. Comments and processing instructions are skipped.
pub fn tree(bytes: &[u8]) -> Result<(String, Option<String>), DumpError> {
    let mut out = Vec::new();
    let title = dump(bytes, None, &mut out)?;
    let out = String::from_utf8(out).expect("the tree is built from str, so it is UTF-8");
    Ok((out, title))
}

/// [`tree`], streamed into `out`, with `charset` the label from the HTTP `Content-Type` header (it
/// outranks a `<meta>`; `None` for a file). The output is linear in the node count — the indent stops at
/// 100 levels and a deeper line carries `[depth N]` — so a hostile page cannot fill the disk.
///
/// A page whose markup nests past [`MAX_DEPTH`] is refused before the parse: the tree builder scans the
/// stack of open elements on every start tag, so nested markup is what makes it quadratic
/// (`docs/KNOWN_ISSUES.md`), and counting the levels is one linear pass.
pub fn dump(
    bytes: &[u8],
    charset: Option<&str>,
    out: &mut impl Write,
) -> Result<Option<String>, DumpError> {
    let (text, _) = meow_net::decode(bytes, charset);
    if nests_too_deep(&text) {
        return Err(DumpError::TooDeep);
    }
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(text);

    render(&dom.document, out)?;
    Ok(title(&dom.document))
}

/// Why `dump` printed no tree.
#[derive(Debug)]
pub enum DumpError {
    /// Writing to `out` failed.
    Io(io::Error),
    /// The markup nests deeper than [`MAX_DEPTH`].
    TooDeep,
}

impl fmt::Display for DumpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "writing to stdout: {error}"),
            Self::TooDeep => write!(
                f,
                "the page nests more than {MAX_DEPTH} levels deep, the limit the window parses at; \
                 no tree printed"
            ),
        }
    }
}

impl std::error::Error for DumpError {}

impl From<io::Error> for DumpError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The deepest markup nesting `dump` parses, decided by "meow dump refuses markup past the window's depth
/// before the parse". `crates/meow-shell/src/depth.rs` is the rule of record: the window refuses a page
/// past its `MAX_DEPTH`, and this is that number. `dump` prints a tree instead of building a window, so
/// the shell's measurement of the parsed tree has nothing to measure here — the count comes from the
/// markup, before the tree builder sees it.
pub const MAX_DEPTH: usize = 8192;

/// Elements that open no level, the list `depth.rs` refuses on.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Foreign content roots: inside these a `<title>` is an element, not raw text.
const FOREIGN_ROOTS: [&str; 2] = ["svg", "math"];

/// The elements html5ever's `generate_implied_end_tags` pops (its `cursory_implied_end`): the chain
/// an `<option>` or `<optgroup>` start closes while a select is in default scope.
const IMPLIED_END: [&str; 10] = [
    "dd", "dt", "li", "option", "optgroup", "p", "rb", "rp", "rt", "rtc",
];

/// How much of the document one `feed` gets. The tokenizer cannot be interrupted, so a page past the
/// limit is tokenized this far beyond the level that passed it and no further.
const CHUNK: usize = 64 << 10;

/// Whether `html` opens more than [`MAX_DEPTH`] levels, read off the parse's own tokenizer rather than
/// the bytes: behind `<script>`, `<style>`, `<title>` and the other raw-text elements, inside a comment
/// and inside a CDATA section, the tokenizer emits no tags, so markup text there cannot pass for tags.
///
/// Every other start tag first closes what the parser would end (the open member of a family it cannot
/// nest, the `p` a list item closes, a cell or row in a table or a template, the option/optgroup chain
/// an `<option>` or `<optgroup>` pops, a select an `<input>`/`<select>` closes in default scope), then
/// opens a level unless it is void or a tag the parser inserts nothing for (a repeated
/// `<html>`/`<body>`, a cell outside a table or a template, a `<select>` in default scope). An end tag
/// closes the nearest open element of its name and everything above it, except `</body>`/`</html>`,
/// which html5ever does not pop for.
///
/// A markup model is not the tree, and this does not claim to agree with `crates/meow-shell/src/depth.rs`
/// everywhere: it over-counts where the parser merges or drops an element and under-counts the implied
/// table sections and the levels the adoption agency reopens. It is the cheap exit that keeps the common
/// shape — nested elements — away from the quadratic parse, not a measurement of the result.
/// `crates/meow-cli/tests/depth_guard.rs` checks it against the tree html5ever builds.
pub fn nests_too_deep(html: &str) -> bool {
    // The tokenizer drops a BOM at the start of every `feed`; a chunk boundary in the middle of the
    // document must not drop one, so the option is off here.
    let opts = TokenizerOpts {
        discard_bom: false,
        ..TokenizerOpts::default()
    };
    let tokenizer = Tokenizer::new(Nest::new(), opts);
    let queue = BufferQueue::default();
    let mut at = 0;
    while at < html.len() {
        let mut end = (at + CHUNK).min(html.len());
        // A chunk boundary may not split a character; the page's text is UTF-8.
        while end > at && !html.is_char_boundary(end) {
            end -= 1;
        }
        queue.push_back(StrTendril::from_slice(&html[at..end]));
        // The result says what the tokenizer wants the driver to do (`Script`, an encoding label); this
        // scan always continues, so only the sink's verdict is read.
        let _ = tokenizer.feed(&queue);
        if tokenizer.sink.too_deep.get() {
            return true;
        }
        at = end;
    }
    false
}

/// The open elements, as the tokenizer reports them.
struct Nest {
    /// The open elements, innermost last.
    open: RefCell<Vec<LocalName>>,
    /// Where each open name sits in `open`, so an end tag is a lookup and the pops it causes cost one
    /// step each (amortised linear), not a walk down the stack per end tag.
    positions: RefCell<HashMap<LocalName, Vec<usize>>>,
    /// How many `<svg>`/`<math>` are open: their content is not HTML's, so its raw-text rules do not
    /// apply inside them.
    foreign: Cell<usize>,
    /// Set once `open` is past [`MAX_DEPTH`]; the tokenizer runs to the end of the buffer it was given,
    /// so this is what stops [`nests_too_deep`] from feeding it the rest of the page.
    too_deep: Cell<bool>,
}

impl Nest {
    fn new() -> Self {
        Self {
            open: RefCell::new(Vec::new()),
            positions: RefCell::new(HashMap::new()),
            foreign: Cell::new(0),
            too_deep: Cell::new(false),
        }
    }

    fn push(&self, name: LocalName) {
        let mut open = self.open.borrow_mut();
        let index = open.len();
        self.positions
            .borrow_mut()
            .entry(name.clone())
            .or_default()
            .push(index);
        if named(&FOREIGN_ROOTS, &name) {
            self.foreign.set(self.foreign.get() + 1);
        }
        open.push(name);
        if open.len() > MAX_DEPTH {
            self.too_deep.set(true);
        }
    }

    /// Whether the innermost open element is one of `set`.
    fn top_is(&self, set: &[&str]) -> bool {
        self.open.borrow().last().is_some_and(|top| named(set, top))
    }

    /// Whether the innermost open element is in `cursory_implied_end`, except `optgroup` when
    /// `except_optgroup` (the `<option>` arm's `generate_implied_end_except(optgroup)`).
    fn top_is_implied_end(&self, except_optgroup: bool) -> bool {
        self.open.borrow().last().is_some_and(|top| {
            named(&IMPLIED_END, top) && !(except_optgroup && named(&["optgroup"], top))
        })
    }

    /// Whether an element called `name` is open. Its position list stays behind, empty, once it closes,
    /// so the list's last entry is what says it is still on the stack.
    fn is_open(&self, name: &str) -> bool {
        self.positions
            .borrow()
            .get(&LocalName::from(name))
            .is_some_and(|stack| !stack.is_empty())
    }

    /// Whether an open `select` is in html5ever's default scope: open, and above every open scope
    /// boundary. `<input>` and `<select>` close a select only then, and the optgroup rule keys on
    /// it for the same reason; the boundaries are `depth.rs`'s default-scope list. Nine hash
    /// lookups plus the select's own, so the scan stays linear.
    fn select_in_default_scope(&self) -> bool {
        const BOUNDARIES: [&str; 9] = [
            "applet", "caption", "html", "marquee", "object", "table", "td", "template", "th",
        ];
        let positions = self.positions.borrow();
        let Some(at) = positions
            .get(&LocalName::from("select"))
            .and_then(|stack| stack.last().copied())
        else {
            return false;
        };
        BOUNDARIES.iter().all(|boundary| {
            positions
                .get(&LocalName::from(*boundary))
                .and_then(|stack| stack.last().copied())
                .is_none_or(|b| b < at)
        })
    }

    /// Closes what the parser implies before `name` opens its own level — the end tags a sibling start
    /// tag forces, the same shapes `depth.rs` counts by. Without them `"<p>x"` repeated 9 000 times
    /// scans as 9 000 levels deep and an ordinary long page (a Mailman index, a `<select>` menu) is
    /// refused. Every rule looks at the innermost open element only, so the scan stays linear; the
    /// implied `tbody`/`tr` levels are not pushed, which can only count a table lower than the parser
    /// builds it, never higher.
    fn close_implied(&self, name: &LocalName) {
        let name: &str = name;
        // A list item or a description-list item closes the paragraph it is in.
        if named(&["li", "dt", "dd"], name) && self.top_is(&["p"]) {
            self.pop();
        }
        // html5ever 0.40 has no in-select mode: in body mode `<input>` and `<select>` close a
        // select that is in default scope (and everything above it), and reprocess the tag;
        // `<textarea>` never closes one. The guard must follow, or a select it keeps open pops the
        // repeated `optgroup`s the parser nests; `close` takes the option/optgroup above it too.
        if self.foreign.get() == 0
            && named(&["input", "select"], name)
            && self.select_in_default_scope()
        {
            self.close(&LocalName::from("select"));
        }
        // A sibling its family cannot nest closes the open one; in svg/math an option is a foreign
        // element and nests.
        let family: &[&str] = match name {
            "p" => &["p"],
            "li" => &["li"],
            "dt" | "dd" => &["dt", "dd"],
            _ => &[],
        };
        if self.top_is(family) {
            self.pop();
        }
        // html5ever 0.40 has no in-select mode: with a select in default scope an `<option>` ends the
        // cursory implied-end chain except `<optgroup>`, and an `<optgroup>` ends the whole chain
        // (`generate_implied_end_except(optgroup)` / `generate_implied_end_tags`); out of scope both
        // end only an open `<option>`. Each element pops once, so the loop stays linear.
        if self.foreign.get() == 0 && named(&["option", "optgroup"], name) {
            if self.select_in_default_scope() {
                let except_optgroup = name == "option";
                while self.top_is_implied_end(except_optgroup) {
                    self.pop();
                }
            } else if self.top_is(&["option"]) {
                self.pop();
            }
        }
        // Table cells: a new cell closes the cell on top, and a new row closes the cell and the row on
        // top. Inside a template's contents the in-template insertion mode inserts the cell too and
        // the next cell closes it, so `<template><tr><td>a<td>b` keeps its cells siblings; inside
        // svg/math a cell is a foreign element and nests, so the rules apply only outside foreign
        // content. Outside a table and a template the parser ignores a stray cell, and this leaves it
        // at one level — the same over-count every stray tag gets.
        if self.foreign.get() == 0 && (self.is_open("table") || self.is_open("template")) {
            if named(&["td", "th"], name) && self.top_is(&["td", "th"]) {
                self.pop();
            } else if name == "tr" {
                if self.top_is(&["td", "th"]) {
                    self.pop();
                }
                if self.top_is(&["tr"]) {
                    self.pop();
                }
            }
        }
    }

    fn pop(&self) {
        let Some(gone) = self.open.borrow_mut().pop() else {
            return;
        };
        if let Some(stack) = self.positions.borrow_mut().get_mut(&gone) {
            stack.pop();
        }
        if named(&FOREIGN_ROOTS, &gone) {
            self.foreign.set(self.foreign.get().saturating_sub(1));
        }
    }

    /// Closes the nearest open element called `name`, and everything above it. An end tag with no such
    /// element open is ignored, as the parser ignores it.
    fn close(&self, name: &LocalName) {
        let opened = self
            .positions
            .borrow()
            .get(name)
            .and_then(|stack| stack.last().copied());
        let Some(opened) = opened else {
            return;
        };
        while self.open.borrow().len() > opened {
            self.pop();
        }
    }
}

impl TokenSink for Nest {
    type Handle = ();

    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<()> {
        let Token::TagToken(tag) = token else {
            return TokenSinkResult::Continue;
        };
        match tag.kind {
            TagKind::StartTag => {
                let name: &str = &tag.name;
                // html5ever inserts nothing for a repeated `<html>`/`<body>` in body mode (it merges
                // the attributes into the open element), for a cell outside a table, and for a
                // `<select>` with a select in default scope (it pops the old select). Pushing them
                // would count levels the parser's tree never gets.
                let inserts_nothing = self.foreign.get() == 0
                    && (named(&["html", "body"], name) && self.is_open(name)
                        // A cell inside a template is not stray: the in-template insertion mode
                        // inserts it, and the next element nests inside it.
                        || named(&["td", "th"], name)
                            && !self.is_open("table")
                            && !self.is_open("template")
                        || name == "select" && self.select_in_default_scope());
                // A void tag can close what the parser implies too (`<input>` ends a select), so
                // every start tag goes through the rules, whether or not it opens a level.
                self.close_implied(&tag.name);
                if !inserts_nothing && !named(&VOID, &tag.name) {
                    self.push(tag.name.clone());
                }
                if self.foreign.get() == 0
                    && let Some(state) = raw_text(&tag.name)
                {
                    return state;
                }
                TokenSinkResult::Continue
            }
            TagKind::EndTag => {
                // html5ever never pops for `</body>`/`</html>`: it switches the insertion mode and
                // reprocesses the next tag in body, so closing them here would drop levels the
                // parser keeps and under-count the nesting that follows.
                if !named(&["body", "html"], &tag.name) {
                    self.close(&tag.name);
                }
                TokenSinkResult::Continue
            }
        }
    }

    /// In foreign content a CDATA section is text, not a bogus comment.
    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.foreign.get() > 0
    }
}

/// The state a raw-text start tag switches the tokenizer to, `None` for an ordinary tag. These are the
/// elements whose content `depth.rs` does not count; here the tokenizer reports it as text because of
/// this answer. Tag names reach the sink lowercased (the tokenizer's tag name state does that).
fn raw_text(name: &str) -> Option<TokenSinkResult<()>> {
    let kind = match name {
        "title" | "textarea" => RawKind::Rcdata,
        "style" | "xmp" | "iframe" | "noembed" | "noframes" => RawKind::Rawtext,
        "script" => RawKind::ScriptData,
        "plaintext" => return Some(TokenSinkResult::Plaintext),
        _ => return None,
    };
    Some(TokenSinkResult::RawData(kind))
}

/// Is `name` one of `set`'s names, ASCII-case-insensitively (the tokenizer's own comparison)?
fn named(set: &[&str], name: &str) -> bool {
    set.iter().any(|member| name.eq_ignore_ascii_case(member))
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
    /// [`super::tree`] for a page within the depth limit, which every page in this module is: the guard
    /// has its own tests, and a refusal here fails the test with its named error rather than a panic at
    /// each call.
    fn tree(bytes: &[u8]) -> (String, Option<String>) {
        super::tree(bytes).expect("a page within the depth limit parses")
    }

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
        // <span> because nested <div>s make html5ever itself quadratic (a scope scan per start tag),
        // and the guard refuses those before the parse anyway. `MAX_DEPTH` is the deepest page `dump`
        // accepts at all; the title sits at the bottom so the title search walks the whole depth too.
        let mut page = b"<span>".repeat(super::MAX_DEPTH - 1);
        page.extend_from_slice(b"<title>deep</title>");
        let title = super::dump(&page, None, &mut std::io::sink()).unwrap();
        assert_eq!(title.as_deref(), Some("deep"));
    }

    /// The guard counts the way `depth.rs` scans: a start tag opens a level unless it is void, and an
    /// end tag closes the nearest level of its own name and everything above it. So a page one level
    /// past the cap is refused and the page at the cap is still parsed.
    #[test]
    fn the_guard_refuses_one_level_past_the_cap_and_accepts_the_limit() {
        assert!(!super::nests_too_deep(&"<div>".repeat(super::MAX_DEPTH)));
        assert!(super::nests_too_deep(&"<div>".repeat(super::MAX_DEPTH + 1)));
        // A closed tree's depth is its deepest open stack, not its tag count.
        assert!(!super::nests_too_deep(
            &"<div></div>".repeat(super::MAX_DEPTH + 1)
        ));
        // Void elements open nothing; an end tag with no such element open closes nothing.
        assert!(!super::nests_too_deep(&format!(
            "<div>{}x</div>",
            "<br><img src=x>".repeat(super::MAX_DEPTH + 1)
        )));
        assert!(!super::nests_too_deep(
            &"</div>".repeat(super::MAX_DEPTH + 1)
        ));
    }

    /// The guard must not stay shallow where the parser's own mode lets the same tag nest: cells
    /// inside `<svg>` are foreign elements, and `<input>` closes a select in the parser while the
    /// guard's select stays open. Both shapes nest past the cap, so both must be refused.
    #[test]
    fn foreign_cells_and_select_mode_do_not_under_count() {
        let n = super::MAX_DEPTH + 1;
        assert!(super::nests_too_deep(&format!(
            "<table><td><svg>{}",
            "<td>".repeat(n)
        )));
        assert!(super::nests_too_deep(&format!(
            "<select><input>{}",
            "<optgroup>".repeat(n)
        )));
    }

    /// html5ever 0.40 has no in-select mode: `<input>` and `<select>` close a select only while it
    /// is in default scope, and `<textarea>` never closes one. A page that puts a scope boundary
    /// between the select and the tag therefore keeps nesting, and the guard must count those
    /// levels or it stops being a pre-parse bound on the quadratic tree build.
    #[test]
    fn a_select_out_of_scope_keeps_the_levels_the_parser_keeps() {
        let n = super::MAX_DEPTH + 1;
        let deep = "<div>".repeat(super::MAX_DEPTH - 1);
        assert!(super::nests_too_deep(
            &"<select><template>".repeat(super::MAX_DEPTH)
        ));
        assert!(super::nests_too_deep(&format!(
            "<select>{deep}<textarea></textarea>{deep}"
        )));
        assert!(super::nests_too_deep(&format!(
            "<select><template>{}",
            "<optgroup>".repeat(n)
        )));
        assert!(super::nests_too_deep(&format!(
            "<select><template>{}<input>{}",
            "<div>".repeat(super::MAX_DEPTH - 3),
            "<div>".repeat(super::MAX_DEPTH)
        )));
    }

    /// The end tags the parser implies for siblings, the rules `depth.rs` counts by: a new sibling in a
    /// family the parser cannot nest closes the open one, so `"<p>x"` repeated 9 000 times is an
    /// ordinary long page, not a 9 000-level one. Without them the guard refused pages the window loads.
    #[test]
    fn unclosed_siblings_the_parser_closes_open_one_level() {
        let n = super::MAX_DEPTH + 1;
        for (wrap, item) in [
            ("", "<p>x"),
            ("<ul>", "<li>x"),
            ("<ul>", "<li><p>x"),
            ("<select>", "<option>x"),
            ("<dl>", "<dt>x<dd>y"),
            ("<table><tr>", "<td>x"),
            ("<table>", "<tr><td>x"),
        ] {
            let html = format!("{wrap}{}", item.repeat(n));
            assert!(!super::nests_too_deep(&html), "{item:?} x {n} refused");
        }
        // A `<p>` inside another element still nests.
        assert!(super::nests_too_deep(&"<p><b>".repeat(n)));
    }

    /// The count reads the parse's own tokenizer, so what is text to it cannot pass for tags: a comment,
    /// a raw-text element's content and a CDATA section hold their markup like text, which a byte scan
    /// over the markup gets wrong.
    #[test]
    fn markup_that_is_text_opens_no_level() {
        let deep = "<div>".repeat(super::MAX_DEPTH + 1);
        assert!(!super::nests_too_deep(&format!("<!--{deep}--><p>x</p>")));
        assert!(!super::nests_too_deep(&format!("<script>{deep}</script>")));
        assert!(!super::nests_too_deep(&format!("<style>{deep}</style>")));
        assert!(!super::nests_too_deep(&format!(
            "<textarea>{deep}</textarea>"
        )));
        assert!(!super::nests_too_deep(&format!("<title>{deep}</title>")));
        // In foreign content a `<title>` is an element, so what is inside it is markup again.
        assert!(super::nests_too_deep(&format!(
            "<svg><title>{deep}</title></svg>"
        )));
    }

    #[test]
    fn broken_utf8_printing_a_tree_instead_of_failing() {
        let (out, _) = tree(b"<html><body>hi \xff</body></html>");
        assert!(out.contains("\"hi \u{fffd}\"\n"));
    }

    /// (1) The indent is 2 spaces per level, which makes the dump quadratic: 8 000 nested elements
    /// print tens of MB (100 000 print about 10 GB). The indent stops at `MAX_INDENT` levels and a
    /// deeper line carries its depth, so the output is linear in the node count.
    #[test]
    fn a_deeply_nested_page_prints_linearly_and_names_the_depth() {
        // <span> for the same reason as the overflow test: nested <div>s make html5ever quadratic.
        // `MAX_DEPTH` is the deepest markup `dump` parses at all.
        let page = "<span>".repeat(super::MAX_DEPTH);
        let (out, _) = tree(page.as_bytes());
        assert!(
            out.len() < 4 << 20,
            "{} nested spans printed {} bytes",
            super::MAX_DEPTH,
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
