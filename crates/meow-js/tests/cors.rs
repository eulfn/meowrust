//! Cross-origin `fetch()` and XHR, checked by CORS (D373): a page may read another origin's answer only
//! when that answer's `Access-Control-Allow-Origin` allows the page, a request that is not a simple one
//! is preflighted first, no cookies go with it, and a public page cannot reach this machine. Loopback
//! only: the page is on one port and the API on another, which makes them two origins.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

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

/// The API origin: answers by path, and hands back every request it read.
fn api(page_origin: String) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let request = read_request(&mut stream);
            let path = request.split(' ').nth(1).unwrap_or("").to_owned();
            let options = request.starts_with("OPTIONS ");
            let (extra, body) = match (options, path.as_str()) {
                (false, "/open") => ("Access-Control-Allow-Origin: *\r\n".to_owned(), "open"),
                (false, "/mine") => (
                    format!(
                        "Access-Control-Allow-Origin: {page_origin}\r\n\
                         Access-Control-Expose-Headers: X-Visible\r\n\
                         X-Visible: seen\r\nX-Hidden: secret\r\nSet-Cookie: s=1\r\n"
                    ),
                    "mine",
                ),
                (false, "/closed") => (String::new(), "closed"),
                (true, "/json") => (
                    "Access-Control-Allow-Origin: *\r\n\
                     Access-Control-Allow-Methods: POST\r\n\
                     Access-Control-Allow-Headers: content-type, x-token\r\n"
                        .to_owned(),
                    "",
                ),
                (false, "/json") => ("Access-Control-Allow-Origin: *\r\n".to_owned(), "posted"),
                (true, "/nopreflight") => ("Access-Control-Allow-Origin: *\r\n".to_owned(), ""),
                (false, "/nopreflight") => {
                    ("Access-Control-Allow-Origin: *\r\n".to_owned(), "leaked")
                }
                _ => (String::new(), "?"),
            };
            // `/go/<url>` redirects there, so a chain can leave for a third origin.
            if let Some(to) = path.strip_prefix("/go/") {
                let response = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {to}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(response.as_bytes()).ok();
                tx.send(request).ok();
                continue;
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
            tx.send(request).ok();
        }
    });
    (base, rx)
}

/// A free loopback port's origin for the page: nothing serves it, the page's HTML is given directly.
fn page_origin() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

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

fn settle(doc: &mut BaseDocument, js: &Js) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "the fetch never settled");
        thread::sleep(Duration::from_millis(2));
    }
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

/// A page script that fetches `call` and writes what came back, or the rejection, into `#o`.
fn fetch_page(call: &str) -> String {
    format!(
        r#"<p id="o">waiting</p><script>
          {call}.then(function (r) {{
            return r.text().then(function (t) {{
              document.getElementById("o").textContent = r.status + " " + t
                + " visible=" + r.headers.get("x-visible") + " hidden=" + r.headers.get("x-hidden")
                + " cookie=" + r.headers.get("set-cookie") + " type=" + r.headers.get("content-type");
            }});
          }}, function (e) {{
            document.getElementById("o").textContent = (e instanceof TypeError ? "TypeError" : "other") + ": " + e.message;
          }});
        </script>"#
    )
}

