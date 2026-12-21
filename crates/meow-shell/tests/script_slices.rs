//! Heavy pages run their scripts in slices: the window runs a page's due scripts one slice a turn
//! (`run_script_slice_and_label`), painting and taking input between turns, and the page ends exactly as
//! one `run_scripts` call leaves it — same order, same title, same events — with the depth and text guards
//! applied after every slice, so a slice that takes the tree past a limit is refused before the next paint.

use std::time::Duration;

use meow_shell::depth::{MAX_TEXT_BYTES, measure};
use meow_shell::interact::LinkNav;

fn text(page: &meow_shell::page::PageDoc, id: &str) -> String {
    let node = page.get_element_by_id(id).expect("element");
    page.get_node(node).expect("node").text_content()
}

/// Three parser scripts of about 40 ms each and a title the last one sets.
const HEAVY: &str = r#"<title>markup</title><body><p id=log></p>
    <script>
      function busy() { var end = Date.now() + 40; while (Date.now() < end) {} }
      function note(s) { document.getElementById("log").textContent += s + ";"; }
      document.addEventListener("DOMContentLoaded", function () { note("dcl"); });
      window.addEventListener("load", function () { note("load"); });
      busy(); note("1");
    </script>
    <script>busy(); note("2");</script>
    <script>busy(); note("3"); document.title = "scripted";</script>"#;

/// With a slice shorter than one script, each turn runs one script: the page shows its progress between
/// turns, the label stays unanswered until the last one, and the end is the one-call end.
#[test]
fn a_heavy_page_runs_one_slice_a_turn_and_ends_as_one_run_does() {
    let links = LinkNav::new(|| {});
    let mut page = meow_shell::build_page_unscripted(HEAVY, "https://heavy.test/", None);
    let slice = Duration::from_millis(1);

    let first = meow_shell::run_script_slice_and_label(&mut page, &links, "fallback", slice);
    assert_eq!(first, None, "the page finished in a 1 ms slice");
    assert!(
        page.scripts_due(),
        "scripts are left, so they are still due"
    );
    assert_eq!(text(&page, "log"), "1;");

    let second = meow_shell::run_script_slice_and_label(&mut page, &links, "fallback", slice);
    assert_eq!(second, None);
    assert_eq!(text(&page, "log"), "1;2;");

    let last = meow_shell::run_script_slice_and_label(&mut page, &links, "fallback", slice);
    assert_eq!(last.as_deref(), Some("scripted"));
    assert!(!page.scripts_due());
    assert_eq!(text(&page, "log"), "1;2;3;dcl;load;");

    let mut whole = meow_shell::build_page_unscripted(HEAVY, "https://heavy.test/", None);
    let label = meow_shell::run_scripts_and_label(&mut whole, &links, "fallback");
    assert_eq!(label, "scripted");
    assert_eq!(text(&whole, "log"), text(&page, "log"));
}

/// The window's own slice runs a page of short scripts in one turn, as before.
#[test]
fn a_light_page_finishes_in_one_window_slice() {
    let links = LinkNav::new(|| {});
    let mut page = meow_shell::build_page_unscripted(
        "<title>a</title><body><script>document.title = 'b';</script><script>document.title += 'c';</script>",
        "https://light.test/",
        None,
    );
    let label =
        meow_shell::run_script_slice_and_label(&mut page, &links, "x", meow_shell::SCRIPT_SLICE);
    assert_eq!(label.as_deref(), Some("bc"));
}

/// A slice that takes the tree past a limit is refused at the end of that slice, before the window could
/// paint it, and the scripts after it never run.
#[test]
fn a_slice_past_a_limit_is_refused_before_the_next_paint() {
    let links = LinkNav::new(|| {});
    let fill = "const chunk = 'x'.repeat(16000); \
        for (let i = 0; i < 150; i++) { const p = document.createElement('p'); p.textContent = chunk; document.body.appendChild(p); }";
    let html = format!(
        "<title>t</title><body><script>{fill}</script><script>document.title = 'second ran';</script>"
    );
    let mut page = meow_shell::build_page_unscripted(&html, "https://deep.test/slices/", None);
    let label = meow_shell::run_script_slice_and_label(
        &mut page,
        &links,
        "fallback",
        Duration::from_millis(1),
    );
    assert!(label.is_some(), "a refused page still has scripts due");
    assert!(
        page.query_selector("#reason").unwrap().is_some(),
        "the slice took the page past a limit and was not refused: {} bytes of text",
        measure(&page).text
    );
    assert!(measure(&page).text < MAX_TEXT_BYTES);
    assert!(!page.scripts_due());
    assert_ne!(label.as_deref(), Some("second ran"));
}

#[test]
fn the_window_finishes_a_load_past_the_page_budget() {
    let links = LinkNav::new(|| {});
    let html = HEAVY.replace("+ 40", "+ 120");
    let mut page = meow_shell::build_page_unscripted(&html, "https://heavy.test/", None);

    meow_js::with_page_budget(Duration::from_millis(300), || {
        for (expected, label) in [
            ("1;", None),
            ("1;2;", None),
            ("1;2;3;dcl;load;", Some("scripted")),
        ] {
            let result = meow_shell::run_script_slice_and_label(
                &mut page,
                &links,
                "fallback",
                meow_shell::SCRIPT_SLICE,
            );
            assert_eq!(result.as_deref(), label);
            assert_eq!(text(&page, "log"), expected);
        }
        assert!(!page.scripts_due());
    });
}
