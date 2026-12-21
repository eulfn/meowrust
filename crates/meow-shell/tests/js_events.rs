//! M6 part 2 (D27): clicks reach page listeners through Blitz's own event dispatch, timers are driven by
//! `PageDoc::tick`, and `preventDefault` stops our navigation. Window-free: synthetic events like M4/M5.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::Document;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::build_page_named;
use meow_shell::interact::{Activation, LinkNav, scroll_for_key, scroll_to_fragment};
use meow_shell::new_window_name;
use meow_shell::page::PageDoc;
use winit::keyboard::KeyCode;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");

fn page(html: &str) -> (PageDoc, LinkNav) {
    let mut doc = build_page(html, "http://example.com/dir/inline.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    // What the window does once its own queue is installed: a load-time script's navigation waits
    // in the page and is played here (KNOWN_ISSUES, M6).
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

/// [`named_page`] at another address: the tab's cell, and a document from wherever `url` names.
fn named_page_at(html: &str, url: &str, name: meow_shell::WindowName) -> (PageDoc, LinkNav) {
    let mut doc = build_page_named(html, url, None, None, name, "UTF-8", None, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

/// [`named_page`]: [`named_page_at`] the fixture's address.
fn named_page(html: &str, name: meow_shell::WindowName) -> (PageDoc, LinkNav) {
    named_page_at(html, "http://example.com/dir/inline.html", name)
}

fn fixture() -> (PageDoc, LinkNav) {
    page(&std::fs::read_to_string(format!("{DIR}js_events.html")).unwrap())
}

/// A loopback server that counts the requests it answers and serves `html` to each; the page is built
/// from the same string, so any request at all shows in the counter.
fn serving(html: &'static str) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            seen.fetch_add(1, Ordering::SeqCst);
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n",
                html.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(html.as_bytes()).ok();
        }
    });
    (base, count)
}

fn click(doc: &mut PageDoc, selector: &str) {
    let id = doc.query_selector(selector).unwrap().unwrap();
    let event = doc
        .get_node(id)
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
fn a_click_listener_changes_the_page() {
    let (mut doc, _) = fixture();
    assert_eq!(text(&doc, "count"), "0");
    for _ in 0..3 {
        click(&mut doc, "#btn");
    }
    assert_eq!(text(&doc, "count"), "3");
}

/// Space on a focused checkbox toggles it and fires `input` then `change`, as a browser's activation
/// does; the control reads back checked.
#[test]
fn space_on_a_focused_checkbox_fires_input_then_change() {
    let (mut doc, _) = page(
        "<!doctype html><title>Toggle</title><body><input id=cb type=checkbox>\
         <p id=seen></p><script>\
         const cb = document.getElementById('cb');\
         cb.addEventListener('input', function () {\
           document.getElementById('seen').textContent += 'input;'; });\
         cb.addEventListener('change', function () {\
           document.getElementById('seen').textContent += 'change;'; });\
         </script></body>",
    );
    let cb = doc.query_selector("#cb").unwrap().unwrap();
    doc.set_focus_to(cb);
    assert_eq!(doc.activate(true), Activation::Clicked);
    assert_eq!(text(&doc, "seen"), "input;change;");
    assert_eq!(
        doc.get_node(cb)
            .unwrap()
            .element_data()
            .unwrap()
            .checkbox_input_checked(),
        Some(true)
    );
}

/// A page whose controls each append their id to `#seen` on `change`: a missing event, a second
/// one, or one on the wrong control of the group all read back in that text. The label carries a box
/// of its own, so a synthetic click can land on it (layout gives an inline label none here).
fn change_page() -> (PageDoc, LinkNav) {
    page(
        "<!doctype html><title>Change</title><body>\
         <input id=cb type=checkbox>\
         <label id=lab for=cb style=\"display:inline-block;width:80px;height:20px\">checkbox</label>\
         <input id=one type=radio name=group>\
         <input id=two type=radio name=group>\
         <input id=off type=checkbox disabled>\
         <input id=offr type=radio name=group disabled>\
         <p id=seen></p><script>\
         ['cb', 'one', 'two', 'off', 'offr'].forEach(function (id) {\
           document.getElementById(id).addEventListener('change', function () {\
             document.getElementById('seen').textContent += id + ';';\
           });\
         });\
         </script></body>",
    )
}

/// A pointer click on a checkbox toggles it and fires `change` once for it (KNOWN_ISSUES listed
/// `change` as text fields only, so a checkbox's listener never ran on a click).
#[test]
fn a_checkbox_click_fires_change_once_for_the_clicked_control() {
    let (mut doc, _) = change_page();
    click(&mut doc, "#cb");
    assert_eq!(text(&doc, "seen"), "cb;");
    // A checkbox toggles on every activation, so the second click is a second real change.
    click(&mut doc, "#cb");
    assert_eq!(text(&doc, "seen"), "cb;cb;");
}

/// A click on a `<label>` stands for its control: the toggle and its `change` fire on the checkbox.
#[test]
fn a_label_click_fires_change_for_the_control_it_stands_for() {
    let (mut doc, _) = change_page();
    click(&mut doc, "#lab");
    assert_eq!(text(&doc, "seen"), "cb;");
    let cb = doc.query_selector("#cb").unwrap().unwrap();
    assert_eq!(
        doc.get_node(cb)
            .unwrap()
            .element_data()
            .unwrap()
            .checkbox_input_checked(),
        Some(true)
    );
}

/// Clicking a radio fires `change` for that radio only: the sibling the group unchecks changes
/// state too, but it was not activated, so its listener must not run.
#[test]
fn a_radio_click_fires_change_for_the_clicked_radio_not_its_group() {
    let (mut doc, _) = change_page();
    click(&mut doc, "#one");
    click(&mut doc, "#two");
    assert_eq!(text(&doc, "seen"), "one;two;");
}

/// Blitz queues an `input` for a radio click even when the radio was already checked; the state
/// did not move, so no `change` may fire.
#[test]
fn a_second_click_on_the_checked_radio_fires_no_change() {
    let (mut doc, _) = change_page();
    click(&mut doc, "#one");
    click(&mut doc, "#one");
    assert_eq!(text(&doc, "seen"), "one;");
}

/// A click on a `disabled` control fires no `change` and leaves it unchecked.
#[test]
fn a_click_on_a_disabled_control_fires_no_change() {
    let (mut doc, _) = change_page();
    click(&mut doc, "#off");
    click(&mut doc, "#offr");
    assert_eq!(text(&doc, "seen"), "");
    for id in ["#off", "#offr"] {
        let n = doc.query_selector(id).unwrap().unwrap();
        assert_eq!(
            doc.get_node(n)
                .unwrap()
                .element_data()
                .unwrap()
                .checkbox_input_checked(),
            Some(false),
            "{id} stays unchecked"
        );
    }
}

/// M5: on a scripted page the click still submits the image button, with where it was clicked, after
/// the page's own listeners have run.
#[test]
fn an_image_button_on_a_scripted_page_submits_its_coordinates() {
    let (mut doc, links) = page(
        "<!doctype html><title>Image</title><body>\
         <form action=\"http://example.test/one\" method=\"post\">\
         <input type=\"image\" id=\"go\" name=\"go\" style=\"width:100px;height:40px\" alt=\"go\">\
         </form><script>document.getElementById('go').addEventListener('click', function () {});\
         </script></body>",
    );
    let size = doc
        .get_node(doc.query_selector("#go").unwrap().unwrap())
        .unwrap()
        .final_layout()
        .size;
    let (x, y) = (
        (size.width / 2.0).round() as i32,
        (size.height / 2.0).round() as i32,
    );
    click(&mut doc, "#go");
    let request = links.take_last().expect("the form submitted");
    let body = String::from_utf8(request.post.expect("a POST body").1).expect("utf8");
    assert_eq!(body, format!("go={x}.{y}&go.x={x}&go.y={y}"));
}

/// A page that cancels the `submit` event stops the image button's submission as well.
#[test]
fn a_prevented_submit_stops_an_image_button() {
    let (mut doc, links) = page(
        "<!doctype html><title>Image</title><body>\
         <form action=\"http://example.test/one\" method=\"post\">\
         <input type=\"image\" id=\"go\" name=\"go\">\
         </form><script>document.querySelector('form').addEventListener('submit', \
         function (event) { event.preventDefault(); });</script></body>",
    );
    click(&mut doc, "#go");
    assert!(
        links.take_last().is_none(),
        "a prevented submit sent a request"
    );
}

#[test]
fn the_500ms_timer_fires_on_tick_not_before() {
    let (mut doc, _) = fixture();
    let t = Instant::now();
    assert!(!doc.tick(t + Duration::from_millis(100)));
    assert!(text(&doc, "later").starts_with("waiting"));
    let due = doc.next_timer().unwrap();
    assert!(due > t + Duration::from_millis(300), "{:?}", due - t);
    assert!(doc.tick(t + Duration::from_millis(700)));
    assert_eq!(text(&doc, "later"), "timer fired after 500 ms");
    assert!(doc.next_timer().is_none());
}

#[test]
fn prevent_default_on_a_link_stops_navigation() {
    let (mut doc, links) = fixture();
    click(&mut doc, "#stay");
    assert!(links.take().is_empty());
    click(&mut doc, "#go");
    assert_eq!(links.take().len(), 1);
}

/// A `target=_blank` link with a real layout box (an inline anchor's synthetic click can land on
/// the wrong node, as `fixtures/links.html`'s block links avoid) and a click listener on it.
fn blank_page(listener: &str) -> String {
    format!(
        "<!doctype html><html><head><title>blank</title></head><body>\
         <a id=blank target=_blank href=nav_b.html style=\"display:block;height:40px\">new tab</a>\
         <p id=seen>0</p><script>\
         document.getElementById('blank').addEventListener('click', function (event) {{ {listener} }});\
         </script></body></html>"
    )
}

/// Alpha item 3 (M4): a `target=_blank` link is the page's click first. Enter on it runs the page's
/// listener, and the navigation Blitz queues for that click still opens behind the active tab.
#[test]
fn enter_on_a_target_blank_link_reaches_the_page_and_still_opens_a_tab() {
    let (mut doc, links) = page(&blank_page(
        "document.getElementById('seen').textContent = 'clicked';",
    ));
    let id = doc.query_selector("#blank").unwrap().unwrap();
    assert!(doc.set_focus_to(id), "the link did not take focus");
    doc.activate(false);
    assert_eq!(
        text(&doc, "seen"),
        "clicked",
        "the page's click listener did not run"
    );
    let request = links.take_last().expect("the blank link was not queued");
    assert_eq!(request.url.as_str(), "http://example.com/dir/nav_b.html");
    assert!(request.new_tab, "the link was queued in place");
    assert!(request.post.is_none());
}

/// A listener that `preventDefault`s the click keeps Enter's background tab shut: the tab is the
/// navigation the click queues, and Blitz skips it.
#[test]
fn a_prevented_target_blank_click_queues_no_tab() {
    let (mut doc, links) = page(&blank_page("event.preventDefault();"));
    let id = doc.query_selector("#blank").unwrap().unwrap();
    assert!(doc.set_focus_to(id));
    doc.activate(false);
    assert!(
        links.take().is_empty(),
        "a prevented blank click still queued a tab"
    );
}

/// The pointer press takes the same path: the click under the pointer is the page's first, and the
/// background tab is the navigation it queues.
#[test]
fn a_pointer_press_on_a_target_blank_link_reaches_the_page_first() {
    let (mut doc, links) = page(&blank_page(
        "document.getElementById('seen').textContent = 'clicked';",
    ));
    let id = doc.query_selector("#blank").unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    // A real pointer move put the pointer over the link before the press.
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
    assert!(
        doc.blank_link_click(),
        "the press was not on the blank link"
    );
    assert_eq!(
        text(&doc, "seen"),
        "clicked",
        "the page's click listener did not run"
    );
    let request = links.take_last().expect("the blank link was not queued");
    assert!(request.new_tab, "the link was queued in place");
}

/// And a pointer listener's `preventDefault` keeps the tab shut the same way.
#[test]
fn a_prevented_pointer_press_queues_no_tab() {
    let (mut doc, links) = page(&blank_page("event.preventDefault();"));
    let id = doc.query_selector("#blank").unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
    assert!(doc.blank_link_click());
    assert!(
        links.take().is_empty(),
        "a prevented blank press queued a tab"
    );
}

/// A listener that rewrites the link's `href` during its own click decides where the click goes, and
/// the tab still opens: the URL is the one the element holds when the click's own navigation is
/// queued, not the one the press was dispatched with (review of 048ecee, "the mark compares URLs").
#[test]
fn a_listener_that_rewrites_a_blank_links_href_still_opens_a_tab() {
    let (mut doc, links) = page(&blank_page("this.setAttribute('href', '/other');"));
    let id = doc.query_selector("#blank").unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
    assert!(
        doc.blank_link_click(),
        "the press was not on the blank link"
    );

    let request = links.take_last().expect("the blank link was not queued");
    assert_eq!(request.url.as_str(), "http://example.com/other");
    assert!(
        request.new_tab,
        "the rewritten blank link was queued in place"
    );
}

/// The same listener with `preventDefault` keeps the tab shut, whatever it did to the `href`.
#[test]
fn a_prevented_rewrite_of_a_blank_link_queues_no_tab() {
    let (mut doc, links) = page(&blank_page(
        "event.preventDefault(); this.setAttribute('href', '/other');",
    ));
    let id = doc.query_selector("#blank").unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(event)));
    assert!(doc.blank_link_click());
    assert!(
        links.take().is_empty(),
        "a prevented blank press queued a tab"
    );
}

