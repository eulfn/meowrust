//! `--input-probe` (Real input reaches the page through winit): a `--frames` run that, once the probe
//! page has painted and run its scripts, feeds the window the winit events a person's hand would make
//! (a pointer move, a wheel turn, the keys of [`PROBE_TEXT`]) through the shell's own `window_event`,
//! so they take the path real input takes: the shell's key handling, then blitz-shell's translation
//! into the document's events. A frame later it prints [`probe_report`]. `scripts/headless_input.sh`
//! runs it under a headless compositor and fails unless the wheel scrolled and the keys were typed.

use blitz_dom::{BaseDocument, LocalName};
use winit::dpi::PhysicalPosition;
use winit::event::{
    ElementState, KeyEvent, MouseScrollDelta, PointerSource, ScrollSource, TouchPhase, WindowEvent,
};
use winit::keyboard::{Key, KeyCode, KeyLocation, PhysicalKey, SmolStr};

/// What the probe types into the page's focused `<input id=probe>`.
pub const PROBE_TEXT: &str = "meow";

/// Lines one wheel turn moves; negative is down the page, as a wheel turned toward the user is.
const WHEEL_LINES: f32 = -5.0;

/// The id of the input the probe page focuses and the report reads.
pub const PROBE_INPUT: &str = "probe";

/// The events of one probe, in order: the pointer moves to `at` (the page under it gets the hover a
/// wheel scrolls), the wheel turns down, then each key of [`PROBE_TEXT`] is pressed and released.
pub fn probe_events(at: PhysicalPosition<f64>) -> Vec<WindowEvent> {
    let mut events = vec![
        WindowEvent::PointerMoved {
            device_id: None,
            position: at,
            primary: true,
            source: PointerSource::Mouse,
        },
        WindowEvent::MouseWheel {
            device_id: None,
            delta: MouseScrollDelta::LineDelta(0.0, WHEEL_LINES),
            phase: TouchPhase::Moved,
            source: ScrollSource::Wheel,
        },
    ];
    for ch in PROBE_TEXT.chars() {
        let Some(code) = key_code(ch) else { continue };
        for state in [ElementState::Pressed, ElementState::Released] {
            events.push(key(code, ch, state));
        }
    }
    events
}

/// The physical key a lowercase letter sits on, on a US layout.
fn key_code(ch: char) -> Option<KeyCode> {
    Some(match ch {
        'e' => KeyCode::KeyE,
        'm' => KeyCode::KeyM,
        'o' => KeyCode::KeyO,
        'w' => KeyCode::KeyW,
        _ => return None,
    })
}

fn key(code: KeyCode, ch: char, state: ElementState) -> WindowEvent {
    let text = SmolStr::new(ch.to_string());
    let pressed = state == ElementState::Pressed;
    WindowEvent::KeyboardInput {
        device_id: None,
        event: KeyEvent {
            physical_key: PhysicalKey::Code(code),
            logical_key: Key::Character(text.clone()),
            text: pressed.then(|| text.clone()),
            location: KeyLocation::Standard,
            state,
            repeat: false,
            text_with_all_modifiers: pressed.then(|| text.clone()),
            key_without_modifiers: Key::Character(text),
        },
        is_synthetic: false,
    }
}

/// The probe's one line: how far the viewport scrolled and what the probe input holds, as
/// `input-probe: scrolled=<y> typed=<text>`.
pub fn probe_report(doc: &BaseDocument) -> String {
    let scrolled = doc.viewport_scroll().y;
    let typed = doc
        .get_element_by_id(PROBE_INPUT)
        .and_then(|id| doc.get_node(id))
        .and_then(|node| node.element_data())
        .map(|element| match element.text_input_data() {
            Some(data) => data.editor.raw_text().to_string(),
            None => element
                .attr(LocalName::from("value"))
                .unwrap_or_default()
                .to_owned(),
        })
        .unwrap_or_default();
    format!("input-probe: scrolled={scrolled} typed={typed}")
}
