//! `window.fetch()` (M6), window-free: the request runs on a thread of its own, the promise settles when
//! the poller the event loop runs collects the result, and the page gets a Response. Loopback only.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

/// Reads one whole request (the head, then `Content-Length` bytes of body) as the bytes that arrived.
/// The read timeout is what ends it, so a request with no body does not wait for more.
fn read_request_bytes(stream: &mut TcpStream) -> Vec<u8> {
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
    raw
}

/// Reads one whole request as text: the tests whose bodies are all text read it this way.
fn read_request(stream: &mut TcpStream) -> String {
    String::from_utf8_lossy(&read_request_bytes(stream)).into_owned()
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

/// Like [`serve`], but hands back each request as the raw bytes that arrived: a multipart body with
/// a `Blob` part in it is not valid UTF-8, so reading it as text would lose the bytes under test.
fn serve_bytes(respond: impl Fn(&[u8]) -> String + Send + 'static) -> (String, Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let request = read_request_bytes(&mut stream);
            let response = respond(&request);
            stream.write_all(response.as_bytes()).ok();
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

/// `navigator.sendBeacon` — "a same-origin POST the document going away cannot abort" — is the
/// fire-and-forget POST an unload hook has only this one way to send. It runs on this same fetch
/// thread, but the page must never see it settle, and a target that is another origin — or a scheme
/// the page cannot fetch — answers false and sends nothing.
#[test]
fn a_beacon_posts_through_the_fetch_thread_and_stays_out_of_the_pages_fetches() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id=o></p><script>
          var ok = navigator.sendBeacon("/beacon", "a=1");
          var away = navigator.sendBeacon("http://other.test/x", "a=1");
          var file = navigator.sendBeacon("file:///tmp/x", "a=1");
          var script = navigator.sendBeacon("javascript:void 0", "a=1");
          document.getElementById("o").textContent = [ok, away, file, script].join(",");
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "true,false,false,false");

    // The request runs on the fetch thread, but its result is the beacon's to drop: the poller must
    // report no settled fetch, so a beacon cannot wake the page as a response it has to handle.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut settled = 0;
    while js.has_pending_fetches() {
        settled += js.enter(&mut doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "the beacon never settled");
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(settled, 0, "the beacon was delivered as a settled fetch");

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
    assert!(request.ends_with("a=1"), "{request}");
    match seen.recv_timeout(Duration::from_millis(300)) {
        Err(_) => {}
        Ok(request) => panic!("a refused beacon reached the server: {request}"),
    }
}

/// A beacon with a `FormData` body sends the URL-encoded pairs the way a form submission would, not
/// the string `[object Object]`.
#[test]
fn a_beacon_form_data_body_is_sent_urlencoded() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id=o></p><script>
          var fd = new FormData();
          fd.append("a", "1");
          fd.append("b", "x y");
          document.getElementById("o").textContent = String(navigator.sendBeacon("/beacon", fd));
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "true");

    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(&mut doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "the beacon never settled");
        thread::sleep(Duration::from_millis(2));
    }
    let request = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the beacon POST");
    let lower = request.to_ascii_lowercase();
    assert!(request.starts_with("POST /beacon "), "{request}");
    assert!(!request.contains("[object Object]"), "{request}");
    assert!(
        lower.contains("\r\ncontent-type: application/x-www-form-urlencoded"),
        "{request}"
    );
    assert!(request.ends_with("\r\n\r\na=1&b=x+y"), "{request}");
}

#[test]
fn fetches_past_the_in_flight_cap_are_rejected() {
    // F4: each in-flight fetch is a thread holding up to 32 MiB; a loop must not start hundreds.
    let (base, _seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var refused = 0;
          for (var i = 0; i < 40; i++) {
            fetch("/x").catch(function (e) { if (String(e).indexOf("too many fetches") >= 0) refused++; });
          }
          Promise.resolve().then(function () {}).then(function () {
            document.getElementById("o").textContent = String(refused);
          });
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "24", "40 fetches, 16 allowed in flight");
    settle(&mut doc, &js);
}

#[test]
fn a_relative_fetch_resolves_against_the_pushed_location() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        &format!(
            r#"<p id=o>waiting</p><script>
              history.pushState(null, '', '/sub/');
              fetch('x')
                .then(function () {{ return fetch('{base}/abs'); }})
                .then(function () {{ history.back(); return fetch('x'); }})
                .then(function () {{ document.getElementById('o').textContent = 'done'; }});
            </script>"#
        ),
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "done");
    let first = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the first GET");
    assert!(
        first.starts_with("GET /sub/x "),
        "a relative fetch after pushState did not use the pushed route: {first}"
    );
    let second = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the absolute GET");
    assert!(
        second.starts_with("GET /abs "),
        "an absolute URL was rewritten: {second}"
    );
    let third = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the GET after back");
    assert!(
        third.starts_with("GET /x "),
        "a relative fetch after history.back() did not use the loaded address: {third}"
    );
    match seen.recv_timeout(Duration::from_millis(300)) {
        Err(_) => {}
        Ok(request) => panic!("an extra request was sent: {request}"),
    }
}

