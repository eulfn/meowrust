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
use std::sync::{Arc, Mutex};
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
            referrer_policy: Default::default(),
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

/// What the loopback server saw on one connection: the request line, its Content-Type, its `Origin`
/// and its body.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Recorded {
    line: String,
    content_type: String,
    origin: String,
    body: String,
}

/// Like [`serve`], but records each request line and body for the redirect-method tests.
fn serve_recording(
    ip: &str,
    respond: impl Fn(&Recorded) -> String + Send + 'static,
) -> (String, Arc<Mutex<Vec<Recorded>>>) {
    let listener = TcpListener::bind(format!("{ip}:0")).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&log);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            // Read the head and every byte the declared Content-Length promises, even if ureq splits
            // them over writes; the small bodies here fit in one chunk, but the loop keeps the proof
            // honest if they do not.
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                    continue;
                };
                let head = String::from_utf8_lossy(&buf[..at]);
                let expected = head
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
                    .and_then(|l| l[15..].trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if buf.len() >= at + 4 + expected {
                    break;
                }
            }
            let raw = String::from_utf8_lossy(&buf);
            let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
            let header = |name: &str| {
                head.lines()
                    .find(|l| l.to_ascii_lowercase().starts_with(name))
                    .map(|l| l[name.len()..].trim().to_owned())
                    .unwrap_or_default()
            };
            let record = Recorded {
                line: head.lines().next().unwrap_or("").to_owned(),
                content_type: header("content-type:"),
                origin: header("origin:"),
                body: body.to_owned(),
            };
            let answer = respond(&record);
            seen.lock().unwrap().push(record);
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    (base, log)
}

/// A form POST answered by `status` with a redirect: check what method, content type and body the
/// second hop actually carries, as recorded by the server on the wire. `policy` is the submitting
/// document's `form-action`, judged on every hop.
fn check_post_redirect(status: &str, keeps_post: bool, policy: Option<&meow_net::ScriptPolicy>) {
    let status = status.to_owned();
    let (base, seen) = serve_recording("127.0.0.1", move |record| {
        match record.line.split_whitespace().nth(1).unwrap_or("/") {
            "/first" => resp(&status, "Location: /final\r\n", ""),
            _ => resp("200 OK", "", "arrived"),
        }
    });
    let (loaded, final_url) = meow_net::post_for_with_policy(
        &base,
        &format!("{base}/first"),
        "application/x-www-form-urlencoded",
        b"order=42",
        policy,
    )
    .expect("the redirect chain ends at a 200");
    assert_eq!(final_url, format!("{base}/final"));
    assert_eq!(String::from_utf8_lossy(&loaded.bytes), "arrived");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "one request per hop: {seen:?}");
    assert_eq!(seen[0].line, "POST /first HTTP/1.1");
    assert_eq!(seen[0].body, "order=42");
    assert_eq!(seen[0].content_type, "application/x-www-form-urlencoded");
    let (line, content_type, body) = if keeps_post {
        (
            "POST /final HTTP/1.1",
            "application/x-www-form-urlencoded",
            "order=42",
        )
    } else {
        ("GET /final HTTP/1.1", "", "")
    };
    assert_eq!(seen[1].line, line, "the second hop's method: {seen:?}");
    assert_eq!(
        seen[1].content_type, content_type,
        "the second hop's Content-Type: {seen:?}"
    );
    assert_eq!(seen[1].body, body, "the second hop's body: {seen:?}");
    // Fetch sends `Origin` on the POST, never on a GET: a hop that keeps the method keeps the header,
    // and one that fell to a GET from it carries none.
    assert_eq!(seen[0].origin, base, "the POST names the document's origin");
    let origin = if keeps_post { base.as_str() } else { "" };
    assert_eq!(seen[1].origin, origin, "the second hop's Origin: {seen:?}");
}

#[test]
fn a_302_after_a_post_is_followed_by_a_get_with_no_body() {
    check_post_redirect("302 Found", false, None);
}

#[test]
fn a_301_after_a_post_is_followed_by_a_get_with_no_body() {
    check_post_redirect("301 Moved Permanently", false, None);
}

#[test]
fn a_303_after_a_post_is_followed_by_a_get_with_no_body() {
    check_post_redirect("303 See Other", false, None);
}

#[test]
fn a_307_after_a_post_re_sends_the_body_and_content_type() {
    check_post_redirect("307 Temporary Redirect", true, None);
}

#[test]
fn a_308_after_a_post_re_sends_the_body_and_content_type() {
    check_post_redirect("308 Permanent Redirect", true, None);
}

