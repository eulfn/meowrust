//! Synthetic events: `MouseEvent`, `KeyboardEvent` and `FocusEvent` constructors, the init fields
//! the spec defines, their defaults, and `dispatchEvent` accepting them (they are `Event`s).

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn mouse_keyboard_and_focus_events_carry_their_init_fields() {
    let (doc, errs) = run(
        r#"<!doctype html><title>events</title><body><div id=box></div>
        <p id=mouse></p><p id=seen></p><p id=sent></p><p id=keys></p><p id=keydef></p>
        <p id=focus></p><p id=mousedef></p>
        <script>
          var out = function (id) { return document.getElementById(id); };
          var box = document.getElementById('box');
          var seen = 'none';
          box.addEventListener('click', function (e) {
            seen = [e.type, e.clientX, e.bubbles, e instanceof MouseEvent,
              e instanceof Event].join(',');
          });
          var m = new MouseEvent('click', {bubbles: true, clientX: 7});
          var sent = box.dispatchEvent(m);
          var k = new KeyboardEvent('keydown', {key: 'Enter', code: 'Enter', keyCode: 13});
          var kd = new KeyboardEvent('keydown');
          var f = new FocusEvent('focus', {relatedTarget: box});
          var fd = new FocusEvent('focus');
          var md = new MouseEvent('click');
          out('mouse').textContent = [m.clientX, m.bubbles, m instanceof MouseEvent,
            m instanceof Event].join(',');
          out('seen').textContent = seen;
          out('sent').textContent = String(sent);
          out('keys').textContent = [k.key, k.code, k instanceof KeyboardEvent,
            k instanceof Event, k.keyCode].join(',');
          out('keydef').textContent = [kd.key, kd.code, kd.location, kd.repeat, kd.isComposing,
            kd.ctrlKey, kd.shiftKey, kd.altKey, kd.metaKey, kd.keyCode, kd.charCode].join(',');
          out('focus').textContent = [f.relatedTarget === box, fd.relatedTarget === null,
            f instanceof FocusEvent].join(',');
          out('mousedef').textContent = [md.detail, md.screenX, md.screenY, md.clientX, md.clientY,
            md.button, md.buttons, md.ctrlKey, md.altKey].join(',');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "mouse"),
        "7,true,true,true",
        "a MouseEvent's clientX, bubbles and its place in the Event hierarchy"
    );
    assert_eq!(
        text(&doc, "seen"),
        "click,7,true,true,true",
        "the listener receives the dispatched MouseEvent, type, clientX and all"
    );
    assert_eq!(
        text(&doc, "sent"),
        "true",
        "dispatchEvent accepted the MouseEvent"
    );
    assert_eq!(
        text(&doc, "keys"),
        "Enter,Enter,true,true,13",
        "a KeyboardEvent's key, code, keyCode and its place in the Event hierarchy"
    );
    assert_eq!(
        text(&doc, "keydef"),
        ",,0,false,false,false,false,false,false,0,0",
        "a bare KeyboardEvent's spec defaults"
    );
    assert_eq!(
        text(&doc, "focus"),
        "true,true,true",
        "a FocusEvent's relatedTarget and its default"
    );
    assert_eq!(
        text(&doc, "mousedef"),
        "0,0,0,0,0,0,0,false,false",
        "a bare MouseEvent's spec defaults"
    );
}

/// `isTrusted` is the flag security code uses to tell the user's own event from a script's. A page
/// can put any member it likes in an event's init dictionary, so an event must not let it claim that
/// — nor be written to afterwards, which a browser's read-only flag refuses too.
#[test]
fn an_event_cannot_claim_to_be_trusted() {
    let (doc, errs) = run(
        r#"<!doctype html><title>events</title><body><p id=out></p><script>
          var e = new Event('x');
          e.isTrusted = true;
          var m = new MouseEvent('click', { isTrusted: true });
          var f = new FocusEvent('focus', { isTrusted: true });
          document.getElementById('out').textContent = [e.isTrusted, m.isTrusted,
            f.isTrusted].join(',');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "false,false,false",
        "a script forged a trusted event"
    );
}

/// Redefining a property that already exists keeps its other attributes, so an init member named
/// `isTrusted` used to leave the flag writable and deletable: a script could claim trust after the
/// constructor had run. The flag is own, enumerable and neither writable nor configurable.
#[test]
fn an_is_trusted_init_member_cannot_be_reclaimed() {
    let (doc, errs) = run(
        r#"<!doctype html><title>events</title><body><p id=out></p><script>
          var m = new MouseEvent('click', { isTrusted: true });
          m.isTrusted = true;
          delete m.isTrusted;
          var c = new CustomEvent('x', { isTrusted: true });
          c.isTrusted = true;
          document.getElementById('out').textContent = [m.isTrusted, c.isTrusted].join(',');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "false,false",
        "a script forged a trusted event after the init member"
    );
}
