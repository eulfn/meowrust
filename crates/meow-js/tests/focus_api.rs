//! `element.focus()`, `element.blur()` and `document.activeElement`: a page that autofocuses a field on
//! load, or a focus manager that reads the active element, got a `TypeError` or `undefined` before.

use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::events::DomEventData;
use meow_js::{Js, start};

const URL: &str = "http://example.com/focus";

fn page(html: &str) -> (BaseDocument, Js) {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some(URL.to_owned()),
            html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        },
    )
    .into_inner();
    let (js, errors) = start(&mut doc, Some(URL));
    assert!(errors.is_empty(), "{errors:?}");
    (doc, js.expect("engine"))
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// Run the timers due at `at`, then deliver the `focus`/`blur` events blitz queued the way the shell's
/// event driver does — neither bubbles, so the chain is the target alone — for a few rounds, so a
/// listener that moves the focus again is followed.
fn run_and_deliver(doc: &mut BaseDocument, js: &Js, at: Duration) {
    js.enter(doc, |_| {
        js.tick(Instant::now() + at);
    });
    for _ in 0..4 {
        let mut queued = Vec::new();
        while let Some(event) = doc.pop_pending_event() {
            let ty = match &event.data {
                DomEventData::Focus(_) => "focus",
                DomEventData::Blur(_) => "blur",
                _ => continue,
            };
            queued.push((ty, event.target));
        }
        if queued.is_empty() {
            return;
        }
        js.enter(doc, |_| {
            for (ty, target) in &queued {
                js.dispatch(ty, false, &[*target], &[]);
            }
        });
    }
}

/// `focus()` moves the focus and fires one `focus`, the element that held it gets one `blur`, `blur()`
/// hands the focus to the body, and a fresh page's active element is the body.
#[test]
fn focus_and_blur_move_the_focus_and_fire_their_events() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>focus</title><body><p id=log></p><input id=a><input id=b>
        <script>
          window.log = [];
          window.note = function () {
            var active = document.activeElement;
            document.getElementById('log').textContent = log.join(',') + '@' +
              (active === document.body ? 'body' : String(active && active.id));
          };
          document.getElementById('log').textContent =
            (document.activeElement === document.body) + '|' + document.activeElement.tagName;
          ['a', 'b'].forEach(function (id) {
            var el = document.getElementById(id);
            el.addEventListener('focus', function () { log.push(id + ':focus'); note(); });
            el.addEventListener('blur', function () { log.push(id + ':blur'); note(); });
          });
          setTimeout(function () { document.getElementById('a').focus(); }, 0);
          setTimeout(function () { document.getElementById('b').focus(); }, 1000);
          setTimeout(function () { document.getElementById('b').blur(); }, 2000);
        </script></body>"#,
    );
    assert_eq!(
        text(&doc, "log"),
        "true|BODY",
        "a fresh page's activeElement is the body"
    );

    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(text(&doc, "log"), "a:focus@a");

    run_and_deliver(&mut doc, &js, Duration::from_millis(1001));
    assert_eq!(
        text(&doc, "log"),
        "a:focus,a:blur,b:focus@b",
        "the element that held the focus got one blur"
    );

    run_and_deliver(&mut doc, &js, Duration::from_millis(2001));
    assert_eq!(
        text(&doc, "log"),
        "a:focus,a:blur,b:focus,b:blur@body",
        "blur() hands the focus back to the body"
    );
}

/// A control the markup marks `disabled`, and a node that is not in the document, are refused; a focus
/// handler that calls `focus()` on the element that already holds it does not loop — the same element
/// twice queues nothing.
#[test]
fn a_disabled_or_detached_element_is_not_focused() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>focus</title><body><p id=log></p><input id=a><input id=off disabled>
        <script>
          var log = [];
          var a = document.getElementById('a');
          var note = function () {
            document.getElementById('log').textContent = log.join(',') + '@' +
              (document.activeElement === a ? 'a' : 'other');
          };
          a.addEventListener('focus', function () {
            log.push('a:focus');
            if (!window.again) { window.again = true; a.focus(); }
            note();
          });
          setTimeout(function () {
            a.focus();
            document.getElementById('off').focus();
            var detached = document.createElement('input');
            detached.focus();
            log.push('end');
            note();
          }, 0);
        </script></body>"#,
    );

    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(
        text(&doc, "log"),
        "end,a:focus@a",
        "a disabled or detached element took the focus, or the handler's focus() looped"
    );
}

