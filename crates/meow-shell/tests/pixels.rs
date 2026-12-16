//! ALPHA item 2 (renders HTML + CSS readably): the screenshot suite proves a frame has *some*
//! non-white pixel, which a page that painted anywhere would satisfy. This samples the frame the
//! window's Ctrl+Shift+S path takes — the same offscreen painter, so it needs the same Vulkan adapter
//! `tests/screenshot.rs` describes — and asserts the CSS colour at the coordinate layout gave each
//! box, so a background in the wrong place, a lost border or an unfilled body fails here.

use blitz_traits::time::Timestamp;
use meow_shell::screenshot;
use meow_shell::{build_page, page::PageDoc};

mod common;

use common::TmpDir;

/// The viewport both the layout and the frame use.
const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// A white body, a 100x60 red block at the origin, and a 100x60 blue block at `margin-left:120px`
/// one line below it, with a 4px green border (so its border box is 108x68 at (120, 60) and its
/// content box starts at (124, 64)).
const HTML: &str = "<!doctype html><meta charset=utf-8>\
<body style=\"margin:0;background:#fff\">\
<div style=\"width:100px;height:60px;background:#f00\"></div>\
<div style=\"width:100px;height:60px;margin-left:120px;background:#00f;border:4px solid #0f0\"></div>\
</body>";

fn page() -> PageDoc {
    let mut page = build_page(HTML, "file:///tmp/pixels.html", None);
    page.viewport_mut().window_size = (WIDTH, HEIGHT);
    page.resolve_frame(Timestamp::ZERO);
    page
}

fn pixel(image: &image::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    image.get_pixel(x, y).0
}

#[test]
fn the_css_colours_land_where_layout_put_them() {
    let mut page = page();
    let dir = TmpDir::new("pixels");
    let saved = screenshot::save(&mut page, &dir.join("frame.png")).expect("saved");
    let bytes = std::fs::read(&saved).expect("the file is there");
    let image = image::load_from_memory(&bytes).expect("decodes").to_rgba8();
    assert_eq!(
        image.dimensions(),
        (WIDTH, HEIGHT),
        "the frame is the viewport"
    );

    // Inside the red block's content box.
    assert_eq!(
        pixel(&image, 50, 30),
        RED,
        "the red block is not where layout put it"
    );
    // Inside the blue block's content box.
    assert_eq!(
        pixel(&image, 174, 94),
        BLUE,
        "the blue block is not where layout put it"
    );
    // Its left border, 4px wide from x=120, away from both anti-aliased edges.
    assert_eq!(pixel(&image, 122, 94), GREEN, "the green border is missing");
    // The gap between the red block's right edge (x=100) and the blue margin (x=120).
    assert_eq!(
        pixel(&image, 110, 30),
        WHITE,
        "the gap between the blocks is not body white"
    );
    // The far corner of the body.
    assert_eq!(
        pixel(&image, WIDTH - 1, HEIGHT - 1),
        WHITE,
        "the body does not fill the frame"
    );
}
