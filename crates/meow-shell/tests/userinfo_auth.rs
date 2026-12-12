//! A typed `user:pass@host/` address is how this browser reaches an HTTP Basic site: ureq makes the
//! `Authorization` header from the request URI. That capability must survive; only the recorded and
//! shown URL loses the credentials (D154, corrected).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use meow_shell::nav::Navigator;
use meow_shell::store::Store;

const BODY: &str = "<!doctype html><title>basic</title><p>private</p>";

/// Serves one response on loopback and returns its URL and the request head that arrived.
fn serve(status: &str, content_type: &str, body: &'static str) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/private", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut head = Vec::new();
            let mut buf = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buf[..n]),
                }
            }
            let _ = socket.write_all(answer.as_bytes());
            tx.send(String::from_utf8_lossy(&head).into_owned()).ok();
        }
    });
    (base, rx)
}

fn with_userinfo(url: &str) -> String {
    url.replacen("http://", "http://user:pass@", 1)
}

fn asserts_basic_auth(head: &str) {
    assert!(
        head.lines().any(|line| {
            line.to_ascii_lowercase().starts_with("authorization: ")
                && line.contains("Basic dXNlcjpwYXNz")
        }),
        "the typed credentials became a Basic header: {head}"
    );
}

#[test]
fn a_typed_userinfo_url_sends_basic_auth_but_records_no_password() {
    let (base, heads) = serve("200 OK", "text/html; charset=utf-8", BODY);
    let mut nav = Navigator::without_downloads(std::env::temp_dir());
    let page = nav.enter(&with_userinfo(&base));
    assert!(!page.failed, "{}", page.html);

    asserts_basic_auth(
        &heads
            .recv_timeout(Duration::from_secs(2))
            .expect("the request arrived"),
    );

    let root: PathBuf = std::env::temp_dir().join(format!("meow-basic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = Store::for_data_home(&root);
    store.record_visit(&page.url, "basic");
    let history = std::fs::read_to_string(root.join("meowrust/history.tsv")).expect("history");
    assert!(history.contains("/private"), "{history}");
    assert!(!history.contains("pass@"), "{history}");
    assert!(!page.url.contains("pass@"), "{}", page.url);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_failed_basic_auth_load_keeps_the_password_out_of_the_error_page() {
    let (base, heads) = serve("404 Not Found", "text/plain", "no such page");
    let mut nav = Navigator::without_downloads(std::env::temp_dir());
    let page = nav.enter(&with_userinfo(&base));
    assert!(page.failed, "{}", page.html);
    asserts_basic_auth(
        &heads
            .recv_timeout(Duration::from_secs(2))
            .expect("the request arrived"),
    );
    assert!(page.html.contains("/private"), "{}", page.html);
    assert!(!page.html.contains("pass@"), "{}", page.html);
    assert!(!page.url.contains("pass@"), "{}", page.url);
}
