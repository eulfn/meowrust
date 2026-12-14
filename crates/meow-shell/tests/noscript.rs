//! A `<noscript>` with scripting on. Blitz parses with scripting off, so the element's content is built
//! as real elements; a scripting browser keeps it as raw text. The shell rewrites it after the parse, and
//! this checks the result: text children instead of elements, and an `<img>` inside it is never fetched.
//! Window-free, through a loopback server that records every path it is asked for.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use blitz_traits::time::Timestamp;
use meow_shell::page::PageDoc;

type Log = Arc<Mutex<Vec<String>>>;

/// A loopback server that answers every path with `body` and records what it was asked for, so a
/// resource the page does not really have is a request that never happened.
fn serve(body: String) -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let log: Log = Arc::default();
    let record = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 2048];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            record.lock().unwrap().push(path);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, log)
}

/// The page `url` serves, built and laid out the way the shell builds it.
fn page(url: &str) -> PageDoc {
    let fetched = meow_shell::nav::fetch_page(url).expect("the page loads");
    let mut doc = meow_shell::build_page(&fetched.html, &fetched.final_url, None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    doc
}

/// The children of the first `<noscript>`, as (is an element, text) pairs.
fn noscript_children(doc: &PageDoc) -> Vec<(bool, String)> {
    let noscript = doc
        .query_selector("noscript")
        .expect("selector")
        .expect("a noscript");
    doc.get_node(noscript)
        .expect("node")
        .children
        .iter()
        .map(|&child| {
            let node = doc.get_node(child).expect("a child");
            (node.is_element(), node.text_content())
        })
        .collect()
}

#[test]
fn a_noscript_holds_its_markup_as_text_and_its_image_is_never_fetched() {
    let (base, log) = serve(
        "<!doctype html><title>N</title><body>\
         <noscript><p>x</p><img src=\"/a.png\"></noscript></body>"
            .to_owned(),
    );
    let doc = page(&format!("{base}/page"));
    let children = noscript_children(&doc);
    assert!(
        children.iter().all(|(element, _)| !element),
        "the noscript kept its elements: {children:?}"
    );
    assert_eq!(
        children.len(),
        1,
        "the markup is one text node: {children:?}"
    );
    assert!(
        children[0].1.contains("<p>x</p>"),
        "the text node does not hold the markup: {:?}",
        children[0].1
    );
    assert!(
        doc.query_selector("noscript img")
            .expect("selector")
            .is_none(),
        "the img inside the noscript is a real element"
    );
    assert!(
        !log.lock().unwrap().iter().any(|path| path == "/a.png"),
        "the noscript's image was fetched"
    );
}

#[test]
fn a_noscript_in_the_head_is_text_too() {
    let (base, _log) = serve(
        "<!doctype html><html><head>\
         <noscript><link rel=stylesheet href=\"/s.css\"><p>h</p></noscript></head>\
         <body><p>x</p></body></html>"
            .to_owned(),
    );
    let doc = page(&format!("{base}/page"));
    let children = noscript_children(&doc);
    assert!(
        children.iter().all(|(element, _)| !element),
        "the head noscript kept its elements: {children:?}"
    );
    assert_eq!(
        children.len(),
        1,
        "the markup is one text node: {children:?}"
    );
    assert!(
        children[0].1.contains("<p>h</p>") && children[0].1.contains("link"),
        "the text node does not hold the markup: {:?}",
        children[0].1
    );
    assert!(
        doc.query_selector("noscript p")
            .expect("selector")
            .is_none(),
        "the p inside the head noscript is a real element"
    );
}
