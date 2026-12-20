//! External scripts (F014): the page's `<script src>` files are fetched at the same time and then
//! run in document order. Before the fix each fetch waited for the one before it, so `bbc.com/news` —
//! 50 script tags, 3.0 MB — spent 13.8 s of round-trips before its first frame.
//!
//! The server holds every request open for a fixed time and records how many were in flight at once, so
//! "one at a time" is a number the test reads rather than something it has to time.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{start, start_with_policy};

/// What the fake server saw.
#[derive(Default)]
struct Seen {
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    requests: AtomicUsize,
}

/// A loopback server that answers `GET /<n>.js` with a script appending `<n>` to `#log`, after holding
/// the request for `hold`. Each connection gets its own thread, so concurrency is the client's doing.
fn serve(hold: Duration) -> (String, Arc<Seen>) {
    serve_timed(move |_| hold)
}

/// [`serve`] with a hold chosen from the request path, so one script can be slower than another.
fn serve_timed(hold: impl Fn(&str) -> Duration + Send + Sync + 'static) -> (String, Arc<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Seen::default());
    let counter = Arc::clone(&seen);
    let hold = Arc::new(hold);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let counter = Arc::clone(&counter);
            let hold = Arc::clone(&hold);
            thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let read = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..read]).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let now = counter.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                counter.max_in_flight.fetch_max(now, Ordering::SeqCst);
                counter.requests.fetch_add(1, Ordering::SeqCst);
                thread::sleep(hold(&path));
                counter.in_flight.fetch_sub(1, Ordering::SeqCst);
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
    (base, seen)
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

fn log(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("log").expect("the log element");
    doc.get_node(id).expect("node").text_content()
}

/// Six scripts, each held 300 ms: one after another that is 1.8 s before the first one runs, together it
/// is one hold. The runs are still the document's order, which is the rule that made them serial.
#[test]
fn scripts_are_fetched_at_the_same_time_and_run_in_document_order() {
    let (base, seen) = serve(Duration::from_millis(300));
    let scripts: String = (0..6)
        .map(|i| format!("<script src=\"/{i}.js\"></script>"))
        .collect();
    let mut doc = document(
        &format!("<!doctype html><title>t</title><body><p id=\"log\"></p>{scripts}</body>"),
        &base,
    );

    let began = Instant::now();
    let (js, errors) = start(&mut doc, Some(&base));
    let took = began.elapsed();
    drop(js);

    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        seen.requests.load(Ordering::SeqCst),
        6,
        "one fetch per script"
    );
    assert!(
        seen.max_in_flight.load(Ordering::SeqCst) >= 2,
        "the six scripts were fetched one at a time (max {} in flight)",
        seen.max_in_flight.load(Ordering::SeqCst)
    );
    assert!(
        took < Duration::from_millis(1_200),
        "six 300 ms scripts took {took:?}, so the fetches are still waiting for each other"
    );
    assert_eq!(log(&doc), "0;1;2;3;4;5;", "scripts run in document order");
}

/// A `defer` script waits for the parser's own scripts, then runs in document order even when the
/// first is slower than the second.
#[test]
fn a_deferred_script_waits_for_the_parser_and_keeps_document_order() {
    let (base, _seen) = serve_timed(|path| match path {
        "/slow.js" => Duration::from_millis(400),
        _ => Duration::ZERO,
    });
    let mut doc = document(
        &format!(
            "<p id=log></p><script defer src=\"/slow.js\"></script>\
             <script defer src=\"/fast.js\"></script><script>{LOG}log('parser');</script>"
        ),
        &format!("{base}/page.html"),
    );
    let (js, errors) = start(&mut doc, Some(&format!("{base}/page.html")));
    drop(js);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        log(&doc),
        "parser;slow;fast;",
        "defer scripts ran before the parser's own script or out of order"
    );
}