#[test]
fn a_get_response_reaches_the_page() {
    let (base, seen) = serve(|_| ok_json("{\"n\":7}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/data.json").then(function (r) {
            document.getElementById("o").textContent = r.status + " " + r.ok + " " + r.headers.get("Content-Type");
            return r.text();
          }).then(function (t) {
            document.getElementById("o").textContent += " " + t;
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    // Both `.then`s have run by the time the poll returns: the microtasks were drained with the
    // resolution, not on some later turn.
    assert_eq!(text(&doc, "o"), "200 true application/json {\"n\":7}");
    let request = seen.recv().unwrap();
    assert!(request.starts_with("GET /data.json "), "{request}");
    assert!(request.to_ascii_lowercase().contains("host: "), "{request}");
}

/// The Fetch standard's `Response.url` (the final URL) and `redirected`: a fetch wrapper checks them
/// before trusting a body, and a redirect to another page path must show the hop.
#[test]
fn a_response_names_its_final_url_and_whether_it_redirected() {
    let (base, _seen) = serve(|request| {
        if request.starts_with("GET /hop ") {
            "HTTP/1.1 302 Found\r\nLocation: /a\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_owned()
        } else {
            ok_json(r#"{"ok":true}"#)
        }
    });
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          (async function () {
            var out = [];
            try {
              var a = await fetch("/a");
              out.push(String(a.url).endsWith("/a"), String(a.redirected));
              var hop = await fetch("/hop");
              out.push(String(hop.url).endsWith("/a"), String(hop.redirected));
              out.push((await hop.json()).ok);
            } catch (e) { out.push("ERR " + e); }
            document.getElementById("o").textContent = out.join("|");
          })();
        </script>"#,
        &format!("{base}/dir/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true|false|true|true|true");
}

#[test]
fn a_404_is_a_response_that_carries_its_body() {
    let (base, _) = serve(|_| {
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope"
            .to_owned()
    });
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/missing").then(function (r) {
            document.getElementById("o").textContent = r.status + " " + r.ok + "[";
            return r.text();
          }).then(function (t) {
            document.getElementById("o").textContent += t + "]";
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "404 false[nope]");
}

#[test]
fn json_parses_the_body() {
    let (base, _) = serve(|_| ok_json("{\"n\":7}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/data.json").then(function (r) { return r.json(); }).then(function (o) {
            document.getElementById("o").textContent = "n=" + o.n;
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "n=7");
}

/// The boundary a multipart request names in its `Content-Type` header.
fn boundary_of(request: &str) -> String {
    request
        .split_once("boundary=")
        .expect("a multipart boundary")
        .1
        .split("\r\n")
        .next()
        .expect("a boundary value")
        .to_owned()
}

/// The `(name, first line of the body)` pairs a multipart body holds, in order.
fn multipart_parts(body: &str) -> Vec<(String, String)> {
    body.split("Content-Disposition: form-data; name=")
        .skip(1)
        .map(|part| {
            let (name, rest) = part.split_once("\r\n\r\n").expect("a part");
            let value = rest.split("\r\n").next().unwrap_or_default();
            (name.trim_matches('"').to_owned(), value.to_owned())
        })
        .collect()
}

/// A `FormData` body is sent as the multipart a form submission sends, not as the string
/// `[object FormData]` and not urlencoded: each entry is one part and the header names the body's
/// boundary.
#[test]
fn a_form_data_body_is_sent_multipart_not_stringified() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var fd = new FormData();
          fd.append("a", "1");
          fd.append("b", "x y");
          fd.append('evil"\r\nX-Injected: 1', 'line1\nline2');
          fetch("/submit", { method: "post", body: fd }).then(function (r) {
            document.getElementById("o").textContent = "status " + r.status;
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "status 200");
    let request = seen.recv().unwrap();
    let lower = request.to_ascii_lowercase();
    assert!(!request.contains("[object FormData]"), "{request}");
    assert!(
        lower.contains("\r\ncontent-type: multipart/form-data; boundary="),
        "{request}"
    );
    let boundary = boundary_of(&request);
    let body = request.split_once("\r\n\r\n").expect("a body").1;
    assert!(body.starts_with(&format!("--{boundary}\r\n")), "{request}");
    let parts = multipart_parts(body);
    assert_eq!(parts.len(), 3, "each entry is one part: {request}");
    assert_eq!(parts[0], ("a".to_string(), "1".to_string()));
    assert_eq!(
        parts[1],
        ("b".to_string(), "x y".to_string()),
        "a space was urlencoded: {request}"
    );
    // The page-controlled name keeps its quote and line breaks out of the header: quote -> %22,
    // each CR/LF -> one space. The value's lone LF becomes CRLF, as a submitted entry's does.
    assert_eq!(
        parts[2].0, "evil%22  X-Injected: 1",
        "a hostile field name broke the part framing: {request}"
    );
    assert!(
        body.ends_with(&format!("line1\r\nline2\r\n--{boundary}--\r\n")),
        "{request}"
    );
}

/// A `File` entry is one binary multipart part: the File's name in `filename`, its type in the
/// part's `Content-Type`, and its bytes as they are, while a string entry beside it stays one text
/// part. `get`, `getAll` and `entries` hand the File back, not its string form.
#[test]
fn a_form_data_file_is_sent_as_a_binary_part_with_its_name_and_bytes() {
    let (base, seen) = serve_bytes(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><p id="s">waiting</p><script>
          var fd = new FormData();
          var bytes = new Uint8Array(256);
          for (var i = 0; i < 256; i++) bytes[i] = i;
          var file = new File([bytes], "x.bin", { type: "application/octet-stream" });
          fd.append("f", file);
          fd.append("note", "line1\nline2");
          var got = fd.get("f");
          var entry = fd.entries().next().value;
          document.getElementById("o").textContent = [
            got === file, got instanceof File, got.name, fd.getAll("f")[0] === file,
            entry[0] === "f" && entry[1] === file, fd.has("f"), fd.has("missing"),
          ].join(",");
          fetch("/submit", { method: "post", body: fd }).then(function (r) {
            document.getElementById("s").textContent = "status " + r.status;
          }).catch(function (e) { document.getElementById("s").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "true,true,x.bin,true,true,true,false");
    assert_eq!(text(&doc, "s"), "status 200");
    let request = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the POST");
    let split = request
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a head and a body");
    let head = String::from_utf8_lossy(&request[..split]).into_owned();
    assert!(
        head.to_ascii_lowercase()
            .contains("\r\ncontent-type: multipart/form-data; boundary="),
        "{head}"
    );
    let boundary = boundary_of(&head);
    let body = &request[split + 4..];
    let file_head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"f\"; filename=\"x.bin\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    );
    assert!(
        body.starts_with(file_head.as_bytes()),
        "the File part's head, got {:?}",
        String::from_utf8_lossy(&body[..body.len().min(file_head.len() + 32)])
    );
    let rest = &body[file_head.len()..];
    let bytes: Vec<u8> = (0u8..=255).collect();
    assert!(
        rest.starts_with(&bytes),
        "the File's 256 bytes did not arrive intact"
    );
    let tail = format!(
        "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\n\
         line1\r\nline2\r\n--{boundary}--\r\n"
    );
    assert_eq!(
        &rest[bytes.len()..],
        tail.as_bytes(),
        "the string entry is its own text part and the closing boundary ends the body"
    );
}

/// A page's own File name and Blob type cannot break the part framing: the filename gets the field
/// name's escaping, and a type with a line break is no type at all — at construction (a Blob's type
/// is printable ASCII only) and again when the part is written, since a script can overwrite the
/// blob's own `_type` — so the part says `application/octet-stream`. A plain Blob has no name, so
/// its part says `blob`.
#[test]
fn a_file_name_and_blob_type_cannot_break_the_multipart_framing() {
    let (base, seen) = serve_bytes(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var fd = new FormData();
          var typed = new File([new Uint8Array([1, 65, 10, 66])], 'a"\r\nX-Injected: 1', {
            type: "text/plain\r\nX-Injected: 1",
          });
          var plain = new Blob([new Uint8Array([0, 255])]);
          var tampered = new File([new Uint8Array([9])], "t.txt", { type: "text/plain" });
          tampered._type = "text/plain\r\nX-Injected: 1";
          fd.append("f", typed);
          fd.append("p", plain);
          fd.append("t", tampered);
          document.getElementById("o").textContent = [
            typed.type === "", plain.type === "", plain.name === undefined,
          ].join(",");
          fetch("/submit", { method: "post", body: fd }).then(function (r) {
            document.getElementById("o").textContent += "|status " + r.status;
          }).catch(function (e) { document.getElementById("o").textContent += "|ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "true,true,true|status 200");
    let request = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the POST");
    let split = request
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a head and a body");
    let head = String::from_utf8_lossy(&request[..split]).into_owned();
    let boundary = boundary_of(&head);
    let body = &request[split + 4..];
    let mut expected = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"f\"; filename=\"a%22  X-Injected: 1\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    expected.extend_from_slice(&[1, 65, 10, 66]);
    expected.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"p\"; filename=\"blob\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    expected.extend_from_slice(&[0, 255]);
    expected.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"t\"; filename=\"t.txt\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    expected.extend_from_slice(&[9]);
    expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    assert_eq!(
        body,
        expected.as_slice(),
        "a page-controlled name or type broke the part framing: {:?}",
        String::from_utf8_lossy(body)
    );
}

/// The page's own Content-Type wins over the multipart one; the body is still the multipart encoding
/// of the FormData, because the encoding is fetch's and only its name is the page's.
#[test]
fn a_page_supplied_content_type_wins_over_the_multipart_one() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var fd = new FormData();
          fd.append("a", "1");
          fetch("/submit", { method: "post", headers: { "Content-Type": "text/plain" }, body: fd })
            .then(function (r) { document.getElementById("o").textContent = "status " + r.status; })
            .catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "status 200");
    let request = seen.recv().unwrap();
    let lower = request.to_ascii_lowercase();
    assert!(
        lower.contains("\r\ncontent-type: text/plain\r\n"),
        "the page's content type was rewritten: {request}"
    );
    assert!(
        request.contains("Content-Disposition: form-data"),
        "the body is not the multipart encoding: {request}"
    );
}

/// An empty FormData is one closing boundary and nothing else.
#[test]
fn an_empty_form_data_sends_only_the_closing_boundary() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/submit", { method: "post", body: new FormData() }).then(function (r) {
            document.getElementById("o").textContent = "status " + r.status;
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "status 200");
    let request = seen.recv().unwrap();
    let boundary = boundary_of(&request);
    let body = request.split_once("\r\n\r\n").expect("a body").1;
    assert_eq!(body, format!("--{boundary}--\r\n"), "{request}");
}

#[test]
fn a_post_sends_its_method_headers_and_body() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/submit", {
            method: "post",
            headers: { "X-Test": "1", "Content-Type": "application/json" },
            body: "{\"a\":1}",
          }).then(function (r) {
            document.getElementById("o").textContent = "status " + r.status;
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "status 200");
    let request = seen.recv().unwrap();
    let lower = request.to_ascii_lowercase();
    assert!(request.starts_with("POST /submit "), "{request}");
    assert!(lower.contains("\r\nx-test: 1"), "{request}");
    assert!(
        lower.contains("\r\ncontent-type: application/json"),
        "{request}"
    );
    assert!(lower.contains("\r\ncontent-length: 7"), "{request}");
    assert!(request.ends_with("\r\n\r\n{\"a\":1}"), "{request}");
}

#[test]
fn a_cross_origin_fetch_rejects_with_a_type_error() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("http://localhost:1/x").then(function () {
            document.getElementById("o").textContent = "RESOLVED";
          }, function (e) {
            document.getElementById("o").textContent = (e instanceof TypeError ? "TypeError: " : "other: ") + e.message;
          });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "TypeError: Failed to fetch");
    assert!(seen.try_recv().is_err(), "nothing was sent");
}

#[test]
fn forbidden_request_headers_are_dropped_and_the_rest_sent() {
    // Full review, meow-net low 3: the browser owns framing, the target host, cookies and the origin, so the
    // Fetch standard's forbidden names never leave the page; the request still goes out without them.
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/h", { headers: {
            "Host": "evil.test", "content-LENGTH": "5", "Transfer-Encoding": "chunked",
            "Cookie": "sid=stolen", "Origin": "http://evil.test", "Referer": "http://evil.test/r",
            "Connection": "upgrade", "Sec-Meow": "1", "Proxy-Meow": "1",
            "X-HTTP-Method-Override": "GET, trace", "X-Method-Override": "PUT", "X-Ok": "1",
          } }).then(function (r) {
            document.getElementById("o").textContent = "status " + r.status;
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "status 200");
    let lower = seen.recv().unwrap().to_ascii_lowercase();
    for gone in [
        "evil.test",
        "content-length",
        "transfer-encoding",
        "cookie",
        "connection: upgrade",
        "sec-meow",
        "proxy-meow",
        "x-http-method-override",
    ] {
        assert!(!lower.contains(gone), "{gone} was sent: {lower}");
    }
    assert!(lower.contains("\r\nx-ok: 1"), "{lower}");
    assert!(lower.contains("\r\nx-method-override: put"), "{lower}");
}

