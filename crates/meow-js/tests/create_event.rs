//! `document.createEvent` builds the interface it is asked for. YouTube's spf.js (GitHub issue 8) fires
//! its navigation events with `createEvent("CustomEvent")` then `initCustomEvent`, and the build handed
//! back a plain `Event`, so the call threw "not a function" and the script stopped.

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
fn a_custom_event_from_create_event_inits_and_dispatches_with_its_detail() {
    let (doc, errs) = run(r#"<p id=p>x</p>
        <script>
          var ok = [];
          var seen = null;
          document.addEventListener('spfdone', function (e) { seen = e; });
          var ev = document.createEvent('CustomEvent');
          ok.push(ev instanceof CustomEvent, ev instanceof Event, ev.type === '', ev.detail);
          ev.initCustomEvent('spfdone', true, true, { url: '/next' });
          ok.push(ev.type, ev.bubbles, ev.cancelable, ev.detail.url);
          ok.push(document.getElementById('p').dispatchEvent(ev), seen === ev);
          var quiet = document.createEvent('customevent');
          quiet.initCustomEvent('q');
          ok.push(quiet.bubbles, quiet.cancelable, quiet.detail);
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "true|true|true||spfdone|true|true|/next|true|true|false|false|"
    );
}

#[test]
fn create_event_returns_the_interface_its_argument_names() {
    let (doc, errs) = run(r#"<script>
          var ok = [];
          var pairs = [['Event', Event], ['Events', Event], ['HTMLEvents', Event],
            ['UIEvent', UIEvent], ['UIEvents', UIEvent], ['MouseEvent', MouseEvent],
            ['MouseEvents', MouseEvent], ['KeyboardEvent', KeyboardEvent],
            ['FocusEvent', FocusEvent], ['MessageEvent', MessageEvent],
            ['StorageEvent', StorageEvent], ['CUSTOMEVENT', CustomEvent]];
          pairs.forEach(function (p) {
            var e = document.createEvent(p[0]);
            ok.push(Object.getPrototypeOf(e) === p[1].prototype);
          });
          ok.push(new MouseEvent('click') instanceof UIEvent, new FocusEvent('focus') instanceof UIEvent);
          ok.push(new KeyboardEvent('keydown') instanceof UIEvent, new UIEvent('x').detail);
          try { document.createEvent('TouchEvent'); ok.push('built'); } catch (e) {
            ok.push(e.name, e instanceof DOMException);
          }
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "true|true|true|true|true|true|true|true|true|true|true|true|true|true|true|0|NotSupportedError|true"
    );
}

#[test]
fn a_mouse_event_from_create_event_takes_init_mouse_events_arguments() {
    let (doc, errs) = run(r#"<button id=b>go</button>
        <script>
          var ok = [];
          var got = null;
          var b = document.getElementById('b');
          b.addEventListener('click', function (e) { got = e; });
          var ev = document.createEvent('MouseEvents');
          ev.initMouseEvent('click', true, true, window, 1, 10, 20, 3, 4,
            true, false, true, false, 2, null);
          ok.push(ev.type, ev.bubbles, ev.cancelable, ev.view === window, ev.detail);
          ok.push(ev.screenX, ev.screenY, ev.clientX, ev.clientY);
          ok.push(ev.ctrlKey, ev.altKey, ev.shiftKey, ev.metaKey, ev.button, ev.relatedTarget);
          ok.push(b.dispatchEvent(ev), got === ev);
          var ui = document.createEvent('UIEvents');
          ui.initUIEvent('resize', false, false, window, 7);
          ok.push(ui.type, ui.view === window, ui.detail);
          document.title = ok.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        title(&doc),
        "click|true|true|true|1|10|20|3|4|true|false|true|false|2||true|true|resize|true|7"
    );
}
