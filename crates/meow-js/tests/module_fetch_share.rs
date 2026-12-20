//! A site's share of module fetch threads survives reloads while workers are still running.
//! This test fills the process's slots, so it needs its own binary.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{start, with_script_budget};

/// Accepts every connection and never answers it; `count` is how many were accepted.
fn serve_holding() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let accepted = count.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            accepted.fetch_add(1, Ordering::Relaxed);
            thread::spawn(move || {
                let _held = stream;
                thread::sleep(Duration::from_secs(40));
            });
        }
    });
    (base, count)
}

/// Serves `body` as JavaScript at every path.
fn serve_module(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut buf = [0u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

/// Threads of this process named `meow-module` (Linux).
fn module_threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .map(|tasks| {
            tasks
                .flatten()
                .filter(|t| {
                    std::fs::read_to_string(t.path().join("comm"))
                        .is_ok_and(|name| name.trim() == "meow-module")
                })
                .count()
        })
        .unwrap_or(0)
}

/// Build `html` as a page at `url`, run its scripts, and return the engine and what the scripts
/// wrote into `#o`.
fn run_page(html: &str, url: &str) -> (Option<meow_js::Js>, String) {
    let mut doc: BaseDocument = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(url.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, _errors) = start(&mut doc, Some(url));
    let out = doc
        .get_element_by_id("o")
        .and_then(|n| doc.get_node(n).map(|n| n.text_content()))
        .unwrap_or_default();
    (js, out)
}

/// A page on a server that never answers, one import per timer callback (each callback gets the
/// whole script budget, so the loader gives up and its fetch thread goes on alone), then a second
/// page on a server that does answer. The first page must not take the second's room.
#[test]
fn a_hanging_page_cannot_take_every_module_fetch_slot_from_another_page() {
    let before = module_threads();
    let (hold, accepted) = serve_holding();
    let hang = format!("{hold}/page.html");
    // The engine is built and the timers are set with the normal budget; only the callbacks run
    // under the short one, so the setup is not cut off by it. The next timer is set before the
    // import: the short budget cuts the callback at its deadline, and the chain must go on.
    let html = "<script>let n = 0; function step() { \
                if (n === 20) return; setTimeout(step, 5); \
                import('/h' + (n++) + '.js').catch(() => {}); } setTimeout(step, 0);</script>";
    let (js, _) = run_page(html, &hang);
    let js = js.expect("the first page's engine");
    // Real ticks, as the shell's event loop gives them: a callback due 5 ms after it was set is
    // always due by the next turn.
    with_script_budget(Duration::from_millis(40), || {
        for _ in 0..25 {
            js.tick(Instant::now() + Duration::from_millis(1));
        }
    });
    drop(js);
    let held = module_threads() - before;

    let (reload, error) = with_script_budget(Duration::from_millis(500), || {
        run_page(
            "<p id=o></p><script type=\"module\">import('/reload.js').catch(e => \
             document.getElementById('o').textContent = e.message);</script>",
            &hang,
        )
    });
    drop(reload);
    assert!(
        error.contains("too many module fetches in flight for this site"),
        "reload escaped the site's share: {error}"
    );

    // A different port on the same IP still belongs to the same site.
    let answer = serve_module("export const v = 'ok';").replace("127.0.0.1", "localhost");
    let (js, log) = with_script_budget(Duration::from_millis(500), || {
        run_page(
            "<p id=o></p><script>function L(s) { document.getElementById('o').textContent = s; }</script>\
             <script type=\"module\">import('/m.js').then((m) => L(m.v), (e) => L('failed: ' + (e && e.message)));</script>",
            &format!("{answer}/page.html"),
        )
    });
    drop(js);
    assert!(
        log.contains("ok"),
        "the second page could not load its module: {log}"
    );
    assert_eq!(
        accepted.load(Ordering::Relaxed),
        8,
        "the first page started more than its share of fetches"
    );
    assert_eq!(
        held, 8,
        "one page held {held} of the browser's module fetch threads"
    );
}
