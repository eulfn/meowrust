//! `document.defaultView` and `node.ownerDocument`: the two steps framework code takes from an
//! element back to its window (`el.ownerDocument.defaultView`).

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

/// The document answers for the window, an element and a text node answer for the document, and the
/// chain back from either node reaches the same window.
#[test]
fn document_and_node_point_at_each_other() {
    let (doc, errs) = run(r#"<p id=t>text</p><div id=el></div><p id=out></p>
        <script>
          var el = document.getElementById('el');
          var textNode = document.getElementById('t').firstChild;
          var r = [
            document.defaultView === window,
            el.ownerDocument === document,
            textNode.ownerDocument === document,
            document.defaultView.document === document,
            el.ownerDocument.defaultView === window,
          ];
          document.getElementById('out').textContent = r.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "true,true,true,true,true");
}

/// The document itself is not a document node here, but the spec still answers `null` for its
/// `ownerDocument`, and code that checks `x.ownerDocument === null` to spot a Document relies on it.
#[test]
fn the_document_has_no_owner_document() {
    let (doc, errs) = run(r#"<!doctype html><body><p id=out></p>
        <script>
          document.getElementById('out').textContent =
            String(document.ownerDocument === null) + ',' + String(document.ownerDocument);
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "true,null");
}
