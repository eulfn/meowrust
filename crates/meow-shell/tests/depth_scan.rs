//! B3 and N2 of the batch 4 security review: the depth scan is the guard that keeps a deeply nested page
//! from aborting the window thread, so it must be an upper bound on the tree the parser builds — and it
//! must cost linear time, because it runs on every page, error bodies included, before the parse starts.
//!
//! Copied from the review's probe P1 (`s10_the_depth_scan_is_an_upper_bound_on_the_tree`,
//! `n2_the_depth_scan_is_linear_in_page_size`) and kept as the regression test.

use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

const STACK: usize = 256 << 20;

/// Depth of the deepest <div> the parser actually builds (parse only; no style/layout).
fn tree_depth(html: String) -> usize {
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let doc = meow_shell::build_document(&html, "http://127.0.0.1/deep", None);
            let ids = doc.query_selector_all("div").unwrap();
            let mut depth = 0;
            let mut at = ids.last().copied();
            while let Some(node) = at.and_then(|id| doc.get_node(id)) {
                depth += 1;
                at = node.parent;
            }
            let _ = tx.send(depth);
        })
        .unwrap();
    rx.recv_timeout(Duration::from_secs(300)).unwrap()
}

/// The document node, `html` and `body` the parser puts above every tree it builds: `nesting_depth` counts
/// only the elements the markup opens, so `tree_depth` is always these three levels deeper (3000 `<div/>`
/// build 3003 levels).
const IMPLIED: usize = 3;

#[test]
fn the_depth_scan_is_an_upper_bound_on_the_built_tree() {
    let mut bad = Vec::new();
    for (name, unit) in [
        ("self-closing div", "<div/>"),
        ("unmatched end tag", "<div></i>"),
        ("empty end tag", "<div></>"),
        ("end tag inside xmp", "<div><xmp></div></xmp>"),
    ] {
        let html = unit.repeat(3_000);
        let scanned = meow_shell::depth::nesting_depth(&html);
        let built = tree_depth(html);
        println!("{name}: scan {scanned}, built {built}");
        if scanned + IMPLIED < built {
            bad.push(format!(
                "{name}: scan {scanned} (+{IMPLIED} implied) < built {built}"
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_scan_grows_with_the_formatting_reinvention() {
    // The parser's adoption agency reinvents a formatting element closed from underneath, so this nests
    // in the built tree without nesting in the markup's own stack: 10 repeats built 13 levels while the
    // scan said 2 before D68, and 20 000 repeats would build a tree the window's stack cannot take.
    for reps in [10usize, 100, 1_000] {
        let html = "<b><div></b>".repeat(reps);
        let scanned = meow_shell::depth::nesting_depth(&html);
        let built = tree_depth(html);
        println!("reinvention x{reps}: scan {scanned}, built {built}");
        assert!(
            scanned + IMPLIED >= built,
            "reinvention x{reps}: scan {scanned} (+{IMPLIED} implied) < built {built}"
        );
        assert!(
            scanned >= reps,
            "the scan grows a level per repetition: {scanned} for {reps}"
        );
    }
}

#[test]
fn the_depth_scan_is_linear_in_the_page_size() {
    for reps in [10_000usize, 20_000, 40_000] {
        let html = "<title></title>".repeat(reps);
        let t = Instant::now();
        let _ = meow_shell::depth::nesting_depth(&html);
        println!(
            "{:>5} KB of <title></title>: {:?}",
            html.len() / 1024,
            t.elapsed()
        );
    }
    let html = "<title></title>".repeat(70_000); // about 1 MiB
    let t = Instant::now();
    let _ = meow_shell::depth::nesting_depth(&html);
    let took = t.elapsed();
    println!("1 MiB: {took:?}");
    assert!(
        took < Duration::from_secs(1),
        "1 MiB page scanned in {took:?}"
    );
}
