//! A document's `<base href>`: relative links, form actions and `document.baseURI` follow it, and
//! only an http(s) base is taken — the SPA and reverse-proxy pattern (`<base href="/app/">` or a CDN
//! base) the shell could not run before this.

use std::sync::Arc;

use blitz_dom::{BaseDocument, Document};
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::time::Timestamp;
use meow_shell::interact::LinkNav;
use meow_shell::page::PageDoc;

/// The page's own address on host A; nothing is fetched for either port.
const A: &str = "http://127.0.0.1:4111/page";

fn page(html: &str) -> (PageDoc, LinkNav) {
    let mut doc = meow_shell::build_page(html, A, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    (doc, links)
}

fn node(doc: &BaseDocument, selector: &str) -> blitz_dom::NodeId {
    doc.query_selector(selector)
        .expect("selector")
        .unwrap_or_else(|| panic!("no {selector}"))
}

fn text(doc: &PageDoc, selector: &str) -> String {
    doc.get_node(node(doc, selector))
        .expect("node")
        .text_content()
}

fn click(doc: &mut PageDoc, selector: &str) {
    let node = node(doc, selector);
    let event = doc
        .get_node(node)
        .expect("node")
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

/// An absolute base on another host moves relative links and a relative form action there, and
/// `document.baseURI` reads it. Nothing is fetched for the base itself.
#[test]
fn an_absolute_base_href_moves_relative_urls_to_it() {
    let (mut doc, links) = page(
        r#"<!doctype html><title>base</title><head>
        <base href="http://127.0.0.1:4222/sub/"></head><body>
        <p id=out></p><a id=l href=x>go</a>
        <form action=send method=post><input type=submit id=s value=send></form>
        <script>
          document.getElementById('out').textContent = document.baseURI;
        </script></body>"#,
    );
    assert_eq!(text(&doc, "#out"), "http://127.0.0.1:4222/sub/");
    click(&mut doc, "#l");
    let request = links.take_last().expect("the link queued a navigation");
    assert_eq!(request.url.to_string(), "http://127.0.0.1:4222/sub/x");
    click(&mut doc, "#s");
    let request = links.take_last().expect("the form queued a submission");
    assert_eq!(request.url.to_string(), "http://127.0.0.1:4222/sub/send");
    assert!(request.post.is_some(), "the form method was lost");
}

/// A root-relative base stays on the page's own host.
#[test]
fn a_root_relative_base_href_stays_on_the_page_host() {
    let (mut doc, links) = page(
        r#"<!doctype html><title>base</title><head><base href="/root/"></head><body>
        <p id=out></p><a id=l href=x>go</a>
        <script>
          document.getElementById('out').textContent = document.baseURI;
        </script></body>"#,
    );
    assert_eq!(text(&doc, "#out"), "http://127.0.0.1:4111/root/");
    click(&mut doc, "#l");
    let request = links.take_last().expect("the link queued a navigation");
    assert_eq!(request.url.to_string(), "http://127.0.0.1:4111/root/x");
}

/// A `javascript:` base cannot move where the page's URLs go: it is ignored, as a browser ignores it.
#[test]
fn a_javascript_base_href_is_ignored() {
    let (mut doc, links) = page(
        r#"<!doctype html><title>base</title><head><base href="javascript:void 0"></head><body>
        <p id=out></p><a id=l href=x>go</a>
        <script>
          document.getElementById('out').textContent = document.baseURI;
        </script></body>"#,
    );
    assert_eq!(text(&doc, "#out"), A);
    click(&mut doc, "#l");
    let request = links.take_last().expect("the link queued a navigation");
    assert_eq!(request.url.to_string(), "http://127.0.0.1:4111/x");
}

/// With no `<base>` (or an empty href) the page URL stays the base, as before.
#[test]
fn without_a_base_href_the_page_url_is_the_base() {
    for head in ["", "<base>", "<base href=\"\">"] {
        let (mut doc, links) = page(&format!(
            r#"<!doctype html><title>base</title><head>{head}</head><body>
            <p id=out></p><a id=l href=x>go</a>
            <script>
              document.getElementById('out').textContent = document.baseURI;
            </script></body>"#
        ));
        assert_eq!(text(&doc, "#out"), A, "base {head:?}");
        click(&mut doc, "#l");
        let request = links.take_last().expect("the link queued a navigation");
        assert_eq!(request.url.to_string(), "http://127.0.0.1:4111/x");
    }
}
