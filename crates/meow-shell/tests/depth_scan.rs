//! B3/N2 of the batch 4 security review and R2/R3 of batch 5: the depth scan is the guard that keeps a
//! deeply nested page from aborting the window thread, so it must be an upper bound on the tree the parser
//! builds — and it must cost linear time, because it runs on every page, error bodies included, before the
//! parse starts.
//!
//! Copied from the reviews' probes (P1 `s10_*`/`n2_*`, P7 `table_cells_are_counted` and
//! `unmatched_end_tags_are_linear`) and kept as regression tests.

use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

const STACK: usize = 256 << 20;

/// Depth of the deepest `sel` element the parser actually builds (parse only; no style/layout).
fn tree_depth(html: String, sel: &'static str) -> usize {
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let doc = meow_shell::build_document(&html, "http://127.0.0.1/deep", None);
            let ids = doc.query_selector_all(sel).unwrap();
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
        let built = tree_depth(html, "div");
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
    // scan said 2 before D76, and 20 000 repeats would build a tree the window's stack cannot take.
    for reps in [10usize, 100, 1_000] {
        let html = "<b><div></b>".repeat(reps);
        let scanned = meow_shell::depth::nesting_depth(&html);
        let built = tree_depth(html, "div");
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

/// Times a small and a large page of the same shape: five rounds alternate which size runs first, and
/// the median of the per-round ratios decides, so a stall that covers one phase of one round cannot
/// decide the result. Answers the fastest run of each size (for the hang backstop) and that median.
fn scan_ratio(small_html: &str, large_html: &str) -> (Duration, Duration, f64) {
    let time = |html: &str| {
        let t = Instant::now();
        let _ = meow_shell::depth::nesting_depth(html);
        t.elapsed()
    };
    let (mut small, mut large) = (Duration::MAX, Duration::MAX);
    let mut ratios = [0.0f64; 5];
    for (round, slot) in ratios.iter_mut().enumerate() {
        let (s, l) = if round % 2 == 0 {
            (time(small_html), time(large_html))
        } else {
            (time(large_html), time(small_html))
        };
        small = small.min(s);
        large = large.min(l);
        *slot = l.as_secs_f64() / s.as_secs_f64();
    }
    ratios.sort_by(f64::total_cmp);
    (small, large, ratios[2])
}

/// The scan runs on every page before the parse, so it must stay linear: 256 KiB and 1 MiB of the same
/// markup is about 4x of work when linear and 16x when quadratic. `scan_ratio` alternates the sizes over
/// five rounds and takes the median ratio, so a stall that covers one phase of a round cannot decide the
/// result. The 20 s ceiling is only a backstop so a hang fails.
#[test]
fn the_depth_scan_is_linear_in_the_page_size() {
    let small_html = "<title></title>".repeat(16_384); // 256 KiB
    let large_html = "<title></title>".repeat(65_536); // 1 MiB
    let (small, large, ratio) = scan_ratio(&small_html, &large_html);
    println!("256 KiB: {small:?}, 1 MiB: {large:?}, median ratio {ratio:.2}");
    assert!(
        ratio < 10.0,
        "1 MiB took {large:?} against the 256 KiB page's {small:?} (median ratio {ratio:.2}): the scan is not linear"
    );
    assert!(
        large < Duration::from_secs(20),
        "1 MiB page scanned in {large:?}"
    );
}

#[test]
fn the_scan_counts_the_table_levels_the_parser_adds() {
    // In table mode html5ever inserts `<tbody><tr>` for a `<td>`, so two tags build four levels and a
    // table inside a cell nests the next table: the scan must count the implied levels (R3). 2 000
    // tables stay under the cap, so this is the counting and not the refusal (that is `depth_abort.rs`).
    let html = "<table><td>".repeat(2_000);
    let scanned = meow_shell::depth::nesting_depth(&html);
    let built = tree_depth(html, "td");
    println!("tables: scan {scanned}, built {built}");
    assert!(
        scanned + IMPLIED >= built,
        "scan {scanned} (+{IMPLIED}) < built {built}"
    );
}

/// A page of end tags that match nothing must cost linear time in their count: 256 KiB and 1 MiB is
/// about 4x of work when linear and 16x when quadratic. `scan_ratio` alternates the sizes over five
/// rounds and takes the median ratio, so a stall that covers one phase of a round cannot decide the
/// result. The stack stays under the depth cap (100 divs): the scan stops at `TOO_DEEP` before reading
/// the rest of a page, so a deeper prefix would mean the end tags are never scanned. The 20 s ceiling
/// only stops a hang.
#[test]
fn unmatched_end_tags_cost_linear_time() {
    let small_html = format!(
        "{}{}",
        "<div>".repeat(100),
        "</xyz>".repeat((256 << 10) / 6)
    );
    let large_html = format!("{}{}", "<div>".repeat(100), "</xyz>".repeat((1 << 20) / 6));
    let (small, large, ratio) = scan_ratio(&small_html, &large_html);
    println!("256 KiB of end tags: {small:?}, 1 MiB: {large:?}, median ratio {ratio:.2}");
    assert!(
        ratio < 10.0,
        "1 MiB of end tags took {large:?} against the 256 KiB page's {small:?} (median ratio {ratio:.2}): the scan is not linear"
    );
    assert!(
        large < Duration::from_secs(20),
        "1 MiB page scanned in {large:?}"
    );
}

/// A deep stack (8 000 levels, under the cap) makes every unmatched end tag meet a long open list, so
/// the scan must still cost linear time in the tags: 256 KiB and 1 MiB is about 4x when linear and 16x
/// when quadratic. `scan_ratio` alternates the sizes over five rounds and takes the median ratio, so a
/// stall that covers one phase of a round cannot decide the result. The 20 s ceiling only stops a hang.
#[test]
fn a_deep_stack_of_unmatched_end_tags_stays_linear() {
    let small_html = format!(
        "{}{}",
        "<div>".repeat(8_000),
        "</xyz>".repeat((256 << 10) / 6)
    );
    let large_html = format!(
        "{}{}",
        "<div>".repeat(8_000),
        "</xyz>".repeat((1 << 20) / 6)
    );
    let (small, large, ratio) = scan_ratio(&small_html, &large_html);
    println!(
        "deep stack, 256 KiB of end tags: {small:?}, 1 MiB: {large:?}, median ratio {ratio:.2}"
    );
    assert!(
        ratio < 10.0,
        "1 MiB of end tags took {large:?} against the 256 KiB page's {small:?} (median ratio {ratio:.2}): the scan is not linear"
    );
    assert!(
        large < Duration::from_secs(20),
        "1 MiB page scanned in {large:?}"
    );
}

/// The parser's generic end-tag rule stops at a special element: in `<kbd><div></kbd>` the `</kbd>`
/// is ignored because the open `<div>` is special, so every repetition nests two more levels. The
/// scan used to honour the end tag, close both elements and answer 2 for a page the parser builds
/// thousands of levels deep — real depth hidden behind the model's own count.
#[test]
fn a_generic_end_tag_stops_at_the_special_element_it_meets() {
    let html = "<kbd><div></kbd>".repeat(3_000);
    let scanned = meow_shell::depth::nesting_depth(&html);
    let built = tree_depth(html, "kbd");
    println!("kbd/div: scan {scanned}, built {built}");
    assert!(
        scanned + IMPLIED >= built,
        "scan {scanned} (+{IMPLIED}) < built {built}: the model hid the page's depth"
    );
}

/// The same page past the cap: the scan must refuse it, as the measure does, instead of handing a
/// page it counted as two levels to the parser.
#[test]
fn a_page_the_model_hid_past_the_cap_is_refused_by_the_scan() {
    use meow_shell::depth::{TOO_DEEP, nesting_depth};
    let html = "<kbd><div></kbd>".repeat(4_100); // 8 200 levels the parser builds
    assert_eq!(
        nesting_depth(&html),
        TOO_DEEP,
        "the scan answered the model's own 2 levels for a page past the cap"
    );
}

/// The table answer must not move: a `<table><td>` chain scans as the four levels per pair the
/// parser inserts, and `<table><tr><td>` as its four, exactly as before the end-tag stop.
#[test]
fn the_table_chain_keeps_the_scan_answer() {
    use meow_shell::depth::nesting_depth;
    assert_eq!(nesting_depth(&"<table><td>".repeat(2_000)), 8_000);
    assert_eq!(nesting_depth(&"<table><tr><td>".repeat(1_000)), 4_000);
}

/// A page genuinely past the cap is still refused by both halves: the scan says `TOO_DEEP` and the
/// tree the parser builds measures past `MAX_DEPTH + IMPLIED`, so no early exit value can disagree
/// with the measurement behind it.
#[test]
fn a_page_past_the_cap_is_refused_by_the_scan_and_the_measure() {
    use blitz_dom::DocumentConfig;
    use blitz_html::HtmlDocument;
    use meow_shell::depth::{MAX_DEPTH, TOO_DEEP, measure, nesting_depth, over_limit};
    let html = "<span>".repeat(MAX_DEPTH + 100);
    assert_eq!(nesting_depth(&html), TOO_DEEP, "the scan refuses it");
    // The measure is the guard behind the scan, so prove it on the same markup parsed without the
    // scan (the parser the window uses, on the window's stack): the tree really is past the cap.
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
            let built = measure(&doc);
            let _ = tx.send((built, over_limit(&built).is_some()));
        })
        .unwrap();
    let (built, refused) = rx.recv_timeout(Duration::from_secs(300)).unwrap();
    assert!(
        built.depth > MAX_DEPTH + IMPLIED,
        "the measure saw {}, not past {MAX_DEPTH}+{IMPLIED}",
        built.depth
    );
    assert!(refused, "and `over_limit` refuses that tree");
}

