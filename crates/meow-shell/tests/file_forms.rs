//! A form on a `file:` page (alpha item 7): Blitz's `submit_form` drops a form whose action is a
//! `file:` URL, so the shell queues that navigation itself. A GET carries the form's query; a POST
//! reaches the shell, which answers with a page that says why it is refused.

use std::sync::Arc;

use blitz_dom::{BaseDocument, Document, DocumentConfig, NodeId};
use blitz_html::HtmlDocument;
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::shell::{ColorScheme, Viewport};
use meow_shell::interact::{LinkNav, NavRequest};
use meow_shell::nav::{Download, Navigator, Next};
use meow_shell::page::PageDoc;

mod common;

use common::TmpDir;

fn build(html: &str) -> (PageDoc, LinkNav) {
    let html = HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            base_url: Some("file:///tmp/site/index.html".to_owned()),
            ..DocumentConfig::default()
        },
    );
    let mut doc = PageDoc::new(html, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.resolve_at_frame_time();
    (doc, links)
}

fn node(doc: &BaseDocument, selector: &str) -> NodeId {
    doc.query_selector(selector)
        .expect("selector")
        .unwrap_or_else(|| panic!("no {selector}"))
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

fn form(method: &str) -> String {
    format!(
        "<!doctype html><title>F</title><body>\
         <form action=\"result.html?old=1\" method=\"{method}\">\
         <input name=\"q\" value=\"cat food\">\
         <select name=\"s\"><option value=\"a\">A</option><option value=\"b\" selected>B</option></select>\
         <input type=\"submit\" name=\"go\" value=\"Go\"></form></body>"
    )
}

#[test]
fn a_get_form_on_a_file_page_queues_one_navigation_with_the_query() {
    let (mut doc, links) = build(&form("get"));
    click(&mut doc, "[type=submit]");
    let requests = links.take();
    assert_eq!(requests.len(), 1, "one navigation, not none and not two");
    let request: &NavRequest = &requests[0];
    assert!(request.post.is_none());
    assert_eq!(
        request.url.as_str(),
        "file:///tmp/site/result.html?q=cat+food&s=b&go=Go"
    );
}

#[test]
fn a_post_form_to_a_file_url_is_queued_and_refused_with_a_page_that_says_so() {
    let (mut doc, links) = build(&form("post"));
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the submit reaches the shell");
    assert_eq!(request.url.scheme(), "file");
    let (content_type, body) = request.post.clone().expect("a POST carries a body");
    let tmp = TmpDir::new("file-forms");
    let nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let Next::Page(page) = nav.submit_next(
        "file:///tmp/site/index.html",
        request.url,
        &content_type,
        &body,
        Download::Allow,
        None,
    ) else {
        panic!("a POST to a file URL must be refused, not loaded");
    };
    assert!(page.html.contains("cannot be posted"), "{}", page.html);
}

#[test]
fn a_form_that_posts_to_http_is_left_to_blitz() {
    let page = form("get").replace("result.html?old=1", "http://example.test/r");
    let (mut doc, links) = build(&page);
    click(&mut doc, "[type=submit]");
    let requests = links.take();
    assert_eq!(requests.len(), 1, "Blitz's own submit, not a second one");
    assert_eq!(requests[0].url.scheme(), "http");
}
