//! How deeply a document may nest (S10/D64; the scan's own rules are D76).
//!
//! Building, styling and laying out a tree are recursive per level — in blitz, stylo and taffy, not in
//! our code — so a page nested tens of thousands of elements deep runs out of stack however large the
//! stack is. The window thread already has 256 MiB (`main.rs`), which moved the abort from about 450
//! levels (an 8 MiB stack) into the tens of thousands but not out of reach: measured on this build
//! (debug, 256 MiB, the same work the window does — parse, style, layout, two resolves), 12 000 nested
//! `<div>` complete (about 108 s) and 20 000 abort with "has overflowed its stack". So the shell refuses
//! markup past [`MAX_DEPTH`] *before* the parser builds the tree, and says why.
//!
//! The scan is a conservative upper bound on the depth the parser will build, taken from the markup alone.
//! It keeps the names it has seen opened: every start tag that is not void pushes one — `/>` included,
//! because HTML ignores that slash and opens the element (`<div/>` nests) — and an end tag closes the
//! nearest open element of its name, or is ignored when there is none, so an unmatched `</i>`, the
//! tokenizer-dropped `</>`, and a `</div>` inside a raw-text element can never lower the count. A
//! formatting element (`<b>`, `<i>`, `<a>`, …) closed while another element is still open above it comes
//! back one level down instead, because the parser's adoption agency reinvents it there: without that,
//! `<b><div></b>` repeated nests twice as fast as it counts and walks past the guard. In a table, a `<td>`
//! or `<th>` pushes the `<tbody>` and `<tr>` the parser inserts around it, and a `<tr>` pushes its
//! `<tbody>`, so the count matches the tree rather than the markup (R3/D87). Nothing inside `<script>`,
//! `<style>`, `<textarea>`, `<title>`, `<xmp>`, `<iframe>`, `<noembed>`, `<noframes>` or `<plaintext>` is
//! counted (there it is text, not an element). It over-counts where the parser implies or reparents
//! (`<p><p><p>` counts 3 and builds a flat tree), in a cell outside any table, and where foreign content
//! honours `/>`, which is the safe direction: the guard refuses absurd markup and never deepens what it
//! lets through. A script that builds a deep DOM is a different path and not covered here (`KNOWN_ISSUES`).
//!
//! The scan is linear in the page size and stops at the cap. It walks the bytes once, and a raw-text
//! element's end tag is found by an in-place ASCII-case-insensitive search; before D76 that search
//! lowercased a copy of the rest of the document for every raw-text element, so a 1 MiB page of
//! `<title></title>` took 337 s to scan. How many elements of each name are open is counted, so an end tag
//! with no matching element costs one lookup instead of a walk over the whole stack (before D87, 1 MiB of
//! unmatched end tags behind a 9 000-deep stack took 53 s); and the scan returns at the first level past
//! [`MAX_DEPTH`] rather than counting the rest of the page, which also bounds the stack it keeps.

/// The deepest markup nesting the shell parses. Between the two measurements above with room on both
/// sides, and far above anything a page has a reason to build (browsers stop nested markup at 512).
pub const MAX_DEPTH: usize = 8192;

/// What [`nesting_depth`] answers once it has seen more than [`MAX_DEPTH`] levels: it stops there, so a
/// deeper page gets this rather than its exact depth. [`refusal`] says "more than the limit" for it, since
/// the exact number is what walking the rest of a 32 MiB page would cost.
pub const TOO_DEEP: usize = MAX_DEPTH + 1;

/// Elements that never open a nesting level.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elements whose content is text to the tokenizer, so tags inside them count for nothing.
const RAW_TEXT: [&str; 9] = [
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
];

/// The elements the parser keeps in its list of active formatting elements. Closing one of these when it
/// is not the innermost open element runs the adoption agency, which puts a fresh copy of it inside the
/// element above — so that level comes straight back and the markup can nest without nesting (D76).
const FORMATTING: [&str; 14] = [
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

/// Table cells: in table mode the parser inserts `<tbody><tr>` around one (R3/D87).
const CELLS: [&str; 2] = ["td", "th"];

/// The table sections a row can be inserted into directly.
const ROWS: [&str; 3] = ["tbody", "thead", "tfoot"];

/// End tags the parser honours even when an open `<table>` sits between the tag and its element: the
/// elements with an end-tag rule of their own (the block list, the table's own names and the formatting
/// elements, which go through the adoption agency). Everything else is the generic rule, which stops at a
/// special element — `</kbd>` behind a `<table>` is ignored — and honouring those is how
/// `<kbd><table></kbd>` repeated nests without the count moving (`webkit01.dat#37`). Erring towards
/// omission here over-counts, which is the safe direction.
const CLOSES_PAST_TABLE: [&str; 60] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "button",
    "caption",
    "center",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "li",
    "listing",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
    "a",
    "b",
    "big",
    "code",
    "em",
    "font",
    "i",
    "nobr",
    "s",
    "small",
    "strike",
    "strong",
    "tt",
    "u",
];

