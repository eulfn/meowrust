//! One `innerHTML` parse costs time in proportion to what it builds. The parser builds the fragment
//! under a temporary root and then moves every child to the element; that move took each child out
//! of the root's list with its own scan, so a fragment of n siblings cost n² and 8 000 `<b></b>` took
//! over a second in a debug build, inside one native call the script budget cannot interrupt.

use std::ops::DerefMut;
use std::sync::Arc;
use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::{HtmlDocument, HtmlProvider};

/// The fastest of three parses of `unit` repeated `n` times into an element, and the nodes it built.
fn parse_time(unit: &str, n: usize) -> (Duration, usize) {
    let markup = unit.repeat(n);
    let mut best = Duration::MAX;
    let mut built = 0;
    for _ in 0..3 {
        let config = DocumentConfig {
            html_parser_provider: Some(Arc::new(HtmlProvider)),
            ..Default::default()
        };
        let mut doc = HtmlDocument::from_html("<body><div id=t></div></body>", config);
        let target = doc
            .query_selector("#t")
            .expect("selector")
            .expect("the target");
        let before = doc.deref_mut().tree().len();
        let started = Instant::now();
        doc.mutate().set_inner_html(target, &markup);
        best = best.min(started.elapsed());
        built = doc.deref_mut().tree().len() - before;
    }
    (best, built)
}

#[test]
fn eight_times_the_siblings_cost_about_eight_times_the_parse() {
    let (small, small_built) = parse_time("<b></b>", 1000);
    let (large, large_built) = parse_time("<b></b>", 8000);
    assert_eq!(small_built, 1000);
    assert_eq!(large_built, 8000);
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-6);
    // Linear work is a ratio near 8; the quadratic move was over 40.
    assert!(
        ratio < 20.0,
        "8x the siblings took {ratio:.1}x as long ({small:?} -> {large:?})"
    );
}

#[test]
fn reconstructed_formatting_stays_in_proportion_too() {
    // Every `<p>` reopens the three formatting elements the one before left open.
    let (small, _) = parse_time("<p><b><i><u>x</p>", 500);
    let (large, built) = parse_time("<p><b><i><u>x</p>", 4000);
    assert!(built > 4000 * 10, "the reconstruction built {built} nodes");
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-6);
    assert!(
        ratio < 20.0,
        "8x the paragraphs took {ratio:.1}x as long ({small:?} -> {large:?})"
    );
}

#[test]
fn the_moved_children_keep_their_order_and_their_parent() {
    let config = DocumentConfig {
        html_parser_provider: Some(Arc::new(HtmlProvider)),
        ..Default::default()
    };
    let mut doc = HtmlDocument::from_html("<body><div id=t><i>old</i></div></body>", config);
    let target = doc
        .query_selector("#t")
        .expect("selector")
        .expect("the target");
    doc.mutate()
        .set_inner_html(target, "<b id=a></b>text<b id=c></b><!--d--><b id=e></b>");
    let base = doc.deref_mut();
    let children = base.get_node(target).expect("target").children.clone();
    assert_eq!(children.len(), 5);
    for &child in &children {
        assert_eq!(base.get_node(child).expect("child").parent, Some(target));
    }
    let ids: Vec<String> = children
        .iter()
        .filter_map(|&c| {
            base.get_node(c)?
                .attr(blitz_dom::local_name!("id"))
                .map(str::to_string)
        })
        .collect();
    assert_eq!(ids, ["a", "c", "e"]);
    assert_eq!(
        base.query_selector("#c").expect("selector"),
        Some(children[2])
    );
}
