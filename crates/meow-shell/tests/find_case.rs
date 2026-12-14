//! Find in page, case: Unicode case-insensitive when either side is non-ASCII, with offsets into
//! the original text (the ASCII path and its byte offsets unchanged).

use blitz_dom::Document;
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::find::{TextMatch, find_matches};
use meow_shell::page::PageDoc;

fn page(html: &str) -> PageDoc {
    let mut page = build_page(
        &format!("<!doctype html><meta charset=utf-8>{html}"),
        "file:///tmp/find-case.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    page
}

/// The original text of each match's node and the match offset, in document order.
fn matches(page: &PageDoc, needle: &str) -> Vec<(String, usize)> {
    let doc = page.inner();
    find_matches(&doc, needle)
        .into_iter()
        .map(|m: TextMatch| {
            let text = doc
                .get_node(m.node)
                .unwrap()
                .text_data()
                .unwrap()
                .content
                .clone();
            (text, m.offset)
        })
        .collect()
}

#[test]
fn a_non_ascii_needle_matches_case_insensitively_with_an_offset_into_the_original() {
    let doc = page("<p>x ÅNGSTRÖM</p>");
    assert_eq!(
        matches(&doc, "ångström"),
        [("x ÅNGSTRÖM".to_owned(), 2)],
        "ångström must find ÅNGSTRÖM at the original byte offset"
    );
    let doc = page("<p>ärger</p>");
    assert_eq!(
        matches(&doc, "ÄRGER"),
        [("ärger".to_owned(), 0)],
        "the needle is folded too"
    );
}

#[test]
fn an_ascii_needle_keeps_its_offsets_into_the_original() {
    let doc = page("<p>needle, NEEDLE</p>");
    assert_eq!(
        matches(&doc, "Needle"),
        [
            ("needle, NEEDLE".to_owned(), 0),
            ("needle, NEEDLE".to_owned(), 8)
        ]
    );
}

#[test]
fn a_non_ascii_needle_with_no_match_is_empty() {
    let doc = page("<p>Ångström</p>");
    assert!(matches(&doc, "ångströmm").is_empty());
    assert!(matches(&page("<p>needle</p>"), "ångström").is_empty());
}

#[test]
fn non_content_text_is_still_skipped() {
    let doc = page(
        "<html><head><style>.ångström{}</style><script>var ångström=1;</script></head>\
         <body><p>ÅNGSTRÖM</p></body></html>",
    );
    assert_eq!(matches(&doc, "ångström"), [("ÅNGSTRÖM".to_owned(), 0)]);
}
