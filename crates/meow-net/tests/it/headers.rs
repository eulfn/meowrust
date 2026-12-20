//! What we send on the wire, per request kind (D52): `User-Agent` names this build,
//! `Accept` says what the caller can do with the bytes, `Accept-Language` names the one language we
//! have, and `Accept-Encoding` advertises only what this build can decode. Loopback only, no network.

use blitz_traits::net::http::HeaderValue;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request, Url};
use meow_net::MeowNetProvider;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

/// Reads one request head from `stream` and returns it as text.
fn read_head(stream: &mut TcpStream) -> String {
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

/// Answers every request with two bytes. Returns the base URL and every request head seen.
fn serve() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let head = read_head(&mut stream);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .ok();
            tx.send(head).ok();
            // Dropping the stream closes it, so one request per connection is enough.
        }
    });
    (base, rx)
}

/// The value of header `name` in `head`, matched case-insensitively.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// The `User-Agent` every request must carry: this crate's name and version behind a browser prefix.
fn user_agent() -> String {
    format!(
        "Mozilla/5.0 (X11; Linux x86_64) meowrust/{}",
        env!("CARGO_PKG_VERSION")
    )
}

/// The headers every request carries whatever it is for: what we are, the one language we have, and
/// only the content encoding we decode (`gzip`; ureq's `brotli` feature is off, so `br` is never
/// advertised).
fn assert_common(head: &str) {
    assert_eq!(header(head, "user-agent"), Some(&*user_agent()));
    assert_eq!(header(head, "accept-language"), Some("en"));
    let encoding = header(head, "accept-encoding").unwrap_or_default();
    for token in encoding
        .split(',')
        .map(|t| t.split(';').next().unwrap_or(t))
    {
        assert_eq!(
            token.trim(),
            "gzip",
            "asked for an encoding we cannot decode: {encoding:?} in {head:?}"
        );
    }
}

struct Probe(Sender<Result<(String, Bytes), (String, String)>>);

impl NetHandler for Probe {
    fn bytes(self: Box<Self>, url: String, bytes: Bytes) {
        self.0.send(Ok((url, bytes))).unwrap();
    }
    fn error(self: Box<Self>, url: String, error: String) {
        self.0.send(Err((url, error))).unwrap();
    }
}

/// Fetches `url` through the provider as Blitz would, with `accept` already set on the request when
/// the caller names one. Panics on a failed fetch, so an assertion below always has a real head.
fn provider_get(provider: &MeowNetProvider, url: &str, accept: Option<&str>) {
    let (tx, rx) = channel();
    let mut request = Request::get(Url::parse(url).unwrap());
    if let Some(value) = accept {
        request
            .headers
            .insert("accept", HeaderValue::from_str(value).unwrap());
    }
    provider.fetch(0, request, Box::new(Probe(tx)));
    rx.recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
        .expect("fetch failed");
}

#[test]
fn a_document_is_asked_for_as_html() {
    let (base, seen) = serve();
    meow_net::load(&base).unwrap();
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(
        header(&head, "accept"),
        Some("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
        "{head}"
    );
}

#[test]
fn a_document_response_carries_the_refresh_header() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let _ = read_head(&mut stream);
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nRefresh: 0; url=/next\r\n\
                      Content-Length: 2\r\nConnection: close\r\n\r\nok",
                )
                .ok();
        }
    });
    let response = meow_net::load_document(&format!("{base}/page")).expect("load");
    assert_eq!(
        response.loaded.refresh.as_deref(),
        Some("0; url=/next"),
        "the final response's Refresh header is carried to the shell"
    );
}

