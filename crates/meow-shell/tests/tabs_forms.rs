//! M5: tab logic, per-tab history, text input focus and GET form submission. Window-free.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use blitz_dom::{Document, NodeId};
use blitz_html::HtmlDocument;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::time::Timestamp;
use meow_shell::build_document;
use meow_shell::build_page;
use meow_shell::build_page_named;
use meow_shell::build_page_unscripted;
use meow_shell::interact::{
    Activation, LinkNav, activate, link_at, new_tab_link_at, page_wants_keys, snapshot_form,
};
use meow_shell::nav::{Action, Navigator, Next, Tabs, key_action};
use meow_shell::new_window_name;
use meow_shell::page::{PageDoc, unload_document};
use meow_shell::page_label;
use meow_shell::run_scripts_and_label;
use meow_shell::session::MAX_OPEN_TABS;
use meow_shell::store::Store;
use url::Url;
use winit::keyboard::KeyCode;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn nav_at(file: &str) -> Navigator {
    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(&format!("{DIR}/{file}"));
    nav
}

#[test]
fn tabs_open_switch_and_close() {
    // `swap` models the View: it holds one document, `view`.
    let mut view = "doc-a".to_owned();
    let mut tabs: Tabs<String> = Tabs::new(nav_at("nav_a.html"), "A".into());
    assert_eq!(tabs.title(), "A — nav_a.html");
    assert!(!tabs.close(|d| d), "closing the last tab asks to quit");

    let b = tabs.open(nav_at("nav_b.html"), "doc-b".into(), "B".into());
    let c = tabs.open(nav_at("links.html"), "doc-c".into(), "C".into());
    assert_eq!((b, c, tabs.len(), tabs.active()), (1, 2, 3, 0));
    assert_eq!(tabs.title(), "[1/3] A — nav_a.html");

    // switching moves the documents, and nothing is lost or reloaded
    let mut go = |tabs: &mut Tabs<String>, i| {
        tabs.switch(i, |new| std::mem::replace(&mut view, new));
        view.clone()
    };
    assert_eq!(go(&mut tabs, 2), "doc-c");
    assert_eq!(tabs.title(), "[3/3] C — links.html");
    assert_eq!(
        go(&mut tabs, 2),
        "doc-c",
        "switching to the active tab is a no-op"
    );
    assert_eq!(go(&mut tabs, 9), "doc-c", "an unknown tab is ignored");
    assert_eq!(
        {
            let i = tabs.next();
            go(&mut tabs, i)
        },
        "doc-a",
        "next wraps"
    );
    assert_eq!(
        {
            let i = tabs.prev();
            go(&mut tabs, i)
        },
        "doc-c",
        "previous wraps"
    );
    assert_eq!(go(&mut tabs, 1), "doc-b");
    assert_eq!(go(&mut tabs, 0), "doc-a");

    // closing the active tab shows its neighbour; the closed document is dropped
    assert_eq!(go(&mut tabs, 1), "doc-b");
    assert!(tabs.close(|new| std::mem::replace(&mut view, new)));
    assert_eq!((view.as_str(), tabs.len(), tabs.active()), ("doc-c", 2, 1));
    assert_eq!(tabs.title(), "[2/2] C — links.html");
    assert!(tabs.close(|new| std::mem::replace(&mut view, new)));
    assert_eq!((view.as_str(), tabs.len(), tabs.active()), ("doc-a", 1, 0));
}

/// Ctrl+W drops the closed tab's document; the shell's close closure says goodbye to it first, and
/// the downcast from `&mut dyn Document` finds the page there (main.rs's `Action::CloseTab`).
#[test]
fn closing_a_tab_unloads_the_document_it_drops() {
    let closing = build_page(
        "<p id=log></p><script>
          const log = document.getElementById('log');
          window.addEventListener('beforeunload', () => { log.textContent += 'before,'; });
          window.addEventListener('unload', () => { log.textContent += 'unload'; });
        </script>",
        "http://example.com/closing.html",
        None,
    );
    let staying = build_page("<p>stays", "http://example.com/staying.html", None);
    let mut view = Some(closing);
    let mut tabs: Tabs<PageDoc> = Tabs::new(nav_at("nav_a.html"), "A".into());
    tabs.open(nav_at("nav_b.html"), staying, "B".into());
    let seen = std::cell::RefCell::new(String::new());

    assert!(tabs.close(|new| {
        let mut old = view.replace(new).expect("the window held the closed tab");
        unload_document(&mut old);
        *seen.borrow_mut() = old
            .get_element_by_id("log")
            .map(|id| {
                old.get_node(id)
                    .map(|n| n.text_content())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        old
    }));

    assert_eq!(
        seen.borrow().as_str(),
        "before,unload",
        "the closed tab's document was dropped without its handlers"
    );
}

/// A navigator at a GET web URL, so its page is one a reopen can offer.
fn http_nav(path: &str) -> Navigator {
    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(&format!("http://example.com/{path}"));
    nav
}

/// A loopback page for one form POST. The whole request (head and body) is read before answering so
/// the kernel does not reset the connection before the response lands.
fn post_target() -> String {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let head_end = loop {
                if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                match socket.read(&mut buf) {
                    Ok(0) | Err(_) => break raw.len(),
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            };
            let wanted = String::from_utf8_lossy(&raw[..head_end])
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while raw.len() < head_end + wanted {
                match socket.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let body = "<!doctype html><title>Posted</title>";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes());
        }
    });
    base
}

