//! Find in page (ALPHA gap 10): `find_step` is the one step Ctrl+F plays — the count label reads
//! from it and `Shell::run_find` applies nothing but its `scroll_delta` — so pinning it window-free
//! also pins what a person pressing Ctrl+F sees and where the viewport lands. The key path's suites
//! (`find_scroll.rs`, `find_case.rs`, `find_cap.rs`) drive the same function; this file states the
//! count, the wraps and the target in terms those suites do not.

use blitz_dom::Document;
use blitz_traits::time::Timestamp;
use meow_shell::build_document;
use meow_shell::build_page;
use meow_shell::find::{MAX_MATCHES, find_matches, find_step, match_y};
use meow_shell::page::PageDoc;

fn page(html: &str) -> PageDoc {
    let mut page = build_page(
        &format!("<!doctype html><meta charset=utf-8>{html}"),
        "file:///tmp/find-step.html",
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

/// The count Ctrl+F's title shows for a step: `index/total_label`, `0/…` when nothing matched.
fn status(step: &meow_shell::find::FindStep) -> String {
    format!("{}/{}", step.index.unwrap_or(0), step.total_label)
}

/// Enter cycles 1→2→3→1, and the title says `1/3` … `3/3` at each step, then `1/3` again.
#[test]
fn three_matches_step_one_two_three_one_with_their_count() {
    let mut page = tall_page();
    let mut scroll = page.viewport_scroll().y;
    for expected in ["1/3", "2/3", "3/3", "1/3"] {
        let step = find_step(&page.inner(), "needle", scroll).expect("a step");
        assert_eq!(status(&step), expected, "scroll={scroll}, {step:?}");
        page.scroll_viewport_by(0.0, step.scroll_delta);
        scroll = page.viewport_scroll().y;
    }
}

/// The only match is above the viewport: a search started below it wraps back up to it.
#[test]
fn a_search_started_below_the_first_match_wraps_to_it() {
    let mut page = page(
        "<html><body><div style='height:400px'></div><p>needle</p>\
         <div style='height:400px'></div></body></html>",
    );
    page.scroll_viewport_by(0.0, -500.0);
    let scroll = page.viewport_scroll().y;
    let ys = find_matches(&page.inner(), "needle")
        .iter()
        .map(|found| match_y(&page.inner(), found))
        .collect::<Vec<_>>();
    assert!(
        ys.iter().all(|&y| y < scroll),
        "the match is not above the viewport: scroll={scroll}, ys={ys:?}"
    );
    let step = find_step(&page.inner(), "needle", scroll).expect("a step");
    assert_eq!(status(&step), "1/1", "{step:?}");
    assert!(
        step.scroll_delta > 0.0,
        "the wrap must move the viewport up: {step:?}"
    );
}

/// Every match is above the viewport at the bottom of the page: the wrap goes back to the top.
#[test]
fn a_search_from_the_bottom_wraps_to_the_top() {
    let mut page = tall_page();
    page.scroll_viewport_by(0.0, -10_000.0);
    let scroll = page.viewport_scroll().y;
    let ys = find_matches(&page.inner(), "needle")
        .iter()
        .map(|found| match_y(&page.inner(), found))
        .collect::<Vec<_>>();
    assert!(
        ys.iter().all(|&y| y < scroll),
        "not every match is above the viewport: scroll={scroll}, ys={ys:?}"
    );
    let step = find_step(&page.inner(), "needle", scroll).expect("a step");
    assert_eq!(status(&step), "1/3", "{step:?}");
    assert!(
        step.scroll_delta > 0.0,
        "the wrap must move the viewport up: {step:?}"
    );
}

/// A miss is a step with no index and the `0/0` status, and no scroll at all.
#[test]
fn a_miss_answers_none_and_says_zero_of_zero() {
    let page = tall_page();
    let step = find_step(&page.inner(), "absent", page.viewport_scroll().y).expect("a step");
    assert_eq!(step.index, None);
    assert_eq!(step.total_label, "0");
    assert_eq!(status(&step), "0/0");
    assert_eq!(step.scroll_delta, 0.0);
}

/// The step's scroll is the one Ctrl+F applies: the first match below the viewport is put 24 px
/// below the viewport top, at the `match_y` the step was computed from.
#[test]
fn a_match_below_the_viewport_yields_the_scroll_that_reaches_it() {
    let mut page = tall_page();
    let from = page.viewport_scroll().y;
    let first = find_matches(&page.inner(), "needle")[0];
    let y = match_y(&page.inner(), &first);
    let target = (y - 24.0).max(0.0);
    let step = find_step(&page.inner(), "needle", from).expect("a step");
    assert_eq!(step.index, Some(1), "{step:?}");
    assert_eq!(step.scroll_delta, from - target, "{step:?}");
    page.scroll_viewport_by(0.0, step.scroll_delta);
    let scroll = page.viewport_scroll().y;
    assert!(
        (match_y(&page.inner(), &first) - (scroll + 24.0)).abs() < 0.5,
        "the match did not land 24 px below the viewport top: scroll={scroll}"
    );
}

/// A search past the cap is cut at `MAX_MATCHES` and the count says so: `10000+`, never a wrapped or
/// growing number.
#[test]
fn a_search_past_the_cap_reports_plus() {
    let html = format!(
        "<html><body><p>{}</p></body></html>",
        "e ".repeat(MAX_MATCHES + 500)
    );
    let doc = build_document(&html, "", None);
    let step = find_step(&doc.inner(), "e", 0.0).expect("a step");
    assert_eq!(step.total_label, "10000+", "{step:?}");
    assert_eq!(step.index, Some(1), "{step:?}");
}
