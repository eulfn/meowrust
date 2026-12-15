//! The process-wide network counters: the response body bytes meow-net read, the requests that went
//! to the network, and the responses the HTTP cache served without one.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use meow_net::net_stats;

type Heads = Arc<Mutex<Vec<String>>>;

/// Serves one cacheable 200 carrying `body`, recording every request head it is sent.
fn serve(body: String) -> (String, Heads) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let heads: Heads = Arc::default();
    let log = heads.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let mut request = [0u8; 1024];
            let read = stream.read(&mut request).unwrap_or(0);
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request[..read]).into_owned());
            let response = format!(
                "HTTP/1.1 200 OK\r\nCache-Control: max-age=60\r\nContent-Type: text/html\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, heads)
}

/// Two loads of one cacheable page: the body's bytes are read once, one request reaches the server,
/// and the second load is answered from the HTTP cache without a request.
#[test]
fn two_loads_of_one_cacheable_page_count_its_bytes_one_request_and_one_hit() {
    let body = "x".repeat(1000);
    let (base, heads) = serve(body.clone());
    let url = format!("{base}/page.html");
    let before = net_stats();

    let load = |url: &str| {
        meow_net::document_from(None, url)
            .expect("the page loads")
            .read()
            .expect("the body reads")
    };
    let first = load(&url);
    let second = load(&url);
    assert_eq!(first.bytes, body.as_bytes(), "the body read");
    assert_eq!(second.bytes, body.as_bytes(), "the cached body");

    let after = net_stats();
    assert!(
        after.bytes - before.bytes >= body.len() as u64,
        "bytes went from {} to {}",
        before.bytes,
        after.bytes
    );
    assert_eq!(
        after.requests - before.requests,
        1,
        "one cacheable page was requested more than once"
    );
    assert_eq!(
        after.cache_hits - before.cache_hits,
        1,
        "the second load was not served from the cache"
    );
    assert_eq!(
        heads.lock().unwrap().len(),
        1,
        "the server saw more than one request"
    );
}
