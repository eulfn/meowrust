use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::common::TmpDir;

#[test]
fn read_file_returns_bytes() {
    let dir = TmpDir::new("meow-net");
    let path = dir.join("read.txt");
    std::fs::write(&path, b"<title>hi</title>").unwrap();

    let bytes = meow_net::read_file(path.to_str().unwrap()).unwrap();

    assert_eq!(bytes, b"<title>hi</title>");
}

#[test]
fn read_file_error_names_path() {
    let dir = TmpDir::new("meow-net");
    let path = dir.join("does-not-exist.txt");

    let err = meow_net::read_file(path.to_str().unwrap()).unwrap_err();

    let message = err.to_string();
    assert!(
        message.contains(path.to_str().unwrap()),
        "message does not name the path: {message}"
    );
}

#[test]
fn load_reads_paths_off_disk() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/pages/small.html");

    let loaded = meow_net::load(path.to_str().unwrap()).unwrap();

    assert_eq!(loaded.charset, None, "a file has no transport charset");
    let html = String::from_utf8(loaded.bytes).unwrap();
    assert!(
        html.contains("<title>meowrust bench: small</title>"),
        "unexpected page content"
    );
}

/// Answers exactly one request on a loopback socket with `response` and returns its URL.
fn serve_once(response: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();

        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }

        stream.write_all(response.as_bytes()).unwrap();
    });

    url
}

#[test]
fn fetch_returns_body_bytes() {
    let body = "hello from the bench";
    let url = serve_once(format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));

    let bytes = meow_net::fetch(&url).unwrap();

    assert_eq!(bytes, body.as_bytes());
}

#[test]
fn load_returns_the_content_type_charset() {
    for (header, expected) in [
        ("text/html; charset=windows-1252", Some("windows-1252")),
        ("text/html; charset=\"iso-8859-2\"", Some("iso-8859-2")),
        ("text/html", None),
    ] {
        let url = serve_once(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {header}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi"
        ));

        let loaded = meow_net::load(&url).unwrap();

        assert_eq!(loaded.bytes, b"hi");
        assert_eq!(loaded.charset.as_deref(), expected, "header: {header}");
    }
}

#[test]
fn load_fetches_an_uppercase_scheme() {
    let url = serve_once(
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi".to_owned(),
    );
    let url = url.replacen("http://", "HTTP://", 1);

    let loaded = meow_net::load(&url).unwrap();

    assert_eq!(loaded.bytes, b"hi");
}

#[test]
fn fetch_rejects_non_2xx() {
    let url = serve_once(
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
    );

    let err = meow_net::fetch(&url).unwrap_err();

    let message = err.to_string();
    assert!(
        message.contains(&url),
        "message does not name the URL: {message}"
    );
    assert!(
        message.contains("404"),
        "message does not name the status: {message}"
    );
}

/// The document path keeps an error response's body and status for the caller to render; `load`
/// and `fetch` keep R4 and still refuse the very same response.
#[test]
fn load_document_keeps_an_error_status_and_its_body() {
    let body = "<title>blocked</title><h1>no</h1>";
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            stream.write_all(response.as_bytes()).unwrap();
        }
    });

    let document = meow_net::load_document(&url).unwrap();
    assert_eq!(document.status, 403);
    assert_eq!(document.final_url, url);
    assert_eq!(document.loaded.bytes, body.as_bytes());
    assert_eq!(document.loaded.content_type.as_deref(), Some("text/html"));

    let err = meow_net::load(&url).unwrap_err().to_string();
    assert!(err.contains("403"), "R4 must still refuse it: {err}");
}

/// Runs `work` on its own thread and fails the test with a message if it has not finished within
/// `deadline`, so a fetch with no working timeout fails here instead of hanging the whole run (T13).
fn within<T: Send + 'static>(deadline: Duration, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(deadline).unwrap_or_else(|_| {
        panic!("the fetch did not return within {deadline:?}: no timeout fired")
    })
}