/// A link with no `target` is still the tab's own navigation when its listener rewrites the `href`:
/// the blank mark belongs to the click, not to a URL resolved before the listeners ran.
#[test]
fn a_listener_that_rewrites_a_plain_links_href_navigates_in_place() {
    let (mut doc, links) = page(
        "<a id=plain href='/one' style=\"display:block;height:40px\">go</a><script>
          document.getElementById('plain').addEventListener('click', function () {
            this.setAttribute('href', '/other');
          });
        </script>",
    );
    let id = doc.query_selector("#plain").unwrap().unwrap();
    assert!(doc.set_focus_to(id));
    doc.activate(false);

    let request = links.take_last().expect("the plain link was not queued");
    assert_eq!(request.url.as_str(), "http://example.com/other");
    assert!(!request.new_tab, "a plain link opened a tab");
}

#[test]
fn prevent_default_on_a_form_submit_stops_navigation() {
    let form = |script: &str| {
        format!(
            "<form id=f action=/s><p><input type=text name=q></p><p><input id=b type=submit value=Go></p></form>
             <script>{script}</script>"
        )
    };
    let (mut doc, links) = page(&form(
        "document.getElementById('f').addEventListener('submit', e => { e.preventDefault(); \
         document.title = 'blocked'; });",
    ));
    click(&mut doc, "#b");
    assert!(links.take().is_empty());

    let (mut doc, links) = page(&form(""));
    click(&mut doc, "#b");
    assert_eq!(links.take().len(), 1);
}

#[test]
fn an_exception_in_a_handler_is_caught_and_the_next_one_runs() {
    let (mut doc, _) = page(
        "<button id=b>b</button><p id=p>0</p><script>
          var b = document.getElementById('b');
          b.onclick = function () { throw new Error('boom'); };
          b.addEventListener('click', function () { document.getElementById('p').textContent = 'ran'; });
        </script>",
    );
    click(&mut doc, "#b");
    assert_eq!(text(&doc, "p"), "ran");
    let errs = doc.take_js_errors();
    assert!(
        errs.iter()
            .any(|e| e.contains("click handler") && e.contains("boom")),
        "{errs:?}"
    );
}

#[test]
fn assigning_location_href_navigates_through_the_link_queue() {
    let (mut doc, links) = page(
        "<button id=b>b</button><script>
          document.getElementById('b').onclick = function () { location.href = 'nav_b.html'; };
        </script>",
    );
    click(&mut doc, "#b");
    let urls: Vec<String> = links
        .take()
        .iter()
        .map(|request| request.url.to_string())
        .collect();
    assert_eq!(urls, ["http://example.com/dir/nav_b.html"]);
}

/// KNOWN_ISSUES (M6): `location.href` in a script that runs while the page loads reaches this
/// document before the window has installed its `LinkNav`, so the request used to be dropped. It is
/// queued with the page and delivered once the window's queue is in place, as a click's is.
#[test]
fn a_load_time_location_href_reaches_the_page_queue() {
    let (_, links) = page("<script>location.href = '/next';</script>");
    let sent = links.take();
    assert_eq!(sent.len(), 1, "a load-time location.href went nowhere");
    assert_eq!(sent[0].url.path(), "/next");
    assert_eq!(
        sent[0].download,
        meow_shell::nav::Download::Refuse,
        "the script's navigation mark was lost"
    );
}

