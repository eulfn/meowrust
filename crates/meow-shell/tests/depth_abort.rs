//! B3 of the batch 4 security review, end to end: `<div/>` nests in HTML, so 20 000 of them must be
//! refused by the depth guard instead of aborting the window thread with "has overflowed its stack".
//!
//! Copied from the review's probe P5 (`s10_20000_self_closing_divs_are_refused_not_aborted`). It runs the
//! window's own work on the window's own 256 MiB stack, so while the guard is wrong the process aborts and
//! every other test in the run dies with it: `#[ignore]`d, run alone with `--ignored`.

use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

#[test]
#[ignore = "aborts the test process while S10 reproduces; run alone with --ignored"]
fn refused_not_aborted_at_20000_self_closing_divs() {
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let mut doc =
                meow_shell::build_document(&"<div/>".repeat(20_000), "http://127.0.0.1/deep", None);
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