/// Accepts one connection and never writes a byte back.
fn silent_socket() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());

    thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
        thread::park();
    });

    url
}

#[test]
fn fetch_with_timeout_gives_up_on_a_silent_socket() {
    let url = silent_socket();

    let started = Instant::now();
    let target = url.clone();
    let err = within(Duration::from_secs(10), move || {
        meow_net::fetch_with_timeout(&target, Duration::from_millis(500)).unwrap_err()
    });
    let elapsed = started.elapsed();

    let message = err.to_string();
    assert!(
        message.contains(&url),
        "message does not name the URL: {message}"
    );
    assert!(
        message.contains("timed out"),
        "not worded as a timeout: {message}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "fetch hung rather than timing out: {elapsed:?}"
    );
    println!("silent socket: gave up after {elapsed:?}");
}

#[test]
fn fetch_with_timeout_gives_up_when_the_answer_is_late() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        thread::sleep(Duration::from_secs(2));
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi");
    });

    let started = Instant::now();
    let target = url.clone();
    let err = within(Duration::from_secs(10), move || {
        meow_net::fetch_with_timeout(&target, Duration::from_millis(500)).unwrap_err()
    });
    let elapsed = started.elapsed();

    assert!(
        err.to_string().contains(&url),
        "message does not name the URL: {err}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "fetch hung rather than timing out: {elapsed:?}"
    );
    println!("late answer: gave up after {elapsed:?}");
}

/// A 200 response whose body is `len` bytes of `'a'`.
fn response_of(len: usize) -> String {
    let body = "a".repeat(len);
    format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}")
}

#[test]
fn fetch_with_limit_rejects_a_body_over_the_cap() {
    let limit = 1024;
    let url = serve_once(response_of(limit * 4));

    let started = Instant::now();
    let err = meow_net::fetch_with_limit(&url, limit).unwrap_err();
    let elapsed = started.elapsed();

    let message = err.to_string();
    assert!(
        message.contains(&url),
        "message does not name the URL: {message}"
    );
    assert!(
        message.contains(&limit.to_string()),
        "message does not name the byte limit: {message}"
    );
    // `cargo test` has no timeout, so a wedged read would report nothing. With the cap in place the
    // call ends as soon as the limit is passed; this bound is the assertion that proves it did.
    assert!(
        elapsed < Duration::from_secs(10),
        "fetch did not return in time: {elapsed:?}"
    );
    println!("over cap: rejected after {elapsed:?}");
}

#[test]
fn fetch_with_limit_returns_a_body_under_the_cap() {
    let limit = 4096;
    let url = serve_once(response_of(limit / 4));

    let bytes = meow_net::fetch_with_limit(&url, limit).unwrap();

    assert_eq!(bytes, vec![b'a'; limit / 4]);
}

/// Real input, no network needed: `.invalid` never resolves (RFC 6761), with or without a network,
/// and the failed lookup must be a DNS error, not a generic transport one (review N1).
#[test]
fn a_failed_lookup_is_a_dns_error() {
    let err = meow_net::fetch("http://nonexistent.invalid/").unwrap_err();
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
    let msg = err.to_string();
    assert!(
        msg.contains("could not resolve") && msg.contains("nonexistent.invalid"),
        "{msg}"
    );
}

/// The `fetch()` contract (M6): a non-2xx status is a response with its headers and body, not an error.
/// The document paths keep raising it instead (that check is `Raw::success`, R4).
#[test]
fn fetch_page_keeps_a_404_as_a_response() {
    let url = serve_once(
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nX-Why: missing\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope"
            .into(),
    );

    let response = meow_net::fetch_page(
        &url,
        meow_net::PageRequest {
            url: &url,
            method: "GET",
            headers: &[],
            body: None,
            referrer_policy: Default::default(),
        },
    )
    .unwrap();

    assert_eq!(response.status, 404);
    assert_eq!(response.body, b"nope");
    assert!(
        response
            .headers
            .iter()
            .any(|(name, value)| name == "x-why" && value == "missing"),
        "{:?}",
        response.headers
    );
}

