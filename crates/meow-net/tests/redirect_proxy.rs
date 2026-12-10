//! S3-hop and S4 (B1/B4, batch-4 review): the public-suffix cookie drop and the same-site check must
//! hold across a redirect, and the same-site check must use the Public Suffix List, not two labels.
//!
//! Routes the shared agent through a loopback proxy by setting `http_proxy` before the first request
//! (ureq's default `Proxy::try_from_env`), so `*.co.uk` and `*.github.io` names need no DNS. Each
//! test asserts the SAFE behaviour; on the pre-fix tree `s3_hop` and `s4_github_io` fail, while
//! `s3_control_direct` (the one-hop case the old drop already handled) passes.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;

/// Every proxied request: host, path, and the `Cookie` header it carried.
static SEEN: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

/// How many times `svc.example/r` was asked; the first answer is a redirect, later ones its own page.
static HOPPED: AtomicUsize = AtomicUsize::new(0);

fn read_head(s: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match s.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&head).into_owned()
}

fn header(head: &str, name: &str) -> String {
    head.lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
        .unwrap_or_default()
}

fn resp(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn handle(mut s: TcpStream) {
    let mut head = read_head(&mut s);
    if head.starts_with("CONNECT") {
        let _ = s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n");
        head = read_head(&mut s);
    }
    let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let path = match target.strip_prefix("http://") {
        Some(rest) => rest
            .find('/')
            .map_or("/".to_owned(), |i| rest[i..].to_owned()),
        None => target,
    };
    let host = header(&head, "host")
        .split(':')
        .next()
        .unwrap_or("")
        .to_owned();
    if let Ok(len) = header(&head, "content-length").parse::<usize>() {
        let mut body = vec![0; len];
        let _ = s.read_exact(&mut body);
    }
    SEEN.lock()
        .unwrap()
        .push((host.clone(), path.clone(), header(&head, "cookie")));
    let out = match (host.as_str(), path.as_str()) {
        ("evil.co.uk", "/hop") => {
            let set = "toss_hop=1; Domain=co.uk; Path=/";
            resp(
                "302 Found",
                &format!("Location: http://evil.co.uk/land\r\nSet-Cookie: {set}\r\n"),
                "",
            )
        }
        // A space before `=` in the attribute name: the jar's own parser trims it, a hand-rolled
        // one does not, so the drop has to read the cookie the same way the jar stored it (R1).
        ("evil.co.uk", "/ws") => resp(
            "200 OK",
            "Set-Cookie: toss_ws=1; Domain =co.uk; Path=/\r\n",
            "<p>x",
        ),
        // The same mismatch on `Path`, with the suffix domain the drop has to look at: the drop
        // computes the default path, so `remove` misses the key the jar stored.
        ("evil.co.uk", "/wsp") => resp(
            "200 OK",
            "Set-Cookie: toss_wsp=1; Domain=co.uk; Path =/x\r\n",
            "<p>x",
        ),
        ("evil.co.uk", "/direct") => {
            let set = "toss_direct=1; Domain=co.uk; Path=/";
            resp("200 OK", &format!("Set-Cookie: {set}\r\n"), "<p>x")
        }
        // R5: the first request redirects to another site, every later one answers for itself, so a
        // second load shows which URL's response the cache filed.
        ("svc.example", "/r") => {
            if HOPPED.fetch_add(1, Ordering::SeqCst) == 0 {
                resp("302 Found", "Location: http://cdn.example/data\r\n", "")
            } else {
                resp("200 OK", "", "<p>A-OWN</p>")
            }
        }
        ("cdn.example", "/data") => {
            resp("200 OK", "Cache-Control: max-age=60\r\n", "<p>V-SECRET</p>")
        }
        ("victim.github.io", "/login") => {
            let set = "SECRET42=1; HttpOnly; SameSite=Strict";
            resp("200 OK", &format!("Set-Cookie: {set}\r\n"), "<p>in")
        }
        _ => resp("200 OK", "", "<p>ok"),
    };
    let _ = s.write_all(out.as_bytes());
}

/// Start the fake proxy once and point the process's `http_proxy` at it, before any agent is built.
fn proxy() {
    static P: OnceLock<()> = OnceLock::new();
    P.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for s in listener.incoming().flatten() {
                thread::spawn(move || handle(s));
            }
        });
        // Setting the environment is `unsafe` in edition 2024, and this must happen before the
        // process builds its first agent (the `AGENT` OnceLock). It is set once, before any request.
        unsafe {
            for k in [
                "ALL_PROXY",
                "all_proxy",
                "HTTPS_PROXY",
                "https_proxy",
                "NO_PROXY",
                "no_proxy",
            ] {
                std::env::remove_var(k);
            }
            std::env::set_var("http_proxy", &addr);
            std::env::set_var("HTTP_PROXY", &addr);
        }
    });
}

