//! M4: link clicks reach the navigation controller and keys map to scrolling. Window-free.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use blitz_dom::Document;
use blitz_html::HtmlDocument;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::Method;
use meow_nav::Url;
use meow_shell::build_document;
use meow_shell::build_page;
use meow_shell::interact::Scroll::{Bottom, Lines, Pages, Top};
use meow_shell::interact::{LinkNav, Scroll, apply_scroll, scroll_for_key};
use meow_shell::nav::{Download, Navigator};
use meow_shell::page::PageDoc;
use winit::keyboard::KeyCode;

const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/links.html");

/// The fixture with a `LinkNav` installed, laid out in an 800x600 window.
fn page() -> (HtmlDocument, LinkNav, Arc<AtomicUsize>) {
    let html = std::fs::read_to_string(PAGE).unwrap();
    let mut doc = build_document(&html, PAGE, None);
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

/// The given markup as a `PageDoc` (the shell's own click path), laid out in an 800x600 window, with a
/// `LinkNav` the click can queue into.
fn built(html: &str) -> (PageDoc, LinkNav) {
    let mut page = build_page(html, "https://e.test/", None);
    let links = LinkNav::new(|| {});
    page.set_navigation_provider(Arc::new(links.clone()));
    page.viewport_mut().window_size = (800, 600);
    page.resolve_at_frame_time();
    (page, links)
}

/// The pointer pair a user's click sends through the page, so the shell's own guard runs.
fn click_page(page: &mut PageDoc, selector: &str) {
    let id = page.query_selector(selector).unwrap().unwrap();
    let event = page
        .get_node(id)
        .unwrap()
        .synthetic_click_event_data(Default::default());
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    page.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

/// The label guard stops where Blitz's own default-action walk stops: a link carrying `href` is the
/// click's own action. Walking past it reached the `<label>` and its bound submit, so the guard held
/// the link's navigation back and the shell submitted the form instead.
#[test]
fn a_click_on_a_link_inside_a_label_navigates_it_and_submits_nothing() {
    let (mut page, links) = built(
        "<!doctype html><title>Link in a label</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label for=\"go\"><a id=\"terms\" href=\"http://example.test/l\">terms</a></label>\
         <input id=\"go\" type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click_page(&mut page, "#terms");
    let urls: Vec<String> = links.take().iter().map(|r| r.url.to_string()).collect();
    assert_eq!(
        urls,
        ["http://example.test/l"],
        "the click on the link must navigate it and reach the form action with nothing"
    );
}

/// The loop guard still fires for `<label><input type=button><input type=submit></label>` (the
/// label's bound input is the button, so Blitz's walk would call itself), but the action it performs
/// is the submit the click meets, not a search restarted from the label's button.
#[test]
fn a_click_on_a_submit_beside_a_button_input_in_one_label_submits() {
    let (mut page, links) = built(
        "<!doctype html><title>Button beside a submit</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label><input type=\"button\" value=\"b\"><input id=\"go\" type=\"submit\" name=\"go\" value=\"g\"></label>\
         </form></body>",
    );
    click_page(&mut page, "#go");
    let request = links
        .take_last()
        .expect("the submit beside the button input submitted the form");
    assert_eq!(request.url.as_str(), "http://example.test/f");
}

#[test]
fn a_click_queues_the_resolved_url_and_wakes_the_loop() {
    let (mut doc, links, wakes) = page();
    // A second click from the same document replaces the first in the queue: only the newest request
    // per document is ever used, so the queue holds one per document, not one per click.
    click(&mut doc, "#rel");
    let urls: Vec<String> = links
        .take()
        .iter()
        .map(|request| request.url.to_string())
        .collect();
    assert_eq!(urls.len(), 1, "{urls:?}");
    assert!(urls[0].starts_with("file://") && urls[0].ends_with("/fixtures/subresources.html"));
    click(&mut doc, "#abs");
    let urls: Vec<String> = links
        .take()
        .iter()
        .map(|request| request.url.to_string())
        .collect();
    assert_eq!(urls.len(), 1, "{urls:?}");
    assert_eq!(urls[0], "http://example.com/abs?q=1");
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert!(links.take().is_empty());
}

#[test]
fn target_blank_navigates_in_place() {
    let (mut doc, links, _) = page();
    click(&mut doc, "#blank");
    assert_eq!(links.take().len(), 1);
}

#[test]
fn a_fragment_link_scrolls_and_does_not_navigate() {
    let (mut doc, links, _) = page();
    click(&mut doc, "#frag");
    assert!(links.take().is_empty());
    assert!(
        doc.viewport_scroll().y > 1000.0,
        "{:?}",
        doc.viewport_scroll()
    );
}

#[test]
fn a_post_is_queued_with_its_body_and_a_get_without_one() {
    let (_, links, wakes) = page();
    let url: Url = "http://example.com/form".parse().unwrap();
    links.navigate_to(NavigationOptions::new(url.clone(), None, 0).set_method(Method::POST));
    let posted = links.take();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].url, url);
    let (content_type, body) = posted[0].post.clone().expect("a POST carries a body");
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert!(
        body.is_empty(),
        "an entry list with no controls is an empty body"
    );

    links.navigate_to(NavigationOptions::new(url.clone(), None, 0));
    let get = links.take();
    assert_eq!(get.len(), 1);
    assert_eq!(get[0].url, url);
    assert!(get[0].post.is_none());
    assert_eq!(wakes.load(Ordering::SeqCst), 2);

    // A method that is neither a link nor a form is still dropped, and wakes nothing.
    links.navigate_to(NavigationOptions::new(url, None, 0).set_method(Method::PUT));
    assert!(links.take().is_empty());
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
}

/// Only the newest request per document is ever used (`take_last_for`), so a script that sets
/// `location` in a loop must not queue one URL per call until the next wake: 10 000 navigations from
/// one document leave one request.
#[test]
fn a_loop_of_navigations_from_one_document_leaves_one_request() {
    let (_, links, _) = page();
    let url: Url = "http://example.com/loop".parse().unwrap();
    for _ in 0..10_000 {
        links.navigate_to(NavigationOptions::new(url.clone(), None, 0));
    }
    let queued = links.take();
    assert_eq!(queued.len(), 1, "the queue kept {} requests", queued.len());
    assert_eq!(queued[0].url, url);
}

#[test]
fn a_queued_request_names_the_document_that_made_it() {
    let (_, links, _) = page();
    let url: Url = "http://example.com/next".parse().unwrap();
    links.navigate_to(NavigationOptions::new(url.clone(), None, 7));
    links.navigate_to(NavigationOptions::new(url, None, 9).set_method(Method::POST));
    let queued = links.take();
    assert_eq!(queued.len(), 2);
    assert_eq!(queued[0].source, 7, "a GET keeps its source document");
    assert_eq!(queued[1].source, 9, "a POST keeps its source document");
}

#[test]
fn take_last_for_keeps_only_the_live_documents_newest_request() {
    let (_, links, _) = page();
    let live: Url = "http://example.com/from-live".parse().unwrap();
    let stale: Url = "http://example.com/from-stale".parse().unwrap();
    links.navigate_to(NavigationOptions::new(live.clone(), None, 1));
    links.navigate_to(NavigationOptions::new(stale, None, 2));
    // The user's click on the live page queued A; a stale script then queued B. Taking for the live
    // document must return A, not B, and must not leave B to hit the next document.
    let kept = links.take_last_for(1).expect("the live request survives");
    assert_eq!(kept.source, 1);
    assert_eq!(kept.url, live);
    assert!(links.take().is_empty(), "the stale request is dropped too");
}

#[test]
fn take_last_for_a_document_with_no_request_clears_the_queue() {
    let (_, links, _) = page();
    let a: Url = "http://example.com/a".parse().unwrap();
    let b: Url = "http://example.com/b".parse().unwrap();
    links.navigate_to(NavigationOptions::new(a, None, 1));
    links.navigate_to(NavigationOptions::new(b, None, 2));
    assert!(links.take_last_for(3).is_none());
    assert!(
        links.take().is_empty(),
        "the other sources' requests are dropped"
    );
}

#[test]
fn take_last_for_drops_an_earlier_request_from_the_same_document() {
    // B1 (a5a49c8 review): `retain` kept every older request from the live document in the queue and each
    // wake popped only one, so a page that sets `location` in a loop grew the queue without bound, and the
    // oldest navigation could still win on a later wake. Taking the newest must leave the queue empty.
    let (_, links, _) = page();
    let first: Url = "http://example.com/first".parse().unwrap();
    let second: Url = "http://example.com/second".parse().unwrap();
    links.navigate_to(NavigationOptions::new(first, None, 1));
    links.navigate_to(NavigationOptions::new(second.clone(), None, 1));
    let kept = links.take_last_for(1).expect("the live request survives");
    assert_eq!(kept.url, second, "the newest live request is the one taken");
    assert!(
        links.take().is_empty(),
        "an older request from the same document must not stay queued for a later wake"
    );
}

#[test]
fn a_navigation_request_over_two_mibibytes_is_dropped() {
    // F4: a page that sets `location.href` to a fresh huge URL each time it loads (a 1 MiB `#fragment` plus
    // a counter never reaches the server) queued one such request per navigation. Chrome's 2 MiB limit is
    // applied where a script's navigation becomes a request, before anything is queued or woken.
    let (_, links, wakes) = page();
    let huge: Url = format!("https://a.test/#{}", "y".repeat(3 << 20))
        .parse()
        .expect("a 3 MiB URL");
    assert!(huge.as_str().len() > 2 * 1024 * 1024);
    links.navigate_to(NavigationOptions::new(huge, None, 1));
    assert!(links.take().is_empty(), "a URL over 2 MiB is not queued");
    assert_eq!(
        wakes.load(Ordering::SeqCst),
        0,
        "a dropped request does not wake the event loop"
    );

    // A long but legal address still queues: the cap is a length, not a refusal of long URLs.
    let ok: Url = "https://a.test/ok".parse().unwrap();
    links.navigate_to(NavigationOptions::new(ok.clone(), None, 1));
    let queued = links.take();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].url, ok);
}