#[test]
fn fetch_page_refuses_a_get_with_a_body_and_an_unsupported_method() {
    let url = "http://127.0.0.1:1/";
    let body = meow_net::PageRequest {
        url,
        method: "GET",
        headers: &[],
        body: Some(("text/plain", b"x")),
        referrer_policy: Default::default(),
    };
    let get = meow_net::fetch_page(url, body).unwrap_err().to_string();
    assert!(get.contains("GET") && get.contains("body"), "{get}");

    let put = meow_net::PageRequest {
        url,
        method: "PUT",
        headers: &[],
        body: None,
        referrer_policy: Default::default(),
    };
    let unsupported = meow_net::fetch_page(url, put).unwrap_err().to_string();
    assert!(unsupported.contains("PUT"), "{unsupported}");
}

/// S1/B1: a page's `fetch()` may not leave the document's origin — the first request included, not
/// only a redirect. meow-js checks too, but a caller that forgets must still be refused here, before
/// anything is sent: the other origin must never see the request.
#[test]
fn fetch_page_refuses_a_cross_origin_request_before_it_is_sent() {
    let listener = TcpListener::bind("127.0.0.2:0").expect("bind");
    let url = format!("http://{}/steal", listener.local_addr().expect("addr"));
    let doc = "http://127.0.0.1:9/page";
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let saw = seen.clone();
    thread::spawn(move || {
        let Ok((mut socket, _)) = listener.accept() else {
            return;
        };
        saw.store(true, std::sync::atomic::Ordering::SeqCst);
        let response = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
        socket.write_all(response.as_bytes()).ok();
    });

    let err = meow_net::fetch_page(
        doc,
        meow_net::PageRequest {
            url: &url,
            method: "GET",
            headers: &[],
            body: None,
            referrer_policy: Default::default(),
        },
    )
    .expect_err("a cross-origin fetch()");

    assert!(err.to_string().contains("origin"), "{err}");
    assert!(
        !seen.load(std::sync::atomic::Ordering::SeqCst),
        "the request reached the other origin before it was refused"
    );
}

/// The connector chain the shell's agent is built from tries every resolved address: a dead IPv6
/// address ahead of a listening loopback server — the shape `www.gnu.org` has on a host with no
/// IPv6 route — must not end the request while the second address answers. The survey's gnu row
/// failed on such a host even though both A and AAAA were resolved.
#[test]
fn a_request_tries_every_resolved_address() {
    use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};

    /// Resolves every name to `[2001:db8::1]:1` and then to `second`, as a resolver with a dead
    /// IPv6 address first would.
    #[derive(Debug)]
    struct DeadV6Then(std::net::SocketAddr);

    impl Resolver for DeadV6Then {
        fn resolve(
            &self,
            _uri: &ureq::http::Uri,
            _config: &ureq::config::Config,
            _timeout: ureq::unversioned::transport::NextTimeout,
        ) -> Result<ResolvedSocketAddrs, ureq::Error> {
            let mut addrs = self.empty();
            addrs.push("[2001:db8::1]:1".parse().unwrap());
            addrs.push(self.0);
            Ok(addrs)
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let second = listener.local_addr().expect("addr");
    let served = thread::spawn(move || {
        let (mut socket, _) = listener.accept().expect("accept");
        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = socket.read(&mut buf).expect("read the request");
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }
        let response = "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nsecond";
        socket.write_all(response.as_bytes()).ok();
    });

    let agent = meow_net::agent_with_resolver(
        Duration::from_millis(200),
        Duration::from_secs(5),
        DeadV6Then(second),
    );
    let mut response = agent
        .get("http://two-addresses.test/")
        .call()
        .expect("the request did not fall through to the second address");
    assert_eq!(
        response.body_mut().read_to_string().expect("body"),
        "second",
        "the request did not land on the listening address"
    );
    served.join().expect("the server thread");
}
