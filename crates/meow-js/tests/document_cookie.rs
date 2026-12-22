//! `document.cookie` reads and writes the browser's real cookie jar, through the provider the shell
//! installs: the document's own http(s) cookies as `a=1; b=2`, never an `HttpOnly` one, and a write
//! filed under the same rules a `Set-Cookie` header goes through. An opaque document reads `""` and its
//! writes go nowhere. Loopback only; each test names its own cookies and path, so the tests in this
//! file (one process, one jar) never see each other's.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{CookieProvider, Js, start};

/// Reads one request head; none of these requests has a body.
fn read_request(stream: &mut TcpStream) -> String {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut raw = Vec::new();
    let mut buf = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

/// Answers every request on `host` with `respond(request)` and hands back each request it read.
fn serve(
    host: &str,
    respond: impl Fn(&str) -> String + Send + 'static,
) -> (String, Receiver<String>) {
    let listener = TcpListener::bind((host, 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let request = read_request(&mut stream);
            let response = respond(&request);
            // Hand the request over before the answer goes out: the fetch that sees the answer has
            // finished, so the caller can read the recorded request without racing this thread.
            tx.send(request).ok();
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, rx)
}

/// A 200 with a short body and whatever `Set-Cookie` lines `set` holds.
fn ok_with(set: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\n{set}Content-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
    )
}

/// Install the jar provider the shell installs, on this test's thread.
fn use_real_jar() {
    meow_js::set_cookie_provider(Some(CookieProvider {
        read: meow_net::document_cookie,
        write: meow_net::set_document_cookie,
    }));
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

/// Poll until the page has no fetch in flight. Panics rather than hang.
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

/// The `Cookie` header of the request for `path`, or `""` when it sent none.
fn cookie_header(requests: &[String], path: &str) -> String {
    let request = requests
        .iter()
        .find(|r| r.starts_with(&format!("GET {path} ")))
        .unwrap_or_else(|| panic!("{path} was not requested: {requests:?}"));
    request
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("cookie:"))
        .map(|line| line["cookie:".len()..].trim().to_owned())
        .unwrap_or_default()
}

/// A page's own write goes into the jar: `document.cookie` reads it back, and the page's next request
/// carries it. A `Max-Age=0` write removes it again.
#[test]
fn a_page_write_is_read_back_and_sent_on_its_next_fetch() {
    use_real_jar();
    let (base, seen) = serve("127.0.0.1", |_| ok_with(""));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><p id="gone">waiting</p><script>
          document.cookie = "dc_write=1; Path=/dc-write";
          document.cookie = "dc_other=two; Path=/dc-write";
          document.getElementById("o").textContent = document.cookie;
          fetch("/dc-write/next")
            .then(function () {
              document.cookie = "dc_other=; Path=/dc-write; Max-Age=0";
              document.getElementById("gone").textContent = document.cookie;
              return fetch("/dc-write/after");
            });
        </script>"#,
        &format!("{base}/dc-write/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "dc_write=1; dc_other=two");
    assert_eq!(text(&doc, "gone"), "dc_write=1");
    let requests: Vec<String> = seen.try_iter().collect();
    let next = cookie_header(&requests, "/dc-write/next");
    assert!(
        next.contains("dc_write=1"),
        "the write was not sent: {next}"
    );
    assert!(
        next.contains("dc_other=two"),
        "the second write was not sent: {next}"
    );
    let after = cookie_header(&requests, "/dc-write/after");
    assert!(
        !after.contains("dc_other"),
        "the Max-Age=0 write did not remove it: {after}"
    );
}

/// A server's `HttpOnly` cookie is sent with the page's requests but never shown to its scripts, and a
/// script can neither overwrite it nor set an `HttpOnly` cookie of its own.
#[test]
fn an_http_only_cookie_is_hidden_from_the_page_and_cannot_be_replaced() {
    use_real_jar();
    let (base, seen) = serve("127.0.0.1", |req| {
        if req.starts_with("GET /dc-http/login ") {
            ok_with(
                "Set-Cookie: dc_session=secret; Path=/dc-http; HttpOnly\r\n\
                 Set-Cookie: dc_visible=yes; Path=/dc-http\r\n",
            )
        } else {
            ok_with("")
        }
    });
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          fetch("/dc-http/login").then(function () {
            var seen = document.cookie;
            document.cookie = "dc_session=forged; Path=/dc-http";
            document.cookie = "dc_mine=1; Path=/dc-http; HttpOnly";
            document.getElementById("o").textContent = seen + " | " + document.cookie;
            return fetch("/dc-http/next");
          });
        </script>"#,
        &format!("{base}/dc-http/page.html"),
    );
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "dc_visible=yes | dc_visible=yes");
    let requests: Vec<String> = seen.try_iter().collect();
    let next = cookie_header(&requests, "/dc-http/next");
    assert!(
        next.contains("dc_session=secret"),
        "the HttpOnly cookie was replaced or lost: {next}"
    );
    assert!(
        !next.contains("forged"),
        "the page overwrote the HttpOnly cookie: {next}"
    );
    assert!(
        !next.contains("dc_mine"),
        "the page set an HttpOnly cookie: {next}"
    );
}