/// An `async` script runs when its bytes arrive, not in document order.
#[test]
fn an_async_script_runs_when_it_lands_not_in_document_order() {
    let (base, _seen) = serve_timed(|path| match path {
        "/slow.js" => Duration::from_millis(400),
        _ => Duration::ZERO,
    });
    let mut doc = document(
        "<p id=log></p><script async src=\"/slow.js\"></script>\
         <script async src=\"/fast.js\"></script>",
        &format!("{base}/page.html"),
    );
    let (js, errors) = start(&mut doc, Some(&format!("{base}/page.html")));
    drop(js);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        log(&doc),
        "fast;slow;",
        "async scripts still ran in document order"
    );
}

/// A script with neither attribute keeps the old rule: fetched together, run in document order.
#[test]
fn a_script_with_neither_attribute_is_unchanged() {
    let (base, _seen) = serve_timed(|path| match path {
        "/slow.js" => Duration::from_millis(400),
        _ => Duration::ZERO,
    });
    let mut doc = document(
        "<p id=log></p><script src=\"/slow.js\"></script><script src=\"/fast.js\"></script>",
        &format!("{base}/page.html"),
    );
    let (js, errors) = start(&mut doc, Some(&format!("{base}/page.html")));
    drop(js);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "slow;fast;", "a classic script changed order");
}

/// `async` and `defer` mean nothing on an inline script.
#[test]
fn async_and_defer_are_ignored_on_an_inline_script() {
    let (base, _seen) = serve(Duration::ZERO);
    let mut doc = document(
        &format!("<p id=log></p><script async defer>{LOG}log('inline');</script>"),
        &format!("{base}/page.html"),
    );
    let (js, errors) = start(&mut doc, Some(&format!("{base}/page.html")));
    drop(js);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "inline;", "an inline script was deferred");
}

/// [`start`], then what the event loop does: poll until every script the page added has loaded and run.
/// Returns the document and every error, from the start and from the polls.
fn run_added(html: &str, base: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = document(html, base);
    let (js, mut errors) = start(&mut doc, Some(base));
    let js = js.expect("the page has scripts");
    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(&mut doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "an added script never loaded");
        thread::sleep(Duration::from_millis(5));
    }
    errors.extend(js.take_errors());
    (doc, errors)
}

/// Appends `x;` to `#log`.
const LOG: &str = "function log(x) { document.getElementById('log').textContent += x + ';'; }";

#[test]
fn a_script_element_with_src_added_by_script_runs_and_fires_load() {
    let (base, seen) = serve(Duration::ZERO);
    let (doc, errors) = run_added(
        &format!(
            "<p id=log></p><script>{LOG}\
            var s = document.createElement('script');\
            s.src = '/7.js';\
            s.addEventListener('load', function () {{ log('load'); }});\
            document.head.appendChild(s);\
            log('after');</script>"
        ),
        &format!("{base}/page.html"),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "after;7;load;");
    assert_eq!(seen.requests.load(Ordering::SeqCst), 1);
}

#[test]
fn an_added_inline_script_runs_once_as_the_current_script_and_innerhtml_scripts_never_run() {
    let (base, _seen) = serve(Duration::ZERO);
    let (doc, errors) = run_added(
        &format!(
            "<p id=log></p><div id=box></div><script>{LOG}\
            var t = document.createElement('script');\
            t.textContent = \"log('inline:' + (document.currentScript === t))\";\
            document.body.appendChild(t);\
            document.head.appendChild(t);\
            document.getElementById('box').innerHTML = '<script>log(\"innerHTML\")<' + '/script>';\
            log('end');</script>\
            <script>document.body.appendChild(t); log('moved');</script>"
        ),
        &format!("{base}/page.html"),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "end;inline:true;moved;");
}

