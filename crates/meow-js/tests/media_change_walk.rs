//! D90: a page cannot make the scheme walk run away. A `MediaQueryList` a handler makes records the
//! answer it already sees, so it never fires inside the walk that is running; the walk ends.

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

fn tick(doc: &mut BaseDocument, js: &Js) {
    js.enter(doc, |_| js.tick(Instant::now()));
}

fn shown(doc: &BaseDocument) -> String {
    let n = doc.get_element_by_id("o").expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_list_made_by_a_handler_does_not_extend_the_walk() {
    meow_js::set_prefers_dark(false);
    let (mut doc, js) = start(
        r#"<p id=o></p><script>
          var log = [];
          var show = function () { document.getElementById('o').textContent = log.join(','); };
          var root = matchMedia('(prefers-color-scheme: dark)');
          root.onchange = function () {
            log.push('root');
            // Every list made here already sees the new answer, so none fires until the next flip.
            var child = matchMedia('(prefers-color-scheme: dark)');
            child.addEventListener('change', function () { log.push('child'); show(); });
            show();
          };
        </script>"#,
    );
    tick(&mut doc, &js);

    meow_js::set_prefers_dark(true);
    tick(&mut doc, &js);
    assert_eq!(
        shown(&doc),
        "root",
        "the list the handler made saw the new answer already"
    );

    meow_js::set_prefers_dark(false);
    tick(&mut doc, &js);
    assert_eq!(
        shown(&doc),
        "root,root,child",
        "it hears the next flip, and its own creations stay silent"
    );
}