#[test]
fn closed_tabs_are_reopened_newest_first() {
    let mut tabs: Tabs<()> = Tabs::new(http_nav("one"), "A".into());
    tabs.open(http_nav("two"), (), "B".into());
    tabs.open(http_nav("three"), (), "C".into());
    tabs.switch(2, |d| d);
    assert!(tabs.close(|d| d));
    tabs.switch(1, |d| d);
    assert!(tabs.close(|d| d));

    assert_eq!(tabs.reopen_tab().as_deref(), Some("http://example.com/two"));
    assert_eq!(
        tabs.reopen_tab().as_deref(),
        Some("http://example.com/three")
    );
    assert_eq!(tabs.reopen_tab(), None, "an empty stack does nothing");
}

#[test]
fn only_the_last_ten_closed_tabs_are_kept() {
    let mut tabs: Tabs<()> = Tabs::new(http_nav("0"), "0".into());
    tabs.open(http_nav("1"), (), "1".into());
    for n in 0..11 {
        tabs.switch(1, |d| d);
        let mut nav = http_nav(&format!("closed-{n}"));
        tabs.tab_mut().nav = std::mem::replace(&mut nav, http_nav("spare"));
        assert!(tabs.close(|d| d));
        tabs.open(nav, (), "next".into());
    }
    assert_eq!(
        tabs.reopen_tab().as_deref(),
        Some("http://example.com/closed-10")
    );
    for n in (1..10).rev() {
        assert_eq!(
            tabs.reopen_tab().as_deref(),
            Some(format!("http://example.com/closed-{n}").as_str())
        );
    }
    assert_eq!(tabs.reopen_tab(), None, "the oldest closed tab was dropped");
}

#[test]
fn a_closed_post_result_is_not_offered_for_reopen() {
    let base = post_target();
    let mut posted = Navigator::new(std::env::current_dir().unwrap());
    posted.start(&base);
    posted.submit(
        &base,
        Url::parse(&format!("{base}/submit")).unwrap(),
        "application/x-www-form-urlencoded",
        b"a=1",
        None,
    );
    assert!(posted.restore_url().is_none(), "a POST result is not a GET");

    let mut tabs: Tabs<()> = Tabs::new(posted, "Posted".into());
    tabs.open(http_nav("other"), (), "Other".into());
    tabs.open(http_nav("third"), (), "Third".into());
    tabs.switch(1, |d| d);
    tabs.close(|d| d); // Other
    tabs.switch(0, |d| d);
    assert!(tabs.close(|d| d)); // the POST result is the only one not offered
    assert_eq!(
        tabs.reopen_tab().as_deref(),
        Some("http://example.com/other")
    );
    assert_eq!(tabs.reopen_tab(), None, "the POST result was not kept");
}

#[test]
fn tabs_are_capped_and_a_closed_tab_frees_a_slot() {
    let mut tabs: Tabs<()> = Tabs::new(nav_at("nav_a.html"), "A".into());
    for n in 1..MAX_OPEN_TABS {
        assert_eq!(tabs.open(nav_at("nav_a.html"), (), format!("T{n}")), n);
    }
    assert_eq!(tabs.len(), MAX_OPEN_TABS, "the first 64 tabs open");
    let active = tabs.active();
    assert_eq!(
        tabs.open(nav_at("nav_a.html"), (), "overflow".into()),
        active,
        "a refused open leaves the active tab unchanged"
    );
    assert_eq!(tabs.len(), MAX_OPEN_TABS, "the 65th tab is refused");

    assert!(tabs.close(|d| d), "a tab can still be closed at the cap");
    assert_eq!(tabs.len(), MAX_OPEN_TABS - 1);
    let i = tabs.open(nav_at("nav_a.html"), (), "accepted".into());
    assert_eq!(tabs.len(), MAX_OPEN_TABS, "a new tab is accepted again");
    assert_ne!(i, active, "the new tab gets its own index");
}

#[test]
fn each_tab_has_its_own_history() {
    let mut tabs: Tabs<()> = Tabs::new(nav_at("nav_a.html"), "A".into());
    let fresh = tabs.tab().nav.sibling();
    let b = tabs.open(fresh, (), "new".into());
    let url = |tabs: &Tabs<()>| tabs.tab().nav.current().map(|u| u.to_string());
    assert!(url(&tabs).unwrap().ends_with("nav_a.html"));

    tabs.tab_mut().nav.enter(&format!("{DIR}/nav_b.html"));
    assert!(url(&tabs).unwrap().ends_with("nav_b.html"));
    tabs.switch(b, |d| d);
    assert_eq!(url(&tabs), None, "a new tab has no history");
    assert!(tabs.tab_mut().nav.back().is_none());
    tabs.tab_mut().nav.enter(&format!("{DIR}/links.html"));
    assert!(url(&tabs).unwrap().ends_with("links.html"));

    // tab 0 still has A then B, and Back there does not touch tab 1
    tabs.switch(0, |d| d);
    assert!(url(&tabs).unwrap().ends_with("nav_b.html"));
    assert!(tabs.tab_mut().nav.back().is_some());
    assert!(url(&tabs).unwrap().ends_with("nav_a.html"));
    tabs.switch(b, |d| d);
    assert!(url(&tabs).unwrap().ends_with("links.html"));
}