#[test]
fn a_refused_request_rejects_and_sends_nothing() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var out = [];
          function note(e) { out.push((e instanceof TypeError ? "" : "not a TypeError: ") + e.message); }
          Promise.all([
            fetch("/x", { method: "PUT" }).catch(note),
            fetch("/x", { body: "nope" }).catch(note),
            fetch("/x", { headers: { "X-Bad": "a\r\nX-Injected: 1" } }).catch(note),
          ]).then(function () { document.getElementById("o").textContent = out.join(" | "); });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(
        text(&doc, "o"),
        "fetch method PUT is not supported yet | a GET fetch cannot carry a body | invalid header X-Bad"
    );
    assert!(seen.try_recv().is_err(), "nothing was sent");
}

/// A `Response` a page builds takes the spec shape `(body, init)`: status and headers from `init`,
/// the body readable once, and its clone with its own headers.
#[test]
fn a_response_built_by_script_has_the_spec_shape_and_keeps_its_body() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var r = new Response("x", { status: 201, headers: { "X-A": "1" } });
          var copy = r.clone();
          var plain = new Response();
          copy.headers.set("x-a", "2");
          r.text().then(function (t) {
            return plain.text().then(function (empty) {
              document.getElementById("o").textContent = [
                r.status, r.ok, r.headers instanceof Headers, r.headers.get("x-a"),
                copy.status, copy.headers.get("x-a"), t, plain.status,
                plain.headers instanceof Headers, empty === ""].join("|");
            });
          });
        </script>"#,
        "http://example.test/page.html",
    );

    settle(&mut doc, &js);

    assert_eq!(
        text(&doc, "o"),
        "201|true|true|1|201|2|x|200|true|true",
        "a script-built Response takes (body, init), keeps its body and gives its clone its own headers"
    );
}

