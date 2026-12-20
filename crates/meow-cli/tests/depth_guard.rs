//! 48459dc's CHECK: `nests_too_deep` must never be below the tree html5ever builds.
//!
//! The guard counts levels before the parse; html5ever's tree is the truth. For each
//! `close_implied` shape, at repetition counts around the cap, a page whose parser tree is past
//! [`MAX_DEPTH`] — counting the document node, `html` and `body` the parser puts above the
//! markup, [`IMPLIED`] levels as `crates/meow-shell/tests/depth_scan.rs` counts them — must be
//! refused by `nests_too_deep`: the guard may over-count, never under-count. A page the parser
//! keeps shallow (a repeated `<html>`/`<body>`, a stray cell, a nested `<select>`, an
//! option/optgroup chain) must not be refused.

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{NodeData, RcDom};
use meow_cli::{MAX_DEPTH, nests_too_deep};

/// The document node, `html` and `body` the parser puts above every tree it builds.
const IMPLIED: usize = 3;

/// The deepest element html5ever builds for `html`, the document node at 1 (`html` is 2, `body` 3),
/// the measure `crates/meow-shell/tests/depth_scan.rs` compares its scan against. A template's
/// contents are not in `children` — RcDom keeps them in `template_contents` — and they are the
/// parser's stack too, so they are walked at the template's depth.
fn built_depth(html: &str) -> usize {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html.to_string());
    let mut deepest = 0;
    let mut stack = vec![(dom.document.clone(), 1usize)];
    while let Some((node, depth)) = stack.pop() {
        if matches!(&node.data, NodeData::Element { .. }) {
            deepest = deepest.max(depth);
        }
        stack.extend(
            node.children
                .borrow()
                .iter()
                .map(|child| (child.clone(), depth + 1)),
        );
        if let NodeData::Element {
            template_contents, ..
        } = &node.data
            && let Some(contents) = template_contents.borrow().as_ref()
        {
            // The contents node is a bare `Document`, not an element; its children nest one level
            // inside the template.
            stack.push((contents.clone(), depth));
        }
    }
    deepest
}

