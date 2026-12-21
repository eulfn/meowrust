//! Box scrolls glide: an element's own scroll container glides as the viewport does, for a scroll key
//! while focus is inside it, a script's `behavior: 'smooth'` on the element, and a wheel turned in
//! lines over it. These tests drive the loop's frame clock by hand.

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

/// A page taller than the window with a 200 px scroll box at its top, `#outer`, which holds a
/// 300 px box `#inner` among 3000 px of its own content; `#inner` holds 2000 px and the button `#in`.
fn page(script: &str) -> PageDoc {
    let html = format!(
        "<!doctype html><body style=\"margin:0\">\
         <div id=outer style=\"height:200px;overflow:auto\">\
           <div id=inner style=\"height:150px;overflow:auto\">\
             <button id=in>in</button><div style=\"height:2000px\"></div>\
             <p id=deep style=\"height:20px\">deep</p><div style=\"height:500px\"></div>\
           </div>\
           <div style=\"height:3000px\"></div>\
         </div>\
         <div style=\"height:4000px\"></div><script>{script}</script></body>"
    );
    let mut doc = build_page(&html, "http://example.com/box.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

fn top(doc: &PageDoc, id: &str) -> f64 {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).expect("node").scroll_offset().y
}

fn focus(doc: &mut PageDoc, id: &str) {
    let n = doc.get_element_by_id(id).expect("element");
    assert!(doc.set_focus_to(n));
}

/// Run the loop's frames from `now` until no glide asks for one; returns where it stopped.
fn run_frames(doc: &mut PageDoc, mut now: Instant) -> Instant {
    for _ in 0..1000 {
        let Some(next) = doc.next_scroll_frame(now) else {
            return now;
        };
        now = next;
        doc.advance_scroll(now);
    }
    panic!("the glide never ended");
}

/// A scroll key with focus inside a box glides that box, not the page.
#[test]
fn a_scroll_key_inside_a_box_glides_the_box() {
    let mut doc = page("");
    focus(&mut doc, "in");
    let t0 = Instant::now();
    assert!(doc.scroll_smooth(Scroll::Lines(3), 600.0, t0));
    let first = top(&doc, "inner");
    assert!(doc.next_scroll_frame(t0).is_some(), "the box jumped");
    run_frames(&mut doc, t0);
    let end = top(&doc, "inner");
    assert!(first > 0.0 && first < end, "first {first}, end {end}");
    assert_eq!(doc.viewport_scroll().y, 0.0, "the page moved");
    assert_eq!(top(&doc, "outer"), 0.0, "the outer box moved");
}

/// Nested boxes: the innermost one that can still move takes the key, so once `#inner` is at its
/// end, the next key glides `#outer`, and past that the page.
#[test]
fn a_key_goes_to_the_innermost_box_that_can_still_move() {
    let mut doc = page("");
    focus(&mut doc, "in");
    let t0 = Instant::now();
    assert!(doc.scroll_smooth(Scroll::Bottom, 600.0, t0));
    run_frames(&mut doc, t0);
    assert!(top(&doc, "inner") > 2000.0);
    assert_eq!(top(&doc, "outer"), 0.0);

    let t1 = Instant::now() + GLIDE;
    assert!(doc.scroll_smooth(Scroll::Pages(1), 600.0, t1));
    run_frames(&mut doc, t1);
    assert!(
        top(&doc, "outer") > 0.0,
        "the outer box did not take the key"
    );
    assert_eq!(doc.viewport_scroll().y, 0.0);

    let t2 = t1 + GLIDE * 2;
    assert!(doc.scroll_smooth(Scroll::Bottom, 600.0, t2));
    run_frames(&mut doc, t2);
    let t3 = t2 + GLIDE * 2;
    assert!(doc.scroll_smooth(Scroll::Lines(1), 600.0, t3));
    run_frames(&mut doc, t3);
    assert!(
        doc.viewport_scroll().y > 0.0,
        "the page did not take the key"
    );
}

/// `element.scrollTo({ behavior: 'smooth' })` glides the box; a plain `scrollTop` jumps at once.
#[test]
fn a_smooth_element_scroll_to_glides_and_scroll_top_jumps() {
    let mut doc = page(
        "setTimeout(function () { document.getElementById('inner').scrollTo({ top: 500, behavior: 'smooth' }); }, 0);",
    );
    doc.tick(Instant::now());
    let t = Instant::now();
    assert!(doc.next_scroll_frame(t).is_some(), "the box jumped");
    assert!(top(&doc, "inner") < 500.0, "{}", top(&doc, "inner"));
    run_frames(&mut doc, t);
    assert_eq!(top(&doc, "inner"), 500.0);

    let mut doc =
        page("setTimeout(function () { document.getElementById('inner').scrollTop = 500; }, 0);");
    doc.tick(Instant::now());
    assert!(doc.next_scroll_frame(Instant::now()).is_none());
    assert_eq!(top(&doc, "inner"), 500.0);
}

/// `scrollIntoView` scrolls the box around the element too: at once, or gliding with
/// `behavior: 'smooth'`.
#[test]
fn scroll_into_view_brings_the_element_into_its_box() {
    let mut doc = page(
        "setTimeout(function () { document.getElementById('deep').scrollIntoView({ behavior: 'smooth' }); }, 0);",
    );
    doc.tick(Instant::now());
    let t = Instant::now();
    assert!(doc.next_scroll_frame(t).is_some(), "nothing glided");
    run_frames(&mut doc, t);
    // The box sits at the page's top, so the element lands at the window's top with the page still.
    let deep = doc.get_element_by_id("deep").unwrap();
    let at = doc.get_client_bounding_rect(deep).unwrap().y;
    assert!(at.abs() < 1.0, "the element ended {at} px from the top");
    assert!(top(&doc, "inner") > 1900.0, "{}", top(&doc, "inner"));
    assert_eq!(doc.viewport_scroll().y, 0.0);

    let mut doc =
        page("setTimeout(function () { document.getElementById('deep').scrollIntoView(); }, 0);");
    doc.tick(Instant::now());
    assert!(doc.next_scroll_frame(Instant::now()).is_none());
    assert!(top(&doc, "inner") > 1900.0, "{}", top(&doc, "inner"));
}

fn wheel(doc: &mut PageDoc, delta: BlitzWheelDelta) {
    let n = doc.get_element_by_id("in").expect("button");
    let at = doc.get_client_bounding_rect(n).expect("a box");
    let mut pointer = doc
        .get_node(n)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    pointer.coords.client_x = (at.x + 5.0) as f32;
    pointer.coords.client_y = (at.y + 5.0) as f32;
    pointer.coords.page_x = pointer.coords.client_x;
    pointer.coords.page_y = pointer.coords.client_y;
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

/// A wheel turned in lines over a box glides it; one in pixels moves it at once.
#[test]
fn a_line_wheel_glides_the_box_and_a_pixel_wheel_jumps() {
    let mut doc = page("");
    wheel(&mut doc, BlitzWheelDelta::Lines(0.0, -3.0));
    assert!(
        doc.next_scroll_frame(Instant::now()).is_some(),
        "the box jumped"
    );
    let first = top(&doc, "inner");
    run_frames(&mut doc, Instant::now() + GLIDE);
    let end = top(&doc, "inner");
    assert!(first < end && end > 0.0, "first {first}, end {end}");
    assert_eq!(doc.viewport_scroll().y, 0.0);

    let mut doc = page("");
    wheel(&mut doc, BlitzWheelDelta::Pixels(0.0, -40.0));
    assert!(doc.next_scroll_frame(Instant::now()).is_none());
    assert_eq!(top(&doc, "inner"), 40.0);
}

/// A line wheel over the page itself glides the viewport, and a cancelled one moves nothing.
#[test]
fn a_line_wheel_glides_the_page_and_a_cancelled_one_does_not() {
    let mut doc = page("");
    focus(&mut doc, "in");
    // Over the page below the boxes.
    let mut pointer = doc
        .get_node(doc.get_element_by_id("in").unwrap())
        .unwrap()
        .synthetic_click_event_data(Default::default());
    pointer.coords.client_y = 400.0;
    pointer.coords.page_y = 400.0;
    pointer.coords.client_x = 100.0;
    pointer.coords.page_x = 100.0;
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(pointer.clone())));
    let event = BlitzWheelEvent {
        delta: BlitzWheelDelta::Lines(0.0, -3.0),
        phase: BlitzWheelPhase::Moved,
        source: BlitzWheelSource::Wheel,
        coords: pointer.coords,
        buttons: Default::default(),
        mods: Default::default(),
        element: Default::default(),
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::Wheel(event.clone())));
    assert!(
        doc.next_scroll_frame(Instant::now()).is_some(),
        "the page jumped"
    );
    run_frames(&mut doc, Instant::now() + GLIDE);
    assert!(doc.viewport_scroll().y > 0.0);

    let mut doc = page(
        "addEventListener('wheel', function (e) { e.preventDefault(); }, { passive: false });",
    );
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(pointer)));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::Wheel(event)));
    assert!(doc.next_scroll_frame(Instant::now()).is_none());
    assert_eq!(doc.viewport_scroll().y, 0.0);
}

/// From a box already scrolled part-way, `scrollIntoView` still lands the element at the box's top.
#[test]
fn scroll_into_view_from_a_scrolled_box_lands_on_the_element() {
    let mut doc = page(
        "setTimeout(function () { var b = document.getElementById('inner'); b.scrollTop = 700;\
           document.getElementById('deep').scrollIntoView(); }, 0);",
    );
    doc.tick(Instant::now());
    let deep = doc.get_element_by_id("deep").unwrap();
    let at = doc.get_client_bounding_rect(deep).unwrap().y;
    assert!(at.abs() < 1.0, "the element ended {at} px from the top");
    assert_eq!(doc.viewport_scroll().y, 0.0);
}