/// The same 307 with the submitting document's `form-action 'self'`: a hop inside the allowed origin
/// is judged and allowed, so it still carries the method and body — the check must not stop a chain
/// the policy permits.
#[test]
fn a_307_a_form_action_allows_keeps_the_body() {
    let policy = meow_net::ScriptPolicy::parse("form-action 'self'");
    check_post_redirect("307 Temporary Redirect", true, Some(&policy));
}

/// `form-action` is judged on every redirect hop, not only against the action the form named: a POST
/// to an action the policy allows that answers 302 to an origin it refuses must not send the body to
/// that origin, and the error must name the policy (KNOWN_ISSUES.md, the form-action entry).
#[test]
fn a_form_post_redirect_is_held_to_form_action_at_every_hop() {
    let (second, seen) = serve_recording("127.0.0.2", |_| resp("200 OK", "", "leaked"));
    let target = format!("{second}/final");
    let (first, _) = serve_recording("127.0.0.1", move |record| {
        match record.line.split_whitespace().nth(1).unwrap_or("/") {
            "/first" => resp("302 Found", &format!("Location: {target}\r\n"), ""),
            _ => resp("404 Not Found", "", ""),
        }
    });
    let policy = meow_net::ScriptPolicy::parse("form-action 'self'");
    let err = meow_net::post_for_with_policy(
        &format!("{first}/page"),
        &format!("{first}/first"),
        "application/x-www-form-urlencoded",
        b"order=42",
        Some(&policy),
    )
    .expect_err("the refused hop was sent the form body");
    assert!(
        err.to_string().contains("form-action"),
        "the error does not name the policy: {err}"
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "the refused origin saw a request: {:?}",
        seen.lock().unwrap()
    );
}

/// A same-origin 302 is inside `form-action 'self'`: the chain follows and the final body lands.
#[test]
fn a_form_post_redirect_inside_the_policy_is_followed() {
    let (base, seen) = serve_recording("127.0.0.1", |record| {
        match record.line.split_whitespace().nth(1).unwrap_or("/") {
            "/first" => resp("302 Found", "Location: /final\r\n", ""),
            _ => resp("200 OK", "", "arrived"),
        }
    });
    let policy = meow_net::ScriptPolicy::parse("form-action 'self'");
    let (loaded, final_url) = meow_net::post_for_with_policy(
        &format!("{base}/page"),
        &format!("{base}/first"),
        "application/x-www-form-urlencoded",
        b"order=42",
        Some(&policy),
    )
    .expect("an allowed redirect is followed");
    assert_eq!(final_url, format!("{base}/final"));
    assert_eq!(String::from_utf8_lossy(&loaded.bytes), "arrived");
    assert_eq!(seen.lock().unwrap().len(), 2, "one request per hop");
}

/// A form POST answered by `status` with a redirect to *another* origin: what each site sees on the
/// wire. Fetch taints a request's origin only once a hop leaves the URL the request started on, and
/// the first hop's target is the page's direct partner: it sees the page's origin. A hop after that
/// sees `null`, so it learns that some other origin posted, not which page did. A 303 turns the POST
/// into a GET, which carries no `Origin` at all.
fn check_cross_origin_post_redirect(status: &str, keeps_post: bool) {
    let status = status.to_owned();
    let (other, seen) = serve_recording("127.0.0.2", |_| resp("200 OK", "", "arrived"));
    let target = format!("{other}/final");
    let (base, first) = serve_recording("127.0.0.1", move |record| {
        match record.line.split_whitespace().nth(1).unwrap_or("/") {
            "/first" => resp(&status, &format!("Location: {target}\r\n"), ""),
            _ => resp("404 Not Found", "", ""),
        }
    });
    let (loaded, final_url) = meow_net::post_for(
        &base,
        &format!("{base}/first"),
        "application/x-www-form-urlencoded",
        b"order=42",
    )
    .expect("the redirect chain ends at a 200");
    assert_eq!(final_url, format!("{other}/final"));
    assert_eq!(String::from_utf8_lossy(&loaded.bytes), "arrived");
    let first = first.lock().unwrap();
    assert_eq!(first.len(), 1, "one request to the first origin: {first:?}");
    assert_eq!(
        first[0].origin, base,
        "the first hop names the document's origin"
    );
    drop(first);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "the second origin saw one request: {seen:?}");
    if keeps_post {
        assert_eq!(seen[0].line, "POST /final HTTP/1.1", "{seen:?}");
        assert_eq!(seen[0].body, "order=42", "{seen:?}");
        assert_eq!(
            seen[0].content_type, "application/x-www-form-urlencoded",
            "{seen:?}"
        );
        assert_eq!(
            seen[0].origin, base,
            "the direct partner sees the page's origin: {seen:?}"
        );
    } else {
        assert_eq!(seen[0].line, "GET /final HTTP/1.1", "{seen:?}");
        assert_eq!(seen[0].body, "", "{seen:?}");
        assert_eq!(seen[0].content_type, "", "{seen:?}");
        assert_eq!(seen[0].origin, "", "a GET carries no Origin: {seen:?}");
    }
}

