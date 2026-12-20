//! ALPHA item 8 (find in page): `find_highlight.rs` reads the selection back as text, which a
//! selection blitz-dom never painted would also pass. This drives the same offscreen painter the
//! window's Ctrl+Shift+S path uses and compares the frame over the match with the frame after the
//! selection is cleared: the highlight must change those pixels, while a control box away from the
//! match is identical in both frames.

use blitz_dom::Document;
use blitz_traits::time::Timestamp;
use meow_shell::find::{find_after, select_match};
use meow_shell::page::PageDoc;
use meow_shell::{build_page, screenshot};

/// The viewport both the layout and the frame use.
const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;

const BLUE: [u8; 4] = [0, 0, 255, 255];

/// A 32px line holding the word at its start, and a blue 100x40 box 80px below it. The paragraph's
/// line box is y 0..40; the box is y 120..160.
const HTML: &str = "<!doctype html><meta charset=utf-8>\
<body style=\"margin:0;background:#fff\">\
<p style=\"margin:0;font:32px/40px monospace;color:#000\">Needle</p>\
<div style=\"width:100px;height:40px;margin-top:80px;background:#00f\"></div>\
</body>";

/// The match region: the start of the paragraph's line box, where the word and its highlight are.
const MATCH: (u32, u32, u32, u32) = (0, 4, 160, 36);
/// The control box, away from the match.
const CONTROL: (u32, u32, u32, u32) = (0, 120, 100, 160);

fn page() -> PageDoc {
    let mut page = build_page(HTML, "file:///tmp/find-paint.html", None);
    page.viewport_mut().window_size = (WIDTH, HEIGHT);
    page.resolve_frame(Timestamp::ZERO);
    page
}

/// The frame as RGBA pixels.
fn frame(page: &mut PageDoc) -> image::RgbaImage {
    let bytes = screenshot::png(&mut page.inner_mut()).expect("a frame");
    image::load_from_memory(&bytes)
        .expect("the frame decodes")
        .to_rgba8()
}

fn pixel(image: &image::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    image.get_pixel(x, y).0
}

fn region(
    image: &image::RgbaImage,
    (x0, y0, x1, y1): (u32, u32, u32, u32),
) -> impl Iterator<Item = [u8; 4]> + '_ {
    (y0..y1).flat_map(move |y| (x0..x1).map(move |x| pixel(image, x, y)))
}

/// One find step selects the word, and the frame over it changes; the control box stays the same.
#[test]
fn a_find_match_is_painted_as_a_highlight() {
    let mut page = page();
    let step =
        find_after(&page.inner(), "needle", page.viewport_scroll().y, None).expect("a find step");
    assert_eq!(step.index, Some(1), "the word was not found");
    let found = step.found.expect("a match");
    assert!(
        select_match(&mut page.inner_mut(), Some(&found), "needle"),
        "the match was not selected"
    );
    let selected = frame(&mut page);

    assert!(
        !select_match(&mut page.inner_mut(), None, "needle"),
        "the selection did not clear"
    );
    let cleared = frame(&mut page);
    // The same page painted twice with the same state: nothing else about the frame moves, so the
    // difference above is the selection and not paint noise.
    let again = frame(&mut page);
    for (a, b) in region(&cleared, MATCH).zip(region(&again, MATCH)) {
        assert_eq!(a, b, "the frame over the match moved between two paints");
    }

    assert_eq!(
        selected.dimensions(),
        (WIDTH, HEIGHT),
        "the frame is the viewport"
    );
    assert_eq!(cleared.dimensions(), (WIDTH, HEIGHT));

    let changed = region(&selected, MATCH)
        .zip(region(&cleared, MATCH))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed >= 500,
        "the selection highlight did not reach the frame: {changed} pixels changed over the match"
    );

    let control = region(&selected, CONTROL).zip(region(&cleared, CONTROL));
    for (a, b) in control {
        assert_eq!(a, b, "the frame changed away from the match");
    }
    assert_eq!(
        pixel(&selected, 10, 130),
        BLUE,
        "the control box is not where the page put it"
    );
}