#[test]
fn onclick_attribute_handlers_run() {
    let (mut doc, _) = page(
        "<button id=b onclick=\"document.getElementById('p').textContent='attr'\">b</button><p id=p>0</p>",
    );
    click(&mut doc, "#b");
    assert_eq!(text(&doc, "p"), "attr");
}

fn press(doc: &mut PageDoc, key: &str, code: &str) {
    let text = (key.chars().count() == 1).then(|| key.into());
    let event = |state| BlitzKeyEvent {
        key: key.parse().unwrap(),
        code: code.parse().unwrap(),
        modifiers: Default::default(),
        location: Default::default(),
        is_auto_repeating: false,
        is_composing: false,
        state,
        text: text.clone(),
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(event(
        KeyState::Pressed,
    ))));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyUp(event(
        KeyState::Released,
    ))));
}

#[test]
fn typing_reaches_keydown_and_input_listeners_and_value_reads_the_field() {
    let (mut doc, _) = page(
        "<input id=q type=text><p id=out></p><p id=keys></p><script>
          var q = document.getElementById('q');
          q.addEventListener('input', function (e) {
            document.getElementById('out').textContent = q.value + '|' + e.data;
          });
          q.addEventListener('keydown', function (e) {
            document.getElementById('keys').textContent += e.key;
          });
        </script>",
    );
    click(&mut doc, "#q");
    press(&mut doc, "a", "KeyA");
    press(&mut doc, "b", "KeyB");
    assert_eq!(text(&doc, "out"), "ab|ab");
    assert_eq!(text(&doc, "keys"), "ab");
}

#[test]
fn enter_in_a_field_fires_submit_and_prevent_default_blocks_it() {
    let (mut doc, links) = page(
        "<form id=f action=/s><input id=q type=text name=q></form><script>
          document.getElementById('f').addEventListener('submit', function (e) { e.preventDefault(); });
        </script>",
    );
    click(&mut doc, "#q");
    press(&mut doc, "Enter", "Enter");
    assert!(links.take().is_empty());

    let (mut doc, links) =
        page("<form action=/s><input id=q type=text name=q></form><script>1</script>");
    click(&mut doc, "#q");
    press(&mut doc, "Enter", "Enter");
    assert_eq!(links.take().len(), 1);
}

#[test]
fn a_submit_carries_what_the_click_handler_wrote() {
    // P2-4: the form is read after the page's own listeners ran, not before them.
    let (mut doc, links) = page(
        "<form action=/s><input type=hidden id=h name=h value=old>\
         <input id=b type=submit value=Go></form>\
         <script>document.getElementById('b').addEventListener('click', () => \
           { document.getElementById('h').value = 'new'; });</script>",
    );
    click(&mut doc, "#b");
    let sent = links.take();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url.query(), Some("h=new"), "{:?}", sent[0].url);
}

#[test]
fn assigning_location_navigates() {
    // P2-5: `location = url` queues a navigation and leaves `location` an object.
    let (mut doc, links) = page(
        "<script>setTimeout(() => { location = '/next'; \
         document.title = typeof location + ':' + location.pathname; }, 0);</script>",
    );
    assert!(doc.tick(Instant::now() + Duration::from_secs(1)));
    let sent = links.take();
    assert_eq!(sent.len(), 1, "location = url queued no navigation");
    assert_eq!(sent[0].url.path(), "/next");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "object:/dir/inline.html"
    );
}

#[test]
fn location_replace_reload_and_document_location_navigate() {
    // Each API queues a navigation of its own. The queue keeps only the newest request per document,
    // so one script calling all three would leave just the last; each runs on a page of its own.
    for (script, path) in [
        ("location.replace('/a')", "/a"),
        ("location.reload()", "/dir/inline.html"),
        ("document.location = '/b'", "/b"),
    ] {
        let (mut doc, links) = page(&format!(
            "<script>setTimeout(() => {{ {script}; }}, 0);</script>"
        ));
        assert!(
            doc.tick(Instant::now() + Duration::from_secs(1)),
            "{script} did not run"
        );
        let sent = links.take();
        assert_eq!(sent.len(), 1, "{script} queued no navigation");
        assert_eq!(sent[0].url.path(), path, "{script}");
    }
}

