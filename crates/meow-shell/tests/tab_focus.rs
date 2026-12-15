//! Tab / Shift+Tab walk the page's focusable elements in document order, showing the focus through
//! Blitz's own state (what `:focus` and `:focus-within` match), and Enter or Space activates a focused
//! link, button or toggle. Window-free: a fixture, no window and no network.

use std::sync::Arc;

use blitz_dom::NodeId;
use blitz_html::HtmlDocument;
use meow_shell::build_document;
use meow_shell::interact::{Activation, LinkNav, activate, focus_step, focusables};

const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/focus.html");

/// The fixture is served from a made-up site: Blitz only submits a form whose action is http(s)
/// (`data:` for GET), so a `file:` page would have no submit to observe.
const URL: &str = "http://example.com/focus.html";

/// The fixture with a `LinkNav` installed, laid out in an 800x600 window.
fn page() -> (HtmlDocument, LinkNav) {
    let html = std::fs::read_to_string(PAGE).unwrap();
    let mut doc = build_document(&html, URL, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    (doc, links)
}

/// The `id` attribute of a node, or the empty string.
fn id_of(doc: &HtmlDocument, id: NodeId) -> String {
    doc.get_node(id)
        .and_then(|node| node.element_data())
        .and_then(|el| el.attrs().iter().find(|attr| &*attr.name.local == "id"))
        .map(|attr| attr.value.to_string())
        .unwrap_or_default()
}

/// The `id` of the node Blitz has focused, or `"none"`. Nothing focused reads as the root element,
/// which has no `id`, so the empty string becomes `"none"` too.
fn focused(doc: &HtmlDocument) -> String {
    match doc.get_focussed_node_id() {
        Some(id) => match id_of(doc, id) {
            id if id.is_empty() => "none".to_owned(),
            id => id,
        },
        None => "none".to_owned(),
    }
}

/// Walk the focus with Tab (or Shift+Tab) until it runs out, recording what took it.
fn walk(doc: &mut HtmlDocument, back: bool) -> Vec<String> {
    let mut order = Vec::new();
    while focus_step(doc, back).is_some() {
        order.push(focused(doc));
    }
    order
}

fn select(doc: &HtmlDocument, selector: &str) -> NodeId {
    doc.query_selector(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not in the fixture"))
}

/// A page of this test's own, laid out like the fixture: the fixture's own Tab order is pinned by
/// the tests above, so toggles do not go into it.
fn form_page(html: &str) -> (HtmlDocument, LinkNav) {
    let mut doc = build_document(html, URL, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    (doc, links)
}

/// A checkbox's or radio's checked state, as Blitz tracks it.
fn checked(doc: &HtmlDocument, selector: &str) -> Option<bool> {
    doc.get_node(select(doc, selector))
        .and_then(|node| node.element_data())
        .and_then(|el| el.checkbox_input_checked())
}

/// Space on a focused checkbox toggles it, and no other checkbox on the page.
#[test]
fn space_toggles_a_focused_checkbox() {
    let (mut doc, _) = form_page(
        "<!doctype html><body><p><input id=cb type=checkbox></p>\
         <p><input id=other type=checkbox></p></body>",
    );
    let cb = select(&doc, "#cb");
    doc.set_focus_to(cb);
    assert_eq!(activate(&mut doc, true), Activation::Clicked);
    assert_eq!(checked(&doc, "#cb"), Some(true));
    assert_eq!(
        checked(&doc, "#other"),
        Some(false),
        "a checkbox Space did not reach changed"
    );
}

/// Enter on a focused checkbox toggles it too: the activation Space and Enter share for a button.
#[test]
fn enter_toggles_a_focused_checkbox() {
    let (mut doc, _) = form_page("<!doctype html><body><input id=cb type=checkbox></body>");
    let cb = select(&doc, "#cb");
    doc.set_focus_to(cb);
    assert_eq!(activate(&mut doc, false), Activation::Clicked);
    assert_eq!(checked(&doc, "#cb"), Some(true));
}

/// Space on a focused radio checks it within its form and unchecks the one that had it.
#[test]
fn space_checks_a_radio_and_unchecks_its_sibling() {
    let (mut doc, _) = form_page(
        "<!doctype html><body><form><p><input id=one type=radio name=pick checked></p>\
         <p><input id=two type=radio name=pick></p></form></body>",
    );
    let two = select(&doc, "#two");
    doc.set_focus_to(two);
    assert_eq!(activate(&mut doc, true), Activation::Clicked);
    assert_eq!(checked(&doc, "#two"), Some(true));
    assert_eq!(
        checked(&doc, "#one"),
        Some(false),
        "the sibling radio stayed checked"
    );
}

/// Enter leaves a radio alone: a radio answers Space, as in other browsers.
#[test]
fn enter_leaves_a_focused_radio_alone() {
    let (mut doc, _) = form_page("<!doctype html><body><input id=rad type=radio name=pick></body>");
    let rad = select(&doc, "#rad");
    doc.set_focus_to(rad);
    assert_eq!(activate(&mut doc, false), Activation::None);
    assert_eq!(checked(&doc, "#rad"), Some(false));
}

#[test]
fn tab_reaches_links_buttons_and_form_fields_in_document_order() {
    let (mut doc, _) = page();
    // The `<a>` without an href never takes focus. The `disabled` input (`off`) and the `disabled`
    // button (`off-button`) are skipped: Blitz's own `is_focussable` still says yes (it reads
    // `disabled` through `attr_parsed`, which the bare attribute the parser writes does not satisfy),
    // so the shell filters the attribute out of its own walk (KNOWN_ISSUES).
    assert_eq!(
        walk(&mut doc, false),
        vec![
            "first", "go", "q", "submit", "before", "after", "on", "last"
        ]
    );
}

#[test]
fn shift_tab_walks_back_from_the_last_element() {
    let (mut doc, _) = page();
    assert_eq!(
        walk(&mut doc, true),
        vec![
            "last", "on", "after", "before", "submit", "q", "go", "first"
        ]
    );
}

/// A `disabled` control is not in the Tab order, in either direction: Tab from the field before it
/// lands on the field after it, Shift+Tab from there lands back on the field before it, and a disabled
/// button is passed over as well.
#[test]
fn tab_and_shift_tab_skip_a_disabled_control() {
    let (mut doc, _) = page();
    let before = select(&doc, "#before");
    let after = select(&doc, "#after");
    doc.set_focus_to(before);
    focus_step(&mut doc, false);
    assert_eq!(focused(&doc), "after", "Tab landed on the disabled input");
    focus_step(&mut doc, false);
    assert_eq!(focused(&doc), "on", "Tab landed on the disabled button");

    doc.set_focus_to(after);
    focus_step(&mut doc, true);
    assert_eq!(
        focused(&doc),
        "before",
        "Shift+Tab landed on the disabled input"
    );
}

/// The enabled twin of the disabled field — the same markup without the attribute — still takes focus.
#[test]
fn an_enabled_control_with_the_same_markup_still_takes_focus() {
    let (mut doc, _) = page();
    let on = select(&doc, "#on");
    assert!(
        focusables(&doc).contains(&on),
        "an enabled control with the disabled field's markup lost focus"
    );
    let before = select(&doc, "#before");
    doc.set_focus_to(before);
    focus_step(&mut doc, false); // after
    focus_step(&mut doc, false); // on
    assert_eq!(focused(&doc), "on");
}

#[test]
fn focus_stops_at_each_end_and_only_one_element_holds_it() {
    let (mut doc, _) = page();
    for _ in 0..8 {
        assert!(focus_step(&mut doc, false).is_some());
    }
    assert_eq!(focused(&doc), "last");
    assert!(
        focus_step(&mut doc, false).is_none(),
        "focus wrapped past the last element"
    );
    assert_eq!(focused(&doc), "last", "the last element keeps the focus");
    let focused_count = focusables(&doc)
        .into_iter()
        .filter(|id| doc.get_node(*id).is_some_and(|node| node.is_focussed()))
        .count();
    assert_eq!(focused_count, 1, "more than one element holds the focus");
}

#[test]
fn the_focus_is_blitzs_own_state_so_focus_and_focus_within_style_it() {
    let (mut doc, _) = page();
    let first = select(&doc, "#first");
    let form = select(&doc, "#search");
    let q = select(&doc, "#q");
    assert!(!doc.get_node(first).unwrap().is_focussed());
    assert!(!doc.get_node(form).unwrap().contains_focus());

    focus_step(&mut doc, false);
    assert!(
        doc.get_node(first).unwrap().is_focussed(),
        "the Tab did not set Blitz's :focus state"
    );

    doc.set_focus_to(q);
    assert!(doc.get_node(q).unwrap().is_focussed());
    assert!(
        doc.get_node(form).unwrap().contains_focus(),
        ":focus-within did not reach the field's form"
    );
    assert!(
        !doc.get_node(first).unwrap().is_focussed(),
        "the first link kept :focus after the focus moved"
    );
}

#[test]
fn enter_follows_a_focused_link_through_the_shell() {
    let (mut doc, links) = page();
    focus_step(&mut doc, false);
    match activate(&mut doc, false) {
        Activation::Link(url) => {
            assert_eq!(url.as_str(), "http://example.com/page-a.html");
        }
        other => panic!("Enter on a focused link gave {other:?}"),
    }
    assert!(
        links.take().is_empty(),
        "the shell loads the link itself; nothing should be queued"
    );
}

#[test]
fn space_on_a_link_scrolls_instead_of_following_it() {
    let (mut doc, _) = page();
    focus_step(&mut doc, false);
    assert_eq!(
        activate(&mut doc, true),
        Activation::None,
        "Space on a link belongs to the page's scrolling"
    );
}

#[test]
fn a_focused_button_is_clicked_and_a_submit_buttons_form_reaches_the_navigation_queue() {
    let (mut doc, links) = page();
    let submit = select(&doc, "#submit");
    doc.set_focus_to(submit);
    assert_eq!(activate(&mut doc, true), Activation::Clicked);
    let queued = links.take();
    assert_eq!(queued.len(), 1, "a submit button must submit its form once");
    let url = queued[0].url.as_str();
    assert!(
        url.contains("results.html") && url.contains("q=meow"),
        "the GET form's action and field: {url}"
    );
    assert!(
        queued[0].post.is_none(),
        "a GET form must not become a POST"
    );

    let go = select(&doc, "#go");
    doc.set_focus_to(go);
    assert_eq!(
        activate(&mut doc, false),
        Activation::Clicked,
        "Enter clicks a plain button too"
    );
    assert!(
        links.take().is_empty(),
        "type=button does nothing beyond the click"
    );
}

#[test]
fn nothing_focused_or_a_text_field_activates_nothing() {
    let (mut doc, _) = page();
    assert_eq!(activate(&mut doc, false), Activation::None);
    assert_eq!(activate(&mut doc, true), Activation::None);

    // Enter in a focused text field is the form's business (implicit submission is not wired yet):
    // the shell neither follows nor clicks anything, and the key reaches the page.
    let q = select(&doc, "#q");
    doc.set_focus_to(q);
    assert_eq!(activate(&mut doc, false), Activation::None);
    assert_eq!(activate(&mut doc, true), Activation::None);
}
