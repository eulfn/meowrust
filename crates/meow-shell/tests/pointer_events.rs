//! A press reaches page listeners as `pointerdown`/`pointerup` before `mousedown`/`mouseup`: menu
//! and button libraries open on `pointerdown`. Window-free, with synthetic presses like
//! `js_events.rs`.

use blitz_dom::Document;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

const PAGE: &str = r#"<!doctype html><body style="margin:0">
<div id="outer"><button id="b" style="width:100px;height:40px">b</button>
<button id="quiet" style="width:100px;height:40px">q</button></div>
<p id="log"></p>
<script>
  const log = (s) => { document.getElementById('log').textContent += s + ';'; };
  const b = document.getElementById('b');
  for (const t of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click']) {
    b.addEventListener(t, (e) => log(t));
  }
  b.addEventListener('pointerdown', (e) => log(
    'info:' + e.pointerType + ':' + e.pointerId + ':' + e.isPrimary + ':' + (e instanceof PointerEvent)
    + ':' + (e instanceof MouseEvent) + ':' + (typeof e.clientX) + ':' + e.button));
  document.getElementById('outer').addEventListener('pointerdown', (e) => log('outer:' + e.target.id));
  const q = document.getElementById('quiet');
  q.addEventListener('pointerdown', (e) => { e.preventDefault(); log('q-pointerdown'); });
  for (const t of ['pointerup', 'mousedown', 'mouseup', 'click']) {
    q.addEventListener(t, () => log('q-' + t));
  }
  const made = new PointerEvent('pointerdown', { pointerId: 7, pointerType: 'pen', bubbles: true });
  log('made:' + made.pointerId + ':' + made.pointerType + ':' + made.bubbles + ':' + made.isPrimary);
</script>"#;

fn page() -> PageDoc {
    let mut doc = build_page(PAGE, "http://example.com/press.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// Press and release the main button over the middle of the element `id`.
fn press(doc: &mut PageDoc, id: &str) {
    let node = doc.get_element_by_id(id).unwrap();
    let event = doc
        .get_node(node)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

/// Every entry the page has logged so far.
fn log(doc: &PageDoc) -> Vec<String> {
    let id = doc.get_element_by_id("log").unwrap();
    let text = doc.get_node(id).unwrap().text_content();
    text.split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The entries logged since the log held `seen` of them, keeping only the names in `keep`.
fn since(doc: &PageDoc, seen: usize, keep: &[&str]) -> Vec<String> {
    log(doc)
        .split_off(seen)
        .into_iter()
        .filter(|s| keep.contains(&s.as_str()))
        .collect()
}

#[test]
fn a_press_fires_pointer_events_before_the_mouse_events() {
    let mut doc = page();
    let seen = log(&doc).len();
    press(&mut doc, "b");
    let order = since(
        &doc,
        seen,
        &["pointerdown", "mousedown", "pointerup", "mouseup", "click"],
    );
    assert_eq!(
        order,
        ["pointerdown", "mousedown", "pointerup", "mouseup", "click"],
        "{:?}",
        log(&doc)
    );
}

#[test]
fn a_pointer_event_is_a_mouse_pointer_that_bubbles() {
    let mut doc = page();
    press(&mut doc, "b");
    let log = log(&doc);
    assert!(
        log.contains(&"info:mouse:1:true:true:true:number:0".to_owned()),
        "{log:?}"
    );
    assert!(log.contains(&"outer:b".to_owned()), "{log:?}");
}

#[test]
fn a_cancelled_pointerdown_holds_back_the_mouse_events_but_not_the_click() {
    let mut doc = page();
    let seen = log(&doc).len();
    press(&mut doc, "quiet");
    let got: Vec<String> = log(&doc)
        .split_off(seen)
        .into_iter()
        .filter(|s| s.starts_with("q-"))
        .collect();
    assert_eq!(got, ["q-pointerdown", "q-pointerup", "q-click"], "{got:?}");
}

#[test]
fn the_next_press_fires_the_mouse_events_again() {
    let mut doc = page();
    press(&mut doc, "quiet");
    let seen = log(&doc).len();
    press(&mut doc, "b");
    let order = since(&doc, seen, &["mousedown", "mouseup"]);
    assert_eq!(order, ["mousedown", "mouseup"], "{:?}", log(&doc));
}

#[test]
fn a_page_can_build_a_pointer_event() {
    let doc = page();
    let log = log(&doc);
    assert!(log.contains(&"made:7:pen:true:false".to_owned()), "{log:?}");
}
