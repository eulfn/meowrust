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

/// A page whose timers ask for scrolls, laid out like the window's.
fn timed_page(script: &str) -> PageDoc {
    let html = format!(
        "<!doctype html><body style=\"margin:0\"><p id=log></p><div style=\"height:4000px\"></div>\
         <p id=far style=\"height:20px\">far</p><div style=\"height:2000px\"></div><script>\
         function note(s) {{ var l = document.getElementById('log'); l.textContent += s; }}\
         addEventListener('scroll', function () {{ note('s'); }});\
         addEventListener('scrollend', function () {{ note('e'); }});\
         {script}</script></body>"
    );
    let mut doc = build_page(&html, "http://example.com/script-smooth.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// `scrollTo({ behavior: 'smooth' })` glides there and ends with one `scrollend`; 'instant' jumps.
#[test]
fn a_smooth_script_scroll_to_glides_and_an_instant_one_jumps() {
    let mut doc = timed_page(
        "setTimeout(function () { scrollTo({ top: 1000, behavior: 'smooth' }); }, 0);\
         setTimeout(function () { scrollTo({ top: 200, behavior: 'instant' }); }, 5000);",
    );
    doc.tick(Instant::now());
    let t = Instant::now();
    assert!(
        doc.next_scroll_frame(t).is_some(),
        "a smooth scrollTo did not glide"
    );
    assert!(y(&doc) > 0.0 && y(&doc) < 1000.0, "{}", y(&doc));
    run_frames(&mut doc, t);
    assert_eq!(y(&doc), 1000.0);
    assert!(log(&doc).ends_with("se"), "{}", log(&doc));

    doc.tick(Instant::now() + Duration::from_secs(6));
    assert_eq!(y(&doc), 200.0, "an instant scrollTo did not jump");
    assert!(doc.next_scroll_frame(Instant::now()).is_none());
}

/// Two smooth `scrollBy`s in a row add up: the second counts from where the first is going.
#[test]
fn smooth_scroll_bys_add_up_from_the_running_target() {
    let mut doc = timed_page(
        "setTimeout(function () { scrollBy({ top: 300, behavior: 'smooth' }); }, 0);\
         setTimeout(function () { scrollBy({ top: 300, behavior: 'smooth' }); }, 1);",
    );
    doc.tick(Instant::now());
    doc.tick(Instant::now() + Duration::from_millis(5));
    run_frames(&mut doc, Instant::now() + Duration::from_millis(5));
    assert_eq!(y(&doc), 600.0);
}

/// `scrollIntoView({ behavior: 'smooth' })` glides to the element; without it, it jumps at once.
#[test]
fn a_smooth_scroll_into_view_glides_to_the_element() {
    let mut doc = timed_page(
        "setTimeout(function () { document.getElementById('far').scrollIntoView({ behavior: 'smooth' }); }, 0);",
    );
    let far = doc.get_element_by_id("far").expect("far");
    doc.tick(Instant::now());
    let t = Instant::now();
    assert!(
        doc.next_scroll_frame(t).is_some(),
        "a smooth scrollIntoView did not glide"
    );
    run_frames(&mut doc, t);
    let top = doc.get_client_bounding_rect(far).expect("a box").y;
    assert!(top.abs() < 1.0, "the element ended {top} px from the top");
    assert_eq!(log(&doc).matches('e').count(), 1, "{}", log(&doc));

    let mut doc = timed_page(
        "setTimeout(function () { document.getElementById('far').scrollIntoView(); }, 0);",
    );
    doc.tick(Instant::now());
    assert!(
        doc.next_scroll_frame(Instant::now()).is_none(),
        "a plain scrollIntoView glided"
    );
    assert!(y(&doc) > 3000.0, "{}", y(&doc));
}

/// A fragment navigation (`location.hash`, or the address bar's `#far` on the page on screen) glides.
#[test]
fn a_fragment_navigation_glides() {
    let mut doc = timed_page("");
    let url = meow_nav::Url::parse("http://example.com/script-smooth.html#far").unwrap();
    let t = Instant::now();
    assert!(doc.glide_to_fragment(&url, true, t));
    assert!(doc.next_scroll_frame(t).is_some(), "the fragment jumped");
    run_frames(&mut doc, t);
    assert!(y(&doc) > 3000.0, "{}", y(&doc));
}

/// A page 4000 px across with `#right` 3000 px in, no taller than its window, noting its `scroll`
/// and `scrollend` the way the other pages do.
fn wide_page(script: &str) -> PageDoc {
    let html = format!(
        "<!doctype html><body style=\"margin:0\"><p id=log style=\"margin:0\"></p>\
         <div style=\"width:4000px;height:100px\"></div>\
         <p id=right style=\"position:absolute;left:3000px;top:0;margin:0;width:40px;height:20px\">right</p>\
         <script>\
         function note(s) {{ var l = document.getElementById('log'); l.textContent += s; }}\
         addEventListener('scroll', function () {{ note('s'); }});\
         addEventListener('scrollend', function () {{ note('e'); }});\
         {script}</script></body>"
    );
    let mut doc = build_page(&html, "http://example.com/wide.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// The viewport glide carries x as well: on a page 4000 px across, a fragment 3000 px in glides
/// sideways over frames instead of jumping x while only y glides, and y does not move at all.
#[test]
fn a_fragment_navigation_glides_x_over_frames() {
    let mut doc = wide_page("");
    let url = meow_nav::Url::parse("http://example.com/wide.html#right").unwrap();
    let t = Instant::now();
    assert!(doc.glide_to_fragment(&url, true, t));
    assert!(
        doc.next_scroll_frame(t).is_some(),
        "the fragment jumped x at once (x={}, y={})",
        doc.viewport_scroll().x,
        doc.viewport_scroll().y
    );
    let part = doc.viewport_scroll().x;
    assert!(part > 0.0 && part < 2000.0, "{part}");
    run_frames(&mut doc, t);
    let done = doc.viewport_scroll().x;
    assert!(done > 2000.0, "{done}");
    assert_eq!(doc.viewport_scroll().y, 0.0);
    assert!(log(&doc).ends_with("se"), "{}", log(&doc));
}

/// `scrollIntoView({ behavior: 'smooth' })` on a far-right element glides x the same way, and the
/// element ends inside the window.
#[test]
fn a_smooth_scroll_into_view_glides_x_too() {
    let mut doc = wide_page(
        "setTimeout(function () { document.getElementById('right').scrollIntoView({ behavior: 'smooth' }); }, 0);",
    );
    let right = doc.get_element_by_id("right").expect("right");
    doc.tick(Instant::now());
    let t = Instant::now();
    assert!(
        doc.next_scroll_frame(t).is_some(),
        "a smooth scrollIntoView did not glide x (x={})",
        doc.viewport_scroll().x
    );
    let part = doc.viewport_scroll().x;
    assert!(part > 0.0 && part < 2000.0, "{part}");
    run_frames(&mut doc, t);
    let left = doc.get_client_bounding_rect(right).expect("a box").x;
    assert!(
        (-1.0..800.0).contains(&left),
        "the element ended {left} px across"
    );
    assert_eq!(log(&doc).matches('e').count(), 1, "{}", log(&doc));
}

/// A page that cannot scroll sideways: a smooth move to the left moves nothing, starts no glide,
/// and fires no `scroll`/`scrollend` of its own.
#[test]
fn a_page_that_cannot_scroll_x_hears_no_x_move() {
    let mut doc =
        timed_page("setTimeout(function () { scrollTo({ left: 500, behavior: 'smooth' }); }, 0);");
    doc.tick(Instant::now());
    assert_eq!(doc.viewport_scroll().x, 0.0);
    assert!(
        doc.next_scroll_frame(Instant::now()).is_none(),
        "an x move the page cannot make glided"
    );
    assert_eq!(log(&doc), "", "{}", log(&doc));
}

/// A page with a `#far` link near its top, its target 4000 px down. The link sits off the corner: a
/// synthetic click lands on its top-left, which at (0, 0) is also on the zero-size script.
fn link_page() -> PageDoc {
    timed_page(
        "var a = document.createElement('a'); a.id = 'go'; a.href = '#far'; a.textContent = 'go';\
         a.style.display = 'block'; a.style.margin = '30px';\
         document.body.insertBefore(a, document.body.firstChild);",
    )
}

fn click(doc: &mut PageDoc, id: &str) {
    use blitz_dom::Document;
    use blitz_traits::events::{UiEvent, UiEventData};
    let node = doc.get_element_by_id(id).expect("link");
    let event = doc
        .get_node(node)
        .expect("node")
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

/// Ends `doc`'s glide and checks it stopped with `#far` at the top and one `scrollend`.
fn ends_on_far(doc: &mut PageDoc) {
    run_frames(doc, Instant::now() + GLIDE);
    let far = doc.get_element_by_id("far").expect("far");
    let top = doc.get_client_bounding_rect(far).expect("a box").y;
    assert!(top.abs() < 1.0, "the target ended {top} px from the top");
    assert_eq!(log(doc).matches('e').count(), 1, "{}", log(doc));
}

/// A clicked `#far` link glides to its target (Clicked fragment links glide): the click leaves the
/// viewport short of it with a glide running, and the glide ends on it.
#[test]
fn a_clicked_fragment_link_glides() {
    let mut doc = link_page();
    doc.resolve_frame(Timestamp::ZERO);
    click(&mut doc, "go");
    assert!(
        doc.next_scroll_frame(Instant::now()).is_some(),
        "the click jumped (at {})",
        y(&doc)
    );
    assert!(y(&doc) < 3000.0, "{}", y(&doc));
    ends_on_far(&mut doc);
}

/// Enter on a focused `#far` link is the same click, so it glides too.
#[test]
fn enter_on_a_focused_fragment_link_glides() {
    let mut doc = link_page();
    doc.resolve_frame(Timestamp::ZERO);
    let go = doc.get_element_by_id("go").expect("link");
    assert!(doc.set_focus_to(go));
    doc.activate(false);
    assert!(
        doc.next_scroll_frame(Instant::now()).is_some(),
        "Enter jumped (at {})",
        y(&doc)
    );
    ends_on_far(&mut doc);
}

/// A link to another page is a navigation, not a scroll: its click starts no glide.
#[test]
fn a_clicked_link_to_another_page_starts_no_glide() {
    let mut doc = timed_page(
        "var a = document.createElement('a'); a.id = 'go'; a.href = 'other.html'; a.textContent = 'go';\
         a.style.display = 'block'; a.style.margin = '30px';\
         document.body.insertBefore(a, document.body.firstChild);",
    );
    doc.resolve_frame(Timestamp::ZERO);
    click(&mut doc, "go");
    assert!(doc.next_scroll_frame(Instant::now()).is_none());
    assert_eq!(y(&doc), 0.0);
}
