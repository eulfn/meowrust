//! The pointer moving onto and off elements reaches page listeners as `mouseover`, `mouseout`,
//! `mouseenter` and `mouseleave`: hover menus and tooltips listen for these. Window-free, with
//! synthetic pointer moves like `js_events.rs`.

use blitz_dom::Document;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

const PAGE: &str = r#"<!doctype html><body style="margin:0">
<div id="outer" style="width:400px;height:300px">
  <div id="a" style="width:100px;height:100px">a</div>
  <div id="b" style="width:100px;height:100px">b</div>
</div>
<p id="log"></p>
<script>
  const log = (s) => { document.getElementById('log').textContent += s + ';'; };
  for (const id of ['a', 'b']) {
    const el = document.getElementById(id);
    el.addEventListener('mouseover', (e) => log('over:' + id + ':' + e.target.id));
    el.addEventListener('mouseout', (e) => log('out:' + id + ':' + e.target.id));
    el.addEventListener('mouseenter', (e) => log('enter:' + id));
    el.addEventListener('mouseleave', (e) => log('leave:' + id));
  }
  document.addEventListener('mouseover', (e) => log('doc-over:' + e.target.id + ':' + (typeof e.clientX)));
  document.addEventListener('mouseenter', (e) => log('doc-enter:' + e.target.id));
</script>"#;

fn page() -> PageDoc {
    let mut doc = build_page(PAGE, "http://example.com/hover.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// Move the pointer over the middle of the element `id`.
fn hover(doc: &mut PageDoc, id: &str) {
    let node = doc.get_element_by_id(id).unwrap();
    let event = doc
        .get_node(node)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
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

/// The entries logged since the log held `seen` of them.
fn since(doc: &PageDoc, seen: usize) -> Vec<String> {
    log(doc).split_off(seen)
}

#[test]
fn moving_onto_an_element_fires_mouseover_that_bubbles_to_the_document() {
    let mut doc = page();
    hover(&mut doc, "a");
    let log = log(&doc);
    assert!(log.contains(&"over:a:a".to_owned()), "{log:?}");
    assert!(log.contains(&"doc-over:a:number".to_owned()), "{log:?}");
}

#[test]
fn mouseenter_reaches_the_element_and_does_not_bubble() {
    let mut doc = page();
    hover(&mut doc, "a");
    let log = log(&doc);
    assert!(log.contains(&"enter:a".to_owned()), "{log:?}");
    assert!(
        !log.iter().any(|s| s.starts_with("doc-enter:a")),
        "the document heard a's mouseenter: {log:?}"
    );
}

#[test]
fn moving_from_one_element_to_another_fires_out_then_over() {
    let mut doc = page();
    hover(&mut doc, "a");
    let seen = log(&doc).len();
    hover(&mut doc, "b");
    let log = since(&doc, seen);
    let out = log.iter().position(|s| s == "out:a:a");
    let leave = log.iter().position(|s| s == "leave:a");
    let over = log.iter().position(|s| s == "over:b:b");
    let enter = log.iter().position(|s| s == "enter:b");
    assert!(out.is_some() && leave.is_some(), "{log:?}");
    assert!(over.is_some() && enter.is_some(), "{log:?}");
    assert!(out < over, "mouseout came after mouseover: {log:?}");
}

#[test]
fn moving_within_the_same_element_fires_nothing_more() {
    let mut doc = page();
    hover(&mut doc, "a");
    let seen = log(&doc).len();
    assert!(seen > 0, "the first move logged nothing");
    hover(&mut doc, "a");
    assert_eq!(since(&doc, seen), Vec::<String>::new());
}
