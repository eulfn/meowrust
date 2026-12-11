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

// Every append walks the parent's ancestors (the cycle check), so a one-by-one 9000-deep build costs ~40M steps
// and can pass the script's time budget in a debug build. The tests build in pieces of 250 instead: the same
// depth, a few million steps.
const PIECES: &str = "function piece(n) {\
      var top = document.createElement('i'), e = top;\
      for (var k = 1; k < n; k++) { var d = document.createElement('i'); e.appendChild(d); e = d; }\
      return [top, e];\
    }\
    function chain(n) {\
      var r = piece(250), top = r[0], bot = r[1];\
      for (var k = 250; k < n; k += 250) { var s = piece(250); bot.appendChild(s[0]); bot = s[1]; }\
      return [top, bot];\
    }";

#[test]
fn appending_top_down_stops_at_the_limit() {
    let (doc, errs) = run(&format!(
        "<body><script>{PIECES}\
        var e = document.body;\
        for (var i = 0; i < 40; i++) {{ var s = piece(250); e.appendChild(s[0]); e = s[1]; }}\
        </script>"
    ));
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(
        deepest(&doc) <= meow_js::MAX_TREE_DEPTH,
        "{}",
        deepest(&doc)
    );
    assert!(
        deepest(&doc) > 7000,
        "the build never got deep: {}",
        deepest(&doc)
    );
}

#[test]
fn joining_two_detached_chains_is_refused_where_the_depth_adds_up() {
    // Build each 5000-deep chain with the native innerHTML parse, not 5000 JS appends: the point here
    // is the appendChild join below, not how fast this machine runs a debug-build JS loop. Two chains
    // of 5000 are allowed on their own; joining them reaches 10000, past MAX_TREE_DEPTH.
    let (doc, errs) = run("<body><script>\
        var a = document.createElement('div'), b = document.createElement('div');\
        a.innerHTML = '<i>'.repeat(5000);\
        b.innerHTML = '<i>'.repeat(5000);\
        var e = a; while (e.firstChild) e = e.firstChild;\
        e.appendChild(b);\
        </script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(deepest(&doc) <= meow_js::MAX_TREE_DEPTH);
}

#[test]
fn inner_html_that_could_make_the_tree_too_deep_is_refused_before_the_parse() {
    let (doc, errs) = run("<body><script>\
        var s = '<q>'.repeat(5000);\
        document.body.innerHTML = '<q>'.repeat(2000);\
        var e = document.body;\
        while (e.firstChild && e.firstChild.nodeType === 1) e = e.firstChild;\
        e.innerHTML = s;\
        </script>");
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(
        deepest(&doc) <= meow_js::MAX_TREE_DEPTH,
        "{}",
        deepest(&doc)
    );
}

#[test]
fn implied_levels_are_bounded_so_inner_html_cannot_overshoot_the_limit() {
    // P2-1: `<table><td>` is two opening tags but four levels in Blitz's parse. Counting 1.5 levels
    // per tag let a parent a few thousand deep plus a full 16 KiB string build past MAX_TREE_DEPTH.
    let markup = "<table><td>".repeat(1489); // 2 978 tags, ~5 956 built levels, under 16 KiB
    let (doc, errs) = run(&format!(
        "<body><script>{PIECES}\
        var e = document.body;\
        for (var i = 0; i < 14; i++) {{ var s = piece(250); e.appendChild(s[0]); e = s[1]; }}\
        e.innerHTML = '{markup}';\
        </script>"
    ));
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(
        deepest(&doc) <= meow_js::MAX_TREE_DEPTH,
        "the tree is {} levels deep",
        deepest(&doc)
    );
}
