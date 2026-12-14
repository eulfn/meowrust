//! Alpha item: the document's named lookups and element collections a page reads directly —
//! `getElementsByName`, `links`, `anchors` and `images` — built over the tree in document order and
//! rebuilt on every read, so a node the page removes leaves the next answer.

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
fn named_lookups_and_link_collections_follow_the_tree() {
    let (doc, errs) = run(r#"<!doctype html><title>collections</title><body>
        <input id=first name=q><input id=second name=q>
        <a id=l1 href=/one>one</a><a id=l2 href=/two>two</a>
        <map name=m><area id=ar href=/three></map>
        <a id=an name=anchor>anchor</a>
        <img id=i1 src=a.png><img id=i2 src=b.png>
        <p id=out></p>
        <script>
          var out = document.getElementById('out');
          var named = document.getElementsByName('q');
          out.textContent = [named.length, named[0].id, named[1].id,
            document.links.length, document.links[2].id,
            document.anchors.length, document.images.length].join(',');
          document.getElementById('l2').remove();
          out.textContent += '|' + document.links.length;
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "2,first,second,3,ar,1,2|2",
        "named inputs in order, a[href]+area[href] with the area last, one anchor, two images, \
         and a removed link gone from the next read"
    );
}

/// Every element with the `name`, non-form ones included, in document order; the name is compared
/// as a string, so a quote in it is no selector syntax to escape.
#[test]
fn get_elements_by_name_includes_every_named_element_and_copes_with_an_odd_name() {
    let (doc, errs) = run(r#"<!doctype html><title>names</title><body>
        <input id=a name=choice><div id=d name=choice></div><input id=b name=choice>
        <input id=o name=other><input id=q name='a"b'>
        <p id=out></p>
        <script>
          var out = document.getElementById('out');
          var named = document.getElementsByName('choice');
          var quoted = document.getElementsByName('a"b');
          out.textContent = [named.length, named[0].id, named[1].id, named[2].id,
            document.getElementsByName('other').length,
            quoted.length, quoted[0].id,
            document.getElementsByName('missing').length].join(',');
        </script></body>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "3,a,d,b,1,1,q,0",
        "both inputs and the div in document order, the odd name matched exactly, a miss empty"
    );
}
