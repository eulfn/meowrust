//! F1: a tree a script builds is held to the same depth limit as markup. `measure` is iterative, so these
//! tests cannot overflow the stack they check; the style and layout passes they guard would.

use std::time::{Duration, Instant};

use meow_shell::depth::{IMPLIED, MAX_DEPTH, measure};

const DEEP: &str = "let e = document.body;\
    for (let i = 0; i < 12000; i++) { const d = document.createElement('div'); e.appendChild(d); e = d; }";

#[test]
fn a_script_built_tree_is_held_to_the_markup_depth_limit() {
    let html = format!("<body><script>{DEEP}</script>");
    let doc = meow_shell::build_document(&html, "https://deep.test/", None);
    let built = measure(&doc);
    assert!(
        built.depth <= MAX_DEPTH + IMPLIED,
        "the document a script built is {} levels deep",
        built.depth
    );
}

#[test]
fn a_timer_built_tree_is_refused_before_the_next_style_pass() {
    let html = format!("<body><script>setTimeout(function () {{ {DEEP} }}, 0);</script>");
    let mut page = meow_shell::build_page(&html, "https://deep.test/", None);
    std::thread::sleep(Duration::from_millis(20));
    assert!(page.tick(Instant::now()), "the timer ran");
    let built = measure(&page);
    assert!(
        built.depth <= MAX_DEPTH + IMPLIED,
        "the document a timer built is {} levels deep",
        built.depth
    );
}

#[test]
fn the_scripts_limit_is_the_markups_limit() {
    // meow-js cannot name `depth::MAX_DEPTH` (it sits below meow-shell), so it repeats the number.
    assert_eq!(meow_js::MAX_TREE_DEPTH, MAX_DEPTH + IMPLIED);
}
