//! N1: a server's 4xx body must not be able to panic the navigator.
//!
//! `status_title` (D63's 4xx-body feature) slices the document between the `>` that opens `<title`
//! and the first `</title`. When a body puts `</title` before that `>` — `<title </title>` — the
//! slice runs backwards and panics, which the panic hook turns into an exit of the whole browser.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

use meow_shell::nav::{Navigator, status_title};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("meow-n1-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn response(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Serves `body` as a `text/html` response to every request; returns the base URL.
fn serve(body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let body = body.to_owned();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                continue;
            }
            let reply = response("404 Not Found", "Content-Type: text/html\r\n", &body);
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    base
}

#[test]
fn a_status_title_whose_end_tag_comes_before_its_gt_does_not_panic() {
    let r = std::panic::catch_unwind(|| status_title("<title </title>", 404));
    assert!(r.is_ok(), "status_title panicked on `<title </title>`");
}

#[test]
fn a_404_body_cannot_crash_the_navigator() {
    let base = serve("<html><head><title </title></head><body>gone</body></html>");
    let mut nav = Navigator::with_downloads(".".into(), temp_dir("n1"));
    let page = nav.enter(&format!("{base}/404"));
    assert!(page.html.contains("gone"), "{}", page.html);
}