/// Foreign content: inside `<svg>` or `<math>` a `<title>` is an element, not raw text (R3/D87).
const FOREIGN_ROOTS: [&str; 2] = ["svg", "math"];

/// Is `name` one of `set`'s names, ASCII-case-insensitively (the tokenizer's own comparison)?
fn named(set: &[&str], name: &[u8]) -> bool {
    set.iter()
        .any(|member| name.eq_ignore_ascii_case(member.as_bytes()))
}

/// The elements still open, as the names the markup gave them, with the bookkeeping that keeps an
/// unmatched end tag cheap and the table levels right.
struct Open<'a> {
    /// The open elements, innermost last.
    names: Vec<&'a [u8]>,
    /// How many elements of each ASCII-lowercased name are open. An end tag for a name that is not here is
    /// ignored without touching the stack, so a page cannot make the scan walk it (R2/D87).
    counts: std::collections::HashMap<Vec<u8>, usize>,
    /// How many `<table>` elements are open, so the implied-level rule costs nothing (R3/D87).
    tables: usize,
    /// How many `<svg>`/`<math>` elements are open: raw text is HTML's, not their content model.
    foreign: usize,
    /// Reused by [`Open::fold`], so a scan allocates once per distinct name, not once per tag.
    key: Vec<u8>,
}

impl<'a> Open<'a> {
    fn new() -> Self {
        Self {
            names: Vec::new(),
            counts: std::collections::HashMap::new(),
            tables: 0,
            foreign: 0,
            key: Vec::new(),
        }
    }

    fn depth(&self) -> usize {
        self.names.len()
    }

    /// `name` folded to ASCII lowercase, in `self.key` (the map's own key type, borrowed).
    fn folded(&mut self, name: &[u8]) -> &[u8] {
        self.key.clear();
        self.key.extend(name.iter().map(u8::to_ascii_lowercase));
        &self.key
    }

    fn is_open(&mut self, name: &[u8]) -> bool {
        self.folded(name);
        self.counts
            .get(&self.key[..])
            .is_some_and(|count| *count > 0)
    }

    fn push(&mut self, name: &'a [u8]) {
        self.folded(name);
        match self.counts.get_mut(&self.key[..]) {
            Some(count) => *count += 1,
            None => {
                let key = self.key.clone();
                self.counts.insert(key, 1);
            }
        }
        if named(&["table"], name) {
            self.tables += 1;
        }
        if named(&FOREIGN_ROOTS, name) {
            self.foreign += 1;
        }
        self.names.push(name);
    }

    /// Closes the innermost open element, whatever it is.
    fn pop(&mut self) -> Option<&'a [u8]> {
        let gone = self.names.pop()?;
        self.folded(gone);
        if let Some(count) = self.counts.get_mut(&self.key[..]) {
            *count -= 1;
        }
        if named(&["table"], gone) {
            self.tables -= 1;
        }
        if named(&FOREIGN_ROOTS, gone) {
            self.foreign -= 1;
        }
        Some(gone)
    }

    /// Closes the nearest open element called `name`. `None` when no such element is open (the cheap case
    /// an unmatched end tag takes); otherwise whether a fresh copy has to go back on the stack, which is
    /// the parser's adoption agency reinventing a formatting element it closed from underneath.
    fn close(&mut self, name: &[u8]) -> Option<bool> {
        if !self.is_open(name) {
            return None;
        }
        let opened = self
            .names
            .iter()
            .rposition(|o| o.eq_ignore_ascii_case(name))?;
        // The parser's generic end-tag rule stops at a special element: an end tag whose element sits below
        // an open `<table>` is ignored unless it has a rule of its own, and honouring those is how
        // `<kbd><table></kbd>` repeated nests without the count moving. `Some(false)` says "ignored", which
        // the caller treats like a close that reinvents nothing: no pop, no push.
        if !named(&CLOSES_PAST_TABLE, name)
            && self.names[opened + 1..]
                .iter()
                .any(|above| named(&["table"], above))
        {
            return Some(false);
        }
        let reinvented = opened + 1 < self.names.len() && named(&FORMATTING, name);
        while self.names.len() > opened {
            self.pop();
        }
        Some(reinvented)
    }

    fn top_is(&self, set: &[&str]) -> bool {
        self.names.last().is_some_and(|top| named(set, top))
    }
}