#[test]
fn a_failing_src_fires_error_and_the_page_goes_on() {
    let (base, _seen) = serve(Duration::ZERO);
    let (doc, errors) = run_added(
        &format!(
            "<p id=log></p><script>{LOG}\
            var s = document.createElement('script');\
            s.src = 'http://127.0.0.1:1/missing.js';\
            s.onerror = function () {{ log('error'); }};\
            s.onload = function () {{ log('load'); }};\
            document.body.appendChild(s);\
            var u = document.createElement('script');\
            u.src = '/3.js';\
            document.body.appendChild(u);</script>"
        ),
        &format!("{base}/page.html"),
    );
    let text = log(&doc);
    assert!(text.contains("error;"), "{text}");
    assert!(text.contains("3;"), "the next script still ran: {text}");
    assert!(!text.contains("load;"), "{text}");
    assert!(
        errors.iter().any(|e| e.contains("missing.js")),
        "{errors:?}"
    );
}

/// A loopback server that answers every request with `body`, for the muting test below.
fn serve_body(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    base
}

/// A browser mutes a non-CORS external script's error as `"Script error."` with no source and line 0:
/// the bytes come from a URL the page did not author, and QuickJS puts the source text in its message
/// (`x is not defined`), so a page could read a token file or another origin through `window.onerror`.
/// The engine's own log line still names the message for the user.
#[test]
fn a_src_scripts_error_text_does_not_reach_the_page() {
    let base = serve_body("topsecret42");
    // The page is on `localhost`, the script on `127.0.0.1`: cross-origin, like the attack.
    let page = format!("{}/page.html", base.replace("127.0.0.1", "localhost"));
    let mut doc = document(
        &format!(
            "<p id=o></p><script>\
             window.onerror = function (m, s, l) {{\
               document.getElementById('o').textContent = m + '|' + s + '|' + l;\
             }};</script>\
             <script src=\"{base}/secret.js\"></script>"
        ),
        &page,
    );
    let (js, errors) = start(&mut doc, Some(&page));
    drop(js);

    let id = doc.get_element_by_id("o").expect("the onerror sink");
    let heard = doc.get_node(id).expect("node").text_content();
    assert_eq!(
        heard, "Script error.||0",
        "the script's message reached the page: {heard}"
    );
    assert!(!heard.contains("topsecret42"), "{heard}");
    assert!(
        errors.iter().any(|e| e.contains("topsecret42")),
        "the engine's own log line lost the message: {errors:?}"
    );
}

/// The page's own build of the box is a machine-speed bet against the shipped 2 s script and 5 s page
/// budgets: about a second here, and a gate's load multiplies it past them. The budgets are proven where
/// they live (`budgets.rs`); this file proves the pass, so the heavy page runs under both test seams.
const BUILD_BUDGET: Duration = Duration::from_secs(60);

#[test]
fn a_page_that_adds_many_scripts_at_once_does_not_stall_the_pass() {
    let (base, _seen) = serve(Duration::ZERO);
    // 10 000 empty inline scripts in one detached box, connected by a single append from a timer. The pass
    // that follows the append must be bounded by the cap and by the page's changes, not by how many the page
    // made: before that, every turn rescanned every entry and walked its parent chain, so the append held
    // the window thread for tens of seconds outside the JS budget (measured at 20 000: 49 s for the run).
    // Building the box costs the page its own time; the append is the window's.
    let html = "<p id=log></p><script>var box = document.createElement('div');\n\
        for (var i = 0; i < 10000; i++) { box.appendChild(document.createElement('script')); }\n\
        setTimeout(function () {\n\
          document.body.appendChild(box);\n\
          document.getElementById('log').textContent = 'done';\n\
        }, 0);</script>";
    let mut doc = document(html, &format!("{base}/page.html"));
    let (errors, took) = meow_js::with_page_budget(BUILD_BUDGET, || {
        meow_js::with_script_budget(BUILD_BUDGET, || {
            let (js, mut errors) = start(&mut doc, Some(&format!("{base}/page.html")));
            let js = js.expect("the page has scripts");

            // The timer's append, and the pass over the entries it connected, in one tick.
            let began = Instant::now();
            js.enter(&mut doc, |_| js.tick(Instant::now()));
            let took = began.elapsed();
            errors.extend(js.take_errors());
            (errors, took)
        })
    });

    // The page made far more scripts than the cap, so the one refusal the cap logs (the entry just over it)
    // is expected; anything else would be the pass failing.
    assert!(
        errors.iter().all(|e| e.contains("too many scripts added")),
        "{errors:?}"
    );
    assert_eq!(log(&doc), "done");
    assert!(
        took < Duration::from_secs(1),
        "the append held the thread for {took:?} with nothing but added scripts"
    );
}

