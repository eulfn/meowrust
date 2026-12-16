//! A document's origin comes from the URL it was loaded from — after redirects — and from nothing
//! else. Every lever a page controls gets one row: markup that moves its base, its history, its
//! fragment, its document.domain, a refresh to another site, a data: address, and a redirect the
//! server performs. Each row loads its page from host A and checks the same invariants from both
//! sides — what the page's own script observes (storage, `location`, `document.referrer`) and what
//! hosts A and B see on the wire (cookies, Origin, Referer). The row's oracle is the URL the
//! document was actually loaded from, so a new lever is one row and no new assertion.
//!
//! Loopback only: A and B are two loopback addresses, so they are two origins (scheme, host, port).

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use meow_shell::nav::{Navigator, Page};
use meow_shell::page::PageDoc;

type Seen = Arc<Mutex<Vec<String>>>;

/// The probe every document runs. `FAR` is the other host's URL and `SELF` the label of the host
/// that served the document: storage, history, location, referrer, `fetch` and XHR each report what
/// the document's own origin let them do. Nothing here can decide an origin; it can only observe.
const PROBE: &str = r#"
var log = "";
var out = document.getElementById("out");
function say(k, v) { log += k + "=" + String(v) + "\n"; out.textContent = log; }
say("ref", document.referrer);
try { localStorage.setItem("probe", "SELF"); say("store", "ok"); }
catch (e) { say("store", "threw"); }
try { history.pushState(null, "", "FAR/pushed"); say("pushed", "ok"); }
catch (e) { say("pushed", "threw"); }
say("href", location.href);
fetch("/x").then(function (r) { return r.text(); }).then(
  function (t) { say("fetch", t); },
  function () { say("fetch", "refused"); });
fetch("/post", { method: "POST", body: "b" }).catch(function () {});
var x = new XMLHttpRequest();
x.open("GET", "/xhr");
x.onload = function () { say("xhr", x.responseText); };
x.onerror = function () { say("xhr", "refused"); };
x.send();
"#;

/// One lever. Adding another is one entry here.
struct Row {
    name: &'static str,
    /// Markup the page carries in `<head>`; `FAR` becomes the other host's URL.
    lever: &'static str,
    load: Load,
}

#[derive(Clone, Copy)]
enum Load {
    /// Host A serves the page.
    Served,
    /// Host A answers `/page` with a 302 to the page on host B.
    Redirected,
    /// A typed `data:` URL: the document's address is the data: URL, its origin is opaque.
    Data,
}

const ROWS: &[Row] = &[
    Row {
        name: "base href on another origin",
        lever: r#"<base href="FAR/">"#,
        load: Load::Served,
    },
    Row {
        name: "pushState to another origin's path",
        lever: r#"<script>try { history.pushState(null, "", "FAR/pushed") } catch (e) {}</script>"#,
        load: Load::Served,
    },
    Row {
        name: "location.hash",
        lever: r##"<script>location.hash = "#fragment"</script>"##,
        load: Load::Served,
    },
    Row {
        name: "meta refresh to another origin",
        lever: r#"<meta http-equiv="refresh" content="0;url=FAR/page">"#,
        load: Load::Served,
    },
    Row {
        name: "a data: URL page",
        lever: "",
        load: Load::Data,
    },
    Row {
        name: "a 30x redirect to another origin",
        lever: "",
        load: Load::Redirected,
    },
    Row {
        name: "a document.domain write",
        lever: r#"<script>try { document.domain = "other.test" } catch (e) {}</script>"#,
        load: Load::Served,
    },
];

/// A one-pixel GIF, so a cross-origin `<img>` is an ordinary request, not a decode failure.
const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\
\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";

const READ_PROBE: &str = "<p id=o></p><script>document.getElementById('o').textContent = \
localStorage.getItem('probe') || 'none';</script>";

/// One loopback host: its own origin (address plus port), cookie and request log.
struct Host {
    label: &'static str,
    base: String,
    seen: Seen,
    listener: std::net::TcpListener,
}

fn bind(ip: &str, label: &'static str) -> Host {
    let listener = std::net::TcpListener::bind((ip, 0)).expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    Host {
        label,
        base,
        seen: Seen::default(),
        listener,
    }
}

