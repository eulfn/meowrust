//! S3-hop and S4 (B1/B4, batch-4 review): the public-suffix cookie drop and the same-site check must
//! hold across a redirect, and the same-site check must use the Public Suffix List, not two labels.
//!
//! Routes the shared agent through a loopback proxy by setting `http_proxy` before the first request
//! (ureq's default `Proxy::try_from_env`), so `*.co.uk` and `*.github.io` names need no DNS. Each
//! test asserts the SAFE behaviour; on the pre-fix tree `s3_hop` and `s4_github_io` fail, while
//! `s3_control_direct` (the one-hop case the old drop already handled) passes.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;

/// Every proxied request: host, path, and the `Cookie` header it carried.
static SEEN: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

/// How many times `svc.example/r` was asked; the first answer is a redirect, later ones its own page.
static HOPPED: AtomicUsize = AtomicUsize::new(0);

// The `Set-Cookie` headers the cookie-overwrite cases (a-c) answer with. Names are unique to their test
// because the jar is process-wide.
const SET_A: &str = "Set-Cookie: ovr_a=apex; Path=/\r\n";
const SET_A_ATTACK: &str = "Set-Cookie: ovr_a=sub; Domain=example.com; Path=/\r\n";
const SET_B1: &str = "Set-Cookie: __Host-ovrb1=real; Secure; Path=/\r\n";
const SET_B1_ATTACK: &str = "Set-Cookie: __Host-ovrb1=evil; Domain=127.0.0.1; Path=/\r\n";
const SET_B2: &str = "Set-Cookie: __Host-ovrb2=real; Secure; Path=/\r\n";
const SET_B2_ATTACK: &str =
    "Set-Cookie: __Host-ovrb2=evil; Domain=127.0.0.1; Path=/; Max-Age=0\r\n";
const SET_C: &str = "Set-Cookie: ovr_c=secure; Secure; Path=/\r\n";
const SET_C_ATTACK: &str = "Set-Cookie: ovr_c=evil; Path=/\r\n";