/// A `<p>` start tag closes an open `<p>` in button scope even when other elements sit above it:
/// the parser keeps `<span><p>a<p>b</span>` a few levels deep, so a repeated wrapped page must not
/// reach `TOO_DEEP` and be refused as too deep.
#[test]
fn a_paragraph_in_button_scope_closes_through_wrapped_elements() {
    use meow_shell::depth::{TOO_DEEP, nesting_depth};
    for wrap in ["span", "label", "sup", "kbd"] {
        let html = format!("<{wrap}><p>a<p>b</{wrap}>").repeat(5_000);
        let depth = nesting_depth(&html);
        assert!(
            depth < TOO_DEEP,
            "{wrap}: wrapped paragraphs scanned as depth {depth}"
        );
    }
}

/// The stop only keeps open elements, so it can never lower an answer: a page the model already
/// over-counted keeps exactly the count it had, and no page becomes loadable by counting less than the
/// parser builds. The page it did change now counts the two levels per repetition the parser builds.
#[test]
fn the_stop_never_lowers_the_scan_answer() {
    use meow_shell::depth::nesting_depth;
    assert_eq!(
        nesting_depth(&"<select><b>".repeat(200)),
        400,
        "the repeated select still over-counts, as it did"
    );
    assert_eq!(
        nesting_depth(&"<b><select></b>".repeat(200)),
        201,
        "the adoption-agency count did not move"
    );
    assert_eq!(
        nesting_depth(&"<kbd><div></kbd>".repeat(3)),
        6,
        "a generic end tag no longer closes through a special"
    );
}

