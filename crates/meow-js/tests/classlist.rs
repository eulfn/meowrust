//! DOMTokenList members (alpha item 8): `item`, `value` and `replace` were missing, so a library
//! reading `classList.item(0)` or swapping a state class threw on the first property.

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

#[test]
fn item_value_and_replace_follow_the_token_list() {
    let (doc, errs) = run(r#"<title>t</title><div id=d class="a b"></div><script>
        var c = document.getElementById('d').classList;
        var out = [];
        out.push(c.item(0), String(c.item(9)), c.value);
        out.push(c.replace('b', 'c'), c.value);
        try { c.replace('z', 'c'); out.push('no throw'); } catch (e) { out.push(e.name); }
        c.value = 'x y';
        out.push(c.value, document.getElementById('d').getAttribute('class'));
        c.value = '';
        out.push(String(document.getElementById('d').hasAttribute('class')), c.length, String(c.item(0)));
        document.title = out.join('|');
      </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "a|null|a b|true|a c|no throw|x y|x y|false|0|null"
    );
}

/// `replace` answers false when the old token is not in the list, as every browser's does: the guard
/// idiom a page writes (`if (!el.classList.replace(a, b)) el.classList.add(b)`) must not throw and
/// stop the rest of the script.
#[test]
fn replace_of_a_token_that_is_not_there_answers_false() {
    let (doc, errs) = run(r#"<title>t</title><div id=d class="a"></div><script>
        var el = document.getElementById('d');
        var c = el.classList;
        var swapped = c.replace('missing', 'x');
        if (!swapped) c.add('fallback');
        document.title = String(swapped) + '|' + c.value;
      </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "false|a fallback"
    );
}
