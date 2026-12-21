//! Smooth scrolling is the shell's: a scroll key or a script's `behavior: 'smooth'` starts a glide
//! sampled on the loop's frame clock. These tests drive that clock by hand.

use std::time::{Duration, Instant};

use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{LinkNav, Scroll};
use meow_shell::page::PageDoc;
use meow_shell::smooth_scroll::{FRAME, GLIDE};

const PAGE: &str = "<!doctype html><body style=\"margin:0;font:16px monospace\"><p id=log></p>\
     <div style=\"height:4000px\"></div><script>\
     function note(s) { var l = document.getElementById('log'); l.textContent += s; }\
     addEventListener('scroll', function () { note('s'); });\
     addEventListener('scrollend', function () { note('e'); });\
     </script></body>";

fn page() -> PageDoc {
    let mut doc = build_page(PAGE, "http://example.com/smooth.html", None);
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

fn y(doc: &PageDoc) -> f64 {
    doc.viewport_scroll().y
}

/// Run the loop's frames from `now` until the glide asks for none; returns where it stopped.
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

#[test]
fn a_page_down_glides_and_ends_exactly_on_its_target() {
    let mut doc = page();
    let t0 = Instant::now();
    assert!(
        doc.scroll_smooth(Scroll::Pages(1), 600.0, t0),
        "the first frame did not move"
    );
    let first = y(&doc);
    assert!(first > 0.0 && first < 540.0, "{first}");
    run_frames(&mut doc, t0);
    assert_eq!(y(&doc), 540.0);
}

#[test]
fn the_page_hears_scroll_events_then_one_scrollend() {
    let mut doc = page();
    let t0 = Instant::now();
    doc.scroll_smooth(Scroll::Pages(1), 600.0, t0);
    run_frames(&mut doc, t0);
    let got = log(&doc);
    assert!(got.len() > 2, "{got}");
    assert!(got.ends_with("se"), "{got}");
    assert_eq!(got.matches('e').count(), 1, "{got}");
}

#[test]
fn a_second_key_mid_way_retargets_the_glide() {
    let mut doc = page();
    let t0 = Instant::now();
    doc.scroll_smooth(Scroll::Pages(1), 600.0, t0);
    let mid = t0 + Duration::from_millis(48);
    doc.advance_scroll(mid);
    let here = y(&doc);
    assert!(here < 540.0, "{here}");
    doc.scroll_smooth(Scroll::Pages(1), 600.0, mid);
    assert!(y(&doc) >= here);
    run_frames(&mut doc, mid);
    assert_eq!(y(&doc), 1080.0);
    assert_eq!(
        log(&doc).matches('e').count(),
        1,
        "one glide, one scrollend"
    );
}

#[test]
fn a_glide_is_held_to_the_scroll_range_at_both_ends() {
    let mut doc = page();
    let t0 = Instant::now();
    doc.scroll_smooth(Scroll::Bottom, 600.0, t0);
    let end = run_frames(&mut doc, t0);
    let bottom = y(&doc);
    assert!(bottom > 3000.0 && bottom < 4100.0, "{bottom}");
    doc.scroll_smooth(Scroll::Pages(1), 600.0, end);
    assert!(
        doc.next_scroll_frame(end).is_none(),
        "a key past the end started a glide"
    );
    assert_eq!(y(&doc), bottom);
    doc.scroll_smooth(Scroll::Top, 600.0, end);
    run_frames(&mut doc, end);
    assert_eq!(y(&doc), 0.0);
}

#[test]
fn an_idle_page_asks_for_no_frames() {
    let mut doc = page();
    let t0 = Instant::now();
    assert!(doc.next_scroll_frame(t0).is_none());
    doc.scroll_smooth(Scroll::Lines(1), 600.0, t0);
    assert!(doc.next_scroll_frame(t0).is_some());
    let end = run_frames(&mut doc, t0);
    assert!(doc.next_scroll_frame(end).is_none());
    assert!(doc.next_scroll_frame(end + GLIDE).is_none());
    assert!(!doc.advance_scroll(end + FRAME));
}

/// A script's move is instant and ends a running glide where it lands: `js_events.rs` pins
/// `behavior: 'smooth'` from script as immediate.
#[test]
fn a_script_scroll_ends_a_running_glide() {
    let html = "<!doctype html><body style=\"margin:0\"><div style=\"height:4000px\"></div><script>\
         setTimeout(function () { scrollTo(0, 200); }, 5000);\
         </script></body>";
    let mut doc = build_page(html, "http://example.com/script-scroll.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);

    let t = Instant::now();
    doc.scroll_smooth(Scroll::Bottom, 600.0, t);
    assert!(doc.next_scroll_frame(t).is_some());
    doc.tick(Instant::now() + Duration::from_secs(6));
    assert_eq!(y(&doc), 200.0, "the script's scrollTo did not land");
    assert!(
        doc.next_scroll_frame(Instant::now()).is_none(),
        "the glide outlived the script's move"
    );
}
