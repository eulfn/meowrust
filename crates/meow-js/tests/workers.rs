//! Dedicated workers (D374): `new Worker(url)` runs a same-origin script on its own thread with no DOM,
//! and the page and the worker talk only through messages. Loopback only.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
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

/// [`serve`], counting the requests it takes.
fn serve_counted(files: &'static [(&'static str, &'static str)]) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&hits);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            counted.fetch_add(1, Ordering::Relaxed);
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
    (base, hits)
}

/// What [`serve_replies`] answers for one path: a JavaScript body, or a `302` to another URL.
#[derive(Clone)]
enum Reply {
    Script(&'static str),
    Redirect(String),
}

/// [`serve_counted`] with redirects: each listed path answers a script or a `302`, anything else a
/// 404, and requests whose path is `counted` are tallied.
fn serve_replies(
    replies: Vec<(&'static str, Reply)>,
    counted: &'static str,
) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let tallied = Arc::clone(&hits);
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
            if path == counted {
                tallied.fetch_add(1, Ordering::Relaxed);
            }
            let response = match replies.iter().find(|(p, _)| *p == path).map(|(_, r)| r) {
                Some(Reply::Script(body)) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                Some(Reply::Redirect(to)) => format!(
                    "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned(),
            };
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, hits)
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
fn a_worker_has_base64_text_encoding_and_crypto() {
    let base = serve(&[(
        "/globals.js",
        r#"const encoder = new TextEncoder();
        const decoder = new TextDecoder();
        const bytes = new Uint8Array(16);
        const bom = encoder.encode("\uFEFFmeow");
        postMessage({
          token: atob("bWVv \ndw=="),
          latin1: btoa("\xff"),
          ascii: decoder.decode(encoder.encode("meow")),
          unicode: decoder.decode(encoder.encode("猫🐈")),
          bom: decoder.decode(bom),
          keptBOM: new TextDecoder("utf8", { ignoreBOM: true }).decode(bom),
          sameArray: crypto.getRandomValues(bytes) === bytes,
          bytes: Array.from(bytes),
          uuid: crypto.randomUUID()
        });"#,
    )]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          new Worker("/globals.js").onmessage = function (e) {
            var r = e.data;
            document.getElementById("o").textContent = [
              r.token === "meow", r.latin1 === "/w==", r.ascii === "meow", r.unicode === "猫🐈",
              r.bom === "meow", r.keptBOM === "\uFEFFmeow", r.sameArray,
              r.bytes.length === 16 && r.bytes.some(function (b) { return b !== 0; }),
              /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(r.uuid)
            ].join(" ");
          };
        </script>"#,
        &format!("{base}/page.html"),
    );
    let want = "true true true true true true true true true";
    assert_eq!(until(&mut doc, &js, want), want);
}

#[test]
fn a_worker_reports_global_argument_errors_and_keeps_running() {
    let base = serve(&[(
        "/errors.js",
        r#"const names = [];
        for (const attempt of [
          () => atob("!"),
          () => crypto.getRandomValues(new Float32Array(1)),
          () => new TextDecoder("latin1"),
          () => new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array([255])),
          () => crypto.getRandomValues(new Uint16Array(32769))
        ]) {
          try { attempt(); names.push("accepted"); }
          catch (e) { names.push(e.name); }
        }
        onmessage = () => postMessage(names.join(" ") + " " + atob("b2s="));"#,
    )]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var w = new Worker("/errors.js");
          w.onmessage = function (e) { document.getElementById("o").textContent = e.data; };
          w.postMessage(null);
        </script>"#,
        &format!("{base}/page.html"),
    );
    let want = "InvalidCharacterError TypeError RangeError TypeError QuotaExceededError ok";
    assert_eq!(until(&mut doc, &js, want), want);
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

/// Serves `files` and also answers `/data.json` with a JSON body and `/echo` with the request's method,
/// its `x-test` header and its body.
fn serve_api(files: &'static [(&'static str, &'static str)]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&raw[..end]).to_ascii_lowercase();
                    let length = head
                        .split_once("content-length:")
                        .and_then(|(_, rest)| rest.split("\r\n").next())
                        .and_then(|n| n.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if raw.len() >= end + 4 + length {
                        break;
                    }
                }
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let request = String::from_utf8_lossy(&raw).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("").to_owned();
            let (kind, body) = if path == "/data.json" {
                ("application/json", r#"{"n":42}"#.to_owned())
            } else if path == "/echo" {
                let method = request.split(' ').next().unwrap_or("").to_owned();
                let lower = request.to_ascii_lowercase();
                let header = lower
                    .split("\r\nx-test: ")
                    .nth(1)
                    .and_then(|r| r.split("\r\n").next())
                    .unwrap_or("-")
                    .to_owned();
                let sent = request.split("\r\n\r\n").nth(1).unwrap_or("").to_owned();
                ("text/plain", format!("{method} {header} {sent}"))
            } else if let Some((_, script)) = files.iter().find(|(p, _)| *p == path) {
                ("text/javascript", (*script).to_owned())
            } else {
                let miss =
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                stream.write_all(miss.as_bytes()).ok();
                continue;
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

#[test]
fn a_worker_can_fetch_and_post_to_its_own_site() {
    let base = serve_api(&[(
        "/net.js",
        "onmessage = async function () {\
           var r = await fetch('/data.json');\
           var j = await r.json();\
           var e = await fetch('echo', { method: 'POST', headers: { 'X-Test': 'yes' }, body: 'hi' });\
           var t = await e.text();\
           var away = 'none';\
           try { await fetch('http://127.0.0.1:1/x'); } catch (err) { away = err.name; }\
           postMessage([r.status, r.ok, r.headers.get('content-type'), j.n, t, away].join(' | '));\
         };",
    )]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var w = new Worker("/net.js");
          w.onmessage = function (e) { document.getElementById("o").textContent = e.data; };
          w.postMessage("go");
        </script>"#,
        &format!("{base}/page.html"),
    );
    let want = "200 | true | application/json | 42 | POST yes hi | TypeError";
    assert_eq!(until(&mut doc, &js, want), want);
}

#[test]
fn a_worker_has_xhr_too() {
    let base = serve_api(&[(
        "/xhr.js",
        "var x = new XMLHttpRequest();\
         x.open('GET', '/data.json');\
         x.onload = function () { postMessage(x.status + ' ' + JSON.parse(x.responseText).n + ' ' + x.readyState); };\
         x.onerror = function () { postMessage('error'); };\
         x.send();",
    )]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          new Worker("/xhr.js").onmessage = function (e) { document.getElementById("o").textContent = e.data; };
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(until(&mut doc, &js, "200 42 4"), "200 42 4");
}

/// A worker's `fetch()` is held to the page's `connect-src`, as the page's own fetch is: a worker
/// cannot reach what its page may not.
#[test]
fn a_worker_fetch_is_held_to_the_pages_connect_src() {
    let base = serve_api(&[(
        "/csp.js",
        "fetch('/data.json').then(r => postMessage('fetched ' + r.status), e => postMessage(e.name));",
    )]);
    let url = format!("{base}/page.html");
    let mut doc = HtmlDocument::from_html(
        r#"<p id="o">waiting</p><script>
          new Worker("/csp.js").onmessage = function (e) { document.getElementById("o").textContent = e.data; };
        </script>"#,
        DocumentConfig {
            base_url: Some(url.clone()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let policy = meow_net::ScriptPolicy::parse("connect-src 'none'");
    let (js, errors) = meow_js::start_with_policy(&mut doc, Some(&url), Some(&policy));
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    assert_eq!(until(&mut doc, &js, "TypeError"), "TypeError");
}

/// `worker-src` (falling back to `child-src`, then `default-src`) holds the script a worker starts
/// from: under `worker-src 'none'` `new Worker` throws and the script is never fetched; `'self'`
/// admits it.
#[test]
fn a_worker_is_held_to_the_pages_worker_src() {
    for (policy, made) in [("worker-src 'none'", false), ("worker-src 'self'", true)] {
        let (base, hits) = serve_counted(&[("/w.js", "postMessage('up');")]);
        let url = format!("{base}/page.html");
        let mut doc = HtmlDocument::from_html(
            r#"<p id="o">waiting</p><script>
              try {
                new Worker("/w.js").onmessage = function (e) { document.getElementById("o").textContent = e.data; };
                document.getElementById("o").textContent = "made";
              } catch (e) { document.getElementById("o").textContent = e.name; }
            </script>"#,
            DocumentConfig {
                base_url: Some(url.clone()),
                html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        )
        .into_inner();
        let policy = meow_net::ScriptPolicy::parse(policy);
        let (js, errors) = meow_js::start_with_policy(&mut doc, Some(&url), Some(&policy));
        assert!(errors.is_empty(), "{errors:?}");
        let js = js.expect("engine");
        if made {
            assert_eq!(
                until(&mut doc, &js, "up"),
                "up",
                "{policy:?}: the worker did not answer"
            );
            assert_eq!(
                hits.load(Ordering::Relaxed),
                1,
                "{policy:?}: the worker's script was not fetched"
            );
        } else {
            assert_eq!(
                until(&mut doc, &js, "SecurityError"),
                "SecurityError",
                "{policy:?}: new Worker did not throw"
            );
            assert_eq!(
                hits.load(Ordering::Relaxed),
                0,
                "{policy:?}: the refused worker's script was fetched"
            );
        }
    }
}

/// A worker's script is held to `worker-src` and the page's origin on every hop, so a redirect the
/// policy refuses is never requested.
#[test]
fn a_worker_script_redirect_is_judged_by_worker_src_on_every_hop() {
    let (base, hits) = serve_replies(
        vec![
            ("/allow/w.js", Reply::Redirect("/other/x.js".into())),
            ("/other/x.js", Reply::Script("postMessage('up');")),
        ],
        "/other/x.js",
    );
    let url = format!("{base}/page.html");
    let mut doc = HtmlDocument::from_html(
        r#"<p id="o">waiting</p><script>
          var w = new Worker("/allow/w.js");
          w.onmessage = function (e) { document.getElementById("o").textContent = e.data; };
          w.onerror = function () { document.getElementById("o").textContent = "blocked"; };
        </script>"#,
        DocumentConfig {
            base_url: Some(url.clone()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let policy = meow_net::ScriptPolicy::parse(&format!("worker-src {base}/allow/"));
    let (js, errors) = meow_js::start_with_policy(&mut doc, Some(&url), Some(&policy));
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    assert_eq!(
        until(&mut doc, &js, "blocked"),
        "blocked",
        "the redirect to a path worker-src refuses ran"
    );
    assert_eq!(
        hits.load(Ordering::Relaxed),
        0,
        "the refused hop was fetched"
    );
}

/// Under `worker-src 'self'`, a same-origin worker script that answers 302 to another origin is
/// refused before the second origin is asked.
#[test]
fn a_worker_script_redirect_cannot_leave_the_pages_origin() {
    let (other, other_hits) = serve_counted(&[("/x.js", "postMessage('up');")]);
    let (base, _) = serve_replies(
        vec![("/w.js", Reply::Redirect(format!("{other}/x.js")))],
        "/w.js",
    );
    let url = format!("{base}/page.html");
    let mut doc = HtmlDocument::from_html(
        r#"<p id="o">waiting</p><script>
          var w = new Worker("/w.js");
          w.onmessage = function (e) { document.getElementById("o").textContent = e.data; };
          w.onerror = function () { document.getElementById("o").textContent = "blocked"; };
        </script>"#,
        DocumentConfig {
            base_url: Some(url.clone()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let policy = meow_net::ScriptPolicy::parse("worker-src 'self'");
    let (js, errors) = meow_js::start_with_policy(&mut doc, Some(&url), Some(&policy));
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("engine");
    assert_eq!(
        until(&mut doc, &js, "blocked"),
        "blocked",
        "a worker script loaded from another origin through a redirect"
    );
    assert_eq!(
        other_hits.load(Ordering::Relaxed),
        0,
        "the other origin was asked"
    );
}

/// A worker that posts as fast as it can is drained a bounded batch per poll, and every message
/// still arrives over the polls that follow.
#[test]
fn a_flooding_worker_is_drained_a_batch_per_poll() {
    let base = serve(&[("/flood.js", "for (var i = 0; i < 300; i++) postMessage(i);")]);
    let (mut doc, js) = page(
        r#"<p id="o">waiting</p><script>
          var n = 0;
          new Worker("/flood.js").onmessage = function () { n++; if (n === 300) document.getElementById("o").textContent = "all"; };
        </script>"#,
        &format!("{base}/page.html"),
    );
    assert_eq!(until(&mut doc, &js, "all"), "all");
}

/// One poll takes at most a batch of a worker's queued messages, however many are waiting, so a
/// worker that posts faster than the page polls cannot hold the page's thread in one drain. The
/// queue is filled before the first poll (no worker thread races it), so the batch is counted.
#[test]
fn one_poll_takes_at_most_a_batch_of_a_workers_waiting_messages() {
    let (mut doc, js) = page(
        "<p id=o></p><script>1</script>",
        "http://127.0.0.1:1/page.html",
    );
    js.queue_worker_messages(200);
    let polls: Vec<usize> = (0..4)
        .map(|_| js.enter(&mut doc, |_| js.poll_fetches()))
        .collect();
    assert_eq!(polls, [64, 64, 64, 8], "messages taken per poll");
}