/// The `Cookie` header the proxy last saw for `host` + `path`.
fn cookie_sent(host: &str, path: &str) -> String {
    SEEN.lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(h, p, _)| h == host && p == path)
        .map(|(_, _, c)| c.clone())
        .unwrap_or_else(|| panic!("the proxy never saw {host}{path}: {:?}", SEEN.lock()))
}

#[test]
fn s3_control_direct_public_suffix_cookie_is_dropped() {
    proxy();
    meow_net::load_document("http://evil.co.uk/direct").unwrap();
    meow_net::load_document("http://bank.co.uk/a").unwrap();
    let c = cookie_sent("bank.co.uk", "/a");
    assert!(!c.contains("toss_direct"), "bank.co.uk received: {c}");
}

#[test]
fn s3_hop_a_redirect_cannot_toss_a_public_suffix_cookie() {
    proxy();
    meow_net::load_document("http://evil.co.uk/hop").unwrap();
    meow_net::load_document("http://bank.co.uk/b").unwrap();
    let c = cookie_sent("bank.co.uk", "/b");
    assert!(!c.contains("toss_hop"), "bank.co.uk received: {c}");
}

#[test]
fn s4_github_io_a_cross_site_post_carries_no_cookie() {
    proxy();
    meow_net::load_document("http://victim.github.io/login").unwrap();
    let _ = meow_net::post_for(
        "http://attacker.github.io/page",
        "http://victim.github.io/transfer",
        "application/x-www-form-urlencoded",
        b"to=attacker",
    );
    let c = cookie_sent("victim.github.io", "/transfer");
    assert!(
        !c.contains("SECRET42"),
        "attacker.github.io's POST carried: {c}"
    );
}

/// R1 (batch-5 review): the jar stores `Domain =co.uk` as a suffix cookie (its parser trims the
/// attribute name), so the drop must see it too.
#[test]
fn a_space_before_the_domain_equals_cannot_toss_a_public_suffix_cookie() {
    proxy();
    meow_net::load_document("http://evil.co.uk/ws").unwrap();
    meow_net::load_document("http://bank.co.uk/c").unwrap();
    let c = cookie_sent("bank.co.uk", "/c");
    assert!(!c.contains("toss_ws"), "bank.co.uk received: {c}");
}

/// R1 (batch-5 review): the same mismatch on `Path` left the suffix cookie in the jar under its
/// real path while the drop removed a path that was never stored.
#[test]
fn a_space_before_the_path_equals_cannot_keep_a_public_suffix_cookie() {
    proxy();
    meow_net::load_document("http://evil.co.uk/wsp").unwrap();
    meow_net::load_document("http://bank.co.uk/x/y").unwrap();
    let c = cookie_sent("bank.co.uk", "/x/y");
    assert!(!c.contains("toss_wsp"), "bank.co.uk received: {c}");
}

/// R5 (batch-5 review): the cache filed `cdn.example`'s response under the URL that redirected to it,
/// so a second load of that URL was answered from the other site's body without asking its origin at
/// all. The review shipped no probe for this one; the harness above is the one its appendix uses.
#[test]
fn a_redirected_response_is_not_cached_under_the_url_that_redirected() {
    proxy();
    let first = meow_net::load_document("http://svc.example/r").unwrap();
    let body = String::from_utf8_lossy(&first.loaded.bytes);
    assert!(
        body.contains("V-SECRET"),
        "the redirect must be followed: {body}"
    );
    let second = meow_net::load_document("http://svc.example/r").unwrap();
    let body = String::from_utf8_lossy(&second.loaded.bytes);
    assert!(
        body.contains("A-OWN"),
        "svc.example/r was answered with another site's cached body: {body}"
    );
}
