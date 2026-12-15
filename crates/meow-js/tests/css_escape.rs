//! `CSS.escape`: the CSSOM "serialize an identifier" function a selector-building library calls on an
//! id before querying. Window-free, through the prelude.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

fn run(html: &str) -> (BaseDocument, Vec<String>) {
    let config = DocumentConfig {
        base_url: Some("http://example.test/".to_owned()),
        html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = HtmlDocument::from_html(html, config).into_inner();
    let errs = meow_js::run_document_scripts(&mut doc, Some("http://example.test/"));
    (doc, errs)
}

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// The guarded idiom a defending page uses — `if (window.CSS && CSS.supports(...))` — must not now
/// throw: with no CSS feature query it takes the same "unsupported" branch it took when the global
/// was absent.
#[test]
fn css_supports_answers_false_without_a_feature_query() {
    let (doc, errs) = run(
        r#"<!doctype html><title>css</title><body><p id=out></p><script>
          CSS.supports('(display: grid)');
          document.getElementById('out').textContent =
            (window.CSS && CSS.supports('display', 'grid')) ? 'yes' : 'no';
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "no",
        "CSS.supports must answer false, as no CSS global did before"
    );
}

#[test]
fn css_escape_serializes_an_identifier_like_the_spec() {
    let (doc, errs) = run(
        r#"<!doctype html><title>css</title><body><div id="a b"></div><p id=out></p><script>
          var el = document.getElementById('a b');
          var out = [
            CSS.escape('a b'),
            CSS.escape('0x'),
            CSS.escape('-'),
            CSS.escape('-1a'),
            CSS.escape('--foo'),
            CSS.escape(String.fromCharCode(1)),
            CSS.escape(String.fromCharCode(0x7f)),
            CSS.escape('\u00e9'),
            CSS.escape(''),
            CSS.escape(123),
          ];
          var threw = 'no throw';
          try { CSS.escape({ toString: function () { throw new Error('x'); } }); } catch (e) { threw = 'threw'; }
          out.push(threw);
          out.push(String(document.querySelector('#' + CSS.escape(el.id)) === el));
          document.getElementById('out').textContent = out.join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        r"a\ b|\30 x|\-|-\31 a|--foo|\1 |\7f |é||\31 23|no throw|true",
        "each code point is kept, hex-escaped or backslash-escaped as CSSOM says, and the result still \
         selects the element it was built from"
    );
}
