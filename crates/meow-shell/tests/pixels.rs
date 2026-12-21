//! ALPHA item 2 (renders HTML + CSS readably): the screenshot suite proves a frame has *some*
//! non-white pixel, which a page that painted anywhere would satisfy. This samples the frame the
//! window's Ctrl+Shift+S path takes — the same offscreen painter, so it needs the same Vulkan adapter
//! `tests/screenshot.rs` describes — and asserts the CSS colour at the coordinate layout gave each
//! box, so a background in the wrong place, a lost border or an unfilled body fails here.
//! Text is checked by ink coverage, shape, the ink's own colour, and the columns letter-spacing
//! and word-spacing move it to, to allow for different fallback fonts.

use blitz_traits::time::Timestamp;
use meow_shell::screenshot;
use meow_shell::{build_page, page::PageDoc};

mod common;

use common::TmpDir;

/// The viewport both the layout and the frame use.
const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;
/// The line box's content width: the viewport less the body's 40px padding either side.
const LINE_WIDTH: f32 = 240.0;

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

/// What a run of text left on the frame: the height of its inked band, its darkest pixel (the one
/// with the least white in it), the columns the ink covers, and the widest background run inside
/// them — what a word gap leaves.
struct Ink {
    rows: usize,
    darkest: [u8; 4],
    /// Max inked columns in the band's upper half and in its lower half. A T has a wider top: the
    /// crossbar above narrower stems, where repeated missing-glyph boxes have both.
    upper: u32,
    lower: u32,
    /// The share of the line box's pixels (inside the band) that hold ink, even faint antialiasing.
    fraction: f32,
    /// The first and last inked column, inclusive, and how many columns in between hold any ink.
    left: u32,
    right: u32,
    columns: usize,
    /// The widest run of background columns between two inked columns.
    gap: u32,
}

/// The page every ink proof paints: a white viewport with `#line` at (40, 50) filling 240x100, the
/// `style` string appended to the div's own inline style.
fn text_line(text: &str, size: u32, colour: &str, style: &str) -> PageDoc {
    let page = page(&format!(
        r#"<!doctype html><body style="margin:0;padding:50px 40px;background:white">
        <div id="line" style="font:{size}px/100px sans-serif;color:{colour};{style}">{text}</div>"#
    ));
    let id = page.get_element_by_id("line").unwrap();
    let line = page.get_node(id).unwrap();
    let origin = line.absolute_position(0.0, 0.0);
    let bounds = line.final_layout().size;
    // A half pixel either way: the box is the frame the ink is compared against, and a sub-pixel
    // layout change must not fail this proof.
    for (got, want) in [
        (origin.x, 40.0),
        (origin.y, 50.0),
        (bounds.width, LINE_WIDTH),
        (bounds.height, 100.0),
    ] {
        assert!(
            (got - want).abs() <= 0.5,
            "{size}px line box is {got}, not {want}"
        );
    }
    page
}

/// What `image` carries: the ink's band, its colour, and the columns it covers. Ink outside the line
/// box fails here, so a run that painted where the page never put it cannot pass as text.
fn ink_of(image: &image::RgbaImage, size: u32) -> Ink {
    let mut rows = [0_u32; HEIGHT as usize];
    let mut inked = [false; WIDTH as usize];
    let mut darkest = WHITE;
    let mut darkest_shade = u32::MAX;
    for (x, y, pixel) in image.enumerate_pixels() {
        let ink = pixel.0;
        if ink != WHITE {
            assert!(
                (40..280).contains(&x) && (50..150).contains(&y),
                "{size}px ink outside the line at ({x}, {y})"
            );
            rows[y as usize] += 1;
            inked[x as usize] = true;
            let shade = u32::from(ink[0]) + u32::from(ink[1]) + u32::from(ink[2]);
            if shade < darkest_shade {
                darkest = ink;
                darkest_shade = shade;
            }
        }
    }
    // A run with no ink leaves no row inked; the band below then fails on its own terms instead of
    // this proof returning a zero that a caller's range happens to accept.
    let top = rows.iter().position(|&n| n > 0).unwrap_or(0);
    let bottom = rows.iter().rposition(|&n| n > 0).unwrap_or(0);
    let band = &rows[top..=bottom];
    let left = inked.iter().position(|&n| n).unwrap_or(0) as u32;
    let right = inked.iter().rposition(|&n| n).unwrap_or(0) as u32;
    let gap = inked[left as usize..=right as usize]
        .split(|&n| n)
        .map(|run| run.len())
        .max()
        .unwrap_or(0) as u32;
    let (upper, lower) = band.split_at(band.len() / 2);
    Ink {
        rows: band.len(),
        darkest,
        upper: upper.iter().copied().max().unwrap_or(0),
        lower: lower.iter().copied().max().unwrap_or(0),
        // Count even faint antialiasing. The caller allows a spread for variations in fallback face,
        // stroke weight and spacing.
        fraction: band.iter().sum::<u32>() as f32 / (LINE_WIDTH * band.len() as f32),
        left,
        right,
        columns: inked.iter().filter(|&&n| n).count(),
        gap,
    }
}

