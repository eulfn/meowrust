//! The in-memory HTTP cache (D40) against loopback servers that count and record every request. The
//! cache is process-wide, so every test serves its own port and therefore its own URLs.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request, Url};
use meow_net::MeowNetProvider;

type Heads = Arc<Mutex<Vec<String>>>;

/// Serves every request with `respond(request head, request number)` and records the heads.
fn serve(respond: impl Fn(&str, usize) -> String + Send + 'static) -> (String, Heads) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let heads: Heads = Arc::default();
    let log = heads.clone();
    thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => raw.extend_from_slice(&buf[..k]),
                }
            }
            let head = String::from_utf8_lossy(&raw).into_owned();
            let response = respond(&head, n);
            log.lock().unwrap().push(head);
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, heads)
}

fn ok(headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

const NOT_MODIFIED_HEAD: &str = "HTTP/1.1 304 Not Modified\r\n";

fn not_modified(headers: &str) -> String {
    format!("{NOT_MODIFIED_HEAD}{headers}Connection: close\r\n\r\n")
}

fn requests(heads: &Heads) -> usize {
    heads.lock().unwrap().len()
}

/// The `name: value` header of the last request, lowercased name.
fn sent(heads: &Heads, name: &str) -> Option<String> {
    let heads = heads.lock().unwrap();
    heads.last()?.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
    })
}

/// Whether some request for `path` carried the header `name: value`: the last request may be a
/// redirect's target, so a check on one URL cannot use [`sent`].
fn sent_for(heads: &Heads, path: &str, name: &str, value: &str) -> bool {
    heads.lock().unwrap().iter().any(|head| {
        head.split_whitespace().nth(1) == Some(path)
            && head.lines().any(|line| {
                line.split_once(':')
                    .is_some_and(|(k, v)| k.eq_ignore_ascii_case(name) && v.trim() == value)
            })
    })
}

struct Got(std::sync::mpsc::Sender<Result<Bytes, String>>);
impl NetHandler for Got {
    fn bytes(self: Box<Self>, _: String, bytes: Bytes) {
        self.0.send(Ok(bytes)).unwrap();
    }
    fn error(self: Box<Self>, _: String, why: String) {
        self.0.send(Err(why)).unwrap();
    }
}

