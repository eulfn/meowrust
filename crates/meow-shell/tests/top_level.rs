//! N1: one rule for what a top-level response becomes. A startup target and a restored tab go
//! through `fetch_page`, which must make the same choice the window's own navigation makes: an
//! attachment is not rendered as a page in that site's origin (S11), and a 4xx HTML body is a page
//! with the status in its title (F011/3) rather than an untitled body.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use meow_shell::nav::fetch_page;

/// Serves one response on loopback with `headers` (each line already `Name: value`) and returns its URL.
fn serve(status: &str, headers: &str, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/page", listener.local_addr().unwrap());
    let answer = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        if let Ok((mut socket, _)) = listener.accept() {
            let mut request = [0u8; 2048];
            let _ = socket.read(&mut request);
            let _ = socket.write_all(answer.as_bytes());
        }
    });
    url
}

#[test]
fn fetch_page_refuses_an_attachment() {
    // Same URL in a tab is refused or saved (S11); startup and restore must not render the bytes as
    // a page with that origin's scripts and cookies.
    let url = serve(
        "200 OK",
        "Content-Type: text/html\r\nContent-Disposition: attachment; filename=\"report.html\"\r\n",
        "<!doctype html><title>report</title><p>private</p>",
    );

    let Err(error) = fetch_page(&url) else {
        panic!("an attachment is not a page to render");
    };

    assert!(
        error.contains("is a download; open it in a tab to save it"),
        "{error}"
    );
}

#[test]
fn fetch_page_titles_a_4xx_html_body_with_the_status() {
    let url = serve(
        "404 Not Found",
        "Content-Type: text/html; charset=utf-8\r\n",
        "<!doctype html><html><head><title>Missing</title></head><body><h1>no such page</h1></body></html>",
    );

    let fetched = fetch_page(&url).expect("the 404 body is a page");

    assert_eq!(fetched.status, 404);
    let doc = meow_shell::build_document(&fetched.html, &fetched.final_url, None);
    let label = meow_shell::page_label(&doc, &fetched.final_url);
    assert!(
        label.starts_with("HTTP 404"),
        "the title must name the status: {label}"
    );
    assert!(
        label.contains("Missing"),
        "the server's title survives: {label}"
    );
}
