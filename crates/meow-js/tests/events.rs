//! M6 part 2 (D27), window-free: timers, listeners and the extra DOM, driven straight through `Js`.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::{Js, MAX_TIMERS_PER_TICK, Val};

fn start(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, None);
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

/// [`start`], with the document's `Content-Security-Policy`.
fn start_under(policy: &meow_net::ScriptPolicy, html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start_with_policy(&mut doc, None, Some(policy));
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

/// [`start`], keeping the errors the page's scripts raised (a test that expects one).
fn start_keeping_errors(html: &str) -> (BaseDocument, Js, Vec<String>) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, None);
    (doc, js.expect("engine"), errs)
}

/// A loopback server answering every request with a script that records `document.readyState`: an
/// external `src` needs an origin to resolve against.
fn serve_defer() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = "log.push('defer:' + document.readyState);";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/javascript\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    base
}

/// [`start`], with the document's own base: a `src` script resolves against it.
fn start_at(base: &str, html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(base.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errs) = meow_js::start(&mut doc, Some(base));
    assert!(errs.is_empty(), "{errs:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// Run the timers due `ms` after start; returns how many callbacks ran.
fn tick(doc: &mut BaseDocument, js: &Js, ms: u64) -> usize {
    js.enter(doc, |_| js.tick(Instant::now() + Duration::from_millis(ms)))
}

#[test]
fn timers_fire_in_order_and_clear_cancels() {
    let (mut doc, js) = start(
        "<p id=o></p><script>
          var log = [];
          var out = function (s) { return function () { log.push(s); document.getElementById('o').textContent = log.join(','); }; };
          setTimeout(out('c'), 300);
          setTimeout(out('a'), 100);
          setTimeout(out('b'), 100);
          var dead = setTimeout(out('X'), 200);
          clearTimeout(dead);
          var n = 0;
          var iv = setInterval(function () { n++; log.push('i'); if (n == 2) clearInterval(iv); }, 150);
        </script>",
    );
    assert_eq!(tick(&mut doc, &js, 50), 0);
    assert_eq!(tick(&mut doc, &js, 120), 2);
    assert_eq!(text(&doc, "o"), "a,b");
    tick(&mut doc, &js, 400);
    tick(&mut doc, &js, 800);
    tick(&mut doc, &js, 1200);
    assert_eq!(text(&doc, "o"), "a,b,i,c");
    assert!(js.next_due().is_none(), "interval was cleared");
}

/// The loop ticks at the deadline the page reports, as the shell and `settle` do. The clock counts in
/// whole 100 µs steps and a timer's due is one of them, so the deadline handed back must be at or past
/// that due: a due reached only through a value the tick's own `now` lands below is a timer that never
/// fires — a `setTimeout(f, 0)` that runs a page's `fetch` would never settle. 300 consecutive delays
/// reach the steps an `Instant` round-trip used to come back just short of.
#[test]
fn a_timer_is_due_when_the_loop_ticks_at_the_deadline_it_reports() {
    let (mut doc, js) = start(
        "<p id=o></p><script>
           var n = 0;
           for (let k = 0; k < 300; k += 1) setTimeout(function () {
             n += 1;
             document.getElementById('o').textContent = String(n);
           }, k);
         </script>",
    );
    // bounded: 300 timers, one deadline each, and a page that stops scheduling ends the walk.
    for _ in 0..2_000 {
        if text(&doc, "o") == "300" {
            break;
        }
        let Some(due) = js.next_due() else { break };
        js.enter(&mut doc, |_| js.tick(due));
    }
    assert_eq!(
        text(&doc, "o"),
        "300",
        "a timer at a page-clock step was never due at the deadline the engine reported"
    );
}

#[test]
fn a_runaway_interval_cannot_freeze_a_tick() {
    let (mut doc, js) = start(
        "<script>
          var n = 0;
          setInterval(function () { n++; }, 0);
          for (var i = 0; i < 1000; i++) setTimeout(function () { n++; }, 0);
        </script>",
    );
    let ran = tick(&mut doc, &js, 50);
    assert_eq!(ran, MAX_TIMERS_PER_TICK);
    // The interval is still alive for the next frame.
    assert!(js.next_due().is_some());
}

/// The schedulers that only use `requestIdleCallback` (no `setTimeout` fallback) must be able to defer
/// their work: the callback is queued on the timer machinery, so it runs on a later tick, counts toward
/// the per-tick cap, and gets a deadline whose `timeRemaining()` is never negative and whose `didTimeout`
/// says whether its `timeout` had already passed. `cancelIdleCallback` drops a handle for good.
#[test]
fn idle_callbacks_run_on_a_later_tick_with_a_deadline() {
    let (mut doc, js) = start(
        "<p id=o></p><script>
          var out = [];
          var write = function () { document.getElementById('o').textContent = out.join(','); };
          requestIdleCallback(function (d) {
            out.push('a', d.didTimeout, typeof d.timeRemaining(), d.timeRemaining() >= 0);
            write();
          });
          requestIdleCallback(function (d) { out.push('b', d.didTimeout); write(); }, { timeout: 1 });
          var dead = requestIdleCallback(function () { out.push('cancelled'); write(); });
          cancelIdleCallback(dead);
        </script>",
    );
    assert_eq!(text(&doc, "o"), "", "an idle callback ran during the load");
    assert_eq!(
        tick(&mut doc, &js, 1),
        2,
        "the two live callbacks run on the next tick"
    );
    assert_eq!(text(&doc, "o"), "a,false,number,true,b,true");
}

#[test]
fn a_timer_that_throws_is_logged_and_the_rest_still_run() {
    let (mut doc, js) = start(
        "<p id=o>0</p><script>
          setTimeout(function () { throw new Error('tick boom'); }, 0);
          setTimeout(function () { document.getElementById('o').textContent = 'ok'; }, 0);
        </script>",
    );
    tick(&mut doc, &js, 10);
    assert_eq!(text(&doc, "o"), "ok");
    let errs = js.take_errors();
    assert!(
        errs.iter()
            .any(|e| e.contains("timer callback") && e.contains("tick boom")),
        "{errs:?}"
    );
}

#[test]
fn a_script_throw_calls_the_pages_window_onerror() {
    let (doc, _js, errs) = start_keeping_errors(
        "<p id=o>0</p><script>
           window.onerror = function (message) {
             document.getElementById('o').textContent = message;
           };
         </script><script>throw new Error('boom');</script>",
    );
    let seen = text(&doc, "o");
    assert!(seen.contains("boom"), "window.onerror saw {seen:?}");
    assert!(
        !errs.is_empty(),
        "the handler returned nothing, so the log line stays"
    );
}

#[test]
fn an_error_listener_sees_a_script_throw_and_prevent_default_keeps_the_log_empty() {
    let (doc, _js, errs) = start_keeping_errors(
        "<p id=o>0</p><script>
           window.addEventListener('error', function (e) {
             document.getElementById('o').textContent = e.message;
             e.preventDefault();
           });
         </script><script>throw new Error('boom');</script>",
    );
    let seen = text(&doc, "o");
    assert!(seen.contains("boom"), "the error event carried {seen:?}");
    assert!(errs.is_empty(), "the listener handled it: {errs:?}");
}

#[test]
fn a_timer_throw_calls_the_pages_window_onerror() {
    let (mut doc, js) = start(
        "<p id=o>0</p><script>
           window.onerror = function (message) {
             document.getElementById('o').textContent = message;
             return true;
           };
           setTimeout(function () { throw new Error('tick boom'); }, 0);
         </script>",
    );
    tick(&mut doc, &js, 10);
    let seen = text(&doc, "o");
    assert!(seen.contains("tick boom"), "window.onerror saw {seen:?}");
    assert!(
        js.take_errors().is_empty(),
        "returning true handled the throw"
    );
}

#[test]
fn microtasks_raf_and_lifecycle_events() {
    let (mut doc, js) = start(
        "<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          document.addEventListener('DOMContentLoaded', function () { log.push('dcl'); show(); });
          window.addEventListener('load', function () { log.push('load'); show(); });
          window.onload = function () { log.push('onload'); show(); };
          queueMicrotask(function () { log.push('micro'); show(); });
          requestAnimationFrame(function (t) { log.push(typeof t); show(); });
        </script>",
    );
    assert_eq!(text(&doc, "o"), "micro,dcl,onload,load");
    tick(&mut doc, &js, 100);
    assert_eq!(text(&doc, "o"), "micro,dcl,onload,load,number");
}

/// `document.readyState` reads the engine's own stage, not a hardcoded `"complete"`: a classic script
/// runs while the document is still loading, its own `DOMContentLoaded` listener sees the document
/// interactive, and a window `load` listener sees it complete. A page that waits on the state, or
/// branches on `"loading"`, takes the browser's path instead of running its post-load code early.
#[test]
fn ready_state_follows_the_documents_lifecycle() {
    let (doc, _js) = start(
        "<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          log.push('script:' + document.readyState);
          document.addEventListener('DOMContentLoaded', function () { log.push('dcl:' + document.readyState); show(); });
          window.addEventListener('load', function () { log.push('load:' + document.readyState); show(); });
        </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "script:loading,dcl:interactive,load:complete"
    );
}

/// A `defer` external script runs after the parser's own scripts and before `DOMContentLoaded`, and
/// the parser is done by then: HTML has `document.readyState` `"interactive"`, as browsers report,
/// while the inline script that preceded it still reads `"loading"`.
#[test]
fn a_deferred_script_reads_the_document_interactive() {
    let base = serve_defer();
    let (doc, _js) = start_at(
        &base,
        "<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          log.push('inline:' + document.readyState);
        </script>
        <script defer src=\"/d.js\"></script>
        <script>
          document.addEventListener('DOMContentLoaded', function () { log.push('dcl:' + document.readyState); show(); });
          window.addEventListener('load', function () { log.push('load:' + document.readyState); show(); });
        </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "inline:loading,defer:interactive,dcl:interactive,load:complete"
    );
}

/// A page with no `<script>` at all — an inline handler is the only thing to run — still answers
/// `"complete"` once its lifecycle is done, as it did when the getter was hardcoded.
#[test]
fn a_page_with_no_scripts_reads_complete() {
    let (doc, _js) = start("<body onload=\"document.title = document.readyState\"><p>x</p></body>");
    assert_eq!(doc.find_title_node().unwrap().text_content(), "complete");
}

/// `readystatechange` fires at the document each time the stage moves, before `DOMContentLoaded` and
/// before `load`, through both a listener and the `onreadystatechange` IDL handler. A page that waits
/// on the event instead of polling would otherwise never wake, now that the getter reports the stage.
#[test]
fn readystatechange_fires_at_each_move_before_the_lifecycle_events() {
    let (doc, _js) = start(
        "<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          document.addEventListener('readystatechange', function (e) { log.push('rs:' + document.readyState + (e.target === document) + e.bubbles); show(); });
          document.onreadystatechange = function () { log.push('ors:' + document.readyState); show(); };
          document.addEventListener('DOMContentLoaded', function () { log.push('dcl'); show(); });
          window.addEventListener('load', function () { log.push('load'); show(); });
        </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "ors:interactive,rs:interactivetruefalse,dcl,ors:complete,rs:completetruefalse,load"
    );
}

/// The domready helper pattern: branch on the state, else wait for `readystatechange` to say
/// `"complete"`. It must run its init, exactly once, and never before the page is complete.
#[test]
fn a_page_that_waits_for_complete_runs_its_init_once() {
    let (doc, _js) = start(
        "<p id=o></p><script>
          var calls = 0;
          var go = function () { calls++; document.getElementById('o').textContent = calls + ':' + document.readyState; };
          if (document.readyState === 'complete') go();
          else document.addEventListener('readystatechange', function () {
            if (document.readyState === 'complete') go();
          });
        </script>",
    );
    assert_eq!(text(&doc, "o"), "1:complete");
}

/// A `readystatechange` listener runs under the page's script budget like any other handler: one that
/// never returns is cut, so the page cannot hang the engine from the event this change added.
#[test]
fn a_runaway_readystatechange_listener_is_cut_by_the_script_budget() {
    let t = Instant::now();
    let (doc, _js, errs) = start_keeping_errors(
        "<p id=o>0</p><script>
          document.addEventListener('readystatechange', function () { while (true) {} });
        </script>",
    );
    assert!(
        t.elapsed() < Duration::from_secs(10),
        "took {:?}",
        t.elapsed()
    );
    assert!(
        errs.iter().any(|e| e.contains("budget")),
        "the run was cut, not completed: {errs:?}"
    );
    assert_eq!(text(&doc, "o"), "0", "the page's own code never ran again");
}

#[test]
fn listeners_bubble_stop_remove_and_attribute_handlers() {
    let (mut doc, js) = start(
        "<div id=outer><button id=b onclick=\"log.push('attr')\">b</button></div><p id=o></p><p id=s></p><script>
          var log = [];
          var b = document.getElementById('b');
          var once = function () { log.push('once'); };
          b.addEventListener('click', once);
          b.addEventListener('click', once); // same fn twice: one listener
          b.addEventListener('click', function (e) { log.push('b:' + e.type + ':' + (e.target === b) + ':' + (e.currentTarget === b)); });
          document.getElementById('outer').addEventListener('click', function () { log.push('outer'); });
          document.addEventListener('click', function () { log.push('doc'); });
          window.addEventListener('click', function () { log.push('win'); document.getElementById('s').textContent = log.join(','); });
          b.removeEventListener('click', once);
          document.getElementById('o').addEventListener('click', function (e) { e.stopPropagation(); log.push('o'); });
          document.addEventListener('keydown', function (e) { document.getElementById('o').textContent = e.key + e.shiftKey + e.type; });
        </script>",
    );
    let b = doc.get_element_by_id("b").unwrap();
    let chain = doc.node_chain(b);
    let out = js.enter(&mut doc, |_| js.dispatch("click", true, &chain, &[]));
    assert!(!out.prevented);
    assert_eq!(text(&doc, "s"), "attr,b:click:true:true,outer,doc,win");

    let o = doc.get_element_by_id("o").unwrap();
    let chain = doc.node_chain(o);
    let out = js.enter(&mut doc, |_| js.dispatch("click", true, &chain, &[]));
    assert!(out.stopped);
    assert_eq!(
        text(&doc, "s"),
        "attr,b:click:true:true,outer,doc,win",
        "window never saw the stopped click"
    );

    let init = [("key", Val::Str("k".into())), ("shiftKey", Val::Bool(true))];
    js.enter(&mut doc, |_| js.dispatch("keydown", true, &[o], &init));
    assert_eq!(text(&doc, "o"), "ktruekeydown");
    assert!(js.take_errors().is_empty());
}

#[test]
fn prevent_default_is_reported_and_return_false_counts() {
    let (mut doc, js) = start(
        "<a id=a href=x>a</a><a id=c href=y>c</a><script>
          document.getElementById('a').addEventListener('click', function (e) { e.preventDefault(); });
          document.getElementById('c').onclick = function () { return false; };
        </script>",
    );
    for (id, want) in [("a", true), ("c", true)] {
        let n = doc.get_element_by_id(id).unwrap();
        let chain = doc.node_chain(n);
        let out = js.enter(&mut doc, |_| js.dispatch("click", true, &chain, &[]));
        assert_eq!(out.prevented, want, "{id}");
    }
}

#[test]
fn dom_navigation_classlist_text_nodes_and_values() {
    let (doc, js) = start(
        "<body><ul id=u><li id=a class='x y'>A</li><li id=b>B</li><li id=c>C</li></ul>
         <input id=i type=text value=start><textarea id=t></textarea><p id=o></p><script>
          var u = document.getElementById('u'), a = document.getElementById('a'), b = document.getElementById('b');
          var r = [];
          r.push(b.parentNode === u, u.firstChild === a, u.lastChild.id, u.children.length, u.childNodes.length);
          r.push(b.nextSibling.id, b.previousSibling.id, a.previousSibling, document.documentElement.tagName, document.head.tagName);
          r.push(document.documentElement.parentNode === document);
          a.classList.add('z'); a.classList.remove('x'); r.push(a.classList.toggle('y'), a.classList.toggle('w'), a.classList.contains('z'), a.className);
          a.className = 'q'; r.push(a.getAttribute('class')); a.id = 'a2'; r.push(document.getElementById('a2') === a);
          var t = document.createTextNode('hi'); u.appendChild(t);
          r.push(t.nodeType, u.lastChild === t, t.parentNode === u, u.textContent);
          t.data = 'yo'; r.push(u.lastChild.textContent);
          r.push(u.querySelector('li:last-child').id, u.querySelectorAll('li').length, document.querySelector('#u li') === a);
          var i = document.getElementById('i'); r.push(i.value); i.value = 'typed'; r.push(i.value);
          var ta = document.getElementById('t'); ta.value = 'multi'; r.push(ta.value);
          r.push(b.innerHTML, u.innerHTML.indexOf('<li id=\"b\">B</li>') >= 0);
          r.push(window.location.href, location.href === document.location.href);
          document.getElementById('o').textContent = r.join('|');
        </script></body>",
    );
    assert!(js.take_errors().is_empty());
    let out = text(&doc, "o");
    let parts: Vec<&str> = out.split('|').collect();
    assert_eq!(&parts[..4], ["true", "true", "c", "3"], "{out}");
    assert!(out.contains("|HTML|HEAD|true|"), "{out}");
    assert!(out.contains("|z w|q|true|3|true|true|"), "{out}");
    assert!(
        out.contains("|yo|c|3|true|start|typed|multi|B|true|"),
        "{out}"
    );
}

#[test]
fn location_href_assignment_asks_the_navigation_provider() {
    let (mut doc, js) = start("<script>function go() { location.href = 'next.html'; }</script>");
    // The default provider is a dummy, so this must simply not throw.
    js.enter(&mut doc, |_| js.lifecycle("load"));
    assert!(js.take_errors().is_empty());
}

/// A page can pass any number as a delay. `next_due` turns the earliest due time into an `Instant` for
/// the shell's event loop, so an absurd delay must not panic there (it would take the browser down).
#[test]
fn an_absurd_timer_delay_does_not_panic_next_due() {
    for delay in ["Infinity", "1e300", "1e22", "NaN", "-Infinity", "-1e300"] {
        let (mut doc, js) = start(&format!(
            "<script>var hit = 0; setTimeout(function () {{ hit++; }}, {delay});</script>"
        ));
        let due = js.next_due(); // must not panic
        if delay.starts_with('-') || delay == "NaN" {
            assert!(due.is_some(), "{delay}: clamps to 'now' and is due");
        }
        // Whatever the clamp, nothing absurd fires early, and ticking is still sound.
        let ran = tick(&mut doc, &js, 100);
        assert_eq!(
            ran,
            usize::from(delay.starts_with('-') || delay == "NaN"),
            "{delay}"
        );
    }
}

/// A due time no `Duration` holds is no deadline: the multiply that turns whole coarse steps into
/// microseconds overflows, and a checked multiply reports the overflow instead of wrapping into a
/// deadline in the past (release) or panicking the event loop (debug). A page reaches it with a delay
/// near `1.8e16` ms, where `f64` spacing is 4 ms and this one lands exactly on the overflow.
#[test]
fn a_timer_due_past_what_a_duration_holds_is_no_deadline() {
    let (mut doc, js) = start(
        "<script>var hit = 0; \
         setTimeout(function () { hit++; }, 18446744073709552 - performance.now());</script>",
    );
    assert!(
        js.next_due().is_none(),
        "a deadline no Duration holds is no deadline, not a panic or a wrap"
    );
    assert_eq!(tick(&mut doc, &js, 100), 0, "nothing that far off fires");
}

#[test]
fn a_script_reads_back_the_value_it_assigned_to_a_text_field() {
    let (doc, _js) = start(
        "<input id=t type=text value=old><textarea id=a>old</textarea><p id=o></p><script>
          var t = document.getElementById('t'), a = document.getElementById('a');
          var before = t.value + '/' + a.value;
          t.value = 'new'; a.value = 'newer';
          document.getElementById('o').textContent = before + '|' + t.value + '/' + a.value;
        </script>",
    );
    assert_eq!(text(&doc, "o"), "old/old|new/newer");
}

#[test]
fn a_timer_firing_long_after_load_still_runs() {
    // S6: the page budget was wall-clock since the engine started, so every callback 5 s after load
    // was refused ("script budget exceeded") even though the page had used almost no script time.
    let (mut doc, js) = start(
        "<p id=o>idle</p><script>
          setTimeout(function () { document.getElementById('o').textContent = 'ran'; }, 100);
        </script>",
    );
    std::thread::sleep(Duration::from_millis(5300));
    assert_eq!(tick(&mut doc, &js, 200), 1);
    assert_eq!(text(&doc, "o"), "ran");
    assert!(js.take_errors().is_empty());
}

/// S13 (6079b2b review 2): an inline `on…=` handler is inline script, and a policy that does not allow
/// inline scripts refuses it — the attribute is the classic place an injected script lands, and the one
/// CSP exists to stop. `'unsafe-inline'` leaves the page exactly as it was.
#[test]
fn an_inline_handler_is_refused_unless_the_policy_allows_inline_scripts() {
    let html = "<button id=b onclick=\"document.getElementById('o').textContent='attr'\">b</button>\
                <p id=o>0</p>";
    let none = meow_net::ScriptPolicy::parse("script-src 'none'");
    let (mut doc, js) = start_under(&none, html);
    let b = doc.get_element_by_id("b").unwrap();
    let chain = doc.node_chain(b);
    js.enter(&mut doc, |_| js.dispatch("click", true, &chain, &[]));
    assert_eq!(
        text(&doc, "o"),
        "0",
        "an inline handler ran under script-src 'none'"
    );
    assert!(js.take_errors().is_empty());

    let inline = meow_net::ScriptPolicy::parse("script-src 'unsafe-inline'");
    let (mut doc, js) = start_under(&inline, html);
    let b = doc.get_element_by_id("b").unwrap();
    let chain = doc.node_chain(b);
    js.enter(&mut doc, |_| js.dispatch("click", true, &chain, &[]));
    assert_eq!(
        text(&doc, "o"),
        "attr",
        "a policy with 'unsafe-inline' took the handler away"
    );
}

/// b1f914c review item 1: the gate is the page's, not the window thread's. A strict page built before
/// a plain one keeps refusing handlers, and the plain one keeps allowing them, with both engines live.
#[test]
fn inline_handlers_are_gated_per_page_not_per_thread() {
    let html = "<button id=b onclick=\"document.getElementById('o').textContent='attr'\">b</button>\
                <p id=o>0</p>";
    let none = meow_net::ScriptPolicy::parse("script-src 'none'");
    let (mut strict, strict_js) = start_under(&none, html);
    let (mut plain, plain_js) = start(html);

    let click = |doc: &mut BaseDocument, js: &Js| {
        let b = doc.get_element_by_id("b").unwrap();
        let chain = doc.node_chain(b);
        js.enter(doc, |_| js.dispatch("click", true, &chain, &[]));
    };
    click(&mut strict, &strict_js);
    assert_eq!(
        text(&strict, "o"),
        "0",
        "a plain page's policy let a strict page's handler run"
    );
    click(&mut plain, &plain_js);
    assert_eq!(
        text(&plain, "o"),
        "attr",
        "a strict page's policy took a plain page's handler away"
    );
}

/// The page budget is raised for this test: building each 1 MiB string costs about 9 ms a tick in a
/// debug build (QuickJS's `repeat`, not the error path), so 200 ticks spent half of the 5 s budget
/// here and all of it on a loaded machine, and the run then stopped on "script budget exceeded"
/// before the limits it checks were reached. What it holds is the error log's limits, not the budget.
#[test]
fn a_throwing_interval_cannot_keep_unbounded_error_strings() {
    meow_js::with_page_budget(Duration::from_secs(600), || {
        let (mut doc, js) = start(
            "<script>var thrown = 0; setInterval(function () { thrown++; throw 'x'.repeat(1 << 20); }, 0);</script>",
        );
        for _ in 0..200 {
            tick(&mut doc, &js, 1);
        }
        let errs = js.take_errors();
        assert!(!errs.is_empty(), "the interval threw");
        assert!(errs.len() <= 64, "kept {} errors", errs.len());
        for e in &errs {
            assert!(e.len() <= 4096, "an error kept {} bytes", e.len());
            assert!(e.ends_with("...(cut)"), "{e:?}");
            assert!(e.starts_with("meow-js: timer callback:"), "{e:?}");
        }
        // More throws than the log keeps, so the cap on kept errors is what held the count.
        let more = js.enter(&mut doc, |_| {
            js.eval(
                "count",
                "if (!(thrown > 64)) throw new Error('only ' + thrown)",
            )
        });
        assert!(more.is_ok(), "{more:?}");
    });
}

#[test]
fn a_huge_console_line_is_cut_before_it_reaches_stderr() {
    let line = format!("meow-js console: log: {}", "x".repeat(1 << 20));
    let mut out = Vec::new();
    meow_js::write_line(&mut out, &line).unwrap();
    let printed = String::from_utf8(out).unwrap();
    assert_eq!(printed.lines().count(), 1, "one line");
    let line = printed.trim_end_matches('\n');
    assert!(line.len() <= 4096, "the line kept {} bytes", line.len());
    assert!(line.ends_with("...(cut)"), "{line:?}");
    assert!(line.starts_with("meow-js console: log: "), "{line:?}");
}

/// Every event type the shell dispatches to an element must start an engine when it is the page's only
/// inline handler. `has_inline_handlers` named seven attributes, so a page whose only handler was
/// `ondblclick`, `onmousedown`, `onmouseup`, `onfocus` or `onblur` silently never ran it.
#[test]
fn a_page_whose_only_inline_handler_is_any_dispatched_event_starts_an_engine() {
    for (attr, event) in [
        ("onclick", "click"),
        ("ondblclick", "dblclick"),
        ("onmousedown", "mousedown"),
        ("onmouseup", "mouseup"),
        ("onkeydown", "keydown"),
        ("onkeyup", "keyup"),
        ("oninput", "input"),
        ("onchange", "change"),
        ("onfocus", "focus"),
        ("onblur", "blur"),
    ] {
        let html = format!(
            "<div id=b {attr}=\"document.getElementById('o').textContent='{event}'\">b</div><p id=o></p>"
        );
        let mut doc = HtmlDocument::from_html(
            &html,
            DocumentConfig {
                html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        )
        .into_inner();
        let (js, errs) = meow_js::start(&mut doc, None);
        assert!(errs.is_empty(), "{attr}: {errs:?}");
        let js = js.unwrap_or_else(|| panic!("a page with only {attr} got no engine"));
        let b = doc.get_element_by_id("b").unwrap();
        let chain = doc.node_chain(b);
        js.enter(&mut doc, |_| js.dispatch(event, true, &chain, &[]));
        assert_eq!(text(&doc, "o"), event, "{attr} did not run");
    }
}

/// `HTMLElement.click()`: a page that activates its own control from script asks the shell for the
/// click. The engine cannot dispatch it itself — it holds the document while the script runs — so
/// the request is queued. A disabled control and a file input ask for nothing: one is not activated
/// at all, the other needs the user's own gesture for its dialog.
#[test]
fn a_scripts_click_asks_the_shell_and_a_barred_control_does_not() {
    let (_doc, js) = start(
        "<a id=\"link\" href=\"/next\">next</a>\
         <button id=\"on\">on</button>\
         <button id=\"off\" disabled>off</button>\
         <input id=\"file\" type=\"file\">\
         <script>['link', 'on', 'off', 'file'].forEach(function (id) {\
           document.getElementById(id).click();\
         });</script>",
    );
    let clicks = js.take_clicks();
    assert_eq!(
        clicks.len(),
        2,
        "the link and the enabled button ask for a click, the disabled one and the file input do not"
    );
}

/// A huge thrown value is cut before it is escaped for the log: a page that throws a 1 MiB string
/// from an interval used to pay for escaping all of it twice (stderr and the kept error) on every
/// throw, about 40 ms each in a debug build, which ran it into the page budget on a slow machine.
#[test]
fn a_huge_error_is_cut_before_it_is_escaped() {
    let (mut doc, js) =
        start("<script>setInterval(function () { throw 'x'.repeat(1 << 20); }, 0);</script>");
    let before = meow_js::sanitized_bytes();
    for _ in 0..10 {
        tick(&mut doc, &js, 1);
    }
    let scanned = meow_js::sanitized_bytes() - before;
    assert!(
        scanned <= 10 * 4 * meow_js::MAX_LOG_BYTES,
        "ten throws escaped {scanned} bytes"
    );
    let errs = js.take_errors();
    assert_eq!(errs.len(), 10, "{errs:?}");
    for e in &errs {
        assert!(
            e.len() <= meow_js::MAX_LOG_BYTES,
            "an error kept {} bytes",
            e.len()
        );
        assert!(e.ends_with("...(cut)"), "{e:?}");
    }
}