/// A sub-resource fetch for the document at `doc_url`.
fn subresource(doc_url: &str, url: &str) -> String {
    let (tx, rx) = channel();
    MeowNetProvider::new_for(doc_url).fetch(
        0,
        Request::get(Url::parse(url).unwrap()),
        Box::new(Got(tx)),
    );
    let bytes = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn fetch(url: &str) -> String {
    String::from_utf8(meow_net::fetch(url).unwrap()).unwrap()
}

/// A top-level page through the streaming document path: the headers first, then the body read.
fn top_level(url: &str) -> String {
    let loaded = meow_net::document_from(None, url).unwrap().read().unwrap();
    String::from_utf8(loaded.bytes).unwrap()
}

#[test]
fn a_stylesheet_with_max_age_is_fetched_once_for_two_documents() {
    let (base, heads) = serve(|_, _| {
        ok(
            "Cache-Control: max-age=60\r\nContent-Type: text/css\r\n",
            "p{}",
        )
    });
    let css = format!("{base}/site.css");
    // Two different documents on the same site embed the same stylesheet.
    assert_eq!(subresource("http://127.0.0.1:1/a.html", &css), "p{}");
    assert_eq!(subresource("http://127.0.0.1:1/b.html", &css), "p{}");
    assert_eq!(
        requests(&heads),
        1,
        "the second document was served from the cache"
    );
}

#[test]
fn an_etag_revalidation_serves_the_cached_body_on_304() {
    let (base, heads) = serve(|head, _| {
        if head.to_ascii_lowercase().contains("if-none-match: \"v1\"") {
            not_modified("ETag: \"v1\"\r\n")
        } else {
            ok(
                "Cache-Control: max-age=0\r\nETag: \"v1\"\r\n",
                "version one",
            )
        }
    });
    let url = format!("{base}/data");
    assert_eq!(fetch(&url), "version one");
    assert_eq!(
        sent(&heads, "if-none-match"),
        None,
        "the first request is unconditional"
    );
    assert_eq!(
        fetch(&url),
        "version one",
        "the 304 returned the stored body"
    );
    assert_eq!(requests(&heads), 2);
    assert_eq!(sent(&heads, "if-none-match").as_deref(), Some("\"v1\""));
}

#[test]
fn a_changed_resource_replaces_the_cached_one() {
    let (base, heads) = serve(|head, n| {
        let lower = head.to_ascii_lowercase();
        if n >= 2 {
            ok(
                "Cache-Control: max-age=0\r\nETag: \"v2\"\r\n",
                "version two",
            )
        } else if lower.contains("if-none-match: \"v1\"") {
            not_modified("")
        } else {
            ok(
                "Cache-Control: max-age=0\r\nETag: \"v1\"\r\n",
                "version one",
            )
        }
    });
    let url = format!("{base}/changing");
    assert_eq!(fetch(&url), "version one");
    assert_eq!(fetch(&url), "version one"); // 304
    assert_eq!(fetch(&url), "version two"); // validators no longer match: a full 200
    assert_eq!(requests(&heads), 3);
    assert_eq!(fetch(&url), "version two");
    assert_eq!(sent(&heads, "if-none-match").as_deref(), Some("\"v2\""));
}

#[test]
fn last_modified_is_revalidated_with_if_modified_since() {
    let lm = "Sun, 06 Nov 1994 08:49:37 GMT";
    let (base, heads) = serve(move |head, _| {
        if head
            .to_ascii_lowercase()
            .contains(&format!("if-modified-since: {}", lm.to_ascii_lowercase()))
        {
            not_modified("")
        } else {
            ok(&format!("Last-Modified: {lm}\r\n"), "dated body")
        }
    });
    let url = format!("{base}/dated");
    assert_eq!(fetch(&url), "dated body");
    assert_eq!(fetch(&url), "dated body");
    assert_eq!(requests(&heads), 2);
    assert_eq!(sent(&heads, "if-modified-since").as_deref(), Some(lm));
}

/// A stored response's date is not lost: a page loaded from the cache reports the `Last-Modified` its
/// response carried, not "now" because no header came off the wire.
#[test]
fn a_cache_hit_keeps_the_responses_last_modified() {
    let lm = "Sun, 06 Nov 1994 08:49:37 GMT";
    let (base, heads) = serve(move |_, _| {
        ok(
            &format!("Cache-Control: max-age=60\r\nLast-Modified: {lm}\r\n"),
            "dated body",
        )
    });
    let url = format!("{base}/dated-page");
    // The first load stores what the wire said.
    let first = meow_net::document_from(None, &url).unwrap();
    assert_eq!(first.last_modified.as_deref(), Some(lm));
    first.read().unwrap();
    assert_eq!(requests(&heads), 1);
    // The streaming document path answers from the stored copy.
    let second = meow_net::document_from(None, &url).unwrap();
    assert_eq!(
        second.last_modified.as_deref(),
        Some(lm),
        "fetched_from_hit dropped the stored date"
    );
    second.read().unwrap();
    assert_eq!(
        requests(&heads),
        1,
        "the second load was served from the cache"
    );
    // The whole-document path (a startup target or restored tab) reads the same copy.
    let third = meow_net::load_document(&url).unwrap();
    assert_eq!(
        third.loaded.last_modified.as_deref(),
        Some(lm),
        "cached_response dropped the stored date"
    );
    assert_eq!(requests(&heads), 1);
}

/// A GET form's `form-action` is judged before the HTTP cache is asked: a page stored fresh by an
/// earlier load must not serve a form submit whose action the submitting page's policy refuses.
#[test]
fn a_cached_page_does_not_bypass_a_get_forms_form_action() {
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "stored"));
    let url = format!("{base}/save");
    // The first load stores the page: no policy, so the cache entry is a plain document copy.
    meow_net::document_from(None, &url).unwrap().read().unwrap();
    assert_eq!(requests(&heads), 1);
    let doc = format!("{base}/page");
    let policy = meow_net::ScriptPolicy::parse("form-action 'none'");
    let refused = meow_net::document_download_from_with_referrer_and_policy(
        Some(&doc),
        &url,
        meow_net::ReferrerPolicy::default(),
        Some((&policy, doc.as_str())),
    );
    let err = match refused {
        Err(e) => e,
        Ok(_) => panic!("a cached copy was served for a refused GET form action"),
    };
    assert!(
        err.to_string().contains("form-action"),
        "the error does not name the policy: {err}"
    );
    assert_eq!(
        requests(&heads),
        1,
        "the refused form submit made a request"
    );
}

