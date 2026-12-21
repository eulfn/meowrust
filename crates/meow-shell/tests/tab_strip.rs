//! The tab strip the shell paints over the top of the page when a window has more than one tab.

use std::time::Instant;

use anyrender::Scene;
use anyrender::recording::RenderCommand;
use kurbo::{Point, Rect, Shape, Vec2};
use meow_shell::chrome::{
    BAR_HEIGHT, ChromeState, MAX_TAB_WIDTH, STRIP_HEIGHT, TabDrag, TabStrip, close_box,
    paint_frame, strip_height, tab_at, tab_slots,
};
use meow_shell::nav::{Navigator, Tabs};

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

fn fills(scene: &Scene) -> Vec<Rect> {
    scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            RenderCommand::Fill(fill) => Some(fill.shape.bounding_box()),
            _ => None,
        })
        .collect()
}

#[test]
fn one_tab_draws_no_strip_and_takes_no_clicks() {
    let strip = tabs(&["Only"], 0);
    assert!(tab_slots(&strip, 1.0, 800).is_empty());
    assert_eq!(strip_height(&strip, 1.0), 0.0);
    assert_eq!(tab_at(&strip, 1.0, 800, 10.0, 5.0), None);
    let mut scene = Scene::new();
    paint_frame(&mut scene, &idle(1.0), &strip, 800, Instant::now());
    assert!(scene.commands.is_empty());
}

#[test]
fn each_tab_gets_a_slot_left_to_right_capped_in_width() {
    let strip = tabs(&["A", "B", "C"], 1);
    let slots = tab_slots(&strip, 2.0, 3000);
    assert_eq!(slots.len(), 3);
    assert_eq!(strip_height(&strip, 2.0), STRIP_HEIGHT * 2.0);
    for (i, slot) in slots.iter().enumerate() {
        assert_eq!(slot.y0, 0.0);
        assert_eq!(slot.y1, STRIP_HEIGHT * 2.0);
        assert!(slot.width() <= MAX_TAB_WIDTH * 2.0, "{slot:?}");
        if i > 0 {
            assert!(
                slot.x0 >= slots[i - 1].x1,
                "slots do not overlap: {slots:?}"
            );
        }
    }
    assert_eq!(slots[0].x0, 0.0);
    // Many tabs in a narrow window share it and stay inside it.
    let many = tabs(&["t"; 12], 0);
    let slots = tab_slots(&many, 1.0, 600);
    assert_eq!(slots.len(), 12);
    assert!(slots.last().unwrap().x1 <= 600.0, "{slots:?}");
}

#[test]
fn a_click_in_a_slot_names_that_tab_and_below_the_strip_names_none() {
    let strip = tabs(&["A", "B", "C"], 0);
    let slots = tab_slots(&strip, 1.0, 900);
    for (i, slot) in slots.iter().enumerate() {
        let c = slot.center();
        assert_eq!(tab_at(&strip, 1.0, 900, c.x, c.y), Some(i));
    }
    let below = STRIP_HEIGHT + 1.0;
    assert_eq!(tab_at(&strip, 1.0, 900, slots[1].center().x, below), None);
    // Past the last slot is still the strip, but no tab.
    assert_eq!(tab_at(&strip, 1.0, 900, 899.0, 5.0), None);
}

#[test]
fn the_strip_paints_a_background_the_slots_and_the_titles() {
    let strip = tabs(&["Alpha", "Beta"], 1);
    let mut scene = Scene::new();
    paint_frame(&mut scene, &idle(1.0), &strip, 800, Instant::now());
    let rects = fills(&scene);
    let slots = tab_slots(&strip, 1.0, 800);
    assert_eq!(
        rects[0],
        Rect::new(0.0, 0.0, 800.0, STRIP_HEIGHT),
        "background first"
    );
    assert!(
        rects.contains(&slots[0]) && rects.contains(&slots[1]),
        "{rects:?}"
    );
    // The active slot is painted in a different colour from the other.
    let brush = |r: Rect| {
        scene.commands.iter().find_map(|cmd| match cmd {
            RenderCommand::Fill(f) if f.shape.bounding_box() == r => Some(format!("{:?}", f.brush)),
            _ => None,
        })
    };
    assert_ne!(brush(slots[0]), brush(slots[1]));
    let runs: Vec<_> = scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            RenderCommand::GlyphRun(run) => Some(run),
            _ => None,
        })
        .collect();
    let glyphs: usize = runs.iter().map(|run| run.glyphs.len()).sum();
    assert!(
        glyphs >= "AlphaBeta".len(),
        "each title is drawn: {glyphs} glyphs"
    );
    let clips = scene
        .commands
        .iter()
        .filter(|cmd| matches!(cmd, RenderCommand::PushClipLayer(_)))
        .count();
    assert_eq!(clips, 2, "each title is clipped to its slot");
}

