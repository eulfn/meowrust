//! Tick costs: a page with ten thousand timers, observers or session keys costs time in
//! proportion to what it does, not to that count squared. Each bound is generous for a debug build;
//! the quadratic paths took many times longer.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn doc(html: &str) -> BaseDocument {
    HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner()
}

fn text(doc: &BaseDocument, id: &str) -> String {
    doc.get_element_by_id(id)
        .and_then(|n| doc.get_node(n))
        .map(|n| n.text_content())
        .unwrap_or_default()
}

/// Runs the page's scripts, then ticks until no timer is due; returns the time it all took.
fn run_and_drain(html: &str) -> (BaseDocument, Duration) {
    let mut doc = doc(html);
    let began = Instant::now();
    let (js, errors) = meow_js::start(&mut doc, None);
    assert!(errors.is_empty(), "{errors:?}");
    let js = js.expect("an engine");
    let later = Instant::now() + Duration::from_secs(60);
    for _ in 0..1_000 {
        if js.enter(&mut doc, |_| js.tick(later)) == 0 {
            break;
        }
    }
    (doc, began.elapsed())
}

/// Clearing ten thousand timers one by one is ten thousand removals, not ten thousand scans.
#[test]
fn clearing_ten_thousand_timers_is_linear() {
    let (doc, took) = run_and_drain(
        "<p id=o></p><script>\
         var ids = [], ran = 0;\
         for (var i = 0; i < 10000; i++) ids.push(setTimeout(function () { ran++; }, 0));\
         for (var i = 0; i < 9999; i++) clearTimeout(ids[i]);\
         setTimeout(function () { document.getElementById('o').textContent = String(ran); }, 1);\
         </script>",
    );
    assert_eq!(text(&doc, "o"), "1", "only the timer left uncleared ran");
    assert!(took < Duration::from_secs(3), "took {took:?}");
}

/// Two thousand due timers run a hundred a tick; each tick scans the list once instead of once per
/// timer it runs. Counted as map entries visited rather than wall time so a loaded machine cannot
/// push the script past its budget.
#[test]
fn due_timers_drain_in_linear_scans() {
    let (doc, _) = run_and_drain(
        "<p id=o></p><p id=s></p><script>\
         var ran = 0, order = true, last = 0, scans = 0;\
         for (var i = 1; i <= 2000; i++) (function (k) { setTimeout(function () {\
           if (k !== last + 1) order = false; last = k; ran++;\
           if (ran === 2000) {\
             document.getElementById('o').textContent = ran + ':' + order;\
             document.getElementById('s').textContent = String(scans);\
           }\
         }, 0); })(i);\
         var values = Map.prototype.values;\
         Map.prototype.values = function () {\
           var it = values.call(this);\
           return { next: function () { var r = it.next(); if (!r.done) scans++; return r; },\
                    [Symbol.iterator]: function () { return this; } };\
         };\
         </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "2000:true",
        "every timer ran, in the order set"
    );
    let scans: usize = text(&doc, "s").parse().unwrap_or(usize::MAX);
    assert!(
        (2000..=30_000).contains(&scans),
        "scanned {scans} entries; one pass per tick is about 21 000"
    );
}

/// With a hundred observers on unrelated nodes, each change visits a known intermediate ancestor once.
#[test]
fn observers_cost_one_ancestor_walk_per_change() {
    let (doc, _) = run_and_drain(
        "<p id=o></p><p id=walks></p><div id=far></div><div id=deep></div><script>\
         var far = document.getElementById('far'), seen = 0, near = 0;\
         for (var i = 0; i < 100; i++) {\
           var c = document.createElement('i'); far.appendChild(c);\
           new MutationObserver(function () { near++; }).observe(c, { childList: true });\
         }\
         var top = document.getElementById('deep'), node = top;\
         for (var d = 0; d < 10; d++) { var k = document.createElement('div'); node.appendChild(k); node = k; }\
         new MutationObserver(function (r) { seen += r.length;\
           document.getElementById('o').textContent = seen + ':' + near; })\
           .observe(top, { childList: true, subtree: true });\
         var ancestor = top.firstChild._id, lookups = 0, get = Map.prototype.get;\
         Map.prototype.get = function (id) {\
           if (id === ancestor) lookups++;\
           return get.call(this, id);\
         };\
         for (var j = 0; j < 30; j++) node.appendChild(document.createElement('b'));\
         Map.prototype.get = get;\
         document.getElementById('walks').textContent = String(lookups);\
         </script>",
    );
    assert_eq!(
        text(&doc, "o"),
        "30:0",
        "the subtree observer saw each change, the others none"
    );
    assert_eq!(text(&doc, "walks"), "30", "one ancestor lookup per change");
}

