//! Scroll events reach the page: `scroll` while something moves and one `scrollend` when it stops,
//! at the document for the viewport and at the element (not bubbling) for a scroll box, for glides and
//! instant moves alike; and an element's smooth `scrollBy` adds up from its glide's target.

use std::time::Instant;

use blitz_dom::Document;
use blitz_traits::events::{
    BlitzWheelDelta, BlitzWheelEvent, BlitzWheelPhase, BlitzWheelSource, UiEvent, UiEventData,
};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{LinkNav, Scroll};
use meow_shell::page::PageDoc;
use meow_shell::smooth_scroll::GLIDE;

/// A page with a 200 px scroll box `#box` holding 3000 px and the button `#in`, listening for scroll
/// events at the box (`b`, `B` for the end) and the document (`d`, `D`).
fn page(script: &str) -> PageDoc {
    let html = format!(
        "<!doctype html><body style=\"margin:0\"><p id=log></p>\
         <div id=box style=\"height:200px;overflow:auto\"><button id=in>in</button>\
           <div style=\"height:3000px\"></div></div>\
         <div style=\"height:4000px\"></div><script>\
         function note(s) {{ var l = document.getElementById('log'); l.textContent += s; }}\
         var bx = document.getElementById('box');\
         bx.addEventListener('scroll', function (e) {{ note(e.bubbles ? '!' : 'b'); }});\
         bx.addEventListener('scrollend', function () {{ note('B'); }});\
         document.addEventListener('scroll', function (e) {{ if (e.target === document) note('d'); }});\
         document.addEventListener('scrollend', function (e) {{ if (e.target === document) note('D'); }});\
         {script}</script></body>"
    );
    let mut doc = build_page(&html, "http://example.com/events.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn log(doc: &PageDoc) -> String {
    let n = doc.get_element_by_id("log").expect("log");
    doc.get_node(n).expect("node").text_content()
}

fn top(doc: &PageDoc, id: &str) -> f64 {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).expect("node").scroll_offset().y
}

fn run_frames(doc: &mut PageDoc, mut now: Instant) {
    for _ in 0..1000 {
        let Some(next) = doc.next_scroll_frame(now) else {
            return;
        };
        now = next;
        doc.advance_scroll(now);
    }
    panic!("the glide never ended");
}

/// A box's glide fires `scroll` at the box while it moves and one `scrollend` at the end, none of
/// them bubbling to the document.
#[test]
fn a_box_glide_fires_scroll_at_the_box_and_one_scrollend() {
    let mut doc = page("");
    let n = doc.get_element_by_id("in").unwrap();
    assert!(doc.set_focus_to(n));
    let t = Instant::now();
    assert!(doc.scroll_smooth(Scroll::Pages(1), 600.0, t));
    run_frames(&mut doc, t);
    let log = log(&doc);
    assert!(log.starts_with('b') && log.ends_with('B'), "{log}");
    assert_eq!(log.matches('B').count(), 1, "{log}");
    assert!(!log.contains('d') && !log.contains('!'), "{log}");
}

/// An instant `scrollTop` fires one `scroll` and one `scrollend` at the box.
#[test]
fn an_instant_box_scroll_fires_scroll_then_scrollend() {
    let mut doc = page("setTimeout(function () { bx.scrollTop = 300; }, 0);");
    doc.tick(Instant::now());
    assert_eq!(log(&doc), "bB");
}

/// An instant `window.scrollTo` fires one `scroll` and one `scrollend` at the document.
#[test]
fn an_instant_window_scroll_fires_scroll_then_scrollend() {
    let mut doc = page("setTimeout(function () { scrollTo(0, 500); }, 0);");
    doc.tick(Instant::now());
    assert_eq!(log(&doc), "dD");
}

fn wheel_at(doc: &mut PageDoc, x: f32, y: f32, delta: BlitzWheelDelta) {
    let mut pointer = doc
        .get_node(doc.get_element_by_id("in").unwrap())
        .unwrap()
        .synthetic_click_event_data(Default::default());
    pointer.coords.client_x = x;
    pointer.coords.client_y = y;
    pointer.coords.page_x = x;
    pointer.coords.page_y = y;
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(pointer.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::Wheel(BlitzWheelEvent {
        delta,
        phase: BlitzWheelPhase::Moved,
        source: BlitzWheelSource::Wheel,
        coords: pointer.coords,
        buttons: Default::default(),
        mods: Default::default(),
        element: Default::default(),
    })));
}