/// Added `src` scripts are threads of their own, so they are held to the same limit `fetch()` has: past
/// it the script gets `error` instead of another blocked thread (a page that adds hundreds to a server
/// that never answers, then reloads, would otherwise pile them up without bound).
#[test]
fn added_scripts_with_src_are_capped_at_the_fetch_limit() {
    let (base, seen) = serve(Duration::from_millis(600));
    let page = format!("{base}/page.html");
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}\n\
            for (var i = 0; i < 20; i++) {{\n\
              var s = document.createElement('script');\n\
              s.src = '/' + i + '.js';\n\
              s.onerror = function () {{ log('error'); }};\n\
              document.body.appendChild(s);\n\
            }}</script>"
        ),
        &page,
    );
    let (js, mut errors) = start(&mut doc, Some(&page));
    let js = js.expect("the page has scripts");
    let deadline = Instant::now() + Duration::from_secs(15);
    while js.has_pending_fetches() {
        js.enter(&mut doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "an added script never loaded");
        thread::sleep(Duration::from_millis(5));
    }
    errors.extend(js.take_errors());

    let asked = seen.requests.load(Ordering::SeqCst);
    assert!(
        asked <= 16,
        "{asked} of 20 scripts reached the server, so the thread cap is not in force"
    );
    assert!(
        seen.max_in_flight.load(Ordering::SeqCst) <= 16,
        "max {} in flight",
        seen.max_in_flight.load(Ordering::SeqCst)
    );
    let refused = errors
        .iter()
        .filter(|e| e.contains("too many script fetches"))
        .count();
    assert_eq!(
        refused,
        20 - asked,
        "each script past the cap is refused: {errors:?}"
    );
}

/// B1's general case, which d313947 left open: the cap counted only the entries still *waiting*, so a page
/// that had already run the cap could park 255 unconnected scripts at the bottom of a detached chain and let
/// an `error` listener insert one more refused `src` script per pass. Every pass rescanned the parked entries,
/// inside one call and outside the JS budget, so a few seconds of page budget bought minutes of window-thread
/// work. The cap now counts what it started too, so the listener's script is never tracked at all.
#[test]
fn a_page_cannot_buy_another_pass_with_an_error_listener() {
    let (base, seen) = serve(Duration::ZERO);
    // Turn one spends the cap: 256 added scripts run, so `started` is at `MAX_ADDED_SCRIPTS` and `waiting` is
    // empty. Turn two (a timer) then parks 255 unconnected scripts at the bottom of a detached chain — the
    // tracking cap still has room for them — and starts a listener that inserts one more refused `src` script
    // per `error`.
    let html = "<p id=log></p><script>var n = 0, again = 0;\n\
        for (var i = 0; i < 256; i++) {\n\
          var s = document.createElement('script'); s.textContent = 'n++'; document.body.appendChild(s);\n\
        }\n\
        setTimeout(function () {\n\
          var deep = document.createElement('div'), e = deep;\n\
          for (var i = 0; i < 50; i++) e = e.appendChild(document.createElement('i'));\n\
          for (var i = 0; i < 255; i++) e.appendChild(document.createElement('script'));\n\
          window.more = function () {\n\
            again++; document.getElementById('log').textContent = String(again);\n\
            var t = document.createElement('script'); t.src = 'x.js';\n\
            t.addEventListener('error', window.more); document.body.appendChild(t);\n\
          };\n\
          window.more();\n\
        }, 0);</script>";
    let mut doc = document(html, &format!("{base}/page.html"));
    let (js, mut errors) = start(&mut doc, Some(&format!("{base}/page.html")));
    let js = js.expect("the page has scripts");

    // The timer's turn: the parking and the listener's first script, then the pass over them.
    let began = Instant::now();
    js.enter(&mut doc, |_| js.tick(Instant::now()));
    let took = began.elapsed();
    errors.extend(js.take_errors());

    // `more()` ran once, as the page asked; the script it made is over the cap and is not tracked, so no
    // `error` fired and the listener never ran again.
    assert_eq!(
        log(&doc),
        "1",
        "the listener was re-entered ({took:?}, {} errors)",
        errors.len()
    );
    assert!(
        errors.len() < 5,
        "{} errors, first: {:?}",
        errors.len(),
        errors.first()
    );
    assert!(
        took < Duration::from_secs(5),
        "the page held the thread for {took:?} to grow its own script list"
    );
    assert_eq!(
        seen.requests.load(Ordering::SeqCst),
        0,
        "a refused script is not fetched"
    );
}

