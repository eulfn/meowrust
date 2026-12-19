//! A wheel turn reaches page listeners as a `wheel` event before the page scrolls: maps zoom with it,
//! carousels and full-page scrollers move by it, and a page that cancels it keeps the viewport where
//! it was. Window-free, with synthetic wheel events like `wheel_scroll.rs`.

use blitz_dom::Document;
use blitz_traits::events::{
    BlitzWheelDelta, BlitzWheelEvent, BlitzWheelPhase, BlitzWheelSource, PointerCoords, UiEvent,
    UiEventData,
};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

fn page(script: &str) -> PageDoc {
    let html = format!(
        "<!doctype html><body style=\"margin:0\"><p id=log></p><div id=pad style=\"height:4000px\"></div>\
         <script>var log = function (s) {{ document.getElementById('log').textContent += s + ';'; }};{script}</script></body>"
    );
    let mut doc = build_page(&html, "http://example.com/wheel.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn log(doc: &PageDoc) -> String {
    let n = doc.get_element_by_id("log").expect("element");
    doc.get_node(n).expect("node").text_content()
}

/// Move the pointer over the pad: blitz-dom aims a wheel event at the element under the pointer.
fn hover_pad(doc: &mut PageDoc) {
    let node = doc.get_element_by_id("pad").unwrap();
    let event = doc
        .get_node(node)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
}

/// One wheel event over the pad, `delta` as blitz-shell builds it from winit's.
fn wheel(doc: &mut PageDoc, delta: BlitzWheelDelta) {
    let coords = PointerCoords {
        page_x: 100.0,
        page_y: 300.0,
        screen_x: 100.0,
        screen_y: 300.0,
        client_x: 100.0,
        client_y: 300.0,
    };
    let event = BlitzWheelEvent {
        delta,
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
fn a_wheel_turn_down_fires_wheel_with_a_positive_delta_y_that_bubbles() {
    let mut doc = page(
        "document.getElementById('pad').addEventListener('wheel', function (e) {\
           log('pad:' + (e instanceof WheelEvent) + ':' + (e instanceof MouseEvent) + ':' + (e.deltaY > 0)\
             + ':' + e.deltaX + ':' + e.deltaMode + ':' + e.clientX); });\
         addEventListener('wheel', function (e) { log('win:' + e.target.id); });",
    );
    hover_pad(&mut doc);
    wheel(&mut doc, BlitzWheelDelta::Lines(0.0, -3.0));
    assert_eq!(
        log(&doc),
        "pad:true:true:true:0:0:100;win:pad;",
        "{:?}",
        doc.take_js_errors()
    );
    assert!(
        doc.viewport_scroll().y > 0.0,
        "an uncancelled wheel still scrolls"
    );
}

#[test]
fn a_cancelled_wheel_does_not_scroll_the_page() {
    let mut doc = page(
        "addEventListener('wheel', function (e) { e.preventDefault(); log('held'); }, { passive: false });",
    );
    wheel(&mut doc, BlitzWheelDelta::Lines(0.0, -3.0));
    assert_eq!(log(&doc), "held;");
    assert_eq!(doc.viewport_scroll().y, 0.0);
}

#[test]
fn a_pixel_delta_is_passed_on_as_pixels() {
    let mut doc =
        page("addEventListener('wheel', function (e) { log(e.deltaX + ',' + e.deltaY); });");
    wheel(&mut doc, BlitzWheelDelta::Pixels(-12.0, -40.0));
    assert_eq!(log(&doc), "12,40;");
}

#[test]
fn a_wheel_event_can_be_built_by_a_script() {
    let mut doc = page(
        "var w = new WheelEvent('wheel', { deltaY: 5, deltaMode: WheelEvent.DOM_DELTA_LINE, bubbles: true });\
         log(w.deltaY + ':' + w.deltaMode + ':' + w.deltaZ + ':' + w.bubbles);",
    );
    let _ = &mut doc;
    assert_eq!(log(&doc), "5:1:0:true;");
}
