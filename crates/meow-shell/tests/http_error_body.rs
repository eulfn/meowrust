//! F011 failure 3: a 4xx/5xx HTML response is a page, not a dead end. The server's body is shown,
//! with the status in the document title; a transport failure or a non-HTML body still fails.

use std::net::TcpListener;
use std::process::Command;
use std::thread;

use meow_shell::nav::Navigator;

mod common;

use common::TmpDir;

const BIN: &str = env!("CARGO_BIN_EXE_meow-shell");

/// Answers one request with `status_line`, `Content-Type` and `body`, and returns its URL.
fn serve(status_line: &str, content_type: &str, body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/blocked", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        use std::io::{Read, Write};
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    url
}

#[test]
fn a_403_html_body_becomes_the_page_with_the_status_in_the_title() {
    let tmp = TmpDir::new("error-body");
    let url = serve(
        "403 Forbidden",
        "text/html; charset=utf-8",
        "<!doctype html><html><head><title>Server says no</title></head>\
         <body><h1>Access denied by the server</h1></body></html>",
    );
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let page = nav.enter(&url);

    assert!(
        !page.failed,
        "the 403 body should be the page: {}",
        page.html
    );
    assert!(
        page.html.contains("Access denied by the server"),
        "the server's own body must survive: {}",
        page.html
    );
    let doc = meow_shell::build_document(&page.html, &page.target, None);
    let label = meow_shell::page_label(&doc, &page.url);
    assert!(
        label.contains("403"),
        "the status must be in the title: {label}"
    );
    assert!(
        label.contains("Server says no"),
        "the server's title must survive: {label}"
    );
}

#[test]
fn a_500_body_without_a_title_gets_the_status_added() {
    let tmp = TmpDir::new("error-body");
    let url = serve(
        "500 Internal Server Error",
        "text/html",
        "<html><body><p>the server broke</p></body></html>",
    );
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let page = nav.enter(&url);

    assert!(!page.failed, "{}", page.html);
    let doc = meow_shell::build_document(&page.html, &page.target, None);
    let label = meow_shell::page_label(&doc, &page.url);
    assert!(
        label.contains("500"),
        "the status must be in the title: {label}"
    );
    assert!(page.html.contains("the server broke"), "{}", page.html);
}

#[test]
fn a_non_html_error_body_is_still_an_error() {
    let tmp = TmpDir::new("error-body");
    let url = serve("403 Forbidden", "text/plain", "Access denied");
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    let page = nav.enter(&url);

    assert!(
        page.failed,
        "a non-HTML error body must fail: {}",
        page.html
    );
    assert!(
        page.html.contains("403"),
        "the error page must name the status: {}",
        page.html
    );
    assert!(
        !page.html.contains("Access denied</pre>"),
        "the non-HTML body must not become the page: {}",
        page.html
    );
}

/// The survey's repro is the startup path: `meow-shell --frames 2 <url>`. With no compositor the
/// run cannot paint, but it must get past the load into the adapter probe, and say it is showing
/// the body. Before the fix it stopped at `HTTP status 403` and never probed an adapter.
#[test]
fn the_startup_path_gets_past_a_403_html_response() {
    let url = serve(
        "403 Forbidden",
        "text/html",
        "<!doctype html><title>blocked</title><h1>server body</h1>",
    );
    let output = Command::new(BIN)
        .arg("--frames")
        .arg("2")
        .arg(&url)
        .env("WGPU_BACKEND", "metal")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()
        .expect("spawn meow-shell");
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains("showing the response body"),
        "the 403 body should be shown instead of refused: {stderr}"
    );
    assert!(
        stderr.contains("no usable wgpu adapter:"),
        "the run must reach the adapter probe, not stop at the status: {stderr}"
    );
}
