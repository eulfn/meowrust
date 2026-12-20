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

/// `innerHTML` writes a comment at any depth: one nested inside a span comes out inside the span's
/// markup, and reparsing that markup keeps it a comment node.
#[test]
fn inner_html_writes_a_comment_nested_inside_a_child() {
    let (doc, errs) = run(
        r#"<!doctype html><title>c</title><body><div id=p><span><!--x--><b>y</b></span></div><p id=out></p>
        <script>
          var p = document.getElementById('p');
          var html = p.innerHTML;
          var host = document.createElement('div');
          host.innerHTML = html;
          var c = host.firstChild.firstChild;
          document.getElementById('out').textContent = [html, String(c.nodeType), c.data].join('|');
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "<span><!--x--><b>y</b></span>|8|x",
        "a comment nested inside a child is dropped from innerHTML or its reparse"
    );
}

/// `span.outerHTML` carries a comment nested inside the span.
#[test]
fn outer_html_carries_a_nested_comment() {
    let (doc, errs) = run(
        r#"<!doctype html><title>c</title><body><div id=p><span id=s><!--x--><b>y</b></span></div><p id=out></p>
        <script>
          document.getElementById('out').textContent = document.getElementById('s').outerHTML;
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "<span id=\"s\"><!--x--><b>y</b></span>",
        "outerHTML dropped a comment nested inside the element"
    );
}

/// A `createComment` appended inside a nested element serializes in the ancestor's `innerHTML`, and a
/// write to its `data` shows in the next read.
#[test]
fn a_created_comment_inside_a_nested_element_serializes_and_tracks_data() {
    let (doc, errs) = run(
        r#"<!doctype html><title>c</title><body><div id=p><span id=s>a</span></div><p id=out></p>
        <script>
          var p = document.getElementById('p');
          var made = document.createComment('y');
          document.getElementById('s').appendChild(made);
          var before = p.innerHTML;
          made.data = 'z';
          document.getElementById('out').textContent = before + '|' + p.innerHTML;
        </script></body>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "<span id=\"s\">a<!--y--></span>|<span id=\"s\">a<!--z--></span>",
        "a created comment in a nested element or its data write is missing from innerHTML"
    );
}

/// The depth cap is 8192, so a page can build a chain thousands deep: `innerHTML` walks it with an
/// explicit stack, writing a comment at the bottom and closing every element, instead of recursing.
/// The chain is 8180 elements under the body's `div`, a few levels short of the cap, built by appends
/// because one `innerHTML` parse is held to 16 KiB. Building it is thousands of JS appends in a
/// debug-build engine, which a loaded gate can push past the 2 s one-script budget before the walk
/// starts, so the test takes the budget seam its sibling deep-tree tests use; the caps under test are
/// untouched.
#[test]
fn inner_html_walks_a_deeply_nested_comment() {
    let (doc, errs) = meow_js::with_script_budget(std::time::Duration::from_secs(60), || {
        run(
            r#"<!doctype html><title>c</title><body><div id=p></div><p id=out></p>
        <script>
          var N = 8180;
          var p = document.getElementById('p');
          var cur = p;
          for (var k = 0; k < N; k += 1) {
            var i = document.createElement('i');
            cur.appendChild(i);
            cur = i;
          }
          cur.appendChild(document.createComment('deep'));
          var html = p.innerHTML;
          document.getElementById('out').textContent = [
            String(html.indexOf('<!--deep-->') === 3 * N),
            String(html.endsWith('</i>'.repeat(N))),
            String(html.length),
          ].join('|');
        </script></body>"#,
        )
    });
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "out"),
        "true|true|57271",
        "an 8180-deep subtree with a comment at the bottom did not serialize"
    );
}
