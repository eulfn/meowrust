//! A page's external scripts can be fetched off its thread: `Js::prefetch_scripts` starts the fetches
//! and returns at once, `scripts_fetched` says when they have landed (and the wake callback fires), and
//! `run_scripts` then runs the bodies it already has instead of fetching them again. The window uses
//! this to stay usable while a heavy page's scripts download after its first frame.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, WindowName, prepare};

/// A loopback server that answers `GET /<n>.js` with a script appending `<n>;` to `#log` after holding
/// the request for `hold`, and counts the requests it served.
fn serve(hold: Duration) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&requests);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let counter = Arc::clone(&counter);
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let read = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..read]).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                counter.fetch_add(1, Ordering::SeqCst);
                thread::sleep(hold);
                let index = path.trim_start_matches('/').trim_end_matches(".js");
                let body = format!("document.getElementById(\"log\").textContent += \"{index};\";");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    (base, requests)
}

fn page(scripts: &str, base: &str) -> (BaseDocument, Js) {
    let url = format!("{base}/page.html");
    let doc = HtmlDocument::from_html(
        &format!("<!doctype html><body><p id=log></p>{scripts}</body>"),
        DocumentConfig {
            base_url: Some(url.clone()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let js = prepare(
        &doc,
        Some(&url),
        None,
        Rc::new(WindowName::default()),
        "",
        "UTF-8",
        "text/html",
        "",
    )
    .expect("the page has scripts");
    (doc, js)
}

fn log(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("log").expect("the log element");
    doc.get_node(id).expect("node").text_content()
}

fn three() -> String {
    (0..3)
        .map(|i| format!("<script src=\"/{i}.js\"></script>"))
        .collect()
}

#[test]
fn a_prefetch_returns_at_once_and_the_run_uses_what_it_fetched() {
    let (base, requests) = serve(Duration::from_millis(400));
    let (mut doc, mut js) = page(&three(), &base);
    let woken = Arc::new(AtomicUsize::new(0));
    let wake = Arc::clone(&woken);
    let started = Instant::now();
    js.prefetch_scripts(&doc, move || {
        wake.fetch_add(1, Ordering::SeqCst);
    });
    assert!(
        started.elapsed() < Duration::from_millis(250),
        "the prefetch waited for the network ({:?})",
        started.elapsed()
    );
    assert!(
        !js.scripts_fetched(),
        "three held scripts cannot have landed yet"
    );
    while !js.scripts_fetched() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the fetch never ended"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        woken.load(Ordering::SeqCst),
        1,
        "the wake fires once, when the fetch ends"
    );
    assert_eq!(log(&doc), "", "a prefetch runs nothing");
    let run = Instant::now();
    let errors = js.run_scripts(&mut doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "0;1;2;");
    assert_eq!(requests.load(Ordering::SeqCst), 3, "the run fetched again");
    assert!(
        run.elapsed() < Duration::from_millis(300),
        "the run waited on the network ({:?})",
        run.elapsed()
    );
}

#[test]
fn a_run_before_the_fetch_lands_waits_for_it_and_fetches_once() {
    let (base, requests) = serve(Duration::from_millis(200));
    let (mut doc, mut js) = page(&three(), &base);
    js.prefetch_scripts(&doc, || {});
    let errors = js.run_scripts(&mut doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "0;1;2;");
    assert_eq!(requests.load(Ordering::SeqCst), 3);
}

#[test]
fn a_page_with_nothing_to_fetch_is_fetched_already() {
    let (base, requests) = serve(Duration::ZERO);
    let (mut doc, mut js) = page(
        "<script>document.getElementById('log').textContent = 'inline;'</script>",
        &base,
    );
    assert!(js.scripts_fetched(), "no prefetch is no wait");
    js.prefetch_scripts(&doc, || {});
    assert!(js.scripts_fetched());
    js.run_scripts(&mut doc);
    assert_eq!(log(&doc), "inline;");
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}
