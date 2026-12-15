//! `meow_net::document_from_with_limit`: a top-level GET that stops after its headers, so a
//! download can stream its body to a file instead of holding it in memory. Loopback only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::thread;

const CHUNK: usize = 4096;

/// Answers one request with `headers` and `len` bytes of `x`, written in 4 KiB chunks so the client
/// reads a stream rather than one write.
fn serve(headers: &'static str, len: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/blob.bin", listener.local_addr().unwrap());
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        let head = format!(
            "HTTP/1.1 200 OK\r\n{headers}Content-Length: {len}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).unwrap();
        write_body(&mut stream, len);
    });
    url
}

fn write_body(stream: &mut impl Write, len: usize) {
    let chunk = vec![b'x'; CHUNK];
    let mut left = len;
    while left > 0 {
        let n = left.min(chunk.len());
        stream.write_all(&chunk[..n]).unwrap();
        left -= n;
    }
}

/// A site that answers `/start` with a redirect to `/blob.bin` and `/blob.bin` with `len` bytes.
fn serve_redirecting(len: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/start", listener.local_addr().unwrap());
    thread::spawn(move || {
        let mut first = true;
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let mut request = [0u8; 4096];
            let _ = stream.read(&mut request);
            if std::mem::take(&mut first) {
                stream
                    .write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: /blob.bin\r\nContent-Length: 0\r\n\
                          Connection: close\r\n\r\n",
                    )
                    .unwrap();
            } else {
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
                     Content-Length: {len}\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(head.as_bytes()).unwrap();
                write_body(&mut stream, len);
            }
        }
    });
    url
}

#[test]
fn the_headers_are_read_before_the_body_and_the_body_streams_to_a_writer() {
    let url = serve(
        "Content-Type: application/octet-stream\r\n\
         Content-Disposition: attachment; filename=\"blob.bin\"\r\n",
        64 * 1024,
    );
    let fetched = meow_net::document_from_with_limit(None, &url, 1 << 20).expect("the fetch");
    assert_eq!(fetched.status, 200);
    assert_eq!(
        fetched.content_type.as_deref(),
        Some("application/octet-stream"),
        "the headers are readable before the body is read"
    );
    assert_eq!(
        fetched.content_disposition.as_deref(),
        Some("attachment; filename=\"blob.bin\"")
    );

    let mut out = Vec::new();
    let written = fetched
        .stream(&mut out, &AtomicBool::new(false))
        .expect("the stream");
    assert_eq!(written, 64 * 1024);
    assert_eq!(out.len(), 64 * 1024);
    assert!(out.iter().all(|byte| *byte == b'x'));
}

#[test]
fn a_body_past_the_limit_is_body_too_large() {
    let url = serve("Content-Type: application/octet-stream\r\n", 64 * 1024);
    let mut out = Vec::new();
    let err = meow_net::document_from_with_limit(None, &url, CHUNK)
        .expect("the headers")
        .stream(&mut out, &AtomicBool::new(false))
        .expect_err("a body past the cap must be refused");
    match err {
        meow_net::StreamError::Net(meow_net::NetError::BodyTooLarge { limit: CHUNK, .. }) => {}
        other => panic!("expected BodyTooLarge, got {other:?}"),
    }
    assert!(out.len() <= CHUNK, "kept {} bytes", out.len());
}

#[test]
fn the_stream_follows_a_redirect_and_reports_the_final_url() {
    let url = serve_redirecting(16 * 1024);
    let fetched = meow_net::document_from_with_limit(None, &url, 1 << 20).expect("the fetch");
    assert!(
        fetched.final_url.ends_with("/blob.bin"),
        "final URL is {}",
        fetched.final_url
    );
    let mut out = Vec::new();
    assert_eq!(
        fetched
            .stream(&mut out, &AtomicBool::new(false))
            .expect("the stream"),
        16 * 1024
    );
}