#[test]
fn scripts_adding_scripts_stop_at_the_cap() {
    let (base, _seen) = serve(Duration::ZERO);
    let started = Instant::now();
    let (doc, errors) = run_added(
        "<p id=log></p><script>var n = 0;\
        function next() {\
          n++; document.getElementById('log').textContent = String(n);\
          var s = document.createElement('script'); s.textContent = 'next()';\
          document.body.appendChild(s);\
        }\
        next();</script>",
        &format!("{base}/page.html"),
    );
    // The parsed script made the first; each added one ran and made the next, up to the cap.
    let ran = meow_js::MAX_ADDED_SCRIPTS + 1;
    assert_eq!(log(&doc), ran.to_string());
    assert!(
        errors.iter().any(|e| e.contains("too many scripts")),
        "{errors:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5), "it looped");
}

/// The digests of the body this file's server answers for `/1.js` — `document.getElementById("log")`
/// `.textContent += "1;";` (51 bytes) — (the test server's script appends
/// `1;` to `#log`), computed with `openssl dgst -sha256 -binary | base64` so the test's expectation is
/// not the implementation's own arithmetic. `SHA384_OF_2` is the same digest for `/2.js`: a value that
/// is well-formed and simply does not match `/1.js`.
const SHA256_OF_1: &str = "UheP/4sJXeXCM7Np00YmwGzDWxKhrSXvO0ICH4SxdoU=";
const SHA384_OF_1: &str = "yhsywIKWEYdBCx2WRBHfeoqgP5RgMEWMvZojYHh/piAjQxnzHUEm3Fot6ls3YdQE";
const SHA384_OF_2: &str = "wY7zAa2oLMiB7016kDWWwzLnQawO+M0F4SwFmdd+85gS7B/UjRJLCOKUMqAzabxz";

/// S-sri: a script whose `integrity` digest is right runs like any other.
#[test]
fn a_correct_integrity_digest_runs_the_script() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha384-{SHA384_OF_1}\"></script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "1;", "the pinned script did not run");
}

/// S-sri: a digest that does not match is the one thing subresource integrity exists for — the script
/// must not run, the element must fire `error` as a failed load does, and the page must go on.
#[test]
fn a_wrong_integrity_digest_does_not_run_and_fires_error() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha384-{SHA384_OF_2}\" onerror=\"log('error')\"></script>\
             <script>log('after')</script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    let text = log(&doc);
    assert!(!text.contains("1;"), "the refused script ran: {text}");
    assert!(
        text.contains("error;"),
        "the element did not fire error: {text}"
    );
    assert!(
        text.contains("after;"),
        "the rest of the page did not load: {text}"
    );
    assert!(errors.iter().any(|e| e.contains("integrity")), "{errors:?}");
}