/// A start tag as the parser sees it: the element itself, plus the levels it inserts around it in a table.
/// In "in table" mode a `<td>` or `<th>` makes html5ever add `<tbody><tr>` and a `<tr>` adds `<tbody>`, so
/// `"<table><td>"` builds four levels where the markup opens two (R3/D87). The implied names go on the
/// stack, so their own end tags close them and a `<td>` after `</td>` finds the row already open. Outside a
/// table a cell is left at one level, the same over-count every stray tag gets.
fn push_start<'a>(open: &mut Open<'a>, name: &'a [u8]) {
    if open.tables == 0 {
        open.push(name);
        return;
    }
    if named(&CELLS, name) {
        // A cell start tag closes the cell that is open, then opens in the row it was in; a row start tag
        // closes the open cell and row first. Those are the innermost elements, so this is a pop each and
        // never a walk down the stack.
        if open.top_is(&CELLS) {
            open.pop();
        }
        if !open.top_is(&["tr"]) {
            if !open.top_is(&ROWS) {
                open.push(b"tbody");
            }
            open.push(b"tr");
        }
        open.push(name);
    } else if named(&["tr"], name) {
        if open.top_is(&CELLS) {
            open.pop();
        }
        if open.top_is(&["tr"]) {
            open.pop();
        }
        if !open.top_is(&ROWS) {
            open.push(b"tbody");
        }
        open.push(name);
    } else {
        open.push(name);
    }
}

/// The deepest nesting `html` can produce, as an upper bound (see the module doc). Stops at
/// [`TOO_DEEP`] rather than counting the rest of a page that is already past the limit.
pub fn nesting_depth(html: &str) -> usize {
    let bytes = html.as_bytes();
    let mut at = 0;
    let mut open = Open::new();
    let mut deepest = 0usize;
    while at < bytes.len() {
        let Some(offset) = bytes[at..].iter().position(|byte| *byte == b'<') else {
            break;
        };
        at += offset;
        let next = bytes.get(at + 1).copied();
        // A comment (whose own `>`s are inside it) opens nothing, and neither does a doctype or a
        // processing instruction.
        if bytes[at..].starts_with(b"<!--") {
            at = skip_comment(bytes, at);
            continue;
        }
        if next == Some(b'!') || next == Some(b'?') {
            at = past_gt(bytes, at);
            continue;
        }
        if next == Some(b'/') {
            let end = past_gt(bytes, at);
            // Close the nearest open element of that name; an end tag with no name (`</>`, which the
            // tokenizer drops) or none open is ignored, so it cannot lower the count. A formatting element
            // closed from underneath is reinvented inside the element above it, so its level is not lost:
            // `<b><div></b>` × 20 000 nests 20 000 levels deep while the markup's own stack never exceeds
            // 2 (D76). That push cannot raise the maximum, which the close has already set.
            if let Some(name) = tag_name(bytes, at + 2)
                && open.close(name) == Some(true)
            {
                // `close` popped the element and everything above it; when it reports that the
                // element must be reinvented (`<b><div></b>` × 20 000 nests 20 000 levels deep while
                // the markup's own stack never exceeds 2, D76), put it back inside the element above
                // it. That push cannot raise the maximum, which the close has already set.
                open.push(name);
            }
            at = end;
            continue;
        }
        let Some(name) = tag_name(bytes, at + 1) else {
            // A `<` that is not a tag (`a < b`): text, skip it.
            at += 1;
            continue;
        };
        let end = past_gt(bytes, at);
        at = end;
        if named(&VOID, name) {
            // A `<col>` in a table makes the parser insert a `<colgroup>` around it: the col itself is void
            // and opens nothing, but the section it lands in is a level (R3/D87).
            if named(&["col"], name) && open.tables > 0 && !open.top_is(&["colgroup"]) {
                open.push(b"colgroup");
            }
        } else {
            // `/>` does not close an HTML element — only foreign content honours it — so `<div/>` opens a
            // div, and counting it as open everywhere over-estimates at worst.
            push_start(&mut open, name);
        }
        deepest = deepest.max(open.depth());
        if deepest > MAX_DEPTH {
            return TOO_DEEP;
        }
        if !named(&VOID, name) && open.foreign == 0 && named(&RAW_TEXT, name) {
            at = skip_raw_text(bytes, at, name);
        }
    }
    deepest
}

