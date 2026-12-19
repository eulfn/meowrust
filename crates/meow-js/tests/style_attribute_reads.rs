//! `el.style` reads follow a later write to the `style` attribute. The style object remembered the
//! declarations it first parsed, so after `setAttribute('style', …)`, `removeAttribute('style')` or
//! `toggleAttribute('style')` it kept answering with the old values, while the page itself showed the
//! new ones.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(script: &str) -> (BaseDocument, Vec<String>) {
    let html = format!(
        r#"<!doctype html><body><div id=box style="color: red"></div><p id=out></p><script>
        var box = document.getElementById('box');
        var out = [];
        {script}
        document.getElementById('out').textContent = out.join('|');
        </script></body>"#
    );
    let config = DocumentConfig {
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(&html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, None);
    (doc, errs)
}

fn out(doc: &BaseDocument) -> String {
    let n = doc.get_element_by_id("out").expect("out");
    doc.get_node(n).unwrap().text_content()
}

#[test]
fn a_style_attribute_write_replaces_what_style_reads() {
    let (doc, errs) = run("out.push(box.style.color);
         box.setAttribute('style', 'width: 10px');
         out.push(box.style.color, box.style.width, box.style.cssText);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red||10px|width: 10px");
}

#[test]
fn removing_the_style_attribute_empties_what_style_reads() {
    let (doc, errs) = run("out.push(box.style.color);
         box.removeAttribute('style');
         out.push(box.style.color, box.style.cssText);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red||");
}

#[test]
fn toggling_the_style_attribute_off_empties_what_style_reads() {
    let (doc, errs) = run("out.push(box.style.color);
         box.toggleAttribute('style');
         out.push(box.style.color);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red|");
}

/// A property written through the style object is still read back after the attribute write that
/// came before it: the reset only drops what the attribute replaced.
#[test]
fn a_style_property_written_after_the_attribute_reads_back() {
    let (doc, errs) = run("out.push(box.style.color);
         box.setAttribute('style', 'width: 10px');
         box.style.height = '5px';
         out.push(box.style.width, box.style.height);");
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(out(&doc), "red|10px|5px");
}
