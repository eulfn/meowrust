//! M6: the fixture's inline script changes the document `build_document` returns, before any paint.
//! Window-free.

use blitz_traits::time::Timestamp;
use meow_shell::{build_document, page_label};

const PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/js.html");

#[test]
fn inline_script_changes_the_page() {
    let html = std::fs::read_to_string(PAGE).unwrap();
    let mut doc = build_document(&html, PAGE, None);

    let h = doc.get_element_by_id("heading").unwrap();
    assert_eq!(
        doc.get_node(h).unwrap().text_content(),
        "JavaScript ran (meow-js)"
    );
    assert_eq!(page_label(&doc, "fallback"), "js after");

    // The red box is a real, laid-out box: 200px wide from its inline style.
    doc.resolve_frame(Timestamp::from_duration(std::time::Duration::ZERO));
    let slot = doc.get_element_by_id("slot").unwrap();
    let boxed = doc.get_node(slot).unwrap().children[0];
    assert_eq!(
        doc.get_node(boxed).unwrap().final_layout().size.width,
        200.0
    );
}
