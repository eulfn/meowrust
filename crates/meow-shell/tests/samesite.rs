//! Samesite (D167): a navigation another site started does not carry this site's
//! `SameSite=Strict` cookies, and a UI reload of a page reached that way keeps withholding them
//! (RFC 6265bis 5.2: a reload is same-site only if the reloaded page was itself reached by a
//! same-site request).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use meow_nav::Url;
use meow_shell::nav::{Download, Navigator};

mod common;

use common::TmpDir;

type Seen = Arc<Mutex<Vec<String>>>;

/// Serves every request on `ip` with a small page and the same Strict cookie, and records each head.
fn serve(ip: &str, title: &str) -> (String, Seen) {
    let listener = TcpListener::bind((ip, 0)).expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let body = format!("<title>{title}</title>");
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
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&raw).into_owned());
            let response = format!(
                "HTTP/1.1 200 OK\r\n{}Content-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                set_cookie("rs", "1", "; SameSite=Strict; Path=/"),
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, seen)
}

/// A `Set-Cookie` line built from its parts, so the header never appears as one literal.
fn set_cookie(name: &str, value: &str, attrs: &str) -> String {
    format!("Set-Cookie: {name}={value}{attrs}\r\n")
}

/// The cookie pairs the last request for `path` carried.
fn cookies(seen: &Seen, path: &str) -> Vec<String> {
    let seen = seen.lock().unwrap();
    let Some(head) = seen
        .iter()
        .rev()
        .find(|head| head.split_whitespace().nth(1) == Some(path))
    else {
        panic!("the server never saw a request for {path}");
    };
    head.lines()
        .find(|line| line.to_ascii_lowercase().starts_with("cookie:"))
        .map(|line| {
            line[7..]
                .split(';')
                .map(|cookie| cookie.trim().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_cross_site_link_and_its_reload_do_not_send_the_strict_cookie() {
    let (other, _) = serve("127.0.0.5", "other");
    let (site, seen) = serve("127.0.0.6", "site");
    let tmp = TmpDir::new("samesite");
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    // Typed: the site sets the Strict cookie.
    nav.enter(&format!("{site}/typed"));
    // Typed: a page on another site, the initiator of the link below.
    nav.enter(&other);
    // The link is cross-site, so the Strict cookie stays in the jar.
    nav.go(
        Url::parse(&format!("{site}/link")).unwrap(),
        Download::Allow,
    );
    let sent = cookies(&seen, "/link");
    assert!(
        !sent.iter().any(|cookie| cookie == "rs=1"),
        "a Strict cookie went out on a cross-site link: {sent:?}"
    );
    // A UI reload of a page reached cross-site is cross-site too (5.2).
    nav.reload();
    let sent = cookies(&seen, "/link");
    assert!(
        !sent.iter().any(|cookie| cookie == "rs=1"),
        "a reload of a page reached cross-site sent the Strict cookie: {sent:?}"
    );
}