/// The index just past the `-->` that ends the comment starting at `at` (the end of the input when it
/// never closes, which is what the tokenizer does with it too).
fn skip_comment(bytes: &[u8], at: usize) -> usize {
    let mut probe = at + 4;
    while probe + 3 <= bytes.len() {
        if &bytes[probe..probe + 3] == b"-->" {
            return probe + 3;
        }
        probe += 1;
    }
    bytes.len()
}

/// The index just past the next `>` at or after `at` (the end of `html` when there is none).
fn past_gt(bytes: &[u8], at: usize) -> usize {
    match bytes[at..].iter().position(|byte| *byte == b'>') {
        Some(offset) => at + offset + 1,
        None => bytes.len(),
    }
}

/// The bytes of the element name opening at `at`, if the bytes there start one: a letter, then name
/// characters. Borrowed from the document, never copied.
fn tag_name(bytes: &[u8], at: usize) -> Option<&[u8]> {
    let first = *bytes.get(at)?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    let mut end = at + 1;
    while let Some(byte) = bytes.get(end)
        && (byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
    {
        end += 1;
    }
    Some(&bytes[at..end])
}

/// The index of the `</name` that ends a raw-text element whose content starts at `at`, so its content is
/// skipped; the end of the input when there is none (`<plaintext>` never closes). Searched in place and
/// ASCII-case-insensitively, one byte at a time, so the whole scan stays linear (D76).
fn skip_raw_text(bytes: &[u8], at: usize, name: &[u8]) -> usize {
    let mut probe = at;
    while probe + 2 + name.len() <= bytes.len() {
        if bytes[probe] == b'<'
            && bytes[probe + 1] == b'/'
            && bytes[probe + 2..probe + 2 + name.len()].eq_ignore_ascii_case(name)
        {
            return probe;
        }
        probe += 1;
    }
    bytes.len()
}

/// The page shown instead of markup that nests deeper than [`MAX_DEPTH`]. Built here, not parsed: it is
/// the one document that must never be refused by its own guard. Nothing from the page goes into it — the
/// two numbers are ours and the URL is already in the title bar — so there is nothing to escape.
///
/// A depth of [`TOO_DEEP`] is the scan's saturated answer, so the page says "more than the limit" rather
/// than naming a number it did not count.
pub fn refusal(nesting: usize) -> String {
    let deep = if nesting > MAX_DEPTH {
        format!("more than {MAX_DEPTH}")
    } else {
        nesting.to_string()
    };
    format!(
        "<!doctype html><html><head><title>Page nests too deeply (limit {MAX_DEPTH})</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Page nests too deeply</h1>\
         <p id=\"reason\">This page nests elements {deep} levels deep. The limit is {MAX_DEPTH}: building, styling \
         and laying out a tree costs stack per level, and a deeper page would crash the browser.</p>\
         <p>Alt+Left goes back.</p></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_counts_nesting() {
        assert_eq!(nesting_depth(""), 0);
        assert_eq!(nesting_depth("plain text only"), 0);
        assert_eq!(nesting_depth("<div></div>"), 1);
        assert_eq!(nesting_depth("<div><p><b>x</b></p></div>"), 3);
        // Siblings are one level; a closed tree's maximum is not its count of tags.
        assert_eq!(nesting_depth("<div><p>x</p><p>y</p></div>"), 2);
        // Void elements open nothing; `/>` does not close an HTML element, so a non-void one does open.
        assert_eq!(nesting_depth("<div><br><img src=x><hr></div>"), 1);
        assert_eq!(nesting_depth("<div><custom/></div>"), 2);
        assert_eq!(nesting_depth(&"<div/>".repeat(3)), 3);
        // A `<` that is not a tag is text, and a comment or a doctype opens nothing.
        assert_eq!(nesting_depth("<p>a < b</p>"), 1);
        assert_eq!(
            nesting_depth("<!doctype html><!-- <div><div> --><p>x</p>"),
            1
        );
        // A comment's own `>`s are inside it, so they cannot end the skip.
        assert_eq!(nesting_depth("<!-- <div> --><div>x</div>"), 1);
        assert_eq!(nesting_depth("<div><!-- not closed"), 1);
        // Tags inside raw text are text.
        assert_eq!(
            nesting_depth("<script>if (a<b) { x = '<div>'; }</script>"),
            1
        );
        assert_eq!(
            nesting_depth("<div><style>a > b { }</style><title><i></title></div>"),
            2
        );
        // Style and title are siblings in the same div, not nested in each other.
        assert_eq!(
            nesting_depth("<style>a > b { }</style><title><div></title>"),
            1,
            "a closed raw-text element does not nest the next one"
        );
        assert_eq!(nesting_depth("<plaintext><div><div>"), 1);
    }

    #[test]
    fn an_end_tag_closes_only_the_element_it_names() {
        // The parser ignores an end tag with nothing to close, so the scan may not take a level for it.
        assert_eq!(nesting_depth(&"<div></i>".repeat(100)), 100);
        assert_eq!(nesting_depth(&"<div></>".repeat(100)), 100);
        assert_eq!(nesting_depth("</div></div></>"), 0);
        // A closing tag closes what is still open inside it, and nothing else.
        assert_eq!(nesting_depth("<div><span></div><span>"), 2);
        assert_eq!(nesting_depth("<div><span>x</span></div>"), 2);
        // Names are matched ASCII-case-insensitively, as the tokenizer matches them.
        assert_eq!(nesting_depth("<DIV><SPAN></div>"), 2);
        assert_eq!(nesting_depth("<DiV></DIV>"), 1);
        // A formatting element closed from underneath is reinvented there, so its level comes back; the
        // same end tag for a non-formatting element closes everything up to it, as the parser does.
        assert_eq!(nesting_depth(&"<b><div></b>".repeat(10)), 11);
        assert_eq!(nesting_depth(&"<div><span></div>".repeat(100)), 2);
    }

    #[test]
    fn a_table_counts_the_levels_the_parser_inserts() {
        // A `<td>` in table mode builds `<tbody><tr><td>`: four levels for two tags (R3/D87).
        assert_eq!(nesting_depth("<table><td>x</td></table>"), 4);
        assert_eq!(nesting_depth("<table><tr><td>x</td></tr></table>"), 4);
        assert_eq!(
            nesting_depth("<table><tbody><tr><td>x</td></tr></tbody></table>"),
            4
        );
        // A second cell finds the row already open, and a second row the section.
        assert_eq!(nesting_depth("<table><tr><td>a<td>b</table>"), 4);
        assert_eq!(nesting_depth("<table><tr><td>a<tr><td>b</table>"), 4);
        // The implied elements have end tags of their own, which the markup may use.
        assert_eq!(nesting_depth("<table><td>a</td><td>b</td></table>"), 4);
        // Nesting a table inside a cell nests the whole four levels again.
        assert_eq!(nesting_depth(&"<table><td>".repeat(2)), 8);
        // Outside a table a cell is a tag like any other: one level, the safe direction.
        assert_eq!(nesting_depth("<div><td><div>"), 3);
        assert_eq!(nesting_depth("<table><tr><td>a</td></tr></table><td>"), 4);
    }

    #[test]
    fn the_scan_stops_at_the_cap() {
        // Past the limit the answer is the saturated one, not the page's real depth: counting the rest of
        // a 32 MiB page is what the early return exists to avoid (R2/D87).
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH)), MAX_DEPTH);
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH + 1)), TOO_DEEP);
        assert_eq!(nesting_depth(&"<div>".repeat(50_000)), TOO_DEEP);
        assert_eq!(nesting_depth(&"<table><td>".repeat(50_000)), TOO_DEEP);
    }

    #[test]
    fn every_raw_text_element_hides_the_tags_inside_it() {
        for name in [
            "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
        ] {
            // The `</div>` inside is text, not the end of the div the raw text sits in.
            let html = format!("<div><{name}></div></{name}>");
            assert_eq!(nesting_depth(&html), 2, "{html}");
        }
        // The search for the end tag is ASCII-case-insensitive, on the bytes themselves.
        assert_eq!(nesting_depth("<div><XMP></div></XMP>"), 2);
        // `<plaintext>` has no end tag: it takes the rest of the document as text.
        assert_eq!(nesting_depth("<div><plaintext></div><div>"), 2);
    }

    #[test]
    fn the_boundary_is_exactly_the_limit() {
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH)), MAX_DEPTH);
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH + 1)), MAX_DEPTH + 1);
        // Unclosed tags count, which is the over-estimate the module doc describes.
        assert_eq!(nesting_depth("<p><p><p>"), 3);
    }

    #[test]
    fn the_refusal_names_the_limit_and_is_a_flat_page() {
        // `build_page` passes what the scan answered, which past the limit is [`TOO_DEEP`]: the page says
        // "more than the limit" because the exact depth is what the early return stopped counting.
        let page = refusal(TOO_DEEP);
        assert!(page.contains("nests too deeply"), "{page}");
        assert!(page.contains(&MAX_DEPTH.to_string()), "{page}");
        assert!(page.contains("more than 8192"), "{page}");
        assert!(nesting_depth(&page) <= 4, "the refusal itself is shallow");
    }
}