#[test]
fn no_store_is_never_cached() {
    let (base, heads) = serve(|_, _| {
        ok(
            "Cache-Control: no-store, max-age=600\r\nETag: \"x\"\r\n",
            "secret",
        )
    });
    let url = format!("{base}/private");
    assert_eq!(fetch(&url), "secret");
    assert_eq!(fetch(&url), "secret");
    assert_eq!(requests(&heads), 2, "both requests reached the server");
    assert_eq!(
        sent(&heads, "if-none-match"),
        None,
        "nothing was kept to revalidate"
    );
}

#[test]
fn no_cache_is_stored_but_always_revalidated() {
    let (base, heads) = serve(|head, _| {
        if head.to_ascii_lowercase().contains("if-none-match: \"n\"") {
            not_modified("")
        } else {
            ok(
                "Cache-Control: no-cache, max-age=600\r\nETag: \"n\"\r\n",
                "always asks",
            )
        }
    });
    let url = format!("{base}/nc");
    assert_eq!(fetch(&url), "always asks");
    assert_eq!(fetch(&url), "always asks");
    assert_eq!(fetch(&url), "always asks");
    assert_eq!(requests(&heads), 3);
    assert_eq!(sent(&heads, "if-none-match").as_deref(), Some("\"n\""));
}

#[test]
fn expires_in_the_future_is_fresh_and_in_the_past_is_stale() {
    let (base, heads) = serve(|head, _| {
        if head.starts_with("GET /future") {
            ok("Expires: Fri, 01 Jan 2100 00:00:00 GMT\r\n", "future")
        } else if head.to_ascii_lowercase().contains("if-none-match") {
            not_modified("")
        } else {
            ok(
                "Expires: Thu, 01 Jan 1970 00:00:00 GMT\r\nETag: \"p\"\r\n",
                "past",
            )
        }
    });
    let (future, past) = (format!("{base}/future"), format!("{base}/past"));
    assert_eq!(fetch(&future), "future");
    assert_eq!(fetch(&future), "future");
    assert_eq!(requests(&heads), 1, "a far-future Expires is fresh");
    assert_eq!(fetch(&past), "past");
    assert_eq!(fetch(&past), "past");
    assert_eq!(requests(&heads), 3, "an Expires in the past is revalidated");
    assert!(sent(&heads, "if-none-match").is_some());
}

#[test]
fn vary_other_than_accept_encoding_is_not_stored() {
    let (base, heads) =
        serve(|_, _| ok("Cache-Control: max-age=60\r\nVary: Cookie\r\n", "per user"));
    let url = format!("{base}/vary");
    fetch(&url);
    fetch(&url);
    assert_eq!(requests(&heads), 2);
}