#[test]
fn a_clicked_link_ends_in_a_page_or_an_error_page() {
    let (mut doc, links, _) = page();
    let mut nav = Navigator::new(std::env::current_dir().unwrap());
    nav.start(PAGE);
    // The queue keeps only the newest request per document, so take each click before the next.
    let source = doc.id();
    click(&mut doc, "#rel");
    let ok_url = links.take_last_for(source).expect("the relative link").url;
    click(&mut doc, "#missing");
    let bad_url = links.take_last_for(source).expect("the missing link").url;
    let ok = nav.enter(ok_url.as_str());
    assert!(!ok.failed && ok.html.contains("pixel.png"));
    let bad = nav.enter(bad_url.as_str());
    assert!(bad.failed && bad.html.contains("no-such-page.html"));
    // the failed load left history on the good page
    assert!(
        nav.current()
            .unwrap()
            .as_str()
            .ends_with("subresources.html")
    );
}

#[test]
fn keys_map_to_scrolls() {
    let m = scroll_for_key;
    assert_eq!(m(KeyCode::ArrowDown, false), Some(Lines(1)));
    assert_eq!(m(KeyCode::ArrowUp, false), Some(Lines(-1)));
    assert_eq!(m(KeyCode::PageDown, false), Some(Pages(1)));
    assert_eq!(m(KeyCode::PageUp, false), Some(Pages(-1)));
    assert_eq!(m(KeyCode::Space, false), Some(Pages(1)));
    assert_eq!(m(KeyCode::Space, true), Some(Pages(-1)));
    assert_eq!(m(KeyCode::Home, false), Some(Top));
    assert_eq!(m(KeyCode::End, false), Some(Bottom));
    assert_eq!(m(KeyCode::KeyA, false), None);
}

