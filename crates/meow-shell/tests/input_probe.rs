//! `--input-probe`'s parts that need no window (Real input reaches the page through winit): the winit
//! events it feeds the window, and the report it reads back. The window run itself is
//! `scripts/headless_input.sh`, under a headless compositor.

use blitz_dom::Document;
use blitz_traits::events::{
    BlitzKeyEvent, BlitzWheelDelta, BlitzWheelEvent, KeyState, UiEvent, UiEventData,
};
use blitz_traits::time::Timestamp;
use keyboard_types::Modifiers;
use meow_shell::input_probe::{
    ADDRESS_TAIL, PROBE_TEXT, address_keys, address_report, escape, f1, find_keys, find_report,
    page_click, page_down, page_down_report, probe_events, probe_report, title_report,
};
use winit::dpi::PhysicalPosition;
use winit::event::{ButtonSource, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};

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

fn key_of(event: &WindowEvent) -> &winit::event::KeyEvent {
    match event {
        WindowEvent::KeyboardInput { event, .. } => event,
        other => panic!("not a key: {other:?}"),
    }
}

/// Ctrl+L opens the address bar with the page's address selected, ArrowRight collapses that selection
/// to its end, the tail is typed after it, and Enter loads: the keys take the shell's own path, so the
/// modifiers go through a `ModifiersChanged` first.
#[test]
fn the_probe_opens_the_address_bar_and_types_a_tail_onto_the_pages_own_address() {
    let events = address_keys();
    assert!(
        matches!(&events[0], WindowEvent::ModifiersChanged(m) if m.state().contains(winit::keyboard::ModifiersState::CONTROL)),
        "{:?}",
        events[0]
    );
    let l = key_of(&events[1]);
    assert_eq!(l.physical_key, PhysicalKey::Code(KeyCode::KeyL));
    assert!(l.state.is_pressed());
    assert!(l.text.is_none(), "a chord types nothing by itself");
    assert_eq!(key_of(&events[2]).state, ElementState::Released);
    assert!(
        matches!(&events[3], WindowEvent::ModifiersChanged(m) if m.state().is_empty()),
        "{:?}",
        events[3]
    );
    let right = key_of(&events[4]);
    assert_eq!(right.physical_key, PhysicalKey::Code(KeyCode::ArrowRight));
    assert!(right.state.is_pressed());
    assert!(
        right.text.is_none(),
        "an arrow moves the caret, it types nothing"
    );
    assert_eq!(key_of(&events[5]).state, ElementState::Released);
    let mut typed = String::new();
    for event in &events[6..events.len() - 2] {
        let key = key_of(event);
        if key.state.is_pressed() {
            typed.push_str(key.text.as_deref().expect("a letter types its text"));
        } else {
            assert!(key.text.is_none());
        }
    }
    assert_eq!(typed, ADDRESS_TAIL);
    let enter = key_of(&events[events.len() - 2]);
    assert_eq!(enter.physical_key, PhysicalKey::Code(KeyCode::Enter));
    assert!(enter.state.is_pressed());
    assert_eq!(
        key_of(&events[events.len() - 1]).state,
        ElementState::Released
    );
}

/// Ctrl+F, the probe's own word and Enter: the find prompt is typed through the same path, and Esc
/// closes what Enter left open.
#[test]
fn the_probe_finds_its_word_and_closes_the_prompt_with_escape() {
    let events = find_keys();
    assert!(
        matches!(&events[1], WindowEvent::KeyboardInput { event, .. } if event.physical_key == PhysicalKey::Code(KeyCode::KeyF) && event.state.is_pressed()),
        "{:?}",
        events[1]
    );
    let mut typed = String::new();
    for event in &events[4..events.len() - 2] {
        let key = key_of(event);
        if key.state.is_pressed() {
            typed.push_str(key.text.as_deref().expect("a letter types its text"));
        }
    }
    assert_eq!(typed, PROBE_TEXT);
    assert_eq!(
        key_of(&events[events.len() - 2]).physical_key,
        PhysicalKey::Code(KeyCode::Enter)
    );

    let closed = escape();
    assert!(
        matches!(&closed[0], WindowEvent::KeyboardInput { event, .. } if matches!(event.logical_key, Key::Named(NamedKey::Escape))),
        "{:?}",
        closed[0]
    );
    assert_eq!(key_of(&closed[1]).state, ElementState::Released);
}

/// A click on the page takes the focus off the probe's text field, so PageDown scrolls the viewport
/// instead of going to a field; F1 is a named key with no text at all.
#[test]
fn the_probe_clicks_the_page_turns_it_a_page_down_and_asks_for_help() {
    let at = PhysicalPosition::new(400.0, 300.0);
    let click = page_click(at);
    assert!(
        matches!(&click[0], WindowEvent::PointerButton { state: ElementState::Pressed, button: ButtonSource::Mouse(MouseButton::Left), position, primary: true, .. } if *position == at),
        "{:?}",
        click[0]
    );
    assert!(matches!(
        &click[1],
        WindowEvent::PointerButton {
            state: ElementState::Released,
            button: ButtonSource::Mouse(MouseButton::Left),
            ..
        }
    ));

    let down = page_down();
    let key = key_of(&down[0]);
    assert!(matches!(key.logical_key, Key::Named(NamedKey::PageDown)));
    assert!(key.state.is_pressed());
    assert!(key.text.is_none());
    assert_eq!(key_of(&down[1]).state, ElementState::Released);

    let help = f1();
    let key = key_of(&help[0]);
    assert_eq!(key.physical_key, PhysicalKey::Code(KeyCode::F1));
    assert!(matches!(key.logical_key, Key::Named(NamedKey::F1)));
    assert!(key.text.is_none());
    assert_eq!(key_of(&help[1]).state, ElementState::Released);
}

/// The lines the shell prints after each step, as `scripts/headless_input.sh` reads them.
#[test]
fn the_step_reports_spell_what_the_script_reads() {
    let mut doc = meow_shell::build_page(PAGE, "file:///probe.html", None);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    assert_eq!(
        page_down_report(&doc.inner()),
        "input-probe: page-down scrolled=0"
    );
    assert_eq!(
        find_report("find: meow (1/1)"),
        "input-probe: find-status find: meow (1/1)"
    );
    assert_eq!(
        title_report("Help — meow://help"),
        "input-probe: f1-title Help — meow://help"
    );
    assert_eq!(
        address_report(
            Some("file:///probe.html?probe=1"),
            "input probe — input_probe.html"
        ),
        "input-probe: address url=file:///probe.html?probe=1 title=input probe — input_probe.html"
    );
    assert_eq!(
        address_report(None, "no page"),
        "input-probe: address url=none title=no page"
    );
}