/// `location.hash = …` is the fragment move a clicked `#link` makes: it queues the same-document
/// navigation `location.href` queues, and the shell scrolls the document it has to that element — no
/// fetch, same document — and clears back to the top with `""`. An equal value changes neither the
/// scroll nor the queue, and `location.hash` reads back what was set.
#[test]
fn setting_location_hash_scrolls_the_page_without_a_request() {
    const HASH_PAGE: &str = "<!doctype html><title>Hash</title><body>\
<div id=one>one</div><div style=\"height:2400px\"></div><div id=two>two</div>\
<p id=seen></p><p id=again></p><p id=top></p><script>\
setTimeout(function () { location.hash = '#two'; \
  document.getElementById('seen').textContent = location.hash; }, 0);\
setTimeout(function () { location.hash = '#two'; \
  document.getElementById('again').textContent = location.hash; }, 60);\
setTimeout(function () { location.hash = ''; \
  document.getElementById('top').textContent = String(location.hash); }, 120);\
</script></body>";
    let (base, requests) = serving(HASH_PAGE);
    let mut doc = build_page(HASH_PAGE, &format!("{base}/hash.html"), None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    let id = doc.id();

    // The first timer sets `#two` and reads it back. Timers run on the engine's clock, from the
    // moment the engine was built; a tick a fixed time after this line lands past the next timer on a
    // loaded machine, so ask the engine when its next timer is due and tick just past that.
    let due = doc.next_timer().expect("the first timer") + Duration::from_millis(1);
    assert!(doc.tick(due), "the timer did not run");
    assert_eq!(
        requests.load(Ordering::SeqCst),
        0,
        "setting the hash fetched"
    );
    let request = links
        .take_last_for(id)
        .expect("location.hash = '#two' queued no navigation");
    assert_eq!(request.url.fragment(), Some("two"));
    assert!(
        scroll_to_fragment(&mut doc, &request.url, request.fragment),
        "a fragment of the page on screen must scroll it, not load another"
    );
    assert!(
        doc.viewport_scroll().y > 1000.0,
        "{:?}",
        doc.viewport_scroll()
    );
    assert_eq!(text(&doc, "seen"), "#two");
    assert!(
        doc.get_element_by_id("two").is_some(),
        "the page lost its document"
    );

    // The same value again: nothing is queued and nothing moves. The first setter also queued a
    // 0 ms `hashchange`, so tick timer by timer until the second setter has run.
    let scrolled = doc.viewport_scroll().y;
    for _ in 0..4 {
        let due = doc.next_timer().expect("a timer") + Duration::from_millis(1);
        assert!(doc.tick(due), "the timer did not run");
        if text(&doc, "again") == "#two" {
            break;
        }
    }
    assert!(
        links.take_last_for(id).is_none(),
        "an equal hash queued a navigation"
    );
    assert_eq!(doc.viewport_scroll().y, scrolled);
    assert_eq!(text(&doc, "again"), "#two");

    // An empty value clears the fragment and returns to the top.
    let mut cleared = None;
    for _ in 0..3 {
        let due = doc.next_timer().expect("a timer") + Duration::from_millis(1);
        assert!(doc.tick(due), "the timer did not run");
        if let Some(request) = links.take_last_for(id) {
            cleared = Some(request);
            break;
        }
    }
    let request = cleared.expect("location.hash = '' queued no navigation");
    // A clear leaves the bare `#` a browser leaves: an empty fragment, not no fragment.
    assert_eq!(request.url.fragment(), Some(""));
    assert!(scroll_to_fragment(&mut doc, &request.url, request.fragment));
    assert_eq!(doc.viewport_scroll().y, 0.0);
    assert_eq!(text(&doc, "top"), "");
    assert_eq!(doc.id(), id, "the page kept its document");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
    assert_eq!(requests.load(Ordering::SeqCst), 0, "a fragment fetched");
}

/// A page loaded at `#one` that sets `#two` and then back to `#one` scrolls both ways and fetches
/// nothing: the second request names the loaded address with the loaded fragment, so the URL rule
/// alone would have called it a reload. The mark is what makes it a scroll.
#[test]
fn hash_assignments_never_reload_not_even_back_to_the_loaded_fragment() {
    const HASH_PAGE: &str = "<!doctype html><title>Hash</title><body>\
<div id=one>one</div><div style=\"height:2400px\"></div><div id=two>two</div>\
<script>\
setTimeout(function () { location.hash = '#two'; }, 0);\
setTimeout(function () { location.hash = '#one'; }, 5000);\
</script></body>";
    let (base, requests) = serving(HASH_PAGE);
    let mut doc = build_page(HASH_PAGE, &format!("{base}/hash.html#one"), None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    let id = doc.id();
    let start = Instant::now();

    assert!(
        doc.tick(start + Duration::from_millis(10)),
        "the timer did not run"
    );
    let request = links
        .take_last_for(id)
        .expect("location.hash = '#two' queued no navigation");
    assert!(request.fragment, "the setter's request lost its mark");
    assert_eq!(request.url.fragment(), Some("two"));
    assert!(scroll_to_fragment(&mut doc, &request.url, request.fragment));
    assert!(
        doc.viewport_scroll().y > 1000.0,
        "{:?}",
        doc.viewport_scroll()
    );

    // Back to the fragment the page was loaded at: the same address, and still no load. Both timers
    // count from the page's clock, which started before `start`: 5 s keeps the second one past any
    // build time, so the first tick cannot run it too (a loaded laptop made the old 60 ms one do so).
    assert!(
        doc.tick(start + Duration::from_millis(5100)),
        "the timer did not run"
    );
    let request = links
        .take_last_for(id)
        .expect("location.hash = '#one' queued no navigation");
    assert!(request.fragment, "the setter's request lost its mark");
    assert_eq!(request.url.fragment(), Some("one"));
    assert!(
        scroll_to_fragment(&mut doc, &request.url, request.fragment),
        "back to the loaded fragment must scroll, not load"
    );
    assert!(
        doc.viewport_scroll().y < 100.0,
        "{:?}",
        doc.viewport_scroll()
    );
    // The URL rule on its own reads this request as a reload of the loaded address.
    assert!(
        !scroll_to_fragment(&mut doc, &request.url, false),
        "the URL rule alone must not answer for an unmarked request"
    );
    assert_eq!(doc.id(), id, "the page kept its document");
    assert_eq!(requests.load(Ordering::SeqCst), 0, "a fragment fetched");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// After `pushState` moved the entry's path, `location.hash = 'x'` is still a same-document move: the
/// request names `/hash/inbox#x`, which the page never loaded, and the URL rule alone would fetch it.
#[test]
fn a_hash_after_pushstate_scrolls_instead_of_loading_the_pushed_path() {
    const PAGE: &str = "<!doctype html><title>Hash</title><body>\
<p id=path></p><script>\
history.pushState(null, '', '/hash/inbox');\
location.hash = 'x';\
document.getElementById('path').textContent = location.pathname;\
</script></body>";
    let (base, requests) = serving(PAGE);
    let mut doc = build_page(PAGE, &format!("{base}/hash.html"), None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(std::sync::Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    let id = doc.id();

    let request = links
        .take_last_for(id)
        .expect("a hash after pushState queued no navigation");
    assert!(request.fragment, "the setter's request lost its mark");
    assert_eq!(request.url.path(), "/hash/inbox");
    assert_eq!(request.url.fragment(), Some("x"));
    assert!(
        scroll_to_fragment(&mut doc, &request.url, request.fragment),
        "a hash on a pushed path must not load the pushed path"
    );
    assert_eq!(text(&doc, "path"), "/hash/inbox");
    assert_eq!(doc.id(), id, "the page kept its document");
    assert_eq!(requests.load(Ordering::SeqCst), 0, "a fragment fetched");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// The fragment setter and a history move each fire exactly one `hashchange` on `window`, queued
/// after the calling script: the setter for every real change, the traversal only when the fragment
/// differs, with absolute `oldURL`/`newURL`. An equal assignment fires nothing.
#[test]
fn location_hash_and_history_moves_fire_one_hashchange_each() {
    const PAGE: &str = r#"<!doctype html><title>Hashchange</title><body>
<p id=log></p><script>
var log = document.getElementById('log');
var frag = function (url) { return String(url).split('#')[1] || ''; };
window.addEventListener('hashchange', function (e) {
  log.textContent += frag(e.oldURL) + '>' + frag(e.newURL) + '|';
});
setTimeout(function () { location.hash = '#one'; }, 0);
setTimeout(function () { location.hash = '#two'; }, 5000);
setTimeout(function () { location.hash = '#two'; }, 10000);
setTimeout(function () { history.back(); }, 15000);
</script></body>"#;
    let (mut doc, _links) = page(PAGE);
    let start = Instant::now();
    // The timers count from the page's clock, which started before `start`; the 5 s steps keep each
    // tick to its own timer however slow the build was.
    for at in [10u64, 5100, 10100, 15100] {
        assert!(
            doc.tick(start + Duration::from_millis(at)),
            "a timer due at {at} ms did not run"
        );
    }
    assert_eq!(
        text(&doc, "log"),
        ">one|one>two|two>one|",
        "the hashchange log"
    );
    assert!(doc.take_js_errors().is_empty(), "the page logged an error");
}

fn focus(doc: &mut PageDoc, selector: &str) {
    let id = doc.query_selector(selector).unwrap().unwrap();
    assert!(doc.set_focus_to(id), "{selector} takes focus");
}

#[test]
fn enter_on_a_focused_button_runs_the_pages_click_listener() {
    // P2-7: the key is a click through the page's own document, so its listeners run.
    let (mut doc, _) = page(
        "<button id=b>go</button><i id=o>0</i><script>\
         document.getElementById('b').addEventListener('click', () => \
           { document.getElementById('o').textContent = 'clicked'; });</script>",
    );
    focus(&mut doc, "#b");
    assert_eq!(doc.activate(false), Activation::Clicked);
    assert_eq!(text(&doc, "o"), "clicked");
}

#[test]
fn enter_on_a_focused_link_follows_it_unless_the_page_prevents_the_click() {
    let (mut doc, links) = page("<a id=a href=/next>n</a><script>1</script>");
    focus(&mut doc, "#a");
    assert_eq!(doc.activate(false), Activation::Clicked);
    let sent = links.take();
    assert_eq!(sent.len(), 1, "the click on the link queued no navigation");
    assert_eq!(sent[0].url.path(), "/next");

    let (mut doc, links) = page(
        "<a id=a href=/next>n</a><script>\
         document.getElementById('a').addEventListener('click', (e) => e.preventDefault());</script>",
    );
    focus(&mut doc, "#a");
    assert_eq!(doc.activate(false), Activation::Clicked);
    assert!(
        links.take().is_empty(),
        "preventDefault did not stop the link"
    );
}

#[test]
fn a_file_input_added_by_a_script_is_inert_when_activated() {
    // `setAttribute` retypes an input Blitz parsed as text: no file-input shadow children exist for
    // the click default action to index. Neither Enter nor a pointer click may panic or navigate.
    let (mut doc, links) = page(
        "<input id=x><script>document.getElementById('x').setAttribute('type','file')</script>",
    );
    focus(&mut doc, "#x");
    assert_eq!(doc.activate(false), Activation::None);
    click(&mut doc, "#x");
    assert!(links.take().is_empty(), "a file input submits nothing");
}

/// `HTMLElement.click()`: the shell plays a script's click through the pointer path, so the page's
/// listeners run with the element as target, bubbling and cancelable as a real click's are.
#[test]
fn a_scripts_click_runs_the_pages_listeners_with_the_element_as_target() {
    let (mut doc, _links) = page(
        "<!doctype html><title>click</title><body>\
         <button id=\"b\">b</button><p id=\"log\"></p>\
         <script>\
           var b = document.getElementById('b');\
           b.addEventListener('click', function (e) {\
             document.getElementById('log').textContent = e.target.id + ',' + e.bubbles + ',' + e.cancelable;\
           });\
           b.click();\
         </script></body>",
    );
    // The click is played on the event loop, as a user's would be, once the page has a layout.
    doc.tick(Instant::now());
    assert_eq!(text(&doc, "log"), "b,true,true");
}

/// The HTML standard's click-in-progress flag: a `click()` on the element whose own click is being
/// dispatched is a no-op. Without it a handler's `click()` re-queues itself forever, and the window
/// thread never returns to the event loop (review of ac8b4f6, blocker 2). The handler stops after a
/// bounded number of clicks so a regression fails this assertion instead of hanging the suite.
#[test]
fn a_click_handler_that_clicks_itself_ends() {
    let (mut doc, _links) = page(
        "<!doctype html><title>click</title><body>\
         <button id=\"b\">b</button><p id=\"log\">0</p>\
         <script>\
           var b = document.getElementById('b');\
           var log = document.getElementById('log');\
           b.addEventListener('click', function () {\
             window.n = (window.n || 0) + 1;\
             log.textContent = String(window.n);\
             if (window.n < 20) { b.click(); b.click(); }\
           });\
           b.click();\
         </script></body>",
    );
    for _ in 0..5 {
        doc.tick(Instant::now());
    }
    let played: i32 = text(&doc, "log").parse().unwrap();
    assert!(
        played <= 5,
        "one tick played {played} clicks: a self-clicking handler never ends"
    );
}

/// [`PageDoc::drain_clicks`] plays one batch per tick, so a click a listener queues is a deadline of
/// its own: without it the event loop sleeps with the cascade stranded (review of ac8b4f6).
#[test]
fn a_click_a_listener_queues_wakes_the_loop() {
    let (mut doc, _links) = page(
        "<!doctype html><title>click</title><body>\
         <button id=\"a\">a</button><button id=\"c\">c</button><p id=\"log\">0</p>\
         <script>\
           var c = document.getElementById('c');\
           document.getElementById('a').addEventListener('click', function () { c.click(); });\
           c.addEventListener('click', function () {\
             document.getElementById('log').textContent = '1'; });\
           document.getElementById('a').click();\
         </script></body>",
    );
    doc.tick(Instant::now());
    assert_eq!(text(&doc, "log"), "0", "one batch per tick");
    assert!(
        doc.next_timer().is_some(),
        "the queued click left the loop asleep"
    );
    doc.tick(Instant::now());
    assert_eq!(text(&doc, "log"), "1");
}

/// A link's script click is the user's navigation through the `LinkNav` queue, but the script may
/// not save a download (S11).
#[test]
fn a_scripts_click_on_a_link_queues_the_navigation_but_may_not_save_a_download() {
    let (mut doc, links) = page(
        "<!doctype html><title>click</title><body>\
         <a id=\"go\" href=\"http://example.test/next\">next</a>\
         <script>document.getElementById('go').click();</script></body>",
    );
    doc.tick(Instant::now());
    let request = links.take_last().expect("the link's navigation is queued");
    assert_eq!(request.url.as_str(), "http://example.test/next");
    assert!(request.post.is_none(), "a link is a GET");
    assert_eq!(
        request.download,
        meow_shell::nav::Download::Refuse,
        "S11: a script may not start a download"
    );
}

#[test]
fn prevent_default_in_a_listener_stops_a_scripts_click_from_activating() {
    let (mut doc, links) = page(
        "<!doctype html><title>click</title><body>\
         <a id=\"go\" href=\"http://example.test/next\">next</a>\
         <script>\
           var a = document.getElementById('go');\
           a.addEventListener('click', function (e) { e.preventDefault(); });\
           a.click();\
         </script></body>",
    );
    doc.tick(Instant::now());
    assert!(
        links.take().is_empty(),
        "preventDefault stopped the link's navigation"
    );
}

#[test]
fn a_disabled_buttons_click_neither_runs_its_handler_nor_submits() {
    let (mut doc, links) = page(
        "<!doctype html><title>click</title><body>\
         <form action=\"http://example.test/one\" method=\"post\">\
         <button id=\"b\" disabled>go</button></form><p id=\"log\"></p>\
         <script>\
           document.getElementById('b').addEventListener('click', function () {\
             document.getElementById('log').textContent = 'ran';\
           });\
           document.getElementById('b').click();\
         </script></body>",
    );
    doc.tick(Instant::now());
    assert_eq!(text(&doc, "log"), "", "a disabled control fires nothing");
    assert!(
        links.take().is_empty(),
        "a disabled button does not submit its form"
    );
}

#[test]
fn a_click_chain_that_never_ends_stops_after_a_second_of_clicks() {
    // Two handlers that click() each other kept the window busy forever: `drain_clicks` plays one
    // batch per tick and each play queues the next click. Script-made clicks are bounded per second,
    // so the chain stops; the single click() the page made at load still runs its handler.
    let (mut doc, _) = page(
        "<!doctype html><body><p id=\"log\"></p><button id=\"a\">a</button><button id=\"b\">b</button><script>\
           let n = 0;\
           const log = () => { document.getElementById('log').textContent = String(n); };\
           const a = document.getElementById('a'), b = document.getElementById('b');\
           a.addEventListener('click', () => { n += 1; log(); b.click(); });\
           b.addEventListener('click', () => { n += 1; log(); a.click(); });\
           a.click();\
         </script></body>",
    );
    let mut now = Instant::now();
    doc.tick(now);
    assert_eq!(text(&doc, "log"), "1", "a single click() runs its handler");

    // The old loop played one more click every tick, so two hundred ticks meant two hundred runs.
    for _ in 0..200 {
        now += Duration::from_millis(10);
        doc.tick(now);
    }
    let n: u32 = text(&doc, "log").parse().expect("a count");
    assert!(n <= 64 + 16, "{n} clicks: the ping-pong chain was not cut");
}

/// KNOWN_ISSUES, JS events: a viewport scroll delivered no `scroll` event, so infinite scroll, sticky
/// headers and lazy loading never woke. The shell now fires one at the document and window, with the
/// new offset, after its own scroll (keyboard, `scroll_to`); a scroll that moves nothing fires none.
#[test]
fn a_window_name_belongs_to_the_tab_and_the_next_document_is_born_with_it() {
    let name = new_window_name();
    let (_doc, _) = named_page(
        "<!doctype html><title>x</title><script>window.name = 'flow-2';</script>",
        name.clone(),
    );
    assert_eq!(
        name.name.borrow().as_str(),
        "flow-2",
        "the write did not reach the tab"
    );

    // The next document in this tab — a link, a reload — is built with the same cell, so its
    // scripts (which run before the shell can do anything) already read the name.
    let (next, _) = named_page(
        "<!doctype html><title>x</title><script>document.title = window.name;</script>",
        name,
    );
    assert_eq!(
        next.find_title_node()
            .map(|n| n.text_content())
            .unwrap_or_default(),
        "flow-2"
    );
}

/// A name belongs to the site that wrote it, not to the tab for good: a navigation to another site
/// starts it over (Firefox and Safari do the same), while one within the site keeps it.
#[test]
fn a_cross_site_navigation_starts_the_window_name_over() {
    let name = new_window_name();
    let (_doc, _) = named_page("<script>window.name = 'secret';</script>", name.clone());
    let (doc, _) = named_page_at(
        "<script>document.title = '[' + window.name + ']';</script>",
        "http://other.test/next.html",
        name,
    );
    assert_eq!(
        doc.find_title_node()
            .map(|n| n.text_content())
            .unwrap_or_default(),
        "[]",
        "a cross-site navigation kept the name"
    );

    // Another origin of the same site is the same site: the name stays the tab's.
    let name = new_window_name();
    let (_doc, _) = named_page("<script>window.name = 'same-site';</script>", name.clone());
    let (doc, _) = named_page_at(
        "<script>document.title = window.name;</script>",
        "http://www.example.com/x.html",
        name,
    );
    assert_eq!(
        doc.find_title_node()
            .map(|n| n.text_content())
            .unwrap_or_default(),
        "same-site",
        "a navigation within the site lost the name"
    );
}

/// A name belongs to the schemeful site: `http://example.com` is not the document that wrote it on
/// `https://example.com`, so a network attacker who serves the http page of the same host (a captive
/// portal, a MITM) cannot read the name the https page left in the tab.
#[test]
fn an_http_page_does_not_read_the_name_an_https_page_of_the_site_wrote() {
    let name = new_window_name();
    let (_doc, _) = named_page_at(
        "<script>window.name = 'secret';</script>",
        "https://example.com/dir/inline.html",
        name.clone(),
    );
    let (doc, _) = named_page_at(
        "<script>document.title = '[' + window.name + ']';</script>",
        "http://example.com/next.html",
        name,
    );
    assert_eq!(
        doc.find_title_node()
            .map(|n| n.text_content())
            .unwrap_or_default(),
        "[]",
        "an http page of the same site read the name an https page wrote"
    );
}

/// A page that never wrote a name reads the empty string, not `undefined`: a login flow's return
/// path or a checkout step reads it back on every page.
#[test]
fn a_window_name_starts_as_the_empty_string() {
    let (doc, _) = named_page(
        "<!doctype html><title>x</title><script>\
         document.title = typeof window.name + ':' + window.name.length;</script>",
        new_window_name(),
    );
    assert_eq!(
        doc.find_title_node()
            .map(|n| n.text_content())
            .unwrap_or_default(),
        "string:0"
    );
}

/// The cap documented at `MAX_WINDOW_NAME_BYTES`: a value past it is truncated, not refused, and the
/// page reads its own truncated value back. Writing it is a plain native — no DOM budget is charged.
#[test]
fn a_window_name_over_the_cap_is_truncated_not_refused() {
    let name = new_window_name();
    let (doc, _) = named_page(
        "<!doctype html><title>x</title><script>\
         window.name = 'a'.repeat(4096);\
         document.title = window.name.length + ':' + (window.name === 'a'.repeat(window.name.length));\
         </script>",
        name.clone(),
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "the write was refused: {:?}",
        doc.take_js_errors()
    );
    assert_eq!(name.name.borrow().len(), meow_js::MAX_WINDOW_NAME_BYTES);
    assert_eq!(
        doc.find_title_node()
            .map(|n| n.text_content())
            .unwrap_or_default(),
        format!("{}:true", meow_js::MAX_WINDOW_NAME_BYTES)
    );
}

#[test]
fn a_scroll_fires_one_scroll_event_with_the_new_offset() {
    let (mut doc, _) = page(
        "<!doctype html><title>scroll</title><body style=\"height:5000px\">\
         <p id=\"log\"></p><script>\
           document.getElementById('log').textContent = 'ready';\
           let n = 0;\
           window.addEventListener('scroll', (e) => {\
             n += 1;\
             document.getElementById('log').textContent = n + '@' + e.scrollY;\
           });\
         </script></body>",
    );
    assert_eq!(text(&doc, "log"), "ready", "the script ran and listens");

    // One Down key moves the viewport one line (LINE_PX) and fires exactly one event, at the window.
    let down = scroll_for_key(KeyCode::ArrowDown, false).expect("a scroll key");
    assert!(doc.scroll(down, 600.0), "the page is long enough to scroll");
    assert_eq!(text(&doc, "log"), "1@40");

    // `scroll_to` fires once when it moves the offset, and not at all when it is already there.
    assert!(doc.scroll_to(0.0), "the offset moved back to the top");
    assert_eq!(text(&doc, "log"), "2@0");
    assert!(!doc.scroll_to(0.0), "already at the top");
    assert_eq!(text(&doc, "log"), "2@0", "a no-op scroll fired an event");
}

/// A `scroll` listener gets the same re-check a timer or a click handler does: text it builds past
/// the layout cap is refused before the next style pass, not left for layout to freeze on.
#[test]
fn a_scroll_listeners_text_past_the_layout_cap_is_refused() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"height:5000px\"><script>\
         window.addEventListener('scroll', function () {\
           for (var i = 0; i < 3; i++) {\
             var p = document.createElement('p');\
             p.textContent = 'x'.repeat(900000);\
             document.body.appendChild(p);\
           }\
         });\
         </script></body>",
    );
    let down = scroll_for_key(KeyCode::ArrowDown, false).expect("a scroll key");
    assert!(doc.scroll(down, 600.0), "the page is long enough to scroll");
    assert!(
        doc.query_selector("#reason").unwrap().is_some(),
        "a scroll listener's text past the layout cap is refused"
    );
}

/// A document that is being replaced or closed hears `beforeunload`, then `unload`, once each, on the
/// document and the window — the page's last chance to save a draft or clear a lock, in the order a
/// browser runs them.
#[test]
fn leaving_a_document_runs_beforeunload_then_unload_once() {
    let (mut doc, _) = page(
        "<p id=log></p><script>
          const log = document.getElementById('log');
          const add = (s) => { log.textContent += s; };
          window.addEventListener('beforeunload', () => add('w-before,'));
          document.addEventListener('beforeunload', () => add('d-before,'));
          window.addEventListener('unload', () => add('w-unload,'));
          document.addEventListener('unload', () => add('d-unload,'));
        </script>",
    );

    doc.unload();

    assert_eq!(text(&doc, "log"), "d-before,w-before,d-unload,w-unload,");
}

/// A page with no engine has nothing to say goodbye with: the call is a no-op, not a panic.
#[test]
fn a_document_with_no_engine_has_nothing_to_unload() {
    let mut doc = build_page("<p>no scripts", "http://example.com/none.html", None);
    doc.unload();
}

/// One handler throwing is logged and the listeners after it still run: a page's failing cleanup
/// cannot stop the navigation, and a handler returning a string prompts nothing in this build.
#[test]
fn a_throwing_unload_handler_does_not_stop_the_rest() {
    let (mut doc, _) = page(
        "<p id=log></p><script>
          const log = document.getElementById('log');
          window.addEventListener('beforeunload', () => { throw new Error('boom'); });
          window.addEventListener('beforeunload', () => { log.textContent = 'after-before,'; });
          window.addEventListener('unload', () => { log.textContent += 'unload'; return 'stay?'; });
        </script>",
    );

    doc.unload();

    assert_eq!(text(&doc, "log"), "after-before,unload");
}

/// A page's `el.scrollIntoView()` reaches the shell: `interaction.rs` pins the geometry, this proves
/// the prelude method and the native are wired, including `{block: "end"}` and the no-box case.
#[test]
fn a_scripts_scroll_into_view_reaches_the_shell() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0;font:16px monospace\"><p id=top>top</p>\
         <div style=\"height:2000px\"></div><p id=below>below</p>\
         <p id=hidden style=\"display:none\">gone</p><div style=\"height:800px\"></div>\
         <script>\
           setTimeout(function () { document.getElementById('below').scrollIntoView(); }, 0);\
           setTimeout(function () { document.getElementById('below').scrollIntoView({ block: 'end' }); }, 5000);\
           setTimeout(function () { document.getElementById('hidden').scrollIntoView(); }, 10000);\
         </script></body>",
    );
    let below = doc.get_element_by_id("below").expect("below");
    let rect = doc.get_client_bounding_rect(below).expect("a laid out box");
    // The timers count from the page's clock, which started before `start`; the 5 s steps keep each
    // tick to its own timer however slow the build was.
    let start = Instant::now();
    doc.tick(start);
    assert!(
        (doc.viewport_scroll().y - rect.y).abs() < 1.0,
        "start alignment: {} instead of {}",
        doc.viewport_scroll().y,
        rect.y
    );
    let wanted = rect.y + rect.height - 600.0;
    doc.tick(start + Duration::from_secs(5));
    assert!(
        (doc.viewport_scroll().y - wanted).abs() < 1.0,
        "block: end put the viewport at {} instead of {wanted}",
        doc.viewport_scroll().y
    );
    let before = doc.viewport_scroll().y;
    doc.tick(start + Duration::from_secs(10));
    assert_eq!(
        doc.viewport_scroll().y,
        before,
        "a display:none element moved the page"
    );
}

/// A page can move a node out and then free the ancestors it was laid out under (`innerHTML`), which
/// leaves Blitz's cached layout links naming a dead slot until the next layout. `scrollIntoView` on
/// that node must refuse rather than walk the dead link and panic the whole browser.
#[test]
fn scroll_into_view_after_freeing_the_ancestor_of_a_moved_block_does_not_panic() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0\"><div id=wrap><div id=inner><p id=t>x</p></div></div>\
         <div style=\"height:2000px\"></div>\
         <script>setTimeout(function () {\
           var t = document.getElementById('t');\
           document.body.appendChild(t);\
           document.getElementById('wrap').innerHTML = '';\
           t.scrollIntoView();\
           document.title = 'ran';\
         }, 0);</script></body>",
    );
    doc.tick(Instant::now());
    assert!(
        doc.find_title_node()
            .is_some_and(|n| n.text_content() == "ran"),
        "the page did not finish its script"
    );
    assert_eq!(doc.viewport_scroll().y, 0.0);
}

