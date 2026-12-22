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
use meow_shell::nav::{Download, Navigator, Next, Page};

mod common;
use common::TmpDir;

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
    let (content_type, body) = encode_form("application/x-www-form-urlencoded", &data).unwrap();
    let page = nav.submit(&login, login.parse().unwrap(), &content_type, &body, None);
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

    let (content_type, body) = encode_form("application/x-www-form-urlencoded", &data).unwrap();
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert_eq!(String::from_utf8(body).unwrap(), "user=a+b&pass=b");

    let (content_type, body) = encode_form("multipart/form-data", &data).unwrap();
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

    // An unknown enctype is the urlencoded default, and a file entry with nothing chosen is a part
    // with an empty filename and an empty body, as a browser sends it.
    let (content_type, _) = encode_form("text/x-unknown", &data).unwrap();
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    let files = FormData(vec![Entry {
        name: "upload".into(),
        value: EntryValue::EmptyFile,
    }]);
    let (_, body) = encode_form("multipart/form-data", &files).unwrap();
    let text = String::from_utf8(body).unwrap();
    assert!(
        text.contains(
            "Content-Disposition: form-data; name=\"upload\"; filename=\"\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n\r\n"
        ),
        "{text}"
    );
    assert!(text.ends_with("--\r\n"), "{text}");
}

/// The HTML `text/plain` encoding: one `name=value` line per successful control, CRLF after each,
/// with names and values written as they are — no percent-encoding, so `&`, `=` and a space stay.
#[test]
fn encode_form_makes_a_text_plain_body() {
    let data = FormData(vec![
        Entry {
            name: "a".into(),
            value: EntryValue::String("1".into()),
        },
        Entry {
            name: "b".into(),
            value: EntryValue::String("2".into()),
        },
    ]);
    let (content_type, body) = encode_form("text/plain", &data).unwrap();
    assert_eq!(content_type, "text/plain");
    assert_eq!(String::from_utf8(body).unwrap(), "a=1\r\nb=2\r\n");

    let literal = FormData(vec![Entry {
        name: "q".into(),
        value: EntryValue::String("a&b=c d".into()),
    }]);
    let (_, body) = encode_form("text/plain", &literal).unwrap();
    assert_eq!(String::from_utf8(body).unwrap(), "q=a&b=c d\r\n");
}

/// The enctype is page text and what the encoder answers becomes the request's `Content-Type`, so
/// every branch answers with a constant of its own: a page cannot name a header of its choosing.
#[test]
fn a_pages_enctype_never_becomes_the_content_type() {
    let data = FormData(vec![Entry {
        name: "a".into(),
        value: EntryValue::String("1".into()),
    }]);
    for enctype in [
        "text/plain\r\nX-Evil: 1",
        "text/plain; x=1",
        "application/x-httpd-cgi",
        "multipart/form-data; boundary=evil",
    ] {
        let (content_type, _) = encode_form(enctype, &data).unwrap();
        assert!(
            content_type
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " /-;=".contains(c)),
            "{enctype:?} became {content_type:?}"
        );
        assert!(
            !content_type.contains("evil"),
            "{enctype:?} became {content_type:?}"
        );
    }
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
    let (content_type, body) = encode_form("application/x-www-form-urlencoded", &data).unwrap();

    // The hostile page posts to the other site: that POST must carry no cookie of that site's and
    // must say which document it came from.
    let page = nav.enter(&format!("{base_a}form"));
    assert!(page.html.contains("</form>"), "{}", page.html);
    let page = nav.submit(
        &format!("{base_a}form"),
        format!("{base_b}transfer").parse().unwrap(),
        &content_type,
        &body,
        None,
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
        None,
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
    let answer = nav.submit(&doc_url, request.url, &content_type, &body, None);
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

/// The requests a recording server kept: one `(head, body)` pair each.
type SeenRequests = Arc<Mutex<Vec<(String, String)>>>;

/// A loopback endpoint that records the head and body of every request it sees and answers a page.
fn serve_recording() -> (String, SeenRequests) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let seen: SeenRequests = Arc::new(Mutex::new(Vec::new()));
    let seen_out = seen.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (head, body) = read_request(&mut stream);
            seen_out.lock().unwrap().push((head, body));
            let _ = stream
                .write_all(response("200 OK", "", "<title>ok</title><body>ok</body>").as_bytes());
        }
    });
    (base, seen)
}

/// The POST a page's own `requestSubmit()` queues, played the way the shell's tick plays it.
fn queued_post(page: &str, doc_url: &str) -> (meow_nav::Url, String, Vec<u8>) {
    let mut doc = build_page(page, doc_url, None);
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
        .expect("the submit queued no navigation");
    let (content_type, body) = request.post.expect("a submit is a POST");
    (request.url, content_type, body)
}