/// An ignored nested `<form>` (html5ever: the form pointer is set and no `<template>` is open, so the
/// tag is a parse error and ignored) closes no `<p>`, so the scan must not pop it. Counting the `form`
/// popped the `<p>` and the level was hidden behind the model; the scan must count the `<p>` and the
/// `form` instead. The big page is the bypass: 242 levels per repetition build about 9 681, so the scan
/// has to refuse before the parser allocates, and the small one proves the direction against the tree.
#[test]
fn an_ignored_nested_form_keeps_the_paragraph_open() {
    use meow_shell::depth::{TOO_DEEP, nesting_depth};
    let unit = format!("<p>{}<form><object>", "<span>".repeat(240));
    let html = format!("<form>{}", unit.repeat(40)); // the parser builds 1 + 40*242 = 9 681 levels
    assert_eq!(nesting_depth(&html), TOO_DEEP);
    // and against the built tree, small enough to parse:
    let unit = format!("<p>{}<form><object>", "<span>".repeat(10));
    let html = format!("<form>{}", unit.repeat(20));
    let scanned = nesting_depth(&html);
    let built = tree_depth(html, "object");
    assert!(
        scanned + IMPLIED >= built,
        "scan {scanned} (+{IMPLIED}) < built {built}"
    );
}

/// Every start tag in the closing set must not pop a `<p>` the parser keeps open, or the scan under-counts
/// the tree it is supposed to bound. Each closer is used where the parser keeps it in scope and the next
/// `<p>` would close it through it, so a closer the parser can ignore or treat specially shows up as a
/// built tree deeper than the scan says.
#[test]
fn every_closes_p_name_is_an_upper_bound() {
    let mut bad = Vec::new();
    for name in meow_shell::depth::CLOSES_P {
        let unit = format!("<p>{}<{name}><object>", "<span>".repeat(10));
        let html = format!("<form>{}", unit.repeat(20));
        let scanned = meow_shell::depth::nesting_depth(&html);
        let built = tree_depth(html, "object");
        println!("{name}: scan {scanned}, built {built}");
        if scanned + IMPLIED < built {
            bad.push(format!(
                "{name}: scan {scanned} (+{IMPLIED} implied) < built {built}"
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The in-template insertion mode makes a template's cells siblings, so 9 000 unclosed ones are
/// one level, not a page refused before the parse.
#[test]
fn unclosed_cells_in_a_template_are_not_refused() {
    use meow_shell::depth::{TOO_DEEP, nesting_depth};
    let html = format!("<template><tr>{}", "<td>x".repeat(9_000));
    assert!(
        nesting_depth(&html) < TOO_DEEP,
        "the scan stacked a template's cells"
    );
}

/// `</body>` and `</html>` never pop the parser's stack — it switches insertion mode and goes on
/// in body — so a span after one nests inside the previous one. A special element above the body
/// already stopped the scan's generic end tag; an ordinary one did not, and the scan then closed
/// the nest the parser keeps, putting it below the tree it must bound.
#[test]
fn an_ignored_body_or_html_end_tag_does_not_lower_the_scan() {
    for (name, html) in [
        ("body", format!("<body>{}", "<span></body>".repeat(3_000))),
        ("html", format!("<html>{}", "<span></html>".repeat(3_000))),
    ] {
        let scanned = meow_shell::depth::nesting_depth(&html);
        let built = tree_depth(html, "span");
        println!("{name}: scan {scanned}, built {built}");
        assert!(
            scanned + IMPLIED >= built,
            "{name}: scan {scanned} (+{IMPLIED}) < built {built}: an ignored end tag closed the nest"
        );
    }
}
