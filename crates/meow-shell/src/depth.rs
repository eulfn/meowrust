//! How deeply a document may nest (S10/D61).
//!
//! Building, styling and laying out a tree are recursive per level — in blitz, stylo and taffy, not in
//! our code — so a page nested tens of thousands of elements deep runs out of stack however large the
//! stack is. The window thread already has 256 MiB (`main.rs`), which moved the abort from about 450
//! levels (an 8 MiB stack) into the tens of thousands but not out of reach: measured on this build
//! (debug, 256 MiB, the same work the window does — parse, style, layout, two resolves), 12 000 nested
//! `<div>` complete (about 108 s) and 20 000 abort with "has overflowed its stack". So the shell refuses
//! markup past [`MAX_DEPTH`] *before* the parser builds the tree, and says why.
//!
//! The scan is a conservative upper bound on the depth the parser will build, from the markup alone: a
//! running count of start tags that are neither void nor self-closing, one level less per end tag, and
//! nothing counted inside `<script>`, `<style>`, `<textarea>`, `<title>` or `<plaintext>` (where a `<div>`
//! is text, not an element). It over-counts where the parser implies or reparents (`<p><p><p>` counts 3
//! and builds a flat tree), which is the safe direction: the guard refuses absurd markup and never
//! deepens what it lets through. A script that builds a deep DOM is a different path and not covered
//! here (`KNOWN_ISSUES`).

/// The deepest markup nesting the shell parses. Between the two measurements above with room on both
/// sides, and far above anything a page has a reason to build (browsers stop nested markup at 512).
pub const MAX_DEPTH: usize = 8192;

/// Elements that never open a nesting level.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elements whose content is text to the tokenizer, so tags inside them count for nothing.
const RAW_TEXT: [&str; 5] = ["script", "style", "textarea", "title", "plaintext"];

/// The deepest nesting `html` can produce, as an upper bound (see the module doc).
pub fn nesting_depth(html: &str) -> usize {
    let bytes = html.as_bytes();
    let mut at = 0;
    let mut depth = 0usize;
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
            depth = depth.saturating_sub(1);
            at = past_gt(bytes, at);
            continue;
        }
        let Some(name) = tag_name(bytes, at + 1) else {
            // A `<` that is not a tag (`a < b`): text, skip it.
            at += 1;
            continue;
        };
        let end = past_gt(bytes, at);
        let self_closing = end >= 2 && bytes[end - 2] == b'/';
        let name = name.to_ascii_lowercase();
        at = end;
        if self_closing || VOID.contains(&name.as_str()) {
            continue;
        }
        depth += 1;
        deepest = deepest.max(depth);
        if RAW_TEXT.contains(&name.as_str()) {
            at = skip_raw_text(bytes, at, &name);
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

/// The element name opening at `at`, if the bytes there start one: a letter, then name characters.
fn tag_name(bytes: &[u8], at: usize) -> Option<String> {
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
    std::str::from_utf8(&bytes[at..end]).ok().map(str::to_owned)
}

/// The index of the `</name` that closes a raw-text element opened before `at`, so its content is
/// skipped; the end of the input when there is none (`<plaintext>` never closes).
fn skip_raw_text(bytes: &[u8], at: usize, name: &str) -> usize {
    let close = format!("</{name}");
    let lowered = String::from_utf8_lossy(&bytes[at..]).to_ascii_lowercase();
    match lowered.find(&close) {
        Some(offset) => at + offset,
        None => bytes.len(),
    }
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
        // Void and self-closing elements open nothing.
        assert_eq!(nesting_depth("<div><br><img src=x><hr></div>"), 1);
        assert_eq!(nesting_depth("<div><custom/></div>"), 1);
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
