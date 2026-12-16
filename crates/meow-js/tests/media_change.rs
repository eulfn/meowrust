//! D90: `window.matchMedia`'s other half — a `MediaQueryList` hears `change` when the shell's scheme
//! flips. The walk runs on the event loop's tick, never inside the setter, and only a list whose
//! answer moved hears anything.

use std::time::Instant;

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use meow_js::Js;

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

/// One turn of the event loop, as the shell gives the page one per frame.
fn tick(doc: &mut BaseDocument, js: &Js) {
    js.enter(doc, |_| js.tick(Instant::now()));
}

fn shown(doc: &BaseDocument) -> String {
    let n = doc.get_element_by_id("o").expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_media_query_list_hears_the_scheme_flip_once() {
    meow_js::set_prefers_dark(false);
    let (mut doc, js) = start(
        r#"<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          var dark = matchMedia('(prefers-color-scheme: dark)');
          var same = matchMedia('(prefers-color-scheme: dark)');
          var motion = matchMedia('(prefers-reduced-motion: reduce)');
          var gone = function () { log.push('gone'); show(); };
          dark.onchange = function (ev) {
            log.push('on:' + ev.matches + ':' + dark.matches + ':' + ev.media);
            show();
          };
          same.addEventListener('change', function (ev) { log.push('same:' + ev.matches); show(); });
          motion.addEventListener('change', function () { log.push('motion'); show(); });
          dark.addEventListener('change', gone);
          dark.removeEventListener('change', gone);
          same.onchange = function () { log.push('cleared'); show(); };
          same.onchange = null;
        </script>"#,
    );

    tick(&mut doc, &js);
    assert_eq!(
        shown(&doc),
        "",
        "nothing fired while the scheme stood still"
    );

    meow_js::set_prefers_dark(true);
    assert_eq!(
        shown(&doc),
        "",
        "the walk is the event loop's, not the setter's"
    );
    tick(&mut doc, &js);
    assert_eq!(
        shown(&doc),
        "on:true:true:(prefers-color-scheme: dark),same:true",
        "one `change` to each list whose answer flipped, and matches reads the new answer"
    );

    meow_js::set_prefers_dark(true);
    tick(&mut doc, &js);
    assert_eq!(
        shown(&doc),
        "on:true:true:(prefers-color-scheme: dark),same:true",
        "the same answer again is not a change"
    );

    meow_js::set_prefers_dark(false);
    tick(&mut doc, &js);
    assert_eq!(
        shown(&doc),
        "on:true:true:(prefers-color-scheme: dark),same:true,\
         on:false:false:(prefers-color-scheme: dark),same:false",
        "the flip back fires each list once more"
    );
}
