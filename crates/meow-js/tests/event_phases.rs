//! Event dispatch runs the DOM's three phases: capture listeners from the window down to the
//! target's parent, the target's own listeners, then the bubbling listeners back up. Capture used to
//! be treated as bubble, so a framework that listens with `capture: true` at the root (or a focus
//! delegate, since `focus` does not bubble) heard events in the wrong order or not at all.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().unwrap().text_content()
}

#[test]
fn capture_runs_top_down_before_the_target_and_bubble_runs_bottom_up() {
    let (doc, errs) = run(r#"<div id=outer><p id=inner><b id=leaf>x</b></p></div>
        <script>
          var log = [];
          var outer = document.getElementById('outer');
          var inner = document.getElementById('inner');
          var leaf = document.getElementById('leaf');
          function rec(name) {
            return function (e) { log.push(name + e.eventPhase + (e.currentTarget === this)); };
          }
          window.addEventListener('ping', rec('wc'), true);
          document.addEventListener('ping', rec('dc'), { capture: true });
          outer.addEventListener('ping', rec('oc'), true);
          outer.addEventListener('ping', rec('ob'));
          inner.addEventListener('ping', rec('ib'), false);
          leaf.addEventListener('ping', rec('lb'));
          leaf.addEventListener('ping', rec('lc'), true);
          document.addEventListener('ping', rec('db'));
          window.addEventListener('ping', rec('wb'));
          var ev = new Event('ping', { bubbles: true });
          leaf.dispatchEvent(ev);
          log.push(ev.eventPhase, ev.currentTarget, ev.composedPath().length);
          document.title = log.join(' ');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "wc1true dc1true oc1true lc2true lb2true ib3true ob3true db3true wb3true 0  0"
    );
}

#[test]
fn a_non_bubbling_event_still_reaches_capture_listeners_on_its_ancestors() {
    let (doc, errs) = run(r#"<form id=f><input id=i></form>
        <script>
          var log = [];
          var f = document.getElementById('f');
          var i = document.getElementById('i');
          f.addEventListener('focusish', function (e) { log.push('fc', e.target === i); }, true);
          f.addEventListener('focusish', function () { log.push('fb'); });
          i.addEventListener('focusish', function (e) {
            log.push('i', e.eventPhase === Event.AT_TARGET, e.composedPath()[0] === i);
          });
          i.dispatchEvent(new Event('focusish'));
          log.push(Event.NONE, Event.CAPTURING_PHASE, Event.AT_TARGET, Event.BUBBLING_PHASE);
          log.push(new Event('x').eventPhase, new Event('x').BUBBLING_PHASE);
          document.title = log.join(' ');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "fc true i true true 0 1 2 3 0 3");
}

#[test]
fn the_capture_flag_is_part_of_a_listeners_identity() {
    let (doc, errs) = run(r#"<div id=a><span id=b>x</span></div>
        <script>
          var log = [];
          var a = document.getElementById('a');
          var b = document.getElementById('b');
          function h(e) { log.push(e.eventPhase); }
          a.addEventListener('go', h, true);
          a.addEventListener('go', h);
          a.addEventListener('go', h, { capture: true });
          b.dispatchEvent(new Event('go', { bubbles: true }));
          a.removeEventListener('go', h);
          b.dispatchEvent(new Event('go', { bubbles: true }));
          a.removeEventListener('go', h, { capture: true });
          b.dispatchEvent(new Event('go', { bubbles: true }));
          log.push('end');
          document.title = log.join(' ');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "1 3 1 end");
}

#[test]
fn stop_propagation_in_capture_keeps_the_event_from_the_target() {
    let (doc, errs) = run(r#"<div id=a><span id=b>x</span></div>
        <script>
          var log = [];
          var a = document.getElementById('a');
          var b = document.getElementById('b');
          a.addEventListener('go', function (e) { log.push('a'); e.stopPropagation(); }, true);
          a.addEventListener('go', function () { log.push('a-again'); }, true);
          b.addEventListener('go', function () { log.push('b'); });
          b.dispatchEvent(new Event('go', { bubbles: true }));
          document.title = log.join(' ');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "a a-again");
}

#[test]
fn passive_listeners_cannot_cancel_and_a_signal_removes_a_listener() {
    let (doc, errs) = run(r#"<div id=a>x</div>
        <script>
          var log = [];
          var a = document.getElementById('a');
          a.addEventListener('t', function (e) { e.preventDefault(); log.push('p', e.defaultPrevented); }, { passive: true });
          var ev = new Event('t', { cancelable: true });
          log.push(a.dispatchEvent(ev), ev.defaultPrevented);
          var c = new AbortController();
          a.addEventListener('u', function () { log.push('u'); }, { signal: c.signal });
          a.dispatchEvent(new Event('u'));
          c.abort();
          a.dispatchEvent(new Event('u'));
          var done = new AbortController();
          done.abort();
          a.addEventListener('v', function () { log.push('v'); }, { signal: done.signal });
          a.dispatchEvent(new Event('v'));
          var later = function () { log.push('later'); };
          a.addEventListener('w', function () { a.removeEventListener('w', later); log.push('first'); });
          a.addEventListener('w', later);
          a.dispatchEvent(new Event('w'));
          document.title = log.join(' ');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "p false true false u first");
}