/// `Response.clone()` and `bodyUsed`: a wrapper clones a response before parsing and reads the copy, so
/// the original stays readable too. The clone takes the body string and headers, sends no second
/// request, and throws a `TypeError` once the body it would copy has been used.
#[test]
fn a_response_clones_before_its_body_is_used() {
    let (base, seen) = serve(|_| ok_json("{\"n\":7}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/data.json").then(function (r) {
            var copy = r.clone();
            var out = [String(r.bodyUsed), String(copy.bodyUsed), String(copy.url === r.url),
                       String(copy.redirected === r.redirected), String(copy.status === r.status)];
            return Promise.all([r.text(), copy.text()]).then(function (b) {
              out.push(String(b[0] === b[1]), String(r.bodyUsed), String(copy.bodyUsed),
                       String(copy.headers.get("Content-Type") === r.headers.get("Content-Type")));
              var threw = "no error";
              try { r.clone(); } catch (e) { threw = e instanceof TypeError ? "TypeError" : String(e); }
              var late = "no error";
              try { copy.clone(); } catch (e) { late = e instanceof TypeError ? "TypeError" : String(e); }
              out.push(threw, late);
              document.getElementById("o").textContent = out.join("|");
            });
          }).catch(function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );

    settle(&mut doc, &js);

    assert_eq!(
        text(&doc, "o"),
        "false|false|true|true|true|true|true|true|true|TypeError|TypeError",
        "both bodies read the same text, then either one is spent and its clone throws"
    );
    let request = seen.recv().unwrap();
    assert!(request.starts_with("GET /data.json "), "{request}");
    assert!(
        seen.try_recv().is_err(),
        "a clone sent a request of its own"
    );
}

/// `Response.formData()` reads an `application/x-www-form-urlencoded` body with the pair splitting and
/// decoding the URL parser uses.
#[test]
fn a_response_form_data_parses_urlencoded_pairs() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          new Response("a=1&b=two+words", { headers: { "content-type": "application/x-www-form-urlencoded" } })
            .formData().then(function (fd) {
              document.getElementById("o").textContent = [
                fd instanceof FormData, fd.get("a"), fd.get("b"), fd.get("missing") === null].join("|");
            });
        </script>"#,
        "http://example.test/page.html",
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "true|1|two words|true");
}

