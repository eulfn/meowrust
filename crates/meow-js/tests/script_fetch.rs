//! External scripts (F014/D85): the page's `<script src>` files are fetched at the same time and then
//! run in document order. Before the fix each fetch waited for the one before it, so `bbc.com/news` —
//! 50 script tags, 3.0 MB — spent 13.8 s of round-trips before its first frame.
//!
//! The server holds every request open for a fixed time and records how many were in flight at once, so
//! "one at a time" is a number the test reads rather than something it has to time.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::start;

/// What the fake server saw.
#[derive(Default)]
struct Seen {
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    requests: AtomicUsize,
}

/// A loopback server that answers `GET /<n>.js` with a script appending `<n>` to `#log`, after holding
/// the request for `hold`. Each connection gets its own thread, so concurrency is the client's doing.
fn serve(hold: Duration) -> (String, Arc<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Seen::default());
    let counter = Arc::clone(&seen);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let counter = Arc::clone(&counter);
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let read = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..read]).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let now = counter.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                counter.max_in_flight.fetch_max(now, Ordering::SeqCst);
                counter.requests.fetch_add(1, Ordering::SeqCst);
                thread::sleep(hold);
                counter.in_flight.fetch_sub(1, Ordering::SeqCst);
                let index = path.trim_start_matches('/').trim_end_matches(".js");
                let body = format!("document.getElementById(\"log\").textContent += \"{index};\";");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    (base, seen)
}

fn document(html: &str, base: &str) -> BaseDocument {
    HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(base.to_owned()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner()
}

fn log(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("log").expect("the log element");
    doc.get_node(id).expect("node").text_content()
}

/// Six scripts, each held 300 ms: one after another that is 1.8 s before the first one runs, together it
/// is one hold. The runs are still the document's order, which is the rule that made them serial.
#[test]
fn scripts_are_fetched_at_the_same_time_and_run_in_document_order() {
    let (base, seen) = serve(Duration::from_millis(300));
    let scripts: String = (0..6)
        .map(|i| format!("<script src=\"/{i}.js\"></script>"))
        .collect();
    let mut doc = document(
        &format!("<!doctype html><title>t</title><body><p id=\"log\"></p>{scripts}</body>"),
        &base,
    );

    let began = Instant::now();
    let (js, errors) = start(&mut doc, Some(&base));
    let took = began.elapsed();
    drop(js);

    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        seen.requests.load(Ordering::SeqCst),
        6,
        "one fetch per script"
    );
    assert!(
        seen.max_in_flight.load(Ordering::SeqCst) >= 2,
        "the six scripts were fetched one at a time (max {} in flight)",
        seen.max_in_flight.load(Ordering::SeqCst)
    );
    assert!(
        took < Duration::from_millis(1_200),
        "six 300 ms scripts took {took:?}, so the fetches are still waiting for each other"
    );
    assert_eq!(log(&doc), "0;1;2;3;4;5;", "scripts run in document order");
}