/// What a server says depends on the cookies is kept, and asked about each time with its `ETag`; what it
/// says depends on headers every request here sends alike is simply kept.
#[test]
fn vary_on_cookies_asks_each_time_and_on_a_constant_header_does_not() {
    let (base, heads) = serve(|head, _| {
        if head.to_lowercase().contains("if-none-match: \"v1\"") {
            not_modified("")
        } else {
            ok(
                "Cache-Control: max-age=60\r\nETag: \"v1\"\r\nVary: Cookie\r\n",
                "yours",
            )
        }
    });
    let url = format!("{base}/yours");
    assert_eq!(fetch(&url), "yours");
    assert_eq!(fetch(&url), "yours");
    assert_eq!(requests(&heads), 2);
    assert_eq!(sent(&heads, "if-none-match").as_deref(), Some("\"v1\""));

    let (base, heads) = serve(|_, _| {
        ok(
            "Cache-Control: max-age=60\r\nVary: Origin, User-Agent\r\n",
            "same",
        )
    });
    let url = format!("{base}/same");
    fetch(&url);
    fetch(&url);
    assert_eq!(requests(&heads), 1);
}

#[test]
fn a_cookieless_request_and_a_first_party_one_do_not_share_an_entry() {
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "shared?"));
    let url = format!("{base}/partition");
    // A page on another site embeds it (no cookies), twice: one request. Then a first-party page: its own.
    subresource("http://localhost:1/page", &url);
    subresource("http://localhost:1/page", &url);
    assert_eq!(requests(&heads), 1);
    subresource("http://127.0.0.1:1/page", &url);
    assert_eq!(
        requests(&heads),
        2,
        "the first-party copy was fetched separately"
    );
    subresource("http://127.0.0.1:1/other", &url);
    assert_eq!(requests(&heads), 2);
}

#[test]
fn a_cached_body_still_obeys_the_callers_size_limit() {
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "0123456789"));
    let url = format!("{base}/limit");
    assert_eq!(fetch(&url), "0123456789");
    let err = meow_net::fetch_with_limit(&url, 4).unwrap_err();
    assert!(
        matches!(err, meow_net::NetError::BodyTooLarge { limit: 4, .. }),
        "{err:?}"
    );
    assert_eq!(
        requests(&heads),
        1,
        "answered from the cache, and refused there"
    );
}

#[test]
fn a_post_to_a_url_drops_its_cached_copy() {
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "page"));
    let url = format!("{base}/form");
    fetch(&url);
    fetch(&url);
    assert_eq!(requests(&heads), 1);
    meow_net::post_for(&url, &url, "text/plain", b"x").unwrap();
    fetch(&url);
    assert_eq!(
        requests(&heads),
        3,
        "the GET after the POST went to the server"
    );
}

#[test]
fn an_error_status_is_never_cached_and_drops_a_stale_copy() {
    let (base, heads) = serve(|head, n| {
        if n == 0 {
            ok("Cache-Control: max-age=0\r\nETag: \"e\"\r\n", "was fine")
        } else if head.to_ascii_lowercase().contains("if-none-match") {
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
        } else {
            "HTTP/1.1 404 Not Found\r\nCache-Control: max-age=60\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
        }
    });
    let url = format!("{base}/gone");
    assert_eq!(fetch(&url), "was fine");
    let err = meow_net::fetch(&url).unwrap_err(); // revalidation answers 404
    assert!(
        matches!(err, meow_net::NetError::Status { status: 404, .. }),
        "{err:?}"
    );
    let err = meow_net::fetch(&url).unwrap_err(); // the stale copy is gone: a plain request
    assert!(
        matches!(err, meow_net::NetError::Status { status: 404, .. }),
        "{err:?}"
    );
    assert_eq!(requests(&heads), 3);
    assert_eq!(sent(&heads, "if-none-match"), None);
}

#[test]
fn a_third_party_resource_is_cached_per_top_level_site() {
    // P2-14: one copy shared by every site would let site A time it to learn the user visited site B.
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "lib"));
    let url = format!("{base}/cdn.js");
    // The two sites are addresses on this machine: a public page may not load a sub-resource from
    // 127.0.0.1 at all (same-origin rebinding), so public names cannot host this test.
    assert_eq!(subresource("http://127.0.0.2/one.html", &url), "lib");
    assert_eq!(subresource("http://127.0.0.2/two.html", &url), "lib");
    assert_eq!(requests(&heads), 1, "the same site shares its copy");
    assert_eq!(subresource("http://127.0.0.3/", &url), "lib");
    assert_eq!(requests(&heads), 2, "another site gets its own request");
}

