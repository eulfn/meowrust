//! R32: the stylesheet and the image a page links are fetched through `MeowNetProvider` and
//! applied. Window-free and offline (file:// only).

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use blitz_dom::BaseDocument;
use blitz_dom::node::ImageData;
use blitz_traits::time::Timestamp;
use meow_shell::build_document;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

const PAGE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/subresources.html"
);

/// Resolve and re-check until `done` holds or the deadline passes.
fn poll_until(doc: &mut BaseDocument, done: impl Fn(&BaseDocument) -> bool) -> bool {
    // one clock for the whole test: frame times must not go backwards
    let start = *START;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        doc.resolve_frame(Timestamp::from_duration(start.elapsed()));
        if done(doc) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn linked_stylesheet_and_image_load_and_apply() {
    let html = std::fs::read_to_string(PAGE).unwrap();
    let mut doc = build_document(&html, PAGE, None);

    // style.css gives #box a 123px width; without it a block would fill the viewport.
    let box_id = doc.query_selector("#box").unwrap().unwrap();
    assert!(
        poll_until(&mut doc, |d| d.get_node(box_id).is_some_and(|n| n
            .final_layout()
            .size
            .width
            == 123.0)),
        "stylesheet rule never applied"
    );

    let img_id = doc.query_selector("#pixel").unwrap().unwrap();
    assert!(
        poll_until(&mut doc, |d| d
            .get_node(img_id)
            .and_then(|n| n.element_data())
            .and_then(|e| e.image_data())
            .is_some_and(
                |i| matches!(i, ImageData::Raster(r) if r.width == 1 && r.height == 1)
            )),
        "image never got its data"
    );
}
