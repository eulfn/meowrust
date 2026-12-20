//! A stop button while a page loads (The loading bar has a stop button): a × at the right end of the
//! address row, shown only while the active tab loads. A left press on it stops the load as Esc does;
//! the same spot with nothing loading is the address field's.

use std::time::Instant;

use anyrender::Scene;
use anyrender::recording::RenderCommand;
use kurbo::{Rect, Shape};
use meow_shell::chrome::{
    AddressField, ChromeState, RowPress, TabStrip, address_row, paint_window_chrome, row_press,
    stop_button,
};

fn tabs(n: usize) -> TabStrip {
    TabStrip {
        labels: (0..n).map(|i| format!("Tab {i}")).collect(),
        active: 0,
    }
}

#[test]
fn the_button_shows_only_while_loading_inside_the_address_row() {
    for scale in [1.0, 1.5, 2.0] {
        for strip in [tabs(1), tabs(3)] {
            assert_eq!(stop_button(&strip, scale, 900, false), None, "idle");
            let stop = stop_button(&strip, scale, 900, true).expect("a button while loading");
            let row = address_row(&strip, scale, 900);
            assert!(
                stop.x0 >= row.x0 && stop.x1 <= row.x1,
                "{stop:?} in {row:?}"
            );
            assert!(
                stop.y0 >= row.y0 && stop.y1 <= row.y1,
                "{stop:?} in {row:?}"
            );
            assert!(
                stop.x1 > row.x1 - 30.0 * scale,
                "at the row's right end: {stop:?}"
            );
            assert!(stop.width() > 10.0 * scale, "big enough to hit: {stop:?}");
        }
    }
}

/// The press path the window takes: a left press on the × while loading stops; the same press with
/// nothing loading, or anywhere else in the row, is the field's; under the row it is the page's.
#[test]
fn a_press_on_the_button_stops_and_elsewhere_is_the_field() {
    let strip = tabs(2);
    let scale = 1.0;
    let stop = stop_button(&strip, scale, 900, true).unwrap();
    let c = stop.center();
    assert_eq!(
        row_press(&strip, scale, 900, true, c.x, c.y),
        RowPress::Stop
    );
    assert_eq!(
        row_press(&strip, scale, 900, false, c.x, c.y),
        RowPress::Field
    );
    let row = address_row(&strip, scale, 900);
    assert_eq!(
        row_press(&strip, scale, 900, true, 40.0, row.center().y),
        RowPress::Field
    );
    assert_eq!(
        row_press(&strip, scale, 900, true, c.x, row.y1 + 5.0),
        RowPress::Outside
    );
    assert_eq!(
        row_press(&strip, scale, 900, true, c.x, row.y0 - 5.0),
        RowPress::Outside
    );
}

/// Strokes the scene draws inside `area`.
fn strokes_in(scene: &Scene, area: Rect) -> usize {
    scene
        .commands
        .iter()
        .filter(|cmd| match cmd {
            RenderCommand::Stroke(stroke) => {
                let b = stroke.shape.bounding_box();
                area.contains(b.origin()) && area.contains(kurbo::Point::new(b.x1, b.y1))
            }
            _ => false,
        })
        .count()
}

#[test]
fn the_cross_is_drawn_while_loading_and_the_field_ends_before_it() {
    let strip = tabs(1);
    let field = AddressField {
        text: "https://example.test/a-long-address".to_owned(),
        caret: None,
    };
    let draw = |loading: bool| {
        let state = ChromeState {
            loading_since: loading.then(Instant::now),
            scale: 1.0,
        };
        let mut scene = Scene::new();
        paint_window_chrome(&mut scene, &state, &strip, &field, 900, Instant::now());
        scene
    };
    let stop = stop_button(&strip, 1.0, 900, true).unwrap();
    assert!(strokes_in(&draw(true), stop) >= 2, "the × is drawn");
    assert_eq!(strokes_in(&draw(false), stop), 0, "no × while idle");
}
