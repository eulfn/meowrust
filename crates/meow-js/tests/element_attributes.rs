//! Framework code that iterates `el.attributes` or calls `el.attributes.getNamedItem` threw: the
//! element exposed `getAttributeNames`/`getAttribute` but had no `attributes` member at all.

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

/// `el.attributes` also answers the two ways a page reads it that the first test did not: the common
/// `attributes[i]` indexed loop, and a string key handed to `item` (which must answer null, not the
/// array's own `length` or prototype). An SVG attribute keeps its camelCase name and value.
#[test]
fn attributes_index_like_a_browser_and_keep_attribute_case() {
    let (doc, errs) = run(r#"<!doctype html><title>attrs</title><body>
        <div id=box class=c data-x=1></div>
        <svg id=icon viewBox="0 0 1 1"></svg>
        <p id=out></p><script>
          var a = document.getElementById('box').attributes;
          var out = [String(a[0].name === a.item(0).name)];
          out.push(a.item('length'), String(a.item('__proto__') === null));
          var names = [];
          for (var i = 0; i < a.length; i++) names.push(a[i].name);
          out.push(names.sort().join(','));
          var icon = document.getElementById('icon').attributes;
          out.push(icon.getNamedItem('viewBox').value);
          document.getElementById('out').textContent = out.join('|');
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true||true|class,data-x,id|0 0 1 1",
        "the map is indexed like a named-node map, a non-index item is null, and an SVG attribute keeps its case"
    );
}

/// `el.attributes` is a named-node map: `length`, `item`, `getNamedItem` and iteration. It is a
/// snapshot taken on the read, so a later `setAttribute` is not reflected in the map a page holds.
#[test]
fn an_elements_attributes_are_a_snapshot_named_node_map() {
    let (doc, errs) = run(
        r#"<!doctype html><title>attrs</title><body><div id=box class=c data-x=1></div>
        <p id=out></p><script>
          var box = document.getElementById('box');
          var a = box.attributes;
          var out = [a.length, String(a.item(0).value === box.getAttribute(a.item(0).name))];
          out.push(a.getNamedItem('class').value);
          out.push(
            String(a.getNamedItem('missing') === null),
            String(a.item(9) === null),
          );
          var seen = [];
          for (var at of a) seen.push(at.name + '=' + at.value);
          out.push(seen.map(function (s) { return s.split('=')[0]; }).sort().join(','));
          var first = a.item(0);
          out.push(String(first.nodeName === first.name && first.nodeValue === first.value));
          box.setAttribute('title', 'late');
          out.push(a.length, box.attributes.length);
          document.getElementById('out').textContent = out.join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "3|true|c|true|true|class,data-x,id|true|3|4",
        "the map counts, names and reads every attribute, is null past its end, iterates, and stays a snapshot"
    );
}
