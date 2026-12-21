//! The page budget for external scripts: a parsed page can name as many `<script src>` as it has
//! nodes and each body can be 32 MiB (meow-net's cap), and `collect` holds every body until it has
//! run them all — so 300 tags would hold ~10 GiB and the OOM abort takes the window. The same batch
//! needs one deadline: with six workers and no deadline, N stalled scripts hold the window thread for
//! ceil(N/6) x 30 s, and Esc cannot help, because this runs inside `build_page` before the page exists.
//!
//! The servers count what they served, so "fetched no more than the budget" is a number the test reads
//! rather than something it has to time.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{MAX_EXTERNAL_BYTES, MAX_EXTERNAL_SCRIPTS, start, with_batch_deadline};

/// What the fake server served: how many script requests it answered and how many body bytes.
#[derive(Default)]
struct Served {
    requests: AtomicUsize,
    bytes: AtomicUsize,
}

impl Served {
    fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    fn bytes(&self) -> usize {
        self.bytes.load(Ordering::SeqCst)
    }
}

/// A loopback server answering every `GET` with a `size`-byte script body of spaces (valid JavaScript
/// with nothing to parse), counting requests and body bytes.
fn serve_body(size: usize) -> (String, Arc<Served>) {
    serve(Duration::ZERO, size)
}

/// A loopback server that reads each request, holds it for `hold`, and only then answers: a stalled
/// batch. Nothing times out on the server side, so the client's own deadline is what ends the wait.
fn serve_stall(hold: Duration) -> (String, Arc<Served>) {
    serve(hold, 2)
}

fn serve(hold: Duration, size: usize) -> (String, Arc<Served>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let served = Arc::new(Served::default());
    let counter = Arc::clone(&served);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let counter = Arc::clone(&counter);
            thread::spawn(move || {
                let mut stream = stream;
                read_head(&mut stream);
                counter.requests.fetch_add(1, Ordering::SeqCst);
                thread::sleep(hold);
                let body = vec![b' '; size];
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(head.as_bytes()).is_ok() && stream.write_all(&body).is_ok() {
                    counter.bytes.fetch_add(body.len(), Ordering::SeqCst);
                }
            });
        }
    });
    (base, served)
}

/// Reads a request head, so the client has sent the whole request before the server answers.
fn read_head(stream: &mut TcpStream) {
    let mut raw = Vec::new();
    let mut byte = [0u8; 1];
    while !raw.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => raw.push(byte[0]),
            _ => break,
        }
    }
}

fn document(html: &str, base: &str) -> BaseDocument {
    HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(base.to_owned()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner()
}

/// A page naming `count` external scripts.
fn page(count: usize) -> String {
    let scripts: String = (0..count)
        .map(|i| format!("<script src=\"/{i}.js\"></script>"))
        .collect();
    format!("<!doctype html><title>t</title><body><p id=\"log\"></p>{scripts}</body>")
}

/// A page with more script tags than the budget allows fetches only its budget: the count is the
/// page's, not the server's to decide, and every script past it fails like a failed fetch — named,
/// and the page goes on.
#[test]
fn a_page_fetches_at_most_its_budget_of_external_scripts() {
    let (base, served) = serve_body(64);
    let mut doc = document(&page(MAX_EXTERNAL_SCRIPTS + 44), &base);

    let (js, errors) = start(&mut doc, Some(&base));
    drop(js);

    assert_eq!(
        served.requests(),
        MAX_EXTERNAL_SCRIPTS,
        "the page fetched more or fewer scripts than its budget allows"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("too many external scripts")),
        "the scripts past the budget failed without naming it: {errors:?}"
    );
}

/// The bytes a page's scripts add up are budgeted too: 1 MiB per body, so the 32 MiB sum is what
/// closes the page, and it closes before the count cap does. A fetch already in flight when the sum is
/// spent still lands, which is why the bound allows the workers' own bodies on top.
#[test]
fn a_page_fetches_at_most_its_budget_of_script_bodies() {
    let (base, served) = serve_body(1 << 20);
    let mut doc = document(&page(300), &base);

    let (js, errors) = start(&mut doc, Some(&base));
    drop(js);

    // Six fetches may be in flight when the last body that fit is charged (the batch's worker count).
    let in_flight = 6 << 20;
    assert!(
        served.bytes() <= MAX_EXTERNAL_BYTES + in_flight,
        "the page fetched {} bytes of script bodies against a {MAX_EXTERNAL_BYTES} byte budget",
        served.bytes()
    );
    assert!(
        errors.iter().any(|e| e.contains("script bodies over")),
        "the scripts past the body budget failed without naming it: {errors:?}"
    );
}

