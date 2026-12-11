//! Find in page (Alpha gap 10): the window-free step behind Ctrl+F, driven at a fixed viewport.
//! A tall page's matches are visited in turn by feeding each returned scroll back into the next step.

use blitz_dom::Document;
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::find::{FindStep, find_step};
use meow_shell::page::PageDoc;

fn page(html: &str) -> PageDoc {
    let mut page = build_page(
        &format!("<!doctype html><meta charset=utf-8>{html}"),
        "file:///tmp/find-scroll.html",
        None,
    );
    page.viewport_mut().window_size = (320, 200);
    page.resolve_frame(Timestamp::ZERO);
    page
}

/// Three matches 400 px apart on a page far taller than the 200 px viewport.
fn tall_page() -> PageDoc {
    let mut html = String::from("<html><body>");
    for n in 1..=3 {
        html.push_str(&format!(
            "<div style='height:400px'></div><p>needle {n}</p>"
        ));
    }
    html.push_str("<div style='height:400px'></div></body></html>");
    page(&html)
}

#[test]
fn enter_cycles_through_three_matches_and_wraps_to_the_first() {
    let mut page = tall_page();
    let mut scroll = page.viewport_scroll().y;
    for expected in [Some(1), Some(2), Some(3), Some(1)] {
        let step = find_step(&page.inner(), "needle", scroll).expect("a step");
        assert_eq!(step.index, expected, "scroll={scroll}, {step:?}");
        assert_eq!(step.total_label, "3", "{step:?}");
        assert!(
            step.scroll_delta.abs() > 0.5,
            "a step must move the viewport: {step:?}"
        );
        page.scroll_viewport_by(0.0, step.scroll_delta);
        scroll = page.viewport_scroll().y;
    }
}

#[test]
fn a_match_above_the_viewport_is_reached_by_wrapping() {
    let mut page = tall_page();
    // Put the viewport below every match, so none is strictly below the current scroll.
    page.scroll_viewport_by(0.0, -10_000.0);
    let scroll = page.viewport_scroll().y;
    let step = find_step(&page.inner(), "needle", scroll).expect("a step");
    assert_eq!(
        step.index,
        Some(1),
        "the first match wraps: scroll={scroll}"
    );
    assert_eq!(step.total_label, "3");
    assert!(step.scroll_delta.abs() > 0.5, "{step:?}");
}

#[test]
fn a_needle_with_no_match_has_no_index_and_a_zero_of_zero_status() {
    let page = tall_page();
    let step = find_step(&page.inner(), "absent", 0.0).expect("a step");
    assert_eq!(step.index, None);
    assert_eq!(step.total_label, "0");
    assert_eq!(step.scroll_delta, 0.0);
    assert_eq!(status(&step), "0/0");
}

#[test]
fn matching_is_ascii_case_insensitive_and_skips_script_and_style() {
    let page = page(
        "<html><head><style>.needle{color:red}</style><script>var needle=1;</script></head>\
         <body><div style='height:400px'></div><p>NEEDLE</p>\
         <div style='height:400px'></div><p>needle</p></body></html>",
    );
    let step = find_step(&page.inner(), "needle", 0.0).expect("a step");
    assert_eq!(step.index, Some(1));
    assert_eq!(
        step.total_label, "2",
        "script and style text is not page content"
    );
}

#[test]
fn an_empty_needle_has_no_step_at_all() {
    let page = tall_page();
    assert!(find_step(&page.inner(), "", 0.0).is_none());
}

/// The status count `run_find` shows, so the no-match case is proved as `0/0`.
fn status(step: &FindStep) -> String {
    format!("{}/{}", step.index.unwrap_or(0), step.total_label)
}
