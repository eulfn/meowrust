//! `DOMParser().parseFromString(…, 'text/html')`: the fragment template libraries and sanitizers
//! parse. Only `text/html` is supported, the result is document-like rather than a Document, and the
//! markup goes through the detached `innerHTML` path, so its scripts never run and its depth is
//! bounded.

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
fn a_parsed_fragment_answers_lookups_and_runs_no_scripts() {
    let (doc, errs) = run(
        r#"<!doctype html><title>parser</title><body><p id=out></p><script>
          var out = document.getElementById('out');
          var parser = new DOMParser();
          var parsed = parser.parseFromString(
            '<div id="a" class="x"><p id="b">hi</p></div><script>window.ran = 1;<\/script>',
            'text/html');
          var bad = 'none';
          try { parser.parseFromString('<p>x</p>', 'text/xml'); } catch (e) { bad = e.name; }
          var deep = 'none';
          try { parser.parseFromString('<div>'.repeat(5000), 'text/html'); } catch (e) { deep = e.name; }
          out.textContent = [
            parsed.querySelector('#b').textContent,
            parsed.getElementById('a').tagName,
            parsed.querySelectorAll('p').length,
            String(window.ran),
            bad,
            deep,
          ].join(',');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "hi,DIV,1,undefined,TypeError,RangeError",
        "fragment lookups, an inert script, an unsupported type and a refused oversize document"
    );
}