/// The same page with an inline target: Blitz reaches `inline_root_ancestor` before the block walk,
/// so this proves that path is guarded too.
#[test]
fn scroll_into_view_after_freeing_the_ancestor_of_a_moved_inline_does_not_panic() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0\"><div id=wrap><div id=inner><span id=t>x</span></div></div>\
         <div style=\"height:2000px\"></div>\
         <script>setTimeout(function () {\
           var t = document.getElementById('t');\
           document.body.appendChild(t);\
           document.getElementById('wrap').innerHTML = '';\
           t.scrollIntoView();\
           document.title = 'ran';\
         }, 0);</script></body>",
    );
    doc.tick(Instant::now());
    assert!(
        doc.find_title_node()
            .is_some_and(|n| n.text_content() == "ran"),
        "the page did not finish its script"
    );
    assert_eq!(doc.viewport_scroll().y, 0.0);
}

/// A non-atomic inline has no box of its own: Blitz unions its fragments from the inline root's cached
/// text layout, whose span ids a script can free inside the same paragraph (`innerHTML`), and one of
/// those ids is indexed with a panicking unwrap. `scrollIntoView` must scroll the inline root's own box
/// instead, so the page survives and lands on the paragraph.
#[test]
fn scroll_into_view_of_an_inline_after_freeing_its_paragraphs_text_does_not_panic() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0\"><div style=\"height:2000px\"></div>\
         <p id=r style=\"margin:0\"><span id=t>x</span><span id=c><b>yy</b></span></p>\
         <div style=\"height:2000px\"></div>\
         <script>setTimeout(function () {\
           document.getElementById('c').innerHTML = '';\
           document.getElementById('t').scrollIntoView();\
           document.title = 'ran';\
         }, 0);</script></body>",
    );
    let r = doc.get_element_by_id("r").expect("the paragraph");
    let rect = doc.get_client_bounding_rect(r).expect("a laid out box");
    doc.tick(Instant::now());
    assert!(
        doc.find_title_node()
            .is_some_and(|n| n.text_content() == "ran"),
        "the page did not finish its script"
    );
    assert!(
        (doc.viewport_scroll().y - rect.y).abs() < 1.0,
        "an inline target should scroll its paragraph's top: {} instead of {}",
        doc.viewport_scroll().y,
        rect.y
    );
}

