//! P2-8: `Js::tree_changes` moves when a native may have changed the document, and only then, so the shell
//! re-measures the tree after a script changed it instead of after every event and tick.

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

const PAGE: &str = "<head><title>t</title></head><body><p id=r>x</p><p id=w>y</p><textarea id=a></textarea>\
    <script>\
      var seen = 0, r = document.getElementById('r');\
      document.getElementById('r').addEventListener('click', function () {\
        seen += this.textContent.length + (this.getAttribute('id') ? 1 : 0) + document.title.length;\
      });\
      document.getElementById('w').addEventListener('click', function () {\
        this.appendChild(document.createElement('b'));\
      });\
    </script>";

fn click(doc: &mut BaseDocument, js: &Js, id: &str) {
    let target = doc.get_element_by_id(id).expect("element");
    js.enter(doc, |_| js.dispatch("click", true, &[target], &[]));
}

#[test]
fn a_listener_that_only_reads_leaves_the_count_alone() {
    let (mut doc, js) = start(PAGE);
    let before = js.tree_changes();
    click(&mut doc, &js, "r");
    click(&mut doc, &js, "r");
    assert_eq!(js.tree_changes(), before, "reading the DOM is not a change");
    assert_eq!(js.take_errors(), Vec::<String>::new());
}

#[test]
fn a_listener_that_appends_moves_the_count() {
    let (mut doc, js) = start(PAGE);
    let before = js.tree_changes();
    click(&mut doc, &js, "w");
    assert!(js.tree_changes() > before, "appendChild changed the tree");
    assert_eq!(js.take_errors(), Vec::<String>::new());
}

#[test]
fn every_native_that_adds_or_moves_a_node_moves_the_count() {
    let (mut doc, js) = start(PAGE);
    for src in [
        "r.appendChild(document.createElement('i'));",
        "r.insertBefore(document.createElement('i'), r.firstChild);",
        "r.innerHTML = '<i><b>z</b></i>';",
        "r.textContent = 'new';",
        "document.title = 'other';",
        "document.getElementById('a').value = 'typed';",
        "r.removeChild(r.firstChild);",
    ] {
        let before = js.tree_changes();
        js.enter(&mut doc, |_| js.eval("change", src))
            .unwrap_or_else(|e| panic!("{src}: {e}"));
        assert!(js.tree_changes() > before, "no change counted for {src}");
    }
}