/// A shape built by repeating `reps` copies of its markup.
type Shape = (&'static str, fn(usize) -> String);

#[test]
fn the_guard_is_never_below_the_tree_html5ever_builds() {
    let shapes: [Shape; 23] = [
        ("nested span", |n| "<span>".repeat(n)),
        ("nested div", |n| "<div>".repeat(n)),
        ("closed divs", |n| "<div></div>".repeat(n)),
        ("void inside div", |n| {
            format!("<div>{}x</div>", "<br><img src=x>".repeat(n))
        }),
        ("stray end tags", |n| "</div>".repeat(n)),
        ("p then b", |n| "<p><b>".repeat(n)),
        ("select option", |n| {
            format!("<select>{}", "<option>x".repeat(n))
        }),
        ("ul li", |n| format!("<ul>{}", "<li>x".repeat(n))),
        ("ul li p", |n| format!("<ul>{}", "<li><p>x".repeat(n))),
        ("dl dt dd", |n| format!("<dl>{}", "<dt>x<dd>y".repeat(n))),
        ("table tr td", |n| {
            format!("<table><tr>{}", "<td>x".repeat(n))
        }),
        ("table rows", |n| {
            format!("<table>{}", "<tr><td>x".repeat(n))
        }),
        ("table cell svg cell", |n| {
            format!("<table><td><svg>{}", "<td>".repeat(n))
        }),
        ("select input optgroup", |n| {
            format!("<select><input>{}", "<optgroup>".repeat(n))
        }),
        ("select template select", |n| "<select><template>".repeat(n)),
        ("select template optgroup", |n| {
            format!("<select><template>{}", "<optgroup>".repeat(n))
        }),
        ("html", |n| "<html>".repeat(n)),
        ("body", |n| "<body>".repeat(n)),
        ("stray td", |n| "<td>".repeat(n)),
        ("stray th", |n| "<th>".repeat(n)),
        ("nested select", |n| "<select>".repeat(n)),
        ("nested select optgroup", |n| {
            format!("<select><select>{}", "<optgroup>".repeat(n))
        }),
        ("optgroup chain", |n| {
            format!("<select><optgroup><option><p>{}", "<optgroup>".repeat(n))
        }),
    ];
    for (name, shape) in shapes {
        for reps in [MAX_DEPTH - 1, MAX_DEPTH, MAX_DEPTH + 1] {
            let html = shape(reps);
            let built = built_depth(&html);
            let refused = nests_too_deep(&html);
            println!("{name} x{reps}: parser depth {built}, refused {refused}");
            assert!(
                !(built > MAX_DEPTH + IMPLIED && !refused),
                "{name} x{reps}: the parser builds depth {built} > {MAX_DEPTH}+{IMPLIED}, \
                 but nests_too_deep does not refuse"
            );
        }
    }
}

#[test]
fn shapes_the_parser_keeps_shallow_are_not_refused() {
    let cases = [
        ("repeated html", "<html>".repeat(9_000)),
        ("repeated body", "<body>".repeat(9_000)),
        ("stray td", "<td>".repeat(9_000)),
        ("stray th", "<th>".repeat(9_000)),
        (
            "template cells",
            format!("<template><tr>{}", "<td>x".repeat(9_000)),
        ),
        ("nested select", "<select>".repeat(9_000)),
        (
            "option chain",
            format!("<select><option>{}", "<p><option>".repeat(9_000)),
        ),
        (
            "optgroup chain",
            format!("<select><optgroup>{}", "<p><option>".repeat(9_000)),
        ),
    ];
    for (name, html) in cases {
        let built = built_depth(&html);
        println!("{name}: parser depth {built}");
        assert!(
            built <= MAX_DEPTH + IMPLIED,
            "{name}: the parser depth {built} is not shallow"
        );
        assert!(!nests_too_deep(&html), "{name} refused");
    }
}

/// A cell inside a template is not stray — the in-template insertion mode inserts it, and the next
/// `<template>` nests inside that cell — so the shape nests two levels per repetition. The guard
/// used to exempt every cell outside a table and counted one level per repetition.
#[test]
fn a_cell_inside_a_template_opens_a_level() {
    let html = "<template><td>".repeat(MAX_DEPTH / 2 + 10);
    assert!(
        nests_too_deep(&html),
        "a template cell nests two levels per repetition, the guard counted one"
    );
}

/// `</body>` and `</html>` never pop the parser's stack — it only switches the insertion mode and
/// goes on in body — so a div after one nests inside the previous one. The guard closed what it
/// held open for them (the body, or the html and body), which put it below the parser by that much:
/// at the cap's edge it admitted a page whose tree is past [`MAX_DEPTH`].
#[test]
fn an_ignored_body_or_html_end_tag_does_not_close_the_nest() {
    for (name, html) in [
        (
            "body",
            format!("<body>{}", "<div></body>".repeat(MAX_DEPTH + 1)),
        ),
        (
            "html",
            format!("<html><body>{}", "<div></html>".repeat(MAX_DEPTH + 1)),
        ),
    ] {
        let built = built_depth(&html);
        assert!(
            built > MAX_DEPTH + IMPLIED,
            "{name}: the parser depth {built} is not past the cap"
        );
        assert!(
            nests_too_deep(&html),
            "{name}: the parser nests {built} levels but the guard does not refuse"
        );
    }
}

/// The comparison above is only honest if the measured depth sees a template's contents: RcDom
/// keeps them in `template_contents`, not `children`, and they are the parser's stack too.
#[test]
fn built_depth_counts_a_templates_contents() {
    assert_eq!(built_depth(&"<template><td>".repeat(10)), IMPLIED + 20);
}
