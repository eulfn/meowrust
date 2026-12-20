//! The tab strip's buttons and its own room (The tab strip has its own room and buttons): with two or more
//! tabs the page starts under the strip instead of beneath it, each tab has a close button, a new-tab
//! button follows the last tab, and a middle click on a tab closes it. The shell decides what a press on
//! the strip does with `strip_action`, the same call its window events go through.

use std::time::Instant;

use anyrender::Scene;
use anyrender::recording::RenderCommand;
use kurbo::{Rect, Shape};
use meow_shell::chrome::{
    ChromeState, STRIP_HEIGHT, StripAction, StripButton, TabStrip, close_box, new_tab_button,
    page_inset, paint_frame, strip_action, tab_slots,
};
use meow_shell::nav::{Navigator, Tabs};

mod common;
use common::TmpDir;

fn tabs(labels: &[&str], active: usize) -> TabStrip {
    TabStrip {
        labels: labels.iter().map(|l| l.to_string()).collect(),
        active,
    }
}

fn idle(scale: f64) -> ChromeState {
    ChromeState {
        loading_since: None,
        scale,
    }
}

/// With one tab there is no strip: no room taken from the page, no buttons, and a press anywhere is
/// the page's.
#[test]
fn one_tab_takes_no_room_and_has_no_buttons() {
    let strip = tabs(&["Only"], 0);
    assert_eq!(page_inset(&strip, 1.0), 0);
    assert_eq!(new_tab_button(&strip, 1.0, 800), None);
    for (x, y) in [(10.0, 5.0), (790.0, 5.0), (400.0, 300.0)] {
        assert_eq!(
            strip_action(&strip, 1.0, 800, x, y, StripButton::Left),
            None
        );
        assert_eq!(
            strip_action(&strip, 1.0, 800, x, y, StripButton::Middle),
            None
        );
    }
}

/// With two tabs the page starts under the strip: the inset is the strip's height in device pixels,
/// rounded up so the page never slides under its last row.
#[test]
fn two_tabs_move_the_page_down_by_the_strip() {
    let strip = tabs(&["A", "B"], 0);
    assert_eq!(page_inset(&strip, 1.0), STRIP_HEIGHT as u32);
    assert_eq!(page_inset(&strip, 1.5), (STRIP_HEIGHT * 1.5).ceil() as u32);
    assert_eq!(page_inset(&strip, 2.0), (STRIP_HEIGHT * 2.0) as u32);
}

/// Each tab's close button sits at the right end of its slot, inside it; the new-tab button follows
/// the last slot; all of them stay inside the window, even with many tabs in a narrow one.
#[test]
fn the_buttons_sit_inside_the_strip() {
    for (labels, width) in [(vec!["A", "B", "C"], 900u32), (vec!["t"; 12], 600)] {
        let strip = tabs(&labels, 0);
        let slots = tab_slots(&strip, 1.0, width);
        for slot in &slots {
            let close = close_box(*slot, 1.0);
            assert!(
                close.x0 >= slot.x0 && close.x1 <= slot.x1,
                "{close:?} {slot:?}"
            );
            assert!(
                close.y0 >= slot.y0 && close.y1 <= slot.y1,
                "{close:?} {slot:?}"
            );
            assert!(
                (slot.x1 - close.x1) < close.width(),
                "the close button is at the right end"
            );
        }
        let plus = new_tab_button(&strip, 1.0, width).expect("a new-tab button");
        assert!(plus.x0 >= slots.last().unwrap().x1, "{plus:?}");
        assert!(plus.x1 <= f64::from(width), "{plus:?} in {width}");
        assert_eq!(plus.y0, 0.0);
        assert_eq!(plus.y1, STRIP_HEIGHT);
    }
}

