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

/// GitHub issue 8: youtube.com stopped at `MessageChannel is not defined`. The two ports of a channel
/// are entangled, a message arrives as a later task and never inside the script that posted it, and
/// the post order holds.
#[test]
fn a_port_message_arrives_after_the_script_in_post_order() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          var ch = new MessageChannel();
          ch.port1.onmessage = function (e) {
            o.textContent += '|' + e.data + ':' + (e instanceof MessageEvent);
          };
          o.textContent = 'before';
          ch.port2.postMessage('a');
          ch.port2.postMessage('b');
          ch.port2.postMessage('c');
          o.textContent += '|after';
        </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "before|after",
        "a port message must wait for the script to end"
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "before|after|a:true|b:true|c:true",
        "a port's messages arrived out of order"
    );
}

#[test]
fn queued_messages_wait_for_start_and_a_listener_alone_does_not_start_the_port() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          var ch = new MessageChannel();
          window.p = ch.port1;
          ch.port1.addEventListener('message', function (e) { o.textContent += '|' + e.data; });
          ch.port2.postMessage('early');
          o.textContent = 'quiet';
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "quiet",
        "addEventListener alone must not start a port"
    );
    js.enter(&mut doc, |_| js.eval("start", "window.p.start();"))
        .expect("start");
    assert_eq!(
        text(&doc, "o"),
        "quiet",
        "start delivered a message synchronously"
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(2))
    });
    assert_eq!(
        text(&doc, "o"),
        "quiet|early",
        "a message queued before start never arrived"
    );
}

#[test]
fn setting_onmessage_starts_the_port() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          var ch = new MessageChannel();
          ch.port2.postMessage('queued');
          ch.port1.onmessage = function (e) { o.textContent += '|' + e.data; };
          o.textContent = 'set';
        </script>",
    );
    assert_eq!(text(&doc, "o"), "set", "onmessage delivered synchronously");
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "set|queued",
        "onmessage did not start the port"
    );
}

#[test]
fn a_closed_port_delivers_nothing() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          var ch = new MessageChannel();
          ch.port1.onmessage = function (e) { o.textContent += '|' + e.data; };
          ch.port2.postMessage('scheduled');
          ch.port1.close();
          ch.port2.postMessage('after');
          o.textContent = 'closed';
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "closed",
        "a closed port delivered a message"
    );
}

/// The closed check is the delivery guard, not `close()` dropping the `onmessage` handler: a listener
/// registered with `addEventListener` must not run for a message the port closed before its tick.
#[test]
fn a_closed_port_delivers_nothing_to_a_listener() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          var ch = new MessageChannel();
          ch.port1.addEventListener('message', function (e) { o.textContent += '|' + e.data; });
          ch.port1.start();
          ch.port2.postMessage('scheduled');
          ch.port1.close();
          o.textContent = 'closed';
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "closed",
        "a closed port delivered to a listener"
    );
}

/// The same empty `ports` on a `window.postMessage` event: a page reading `e.ports.length` there must
/// take the shape a browser gives it instead of throwing.
#[test]
fn a_window_message_event_carries_an_empty_ports_sequence() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          window.onmessage = function (e) {
            document.getElementById('o').textContent = e.ports.length + ',' + Array.isArray(e.ports);
          };
          window.postMessage('x', '*');
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "0,true",
        "a window message event had no ports sequence"
    );
}

/// A message event carries the spec's empty `ports` sequence, so a page that reads `e.ports.length`
/// takes the shape a browser gives it instead of throwing.
#[test]
fn a_message_event_carries_an_empty_ports_sequence() {
    let (mut doc, js) = page(
        "<p id=o></p><script>
          var o = document.getElementById('o');
          var ch = new MessageChannel();
          ch.port1.onmessage = function (e) {
            o.textContent = e.ports.length + ',' + Array.isArray(e.ports);
          };
          ch.port2.postMessage('x');
        </script>",
    );
    js.enter(&mut doc, |_| {
        js.tick(Instant::now() + Duration::from_millis(1))
    });
    assert_eq!(
        text(&doc, "o"),
        "0,true",
        "a message event had no ports sequence"
    );
}