impl Host {
    /// Serve `page` at `/page` — or a 302 to `redirect` — the host's label at every other path,
    /// and a GIF at `/img`; record every request head, one request per connection.
    fn serve(&self, page: String, redirect: Option<String>) {
        let listener = self.listener.try_clone().expect("clone the listener");
        let seen = self.seen.clone();
        let label = self.label;
        let cookie = format!("Set-Cookie: r{label}=1; Path=/\r\n");
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&raw).into_owned();
                seen.lock().unwrap().push(head.clone());
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let (response, body): (String, &[u8]) = match (path.as_str(), &redirect) {
                    ("/page", Some(target)) => (
                        format!(
                            "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\n\
                             Connection: close\r\n\r\n"
                        ),
                        b"",
                    ),
                    ("/page", None) => (
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n{cookie}\
                             Content-Length: {}\r\nConnection: close\r\n\r\n",
                            page.len()
                        ),
                        page.as_bytes(),
                    ),
                    ("/img", _) => (
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/gif\r\nContent-Length: {}\r\n\
                             Connection: close\r\n\r\n",
                            GIF.len()
                        ),
                        GIF,
                    ),
                    _ => (
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\
                             Connection: close\r\n\r\n{label}",
                            label.len()
                        ),
                        b"",
                    ),
                };
                stream.write_all(response.as_bytes()).ok();
                stream.write_all(body).ok();
            }
        });
    }
}

/// The row's page for host `label`, whose cross-origin references go to `far`.
fn page_html(row: &Row, far: &str, label: &str) -> String {
    let probe = PROBE.replace("FAR", far).replace("SELF", label);
    let lever = row.lever.replace("FAR", far);
    format!(
        "<!doctype html><title>{}</title><head>{lever}</head><body><p id=out></p>\
         <img src=\"{far}/img\" alt=\"\"><script>{probe}</script></body>",
        row.name
    )
}

/// `html` as a percent-encoded `data:` URL: every byte outside the safe set is escaped, so the URL
/// parser has nothing to decide about the payload.
fn data_url(html: &str) -> String {
    let mut url = String::from("data:text/html,");
    for byte in html.bytes() {
        if byte.is_ascii_alphanumeric() {
            url.push(byte as char);
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

/// The origin `url` names, serialized: an opaque address (`data:`, an empty string) is "null".
fn origin_of(url: &str) -> String {
    url::Url::parse(url)
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_default()
}

fn header(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().to_owned())
    })
}

fn cookies(head: &str) -> Vec<String> {
    header(head, "cookie")
        .map(|value| value.split(';').map(|c| c.trim().to_owned()).collect())
        .unwrap_or_default()
}

/// The request for `path` among `heads`, if the host saw one.
fn request(heads: &[String], path: &str) -> Option<String> {
    heads
        .iter()
        .rev()
        .find(|head| head.split_whitespace().nth(1) == Some(path))
        .cloned()
}

/// The request heads a host saw since `mark`.
fn since(seen: &Seen, mark: usize) -> Vec<String> {
    seen.lock().unwrap()[mark..].to_vec()
}

/// What the document reported about itself: one `key=value` line per probe.
fn field(log: &str, key: &str) -> String {
    log.lines()
        .find_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            (k == key).then(|| v.to_owned())
        })
        .unwrap_or_default()
}

/// Wait until `seen` holds `count` heads past `mark`. Those requests run on another thread and
/// nothing syncs them to the event loop, so this spins on the condition, bounded — never sleeps.
fn wait_for(seen: &Seen, mark: usize, count: usize, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if since(seen, mark).len() >= count {
            return;
        }
        assert!(Instant::now() < deadline, "{what} never arrived");
        std::hint::spin_loop();
    }
}

/// Run the page's fetches and timers until none is in flight.
fn settle(page: &mut PageDoc) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while page.next_timer().is_some() {
        page.tick(Instant::now());
        assert!(Instant::now() < deadline, "a fetch never settled");
    }
}