#[test]
fn a_307_to_another_origin_names_the_documents_origin() {
    check_cross_origin_post_redirect("307 Temporary Redirect", true);
}

#[test]
fn a_308_to_another_origin_names_the_documents_origin() {
    check_cross_origin_post_redirect("308 Permanent Redirect", true);
}

#[test]
fn a_303_to_another_origin_is_a_get_with_no_origin() {
    check_cross_origin_post_redirect("303 See Other", false);
}

/// A page on A posts to B, and B answers `307` to C: B, the page's direct partner, sees A, while C
/// sees `null` — the taint Fetch sets when the hop left the URL the request started on. This is the
/// leak the taint exists for, so both halves are pinned.
#[test]
fn a_307_through_a_second_origin_sends_null_to_the_third() {
    let (page, _) = serve_recording("127.0.0.1", |_| resp("200 OK", "", "page"));
    let (third, third_seen) = serve_recording("127.0.0.3", |_| resp("200 OK", "", "arrived"));
    let target = format!("{third}/final");
    let (middle, middle_seen) = serve_recording("127.0.0.2", move |record| {
        match record.line.split_whitespace().nth(1).unwrap_or("/") {
            "/first" => resp(
                "307 Temporary Redirect",
                &format!("Location: {target}\r\n"),
                "",
            ),
            _ => resp("404 Not Found", "", ""),
        }
    });
    let (loaded, final_url) = meow_net::post_for(
        &format!("{page}/page"),
        &format!("{middle}/first"),
        "application/x-www-form-urlencoded",
        b"order=42",
    )
    .expect("the redirect chain ends at a 200");
    assert_eq!(final_url, format!("{third}/final"));
    assert_eq!(String::from_utf8_lossy(&loaded.bytes), "arrived");
    let middle = middle_seen.lock().unwrap();
    assert_eq!(
        middle.len(),
        1,
        "one request to the middle site: {middle:?}"
    );
    assert_eq!(
        middle[0].origin, page,
        "the direct partner sees the page's origin: {middle:?}"
    );
    drop(middle);
    let third = third_seen.lock().unwrap();
    assert_eq!(third.len(), 1, "one request to the third site: {third:?}");
    assert_eq!(
        third[0].origin, "null",
        "a hop past the direct partner is tainted: {third:?}"
    );
}

/// A page on A posts to B, and B answers `307` back to A: the first hop off the page's origin set
/// the taint, so A receives `null` — the document's own origin is not restored.
#[test]
fn a_307_back_to_the_documents_origin_sends_null() {
    let (home, home_seen) = serve_recording("127.0.0.1", |record| {
        match record.line.split_whitespace().nth(1).unwrap_or("/") {
            "/final" => resp("200 OK", "", "arrived"),
            _ => resp("404 Not Found", "", ""),
        }
    });
    let target = format!("{home}/final");
    let (middle, middle_seen) = serve_recording("127.0.0.2", move |_| {
        resp(
            "307 Temporary Redirect",
            &format!("Location: {target}\r\n"),
            "",
        )
    });
    let (loaded, final_url) = meow_net::post_for(
        &format!("{home}/page"),
        &format!("{middle}/first"),
        "application/x-www-form-urlencoded",
        b"order=42",
    )
    .expect("the redirect chain ends at a 200");
    assert_eq!(final_url, format!("{home}/final"));
    assert_eq!(String::from_utf8_lossy(&loaded.bytes), "arrived");
    let middle = middle_seen.lock().unwrap();
    assert_eq!(
        middle.len(),
        1,
        "one request to the middle site: {middle:?}"
    );
    assert_eq!(
        middle[0].origin, home,
        "the direct partner sees the page's origin: {middle:?}"
    );
    drop(middle);
    let home_seen = home_seen.lock().unwrap();
    assert_eq!(home_seen.len(), 1, "one request home: {home_seen:?}");
    assert_eq!(
        home_seen[0].origin, "null",
        "the taint never lifts: {home_seen:?}"
    );
}