#[test]
fn a_304_whose_entry_is_gone_repeats_the_request_unconditionally() {
    // P2-13: the entry is dropped between the lookup and the 304, here by a second load of the same URL
    // that the server answers `no-store` while it holds the first one's conditional request.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/page", listener.local_addr().unwrap());
    let (held_tx, held_rx) = channel::<()>();
    let (release_tx, release_rx) = channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let held_tx = held_tx.clone();
            let release_rx = release_rx.clone();
            thread::spawn(move || {
                let mut raw = Vec::new();
                let mut buf = [0u8; 1024];
                while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => raw.extend_from_slice(&buf[..k]),
                    }
                }
                let response = match n {
                    0 => ok("Cache-Control: max-age=0\r\nETag: \"v1\"\r\n", "one"),
                    1 => {
                        held_tx.send(()).unwrap();
                        let _ = release_rx.lock().unwrap().recv();
                        not_modified("ETag: \"v1\"\r\n")
                    }
                    2 => ok("Cache-Control: no-store\r\n", "two"),
                    _ => ok("Cache-Control: no-store\r\n", "three"),
                };
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    assert_eq!(fetch(&url), "one");
    let first = {
        let url = url.clone();
        thread::spawn(move || fetch(&url))
    };
    held_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(fetch(&url), "two", "drops the stale entry");
    release_tx.send(()).unwrap();
    assert_eq!(
        first.join().unwrap(),
        "three",
        "the 304 had no entry to serve, so the request was repeated"
    );
}

#[test]
fn a_304_that_comes_twice_ends_the_retry_after_exactly_two_requests() {
    // The same race as above, but the server answers the repeated, unconditional request with 304 as
    // well. The retry is one flag, not a loop: the second 304 goes on as the response it is.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/page", listener.local_addr().unwrap());
    let (held_tx, held_rx) = channel::<()>();
    let (release_tx, release_rx) = channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = count.clone();
    thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { return };
            let held_tx = held_tx.clone();
            let release_rx = release_rx.clone();
            let seen = seen.clone();
            thread::spawn(move || {
                let mut raw = Vec::new();
                let mut buf = [0u8; 1024];
                while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => raw.extend_from_slice(&buf[..k]),
                    }
                }
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let response = match n {
                    0 => ok("Cache-Control: max-age=0\r\nETag: \"v1\"\r\n", "one"),
                    1 => {
                        held_tx.send(()).unwrap();
                        let _ = release_rx.lock().unwrap().recv();
                        not_modified("ETag: \"v1\"\r\n")
                    }
                    2 => ok("Cache-Control: no-store\r\n", "two"),
                    _ => not_modified(""),
                };
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    assert_eq!(fetch(&url), "one");
    let first = {
        let url = url.clone();
        thread::spawn(move || meow_net::fetch(&url))
    };
    held_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(fetch(&url), "two", "drops the stale entry");
    release_tx.send(()).unwrap();
    // The held load finishes (a 304 is not a body, so an error is fine); it must not hang or ask again.
    let _ = first.join().unwrap();
    assert_eq!(
        count.load(std::sync::atomic::Ordering::SeqCst),
        4,
        "one, the held conditional request, the one that dropped it, and exactly one repeat"
    );
}

#[test]
fn a_file_document_and_a_data_document_do_not_share_cached_sub_resources() {
    // Both have no host, so both used to be the empty partition: one's copy was the other's hit.
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "lib"));
    let url = format!("{base}/shared.js");
    assert_eq!(subresource("file:///tmp/a.html", &url), "lib");
    assert_eq!(subresource("file:///tmp/b.html", &url), "lib");
    assert_eq!(requests(&heads), 1, "two file pages share their partition");
    assert_eq!(subresource("data:text/html,x", &url), "lib");
    assert_eq!(requests(&heads), 2, "a data page gets its own request");
}

