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

/// Serves every request on `ip` with `answer(path)`, recording each head before it is answered.
fn serve_with(ip: &str, answer: impl Fn(&str) -> String + Send + 'static) -> (String, Seen) {
    let listener = TcpListener::bind((ip, 0)).expect("bind loopback");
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
            let path = String::from_utf8_lossy(&raw)
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .to_owned();
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&raw).into_owned());
            stream.write_all(answer(&path).as_bytes()).ok();
        }
    });
    (base, seen)
}

/// Serves every request on `ip` with a small page and the same Strict cookie, and records each head.
fn serve(ip: &str, title: &str) -> (String, Seen) {
    let body = format!("<title>{title}</title>");
    serve_with(ip, move |_| {
        format!(
            "HTTP/1.1 200 OK\r\n{}Content-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            set_cookie("rs", "1", "; SameSite=Strict; Path=/"),
            body.len(),
            body
        )
    })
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

/// A submit the `form-action` policy refuses never lands, so it must not change how the page still on
/// screen reloads: that page's own initiator stays the one its reload is judged by (5.2). Before the
/// fix the refused POST's landing reset it to "typed", and the reload sent the Strict cookie.
#[test]
fn a_refused_post_does_not_change_how_the_page_on_screen_reloads() {
    let (other, _) = serve("127.0.0.5", "other");
    let body = "<title>site</title>".to_owned();
    // The cross-site redirect target: the policy below refuses the hop, so it must never be asked.
    let target = format!("{other}/stolen");
    let (site, seen) = serve_with("127.0.0.6", move |path| match path {
        "/save" => format!(
            "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        _ => format!(
            "HTTP/1.1 200 OK\r\n{}Content-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            set_cookie("rs", "1", "; SameSite=Strict; Path=/"),
            body.len(),
            body
        ),
    });
    let tmp = TmpDir::new("samesite");
    let mut nav = Navigator::with_downloads(".".into(), tmp.path().to_path_buf());
    // Typed: the site sets the Strict cookie.
    nav.enter(&format!("{site}/typed"));
    // Typed: a page on another site, the initiator of the link below.
    nav.enter(&other);
    // The link is cross-site, so the Strict cookie stays in the jar and the reload must withhold it.
    nav.go(
        Url::parse(&format!("{site}/link")).unwrap(),
        Download::Allow,
    );
    // A POST the page allowed but whose 302 hop `form-action 'self'` refuses.
    let policy = meow_net::ScriptPolicy::parse("form-action 'self'");
    let page = nav.submit(
        &format!("{site}/link"),
        Url::parse(&format!("{site}/save")).unwrap(),
        "application/x-www-form-urlencoded",
        b"q=secret",
        Some(&policy),
    );
    assert!(page.refused, "the redirect off form-action landed");
    nav.reload();
    let sent = cookies(&seen, "/link");
    assert!(
        !sent.iter().any(|cookie| cookie == "rs=1"),
        "a reload after a refused POST sent the Strict cookie: {sent:?}"
    );
}
