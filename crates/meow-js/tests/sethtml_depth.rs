//! P2-1 residue (c9941cf review, after-promotion 1): `setHtml`'s precheck must bound the depth the
//! parse can really make. `<table><td>` is 2 tags but 4 levels (the parser adds tbody and tr), so 1.5
//! levels per tag let one `innerHTML` pass the cap. Iterative walks, so these tests cannot overflow.

use blitz_dom::{BaseDocument, DocumentConfig, LocalName, NodeId};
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

/// `e` ends as the deepest of 3000 nested `<q>` (level 3003, the document being 1), with one old child.
const BASE: &str = "var e = document.body;\
    e.innerHTML = '<q>'.repeat(3000);\
    while (e.firstChild && e.firstChild.nodeType === 1) e = e.firstChild;\
    e.innerHTML = '<b id=\"keep\">old</b>';";

#[test]
fn a_fragment_deeper_than_its_tags_times_one_and_a_half_is_refused_and_the_old_children_stay() {
    // 1400 x `<table><td>`: 2800 tags (15.4 KB), so 1.5 x 2800 = 4200 let it in at level 3003, but
    // it is 5600 levels deep, 8603 in all.
    let (doc, errs) = run(&format!(
        "<body><script>{BASE}\
        try {{ e.innerHTML = '<table><td>'.repeat(1400); }}\
        finally {{ if (!document.getElementById('keep')) \
        throw new Error('the old children were lost'); }}\
        </script>"
    ));
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    let depth = deepest(&doc);
    assert!(depth <= meow_js::MAX_TREE_DEPTH, "{depth}");
}

#[test]
fn a_fragment_right_under_the_cap_still_inserts() {
    // 1297 pairs are 5188 levels: the deepest `<td>` is at 3003 + 5188 = 8191, under the cap 8195.
    let (doc, errs) = run(&format!(
        "<body><script>{BASE}e.innerHTML = '<table><td>'.repeat(1297);</script>"
    ));
    assert!(errs.is_empty(), "{errs:?}");
    let depth = deepest(&doc);
    assert!(depth > 8100, "the fragment was not inserted: {depth}");
    assert!(depth <= meow_js::MAX_TREE_DEPTH, "{depth}");
}

/// The node an attribute names, so a test can look at what the guard left behind.
fn tagged(doc: &BaseDocument, attr: &str, value: &str) -> Option<NodeId> {
    let mut stack = vec![doc.root_node().id];
    while let Some(id) = stack.pop() {
        if let Some(node) = doc.get_node(id) {
            if node.attr(LocalName::from(attr)) == Some(value) {
                return Some(id);
            }
            stack.extend(node.children.iter().copied());
        }
    }
    None
}

#[test]
fn a_parse_that_builds_past_the_measured_limit_is_removed_and_refused() {
    // P2-1 residue: the precheck is an estimate, so setHtml also measures the tree the parse really
    // built and refuses that. No markup found passes the two-levels-a-tag precheck and builds deeper
    // (probed: `<table><td>` pairs build four levels between them, formatting reconstruction about one
    // a tag), so the guard is proved by lowering its ceiling through the test seam; the precheck still
    // uses MAX_TREE_DEPTH and lets this tiny string through. The div sits at level 4, and
    // `<table><td>` builds four levels under it.
    let (doc, errs) = meow_js::with_measured_depth_limit(4, || {
        run("<body><script>\
            var d = document.createElement('div');\
            d.setAttribute('data-probe', 'div');\
            document.body.appendChild(d);\
            d.innerHTML = '<table><td>x';\
            </script>")
    });
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("nest too deeply"), "{errs:?}");
    let probe = tagged(&doc, "data-probe", "div").expect("the probe div");
    let children = doc.get_node(probe).expect("the probe div").children.clone();
    assert!(
        children.is_empty(),
        "the inserted children were removed: {children:?}"
    );
    // The guard removed the div's four-level parse (the deepest node left is the script's own text at
    // 5, the document being 1); without it the tree would be 8 deep.
    assert!(
        deepest(&doc) < 8,
        "the parse's levels are still there: {}",
        deepest(&doc)
    );
}
