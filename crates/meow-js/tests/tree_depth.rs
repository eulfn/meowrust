//! P2-1: the depth limit holds inside the DOM natives, so no script ever makes a tree that style, layout or
//! the tree's own recursive drop could overflow on. Iterative walks here, so these tests cannot overflow.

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

fn deepest(doc: &BaseDocument) -> usize {
    let mut best = 0;
    let mut stack = vec![(doc.root_node().id, 1usize)];
    while let Some((id, depth)) = stack.pop() {
        best = best.max(depth);
        if let Some(node) = doc.get_node(id) {
            stack.extend(node.children.iter().map(|child| (*child, depth + 1)));
        }
    }
    best
}

#[test]
fn appending_top_down_stops_at_the_limit() {
    let (doc, errs) = run("<body><script>\
        var e = document.body;\
        for (var i = 0; i < 9000; i++) { var d = document.createElement('div'); e.appendChild(d); e = d; }\
        </script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(deepest(&doc) <= meow_js::MAX_TREE_DEPTH, "{}", deepest(&doc));
}

#[test]
fn joining_two_detached_chains_is_refused_where_the_depth_adds_up() {
    let (doc, errs) = run("<body><script>\
        function chain(n) {\
          var top = document.createElement('i'), bottom = top;\
          for (var k = 1; k < n; k++) { var p = document.createElement('i'); p.appendChild(top); top = p; }\
          return [top, bottom];\
        }\
        var a = chain(5000), b = chain(5000);\
        a[1].appendChild(b[0]);\
        </script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(deepest(&doc) <= meow_js::MAX_TREE_DEPTH);
}

#[test]
fn inner_html_that_makes_the_tree_too_deep_is_dropped_and_throws() {
    let (doc, errs) = run("<body><script>\
        var s = '<q>'.repeat(5000);\
        document.body.innerHTML = s;\
        var e = document.body;\
        while (e.firstChild && e.firstChild.nodeType === 1) e = e.firstChild;\
        e.innerHTML = s;\
        </script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(deepest(&doc) <= meow_js::MAX_TREE_DEPTH, "{}", deepest(&doc));
}