#[test]
fn tab_keys() {
    let k = |ctrl, shift, key| key_action(false, ctrl, false, shift, key, None);
    assert_eq!(k(true, false, KeyCode::KeyT), Action::NewTab);
    assert_eq!(k(true, true, KeyCode::KeyT), Action::ReopenTab);
    assert_eq!(k(true, false, KeyCode::KeyW), Action::CloseTab);
    assert_eq!(k(true, false, KeyCode::Tab), Action::NextTab);
    assert_eq!(k(true, true, KeyCode::Tab), Action::PrevTab);
    assert_eq!(k(true, false, KeyCode::Digit1), Action::GotoTab(0));
    assert_eq!(k(true, false, KeyCode::Digit9), Action::GotoTab(8));
    // Ctrl+L still wins, and bare keys are the page's
    assert_eq!(k(true, false, KeyCode::KeyL), Action::Focus);
    assert_eq!(k(false, false, KeyCode::KeyT), Action::Pass);
    assert_eq!(k(false, false, KeyCode::Digit1), Action::Pass);
}

const BASE: &str = "http://example.com/dir/form.html";
const FORM: &str = r#"<!doctype html><title>Form</title><body>
<a id="lnk" href="next.html">next</a>
<form id="f" action="/search" method="get">
  <input id="q" type="text" name="q">
  <input type="hidden" name="lang" value="en">
  <input id="go" type="submit" name="go" value="Go">
</form>
<form id="solo" action="/one"><input id="only" type="text" name="s"></form>
<form id="p" action="/post" method="post"><input id="pq" type="text" name="a" value="1">
  <input id="pgo" type="submit"></form>
<form id="m" action="/upload" method="post" enctype="multipart/form-data">
  <input id="mq" type="text" name="q" value="x y"><input id="mgo" type="submit"></form>
<textarea id="ta"></textarea>
</body>"#;

fn page() -> (HtmlDocument, LinkNav, Arc<AtomicUsize>) {
    page_at(FORM, BASE)
}

fn page_at(html: &str, base: &str) -> (HtmlDocument, LinkNav, Arc<AtomicUsize>) {
    let mut doc = build_document(html, base, None);
    let wakes = Arc::new(AtomicUsize::new(0));
    let links = LinkNav::new({
        let wakes = wakes.clone();
        move || {
            wakes.fetch_add(1, Ordering::SeqCst);
        }
    });
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    (doc, links, wakes)
}