/// `Response.formData()` reads a `multipart/form-data` body: text parts named by `Content-Disposition`
/// with quoted or unquoted parameters, CRLF-normalised line breaks, a `filename=` part kept as a string,
/// other part headers ignored and the epilogue after the closing boundary dropped.
#[test]
fn a_response_form_data_parses_multipart_text_parts() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var body = "--B\r\nContent-Disposition: form-data; name=\"first\"\r\nContent-Type: text/plain\r\n\r\none\r\n" +
            "--B\r\nContent-Disposition: form-data; name=second\r\n\r\ntwo\nlines\r\n" +
            "--B\r\nContent-Disposition: form-data; name=\"file\"; filename=\"notes.txt\"\r\n\r\nhello\r\n" +
            "--B--\r\nepilogue\r\n";
          new Response(body, { headers: { "content-type": "multipart/form-data; boundary=\"B\"" } })
            .formData().then(function (fd) {
              document.getElementById("o").textContent = [
                fd instanceof FormData, fd.get("first"), fd.get("second").split("\r\n").length,
                fd.get("second").indexOf("\r\n") >= 0, fd.get("file"), fd.has("epilogue")].join("|");
            });
        </script>"#,
        "http://example.test/page.html",
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "true|one|2|true|hello|false");
}

/// `formData()` consumes the body once: a second call rejects with a TypeError.
#[test]
fn a_second_form_data_call_rejects_after_the_body_is_used() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var r = new Response("a=1", { headers: { "content-type": "application/x-www-form-urlencoded" } });
          r.formData().then(function (fd) {
            var used = r.bodyUsed;
            return r.formData().then(
              function () { return "resolved"; },
              function (e) {
                return [used, e instanceof TypeError ? "TypeError" : String(e), fd.get("a"), r.bodyUsed].join("|");
              });
          }).then(function (line) { document.getElementById("o").textContent = line; });
        </script>"#,
        "http://example.test/page.html",
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "true|TypeError|1|true");
}

/// An unsupported or malformed Content-Type (`text/html`, a multipart header without a boundary, a
/// multipart body without its closing boundary) rejects `formData()` with a TypeError.
#[test]
fn a_response_form_data_refuses_an_unsupported_or_malformed_content_type() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          function check(what, p) {
            return p.then(function () { return what + "=resolved"; },
                          function (e) { return what + "=" + (e instanceof TypeError ? "TypeError" : String(e)); });
          }
          Promise.all([
            check("html", new Response("<p>x</p>", { headers: { "content-type": "text/html" } }).formData()),
            check("no-boundary", new Response("--x", { headers: { "content-type": "multipart/form-data" } }).formData()),
            check("truncated", new Response("--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1",
              { headers: { "content-type": "multipart/form-data; boundary=b" } }).formData()),
          ]).then(function (rows) { document.getElementById("o").textContent = rows.join(","); });
        </script>"#,
        "http://example.test/page.html",
    );

    settle(&mut doc, &js);

    assert_eq!(
        text(&doc, "o"),
        "html=TypeError,no-boundary=TypeError,truncated=TypeError"
    );
}

/// A Response whose body was already used (`text()`) rejects `formData()` with a TypeError.
#[test]
fn a_response_form_data_rejects_an_already_used_body() {
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var r = new Response("a=1", { headers: { "content-type": "application/x-www-form-urlencoded" } });
          r.text().then(function (t) {
            return r.formData().then(
              function () { return "resolved|" + t; },
              function (e) { return [t, e instanceof TypeError ? "TypeError" : String(e), r.bodyUsed].join("|"); });
          }).then(function (line) { document.getElementById("o").textContent = line; });
        </script>"#,
        "http://example.test/page.html",
    );

    settle(&mut doc, &js);

    assert_eq!(text(&doc, "o"), "a=1|TypeError|true");
}