/// A top-level page is stored like a subresource: the second load is answered from the cache, not
/// the server (review of 43634cb: `document_start` skipped `send_once`'s cache tail).
#[test]
fn a_top_level_page_is_stored_and_served_from_the_cache() {
    let (base, heads) = serve(|_, _| ok("Cache-Control: max-age=60\r\n", "page"));
    let url = format!("{base}/page");
    assert_eq!(top_level(&url), "page");
    assert_eq!(top_level(&url), "page");
    assert_eq!(
        requests(&heads),
        1,
        "the second load was served from the cache"
    );
}

/// A `no-store` answer to a top-level revalidation removes the copy it had: the next load asks the
/// server unconditionally.
#[test]
fn a_top_level_no_store_answer_removes_the_cached_copy() {
    let (base, heads) = serve(|_, n| match n {
        0 => ok("Cache-Control: max-age=0\r\nETag: \"v1\"\r\n", "one"),
        1 => ok("Cache-Control: no-store\r\n", "two"),
        _ => ok("Cache-Control: no-store\r\n", "three"),
    });
    let url = format!("{base}/page");
    assert_eq!(top_level(&url), "one");
    assert_eq!(
        top_level(&url),
        "two",
        "the revalidation's answer is the body"
    );
    assert_eq!(
        sent(&heads, "if-none-match").as_deref(),
        Some("\"v1\""),
        "the second load revalidated the stored copy"
    );
    assert_eq!(top_level(&url), "three");
    assert_eq!(
        sent(&heads, "if-none-match"),
        None,
        "the no-store answer dropped the entry"
    );
    assert_eq!(requests(&heads), 3);
}

/// A redirect is never stored under the URL that redirected, and the entry that URL had is dropped:
/// the next load of it asks the server again.
#[test]
fn a_top_level_redirect_removes_the_entry_for_the_url_it_replaced() {
    let (base, heads) = serve(|head, n| {
        let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
        match (path.as_str(), n) {
            ("/page", 0) => ok("Cache-Control: max-age=0\r\nETag: \"v1\"\r\n", "one"),
            ("/page", 1) => "HTTP/1.1 302 Found\r\nLocation: /elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
            ("/elsewhere", _) => ok("Cache-Control: max-age=60\r\n", "two"),
            _ => ok("Cache-Control: max-age=60\r\n", "three"),
        }
    });
    let url = format!("{base}/page");
    assert_eq!(top_level(&url), "one");
    assert_eq!(top_level(&url), "two", "the redirect was followed");
    assert!(
        sent_for(&heads, "/page", "if-none-match", "\"v1\""),
        "the second load revalidated the stored copy"
    );
    assert_eq!(top_level(&url), "three", "the redirect dropped the entry");
    assert_eq!(
        sent(&heads, "if-none-match"),
        None,
        "the entry the redirect replaced is gone"
    );
    assert_eq!(requests(&heads), 4);
}

/// A read that fails takes the stored copy with it: a body past the cap is no page, and the copy
/// that was there no longer answers for the URL.
#[test]
fn a_failed_top_level_read_removes_the_cached_copy() {
    let (base, heads) = serve(|_, n| match n {
        0 => ok("Cache-Control: max-age=0\r\nETag: \"v1\"\r\n", "old"),
        1 => ok("Cache-Control: max-age=60\r\n", "it is past the cap"),
        _ => ok("Cache-Control: max-age=60\r\n", "new"),
    });
    let url = format!("{base}/page");
    assert_eq!(top_level(&url), "old");
    let failed = meow_net::document_from(None, &url)
        .unwrap()
        .with_limit(2)
        .read();
    assert!(failed.is_err(), "a body past the cap is a failed read");
    assert_eq!(
        sent(&heads, "if-none-match").as_deref(),
        Some("\"v1\""),
        "the failed load revalidated the stored copy"
    );
    assert_eq!(top_level(&url), "new");
    assert_eq!(
        sent(&heads, "if-none-match"),
        None,
        "the failed read dropped the entry"
    );
    assert_eq!(requests(&heads), 3);
}
