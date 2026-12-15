//! Edge cases of the HTTP client against a loopback server that says exactly what the test tells it:
//! chunked and compressed bodies, a connection that dies mid-body, a redirect loop, a lying
//! Content-Length, 204 and 304. Offline (loopback only).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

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

/// Serves each accepted connection with `respond(request_head, request_count)`, whose bytes are written
/// as is before the connection closes. Returns the base URL and every request head seen.
fn serve(respond: impl Fn(&str, usize) -> Vec<u8> + Send + 'static) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let head = read_head(&mut stream);
            let bytes = respond(&head, n);
            tx.send(head).ok();
            stream.write_all(&bytes).ok();
            // Dropping the stream closes it: that is the "connection ends" in every case below.
        }
    });
    (base, rx)
}

fn http(status_and_headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out =
        format!("HTTP/1.1 {status_and_headers}\r\nConnection: close\r\n\r\n").into_bytes();
    out.extend_from_slice(body);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (!(crc & 1)).wrapping_add(1));
        }
    }
    !crc
}

/// A valid gzip stream holding `data` in one stored (uncompressed) deflate block, so no compression
/// crate is needed to build it. `data` must be under 64 KiB.
fn gzip_stored(data: &[u8]) -> Vec<u8> {
    let len = u16::try_from(data.len()).unwrap();
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    out.push(1); // final block, type 00 (stored)
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

#[test]
fn a_chunked_body_is_reassembled() {
    let (base, _) = serve(|_, _| {
        http(
            "200 OK\r\nTransfer-Encoding: chunked",
            b"5\r\nhello\r\n7\r\n, world\r\n0\r\n\r\n",
        )
    });
    assert_eq!(meow_net::fetch(&base).unwrap(), b"hello, world");
}

#[test]
fn a_gzip_body_is_decoded_and_gzip_is_offered() {
    let page = b"<p>compressed</p>";
    let (base, seen) = serve(move |_, _| {
        let body = gzip_stored(page);
        let mut head = format!(
            "200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}",
            body.len()
        );
        head.push_str("\r\nContent-Type: text/html");
        http(&head, &body)
    });
    assert_eq!(meow_net::fetch(&base).unwrap(), page);
    let request = seen.recv().unwrap().to_ascii_lowercase();
    assert!(request.contains("accept-encoding: gzip"), "{request}");
}

#[test]
fn brotli_is_not_offered_so_a_server_never_needs_to_send_it() {
    // ureq is built without its `brotli` feature (workspace default features only): offering `br`
    // would hand pages we cannot decode.
    let (base, seen) = serve(|_, _| http("200 OK\r\nContent-Length: 2", b"ok"));
    meow_net::fetch(&base).unwrap();
    let request = seen.recv().unwrap().to_ascii_lowercase();
    let accept = request
        .lines()
        .find(|l| l.starts_with("accept-encoding:"))
        .unwrap_or_default();
    assert!(!accept.contains("br"), "{accept}");
}

#[test]
fn a_connection_that_closes_mid_body_is_an_error_not_a_short_page() {
    // Content-Length promises 100 bytes, the server sends 10 and closes.
    let (base, _) = serve(|_, _| http("200 OK\r\nContent-Length: 100", b"0123456789"));
    let err = meow_net::fetch(&base).unwrap_err();
    assert!(err.to_string().contains(&base), "{err}");
}

#[test]
fn a_chunked_body_cut_mid_chunk_is_an_error() {
    let (base, _) = serve(|_, _| {
        http(
            "200 OK\r\nTransfer-Encoding: chunked",
            b"a\r\n01234", // promises 10 bytes, sends 5, no terminating chunk
        )
    });
    assert!(meow_net::fetch(&base).is_err());
}

#[test]
fn a_redirect_loop_stops_with_a_named_error() {
    let (base, _) = serve(|head, _| {
        let to = if head.starts_with("GET /a") {
            "/b"
        } else {
            "/a"
        };
        http(
            &format!("301 Moved Permanently\r\nLocation: {to}\r\nContent-Length: 0"),
            b"",
        )
    });
    let started = Instant::now();
    let err = meow_net::fetch(&format!("{base}/a")).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(10), "did not stop");
    let message = err.to_string();
    assert!(
        message.contains(&format!("{base}/a")) && message.to_lowercase().contains("redirect"),
        "unclear error: {message}"
    );
}

#[test]
fn a_204_is_an_empty_success() {
    let (base, _) = serve(|_, _| http("204 No Content", b""));
    assert_eq!(meow_net::fetch(&base).unwrap(), b"");
}

#[test]
fn a_304_is_a_status_error_naming_the_url() {
    // We send no conditional headers, so a 304 is a server error; it must not be mistaken for a page.
    let (base, _) = serve(|_, _| http("304 Not Modified", b""));
    let err = meow_net::fetch(&base).unwrap_err();
    assert!(
        matches!(err, meow_net::NetError::Status { status: 304, .. }),
        "{err:?}"
    );
    assert!(err.to_string().contains(&base));
}
