use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request, Url};
use meow_net::{MeowNetProvider, ScriptPolicy};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use crate::common::TmpDir;

struct Probe(Sender<Result<(String, Bytes), (String, String)>>);

impl NetHandler for Probe {
    fn bytes(self: Box<Self>, url: String, bytes: Bytes) {
        self.0.send(Ok((url, bytes))).unwrap();
    }
    fn error(self: Box<Self>, url: String, error: String) {
        self.0.send(Err((url, error))).unwrap();
    }
}

fn run(provider: &MeowNetProvider, url: &str) -> Result<(String, Bytes), (String, String)> {
    let (tx, rx) = channel();
    provider.fetch(
        0,
        Request::get(Url::parse(url).unwrap()),
        Box::new(Probe(tx)),
    );
    rx.recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
}

/// [`run`] for a request Blitz stamps as a font: the `Accept` it sends for an `@font-face`.
fn run_font(provider: &MeowNetProvider, url: &str) -> Result<(String, Bytes), (String, String)> {
    let (tx, rx) = channel();
    let mut request = Request::get(Url::parse(url).unwrap());
    request
        .headers
        .insert("accept", "font/*,*/*;q=0.8".parse().unwrap());
    provider.fetch(0, request, Box::new(Probe(tx)));
    rx.recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
}

/// Answers every request on a loopback socket: `/ok` is a stylesheet, anything else is a 404.
fn serve(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap_or(0);
            let ok = buf[..n].starts_with(b"GET /ok");
            let resp = if ok {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/css\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
            };
            stream.write_all(resp.as_bytes()).ok();
        }
    });
    base
}

#[test]
fn http_stylesheet_bytes_reach_the_handler() {
    let base = serve("body{color:red}");
    let url = format!("{base}/ok");
    let (got_url, bytes) = run(&MeowNetProvider::new_for("file:///doc.html"), &url).unwrap();
    assert_eq!(got_url, url);
    assert_eq!(&bytes[..], b"body{color:red}");
}

#[test]
fn http_404_calls_error_without_panic() {
    let base = serve("x");
    let (url, msg) = run(
        &MeowNetProvider::new_for("file:///doc.html"),
        &format!("{base}/nope"),
    )
    .unwrap_err();
    assert!(url.ends_with("/nope"));
    assert!(msg.contains("404"), "{msg}");
}

#[test]
fn http_body_over_the_cap_is_dropped() {
    let base = serve("0123456789");
    let (_, msg) = run(
        &MeowNetProvider::with_limit("file:///doc.html", 4),
        &format!("{base}/ok"),
    )
    .unwrap_err();
    assert!(msg.contains("larger than"), "{msg}");
}

#[test]
fn file_url_reads_off_disk() {
    let dir = TmpDir::new("meow-net-prov");
    let path = dir.join("style.css");
    std::fs::write(&path, b"p{margin:0}").unwrap();
    let url = Url::from_file_path(&path).unwrap();
    let got = run(&MeowNetProvider::new_for("file:///doc.html"), url.as_str());
    let over = run(
        &MeowNetProvider::with_limit("file:///doc.html", 3),
        url.as_str(),
    );
    assert_eq!(&got.unwrap().1[..], b"p{margin:0}");
    assert!(over.unwrap_err().1.contains("larger than"));
}

#[test]
fn missing_file_and_unreachable_host_do_not_panic() {
    let p = MeowNetProvider::new_for("file:///doc.html");
    assert!(run(&p, "file:///definitely/not/here.css").is_err());
    assert!(run(&p, "http://127.0.0.1:1/x").is_err());
    assert!(run(&p, "ftp://example.invalid/x").is_err());
}

const FILE_DOC: &str = "file:///doc.html";

#[test]
fn file_sub_resources_are_refused_for_a_remote_document() {
    let dir = TmpDir::new("meow-net-remote");
    let path = dir.join("style.css");
    std::fs::write(&path, b"p{}").unwrap();
    let url = Url::from_file_path(&path).unwrap();
    let remote = run(
        &MeowNetProvider::new_for("https://example.com/"),
        url.as_str(),
    );
    assert!(remote.unwrap_err().1.contains("not a local file"));
}

