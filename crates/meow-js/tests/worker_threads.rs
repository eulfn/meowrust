//! Worker threads across pages and workers: a worker's thread, and each of its `fetch()` threads,
//! can wait on the network after the page let go of it (`terminate()`), so the browser counts the
//! threads that are alive, not the handles a page still lists. Its own test binary, because the
//! counts are shared by every page of the process.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

/// `/w.js` is a worker that starts 16 fetches of `/hold` and tells the page how many were refused;
/// `/hold` and `/hold.js` are taken and never answered, so whatever asked for them waits out its
/// timeout.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            thread::spawn(move || {
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut raw = Vec::new();
                let mut buf = [0u8; 1024];
                while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let request = String::from_utf8_lossy(&raw).into_owned();
                if request.split(' ').nth(1) != Some("/w.js") {
                    thread::sleep(Duration::from_secs(40));
                    return;
                }
                let body = "var refused = 0;\
                    for (var i = 0; i < 16; i++) fetch('/hold').catch(function () { refused++; });\
                    setTimeout(function () { postMessage(refused); }, 50);";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).ok();
            });
        }
    });
    base
}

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

fn text(doc: &BaseDocument, id: &str) -> String {
    let node = doc.get_element_by_id(id).expect("element");
    doc.get_node(node).unwrap().text_content()
}

/// One test in two steps, since both steps hold the shared counts for as long as the server makes
/// their threads wait.
#[test]
fn worker_and_worker_fetch_threads_count_until_they_end() {
    let base = serve();
    // Step 1: five workers in turn, each terminated once it has started its 16 fetches. Every
    // fetch thread still waits on `/hold`, so the later workers' fetches must be refused.
    let (mut doc, js) = page(
        r#"<p id="o"></p><script>
          var log = [], round = 0;
          function next() {
            if (round === 5) { document.getElementById('o').textContent = 'done:' + log.join(','); return; }
            round++;
            var w = new Worker('/w.js');
            w.onmessage = function (e) { log.push(e.data); w.terminate(); next(); };
          }
          next();
        </script>"#,
        &format!("{base}/page.html"),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let got = loop {
        js.enter(&mut doc, |_| {
            js.poll_fetches();
            js.tick(Instant::now());
        });
        let got = text(&doc, "o");
        if got.starts_with("done:") {
            break got;
        }
        assert!(
            Instant::now() < deadline,
            "the workers never answered: {got:?}"
        );
        thread::sleep(Duration::from_millis(5));
    };
    let refused: usize = got["done:".len()..]
        .split(',')
        .map(|n| n.parse::<usize>().unwrap())
        .sum();
    assert!(
        refused > 0,
        "80 fetch threads of terminated workers were let wait on the network: {got}"
    );
    drop(js);

    // Step 2: workers whose script never arrives, each terminated at once: their threads wait in
    // the script's load, so past the count `new Worker` throws.
    let (doc, _js) = page(
        r#"<p id="o"></p><script>
          var ok = 0, refused = 0;
          for (var i = 0; i < 40; i++) {
            try { new Worker('/hold.js').terminate(); ok++; } catch (e) { refused++; }
          }
          document.getElementById('o').textContent = ok + ',' + refused;
        </script>"#,
        &format!("{base}/page.html"),
    );
    let got = text(&doc, "o");
    let refused: usize = got.split(',').nth(1).unwrap().parse().unwrap();
    assert!(
        refused > 0,
        "40 terminated workers were let wait on their scripts at once: {got}"
    );
}