#[test]
fn scrolls_move_and_clamp_the_viewport() {
    let (mut doc, _, _) = page();
    let y = |d: &HtmlDocument| d.viewport_scroll().y;
    let go = |d: &mut HtmlDocument, s: Scroll| apply_scroll(d, s, 600.0);
    go(&mut doc, Lines(1));
    assert_eq!(y(&doc), 40.0);
    go(&mut doc, Pages(1));
    assert!(y(&doc) > 500.0);
    go(&mut doc, Bottom);
    let end = y(&doc);
    assert!(end > 2500.0);
    go(&mut doc, Lines(1));
    assert_eq!(y(&doc), end, "clamped at the bottom");
    go(&mut doc, Top);
    assert_eq!(y(&doc), 0.0);
    go(&mut doc, Lines(-1));
    assert_eq!(y(&doc), 0.0, "clamped at the top");
}

fn serve_once() -> (String, std::thread::JoinHandle<bool>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let url = format!("http://{}/p", l.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        use std::io::{Read, Write};
        for _ in 0..150 {
            if let Ok((mut s, _)) = l.accept() {
                s.set_nonblocking(false).unwrap();
                let _ = s.read(&mut [0; 1024]);
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nhttp",
                );
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    });
    (url, h)
}

#[test]
fn go_refuses_unsupported_schemes_and_http_to_file_without_a_request() {
    let (url, served) = serve_once();
    let mut nav = Navigator::new(".".into());
    nav.start(&url);
    for (link, msg) in [
        ("mailto:a@example.com", "unsupported link scheme mailto"),
        ("ftp://files.example.com/x", "unsupported link scheme ftp"),
        ("javascript:alert(1)", "unsupported link scheme javascript"),
        (
            "file:///etc/hostname",
            "a web page cannot open a local file",
        ),
    ] {
        let page = nav.go(Url::parse(link).unwrap(), Download::Allow);
        assert!(page.failed && page.html.contains(msg), "{link}");
    }
    assert_eq!(nav.current().unwrap().as_str(), url);
    // refused links never reached the listener; an http link still navigates
    let page = nav.go(Url::parse(&url).unwrap(), Download::Allow);
    assert!(!page.failed && page.html.contains("http"));
    assert!(served.join().unwrap());
}

