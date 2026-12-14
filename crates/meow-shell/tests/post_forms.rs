//! A form POST end to end: the encoded body, the response as the new page, the cookie it sets and
//! the next request carrying it, and the history entry that must not send the form again.
//! Window-free: a loopback server plus the navigation controller, no window.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::Document;
use blitz_traits::net::{Entry, EntryValue, FormData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{LinkNav, encode_form};
use meow_shell::nav::Navigator;

/// The login page: a form that posts `user` and `pass` to `/login`.
const LOGIN_PAGE: &str = "<!doctype html><title>Log in</title><body>\
     <form action=\"/login\" method=\"post\">\
     <input name=\"user\" value=\"\"><input type=\"password\" name=\"pass\" value=\"\">\
     <input type=\"submit\"></form></body>";

/// The cookie the POST sets, and what a request that carries it looks like.
const SESSION: &str = "sid=abc123";

fn response(status: &str, extra: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n{extra}\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// One request's head (request line and headers) and its body.
fn read_request(stream: &mut TcpStream) -> (String, String) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while split_head(&buf).is_none() {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let (head, mut body) = match split_head(&buf) {
        Some(at) => (
            String::from_utf8_lossy(&buf[..at]).into_owned(),
            buf[at..].to_vec(),
        ),
        None => (String::from_utf8_lossy(&buf).into_owned(), Vec::new()),
    };
    let declared = header(&head, "content-length")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    while body.len() < declared {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(declared.min(body.len()));
    (head, String::from_utf8_lossy(&body).into_owned())
}

/// Where the head ends (just past the blank line), if it has arrived.
fn split_head(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

/// A header's value, matched case-insensitively; `None` when the header is absent.
fn header(head: &str, name: &str) -> Option<String> {
    head.lines()
        .find(|line| {
            line.split_once(':')
                .is_some_and(|(key, _)| key.eq_ignore_ascii_case(name))
        })
        .and_then(|line| {
            line.split_once(':')
                .map(|(_, value)| value.trim().to_owned())
        })
}

/// A login server: `GET /login` serves the form, `POST /login` checks the body and sets the session
/// cookie, `GET /welcome` answers only when that cookie comes back. Returns its base URL, a line per
/// request it saw, and how many POSTs it handled.
fn serve_login() -> (String, Arc<Mutex<Vec<String>>>, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let posts = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (seen_out, posts_out, stop_out) = (seen.clone(), posts.clone(), stop.clone());
    thread::spawn(move || {
        while !stop_out.load(Ordering::SeqCst) {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let (head, body) = read_request(&mut stream);
            let line = head.lines().next().unwrap_or_default().to_owned();
            let cookie = header(&head, "cookie");
            let mut parts = line.split(' ');
            let answer = match (parts.next(), parts.next()) {
                (Some("POST"), Some("/login")) => {
                    posts_out.fetch_add(1, Ordering::SeqCst);
                    if body == "user=a&pass=b" {
                        response(
                            "200 OK",
                            &format!("Set-Cookie: {SESSION}; Path=/\r\n"),
                            "<title>In</title><body>logged in</body>",
                        )
                    } else {
                        response("200 OK", "", "<title>No</title><body>bad body</body>")
                    }
                }
                (Some("GET"), Some("/welcome")) if cookie.as_deref() == Some(SESSION) => {
                    response("200 OK", "", "<title>Welcome</title><body>welcome</body>")
                }
                (Some("GET"), Some("/welcome")) => {
                    response("200 OK", "", "<title>No</title><body>no cookie</body>")
                }
                (Some("GET"), _) => response("200 OK", "", LOGIN_PAGE),
                _ => response("405 Method Not Allowed", "", "no"),
            };
            seen_out.lock().unwrap().push(format!(
                "{} body={body} cookie={}",
                line,
                cookie.unwrap_or_default()
            ));
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    (base, seen, posts)
}

#[test]
fn a_login_form_posts_a_body_and_the_cookie_rides_the_next_get() {
    let (base, seen, posts) = serve_login();
    let mut nav = Navigator::new(PathBuf::from("."));
    let login = format!("{base}login");

    // The login page: a document for the submit to come from.
    let page = nav.enter(&login);
    assert!(page.html.contains("name=\"user\""), "{}", page.html);

    // The submit: the entries Blitz collects, encoded by the form's default enctype.
    let data = FormData(vec![
        Entry {
            name: "user".into(),
            value: EntryValue::String("a".into()),
        },
        Entry {
            name: "pass".into(),
            value: EntryValue::String("b".into()),
        },
    ]);
    let (content_type, body) = encode_form("application/x-www-form-urlencoded", &data);
    let page = nav.submit(&login, login.parse().unwrap(), &content_type, &body);
    assert!(!page.failed, "{}", page.html);
    assert!(page.html.contains("logged in"), "{}", page.html);

    // The next GET is a top-level navigation, and it carries the cookie the POST set.
    let page = nav.enter(&format!("{base}welcome"));
    assert!(page.html.contains("welcome"), "{}", page.html);

    // Back, forward and reload onto the POST's own entry show the notice page, not the form again.
    let notice = nav.back().expect("back onto the POST result");
    assert!(
        notice
            .html
            .contains("This page was the result of a form submit"),
        "{}",
        notice.html
    );
    assert!(nav.reload().unwrap().html.contains("form submit"));
    assert!(nav.forward().unwrap().html.contains("welcome"));
    assert!(nav.back().unwrap().html.contains("form submit"));
    let form = nav.back().expect("back onto the login page");
    assert!(form.html.contains("name=\"user\""), "{}", form.html);

    assert_eq!(posts.load(Ordering::SeqCst), 1, "the form was sent once");
    let seen = seen.lock().unwrap().clone();
    assert!(
        seen.iter()
            .any(|line| line.starts_with("POST /login") && line.contains("body=user=a&pass=b")),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|line| line.starts_with("GET /welcome")
                && line.contains(&format!("cookie={SESSION}"))),
        "the cookie did not come back: {seen:?}"
    );
}

#[test]
fn encode_form_makes_urlencoded_and_multipart_bodies() {
    let data = FormData(vec![
        Entry {
            name: "user".into(),
            value: EntryValue::String("a b".into()),
        },
        Entry {
            name: "pass".into(),
            value: EntryValue::String("b".into()),
        },
    ]);

    let (content_type, body) = encode_form("application/x-www-form-urlencoded", &data);
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert_eq!(String::from_utf8(body).unwrap(), "user=a+b&pass=b");

    let (content_type, body) = encode_form("multipart/form-data", &data);
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    assert_eq!(
        String::from_utf8(body).unwrap(),
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"user\"\r\n\r\na b\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"pass\"\r\n\r\nb\r\n\
             --{boundary}--\r\n"
        )
    );

    // An unknown enctype is the urlencoded default, and a file entry is left out of the parts.
    let (content_type, _) = encode_form("text/plain", &data);
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    let files = FormData(vec![Entry {
        name: "upload".into(),
        value: EntryValue::EmptyFile,
    }]);
    let (_, body) = encode_form("multipart/form-data", &files);
    let text = String::from_utf8(body).unwrap();
    assert!(!text.contains("name=\"upload\""), "{text}");
    assert!(text.ends_with("--\r\n"), "{text}");
}

/// A second loopback site that hands out one cookie on `GET` and records every request it sees.
/// Bound to `addr`, so `127.0.0.2` is a different site from `127.0.0.1` (`meow_net::site::same_site`
/// compares registrable domains, and an IP address is its own).
fn serve_on(addr: &str, cookie: &str, page: &str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind(addr).expect("bind a loopback address");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (seen_out, cookie, page, stop) = (
        seen.clone(),
        cookie.to_owned(),
        page.to_owned(),
        Arc::new(AtomicBool::new(false)),
    );
    thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let (head, _body) = read_request(&mut stream);
            let set = format!("Set-Cookie: {cookie}\r\n");
            seen_out.lock().unwrap().push(head.clone());
            let _ = stream.write_all(response("200 OK", &set, &page).as_bytes());
        }
    });
    (base, seen)
}

#[test]
fn a_cross_site_form_post_sends_no_cookies_and_names_the_submitting_origin() {
    // S4 of the batch 3 security review: a form on a hostile page posting to the victim's own site
    // went out through the shared agent, so the victim's `SameSite=Strict` cookie rode along and no
    // `Origin` said where the request came from — one click of CSRF. 127.0.0.1 and 127.0.0.2 are
    // two sites, and the cookie belongs to the site the request goes to, which is the leak.
    let (base_b, seen_b) = serve_on(
        "127.0.0.2:0",
        "sid=abc123; SameSite=Strict",
        "<!doctype html><title>B</title><body>B",
    );
    let hostile = format!(
        "<!doctype html><title>A</title><body><form action=\"{base_b}transfer\" method=\"post\">\
         <input name=\"to\" value=\"mallory\"><input type=\"submit\"></form></body>"
    );
    let (base_a, seen_a) = serve_on("127.0.0.1:0", "sid=abc123; SameSite=Strict", &hostile);
    let origin_a = base_a.trim_end_matches('/').to_owned();

    let mut nav = Navigator::new(PathBuf::from("."));
    // The victim's site is visited first, so the jar holds a cookie for it.
    let page = nav.enter(&base_b);
    assert!(!page.failed, "{}", page.html);

    let data = FormData(vec![Entry {
        name: "to".into(),
        value: EntryValue::String("mallory".into()),
    }]);
    let (content_type, body) = encode_form("application/x-www-form-urlencoded", &data);

    // The hostile page posts to the other site: that POST must carry no cookie of that site's and
    // must say which document it came from.
    let page = nav.enter(&format!("{base_a}form"));
    assert!(page.html.contains("</form>"), "{}", page.html);
    let page = nav.submit(
        &format!("{base_a}form"),
        format!("{base_b}transfer").parse().unwrap(),
        &content_type,
        &body,
    );
    assert!(!page.failed, "{}", page.html);
    let seen = seen_b.lock().unwrap().clone();
    let head = seen
        .iter()
        .find(|head| head.starts_with("POST /transfer"))
        .unwrap_or_else(|| panic!("site B saw no POST: {seen:?}"));
    assert_eq!(
        header(head, "cookie"),
        None,
        "a cross-site form POST must send no cookies: {head}"
    );
    assert_eq!(
        header(head, "origin").as_deref(),
        Some(origin_a.as_str()),
        "a cross-site form POST must name the submitting origin: {head}"
    );
    // The same form posted to the site it came from still carries that site's cookie: the rule is
    // the site, not "stop sending cookies on POSTs".
    let page = nav.enter(&format!("{base_a}form"));
    assert!(page.html.contains("</form>"), "{}", page.html);
    let page = nav.submit(
        &format!("{base_a}form"),
        format!("{base_a}transfer").parse().unwrap(),
        &content_type,
        &body,
    );
    assert!(!page.failed, "{}", page.html);
    let seen = seen_a.lock().unwrap().clone();
    let head = seen
        .iter()
        .find(|head| head.starts_with("POST /transfer"))
        .unwrap_or_else(|| panic!("site A saw no POST: {seen:?}"));
    assert_eq!(
        header(head, "cookie").as_deref(),
        Some("sid=abc123"),
        "a same-site form POST keeps its cookies: {head}"
    );
    assert_eq!(
        header(head, "origin").as_deref(),
        Some(origin_a.as_str()),
        "a form POST names its origin: {head}"
    );
}

/// A page's own script submitting its form reaches the server: `form.submit()` queues the submit, the
/// shell's tick plays it, and the body is the one a clicked control would send — the login server
/// accepts it.
#[test]
fn a_scripted_form_submit_reaches_the_server() {
    let (base, seen, posts) = serve_login();
    let page = format!(
        "<!doctype html><title>Scripted</title><body>\
         <form id=f action=\"{base}login\" method=\"post\">\
         <input name=\"user\" value=\"a\"><input type=\"password\" name=\"pass\" value=\"b\">\
         </form><script>\
         setTimeout(function () {{ document.getElementById('f').submit(); }}, 0);</script></body>"
    );
    let doc_url = format!("{base}page");
    let mut doc = build_page(&page, &doc_url, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    assert!(
        doc.tick(Instant::now() + Duration::from_secs(1)),
        "the script did not run"
    );
    let request = links
        .take_last_for(doc.id())
        .expect("form.submit() queued no navigation");
    let (content_type, body) = request.post.expect("a submit is a POST");

    let mut nav = Navigator::new(PathBuf::from("."));
    let answer = nav.submit(&doc_url, request.url, &content_type, &body);
    assert!(!answer.failed, "{}", answer.html);
    assert!(answer.html.contains("logged in"), "{}", answer.html);
    assert_eq!(posts.load(Ordering::SeqCst), 1, "one POST");
    let seen = seen.lock().unwrap();
    assert!(
        seen.iter()
            .any(|line| line.starts_with("POST /login ") && line.contains(" body=user=a&pass=b")),
        "{seen:?}"
    );
}