#[test]
fn the_loading_bar_sits_under_the_strip() {
    let strip = tabs(&["A", "B"], 0);
    let state = ChromeState {
        loading_since: Some(Instant::now()),
        scale: 1.0,
    };
    let mut scene = Scene::new();
    paint_frame(&mut scene, &state, &strip, 800, Instant::now());
    let bar = *fills(&scene).last().unwrap();
    assert_eq!(bar.y0, STRIP_HEIGHT, "{bar:?}");
    assert!(
        (bar.y1 - (STRIP_HEIGHT + BAR_HEIGHT)).abs() < 1e-9,
        "{bar:?}"
    );
}

#[test]
fn dragging_past_half_a_slot_previews_and_drops_the_tab() {
    let strip = tabs(&["A", "B"], 1);
    let slots = tab_slots(&strip, 1.0, 800);
    let start = slots[0].center();
    let step = slots[1].x0 - slots[0].x0;
    let mut drag = TabDrag::press(&strip, 1.0, 800, start).unwrap();

    drag.moved(start + Vec2::new(step * 0.4, 0.0));
    assert_eq!(drag.preview(strip.clone()).labels, ["A", "B"]);
    drag.moved(start + Vec2::new(step, 0.0));
    let preview = drag.preview(strip.clone());
    assert_eq!(preview.labels, ["B", "A"]);
    assert_eq!(preview.active, 0);
    let (from, to) = drag.drop_at(slots[1].center(), 2).unwrap();
    let nav = Navigator::new(std::env::current_dir().unwrap());
    let mut model = Tabs::new(nav.sibling(), "A".into());
    model.open(nav, "doc-b", "B".into());
    let mut view = "doc-a";
    assert!(model.switch(1, |doc| std::mem::replace(&mut view, doc)));
    model.reorder(from, to);
    assert!(model.switch(to, |doc| std::mem::replace(&mut view, doc)));
    assert_eq!(model.labels(), ["B", "A"]);
    assert_eq!(model.active(), 1);
    assert_eq!(view, "doc-a");
}

#[test]
fn releasing_under_half_a_slot_keeps_the_tab_in_place() {
    let strip = tabs(&["A", "B"], 1);
    let slots = tab_slots(&strip, 1.0, 800);
    let start = slots[0].center();
    let end = start + Vec2::new(slots[1].x0 * 0.4, 0.0);
    let mut drag = TabDrag::press(&strip, 1.0, 800, start).unwrap();
    drag.moved(end);
    assert_eq!(drag.drop_at(end, 2), Some((0, 0)));
}

#[test]
fn the_close_box_takes_precedence_over_dragging() {
    let strip = tabs(&["A", "B"], 0);
    let close = close_box(tab_slots(&strip, 1.0, 800)[0], 1.0).center();
    assert!(TabDrag::press(&strip, 1.0, 800, close).is_none());
}

#[test]
fn dragging_outside_discards_the_preview_and_drop() {
    let strip = tabs(&["A", "B"], 0);
    let slots = tab_slots(&strip, 1.0, 800);
    let mut drag = TabDrag::press(&strip, 1.0, 800, slots[0].center()).unwrap();
    drag.moved(slots[1].center());
    let outside = Point::new(slots[1].center().x, STRIP_HEIGHT + 1.0);
    drag.moved(outside);
    assert_eq!(drag.preview(strip.clone()).labels, ["A", "B"]);
    assert_eq!(drag.drop_at(outside, 2), None);
}

/// The strip's slots move when a page opens or closes a tab during a drag; the press-time indices no
/// longer name the tabs under the pointer, so the drop does nothing.
#[test]
fn a_drop_after_the_tab_count_changes_does_nothing() {
    let strip = tabs(&["A", "B"], 1);
    let slots = tab_slots(&strip, 1.0, 800);
    let mut drag = TabDrag::press(&strip, 1.0, 800, slots[0].center()).unwrap();
    drag.moved(slots[1].center());
    assert_eq!(drag.drop_at(slots[1].center(), 3), None);
}