/// The nearest registration decides, as before: a non-subtree observer on an ancestor sees nothing,
/// a subtree one above it does, and an observer that disconnected and observed again keeps working.
#[test]
fn observer_matching_is_unchanged() {
    let (doc, _) = run_and_drain(
        "<p id=o></p><div id=a><div id=b><div id=c></div></div></div><script>\
         var a = document.getElementById('a'), b = document.getElementById('b'),\
             c = document.getElementById('c'), log = [];\
         var flat = new MutationObserver(function (r) { log.push('flat' + r.length); });\
         flat.observe(b, { childList: true });\
         var deep = new MutationObserver(function (r) { log.push('deep' + r.length); });\
         deep.observe(a, { childList: true, subtree: true });\
         var again = new MutationObserver(function (r) { log.push('again' + r.length); });\
         again.observe(c, { childList: true }); again.disconnect(); again.observe(c, { childList: true });\
         c.appendChild(document.createElement('i'));\
         setTimeout(function () { document.getElementById('o').textContent = log.join(','); }, 1);\
         </script>",
    );
    assert_eq!(text(&doc, "o"), "deep1,again1");
}

/// Session keys: each write counts its own bytes against the quota without a pass over the store.
/// Counted as map entries visited, since a loaded machine can push the script past its budget.
#[test]
fn session_writes_do_not_scan_the_store() {
    let (doc, _) = run_and_drain(
        "<p id=o></p><script>\
         var scans = 0, keys = 2000;\
         var each = Map.prototype[Symbol.iterator], values = Map.prototype.values;\
         var wrap = function (orig) {\
           return function () {\
             var it = orig.call(this);\
             return { next: function () { var r = it.next(); if (!r.done) scans++; return r; },\
                      [Symbol.iterator]: function () { return this; } };\
           };\
         };\
         Map.prototype[Symbol.iterator] = wrap(each);\
         Map.prototype.values = wrap(values);\
         for (var i = 0; i < keys; i++) sessionStorage.setItem('k' + i, 'v' + i);\
         Map.prototype[Symbol.iterator] = each;\
         Map.prototype.values = values;\
         document.getElementById('o').textContent = sessionStorage.length + ':' + scans;\
         </script>",
    );
    assert_eq!(text(&doc, "o"), "2000:0", "no write walks the store");
}

/// The running total follows replacements, removals and clear: space a write frees can be used again,
/// and the quota still refuses a write past it and leaves the store as it was.
#[test]
fn the_session_quota_counts_what_is_stored_now() {
    let (doc, _) = run_and_drain(
        "<p id=o></p><script>\
         var big = 'x'.repeat(2 * 1024 * 1024), out = [];\
         function tryset(k, v) { try { sessionStorage.setItem(k, v); return 'ok'; }\
           catch (e) { return e.name; } }\
         out.push(tryset('a', big));\
         out.push(tryset('a', big));\
         out.push(tryset('b', big));\
         out.push(tryset('c', big));\
         out.push(String(sessionStorage.getItem('c')));\
         sessionStorage.removeItem('b');\
         out.push(tryset('c', big));\
         sessionStorage.clear();\
         out.push(tryset('d', big)); out.push(tryset('e', big));\
         document.getElementById('o').textContent = out.join(',');\
         </script>",
    );
    assert_eq!(text(&doc, "o"), "ok,ok,ok,QuotaExceededError,null,ok,ok,ok");
}