/// S-sri: the attribute is a list. Within the algorithm that counts — the strongest one named — one
/// token that matches the bytes is enough, whatever order the tokens are in, and another algorithm's
/// tokens or an unknown algorithm do not change that.
#[test]
fn a_multi_token_attribute_with_one_matching_token_runs() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    // A well-formed SHA-256 token that is not this file's digest (the SHA-384 body is 48 bytes, so it
    // cannot match a SHA-256 digest) next to the right one.
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha256-{SHA384_OF_2} sha256-{SHA256_OF_1}\"></script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    let text = log(&doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(text.contains("1;"), "no token matched: {text}");

    // An unknown algorithm next to a usable one does not stop the usable one (the spec's rule).
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha999-abc sha384-{SHA384_OF_1}\"></script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    let text = log(&doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        text.contains("1;"),
        "the unknown token stopped the match: {text}"
    );
}

/// S-sri: an attribute with nothing usable in it is not a reason to refuse anything — no `integrity` at
/// all, an empty one, or one whose only tokens name algorithms this build cannot compute keep the
/// behaviour they had before.
#[test]
fn no_attribute_an_empty_one_and_only_unknown_algorithms_all_keep_running() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\"></script>\
             <script src=\"/2.js\" integrity=\"\"></script>\
             <script src=\"/3.js\" integrity=\"sha999-abc\"></script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        log(&doc),
        "1;2;3;",
        "a script without usable metadata was refused"
    );
}

/// S-sri, the spec's rule the first cut of this check missed (30150b4 review 1): when the attribute
/// names more than one algorithm, only the strongest one is compared. A SHA-256 that matches must not
/// stand in for a SHA-512 that does not — otherwise a page pinning two digests is held only to the
/// weakest one an attacker can forge.
#[test]
fn the_strongest_algorithm_named_is_the_one_that_counts() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha256-{SHA256_OF_1} sha512-{SHA384_OF_2}\" \
                     onerror=\"log('error')\"></script>\n             <script>log('after')</script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    let text = log(&doc);
    assert!(
        !text.contains("1;"),
        "the weaker algorithm let it run: {text}"
    );
    assert!(
        text.contains("error;"),
        "the element did not fire error: {text}"
    );
    assert!(
        text.contains("after;"),
        "the rest of the page did not load: {text}"
    );
    assert!(errors.iter().any(|e| e.contains("integrity")), "{errors:?}");
}

/// S-sri (30150b4 review 2): the integrity grammar allows a token's options after `?`, and a browser
/// ignores them. Feeding them to the decoder refused a script whose digest was right.
#[test]
fn a_token_with_options_is_cut_at_the_question_mark() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha384-{SHA384_OF_1}?ct=text/javascript\"></script>"
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    let text = log(&doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        text.contains("1;"),
        "a right digest with options was refused: {text}"
    );
}

/// S-sri (30150b4 review 3): browsers also read base64url and unpadded digests, and some generators
/// emit them. Only the standard padded form used to decode, so those scripts were refused.
#[test]
fn base64url_and_unpadded_digests_are_accepted() {
    let (base, _seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let url = |text: &str| {
        text.replace('+', "-")
            .replace('/', "_")
            .trim_end_matches('=')
            .to_owned()
    };
    let mut doc = document(
        &format!(
            "<p id=log></p><script>{LOG}</script>\
             <script src=\"/1.js\" integrity=\"sha384-{}\" onerror=\"log('error')\"></script>",
            url(SHA384_OF_1)
        ),
        &page,
    );
    let (_, errors) = start(&mut doc, Some(&page));
    let text = log(&doc);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        text.contains("1;"),
        "a base64url digest was refused: {text}"
    );
}

