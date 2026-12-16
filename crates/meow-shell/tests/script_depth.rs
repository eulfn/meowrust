//! F1: a tree a script builds is held to the same depth limit as markup. `measure` is iterative, so these
//! tests cannot overflow the stack they check; the style and layout passes they guard would.

use std::time::{Duration, Instant};

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use meow_shell::depth::{IMPLIED, MAX_DEPTH, MAX_TEXT_BYTES, measure};
use meow_shell::page::PageDoc;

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

/// F019: the build prepares the engine and leaves the scripts due; what they change — a title, a tree
/// the guard must refuse — appears when `run_scripts` runs them, not before.
#[test]
fn a_script_built_tree_past_a_limit_is_refused_when_the_scripts_run() {
    // The F1 measure `run_scripts` now runs is the build's own `over_limit`, over three limits. Depth is
    // the one a test cannot afford: the natives stop an append at `MAX_TREE_DEPTH`, so only a
    // `textContent` one level past it counts as past the limit, and reaching the cap costs either a full
    // script budget of appends or a 13 s debug parse of an 8 000-level page (both flaky under a gate
    // run). Text has the same guard and the same refusal swap, and a few hundred cheap nodes reach it.
    let fill = "const chunk = 'x'.repeat(16000); \
        for (let i = 0; i < 150; i++) { const p = document.createElement('p'); p.textContent = chunk; document.body.appendChild(p); }";
    let html = format!("<title>unscripted</title><body><script>{fill}</script>");
    let mut page = meow_shell::build_page_unscripted(&html, "https://deep.test/a/", None);
    assert!(
        page.query_selector("#reason").unwrap().is_none(),
        "the build refused a page only its script takes past a limit"
    );
    assert!(
        measure(&page).text < MAX_TEXT_BYTES,
        "the script had run at build time: the page carries {} bytes of text",
        measure(&page).text
    );
    {
        let mut viewport = page.viewport_mut();
        viewport.window_size = (800, 600);
        viewport.zoom = 1.5;
    }
    page.run_scripts();
    assert!(
        page.query_selector("#reason").unwrap().is_some(),
        "the script took the page past a limit and run_scripts did not refuse it: {} bytes of text",
        measure(&page).text
    );
    assert_eq!(
        page.viewport().window_size,
        (800, 600),
        "the refusal dropped the page's viewport"
    );
    assert_eq!(
        page.viewport().zoom,
        1.5,
        "the refusal dropped the page's zoom"
    );
    assert_eq!(
        page.url().join("x").unwrap().as_str(),
        "https://deep.test/a/x",
        "the refusal dropped the page's base URL"
    );
}

#[test]
fn a_script_set_title_appears_when_the_scripts_run() {
    let html = "<title>markup</title><body><script>document.title = 'scripted';</script>";
    let mut page = meow_shell::build_page_unscripted(html, "https://title.test/", None);
    assert_eq!(
        meow_shell::page_label(&page, "fallback"),
        "markup",
        "the unscripted page already shows the script's title"
    );
    page.run_scripts();
    assert_eq!(
        meow_shell::page_label(&page, "fallback"),
        "scripted",
        "run_scripts did not run the page's script"
    );
}

#[test]
fn the_refusal_swapped_in_keeps_the_pages_base_and_viewport() {
    // P2-12: the swap used a default config and viewport, so the refusal page lost the page's base URL and the
    // window's zoom and size until the next navigation. The natives now stop a script short of the limit (P2-1),
    // so the swap is reached here by handing the page a tree that is already too deep (parsing is iterative).
    // The tree is 8 000 levels deep, so it is built, swapped out and dropped on the window's 256 MiB stack.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(refusal_swap_keeps_base_and_viewport)
        .unwrap()
        .join()
        .expect("the swap thread panicked");
}

fn refusal_swap_keeps_base_and_viewport() {
    let deep = HtmlDocument::from_html(&"<div>".repeat(MAX_DEPTH + 10), DocumentConfig::default());
    let mut page = PageDoc::new(deep, None).with_config(Box::new(|| DocumentConfig {
        base_url: Some("http://example.com/dir/inline.html".to_owned()),
        ..DocumentConfig::default()
    }));
    {
        let mut viewport = page.viewport_mut();
        viewport.window_size = (800, 600);
        viewport.zoom = 1.5;
    }
    page.refuse_if_too_deep();
    assert!(
        page.query_selector("#reason").unwrap().is_some(),
        "the refusal page is showing"
    );
    assert_eq!(page.viewport().window_size, (800, 600));
    assert_eq!(page.viewport().zoom, 1.5);
    assert_eq!(
        page.url().join("/x").unwrap().as_str(),
        "http://example.com/x"
    );
}
