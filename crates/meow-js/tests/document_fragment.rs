//! `document.createDocumentFragment`: list-building scripts append children to a detached container
//! and move the children — never the container — into the page.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://example.com/dir/";

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        base_url: Some(URL.to_owned()),
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some(URL));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_document_fragment_moves_its_children_and_never_itself() {
    let (doc, errs) = run(r#"<!doctype html><title>fragment</title><body>
        <div id="host"><i id="start"></i></div><p id="out"></p>
        <script>
          var out = document.getElementById('out');
          var host = document.getElementById('host');
          function el(id) {
            var e = document.createElement('b');
            e.id = id; e.textContent = id;
            return e;
          }
          var f = document.createDocumentFragment();
          f.appendChild(el('a'));
          f.appendChild(el('b'));
          f.append(el('c'));
          var before = [f.nodeType, f.nodeName, f.parentNode === null,
                        f.childNodes.length, f.querySelector('#b').textContent].join(',');

          host.appendChild(f);
          var after = [host.childNodes.length,
                       host.childNodes.map(function (n) { return n.id; }).join('|'),
                       f.childNodes.length,
                       host.childNodes[1].parentNode.id,
                       host.contains(f)].join(',');

          host.appendChild(f);
          var twice = [host.childNodes.length, f.childNodes.length].join(',');

          var g = document.createDocumentFragment();
          g.append(el('x'));
          host.insertBefore(g, document.getElementById('start'));
          var h = document.createDocumentFragment();
          h.appendChild(el('y'));
          host.replaceChild(h, document.getElementById('start'));
          var k = document.createDocumentFragment();
          k.append(el('z'));
          host.append(k);
          var p = document.createDocumentFragment();
          p.appendChild(el('w'));
          host.prepend(p);

          out.textContent = [before, after, twice,
            host.childNodes.map(function (n) { return n.id; }).join('|')].join(';');
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "11,#document-fragment,true,3,b;4,start|a|b|c,0,host,false;4,0;w|x|y|a|b|c|z",
        "the fragment's own shape, the three children in order, an empty fragment, and a second \
         append moving nothing; then insertBefore, replaceChild, append and prepend move children"
    );
}
