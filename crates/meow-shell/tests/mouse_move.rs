//! Moving the pointer reaches page listeners as `pointermove` then `mousemove`: drag handles,
//! sliders, drawing apps and hover effects that follow the pointer listen for these. Moves are
//! delivered at most once each 16 ms, as a browser coalesces them to its frames. Window-free, with
//! synthetic pointer moves like `mouse_over.rs`.

use std::time::Duration;

use blitz_dom::Document;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

const PAGE: &str = r#"<!doctype html><body style="margin:0">
<div id="pad" style="width:400px;height:300px"></div>
<p id="log"></p>
<script>
  const log = (s) => { document.getElementById('log').textContent += s + ';'; };
  const pad = document.getElementById('pad');
  pad.addEventListener('pointermove', (e) => log('pm:' + e.pointerId + ':' + e.pointerType + ':' + (e instanceof PointerEvent)));
  pad.addEventListener('mousemove', (e) => log('mm:' + (e instanceof MouseEvent) + ':' + (e.clientX > 0)));
  document.addEventListener('mousemove', (e) => log('doc-mm:' + e.target.id));
</script>"#;

fn page() -> PageDoc {
    page_with(PAGE)
}

fn page_with(html: &str) -> PageDoc {
    let mut doc = build_page(html, "http://example.com/move.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// Move the pointer over the middle of the element `id` at `ms` on the window's clock.
fn move_at(doc: &mut PageDoc, id: &str, ms: u64) {
    let node = doc.get_element_by_id(id).unwrap();
    let event = doc
        .get_node(node)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    let at = Timestamp::from_duration(Duration::from_millis(ms));
    doc.handle_ui_event(UiEvent::new(UiEventData::PointerMove(event), at));
}

fn log(doc: &PageDoc) -> Vec<String> {
    let id = doc.get_element_by_id("log").unwrap();
    let text = doc.get_node(id).unwrap().text_content();
    text.split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_move_fires_pointermove_then_mousemove_which_bubbles() {
    let mut doc = page();
    move_at(&mut doc, "pad", 1000);
    assert_eq!(
        log(&doc),
        ["pm:1:mouse:true", "mm:true:true", "doc-mm:pad"],
        "{:?}",
        doc.take_js_errors()
    );
}

#[test]
fn moves_closer_than_16_ms_are_coalesced() {
    let mut doc = page();
    move_at(&mut doc, "pad", 1000);
    move_at(&mut doc, "pad", 1005);
    move_at(&mut doc, "pad", 1010);
    move_at(&mut doc, "pad", 1020);
    let moves = log(&doc).iter().filter(|s| s.starts_with("pm:")).count();
    assert_eq!(moves, 2, "{:?}", log(&doc));
}

#[test]
fn a_page_with_no_move_listener_still_works_after_many_moves() {
    let mut doc = build_page(
        r#"<body><p id="log">ok</p></body>"#,
        "http://example.com/quiet.html",
        None,
    );
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    for ms in 0..200 {
        move_at(&mut doc, "log", ms * 20);
    }
    assert!(doc.take_js_errors().is_empty());
}

#[test]
fn a_cancelled_pointerdown_holds_back_mousemove_until_the_pointerup() {
    let html = PAGE.replace(
        "</script>",
        "pad.addEventListener('pointerdown', (e) => e.preventDefault());</script>",
    );
    let mut doc = page_with(&html);
    let node = doc.get_element_by_id("pad").unwrap();
    let event = doc
        .get_node(node)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    let at = |ms| Timestamp::from_duration(Duration::from_millis(ms));
    doc.handle_ui_event(UiEvent::new(
        UiEventData::PointerDown(event.clone()),
        at(900),
    ));
    move_at(&mut doc, "pad", 1000);
    doc.handle_ui_event(UiEvent::new(UiEventData::PointerUp(event), at(1050)));
    move_at(&mut doc, "pad", 1100);
    let log = log(&doc);
    let pm = log.iter().filter(|s| s.starts_with("pm:")).count();
    let mm = log.iter().filter(|s| s.starts_with("mm:")).count();
    assert_eq!((pm, mm), (2, 1), "{log:?}");
}