/// A document on another site (the document a cross-site frame would hold) reads none of this site's
/// cookies, and what it writes goes to its own site, never to this one.
#[test]
fn another_site_reads_none_of_this_sites_cookies() {
    use_real_jar();
    let (parent, parent_seen) = serve("127.0.0.1", |_| ok_with(""));
    let (frame, _) = serve("127.0.0.2", |_| ok_with(""));
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          document.cookie = "dc_parent=1; Path=/dc-site";
          document.getElementById("o").textContent = document.cookie.indexOf("dc_parent=1") >= 0;
        </script>"#,
        &format!("{parent}/dc-site/page.html"),
    );
    assert_eq!(text(&doc, "o"), "true");
    let (frame_doc, _frame_js) = page(
        r#"<p id="o">waiting</p><script>
          document.getElementById("o").textContent = "[" + document.cookie + "]";
          document.cookie = "dc_frame=1; Path=/dc-site";
          document.cookie = "dc_reach=1; Path=/dc-site; Domain=127.0.0.1";
        </script>"#,
        &format!("{frame}/dc-site/frame.html"),
    );
    assert_eq!(text(&frame_doc, "o"), "[]");
    js.enter(&mut doc, |_| js.eval("next", r#"fetch("/dc-site/next");"#))
        .expect("the fetch call ran");
    settle(&mut doc, &js);
    let requests: Vec<String> = parent_seen.try_iter().collect();
    let next = cookie_header(&requests, "/dc-site/next");
    assert!(next.contains("dc_parent=1"), "{next}");
    assert!(
        !next.contains("dc_frame"),
        "the other site's write reached this one: {next}"
    );
    assert!(
        !next.contains("dc_reach"),
        "a Domain= write named another site: {next}"
    );
}

/// An opaque document (`data:`, `file:`, `about:blank`) reads `""` and its write is dropped without an
/// error; nothing it writes reaches the jar.
#[test]
fn an_opaque_document_reads_nothing_and_writes_nowhere() {
    use_real_jar();
    for url in [
        "data:text/html,x",
        "file:///tmp/dc-opaque.html",
        "about:blank",
    ] {
        let (doc, _js) = page(
            r#"<p id="o">waiting</p><script>
              document.cookie = "dc_opaque=1";
              document.getElementById("o").textContent = "[" + document.cookie + "]";
            </script>"#,
            url,
        );
        assert_eq!(text(&doc, "o"), "[]", "{url}");
    }
}

/// With no provider installed (the debug tool, a test that never asked for the jar) the getter reads
/// `""` and a write is dropped: the jar is the shell's to hand out.
#[test]
fn without_a_provider_the_jar_is_out_of_reach() {
    meow_js::set_cookie_provider(None);
    let (doc, _js) = page(
        r#"<p id="o">waiting</p><script>
          document.cookie = "dc_none=1; Path=/dc-none";
          document.getElementById("o").textContent = "[" + document.cookie + "]";
        </script>"#,
        "http://127.0.0.1:9/dc-none/page.html",
    );
    assert_eq!(text(&doc, "o"), "[]");
    assert!(
        !meow_net::document_cookie("http://127.0.0.1:9/dc-none/page.html").contains("dc_none"),
        "a write with no provider reached the jar"
    );
}
