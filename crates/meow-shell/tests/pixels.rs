//! ALPHA item 2 (renders HTML + CSS readably): the screenshot suite proves a frame has *some*
//! non-white pixel, which a page that painted anywhere would satisfy. This samples the frame the
//! window's Ctrl+Shift+S path takes — the same offscreen painter, so it needs the same Vulkan adapter
//! `tests/screenshot.rs` describes — and asserts the CSS colour at the coordinate layout gave each
//! box, so a background in the wrong place, a lost border or an unfilled body fails here.
//! Text is checked by ink coverage and shape to allow for different fallback fonts.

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

fn page(html: &str) -> PageDoc {
    let mut page = build_page(html, "file:///tmp/pixels.html", None);
    page.viewport_mut().window_size = (WIDTH, HEIGHT);
    page.resolve_frame(Timestamp::ZERO);
    page
}

fn pixel(image: &image::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    image.get_pixel(x, y).0
}

fn frame(page: &mut PageDoc) -> image::RgbaImage {
    let dir = TmpDir::new("pixels");
    let saved = screenshot::save(page, &dir.join("frame.png")).expect("saved");
    let bytes = std::fs::read(&saved).expect("the file is there");
    let image = image::load_from_memory(&bytes).expect("decodes").to_rgba8();
    assert_eq!(
        image.dimensions(),
        (WIDTH, HEIGHT),
        "the frame is the viewport"
    );
    image
}

#[test]
fn the_css_colours_land_where_layout_put_them() {
    let image = frame(&mut page(HTML));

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

fn text_height(text: &str, size: u32, colour: &str) -> usize {
    let mut page = page(&format!(
        r#"<!doctype html><body style="margin:0;padding:50px 40px;background:white">
        <div id="line" style="font:{size}px/100px sans-serif;color:{colour}">{text}</div>"#
    ));
    let id = page.get_element_by_id("line").unwrap();
    let line = page.get_node(id).unwrap();
    let origin = line.absolute_position(0.0, 0.0);
    let bounds = line.final_layout().size;
    assert_eq!((origin.x, origin.y), (40.0, 50.0));
    assert_eq!((bounds.width, bounds.height), (240.0, 100.0));

    let image = frame(&mut page);
    let mut rows = [0_u32; HEIGHT as usize];
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel.0 != WHITE {
            assert!(
                (40..280).contains(&x) && (50..150).contains(&y),
                "{size}px ink outside the line at ({x}, {y})"
            );
            rows[y as usize] += 1;
        }
    }
    let Some(top) = rows.iter().position(|&n| n > 0) else {
        return 0;
    };
    let bottom = rows.iter().rposition(|&n| n > 0).unwrap();
    let band = &rows[top..=bottom];
    // Count even faint antialiasing. Allow 2–60% of the full line width across the
    // inked rows for variations in fallback face, stroke weight and spacing.
    let fraction = band.iter().sum::<u32>() as f32 / (bounds.width * band.len() as f32);
    eprintln!("{size}px {colour} ink fraction={fraction:.4}, rows={top}..={bottom}");
    assert!((0.02..=0.60).contains(&fraction), "ink fraction={fraction}");

    // A T has a wider top than base. Repeated missing-glyph boxes have both bars.
    let (upper, lower) = band.split_at(band.len() / 2);
    assert!(
        upper.iter().max() > lower.iter().max(),
        "expected T crossbars above narrower stems at {size}px"
    );
    band.len()
}

#[test]
fn text_ink_follows_layout_font_size_and_colour() {
    let small = text_height("TTTTTT", 20, "black");
    assert!((8..=22).contains(&small), "20px cap height was {small}");
    let large = text_height("TTT", 60, "black");
    // Allow rounding and hinting around the expected 3x cap height.
    assert!(
        (2 * small..=4 * small).contains(&large),
        "tripling font size changed ink height from {small} to {large}"
    );
    assert_eq!(text_height("TTTTTT", 20, "white"), 0);
}
