//! Space toggles a checkbox and selects a radio that Tab focused, through the pointer's own click path so
//! the page's listeners run; Enter toggles a checkbox too, and a text field keeps its Space. Window-free.

use std::sync::Arc;

use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{Activation, LinkNav, focus_step};
use meow_shell::page::PageDoc;

const HTML: &str = "<input type=checkbox id=c><input type=radio name=r id=r1 checked>\
    <input type=radio name=r id=r2><input type=text id=t><i id=o>0</i><script>\
    document.getElementById('c').addEventListener('click', () => \
      { document.getElementById('o').textContent = 'clicked'; });</script>";

fn page() -> PageDoc {
    let mut doc = build_page(HTML, "http://example.com/a.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// Tab until `id` has focus.
fn tab_to(doc: &mut PageDoc, id: &str) {
    for _ in 0..8 {
        focus_step(doc, false);
        let focused = doc.get_focussed_node_id();
        if focused == doc.get_element_by_id(id) {
            return;
        }
    }
    panic!("Tab never reached #{id}");
}

fn checked(doc: &PageDoc, id: &str) -> bool {
    let node = doc.get_element_by_id(id).unwrap();
    doc.get_node(node)
        .and_then(|n| n.element_data())
        .and_then(|el| el.checkbox_input_checked())
        == Some(true)
}

#[test]
fn space_flips_a_tab_focused_checkbox_and_its_click_listener_runs() {
    let mut doc = page();
    tab_to(&mut doc, "c");
    assert!(!checked(&doc, "c"));
    assert_eq!(doc.activate(true), Activation::Clicked);
    assert!(checked(&doc, "c"), "Space did not check the box");
    let o = doc.get_element_by_id("o").unwrap();
    assert_eq!(doc.get_node(o).unwrap().text_content(), "clicked");
    assert_eq!(doc.activate(true), Activation::Clicked);
    assert!(!checked(&doc, "c"), "a second Space did not uncheck it");
}

/// Enter on a focused checkbox toggles it too: Space and Enter share the activation a button has, and
/// the click it takes is the pointer's.
#[test]
fn enter_toggles_a_focused_checkbox() {
    let mut doc = page();
    tab_to(&mut doc, "c");
    assert_eq!(doc.activate(false), Activation::Clicked);
    assert!(checked(&doc, "c"), "Enter did not check the box");
}

#[test]
fn space_on_a_radio_selects_it_and_the_group_keeps_one() {
    let mut doc = page();
    tab_to(&mut doc, "r2");
    assert_eq!(doc.activate(true), Activation::Clicked);
    assert!(checked(&doc, "r2") && !checked(&doc, "r1"));
    assert_eq!(doc.activate(true), Activation::Clicked);
    assert!(
        checked(&doc, "r2"),
        "Space on a selected radio unselected it"
    );
}

#[test]
fn space_in_a_text_field_is_left_to_the_field() {
    let mut doc = page();
    tab_to(&mut doc, "t");
    assert_eq!(doc.activate(true), Activation::None);
    assert_eq!(doc.activate(false), Activation::None);
}

/// Enter on a focused link of a page with no script must reach `LinkNav` like a mouse click does. It
/// used to come back as `Activation::Link`, and the window thread then ran `Navigator::go` — a whole
/// network load the event loop could not stop.
#[test]
fn enter_on_a_scriptless_pages_link_queues_it_for_the_loop() {
    let mut doc = build_page(
        "<a id=l href=\"/target\">link</a>",
        "http://example.com/a.html",
        None,
    );
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    tab_to(&mut doc, "l");
    assert_eq!(doc.activate(false), Activation::Clicked);
    let source = doc.id();
    let request = links
        .take_last_for(source)
        .expect("the link reached LinkNav");
    assert_eq!(request.url.as_str(), "http://example.com/target");
}
