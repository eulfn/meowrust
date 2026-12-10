//! Batch 6, R7: the form snapshot must stay linear. The review's P10 measured the cost as
//! `datalists.contains` — a `Vec` search per named control — plus an ancestor walk per `form=` control.
//!
//! The review's own 50 000-input, 50 000-option page cannot be used here: this shell refuses it before
//! the snapshot runs, because the depth scan counts each `<option>` as a level and 50 000 of them pass
//! `MAX_DEPTH` (the scan reports "Page nests too deeply (limit 8192)" for a page whose real nesting is
//! about four). The sizes below are the largest that parse: 8 000 controls and 8 000 datalist
//! descendants, which is still 64 million comparisons on the unfixed code.

use std::time::{Duration, Instant};

/// 30 000 named controls against 8 000 `<datalist>` descendants — 240 million comparisons on the
/// unfixed code, and 8 000 is the most `<option>`s the depth scan lets through (they count as levels).
/// Before the fix this took 1.0 s and after it 30 ms on the machine F011 names; the bound sits between
/// the two with room on both sides.
#[test]
fn a_submit_with_a_large_datalist_snapshots_in_linear_time() {
    let html = format!(
        "<form action=/x>{}<datalist id=l>{}</datalist><button id=go>go</button></form>",
        "<input name=a>".repeat(30_000),
        "<option>".repeat(8_000)
    );
    let doc = meow_shell::build_document(&html, "http://127.0.0.1/f", None);
    let go = doc.get_element_by_id("go").expect("the submit button");
    let t = Instant::now();
    meow_shell::interact::snapshot_form(&doc, go);
    let took = t.elapsed();
    meow_shell::interact::clear_form_snapshot();
    println!("30 000 inputs, 8 000 options: {took:?}");
    assert!(took < Duration::from_millis(400), "snapshot took {took:?}");
}
