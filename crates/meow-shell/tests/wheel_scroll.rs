//! A wheel scroll is blitz-shell's, but the page still hears it: the viewport a wheel moved fires one
//! `scroll` event at the document and window with the new `scrollY`, as the shell's own key scrolls
//! do. A wheel that moves nothing fires nothing, and a move the shell did not make itself (a fling
//! blitz-dom animates between frames) is reported once, on the frame after it.

use blitz_dom::Document;
use blitz_traits::events::{
    BlitzWheelDelta, BlitzWheelEvent, BlitzWheelPhase, BlitzWheelSource, PointerCoords, UiEvent,
    UiEventData,
};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{LinkNav, Scroll};
use meow_shell::page::PageDoc;

const PAGE: &str = "<!doctype html><body style=\"margin:0;font:16px monospace\"><p id=count>0</p>\
     <p id=y></p><div style=\"height:4000px\"></div><script>\
     var count = 0;\
     addEventListener('scroll', function () {\
       count += 1;\
       document.getElementById('count').textContent = String(count);\
       document.getElementById('y').textContent = String(scrollY); });\
     </script></body>";

fn page() -> PageDoc {
    let mut doc = build_page(PAGE, "http://example.com/dir/wheel.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn text(doc: &PageDoc, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).expect("node").text_content()
}

/// One notch-style wheel event of `lines` lines, as blitz-shell builds it from winit's.
fn wheel(doc: &mut PageDoc, lines: f64) {
    let coords = PointerCoords {
        page_x: 100.0,
        page_y: 100.0,
        screen_x: 100.0,
        screen_y: 100.0,
        client_x: 100.0,
        client_y: 100.0,
    };
    let event = BlitzWheelEvent {
        delta: BlitzWheelDelta::Lines(0.0, lines),
        phase: BlitzWheelPhase::Moved,
        source: BlitzWheelSource::Wheel,
        coords,
        buttons: Default::default(),
        mods: Default::default(),
        element: Default::default(),
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::Wheel(event)));
}

#[test]
fn a_wheel_scroll_fires_one_scroll_event_with_the_new_offset() {
    let mut doc = page();
    wheel(&mut doc, -3.0);
    let y = doc.viewport_scroll().y;
    assert!(y > 0.0, "the wheel did not move the viewport");
    assert_eq!(text(&doc, "count"), "1");
    assert_eq!(text(&doc, "y"), format!("{y}"));

    wheel(&mut doc, -3.0);
    assert!(doc.viewport_scroll().y > y);
    assert_eq!(text(&doc, "count"), "2");
}

#[test]
fn a_wheel_that_moves_nothing_fires_nothing() {
    let mut doc = page();
    wheel(&mut doc, 3.0);
    assert_eq!(doc.viewport_scroll().y, 0.0);
    assert_eq!(text(&doc, "count"), "0");
}

#[test]
fn a_key_scroll_after_a_wheel_scroll_is_its_own_event() {
    let mut doc = page();
    wheel(&mut doc, -3.0);
    assert!(doc.scroll(Scroll::Pages(1), 600.0));
    assert_eq!(text(&doc, "count"), "2");
    assert!(
        !doc.report_scroll(),
        "a move already reported was reported again"
    );
    assert_eq!(text(&doc, "count"), "2");
}

#[test]
fn a_move_the_shell_did_not_make_is_reported_once() {
    let mut doc = page();
    // blitz-dom counts a wheel's sign: a negative delta moves the page down.
    doc.scroll_viewport_by(0.0, -250.0);
    let y = doc.viewport_scroll().y;
    assert!(y > 0.0);
    assert!(doc.report_scroll());
    assert_eq!(text(&doc, "count"), "1");
    assert_eq!(text(&doc, "y"), format!("{y}"));
    assert!(!doc.report_scroll());
    assert_eq!(text(&doc, "count"), "1");
}
