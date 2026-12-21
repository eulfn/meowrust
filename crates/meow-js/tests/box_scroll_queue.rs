//! A box holds one pending scroll: the queue of element scrolls the shell takes once per tick stays
//! bounded however often a script scrolls, and what is kept is what the calls add up to.

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use blitz_traits::time::Timestamp;
use meow_js::BoxScroll;

/// The scrolls left for the shell after `script` ran on a laid-out page of 80 scroll boxes, `b0` up,
/// each 50 px high around 5000 px, and the text the script left in `#out`.
fn run(script: &str) -> (Vec<BoxScroll>, String) {
    let boxes: String = (0..80)
        .map(|i| {
            format!("<div id=b{i} style=\"height:50px;overflow:auto\"><div style=\"height:5000px\"></div></div>")
        })
        .collect();
    let html = format!(
        "<!doctype html><body>{boxes}<i id=out></i><script>\
         var box = function (i) {{ return document.getElementById('b' + i); }};\
         var out = function (s) {{ document.getElementById('out').textContent = s; }};\
         {script}</script></body>"
    );
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    doc.set_viewport(Viewport::new(800, 600, 1.0, ColorScheme::Light));
    doc.resolve_frame(Timestamp::ZERO);
    let (js, errs) = meow_js::start(&mut doc, None);
    assert!(errs.is_empty(), "{errs:?}");
    let scrolls = js.expect("an engine").take_box_scrolls();
    let id = doc.get_element_by_id("out").expect("out");
    let text = doc.get_node(id).expect("node").text_content();
    (scrolls, text)
}

/// A loop over one box leaves one entry, holding the last offset and that the box moved.
#[test]
fn a_loop_of_instant_scrolls_leaves_one_entry() {
    let (scrolls, _) = run("for (var i = 0; i < 2000; i++) box(0).scrollTop = i % 50;");
    assert_eq!(scrolls.len(), 1);
    assert_eq!(scrolls[0].y, 49.0);
    assert!(scrolls[0].moved && !scrolls[0].smooth);
}

/// Past the cap a smooth scroll moves its box at once, so none is lost.
#[test]
fn a_smooth_scroll_past_the_cap_moves_its_box_at_once() {
    let (scrolls, out) = run(
        "for (var i = 0; i < 80; i++) box(i).scrollTo({ top: 5, behavior: 'smooth' });\
         box(78).scrollBy({ top: 7, behavior: 'smooth' });\
         out([box(0).scrollTop, box(78).scrollTop, box(79).scrollTop].join());",
    );
    assert_eq!(scrolls.len(), 64);
    assert_eq!(out, "0,12,5");
}

/// Smooth `scrollBy`s in a row are one entry with their sum, onto a waiting smooth offset too.
#[test]
fn smooth_distances_add_up_in_one_entry() {
    let (scrolls, _) = run(
        "for (var i = 0; i < 100; i++) box(0).scrollBy({ top: 3, behavior: 'smooth' });\
         box(1).scrollTo({ top: 40, behavior: 'smooth' });\
         box(1).scrollBy({ top: 5, behavior: 'smooth' });\
         box(2).scrollTo({ top: 1e6, behavior: 'smooth' });\
         box(2).scrollBy({ top: -100, behavior: 'smooth' });",
    );
    assert_eq!(scrolls.len(), 3);
    assert!(scrolls[0].by && scrolls[0].y == 300.0, "{scrolls:?}");
    assert!(!scrolls[1].by && scrolls[1].y == 45.0, "{scrolls:?}");
    // From the box's end, not from the offset past it that the page named.
    assert!(!scrolls[2].by && scrolls[2].y == 4850.0, "{scrolls:?}");
}

/// A distance after an instant scroll counts from where that scroll left the box, and the entry still
/// says the box moved.
#[test]
fn a_distance_after_an_instant_scroll_counts_from_where_it_landed() {
    let (scrolls, _) =
        run("box(0).scrollTop = 100; box(0).scrollBy({ top: 20, behavior: 'smooth' });");
    assert_eq!(scrolls.len(), 1);
    let s = scrolls[0];
    assert!(s.smooth && s.moved && !s.by && s.y == 120.0, "{s:?}");
}

/// `scrollIntoView` queues its box through the same entry.
#[test]
fn a_loop_of_scroll_into_view_leaves_one_entry() {
    let (scrolls, _) = run(
        "for (var i = 0; i < 51; i++) box(0).firstChild.scrollIntoView({ block: i % 2 ? 'start' : 'end' });",
    );
    assert_eq!(scrolls.len(), 1);
    assert!(scrolls[0].moved && scrolls[0].y == 4950.0, "{scrolls:?}");
}