/// Run the next timer the engine names (its due instant is on the engine's clock, not this test's).
fn tick_next(doc: &mut PageDoc) -> bool {
    let due = doc.next_timer().expect("a timer") + Duration::from_millis(1);
    doc.tick(due)
}

/// `window.scrollTo`/`scrollBy` queue like a script's `form.submit()`: the tick applies each one to
/// the viewport through the shell's clamp, and one `scroll` event fires per move that changed it.
#[test]
fn window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0;font:16px monospace\"><p id=top>top</p>\
         <div style=\"height:2400px\"></div><p id=below>below</p><p id=count></p><script>\
         var count = 0;\
         addEventListener('scroll', function () {\
           count += 1; document.getElementById('count').textContent = String(count); });\
         setTimeout(function () { scrollTo(0, 500); }, 0);\
         setTimeout(function () { scrollBy(0, -100); }, 100);\
         setTimeout(function () { scrollTo({ top: 0, behavior: 'instant' }); }, 200);\
         setTimeout(function () { scrollTo(0, 99999); }, 300);\
         setTimeout(function () { scrollTo(0, 99999); }, 400);\
         </script></body>",
    );
    assert!(tick_next(&mut doc), "the first timer did not run");
    assert_eq!(doc.viewport_scroll().y, 500.0);
    assert_eq!(text(&doc, "count"), "1");

    assert!(tick_next(&mut doc), "the second timer did not run");
    assert_eq!(doc.viewport_scroll().y, 400.0);
    assert_eq!(text(&doc, "count"), "2");

    assert!(tick_next(&mut doc), "the third timer did not run");
    assert_eq!(doc.viewport_scroll().y, 0.0);
    assert_eq!(text(&doc, "count"), "3");

    assert!(tick_next(&mut doc), "the fourth timer did not run");
    let end = doc.viewport_scroll().y;
    assert!(
        end > 1000.0,
        "a huge offset stopped at {end}, not the document end"
    );
    assert_eq!(text(&doc, "count"), "4");

    assert!(tick_next(&mut doc), "the fifth timer did not run");
    assert_eq!(
        doc.viewport_scroll().y,
        end,
        "a no-op scrollTo moved the viewport"
    );
    assert_eq!(
        text(&doc, "count"),
        "4",
        "a no-op scrollTo fired a scroll event"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// `window.scrollY`/`pageYOffset` read the shell's offset as of the script's start: a later timer and
/// the listener woken by a move both see it, the value is clamped with the viewport, and a page's
/// assignment to either name changes nothing.
#[test]
fn scroll_y_and_page_y_offset_read_the_shells_offset() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0\"><p id=top>top</p>\
         <div style=\"height:20000px\"></div><p id=a></p><p id=b></p><p id=c></p><script>\
         addEventListener('scroll', function () {\
           document.getElementById('b').textContent = window.scrollY + ',' + window.pageYOffset; });\
         document.getElementById('a').textContent = window.scrollY + ',' + window.pageYOffset;\
         setTimeout(function () { scrollTo(0, 500); }, 0);\
         setTimeout(function () {\
           scrollY = 7;\
           document.getElementById('c').textContent = window.scrollY + ',' + window.pageYOffset; }, 100);\
         setTimeout(function () { scrollTo(0, 99999); }, 200);\
         </script></body>",
    );
    assert_eq!(text(&doc, "a"), "0,0", "a fresh page must read offset 0");

    assert!(tick_next(&mut doc), "the first timer did not run");
    assert_eq!(doc.viewport_scroll().y, 500.0);
    assert_eq!(
        text(&doc, "b"),
        "500,500",
        "the listener woken by the move did not read the new offset"
    );

    assert!(tick_next(&mut doc), "the second timer did not run");
    assert_eq!(
        text(&doc, "c"),
        "500,500",
        "an assignment to scrollY changed the offset"
    );

    assert!(tick_next(&mut doc), "the third timer did not run");
    let end = doc.viewport_scroll().y;
    assert!(end > 1000.0, "the page did not reach its end");
    let shown = text(&doc, "b");
    let (y, page_y) = shown.split_once(',').expect("scrollY,pageYOffset");
    assert_eq!(
        (y.parse::<f64>().ok(), page_y.parse::<f64>().ok()),
        (Some(end), Some(end)),
        "a scroll to the bottom did not read the clamped end {end}: {shown}"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// A page that loops `scrollBy` pays one move and one `scroll` event per tick, not one per call:
/// the pending scroll coalesces as a browser's does, and the whole distance is kept.
#[test]
fn a_scrolling_loop_costs_one_move_and_one_event() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0;font:16px monospace\">\
         <div style=\"height:20000px\"></div><p id=count></p><script>\
         var count = 0;\
         addEventListener('scroll', function () {\
           count += 1; document.getElementById('count').textContent = String(count); });\
         setTimeout(function () { for (var i = 0; i < 500; i += 1) scrollBy(0, 1); }, 0);\
         </script></body>",
    );
    assert!(tick_next(&mut doc), "the scroll timer did not run");
    assert_eq!(
        doc.viewport_scroll().y,
        500.0,
        "the loop's 500 calls did not add up"
    );
    assert_eq!(
        text(&doc, "count"),
        "1",
        "the loop fired one event per call"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// Requests queued in one tick coalesce into one move: a `scrollTo` after a loop of `scrollBy`
/// replaces it instead of being dropped past the queue's old cap.
#[test]
fn scrolls_in_one_tick_coalesce_to_the_last_request() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0;font:16px monospace\">\
         <div style=\"height:20000px\"></div><p id=count>0</p><script>\
         var count = 0;\
         addEventListener('scroll', function () {\
           count += 1; document.getElementById('count').textContent = String(count); });\
         setTimeout(function () {\
           for (var i = 0; i < 500; i += 1) scrollBy(0, 1); scrollTo(0, 0); }, 0);\
         </script></body>",
    );
    assert!(tick_next(&mut doc), "the scroll timer did not run");
    assert_eq!(
        doc.viewport_scroll().y,
        0.0,
        "the final scrollTo was dropped past the cap"
    );
    assert_eq!(
        text(&doc, "count"),
        "0",
        "the coalesced no-op fired an event"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// `window.scroll` is the same function as `window.scrollTo`, as it is in a browser.
#[test]
fn window_scroll_aliases_scroll_to() {
    let (mut doc, _) = page(
        "<!doctype html><body style=\"margin:0;font:16px monospace\">\
         <div style=\"height:20000px\"></div><script>\
         setTimeout(function () { scroll(0, 200); }, 0);\
         </script></body>",
    );
    assert!(tick_next(&mut doc), "the scroll timer did not run");
    assert_eq!(doc.viewport_scroll().y, 200.0, "window.scroll did not move");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// `document.referrer` is the URL of the page whose link led here, and empty when the address was
/// typed (a bookmark, a history move and a restored tab read empty too).
#[test]
fn document_referrer_names_the_page_a_link_came_from() {
    let (doc, _) = page(
        "<body><p id=typed></p><script>document.getElementById('typed').textContent = \
         JSON.stringify(String(document.referrer));</script></body>",
    );
    assert_eq!(text(&doc, "typed"), "\"\"");
    // A typed load through the navigator is the startup path: same answer.
    let (base, _hits) = serving(
        "<body><p id=where></p><a id=next href=next.html>next</a>\
         <script>document.getElementById('where').textContent = \
         JSON.stringify(String(document.referrer));</script></body>",
    );
    let mut nav = meow_shell::nav::Navigator::new(".".into());
    let first = nav.enter(&base);
    assert_eq!(first.referrer, None, "a typed load had a referrer");
    let prev = nav.current().expect("the first page").to_string();
    let linked = nav.go(
        url::Url::parse(&format!("{base}/next.html")).unwrap(),
        meow_shell::nav::Download::Allow,
    );
    assert!(!linked.failed, "{}", linked.html);
    assert_eq!(
        linked.referrer.as_deref(),
        Some(prev.as_str()),
        "a link-reached page did not carry the page it came from"
    );
    let reached = meow_shell::build_page_with_referrer(
        &linked.html,
        &linked.target,
        None,
        linked.script_policy.as_ref(),
        linked.referrer.as_deref(),
        meow_shell::new_window_name(),
        linked.charset,
        Some(&linked.content_type),
        linked.last_modified.as_deref(),
    );
    assert_eq!(text(&reached, "where"), format!("\"{prev}\""));
}

/// Across origins `document.referrer` carries only the initiator's origin, and a same-origin value
/// never carries the fragment: the page reads the same cut the `Referer` header sends, so query
/// tokens in a prior page's address do not reach the next site's script.
#[test]
fn document_referrer_is_cut_like_the_referer_header() {
    let dest = "<body><p id=where></p><script>document.getElementById('where').textContent = \
                JSON.stringify(String(document.referrer));</script></body>";
    let (source, _hits) = serving(dest);
    let (other, _other_hits) = serving(dest);

    let mut nav = meow_shell::nav::Navigator::new(".".into());
    let first = nav.enter(&format!("{source}/deep/page.html?token=secret#frag"));
    assert!(!first.failed, "{}", first.html);
    let linked = nav.go(
        url::Url::parse(&format!("{other}/next.html")).unwrap(),
        meow_shell::nav::Download::Allow,
    );
    assert!(!linked.failed, "{}", linked.html);
    let origin = format!("{source}/");
    assert_eq!(
        linked.referrer.as_deref(),
        Some(origin.as_str()),
        "a cross-origin page read the initiator's full address"
    );
    let reached = meow_shell::build_page_with_referrer(
        &linked.html,
        &linked.target,
        None,
        linked.script_policy.as_ref(),
        linked.referrer.as_deref(),
        meow_shell::new_window_name(),
        linked.charset,
        Some(&linked.content_type),
        linked.last_modified.as_deref(),
    );
    assert_eq!(text(&reached, "where"), format!("\"{origin}\""));

    let mut nav = meow_shell::nav::Navigator::new(".".into());
    let first = nav.enter(&format!("{source}/deep/page.html?token=secret#frag"));
    assert!(!first.failed, "{}", first.html);
    let same = nav.go(
        url::Url::parse(&format!("{source}/next.html")).unwrap(),
        meow_shell::nav::Download::Allow,
    );
    let referrer = same.referrer.expect("a same-origin link had no referrer");
    assert_eq!(
        referrer,
        format!("{source}/deep/page.html?token=secret"),
        "a same-origin page did not get the query, or kept the fragment"
    );
    assert!(!referrer.contains('#'), "{referrer}");
}

/// A page can name a coordinate the clamp cannot undo: `Infinity` passes `Number(...) || 0`, two
/// coalescing calls sum to NaN inside the slot, and a NaN offset is one `clamp` keeps alive — every
/// later key, Home and `scrollTo` computes from it, and the shell's `y == before` compare then sees a
/// change on every tick, so a scroll listener runs forever. A non-finite request must move nothing.
#[test]
fn a_non_finite_scroll_request_cannot_poison_the_viewport() {
    let (mut doc, _) = page(
        "<!doctype html><title>scroll</title><body style=\"height:20000px\">\
         <p id=count></p><script>\
           var seen = 0;\
           var shot = function () { document.getElementById('count').textContent = String(seen); };\
           shot();\
           window.addEventListener('scroll', function () { seen += 1; shot(); });\
           setTimeout(function () { scrollBy(0, Infinity); scrollBy(0, -Infinity); }, 0);\
           setTimeout(function () { scrollTo(0, 200); }, 5000);\
           setTimeout(function () { scrollTo({ top: Infinity }); scrollTo(0, NaN); }, 20000);\
           setTimeout(function () { scrollBy(0, 1e308); scrollBy(0, 1e308); }, 25000);\
           setTimeout(function () { scrollTo(0, 400); }, 30000);\
         </script></body>",
    );
    // Timers count from the page's clock, which started before the first tick; the 5 s steps keep
    // each tick to its own timer however slow the build was, and the stillness loop stays well short
    // of the next one.
    let at = |ms: u64| Instant::now() + Duration::from_millis(ms);

    assert!(doc.tick(at(1)), "the first timer ran");
    assert_eq!(
        doc.viewport_scroll().y,
        0.0,
        "the Infinity pair poisoned the viewport"
    );
    assert_eq!(text(&doc, "count"), "0", "the Infinity pair fired an event");

    doc.tick(at(5001));
    assert_eq!(
        doc.viewport_scroll().y,
        200.0,
        "a later scrollTo(0, 200) did not land exactly"
    );

    for ms in (6000..=16000).step_by(1000) {
        doc.tick(at(ms));
    }
    assert_eq!(doc.viewport_scroll().y, 200.0);
    assert_eq!(
        text(&doc, "count"),
        "1",
        "a still viewport fired scroll events on its own"
    );

    doc.tick(at(20001));
    assert_eq!(
        doc.viewport_scroll().y,
        200.0,
        "a hostile non-finite scrollTo moved the page"
    );
    assert_eq!(
        text(&doc, "count"),
        "1",
        "a hostile scrollTo fired an event"
    );

    doc.tick(at(25001));
    assert!(
        doc.viewport_scroll().y.is_finite(),
        "two finite requests summed to an infinity: {}",
        doc.viewport_scroll().y
    );

    doc.tick(at(30001));
    assert_eq!(
        doc.viewport_scroll().y,
        400.0,
        "the viewport is not usable after the poison attempts"
    );
}

/// A page that moves its own `<html>` into a fragment leaves a document with no root element; scrolling it to the
/// top (`#top`, or an empty fragment) has no root to scroll and must do nothing, not panic.
#[test]
fn a_fragment_scroll_on_a_page_without_a_root_element_does_not_panic() {
    let (mut doc, _links) = page(
        "<p id=x>x</p><script>document.createDocumentFragment().appendChild(document.documentElement);</script>",
    );
    assert!(
        doc.try_root_element().is_none(),
        "the page did not move its root element out"
    );
    for fragment in ["top", ""] {
        let mut url = doc.url().clone();
        url.set_fragment(Some(fragment));
        scroll_to_fragment(&mut doc, &url, true);
    }
    // The other ways in once the root is gone: a key scroll, a scroll to the top, and a frame.
    let down = scroll_for_key(KeyCode::ArrowDown, false).expect("a scroll key");
    doc.scroll(down, 600.0);
    doc.scroll_to(0.0);
    doc.resolve_frame(Timestamp::ZERO);
}
