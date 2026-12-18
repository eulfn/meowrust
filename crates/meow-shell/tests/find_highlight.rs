//! Find in page highlights the match it moves to: each Enter selects that match's text, so the page
//! shows where it is (blitz-dom paints a selection) and Ctrl+C copies it. Read back window-free with
//! `get_selected_text`, the same text the copy takes. Enter steps from the match it is on, so matches
//! that share a line, or a page too short to scroll, still cycle.

use blitz_dom::Document;
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::find::{find_after, select_match};
use meow_shell::page::PageDoc;

fn page(body: &str) -> PageDoc {
    let mut page = build_page(
        &format!("<!doctype html><meta charset=utf-8><body style='margin:0'>{body}</body>"),
        "file:///tmp/find-highlight.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    page
}

/// Play Enter once per entry of the answer, as `Shell::run_find` does, and give back each step's
/// count and the selected text after it.
fn enters(page: &mut PageDoc, needle: &str, n: usize) -> Vec<(Option<usize>, Option<String>)> {
    let mut current = None;
    let mut out = Vec::new();
    for _ in 0..n {
        let step =
            find_after(&page.inner(), needle, page.viewport_scroll().y, current).expect("a step");
        page.scroll_viewport_by(0.0, step.scroll_delta);
        select_match(&mut page.inner_mut(), step.found.as_ref(), needle);
        current = step.index.map(|i| i - 1);
        out.push((step.index, page.inner().get_selected_text()));
    }
    out
}

fn texts(steps: &[(Option<usize>, Option<String>)]) -> Vec<String> {
    steps
        .iter()
        .map(|(i, t)| format!("{}:{}", i.unwrap_or(0), t.as_deref().unwrap_or("-")))
        .collect()
}

#[test]
fn the_match_found_is_selected_with_its_own_case() {
    let mut page = page("<p>alpha Needle beta</p>");
    assert_eq!(texts(&enters(&mut page, "needle", 1)), ["1:Needle"]);
}

#[test]
fn matches_on_one_line_cycle_and_each_is_selected_in_turn() {
    let mut page = page("<p>one <b>NEEDLE</b> and Needle two needle</p>");
    assert_eq!(
        texts(&enters(&mut page, "needle", 4)),
        ["1:NEEDLE", "2:Needle", "3:needle", "1:NEEDLE"]
    );
}

#[test]
fn collapsed_whitespace_and_later_paragraphs_still_select_the_right_text() {
    let mut page = page("<p>a    lot\n   of space Needle</p><p>x <i>y</i> NeEdLe</p>");
    assert_eq!(
        texts(&enters(&mut page, "needle", 2)),
        ["1:Needle", "2:NeEdLe"]
    );
}

#[test]
fn a_non_ascii_match_selects_the_characters_it_matched() {
    let mut page = page("<p>une ÉCOLE et une école</p>");
    assert_eq!(
        texts(&enters(&mut page, "école", 2)),
        ["1:ÉCOLE", "2:école"]
    );
}

#[test]
fn a_search_with_no_match_clears_the_highlight() {
    let mut page = page("<p>alpha Needle beta</p>");
    enters(&mut page, "needle", 1);
    assert_eq!(texts(&enters(&mut page, "absent", 1)), ["0:-"]);
}