/// S13/CSP3: an external `<script src>` that carries the nonce the policy names runs, even when the
/// policy has no host source. `allows_external` had no nonce, so `script-src 'nonce-R'` refused every
/// nonced script the parser collected.
#[test]
fn a_nonced_external_script_runs_under_a_nonce_policy() {
    let (base, seen) = serve(Duration::ZERO);
    let page = format!("{base}/page.html");
    let mut doc = document(
        "<p id=log></p><script nonce=R src=\"/1.js\"></script>",
        &page,
    );
    let policy = meow_net::ScriptPolicy::parse("script-src 'nonce-R'");
    let (js, errors) = start_with_policy(&mut doc, Some(&page), Some(&policy));
    drop(js);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "1;", "the nonced external script did not run");
    assert_eq!(seen.requests.load(Ordering::SeqCst), 1);
}

/// [`run_added`] under a `Content-Security-Policy`, the way `start_with_policy` installs it.
fn run_added_with_policy(
    html: &str,
    base: &str,
    policy: &meow_net::ScriptPolicy,
) -> (BaseDocument, Vec<String>) {
    let mut doc = document(html, base);
    let (js, mut errors) = start_with_policy(&mut doc, Some(base), Some(policy));
    let js = js.expect("the page has scripts");
    let deadline = Instant::now() + Duration::from_secs(10);
    while js.has_pending_fetches() {
        js.enter(&mut doc, |_| js.poll_fetches());
        assert!(Instant::now() < deadline, "an added script never loaded");
        thread::sleep(Duration::from_millis(5));
    }
    errors.extend(js.take_errors());
    (doc, errors)
}

/// CSP3: under `'strict-dynamic'`, a script the page's own nonced script adds runs — that is what
/// strict-dynamic is for. Only a parser-inserted script without the nonce is refused.
#[test]
fn a_strict_dynamic_page_may_add_its_own_script() {
    let (base, seen) = serve(Duration::ZERO);
    let policy = meow_net::ScriptPolicy::parse("script-src 'nonce-R' 'strict-dynamic' http:");
    let (doc, errors) = run_added_with_policy(
        &format!(
            "<p id=log></p><script nonce=R>{LOG}\
            var s = document.createElement('script');\
            s.src = '/7.js';\
            document.head.appendChild(s);\
            log('after');</script>"
        ),
        &format!("{base}/page.html"),
        &policy,
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "after;7;", "the added script did not run");
    assert_eq!(seen.requests.load(Ordering::SeqCst), 1);
}

/// CSP3: `document.write` markup is parser-inserted, so `'strict-dynamic'` does not extend the
/// page's trust to a `<script src>` it writes: the script runs only with the policy's nonce.
#[test]
fn a_written_script_is_parser_inserted_under_strict_dynamic() {
    let policy = meow_net::ScriptPolicy::parse("script-src 'nonce-R' 'strict-dynamic' http:");
    let (base, seen) = serve(Duration::ZERO);
    let (doc, errors) = run_added_with_policy(
        &format!(
            "<p id=log></p><script nonce=R>{LOG}\
             document.write('<script src=\"/7.js\"><\\/script>');</script>"
        ),
        &format!("{base}/page.html"),
        &policy,
    );
    assert_eq!(log(&doc), "", "a written script ran without the nonce");
    assert_eq!(
        seen.requests.load(Ordering::SeqCst),
        0,
        "the refused written script was fetched"
    );
    assert!(
        errors.iter().any(|e| e.contains("Content-Security-Policy")),
        "the refusal was not reported: {errors:?}"
    );

    // The same write with the nonce runs, as a parser-inserted script with the right nonce does.
    let (base, seen) = serve(Duration::ZERO);
    let (doc, errors) = run_added_with_policy(
        &format!(
            "<p id=log></p><script nonce=R>{LOG}\
             document.write('<script src=\"/7.js\" nonce=\"R\"><\\/script>');</script>"
        ),
        &format!("{base}/page.html"),
        &policy,
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "7;", "the nonced written script did not run");
    assert_eq!(seen.requests.load(Ordering::SeqCst), 1);
}