/// A left press on a tab switches to it, on its close button closes it, and on the new-tab button opens
/// one; a middle press on a tab, its close button included, closes it. A press on the strip off every
/// button is still the strip's, and a press under the strip is the page's.
#[test]
fn a_press_on_the_strip_does_what_its_button_says() {
    let strip = tabs(&["A", "B", "C"], 0);
    let slots = tab_slots(&strip, 1.0, 900);
    let title = |i: usize| (slots[i].x0 + 10.0, slots[i].center().y);
    let close = |i: usize| close_box(slots[i], 1.0).center();
    let plus = new_tab_button(&strip, 1.0, 900).unwrap().center();
    let left = |(x, y): (f64, f64)| strip_action(&strip, 1.0, 900, x, y, StripButton::Left);
    let middle = |(x, y): (f64, f64)| strip_action(&strip, 1.0, 900, x, y, StripButton::Middle);

    assert_eq!(left(title(1)), Some(StripAction::Switch(1)));
    assert_eq!(left((close(2).x, close(2).y)), Some(StripAction::Close(2)));
    assert_eq!(left((plus.x, plus.y)), Some(StripAction::NewTab));
    assert_eq!(middle(title(1)), Some(StripAction::Close(1)));
    assert_eq!(
        middle((close(0).x, close(0).y)),
        Some(StripAction::Close(0))
    );
    assert_eq!(middle((plus.x, plus.y)), Some(StripAction::Nothing));
    assert_eq!(left((895.0, 5.0)), Some(StripAction::Nothing));
    assert_eq!(left((title(1).0, STRIP_HEIGHT + 1.0)), None);
    assert_eq!(middle((title(1).0, STRIP_HEIGHT + 1.0)), None);
}

/// Every close button and the new-tab button are drawn: strokes inside each of their boxes.
#[test]
fn the_buttons_are_drawn() {
    let strip = tabs(&["Alpha", "Beta"], 1);
    let mut scene = Scene::new();
    paint_frame(&mut scene, &idle(1.0), &strip, 800, Instant::now());
    let strokes: Vec<Rect> = scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            RenderCommand::Stroke(stroke) => Some(stroke.shape.bounding_box()),
            _ => None,
        })
        .collect();
    let inside = |area: Rect| {
        strokes
            .iter()
            .filter(|s| s.x0 >= area.x0 && s.x1 <= area.x1 && s.y0 >= area.y0 && s.y1 <= area.y1)
            .count()
    };
    for slot in tab_slots(&strip, 1.0, 800) {
        assert!(
            inside(close_box(slot, 1.0)) >= 2,
            "a close button is an ×: {strokes:?}"
        );
    }
    let plus = new_tab_button(&strip, 1.0, 800).unwrap();
    assert!(inside(plus) >= 2, "the new-tab button is a +: {strokes:?}");
}

/// Closing a tab behind the active one leaves the active tab where it is: same document, same label,
/// its index moved down when the closed tab was before it, and the closed page handed back to unload.
#[test]
fn closing_a_background_tab_keeps_the_active_one() {
    let dir = TmpDir::new("strip-close");
    let nav = || Navigator::without_downloads(dir.to_path_buf());
    let mut tabs: Tabs<&str> = Tabs::new(nav(), "first".into());
    tabs.open(nav(), "second-doc", "second".into());
    tabs.open(nav(), "third-doc", "third".into());
    assert_eq!(tabs.len(), 3);
    assert!(tabs.switch(2, |incoming| {
        assert_eq!(incoming, "third-doc");
        "first-doc"
    }));
    assert_eq!(tabs.active(), 2);

    let (closed, _visit) = tabs.close_background(0).expect("a background tab closes");
    assert_eq!(closed, "first-doc");
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs.active(), 1, "the active tab's index follows it down");
    assert_eq!(tabs.labels(), vec!["second".to_owned(), "third".to_owned()]);

    assert!(
        tabs.close_background(1).is_none(),
        "the active tab is not a background tab"
    );
    assert!(tabs.close_background(5).is_none());
    let (closed, _) = tabs.close_background(0).expect("the last background tab");
    assert_eq!(closed, "second-doc");
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs.active(), 0);
}
