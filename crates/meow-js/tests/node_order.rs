//! Node ordering and equality: `compareDocumentPosition`, `isEqualNode` and `normalize`, the members
//! a library uses to sort handles, compare them, or clean up adjacent text.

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
fn node_order_equality_and_normalization() {
    let (doc, errs) = run(r#"<!doctype html><title>order</title><body>
        <div id=p><b id=a></b><i id=b></i></div>
        <p id=order></p><p id=equal></p><p id=norm></p>
        <script>
          var out = function (id) { return document.getElementById(id); };
          var p = out('p');
          var a = out('a');
          var b = out('b');
          var detached = document.createElement('u');
          out('order').textContent = [
            a.compareDocumentPosition(b), b.compareDocumentPosition(a),
            p.compareDocumentPosition(a), a.compareDocumentPosition(p),
            a.compareDocumentPosition(detached), detached.compareDocumentPosition(a),
            a.compareDocumentPosition(a)].join(',');

          var clone = p.cloneNode(true);
          var changed = p.cloneNode(true);
          changed.firstChild.setAttribute('data-x', '1');
          out('equal').textContent = [clone.isEqualNode(p), clone !== p, changed.isEqualNode(p),
            String(p.isEqualNode(null)), String(p.isEqualNode(document))].join(',');

          var holder = document.createElement('div');
          holder.appendChild(document.createTextNode('one'));
          holder.appendChild(document.createTextNode('two'));
          holder.appendChild(document.createTextNode(''));
          holder.appendChild(document.createTextNode('three'));
          holder.appendChild(document.createElement('b'));
          holder.appendChild(document.createTextNode('four'));
          holder.normalize();
          out('norm').textContent = [holder.childNodes.length, holder.textContent].join(',');
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    let order: Vec<i32> = text(&doc, "order")
        .split(',')
        .map(|v| v.parse().expect("bitmask"))
        .collect();
    assert_eq!(order.len(), 7, "{order:?}");
    assert_eq!(order[0] & 4, 4, "b follows a: {order:?}");
    assert_eq!(order[0] & 2, 0, "b does not precede a: {order:?}");
    assert_eq!(order[1] & 2, 2, "a precedes b: {order:?}");
    assert_eq!(order[2] & 16, 16, "a is contained by p: {order:?}");
    assert_eq!(order[2] & 4, 4, "a follows p: {order:?}");
    assert_eq!(order[3] & 8, 8, "p contains a: {order:?}");
    assert_eq!(order[3] & 2, 2, "p precedes a: {order:?}");
    assert_eq!(order[4], 1, "a detached node is disconnected: {order:?}");
    assert_eq!(order[5], 1, "and so it is from the other side: {order:?}");
    assert_eq!(order[6], 0, "a node is at itself: {order:?}");
    assert_eq!(
        text(&doc, "equal"),
        "true,true,false,false,false",
        "a deep clone is equal but a different handle, a changed attribute is not equal, and null/document are false"
    );
    assert_eq!(
        text(&doc, "norm"),
        "3,onetwothreefour",
        "adjacent text nodes merge, the empty one goes, and the element child stays"
    );
}

/// `normalize` merges adjacent text; when the merged string is over the text budget the write is
/// refused. The siblings must still be there then: removing them first lost their text from the page.
#[test]
fn a_normalize_that_cannot_write_the_merge_keeps_the_text() {
    let (doc, errs) = run(r#"<!doctype html><title>norm</title><body><p id=out></p>
        <script>
          var d = document.createElement('div');
          d.appendChild(document.createTextNode('a'.repeat(600000)));
          d.appendChild(document.createTextNode('b'.repeat(600000)));
          var threw = false;
          try { d.normalize(); } catch (e) { threw = true; }
          document.getElementById('out').textContent =
            threw + ',' + d.childNodes.length + ',' + d.textContent.length;
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true,2,1200000",
        "the merge removed the siblings before the write that it could not make"
    );
}