#[test]
fn non_regular_files_are_refused_and_never_hang() {
    let p = MeowNetProvider::with_limit(FILE_DOC, 4);
    // /proc entries stat as regular files of size 0 but have content: the read cap catches them.
    let err = run(&p, "file:///proc/self/status").unwrap_err().1;
    assert!(err.contains("larger than"), "{err}");
    // /dev/zero never ends and a directory has no bytes: both are refused before reading.
    for target in ["file:///dev/zero", "file:///tmp/"] {
        let err = run(&p, target).unwrap_err().1;
        assert!(err.contains("not a regular file"), "{target}: {err}");
    }
    let dir = TmpDir::new("meow-net-fifo");
    let fifo = dir.join("fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let got = run(&p, Url::from_file_path(&fifo).unwrap().as_str());
    assert!(got.unwrap_err().1.contains("not a regular file"));
}

#[test]
fn shared_read_file_refuses_non_regular_files() {
    assert!(meow_net::read_file("/dev/zero").is_err());
    assert!(meow_net::read_file("/tmp").is_err());
}

#[test]
fn non_get_requests_are_an_error_naming_the_method() {
    let base = serve("x");
    let (tx, rx) = channel();
    let mut req = Request::get(Url::parse(&format!("{base}/ok")).unwrap());
    req.method = blitz_traits::net::Method::POST;
    MeowNetProvider::new_for(&base).fetch(0, req, Box::new(Probe(tx)));
    let (_, msg) = rx
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .unwrap_err();
    assert!(msg.contains("POST"), "{msg}");
}

#[test]
fn the_handler_gets_the_final_url_after_a_redirect() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap_or(0);
            let resp = if buf[..n].starts_with(b"GET /redir") {
                "HTTP/1.1 302 Found\r\nLocation: /css/final.css\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi".to_owned()
            };
            stream.write_all(resp.as_bytes()).ok();
        }
    });
    let (url, bytes) = run(&MeowNetProvider::new_for(&base), &format!("{base}/redir")).unwrap();
    assert_eq!(url, format!("{base}/css/final.css"));
    assert_eq!(&bytes[..], b"hi");
}

#[test]
fn data_urls_decode() {
    let p = MeowNetProvider::new_for("https://example.com/");
    let ok = |u: &str| run(&p, u).unwrap().1;
    assert_eq!(&ok("data:text/css,p%7Bmargin%3A0%7D")[..], b"p{margin:0}");
    assert_eq!(&ok("data:text/plain;base64,aGVsbG8=")[..], b"hello");
    assert_eq!(&ok("data:;base64,aGVsbG8#frag")[..], b"hello");
    assert!(run(&p, "data:text/plain;base64,@@@").is_err());
    assert!(run(&p, "data:nocomma").is_err());
    let small = MeowNetProvider::with_limit(FILE_DOC, 3);
    assert!(
        run(&small, "data:,hello")
            .unwrap_err()
            .1
            .contains("larger than")
    );
}

const PNG_2X2: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x02";

/// Answers every path with the same 2 x 2 PNG header, so the query string is what makes each URL
/// a distinct image to Blitz's URL-keyed image cache.
fn serve_image(body: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buf = [0u8; 1024];
            let _n = stream.read(&mut buf).unwrap_or(0);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(body).ok();
        }
    });
    base
}

#[test]
fn a_document_image_budget_refuses_the_image_that_would_exceed_it() {
    let base = serve_image(PNG_2X2);
    let provider = MeowNetProvider::with_image_budget(FILE_DOC, 9);
    for n in 1..=2 {
        let (_, bytes) = run(&provider, &format!("{base}/image?n={n}")).unwrap();
        assert_eq!(&bytes[..], PNG_2X2, "image {n} fits the budget");
    }
    let (_, msg) = run(&provider, &format!("{base}/image?n=3")).unwrap_err();
    assert!(msg.contains("budget"), "{msg}");
    assert!(
        msg.contains('9'),
        "the error names the 9-pixel budget: {msg}"
    );
}

