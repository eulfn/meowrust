//! B3 of the batch 4 security review and R3 of batch 5, end to end (D87): `<div/>` nests in HTML and a
//! `<td>` makes the parser insert `<tbody><tr>`, so 20 000 self-closing divs and 4 096 nested tables must
//! both be refused by the depth guard instead of aborting the window thread with "has overflowed its stack".
//!
//! Copied from the reviews' probes P5 (`s10_20000_self_closing_divs_are_refused_not_aborted`) and P7
//! (`table_nesting_end_to_end_does_not_abort`, whose first assertion pinned the buggy scan; this one
//! asserts the safe behaviour instead). They run the window's own work on the window's own 256 MiB stack,
//! so while the guard is wrong the process aborts and every other test in the run dies with it:
//! `#[ignore]`d, run alone with `--ignored`.

use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

/// Builds `html` on the window's stack, the way the window does (parse, style, layout at the origin and at
/// a frame), and returns the title — which is where the refusal says what happened.
fn build_and_lay_out(html: String) -> String {
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(256 << 20)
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
    rx.recv_timeout(Duration::from_secs(600)).unwrap()
}

#[test]
#[ignore = "aborts the test process while S10 reproduces; run alone with --ignored"]
fn refused_not_aborted_at_20000_self_closing_divs() {
    let title = build_and_lay_out("<div/>".repeat(20_000));
    assert!(title.contains("nests too deeply"), "{title:?}");
}

#[test]
#[ignore = "aborts the test process while R3 reproduces; run alone with --ignored"]
fn refused_not_aborted_at_4096_nested_tables() {
    // 4 096 x `<table><td>` scans as exactly MAX_DEPTH before R3 is fixed, so the page is not refused and
    // the parser builds about 16 387 levels inside a table layout that costs more stack per level.
    let title = build_and_lay_out("<table><td>".repeat(4_096));
    assert!(title.contains("nests too deeply"), "{title:?}");
}
