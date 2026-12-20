//! `--input-probe`'s parts that need no window (Real input reaches the page through winit): the winit
//! events it feeds the window, and the report it reads back. The window run itself is
//! `scripts/headless_input.sh`, under a headless compositor.

use blitz_dom::Document;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzWheelDelta, BlitzWheelEvent, KeyState, UiEvent, UiEventData,
};
use blitz_traits::time::Timestamp;
use keyboard_types::Modifiers;
use meow_shell::input_probe::{PROBE_TEXT, probe_events, probe_report};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::keyboard::Key;

const PAGE: &str = include_str!("../../../tests/fixtures/input_probe.html");

#[test]
fn the_probe_moves_the_pointer_turns_the_wheel_down_and_types_its_text() {
    let at = PhysicalPosition::new(400.0, 300.0);
    let events = probe_events(at);
    assert!(
        matches!(events[0], WindowEvent::PointerMoved { position, .. } if position == at),
        "{:?}",
        events[0]
    );
    assert!(
        matches!(events[1], WindowEvent::MouseWheel { delta: MouseScrollDelta::LineDelta(x, y), .. } if x == 0.0 && y < 0.0),
        "{:?}",
        events[1]
    );
    let mut typed = String::new();
    let mut presses = 0;
    for event in &events[2..] {
        let WindowEvent::KeyboardInput {
            event,
            is_synthetic,
            ..
        } = event
        else {
            panic!("not a key: {event:?}");
        };
        assert!(!is_synthetic);
        match event.state {
            ElementState::Pressed => {
                presses += 1;
                typed.push_str(event.text.as_deref().expect("a press types its text"));
                assert!(matches!(&event.logical_key, Key::Character(_)));
            }
            ElementState::Released => assert!(event.text.is_none()),
        }
    }
    assert_eq!(typed, PROBE_TEXT);
    assert_eq!(
        presses * 2,
        events.len() - 2,
        "each key is pressed and released"
    );
}

/// The report reads the probe page's scroll and its focused input, as the window run prints them.
#[test]
fn the_report_reads_the_scroll_and_what_the_input_holds() {
    let mut doc = meow_shell::build_page(PAGE, "file:///probe.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    assert_eq!(probe_report(&doc.inner()), "input-probe: scrolled=0 typed=");

    for ch in PROBE_TEXT.chars() {
        let text = ch.to_string();
        let event = |state| BlitzKeyEvent {
            key: keyboard_types::Key::Character(text.clone()),
            code: keyboard_types::Code::Unidentified,
            modifiers: Modifiers::empty(),
            location: Default::default(),
            is_auto_repeating: false,
            is_composing: false,
            state,
            text: Some(text.clone().into()),
        };
        doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(event(
            KeyState::Pressed,
        ))));
        doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyUp(event(
            KeyState::Released,
        ))));
    }
    let pointer = doc
        .get_node(doc.get_element_by_id("tall").unwrap())
        .unwrap()
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerMove(pointer.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::Wheel(BlitzWheelEvent {
        delta: BlitzWheelDelta::Lines(0.0, -5.0),
        phase: Default::default(),
        source: Default::default(),
        coords: pointer.coords,
        buttons: Default::default(),
        mods: Default::default(),
        element: Default::default(),
    })));
    doc.resolve_frame(Timestamp::ZERO);
    let report = probe_report(&doc.inner());
    assert!(report.ends_with(" typed=meow"), "{report}");
    assert!(!report.contains("scrolled=0 "), "{report}");
}