fn click(doc: &mut HtmlDocument, selector: &str) {
    let id = doc.query_selector(selector).unwrap().unwrap();
    let event = doc
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

fn press(doc: &mut HtmlDocument, key: &str, code: &str) {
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

fn type_str(doc: &mut HtmlDocument, text: &str) {
    for c in text.chars() {
        let key = c.to_string();
        let code = if c == ' ' {
            "Space".into()
        } else {
            format!("Key{}", c.to_ascii_uppercase())
        };
        press(doc, &key, &code);
    }
}

fn urls(links: &LinkNav) -> Vec<String> {
    links
        .take()
        .iter()
        .map(|request| request.url.to_string())
        .collect()
}

fn field(doc: &HtmlDocument, selector: &str) -> String {
    let id = doc.query_selector(selector).unwrap().unwrap();
    doc.get_node(id)
        .unwrap()
        .element_data()
        .unwrap()
        .text_input_data()
        .unwrap()
        .editor
        .text()
        .to_string()
}

#[test]
fn clicking_a_text_field_focuses_it_and_keys_edit_it() {
    let (mut doc, _, _) = page();
    assert!(!page_wants_keys(&doc));
    click(&mut doc, "#q");
    assert!(page_wants_keys(&doc), "a focused text field owns the keys");
    type_str(&mut doc, "ab c");
    assert_eq!(field(&doc, "#q"), "ab c");
    press(&mut doc, "Backspace", "Backspace");
    assert_eq!(field(&doc, "#q"), "ab ");
    press(&mut doc, "ArrowLeft", "ArrowLeft");
    type_str(&mut doc, "x");
    assert_eq!(field(&doc, "#q"), "abx ");

    click(&mut doc, "#ta");
    assert!(page_wants_keys(&doc));
    type_str(&mut doc, "hi");
    press(&mut doc, "Enter", "Enter");
    type_str(&mut doc, "yo");
    assert_eq!(field(&doc, "#ta"), "hi\nyo");

    // a link takes focus off the field, and the arrows scroll again
    click(&mut doc, "#lnk");
    assert!(!page_wants_keys(&doc));
}

#[test]
fn a_get_form_submits_with_the_submit_button() {
    let (mut doc, links, wakes) = page();
    click(&mut doc, "#q");
    type_str(&mut doc, "a b");
    click(&mut doc, "#go");
    assert_eq!(urls(&links), ["http://example.com/search?q=a+b&lang=en"]);
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
}

#[test]
fn enter_in_a_lone_text_field_submits_the_form() {
    let (mut doc, links, _) = page();
    click(&mut doc, "#only");
    type_str(&mut doc, "hello");
    press(&mut doc, "Enter", "Enter");
    assert_eq!(urls(&links), ["http://example.com/one?s=hello"]);
}

#[test]
fn a_post_form_queues_its_encoded_body() {
    let (mut doc, links, wakes) = page();
    click(&mut doc, "#pgo");
    let request = links.take_last().expect("the submit is queued");
    assert_eq!(request.url.as_str(), "http://example.com/post");
    let (content_type, body) = request.post.expect("a POST carries a body");
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert_eq!(String::from_utf8(body).unwrap(), "a=1");
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
}

#[test]
fn a_multipart_form_queues_multipart_parts() {
    let (mut doc, links, _) = page();
    click(&mut doc, "#mgo");
    let request = links.take_last().expect("the submit is queued");
    assert_eq!(request.url.as_str(), "http://example.com/upload");
    let (content_type, body) = request.post.expect("a POST carries a body");
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    let text = String::from_utf8(body).unwrap();
    assert_eq!(
        text,
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"q\"\r\n\r\nx y\r\n\
             --{boundary}--\r\n"
        )
    );
}

#[test]
fn a_link_resolves_for_a_background_tab() {
    let (doc, _, _) = page();
    let id = doc.query_selector("#lnk").unwrap().unwrap();
    // the text child of the anchor resolves to the anchor's href
    let child = doc.get_node(id).unwrap().children[0];
    assert_eq!(
        link_at(&doc, child).unwrap().as_str(),
        "http://example.com/dir/next.html"
    );
    let q = doc.query_selector("#q").unwrap().unwrap();
    assert!(link_at(&doc, q).is_none());
}

const BLANK: &str = r#"<!doctype html><body>
<a id="blank" target="_blank" href="next.html"><b>new tab</b></a>
<a id="upper" target=" _BLANK " href="/up">upper</a>
<a id="self" target="_self" href="self.html">self</a>
<a id="plain" href="plain.html">plain</a>
<a id="js" target="_blank" href="javascript:alert(1)">js</a>
"#;

fn at(doc: &HtmlDocument, selector: &str) -> NodeId {
    doc.query_selector(selector).unwrap().unwrap()
}

#[test]
fn a_target_blank_link_opens_a_background_tab_and_leaves_this_one() {
    // Blitz ignores `target`; the shell opens such a link the way a Ctrl-click does.
    let mut doc = build_document(BLANK, BASE, None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let inside = doc.get_node(at(&doc, "#blank")).unwrap().children[0];
    let url = new_tab_link_at(&doc, inside).expect("a click inside the anchor finds it");
    assert_eq!(url.as_str(), "http://example.com/dir/next.html");
    let upper = new_tab_link_at(&doc, at(&doc, "#upper")).unwrap();
    assert_eq!(upper.as_str(), "http://example.com/up");
    for id in ["#self", "#plain"] {
        let node = at(&doc, id);
        assert_eq!(new_tab_link_at(&doc, node), None, "{id}: in place");
        assert!(link_at(&doc, node).is_some(), "{id}");
    }

    // The new tab gets a sibling Navigator; this tab's URL and history stay as they were.
    let mut tabs: Tabs<String> = Tabs::new(nav_at("nav_a.html"), "A".into());
    let before = tabs.tab().nav.current().cloned();
    let (nav, next) = tabs.tab().nav.open_link_next(url.clone());
    match next {
        Next::Load(load) => assert_eq!(load.url(), &url),
        Next::Page(_) => panic!("an http link must load"),
    }
    tabs.open(nav, "doc-b".into(), "B".into());
    assert_eq!((tabs.len(), tabs.active()), (2, 0));
    assert_eq!(tabs.tab().nav.current().cloned(), before);
    assert!(tabs.tab_mut().nav.back_next().is_none(), "no history");

    // An unsupported scheme is still refused, with no request.
    let js = new_tab_link_at(&doc, at(&doc, "#js")).unwrap();
    let (_, next) = tabs.tab().nav.open_link_next(js);
    assert!(matches!(next, Next::Page(_)), "js must not load");

    // Enter on the focused link takes the same path.
    let blank = at(&doc, "#blank");
    assert!(doc.set_focus_to(blank));
    assert_eq!(activate(&mut doc, false), Activation::NewTab(url));
}

/// A `target=_blank` link on a scripted page, with the listener body given by the caller. The link
/// is a block: an inline anchor's synthetic click can land on the wrong node, which this test is
/// not about.
fn scripted_blank(listener: &str) -> (PageDoc, LinkNav) {
    let mut doc = build_page(
        &format!(
            "<!doctype html><html><head><title>blank</title></head><body>\
             <a id=blank target=_blank href=next.html style=\"display:block;height:40px\">new tab</a>\
             <p id=seen>0</p><script>\
             document.getElementById('blank').addEventListener('click', function (event) {{ {listener} }});\
             </script></body></html>"
        ),
        BASE,
        None,
    );
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

/// Alpha item 3 (M4): a `target=_blank` link's click reaches the page first, and the tab it opens is
/// the navigation that click queued. A listener's `preventDefault` therefore leaves the tab count
/// alone, and the listener still runs for the click it cancelled.
#[test]
fn a_target_blank_link_runs_its_listener_and_only_an_unprevented_click_opens_a_tab() {
    let mut tabs: Tabs<String> = Tabs::new(nav_at("nav_a.html"), "A".into());
    let before = tabs.tab().nav.current().cloned();

    let (mut doc, links) =
        scripted_blank("document.getElementById('seen').textContent = 'clicked';");
    let blank = at(&doc, "#blank");
    assert!(doc.set_focus_to(blank));
    doc.activate(false);
    let seen = doc.get_element_by_id("seen").unwrap();
    assert_eq!(
        doc.get_node(seen).unwrap().text_content(),
        "clicked",
        "the page's click listener did not run"
    );
    let request = links.take_last().expect("the blank link was not queued");
    assert!(request.new_tab, "the link was queued in place");
    let (nav, next) =
        tabs.tab()
            .nav
            .open_form_next(request.url.clone(), None, request.download, None);
    assert!(matches!(next, Next::Load(_)), "an http link loads");
    tabs.open(nav, "doc-b".into(), "B".into());
    assert_eq!((tabs.len(), tabs.active()), (2, 0));
    assert_eq!(
        tabs.tab().nav.current().cloned(),
        before,
        "this tab is untouched"
    );

    let (mut doc, links) = scripted_blank("event.preventDefault();");
    let blank = at(&doc, "#blank");
    assert!(doc.set_focus_to(blank));
    doc.activate(false);
    assert!(links.take().is_empty(), "a prevented click queued a tab");
    assert_eq!((tabs.len(), tabs.active()), (2, 0), "the tab count moved");
}

/// A listener may rewrite the `href` during its own click: the tab still opens, and its navigation
/// is the URL the element holds when the click's own navigation is queued (review of 048ecee).
#[test]
fn a_rewritten_blank_link_opens_a_tab_at_the_new_url() {
    let (mut doc, links) = scripted_blank("this.setAttribute('href', '/other');");
    let blank = at(&doc, "#blank");
    assert!(doc.set_focus_to(blank));
    doc.activate(false);

    let request = links.take_last().expect("the blank link was not queued");
    assert!(
        request.new_tab,
        "the rewritten blank link was queued in place"
    );
    assert_eq!(request.url.as_str(), "http://example.com/other");
}

#[test]
fn a_target_blank_form_opens_a_background_tab_and_leaves_this_one() {
    // The model above is a link; a form has no `target` in blitz-dom's NavigationOptions, so the
    // snapshot taken before the submit carries it. Everything else about the submit is unchanged.
    let base = post_target();
    let html = r#"<!doctype html><body>
<form target="_blank" action="/search" method="get"><input name="q" value="x"><input id="bgo" type="submit"></form>
<form target="_self" action="/inplace" method="get"><input id="sgo" type="submit"></form>
<form action="/plain" method="get"><input id="pgo" type="submit"></form>
<form target=" _BLANK " action="/post" method="post"><input name="a" value="1"><input id="postgo" type="submit"></form>
</body>"#;
    let (mut doc, links, _) = page_at(html, &base);
    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(&base);
    let mut tabs: Tabs<()> = Tabs::new(nav, "Form".into());
    let before = tabs.tab().nav.current().cloned();

    // A `target=_blank` GET lands in a new tab whose history starts at the result.
    let id = at(&doc, "#bgo");
    snapshot_form(&doc, id, None);
    click(&mut doc, "#bgo");
    let request = links.take_last().expect("the blank GET is queued");
    assert!(request.new_tab, "a form's _blank is not an in-place submit");
    assert_eq!(request.url.as_str(), format!("{base}/search?q=x"));
    let (mut nav, next) =
        tabs.tab()
            .nav
            .open_form_next(request.url.clone(), None, request.download, None);
    let Next::Load(load) = next else {
        panic!("an http form submits")
    };
    let page = nav.land(load.run());
    assert_eq!(page.url, request.url.as_str());
    tabs.open(nav, (), "Result".into());
    assert_eq!((tabs.len(), tabs.active()), (2, 0));
    assert_eq!(
        tabs.tab().nav.current().cloned(),
        before,
        "this tab is untouched"
    );
    tabs.switch(1, |d| d);
    assert_eq!(tabs.tab().nav.current(), Some(&request.url));
    assert!(tabs.tab_mut().nav.back_next().is_none(), "no earlier entry");
    tabs.switch(0, |d| d);

    // A POST keeps its encoded body and the same background routing; blank is case/space tolerant.
    let id = at(&doc, "#postgo");
    snapshot_form(&doc, id, None);
    click(&mut doc, "#postgo");
    let request = links.take_last().expect("the blank POST is queued");
    assert!(
        request.new_tab,
        "a POST form can ask for a background tab too"
    );
    let (content_type, body) = request.post.as_ref().expect("a POST still carries a body");
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert_eq!(body, b"a=1");
    let post = request
        .post
        .as_ref()
        .map(|(content_type, body)| (content_type.as_str(), body.as_slice()));
    let (mut nav, next) =
        tabs.tab()
            .nav
            .open_form_next(request.url.clone(), post, request.download, None);
    let Next::Load(load) = next else {
        panic!("an http POST submits")
    };
    let page = nav.land(load.run());
    assert_eq!(page.url, request.url.as_str());
    tabs.open(nav, (), "Posted".into());
    assert_eq!((tabs.len(), tabs.active()), (3, 0));
    tabs.switch(2, |d| d);
    assert_eq!(tabs.tab().nav.current(), Some(&request.url));
    assert!(
        tabs.tab_mut().nav.back_next().is_none(),
        "POST history starts here"
    );
    tabs.switch(0, |d| d);

    // `_self` and a missing target still replace this document, in this tab.
    for (selector, path) in [("#sgo", "/inplace"), ("#pgo", "/plain")] {
        let id = at(&doc, selector);
        snapshot_form(&doc, id, None);
        click(&mut doc, selector);
        let request = links.take_last().expect("the in-place submit is queued");
        assert!(!request.new_tab, "{selector} stays in this tab");
        assert_eq!(request.url.path(), path, "{selector} uses its own action");
        let next = tabs
            .tab_mut()
            .nav
            .go_next(request.url.clone(), request.download);
        let Next::Load(load) = next else {
            panic!("an http form submits")
        };
        let page = tabs.tab_mut().nav.land(load.run());
        assert_eq!(page.url, request.url.as_str());
        assert_eq!(tabs.len(), 3, "{selector} opened no tab");
        assert_eq!(tabs.tab().nav.current(), Some(&request.url));
    }
}

#[test]
fn a_named_form_target_opens_a_background_tab_and_self_and_top_stay() {
    // A browser reuses the window a named target names; this one has no named windows, so every
    // target that is not `_self` or `_top` takes the background-tab path `_blank` takes. `formtarget`
    // on the clicked control wins over the form's own target, and the case and space do not matter.
    let base = post_target();
    let html = r#"<!doctype html><body>
<form target="  Results " action="/named" method="get"><input name="q" value="x"><input id="ngo" type="submit"></form>
<form target="_self" action="/self" method="get"><input id="sgo" type="submit"><input id="ftgo" type="submit" formtarget="results"></form>
<form target="_top" action="/top" method="get"><input id="tgo" type="submit"></form>
</body>"#;
    let (mut doc, links, _) = page_at(html, &base);
    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(&base);
    let mut tabs: Tabs<()> = Tabs::new(nav, "Form".into());
    let before = tabs.tab().nav.current().cloned();

    // A named target lands in a new tab whose history starts at the result.
    let id = at(&doc, "#ngo");
    snapshot_form(&doc, id, None);
    click(&mut doc, "#ngo");
    let request = links.take_last().expect("the named GET is queued");
    assert!(request.new_tab, "a named target is not an in-place submit");
    assert_eq!(request.url.as_str(), format!("{base}/named?q=x"));
    let (mut nav, next) =
        tabs.tab()
            .nav
            .open_form_next(request.url.clone(), None, request.download, None);
    let Next::Load(load) = next else {
        panic!("an http form submits")
    };
    let page = nav.land(load.run());
    assert_eq!(page.url, request.url.as_str());
    tabs.open(nav, (), "Result".into());
    assert_eq!((tabs.len(), tabs.active()), (2, 0));
    assert_eq!(
        tabs.tab().nav.current().cloned(),
        before,
        "this tab is untouched"
    );
    tabs.switch(1, |d| d);
    assert_eq!(tabs.tab().nav.current(), Some(&request.url));
    assert!(tabs.tab_mut().nav.back_next().is_none(), "no earlier entry");
    tabs.switch(0, |d| d);

    // `formtarget` on the clicked control wins over the form's `_self`.
    let id = at(&doc, "#ftgo");
    snapshot_form(&doc, id, None);
    click(&mut doc, "#ftgo");
    let request = links.take_last().expect("the formtarget GET is queued");
    assert!(
        request.new_tab,
        "formtarget did not win over the form's `_self`"
    );
    assert_eq!(request.url.path(), "/self");

    // `_self` and `_top` replace this document, in this tab.
    for (selector, path) in [("#sgo", "/self"), ("#tgo", "/top")] {
        let id = at(&doc, selector);
        snapshot_form(&doc, id, None);
        click(&mut doc, selector);
        let request = links.take_last().expect("the in-place submit is queued");
        assert!(!request.new_tab, "{selector} stays in this tab");
        assert_eq!(request.url.path(), path, "{selector} uses its own action");
    }
}

#[test]
fn a_form_target_is_consumed_by_the_navigation_that_follows_it() {
    // A snapshot taken for a `_blank` form must not mark a later submit that has no fresh target:
    // a script navigation consumes it first, though only a form submit can carry it to a request.
    let html = r#"<!doctype html><body>
<form target="_blank" action="/blank" method="get"><input id="bgo" type="submit"></form>
</body>"#;
    let (doc, links, _) = page_at(html, BASE);
    snapshot_form(&doc, at(&doc, "#bgo"), None);
    let url: Url = "http://example.com/script".parse().unwrap();
    links.navigate_to(NavigationOptions::new(url.clone(), None, doc.id()));
    assert!(
        !links
            .take_last()
            .expect("a script navigation is queued")
            .new_tab,
        "a script navigation is not a form submit"
    );

    // `form.submit()` from a script has a content type but takes no new snapshot: the mark is gone.
    links.navigate_to(NavigationOptions::new(
        url,
        Some("application/x-www-form-urlencoded".to_owned()),
        doc.id(),
    ));
    let request = links.take_last().expect("a submit is queued");
    assert!(
        !request.new_tab,
        "a form target must not leak into a later submit"
    );
}

/// A page whose `window.name` lives in `name` — the cell a tab keeps — with its navigation queue and
/// layout, the way the window builds one before showing it.
fn named_doc(html: &str, base: &str, name: meow_shell::WindowName) -> (PageDoc, LinkNav) {
    let mut doc = build_page_named(html, base, None, None, name, "UTF-8", None, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

fn text_of(doc: &PageDoc, id: &str) -> String {
    let n = doc.get_element_by_id(id).unwrap();
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_window_name_is_per_tab_and_survives_a_navigation_and_a_reload() {
    let mut tabs: Tabs<PageDoc> = Tabs::new(nav_at("nav_a.html"), "A".into());
    let first = tabs.tab().window_name.clone();

    // The first document in the tab is built with the tab's cell: it reads the empty string, writes
    // its own value, and the write lands on the tab.
    let (mut doc, links) = named_doc(
        "<!doctype html><title>one</title>\
         <a id=go href=next.html style=\"display:block;height:40px\">next</a>\
         <p id=seen></p><script>\
         document.getElementById('seen').textContent = window.name; window.name = 'flow-2';</script>",
        "http://example.com/dir/one.html",
        first.clone(),
    );
    assert_eq!(
        text_of(&doc, "seen"),
        "",
        "a tab starts with the empty string"
    );
    assert_eq!(
        first.name.borrow().as_str(),
        "flow-2",
        "the write did not reach the tab"
    );

    // Follow the link: the shell builds the next document in this tab with the same cell, and its
    // scripts read the name the previous page wrote.
    click(&mut doc, "#go");
    let request = links.take_last().expect("the link is queued");
    assert_eq!(request.url.path(), "/dir/next.html");
    let next_html = "<!doctype html><title>two</title><p id=seen></p>\
                     <script>document.getElementById('seen').textContent = window.name;</script>";
    let mut view = named_doc(next_html, request.url.as_str(), first.clone()).0;
    assert_eq!(
        text_of(&view, "seen"),
        "flow-2",
        "the next document lost it"
    );

    // A reload is a fresh document in the same tab, born with the same name.
    view = named_doc(next_html, request.url.as_str(), first.clone()).0;
    assert_eq!(text_of(&view, "seen"), "flow-2", "a reload lost it");

    // A second tab has a cell of its own: it starts empty, a write stays there, and it never
    // touches the first tab's value.
    let second = new_window_name();
    let (other, _) = named_doc(
        "<!doctype html><title>two</title><p id=seen></p><script>\
         document.getElementById('seen').textContent = window.name; window.name = 'checkout-3';</script>",
        "http://example.com/dir/second.html",
        second.clone(),
    );
    assert_eq!(
        text_of(&other, "seen"),
        "",
        "a second tab is not born empty"
    );
    assert_eq!(second.name.borrow().as_str(), "checkout-3");
    let i = tabs.open_named(nav_at("nav_b.html"), other, "B".into(), second);
    assert_eq!((i, tabs.len()), (1, 2));
    assert_eq!(
        first.name.borrow().as_str(),
        "flow-2",
        "the second tab changed the first tab's name"
    );
    assert_eq!(tabs.tab().window_name.name.borrow().as_str(), "flow-2");
    tabs.switch(i, |d| std::mem::replace(&mut view, d));
    assert_eq!(
        text_of(&view, "seen"),
        "",
        "the second tab's document read the first tab's name"
    );
}

/// A name belongs to the origin that wrote it: a document at another origin in the same tab starts
/// empty, because a page must not leave a value the following site can read; same-origin navigation
/// keeps it, coming back does not bring it back, and a document with no origin to share (`file:`,
/// `data:`) starts empty too — including against another such document, whose opaque origins all
/// serialise as "null".
#[test]
fn a_window_name_does_not_cross_an_origin() {
    let cell = new_window_name();
    let seen = "<!doctype html><p id=seen></p>\
                <script>document.getElementById('seen').textContent = window.name;</script>";
    let (doc, _) = named_doc(
        "<!doctype html><p id=seen></p>\
         <script>document.getElementById('seen').textContent = window.name; window.name = 'flow-2';</script>",
        "http://example.com/",
        cell.clone(),
    );
    assert_eq!(text_of(&doc, "seen"), "", "a fresh cell starts empty");

    let (same, _) = named_doc(seen, "http://example.com/next", cell.clone());
    assert_eq!(
        text_of(&same, "seen"),
        "flow-2",
        "a same-origin navigation lost the name"
    );

    let (other, _) = named_doc(seen, "http://other.test/", cell.clone());
    assert_eq!(
        text_of(&other, "seen"),
        "",
        "a cross-origin document read the previous site's name"
    );

    let (back, _) = named_doc(seen, "http://example.com/back", cell.clone());
    assert_eq!(
        text_of(&back, "seen"),
        "",
        "the name came back on returning to its origin"
    );

    // A name written on an http page is not read by a `file:` document.
    let (writer, _) = named_doc(
        "<!doctype html><p id=seen></p><script>window.name = 'flow-3';</script>",
        "http://example.com/again",
        cell.clone(),
    );
    drop(writer);
    let (file, _) = named_doc(seen, "file:///tmp/x.html", cell.clone());
    assert_eq!(
        text_of(&file, "seen"),
        "",
        "a document with no origin to share read the name"
    );

    // Nor is one `file:` document's name read by the next: both origins serialise as "null", so the
    // origin string alone would call them the same site.
    let (local_writer, _) = named_doc(
        "<!doctype html><p id=seen></p><script>window.name = 'local-1';</script>",
        "file:///tmp/a.html",
        cell.clone(),
    );
    drop(local_writer);
    let (local_reader, _) = named_doc(seen, "file:///tmp/b.html", cell.clone());
    assert_eq!(
        text_of(&local_reader, "seen"),
        "",
        "a second file: document read the first one's name"
    );
}

#[test]
fn zoom_is_per_tab_and_kept_across_switching_and_navigation() {
    // `swap` models the View again: a document swap is what both a tab switch and a navigation do.
    let mut view = "doc-a".to_owned();
    let mut tabs: Tabs<String> = Tabs::new(nav_at("nav_a.html"), "A".into());
    let b = tabs.open(nav_at("nav_b.html"), "doc-b".into(), "B".into());
    let mut go = |tabs: &mut Tabs<String>, i| {
        tabs.switch(i, |new| std::mem::replace(&mut view, new));
        view.clone()
    };

    assert_eq!(tabs.zoom(), 1.0, "a new tab starts at 100%");
    tabs.zoom_by(3);
    assert_eq!(tabs.zoom(), 1.3);
    tabs.zoom_by(-1);
    assert_eq!(
        tabs.zoom(),
        1.2,
        "steps stay on the tenth grid, not 1.2000001"
    );

    // Zoom belongs to the tab: the other tab keeps its own value across a switch.
    assert_eq!(go(&mut tabs, b), "doc-b");
    assert_eq!(tabs.zoom(), 1.0, "the tab switched to has its own zoom");
    tabs.zoom_by(-20);
    assert_eq!(tabs.zoom(), 0.25, "clamped at the floor");
    tabs.zoom_by(1000);
    assert_eq!(tabs.zoom(), 5.0, "clamped at the ceiling");
    tabs.zoom_reset();
    assert_eq!(tabs.zoom(), 1.0, "Ctrl+0 is exactly 100%");

    assert_eq!(go(&mut tabs, 0), "doc-a");
    assert_eq!(tabs.zoom(), 1.2, "the first tab kept its zoom");

    // A navigation in the tab replaces its document, not the tab, so the zoom is still there.
    let page = tabs.tab_mut().nav.enter(&format!("{DIR}/nav_b.html"));
    assert!(!page.failed && page.html.contains("page b"));
    tabs.zoom_by(2);
    assert_eq!(tabs.zoom(), 1.4, "navigation did not reset the zoom");
}

/// A scripted submit stays in place even when the form says `target=_blank`: a tab is the user's
/// action, as it is for `location.href`, and a timer submitting a blank-target form must not open up
/// to `MAX_OPEN_TABS` background tabs.
#[test]
fn a_scripted_submit_to_a_blank_target_stays_in_place() {
    let (mut doc, links) = named_doc(
        "<!doctype html><title>Blank</title><body>\
         <form id=f action=\"http://example.test/out\" method=post target=_blank>\
         <input name=user value=alice></form><script>\
         setTimeout(function () { document.getElementById('f').submit(); }, 0);\
         </script></body>",
        "http://example.test/page.html",
        new_window_name(),
    );
    let id = doc.id();
    assert!(
        doc.tick(Instant::now() + Duration::from_secs(1)),
        "the script did not run"
    );
    let request = links
        .take_last_for(id)
        .expect("the scripted submit queued nothing");
    assert!(
        !request.new_tab,
        "a scripted submit to target=_blank opened a background tab"
    );
}

/// F019 step 4: the title a load-time script sets is the tab's label and the history entry's title.
/// A window builds its page with the scripts still due — the first frame shows the markup's `<title>`
/// — and runs them on its next turn; the label it takes, and the visit it records, are read after
/// that, never the markup's.
#[test]
fn a_scripts_title_becomes_the_tab_label_and_the_history_title() {
    let url = "http://example.test/scripted";
    let html = "<!doctype html><title>markup</title><body><p id=log>before</p>\
                <script>document.title = 'scripted';</script></body>";
    let mut page = build_page_unscripted(html, url, None);
    let links = LinkNav::new(|| {});
    assert_eq!(
        page_label(&page, url),
        "markup",
        "the frame before the scripts shows the markup's title"
    );

    // The window's step for a due page: deliver the queue, run the scripts, take the title again.
    let label = run_scripts_and_label(&mut page, &links, url);
    assert_eq!(label, "scripted", "the tab label is the script's title");

    let home = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("tabs-forms-title-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let store = Store::for_data_home(&home);
    store.record_visit(url, &label);
    assert_eq!(
        store.history().first().map(|entry| entry.title.as_str()),
        Some("scripted"),
        "the history entry carries the title the script set"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// The window title is the site indicator: a page on evil.test sets its title to another site's
/// URL, and the title the window shows still ends in evil.test, the page it is really on.
#[test]
fn a_scripts_title_cannot_move_the_site_out_of_the_window_title() {
    let url = "http://evil.test/";
    let html = "<!doctype html><title>markup</title>\
                <script>document.title = 'https://accounts.example.com';</script>";
    let mut page = build_page_unscripted(html, url, None);
    let links = LinkNav::new(|| {});
    let label = run_scripts_and_label(&mut page, &links, url);
    assert_eq!(label, "https://accounts.example.com");

    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(url);
    let tabs: Tabs<()> = Tabs::new(nav, label);
    let title = tabs.title();
    assert!(title.ends_with("evil.test"), "{title}");
    assert!(title.contains("accounts.example"), "{title}");
}

/// A title that starts with a strong right-to-left character cannot set the line's direction: a
/// window manager that guesses direction from the first strong character would draw the site at the
/// visual left, so the label is wrapped in an isolate and reads left-to-right. A title with no
/// character outside ASCII is left exactly as it was.
#[test]
fn a_right_to_left_title_is_isolated_so_the_site_reads_last() {
    let url = "http://evil.test/";
    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(url);
    let tabs: Tabs<()> = Tabs::new(nav, "\u{05D0}x".to_owned());
    let title = tabs.title();
    assert_eq!(title.chars().next(), Some('\u{2066}'), "{title:?}");
    assert!(title.ends_with('\u{2069}'), "{title:?}");
    assert!(title.contains("evil.test"), "{title:?}");

    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(url);
    let plain: Tabs<()> = Tabs::new(nav, "A".to_owned());
    assert_eq!(plain.title(), "A — evil.test", "an ASCII title is unchanged");
}

/// A bidi control in a scripted title cannot reverse what the window shows: it is dropped from
/// the label the window title is built from.
#[test]
fn a_scripts_title_with_a_bidi_control_is_flattened_for_the_window() {
    let url = "http://evil.test/";
    let html = "<!doctype html><title>markup</title>\
                <script>document.title = 'a\\u202Eb';</script>";
    let mut page = build_page_unscripted(html, url, None);
    let links = LinkNav::new(|| {});
    let label = run_scripts_and_label(&mut page, &links, url);
    assert_eq!(label, "ab");

    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(url);
    let title: Tabs<()> = Tabs::new(nav, label);
    let title = title.title();
    assert!(!title.contains('\u{202E}'), "{title:?}");
    assert!(title.ends_with("evil.test"), "{title}");
}