/// The loopback port a redirect hop aims at, and how many requests that server took. The proxy
/// forwards to it the way a real one does, so a request the browser sent is a request this machine
/// took.
static HOP_TARGET: AtomicU16 = AtomicU16::new(0);
static HOP_HITS: AtomicUsize = AtomicUsize::new(0);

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
    // A real forward proxy: a request the browser sends for a loopback target is dialled, so the
    // target server can say whether this machine was asked at all.
    if host == "127.0.0.1"
        && path == "/x"
        && let Ok(mut target) = TcpStream::connect(("127.0.0.1", HOP_TARGET.load(Ordering::SeqCst)))
    {
        let _ =
            target.write_all(b"GET /x HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        let mut answer = Vec::new();
        let _ = target.read_to_end(&mut answer);
        let _ = s.write_all(&answer);
        return;
    }
    let out = match (host.as_str(), path.as_str()) {
        ("news.example", "/hop") => format!(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{}/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            HOP_TARGET.load(Ordering::SeqCst)
        ),
        ("evil.co.uk" | "attacker.github.io", "/hop") => {
            let suffix = host.split_once('.').unwrap().1;
            resp(
                "302 Found",
                &format!(
                    "Location: /middle\r\nSet-Cookie: toss_hop=1; Domain={suffix}; Path=/\r\nSet-Cookie: ordinary_hop=1; Path=/\r\n"
                ),
                "",
            )
        }
        ("evil.co.uk", "/middle") => resp("302 Found", "Location: http://bank.co.uk/b\r\n", ""),
        ("attacker.github.io", "/middle") => {
            resp("302 Found", "Location: http://victim.github.io/b\r\n", "")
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
        // Case (a): the apex files a host-only cookie; a sibling subdomain sets a `Domain=` cookie of
        // the same name, which `cookie_store` keys identically to the host-only one.
        ("example.com", "/a/set") => resp("200 OK", SET_A, "<p>x"),
        ("x.example.com", "/a/attack") => resp("200 OK", SET_A_ATTACK, "<p>x"),
        // Case (b): `127.0.0.1` is a secure origin to `cookie_store` even over http (loopback), so the
        // `Secure` cookie the prefix rule protects is actually sent and can be observed here.
        ("127.0.0.1", "/b1/set") => resp("200 OK", SET_B1, "<p>x"),
        ("127.0.0.1", "/b1/attack") => resp("200 OK", SET_B1_ATTACK, "<p>x"),
        ("127.0.0.1", "/b2/set") => resp("200 OK", SET_B2, "<p>x"),
        ("127.0.0.1", "/b2/attack") => resp("200 OK", SET_B2_ATTACK, "<p>x"),
        // Case (c): a secure cookie, then the same site over http setting a non-secure one of the same
        // name. If the http one wins it is sent (it is not Secure); if the Secure one is kept, nothing
        // is sent over http.
        ("example.com", "/c/set") => resp("200 OK", SET_C, "<p>x"),
        ("example.com", "/c/attack") => resp("200 OK", SET_C_ATTACK, "<p>x"),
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
    for (source, target) in [
        ("evil.co.uk", "bank.co.uk"),
        ("attacker.github.io", "victim.github.io"),
    ] {
        meow_net::load_document(&format!("http://{source}/hop")).unwrap();
        let middle = cookie_sent(source, "/middle");
        assert!(
            middle.contains("ordinary_hop=1"),
            "{source} received: {middle}"
        );
        assert!(!middle.contains("toss_hop"), "{source} received: {middle}");
        let final_cookie = cookie_sent(target, "/b");
        assert!(
            !final_cookie.contains("toss_hop"),
            "{target} received: {final_cookie}"
        );
        assert!(!meow_net::document_cookie(&format!("http://{source}/")).contains("toss_hop"));
    }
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

/// A loopback server for the hop to reach: a request that gets here is a request this machine took.
fn loopback_target() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            HOP_HITS.fetch_add(1, Ordering::SeqCst);
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    port
}

/// A page-started top-level navigation is judged on every hop, and behind a proxy the hop's name is
/// the only thing judged at all (the proxy resolves it, and the connection is to the proxy): a public
/// page answered 302 towards a loopback address must be refused by name, and this machine is never
/// asked.
#[test]
fn a_proxied_redirect_hop_cannot_carry_a_page_started_navigation_to_this_machine() {
    proxy();
    HOP_TARGET.store(loopback_target(), Ordering::SeqCst);
    let refused =
        meow_net::document_download_from(Some("http://news.example/"), "http://news.example/hop")
            .err()
            .expect("a public page's redirect hop to a loopback address was followed")
            .to_string();
    assert!(
        refused.contains("may not reach this machine or the local network"),
        "refused for another reason: {refused}"
    );
    assert_eq!(HOP_HITS.load(Ordering::SeqCst), 0, "this machine was asked");
}

/// A host-only cookie and a `Domain=` cookie of the same name are two cookies to a browser, but
/// `cookie_store` 0.22.1 files both under one `(domain, path, name)` key. A sibling subdomain that sends
/// `ovr_a=sub; Domain=example.com` must not replace the apex's host-only `ovr_a`.
#[test]
fn a_domain_cookie_from_a_subdomain_leaves_the_apex_host_only_cookie_alone() {
    proxy();
    meow_net::load_document("http://example.com/a/set").unwrap();
    meow_net::load_document("http://x.example.com/a/attack").unwrap();
    meow_net::load_document("http://example.com/a/me").unwrap();
    let c = cookie_sent("example.com", "/a/me");
    assert!(
        c.contains("ovr_a=apex"),
        "a subdomain's Domain= cookie replaced the apex's host-only one: {c}"
    );
}

/// A `Set-Cookie` the `__Host-` prefix refuses is ignored, not an instruction to delete the valid cookie
/// it replaced. `drop_prefixed_cookies` removed the entry the refused header had just overwritten, which
/// logged the user out. `127.0.0.1` is a secure origin to `cookie_store` even over http, so the `Secure`
/// cookie is sent and its survival is visible.
#[test]
fn a_refused_host_prefix_cookie_does_not_log_the_user_out() {
    proxy();
    meow_net::load_document("http://127.0.0.1/b1/set").unwrap();
    meow_net::load_document("http://127.0.0.1/b1/attack").unwrap();
    meow_net::load_document("http://127.0.0.1/b1/me").unwrap();
    let c = cookie_sent("127.0.0.1", "/b1/me");
    assert!(
        c.contains("__Host-ovrb1=real"),
        "a refused __Host- cookie deleted the valid one: {c}"
    );
    assert!(
        !c.contains("__Host-ovrb1=evil"),
        "the refused __Host- cookie was planted: {c}"
    );
}

/// The same, with `Max-Age=0`: an expired refused cookie makes `cookie_store` expire the valid one
/// instead of replacing it, and the prefix drop then deleted it — the same forced logout.
#[test]
fn a_refused_host_prefix_cookie_with_max_age_zero_does_not_log_the_user_out() {
    proxy();
    meow_net::load_document("http://127.0.0.1/b2/set").unwrap();
    meow_net::load_document("http://127.0.0.1/b2/attack").unwrap();
    meow_net::load_document("http://127.0.0.1/b2/me").unwrap();
    let c = cookie_sent("127.0.0.1", "/b2/me");
    assert!(
        c.contains("__Host-ovrb2=real"),
        "a refused Max-Age=0 __Host- cookie expired the valid one: {c}"
    );
    assert!(
        !c.contains("__Host-ovrb2=evil"),
        "the refused __Host- cookie was planted: {c}"
    );
}

/// "Leave secure cookies alone" (6265bis 5.4): a response over http must not overwrite a `Secure` cookie.
/// `cookie_store` has no such check. If the http response wins, its non-secure `ovr_c=evil` is the cookie
/// sent over http; if the `Secure` one is kept, nothing is sent over http at all.
#[test]
fn an_http_response_cannot_overwrite_a_secure_cookie() {
    proxy();
    meow_net::load_document("http://example.com/c/set").unwrap();
    meow_net::load_document("http://example.com/c/attack").unwrap();
    meow_net::load_document("http://example.com/c/me").unwrap();
    let c = cookie_sent("example.com", "/c/me");
    assert!(
        !c.contains("ovr_c=evil"),
        "an http response overwrote a Secure cookie: {c}"
    );
}
