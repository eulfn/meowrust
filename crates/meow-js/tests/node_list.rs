//! `NodeList.item(i)` on a query, `childNodes`, `children` and a document collection: a page or
//! framework that indexes a list with `item` instead of `[i]` threw.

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

/// The second match is `item(1)`, an index past either end is null, and the element, child, tag,
/// class and script lists all answer `item(0)`.
#[test]
fn item_answers_a_query_child_list_and_a_document_collection() {
    let (doc, errs) = run(r#"<p id=a class=k>a</p><p id=b>b</p><script id=s1></script>
        <div id=d>head<i id=first></i><b id=second></b></div><p id=out></p>
        <script>
          var p = document.querySelectorAll('p');
          var d = document.getElementById('d');
          var r = [
            p.item(1).id,
            String(p.item(9)),
            String(p.item(-1)),
            d.childNodes.item(0) === d.firstChild,
            d.children.item(0).id,
            document.getElementsByTagName('p').item(0).id,
            document.scripts.item(0).id,
            document.getElementsByClassName('k').item(0).id,
            String(document.getElementsByClassName('nope').item(0)),
          ];
          document.getElementById('out').textContent = r.join(',');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "b,null,null,true,first,a,s1,a,null");
}

/// `getElementsByName` is one of the document's node lists too, so it answers `item(i)` like the
/// query, child, class and tag lists: a page that walks named controls with `item(0)` must not throw.
#[test]
fn a_named_collection_answers_item() {
    let (doc, errs) = run(r#"<input name=n id=one><input name=n id=two><p id=out></p>
        <script>
          var named = document.getElementsByName('n');
          document.getElementById('out').textContent =
            named.item(0).id + ',' + named.item(1).id + ',' + String(named.item(5));
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "one,two,null");
}