#[test]
fn a_form_post_is_a_document_request() {
    let (base, seen) = serve();
    meow_net::post_for(&base, &base, "application/x-www-form-urlencoded", b"a=b").unwrap();
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(
        header(&head, "accept"),
        Some("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
        "{head}"
    );
    assert_eq!(
        header(&head, "content-type"),
        Some("application/x-www-form-urlencoded"),
        "{head}"
    );
}

#[test]
fn an_image_is_asked_for_as_an_image() {
    let (base, seen) = serve();
    provider_get(
        &MeowNetProvider::new_for(&base),
        &format!("{base}/logo.png"),
        None,
    );
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(header(&head, "accept"), Some("image/*,*/*;q=0.8"), "{head}");
}

#[test]
fn a_stylesheet_request_keeps_the_accept_blitz_set() {
    // blitz-dom marks its stylesheet requests with this value (its `stylesheet_request`); it says what
    // the caller can parse, so it is forwarded rather than replaced by our own guess.
    let (base, seen) = serve();
    provider_get(
        &MeowNetProvider::new_for(&base),
        &format!("{base}/site.css"),
        Some("text/css,*/*;q=0.1"),
    );
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(
        header(&head, "accept"),
        Some("text/css,*/*;q=0.1"),
        "{head}"
    );
}

#[test]
fn a_stylesheet_url_without_an_accept_still_asks_for_css() {
    let (base, seen) = serve();
    provider_get(
        &MeowNetProvider::new_for(&base),
        &format!("{base}/site.css"),
        None,
    );
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(
        header(&head, "accept"),
        Some("text/css,*/*;q=0.8"),
        "{head}"
    );
}

#[test]
fn a_script_is_asked_for_as_anything() {
    let (base, seen) = serve();
    provider_get(
        &MeowNetProvider::new_for(&base),
        &format!("{base}/app.js"),
        None,
    );
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(header(&head, "accept"), Some("*/*"), "{head}");
}

/// Answers with an `ETag` and `Cache-Control: no-cache`, so the response is stored but always
/// revalidated: the next request for it is the conditional one the cache path builds.
fn serve_revalidating() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let head = read_head(&mut stream);
            let answer: &[u8] = if header(&head, "if-none-match").is_some() {
                b"HTTP/1.1 304 Not Modified\r\nCache-Control: no-cache\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n"
            } else {
                b"HTTP/1.1 200 OK\r\nCache-Control: no-cache\r\nETag: \"v1\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
            };
            stream.write_all(answer).ok();
            tx.send(head).ok();
        }
    });
    (base, rx)
}

#[test]
fn a_cache_revalidation_request_carries_the_same_headers() {
    let (base, seen) = serve_revalidating();
    meow_net::load(&base).unwrap();
    assert_common(&seen.recv().unwrap());
    // `no-cache` stores the response but always revalidates it, so this load goes through the cache
    // path and sends a conditional request: that request must carry the headers too.
    meow_net::load(&base).unwrap();
    let revalidated = seen.recv().unwrap();
    assert_common(&revalidated);
    assert!(
        header(&revalidated, "if-none-match").is_some(),
        "the second request did not revalidate: {revalidated}"
    );
}

/// A sub-resource carries the page's own URL in `Referer`, so a hotlink rule, a CSRF check or an
/// analytics gate sees the document that asked.
#[test]
fn a_subresource_from_a_page_carries_the_full_page_url() {
    let (base, seen) = serve();
    let page = format!("{base}/dir/page.html");
    let provider = MeowNetProvider::new_for(&page);
    provider_get(&provider, &format!("{base}/img.png"), None);
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(header(&head, "referer"), Some(page.as_str()), "{head}");
}

/// A request to another origin carries only the page's origin: the scheme, host and port with a
/// trailing slash, never the path or query.
#[test]
fn a_cross_origin_request_carries_only_the_page_origin() {
    let (page_base, _page_seen) = serve();
    let (other_base, other_seen) = serve();
    let provider = MeowNetProvider::new_for(&format!("{page_base}/deep/page.html?q=1"));
    provider_get(&provider, &format!("{other_base}/pixel.png"), None);
    let head = other_seen.recv().unwrap();
    assert_eq!(
        header(&head, "referer"),
        Some(format!("{page_base}/").as_str()),
        "{head}"
    );
}

/// An https page asking for http sends no `Referer` at all: the downgrade would leak the address to a
/// plain connection. This is the top-level route, the one Blitz lets leave the document's origin.
#[test]
fn an_https_page_asking_for_http_sends_no_referer() {
    let (base, seen) = serve();
    meow_net::document_download_from(
        Some("https://page.localhost/dir/page.html"),
        &format!("{base}/x"),
    )
    .unwrap();
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(header(&head, "referer"), None, "{head}");
}

/// A typed address has no initiating page, so its request carries no `Referer`.
#[test]
fn a_typed_load_sends_no_referer() {
    let (base, seen) = serve();
    meow_net::load(&base).unwrap();
    let head = seen.recv().unwrap();
    assert_common(&head);
    assert_eq!(header(&head, "referer"), None, "{head}");
}