/// A pixel wheel moves at once: over the box the box hears `scroll` then `scrollend`, over the page
/// the document does.
#[test]
fn a_pixel_wheel_fires_scroll_then_scrollend_where_it_moved() {
    let mut doc = page("");
    wheel_at(&mut doc, 50.0, 60.0, BlitzWheelDelta::Pixels(0.0, -40.0));
    assert_eq!(log(&doc), "bB");

    let mut doc = page("");
    wheel_at(&mut doc, 50.0, 400.0, BlitzWheelDelta::Pixels(0.0, -40.0));
    assert_eq!(log(&doc), "dD");
}

/// Two smooth `scrollBy`s on a box in a row add up: the second counts from where the first glide is
/// going, not from where the box stands.
#[test]
fn smooth_box_scroll_bys_add_up_from_the_running_target() {
    let mut doc = page(
        "setTimeout(function () { bx.scrollBy({ top: 100, behavior: 'smooth' });\
           bx.scrollBy({ top: 100, behavior: 'smooth' }); }, 0);",
    );
    doc.tick(Instant::now());
    assert!(
        doc.next_scroll_frame(Instant::now()).is_some(),
        "nothing glided"
    );
    run_frames(&mut doc, Instant::now() + GLIDE);
    assert_eq!(top(&doc, "box"), 200.0);
}

/// However many instant scrolls one script makes, its box hears one `scroll` and one `scrollend`.
#[test]
fn a_loop_of_instant_box_scrolls_fires_one_pair() {
    let mut doc = page(
        "setTimeout(function () { for (var i = 0; i < 1000; i++) bx.scrollTop = (i % 2) * 300;\
           bx.scrollTop = 300; }, 0);",
    );
    doc.tick(Instant::now());
    assert_eq!(log(&doc), "bB");
}

/// A loop of smooth ones starts one glide, whose first frame is one `scroll`.
#[test]
fn a_loop_of_smooth_box_scrolls_fires_one_scroll() {
    let mut doc = page(
        "setTimeout(function () { for (var i = 0; i < 1001; i++)\
           bx.scrollBy({ top: i % 2 ? -100 : 100, behavior: 'smooth' }); }, 0);",
    );
    doc.tick(Instant::now());
    assert_eq!(log(&doc), "b");
}

/// Glides many boxes start in one tick share its clock: starting one takes no further sample of the
/// others, so each box hears one `scroll` that tick.
#[test]
fn boxes_that_start_together_each_fire_one_scroll() {
    let mut doc = page(
        "setTimeout(function () { for (var i = 0; i < 40; i++) {\
           var b = document.createElement('div'); b.className = 'many';\
           b.style.cssText = 'height:20px;overflow:auto';\
           b.innerHTML = '<div style=\"height:900px\"></div>';\
           b.addEventListener('scroll', function () { note('m'); });\
           document.body.appendChild(b); } }, 0);\
         setTimeout(function () { document.querySelectorAll('.many').forEach(function (b) {\
           b.scrollTo({ top: 800, behavior: 'smooth' }); }); }, 50);",
    );
    let t = Instant::now();
    doc.tick(t);
    doc.resolve_frame(Timestamp::ZERO);
    doc.tick(t + GLIDE);
    assert_eq!(log(&doc).matches('m').count(), 40, "{}", log(&doc));
}

/// An instant scroll followed by a smooth one to where the box already stands starts no glide: the
/// page still hears the instant move and its end.
#[test]
fn an_instant_scroll_is_heard_when_the_smooth_one_after_it_has_nowhere_to_go() {
    let mut doc = page(
        "setTimeout(function () { bx.scrollTop = 300;\
           bx.scrollTo({ top: 300, behavior: 'smooth' }); }, 0);",
    );
    doc.tick(Instant::now());
    assert_eq!(log(&doc), "bB");
}

/// A box a listener took out of the document hears nothing more.
#[test]
fn a_box_taken_out_by_a_listener_hears_no_scrollend() {
    let mut doc = page(
        "bx.addEventListener('scroll', function () { bx.remove(); });\
         setTimeout(function () { bx.scrollTop = 300; }, 0);",
    );
    doc.tick(Instant::now());
    assert_eq!(log(&doc), "b");
}
