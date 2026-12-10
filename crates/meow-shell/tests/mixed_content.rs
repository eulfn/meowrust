//! S5 of the batch 3 security review, at the level it was probed: a page at `https://…` with
//! `<script src="http://…/app.js">` ended with the text "injected over http". Window-free: the document is
//! built and its scripts run, no window. The loopback server is plain http, so the mix is the document's
//! https URL and nothing else; the control case is the same script on an http page, which must run.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use meow_shell::build_document;

/// The script the page loads, and the text it writes, which is what a mixed-content leak would show.
const SCRIPT: &str = "document.getElementById('heading').textContent = 'injected over http';\
                      document.title = 'injected over http';";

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

/// Serves the script at `/app.js` and a page at any other path; returns the base URL and the request
/// heads seen.
fn serve() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let head = read_head(&mut stream);
            let body = if head.starts_with("GET /app.js") {
                SCRIPT
            } else {
                "<!doctype html><title>page</title><p>page</p>"
            };
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(answer.as_bytes()).ok();
            tx.send(head).ok();
        }
    });
    (base, rx)
}

/// The page under test: a heading the script overwrites, and the script tag for `src`.
fn page(src: &str) -> String {
    format!(
        "<!doctype html><title>clean</title><h1 id=\"heading\">clean</h1>\
         <script src=\"{src}\"></script></body>"
    )
}

/// The built document's heading text and title, after the page's scripts have run.
fn headings(html: &str, document_url: &str) -> (String, String) {
    let doc = build_document(html, document_url, None);
    let heading = doc
        .get_element_by_id("heading")
        .and_then(|id| doc.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    let title = doc
        .find_title_node()
        .map(|node| node.text_content())
        .unwrap_or_default();
    (heading, title)
}

#[test]
fn an_https_page_does_not_run_a_script_served_over_http() {
    let (base, seen) = serve();
    let (heading, title) = headings(
        &page(&format!("{base}/app.js")),
        "https://example.test/page",
    );
    assert_eq!(
        heading, "clean",
        "the http script must not run on an https page"
    );
    assert_eq!(title, "clean", "and it must not reach the title either");
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "nothing may be requested for the refused script"
    );
}

#[test]
fn an_http_page_still_runs_its_http_script() {
    // The control: the rule is the scheme mix, not scripts or http.
    let (base, seen) = serve();
    let (heading, title) = headings(&page(&format!("{base}/app.js")), &format!("{base}/page"));
    assert_eq!(heading, "injected over http", "the control case runs");
    assert_eq!(title, "injected over http");
    assert!(
        seen.recv_timeout(Duration::from_secs(10)).is_ok(),
        "the script was fetched"
    );
}
