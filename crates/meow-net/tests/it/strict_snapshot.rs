//! A cross-site navigation carries the cookies the jar would send less the `SameSite=Strict` ones,
//! wherever a cookie is filed: under a `Path` it names, under the default path of the URL that set it,
//! or under a parent of the request's path. Since a cross-site hop withholds `SameSite=Strict` cookies
//! in a jar of its own, a cookie the pre-request snapshot misses is one the hop does not send, never
//! one it sends unwithheld; these pin that for the shapes the old snapshot hole named.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

type Seen = Arc<Mutex<Vec<String>>>;

fn serve_on(ip: &str, respond: impl Fn(&str) -> String + Send + 'static) -> (String, Seen) {
    let listener = TcpListener::bind((ip, 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let response = respond(&path);
            log.lock().unwrap().push(head);
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, seen)
}

fn ok(extra_headers: &str) -> String {
    format!("HTTP/1.1 200 OK\r\n{extra_headers}Content-Length: 2\r\nConnection: close\r\n\r\nok")
}

fn cookies_sent(seen: &Seen, path: &str) -> Vec<String> {
    let seen = seen.lock().unwrap();
    let head = seen
        .iter()
        .rev()
        .find(|h| h.split_whitespace().nth(1) == Some(path))
        .unwrap_or_else(|| panic!("the server never saw a request for {path}"));
    head.lines()
        .find(|l| l.to_ascii_lowercase().starts_with("cookie:"))
        .map(|l| l[7..].split(';').map(|c| c.trim().to_owned()).collect())
        .unwrap_or_default()
}

/// Sets each cookie from `set_path`, makes a cross-site navigation to `to`, and returns what it sent,
/// then what a typed load of `to` sends afterwards.
fn cross_site_then_typed(
    ip: &str,
    set_path: &'static str,
    headers: &'static str,
    to: &str,
) -> (Vec<String>, Vec<String>) {
    let (base, seen) = serve_on(ip, move |path| {
        if path == set_path {
            ok(headers)
        } else {
            ok("")
        }
    });
    meow_net::load_document(&format!("{base}{set_path}")).unwrap();
    meow_net::load_document_from(Some("http://attacker.example/page"), &format!("{base}{to}"))
        .unwrap();
    let cross = cookies_sent(&seen, to);
    meow_net::load_document(&format!("{base}{to}")).unwrap();
    let typed = cookies_sent(&seen, to);
    (cross, typed)
}

/// The orchestrator's shape: a Strict cookie that names `Path=/a/b`, a cross-site hop to `/a/b/c`.
#[test]
fn a_strict_cookie_with_its_own_path_is_withheld_below_it() {
    let (cross, typed) = cross_site_then_typed(
        "127.0.0.41",
        "/elsewhere/set",
        "Set-Cookie: sp_strict=1; SameSite=Strict; Path=/a/b\r\nSet-Cookie: sp_lax=1; SameSite=Lax; Path=/a/b\r\n",
        "/a/b/c",
    );
    assert!(!cross.iter().any(|c| c == "sp_strict=1"), "{cross:?}");
    assert!(cross.iter().any(|c| c == "sp_lax=1"), "{cross:?}");
    assert!(typed.iter().any(|c| c == "sp_strict=1"), "{typed:?}");
}

/// No `Path`: filed under the setting URL's directory, which the request's own default path does not
/// name. The Lax one beside it still goes, so the hop does not simply drop the directory.
#[test]
fn a_strict_cookie_under_its_setters_directory_is_withheld() {
    let (cross, typed) = cross_site_then_typed(
        "127.0.0.42",
        "/a/b/set",
        "Set-Cookie: sd_strict=1; SameSite=Strict\r\nSet-Cookie: sd_lax=1; SameSite=Lax\r\n",
        "/a/b/c/d",
    );
    assert!(!cross.iter().any(|c| c == "sd_strict=1"), "{cross:?}");
    assert!(cross.iter().any(|c| c == "sd_lax=1"), "{cross:?}");
    assert!(typed.iter().any(|c| c == "sd_strict=1"), "{typed:?}");
}

/// A `Path` deeper than the request's directory but still matching it (`/a/b/c` for `/a/b/c`).
#[test]
fn a_strict_cookie_whose_path_is_the_request_path_is_withheld() {
    let (cross, typed) = cross_site_then_typed(
        "127.0.0.43",
        "/set",
        "Set-Cookie: se_strict=1; SameSite=Strict; Path=/a/b/c\r\nSet-Cookie: se_lax=1; SameSite=Lax; Path=/a/b/c\r\n",
        "/a/b/c",
    );
    assert!(!cross.iter().any(|c| c == "se_strict=1"), "{cross:?}");
    assert!(cross.iter().any(|c| c == "se_lax=1"), "{cross:?}");
    assert!(typed.iter().any(|c| c == "se_strict=1"), "{typed:?}");
}