/// A `focus()` on something a browser would not focus — a `<div>` with no `tabindex`, the body — leaves
/// the focus where it was, so a page's stray `container.focus()` cannot pull the caret out of the field
/// the user is typing in (and drop what is typed next). A `tabindex` makes an element a target.
#[test]
fn only_a_focusable_element_can_take_the_focus() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>focus</title><body><p id=log></p>
        <div id=box>plain</div><div id=tagged tabindex=0>tagged</div><input id=a>
        <script>
          var log = [];
          var note = function (what) {
            log.push(what + '@' + (document.activeElement.id || document.activeElement.tagName));
            document.getElementById('log').textContent = log.join(',');
          };
          setTimeout(function () {
            document.getElementById('a').focus();
            note('a');
            document.getElementById('box').focus();
            note('div');
            document.body.focus();
            note('body');
            document.getElementById('tagged').focus();
            note('tagged');
          }, 0);
        </script></body>"#,
    );
    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(
        text(&doc, "log"),
        "a@a,div@a,body@a,tagged@tagged",
        "a non-focusable element took the focus away from the input"
    );
}

/// `tabindex="-1"` is "focusable by script, skipped by Tab": roving-tabindex menus, a dialog's
/// container, a route target the page focuses after a link. Only a node with no `tabindex` at all is
/// refused.
#[test]
fn a_negative_tabindex_element_takes_script_focus() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>focus</title><body><p id=log></p><input id=a>
        <div id=menu tabindex=-1>m</div>
        <script>
          var log = [];
          var note = function (what) {
            log.push(what + '@' + (document.activeElement.id || document.activeElement.tagName));
            document.getElementById('log').textContent = log.join(',');
          };
          setTimeout(function () {
            document.getElementById('a').focus();
            note('a');
            document.getElementById('menu').focus();
            note('menu');
          }, 0);
        </script></body>"#,
    );
    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(
        text(&doc, "log"),
        "a@a,menu@menu",
        "a tabindex=-1 element did not take script focus"
    );
}

/// A control its `<fieldset disabled>` disables takes no focus either — even though its own element is
/// focusable — except inside that fieldset's first `<legend>`, which the HTML spec exempts.
#[test]
fn a_control_in_a_disabled_fieldset_is_not_focused() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>focus</title><body><p id=log></p><input id=a>
        <fieldset disabled><legend><input id=inlegend></legend><input id=inside></fieldset>
        <script>
          var log = [];
          var note = function (what) {
            log.push(what + '@' + (document.activeElement.id || document.activeElement.tagName));
            document.getElementById('log').textContent = log.join(',');
          };
          setTimeout(function () {
            document.getElementById('a').focus();
            note('a');
            document.getElementById('inside').focus();
            note('inside');
            document.getElementById('inlegend').focus();
            note('legend');
          }, 0);
        </script></body>"#,
    );
    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(
        text(&doc, "log"),
        "a@a,inside@a,legend@inlegend",
        "a control a disabled fieldset disables took the focus"
    );
}

/// `document.activeElement` answers the body once the focused node is removed from the document, not a
/// wrapper for the node blitz may still name — a focus trap or an `activeElement === field` check must
/// not keep reading a removed field that no keystroke can reach.
#[test]
fn removing_the_focused_node_leaves_the_body_active() {
    let (mut doc, js) = page(
        r#"<!doctype html><title>focus</title><body><p id=log></p><input id=gone><input id=next>
        <script>
          var log = [];
          var note = function (what) {
            var active = document.activeElement;
            log.push(what + '@' + (active === null ? 'null' : (active.id || active.tagName)));
            document.getElementById('log').textContent = log.join(',');
          };
          setTimeout(function () {
            document.getElementById('gone').focus();
            note('focused');
            document.getElementById('gone').remove();
            note('removed');
          }, 0);
        </script></body>"#,
    );
    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(
        text(&doc, "log"),
        "focused@gone,removed@BODY",
        "activeElement answered a wrapper for the removed node"
    );
}

/// Reading `activeElement` never throws when the body itself is removed: the getter's fallback is
/// `document.body`, which is now null, so it answers null. The title lives in the head the removal
/// leaves, so it records what the getter said.
#[test]
fn active_element_never_throws_after_the_body_is_removed() {
    let (mut doc, js) = page(
        r#"<!doctype html><title id=t>unread</title><body><p id=log></p>
        <script>
          setTimeout(function () {
            document.body.remove();
            document.title = String(document.activeElement);
          }, 0);
        </script></body>"#,
    );
    run_and_deliver(&mut doc, &js, Duration::from_millis(1));
    assert_eq!(
        text(&doc, "t"),
        "null",
        "activeElement threw or answered the removed body"
    );
}
