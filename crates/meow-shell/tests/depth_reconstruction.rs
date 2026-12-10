//! The depth guard measures the tree the parser built instead of predicting it from the markup (T2), and
//! the scan that survives as an early exit stays linear on the end tags it ignores (T1).
//!
//! Copied from the batch 6 review's probes P9 (`end_tags_ignored_behind_a_table_are_linear`,
//! `reconstructed_formatting_elements_cannot_pass_the_cap`, `reconstruction_is_refused_not_aborted_end_to_end`)
//! and kept as the regression tests for them.

use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use meow_shell::depth::{IMPLIED, MAX_DEPTH, MAX_NODES, measure, scan};

const STACK: usize = 256 << 20;

/// `phases` × (`<div>` + `per` distinct `<b id>` + `</div>`). `</div>` pops the `<b>`s but leaves them in
/// the parser's list of active formatting elements, so each later `<b>` start tag reopens all of them
/// first: O(phases × per²) elements from O(phases × per) bytes (T2).
fn reconstruction(per: usize, phases: usize) -> String {
    let mut html = String::new();
    let mut id = 0;
    for _ in 0..phases {
        html.push_str("<div>");
        for _ in 0..per {
            html.push_str(&format!("<b id=b{id}>"));
            id += 1;
        }
        html.push_str("</div>");
    }
    html
}

/// The deepest element in the tree the shell builds for `html` (parse only, no style or layout).
fn built_depth(html: String) -> usize {
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let doc = meow_shell::build_document(&html, "http://127.0.0.1/deep", None);
            let mut deepest = 0;
            for id in doc.query_selector_all("b, div, p").unwrap() {
                let mut depth = 0;
                let mut at = doc.get_node(id).and_then(|n| n.parent);
                while let Some(parent) = at {
                    depth += 1;
                    at = doc.get_node(parent).and_then(|n| n.parent);
                }
                deepest = deepest.max(depth);
            }
            let _ = tx.send(deepest);
        })
        .unwrap();
    rx.recv_timeout(Duration::from_secs(600)).unwrap()
}

/// 8 102 levels, under the cap, so the early return never fires; every `</kbd>` is ignored by the parser
/// (an open table stands between it and its element) and used to be walked by the scan (T1).
#[test]
fn end_tags_ignored_behind_a_table_are_linear() {
    let html = format!(
        "<kbd><table>{}{}",
        "<div>".repeat(8_100),
        "</kbd>".repeat((1 << 20) / 6)
    );
    let t = Instant::now();
    let _ = scan(&html);
    let took = t.elapsed();
    println!("1 MiB of end tags ignored behind a table: {took:?}");
    assert!(took < Duration::from_secs(1), "scan took {took:?}");
}

/// The markup bound sees the reconstruction before the parser allocates: `nodes` counts one element per
/// start tag plus one per element a formatting tag would reopen, so a few phases of `<b>` past the cap are
/// refused without parsing them (T2's memory case).
#[test]
fn the_markup_bound_counts_reconstruction_pressure() {
    let html = reconstruction(2_000, 3);
    let counted = scan(&html);
    assert!(
        counted.nodes > MAX_NODES,
        "scan bound {} for {} bytes of reconstruction",
        counted.nodes,
        html.len()
    );
    // The same 6 000 `<b>` tags, each closed, are not a reconstruction and stay far under the bound.
    let mut closed = String::from("<div>");
    for id in 0..2_000 {
        closed.push_str(&format!("<b id=c{id}></b>"));
    }
    closed.push_str("</div>");
    assert!(scan(&closed).nodes < 10_000, "{}", scan(&closed).nodes);
}

/// The walk is the guard: a tree past the cap is measured as past it, iteratively, however it got there.
#[test]
fn the_walk_measures_a_tree_the_markup_understates() {
    // 10 000 levels built straight from 10 000 nested divs, so the scan would also see it — what this pins
    // is `measure` itself: iterative, and reporting the real depth before any style or layout.
    let html = "<div>".repeat(10_000);
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let doc = HtmlDocument::from_html(
                &html,
                DocumentConfig {
                    html_parser_provider: Some(std::sync::Arc::new(blitz_html::HtmlProvider)),
                    ..DocumentConfig::default()
                },
            )
            .into_inner();
            let _ = tx.send(measure(&doc));
        })
        .unwrap();
    let built = rx.recv_timeout(Duration::from_secs(600)).unwrap();
    assert!(
        built.depth > MAX_DEPTH + IMPLIED,
        "measured {} levels",
        built.depth
    );
}

/// 3 × 3 000: the scan's own mark stays under its caps, the parser builds about 9 000 levels. The page must
/// be refused from the tree it built, and its refusal page is flat (T2; this is P9's parse-only probe).
#[test]
fn reconstructed_formatting_elements_cannot_pass_the_cap() {
    let built = built_depth(reconstruction(3_000, 3));
    assert!(
        built <= MAX_DEPTH + IMPLIED,
        "built {built} levels for a page the guard let through"
    );
}

#[test]
#[ignore = "end-to-end proof for T2: builds the page the old guard let through; run alone with --ignored"]
fn reconstruction_is_refused_not_aborted_end_to_end() {
    // 4 × 8 000: about 32 000 levels and 80 000 elements from 420 KB.
    let html = reconstruction(8_000, 4);
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let mut doc = meow_shell::build_document(&html, "http://127.0.0.1/deep", None);
            let mut viewport = doc.viewport().clone();
            viewport.window_size = (800, 600);
            doc.set_viewport(viewport);
            doc.resolve_at_time_origin();
            doc.resolve_at_frame_time();
            let title = doc
                .find_title_node()
                .map(|n| n.text_content())
                .unwrap_or_default();
            let _ = tx.send(title);
        })
        .unwrap();
    let title = rx.recv_timeout(Duration::from_secs(600)).unwrap();
    assert!(title.contains("nests too deeply"), "{title:?}");
}
