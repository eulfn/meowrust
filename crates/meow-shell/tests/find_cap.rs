//! Find in page stops at `MAX_MATCHES` and the title says so (P2-10).

use blitz_dom::Document;
use meow_shell::build_document;
use meow_shell::find::{MAX_MATCHES, count_label, find_matches};

#[test]
fn a_search_with_more_matches_than_the_cap_stops_at_the_cap() {
    let html = format!(
        "<html><body><p>{}</p></body></html>",
        "e ".repeat(MAX_MATCHES + 500)
    );
    let doc = build_document(&html, "", None);
    let doc = doc.inner();
    assert_eq!(find_matches(&doc, "e").len(), MAX_MATCHES);
}

#[test]
fn a_search_under_the_cap_is_not_cut() {
    let doc = build_document("<html><body><p>e e e</p></body></html>", "", None);
    let doc = doc.inner();
    assert_eq!(find_matches(&doc, "e").len(), 3);
}

#[test]
fn the_count_says_plus_once_the_cap_was_hit() {
    assert_eq!(count_label(3), "3");
    assert_eq!(count_label(MAX_MATCHES - 1), (MAX_MATCHES - 1).to_string());
    assert_eq!(count_label(MAX_MATCHES), "10000+");
}