/// A fetch refused for the in-flight cap is refused before its body is touched: a page that fills
/// the cap and then posts binary bodies in a loop has none of them unpacked.
#[test]
fn a_fetch_refused_for_the_cap_unpacks_no_body() {
    let (base, _seen) = serve(|_| ok_json("{}"));
    let before = meow_js::unpacked_fetch_bodies();
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var refused = 0;
          for (var i = 0; i < 16; i++) fetch("/x");
          for (var i = 0; i < 10; i++) {
            var form = new FormData();
            form.append("f", new Blob([new Uint8Array([0, 200, 255])]), "b.bin");
            fetch("/post", { method: "POST", body: form })
              .catch(function (e) { if (String(e).indexOf("too many fetches") >= 0) refused++; });
          }
          Promise.resolve().then(function () {}).then(function () {
            document.getElementById("o").textContent = String(refused);
          });
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(
        text(&doc, "o"),
        "10",
        "the ten posts past the cap were refused"
    );
    assert_eq!(
        meow_js::unpacked_fetch_bodies() - before,
        0,
        "a refused fetch unpacked its body"
    );
    settle(&mut doc, &js);
}

/// Runs `script`, which sets `#o`, and returns `#o` once its promises have settled.
fn form_data_case(script: &str) -> String {
    let (mut doc, js) = page(
        &format!("<p id=\"o\">waiting</p><script>{script}</script>"),
        "http://example.test/page.html",
    );
    settle(&mut doc, &js);
    text(&doc, "o")
}

/// A multipart value may contain `--` and the boundary's own letters: only `CRLF--boundary` ends a
/// part, so `x--By` under boundary `B` stays `x--By`.
#[test]
fn a_multipart_value_holding_dashes_and_the_boundary_letters_survives() {
    let got = form_data_case(
        r#"var body = "--B\r\nContent-Disposition: form-data; name=\"v\"\r\n\r\nx--By\r\n--B--\r\n";
          new Response(body, { headers: { "content-type": "multipart/form-data; boundary=B" } })
            .formData().then(function (fd) { document.getElementById("o").textContent = fd.get("v"); },
                             function (e) { document.getElementById("o").textContent = "ERR " + e; });"#,
    );
    assert_eq!(got, "x--By");
}

/// A urlencoded body is not a query: a leading `?` is part of the first key.
#[test]
fn a_urlencoded_body_keeps_a_leading_question_mark() {
    let got = form_data_case(
        r#"new Response("?a=1&b=2", { headers: { "content-type": "application/x-www-form-urlencoded" } })
            .formData().then(function (fd) {
              document.getElementById("o").textContent = [fd.get("?a"), fd.get("a"), fd.get("b")].join("|");
            });"#,
    );
    assert_eq!(got, "1||2");
}

/// A pair with a bad percent escape still turns `+` into a space and decodes the escapes that are
/// valid, as a browser's form decoding does; only the broken escape stays as written.
#[test]
fn a_pair_with_a_bad_escape_still_decodes_the_rest() {
    let got = form_data_case(
        r#"new Response("k=a+b%20c%zz%41", { headers: { "content-type": "application/x-www-form-urlencoded" } })
            .formData().then(function (fd) { document.getElementById("o").textContent = fd.get("k"); });"#,
    );
    assert_eq!(got, "a b c%zzA");
}

/// Spaces and tabs may follow a boundary line before its CRLF (RFC 2046 transport padding).
#[test]
fn a_boundary_line_may_carry_trailing_whitespace() {
    let got = form_data_case(
        r#"var body = "--B \t\r\nContent-Disposition: form-data; name=\"v\"\r\n\r\nok\r\n--B--  \r\n";
          new Response(body, { headers: { "content-type": "multipart/form-data; boundary=B" } })
            .formData().then(function (fd) { document.getElementById("o").textContent = fd.get("v"); },
                             function (e) { document.getElementById("o").textContent = "ERR " + e; });"#,
    );
    assert_eq!(got, "ok");
}

/// A page that replaces `window.FormData` still gets the browser's FormData from `formData()`.
#[test]
fn form_data_answers_with_the_browsers_class_after_the_page_replaces_it() {
    let got = form_data_case(
        r#"var Real = FormData;
          window.FormData = function Fake() { this.fake = true; };
          new Response("a=1", { headers: { "content-type": "application/x-www-form-urlencoded" } })
            .formData().then(function (fd) {
              document.getElementById("o").textContent = [fd instanceof Real, fd.fake === undefined, fd.get("a")].join("|");
            }, function (e) { document.getElementById("o").textContent = "ERR " + e; });"#,
    );
    assert_eq!(got, "true|true|1");
}

/// `fetch(new Request(...))`: the Request carries the URL (resolved against the page), the method,
/// the headers and the body, and the request on the wire is the one it describes.
#[test]
fn fetch_sends_the_request_a_request_object_describes() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var r = new Request("save", { method: "post", headers: { "X-Kind": "cat" }, body: "name=meow" });
          document.getElementById("o").textContent = r.method + " " + (r.url === location.href.replace("page.html", "save")) + " " + r.headers.get("x-kind");
          fetch(r).then(function (res) { document.getElementById("o").textContent += " " + res.status; },
                        function (e) { document.getElementById("o").textContent += " ERR " + e; });
        </script>"#,
        &format!("{base}/dir/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "POST true cat 200");
    let request = seen.recv().unwrap();
    assert!(request.starts_with("POST /dir/save "), "{request}");
    assert!(
        request.to_ascii_lowercase().contains("x-kind: cat"),
        "{request}"
    );
    assert!(request.ends_with("name=meow"), "{request}");
}

