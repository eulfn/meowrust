//! `document.createComment` and comment nodes: a `<!--x-->` parsed from markup was wrapped as an HTML
//! element whose tag is null, so `nodeType`, `nodeName` and `data` were all wrong and a page walking the
//! tree or cloning a node hit it.

use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;

const URL: &str = "http://example.com/comments";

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

/// A deep `cloneNode` and `isEqualNode` carry comments: an element holding one clones with it (the
/// clone's `innerHTML` keeps `<!--x-->`) and two such subtrees compare equal.
#[test]
fn a_deep_clone_and_equality_carry_comments() {
    let (doc, errs) = run(
        r#"<!doctype html><title>c</title><body><div id=p><!--x--><p>a</p></div><p id=out></p>
        <script>
          var p = document.getElementById('p');
          var c = p.cloneNode(true);
          var d = p.cloneNode(true);
          document.getElementById('out').textContent = [c.innerHTML, String(c.isEqualNode(d))].join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "<!--x--><p>a</p>|true",
        "a comment-bearing subtree did not clone or compare like itself"
    );
}

/// A parsed comment is a `Comment` node (8, `#comment`) whose data is its markup text, with no children
/// and no say in its parent's `textContent`; `createComment` appends one that `innerHTML` writes back,
/// and a write to `data` shows up in a re-read.
#[test]
fn a_comment_is_a_comment_node_and_serializes_back() {
    let (doc, errs) = run(
        r#"<!doctype html><title>c</title><body><div id=p><!--x--><p id=out></p></div>
        <script>
          var p = document.getElementById('p');
          var c = p.childNodes[0];
          var out = [
            c.nodeType, c.nodeName, JSON.stringify(c.data),
            String(c.childNodes.length),
            String(c.children === undefined ? 'none' : c.children.length),
            JSON.stringify(p.textContent),
            String(c.parentNode === p),
            String(c.nextSibling === document.getElementById('out')),
          ];
          var made = document.createComment('y');
          p.appendChild(made);
          out.push(String(p.innerHTML.indexOf('<!--y-->') >= 0));
          c.data = 'z';
          out.push(String(p.innerHTML.indexOf('<!--z-->') >= 0));
          document.getElementById('out').textContent = out.join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "8|#comment|\"x\"|0|none|\"\"|true|true|true|true",
        "the comment's type, data, empty children, silent text and round trip"
    );
}
