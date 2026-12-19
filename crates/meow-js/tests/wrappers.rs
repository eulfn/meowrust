//! The wrapper a node gets: built once, from the built-in class, before any of the page's code can
//! reach the node again.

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

fn title(doc: &BaseDocument) -> String {
    doc.find_title_node().expect("title").text_content()
}

/// A custom element class whose `static get name()` looks its own node up: wrapping the node must
/// not ask for the class's name, or the lookup wraps the node again, and again, until the stack runs
/// out.
#[test]
fn a_class_whose_name_getter_reaches_its_own_node_is_wrapped_once() {
    let (doc, errs) = run(
        r#"<!doctype html><title>x</title><body><my-el id="x"></my-el><script>
          var reads = 0;
          class MyEl extends HTMLElement {
            static get name() { reads++; document.getElementById("x"); return "MyEl"; }
          }
          customElements.define("my-el", MyEl);
          var a = document.getElementById("x");
          var b = document.querySelector("my-el");
          document.title = [a === b, a instanceof MyEl, reads < 3].join(",");
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(title(&doc), "true,true,true");
}
