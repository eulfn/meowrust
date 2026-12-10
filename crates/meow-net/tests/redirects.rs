//! S1/S2 (B1, batch-4 review): a redirect may not smuggle another site's cookies. A page's `fetch()`
//! that is redirected to another origin is a network error, and a sub-resource redirect re-picks the
//! agent for every hop, so a hop to a third-party site carries no cookies.
//!
//! Each test asserts the SAFE behaviour; on the pre-fix tree every one fails, because ureq follows
//! the redirect inside `call()` on the first agent it was given.
//! Needs `127.0.0.2` on loopback (standard on Linux) so the attacker and the victim are different
//! sites without DNS.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

/// An HTTP/1.1 response with a body and `Content-Type: text/plain`.
fn resp(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Serve every connection with `respond(path, cookie_header)` until the process exits; returns the
/// base URL.
fn serve(ip: &str, respond: impl Fn(&str, &str) -> String + Send + 'static) -> String {
    let listener = TcpListener::bind(format!("{ip}:0")).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let cookie = head
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("cookie:"))
                .map(|l| l[7..].trim().to_owned())
                .unwrap_or_default();
            let _ = stream.write_all(respond(&path, &cookie).as_bytes());
        }
    });
    base
}

/// Victim on 127.0.0.1 sets a Strict session on a top-level visit; the attacker on 127.0.0.2 answers
/// every request with a 302 to the victim's `/account`, which echoes whatever cookie it was sent.
fn setup() -> String {
    let victim = serve("127.0.0.1", |path, cookie| match path {
        "/login" => {
            let set = "SECRET42=1; HttpOnly; SameSite=Strict";
            resp("200 OK", &format!("Set-Cookie: {set}\r\n"), "logged in")
        }
        _ => resp(
            "200 OK",
            "",
            &format!("private data for [cookie: {cookie}]"),
        ),
    });
    let to = format!("{victim}/account");
    let attacker = serve("127.0.0.2", move |_, _| {
        resp("302 Found", &format!("Location: {to}\r\n"), "")
    });
    meow_net::load_document(&format!("{victim}/login")).unwrap();
    attacker
}

#[test]
fn a_fetch_redirect_cannot_read_another_site_with_its_cookies() {
    let attacker = setup();
    let url = format!("{attacker}/r");
    let got = meow_net::fetch_page(
        &format!("{attacker}/page"),
        meow_net::PageRequest {
            url: &url,
            method: "GET",
            headers: &[],
            body: None,
        },
    );
    let err = got.expect_err("a fetch() must not follow a redirect off its origin");
    let text = err.to_string();
    assert!(
        text.contains("leaves the request's origin"),
        "the fetch failed for another reason: {text}"
    );
}

#[test]
fn a_subresource_redirect_does_not_carry_the_victims_cookie() {
    let attacker = setup();
    let bytes = meow_net::fetch_for(&format!("{attacker}/page"), &format!("{attacker}/r"))
        .expect("a sub-resource redirect is followed");
    let body = String::from_utf8_lossy(&bytes);
    assert!(
        body.contains("[cookie: ]"),
        "the hop to the victim must be made, without a cookie: {body}"
    );
}
