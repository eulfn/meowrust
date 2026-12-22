//! KNOWN_ISSUES' location entry assumed `document.URL` existed, but the document object had no
//! `URL`/`documentURI`/`baseURI`/`compatMode`: a canonical-link read or a layout branch got undefined.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://example.com/dir/page";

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
fn document_metadata_names_the_loaded_address_its_mode_and_the_pushed_url() {
    let (doc, errs) = run(
        r#"<!doctype html><title>metadata</title><body><p id=out></p><script>
          var out = [];
          out.push(document.URL);
          out.push(document.documentURI);
          out.push(document.baseURI);
          out.push(document.compatMode);
          out.push(location.href);
          history.pushState(null, '', '/other');
          out.push(location.href);
          out.push(document.URL);
          document.getElementById('out').textContent = out.join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "http://example.com/dir/page|http://example.com/dir/page|http://example.com/dir/page|CSS1Compat|http://example.com/dir/page|http://example.com/other|http://example.com/other",
        "the three URL members name the loaded address, compatMode is CSS1Compat, and a pushed history URL moves location.href and document.URL while baseURI stays the loaded address"
    );
}
