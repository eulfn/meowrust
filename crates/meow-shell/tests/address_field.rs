//! The address bar is a field you can click (The address bar is a drawn field): a row under the tab strip
//! shows the address, a press there focuses it with the caret at the clicked character, and the page
//! starts under the row. The shell asks the same functions these tests do.

use std::time::Instant;

use anyrender::Scene;
use anyrender::recording::RenderCommand;
use kurbo::{Rect, Shape};
use meow_shell::chrome::{
    ADDRESS_HEIGHT, AddressField, ChromeState, STRIP_HEIGHT, TabStrip, address_caret_at,
    address_caret_x, address_row, chrome_inset, page_inset, paint_window_chrome,
};
use meow_shell::nav::UrlEntry;

fn tabs(n: usize) -> TabStrip {
    TabStrip {
        labels: (0..n).map(|i| format!("tab {i}")).collect(),
        active: 0,
    }
}

const URL: &str = "https://example.com/some/path?q=1";

/// The row is at the top with one tab and right under the strip with two; the page starts under both.
#[test]
fn the_row_sits_under_the_strip_and_the_page_under_the_row() {
    for scale in [1.0, 1.5, 2.0] {
        let one = address_row(&tabs(1), scale, 800);
        assert_eq!(one.y0, 0.0);
        assert!((one.y1 - ADDRESS_HEIGHT * scale).abs() < 1e-9, "{one:?}");
        assert_eq!((one.x0, one.x1), (0.0, 800.0));
        let two = address_row(&tabs(2), scale, 800);
        assert!((two.y0 - STRIP_HEIGHT * scale).abs() < 1e-9, "{two:?}");
        assert!(
            (two.height() - ADDRESS_HEIGHT * scale).abs() < 1e-9,
            "{two:?}"
        );
        for strip in [tabs(1), tabs(2)] {
            let row = address_row(&strip, scale, 800);
            assert_eq!(chrome_inset(&strip, scale), row.y1.ceil() as u32);
            assert!(chrome_inset(&strip, scale) >= page_inset(&strip, scale));
        }
    }
}

/// A click at a character's left edge puts the caret before it, at every character of the address;
/// left of the text is the start and past its end is the end.
#[test]
fn a_click_puts_the_caret_at_the_clicked_character() {
    let strip = tabs(2);
    for scale in [1.0, 2.0] {
        let mut last = 0.0;
        for (i, _) in URL.char_indices().skip(1) {
            let x = address_caret_x(&strip, scale, 900, URL, i);
            assert!(
                x > last,
                "the caret moves right through the text: {x} after {last}"
            );
            last = x;
            // A little right of the boundary is still before the character that follows it.
            assert_eq!(
                address_caret_at(&strip, scale, 900, URL, x + 0.5),
                i,
                "at {i}"
            );
        }
        assert_eq!(address_caret_at(&strip, scale, 900, URL, 0.0), 0);
        assert_eq!(address_caret_at(&strip, scale, 900, URL, 899.0), URL.len());
    }
}

/// A click in the field moves the entry's caret there and ends a selection, on a character boundary.
#[test]
fn placing_the_caret_ends_the_selection() {
    let mut entry = UrlEntry::seed("héllo".to_owned());
    assert!(entry.selected);
    entry.place_caret(3);
    assert!(!entry.selected);
    assert_eq!(entry.anchor, None);
    assert_eq!(entry.at(), 3);
    entry.place_caret(2); // inside the two bytes of "é": the boundary before it
    assert_eq!(entry.at(), 1);
    entry.place_caret(99);
    assert_eq!(entry.at(), "héllo".len());
}

/// The row is drawn with its text; a focused field draws its caret, an unfocused one does not.
#[test]
fn the_field_draws_its_text_and_a_caret_only_when_focused() {
    let strip = tabs(1);
    let state = ChromeState {
        loading_since: None,
        scale: 1.0,
    };
    let row = address_row(&strip, 1.0, 800);
    let draw = |caret: Option<usize>| {
        let field = AddressField {
            text: URL.to_owned(),
            caret,
        };
        let mut scene = Scene::new();
        paint_window_chrome(&mut scene, &state, &strip, &field, 800, Instant::now());
        scene
    };
    let strokes_in_row = |scene: &Scene| {
        scene
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                RenderCommand::Stroke(s) => Some(s.shape.bounding_box()),
                _ => None,
            })
            .filter(|b: &Rect| b.y0 >= row.y0 && b.y1 <= row.y1)
            .count()
    };
    let glyphs = |scene: &Scene| -> usize {
        scene
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                RenderCommand::GlyphRun(run) => Some(run.glyphs.len()),
                _ => None,
            })
            .sum()
    };
    let unfocused = draw(None);
    let focused = draw(Some(8));
    assert!(glyphs(&unfocused) >= URL.len() / 2, "the address is drawn");
    assert_eq!(strokes_in_row(&unfocused), 0, "no caret without focus");
    assert_eq!(strokes_in_row(&focused), 1, "one caret with focus");
}
