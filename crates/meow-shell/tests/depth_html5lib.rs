//! R3 of the batch 5 security review: `nesting_depth + 3 >= the depth of the tree the parser builds`, over
//! every html5lib tree-construction case. One pattern at a time (a `<div/>`, a `<td>`) was how the depth
//! guard was bypassed twice; this asserts the whole class at once.
//!
//! Each `#data` section is scanned and parsed as a document, which is what the shell does with a page. A
//! `#document-fragment` case is treated the same way, because the guard never sees a fragment context: it
//! scans the bytes and nothing else. The three levels are the document node, `html` and `body`, which the
//! parser puts above every tree and the markup never mentions.
//!
//! Skips with a printed line when the gitignored WPT clone is absent (`MEOW_HTML5LIB_DIR` overrides the
//! path), as the conformance suite does; D87.
use std::thread;

use blitz_dom::NodeId;

/// The window's worker stack (`main.rs`), so a case that nests deeply is parsed on the stack a page gets.
const STACK: usize = 256 << 20;
/// Depth of the document node, `html` and `body` above the markup the scan counts.
const IMPLIED: usize = 3;

/// The deepest *nesting* level in the tree the parser builds for `html`: the deepest element that has an
/// element inside it, counted with the [IMPLIED] levels above the markup (`html` is at 2: the document node
/// is 1). Text nodes are not elements and the scan never counts them; a void element (`<br>`, `<meta>`) is
/// a leaf that cannot nest anything, so its own level is not a nesting level either.
fn built_depth(html: &str) -> usize {
    let doc = meow_shell::build_document(html, "http://127.0.0.1/deep", None);
    let roots = doc.query_selector_all("html").expect("a selector");
    let mut stack: Vec<(NodeId, usize)> = roots.iter().map(|id| (*id, 2)).collect();
    let mut deepest = 0;
    while let Some((id, depth)) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        if node.element_data().is_some() {
            let nests = node.children.iter().any(|child| {
                doc.get_node(*child)
                    .is_some_and(|child| child.element_data().is_some())
            });
            if nests {
                deepest = deepest.max(depth);
            }
        }
        stack.extend(node.children.iter().map(|child| (*child, depth + 1)));
    }
    deepest
}

#[test]
fn the_depth_scan_is_an_upper_bound_on_every_html5lib_case() {
    let cases = match meow_conformance::cases() {
        Ok(cases) => cases,
        Err(error) => {
            println!("SKIP depth_html5lib: {error}");
            return;
        }
    };
    println!("{} html5lib cases", cases.len());

    // Four threads, each with the window's stack: the property is one comparison per case and the parses
    // are the cost, so this is what keeps the suite's share of the gate down to seconds.
    let per_thread = cases.len().div_ceil(4);
    let mut workers = Vec::new();
    for chunk in cases
        .chunks(per_thread.max(1))
        .map(<[meow_conformance::Case]>::to_vec)
    {
        workers.push(
            thread::Builder::new()
                .stack_size(STACK)
                .spawn(move || {
                    let mut bad = Vec::new();
                    for case in &chunk {
                        let scanned = meow_shell::depth::nesting_depth(&case.data);
                        let built = built_depth(&case.data);
                        if scanned + IMPLIED < built {
                            let input: String = case.data.chars().take(120).collect();
                            bad.push(format!(
                                "{}: scan {scanned} (+{IMPLIED}) < built {built}: {input:?}",
                                case.id
                            ));
                        }
                    }
                    bad
                })
                .expect("spawn a parse thread"),
        );
    }
    let total = cases.len();
    let bad: Vec<String> = workers
        .into_iter()
        .flat_map(|worker| worker.join().expect("a parse thread finished"))
        .collect();
    assert!(
        bad.is_empty(),
        "{} of {total} under-count: {bad:#?}",
        bad.len()
    );
}
