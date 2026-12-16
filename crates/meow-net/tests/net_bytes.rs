//! The process-wide network counters: the response body bytes meow-net read, the requests that went
//! to the network, and the responses the HTTP cache served without one.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;

use meow_net::{NetError, net_stats};

type Heads = Arc<Mutex<Vec<String>>>;

/// The counters are process-wide, so the tests in this file take turns: a before/after delta then
/// belongs to the test that measured it. A panicking test must not poison the lock for the rest.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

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

/// Serves one 200 that promises `promised` body bytes but sends only `body`, then closes the
/// connection: a server that dies mid-transfer.
fn serve_short(promised: usize, body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let mut request = [0u8; 1024];
            if stream.read(&mut request).unwrap_or(0) == 0 {
                return;
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {promised}\r\n\
                 Connection: close\r\n\r\n{body}"
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

/// Two loads of one cacheable page: the body's bytes are read once, one request reaches the server,
/// and the second load is answered from the HTTP cache without a request.
#[test]
fn two_loads_of_one_cacheable_page_count_its_bytes_one_request_and_one_hit() {
    let _serial = serial();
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

/// A server that promises 5 000 body bytes and closes after 2 000 still costs this process those
/// 2 000 bytes: the load fails, and the counters carry what arrived.
#[test]
fn a_truncated_page_counts_the_bytes_that_arrived() {
    let _serial = serial();
    let base = serve_short(5000, "y".repeat(2000));
    let url = format!("{base}/short.html");
    let before = net_stats();

    let err = meow_net::document_from(None, &url)
        .expect("the headers arrive")
        .read()
        .expect_err("a body shorter than its Content-Length is no page");
    assert!(matches!(err, NetError::Transport { .. }), "{err}");
    assert_eq!(
        net_stats().bytes - before.bytes,
        2000,
        "a failed read counted nothing"
    );
}

/// A load that succeeds counts the body exactly once.
#[test]
fn a_successful_load_counts_exactly_the_body() {
    let _serial = serial();
    let (base, _heads) = serve("z".repeat(1000));
    let url = format!("{base}/ok.html");
    let before = net_stats();

    let loaded = meow_net::document_from(None, &url)
        .expect("the page loads")
        .read()
        .expect("the body reads");
    assert_eq!(loaded.bytes.len(), 1000);
    assert_eq!(
        net_stats().bytes - before.bytes,
        1000,
        "a successful read counted more or less than the body"
    );
}

/// The streaming path counts every chunk of a download, which the buffered counters never saw.
#[test]
fn a_streamed_download_counts_every_chunk() {
    let _serial = serial();
    let (base, _heads) = serve("w".repeat(10_000));
    let url = format!("{base}/big.bin");
    let before = net_stats();

    let document = meow_net::document_from(None, &url).expect("the download's headers");
    let mut out = Vec::new();
    let written = document
        .stream(&mut out, &AtomicBool::new(false))
        .expect("the body streams");
    assert_eq!(written, 10_000);
    assert_eq!(out.len(), 10_000);
    assert_eq!(
        net_stats().bytes - before.bytes,
        10_000,
        "a streamed download counted more or less than the body"
    );
}