/// A Request made from another one copies it, and the second argument overrides what it names.
#[test]
fn a_request_made_from_another_copies_it_with_the_overrides() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var a = new Request("/a", { method: "PUT", headers: { "X-One": "1" }, body: "first" });
          var b = new Request(a, { method: "POST", body: "second" });
          var c = new Request(new URL("/c", location.href));
          document.getElementById("o").textContent = [b.url === a.url, b.method, b.headers.get("x-one"), c.method, c.url.endsWith("/c")].join(" ");
          fetch(b, { headers: { "X-Two": "2" } }).then(function (res) { document.getElementById("o").textContent += " " + res.status; });
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true POST 1 GET true 200");
    let request = seen.recv().unwrap();
    assert!(request.starts_with("POST /a "), "{request}");
    let lower = request.to_ascii_lowercase();
    assert!(
        lower.contains("x-two: 2"),
        "fetch's own init overrides the headers: {request}"
    );
    assert!(!lower.contains("x-one"), "{request}");
    assert!(request.ends_with("second"), "{request}");
}

/// A GET or HEAD Request with a body is a TypeError, as in a browser.
#[test]
fn a_get_or_head_request_with_a_body_is_a_type_error() {
    let (doc, _js) = page(
        r#"<p id="o"></p><script>
          var out = [];
          ["GET", "HEAD"].forEach(function (m) {
            try { new Request("/x", { method: m, body: "no" }); out.push(m + " made"); }
            catch (e) { out.push(m + " " + (e instanceof TypeError)); }
          });
          try { new Request("/x", { method: "POST", body: "yes" }); out.push("POST made"); }
          catch (e) { out.push("POST threw"); }
          document.getElementById("o").textContent = out.join(",");
        </script>"#,
        "http://127.0.0.1:1/page.html",
    );
    assert_eq!(text(&doc, "o"), "GET true,HEAD true,POST made");
}

/// `clone()` copies a Request whose body is unread, and throws once the body has been used.
#[test]
fn a_request_clones_until_its_body_is_used() {
    let (mut doc, js) = page(
        r#"<p id="o"></p><script>
          var r = new Request("/x", { method: "POST", body: "hello", headers: { "X-A": "1" } });
          var c = r.clone();
          var out = [c.method, c.headers.get("x-a"), c.url === r.url, r.bodyUsed];
          r.text().then(function (t) {
            out.push(t, r.bodyUsed);
            try { r.clone(); out.push("cloned"); } catch (e) { out.push(e instanceof TypeError); }
            return c.text();
          }).then(function (t) {
            out.push(t);
            document.getElementById("o").textContent = out.join(",");
          });
        </script>"#,
        "http://127.0.0.1:1/page.html",
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "POST,1,true,false,hello,true,true,hello");
}

/// A Request's `url`, `method`, `headers` and `signal` (and its `credentials`, `mode` and `redirect`)
/// are read-only, as in a browser: a sloppy-mode assignment changes nothing and a strict one throws.
#[test]
fn a_requests_fields_are_read_only() {
    let (doc, _js) = page(
        r#"<p id="o"></p><script>
          var r = new Request("/x", { method: "POST", headers: { "X-A": "1" }, mode: "same-origin" });
          var h = r.headers;
          r.url = "http://elsewhere.test/"; r.method = "DELETE"; r.headers = null; r.signal = 1; r.mode = "cors";
          var out = [r.url.endsWith("/x"), r.method, r.headers === h, String(r.signal), r.mode];
          (function () {
            "use strict";
            try { r.method = "PUT"; out.push("assigned"); } catch (e) { out.push(e instanceof TypeError); }
          })();
          document.getElementById("o").textContent = out.join(",");
        </script>"#,
        "http://127.0.0.1:1/page.html",
    );
    assert_eq!(text(&doc, "o"), "true,POST,true,null,same-origin,true");
}

/// `fetch(request)` keeps the Request's `mode`: a `same-origin` Request for another origin is refused
/// before anything is sent, and `init.mode` overrides it.
#[test]
fn fetch_keeps_a_requests_mode_and_init_overrides_it() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let port = base.rsplit(':').next().unwrap().to_string();
    let (mut doc, js) = page(
        &format!(
            r#"<p id="o">waiting</p><p id="p">waiting</p><script>
          var r = new Request("http://localhost:{port}/x", {{ mode: "same-origin" }});
          fetch(r).then(function () {{ document.getElementById("o").textContent = "RESOLVED"; }},
                        function (e) {{ document.getElementById("o").textContent = (e instanceof TypeError) + " " + e.message; }});
          var s = new Request("http://localhost:{port}/y", {{ mode: "same-origin" }});
          fetch(s, {{ mode: "cors" }}).then(function () {{ document.getElementById("p").textContent = "sent"; }},
                        function (e) {{ document.getElementById("p").textContent = "sent " + e.message; }});
        </script>"#
        ),
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(
        text(&doc, "o"),
        "true fetch refused: the request's mode is same-origin"
    );
    assert!(
        !text(&doc, "p").contains("same-origin"),
        "init.mode overrides the Request's: {}",
        text(&doc, "p")
    );
    let first = seen.recv().unwrap();
    assert!(
        first.starts_with("GET /y "),
        "only the overridden one went out: {first}"
    );
    assert!(seen.try_recv().is_err());
}