/// A `data:` image is an image: under `img-src 'self'` the provider refuses it before it decodes
/// anything (CSP3 makes a `data:` URL a source of its own), and `img-src data:` lets it through.
#[test]
fn img_src_judges_a_data_image_before_it_decodes() {
    let self_only = MeowNetProvider::with_policy(
        "http://example.test/page",
        Some(ScriptPolicy::parse("img-src 'self'")),
    );
    let (_, why) = run(&self_only, "data:image/png;base64,AA").unwrap_err();
    assert!(why.contains("img-src"), "{why}");

    let data_allowed = MeowNetProvider::with_policy(
        "http://example.test/page",
        Some(ScriptPolicy::parse("img-src data:")),
    );
    let (_, bytes) = run(&data_allowed, "data:image/png;base64,AA").unwrap();
    assert_eq!(&bytes[..], &[0]);
}

/// An image the policy allows at the URL the page named may not be redirected to one it would
/// refuse: every hop is judged, so the other site is never asked.
#[test]
fn an_image_redirect_is_judged_again_on_each_hop() {
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let other_base = format!("http://{}", other.local_addr().unwrap());
    let (asked_tx, asked_rx) = channel();
    thread::spawn(move || {
        for stream in other.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            asked_tx.send(()).ok();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .ok();
        }
    });
    let image = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", image.local_addr().unwrap());
    let location = format!("{other_base}/x.png");
    thread::spawn(move || {
        for stream in image.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(resp.as_bytes()).ok();
        }
    });
    let provider = MeowNetProvider::with_policy(
        &format!("{base}/page"),
        Some(ScriptPolicy::parse("img-src 'self'")),
    );
    let (_, why) = run(&provider, &format!("{base}/i.png")).unwrap_err();
    assert!(why.contains("img-src"), "{why}");
    assert!(
        asked_rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "the redirect target was asked"
    );
}

/// A font a stylesheet names is judged by `font-src` on every hop: the page's own font host is asked,
/// then the redirect's target — another host the page's policy does not list — is refused before its
/// request, so a redirect cannot carry the font to a host the page could not have named.
#[test]
fn a_font_redirect_is_judged_again_on_each_hop() {
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let other_base = format!("http://{}", other.local_addr().unwrap());
    let (asked_tx, asked_rx) = channel();
    thread::spawn(move || {
        for stream in other.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            asked_tx.send(()).ok();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .ok();
        }
    });
    let fonts = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", fonts.local_addr().unwrap());
    let location = format!("{other_base}/f.woff2");
    let (first_tx, first_rx) = channel();
    thread::spawn(move || {
        for stream in fonts.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            first_tx.send(()).ok();
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(resp.as_bytes()).ok();
        }
    });
    let provider = MeowNetProvider::with_policy(
        &format!("{base}/page"),
        Some(ScriptPolicy::parse("font-src 'self'")),
    );
    let (_, why) = run_font(&provider, &format!("{base}/f.woff2")).unwrap_err();
    assert!(why.contains("font-src"), "{why}");
    assert!(
        first_rx.recv_timeout(Duration::from_millis(300)).is_ok(),
        "the page's own font host was never asked"
    );
    assert!(
        asked_rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "the redirect target was asked"
    );
}

/// A font host the page lists in `font-src` is fetched even under `img-src 'none'`: the kind is read
/// from the `Accept` Blitz stamped on the request, not guessed from the URL, so an image list never
/// reaches a font.
#[test]
fn a_listed_font_host_is_fetched_under_img_src_none() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nwOF")
                .ok();
        }
    });
    let provider = MeowNetProvider::with_policy(
        &format!("{base}/page"),
        Some(ScriptPolicy::parse("img-src 'none'; font-src 'self'")),
    );
    let (_, body) = run_font(&provider, &format!("{base}/f.woff2")).unwrap();
    assert_eq!(&body[..], b"wOF");

    let refused = MeowNetProvider::with_policy(
        &format!("{base}/page"),
        Some(ScriptPolicy::parse("font-src 'none'")),
    );
    let (_, why) = run_font(&refused, &format!("{base}/f.woff2")).unwrap_err();
    assert!(why.contains("font-src"), "{why}");
}

