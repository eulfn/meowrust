//! Alpha item 8: `CustomEvent` and `window.postMessage`. Window-free, driven straight through `Js`.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;
use std::time::{Duration, Instant};

fn page(html: &str) -> (BaseDocument, Js) {
    let url = "http://example.test/page.html";
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, Some(url));
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_dispatched_custom_event_carries_its_detail_and_bubbles() {
    let (doc, _js) = page(
        "<div id=outer><button id=b>b</button></div><p id=o></p><script>
          var b = document.getElementById('b');
          b.addEventListener('ping', function (e) {
            document.getElementById('o').textContent = e.type + ':' + e.detail + ':' + (e instanceof CustomEvent);
          });
          document.getElementById('outer').addEventListener('ping', function (e) {
            document.getElementById('o').textContent += ':' + e.bubbles + ':' + (e.target === b);
          });
          b.dispatchEvent(new CustomEvent('ping', { bubbles: true, cancelable: true, detail: 42 }));
        </script>",
    );
    assert_eq!(text(&doc, "o"), "ping:42:true:true:true");
}

#[test]
fn post_message_reaches_onmessage_only_after_the_script_finishes() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          o.textContent = 'before';
          window.onmessage = function (e) {
            o.textContent += '|' + e.data + ':' + e.origin + ':' + (e.source === window) + ':' + (e instanceof MessageEvent);
          };
          window.postMessage('hello', '*');
          o.textContent += '|after';
        </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "before|after",
        "the message must wait for the script to end"
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "before|after|hello:http://example.test:true:true"
    );
}

#[test]
fn a_foreign_target_origin_is_dropped_but_the_pages_own_is_delivered() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          o.textContent = 'before';
          window.onmessage = function (e) { o.textContent += '|' + e.data; };
          window.postMessage('secret', 'https://evil.test');
          window.postMessage('ok', 'http://example.test');
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(text(&doc, "o"), "before|ok");
}

/// 057def0 review item 1: the default second argument was compared literally with the origin, so
/// `postMessage(data)` — the call most pages make — and `postMessage(data, "/")` were dropped, as were
/// the options object and a targetOrigin carrying a path. The spec reads `/` as the caller's own origin
/// and reduces any other targetOrigin to its origin.
#[test]
fn the_default_slash_options_and_path_forms_all_reach_this_window() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          o.textContent = 'before';
          window.onmessage = function (e) { o.textContent += '|' + e.data; };
          window.postMessage('default');
          window.postMessage('slash', '/');
          window.postMessage('options', { targetOrigin: '/' });
          window.postMessage('path', 'http://example.test/some/path');
          window.postMessage('star', '*');
          window.postMessage('other', 'https://evil.test');
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "before|default|slash|options|path|star",
        "a form the spec delivers was dropped"
    );
}