/// `fetch(request)` keeps the Request's `redirect`: with `error` a redirected response rejects, and
/// `init.redirect` overrides it.
#[test]
fn fetch_keeps_a_requests_redirect_and_init_overrides_it() {
    let (base, _seen) = serve(|req| {
        if req.starts_with("GET /a ") {
            "HTTP/1.1 302 Found\r\nLocation: /b\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string()
        } else {
            ok_json("{}")
        }
    });
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><p id="p">waiting</p><script>
          var r = new Request("/a", { redirect: "error" });
          fetch(r).then(function (res) { document.getElementById("o").textContent = "RESOLVED " + res.status; },
                        function (e) { document.getElementById("o").textContent = (e instanceof TypeError) + " " + e.message; });
          fetch(new Request("/a", { redirect: "error" }), { redirect: "follow" }).then(
            function (res) { document.getElementById("p").textContent = res.status + " " + res.redirected; },
            function (e) { document.getElementById("p").textContent = "ERR " + e.message; });
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(
        text(&doc, "o"),
        "true fetch refused: the response was redirected and the request's redirect is error"
    );
    assert_eq!(text(&doc, "p"), "200 true");
}

/// `credentials: "omit"`, on `fetch()` or on a Request, sends none of the site's cookies and keeps
/// none the response sets; the default (`same-origin`) still sends them. The cookies are scoped to
/// `/omit-case` so the other tests on 127.0.0.1 (cookies do not tell ports apart) never see them.
#[test]
fn credentials_omit_sends_no_cookie_and_keeps_none() {
    let (base, seen) = serve(|req| {
        let set = if req.starts_with("GET /omit-case/set ") {
            "Set-Cookie: omit_a=1; Path=/omit-case\r\n"
        } else if req.starts_with("GET /omit-case/omit-set ") {
            "Set-Cookie: omit_b=2; Path=/omit-case\r\n"
        } else {
            ""
        };
        format!(
            "HTTP/1.1 200 OK\r\n{set}Content-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
        )
    });
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/omit-case/set")
            .then(function () { return fetch("/omit-case/omit", { credentials: "omit" }); })
            .then(function () { return fetch("/omit-case/omit-set", { credentials: "omit" }); })
            .then(function () { return fetch(new Request("/omit-case/request-omit", { credentials: "omit" })); })
            .then(function () { return fetch(new Request("/omit-case/request-override", { credentials: "omit" }), { credentials: "same-origin" }); })
            .then(function () { return fetch("/omit-case/after"); })
            .then(function () { document.getElementById("o").textContent = "done"; },
                  function (e) { document.getElementById("o").textContent = "ERR " + e; });
        </script>"#,
        &format!("{base}/omit-case/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "done");
    let requests: Vec<String> = seen.try_iter().collect();
    let cookie_of = |path: &str| -> String {
        let request = requests
            .iter()
            .find(|r| r.starts_with(&format!("GET {path} ")))
            .unwrap_or_else(|| panic!("{path} was not requested: {requests:?}"));
        request
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("cookie:"))
            .unwrap_or("")
            .to_owned()
    };
    assert!(
        !cookie_of("/omit-case/omit").contains("omit_a"),
        "omit sent the cookie"
    );
    assert!(
        !cookie_of("/omit-case/request-omit").contains("omit_a"),
        "a Request's omit sent the cookie"
    );
    assert!(
        cookie_of("/omit-case/request-override").contains("omit_a=1"),
        "init's credentials did not override the Request's"
    );
    let after = cookie_of("/omit-case/after");
    assert!(
        after.contains("omit_a=1"),
        "the default sent no cookie: {after}"
    );
    assert!(
        !after.contains("omit_b"),
        "a cookie set on an omit response was kept: {after}"
    );
}

/// A Request with a FormData body reads as the multipart `fetch()` sends, under the boundary its own
/// content type names, and `fetch(request)` sends that same body and type.
#[test]
fn a_requests_form_data_body_reads_as_the_multipart_fetch_sends() {
    let (base, seen) = serve(|_| ok_json("{}"));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><p id="t"></p><p id="c"></p><script>
          var fd = new FormData();
          fd.append("a", "1");
          fd.append("b", "x y");
          var r = new Request("/up", { method: "POST", body: fd });
          var ct = r.headers.get("content-type") || "";
          var boundary = ct.split("boundary=")[1];
          document.getElementById("c").textContent = ct;
          Promise.all([r.clone().text(), r.clone().arrayBuffer()]).then(function (got) {
            var t = got[0];
            document.getElementById("t").textContent = t;
            document.getElementById("o").textContent = [
              ct.indexOf("multipart/form-data; boundary=") === 0,
              t.indexOf("--" + boundary + "\r\n") === 0,
              t.indexOf('name="a"\r\n\r\n1\r\n') > 0,
              t.endsWith("--" + boundary + "--\r\n"),
              got[1].byteLength === new TextEncoder().encode(t).length,
            ].join(",");
            return fetch(r);
          }).then(function (res) { document.getElementById("o").textContent += " " + res.status; },
                  function (e) { document.getElementById("o").textContent += " ERR " + e; });
        </script>"#,
        &format!("{base}/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "true,true,true,true,true 200");
    let request = seen.recv().unwrap();
    let content_type = text(&doc, "c");
    assert!(
        request.to_ascii_lowercase().contains(&format!(
            "content-type: {}",
            content_type.to_ascii_lowercase()
        )),
        "fetch sent another content type than the Request's {content_type}: {request}"
    );
    let body = text(&doc, "t")
        .replace('\n', "\r\n")
        .replace("\r\r\n", "\r\n");
    assert!(
        request.ends_with(&body),
        "fetch sent another body than the Request read: {request}"
    );
}
