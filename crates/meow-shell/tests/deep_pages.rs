//! S10 of the batch 3 security review: a page nested tens of thousands of elements deep aborted the
//! window thread with "has overflowed its stack". Building, styling and laying out a tree recurse per
//! level (blitz/stylo/parley, not our code), so the shell has to refuse markup deeper than the stack can
//! take instead of handing it to the parser.
//!
//! The build runs on a thread with the window's own 256 MiB stack, exactly as `main.rs` does, so this is
//! the reviewer's probe rather than a smaller reproduction.

use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

/// The window's worker stack (`meow-shell/src/main.rs`), so the case measured here is the case that ran.
const STACK: usize = 256 << 20;

/// Builds and lays out `html` on a 256 MiB thread and returns the document's title, which is where the
/// refusal says what happened (and carries the limit). The work is
/// the window path's (parse, then style and layout at the origin and again at a frame), because that is
/// where the recursion per level lives; a stack overflow aborts the whole test process, which is what
/// this case exists to stop happening.
fn build_on_the_window_stack(html: String) -> String {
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
            let text = doc
                .find_title_node()
                .map(|node| node.text_content())
                .unwrap_or_default();
            let _ = tx.send(text);
        })
        .expect("spawn the build thread");
    rx.recv_timeout(Duration::from_secs(300)).expect(
        "the build and layout finished: a stack overflow would have aborted the process instead",
    )
}

#[test]
fn a_page_nested_past_the_limit_is_refused_instead_of_aborting() {
    // The reviewer's probe: 20 000 nested `<div>` (about 100 KB) aborted the window thread on its own
    // 256 MiB stack. The shell must name the limit instead.
    let deep = "<div>".repeat(20_000);
    let text = build_on_the_window_stack(deep);
    assert!(
        text.contains("nests too deeply"),
        "a refused page says why: {text:?}"
    );
}

#[test]
fn the_refusal_names_the_limit_and_keeps_the_page_out_of_the_document() {
    // The refusal is a real document (the tab shows it), not an empty page and not a partial tree: it
    // names the limit, and it is the page's own markup that was refused rather than half of it parsed.
    let deep = format!("<title>deep</title>{}", "<div>".repeat(20_000));
    let text = build_on_the_window_stack(deep);
    assert!(text.contains("nests too deeply"), "{text:?}");
    assert!(
        text.contains(&meow_shell::depth::MAX_DEPTH.to_string()),
        "the message names the limit: {text:?}"
    );
}
