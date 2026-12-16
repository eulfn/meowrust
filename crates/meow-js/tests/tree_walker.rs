//! `document.createTreeWalker`: the subtree walk a sanitizer or template helper runs (the
//! DOMPurify-style loop), which threw as "not a function" before.

use std::time::Duration;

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

fn text(doc: &BaseDocument, id: &str) -> String {
    let n = doc.get_element_by_id(id).expect("element");
    doc.get_node(n).unwrap().text_content()
}

/// What a walker visits: `tag#id` for an element, `T:`/`C:` plus the data for a text node or comment.
const DESCRIBE: &str = r#"
  function describe(node) {
    if (node.nodeType === 1) return node.tagName.toLowerCase() + (node.id ? '#' + node.id : '');
    if (node.nodeType === 3) return 'T:' + node.data;
    return 'C:' + node.data;
  }
"#;

/// `whatToShow` keeps the comment out but both an element and its text node in, in document order, and
/// a `<script>` element is walked over like any other element.
#[test]
fn a_walk_with_show_element_and_text_visits_the_accepted_nodes_in_document_order() {
    let (doc, errs) = run(&format!(
        r#"<div id=root><p id=p1>one</p><script type="text/x-unknown"></script><!--note--><p id=p2>two</p></div>
        <p id=log></p>
        <script>{DESCRIBE}
          var seen = [];
          var w = document.createTreeWalker(
            document.getElementById('root'),
            NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT,
          );
          while (w.nextNode()) seen.push(describe(w.currentNode));
          document.getElementById('log').textContent = seen.join('|');
        </script>"#
    ));
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "log"), "p#p1|T:one|script|p#p2|T:two");
}

/// A rejected element takes its subtree with it, and a skipped one is descended into and still not
/// reported — the two answers a sanitizer's filter gives.
#[test]
fn a_rejected_element_skips_its_subtree_while_a_skipped_one_is_descended_into() {
    let (doc, errs) = run(
        r#"<div id=root><div id=keep><i id=ki>x</i></div><div id=skip><i id=si>x</i></div><div id=reject><i id=ri>x</i></div></div>
        <p id=log></p>
        <script>
          var w = document.createTreeWalker(document.getElementById('root'), NodeFilter.SHOW_ELEMENT, function (node) {
            if (node.id === 'reject') return NodeFilter.FILTER_REJECT;
            if (node.id === 'skip') return NodeFilter.FILTER_SKIP;
            return NodeFilter.FILTER_ACCEPT;
          });
          var seen = [];
          while (w.nextNode()) seen.push(w.currentNode.id);
          document.getElementById('log').textContent = seen.join('|');
        </script>"#,
    );
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "log"), "keep|ki|si");
}

/// A filter that is an object with `acceptNode` answers the same as the function form.
#[test]
fn an_object_filter_with_accept_node_is_asked() {
    let (doc, errs) = run(r#"<div id=root><p id=a>1</p><p id=b>2</p></div>
        <p id=log></p>
        <script>
          var asked = 0;
          var w = document.createTreeWalker(document.getElementById('root'), NodeFilter.SHOW_ELEMENT, {
            acceptNode: function (node) {
              asked++;
              return node.id === 'a' ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
            },
          });
          var seen = [];
          while (w.nextNode()) seen.push(w.currentNode.id);
          document.getElementById('log').textContent = seen.join('|') + ':' + asked;
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "log"), "a:2");
}

/// `previousNode` walks back the same path and stops at the root, and `parentNode` climbs from a
/// visited node to an accepted ancestor.
#[test]
fn previous_node_walks_back_the_same_path_and_parent_node_climbs() {
    let (doc, errs) = run(&format!(
        r#"<div id=root><p id=p1>one</p><p id=p2>two</p></div>
        <p id=log></p>
        <script>{DESCRIBE}
          var w = document.createTreeWalker(
            document.getElementById('root'),
            NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT,
          );
          var forward = [];
          while (w.nextNode()) forward.push(describe(w.currentNode));
          var back = [];
          while (w.previousNode()) back.push(describe(w.currentNode));
          var up = w.parentNode();
          document.getElementById('log').textContent =
            forward.join('|') + '/' + back.join('|') + '/' +
            (back.join('|') === forward.slice(0, -1).reverse().join('|')) + '/' +
            (up === document.getElementById('root'));
        </script>"#
    ));
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(
        text(&doc, "log"),
        "p#p1|T:one|p#p2|T:two/p#p2|T:one|p#p1/true/true"
    );
}

/// What a heavy page may cost in wall time under the test seams: the shipped budgets are proven in
/// `budgets.rs`, and a loaded laptop loses a two-second bet to the clock. This test's walk spends one
/// budget charge per `nextNode`, so a real budget would cut the page long before the walk's end and
/// the failure would name the budget instead of the walk.
const PROBE_BUDGET: Duration = Duration::from_secs(60);

/// A chain as deep as the engine allows walks to its end: the walk is iterative, so depth costs heap,
/// not stack — a recursive walker dies long before this depth. The tree is built by the parser because
/// the tree cap (8 195 levels, which a page may not raise) is the ceiling, and building that deep from
/// a script spends the script budget first.
#[test]
fn a_chain_as_deep_as_the_cap_allows_walks_to_its_end_without_overflowing_the_stack() {
    const LEVELS: usize = 8000;
    let chain = "<div>".repeat(LEVELS) + "<span id=last>x</span>" + &"</div>".repeat(LEVELS);
    let (doc, errs) = meow_js::with_page_budget(PROBE_BUDGET, || {
        meow_js::with_script_budget(PROBE_BUDGET, || {
            run(&format!(
                r#"{chain}<p id=log></p>
        <script>
          var w = document.createTreeWalker(document.body.firstChild, NodeFilter.SHOW_ELEMENT);
          var n = 0;
          while (w.nextNode()) n++;
          document.getElementById('log').textContent = n + ':' + w.currentNode.id;
        </script>"#
            ))
        })
    });
    assert!(errs.is_empty(), "{errs:?}");
    // The outer div is the root and never visited; below it sit 7 999 divs and the span.
    assert_eq!(text(&doc, "log"), "8000:last");
}

/// The two ways a page gets it wrong throw where a browser throws, rather than walking a tree it cannot
/// mean: a root that is not a node, and a filter that is neither a function nor an `acceptNode` object.
#[test]
fn a_bad_root_or_filter_throws_at_creation() {
    let (doc, errs) = run(r#"<div id=root><p>x</p></div><p id=log></p>
        <script>
          var said = [];
          try { document.createTreeWalker(document, NodeFilter.SHOW_ALL); } catch (e) { said.push(e.name); }
          try { document.createTreeWalker(document.getElementById('root'), NodeFilter.SHOW_ALL, {}); } catch (e) { said.push(e.name); }
          document.getElementById('log').textContent = said.join('|');
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "log"), "TypeError|TypeError");
}

/// A page cannot walk forever: only the nodes below the root are visited, and the root itself is
/// never handed back as a child of itself.
#[test]
fn the_walk_stops_at_the_end_of_the_root_subtree() {
    let (doc, errs) = run(r#"<div id=root><p id=in>x</p></div><p id=out>y</p>
        <p id=log></p>
        <script>
          var w = document.createTreeWalker(document.getElementById('root'), NodeFilter.SHOW_ELEMENT);
          var n = 0;
          while (w.nextNode()) n++;
          document.getElementById('log').textContent =
            n + ':' + w.currentNode.id + ':' + (w.parentNode() === document.getElementById('root'));
        </script>"#);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(text(&doc, "log"), "1:in:true");
}
