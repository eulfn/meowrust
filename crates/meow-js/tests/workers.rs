//! Dedicated workers (D374): `new Worker(url)` runs a same-origin script on its own thread with no DOM,
//! and the page and the worker talk only through messages. Loopback only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, start};

/// Serves each path's script from `files`, a 404 for anything else.
fn serve(files: &'static [(&'static str, &'static str)]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let request = String::from_utf8_lossy(&raw).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("");
            let response = match files.iter().find(|(p, _)| *p == path) {
                Some((_, body)) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned(),
            };
            stream.write_all(response.as_bytes()).ok();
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

/// What the event loop does, until `#o` holds `want` or the time is up; answers what it holds.
fn until(doc: &mut BaseDocument, js: &Js, want: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        js.enter(doc, |_| js.poll_fetches());
        let got = text(doc, "o");
        if got == want || Instant::now() > deadline {
            return got;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_worker_answers_a_message_with_one_of_its_own() {
    let base = serve(&[(
        "/echo.js",
        "onmessage = function (e) { postMessage({ got: e.data.n * 2, from: self.location.href.slice(-7), dom: typeof document }); };",
    )]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var w = new Worker("/echo.js");
          w.onmessage = function (e) {
            document.getElementById("o").textContent = e.data.got + " " + e.data.from + " " + e.data.dom + " " + (e instanceof MessageEvent);
          };
          w.postMessage({ n: 21 });
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(
        until(&mut doc, &js, "42 echo.js undefined true"),
        "42 echo.js undefined true"
    );
}

#[test]
fn a_worker_has_timers_listeners_and_import_scripts() {
    let base = serve(&[
        (
            "/lib.js",
            "var helper = function (x) { return 'lib:' + x; };",
        ),
        (
            "/main.js",
            "importScripts('lib.js'); addEventListener('message', function (e) { setTimeout(function () { postMessage(helper(e.data)); }, 10); });",
        ),
    ]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var w = new Worker("main.js");
          w.addEventListener("message", function (e) { document.getElementById("o").textContent = e.data; });
          w.postMessage("hi");
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(until(&mut doc, &js, "lib:hi"), "lib:hi");
}

#[test]
fn a_throwing_or_missing_worker_script_fires_error_on_the_worker() {
    let base = serve(&[("/bad.js", "throw new Error('boom');")]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var seen = [];
          function note(e) {
            seen.push(e.type + ":" + /boom|404/.test(e.message));
            if (seen.length === 2) document.getElementById("o").textContent = seen.sort().join(" ");
          }
          new Worker("/bad.js").onerror = note;
          new Worker("/missing.js").addEventListener("error", note);
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(
        until(&mut doc, &js, "error:true error:true"),
        "error:true error:true"
    );
}

#[test]
fn a_cross_origin_worker_url_is_a_security_error() {
    let base = serve(&[]);
    let (doc, _js) = page(
        r#"<p id="o">waiting</p><script>
          try { new Worker("http://127.0.0.1:1/x.js"); document.getElementById("o").textContent = "made"; }
          catch (e) { document.getElementById("o").textContent = e.name; }
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "SecurityError");
}

#[test]
fn terminate_stops_a_busy_worker_and_close_ends_one_from_inside() {
    let base = serve(&[
        ("/spin.js", "postMessage('up'); while (true) {}"),
        (
            "/bye.js",
            "postMessage('bye'); close(); postMessage('after close');",
        ),
    ]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var log = [];
          var spin = new Worker("/spin.js");
          spin.onmessage = function (e) { log.push(e.data); spin.terminate(); };
          var bye = new Worker("/bye.js");
          bye.onmessage = function (e) { log.push(e.data); };
          setInterval(function () {
            if (log.length >= 2) document.getElementById("o").textContent = log.sort().join(" ");
          }, 5);
        </script>"#,
        &format!("{base}/page.html"),
    );
    let started = Instant::now();
    let deadline = started + Duration::from_secs(10);
    // Timers are the shell's to run; tick them while polling.
    loop {
        js.enter(&mut doc, |_| js.poll_fetches());
        js.enter(&mut doc, |_| js.tick(Instant::now()));
        if text(&doc, "o") != "waiting" || Instant::now() > deadline {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(text(&doc, "o"), "bye up");
    // Both workers are gone: the busy one was stopped mid-loop, the other ended itself.
    let deadline = Instant::now() + Duration::from_secs(3);
    while js.has_pending_fetches() && Instant::now() < deadline {
        js.enter(&mut doc, |_| js.poll_fetches());
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        !js.has_pending_fetches(),
        "a worker outlived terminate() or close()"
    );
    assert!(
        started.elapsed() < Duration::from_millis(1900),
        "terminate waited for the budget"
    );
}

#[test]
fn a_page_may_run_only_a_few_workers_at_once() {
    let base = serve(&[("/idle.js", "onmessage = function () {};")]);
    let (doc, _js) = page(
        r#"<p id="o">waiting</p><script>
          var made = 0, error = "";
          try { for (var i = 0; i < 20; i++) { new Worker("/idle.js"); made++; } }
          catch (e) { error = e.name; }
          document.getElementById("o").textContent = made + " " + error;
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(text(&doc, "o"), "8 QuotaExceededError");
}