#[test]
fn a_clicked_file_link_loads_via_go_from_a_file_page() {
    let (mut doc, links, _) = page();
    click(&mut doc, "#rel");
    let mut nav = Navigator::new(".".into());
    nav.start(PAGE);
    let page = nav.go(links.take_last().unwrap().url, Download::Allow);
    assert!(!page.failed, "{}", page.html);
}

#[test]
fn two_fast_clicks_keep_only_the_last() {
    let (mut doc, links, _) = page();
    click(&mut doc, "#rel");
    click(&mut doc, "#abs");
    assert_eq!(
        links.take_last().unwrap().url.as_str(),
        "http://example.com/abs?q=1"
    );
    assert!(links.take_last().is_none());
}

/// A page taller than the 800x600 viewport: a line at the top, 2000 px of filler, the target below
/// the fold, a `display:none` sibling, and enough after it that the target can reach the top.
const TALL: &str = "<!doctype html><body style=\"margin:0;font:16px monospace\">\
<p id=top>top</p><div style=\"height:2000px\"></div><p id=below>below</p>\
<p id=hidden style=\"display:none\">gone</p><div style=\"height:800px\"></div></body>";

fn tall() -> HtmlDocument {
    let mut doc = build_document(TALL, "file:///tmp/scroll-into.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
}

/// The element's page-space top: its client rect plus the scroll, as `find.rs::match_y` reads it.
fn page_top(doc: &HtmlDocument, id: blitz_dom::NodeId) -> f64 {
    doc.get_client_bounding_rect(id).expect("a laid out box").y + doc.viewport_scroll().y
}

/// `Element.scrollIntoView`'s geometry, the function the native calls: the top goes to the viewport
/// top, `end` puts the bottom at the bottom, a boxless element is a no-op, and an element
/// already in view is still aligned.
#[test]
fn scroll_into_view_aligns_the_element_and_skips_a_boxless_one() {
    let mut doc = tall();
    let top = doc.get_element_by_id("top").expect("top");
    let below = doc.get_element_by_id("below").expect("below");
    let hidden = doc.get_element_by_id("hidden").expect("hidden");
    let below_top = page_top(&doc, below);
    let below_height = doc
        .get_client_bounding_rect(below)
        .expect("a laid out box")
        .height;
    assert!(below_top > 600.0, "the target starts below the fold");

    meow_js::scroll_into_view(&mut doc, below, "start");
    assert!(
        (doc.viewport_scroll().y - below_top).abs() < 1.0,
        "start alignment put the viewport at {} instead of {below_top}",
        doc.viewport_scroll().y
    );

    meow_js::scroll_into_view(&mut doc, below, "end");
    let wanted = below_top + below_height - 600.0;
    assert!(
        (doc.viewport_scroll().y - wanted).abs() < 1.0,
        "end alignment put the viewport at {} instead of {wanted}",
        doc.viewport_scroll().y
    );

    let before = doc.viewport_scroll().y;
    meow_js::scroll_into_view(&mut doc, hidden, "start");
    assert_eq!(
        doc.viewport_scroll().y,
        before,
        "a display:none element moved the page"
    );

    meow_js::scroll_into_view(&mut doc, top, "start");
    let top_line = page_top(&doc, top);
    assert!(
        (doc.viewport_scroll().y - top_line).abs() < 1.0,
        "a visible element was not aligned: {} instead of {top_line}",
        doc.viewport_scroll().y
    );
}
