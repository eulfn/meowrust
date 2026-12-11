//! `AbortController`/`AbortSignal` and `fetch(url, { signal })`: an aborted signal sends nothing, an abort
//! while the request is in flight rejects at once (the native result is dropped), and
//! `AbortSignal.timeout` rejects after its delay. Window-free, loopback only.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

/// Reads the request head; a request with no body ends at the blank line.
fn read_request(stream: &mut TcpStream) -> String {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut raw = Vec::new();
    let mut buf = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

/// Answers every request with a small 200 and hands back each request it read.
fn serve() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let request = read_request(&mut stream);
            let body = "{}";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
            tx.send(request).ok();
        }
    });
    (base, rx)
}

/// A page at `url` with its scripts already run, plus its engine.
fn page(html: &str, url: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(url));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

/// What the event loop does: poll until no fetch is in flight. Panics rather than hang.
fn settle(doc: &mut BaseDocument, js: &Js) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "the fetch never settled");
        thread::sleep(Duration::from_millis(2));
    }
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

/// Writes how a promise settled into `#o`: `ok:<status>` or `<error name>:<instanceof DOMException>`.
const REPORT: &str = "function report(p) {\
      var o = document.getElementById('o');\
      p.then(function (r) { o.textContent = 'ok:' + r.status; },\
             function (e) { o.textContent = e.name + ':' + (e instanceof DOMException); });\
    }";

#[test]
fn an_already_aborted_signal_rejects_and_sends_nothing() {
    let (base, seen) = serve();
    let (mut doc, js) = page(
        &format!(
            "<p id=o>waiting</p><script>{REPORT}\
            var c = new AbortController(); c.abort();\
            report(fetch('/x', {{ signal: c.signal }}));</script>"
        ),
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "AbortError:true");
    assert!(!js.has_pending_fetches(), "no request was started");
    settle(&mut doc, &js);
    assert!(
        seen.recv_timeout(Duration::from_millis(300)).is_err(),
        "the server saw a request"
    );
}

#[test]
fn an_abort_after_the_call_rejects_with_abort_error_and_drops_the_result() {
    let (base, _seen) = serve();
    let (mut doc, js) = page(
        &format!(
            "<p id=o>waiting</p><script>{REPORT}\
            var c = new AbortController();\
            report(fetch('/x', {{ signal: c.signal }}));\
            c.abort();</script>"
        ),
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "AbortError:true");
    // The request itself may still finish; its result must not resolve the promise again.
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "AbortError:true");
}

#[test]
fn the_signal_aborts_once_and_says_so() {
    let (mut doc, js) = page(
        "<p id=o></p><script>\
        var c = new AbortController(), s = c.signal, log = [s.aborted];\
        s.onabort = function (e) { log.push('on:' + e.type + ':' + (e.target === s)); };\
        s.addEventListener('abort', function () { log.push('listener'); });\
        c.abort(); c.abort('again');\
        log.push(s.aborted, s.reason.name);\
        try { s.throwIfAborted(); } catch (e) { log.push('threw:' + e.name); }\
        var a = AbortSignal.abort('why'); log.push(a.aborted, a.reason);\
        try { new AbortSignal(); } catch (e) { log.push(e.name); }\
        new AbortController().signal.throwIfAborted(); log.push('quiet');\
        document.getElementById('o').textContent = log.join(',');</script>",
        "http://127.0.0.1:9/page.html",
    );
    assert_eq!(
        text(&doc, "o"),
        "false,on:abort:true,listener,true,AbortError,threw:AbortError,true,why,TypeError,quiet"
    );
    settle(&mut doc, &js);
}

#[test]
fn abort_signal_timeout_rejects_after_its_delay() {
    let (base, _seen) = serve();
    let (mut doc, js) = page(
        &format!(
            "<p id=o>waiting</p><script>{REPORT}\
            report(fetch('/x', {{ signal: AbortSignal.timeout(100) }}));</script>"
        ),
        &format!("{base}/page.html"),
    );
    let t0 = Instant::now();
    js.enter(&mut doc, |_| js.tick(t0));
    assert_eq!(text(&doc, "o"), "waiting", "not before its delay");
    // The timer runs before the result is polled, as when the delay passes first.
    js.enter(&mut doc, |_| js.tick(t0 + Duration::from_millis(400)));
    assert_eq!(text(&doc, "o"), "TimeoutError:true");
    settle(&mut doc, &js);
    assert_eq!(text(&doc, "o"), "TimeoutError:true");
}