/// HTML "prepare the script element" steps 10-11: an empty `type` is JavaScript, a non-empty `type` is
/// used whole with `language` ignored, and `language` is the fallback only when `type` is absent. The
/// type must be one of MIME Sniffing 4.6's 16 essence strings exactly, so a parameter makes the
/// element a data block — `text/javascript; charset=utf-8` is not a classic script.
#[test]
fn the_type_and_language_attributes_decide_which_scripts_are_classic() {
    let html = format!(
        "<p id=log></p>\
         <script>{LOG}</script>\
         <script type=''>log('empty')</script>\
         <script language='javascript'>log('language')</script>\
         <script type=' TEXT/JavaScript '>log('spaced')</script>\
         <script type='text/javascript; charset=utf-8'>log('parameter')</script>\
         <script language='vbscript'>log('vbscript')</script>\
         <script>log('none')</script>"
    );
    let mut doc = document(&html, "http://example.test/");
    let (js, errors) = start(&mut doc, Some("http://example.test/"));
    assert!(errors.is_empty(), "{errors:?}");
    assert!(js.is_some(), "the allowed scripts did not start an engine");
    assert_eq!(log(&doc), "empty;language;spaced;none;");
}

/// A server that records every request path and answers each with a script appending its own path's
/// last segment to `#log`.
fn serve_recording() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let paths = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&paths);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let read = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            seen.lock().unwrap().push(path);
            let body = "document.getElementById('log').textContent += 'x;';";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).ok();
        }
    });
    (base, paths)
}

/// The broken-CDN shape `/https://static.example/x.js`: an absolute URL behind a root path. The
/// sub-resource loader already repairs it for stylesheets, fonts and images; a script, parsed or
/// added by the page, gets the same repair, so it is fetched from the server it names and never
/// from the page's own host.
#[test]
fn a_script_src_with_an_absolute_url_behind_a_root_path_is_fetched_from_that_url() {
    let (a, a_paths) = serve_recording();
    let (b, b_paths) = serve_recording();
    let (doc, errors) = run_added(
        &format!(
            "<p id=log></p><script src=\"/{b}/x.js\"></script><script>\
            var s = document.createElement('script');\
            s.src = '/{b}/x.js?v=2';\
            document.head.appendChild(s);</script>"
        ),
        &format!("{a}/page.html"),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "x;x;");
    let b_paths = b_paths.lock().unwrap().clone();
    assert_eq!(b_paths, ["/x.js", "/x.js?v=2"], "server B's requests");
    let a_paths = a_paths.lock().unwrap().clone();
    assert!(
        !a_paths.iter().any(|p| p.starts_with("/http")),
        "the page's own host was asked for the inner URL: {a_paths:?}"
    );
}

/// The repair is only for that shape: a protocol-relative src, a plain root path and a relative one
/// keep their usual meaning.
#[test]
fn ordinary_script_srcs_are_not_repaired() {
    let (a, a_paths) = serve_recording();
    let (b, b_paths) = serve_recording();
    let b_host = b.trim_start_matches("http:");
    let (doc, errors) = run_added(
        &format!(
            "<p id=log></p><script src=\"{b_host}/p.js\"></script>\
            <script src=\"/plain/path.js\"></script><script src=\"rel.js\"></script>"
        ),
        &format!("{a}/dir/page.html"),
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(log(&doc), "x;x;x;");
    assert_eq!(b_paths.lock().unwrap().clone(), ["/p.js"]);
    let mut a_paths = a_paths.lock().unwrap().clone();
    a_paths.sort();
    assert_eq!(a_paths, ["/dir/rel.js", "/plain/path.js"]);
}