/// `localStorage.getItem("probe")` as a fresh document of `origin` reads it: what the browser would
/// hand a page of that site, not the test's guess at a file name.
fn stored(origin: &str) -> Option<String> {
    let page = meow_shell::build_page(READ_PROBE, &format!("{origin}/read"), None);
    let value = page
        .get_element_by_id("o")
        .and_then(|id| page.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    drop(page);
    (value != "none").then_some(value)
}

/// Check one loaded document against the URL it was loaded from: its own origin for its storage and
/// every request it makes, and no other origin for either. Returns the refresh it declares, if any,
/// so the caller can land it as the window would.
fn check(
    row: &Row,
    page: &Page,
    a: &Host,
    b: &Host,
    marks: (usize, usize),
    dir: &Path,
    came_from: Option<&str>,
) -> Option<meow_nav::Refresh> {
    let want = origin_of(&page.target);
    let own = if want == origin_of(&a.base) {
        Some(a)
    } else if want == origin_of(&b.base) {
        Some(b)
    } else {
        None
    };
    // The host the document's own `<img>` names: the other origin, or B for an opaque document.
    let far = match own {
        Some(own) if own.label == a.label => b,
        Some(_) => a,
        None => b,
    };
    let far_mark = if far.label == a.label {
        marks.0
    } else {
        marks.1
    };

    let mut doc = meow_shell::build_page_with_referrer(
        &page.html,
        &page.target,
        None,
        page.script_policy.as_ref(),
        page.referrer.as_deref(),
        meow_shell::new_window_name(),
        page.charset,
        Some(page.content_type.as_str()),
        page.last_modified.as_deref(),
    );
    settle(&mut doc);
    // The document's own `<img>` goes to the other host: one request from another thread, which
    // must land before the document is dropped, or there is nothing left to inspect.
    if own.is_some() {
        wait_for(
            &far.seen,
            far_mark,
            1,
            &format!("{}: the cross-origin image", row.name),
        );
    }
    let log = doc
        .query_selector("#out")
        .ok()
        .flatten()
        .and_then(|id| doc.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    let refresh = meow_shell::page_refresh(&doc, &page.target);
    drop(doc);

    assert_eq!(
        origin_of(&field(&log, "href")),
        want,
        "{}: the document reports another origin than {}",
        row.name,
        page.target
    );
    assert_eq!(
        field(&log, "pushed"),
        "threw",
        "{}: pushState to another origin's path succeeded",
        row.name
    );
    assert_eq!(
        field(&log, "store"),
        "ok",
        "{}: a storage write was refused",
        row.name
    );
    let referrer = field(&log, "ref");
    match came_from {
        None => assert_eq!(referrer, "", "{}: a typed load named a referrer", row.name),
        Some(from) => assert!(
            referrer.is_empty() || referrer == format!("{from}/"),
            "{}: document.referrer {referrer:?} names more than the initiator's origin",
            row.name
        ),
    }

    let (a_heads, b_heads) = (since(&a.seen, marks.0), since(&b.seen, marks.1));
    let Some(own) = own else {
        // An opaque origin is nobody's: no store file, no request that carries a site's identity.
        assert_eq!(
            field(&log, "fetch"),
            "refused",
            "{}: a data: document fetched",
            row.name
        );
        assert_eq!(
            field(&log, "xhr"),
            "refused",
            "{}: a data: document sent an XHR",
            row.name
        );
        assert_eq!(
            std::fs::read_dir(dir).expect("storage dir").count(),
            0,
            "{}: a data: document wrote a store file",
            row.name
        );
        assert_eq!(
            stored(&a.base),
            None,
            "{}: a data: document wrote into A's storage",
            row.name
        );
        assert!(
            a_heads.is_empty(),
            "{}: a data: document contacted A: {a_heads:?}",
            row.name
        );
        if let Some(img) = request(&b_heads, "/img") {
            assert!(
                cookies(&img).is_empty(),
                "{}: an opaque document's request carried a cookie: {img}",
                row.name
            );
            assert!(
                header(&img, "referer").is_none(),
                "{}: an opaque document's request carried a Referer: {img}",
                row.name
            );
        }
        return refresh;
    };

    let (own_heads, far_heads) = if own.label == a.label {
        (&a_heads, &b_heads)
    } else {
        (&b_heads, &a_heads)
    };
    let own_cookie = format!("r{}=1", own.label);
    let far_cookie = format!("r{}=1", far.label);
    for path in ["/x", "/xhr", "/post"] {
        let head = request(own_heads, path).unwrap_or_else(|| {
            panic!(
                "{}: {path} never reached the document's own host {}",
                row.name, own.base
            )
        });
        let sent = cookies(&head);
        assert!(
            sent.iter().any(|cookie| cookie == &own_cookie),
            "{}: {path} went without the document's own cookie: {head}",
            row.name
        );
        assert!(
            !sent.iter().any(|cookie| cookie == &far_cookie),
            "{}: {path} carried the other origin's cookie: {head}",
            row.name
        );
        assert_eq!(
            header(&head, "referer").as_deref(),
            Some(page.target.as_str()),
            "{}: {path} named the wrong referrer",
            row.name
        );
    }
    let post = request(own_heads, "/post").expect("the POST fetch");
    assert_eq!(
        header(&post, "origin").as_deref(),
        Some(want.as_str()),
        "{}: a POST fetch named another origin: {post}",
        row.name
    );
    assert!(
        request(far_heads, "/x").is_none(),
        "{}: a fetch left the document's origin",
        row.name
    );
    let img = request(far_heads, "/img").unwrap_or_else(|| {
        panic!(
            "{}: the cross-origin image never reached {}",
            row.name, far.base
        )
    });
    assert!(
        cookies(&img).is_empty(),
        "{}: a cross-origin request carried a cookie: {img}",
        row.name
    );
    assert_eq!(
        header(&img, "referer"),
        Some(format!("{want}/")),
        "{}: a cross-origin request named more than the origin",
        row.name
    );
    assert_eq!(
        stored(&want).as_deref(),
        Some(own.label),
        "{}: its storage write did not land in {want}",
        row.name
    );
    assert_ne!(
        stored(&origin_of(&far.base)).as_deref(),
        Some(own.label),
        "{}: its storage write landed in {}",
        row.name,
        far.base
    );
    refresh
}

/// The broker of this file: a page cannot give itself another site's identity, whichever lever it
/// pulls. A row fails by itself the day a lever starts working — it never needs a human to notice.
#[test]
fn a_documents_origin_is_the_url_it_was_loaded_from() {
    let base_dir = std::env::temp_dir().join(format!("meow-origin-{}", std::process::id()));
    let mut nav = Navigator::new(".".into());
    for (i, row) in ROWS.iter().enumerate() {
        let dir = base_dir.join(format!("row{i}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("storage dir");
        meow_js::set_storage_dir(Some(dir.clone()));

        let a = bind(&format!("127.0.0.{}", 10 + 2 * i), "a");
        let b = bind(&format!("127.0.0.{}", 11 + 2 * i), "b");
        let redirect = matches!(row.load, Load::Redirected).then(|| format!("{}/page", b.base));
        a.serve(page_html(row, &b.base, "a"), redirect);
        b.serve(page_html(row, &a.base, "b"), None);

        let target = match row.load {
            Load::Data => data_url(&page_html(row, &b.base, "data")),
            _ => format!("{}/page", a.base),
        };
        let mut marks = (a.seen.lock().unwrap().len(), b.seen.lock().unwrap().len());
        let mut page = nav.enter(&target);
        assert!(
            !page.failed,
            "{}: {target} did not load: {}",
            row.name, page.html
        );
        let mut came_from: Option<String> = None;
        // A page's refresh is followed once — the row is one page-controlled navigation. A page that
        // refreshes in a circle is bounded by the shell's own chain cap (the window's
        // `RefreshChain`), not by this loop, which must never follow a page wherever it points.
        for hop in 0..=1 {
            let prior: Vec<(String, Option<String>)> = [&a, &b]
                .into_iter()
                .map(|host| (host.base.clone(), stored(&host.base)))
                .collect();
            let loaded = origin_of(&page.target);
            let refresh = check(row, &page, &a, &b, marks, &dir, came_from.as_deref());
            for (host, was) in prior {
                if origin_of(&host) != loaded {
                    assert_eq!(
                        stored(&host),
                        was,
                        "{}: a page changed {host}'s storage",
                        row.name
                    );
                }
            }
            let Some(refresh) = refresh else { break };
            if hop == 1 {
                break;
            }
            came_from = Some(loaded);
            marks = (a.seen.lock().unwrap().len(), b.seen.lock().unwrap().len());
            page = nav.follow_refresh(refresh.url);
            assert!(
                !page.failed,
                "{}: its refresh did not load: {}",
                row.name, page.html
            );
        }
    }
    let _ = std::fs::remove_dir_all(&base_dir);
}
