//! D101: the ParentNode/ChildNode members and `matches`/`closest` that pages call (F013's "not a function").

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
fn prepend_append_before_after_replace_and_remove() {
    let (doc, errs) = run(
        r#"<div id=a><i id=m>m</i></div><p id=gone>x</p><b id=old>o</b>
        <script>
          var a = document.getElementById('a');
          var m = document.getElementById('m');
          a.prepend('1', document.createElement('u'));
          a.append('9');
          m.before('<');
          m.after('>');
          document.getElementById('old').replaceWith('new', '!');
          document.getElementById('gone').remove();
          document.getElementById('detached');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "a"), "1<m>9");
    assert!(doc.get_element_by_id("gone").is_none());
    assert!(doc.get_element_by_id("old").is_none());
    assert!(doc.query_selector("body").unwrap().is_some());
}

#[test]
fn matches_and_closest() {
    let (doc, errs) = run(
        r#"<div id=o class=x><p id=p><span id=s>t</span></p></div><i id=out></i>
        <script>
          var s = document.getElementById('s');
          var r = [
            s.matches('span'), s.matches('#o span'), s.matches('p'),
            s.closest('p').id, s.closest('.x').id, s.closest('table') === null,
          ];
          document.getElementById('out').textContent = r.join(',');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "out"), "true,true,false,p,o,true");
}