#[test]
fn a_simple_get_to_another_origin_that_allows_any_origin_is_read() {
    let origin = page_origin();
    let (api, seen) = api(origin.clone());
    let (mut doc, js) = page(
        &fetch_page(&format!("fetch('{api}/open')")),
        &format!("{origin}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(
        text(&doc, "o"),
        "200 open visible=null hidden=null cookie=null type=text/plain"
    );
    let request = seen.recv().unwrap().to_ascii_lowercase();
    assert!(request.starts_with("get /open "), "{request}");
    assert!(
        request.contains(&format!("\r\norigin: {origin}\r\n")),
        "{request}"
    );
    assert!(!request.contains("\r\ncookie:"), "{request}");
}

#[test]
fn only_safelisted_and_exposed_headers_reach_a_cross_origin_page() {
    let origin = page_origin();
    let (api, _seen) = api(origin.clone());
    let (mut doc, js) = page(
        &fetch_page(&format!("fetch('{api}/mine')")),
        &format!("{origin}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(
        text(&doc, "o"),
        "200 mine visible=seen hidden=null cookie=null type=text/plain"
    );
}

#[test]
fn an_answer_without_allow_origin_rejects_with_a_type_error() {
    let origin = page_origin();
    let (api, seen) = api(origin.clone());
    let (mut doc, js) = page(
        &fetch_page(&format!("fetch('{api}/closed')")),
        &format!("{origin}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "TypeError: Failed to fetch");
    // The request itself went: CORS hides the answer, it does not stop a simple request.
    assert!(seen.recv().unwrap().starts_with("GET /closed "));
}

#[test]
fn a_json_post_is_preflighted_and_sent_once_allowed() {
    let origin = page_origin();
    let (api, seen) = api(origin.clone());
    let call = format!(
        "fetch('{api}/json', {{ method: 'POST', headers: {{ 'Content-Type': 'application/json', 'X-Token': 't' }}, body: '{{}}' }})"
    );
    let (mut doc, js) = page(&fetch_page(&call), &format!("{origin}/page.html"));
    settle(&mut doc, &js);
    assert_eq!(
        text(&doc, "o"),
        "200 posted visible=null hidden=null cookie=null type=text/plain"
    );
    let preflight = seen.recv().unwrap().to_ascii_lowercase();
    assert!(preflight.starts_with("options /json "), "{preflight}");
    assert!(
        preflight.contains("\r\naccess-control-request-method: post\r\n"),
        "{preflight}"
    );
    assert!(
        preflight.contains("\r\naccess-control-request-headers: content-type,x-token\r\n"),
        "{preflight}"
    );
    assert!(
        preflight.contains(&format!("\r\norigin: {origin}\r\n")),
        "{preflight}"
    );
    let post = seen.recv().unwrap().to_ascii_lowercase();
    assert!(post.starts_with("post /json "), "{post}");
    assert!(post.contains("\r\nx-token: t\r\n"), "{post}");
    assert!(post.ends_with("\r\n\r\n{}"), "{post}");
}

#[test]
fn a_refused_preflight_sends_no_request() {
    let origin = page_origin();
    let (api, seen) = api(origin.clone());
    let call = format!(
        "fetch('{api}/nopreflight', {{ method: 'POST', headers: {{ 'X-Token': 't' }}, body: 'x' }})"
    );
    let (mut doc, js) = page(&fetch_page(&call), &format!("{origin}/page.html"));
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "TypeError: Failed to fetch");
    assert!(seen.recv().unwrap().starts_with("OPTIONS /nopreflight "));
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "the POST went after a refused preflight"
    );
}

#[test]
fn xhr_reads_another_origin_that_allows_it() {
    let origin = page_origin();
    let (api, _seen) = api(origin.clone());
    let html = format!(
        r#"<p id="o">waiting</p><script>
          var x = new XMLHttpRequest();
          x.open("GET", "{api}/open");
          x.onload = function () {{ document.getElementById("o").textContent = x.status + " " + x.responseText; }};
          x.onerror = function () {{ document.getElementById("o").textContent = "error"; }};
          x.send();
          var y = new XMLHttpRequest();
          y.open("GET", "{api}/closed");
          y.onerror = function () {{ document.getElementById("o").textContent += " closed-error"; }};
          y.send();
        </script>"#
    );
    let (mut doc, js) = page(&html, &format!("{origin}/page.html"));
    settle(&mut doc, &js);
    let got = text(&doc, "o");
    assert!(got.contains("200 open"), "{got}");
    assert!(got.contains("closed-error"), "{got}");
}

#[test]
fn a_public_page_cannot_reach_this_machine() {
    let origin = page_origin();
    let (api, seen) = api(origin);
    let (mut doc, js) = page(
        &fetch_page(&format!("fetch('{api}/open')")),
        "http://example.com/page.html",
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "TypeError: Failed to fetch");
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "a public page reached loopback"
    );
}

#[test]
fn a_cross_origin_beacon_is_still_refused() {
    let origin = page_origin();
    let (api, seen) = api(origin.clone());
    let (doc, _js) = page(
        &format!(
            r#"<p id="o"></p><script>
              document.getElementById("o").textContent = String(navigator.sendBeacon("{api}/open", "x"));
            </script>"#
        ),
        &format!("{origin}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "false");
    assert!(seen.recv_timeout(Duration::from_millis(300)).is_err());
}

/// A redirect on to a third origin makes the request's origin `null`, so the answer there is read when
/// it allows any origin and refused when it names only the page's.
#[test]
fn a_redirect_to_a_third_origin_needs_an_answer_for_any_origin() {
    let origin = page_origin();
    let (third, _third_seen) = api(origin.clone());
    let (api, _seen) = api(origin.clone());
    let html = format!(
        r#"<p id="a">waiting</p><p id="b">waiting</p><script>
          fetch("{api}/go/{third}/open").then(function (r) {{ return r.text(); }}).then(
            function (t) {{ document.getElementById("a").textContent = t; }},
            function (e) {{ document.getElementById("a").textContent = e.message; }});
          fetch("{api}/go/{third}/mine").then(function (r) {{ return r.text(); }}).then(
            function (t) {{ document.getElementById("b").textContent = t; }},
            function (e) {{ document.getElementById("b").textContent = e.message; }});
        </script>"#
    );
    let (mut doc, js) = page(&html, &format!("{origin}/page.html"));
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "a"), "open");
    assert_eq!(text(&doc, "b"), "Failed to fetch");
}
