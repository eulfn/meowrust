//! `navigator.sendBeacon` (alpha item 8): the fire-and-forget POST a page sends from its unload hooks.
//! Window-free, against a loopback server. The same helpers as `fetch.rs`: the request runs on the
//! fetch thread and the page never sees its response.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

/// Reads one whole request (the head, then `Content-Length` bytes of body) as text. The read timeout is
/// what ends it, so a request with no body does not wait for more.
fn read_request(stream: &mut TcpStream) -> String {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut raw = Vec::new();
    let mut buf = [0u8; 1024];
    let mut wanted = None;
    loop {
        if wanted.is_none()
            && let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
            let length = head
                .split_once("content-length:")
                .and_then(|(_, rest)| rest.split("\r\n").next())
                .and_then(|n| n.trim().parse::<usize>().ok())
                .unwrap_or(0);
            wanted = Some(end + 4 + length);
        }
        if wanted.is_some_and(|total| raw.len() >= total) {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

/// Answers every request with `respond(request)` and hands back each request it read.
fn serve(respond: impl Fn(&str) -> String + Send + 'static) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let request = read_request(&mut stream);
            let response = respond(&request);
            stream.write_all(response.as_bytes()).ok();
            // Dropping the stream closes it: one request per connection.
            tx.send(request).ok();
        }
    });
    (base, rx)
}

/// A 200 with an empty JSON body.
fn ok_json() -> String {
    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
        .to_owned()
}

/// A page at `url` with its scripts already run, plus its engine.
fn page(html: &str, url: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

/// What the event loop does: poll until the page has no request in flight. Panics rather than hang.
fn settle(doc: &mut BaseDocument, js: &Js) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "the beacon never settled");
        thread::sleep(Duration::from_millis(2));
    }
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

#[test]
fn a_beacon_posts_its_body_and_the_page_never_sees_a_response() {
    let (base, seen) = serve(|_| ok_json());
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          document.getElementById("o").textContent = String(navigator.sendBeacon("/beacon", "x=1"));
        </script>"#,
        &format!("{base}/page.html"),
    );

    assert_eq!(text(&doc, "o"), "true", "sendBeacon returned false");
    settle(&mut doc, &js);

    let request = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the POST");
    assert!(request.starts_with("POST /beacon "), "{request}");
    assert!(
        request
            .to_ascii_lowercase()
            .contains("content-type: text/plain;charset=utf-8"),
        "{request}"
    );
    assert!(request.ends_with("x=1"), "{request}");
}

#[test]
fn a_beacon_over_the_cap_or_off_origin_sends_nothing() {
    let (base, seen) = serve(|_| ok_json());
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var big = new Array(65538).join("x");
          var over = navigator.sendBeacon("/beacon", big);
          var away = navigator.sendBeacon("http://other.example/beacon", "x=1");
          document.getElementById("o").textContent =
            String(over) + "," + String(away) + "," + big.length;
        </script>"#,
        &format!("{base}/page.html"),
    );

    assert_eq!(
        text(&doc, "o"),
        "false,false,65537",
        "a 64 KiB + 1 body or a cross-origin target"
    );
    settle(&mut doc, &js);
    match seen.recv_timeout(Duration::from_millis(300)) {
        Err(_) => {}
        Ok(request) => panic!("a refused beacon reached the server: {request}"),
    }
}

/// A relative beacon resolves against the pushed `location`, as a relative `fetch` does: an unload hook
/// on a pushed route posts to that route, not to the loaded address.
#[test]
fn a_relative_beacon_resolves_against_the_pushed_location() {
    let (base, seen) = serve(|_| ok_json());
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          history.pushState(null, '', '/sub/');
          document.getElementById("o").textContent = String(navigator.sendBeacon("b", "x=1"));
        </script>"#,
        &format!("{base}/page.html"),
    );

    assert_eq!(text(&doc, "o"), "true", "sendBeacon returned false");
    settle(&mut doc, &js);

    let request = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the POST");
    assert!(
        request.starts_with("POST /sub/b "),
        "a relative beacon after pushState did not use the pushed route: {request}"
    );
}