/// A `data:` module script's body spends what the fetched scripts left of `MAX_EXTERNAL_BYTES`: it
/// is not a second allowance. A page that has fetched part of the budget cannot run a `data:` body
/// on top of it.
#[test]
fn a_data_module_script_body_spends_the_same_body_budget_as_the_fetched_ones() {
    let (base, _served) = serve_body(40);
    let html = "<!doctype html><title>t</title><body><p id=\"log\"></p>\
        <script>function L(s) { document.getElementById('log').textContent = s; }</script>\
        <script src=\"/0.js\"></script>\
        <script type=\"module\" src=\"data:text/javascript,L('data')\"></script></body>";

    // 40 fetched bytes and a 9-byte `data:` body: over a 45-byte budget, inside a 64-byte one.
    let mut doc = document(html, &base);
    let (js, errors) = meow_js::with_external_bytes(45, || start(&mut doc, Some(&base)));
    drop(js);
    let log = doc
        .get_element_by_id("log")
        .expect("the page's log element");
    assert_eq!(
        doc.get_node(log).unwrap().text_content(),
        "",
        "the data: module ran past the shared body budget"
    );
    assert!(
        errors.iter().any(|e| e.contains("script bodies over")),
        "the data: module was not refused for the body budget: {errors:?}"
    );

    let mut doc = document(html, &base);
    let (js, errors) = meow_js::with_external_bytes(64, || start(&mut doc, Some(&base)));
    drop(js);
    let log = doc
        .get_element_by_id("log")
        .expect("the page's log element");
    assert_eq!(
        doc.get_node(log).unwrap().text_content(),
        "data",
        "a data: module inside the shared budget did not run: {errors:?}"
    );
}

/// The "too many external scripts" message belongs only to the scripts past the count cap. A page
/// whose batch the body budget stops must not report the count for scripts it never reached: the
/// fill-in used each script's place in the whole document, inline scripts included, as if it were its
/// place among the external ones.
#[test]
fn only_scripts_past_the_count_cap_are_told_there_are_too_many() {
    let (base, _served) = serve_body(1 << 20);
    let inline: String = (0..250)
        .map(|i| format!("<script>/* {i} */</script>"))
        .collect();
    let scripts: String = (0..MAX_EXTERNAL_SCRIPTS + 44)
        .map(|i| format!("<script src=\"/{i}.js\"></script>"))
        .collect();
    let html = format!("<!doctype html><title>t</title><body>{inline}{scripts}</body>");
    let mut doc = document(&html, &base);

    let (js, errors) = start(&mut doc, Some(&base));
    drop(js);

    let told = errors
        .iter()
        .filter(|e| e.contains("too many external scripts"))
        .count();
    assert_eq!(
        told, 44,
        "the count message named {told} scripts; only the 44 past the cap have too many: {errors:?}"
    );
    assert!(
        errors.iter().any(|e| e.contains("script bodies over")),
        "the body budget did not stop the batch: {errors:?}"
    );
}

/// A stalled batch ends at its deadline, not after every fetch has timed out: the workers take no new
/// script once it has passed, so the page waits for at most the fetches already in flight, and the
/// rest fail with a name and the page goes on.
#[test]
fn a_stalled_script_batch_gives_up_at_its_deadline() {
    // Production's deadline is 15 s and a held fetch has to outlast it, so the wait would be 20: the
    // seam sets a 3 s deadline and the server holds each fetch 4 s — the same ratio, so the batch has
    // to end when the deadline passes rather than when the six in flight finally answer — and the
    // whole test is one 4 s wait instead of 20. Every threshold here is the one the real deadline
    // meets: the six in flight, and the deadline named in the error.
    let deadline = Duration::from_secs(3);
    let hold = Duration::from_secs(4);
    let (base, served) = serve_stall(hold);
    let mut doc = document(&page(300), &base);

    let began = Instant::now();
    let (js, errors) = with_batch_deadline(deadline, || start(&mut doc, Some(&base)));
    let took = began.elapsed();
    drop(js);

    // The deadline, plus the one fetch that was already in flight when it passed (its own timeout).
    let fetch_timeout = Duration::from_secs(30);
    assert!(
        took < deadline + fetch_timeout,
        "a stalled batch took {took:?}, past the deadline plus one fetch"
    );
    assert_eq!(
        served.requests(),
        6,
        "the workers kept taking scripts past the deadline"
    );
    assert!(
        errors.iter().any(|e| e.contains("deadline")),
        "the scripts past the deadline failed without naming it: {errors:?}"
    );
}
