//! S5 of the batch 3 security review: an https document must not load an http sub-resource — for a script
//! that is script injection for any network attacker, and a stylesheet or image is the same mix at lower
//! stakes. The refusal happens before a connection is made, so both halves of each case are checked here:
//! the sub-resource is refused *and* the loopback server it names sees no request at all (including the
//! control, where an http document must still load its http sub-resources).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use meow_net::MeowNetProvider;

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
        }
    });
    (base, rx)
}

/// The outcome of one sub-resource request through the provider Blitz uses.
#[derive(Debug)]
enum Outcome {
    Bytes,
    Failed(String),
}

struct Probe(std::sync::mpsc::Sender<Outcome>);

impl NetHandler for Probe {
    fn bytes(self: Box<Self>, _url: String, _bytes: Bytes) {
        self.0.send(Outcome::Bytes).ok();
    }

    fn error(self: Box<Self>, _url: String, error: String) {
        self.0.send(Outcome::Failed(error)).ok();
    }
}

/// Fetches `url` as a sub-resource of the document at `doc_url`, as Blitz does.
fn sub_resource(doc_url: &str, url: &str) -> Outcome {
    let provider = MeowNetProvider::new_for(doc_url);
    let (tx, rx) = channel();
    provider.fetch(
        0,
        Request::get(url.parse().expect("a URL")),
        Box::new(Probe(tx)),
    );
    rx.recv_timeout(Duration::from_secs(10))
        .expect("the handler was called")
}

#[test]
fn an_https_document_refuses_an_http_sub_resource_before_any_request() {
    let (base, seen) = serve();
    let url = format!("{base}/site.css");
    match sub_resource("https://example.test/page", &url) {
        Outcome::Failed(why) => assert!(why.contains("https"), "the reason names the mix: {why}"),
        Outcome::Bytes => panic!("an http stylesheet must not load on an https page"),
    }
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "nothing may be requested for a refused sub-resource"
    );
}

#[test]
fn an_http_document_still_loads_its_http_sub_resources() {
    // The rule is the scheme mix, not http itself: the same stylesheet on an http page is fetched.
    let (base, seen) = serve();
    let url = format!("{base}/site.css");
    match sub_resource(&format!("{base}/page"), &url) {
        Outcome::Bytes => {}
        Outcome::Failed(why) => panic!("an http page loads its http stylesheet: {why}"),
    }
    let head = seen
        .recv_timeout(Duration::from_secs(10))
        .expect("the request went out");
    assert!(head.starts_with("GET /site.css"), "{head}");
}

#[test]
fn an_script_on_an_https_document_is_refused_the_same_way() {
    // Scripts do not go through the provider; they are fetched by `meow-js` through `meow_net::fetch_for`,
    // so the rule has to hold on that path too.
    let (base, seen) = serve();
    let err = meow_net::fetch_for("https://example.test/page", &format!("{base}/app.js"))
        .expect_err("an http script must not load on an https page");
    assert!(err.to_string().contains("https"), "{err}");
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "nothing may be requested for a refused script"
    );
}

#[test]
fn a_pages_own_fetch_is_refused_the_same_way() {
    // `fetch()` from the page goes through `fetch_page`, not the provider, so that path is covered too.
    let (base, seen) = serve();
    let url = format!("{base}/data.json");
    let request = meow_net::PageRequest {
        url: &url,
        method: "GET",
        headers: &[],
        body: None,
        referrer_policy: Default::default(),
    };
    let err = meow_net::fetch_page("https://example.test/page", request)
        .expect_err("an http fetch() from an https page is mixed content");
    assert!(err.to_string().contains("https"), "{err}");
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "nothing may be requested for a refused fetch"
    );
}
