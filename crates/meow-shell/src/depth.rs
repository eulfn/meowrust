//! How deeply a document may nest (S10/D64; the scan's own rules are D74).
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
//! `<b><div></b>` repeated nests twice as fast as it counts and walks past the guard. Nothing inside
//! `<script>`, `<style>`, `<textarea>`, `<title>`, `<xmp>`, `<iframe>`, `<noembed>`, `<noframes>` or
//! `<plaintext>` is counted (there it is text, not an element). It over-counts where the parser implies or
//! reparents (`<p><p><p>` counts 3 and builds a flat tree) and where foreign content honours `/>`, which is
//! the safe direction: the guard refuses absurd markup and never deepens what it lets through. A script
//! that builds a deep DOM is a different path and not covered here (`KNOWN_ISSUES`).
//!
//! The scan is linear in the page size. It walks the bytes once, and a raw-text element's end tag is found
//! by an in-place ASCII-case-insensitive search; before D74 that search lowercased a copy of the rest of
//! the document for every raw-text element, so a 1 MiB page of `<title></title>` took 337 s to scan.

/// The deepest markup nesting the shell parses. Between the two measurements above with room on both
/// sides, and far above anything a page has a reason to build (browsers stop nested markup at 512).
pub const MAX_DEPTH: usize = 8192;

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
/// element above — so that level comes straight back and the markup can nest without nesting (D74).
const FORMATTING: [&str; 14] = [
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

/// Is `name` one of `set`'s names, ASCII-case-insensitively (the tokenizer's own comparison)?
fn named(set: &[&str], name: &[u8]) -> bool {
    set.iter()
        .any(|member| name.eq_ignore_ascii_case(member.as_bytes()))
}

/// The deepest nesting `html` can produce, as an upper bound (see the module doc).
pub fn nesting_depth(html: &str) -> usize {
    let bytes = html.as_bytes();
    let mut at = 0;
    let mut open: Vec<&[u8]> = Vec::new();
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
            // tokenizer drops) or none open is ignored, so it cannot lower the count.
            if let Some(name) = tag_name(bytes, at + 2)
                && let Some(opened) = open
                    .iter()
                    .rposition(|opened| opened.eq_ignore_ascii_case(name))
            {
                // A formatting element closed from underneath is reinvented inside the element above it,
                // so its level is not lost: `<b><div></b>` × 20 000 nests 20 000 levels deep while the
                // markup's own stack never exceeds 2 (D74).
                let reinvented = opened + 1 < open.len() && named(&FORMATTING, name);
                open.truncate(opened);
                if reinvented {
                    // Level back on; the next push updates the maximum.
                    open.push(name);
                }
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
            continue;
        }
        // `/>` does not close an HTML element — only foreign content honours it — so `<div/>` opens a
        // div, and counting it as open everywhere over-estimates at worst.
        open.push(name);
        deepest = deepest.max(open.len());
        if named(&RAW_TEXT, name) {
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
/// ASCII-case-insensitively, one byte at a time, so the whole scan stays linear (D74).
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
pub fn refusal(nesting: usize) -> String {
    format!(
        "<!doctype html><html><head><title>Page nests too deeply (limit {MAX_DEPTH})</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Page nests too deeply</h1>\
         <p id=\"reason\">This page nests elements {nesting} levels deep. The limit is {MAX_DEPTH}: building, styling \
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
        let page = refusal(20_000);
        assert!(page.contains("nests too deeply"), "{page}");
        assert!(page.contains(&MAX_DEPTH.to_string()), "{page}");
        assert!(page.contains("20000"), "{page}");
        assert!(nesting_depth(&page) <= 4, "the refusal itself is shallow");
    }
}
