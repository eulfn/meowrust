//! P2-1: the depth limit holds inside the DOM natives, so no script ever makes a tree that style, layout or
//! the tree's own recursive drop could overflow on. Iterative walks here, so these tests cannot overflow.

use std::time::Duration;

use blitz_dom::{BaseDocument, DocumentConfig, LocalName};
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

/// Whether the script reached the line that sets `data-marker`, so an earlier refusal is not mistaken
/// for the one under test.
fn has_marker(doc: &BaseDocument) -> bool {
    let mut stack = vec![doc.root_node().id];
    while let Some(id) = stack.pop() {
        if let Some(node) = doc.get_node(id) {
            if node.attr(LocalName::from("data-marker")) == Some("joined") {
                return true;
            }
            stack.extend(node.children.iter().copied());
        }
    }
    false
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

/// The join test parses three 4000-node chains inside one script before the append it measures; a
/// loaded gate can cut that setup at the 2 s script budget, the deep-DOM probe flake this file already
/// fixed once. The seams give the build 60 s, as `script_fetch` and `dom_members` do for their heavy
/// pages; the depth cap and the refusal under test are unchanged.
const BUILD_BUDGET: Duration = Duration::from_secs(60);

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
    // Each chain is built by the native innerHTML parse, not 4000 JS appends: the point here is the
    // appendChild join, not how fast this machine runs a debug-build JS loop. One chain is 4001 levels
    // (the div plus 4000 <i>), so the setHtml precheck allows all three (1 + 2*4000 + 2 < 8195). Joining
    // a and b reaches about 8002, allowed; appending c at the bottom of that reaches about 12003 and is
    // the refusal under test — the marker proves the first two appends ran and the error is this one.
    let (doc, errs) = meow_js::with_page_budget(BUILD_BUDGET, || {
        meow_js::with_script_budget(BUILD_BUDGET, || {
            run("<body><script>\
        var a = document.createElement('div'), b = document.createElement('div'), c = document.createElement('div');\
        a.innerHTML = '<i>'.repeat(4000);\
        b.innerHTML = '<i>'.repeat(4000);\
        c.innerHTML = '<i>'.repeat(4000);\
        var e = a; while (e.firstChild) e = e.firstChild;\
        e.appendChild(b);\
        while (e.firstChild) e = e.firstChild;\
        document.body.setAttribute('data-marker', 'joined');\
        e.appendChild(c);\
        </script>")
        })
    });
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    assert!(
        has_marker(&doc),
        "the script did not reach the refused append"
    );
    // The chains stay detached, so the document itself stays shallow; the marker above proves the join
    // ran and the single error is the refused append, and this holds the document to the limit.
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
