//! `meow_net::post_for`: the server sees the method, content type and body; the response is capped,
//! errors name the URL, redirects report the final URL. Loopback only. (A form POST is a navigation,
//! so a test names the document it is made from — the same server here.)

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

/// What the server saw: request line, lowercased headers, body.
struct Seen {
    request_line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Answers one request with `response`, reporting what it received.
fn serve_once(response: String) -> (String, Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        let head_end = loop {
            if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                return;
            }
            raw.extend_from_slice(&buf[..n]);
        };
        let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
        let mut lines = head.lines();
        let request_line = lines.next().unwrap_or_default().to_owned();
        let headers: Vec<(String, String)> = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
            .collect();
        let want: usize = headers
            .iter()
            .find(|(k, _)| k == "content-length")
            .and_then(|(_, v)| v.parse().ok())
            .unwrap_or(0);
        let mut body = raw[head_end..].to_vec();
        while body.len() < want {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n]);
        }
        tx.send(Seen {
            request_line,
            headers,
            body,
        })
        .ok();
        stream.write_all(response.as_bytes()).ok();
    });
    (url, rx)
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn the_server_sees_method_content_type_and_body() {
    let (base, seen) = serve_once(ok("thanks"));
    let url = format!("{base}/submit?x=1");

    let (loaded, final_url) = meow_net::post_for(
        &base,
        &url,
        "application/x-www-form-urlencoded",
        b"name=a%20b&q=1",
    )
    .unwrap();

    let seen = seen.recv().unwrap();
    assert_eq!(seen.request_line, "POST /submit?x=1 HTTP/1.1");
    assert_eq!(
        seen.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(seen.header("content-length"), Some("14"));
    assert_eq!(seen.body, b"name=a%20b&q=1");
    assert_eq!(loaded.bytes, b"thanks");
    assert_eq!(loaded.charset.as_deref(), Some("utf-8"));
    assert_eq!(final_url, url);
}

#[test]
fn an_empty_body_and_a_binary_body_arrive_intact() {
    let (url, seen) = serve_once(ok(""));
    meow_net::post_for(&url, &url, "text/plain", b"").unwrap();
    assert!(seen.recv().unwrap().body.is_empty());

    let bytes: Vec<u8> = (0..=255).collect();
    let (url, seen) = serve_once(ok("x"));
    meow_net::post_for(&url, &url, "application/octet-stream", &bytes).unwrap();
    assert_eq!(seen.recv().unwrap().body, bytes);
}

#[test]
fn a_303_redirect_reports_the_final_url_and_follows_with_get() {
    // The redirect target is another server (another port), reached by an absolute Location.
    let (target, second) = serve_once(ok("done"));
    let (redirecting, _seen) = serve_once(format!(
        "HTTP/1.1 303 See Other\r\nLocation: {target}/done\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    ));

    let (loaded, final_url) = meow_net::post_for(
        &redirecting,
        &format!("{redirecting}/form"),
        "text/plain",
        b"a",
    )
    .unwrap();

    assert_eq!(loaded.bytes, b"done");
    assert_eq!(final_url, format!("{target}/done"));
    assert!(second.recv().unwrap().request_line.starts_with("GET /done"));
}

#[test]
fn a_404_is_a_status_error_naming_the_url() {
    let (url, _seen) = serve_once(
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
    );
    let err = meow_net::post_for(&url, &url, "text/plain", b"a").unwrap_err();
    assert!(
        matches!(err, meow_net::NetError::Status { status: 404, .. }),
        "{err:?}"
    );
    assert!(err.to_string().contains(&url));
}

#[test]
fn the_response_cap_and_the_request_cap_hold() {
    let (url, _seen) = serve_once(ok("0123456789"));
    let err = meow_net::post_for_with_limit(&url, &url, "text/plain", b"a", 4).unwrap_err();
    assert!(
        matches!(err, meow_net::NetError::BodyTooLarge { limit: 4, .. }),
        "{err:?}"
    );
    assert!(err.to_string().contains(&url));

    // A request body over the cap is refused before anything is sent (no server needed).
    let err = meow_net::post_for_with_limit(
        "http://127.0.0.1:1/",
        "http://127.0.0.1:1/",
        "text/plain",
        b"12345",
        4,
    )
    .unwrap_err();
    assert!(
        matches!(err, meow_net::NetError::BodyTooLarge { limit: 4, .. }),
        "{err:?}"
    );
}

#[test]
fn an_unresolvable_host_is_a_dns_error() {
    let err = meow_net::post_for(
        "http://nonexistent.invalid/",
        "http://nonexistent.invalid/",
        "text/plain",
        b"a",
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            meow_net::NetError::Transport {
                source: ureq::Error::HostNotFound,
                ..
            }
        ),
        "{err:?}"
    );
}
