//! `getComputedStyle` (M6): inline style first, the initial `display` and `visibility` otherwise, "" for the
//! rest, and a TypeError for anything that is not an element.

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

fn out(doc: &BaseDocument) -> String {
    let id = doc.get_element_by_id("out").expect("#out");
    doc.get_node(id).unwrap().text_content()
}

fn report(script: &str) -> String {
    let (doc, errs) = run(&format!(
        "<body><div id=h style='display:none'>x</div><div id=d>y</div><span id=s>z</span>\
         <i id=out></i><script>{script}</script>"
    ));
    assert!(errs.is_empty(), "{errs:?}");
    out(&doc)
}

#[test]
fn inline_display_none_is_reported() {
    let got = report(
        "var c = getComputedStyle(document.getElementById('h'));\
         document.getElementById('out').textContent = c.display + '|' + c.getPropertyValue('display');",
    );
    assert_eq!(got, "none|none");
}

#[test]
fn an_unstyled_div_is_block_a_span_inline_and_visibility_is_visible() {
    let got = report(
        "var d = getComputedStyle(document.getElementById('d')), s = getComputedStyle(document.getElementById('s'));\
         document.getElementById('out').textContent = d.display + '|' + s.display + '|' + d.visibility;",
    );
    assert_eq!(got, "block|inline|visible");
}

#[test]
fn camel_case_reads_the_kebab_property_and_an_unknown_one_is_empty() {
    let got = report(
        "document.getElementById('d').setAttribute('style', 'background-color: red !important; margin-top:2px');\
         var c = getComputedStyle(document.getElementById('d'));\
         document.getElementById('out').textContent = c.backgroundColor + '|' + c.marginTop + '|' + \
           c.getPropertyValue('no-such-property') + '|' + c.noSuchThing + '|';",
    );
    assert_eq!(got, "red|2px|||");
}

#[test]
fn a_non_element_throws_a_type_error() {
    let got = report(
        "var r = [];\
         for (var bad of [null, undefined, 5, 'x', document, document.createTextNode('t')]) {\
           try { getComputedStyle(bad); r.push('no'); } catch (e) { r.push(e instanceof TypeError ? 'T' : 'other'); }\
         }\
         document.getElementById('out').textContent = r.join('');",
    );
    assert_eq!(got, "TTTTTT");
}