/// A `data:` URL that names no media type of its own is judged by what its payload sniffs as: a
/// PNG is the image Blitz asked for — an image request carries no `Accept` — so `img-src` judges
/// it, while a `data:` stylesheet names its kind through Blitz's `Accept` and stays a stylesheet.
#[test]
fn img_src_judges_a_data_url_that_names_no_media_type() {
    let provider = MeowNetProvider::with_policy(
        "https://page.test/",
        Some(ScriptPolicy::parse("img-src 'none'")),
    );
    for url in [
        "data:image/png;base64,AA",
        "data:;base64,iVBORw0KGgo=",
        "data:application/octet-stream;base64,iVBORw0KGgo=",
        "https://a.test/i.png",
    ] {
        let (_, why) = run(&provider, url).unwrap_err();
        assert!(why.contains("img-src"), "{url}: {why}");
    }

    let (tx, rx) = channel();
    let mut req = Request::get(Url::parse("data:text/css,body%7B%7D").unwrap());
    req.headers
        .insert("accept", "text/css,*/*;q=0.1".parse().unwrap());
    provider.fetch(0, req, Box::new(Probe(tx)));
    let (_, bytes) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
        .expect("a data: stylesheet is not an image");
    assert_eq!(&bytes[..], b"body{}");

    // A `data:` font names its own media type, so `img-src` does not judge it either.
    let (tx, rx) = channel();
    provider.fetch(
        0,
        Request::get(Url::parse("data:font/woff2;base64,AA").unwrap()),
        Box::new(Probe(tx)),
    );
    let (_, bytes) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("handler never called")
        .expect("a data: font is not an image");
    assert_eq!(&bytes[..], &[0]);
}

/// Blitz sends an image, a font and an iframe with no `Accept`, so an untyped `data:` URL is judged
/// by what its payload sniffs as: a font and a frame reach the handler, an image is refused. A page
/// with `img-src 'none'` must not lose its inlined icons and frames, and must not show the image.
#[test]
fn an_untyped_data_url_is_judged_by_its_payload() {
    let provider = MeowNetProvider::with_policy(
        "https://page.test/",
        Some(ScriptPolicy::parse("img-src 'none'")),
    );
    for (kind, url, bytes) in [
        // Fontello, IcoMoon and webpack url-loader output an octet-stream woff2.
        (
            "font",
            "data:application/octet-stream;base64,d09GMgABAAA=",
            &b"wOF2\0\x01\0\0"[..],
        ),
        ("iframe", "data:,%3Cp%3Ehi", b"<p>hi"),
    ] {
        let (_, got) = run(&provider, url).unwrap_or_else(|(_, why)| panic!("{kind}: {why}"));
        assert_eq!(&got[..], bytes, "{kind}");
    }

    for url in [
        "data:;base64,iVBORw0KGgo=",
        "data:application/octet-stream;base64,iVBORw0KGgo=",
    ] {
        let (_, why) = run(&provider, url).unwrap_err();
        assert!(why.contains("img-src"), "{url}: {why}");
    }
}

/// Blitz's image decoder sniffs the bytes, not the declared media type, so a `data:` URL that names
/// a type of its own can still be an image: a percent-escaped base64 PNG and a `text/plain` one both
/// render, and `img-src 'none'` must refuse them. An iframe's `text/html` payload is not an image,
/// whatever its bytes.
#[test]
fn img_src_judges_a_data_url_that_hides_its_type() {
    let provider = MeowNetProvider::with_policy(
        "https://page.test/",
        Some(ScriptPolicy::parse("img-src 'none'")),
    );
    for url in [
        "data:;base64,%69VBORw0KGgo=",
        "data:text/plain;base64,iVBORw0KGgo=",
    ] {
        let (_, why) = run(&provider, url).unwrap_err();
        assert!(why.contains("img-src"), "{url}: {why}");
    }
    // Padding is not a declaration: `decode_data_url` percent-decodes the payload and `base64_decode`
    // skips ASCII whitespace, so a signature behind 48 spaces or 16 `%20` is a PNG Blitz renders and
    // the sniff must look past both. The 48-raw-byte window used to stop inside the padding, so the
    // URL rendered while `img-src 'none'` was skipped.
    for url in [
        format!("data:;base64,{}iVBORw0KGgo=", " ".repeat(48)),
        format!("data:;base64,{}iVBORw0KGgo=", "%20".repeat(16)),
        format!("data:text/plain;base64,{}iVBORw0KGgo=", "%20".repeat(16)),
    ] {
        let (_, why) = run(&provider, &url).unwrap_err();
        assert!(why.contains("img-src"), "{url}: {why}");
    }
    let (_, bytes) = run(&provider, "data:text/html,%3Cp%3Ehi").unwrap();
    assert_eq!(&bytes[..], b"<p>hi");
}
