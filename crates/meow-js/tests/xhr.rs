//! `XMLHttpRequest` (alpha item 8), on top of `fetch`: window-free, against a loopback server. The same
//! helpers as `fetch.rs`: the response lands when the poller the event loop runs collects it.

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

/// A 200 with a JSON body.
fn ok_json(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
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

/// What the event loop does: poll until the page has no fetch in flight. Panics rather than hang.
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

#[test]
fn a_get_fills_response_text_and_fires_onload() {
    let (base, seen) = serve(|_| ok_json("{\"n\":7}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var log = [];
          var x = new XMLHttpRequest();
          x.onreadystatechange = function () { log.push("rs" + x.readyState); };
          x.onload = function () {
            log.push("load " + x.status + " " + x.statusText + " " + x.getResponseHeader("content-type") + " " + x.responseText);
            document.getElementById("o").textContent = log.join(",");
          };
          x.onerror = function () { document.getElementById("o").textContent = "ERR"; };
          x.open("GET", "/data.json");
          x.setRequestHeader("X-Test", "1");
          x.send();
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(
        text(&doc, "o"),
        "rs1,rs2,rs3,rs4,load 200 OK application/json {\"n\":7}"
    );
    let request = seen.recv().unwrap();
    assert!(request.starts_with("GET /data.json "), "{request}");
    assert!(
        request.to_ascii_lowercase().contains("x-test: 1"),
        "{request}"
    );
}

#[test]
fn a_post_sends_its_string_body() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var x = new XMLHttpRequest();
          x.onload = function () { document.getElementById("o").textContent = "done " + x.status; };
          x.open("POST", "/submit");
          x.setRequestHeader("Content-Type", "text/plain");
          x.send("a=1");
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "done 200");
    let request = seen.recv().unwrap();
    assert!(request.starts_with("POST /submit "), "{request}");
    assert!(request.ends_with("a=1"), "{request}");
}

/// A `FormData` sent by XHR reaches the server as the multipart a form submission sends, not as the
/// string `[object Object]` and not urlencoded (XHR rides fetch).
#[test]
fn a_post_sends_a_form_data_body_multipart() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var fd = new FormData();
          fd.append("a", "1");
          fd.append("b", "x y");
          var x = new XMLHttpRequest();
          x.onload = function () { document.getElementById("o").textContent = "done " + x.status; };
          x.open("POST", "/submit");
          x.send(fd);
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "done 200");
    let request = seen.recv().unwrap();
    let lower = request.to_ascii_lowercase();
    assert!(!request.contains("[object Object]"), "{request}");
    assert!(
        lower.contains("\r\ncontent-type: multipart/form-data; boundary="),
        "{request}"
    );
    let boundary = request
        .split_once("boundary=")
        .expect("a multipart boundary")
        .1
        .split("\r\n")
        .next()
        .expect("a boundary value");
    let body = request.split_once("\r\n\r\n").expect("a body").1;
    assert_eq!(
        body.matches("Content-Disposition: form-data").count(),
        2,
        "each entry is one part: {request}"
    );
    assert!(body.contains(&format!("--{boundary}\r\n")), "{request}");
    assert!(body.contains("\r\n\r\n1\r\n"), "{request}");
    assert!(
        body.contains("\r\n\r\nx y\r\n"),
        "a space was urlencoded: {request}"
    );
    assert!(body.ends_with(&format!("--{boundary}--\r\n")), "{request}");
}

#[test]
fn a_refused_request_fires_onerror_and_not_onload() {
    // Fetch's own rule: a request off the page's origin is refused, which is a network error here.
    let (base, _) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var log = [];
          var x = new XMLHttpRequest();
          x.onload = function () { log.push("load"); };
          x.onerror = function () { log.push("error " + x.status + " " + x.readyState); };
          x.onloadend = function () {
            log.push("end");
            document.getElementById("o").textContent = log.join(",");
          };
          x.open("GET", "http://127.0.0.2:1/elsewhere");
          x.send();
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);
    // The refusal is a rejected promise: it settles on the microtask queue, so give the page one turn.
    js.enter(&mut doc, |_| js.poll_fetches());

    assert_eq!(text(&doc, "o"), "error 0 4,end");
}

#[test]
fn abort_stops_the_request_and_ignores_its_result() {
    let (base, _) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var log = [];
          var x = new XMLHttpRequest();
          x.onload = function () { log.push("load"); };
          x.onabort = function () { log.push("abort " + x.status); };
          x.open("GET", "/slow");
          x.send();
          x.abort();
          log.push("state " + x.readyState);
          document.getElementById("o").textContent = log.join(",");
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);
    js.enter(&mut doc, |_| js.poll_fetches());

    // The result of the aborted request landed during `settle` and did nothing.
    assert_eq!(text(&doc, "o"), "abort 0,state 0");
}

#[test]
fn a_synchronous_open_throws() {
    let (doc, errors) = {
        let mut doc = HtmlDocument::from_html(
            r#"<p id="o">waiting</p><script>
              var x = new XMLHttpRequest();
              var name = "none";
              try { x.open("GET", "/x", false); } catch (e) { name = e.name; }
              document.getElementById("o").textContent = name + " " + x.readyState;
            </script>"#,
            DocumentConfig {
                html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        )
        .into_inner();
        let errors = meow_js::run_document_scripts(&mut doc, None);
        (doc, errors)
    };
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(text(&doc, "o"), "InvalidAccessError 0");
}
