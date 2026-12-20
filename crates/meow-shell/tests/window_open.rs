//! `window.open` opens a background tab, the way a `target=_blank` link does, but only from inside the
//! user's own click or key press, and once per press: a page cannot open tabs on load or from a timer.
//! Window-free, with synthetic events like `js_events.rs`.

use blitz_dom::Document;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

fn page(script: &str) -> (PageDoc, LinkNav) {
    let html = format!(
        r#"<!doctype html><body>
        <button id="go" style="width:100px;height:40px">go</button><p id="out"></p>
        <script>
          const out = (s) => {{ document.getElementById('out').textContent += s + ';'; }};
          {script}
        </script></body>"#
    );
    let mut doc = build_page(&html, "http://example.com/dir/page.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

fn click(doc: &mut PageDoc, id: &str) {
    let node = doc.get_element_by_id(id).unwrap();
    let event = doc
        .get_node(node)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

fn text(doc: &PageDoc, id: &str) -> String {
    let n = doc.get_element_by_id(id).unwrap();
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_click_listener_opens_a_background_tab() {
    let (mut doc, links) = page(
        "document.getElementById('go').addEventListener('click', () => {
           out(String(window.open('next.html')));
         });",
    );
    click(&mut doc, "go");
    let requests = links.take();
    assert_eq!(requests.len(), 1, "{:?}", requests.len());
    assert_eq!(requests[0].url.as_str(), "http://example.com/dir/next.html");
    assert!(requests[0].new_tab, "the page was replaced instead");
    assert_eq!(text(&doc, "out"), "null;");
}

#[test]
fn a_load_time_open_opens_nothing() {
    let (doc, links) = page("out(String(window.open('next.html')));");
    assert!(links.take().is_empty(), "a tab opened without a click");
    assert_eq!(text(&doc, "out"), "null;");
}

#[test]
fn one_click_opens_one_tab() {
    let (mut doc, links) = page(
        "document.getElementById('go').addEventListener('click', () => {
           window.open('a.html'); window.open('b.html'); window.open('c.html');
         });",
    );
    click(&mut doc, "go");
    let requests = links.take();
    assert_eq!(
        requests.len(),
        1,
        "one click opened {} tabs",
        requests.len()
    );
    assert_eq!(requests[0].url.as_str(), "http://example.com/dir/a.html");
}

#[test]
fn a_self_target_navigates_in_place() {
    let (mut doc, links) = page(
        "document.getElementById('go').addEventListener('click', () => {
           window.open('next.html', '_self');
         });",
    );
    click(&mut doc, "go");
    let request = links.take_last().expect("nothing was queued");
    assert_eq!(request.url.as_str(), "http://example.com/dir/next.html");
    assert!(!request.new_tab, "a _self open went to a new tab");
}

#[test]
fn an_open_from_a_timer_after_the_click_opens_nothing() {
    let (mut doc, links) = page(
        "document.getElementById('go').addEventListener('click', () => {
           setTimeout(() => { out(String(window.open('later.html'))); }, 0);
         });",
    );
    click(&mut doc, "go");
    std::thread::sleep(std::time::Duration::from_millis(20));
    doc.tick(std::time::Instant::now());
    assert!(links.take().is_empty(), "a timer opened a tab");
    assert_eq!(text(&doc, "out"), "null;");
}

/// A script's `el.click()` is not the user's press: the click the shell plays for it must not carry the
/// activation mark, or a page opens a tab with no input of its own.
#[test]
fn a_script_click_from_a_timer_opens_no_tab() {
    let (mut doc, links) = page(
        "const b = document.getElementById('go');
         b.addEventListener('click', () => { out(String(window.open('timer.html'))); });
         setTimeout(() => b.click(), 0);",
    );
    doc.tick(std::time::Instant::now());
    assert_eq!(text(&doc, "out"), "null;", "the timer's click never ran");
    assert!(links.take().is_empty(), "a script click opened a tab");
}

#[test]
fn a_script_click_at_load_opens_no_tab() {
    let (mut doc, links) = page(
        "const b = document.getElementById('go');
         b.addEventListener('click', () => { out(String(window.open('load.html'))); });
         b.click();",
    );
    doc.tick(std::time::Instant::now());
    assert_eq!(text(&doc, "out"), "null;", "the load-time click never ran");
    assert!(links.take().is_empty(), "a script click opened a tab");
}

#[test]
fn a_pointer_click_on_the_same_button_still_opens_one_tab() {
    let (mut doc, links) = page(
        "const b = document.getElementById('go');
         b.addEventListener('click', () => { out(String(window.open('next.html'))); });
         b.click();",
    );
    doc.tick(std::time::Instant::now());
    links.take();
    click(&mut doc, "go");
    let requests = links.take();
    assert_eq!(
        requests.len(),
        1,
        "a real click opened {} tabs",
        requests.len()
    );
    assert_eq!(requests[0].url.as_str(), "http://example.com/dir/next.html");
    assert!(requests[0].new_tab, "the page was replaced instead");
}

/// A held key repeats `keydown`, but only the first press is the user's: the repeats open nothing,
/// so holding a key in a page that opens a tab on keydown opens one tab, not one per repeat.
#[test]
fn a_held_key_opens_one_tab_not_one_per_repeat() {
    use blitz_traits::events::{BlitzKeyEvent, KeyState};
    let (mut doc, links) = page(
        "let n = 0; document.addEventListener('keydown', () => { window.open('k' + (n++) + '.html'); });",
    );
    let key = |repeat| BlitzKeyEvent {
        key: "a".parse().unwrap(),
        code: "KeyA".parse().unwrap(),
        modifiers: Default::default(),
        location: Default::default(),
        is_auto_repeating: repeat,
        is_composing: false,
        state: KeyState::Pressed,
        text: Some("a".into()),
    };
    // Each press is delivered as the shell does, one at a time: the window takes the tab request
    // before the next event.
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(key(false))));
    let mut opened = links.take().len();
    assert_eq!(opened, 1, "a press did not open its tab");
    for _ in 0..5 {
        doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(key(true))));
        opened += links.take().len();
    }
    assert_eq!(opened, 1, "a held key opened {opened} tabs");
}