fn text_ink(text: &str, size: u32, colour: &str, style: &str) -> Ink {
    let mut page = text_line(text, size, colour, style);
    let ink = ink_of(&frame(&mut page), size);
    eprintln!(
        "{size}px {colour} [{style}] extent={}..={} columns={} gap={} fraction={:.4} rows={}",
        ink.left, ink.right, ink.columns, ink.gap, ink.fraction, ink.rows
    );
    // Allow 2–60% of the full line width across the inked rows.
    assert!(
        (0.02..=0.60).contains(&ink.fraction),
        "ink fraction={}",
        ink.fraction
    );
    assert!(
        ink.upper > ink.lower,
        "expected T crossbars above narrower stems at {size}px"
    );
    ink
}

#[test]
fn text_ink_follows_layout_font_size_and_colour() {
    let small = text_ink("TTTTTT", 20, "black", "");
    assert!(
        (8..=22).contains(&small.rows),
        "20px cap height was {}",
        small.rows
    );
    let large = text_ink("TTT", 60, "black", "");
    // Allow rounding and hinting around the expected 3x cap height.
    assert!(
        (2 * small.rows..=4 * small.rows).contains(&large.rows),
        "tripling font size changed ink height from {} to {}",
        small.rows,
        large.rows
    );
    // The ink's own colour, not just its presence: a red run paints red-dominant pixels, so a build
    // that paints no text at all, or the wrong colour, fails here.
    let red = text_ink("TTTTTT", 20, "#f00", "");
    assert!(
        (8..=22).contains(&red.rows),
        "20px red cap height was {}",
        red.rows
    );
    let [r, g, b, _] = red.darkest;
    assert!(
        r > 200 && g < 80 && b < 80,
        "the red run's darkest ink is rgb({r}, {g}, {b})"
    );
}

#[test]
fn letter_spacing_moves_the_ink() {
    let normal = text_ink("TTTTTT", 20, "black", "letter-spacing:normal");
    let wide = text_ink("TTTTTT", 20, "black", "letter-spacing:10px");
    let tight = text_ink("TTTTTT", 20, "black", "letter-spacing:-2px");
    let (normal_span, wide_span, tight_span) = (
        (normal.right - normal.left) as usize,
        (wide.right - wide.left) as usize,
        (tight.right - tight.left) as usize,
    );
    // Five gaps between six glyphs, so ten px of letter-spacing each widen the ink by fifty: any
    // path that dropped the property leaves the two runs the same width.
    assert!(
        wide_span >= normal_span + 40,
        "10px letter-spacing left the ink box {wide_span} px wide, normal {normal_span}"
    );
    // The glyphs themselves are unchanged, so the ink covers the same columns: the extra width is
    // background between them, not ink smeared across the widened box.
    assert!(
        wide.columns >= normal.columns && wide.columns < wide_span,
        "10px letter-spacing inked {} of {wide_span} columns, normal {} of {normal_span}",
        wide.columns,
        normal.columns
    );
    assert!(
        tight_span + 8 <= normal_span,
        "-2px letter-spacing left the ink box {tight_span} px wide, normal {normal_span}"
    );
}

#[test]
fn word_spacing_leaves_a_background_run_between_words() {
    let normal = text_ink("T T", 20, "black", "word-spacing:normal");
    let spaced = text_ink("T T", 20, "black", "word-spacing:40px");
    // The font's own space is a few px; forty more leave a background run at least that wide
    // between the two words' ink — the extra width is not inside either glyph.
    assert!(
        spaced.gap >= 40,
        "40px word-spacing left a {}-column background run between the words",
        spaced.gap
    );
    assert!(
        spaced.gap > normal.gap + 30,
        "40px word-spacing left a {}-column gap, normal {}",
        spaced.gap,
        normal.gap
    );
    // Both words still paint, and the gap sits between them rather than spanning the whole run.
    assert!(
        spaced.columns >= normal.columns && spaced.gap < spaced.right - spaced.left,
        "40px word-spacing inked {} columns, normal {}",
        spaced.columns,
        normal.columns
    );
}

#[test]
fn a_pages_huge_spacing_stays_inside_the_layout_clamp() {
    // 2^25 px is the range browsers lay out in (Huge CSS lengths are clamped before layout). The
    // clamp holds each length, not their sum: letter-spacing gives every character one, so this
    // three-character run is three clamps plus its glyphs. A spacing that skipped the clamp reached
    // parley as f32::MAX (3.4e38) and took the line's content with it.
    const CLAMP: f32 = 33_554_432.0;
    let text = "T T";
    let bound = CLAMP * (text.chars().count() as f32 + 1.0);
    for (what, style) in [
        (
            "letter-spacing",
            "letter-spacing:1e308px;white-space:nowrap",
        ),
        ("word-spacing", "word-spacing:1e308px;white-space:nowrap"),
    ] {
        let mut page = text_line(text, 20, "black", style);
        let id = page.get_element_by_id("line").unwrap();
        let overflow = page.get_node(id).unwrap().scroll_width();
        let ink = ink_of(&frame(&mut page), 20);
        eprintln!(
            "{what} overflow={overflow} ink={:?}",
            (ink.left, ink.right, ink.columns)
        );
        assert!(
            overflow.is_finite() && overflow <= bound,
            "{what}: the line's content is {overflow} px wide, outside {bound}"
        );
        // Every gap is clamped millions of px past the page, so the only ink left on it is the
        // first glyph, inside the line box the frame is compared against — none of it lands at a
        // clamped position stretched across the page.
        assert!(
            ink.columns > 0 && ink.right - ink.left + 1 < 40,
            "{what}: ink covers columns {}..={} of the page",
            ink.left,
            ink.right
        );
    }
}