/// A form with `enctype="text/plain"` reaches the server as plain text: one `name=value` line per
/// control under a `text/plain` header. Before this the header said plain and the body was
/// `a=1&b=x&y=z w` — urlencoded — so a plain-text endpoint read the pairs as one line of garbage.
#[test]
fn a_text_plain_form_posts_one_line_per_control() {
    let (base, seen) = serve_recording();
    let doc_url = format!("{base}form");
    let page = format!(
        "<!doctype html><title>Plain</title><body>\
         <form id=f action=\"{base}send\" method=\"post\" enctype=\"text/plain\">\
         <input name=\"a\" value=\"1\"><input name=\"b\" value=\"x&y=z w\">\
         </form><script>\
         setTimeout(function () {{ document.getElementById('f').requestSubmit(); }}, 0);\
         </script></body>"
    );
    let (url, content_type, body) = queued_post(&page, &doc_url);
    assert_eq!(
        content_type, "text/plain",
        "the form's enctype did not reach the request"
    );

    let mut nav = Navigator::new(PathBuf::from("."));
    let answer = nav.submit(&doc_url, url, &content_type, &body, None);
    assert!(!answer.failed, "{}", answer.html);

    let seen = seen.lock().unwrap().clone();
    let (head, body) = seen.first().expect("the server saw no request");
    assert_eq!(
        header(head, "content-type").as_deref(),
        Some("text/plain"),
        "{head}"
    );
    assert_eq!(body, "a=1\r\nb=x&y=z w\r\n", "{head}");
}

/// A submit control's own `formenctype` wins over the form's, as its `formaction`/`formmethod` do.
#[test]
fn a_buttons_formenctype_overrides_the_forms() {
    let page = "<!doctype html><title>Override</title><body>\
         <form id=f action=\"http://example.test/send\" method=\"post\"\
          enctype=\"application/x-www-form-urlencoded\">\
         <input name=\"user\" value=\"alice\">\
         <button id=\"go\" name=\"go\" value=\"save\" formenctype=\"text/plain\">Save</button>\
         </form><script>\
         setTimeout(function () {{\
           document.getElementById('f').requestSubmit(document.getElementById('go'));\
         }}, 0);</script></body>";
    let (url, content_type, body) = queued_post(page, "http://example.test/form");
    assert_eq!(url.as_str(), "http://example.test/send");
    assert_eq!(
        content_type, "text/plain",
        "the button's formenctype lost to the form's enctype"
    );
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "user=alice\r\ngo=save\r\n"
    );
}

/// Submits a form to a server that answers `extra` headers and `body`, and lands the answer. The
/// navigator saves into `home`'s `Downloads`.
fn posted_answer(home: &TmpDir, extra: &str, body: &str, download: Download) -> (Navigator, Page) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let answer = format!(
        "HTTP/1.1 200 OK\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        read_request(&mut stream);
        let _ = stream.write_all(answer.as_bytes());
    });
    let mut nav = Navigator::with_downloads(PathBuf::from("."), home.join("Downloads"));
    let next = nav.submit_next(
        &base,
        format!("{base}export").parse().unwrap(),
        "application/x-www-form-urlencoded",
        b"q=1",
        download,
        None,
    );
    let Next::Load(load) = next else {
        panic!("a form POST is a load");
    };
    let done = load.run();
    let page = nav.land(done);
    (nav, page)
}

/// D572: a hostile page can post any text to a site's API, so an answer that is not HTML must not be
/// parsed as HTML in that site's origin: it is text on the page or a file, as a GET's answer is.
#[test]
fn a_posted_answer_that_is_not_html_is_never_parsed_as_html() {
    let home = TmpDir::new("post-answer-text");
    let body = "{\"q\":\"<script>document.title='ran'</script>\"}";
    for (kind, saved) in [
        ("text/plain", false),
        ("text/xml", false),
        ("application/json", true),
        ("application/xml", true),
    ] {
        let headers = format!("Content-Type: {kind}\r\n");
        let (_, page) = posted_answer(&home, &headers, body, Download::Allow);
        assert!(!page.failed, "{kind}: {}", page.html);
        assert!(
            !page.html.contains("<script>"),
            "{kind}: the answer's markup is live: {}",
            page.html
        );
        assert_eq!(page.downloaded, saved, "{kind}: {}", page.html);
        assert_eq!(
            page.html.contains("&lt;script&gt;"),
            !saved,
            "{kind}: {}",
            page.html
        );
        assert_eq!(page.content_type, kind);
    }
}

/// D572: an "Export" form's answer is a file, not a page: saved, never rendered, not in history.
#[test]
fn a_posted_answer_that_is_an_attachment_is_saved() {
    let home = TmpDir::new("post-answer-file");
    let headers = "Content-Type: text/html\r\n\
                   Content-Disposition: attachment; filename=\"export.html\"\r\n";
    let body = "<script>document.title='ran'</script>";
    let (nav, page) = posted_answer(&home, headers, body, Download::Allow);
    assert!(page.downloaded, "{}", page.html);
    assert!(!page.html.contains("<script>"), "{}", page.html);
    let saved = std::fs::read_to_string(home.join("Downloads/export.html")).expect("the file");
    assert_eq!(saved, body);
    assert!(nav.current().is_none(), "a download is not a history entry");
}

/// S11 for a form: a submit the user did not make writes no file.
#[test]
fn a_scripts_posted_attachment_is_not_saved() {
    let home = TmpDir::new("post-answer-script");
    let headers = "Content-Type: text/csv\r\nContent-Disposition: attachment\r\n";
    let (_, page) = posted_answer(&home, headers, "a,b", Download::Refuse);
    assert!(page.downloaded, "{}", page.html);
    assert!(
        page.html.contains("A script asked for a file"),
        "{}",
        page.html
    );
    assert!(!home.join("Downloads").exists(), "a file was written");
}
